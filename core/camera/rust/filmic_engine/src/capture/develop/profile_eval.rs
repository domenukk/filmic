//! DNG 1.4/1.7 non-linear profile table evaluation (`ProfileHueSatMap`, `ProfileLookTable`,
//! `ProfileToneCurve`) integrated into `filmic_engine`'s scene-linear RAW decode pipeline.
//!
//! `ProfileHueSatMap` (dual-illuminant interpolated) and `ProfileLookTable` execute in `ProPhoto`
//! D50 scene-linear RGB right after camera-to-`ProPhoto` calibration before transforming into
//! working `Linear Rec.2020 (D65)`. `ProfileToneCurve` (`0xC6FC`) is exposed on decoded metadata
//! and via explicit helper evaluation functions without double-applying a display S-curve on top
//! of Filmic's own scene-referred film tone curves.

pub use dng_io::{
    DngHueSatEntry, DngHueSatMap, DngHueSatMapDims, DngProfileTableEncoding,
    DngProfileTableWarning, DngProfileTables, DngProfileToneCurve,
    apply_hue_sat_map_prophoto_slice, apply_profile_tone_curve_slice,
};

use super::{
    DevelopedImage, FloatPlaneGradeSpec, OutputGeometry, UngradedPreviewPolicy,
    linear_raw::{
        crop_orient_and_grade_scene_rec2020_plane,
        demosaic_rggb_scene_linear_with_options_gpu_or_cpu,
    },
    resolve_direct_geometry,
};
use crate::{
    capture::{
        error::CaptureError,
        finishing::{CaptureFinishing, plan_finishing},
        transform::{PixelRect, PixelSize, TiffOrientation},
    },
    constants::RGB_CHANNELS,
    gpu_compute_kernels::Stage3ColorMatrix,
    gpu_compute_pipeline::Stage3WarpDispatchSpec,
    pipeline::{
        dng_opcode::{
            DngCalibrationInput, DngColorCalibration, DngGainMapOpcode,
            apply_opcode_list3_linear_rgb, extract_dng_tiff_metadata,
        },
        grading::{
            ensure_compute_pipeline_ready, is_hardware_gpu_device, try_get_compute_pipeline,
        },
        negative::{
            SceneLinearRawPayload, extract_dng_noise_and_iso,
            extract_explicit_dng_noise_profile_model, resolve_dng_noise_model,
            transform_camera_rgb_to_linear_rec2020_in_place_simd,
        },
        raw::estimate_scaled_auto_ca_polynomial,
    },
    presets::FilmStockId,
    recipe::FilmRecipe,
};

/// Logs any non-fatal DNG 1.4/1.7 profile table parsing warnings cleanly.
pub(crate) fn log_profile_table_warnings(warnings: &[DngProfileTableWarning]) {
    for warning in warnings {
        log::warn!("Skipping malformed/truncated DNG 1.4/1.7 profile table tag: {warning:?}");
    }
}

/// Extracts [`DngProfileTables`] from a DNG buffer without decoding pixels and logs any
/// malformed/truncated profile table warnings via `log::warn!`.
#[must_use]
pub fn extract_and_log_dng_profile_tables(bytes: &[u8]) -> DngProfileTables {
    let tables = dng_io::extract_dng_profile_tables(bytes);
    log_profile_table_warnings(&tables.warnings);
    tables
}

/// Extracts an optional DNG `ProfileToneCurve` (`0xC6FC`) from `bytes` without applying it on top
/// of Filmic's scene-referred film tone curves.
#[must_use]
pub fn extract_dng_profile_tone_curve(bytes: &[u8]) -> Option<DngProfileToneCurve> {
    extract_and_log_dng_profile_tables(bytes).tone_curve
}

/// Evaluates a DNG `ProfileToneCurve` (`0xC6FC`) at scalar `x` via Fritsch-Carlson / PCHIP
/// monotone cubic Hermite interpolation with `C^1` HDR linear extrapolation above `1.0`.
#[must_use]
pub fn evaluate_dng_profile_tone_curve(curve: &DngProfileToneCurve, x: f32) -> f32 {
    curve.eval_scalar(x)
}

