//! Scene-referred `Linear Rec.2020` DNG preview plane decoding (`RawPreviewPlaneDomain`,
//! `decode_raw_preview_plane`, and cross-platform unclipped-aware `2×2` Bayer superpixel preview
//! reduction with `OpcodeList3`, Stage-3 lens warp/vignette, `ProfileGainTableMap`, and
//! `ProfileHueSatMap` / `ProfileLookTable` parity).

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use wide::f32x8;

pub use super::imported_photo::{
    develop_imported_photo_bytes, develop_imported_photo_with_framing,
};
use super::{
    develop_error,
    downsample::{downsample_float_plane_to_size, downscale_and_orient_float_plane},
    linear_raw::{build_ungraded_scene_rec2020_rgb_buffer, decode_tiff_rgb32f_plane},
    profile_eval::DngProfileTables,
};
use crate::{
    capture::{
        error::CaptureError,
        finishing::fit_long_edge,
        transform::{PixelRect, PixelSize, TiffOrientation, orient_region},
    },
    color_science::OutputColorSpace,
    constants::{HLRECON_CLIP_THRESHOLD_FRAC, HLRECON_SMOOTH_ONSET_FRAC, RGB_CHANNELS},
    gpu_bayer_calibrate::demosaic_rggb_f32_gpu_or_fallback_with_noise,
    pipeline::{
        cfa::BayerCfa,
        dng_opcode::{DngGainMapOpcode, DngNoiseModel, extract_dng_tiff_metadata},
        negative::{
            SceneLinearRawPayload, extract_dng_tiff_orientation, resolve_dng_noise_model,
            transform_camera_rgb_to_linear_rec2020_in_place_simd,
        },
        raw::{
            demosaic_bayer_u16_phase_aware_f32_for_recipe, estimate_scaled_auto_ca_polynomial,
            quantize_rgb_float_plane, resolve_bayer_noise_ab_for_recipe,
            suppress_false_color_and_specular_cpu,
        },
    },
    recipe::FilmRecipe,
};

const SIMD_LANES: usize = 8;
const BAYER_SUPERPIXEL_BLOCK: usize = 2;
const BAYER_SUPERPIXEL_CENTER_OFFSET: usize = 0;
const BAYER_SUPERPIXEL_MIN_PREVIEW_DOWNSAMPLE_RATIO: f64 = 2.5;
const SUPERPIXEL_HALF_WEIGHT: f32 = 0.5;
const SMOOTH_ONSET_SPAN_FRAC: f32 = 1.0 - HLRECON_SMOOTH_ONSET_FRAC;
const SMOOTH_SPAN_EPS: f32 = 1.0e-6;
const SMOOTHSTEP_A: f32 = 3.0;
const SMOOTHSTEP_B: f32 = 2.0;

/// Radiometric domain of a cached RAW/DNG float preview plane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawPreviewPlaneDomain {
    /// Unbounded scene-referred `Linear Rec.2020 (D65)` (`is_raw = 1`, calibrated camera DNGs & `LinearRaw`).
    SceneLinearRec2020,
    /// Display-referred `[0.0, 1.0]` `sRGB` (`is_raw = 0`, uncalibrated `export_dng` & 32f TIFF fallback).
    DisplaySrgb,
}

/// Upright downscaled RAW/DNG preview plane tagged with its radiometric domain and sensor noise model.
#[derive(Debug, Clone)]
pub struct DecodedRawPreviewPlane {
    pub plane: Vec<[f32; RGB_CHANNELS]>,
    pub size: PixelSize,
    pub domain: RawPreviewPlaneDomain,
    pub dng_noise: Option<DngNoiseModel>,
    pub pre_ca_applied: bool,
}

/// Renders a baseline neutral 8-bit `sRGB` buffer for the sidecar `ungraded` thumbnail of a cached
/// RAW preview plane without mutating `plane` (applying neutral `AgX -> sRGB` when `domain` is
/// [`RawPreviewPlaneDomain::SceneLinearRec2020`]).
#[must_use]
pub fn render_ungraded_raw_preview_rgb(
    plane: &[[f32; RGB_CHANNELS]],
    size: PixelSize,
    domain: RawPreviewPlaneDomain,
) -> Vec<u8> {
    match domain {
        RawPreviewPlaneDomain::SceneLinearRec2020 => {
            build_ungraded_scene_rec2020_rgb_buffer(plane, size, OutputColorSpace::Srgb).pixels
        }
        RawPreviewPlaneDomain::DisplaySrgb => quantize_rgb_float_plane(plane),
    }
}

#[inline]
fn smoothstep01(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (SMOOTHSTEP_A - SMOOTHSTEP_B * t)
}

#[inline]
fn map_bayer_quad_channels([c00, c01, c10, c11]: [f32; 4], cfa: BayerCfa) -> (f32, f32, f32, f32) {
    match cfa {
        BayerCfa::Rggb => (c00, c01, c10, c11),
        BayerCfa::Bggr => (c11, c01, c10, c00),
        BayerCfa::Grbg => (c01, c00, c11, c10),
        BayerCfa::Gbrg => (c10, c00, c11, c01),
    }
}

