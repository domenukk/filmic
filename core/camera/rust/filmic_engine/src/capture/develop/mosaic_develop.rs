//! Aligned and fallback Bayer mosaic development helpers for [`super::develop_mosaic`].

use super::{
    DevelopedImage, FloatPlaneGradeSpec, OutputGeometry, check_plan_matches,
    crop_orient_and_grade_float_plane, develop_error,
    downsample::{
        UngradedPreviewPolicy, build_fused_bayer_finish_spec,
        crop_orient_and_downsample_rgb_buffer, downsample_float_plane_to_size,
        downsample_ui_preview_rgb_buffer,
    },
    empty_rgb_buffer,
    linear_raw::{
        build_ungraded_scene_rec2020_rgb_buffer_owned, develop_aligned_scene_linear_mosaic,
        develop_fallback_scene_linear_mosaic,
    },
    preview_and_import::extract_bayer_2x2_superpixel_unclipped_rgb_f32,
    resolve_direct_geometry,
};
use crate::{
    capture::{
        error::{CaptureError, CaptureErrorKind},
        finishing::FinishingPlan,
        image_ops::crop_and_orient,
        transform::{PixelRect, PixelSize, TiffOrientation},
    },
    color_science::filmic_hdr::{FILMIC_HDR_HEADROOM_EPSILON, sanitize_filmic_hdr_headroom},
    constants::RGB_CHANNELS,
    gpu_bayer_calibrate::demosaic_rggb_f32_gpu_or_fallback_with_noise,
    pipeline::{
        RgbBuffer,
        cfa::BayerCfa,
        grading::{
            grade_bayer_rggb_finished_gpu_with_noise,
            grade_scene_rec2020_plane_owned_with_noise_or_fallback,
        },
        negative::{
            AlignedMosaic, RawMosaic, SceneLinearRawPayload,
            transform_camera_rgb_to_linear_rec2020_in_place_simd,
        },
        raw::demosaic_bayer_u16_phase_aware_f32_for_recipe,
    },
    presets::{FilmStockId, resolve_active_lut},
    recipe::FilmRecipe,
};

const MIN_FUSED_BAYER_DIM: u32 = 4;
pub(super) const BAYER_CROP_HALO_PX: u32 = 16;

pub(super) fn recipe_is_orientation_invariant(recipe: &FilmRecipe) -> bool {
    recipe.is_orientation_invariant()
}

pub(super) fn even_enclosing_rggb_crop(region: PixelRect, size: PixelSize) -> PixelRect {
    even_enclosing_rggb_crop_with_halo(region, size, BAYER_CROP_HALO_PX)
}

pub(super) fn even_enclosing_rggb_crop_with_halo(
    region: PixelRect,
    size: PixelSize,
    halo_px: u32,
) -> PixelRect {
    if region == PixelRect::full(size) {
        return region;
    }
    let even_x = region.x.saturating_sub(halo_px) & !1;
    let even_y = region.y.saturating_sub(halo_px) & !1;
    let raw_end_x = region
        .x
        .saturating_add(region.width)
        .saturating_add(halo_px)
        .min(size.width);
    let raw_end_y = region
        .y
        .saturating_add(region.height)
        .saturating_add(halo_px)
        .min(size.height);
    let even_end_x = if raw_end_x < size.width {
        raw_end_x.saturating_add(1) & !1
    } else {
        size.width
    };
    let even_end_y = if raw_end_y < size.height {
        raw_end_y.saturating_add(1) & !1
    } else {
        size.height
    };
    PixelRect {
        x: even_x,
        y: even_y,
        width: even_end_x.saturating_sub(even_x),
        height: even_end_y.saturating_sub(even_y),
    }
}