/// Evaluates a DNG `ProfileToneCurve` (`0xC6FC`) on a single RGB triplet using the DNG
/// hue-preserving mid-channel interpolation rule.
#[must_use]
pub fn evaluate_dng_profile_tone_curve_rgb(
    curve: &DngProfileToneCurve,
    rgb: [f32; RGB_CHANNELS],
) -> [f32; RGB_CHANNELS] {
    curve.apply_rgb_hue_preserving(rgb)
}

/// Cached DNG 1.4/1.7 `ProfileHueSatMap` / `ProfileLookTable` payload + calibration metadata
/// threaded through Darkroom 100% loupe ROI tile development.
#[derive(Clone)]
pub(crate) struct LoupeDngProfileContext {
    pub(crate) tables: DngProfileTables,
    pub(crate) calibration_input: DngCalibrationInput,
}

impl LoupeDngProfileContext {
    /// Extracts profile color tables + calibration metadata once on DNG load, returning `None`
    /// when `bytes` carries no `ProfileHueSatMap` or `ProfileLookTable`.
    pub(crate) fn extract_if_present(bytes: &[u8]) -> Option<std::sync::Arc<Self>> {
        let tables = extract_and_log_dng_profile_tables(bytes);
        if !tables.has_color_tables() {
            return None;
        }
        let meta = extract_dng_tiff_metadata(bytes);
        Some(std::sync::Arc::new(Self {
            tables,
            calibration_input: meta.calibration_input,
        }))
    }
}

/// Grading & calibration metadata threaded into scene-linear loupe ROI tile development.
#[derive(Clone, Copy)]
pub(crate) struct SceneLinearRoiGradeMeta<'a> {
    pub(crate) dng_noise: Option<crate::pipeline::dng_opcode::DngNoiseModel>,
    pub(crate) stock_id: Option<FilmStockId>,
    pub(crate) profile: Option<&'a LoupeDngProfileContext>,
}

/// Converts a white-balanced linear camera RGB plane in place to `Linear Rec.2020 (D65)`,
/// applying cached `ProfileHueSatMap`/`ProfileLookTable` tables when `profile` is `Some`, or
/// falling through directly to the fast SIMD matrix transform when `None`.
pub(crate) fn convert_camera_rgb_to_rec2020_with_optional_profile(
    cam_rgb: &mut [[f32; RGB_CHANNELS]],
    calib: &DngColorCalibration,
    profile: Option<&LoupeDngProfileContext>,
) {
    if let Some(ctx) = profile {
        apply_dng_profile_tables_to_camera_rgb(cam_rgb, calib, &ctx.calibration_input, &ctx.tables);
    } else {
        transform_camera_rgb_to_linear_rec2020_in_place_simd(
            cam_rgb,
            &calib.cam_to_rec2020_d65,
            calib.baseline_exposure_gain,
        );
        dng_io::guard_out_of_locus_rec2020_in_place_simd(cam_rgb);
    }
}

fn intersect_crop_with_stage3_trim(
    crop: PixelRect,
    src_size: PixelSize,
    trim: Option<dng_io::DngTrimBoundsOpcode>,
) -> PixelRect {
    let Some(t) = trim else {
        return crop;
    };
    let Some((top, left, bottom, right)) =
        t.clamped_bounds(src_size.height as usize, src_size.width as usize)
    else {
        return crop;
    };
    let (Ok(tx0), Ok(ty0), Ok(tx1), Ok(ty1)) = (
        u32::try_from(left),
        u32::try_from(top),
        u32::try_from(right),
        u32::try_from(bottom),
    ) else {
        return crop;
    };
    let x0 = crop.x.max(tx0);
    let y0 = crop.y.max(ty0);
    let x1 = crop.x.saturating_add(crop.width).min(tx1);
    let y1 = crop.y.saturating_add(crop.height).min(ty1);
    if x1 > x0 && y1 > y0 {
        PixelRect {
            x: x0,
            y: y0,
            width: x1 - x0,
            height: y1 - y0,
        }
    } else {
        crop
    }
}

