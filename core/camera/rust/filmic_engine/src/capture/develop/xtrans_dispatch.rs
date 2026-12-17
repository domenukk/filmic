//! Fujifilm X-Trans (`6×6` CFA) DNG development dispatcher routing X-Trans negatives through
//! `demosaic_xtrans.tmpl.wgsl` on the GPU (when a hardware `ComputeDevice` is available),
//! `cpu_xtrans_demosaic_f32` on CPU, and cross-platform unclipped-aware `3×3` X-Trans superpixel
//! preview reduction when `min(src / dst) >= 3.5`, followed by Stage-3 opcodes, `ProfileGainTableMap`,
//! DNG 1.4/1.7 `ProfileHueSatMap`/`ProfileLookTable`, and `Linear Rec.2020 (D65)` grading.

use dng_io::{
    CfaColor, DecodedDngXTransMosaic, DngError, DngErrorKind, XTransCfaPattern,
    apply_warp_rectilinear2_rgb_f32_simd, decode_dng_xtrans_mosaic,
};
#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

use super::{
    develop_error,
    downsample::{downsample_float_plane_to_size, downscale_and_orient_float_plane},
    preview_and_import::{
        DecodedRawPreviewPlane, RawPreviewPlaneDomain, apply_superpixel_opcode_list3,
    },
    profile_eval::{apply_dng_profile_tables_to_camera_rgb, log_profile_table_warnings},
};
use crate::{
    capture::{
        error::{CaptureError, CaptureErrorKind},
        finishing::fit_long_edge,
        transform::{PixelRect, PixelSize, TiffOrientation, orient_region},
    },
    constants::{HLRECON_CLIP_THRESHOLD_FRAC, HLRECON_SMOOTH_ONSET_FRAC, RGB_CHANNELS},
    pipeline::{
        dng_opcode::{
            DngNoiseModel, apply_fix_vignette_radial_rgb_f32_simd, apply_opcode_list3_linear_rgb,
            apply_warp_fisheye_rgb_f32, apply_warp_rectilinear_rgb_f32_simd,
        },
        grading::{
            ensure_compute_pipeline_ready, is_hardware_gpu_device, try_get_compute_pipeline,
        },
        negative::{DecodedLinearRawDng, extract_dng_noise_and_iso},
        raw::{
            LateralCaPolynomial, demosaic_xtrans_scene_linear_cpu,
            estimate_scaled_xtrans_auto_ca_polynomial, resolve_bayer_noise_ab_for_recipe,
            suppress_false_color_and_specular_cpu,
            xtrans_demosaic::demosaic_xtrans_scene_linear_cpu_with_ca_poly,
        },
    },
    recipe::FilmRecipe,
};

const XTRANS_SUPERPIXEL_BLOCK: usize = 3;
const XTRANS_SUPERPIXEL_CENTER_OFFSET: usize = 1;
const XTRANS_SUPERPIXEL_MIN_PREVIEW_DOWNSAMPLE_RATIO: f64 = 3.5;
const SMOOTH_ONSET_SPAN_FRAC: f32 = 1.0 - HLRECON_SMOOTH_ONSET_FRAC;
const SMOOTH_SPAN_EPS: f32 = 1.0e-6;

fn map_xtrans_dng_error(err: DngError) -> CaptureError {
    let kind = match err.kind {
        DngErrorKind::UnsupportedFormat | DngErrorKind::UnsupportedCfa => {
            CaptureErrorKind::UnsupportedFormat
        }
        DngErrorKind::InvalidInput => CaptureErrorKind::InvalidInput,
        DngErrorKind::Io => CaptureErrorKind::Io,
        DngErrorKind::Decode | DngErrorKind::Encode => CaptureErrorKind::Decode,
    };
    CaptureError::new(kind, err.detail)
}

