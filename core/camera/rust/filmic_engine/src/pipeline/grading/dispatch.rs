//! GPU-first / CPU-fallback grading and downsampling dispatch entrypoints shared across
//! live preview, still capture, darkroom, video, and CLI pipelines.

#[cfg(not(target_arch = "wasm32"))]
use super::is_cargo_test_process;
#[cfg(any(target_os = "android", target_os = "ios"))]
use super::spawn_live_preview_variant_compile;
use super::{
    CPU_REFERENCE_BACKEND, ensure_compute_pipeline_ready,
    extensions::{
        finish_advanced_color, finish_advanced_color_in_place, finish_advanced_color_with_overlay,
        finish_advanced_color_with_overlay_in_place, has_pregrade_spatial_edits,
        heal_borrowed_float_plane, heal_borrowed_float_plane_with_overlay, heal_borrowed_rgb8,
        heal_borrowed_rgb8_with_overlay, heal_owned_float_plane,
        heal_owned_float_plane_with_overlay, heal_rgb8_in_place, resolve_stock_and_blended_lut,
    },
    is_hardware_gpu_device, note_active_live_preview_pipeline_key, try_get_compute_pipeline,
    try_get_ready_pipeline_or_prewarm_async,
};
use crate::{
    constants::{DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE, RGB_CHANNELS},
    cpu_reference::{
        WaveletDenoiseConfig, WaveletDenoiseRecipeExt, WaveletScaleMode,
        cpu_denoise_vst_atrous_in_place,
        cpu_grade_display_rec2020_plane_owned_with_noise_reference,
        cpu_grade_float_plane_owned_with_noise_reference,
        cpu_grade_float_plane_with_noise_reference, cpu_grade_rgb_into_reference,
        cpu_grade_rgb_reference, cpu_grade_rgb_scope_fast_into,
        cpu_grade_scene_rec2020_plane_owned_with_noise_reference,
        cpu_grade_scene_rec2020_plane_with_noise_reference, try_grade_rgb_live_preview_lut_into,
    },
    gpu_compute_kernels::{
        DownsampleCropOrientSpec, FusedBayerFinishOutput, FusedBayerFinishSpec,
        cpu_downsample_rgb8_to_rgb8,
    },
    pipeline::dng_opcode::DngNoiseModel,
    presets::FilmStockId,
    recipe::FilmRecipe,
    tiling::{
        cpu_grade_display_rec2020_plane_tiled_with_limit_reference,
        cpu_grade_float_plane_tiled_with_limit_reference, cpu_grade_rgb_tiled_with_limit_reference,
        cpu_grade_scene_rec2020_plane_tiled_with_limit_reference, requires_tiling,
    },
};