/// Applies post-demosaic Stage-3 DNG lens/gain opcodes, optional `ProfileHueSatMap` /
/// `ProfileLookTable`, and `Camera-RGB -> Linear Rec.2020 (D65)` matrix calibration,
/// offloading lens warp + crop + orientation to the GPU when a hardware `ComputeDevice` is active.
pub(super) fn apply_stage3_and_matrix_to_rec2020(
    mut cam_rgb: Vec<[f32; RGB_CHANNELS]>,
    sl: &std::sync::Arc<SceneLinearRawPayload>,
    src_size: PixelSize,
    (crop, orientation): (PixelRect, TiffOrientation),
    (apply_lens_warp, profile): (bool, Option<&LoupeDngProfileContext>),
) -> (
    Vec<[f32; RGB_CHANNELS]>,
    PixelSize,
    PixelRect,
    TiffOrientation,
) {
    let eff_crop =
        intersect_crop_with_stage3_trim(crop, src_size, sl.calibration.stage3_lens.trim_bounds());
    let (w, h) = (src_size.width as usize, src_size.height as usize);
    if apply_lens_warp && !sl.calibration.stage3_lens.is_empty() {
        apply_opcode_list3_linear_rgb(&sl.opcode_list_3, w, h, &mut cam_rgb);
        ensure_compute_pipeline_ready();
        if let Some((pipeline, backend)) = try_get_compute_pipeline()
            && is_hardware_gpu_device(pipeline.device())
        {
            let spec = Stage3WarpDispatchSpec {
                lens_spec: sl.calibration.stage3_lens,
                apply_lens_warp: true,
                src_size,
                crop: eff_crop,
                orientation,
                color_matrix: profile.is_none().then_some(Stage3ColorMatrix {
                    cam_to_rec2020_d65: sl.calibration.cam_to_rec2020_d65,
                    baseline_exposure_gain: sl.calibration.baseline_exposure_gain,
                }),
            };
            match pipeline.apply_stage3_lens_warp_f32(&cam_rgb, &spec) {
                Ok(Some((mut oriented_plane, oriented_size))) => {
                    if profile.is_some() {
                        convert_camera_rgb_to_rec2020_with_optional_profile(
                            &mut oriented_plane,
                            &sl.calibration,
                            profile,
                        );
                    }
                    return (
                        oriented_plane,
                        oriented_size,
                        PixelRect::full(oriented_size),
                        TiffOrientation::TopLeft,
                    );
                }
                Ok(None) => {}
                Err(err) => log::warn!(
                    "GPU Stage-3 lens warp failed on {backend} ({src_size:?}), falling back to CPU: {err}"
                ),
            }
        }
        sl.calibration
            .stage3_lens
            .apply_to_rgb_f32(w, h, &mut cam_rgb);
    } else {
        SceneLinearRawPayload::apply_post_demosaic_opcodes_with_policy(
            sl,
            w,
            h,
            &mut cam_rgb,
            apply_lens_warp,
        );
    }
    convert_camera_rgb_to_rec2020_with_optional_profile(&mut cam_rgb, &sl.calibration, profile);
    (cam_rgb, src_size, eff_crop, orientation)
}