pub(super) fn slice_or_extract_bayer_u16_le_crop(
    samples_le: &[u8],
    size: PixelSize,
    crop: PixelRect,
) -> Result<std::borrow::Cow<'_, [u8]>, CaptureError> {
    const BYTES_PER_BAYER_SAMPLE: usize = 2;
    if crop == PixelRect::full(size) {
        return Ok(std::borrow::Cow::Borrowed(samples_le));
    }
    let src_row_bytes = (size.width as usize).saturating_mul(BYTES_PER_BAYER_SAMPLE);
    let dst_row_bytes = (crop.width as usize).saturating_mul(BYTES_PER_BAYER_SAMPLE);
    let total_bytes = (crop.height as usize).saturating_mul(dst_row_bytes);
    let mut out = Vec::with_capacity(total_bytes);
    let x_offset_bytes = (crop.x as usize).saturating_mul(BYTES_PER_BAYER_SAMPLE);
    for row in 0..(crop.height as usize) {
        let src_y = (crop.y as usize).saturating_add(row);
        let src_start = src_y
            .saturating_mul(src_row_bytes)
            .saturating_add(x_offset_bytes);
        let src_end = src_start.saturating_add(dst_row_bytes);
        let row_slice = samples_le.get(src_start..src_end).ok_or_else(|| {
            CaptureError::new(
                CaptureErrorKind::InvalidInput,
                format!("Bayer crop {crop:?} exceeds mosaic {size:?}"),
            )
        })?;
        out.extend_from_slice(row_slice);
    }
    Ok(std::borrow::Cow::Owned(out))
}

#[derive(Clone, Copy)]
struct AlignedFusedCropSpec {
    even_crop: PixelRect,
    sub_region: PixelRect,
    orientation: TiffOrientation,
    finished_plan: Option<FinishingPlan>,
    ungraded_policy: UngradedPreviewPolicy,
}