/// Grades display-referred 8-bit RGB using the unified pipeline shared by both the live
/// viewfinder and final still/video renders.
///
/// Uses the hardware GPU compute pipeline when a physical discrete/integrated GPU is present,
/// and the multi-core CPU reference pipeline when running on software/virtualized adapters or
/// when no GPU is available, ensuring the main preview and rendered image always execute the
/// exact same pipeline and grading.
pub(crate) fn grade_rgb_or_fallback(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) -> (Vec<u8>, String) {
    let mut effective_recipe = recipe.for_rgb_input();
    let (resolved_stock_id, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, lut_floats);
    let effective_lut = resolved_lut.as_slice();
    let (healed, pregrade_overlay) =
        heal_borrowed_rgb8_with_overlay(rgb_bytes, width, height, &effective_recipe);

    if let Some((pipeline, backend_name)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
    {
        match pipeline.process_rgb(&healed, width, height, &effective_recipe, effective_lut) {
            Ok(out) => {
                return (
                    finish_advanced_color_with_overlay(
                        out,
                        (width, height),
                        &effective_recipe,
                        pregrade_overlay.as_ref(),
                    ),
                    backend_name.to_string(),
                );
            }
            Err(err) => {
                log::warn!(
                    "GPU process_rgb failed on {backend_name} ({width}x{height}), falling back to CPU reference: {err}"
                );
            }
        }
    }
    let graded = if requires_tiling(width, height, DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE) {
        cpu_grade_rgb_tiled_with_limit_reference(
            &healed,
            width,
            height,
            &effective_recipe,
            resolved_stock_id,
            DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
        )
    } else {
        cpu_grade_rgb_reference(&healed, width, height, &effective_recipe, resolved_stock_id)
    };
    (
        finish_advanced_color_with_overlay(
            graded,
            (width, height),
            &effective_recipe,
            pregrade_overlay.as_ref(),
        ),
        CPU_REFERENCE_BACKEND.to_string(),
    )
}

/// Grades an unquantized 32-bit float `[f32; 3]` plane directly in floating-point space using the
/// unified GPU-first pipeline (falling back to [`cpu_grade_float_plane_with_noise_reference`] on
/// software/CPU adapters or tiled frames), preserving full 16-bit RAW dynamic range and color precision.
pub(crate) fn grade_float_plane_with_noise_or_fallback(
    rgb_plane: &[[f32; 3]],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
) -> (Vec<u8>, String) {
    let mut effective_recipe = recipe.for_rgb_input();
    let (resolved_stock_id, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, lut_floats);
    let effective_lut = resolved_lut.as_slice();
    let healed = heal_borrowed_float_plane(rgb_plane, width, height, &effective_recipe);

    ensure_compute_pipeline_ready();
    if let Some((pipeline, backend_name)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
    {
        match pipeline.process_float_plane_with_noise(
            &healed,
            width,
            height,
            &effective_recipe,
            effective_lut,
            dng_noise,
        ) {
            Ok(out) => {
                return (
                    finish_advanced_color(out, (width, height), &effective_recipe),
                    backend_name.to_string(),
                );
            }
            Err(err) => {
                log::warn!(
                    "GPU process_float_plane failed on {backend_name} ({width}x{height}), falling back to CPU reference: {err}"
                );
            }
        }
    }
    let graded = if requires_tiling(width, height, DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE) {
        cpu_grade_float_plane_tiled_with_limit_reference(
            &healed,
            (width, height),
            &effective_recipe,
            resolved_stock_id,
            dng_noise,
            DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
        )
    } else {
        cpu_grade_float_plane_with_noise_reference(
            &healed,
            width,
            height,
            &effective_recipe,
            resolved_stock_id,
            dng_noise,
        )
    };
    (
        finish_advanced_color(graded, (width, height), &effective_recipe),
        CPU_REFERENCE_BACKEND.to_string(),
    )
}

/// Grades an owned 32-bit float `[f32; 3]` plane directly in floating-point space, consuming
/// `rgb_plane` in-place when spatial filters run on the CPU reference pipeline so zero `.to_vec()`
/// clones occur.
pub(crate) fn grade_float_plane_owned_or_fallback(
    rgb_plane: Vec<[f32; 3]>,
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) -> (Vec<u8>, String) {
    grade_float_plane_owned_with_noise_or_fallback(
        rgb_plane, width, height, recipe, lut_floats, stock_id, None,
    )
}

pub(crate) fn grade_float_plane_owned_with_noise_or_fallback(
    mut rgb_plane: Vec<[f32; 3]>,
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
) -> (Vec<u8>, String) {
    let mut effective_recipe = recipe.for_rgb_input();
    let (resolved_stock_id, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, lut_floats);
    let effective_lut = resolved_lut.as_slice();
    heal_owned_float_plane(&mut rgb_plane, width, height, &effective_recipe);

    ensure_compute_pipeline_ready();
    if let Some((pipeline, backend_name)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
    {
        match pipeline.process_float_plane_with_noise(
            &rgb_plane,
            width,
            height,
            &effective_recipe,
            effective_lut,
            dng_noise,
        ) {
            Ok(out) => {
                return (
                    finish_advanced_color(out, (width, height), &effective_recipe),
                    backend_name.to_string(),
                );
            }
            Err(err) => {
                log::warn!(
                    "GPU process_float_plane failed on {backend_name} ({width}x{height}), falling back to CPU reference: {err}"
                );
            }
        }
    }
    let graded = if requires_tiling(width, height, DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE) {
        cpu_grade_float_plane_tiled_with_limit_reference(
            &rgb_plane,
            (width, height),
            &effective_recipe,
            resolved_stock_id,
            dng_noise,
            DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
        )
    } else {
        cpu_grade_float_plane_owned_with_noise_reference(
            rgb_plane,
            width,
            height,
            &effective_recipe,
            resolved_stock_id,
            dng_noise,
        )
    };
    (
        finish_advanced_color(graded, (width, height), &effective_recipe),
        CPU_REFERENCE_BACKEND.to_string(),
    )
}

/// Grades an owned unbounded `Linear Rec.2020 (D65)` scene-referred (`is_raw = 1`) float plane
/// on the hardware GPU (`process_scene_rec2020_plane_with_noise`), falling back seamlessly to the
/// multi-core CPU reference (`cpu_grade_scene_rec2020_plane_owned_with_noise_reference`).
#[must_use]
pub fn grade_scene_rec2020_plane_owned_with_noise_or_fallback(
    mut rgb_plane: Vec<[f32; 3]>,
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
) -> (Vec<u8>, String) {
    let mut effective_recipe = recipe.for_raw_input();
    let (resolved_stock_id, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, lut_floats);
    let effective_lut = resolved_lut.as_slice();
    let pregrade_overlay =
        heal_owned_float_plane_with_overlay(&mut rgb_plane, width, height, &effective_recipe);

    ensure_compute_pipeline_ready();
    if let Some((pipeline, backend_name)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
    {
        match pipeline.process_scene_rec2020_plane_with_noise(
            &rgb_plane,
            width,
            height,
            &effective_recipe,
            effective_lut,
            dng_noise,
        ) {
            Ok(out) => {
                return (
                    finish_advanced_color_with_overlay(
                        out,
                        (width, height),
                        &effective_recipe,
                        pregrade_overlay.as_ref(),
                    ),
                    backend_name.to_string(),
                );
            }
            Err(err) => {
                log::warn!(
                    "GPU process_scene_rec2020_plane fallback on {backend_name} ({width}x{height}): {err}"
                );
            }
        }
    }
    let graded = if requires_tiling(width, height, DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE) {
        cpu_grade_scene_rec2020_plane_tiled_with_limit_reference(
            rgb_plane,
            (width, height),
            &effective_recipe,
            resolved_stock_id,
            dng_noise,
            DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
        )
    } else {
        cpu_grade_scene_rec2020_plane_owned_with_noise_reference(
            rgb_plane,
            width,
            height,
            &effective_recipe,
            resolved_stock_id,
            dng_noise,
        )
    };
    (
        finish_advanced_color_with_overlay(
            graded,
            (width, height),
            &effective_recipe,
            pregrade_overlay.as_ref(),
        ),
        CPU_REFERENCE_BACKEND.to_string(),
    )
}

/// Grades a borrowed unbounded `Linear Rec.2020 (D65)` scene-referred (`is_raw = 1`) float plane
/// into `dst_rgb` (`width * height * 3` bytes) on the hardware GPU
/// (`process_scene_rec2020_plane_with_noise`), falling back seamlessly to the multi-core CPU
/// reference (`cpu_grade_scene_rec2020_plane_with_noise_reference`) so video clip sessions reuse
/// a single pre-allocated `[f32; 3]` plane across frames without per-frame input reallocation.
pub fn grade_scene_rec2020_plane_into_or_fallback(
    rgb_plane: &[[f32; 3]],
    dst_rgb: &mut [u8],
    (width, height): (u32, u32),
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
) -> String {
    let pixel_count = (width as usize).saturating_mul(height as usize);
    let expected_bytes = pixel_count.saturating_mul(RGB_CHANNELS);
    if pixel_count == 0 || rgb_plane.len() < pixel_count || dst_rgb.len() < expected_bytes {
        dst_rgb.fill(0);
        return CPU_REFERENCE_BACKEND.to_string();
    }
    let plane_slice = &rgb_plane[..pixel_count];
    let mut effective_recipe = recipe.for_raw_input();
    let (resolved_stock_id, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, lut_floats);
    let effective_lut = resolved_lut.as_slice();
    let healed = heal_borrowed_float_plane(plane_slice, width, height, &effective_recipe);

    ensure_compute_pipeline_ready();
    if let Some((pipeline, backend_name)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
    {
        match pipeline.process_scene_rec2020_plane_into_with_noise(
            &healed,
            (width, height),
            &effective_recipe,
            effective_lut,
            dng_noise,
            &mut dst_rgb[..expected_bytes],
        ) {
            Ok(()) => {
                finish_advanced_color_in_place(
                    &mut dst_rgb[..expected_bytes],
                    (width, height),
                    &effective_recipe,
                );
                return backend_name.to_string();
            }
            Err(err) => {
                log::warn!(
                    "GPU process_scene_rec2020_plane_into fallback on {backend_name} ({width}x{height}): {err}"
                );
            }
        }
    }
    let graded = if requires_tiling(width, height, DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE) {
        cpu_grade_scene_rec2020_plane_tiled_with_limit_reference(
            healed.into_owned(),
            (width, height),
            &effective_recipe,
            resolved_stock_id,
            dng_noise,
            DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
        )
    } else {
        cpu_grade_scene_rec2020_plane_with_noise_reference(
            &healed,
            width,
            height,
            &effective_recipe,
            resolved_stock_id,
            dng_noise,
        )
    };
    dst_rgb[..expected_bytes].copy_from_slice(&graded[..expected_bytes]);
    finish_advanced_color_in_place(
        &mut dst_rgb[..expected_bytes],
        (width, height),
        &effective_recipe,
    );
    CPU_REFERENCE_BACKEND.to_string()
}

/// Decodes, rotates, calibrates, and grades a 10-bit `P010` Log video frame directly on the
/// hardware GPU into upright packed `RGB8`, returning the GPU backend name on success or `None`
/// when no hardware GPU is active (caller falls back to the CPU `yuv_log` path).
pub(crate) fn grade_p010_frame_to_rgb8_gpu(
    input: &crate::gpu_compute_pipeline::P010VideoFrameInput<'_>,
    dst_rgb: &mut [u8],
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) -> Option<String> {
    if has_pregrade_spatial_edits(recipe) {
        return None;
    }
    let mut effective_recipe = recipe.for_raw_input();
    let (_resolved_stock_id, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, lut_floats);
    let effective_lut = resolved_lut.as_slice();

    ensure_compute_pipeline_ready();
    let (pipeline, backend_name) = try_get_compute_pipeline()?;
    if !is_hardware_gpu_device(pipeline.device()) {
        return None;
    }
    match pipeline.develop_p010_frame_to_rgb8(input, &effective_recipe, effective_lut, dst_rgb) {
        Ok(()) => {
            let upright_dims = input.rotation.upright_dimensions(input.width, input.height);
            finish_advanced_color_in_place(dst_rgb, upright_dims, &effective_recipe);
            Some(backend_name.to_string())
        }
        Err(err) => {
            log::warn!(
                "GPU develop_p010_frame_to_rgb8 fallback on {backend_name} ({}x{}): {err}",
                input.width,
                input.height
            );
            None
        }
    }
}

/// Grades an 8-bit `RGB8` video frame in place using [`GradeKernelMode::VideoFast`] on the
/// hardware GPU (matching the live viewfinder's 3×3 bilateral + 2-octave grain + tetrahedral LUT),
/// falling back seamlessly to the CPU reference when no hardware GPU is available.
pub(crate) fn grade_rgb_video_fast_in_place_or_fallback(
    rgb_bytes: &mut [u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) -> String {
    let mut effective_recipe = recipe.for_rgb_input();
    let (resolved_stock_id, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, lut_floats);
    let effective_lut = resolved_lut.as_slice();
    heal_rgb8_in_place(rgb_bytes, width, height, &effective_recipe);

    ensure_compute_pipeline_ready();
    if let Some((pipeline, backend_name)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
    {
        match pipeline.process_rgb_video_in_place(
            rgb_bytes,
            width,
            height,
            &effective_recipe,
            effective_lut,
        ) {
            Ok(()) => {
                finish_advanced_color_in_place(rgb_bytes, (width, height), &effective_recipe);
                return backend_name.to_string();
            }
            Err(err) => {
                log::warn!(
                    "GPU process_rgb_video_in_place failed on {backend_name} ({width}x{height}), falling back to CPU reference: {err}"
                );
            }
        }
    }
    let graded = if requires_tiling(width, height, DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE) {
        cpu_grade_rgb_tiled_with_limit_reference(
            rgb_bytes,
            width,
            height,
            &effective_recipe,
            resolved_stock_id,
            DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
        )
    } else {
        cpu_grade_rgb_reference(
            rgb_bytes,
            width,
            height,
            &effective_recipe,
            resolved_stock_id,
        )
    };
    let copy_len = graded.len().min(rgb_bytes.len());
    rgb_bytes[..copy_len].copy_from_slice(&graded[..copy_len]);
    finish_advanced_color_in_place(
        &mut rgb_bytes[..copy_len],
        (width, height),
        &effective_recipe,
    );
    CPU_REFERENCE_BACKEND.to_string()
}

/// Grades an owned display-encoded wide-gamut `Rec.2020 (D65)` (`is_raw = 0`) float plane
/// (e.g. imported `Display P3` photos) into `OutputColorSpace::{Srgb, DisplayP3}`.
pub(crate) fn grade_display_rec2020_plane_owned_with_noise_or_fallback(
    mut rgb_plane: Vec<[f32; 3]>,
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
) -> (Vec<u8>, String) {
    let mut effective_recipe = recipe.for_rgb_input();
    let (resolved_stock_id, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, lut_floats);
    let effective_lut = resolved_lut.as_slice();
    heal_owned_float_plane(&mut rgb_plane, width, height, &effective_recipe);

    ensure_compute_pipeline_ready();
    if let Some((pipeline, backend_name)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
    {
        match pipeline.process_display_rec2020_plane_with_noise(
            &rgb_plane,
            width,
            height,
            &effective_recipe,
            effective_lut,
            dng_noise,
        ) {
            Ok(out) => {
                return (
                    finish_advanced_color(out, (width, height), &effective_recipe),
                    backend_name.to_string(),
                );
            }
            Err(err) => {
                log::debug!(
                    "GPU process_display_rec2020_plane fallback on {backend_name} ({width}x{height}): {err}"
                );
            }
        }
    }
    let graded = if requires_tiling(width, height, DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE) {
        cpu_grade_display_rec2020_plane_tiled_with_limit_reference(
            &rgb_plane,
            (width, height),
            &effective_recipe,
            resolved_stock_id,
            dng_noise,
            DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
        )
    } else {
        cpu_grade_display_rec2020_plane_owned_with_noise_reference(
            rgb_plane,
            width,
            height,
            &effective_recipe,
            resolved_stock_id,
            dng_noise,
        )
    };
    (
        finish_advanced_color(graded, (width, height), &effective_recipe),
        CPU_REFERENCE_BACKEND.to_string(),
    )
}

/// Executes fused 16-bit RGGB Bayer demosaicing (`into rgba32float` on GPU) and film simulation
/// grading in a single GPU submission when a hardware GPU adapter is active, reading back only
/// the graded 8-bit sRGB output (`ungraded_rgb8` is left empty to avoid reading back unused
/// full-resolution ungraded float planes).
pub(crate) fn grade_bayer_rggb_fused_gpu(
    raw_bytes: &[u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) -> Option<(Vec<u8>, Vec<u8>, String)> {
    grade_bayer_rggb_fused_gpu_with_noise(
        raw_bytes, width, height, recipe, lut_floats, stock_id, None,
    )
}

fn grade_bayer_rggb_fused_gpu_with_noise(
    raw_bytes: &[u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
) -> Option<(Vec<u8>, Vec<u8>, String)> {
    if has_pregrade_spatial_edits(recipe) {
        return None;
    }
    let mut effective_recipe = recipe.for_rgb_input();
    let (_resolved_stock_id, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, lut_floats);
    let effective_lut = resolved_lut.as_slice();

    ensure_compute_pipeline_ready();
    let (pipeline, backend_name) = try_get_compute_pipeline()?;
    if !is_hardware_gpu_device(pipeline.device()) {
        return None;
    }
    match pipeline.process_with_noise(
        raw_bytes,
        width,
        height,
        &effective_recipe,
        effective_lut,
        dng_noise,
    ) {
        Ok(graded) => Some((
            finish_advanced_color(graded, (width, height), &effective_recipe),
            Vec::new(),
            backend_name.to_string(),
        )),
        Err(err) => {
            log::debug!("GPU process_bayer fallback on {backend_name} ({width}x{height}): {err}");
            None
        }
    }
}

/// Executes fused 16-bit RGGB Bayer demosaicing, film grading, crop + dihedral orientation, and
/// on-GPU preview/ungraded-preview box downsampling in a single GPU submission when a hardware
/// GPU adapter is active.
pub(crate) fn grade_bayer_rggb_finished_gpu_with_noise(
    raw_bytes: &[u8],
    (width, height): (u32, u32),
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
    spec: FusedBayerFinishSpec,
    dng_noise: Option<DngNoiseModel>,
) -> Option<(FusedBayerFinishOutput, String)> {
    if has_pregrade_spatial_edits(recipe) || recipe.has_active_local_mask_overlays() {
        return None;
    }
    let mut effective_recipe = recipe.for_rgb_input();
    let (_resolved_stock_id, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, lut_floats);
    let effective_lut = resolved_lut.as_slice();

    ensure_compute_pipeline_ready();
    let (pipeline, backend_name) = try_get_compute_pipeline()?;
    if !is_hardware_gpu_device(pipeline.device()) {
        return None;
    }
    match pipeline.process_bayer_finished_with_noise(
        raw_bytes,
        (width, height),
        &effective_recipe,
        effective_lut,
        spec,
        dng_noise,
    ) {
        Ok(output) => Some((output, backend_name.to_string())),
        Err(err) => {
            log::debug!(
                "GPU process_bayer_finished fallback on {backend_name} ({width}x{height}): {err}"
            );
            None
        }
    }
}

/// Crops, orients, and area-downsamples packed `RGB8` on the hardware GPU (`preview_downsample`),
/// falling back to the bit-identical `wide` SIMD + Rayon CPU implementation on software/CPU targets.
pub(crate) fn downsample_rgb8_gpu_or_simd(
    src_rgb: &[u8],
    spec: DownsampleCropOrientSpec,
) -> Result<Vec<u8>, String> {
    if let Some((pipeline, _backend_name)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
        && let Ok(out) = pipeline.downsample_rgb8_gpu_or_cpu(src_rgb, spec)
    {
        return Ok(out);
    }
    cpu_downsample_rgb8_to_rgb8(src_rgb, spec)
}

/// Grades display-referred 8-bit RGB into `dst_rgb` using the unified GPU-first pipeline
/// without allocating a new `Vec<u8>` when executing on the GPU compute device.
#[cfg(test)]
pub(crate) fn grade_rgb_into_or_fallback(
    rgb_bytes: &[u8],
    dst_rgb: &mut [u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) -> String {
    let mut effective_recipe = recipe.for_rgb_input();
    let (resolved_stock_id, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, lut_floats);
    let effective_lut = resolved_lut.as_slice();
    let healed = heal_borrowed_rgb8(rgb_bytes, width, height, &effective_recipe);
    if crate::workload_priority::is_live_viewfinder_active() {
        note_active_live_preview_pipeline_key(
            effective_recipe.log_mode.code(),
            effective_lut.is_some(),
            effective_recipe.tonemap_mode.code(),
        );
    }

    if let Some((pipeline, backend_name)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
    {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        let skip_cold_blocking_compile = !is_cargo_test_process()
            && crate::workload_priority::is_live_viewfinder_active()
            && !pipeline.is_specialized_kernel_ready(
                effective_recipe.log_mode.code(),
                effective_lut.is_some(),
                effective_recipe.tonemap_mode.code(),
                effective_recipe.is_raw.code(),
            );
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        let skip_cold_blocking_compile = false;

        if skip_cold_blocking_compile {
            #[cfg(any(target_os = "android", target_os = "ios"))]
            spawn_live_preview_variant_compile(
                effective_recipe.log_mode.code(),
                effective_lut.is_some(),
                effective_recipe.tonemap_mode.code(),
                effective_recipe.is_raw.code(),
            );
        } else {
            match pipeline.process_rgb_into(
                &healed,
                dst_rgb,
                width,
                height,
                &effective_recipe,
                effective_lut,
            ) {
                Ok(()) => {
                    finish_advanced_color_in_place(dst_rgb, (width, height), &effective_recipe);
                    return backend_name.to_string();
                }
                Err(err) => {
                    log::warn!(
                        "GPU process_rgb_into failed on {backend_name} ({width}x{height}), falling back to CPU reference: {err}"
                    );
                }
            }
        }
    }
    cpu_grade_rgb_into_reference(
        &healed,
        dst_rgb,
        width,
        height,
        &effective_recipe,
        resolved_stock_id,
    );
    finish_advanced_color_in_place(dst_rgb, (width, height), &effective_recipe);
    CPU_REFERENCE_BACKEND.to_string()
}

/// Grades display-referred 8-bit RGB in place (`rgb_bytes`) using the unified GPU-first pipeline
/// without allocating a new `Vec<u8>` when executing on the GPU compute device.
pub(crate) fn grade_rgb_in_place_or_fallback(
    rgb_bytes: &mut [u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) -> String {
    let mut effective_recipe = recipe.for_rgb_input();
    let (resolved_stock_id, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, lut_floats);
    let effective_lut = resolved_lut.as_slice();
    heal_rgb8_in_place(rgb_bytes, width, height, &effective_recipe);

    if let Some((pipeline, backend_name)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
    {
        match pipeline.process_rgb_in_place(
            rgb_bytes,
            width,
            height,
            &effective_recipe,
            effective_lut,
        ) {
            Ok(()) => {
                finish_advanced_color_in_place(rgb_bytes, (width, height), &effective_recipe);
                return backend_name.to_string();
            }
            Err(err) => {
                log::warn!(
                    "GPU process_rgb_in_place failed on {backend_name} ({width}x{height}), falling back to CPU reference: {err}"
                );
            }
        }
    }
    let graded = cpu_grade_rgb_reference(
        rgb_bytes,
        width,
        height,
        &effective_recipe,
        resolved_stock_id,
    );
    rgb_bytes.copy_from_slice(&graded);
    finish_advanced_color_in_place(rgb_bytes, (width, height), &effective_recipe);
    CPU_REFERENCE_BACKEND.to_string()
}

/// Grades display-referred 8-bit RGB live viewfinder frames into `dst_rgb` via
/// [`GradeKernelMode::VideoFast`] + `LutInterpolationMode::Tetrahedral` on hardware GPUs
/// (zero cold specialized-kernel compile stall; still captures stay on `CaptureSpecialized` +
/// `MonotonePchip`), falling back to [`cpu_grade_rgb_into_reference`] when no hardware GPU is active.
#[inline]
fn is_gpu_free_for_live_preview() -> bool {
    if super::is_gpu_warmup_in_progress() {
        return false;
    }
    // Parallel `cargo test` threads share process-global `PhotoDevelopmentGuard` counts;
    // keep live-preview grading deterministic across concurrent unit/integration tests
    // instead of flapping to the stripped `17³` LUT fallback mid-assertion.
    #[cfg(not(target_arch = "wasm32"))]
    if is_cargo_test_process() {
        return true;
    }
    crate::workload_priority::active_photo_development_count() == 0
}

pub(crate) fn grade_rgb_live_preview_into_or_fallback(
    rgb_bytes: &[u8],
    dst_rgb: &mut [u8],
    (width, height): (u32, u32),
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) -> String {
    let mut effective_recipe = recipe.for_rgb_input();
    let (resolved_stock_id, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, lut_floats);
    let effective_lut = resolved_lut.as_slice();
    let healed = heal_borrowed_rgb8(rgb_bytes, width, height, &effective_recipe);
    if crate::workload_priority::is_live_viewfinder_active() {
        note_active_live_preview_pipeline_key(
            effective_recipe.log_mode.code(),
            effective_lut.is_some(),
            effective_recipe.tonemap_mode.code(),
        );
    }

    let gpu_free = is_gpu_free_for_live_preview();
    if gpu_free
        && let Some((pipeline, backend_name)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
    {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        if !is_cargo_test_process()
            && crate::workload_priority::is_live_viewfinder_active()
            && !crate::workload_priority::is_foreground_capture_active()
            && !pipeline.is_specialized_kernel_ready(
                effective_recipe.log_mode.code(),
                effective_lut.is_some(),
                effective_recipe.tonemap_mode.code(),
                effective_recipe.is_raw.code(),
            )
        {
            spawn_live_preview_variant_compile(
                effective_recipe.log_mode.code(),
                effective_lut.is_some(),
                effective_recipe.tonemap_mode.code(),
                effective_recipe.is_raw.code(),
            );
        }
        match pipeline.process_rgb_live_preview_into(
            &healed,
            dst_rgb,
            width,
            height,
            &effective_recipe,
            effective_lut,
        ) {
            Ok(()) => {
                finish_advanced_color_in_place(dst_rgb, (width, height), &effective_recipe);
                return backend_name.to_string();
            }
            Err(err) => {
                log::warn!(
                    "GPU process_rgb_live_preview_into failed on {backend_name} ({width}x{height}), falling back to CPU reference: {err}"
                );
            }
        }
    }
    if !gpu_free {
        // Keep the live viewfinder smooth (zero full-frame f32 allocations and zero rayon thread
        // contention) while a still capture / 48 MP ProRAW develop or GPU warmup holds the GPU.
        // `try_grade_rgb_live_preview_lut_into` already bakes 3-way wheels & color slices into
        // the cached 17^3 LUT, so skip a second `finish_advanced_color_in_place` pass.
        let fast_recipe = effective_recipe
            .for_live_scope_thumbnail()
            .without_preview_overlays();
        if try_grade_rgb_live_preview_lut_into(
            &healed,
            dst_rgb,
            (width, height),
            &fast_recipe,
            effective_lut,
            resolved_stock_id,
        ) {
            return CPU_REFERENCE_BACKEND.to_string();
        }
    }
    cpu_grade_rgb_into_reference(
        &healed,
        dst_rgb,
        width,
        height,
        &effective_recipe,
        resolved_stock_id,
    );
    finish_advanced_color_in_place(dst_rgb, (width, height), &effective_recipe);
    CPU_REFERENCE_BACKEND.to_string()
}

/// Grades a downscaled RGB8 live-preview scope/thumbnail buffer strictly on CPU so zero-copy
/// `FlutterTexture` telemetry ticks never touch or contend on the shared GPU compute queue.
pub(crate) fn grade_rgb_cpu_only_into(
    rgb_bytes: &[u8],
    dst_rgb: &mut [u8],
    (width, height): (u32, u32),
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) -> String {
    let mut effective_recipe = recipe.for_rgb_input();
    let (resolved_stock_id, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, lut_floats);
    let healed = heal_borrowed_rgb8(rgb_bytes, width, height, &effective_recipe);
    cpu_grade_rgb_scope_fast_into(
        &healed,
        dst_rgb,
        width,
        height,
        &effective_recipe,
        resolved_lut.as_slice(),
        resolved_stock_id,
    );
    finish_advanced_color_in_place(dst_rgb, (width, height), &effective_recipe);
    CPU_REFERENCE_BACKEND.to_string()
}

/// Grades a borrowed `Linear Rec.2020 (D65)` scene-referred Darkroom preview plane with
/// single-submission fused GPU VST (`scale_mode`, e.g. [`WaveletScaleMode::Preview3Scale`]) and
/// zero host plane clones on hardware GPUs, cloning on CPU fallback only when `vst_cfg.is_active()`.
pub(crate) fn grade_scene_rec2020_preview_with_vst_or_fallback(
    rgb_plane: &[[f32; 3]],
    (width, height): (u32, u32),
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
    scale_mode: WaveletScaleMode,
) -> (Vec<u8>, String) {
    let mut effective_recipe = recipe.for_raw_input();
    let (resolved_stock_id, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, lut_floats);
    let effective_lut = resolved_lut.as_slice();
    let (healed, pregrade_overlay) =
        heal_borrowed_float_plane_with_overlay(rgb_plane, width, height, &effective_recipe);

    if is_gpu_free_for_live_preview()
        && let Some((pipeline, backend_name)) = try_get_ready_pipeline_or_prewarm_async()
        && is_hardware_gpu_device(pipeline.device())
    {
        match pipeline.process_scene_rec2020_with_vst_and_noise(
            &healed,
            (width, height),
            &effective_recipe,
            effective_lut,
            dng_noise,
            scale_mode,
        ) {
            Ok(out) => {
                return (
                    finish_advanced_color_with_overlay(
                        out,
                        (width, height),
                        &effective_recipe,
                        pregrade_overlay.as_ref(),
                    ),
                    backend_name.to_string(),
                );
            }
            Err(err) => {
                log::warn!(
                    "GPU process_scene_rec2020_with_vst fallback on {backend_name} ({width}x{height}): {err}"
                );
            }
        }
    }

    let vst_cfg = WaveletDenoiseConfig::from_recipe_and_noise(
        &effective_recipe,
        dng_noise,
        resolved_stock_id,
        scale_mode,
    );
    let graded = if vst_cfg.is_active() {
        let mut owned = healed.into_owned();
        cpu_denoise_vst_atrous_in_place(&mut owned, width, height, &vst_cfg);
        effective_recipe.denoise_luma = 0.0;
        effective_recipe.denoise_chroma = 0.0;
        if requires_tiling(width, height, DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE) {
            cpu_grade_scene_rec2020_plane_tiled_with_limit_reference(
                owned,
                (width, height),
                &effective_recipe,
                resolved_stock_id,
                dng_noise,
                DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
            )
        } else {
            cpu_grade_scene_rec2020_plane_owned_with_noise_reference(
                owned,
                width,
                height,
                &effective_recipe,
                resolved_stock_id,
                dng_noise,
            )
        }
    } else if requires_tiling(width, height, DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE) {
        cpu_grade_scene_rec2020_plane_tiled_with_limit_reference(
            healed.into_owned(),
            (width, height),
            &effective_recipe,
            resolved_stock_id,
            dng_noise,
            DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
        )
    } else {
        cpu_grade_scene_rec2020_plane_with_noise_reference(
            &healed,
            width,
            height,
            &effective_recipe,
            resolved_stock_id,
            dng_noise,
        )
    };
    (
        finish_advanced_color_with_overlay(
            graded,
            (width, height),
            &effective_recipe,
            pregrade_overlay.as_ref(),
        ),
        CPU_REFERENCE_BACKEND.to_string(),
    )
}

/// Grades a borrowed display-encoded wide-gamut `Rec.2020 (D65)` (`is_raw = 0`) float plane into
/// reusable `dst_rgb` scratch (`width * height * 3` bytes) without cloning `rgb_plane` on GPU.
pub(crate) fn grade_display_rec2020_plane_into_or_fallback(
    rgb_plane: &[[f32; 3]],
    dst_rgb: &mut [u8],
    (width, height): (u32, u32),
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
) -> String {
    let pixel_count = (width as usize).saturating_mul(height as usize);
    let expected_bytes = pixel_count.saturating_mul(RGB_CHANNELS);
    if pixel_count == 0 || rgb_plane.len() < pixel_count || dst_rgb.len() < expected_bytes {
        dst_rgb.fill(0);
        return CPU_REFERENCE_BACKEND.to_string();
    }
    let plane_slice = &rgb_plane[..pixel_count];
    let mut effective_recipe = recipe.for_rgb_input();
    let (resolved_stock_id, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, lut_floats);
    let effective_lut = resolved_lut.as_slice();
    let (healed, pregrade_overlay) =
        heal_borrowed_float_plane_with_overlay(plane_slice, width, height, &effective_recipe);

    if is_gpu_free_for_live_preview()
        && let Some((pipeline, backend_name)) = try_get_ready_pipeline_or_prewarm_async()
        && is_hardware_gpu_device(pipeline.device())
    {
        match pipeline.process_display_rec2020_plane_into_with_noise(
            &healed,
            (width, height),
            &effective_recipe,
            effective_lut,
            dng_noise,
            &mut dst_rgb[..expected_bytes],
        ) {
            Ok(()) => {
                finish_advanced_color_with_overlay_in_place(
                    &mut dst_rgb[..expected_bytes],
                    (width, height),
                    &effective_recipe,
                    pregrade_overlay.as_ref(),
                );
                return backend_name.to_string();
            }
            Err(err) => {
                log::debug!(
                    "GPU process_display_rec2020_plane_into fallback on {backend_name} ({width}x{height}): {err}"
                );
            }
        }
    }
    let graded = if requires_tiling(width, height, DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE) {
        cpu_grade_display_rec2020_plane_tiled_with_limit_reference(
            &healed,
            (width, height),
            &effective_recipe,
            resolved_stock_id,
            dng_noise,
            DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
        )
    } else {
        cpu_grade_display_rec2020_plane_owned_with_noise_reference(
            healed.into_owned(),
            width,
            height,
            &effective_recipe,
            resolved_stock_id,
            dng_noise,
        )
    };
    dst_rgb[..expected_bytes].copy_from_slice(&graded[..expected_bytes]);
    finish_advanced_color_with_overlay_in_place(
        &mut dst_rgb[..expected_bytes],
        (width, height),
        &effective_recipe,
        pregrade_overlay.as_ref(),
    );
    CPU_REFERENCE_BACKEND.to_string()
}