/// Variant of [`apply_stage3_and_matrix_to_rec2020`] that also preserves full `OpcodeList3`,
/// Stage-3 lens warp/vignette, scaled `TrimBounds`, and profile tables when `demosaic_size` is a
/// `2×2` [`raw_develop::DemosaicMethod::HalfSize`] superpixel grid (`full_size / 2`).
pub(super) fn apply_stage3_and_matrix_for_demosaic_size(
    mut cam_rgb: Vec<[f32; RGB_CHANNELS]>,
    sl: &std::sync::Arc<SceneLinearRawPayload>,
    (full_size, demosaic_size): (PixelSize, PixelSize),
    (crop, orientation): (PixelRect, TiffOrientation),
    (apply_lens_warp, profile): (bool, Option<&LoupeDngProfileContext>),
) -> (
    Vec<[f32; RGB_CHANNELS]>,
    PixelSize,
    PixelRect,
    TiffOrientation,
) {
    const HALF_SIZE_BLOCK: usize = 2;
    const HALF_SIZE_OFFSET: usize = 0;
    if demosaic_size == full_size {
        return apply_stage3_and_matrix_to_rec2020(
            cam_rgb,
            sl,
            full_size,
            (crop, orientation),
            (apply_lens_warp, profile),
        );
    }
    super::preview_and_import::apply_superpixel_opcode_list3(
        &sl.opcode_list_3,
        full_size,
        demosaic_size,
        (HALF_SIZE_BLOCK, HALF_SIZE_OFFSET),
        &mut cam_rgb,
    );
    SceneLinearRawPayload::apply_stage3_lens_with_policy(
        sl,
        demosaic_size.width as usize,
        demosaic_size.height as usize,
        &mut cam_rgb,
        apply_lens_warp,
    );
    convert_camera_rgb_to_rec2020_with_optional_profile(&mut cam_rgb, &sl.calibration, profile);
    let trimmed_full =
        intersect_crop_with_stage3_trim(crop, full_size, sl.calibration.stage3_lens.trim_bounds());
    let half_crop = super::linear_raw::scale_rect_to_half_size(trimmed_full, demosaic_size);
    (cam_rgb, demosaic_size, half_crop, orientation)
}

/// Transforms a white-balanced linear camera RGB plane in place to `Linear Rec.2020 (D65)`,
/// applying `ProfileHueSatMap` and `ProfileLookTable` in `ProPhoto` D50 linear RGB when present,
/// or falling through as a strict `1.0` identity to the direct `cam_to_rec2020_d65` SIMD transform
/// when absent.
pub(crate) fn apply_dng_profile_tables_to_camera_rgb(
    cam_rgb: &mut [[f32; RGB_CHANNELS]],
    calib: &DngColorCalibration,
    calib_input: &DngCalibrationInput,
    tables: &DngProfileTables,
) {
    if !tables.has_color_tables() {
        transform_camera_rgb_to_linear_rec2020_in_place_simd(
            cam_rgb,
            &calib.cam_to_rec2020_d65,
            calib.baseline_exposure_gain,
        );
        dng_io::guard_out_of_locus_rec2020_in_place_simd(cam_rgb);
        return;
    }
    dng_io::apply_profile_tables_camera_to_rec2020_slice(tables, calib, calib_input, cam_rgb);
}

/// Applies `ProfileHueSatMap` and `ProfileLookTable` (if present in `bytes`) in place to a
/// `BaselineExposure`-scaled `Linear Rec.2020 (D65)` plane (`LinearRaw` or preview planes).
///
/// Strict no-op when `bytes` carries no `ProfileHueSatMap` or `ProfileLookTable`.
pub(crate) fn apply_dng_profile_tables_to_rec2020_plane(
    bytes: &[u8],
    calib: &DngColorCalibration,
    plane_rec2020: &mut [[f32; RGB_CHANNELS]],
) {
    let tables = extract_and_log_dng_profile_tables(bytes);
    if !tables.has_color_tables() {
        return;
    }
    let meta = extract_dng_tiff_metadata(bytes);
    dng_io::apply_profile_tables_rec2020_in_place(
        &tables,
        calib,
        &meta.calibration_input,
        plane_rec2020,
    );
}

/// Applies `ProfileHueSatMap` / `ProfileLookTable` when developing a `LinearRaw` DNG from `bytes`.
pub(crate) fn apply_profile_tables_to_decoded_linear_raw(
    bytes: &[u8],
    decoded: &mut crate::pipeline::negative::DecodedLinearRawDng,
) {
    apply_dng_profile_tables_to_rec2020_plane(
        bytes,
        &decoded.calibration,
        &mut decoded.plane_rec2020,
    );
}

struct ProfiledBayerDevelopContext<'a> {
    bytes: &'a [u8],
    mosaic: &'a crate::pipeline::negative::RawMosaic,
    sl: &'a std::sync::Arc<SceneLinearRawPayload>,
    tables: &'a DngProfileTables,
    gain_table_map: Option<&'a dng_io::DngProfileGainTableMap>,
    calibration_input: &'a DngCalibrationInput,
    recipe: &'a FilmRecipe,
    stock_id: Option<FilmStockId>,
    finishing: Option<CaptureFinishing>,
    fallback_geometry: OutputGeometry,
    options: super::RawDevelopOptions,
}

