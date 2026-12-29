//! Scene-referred `Linear Rec.2020 (D65)` development (`is_raw = 1`), 3-channel `LinearRaw`
//! (`cpp == 3`, `PhotometricInterpretation = 34892`, Apple `ProRAW` / Samsung `ExpertRAW`) DNG
//! development, wide-gamut `Display P3` photo import development, and TIFF fallback helpers.

use super::{
    DevelopedImage, FloatPlaneGradeSpec, OutputGeometry, UngradedPreviewPolicy,
    crop_orient_and_grade_float_plane, develop_error, develop_mosaic,
    downsample::{
        downsample_float_plane_to_size, downsample_rgb_buffer, downsample_rgb_buffer_owned,
        downsample_ui_preview_rgb_buffer, downscale_float_plane_to_fit,
    },
    empty_rgb_buffer, even_enclosing_rggb_crop, resolve_direct_geometry,
};
use crate::{
    capture::{
        error::{CaptureError, CaptureErrorKind},
        finishing::{
            AspectFrame, CaptureFinishing, FinishingPlan, FramingSpec, MIN_CROP_FACTOR,
            OutputResolution, PREVIEW_LONG_EDGE_PX, fit_long_edge, fit_pixel_budget,
            plan_finishing,
        },
        image_ops::load_image_from_memory_with_format_bounded,
        transform::{PixelRect, PixelSize, TiffOrientation, orient_region},
    },
    color_science::{
        OutputColorSpace, compress_out_of_gamut_rec2020_in_place_simd,
        filmic_hdr::{
            FILMIC_HDR_HEADROOM_EPSILON, FilmicIsoGainMap, filmic_gainmap_gamut,
            sanitize_filmic_hdr_headroom,
        },
        gamut_map_rec2020_plane_to_rgb8_simd, iec_61966_2_1_eotf,
    },
    constants::RGB_CHANNELS,
    cpu_reference::rec2020_science::agx_tonemap_rec2020_cpu,
    pipeline::{
        RgbBuffer,
        cfa::BayerCfa,
        grading::{
            ensure_compute_pipeline_ready, grade_scene_rec2020_plane_owned_with_noise_or_fallback,
            is_hardware_gpu_device, try_get_compute_pipeline,
        },
        negative::{
            AlignedMosaic, SceneLinearRawPayload, decode_and_normalize_mosaic_with_recipe,
            extract_dng_tiff_orientation, resolve_dng_noise_model,
            transform_camera_rgb_to_linear_rec2020_in_place_simd,
        },
        raw::{
            LateralCaPolynomial, demosaic_scene_linear_cfa_f32_with_ca_poly,
            estimate_scaled_auto_ca_polynomial,
        },
    },
    presets::{FilmStockId, StockSensitometry, resolve_active_lut},
    recipe::FilmRecipe,
};

#[cfg(not(target_arch = "wasm32"))]
const MIN_PARALLEL_UNGRADED_PIXELS: usize = 4096;

pub(super) fn build_ungraded_scene_rec2020_rgb_buffer_owned(
    mut display_lin: Vec<[f32; RGB_CHANNELS]>,
    size: PixelSize,
    output_space: OutputColorSpace,
) -> RgbBuffer {
    compress_out_of_gamut_rec2020_in_place_simd(&mut display_lin);
    let sens = StockSensitometry::DEFAULT;
    let tonemap_px = |px: &mut [f32; RGB_CHANNELS]| {
        let enc_2020 = agx_tonemap_rec2020_cpu(*px, sens.agx_inset_strength);
        *px = enc_2020.map(iec_61966_2_1_eotf);
    };
    #[cfg(not(target_arch = "wasm32"))]
    if display_lin.len() >= MIN_PARALLEL_UNGRADED_PIXELS {
        use rayon::prelude::*;
        display_lin.par_iter_mut().for_each(tonemap_px);
    } else {
        display_lin.iter_mut().for_each(tonemap_px);
    }
    #[cfg(target_arch = "wasm32")]
    display_lin.iter_mut().for_each(tonemap_px);
    let pixels = gamut_map_rec2020_plane_to_rgb8_simd(&display_lin, output_space);
    RgbBuffer {
        width: size.width,
        height: size.height,
        pixels,
    }
}

pub(super) fn build_ungraded_scene_rec2020_rgb_buffer(
    plane_rec2020: &[[f32; RGB_CHANNELS]],
    size: PixelSize,
    output_space: OutputColorSpace,
) -> RgbBuffer {
    build_ungraded_scene_rec2020_rgb_buffer_owned(plane_rec2020.to_vec(), size, output_space)
}

fn capture_scene_linear_gain_map_source(
    scene_plane: &[[f32; RGB_CHANNELS]],
    scene_size: PixelSize,
    output_size: PixelSize,
    headroom_stops: f32,
) -> Option<(Vec<[f32; RGB_CHANNELS]>, PixelSize)> {
    if sanitize_filmic_hdr_headroom(headroom_stops) < FILMIC_HDR_HEADROOM_EPSILON
        || output_size.width == 0
        || output_size.height == 0
    {
        return None;
    }
    let gm_size = if output_size.width >= 4 && output_size.height >= 4 {
        PixelSize {
            width: output_size.width.div_ceil(2),
            height: output_size.height.div_ceil(2),
        }
    } else {
        output_size
    };
    let down = if gm_size == scene_size {
        scene_plane.to_vec()
    } else {
        match downsample_float_plane_to_size(scene_plane, scene_size, gm_size) {
            Ok(d) => d,
            Err(err) => {
                log::warn!(
                    "Failed to downsample scene-linear gain map source ({scene_size:?} -> {gm_size:?}): {err}"
                );
                return None;
            }
        }
    };
    Some((down, gm_size))
}