#[inline]
fn smoothstep01(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn resolve_xtrans_noise_model(
    bytes: &[u8],
    decoded: &DecodedDngXTransMosaic,
    recipe_iso: u32,
) -> DngNoiseModel {
    if let Some(explicit) = decoded.noise_model {
        return explicit;
    }
    let (_, exif_iso) = extract_dng_noise_and_iso(bytes);
    let eff_iso = exif_iso.filter(|&v| v > 0).unwrap_or(recipe_iso);
    if let Some(profile) = crate::pipeline::negative::lookup_cached_camera_noise_profile_logged(
        decoded.metadata.make.as_deref().unwrap_or(""),
        decoded.metadata.model.as_deref().unwrap_or(""),
        eff_iso,
    ) {
        return profile
            .to_noise_model()
            .with_wb_gains(decoded.calibration.wb_gains);
    }
    DngNoiseModel::estimate_from_unprofiled_xtrans_f32_with_ob(
        &decoded.cfa_f32,
        (decoded.size.width as usize, decoded.size.height as usize),
        decoded.cfa,
        decoded.calibration.wb_gains,
        decoded.masked_read_var_rgb,
        eff_iso,
    )
}

fn eval_xtrans_3x3_block_rgb(
    cfa_f32: &[f32],
    full_w: usize,
    cfa: XTransCfaPattern,
    (bx, by): (usize, usize),
    taus: [f32; RGB_CHANNELS],
) -> [f32; RGB_CHANNELS] {
    let mut sums = [0.0_f32; RGB_CHANNELS];
    let mut cnts = [0.0_f32; RGB_CHANNELS];
    let mut unclip_sums = [0.0_f32; RGB_CHANNELS];
    let mut unclip_cnts = [0.0_f32; RGB_CHANNELS];
    let mut peaks = [0.0_f32; RGB_CHANNELS];

    for dy in 0..XTRANS_SUPERPIXEL_BLOCK {
        let y = by * XTRANS_SUPERPIXEL_BLOCK + dy;
        let ry = u32::try_from(y).unwrap_or(0);
        let row = &cfa_f32[y * full_w..y * full_w + (bx + 1) * XTRANS_SUPERPIXEL_BLOCK];
        for dx in 0..XTRANS_SUPERPIXEL_BLOCK {
            let x = bx * XTRANS_SUPERPIXEL_BLOCK + dx;
            let rx = u32::try_from(x).unwrap_or(0);
            let ch = match cfa.color_at(ry, rx) {
                CfaColor::Red => 0,
                CfaColor::Green => 1,
                CfaColor::Blue => 2,
            };
            let v = row[x];
            sums[ch] += v;
            cnts[ch] += 1.0;
            peaks[ch] = peaks[ch].max(v);
            if v < taus[ch] {
                unclip_sums[ch] += v;
                unclip_cnts[ch] += 1.0;
            }
        }
    }

    let mut rgb = [
        sums[0] / cnts[0].max(1.0),
        sums[1] / cnts[1].max(1.0),
        sums[2] / cnts[2].max(1.0),
    ];
    let onsets = taus.map(|t| HLRECON_SMOOTH_ONSET_FRAC * t);
    if peaks[0] < onsets[0] && peaks[1] < onsets[1] && peaks[2] < onsets[2] {
        return rgb;
    }

    if peaks[1] >= taus[1] && unclip_cnts[1] > 0.0 && rgb[0] < taus[1] && rgb[2] < taus[1] {
        rgb[1] = unclip_sums[1] / unclip_cnts[1];
        return rgb;
    }

    let orig = rgb;
    for ch in 0..RGB_CHANNELS {
        if peaks[ch] > onsets[ch] {
            let o1 = orig[(ch + 1) % RGB_CHANNELS].max(0.0);
            let o2 = orig[(ch + 2) % RGB_CHANNELS].max(0.0);
            let root_avg = f32::midpoint(o1.cbrt(), o2.cbrt());
            let opp_ref = root_avg * root_avg * root_avg;
            let t = smoothstep01(
                (peaks[ch] - onsets[ch]) / (SMOOTH_ONSET_SPAN_FRAC * taus[ch]).max(SMOOTH_SPAN_EPS),
            );
            let target = rgb[ch].max(opp_ref);
            rgb[ch] += (target - rgb[ch]) * t;
        }
    }
    let min_rb = rgb[0].min(rgb[2]);
    if peaks[1] > onsets[1] && rgb[1] < min_rb {
        let t = smoothstep01(
            (peaks[1] - onsets[1]) / (SMOOTH_ONSET_SPAN_FRAC * taus[1]).max(SMOOTH_SPAN_EPS),
        );
        rgb[1] += (min_rb - rgb[1]) * t;
    }
    rgb
}

/// Extracts an unclipped-aware `(width / 3) × (height / 3)` 3-channel RGB float plane from `3×3`
/// Fujifilm X-Trans blocks (`5G / 2R / 2B` per `3×3` block) with opposed highlight reconstruction
/// and rank-order specular false-color suppression.
#[must_use]
pub(crate) fn extract_xtrans_3x3_superpixel_rgb_f32(
    cfa_f32: &[f32],
    size: PixelSize,
    cfa: XTransCfaPattern,
    wb_gains: [f32; RGB_CHANNELS],
    recipe: &FilmRecipe,
    dng_noise: Option<DngNoiseModel>,
) -> Option<(Vec<[f32; RGB_CHANNELS]>, PixelSize)> {
    let full_w = size.width as usize;
    let full_h = size.height as usize;
    let third_w = full_w / XTRANS_SUPERPIXEL_BLOCK;
    let third_h = full_h / XTRANS_SUPERPIXEL_BLOCK;
    if third_w == 0 || third_h == 0 || cfa_f32.len() < full_w.saturating_mul(full_h) {
        return None;
    }
    let taus = wb_gains.map(|w| HLRECON_CLIP_THRESHOLD_FRAC * w.max(SMOOTH_SPAN_EPS));
    let mut out = vec![[0.0_f32; RGB_CHANNELS]; third_w * third_h];
    let fill_row = |(by, row): (usize, &mut [[f32; RGB_CHANNELS]])| {
        for (bx, slot) in row.iter_mut().enumerate() {
            *slot = eval_xtrans_3x3_block_rgb(cfa_f32, full_w, cfa, (bx, by), taus);
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    out.par_chunks_exact_mut(third_w)
        .enumerate()
        .for_each(fill_row);
    #[cfg(target_arch = "wasm32")]
    out.chunks_exact_mut(third_w).enumerate().for_each(fill_row);

    let (Ok(out_width), Ok(out_height)) = (u32::try_from(third_w), u32::try_from(third_h)) else {
        return None;
    };
    let (noise_a, noise_b) = resolve_bayer_noise_ab_for_recipe(recipe, dng_noise);
    let cleaned =
        suppress_false_color_and_specular_cpu(&out, out_width, out_height, noise_a, noise_b);
    Some((
        cleaned,
        PixelSize {
            width: out_width,
            height: out_height,
        },
    ))
}

fn apply_xtrans_stage3_and_profiles(
    decoded: &DecodedDngXTransMosaic,
    (plane_w, plane_h): (usize, usize),
    apply_lens_correction: bool,
    cam_rgb: &mut [[f32; RGB_CHANNELS]],
) {
    if apply_lens_correction {
        apply_fix_vignette_radial_rgb_f32_simd(
            &decoded.metadata.opcodes.vignette_radial_3,
            plane_w,
            plane_h,
            cam_rgb,
        );
        apply_warp_rectilinear_rgb_f32_simd(
            &decoded.metadata.opcodes.warp_rectilinear_2,
            plane_w,
            plane_h,
            cam_rgb,
        );
        apply_warp_rectilinear2_rgb_f32_simd(
            &decoded.metadata.opcodes.warp_rectilinear2_2,
            plane_w,
            plane_h,
            cam_rgb,
        );
        apply_warp_rectilinear_rgb_f32_simd(
            &decoded.metadata.opcodes.warp_rectilinear_3,
            plane_w,
            plane_h,
            cam_rgb,
        );
        apply_warp_rectilinear2_rgb_f32_simd(
            &decoded.metadata.opcodes.warp_rectilinear2_3,
            plane_w,
            plane_h,
            cam_rgb,
        );
        apply_warp_fisheye_rgb_f32(
            cam_rgb,
            plane_w,
            plane_h,
            &decoded.metadata.opcodes.warp_fisheye_3,
        );
    }
    if let Some(ref gtm) = decoded.metadata.profile_gain_table_map {
        gtm.apply_to_camera_rgb_in_place(
            plane_w,
            plane_h,
            &decoded.calibration.cam_to_xyz_d50,
            decoded.calibration.baseline_exposure_gain,
            cam_rgb,
        );
    }
    apply_dng_profile_tables_to_camera_rgb(
        cam_rgb,
        &decoded.calibration,
        &decoded.metadata.calibration_input,
        &decoded.metadata.profile_tables,
    );
}

/// Demosaics an unbounded scene-linear white-balanced X-Trans `6×6` CFA buffer on the hardware GPU
/// (`FilmicComputePipeline::demosaic_xtrans_and_deconv_scene_linear_f32`, including `24`-row
/// strip-tiled execution for high-resolution and mobile-budget frames), using the CPU reference
/// (`demosaic_xtrans_scene_linear_cpu`) only when no hardware GPU device is active.
///
/// # Errors
///
/// Returns [`CaptureError`] if dimensions are invalid or GPU/CPU execution fails.
pub fn demosaic_xtrans_scene_linear_gpu_or_cpu(
    cfa_f32: &[f32],
    (width, height): (u32, u32),
    cfa: XTransCfaPattern,
    recipe: &FilmRecipe,
    dng_noise: Option<DngNoiseModel>,
) -> Result<Vec<[f32; RGB_CHANNELS]>, CaptureError> {
    ensure_compute_pipeline_ready();
    if let Some((pipeline, backend)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
    {
        return pipeline
            .demosaic_xtrans_and_deconv_scene_linear_f32(
                cfa_f32,
                (width, height),
                cfa,
                recipe,
                dng_noise,
            )
            .map_err(|err| {
                CaptureError::new(
                    CaptureErrorKind::Decode,
                    format!("GPU X-Trans demosaic failed on {backend} ({width}x{height}): {err}"),
                )
            });
    }
    demosaic_xtrans_scene_linear_cpu(cfa_f32, width, height, cfa, recipe, dng_noise)
        .map_err(|err| develop_error(&err))
}

/// Runs pre-demosaic clipped-highlight reconstruction on a `6×6` X-Trans mosaic via hardware GPU
/// (when available) or CPU/Rayon: exact `0-ULP` `Cow::Borrowed` identity when unclipped, local
/// `5×5` cube-root opposed reconstruction (`HlreconMode::OpposedOnly`) for specular highlights
/// `< 42×42 px`, and full multi-octave (`L0..L8`) chrominance pyramid for wide blown regions.
pub(crate) fn reconstruct_xtrans_highlights_gpu_or_cpu(
    cfa_f32: &[f32],
    (width, height): (usize, usize),
    cfa: XTransCfaPattern,
    wb_gains: [f32; RGB_CHANNELS],
    hlrecon: raw_develop::HlreconConfig,
) -> Result<std::borrow::Cow<'_, [f32]>, CaptureError> {
    if hlrecon.mode == raw_develop::HlreconMode::Off {
        return Ok(std::borrow::Cow::Borrowed(cfa_f32));
    }
    let mut pyr_cfg = raw_develop::HlreconPyramidConfig::xtrans(width, height, cfa, wb_gains)
        .with_hlrecon(hlrecon);
    if !raw_develop::mosaic_has_clipped_highlights(&pyr_cfg, cfa_f32) {
        return Ok(std::borrow::Cow::Borrowed(cfa_f32));
    }
    if pyr_cfg.hlrecon.mode == raw_develop::HlreconMode::AutoPyramid
        && !raw_develop::mosaic_has_wide_clipped_cluster(&pyr_cfg, cfa_f32)
    {
        pyr_cfg.hlrecon.mode = raw_develop::HlreconMode::OpposedOnly;
    }
    ensure_compute_pipeline_ready();
    if let Some((pipeline, backend)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
    {
        return pipeline
            .reconstruct_highlights_pyramid_f32(&pyr_cfg, cfa_f32)
            .map(std::borrow::Cow::Owned)
            .map_err(|err| {
                CaptureError::new(
                    CaptureErrorKind::Decode,
                    format!(
                        "GPU X-Trans highlight reconstruction failed on {backend} ({width}x{height}): {err}"
                    ),
                )
            });
    }
    Ok(std::borrow::Cow::Owned(
        raw_develop::cpu_reconstruct_highlights_pyramid(&pyr_cfg, cfa_f32),
    ))
}

pub(super) fn demosaic_xtrans_scene_linear_gpu_or_cpu_with_ca_poly(
    cfa_f32: &[f32],
    (width, height): (u32, u32),
    cfa: XTransCfaPattern,
    recipe: &FilmRecipe,
    dng_noise: Option<DngNoiseModel>,
    ca_poly: Option<LateralCaPolynomial>,
) -> Result<Vec<[f32; RGB_CHANNELS]>, CaptureError> {
    ensure_compute_pipeline_ready();
    if let Some((pipeline, backend)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
    {
        return pipeline
            .demosaic_xtrans_and_deconv_scene_linear_f32_with_ca_poly(
                cfa_f32,
                (width, height),
                cfa,
                recipe,
                (dng_noise, ca_poly),
                pipeline.effective_max_storage_binding_bytes(),
            )
            .map_err(|err| {
                CaptureError::new(
                    CaptureErrorKind::Decode,
                    format!("GPU X-Trans demosaic failed on {backend} ({width}x{height}): {err}"),
                )
            });
    }
    demosaic_xtrans_scene_linear_cpu_with_ca_poly(
        cfa_f32, width, height, cfa, recipe, dng_noise, ca_poly,
    )
    .map_err(|err| develop_error(&err))
}

fn finish_full_res_xtrans(
    decoded: &DecodedDngXTransMosaic,
    recipe: &FilmRecipe,
    dng_noise: Option<DngNoiseModel>,
) -> Result<DecodedLinearRawDng, CaptureError> {
    let (w_u32, h_u32) = (decoded.size.width, decoded.size.height);
    let (active_w, active_h) = (w_u32 as usize, h_u32 as usize);
    let recon_cfa = reconstruct_xtrans_highlights_gpu_or_cpu(
        &decoded.cfa_f32,
        (active_w, active_h),
        decoded.cfa,
        decoded.calibration.wb_gains,
        recipe.resolved_hlrecon_config(),
    )?;
    let ca_amount = recipe.effective_raw_auto_ca_amount();
    let ca_poly = if ca_amount > 0.0 {
        estimate_scaled_xtrans_auto_ca_polynomial(
            recon_cfa.as_ref(),
            w_u32,
            h_u32,
            decoded.cfa,
            ca_amount,
        )
    } else {
        None
    };
    let pre_ca_applied = ca_poly.is_some();
    let mut cam_rgb = demosaic_xtrans_scene_linear_gpu_or_cpu_with_ca_poly(
        recon_cfa.as_ref(),
        (w_u32, h_u32),
        decoded.cfa,
        recipe,
        dng_noise,
        ca_poly,
    )?;
    apply_opcode_list3_linear_rgb(
        &decoded.metadata.opcodes.opcode_list_3,
        active_w,
        active_h,
        &mut cam_rgb,
    );
    apply_xtrans_stage3_and_profiles(
        decoded,
        (active_w, active_h),
        recipe.lens_correction.is_auto(),
        &mut cam_rgb,
    );
    let (mut trimmed_width, mut trimmed_height) = (active_w, active_h);
    for trim in &decoded.metadata.opcodes.trim_bounds_3 {
        if let Some((trimmed, next_width, next_height, _, _)) =
            dng_io::apply_trim_bounds_rgb_f32(&cam_rgb, (trimmed_width, trimmed_height), trim)
        {
            cam_rgb = trimmed;
            trimmed_width = next_width;
            trimmed_height = next_height;
        }
    }
    let final_size = PixelSize {
        width: u32::try_from(trimmed_width).unwrap_or(w_u32),
        height: u32::try_from(trimmed_height).unwrap_or(h_u32),
    };
    let embedded_orientation = TiffOrientation::from_tag_value(decoded.orientation.tag_value())
        .unwrap_or(TiffOrientation::TopLeft);
    Ok(DecodedLinearRawDng {
        plane_rec2020: cam_rgb,
        size: final_size,
        embedded_orientation,
        dng_noise,
        calibration: Box::new(decoded.calibration),
        vst_denoise_applied: true,
        deconv_applied: true,
        pre_ca_applied,
    })
}

/// Decodes a `6×6` Fujifilm X-Trans CFA negative from either an Adobe DNG buffer or a
/// camera-native Fujifilm `.RAF` (`b"FUJIFILMCCD-RAW "`) container, resolving empirical sensor
/// noise and applying any fine `recipe.black_level` pedestal (`0-ULP` no-op at default `0.0`).
#[must_use]
pub(crate) fn try_decode_any_xtrans_mosaic(
    bytes: &[u8],
    recipe: &FilmRecipe,
) -> Option<Result<(DecodedDngXTransMosaic, DngNoiseModel), CaptureError>> {
    let apply_ped = |mut dec: DecodedDngXTransMosaic, nm: DngNoiseModel| {
        crate::pipeline::negative::apply_xtrans_black_pedestal_in_place(
            &mut dec.cfa_f32,
            (dec.size.width as usize, dec.size.height as usize),
            dec.cfa,
            dec.calibration.wb_gains,
            recipe.black_level,
        );
        (dec, nm)
    };
    match decode_dng_xtrans_mosaic(bytes) {
        Ok(Some(decoded)) => {
            log_profile_table_warnings(&decoded.metadata.profile_tables.warnings);
            let nm = resolve_xtrans_noise_model(bytes, &decoded, recipe.iso);
            return Some(Ok(apply_ped(decoded, nm)));
        }
        Ok(None) => {}
        Err(err) => return Some(Err(map_xtrans_dng_error(err))),
    }
    let raf_res = crate::pipeline::negative::try_decode_rawloader_xtrans_bytes(bytes, recipe.iso)?;
    Some(raf_res.map(|(decoded, nm)| apply_ped(decoded, nm)))
}

/// Re-resolves the X-Trans [`DngNoiseModel`] when `recipe.iso` changes on a cached loupe negative.
#[must_use]
pub(crate) fn resolve_cached_xtrans_noise(
    bytes: &[u8],
    decoded: &DecodedDngXTransMosaic,
    recipe_iso: u32,
) -> DngNoiseModel {
    resolve_xtrans_noise_model(bytes, decoded, recipe_iso)
}

/// Applies post-demosaic X-Trans Stage-3 lens/gain opcodes and `ProfileHueSatMap`/`ProfileLookTable`.
pub(crate) fn finish_xtrans_full_frame_stage3_and_profiles(
    decoded: &DecodedDngXTransMosaic,
    dims: (usize, usize),
    apply_lens_warp: bool,
    cam_rgb: &mut [[f32; RGB_CHANNELS]],
) {
    apply_xtrans_stage3_and_profiles(decoded, dims, apply_lens_warp, cam_rgb);
}

/// Decodes and demosaics a Fujifilm X-Trans (`6×6` CFA) DNG or camera-native `.RAF` byte buffer
/// directly into a scene-referred `Linear Rec.2020 (D65)` [`DecodedLinearRawDng`].
///
/// Returns `None` when `bytes` is not a `6×6` X-Trans DNG or `.RAF` (leaving Bayer & `LinearRaw` untouched).
#[must_use]
pub fn try_decode_xtrans_dng_as_linear_raw(
    bytes: &[u8],
    recipe: &FilmRecipe,
) -> Option<Result<DecodedLinearRawDng, CaptureError>> {
    let res = try_decode_any_xtrans_mosaic(bytes, recipe)?;
    Some(res.and_then(|(decoded, nm)| finish_full_res_xtrans(&decoded, recipe, Some(nm))))
}

fn try_decode_xtrans_superpixel_preview(
    decoded: &DecodedDngXTransMosaic,
    recipe: &FilmRecipe,
    dng_noise: Option<DngNoiseModel>,
    max_long_edge: u32,
) -> Result<Option<DecodedRawPreviewPlane>, CaptureError> {
    if recipe.capture_sharpening > 0.0
        || recipe.chromatic_aberration_amount > 0.0
        || !decoded.metadata.opcodes.trim_bounds_3.is_empty()
        || crate::pipeline::negative::has_custom_raw_sensor_calibration(recipe)
        || !recipe.highlight_reconstruct.is_default()
    {
        return Ok(None);
    }
    let full_size = PixelSize {
        width: decoded.size.width,
        height: decoded.size.height,
    };
    let dst_stored = fit_long_edge(full_size, max_long_edge);
    if max_long_edge == 0 || dst_stored.is_empty() || dst_stored == full_size {
        return Ok(None);
    }
    let long_edge = full_size.width.max(full_size.height);
    if f64::from(long_edge) / f64::from(max_long_edge)
        < XTRANS_SUPERPIXEL_MIN_PREVIEW_DOWNSAMPLE_RATIO
    {
        return Ok(None);
    }
    let recon_cfa = reconstruct_xtrans_highlights_gpu_or_cpu(
        &decoded.cfa_f32,
        (full_size.width as usize, full_size.height as usize),
        decoded.cfa,
        decoded.calibration.wb_gains,
        recipe.resolved_hlrecon_config(),
    )?;
    let Some((mut third_rgb, third_size)) = extract_xtrans_3x3_superpixel_rgb_f32(
        recon_cfa.as_ref(),
        full_size,
        decoded.cfa,
        decoded.calibration.wb_gains,
        recipe,
        dng_noise,
    ) else {
        return Ok(None);
    };
    if third_size.width < dst_stored.width || third_size.height < dst_stored.height {
        return Ok(None);
    }
    apply_superpixel_opcode_list3(
        &decoded.metadata.opcodes.opcode_list_3,
        full_size,
        third_size,
        (XTRANS_SUPERPIXEL_BLOCK, XTRANS_SUPERPIXEL_CENTER_OFFSET),
        &mut third_rgb,
    );
    apply_xtrans_stage3_and_profiles(
        decoded,
        (third_size.width as usize, third_size.height as usize),
        recipe.lens_correction.is_auto(),
        &mut third_rgb,
    );
    let downscaled = downsample_float_plane_to_size(&third_rgb, third_size, dst_stored)?;
    let embedded_orientation = TiffOrientation::from_tag_value(decoded.orientation.tag_value())
        .unwrap_or(TiffOrientation::TopLeft);
    let (plane, size) = if embedded_orientation == TiffOrientation::TopLeft {
        (downscaled, dst_stored)
    } else {
        orient_region(
            &downscaled,
            1,
            dst_stored,
            PixelRect::full(dst_stored),
            embedded_orientation,
        )?
    };
    let scaled_noise = dng_noise.map(|nm| {
        nm.with_linear_gain(decoded.calibration.baseline_exposure_gain)
            .with_area_downscale(
                (full_size.width, full_size.height),
                (size.width, size.height),
            )
    });
    Ok(Some(DecodedRawPreviewPlane {
        plane,
        size,
        domain: RawPreviewPlaneDomain::SceneLinearRec2020,
        dng_noise: scaled_noise,
        pre_ca_applied: false,
    }))
}

fn reject_bayer_demosaic_override(
    options: super::RawDevelopOptions,
    input_label: &str,
) -> Result<(), CaptureError> {
    if let Some(method) = options.demosaic_method {
        return Err(CaptureError::new(
            CaptureErrorKind::UnsupportedFormat,
            format!(
                "--demosaic {} is a 2x2 Bayer override and is not supported on {input_label}",
                super::RawDevelopOptions::demosaic_flag_name(method)
            ),
        ));
    }
    Ok(())
}

/// Decodes either a 3-channel `LinearRaw` DNG or a `6×6` Fujifilm X-Trans CFA DNG into a
/// downscaled [`DecodedRawPreviewPlane`], taking the cross-platform `3×3` X-Trans superpixel
/// fast-path when `min(src / dst) >= 3.5` and `capture_sharpening <= 0.0`.
#[must_use]
pub(super) fn try_decode_linear_raw_or_xtrans_preview_dng_with_options(
    bytes: &[u8],
    recipe: &FilmRecipe,
    max_long_edge: u32,
    options: super::RawDevelopOptions,
) -> Option<Result<DecodedRawPreviewPlane, CaptureError>> {
    if let Some(lr_res) =
        crate::pipeline::negative::try_decode_linear_raw_dng_with_recipe(bytes, recipe)
    {
        if let Err(err) = reject_bayer_demosaic_override(options, "3-channel LinearRaw DNG input") {
            return Some(Err(err));
        }
        return Some(lr_res.and_then(|mut decoded| {
            super::profile_eval::apply_profile_tables_to_decoded_linear_raw(bytes, &mut decoded);
            let src_dims = (decoded.size.width, decoded.size.height);
            let ev_gain = decoded.calibration.baseline_exposure_gain;
            let pre_ca_applied = decoded.pre_ca_applied;
            let (plane, size) = downscale_and_orient_float_plane(
                decoded.plane_rec2020,
                decoded.size,
                decoded.embedded_orientation,
                max_long_edge,
            )?;
            let dng_noise = decoded.dng_noise.map(|nm| {
                nm.with_linear_gain(ev_gain)
                    .with_area_downscale(src_dims, (size.width, size.height))
            });
            Ok(DecodedRawPreviewPlane {
                plane,
                size,
                domain: RawPreviewPlaneDomain::SceneLinearRec2020,
                dng_noise,
                pre_ca_applied,
            })
        }));
    }

    let (decoded, nm) = match try_decode_any_xtrans_mosaic(bytes, recipe)? {
        Ok(pair) => pair,
        Err(err) => return Some(Err(err)),
    };
    if let Err(err) = reject_bayer_demosaic_override(options, "6x6 Fujifilm X-Trans CFA input") {
        return Some(Err(err));
    }
    let dng_noise = Some(nm);
    match try_decode_xtrans_superpixel_preview(&decoded, recipe, dng_noise, max_long_edge) {
        Ok(Some(fast)) => return Some(Ok(fast)),
        Ok(None) => {}
        Err(err) => return Some(Err(err)),
    }
    Some(
        finish_full_res_xtrans(&decoded, recipe, dng_noise).and_then(|lr| {
            let src_dims = (lr.size.width, lr.size.height);
            let ev_gain = lr.calibration.baseline_exposure_gain;
            let pre_ca_applied = lr.pre_ca_applied;
            let (plane, size) = downscale_and_orient_float_plane(
                lr.plane_rec2020,
                lr.size,
                lr.embedded_orientation,
                max_long_edge,
            )?;
            let scaled_noise = lr.dng_noise.map(|nm| {
                nm.with_linear_gain(ev_gain)
                    .with_area_downscale(src_dims, (size.width, size.height))
            });
            Ok(DecodedRawPreviewPlane {
                plane,
                size,
                domain: RawPreviewPlaneDomain::SceneLinearRec2020,
                dng_noise: scaled_noise,
                pre_ca_applied,
            })
        }),
    )
}

/// Decodes either a 3-channel `LinearRaw` DNG or a `6×6` Fujifilm X-Trans CFA DNG into a
/// full-resolution scene-referred `Linear Rec.2020 (D65)` [`DecodedLinearRawDng`] (used by full
/// RAW export and `1:1` loupe ROI tile development).
#[must_use]
pub fn try_decode_linear_raw_or_xtrans_dng(
    bytes: &[u8],
    recipe: &FilmRecipe,
) -> Option<Result<DecodedLinearRawDng, CaptureError>> {
    try_decode_linear_raw_or_xtrans_dng_with_options(
        bytes,
        recipe,
        super::RawDevelopOptions::default(),
    )
}

/// Variant of [`try_decode_linear_raw_or_xtrans_dng`] enforcing [`super::RawDevelopOptions`]
/// so explicit 2×2 Bayer `--demosaic` overrides fail loudly on pre-demosaiced `LinearRaw` and
/// `6×6` Fujifilm X-Trans inputs instead of being silently ignored.
#[must_use]
pub fn try_decode_linear_raw_or_xtrans_dng_with_options(
    bytes: &[u8],
    recipe: &FilmRecipe,
    options: super::RawDevelopOptions,
) -> Option<Result<DecodedLinearRawDng, CaptureError>> {
    if let Some(lr_res) =
        crate::pipeline::negative::try_decode_linear_raw_dng_with_recipe(bytes, recipe)
    {
        if let Err(err) = reject_bayer_demosaic_override(options, "3-channel LinearRaw DNG input") {
            return Some(Err(err));
        }
        return Some(lr_res.map(|mut decoded| {
            super::profile_eval::apply_profile_tables_to_decoded_linear_raw(bytes, &mut decoded);
            decoded
        }));
    }
    let res = try_decode_any_xtrans_mosaic(bytes, recipe)?;
    if let Err(err) = reject_bayer_demosaic_override(options, "6x6 Fujifilm X-Trans CFA input") {
        return Some(Err(err));
    }
    Some(res.and_then(|(decoded, nm)| finish_full_res_xtrans(&decoded, recipe, Some(nm))))
}