/// Develops a Bayer DNG carrying non-empty `ProfileHueSatMap`, `ProfileLookTable`, or DNG 1.6
/// `ProfileGainTableMap` (`0xCD2D`) tags through the scene-linear pipeline, applying the profile
/// tables in `ProPhoto` D50 linear RGB right after camera calibration before converting to working
/// `Linear Rec.2020 (D65)`.
///
/// Returns `None` immediately when `bytes` has no profile color/gain tables or is not a calibrated
/// scene-linear Bayer mosaic.
pub(super) fn try_develop_bayer_dng_with_profile_tables(
    bytes: &[u8],
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    finishing: Option<CaptureFinishing>,
    fallback_geometry: OutputGeometry,
    options: super::RawDevelopOptions,
) -> Option<Result<DevelopedImage, CaptureError>> {
    let tables = extract_and_log_dng_profile_tables(bytes);
    let has_color_tables = tables.has_color_tables();
    let meta = if has_color_tables || dng_io::is_true_adobe_dng(bytes) {
        let extracted = extract_dng_tiff_metadata(bytes);
        if !has_color_tables && extracted.profile_gain_table_map.is_none() {
            return None;
        }
        extracted
    } else {
        return None;
    };
    let mosaic =
        match crate::pipeline::negative::decode_and_normalize_mosaic_with_recipe(bytes, recipe) {
            Ok(m) => m,
            Err(err) => return Some(Err(err)),
        };
    let sl = mosaic.scene_linear.as_ref()?;
    Some(develop_bayer_scene_linear_with_profile_tables(
        &ProfiledBayerDevelopContext {
            bytes,
            mosaic: &mosaic,
            sl,
            tables: &tables,
            gain_table_map: meta.profile_gain_table_map.as_ref(),
            calibration_input: &meta.calibration_input,
            recipe,
            stock_id,
            finishing,
            fallback_geometry,
            options,
        },
    ))
}

/// Applies post-demosaic `OpcodeList3` `GainMap`s over a cropped `2×2` `HalfSize` plane using
/// full-frame coordinates (`full_size`, `crop`).
pub(super) fn apply_cropped_half_size_opcode_list3(
    opcodes: &[DngGainMapOpcode],
    full_size: PixelSize,
    crop: PixelRect,
    half_size: PixelSize,
    rgb_plane: &mut [[f32; RGB_CHANNELS]],
) {
    if opcodes.is_empty() {
        return;
    }
    let full_h = full_size.height as usize;
    let full_w = full_size.width as usize;
    let hw = half_size.width as usize;
    let hh = half_size.height as usize;
    let x0 = crop.x as usize;
    let y0 = crop.y as usize;
    for row in 0..hh {
        let full_row = y0 + row * 2;
        for gm in opcodes {
            if full_row < gm.top
                || full_row >= gm.bottom.min(full_h)
                || !(full_row - gm.top).is_multiple_of(gm.row_pitch)
                || gm.map_planes == 0
            {
                continue;
            }
            let plane_end = (gm.plane + gm.planes).min(RGB_CHANNELS);
            for col in 0..hw {
                let full_col = x0 + col * 2;
                if full_col < gm.left
                    || full_col >= gm.right.min(full_w)
                    || !(full_col - gm.left).is_multiple_of(gm.col_pitch)
                {
                    continue;
                }
                let px = &mut rgb_plane[row * hw + col];
                for (c, val) in px.iter_mut().enumerate().take(plane_end).skip(gm.plane) {
                    let mp = (c - gm.plane).min(gm.map_planes - 1);
                    *val *= gm.sample_gain_for_plane(full_row, full_col, full_h, full_w, mp);
                }
            }
        }
    }
}