fn finish_scene_linear_gain_map(
    source: Option<(Vec<[f32; RGB_CHANNELS]>, PixelSize)>,
    sdr_output: &RgbBuffer,
    exposure_ev: f32,
    output_space: OutputColorSpace,
    headroom_stops: f32,
) -> Option<FilmicIsoGainMap> {
    let (scene_gm, gm_size) = source?;
    let sdr_gm = if sdr_output.width == gm_size.width && sdr_output.height == gm_size.height {
        std::borrow::Cow::Borrowed(sdr_output.pixels.as_slice())
    } else {
        let down = match downsample_rgb_buffer(sdr_output, gm_size) {
            Ok(d) => d,
            Err(err) => {
                log::warn!(
                    "Failed to downsample SDR output for scene-linear gain map ({}x{} -> {gm_size:?}): {err}",
                    sdr_output.width,
                    sdr_output.height
                );
                return None;
            }
        };
        std::borrow::Cow::Owned(down.pixels)
    };
    let mut cfg = gainmap_iso::ShoulderHeadroomConfig::with_headroom_stops(headroom_stops);
    cfg.downsample_factor = 1;
    gainmap_iso::synthesize_scene_linear_gain_map_simd(
        &scene_gm,
        &sdr_gm,
        gm_size.width,
        gm_size.height,
        exposure_ev,
        filmic_gainmap_gamut(output_space),
        cfg,
    )
}