fn try_develop_aligned_mosaic_fused_gpu(
    aligned: &AlignedMosaic,
    crop_spec: AlignedFusedCropSpec,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<Option<DevelopedImage>, CaptureError> {
    let even_size = crop_spec.even_crop.size();
    let cropped_le = slice_or_extract_bayer_u16_le_crop(
        &aligned.samples_le,
        aligned.aligned_size,
        crop_spec.even_crop,
    )?;
    let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
    let lut = resolve_active_lut(stock_id).map(|l| l.floats);
    let (output_size, preview_size, ungraded_size, finished_crop) =
        if let Some(plan) = crop_spec.finished_plan {
            let ungr = crop_spec
                .ungraded_policy
                .includes_ungraded()
                .then_some(plan.preview_size);
            (
                plan.output_size,
                Some(plan.preview_size),
                ungr,
                Some(plan.display_crop.size()),
            )
        } else {
            let full_size = crop_spec
                .orientation
                .display_size(crop_spec.sub_region.size());
            let ungr = crop_spec
                .ungraded_policy
                .includes_ungraded()
                .then_some(full_size);
            (full_size, None, ungr, None)
        };
    let fused_spec = build_fused_bayer_finish_spec(
        crop_spec.sub_region,
        crop_spec.orientation,
        output_size,
        ungraded_size,
    );
    let Some((gpu_out, execution_backend)) = grade_bayer_rggb_finished_gpu_with_noise(
        &cropped_le,
        (even_size.width, even_size.height),
        recipe,
        lut.as_deref().map(Vec::as_slice),
        stock_id,
        fused_spec,
        aligned.dng_noise,
    ) else {
        return Ok(None);
    };
    drop(cropped_le);
    let graded = RgbBuffer {
        width: output_size.width,
        height: output_size.height,
        pixels: gpu_out.output_rgb,
    };
    let precomputed_preview = match preview_size {
        Some(ps) => Some(downsample_ui_preview_rgb_buffer(&graded, ps)?),
        None => None,
    };
    let ungraded = match (ungraded_size, gpu_out.ungraded_rgb) {
        (Some(us), Some(pixels)) => RgbBuffer {
            width: us.width,
            height: us.height,
            pixels,
        },
        _ => empty_rgb_buffer(),
    };
    Ok(Some(DevelopedImage {
        graded,
        ungraded,
        execution_backend,
        precomputed_preview,
        finished_display_crop_size: finished_crop,
        scene_gain_map: None,
    }))
}

pub(super) fn develop_aligned_mosaic(
    aligned: AlignedMosaic,
    original_size: PixelSize,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    (geometry, ungraded_policy, options): (
        OutputGeometry,
        UngradedPreviewPolicy,
        super::RawDevelopOptions,
    ),
) -> Result<DevelopedImage, CaptureError> {
    let (region, orientation, finished_plan) = match geometry {
        OutputGeometry::Stored => (
            PixelRect::full(aligned.aligned_size),
            aligned.alignment.inverse(),
            None,
        ),
        OutputGeometry::OrientedStored(embedded_orientation) => (
            PixelRect::full(aligned.aligned_size),
            aligned.alignment.inverse().then(embedded_orientation),
            None,
        ),
        OutputGeometry::Finished(plan) => {
            check_plan_matches(&plan, original_size)?;
            (
                aligned
                    .alignment
                    .stored_to_display_rect(plan.sensor_crop, original_size)?,
                aligned.alignment.inverse().then(plan.orientation),
                Some(plan),
            )
        }
    };
    if let Some(ref sl) = aligned.scene_linear {
        return develop_aligned_scene_linear_mosaic(
            &aligned,
            sl,
            (region, orientation),
            (finished_plan, ungraded_policy, options),
            recipe,
            stock_id,
        );
    }
    if let Some(method) = options.non_default_bayer_demosaic() {
        return Err(CaptureError::new(
            CaptureErrorKind::UnsupportedFormat,
            format!(
                "--demosaic {} requires a calibrated scene-linear Bayer RAW/DNG negative",
                super::RawDevelopOptions::demosaic_flag_name(method)
            ),
        ));
    }

    let size = aligned.aligned_size;
    let dng_noise = aligned.dng_noise;
    let even_crop = even_enclosing_rggb_crop(region, size);
    let even_size = even_crop.size();
    let sub_region = PixelRect {
        x: region.x.saturating_sub(even_crop.x),
        y: region.y.saturating_sub(even_crop.y),
        width: region.width,
        height: region.height,
    };
    if even_size.width >= MIN_FUSED_BAYER_DIM
        && even_size.height >= MIN_FUSED_BAYER_DIM
        && recipe_is_orientation_invariant(recipe)
    {
        let crop_spec = AlignedFusedCropSpec {
            even_crop,
            sub_region,
            orientation,
            finished_plan,
            ungraded_policy,
        };
        if let Some(developed) =
            try_develop_aligned_mosaic_fused_gpu(&aligned, crop_spec, recipe, stock_id)?
        {
            return Ok(developed);
        }
    }
    let cropped_le = slice_or_extract_bayer_u16_le_crop(&aligned.samples_le, size, even_crop)?;
    let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
    let demosaiced_f32 = demosaic_rggb_f32_gpu_or_fallback_with_noise(
        &cropped_le,
        even_size.width,
        even_size.height,
        recipe,
        dng_noise,
    )
    .map_err(|err| develop_error(&err))?;
    drop(cropped_le);
    drop(aligned);
    crop_orient_and_grade_float_plane(
        demosaiced_f32,
        FloatPlaneGradeSpec {
            size: even_size,
            region: sub_region,
            orientation,
            finished_plan,
            ungraded_policy,
            dng_noise,
        },
        recipe,
        stock_id,
    )
}

pub(super) fn develop_fallback_mosaic(
    mosaic: &RawMosaic,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    (geometry, ungraded_policy, options): (
        OutputGeometry,
        UngradedPreviewPolicy,
        super::RawDevelopOptions,
    ),
) -> Result<DevelopedImage, CaptureError> {
    if let Some(ref sl) = mosaic.scene_linear {
        return develop_fallback_scene_linear_mosaic(
            mosaic,
            sl,
            recipe,
            stock_id,
            (geometry, ungraded_policy, options),
        );
    }
    if let Some(method) = options.non_default_bayer_demosaic() {
        return Err(CaptureError::new(
            CaptureErrorKind::UnsupportedFormat,
            format!(
                "--demosaic {} requires a calibrated scene-linear Bayer RAW/DNG negative",
                super::RawDevelopOptions::demosaic_flag_name(method)
            ),
        ));
    }
    let (region, orientation) = resolve_direct_geometry(mosaic.size, geometry)?;
    let finished_plan = match geometry {
        OutputGeometry::Finished(plan) => Some(plan),
        OutputGeometry::Stored | OutputGeometry::OrientedStored(_) => None,
    };
    let PixelSize { width, height } = mosaic.size;
    let raw_le = mosaic.to_le_bytes();
    let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
    let demosaiced_f32 = demosaic_bayer_u16_phase_aware_f32_for_recipe(
        &raw_le,
        width,
        height,
        mosaic.cfa,
        recipe,
        mosaic.dng_noise,
    )
    .map_err(|err| develop_error(&err))?;
    crop_orient_and_grade_float_plane(
        demosaiced_f32,
        FloatPlaneGradeSpec {
            size: mosaic.size,
            region,
            orientation,
            finished_plan,
            ungraded_policy,
            dng_noise: mosaic.dng_noise,
        },
        &recipe.for_rgb_input(),
        stock_id,
    )
}

pub(super) struct MosaicSubstageTimer(crate::constants::Stopwatch);

impl MosaicSubstageTimer {
    pub(super) fn start() -> Self {
        Self(crate::constants::Stopwatch::start())
    }

    pub(super) fn lap(&mut self) -> f64 {
        let elapsed = self.0.elapsed_ms_f64();
        self.0 = crate::constants::Stopwatch::start();
        elapsed
    }

    pub(super) fn log_fused(&self, backend: &str, size: PixelSize) {
        let msg = format!(
            "capture sub-stage mosaic-fused ({backend}, {}x{}): {:.1}ms",
            size.width,
            size.height,
            self.0.elapsed_ms_f64(),
        );
        log::debug!("{msg}");
        crate::perf_trace::write_log(&msg);
    }

    pub(super) fn log_unfused(
        &self,
        backend: &str,
        size: PixelSize,
        has_opcodes: bool,
        (ca_ms, demosaic_ms, matrix_ms): (f64, f64, f64),
    ) {
        let grade_ms = self.0.elapsed_ms_f64();
        let msg = format!(
            "capture sub-stage mosaic-unfused ({backend}, {}x{}, opcodes={has_opcodes}): ca={ca_ms:.1}ms demosaic={demosaic_ms:.1}ms matrix={matrix_ms:.1}ms grade={grade_ms:.1}ms",
            size.width, size.height,
        );
        log::debug!("{msg}");
        crate::perf_trace::write_log(&msg);
    }
}

pub(super) fn prepare_post_vst_recipe_and_noise(
    recipe: &FilmRecipe,
    pre_ca_active: bool,
    dng_noise: Option<crate::pipeline::dng_opcode::DngNoiseModel>,
    baseline_exposure_gain: f32,
    (even_size, demosaic_size): (PixelSize, PixelSize),
) -> (
    FilmRecipe,
    Option<crate::pipeline::dng_opcode::DngNoiseModel>,
) {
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
    let scaled_noise = dng_noise.map(|nm| {
        let gained = nm.with_linear_gain(baseline_exposure_gain);
        if demosaic_size == even_size {
            gained
        } else {
            gained.with_area_downscale(
                (even_size.width, even_size.height),
                (demosaic_size.width, demosaic_size.height),
            )
        }
    });
    (post_vst_recipe, scaled_noise)
}

pub(super) fn should_defer_stage3_orientation_for_sensor_space_grade(
    finished_plan: Option<FinishingPlan>,
    orientation: TiffOrientation,
    recipe: &FilmRecipe,
) -> bool {
    orientation != TiffOrientation::TopLeft
        && finished_plan.is_some_and(|plan| plan.output_size == plan.display_crop.size())
        && recipe_is_orientation_invariant(recipe)
        && sanitize_filmic_hdr_headroom(recipe.hdr_headroom) < FILMIC_HDR_HEADROOM_EPSILON
}

fn resolve_fused_scene_linear_bayer_pipeline(
    size: PixelSize,
    sl: &std::sync::Arc<SceneLinearRawPayload>,
    recipe: &FilmRecipe,
) -> Option<(
    std::sync::Arc<crate::gpu_compute_kernels::FilmicComputePipeline>,
    &'static str,
)> {
    if size.width < MIN_FUSED_BAYER_DIM
        || size.height < MIN_FUSED_BAYER_DIM
        || crate::pipeline::grading::extensions::has_pregrade_spatial_edits(recipe)
        || recipe.has_active_local_mask_overlays()
        || sanitize_filmic_hdr_headroom(recipe.hdr_headroom) >= FILMIC_HDR_HEADROOM_EPSILON
        || SceneLinearRawPayload::has_active_post_demosaic_opcodes_arc(
            sl,
            recipe.lens_correction.is_auto(),
        )
    {
        return None;
    }
    crate::pipeline::grading::ensure_compute_pipeline_ready();
    let (pipeline, backend_name) = crate::pipeline::grading::try_get_compute_pipeline()?;
    if !crate::pipeline::grading::is_hardware_gpu_device(pipeline.device()) {
        return None;
    }
    Some((pipeline, backend_name))
}

fn run_scene_linear_bayer_fused_gpu(
    pipeline: &crate::gpu_compute_kernels::FilmicComputePipeline,
    backend_name: &'static str,
    cfa_f32: &[f32],
    (size, cfa): (PixelSize, BayerCfa),
    sl: &std::sync::Arc<SceneLinearRawPayload>,
    (recipe, stock_id, dng_noise): (
        &FilmRecipe,
        Option<FilmStockId>,
        Option<crate::pipeline::dng_opcode::DngNoiseModel>,
    ),
) -> Option<DevelopedImage> {
    let mut effective_recipe = recipe.for_raw_input();
    let (_resolved_stock_id, resolved_lut) =
        crate::pipeline::grading::extensions::resolve_stock_and_blended_lut(
            &mut effective_recipe,
            stock_id,
            None,
        );
    let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
    let graded = match pipeline.process_scene_linear_bayer_with_noise(
        &crate::gpu_compute_kernels::SceneLinearBayerInput {
            cfa_f32,
            width: size.width,
            height: size.height,
            cfa,
            cam_to_rec2020: &sl.calibration.cam_to_rec2020_d65,
            baseline_exposure_gain: sl.calibration.baseline_exposure_gain,
        },
        &effective_recipe,
        resolved_lut.as_slice(),
        dng_noise,
    ) {
        Ok(g) => g,
        Err(err) => {
            log::warn!(
                "Fused scene-linear Bayer GPU failed on {backend_name} ({size:?}), falling back: {err}"
            );
            return None;
        }
    };
    Some(DevelopedImage::from_full(
        RgbBuffer {
            width: size.width,
            height: size.height,
            pixels: graded,
        },
        empty_rgb_buffer(),
        backend_name.to_string(),
    ))
}

pub(super) fn try_develop_scene_linear_bayer_fused_gpu(
    cfa_f32: &[f32],
    size: PixelSize,
    cfa: BayerCfa,
    sl: &std::sync::Arc<SceneLinearRawPayload>,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<crate::pipeline::dng_opcode::DngNoiseModel>,
) -> Option<DevelopedImage> {
    let (pipeline, backend_name) = resolve_fused_scene_linear_bayer_pipeline(size, sl, recipe)?;
    run_scene_linear_bayer_fused_gpu(
        &pipeline,
        backend_name,
        cfa_f32,
        (size, cfa),
        sl,
        (recipe, stock_id, dng_noise),
    )
}

fn build_ungraded_preview_from_bayer_superpixels(
    cfa_f32: &[f32],
    size: PixelSize,
    cfa: BayerCfa,
    sl: &SceneLinearRawPayload,
    (orientation, preview_size, recipe, dng_noise): (
        TiffOrientation,
        PixelSize,
        &FilmRecipe,
        Option<crate::pipeline::dng_opcode::DngNoiseModel>,
    ),
) -> Result<Option<RgbBuffer>, CaptureError> {
    let stored_preview = orientation.inverse().display_size(preview_size);
    if stored_preview.width > size.width / 2 || stored_preview.height > size.height / 2 {
        return Ok(None);
    }
    let Some((mut half_cam, half_size)) = extract_bayer_2x2_superpixel_unclipped_rgb_f32(
        cfa_f32,
        size,
        cfa,
        sl.calibration.wb_gains,
        recipe,
        dng_noise,
    ) else {
        return Ok(None);
    };
    transform_camera_rgb_to_linear_rec2020_in_place_simd(
        &mut half_cam,
        &sl.calibration.cam_to_rec2020_d65,
        sl.calibration.baseline_exposure_gain,
    );
    dng_io::guard_out_of_locus_rec2020_in_place_simd(&mut half_cam);
    let preview_plane = downsample_float_plane_to_size(&half_cam, half_size, stored_preview)?;
    let stored_rgb = build_ungraded_scene_rec2020_rgb_buffer_owned(
        preview_plane,
        stored_preview,
        recipe.color_space,
    );
    let upright = if orientation == TiffOrientation::TopLeft {
        stored_rgb
    } else {
        crop_and_orient(stored_rgb, PixelRect::full(stored_preview), orientation)?
    };
    Ok(Some(upright))
}

/// Executes single-pass fused GPU Bayer development (`auto_ca -> RCD -> VST -> deconv+Rec2020 ->
/// pyramid -> blur -> grade -> RGB8`) directly for native-resolution [`OutputGeometry::Finished`]
/// captures when orientation-invariant (or upright) and free of post-demosaic opcodes, avoiding
/// 12 MP+ `RGBA32F` CPU↔GPU round-trips and full-resolution float rotation copies.
pub(super) fn try_develop_finished_scene_linear_bayer_fused_gpu(
    cfa_f32: &[f32],
    size: PixelSize,
    cfa: BayerCfa,
    sl: &std::sync::Arc<SceneLinearRawPayload>,
    (plan, orientation, ungraded_policy, dng_noise): (
        FinishingPlan,
        TiffOrientation,
        UngradedPreviewPolicy,
        Option<crate::pipeline::dng_opcode::DngNoiseModel>,
    ),
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<Option<DevelopedImage>, CaptureError> {
    if plan.output_size != plan.display_crop.size()
        || (orientation != TiffOrientation::TopLeft && !recipe_is_orientation_invariant(recipe))
    {
        return Ok(None);
    }
    // Check all cheap fused-GPU bail-out guards and hardware GPU availability strictly BEFORE
    // running CPU Bayer superpixel downsampling so discarded preview work never executes.
    let Some((pipeline, backend_name)) =
        resolve_fused_scene_linear_bayer_pipeline(size, sl, recipe)
    else {
        return Ok(None);
    };
    let ungraded = if ungraded_policy.includes_ungraded() {
        let Some(prev) = build_ungraded_preview_from_bayer_superpixels(
            cfa_f32,
            size,
            cfa,
            sl,
            (orientation, plan.preview_size, recipe, dng_noise),
        )?
        else {
            return Ok(None);
        };
        prev
    } else {
        empty_rgb_buffer()
    };
    let Some(dev) = run_scene_linear_bayer_fused_gpu(
        &pipeline,
        backend_name,
        cfa_f32,
        (size, cfa),
        sl,
        (recipe, stock_id, dng_noise),
    ) else {
        return Ok(None);
    };
    let output = if orientation == TiffOrientation::TopLeft {
        dev.graded
    } else {
        crop_orient_and_downsample_rgb_buffer(
            &dev.graded,
            PixelRect::full(size),
            orientation,
            plan.output_size,
        )?
    };
    let preview = downsample_ui_preview_rgb_buffer(&output, plan.preview_size)?;
    Ok(Some(DevelopedImage {
        graded: output,
        ungraded,
        execution_backend: dev.execution_backend,
        precomputed_preview: Some(preview),
        finished_display_crop_size: Some(plan.display_crop.size()),
        scene_gain_map: None,
    }))
}

/// Grades a rotated full-sensor `SceneLinearRec2020` float plane directly in sensor orientation
/// when `recipe` is orientation-invariant and HDR gain-map synthesis is inactive, rotating only the
/// compact `RGB8` result instead of allocating a second 12 MP+ `Vec<[f32; 3]>`.
pub(super) fn try_finish_oriented_scene_rec2020_in_sensor_space(
    plane: Vec<[f32; RGB_CHANNELS]>,
    spec: FloatPlaneGradeSpec,
    plan: FinishingPlan,
    raw_recipe: &FilmRecipe,
    lut: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) -> Result<Result<DevelopedImage, Vec<[f32; RGB_CHANNELS]>>, CaptureError> {
    let len_matches =
        usize::try_from(spec.size.pixel_count()).is_ok_and(|pixels| pixels == plane.len());
    if !len_matches
        || spec.orientation == TiffOrientation::TopLeft
        || spec.region != PixelRect::full(spec.size)
        || plan.output_size != plan.display_crop.size()
        || !recipe_is_orientation_invariant(raw_recipe)
        || sanitize_filmic_hdr_headroom(raw_recipe.hdr_headroom) >= FILMIC_HDR_HEADROOM_EPSILON
    {
        return Ok(Err(plane));
    }
    let ungraded = if spec.ungraded_policy.includes_ungraded() {
        let stored_preview = spec.orientation.inverse().display_size(plan.preview_size);
        let preview_plane = downsample_float_plane_to_size(&plane, spec.size, stored_preview)?;
        let stored_rgb = build_ungraded_scene_rec2020_rgb_buffer_owned(
            preview_plane,
            stored_preview,
            raw_recipe.color_space,
        );
        crop_and_orient(
            stored_rgb,
            PixelRect::full(stored_preview),
            spec.orientation,
        )?
    } else {
        empty_rgb_buffer()
    };
    let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
    let (graded_raw, execution_backend) = grade_scene_rec2020_plane_owned_with_noise_or_fallback(
        plane,
        spec.size.width,
        spec.size.height,
        raw_recipe,
        lut,
        stock_id,
        spec.dng_noise,
    );
    let raw_buf = RgbBuffer {
        width: spec.size.width,
        height: spec.size.height,
        pixels: graded_raw,
    };
    let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
    let output = crop_orient_and_downsample_rgb_buffer(
        &raw_buf,
        spec.region,
        spec.orientation,
        plan.output_size,
    )?;
    let preview = downsample_ui_preview_rgb_buffer(&output, plan.preview_size)?;
    Ok(Ok(DevelopedImage {
        graded: output,
        ungraded,
        execution_backend,
        precomputed_preview: Some(preview),
        finished_display_crop_size: Some(plan.display_crop.size()),
        scene_gain_map: None,
    }))
}