/// Applies post-demosaic `OpcodeList3` `GainMap`s over a cropped `1:1` loupe ROI using full-frame
/// coordinates (`full_size`, `crop`).
pub(super) fn apply_cropped_opcode_list3(
    opcodes: &[DngGainMapOpcode],
    full_size: PixelSize,
    crop: PixelRect,
    rgb_plane: &mut [[f32; RGB_CHANNELS]],
) {
    if opcodes.is_empty() {
        return;
    }
    if crop == PixelRect::full(full_size) {
        apply_opcode_list3_linear_rgb(
            opcodes,
            full_size.width as usize,
            full_size.height as usize,
            rgb_plane,
        );
        return;
    }
    let full_h = full_size.height as usize;
    let full_w = full_size.width as usize;
    let cw = crop.width as usize;
    let ch = crop.height as usize;
    let x0 = crop.x as usize;
    let y0 = crop.y as usize;
    for row in 0..ch {
        let full_row = y0 + row;
        for gm in opcodes {
            if full_row < gm.top
                || full_row >= gm.bottom.min(full_h)
                || !(full_row - gm.top).is_multiple_of(gm.row_pitch)
            {
                continue;
            }
            let plane_end = (gm.plane + gm.planes).min(RGB_CHANNELS);
            for col in 0..cw {
                let full_col = x0 + col;
                if full_col < gm.left
                    || full_col >= gm.right.min(full_w)
                    || !(full_col - gm.left).is_multiple_of(gm.col_pitch)
                {
                    continue;
                }
                let px = &mut rgb_plane[row * cw + col];
                for (c, val) in px.iter_mut().enumerate().take(plane_end).skip(gm.plane) {
                    let mp = (c - gm.plane).min(gm.map_planes - 1);
                    *val *= gm.sample_gain_for_plane(full_row, full_col, full_h, full_w, mp);
                }
            }
        }
    }
}

/// Resolves the authoritative WB-scaled [`crate::pipeline::dng_opcode::DngNoiseModel`] for a
/// decoded Bayer [`crate::pipeline::negative::RawMosaic`]:
/// 1. Explicit DNG `NoiseProfile` (`0xC761`) is 100% authoritative whenever present.
/// 2. Persistent camera `.nprof` cache lookup (`(make, model, iso)`, exact or log-linear bracket).
/// 3. Empirical sensor noise (`MaskedAreas`/optical-black MAD + intra-quad regression via
///    [`SceneLinearRawPayload::resolve_empirical_noise_model`]) for both Adobe DNGs without `0xC761`
///    and vendor camera RAWs.
/// 4. Non-scene-linear / metadata-only fallback via [`resolve_dng_noise_model`].
#[must_use]
pub(crate) fn resolve_bayer_mosaic_noise_model(
    bytes: &[u8],
    mosaic: &crate::pipeline::negative::RawMosaic,
    fallback_iso: u32,
) -> crate::pipeline::dng_opcode::DngNoiseModel {
    if let Some(explicit) = extract_explicit_dng_noise_profile_model(bytes) {
        return explicit;
    }
    let (_, exif_iso) = extract_dng_noise_and_iso(bytes);
    let eff_iso = exif_iso.filter(|&v| v > 0).unwrap_or(fallback_iso);
    if let Some(ref sl) = mosaic.scene_linear {
        let meta = extract_dng_tiff_metadata(bytes);
        if let Some(profile) = crate::pipeline::negative::lookup_cached_camera_noise_profile_logged(
            meta.make.as_deref().unwrap_or(""),
            meta.model.as_deref().unwrap_or(""),
            eff_iso,
        ) {
            return profile
                .to_noise_model()
                .with_wb_gains(sl.calibration.wb_gains);
        }
        return sl.resolve_empirical_noise_model(mosaic.size, mosaic.cfa, eff_iso);
    }
    mosaic
        .dng_noise
        .unwrap_or_else(|| resolve_dng_noise_model(bytes, fallback_iso))
}