fn finish_scene_rec2020_plane_for_plan(
    plane: Vec<[f32; RGB_CHANNELS]>,
    spec: FloatPlaneGradeSpec,
    plan: FinishingPlan,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<DevelopedImage, CaptureError> {
    let raw_recipe = recipe.for_raw_input();
    let output_space = raw_recipe.color_space;
    let len_matches =
        usize::try_from(spec.size.pixel_count()).is_ok_and(|pixels| pixels == plane.len());
    let lut = resolve_active_lut(stock_id).map(|l| l.floats);
    let plane = match super::mosaic_develop::try_finish_oriented_scene_rec2020_in_sensor_space(
        plane,
        spec,
        plan,
        &raw_recipe,
        lut.as_deref().map(Vec::as_slice),
        stock_id,
    )? {
        Ok(dev) => return Ok(dev),
        Err(plane) => plane,
    };

    let (oriented_plane, oriented_size) = if spec.region == PixelRect::full(spec.size)
        && spec.orientation == TiffOrientation::TopLeft
        && len_matches
    {
        (plane, spec.size)
    } else {
        orient_region(&plane, 1, spec.size, spec.region, spec.orientation)?
    };

    let ungraded = if spec.ungraded_policy.includes_ungraded() {
        let preview_plane =
            downsample_float_plane_to_size(&oriented_plane, oriented_size, plan.preview_size)?;
        build_ungraded_scene_rec2020_rgb_buffer_owned(
            preview_plane,
            plan.preview_size,
            output_space,
        )
    } else {
        empty_rgb_buffer()
    };

    let (target_plane, target_size) = if plan.output_size == oriented_size {
        (oriented_plane, oriented_size)
    } else {
        downscale_float_plane_to_fit(
            oriented_plane,
            oriented_size,
            plan.output_size.width.max(plan.output_size.height),
        )
    };
    let gm_source = capture_scene_linear_gain_map_source(
        &target_plane,
        target_size,
        plan.output_size,
        raw_recipe.hdr_headroom,
    );
    let target_noise = spec.dng_noise.map(|nm| {
        nm.with_area_downscale(
            (oriented_size.width, oriented_size.height),
            (target_size.width, target_size.height),
        )
    });

    let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
    let (graded, execution_backend) = grade_scene_rec2020_plane_owned_with_noise_or_fallback(
        target_plane,
        target_size.width,
        target_size.height,
        &raw_recipe,
        lut.as_deref().map(Vec::as_slice),
        stock_id,
        target_noise,
    );
    let graded_buf = RgbBuffer {
        width: target_size.width,
        height: target_size.height,
        pixels: graded,
    };
    let output = downsample_rgb_buffer_owned(graded_buf, plan.output_size)?;
    let scene_gain_map = finish_scene_linear_gain_map(
        gm_source,
        &output,
        raw_recipe.exposure_compensation,
        output_space,
        raw_recipe.hdr_headroom,
    );
    let preview = downsample_ui_preview_rgb_buffer(&output, plan.preview_size)?;
    Ok(DevelopedImage {
        graded: output,
        ungraded,
        execution_backend,
        precomputed_preview: Some(preview),
        finished_display_crop_size: Some(plan.display_crop.size()),
        scene_gain_map,
    })
}

pub(super) fn crop_orient_and_grade_scene_rec2020_plane(
    plane: Vec<[f32; RGB_CHANNELS]>,
    spec: FloatPlaneGradeSpec,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<DevelopedImage, CaptureError> {
    if let Some(plan) = spec.finished_plan {
        return finish_scene_rec2020_plane_for_plan(plane, spec, plan, recipe, stock_id);
    }
    let raw_recipe = recipe.for_raw_input();
    let output_space = raw_recipe.color_space;
    let len_matches =
        usize::try_from(spec.size.pixel_count()).is_ok_and(|pixels| pixels == plane.len());
    let (oriented_plane, oriented_size) = if spec.region == PixelRect::full(spec.size)
        && spec.orientation == TiffOrientation::TopLeft
        && len_matches
    {
        (plane, spec.size)
    } else {
        orient_region(&plane, 1, spec.size, spec.region, spec.orientation)?
    };
    let ungraded = if spec.ungraded_policy.includes_ungraded() {
        build_ungraded_scene_rec2020_rgb_buffer(&oriented_plane, oriented_size, output_space)
    } else {
        empty_rgb_buffer()
    };
    let gm_source = capture_scene_linear_gain_map_source(
        &oriented_plane,
        oriented_size,
        oriented_size,
        raw_recipe.hdr_headroom,
    );
    let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
    let lut = resolve_active_lut(stock_id).map(|l| l.floats);
    let (graded, execution_backend) = grade_scene_rec2020_plane_owned_with_noise_or_fallback(
        oriented_plane,
        oriented_size.width,
        oriented_size.height,
        &raw_recipe,
        lut.as_deref().map(Vec::as_slice),
        stock_id,
        spec.dng_noise,
    );
    let graded_buf = RgbBuffer {
        width: oriented_size.width,
        height: oriented_size.height,
        pixels: graded,
    };
    let scene_gain_map = finish_scene_linear_gain_map(
        gm_source,
        &graded_buf,
        raw_recipe.exposure_compensation,
        output_space,
        raw_recipe.hdr_headroom,
    );
    let mut result = DevelopedImage::from_full(graded_buf, ungraded, execution_backend);
    result.scene_gain_map = scene_gain_map;
    Ok(result)
}

pub(super) fn slice_or_extract_cfa_f32_crop(
    cfa_f32: &[f32],
    size: PixelSize,
    crop: PixelRect,
) -> Result<std::borrow::Cow<'_, [f32]>, CaptureError> {
    if crop == PixelRect::full(size) {
        return Ok(std::borrow::Cow::Borrowed(cfa_f32));
    }
    let src_w = size.width as usize;
    let dst_w = crop.width as usize;
    let dst_h = crop.height as usize;
    let x0 = crop.x as usize;
    let y0 = crop.y as usize;
    let mut out = Vec::with_capacity(dst_w.saturating_mul(dst_h));
    for r in 0..dst_h {
        let start = (y0 + r).saturating_mul(src_w).saturating_add(x0);
        let end = start.saturating_add(dst_w);
        let row_slice = cfa_f32.get(start..end).ok_or_else(|| {
            CaptureError::new(
                CaptureErrorKind::InvalidInput,
                format!("Scene-linear CFA crop {crop:?} exceeds {size:?}"),
            )
        })?;
        out.extend_from_slice(row_slice);
    }
    Ok(std::borrow::Cow::Owned(out))
}

pub(crate) fn demosaic_rggb_scene_linear_gpu_or_cpu(
    cfa_f32: &[f32],
    (width, height): (u32, u32),
    cfa: BayerCfa,
    recipe: &FilmRecipe,
    dng_noise: Option<crate::pipeline::dng_opcode::DngNoiseModel>,
    ca_poly: Option<LateralCaPolynomial>,
) -> Result<Vec<[f32; RGB_CHANNELS]>, CaptureError> {
    if width >= 4 && height >= 4 {
        ensure_compute_pipeline_ready();
        if let Some((pipeline, backend)) = try_get_compute_pipeline()
            && is_hardware_gpu_device(pipeline.device())
        {
            match pipeline.demosaic_and_deconv_scene_linear_f32_with_ca_poly(
                cfa_f32,
                (width, height),
                cfa,
                recipe,
                dng_noise,
                ca_poly,
            ) {
                Ok(gpu_plane) => return Ok(gpu_plane),
                Err(err) => log::warn!(
                    "GPU scene-linear demosaic failed on {backend} ({width}x{height}), using CPU: {err}"
                ),
            }
        }
    }
    demosaic_scene_linear_cfa_f32_with_ca_poly(
        cfa_f32, width, height, cfa, recipe, dng_noise, ca_poly,
    )
    .map_err(|err| develop_error(&err))
}

fn demosaic_neural_joint_gpu_or_cpu(
    active_cfa: &[f32],
    (width, height): (u32, u32),
    raw_layout: dng_io::RawCfaLayout,
    iso: u32,
    dng_noise: Option<crate::pipeline::dng_opcode::DngNoiseModel>,
) -> Result<Vec<[f32; RGB_CHANNELS]>, CaptureError> {
    let weights = raw_develop::NeuralDemosaicWeights::builtin_default();
    let cfg = raw_develop::DemosaicNeuralConfig::from_sensor_and_noise(
        width, height, raw_layout, iso, dng_noise, 1.0,
    );
    ensure_compute_pipeline_ready();
    if let Some((pipeline, backend)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
    {
        match pipeline.demosaic_neural_f32(active_cfa, &cfg, &weights) {
            Ok(plane) => return Ok(plane),
            Err(err) => log::warn!(
                "GPU neural demosaic failed on {backend} ({width}x{height}), using SIMD CPU: {err}"
            ),
        }
    }
    raw_develop::cpu_neural_demosaic_f32(active_cfa, &cfg, &weights)
        .map_err(|err| develop_error(&err))
}

pub(crate) fn demosaic_rggb_scene_linear_with_options_gpu_or_cpu(
    cfa_f32: &[f32],
    (width, height): (u32, u32),
    cfa: BayerCfa,
    recipe: &FilmRecipe,
    dng_noise: Option<crate::pipeline::dng_opcode::DngNoiseModel>,
    ca_poly: Option<LateralCaPolynomial>,
    options: super::RawDevelopOptions,
) -> Result<(Vec<[f32; RGB_CHANNELS]>, PixelSize), CaptureError> {
    let Some(method) = options.non_default_bayer_demosaic() else {
        let rgb = demosaic_rggb_scene_linear_gpu_or_cpu(
            cfa_f32,
            (width, height),
            cfa,
            recipe,
            dng_noise,
            ca_poly,
        )?;
        return Ok((rgb, PixelSize { width, height }));
    };
    let ca_warped = ca_poly.map(|poly| {
        crate::pipeline::raw::apply_auto_ca_cfa_f32_simd(
            cfa_f32,
            width as usize,
            height as usize,
            cfa,
            poly,
        )
    });
    let active_cfa = ca_warped.as_deref().unwrap_or(cfa_f32);
    let raw_layout = dng_io::RawCfaLayout::Bayer(cfa);
    let (mut rgb, out_w, out_h) = match method {
        raw_develop::DemosaicMethod::NeuralJoint => (
            demosaic_neural_joint_gpu_or_cpu(
                active_cfa,
                (width, height),
                raw_layout,
                recipe.iso,
                dng_noise,
            )?,
            width,
            height,
        ),
        raw_develop::DemosaicMethod::Mhc
        | raw_develop::DemosaicMethod::HalfSize
        | raw_develop::DemosaicMethod::Rcd => {
            let stage_opts = crate::pipeline::raw::RawDevelopStageOptions {
                demosaic_method: method,
                ..crate::pipeline::raw::RawDevelopStageOptions::default()
            };
            let no_ca_recipe = FilmRecipe {
                chromatic_aberration_amount: 0.0,
                ..recipe.clone()
            };
            let out = crate::pipeline::raw::demosaic_scene_linear_with_options(
                active_cfa,
                width,
                height,
                raw_layout,
                &no_ca_recipe,
                dng_noise,
                &stage_opts,
            )
            .map_err(|err| develop_error(err.as_ref()))?;
            return Ok((
                out.rgb,
                PixelSize {
                    width: out.width,
                    height: out.height,
                },
            ));
        }
    };
    let vst_cfg = <crate::cpu_reference::WaveletDenoiseConfig as crate::cpu_reference::WaveletDenoiseRecipeExt>::from_recipe_and_noise(
        recipe,
        dng_noise,
        recipe.film_stock,
        crate::cpu_reference::capture_wavelet_scale_mode_for_recipe(recipe),
    );
    if vst_cfg.is_active() {
        crate::cpu_reference::cpu_denoise_vst_atrous_in_place(&mut rgb, out_w, out_h, &vst_cfg);
    }
    let deconv_cfg = <crate::pipeline::raw::CaptureDeconvConfig as crate::pipeline::raw::CaptureDeconvRecipeExt>::from_recipe_and_noise(
        recipe,
        dng_noise,
        1.0,
    );
    if deconv_cfg.is_active() {
        crate::pipeline::raw::cpu_capture_deconv_rl_in_place(&mut rgb, out_w, out_h, &deconv_cfg);
    }
    Ok((
        rgb,
        PixelSize {
            width: out_w,
            height: out_h,
        },
    ))
}

pub(super) fn scale_rect_to_half_size(rect: PixelRect, half_size: PixelSize) -> PixelRect {
    let x0 = (rect.x / 2).min(half_size.width.saturating_sub(1));
    let y0 = (rect.y / 2).min(half_size.height.saturating_sub(1));
    let x1 = (rect.x.saturating_add(rect.width) / 2)
        .max(x0.saturating_add(1))
        .min(half_size.width);
    let y1 = (rect.y.saturating_add(rect.height) / 2)
        .max(y0.saturating_add(1))
        .min(half_size.height);
    PixelRect {
        x: x0,
        y: y0,
        width: x1.saturating_sub(x0),
        height: y1.saturating_sub(y0),
    }
}

pub(super) fn clamp_plan_to_trimmed_display(
    mut plan: FinishingPlan,
    trimmed_display: PixelSize,
) -> FinishingPlan {
    let planned_crop = plan.display_crop.size();
    if trimmed_display.is_empty() || trimmed_display == planned_crop {
        return plan;
    }
    let was_native = plan.output_size == planned_crop;
    let prev_cap = if plan.preview_size == plan.output_size {
        PREVIEW_LONG_EDGE_PX
    } else {
        plan.preview_size.width.max(plan.preview_size.height)
    };
    let output_size = if was_native {
        trimmed_display
    } else {
        fit_pixel_budget(trimmed_display, plan.output_size.pixel_count().max(1))
    };
    plan.display_crop.width = trimmed_display.width;
    plan.display_crop.height = trimmed_display.height;
    plan.output_size = output_size;
    plan.preview_size = fit_long_edge(output_size, prev_cap);
    plan
}

pub(super) fn clamp_finished_plan_to_trimmed_region(
    finished_plan: Option<FinishingPlan>,
    trimmed_region_size: PixelSize,
    orientation: TiffOrientation,
) -> Option<FinishingPlan> {
    let plan = finished_plan?;
    let trimmed_display = orientation.display_size(trimmed_region_size);
    if trimmed_display.is_empty()
        || trimmed_display.width > plan.display_crop.width
        || trimmed_display.height > plan.display_crop.height
    {
        return Some(plan);
    }
    Some(clamp_plan_to_trimmed_display(plan, trimmed_display))
}

/// Reconciles `plan` against `recorded_crop` when post-demosaic `TrimBounds` clamped the active
/// display crop inside `plan.display_crop`, preserving proportional pixel-budget downscaling
/// without upscaling and returning `None` if `recorded_crop` is empty or exceeds `plan.display_crop`.
#[must_use]
pub(crate) fn reconcile_plan_with_recorded_crop(
    plan: &FinishingPlan,
    recorded_crop: PixelSize,
) -> Option<FinishingPlan> {
    let planned = plan.display_crop.size();
    if recorded_crop.is_empty()
        || recorded_crop.width > planned.width
        || recorded_crop.height > planned.height
    {
        return None;
    }
    Some(clamp_plan_to_trimmed_display(*plan, recorded_crop))
}

fn try_develop_scene_linear_bayer_fused_for_geometry(
    cfa_f32: &[f32],
    size: PixelSize,
    cfa: BayerCfa,
    sl: &std::sync::Arc<SceneLinearRawPayload>,
    (region, orientation, finished_plan, ungraded_policy, options, dng_noise): (
        PixelRect,
        TiffOrientation,
        Option<FinishingPlan>,
        UngradedPreviewPolicy,
        super::RawDevelopOptions,
        Option<crate::pipeline::dng_opcode::DngNoiseModel>,
    ),
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<Option<DevelopedImage>, CaptureError> {
    if options.non_default_bayer_demosaic().is_some() || region != PixelRect::full(size) {
        return Ok(None);
    }
    if let Some(plan) = finished_plan {
        return super::mosaic_develop::try_develop_finished_scene_linear_bayer_fused_gpu(
            cfa_f32,
            size,
            cfa,
            sl,
            (plan, orientation, ungraded_policy, dng_noise),
            recipe,
            stock_id,
        );
    }
    if !ungraded_policy.includes_ungraded() && orientation == TiffOrientation::TopLeft {
        return Ok(
            super::mosaic_develop::try_develop_scene_linear_bayer_fused_gpu(
                cfa_f32, size, cfa, sl, recipe, stock_id, dng_noise,
            ),
        );
    }
    Ok(None)
}

pub(super) fn develop_aligned_scene_linear_mosaic(
    aligned: &AlignedMosaic,
    sl: &std::sync::Arc<SceneLinearRawPayload>,
    (region, orientation): (PixelRect, TiffOrientation),
    (finished_plan, ungraded_policy, options): (
        Option<FinishingPlan>,
        UngradedPreviewPolicy,
        super::RawDevelopOptions,
    ),
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<DevelopedImage, CaptureError> {
    let size = aligned.aligned_size;
    let even_crop = if sl.calibration.stage3_lens.trim_bounds().is_some()
        || (recipe.lens_correction.is_auto() && !sl.calibration.stage3_lens.is_empty())
    {
        PixelRect::full(size)
    } else {
        even_enclosing_rggb_crop(region, size)
    };
    let even_size = even_crop.size();
    let sub_region = PixelRect {
        x: region.x.saturating_sub(even_crop.x),
        y: region.y.saturating_sub(even_crop.y),
        ..region
    };
    let cropped_cfa = slice_or_extract_cfa_f32_crop(&sl.cfa_f32, size, even_crop)?;
    let mut timer = super::mosaic_develop::MosaicSubstageTimer::start();
    if let Some(dev) = try_develop_scene_linear_bayer_fused_for_geometry(
        &cropped_cfa,
        even_size,
        BayerCfa::Rggb,
        sl,
        (
            sub_region,
            orientation,
            finished_plan,
            ungraded_policy,
            options,
            aligned.dng_noise,
        ),
        recipe,
        stock_id,
    )? {
        timer.log_fused(&dev.execution_backend, even_size);
        return Ok(dev);
    }
    let _fused_probe_ms = timer.lap();
    let ca_poly = estimate_scaled_auto_ca_polynomial(
        &cropped_cfa,
        even_size.width,
        even_size.height,
        BayerCfa::Rggb,
        recipe.effective_raw_auto_ca_amount(),
    );
    let ca_ms = timer.lap();
    let pre_ca_active = ca_poly.is_some();
    let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
    let (cam_rgb, demosaic_size) = demosaic_rggb_scene_linear_with_options_gpu_or_cpu(
        &cropped_cfa,
        (even_size.width, even_size.height),
        BayerCfa::Rggb,
        recipe,
        aligned.dng_noise,
        ca_poly,
        options,
    )?;
    let demosaic_ms = timer.lap();
    drop(cropped_cfa);
    crate::workload_priority::yield_to_live_preview_if_active();
    let (rec2020_plane, plane_size, grade_region, grade_orientation) =
        convert_aligned_cam_rgb_to_rec2020(
            cam_rgb,
            sl,
            (size, even_crop, demosaic_size),
            (sub_region, orientation),
            (finished_plan, recipe),
        );
    let matrix_ms = timer.lap();
    let (post_vst_recipe, scaled_noise) = super::mosaic_develop::prepare_post_vst_recipe_and_noise(
        recipe,
        pre_ca_active,
        aligned.dng_noise,
        sl.calibration.baseline_exposure_gain,
        (even_size, demosaic_size),
    );
    let clamped_plan = clamp_finished_plan_to_trimmed_region(
        finished_plan,
        grade_region.size(),
        grade_orientation,
    );
    let developed = crop_orient_and_grade_scene_rec2020_plane(
        rec2020_plane,
        FloatPlaneGradeSpec {
            size: plane_size,
            region: grade_region,
            orientation: grade_orientation,
            finished_plan: clamped_plan,
            ungraded_policy,
            dng_noise: scaled_noise,
        },
        &post_vst_recipe,
        stock_id,
    )?;
    timer.log_unfused(
        &developed.execution_backend,
        even_size,
        SceneLinearRawPayload::has_post_demosaic_opcodes_arc(sl),
        (ca_ms, demosaic_ms, matrix_ms),
    );
    Ok(developed)
}

fn convert_aligned_cam_rgb_to_rec2020(
    mut cam_rgb: Vec<[f32; RGB_CHANNELS]>,
    sl: &std::sync::Arc<SceneLinearRawPayload>,
    (full_size, even_crop, demosaic_size): (PixelSize, PixelRect, PixelSize),
    (sub_region, orientation): (PixelRect, TiffOrientation),
    (finished_plan, recipe): (Option<FinishingPlan>, &FilmRecipe),
) -> (
    Vec<[f32; RGB_CHANNELS]>,
    PixelSize,
    PixelRect,
    TiffOrientation,
) {
    let even_size = even_crop.size();
    if even_crop == PixelRect::full(full_size) {
        let defer = super::mosaic_develop::should_defer_stage3_orientation_for_sensor_space_grade(
            finished_plan,
            orientation,
            recipe,
        );
        let stage3_orient = if defer {
            TiffOrientation::TopLeft
        } else {
            orientation
        };
        let (plane, sz, rect, resolved) =
            super::profile_eval::apply_stage3_and_matrix_for_demosaic_size(
                cam_rgb,
                sl,
                (even_size, demosaic_size),
                (sub_region, stage3_orient),
                (recipe.lens_correction.is_auto(), None),
            );
        return (plane, sz, rect, if defer { orientation } else { resolved });
    }
    let eff_sub = if demosaic_size == even_size {
        super::profile_eval::apply_cropped_opcode_list3(
            &sl.opcode_list_3,
            full_size,
            even_crop,
            &mut cam_rgb,
        );
        sub_region
    } else {
        super::profile_eval::apply_cropped_half_size_opcode_list3(
            &sl.opcode_list_3,
            full_size,
            even_crop,
            demosaic_size,
            &mut cam_rgb,
        );
        scale_rect_to_half_size(sub_region, demosaic_size)
    };
    transform_camera_rgb_to_linear_rec2020_in_place_simd(
        &mut cam_rgb,
        &sl.calibration.cam_to_rec2020_d65,
        sl.calibration.baseline_exposure_gain,
    );
    dng_io::guard_out_of_locus_rec2020_in_place_simd(&mut cam_rgb);
    (cam_rgb, demosaic_size, eff_sub, orientation)
}

pub(super) fn develop_fallback_scene_linear_mosaic(
    mosaic: &crate::pipeline::negative::RawMosaic,
    sl: &std::sync::Arc<SceneLinearRawPayload>,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    (geometry, ungraded_policy, options): (
        OutputGeometry,
        UngradedPreviewPolicy,
        super::RawDevelopOptions,
    ),
) -> Result<DevelopedImage, CaptureError> {
    let (region, orientation) = resolve_direct_geometry(mosaic.size, geometry)?;
    let finished_plan = match geometry {
        OutputGeometry::Finished(plan) => Some(plan),
        OutputGeometry::Stored | OutputGeometry::OrientedStored(_) => None,
    };
    if let Some(dev) = try_develop_scene_linear_bayer_fused_for_geometry(
        &sl.cfa_f32,
        mosaic.size,
        mosaic.cfa,
        sl,
        (
            region,
            orientation,
            finished_plan,
            ungraded_policy,
            options,
            mosaic.dng_noise,
        ),
        recipe,
        stock_id,
    )? {
        return Ok(dev);
    }
    let ca_poly = estimate_scaled_auto_ca_polynomial(
        &sl.cfa_f32,
        mosaic.size.width,
        mosaic.size.height,
        mosaic.cfa,
        recipe.effective_raw_auto_ca_amount(),
    );
    let pre_ca_active = ca_poly.is_some();
    let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
    let (cam_rgb, demosaic_size) = demosaic_rggb_scene_linear_with_options_gpu_or_cpu(
        &sl.cfa_f32,
        (mosaic.size.width, mosaic.size.height),
        mosaic.cfa,
        recipe,
        mosaic.dng_noise,
        ca_poly,
        options,
    )?;
    let (rec2020_plane, plane_size, grade_region, grade_orientation) =
        super::profile_eval::apply_stage3_and_matrix_for_demosaic_size(
            cam_rgb,
            sl,
            (mosaic.size, demosaic_size),
            (region, orientation),
            (recipe.lens_correction.is_auto(), None),
        );
    let post_vst_recipe = FilmRecipe {
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        chromatic_aberration_amount: if pre_ca_active {
            0.0
        } else {
            recipe.chromatic_aberration_amount
        },
        ..recipe.clone()
    };
    let clamped_plan = clamp_finished_plan_to_trimmed_region(
        finished_plan,
        grade_region.size(),
        grade_orientation,
    );
    let scaled_noise = mosaic.dng_noise.map(|nm| {
        let gained = nm.with_linear_gain(sl.calibration.baseline_exposure_gain);
        if demosaic_size == mosaic.size {
            gained
        } else {
            gained.with_area_downscale(
                (mosaic.size.width, mosaic.size.height),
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
            ungraded_policy,
            dng_noise: scaled_noise,
        },
        &post_vst_recipe,
        stock_id,
    )
}

pub(crate) fn decode_tiff_rgb32f_plane(
    bytes: &[u8],
    raw_err: &CaptureError,
) -> Result<(Vec<[f32; RGB_CHANNELS]>, PixelSize), CaptureError> {
    let img = load_image_from_memory_with_format_bounded(bytes, image::ImageFormat::Tiff).map_err(
        |tiff_err| {
            CaptureError::new(
                CaptureErrorKind::Decode,
                format!("RAW decode error: {raw_err}; fallback TIFF decode failed: {tiff_err}"),
            )
        },
    )?;
    let rgb32f = img.to_rgb32f();
    let size = PixelSize {
        width: rgb32f.width(),
        height: rgb32f.height(),
    };
    let float_plane = rgb32f
        .into_raw()
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .map(|&[r, g, b]| [r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0)])
        .collect();
    Ok((float_plane, size))
}

fn develop_tiff_fallback_with_finishing(
    bytes: &[u8],
    raw_err: &CaptureError,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    finishing: Option<CaptureFinishing>,
    fallback_geometry: OutputGeometry,
) -> Result<DevelopedImage, CaptureError> {
    let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
    let (float_plane, size) = decode_tiff_rgb32f_plane(bytes, raw_err)?;
    let geometry = match finishing {
        Some(spec) => OutputGeometry::Finished(plan_finishing(size, spec)?),
        None => fallback_geometry,
    };
    let (region, orientation) = resolve_direct_geometry(size, geometry)?;
    let finished_plan = match geometry {
        OutputGeometry::Finished(plan) => Some(plan),
        OutputGeometry::Stored | OutputGeometry::OrientedStored(_) => None,
    };
    crop_orient_and_grade_float_plane(
        float_plane,
        FloatPlaneGradeSpec {
            size,
            region,
            orientation,
            finished_plan,
            ungraded_policy: UngradedPreviewPolicy::Include,
            dng_noise: Some(resolve_dng_noise_model(bytes, recipe.iso)),
        },
        recipe,
        stock_id,
    )
}

pub(crate) fn develop_linear_raw_decoded(
    decoded: crate::pipeline::negative::DecodedLinearRawDng,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    finishing: Option<CaptureFinishing>,
    fallback_geometry: OutputGeometry,
) -> Result<DevelopedImage, CaptureError> {
    let size = decoded.size;
    let pre_ca_applied = decoded.pre_ca_applied;
    let ev_gain = decoded.calibration.baseline_exposure_gain;
    let dng_noise = decoded.dng_noise.map(|nm| nm.with_linear_gain(ev_gain));
    let plane_rec2020 = decoded.into_plane_rec2020_for_recipe(recipe);
    let post_vst_recipe = FilmRecipe {
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        chromatic_aberration_amount: if pre_ca_applied {
            0.0
        } else {
            recipe.chromatic_aberration_amount
        },
        ..recipe.clone()
    };
    let geometry = match finishing {
        Some(spec) => OutputGeometry::Finished(plan_finishing(size, spec)?),
        None => fallback_geometry,
    };
    let (region, orientation) = resolve_direct_geometry(size, geometry)?;
    let finished_plan = match geometry {
        OutputGeometry::Finished(plan) => Some(plan),
        OutputGeometry::Stored | OutputGeometry::OrientedStored(_) => None,
    };
    crop_orient_and_grade_scene_rec2020_plane(
        plane_rec2020,
        FloatPlaneGradeSpec {
            size,
            region,
            orientation,
            finished_plan,
            ungraded_policy: UngradedPreviewPolicy::Include,
            dng_noise,
        },
        &post_vst_recipe,
        stock_id,
    )
}

/// Develops a RAW/DNG byte buffer in upright sensor orientation while applying `framing`
/// (`crop_factor` + `aspect`) **before** grading so optical effects and aspect crops match
/// `develop_raw_capture` 1:1 (including `cpp == 3` `LinearRaw` Apple `ProRAW` / `ExpertRAW` DNGs).
///
/// # Errors
///
/// Returns [`CaptureError`] if decoding, framing, or development fails.
pub fn develop_raw_with_framing(
    bytes: &[u8],
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    framing: FramingSpec,
) -> Result<DevelopedImage, CaptureError> {
    const ACTIVE_CROP_EPSILON: f32 = 1e-4;
    if framing.aspect == AspectFrame::Native
        && framing.crop_factor <= MIN_CROP_FACTOR + ACTIVE_CROP_EPSILON
    {
        return develop_raw_or_fallback(bytes, recipe, stock_id, OutputGeometry::Stored);
    }
    crate::workload_priority::run_in_background_photo_pool(|| {
        let orientation = extract_dng_tiff_orientation(bytes);
        let finishing = CaptureFinishing {
            framing,
            orientation,
            output: OutputResolution::Native,
            gps: None,
            preview_exposure_match: None,
        };
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        if let Some(lr_res) =
            super::xtrans_dispatch::try_decode_linear_raw_or_xtrans_dng(bytes, recipe)
        {
            return develop_linear_raw_decoded(
                lr_res?,
                recipe,
                stock_id,
                Some(finishing),
                OutputGeometry::Stored,
            );
        }
        if let Some(prof_res) = super::profile_eval::try_develop_bayer_dng_with_profile_tables(
            bytes,
            recipe,
            stock_id,
            Some(finishing),
            OutputGeometry::Stored,
            super::RawDevelopOptions::default(),
        ) {
            return prof_res;
        }
        match decode_and_normalize_mosaic_with_recipe(bytes, recipe) {
            Ok(mosaic) => {
                let noise = super::profile_eval::resolve_bayer_mosaic_noise_model(
                    bytes, &mosaic, recipe.iso,
                );
                let mosaic = mosaic.with_dng_noise(Some(noise));
                let plan = plan_finishing(mosaic.size, finishing)?;
                develop_mosaic(&mosaic, recipe, stock_id, OutputGeometry::Finished(plan))
            }
            Err(raw_err) => {
                log::warn!(
                    "Bayer raw decode failed ({raw_err}); attempting framed fallback TIFF/RGB decoding"
                );
                develop_tiff_fallback_with_finishing(
                    bytes,
                    &raw_err,
                    recipe,
                    stock_id,
                    Some(finishing),
                    OutputGeometry::Stored,
                )
            }
        }
    })
}

/// Develops a RAW/DNG byte buffer, supporting Bayer CFA DNGs, `cpp == 3` `LinearRaw` DNGs,
/// and fallback 32-bit float TIFFs.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Decode`] if all RAW and fallback TIFF decoders fail.
pub fn develop_raw_or_fallback(
    bytes: &[u8],
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    geometry: OutputGeometry,
) -> Result<DevelopedImage, CaptureError> {
    develop_raw_or_fallback_with_options(
        bytes,
        recipe,
        stock_id,
        geometry,
        super::RawDevelopOptions::default(),
    )
}

/// Develops a RAW/DNG byte buffer with explicit [`super::RawDevelopOptions`] (`--demosaic`).
///
/// When `options.demosaic_method` is `None` or `Some(DemosaicMethod::Rcd)` on a `2×2` Bayer RAW,
/// executes the bit-identical GPU RCD / fused / tiled fast path; when `Some(Mhc | NeuralJoint |
/// HalfSize)`, runs the requested demosaic while preserving full `OpcodeList1/2/3`, Stage-3 lens
/// warp/vignette/`TrimBounds`, `ProfileGainTableMap`, `ProfileHueSatMap`/`ProfileLookTable`,
/// lateral `auto_ca`, and ISO/TS 21496-1 `scene_gain_map`. Fails loudly on `6×6` X-Trans,
/// 3-channel `LinearRaw`, and fallback RGB TIFF inputs when `--demosaic` is specified.
///
/// # Errors
///
/// Returns [`CaptureError`] if decoding, `--demosaic` validation, or development fails.
pub fn develop_raw_or_fallback_with_options(
    bytes: &[u8],
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    geometry: OutputGeometry,
    options: super::RawDevelopOptions,
) -> Result<DevelopedImage, CaptureError> {
    crate::workload_priority::run_in_background_photo_pool(|| {
        let resolved_geometry = match geometry {
            OutputGeometry::Stored => {
                OutputGeometry::OrientedStored(extract_dng_tiff_orientation(bytes))
            }
            other => other,
        };
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        if let Some(lr_res) =
            super::xtrans_dispatch::try_decode_linear_raw_or_xtrans_dng_with_options(
                bytes, recipe, options,
            )
        {
            return develop_linear_raw_decoded(lr_res?, recipe, stock_id, None, resolved_geometry);
        }
        if let Some(prof_res) = super::profile_eval::try_develop_bayer_dng_with_profile_tables(
            bytes,
            recipe,
            stock_id,
            None,
            resolved_geometry,
            options,
        ) {
            return prof_res;
        }
        match decode_and_normalize_mosaic_with_recipe(bytes, recipe) {
            Ok(mosaic) => {
                let noise = super::profile_eval::resolve_bayer_mosaic_noise_model(
                    bytes, &mosaic, recipe.iso,
                );
                let mosaic = mosaic.with_dng_noise(Some(noise));
                super::develop_mosaic_with_options(
                    &mosaic,
                    recipe,
                    stock_id,
                    resolved_geometry,
                    UngradedPreviewPolicy::Include,
                    options,
                )
            }
            Err(raw_err) => {
                if let Some(method) = options.demosaic_method {
                    return Err(CaptureError::new(
                        CaptureErrorKind::UnsupportedFormat,
                        format!(
                            "--demosaic {} cannot be applied to non-Bayer input ({raw_err})",
                            super::RawDevelopOptions::demosaic_flag_name(method)
                        ),
                    ));
                }
                log::warn!(
                    "Bayer raw decode failed ({raw_err}); attempting fallback TIFF/RGB decoding"
                );
                develop_tiff_fallback_with_finishing(
                    bytes,
                    &raw_err,
                    recipe,
                    stock_id,
                    None,
                    resolved_geometry,
                )
            }
        }
    })
}