#[inline]
fn eval_bayer_superpixel_quad(
    (red, g1, g2, blue): (f32, f32, f32, f32),
    taus: [f32; RGB_CHANNELS],
    onsets: [f32; RGB_CHANNELS],
) -> [f32; RGB_CHANNELS] {
    let g1_clipped = g1 >= taus[1];
    let g2_clipped = g2 >= taus[1];
    let mut green = if g1_clipped && !g2_clipped {
        g2
    } else if g2_clipped && !g1_clipped {
        g1
    } else {
        f32::midpoint(g1, g2)
    };
    let g_peak = g1.max(g2);
    let mut rgb = [red, green, blue];
    if g_peak < onsets[1] && red < onsets[0] && blue < onsets[2] {
        return rgb;
    }

    let min_rb = red.min(blue);
    if g_peak >= onsets[1] && green < min_rb {
        let t = smoothstep01(
            (g_peak - onsets[1]) / (SMOOTH_ONSET_SPAN_FRAC * taus[1]).max(SMOOTH_SPAN_EPS),
        );
        green += (min_rb - green) * t;
        rgb[1] = green;
    }

    let orig = rgb;
    let peaks = [red, g_peak, blue];
    for ch in 0..RGB_CHANNELS {
        if peaks[ch] > onsets[ch] && (ch != 1 || g1_clipped && g2_clipped) {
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
    rgb
}

fn fill_bayer_superpixel_row(
    r0: &[f32],
    r1: &[f32],
    cfa: BayerCfa,
    taus: [f32; RGB_CHANNELS],
    onsets: [f32; RGB_CHANNELS],
    dst_row: &mut [[f32; RGB_CHANNELS]],
) {
    let half_w = dst_row.len();
    let simd_chunks = half_w / SIMD_LANES;
    for chunk_idx in 0..simd_chunks {
        let base_hx = chunk_idx * SIMD_LANES;
        let mut r_arr = [0.0_f32; SIMD_LANES];
        let mut g1_arr = [0.0_f32; SIMD_LANES];
        let mut g2_arr = [0.0_f32; SIMD_LANES];
        let mut b_arr = [0.0_f32; SIMD_LANES];
        let mut all_unclipped = true;
        for lane in 0..SIMD_LANES {
            let hx = base_hx + lane;
            let (red, g1, g2, blue) = map_bayer_quad_channels(
                [r0[hx * 2], r0[hx * 2 + 1], r1[hx * 2], r1[hx * 2 + 1]],
                cfa,
            );
            r_arr[lane] = red;
            g1_arr[lane] = g1;
            g2_arr[lane] = g2;
            b_arr[lane] = blue;
            all_unclipped &= g1.max(g2) < onsets[1] && red < onsets[0] && blue < onsets[2];
        }
        if all_unclipped {
            let g_avg = (f32x8::splat(SUPERPIXEL_HALF_WEIGHT)
                * (f32x8::from(g1_arr) + f32x8::from(g2_arr)))
            .to_array();
            for lane in 0..SIMD_LANES {
                dst_row[base_hx + lane] = [r_arr[lane], g_avg[lane], b_arr[lane]];
            }
        } else {
            for lane in 0..SIMD_LANES {
                dst_row[base_hx + lane] = eval_bayer_superpixel_quad(
                    (r_arr[lane], g1_arr[lane], g2_arr[lane], b_arr[lane]),
                    taus,
                    onsets,
                );
            }
        }
    }
    for (hx, slot) in dst_row
        .iter_mut()
        .enumerate()
        .skip(simd_chunks * SIMD_LANES)
    {
        let quad = map_bayer_quad_channels(
            [r0[hx * 2], r0[hx * 2 + 1], r1[hx * 2], r1[hx * 2 + 1]],
            cfa,
        );
        *slot = eval_bayer_superpixel_quad(quad, taus, onsets);
    }
}

/// Extracts a half-resolution `(width / 2) × (height / 2)` 3-channel RGB float plane directly
/// from `2×2` Bayer superpixels (`Rggb`, `Bggr`, `Grbg`, `Gbrg`) without highlight or false-color
/// post-filtering.
#[cfg(test)]
#[must_use]
pub(crate) fn extract_bayer_2x2_superpixel_rgb_f32(
    cfa_f32: &[f32],
    size: PixelSize,
    cfa: BayerCfa,
) -> Option<(Vec<[f32; RGB_CHANNELS]>, PixelSize)> {
    let full_w = size.width as usize;
    let full_h = size.height as usize;
    let half_w = full_w / BAYER_SUPERPIXEL_BLOCK;
    let half_h = full_h / BAYER_SUPERPIXEL_BLOCK;
    if half_w == 0 || half_h == 0 || cfa_f32.len() < full_w.saturating_mul(full_h) {
        return None;
    }
    let mut out = Vec::with_capacity(half_w * half_h);
    for hy in 0..half_h {
        let r0 = &cfa_f32[(hy * 2) * full_w..(hy * 2) * full_w + half_w * 2];
        let r1 = &cfa_f32[(hy * 2 + 1) * full_w..(hy * 2 + 1) * full_w + half_w * 2];
        for hx in 0..half_w {
            let (red, g1, g2, blue) = map_bayer_quad_channels(
                [r0[hx * 2], r0[hx * 2 + 1], r1[hx * 2], r1[hx * 2 + 1]],
                cfa,
            );
            out.push([red, f32::midpoint(g1, g2), blue]);
        }
    }
    let (Ok(out_width), Ok(out_height)) = (u32::try_from(half_w), u32::try_from(half_h)) else {
        return None;
    };
    let half_size = PixelSize {
        width: out_width,
        height: out_height,
    };
    Some((out, half_size))
}

/// Extracts an unclipped-aware `(width / 2) × (height / 2)` 3-channel RGB float plane from `2×2`
/// Bayer superpixels (`wide::f32x8` + Rayon accelerated), taking the unclipped green when one
/// green subpixel clips (`>= clip_threshold`), lifting magenta-clipped neutral highlights, and
/// running edge-aware `3×3` false-color / specular suppression.
#[must_use]
pub(crate) fn extract_bayer_2x2_superpixel_unclipped_rgb_f32(
    cfa_f32: &[f32],
    size: PixelSize,
    cfa: BayerCfa,
    wb_gains: [f32; RGB_CHANNELS],
    recipe: &FilmRecipe,
    dng_noise: Option<DngNoiseModel>,
) -> Option<(Vec<[f32; RGB_CHANNELS]>, PixelSize)> {
    let full_w = size.width as usize;
    let full_h = size.height as usize;
    let half_w = full_w / BAYER_SUPERPIXEL_BLOCK;
    let half_h = full_h / BAYER_SUPERPIXEL_BLOCK;
    if half_w == 0 || half_h == 0 || cfa_f32.len() < full_w.saturating_mul(full_h) {
        return None;
    }
    let taus = wb_gains.map(|w| HLRECON_CLIP_THRESHOLD_FRAC * w.max(SMOOTH_SPAN_EPS));
    let onsets = taus.map(|t| HLRECON_SMOOTH_ONSET_FRAC * t);
    let mut out = vec![[0.0_f32; RGB_CHANNELS]; half_w * half_h];
    let fill_one = |(hy, dst_row): (usize, &mut [[f32; RGB_CHANNELS]])| {
        let r0 = &cfa_f32[(hy * 2) * full_w..(hy * 2) * full_w + half_w * 2];
        let r1 = &cfa_f32[(hy * 2 + 1) * full_w..(hy * 2 + 1) * full_w + half_w * 2];
        fill_bayer_superpixel_row(r0, r1, cfa, taus, onsets, dst_row);
    };
    #[cfg(not(target_arch = "wasm32"))]
    out.par_chunks_exact_mut(half_w)
        .enumerate()
        .for_each(fill_one);
    #[cfg(target_arch = "wasm32")]
    out.chunks_exact_mut(half_w).enumerate().for_each(fill_one);

    let (Ok(out_width), Ok(out_height)) = (u32::try_from(half_w), u32::try_from(half_h)) else {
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

/// Evaluates post-demosaic `OpcodeList3` `GainMap`s directly at superpixel (`2×2` or `3×3`)
/// full-sensor coordinates.
pub(super) fn apply_superpixel_opcode_list3(
    opcodes: &[DngGainMapOpcode],
    full_size: PixelSize,
    super_size: PixelSize,
    (block_step, center_off): (usize, usize),
    rgb_plane: &mut [[f32; RGB_CHANNELS]],
) {
    if opcodes.is_empty() || block_step == 0 {
        return;
    }
    let full_h = full_size.height as usize;
    let full_w = full_size.width as usize;
    let sw = super_size.width as usize;
    let sh = super_size.height as usize;
    for sy in 0..sh {
        let full_row = (sy * block_step + center_off).min(full_h.saturating_sub(1));
        for gm in opcodes {
            if gm.map_planes == 0 {
                continue;
            }
            let row_pitch = gm.row_pitch.max(1);
            let col_pitch = gm.col_pitch.max(1);
            if full_row < gm.top
                || full_row >= gm.bottom.min(full_h)
                || !(full_row - gm.top).is_multiple_of(row_pitch)
            {
                continue;
            }
            let plane_end = (gm.plane + gm.planes).min(RGB_CHANNELS);
            for sx in 0..sw {
                let full_col = (sx * block_step + center_off).min(full_w.saturating_sub(1));
                if full_col < gm.left
                    || full_col >= gm.right.min(full_w)
                    || !(full_col - gm.left).is_multiple_of(col_pitch)
                {
                    continue;
                }
                let px = &mut rgb_plane[sy * sw + sx];
                for (c, val) in px.iter_mut().enumerate().take(plane_end).skip(gm.plane) {
                    let mp = (c - gm.plane).min(gm.map_planes.saturating_sub(1));
                    *val *= gm.sample_gain_for_plane(full_row, full_col, full_h, full_w, mp);
                }
            }
        }
    }
}

fn apply_half_res_opcode_list3(
    opcodes: &[DngGainMapOpcode],
    full_size: PixelSize,
    half_size: PixelSize,
    rgb_plane: &mut [[f32; RGB_CHANNELS]],
) {
    apply_superpixel_opcode_list3(
        opcodes,
        full_size,
        half_size,
        (BAYER_SUPERPIXEL_BLOCK, BAYER_SUPERPIXEL_CENTER_OFFSET),
        rgb_plane,
    );
}

fn apply_camera_rgb_calibration_and_profiles(
    raw_bytes: &[u8],
    sl: &SceneLinearRawPayload,
    plane_size: PixelSize,
    tables: &DngProfileTables,
    cam_rgb: &mut [[f32; RGB_CHANNELS]],
) {
    let inspect_dng_meta = tables.has_color_tables() || dng_io::is_true_adobe_dng(raw_bytes);
    if inspect_dng_meta {
        let meta = extract_dng_tiff_metadata(raw_bytes);
        if let Some(ref gtm) = meta.profile_gain_table_map {
            gtm.apply_to_camera_rgb_in_place(
                plane_size.width as usize,
                plane_size.height as usize,
                &sl.calibration.cam_to_xyz_d50,
                sl.calibration.baseline_exposure_gain,
                cam_rgb,
            );
        }
        if tables.has_color_tables() {
            super::profile_eval::apply_dng_profile_tables_to_camera_rgb(
                cam_rgb,
                &sl.calibration,
                &meta.calibration_input,
                tables,
            );
            return;
        }
    }
    transform_camera_rgb_to_linear_rec2020_in_place_simd(
        cam_rgb,
        &sl.calibration.cam_to_rec2020_d65,
        sl.calibration.baseline_exposure_gain,
    );
    dng_io::guard_out_of_locus_rec2020_in_place_simd(cam_rgb);
}

fn try_decode_bayer_superpixel_preview_plane(
    raw_bytes: &[u8],
    mosaic: &crate::pipeline::negative::RawMosaic,
    sl: &std::sync::Arc<SceneLinearRawPayload>,
    tables: &DngProfileTables,
    embedded_orientation: TiffOrientation,
    preview_demosaic_recipe: &FilmRecipe,
    max_long_edge: u32,
) -> Result<Option<DecodedRawPreviewPlane>, CaptureError> {
    if preview_demosaic_recipe.capture_sharpening > 0.0
        || preview_demosaic_recipe.chromatic_aberration_amount > 0.0
        || sl.calibration.stage3_lens.trim_bounds().is_some()
        || crate::pipeline::negative::has_custom_raw_sensor_calibration(preview_demosaic_recipe)
        || !preview_demosaic_recipe.highlight_reconstruct.is_default()
    {
        return Ok(None);
    }
    let dst_stored = fit_long_edge(mosaic.size, max_long_edge);
    if max_long_edge == 0 || dst_stored.is_empty() || dst_stored == mosaic.size {
        return Ok(None);
    }
    let long_edge = mosaic.size.width.max(mosaic.size.height);
    if f64::from(long_edge) / f64::from(max_long_edge)
        < BAYER_SUPERPIXEL_MIN_PREVIEW_DOWNSAMPLE_RATIO
    {
        return Ok(None);
    }
    let Some((mut half_rgb, half_size)) = extract_bayer_2x2_superpixel_unclipped_rgb_f32(
        &sl.cfa_f32,
        mosaic.size,
        mosaic.cfa,
        sl.calibration.wb_gains,
        preview_demosaic_recipe,
        mosaic.dng_noise,
    ) else {
        return Ok(None);
    };
    if half_size.width < dst_stored.width || half_size.height < dst_stored.height {
        return Ok(None);
    }
    apply_superpixel_opcode_list3(
        &sl.opcode_list_3,
        mosaic.size,
        half_size,
        (BAYER_SUPERPIXEL_BLOCK, BAYER_SUPERPIXEL_CENTER_OFFSET),
        &mut half_rgb,
    );
    SceneLinearRawPayload::apply_stage3_lens_with_policy(
        sl,
        half_size.width as usize,
        half_size.height as usize,
        &mut half_rgb,
        preview_demosaic_recipe.lens_correction.is_auto(),
    );
    apply_camera_rgb_calibration_and_profiles(raw_bytes, sl, half_size, tables, &mut half_rgb);
    let downscaled = downsample_float_plane_to_size(&half_rgb, half_size, dst_stored)?;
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
    let dng_noise = mosaic.dng_noise.map(|nm| {
        nm.with_linear_gain(sl.calibration.baseline_exposure_gain)
            .with_area_downscale(
                (mosaic.size.width, mosaic.size.height),
                (size.width, size.height),
            )
    });
    Ok(Some(DecodedRawPreviewPlane {
        plane,
        size,
        domain: RawPreviewPlaneDomain::SceneLinearRec2020,
        dng_noise,
        pre_ca_applied: false,
    }))
}

fn apply_preview_trim_bounds(
    cam_rgb: Vec<[f32; RGB_CHANNELS]>,
    full_size: PixelSize,
    demosaic_size: PixelSize,
    trim: Option<dng_io::DngTrimBoundsOpcode>,
) -> (Vec<[f32; RGB_CHANNELS]>, PixelSize) {
    let Some(t) = trim else {
        return (cam_rgb, demosaic_size);
    };
    let eff_trim = if demosaic_size == full_size {
        t
    } else {
        dng_io::DngTrimBoundsOpcode {
            top: t.top / 2,
            left: t.left / 2,
            bottom: (t.bottom / 2).max((t.top / 2).saturating_add(1)),
            right: (t.right / 2).max((t.left / 2).saturating_add(1)),
        }
    };
    if let Some((trimmed, tw, th, _, _)) = dng_io::apply_trim_bounds_rgb_f32(
        &cam_rgb,
        (demosaic_size.width as usize, demosaic_size.height as usize),
        &eff_trim,
    ) {
        (
            trimmed,
            PixelSize {
                width: u32::try_from(tw).unwrap_or(demosaic_size.width),
                height: u32::try_from(th).unwrap_or(demosaic_size.height),
            },
        )
    } else {
        (cam_rgb, demosaic_size)
    }
}

fn decode_scene_linear_mosaic_preview_plane(
    raw_bytes: &[u8],
    mosaic: &crate::pipeline::negative::RawMosaic,
    sl: &std::sync::Arc<SceneLinearRawPayload>,
    embedded_orientation: TiffOrientation,
    preview_demosaic_recipe: &FilmRecipe,
    (max_long_edge, options): (u32, super::RawDevelopOptions),
) -> Result<DecodedRawPreviewPlane, CaptureError> {
    let tables = super::profile_eval::extract_and_log_dng_profile_tables(raw_bytes);
    if options.non_default_bayer_demosaic().is_none()
        && let Some(fast) = try_decode_bayer_superpixel_preview_plane(
            raw_bytes,
            mosaic,
            sl,
            &tables,
            embedded_orientation,
            preview_demosaic_recipe,
            max_long_edge,
        )?
    {
        return Ok(fast);
    }
    let ca_poly = estimate_scaled_auto_ca_polynomial(
        &sl.cfa_f32,
        mosaic.size.width,
        mosaic.size.height,
        mosaic.cfa,
        preview_demosaic_recipe.effective_raw_auto_ca_amount(),
    );
    let pre_ca_applied = ca_poly.is_some();
    let (mut cam_rgb, demosaic_size) =
        super::linear_raw::demosaic_rggb_scene_linear_with_options_gpu_or_cpu(
            &sl.cfa_f32,
            (mosaic.size.width, mosaic.size.height),
            mosaic.cfa,
            preview_demosaic_recipe,
            mosaic.dng_noise,
            ca_poly,
            options,
        )?;
    if demosaic_size == mosaic.size {
        SceneLinearRawPayload::apply_post_demosaic_opcodes_with_policy(
            sl,
            mosaic.size.width as usize,
            mosaic.size.height as usize,
            &mut cam_rgb,
            preview_demosaic_recipe.lens_correction.is_auto(),
        );
    } else {
        apply_half_res_opcode_list3(&sl.opcode_list_3, mosaic.size, demosaic_size, &mut cam_rgb);
        SceneLinearRawPayload::apply_stage3_lens_with_policy(
            sl,
            demosaic_size.width as usize,
            demosaic_size.height as usize,
            &mut cam_rgb,
            preview_demosaic_recipe.lens_correction.is_auto(),
        );
    }
    apply_camera_rgb_calibration_and_profiles(raw_bytes, sl, demosaic_size, &tables, &mut cam_rgb);
    let (cam_rgb, active_size) = apply_preview_trim_bounds(
        cam_rgb,
        mosaic.size,
        demosaic_size,
        sl.calibration.stage3_lens.trim_bounds(),
    );
    let (plane, size) = downscale_and_orient_float_plane(
        cam_rgb,
        active_size,
        embedded_orientation,
        max_long_edge,
    )?;
    let noise_src_dims = if demosaic_size == mosaic.size {
        (active_size.width, active_size.height)
    } else {
        (mosaic.size.width, mosaic.size.height)
    };
    let dng_noise = mosaic.dng_noise.map(|nm| {
        nm.with_linear_gain(sl.calibration.baseline_exposure_gain)
            .with_area_downscale(noise_src_dims, (size.width, size.height))
    });
    Ok(DecodedRawPreviewPlane {
        plane,
        size,
        domain: RawPreviewPlaneDomain::SceneLinearRec2020,
        dng_noise,
        pre_ca_applied,
    })
}

fn decode_mosaic_preview_plane(
    raw_bytes: &[u8],
    mosaic: &crate::pipeline::negative::RawMosaic,
    embedded_orientation: TiffOrientation,
    recipe: &FilmRecipe,
    (max_long_edge, options): (u32, super::RawDevelopOptions),
) -> Result<DecodedRawPreviewPlane, CaptureError> {
    let preview_demosaic_recipe = FilmRecipe {
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        sharpening: 0.0,
        ..recipe.clone()
    };
    if let Some(ref sl) = mosaic.scene_linear {
        return decode_scene_linear_mosaic_preview_plane(
            raw_bytes,
            mosaic,
            sl,
            embedded_orientation,
            &preview_demosaic_recipe,
            (max_long_edge, options),
        );
    }
    if let Some(method) = options.non_default_bayer_demosaic() {
        return Err(CaptureError::new(
            crate::capture::error::CaptureErrorKind::UnsupportedFormat,
            format!(
                "--demosaic {} requires a calibrated scene-linear Bayer RAW/DNG negative",
                super::RawDevelopOptions::demosaic_flag_name(method)
            ),
        ));
    }
    let (demosaiced_f32, src_size, orient) = if let Ok(aligned) = mosaic.align_to_rggb() {
        let size = aligned.aligned_size;
        let plane = demosaic_rggb_f32_gpu_or_fallback_with_noise(
            &aligned.samples_le,
            size.width,
            size.height,
            &preview_demosaic_recipe,
            aligned.dng_noise,
        )
        .map_err(|err| develop_error(&err))?;
        (
            plane,
            size,
            aligned.alignment.inverse().then(embedded_orientation),
        )
    } else {
        let raw_le = mosaic.to_le_bytes();
        let plane = demosaic_bayer_u16_phase_aware_f32_for_recipe(
            &raw_le,
            mosaic.size.width,
            mosaic.size.height,
            mosaic.cfa,
            &preview_demosaic_recipe,
            mosaic.dng_noise,
        )
        .map_err(|err| develop_error(&err))?;
        (plane, mosaic.size, embedded_orientation)
    };
    let (plane, size) =
        downscale_and_orient_float_plane(demosaiced_f32, src_size, orient, max_long_edge)?;
    let dng_noise = mosaic.dng_noise.map(|nm| {
        nm.with_area_downscale((src_size.width, src_size.height), (size.width, size.height))
    });
    Ok(DecodedRawPreviewPlane {
        plane,
        size,
        domain: RawPreviewPlaneDomain::DisplaySrgb,
        dng_noise,
        pre_ca_applied: false,
    })
}

fn resolve_mosaic_preview_noise(
    bytes: &[u8],
    mosaic: &crate::pipeline::negative::RawMosaic,
    fallback_iso: u32,
) -> DngNoiseModel {
    super::profile_eval::resolve_bayer_mosaic_noise_model(bytes, mosaic, fallback_iso)
}

/// Decodes and demosaics a RAW/DNG byte buffer into an upright `<= max_long_edge` float plane
/// preserving unbounded scene-referred `Linear Rec.2020` on calibrated camera & `LinearRaw` DNGs.
///
/// # Errors
///
/// Returns [`CaptureError`] if decoding or demosaicing fails.
pub fn decode_raw_preview_plane(
    bytes: &[u8],
    recipe: &FilmRecipe,
    max_long_edge: u32,
) -> Result<DecodedRawPreviewPlane, CaptureError> {
    decode_raw_preview_plane_with_options(
        bytes,
        recipe,
        max_long_edge,
        super::RawDevelopOptions::default(),
    )
}

/// Variant of [`decode_raw_preview_plane`] honoring explicit [`super::RawDevelopOptions`]
/// (`--demosaic`) across the full scene-linear Stage-3 / profile-table pipeline and rejecting
/// unsupported non-Bayer inputs loudly.
///
/// # Errors
///
/// Returns [`CaptureError`] if decoding, `--demosaic` validation, or demosaicing fails.
pub fn decode_raw_preview_plane_with_options(
    bytes: &[u8],
    recipe: &FilmRecipe,
    max_long_edge: u32,
    options: super::RawDevelopOptions,
) -> Result<DecodedRawPreviewPlane, CaptureError> {
    let embedded_orientation = extract_dng_tiff_orientation(bytes);
    let undenoised_recipe = FilmRecipe {
        denoise_chroma: 0.0,
        denoise_luma: 0.0,
        ..recipe.clone()
    };
    if let Some(lr_res) =
        super::xtrans_dispatch::try_decode_linear_raw_or_xtrans_preview_dng_with_options(
            bytes,
            &undenoised_recipe,
            max_long_edge,
            options,
        )
    {
        return lr_res;
    }
    match crate::pipeline::negative::decode_and_normalize_mosaic_with_recipe(
        bytes,
        &undenoised_recipe,
    ) {
        Ok(mosaic) => {
            let dng_noise = Some(resolve_mosaic_preview_noise(bytes, &mosaic, recipe.iso));
            let tagged_mosaic = mosaic.with_dng_noise(dng_noise);
            decode_mosaic_preview_plane(
                bytes,
                &tagged_mosaic,
                embedded_orientation,
                recipe,
                (max_long_edge, options),
            )
        }
        Err(raw_err) => {
            if let Some(method) = options.demosaic_method {
                return Err(CaptureError::new(
                    crate::capture::error::CaptureErrorKind::UnsupportedFormat,
                    format!(
                        "--demosaic {} cannot be applied to non-Bayer input ({raw_err})",
                        super::RawDevelopOptions::demosaic_flag_name(method)
                    ),
                ));
            }
            let raw_noise = resolve_dng_noise_model(bytes, recipe.iso);
            let (float_plane, size) = decode_tiff_rgb32f_plane(bytes, &raw_err)?;
            let (plane, out_size) = downscale_and_orient_float_plane(
                float_plane,
                size,
                embedded_orientation,
                max_long_edge,
            )?;
            let dng_noise =
                Some(raw_noise.with_area_downscale(
                    (size.width, size.height),
                    (out_size.width, out_size.height),
                ));
            Ok(DecodedRawPreviewPlane {
                plane,
                size: out_size,
                domain: RawPreviewPlaneDomain::DisplaySrgb,
                dng_noise,
                pre_ca_applied: false,
            })
        }
    }
}

/// Decodes and demosaics a RAW/DNG byte buffer into an upright 32-bit float RGB plane
/// downscaled to at most `max_long_edge` pixels for interactive Film Lab slider scrubbing.
///
/// # Errors
///
/// Returns [`CaptureError`] if decoding or demosaicing fails.
pub fn decode_raw_preview_float_plane(
    bytes: &[u8],
    recipe: &FilmRecipe,
    max_long_edge: u32,
) -> Result<(Vec<[f32; RGB_CHANNELS]>, PixelSize), CaptureError> {
    decode_raw_preview_plane(bytes, recipe, max_long_edge).map(|d| (d.plane, d.size))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::{
        cfa::BayerCfa, dng_opcode::DngGainMapOpcode, negative::decode_and_normalize_mosaic,
    };

    const TEST_CFA_WIDTH: u32 = 4;
    const TEST_CFA_HEIGHT: u32 = 2;
    const TEST_HALF_WIDTH: u32 = 2;
    const TEST_HALF_HEIGHT: u32 = 1;
    const TEST_ODD_DIM: u32 = 1;
    const SUPERPIXEL_TOLERANCE: f32 = 1e-6;
    const SAMPLE_C00_A: f32 = 0.10;
    const SAMPLE_C01_A: f32 = 0.20;
    const SAMPLE_C10_A: f32 = 0.30;
    const SAMPLE_C11_A: f32 = 0.40;
    const SAMPLE_MEAN_DIAG_A: f32 = 0.25;
    const SAMPLE_C00_B: f32 = 0.50;
    const SAMPLE_C01_B: f32 = 0.60;
    const SAMPLE_C10_B: f32 = 0.70;
    const SAMPLE_C11_B: f32 = 0.80;
    const SAMPLE_MEAN_OFF_B: f32 = 0.65;
    const OPCODE_UNIFORM_GAIN: f32 = 1.5;

    #[test]
    fn extract_bayer_2x2_superpixel_maps_all_four_cfa_layouts() {
        let size = PixelSize {
            width: TEST_CFA_WIDTH,
            height: TEST_CFA_HEIGHT,
        };
        let cfa_plane = vec![
            SAMPLE_C00_A,
            SAMPLE_C01_A,
            SAMPLE_C00_B,
            SAMPLE_C01_B,
            SAMPLE_C10_A,
            SAMPLE_C11_A,
            SAMPLE_C10_B,
            SAMPLE_C11_B,
        ];
        let (rggb, half) =
            extract_bayer_2x2_superpixel_rgb_f32(&cfa_plane, size, BayerCfa::Rggb).unwrap();
        assert_eq!(
            half,
            PixelSize {
                width: TEST_HALF_WIDTH,
                height: TEST_HALF_HEIGHT,
            }
        );
        assert!((rggb[0][0] - SAMPLE_C00_A).abs() < SUPERPIXEL_TOLERANCE);
        assert!((rggb[0][1] - SAMPLE_MEAN_DIAG_A).abs() < SUPERPIXEL_TOLERANCE);
        assert!((rggb[0][2] - SAMPLE_C11_A).abs() < SUPERPIXEL_TOLERANCE);
        assert!((rggb[1][0] - SAMPLE_C00_B).abs() < SUPERPIXEL_TOLERANCE);
        assert!((rggb[1][1] - SAMPLE_MEAN_OFF_B).abs() < SUPERPIXEL_TOLERANCE);
        assert!((rggb[1][2] - SAMPLE_C11_B).abs() < SUPERPIXEL_TOLERANCE);

        let (bggr, _) =
            extract_bayer_2x2_superpixel_rgb_f32(&cfa_plane, size, BayerCfa::Bggr).unwrap();
        assert!((bggr[0][0] - SAMPLE_C11_A).abs() < SUPERPIXEL_TOLERANCE);
        assert!((bggr[0][1] - SAMPLE_MEAN_DIAG_A).abs() < SUPERPIXEL_TOLERANCE);
        assert!((bggr[0][2] - SAMPLE_C00_A).abs() < SUPERPIXEL_TOLERANCE);

        let (grbg, _) =
            extract_bayer_2x2_superpixel_rgb_f32(&cfa_plane, size, BayerCfa::Grbg).unwrap();
        assert!((grbg[0][0] - SAMPLE_C01_A).abs() < SUPERPIXEL_TOLERANCE);
        assert!((grbg[0][1] - SAMPLE_MEAN_DIAG_A).abs() < SUPERPIXEL_TOLERANCE);
        assert!((grbg[0][2] - SAMPLE_C10_A).abs() < SUPERPIXEL_TOLERANCE);

        let (gbrg, _) =
            extract_bayer_2x2_superpixel_rgb_f32(&cfa_plane, size, BayerCfa::Gbrg).unwrap();
        assert!((gbrg[0][0] - SAMPLE_C10_A).abs() < SUPERPIXEL_TOLERANCE);
        assert!((gbrg[0][1] - SAMPLE_MEAN_DIAG_A).abs() < SUPERPIXEL_TOLERANCE);
        assert!((gbrg[0][2] - SAMPLE_C01_A).abs() < SUPERPIXEL_TOLERANCE);

        assert!(
            extract_bayer_2x2_superpixel_rgb_f32(
                &[SAMPLE_C00_A],
                PixelSize {
                    width: TEST_ODD_DIM,
                    height: TEST_ODD_DIM,
                },
                BayerCfa::Rggb,
            )
            .is_none()
        );
    }

    #[test]
    fn half_res_opcode_list3_scales_rgb_and_ignores_degenerate_zero_planes() {
        let full_size = PixelSize {
            width: TEST_CFA_WIDTH,
            height: TEST_CFA_HEIGHT,
        };
        let half_size = PixelSize {
            width: TEST_HALF_WIDTH,
            height: TEST_HALF_HEIGHT,
        };
        let mut plane = vec![[1.0_f32, 0.5_f32, 0.25_f32]; 2];
        let valid_gm = DngGainMapOpcode {
            top: 0,
            left: 0,
            bottom: TEST_CFA_HEIGHT as usize,
            right: TEST_CFA_WIDTH as usize,
            plane: 0,
            planes: RGB_CHANNELS,
            row_pitch: 1,
            col_pitch: 1,
            points_v: 1,
            points_h: 1,
            map_spacing_v: 1.0,
            map_spacing_h: 1.0,
            map_origin_v: 0.0,
            map_origin_h: 0.0,
            map_planes: 1,
            gains: vec![OPCODE_UNIFORM_GAIN],
        };
        let mut degenerate_gm = valid_gm.clone();
        degenerate_gm.map_planes = 0;

        apply_half_res_opcode_list3(&[degenerate_gm, valid_gm], full_size, half_size, &mut plane);
        assert!((plane[0][0] - OPCODE_UNIFORM_GAIN).abs() < SUPERPIXEL_TOLERANCE);
        assert!((plane[0][1] - 0.5 * OPCODE_UNIFORM_GAIN).abs() < SUPERPIXEL_TOLERANCE);
    }

    #[test]
    fn bayer_superpixel_fast_path_respects_ratio_sharpening_ca_and_unclipped_green() {
        use crate::{
            constants::CHROMATIC_ABERRATION_MAX,
            pipeline::dng::{SensorDngMetadata, Srational, Urational, write_mosaic_dng},
        };

        const SRC_W: u32 = 12;
        const SRC_H: u32 = 12;
        const MAX_EDGE_FAST: u32 = 4;
        const MAX_EDGE_BELOW_RATIO: u32 = 6;
        const MIDGREY_SAMPLE_LE: [u8; 2] = 16_384_u16.to_le_bytes();
        const UNCLIP_G: f32 = 0.62;
        const CLIP_G: f32 = 1.00;
        const NEUTRAL_RB: f32 = 0.62;

        let src_size = PixelSize {
            width: SRC_W,
            height: SRC_H,
        };
        let raw_bytes: Vec<u8> = MIDGREY_SAMPLE_LE
            .into_iter()
            .cycle()
            .take((SRC_W * SRC_H * 2) as usize)
            .collect();
        let identity_cm = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0].map(Srational::from_f32);
        let meta = SensorDngMetadata {
            color_matrix_1: Some(identity_cm),
            as_shot_neutral: Some([Urational::from_f32(1.0); RGB_CHANNELS]),
            ..SensorDngMetadata::default()
        };
        let mut dng = Vec::new();
        write_mosaic_dng(&mut dng, &raw_bytes, src_size, &meta).unwrap();
        let mosaic = decode_and_normalize_mosaic(&dng).unwrap();
        let sl = mosaic.scene_linear.as_ref().unwrap();
        let tables = super::super::profile_eval::extract_and_log_dng_profile_tables(&dng);

        let default_recipe = FilmRecipe::default();
        let fast = try_decode_bayer_superpixel_preview_plane(
            &dng,
            &mosaic,
            sl,
            &tables,
            TiffOrientation::TopLeft,
            &default_recipe,
            MAX_EDGE_FAST,
        )
        .unwrap();
        assert!(fast.is_some());

        assert!(
            try_decode_bayer_superpixel_preview_plane(
                &dng,
                &mosaic,
                sl,
                &tables,
                TiffOrientation::TopLeft,
                &default_recipe,
                MAX_EDGE_BELOW_RATIO,
            )
            .unwrap()
            .is_none()
        );

        let sharp_recipe = FilmRecipe {
            capture_sharpening: 1.0,
            ..FilmRecipe::default()
        };
        assert!(
            try_decode_bayer_superpixel_preview_plane(
                &dng,
                &mosaic,
                sl,
                &tables,
                TiffOrientation::TopLeft,
                &sharp_recipe,
                MAX_EDGE_FAST,
            )
            .unwrap()
            .is_none()
        );

        let ca_recipe = FilmRecipe {
            chromatic_aberration_amount: CHROMATIC_ABERRATION_MAX,
            ..FilmRecipe::default()
        };
        assert!(
            try_decode_bayer_superpixel_preview_plane(
                &dng,
                &mosaic,
                sl,
                &tables,
                TiffOrientation::TopLeft,
                &ca_recipe,
                MAX_EDGE_FAST,
            )
            .unwrap()
            .is_none()
        );

        let taus = [HLRECON_CLIP_THRESHOLD_FRAC; RGB_CHANNELS];
        let onsets = taus.map(|t| HLRECON_SMOOTH_ONSET_FRAC * t);
        let quad_rgb =
            eval_bayer_superpixel_quad((NEUTRAL_RB, CLIP_G, UNCLIP_G, NEUTRAL_RB), taus, onsets);
        assert!((quad_rgb[1] - UNCLIP_G).abs() < SUPERPIXEL_TOLERANCE);
    }

    #[test]
    fn bayer_superpixel_accepts_exact_2_5x_long_edge_boundary() {
        use crate::pipeline::dng::{SensorDngMetadata, Srational, Urational, write_mosaic_dng};

        const MIDGREY_SAMPLE_LE: [u8; 2] = 16_384_u16.to_le_bytes();
        const RATIO_BOUNDARY_W: u32 = 1_000;
        const RATIO_BOUNDARY_H: u32 = 672;
        const RATIO_BOUNDARY_EXACT_EDGE: u32 = 400;
        const RATIO_BOUNDARY_OVER_EDGE: u32 = 401;
        const RATIO_BOUNDARY_DST_H: u32 = 268;

        let identity_cm = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0].map(Srational::from_f32);
        let meta = SensorDngMetadata {
            color_matrix_1: Some(identity_cm),
            as_shot_neutral: Some([Urational::from_f32(1.0); RGB_CHANNELS]),
            ..SensorDngMetadata::default()
        };
        let odd_short_size = PixelSize {
            width: RATIO_BOUNDARY_W,
            height: RATIO_BOUNDARY_H,
        };
        let odd_short_raw: Vec<u8> = MIDGREY_SAMPLE_LE
            .into_iter()
            .cycle()
            .take((RATIO_BOUNDARY_W * RATIO_BOUNDARY_H * 2) as usize)
            .collect();
        let mut odd_short_dng = Vec::new();
        write_mosaic_dng(&mut odd_short_dng, &odd_short_raw, odd_short_size, &meta).unwrap();
        let odd_mosaic = decode_and_normalize_mosaic(&odd_short_dng).unwrap();
        let odd_sl = odd_mosaic.scene_linear.as_ref().unwrap();
        let tables = super::super::profile_eval::extract_and_log_dng_profile_tables(&odd_short_dng);
        let default_recipe = FilmRecipe::default();
        let exact_2_5x = try_decode_bayer_superpixel_preview_plane(
            &odd_short_dng,
            &odd_mosaic,
            odd_sl,
            &tables,
            TiffOrientation::TopLeft,
            &default_recipe,
            RATIO_BOUNDARY_EXACT_EDGE,
        )
        .unwrap()
        .expect("2.5x long-edge ratio with odd rounded short edge 269 must use superpixel");
        assert_eq!(
            exact_2_5x.size,
            PixelSize {
                width: RATIO_BOUNDARY_EXACT_EDGE,
                height: RATIO_BOUNDARY_DST_H,
            }
        );
        assert!(
            try_decode_bayer_superpixel_preview_plane(
                &odd_short_dng,
                &odd_mosaic,
                odd_sl,
                &tables,
                TiffOrientation::TopLeft,
                &default_recipe,
                RATIO_BOUNDARY_OVER_EDGE,
            )
            .unwrap()
            .is_none()
        );
    }
}