#[must_use]
pub(crate) fn resolve_active_loupe_bayer_noise(
    bytes: &[u8],
    mosaic: &crate::pipeline::negative::RawMosaic,
    (cached_model, cached_iso): (crate::pipeline::dng_opcode::DngNoiseModel, u32),
    recipe_iso: u32,
) -> crate::pipeline::dng_opcode::DngNoiseModel {
    if cached_iso == recipe_iso {
        cached_model
    } else {
        resolve_bayer_mosaic_noise_model(bytes, mosaic, recipe_iso)
    }
}

fn develop_bayer_scene_linear_with_profile_tables(
    ctx: &ProfiledBayerDevelopContext<'_>,
) -> Result<DevelopedImage, CaptureError> {
    let dng_noise = Some(resolve_bayer_mosaic_noise_model(
        ctx.bytes,
        ctx.mosaic,
        ctx.recipe.iso,
    ));
    let geometry = match ctx.finishing {
        Some(spec) => OutputGeometry::Finished(plan_finishing(ctx.mosaic.size, spec)?),
        None => ctx.fallback_geometry,
    };
    let (region, orientation) = resolve_direct_geometry(ctx.mosaic.size, geometry)?;
    let finished_plan = match geometry {
        OutputGeometry::Finished(plan) => Some(plan),
        OutputGeometry::Stored | OutputGeometry::OrientedStored(_) => None,
    };
    let ca_poly = estimate_scaled_auto_ca_polynomial(
        &ctx.sl.cfa_f32,
        ctx.mosaic.size.width,
        ctx.mosaic.size.height,
        ctx.mosaic.cfa,
        ctx.recipe.effective_raw_auto_ca_amount(),
    );
    let pre_ca_active = ca_poly.is_some();
    let (mut cam_rgb, demosaic_size) = demosaic_rggb_scene_linear_with_options_gpu_or_cpu(
        &ctx.sl.cfa_f32,
        (ctx.mosaic.size.width, ctx.mosaic.size.height),
        ctx.mosaic.cfa,
        ctx.recipe,
        dng_noise,
        ca_poly,
        ctx.options,
    )?;
    if let Some(gtm) = ctx.gain_table_map {
        gtm.apply_to_camera_rgb_in_place(
            demosaic_size.width as usize,
            demosaic_size.height as usize,
            &ctx.sl.calibration.cam_to_xyz_d50,
            ctx.sl.calibration.baseline_exposure_gain,
            &mut cam_rgb,
        );
    }
    let profile_ctx = ctx
        .tables
        .has_color_tables()
        .then(|| LoupeDngProfileContext {
            tables: ctx.tables.clone(),
            calibration_input: ctx.calibration_input.clone(),
        });
    let (rec2020_plane, plane_size, grade_region, grade_orientation) =
        apply_stage3_and_matrix_for_demosaic_size(
            cam_rgb,
            ctx.sl,
            (ctx.mosaic.size, demosaic_size),
            (region, orientation),
            (ctx.recipe.lens_correction.is_auto(), profile_ctx.as_ref()),
        );
    let post_vst_recipe = FilmRecipe {
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        chromatic_aberration_amount: if pre_ca_active {
            0.0
        } else {
            ctx.recipe.chromatic_aberration_amount
        },
        ..ctx.recipe.clone()
    };
    let clamped_plan = super::linear_raw::clamp_finished_plan_to_trimmed_region(
        finished_plan,
        grade_region.size(),
        grade_orientation,
    );
    let scaled_noise = dng_noise.map(|nm| {
        let gained = nm.with_linear_gain(ctx.sl.calibration.baseline_exposure_gain);
        if demosaic_size == ctx.mosaic.size {
            gained
        } else {
            gained.with_area_downscale(
                (ctx.mosaic.size.width, ctx.mosaic.size.height),
                (demosaic_size.width, demosaic_size.height),
            )
        }
    });
    crop_orient_and_grade_scene_rec2020_plane(
        rec2020_plane,
        FloatPlaneGradeSpec {
            size: plane_size,
            region: grade_region,
            orientation: grade_orientation,
            finished_plan: clamped_plan,
            ungraded_policy: UngradedPreviewPolicy::Include,
            dng_noise: scaled_noise,
        },
        &post_vst_recipe,
        ctx.stock_id,
    )
}
