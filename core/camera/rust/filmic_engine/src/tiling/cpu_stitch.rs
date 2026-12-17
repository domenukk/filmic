//! Multi-tile CPU reference stitchers using `spatial_scale`-aware dynamic halos
//! (`required_spatial_halo_px`) and forward-warp ROI source window backprojection
//! (`backproject_tile_source_roi` -> [`CpuTileWindow`], `F-7.1`).

use super::{
    clamp_rgb_coord, copy_tile_interior_rgb, expand_and_align_roi_for_pyramid,
    extract_padded_float_tile_into, extract_padded_tile_with_clamp_into, plan_tiles_for_recipe,
};
use crate::{
    color_science::{
        TiledAirlightOverrideGuard, estimate_global_airlight_for_float_plane,
        estimate_global_airlight_for_rgb8,
    },
    constants::RGB_CHANNELS,
    cpu_reference::{
        CpuTileWindow, WaveletDenoiseConfig, WaveletDenoiseRecipeExt,
        capture_wavelet_scale_mode_for_recipe, cpu_denoise_vst_atrous_in_place,
        cpu_grade_float_window_into_reference, cpu_grade_rgb_window_into_reference,
        rec2020_science::WorkingSpaceMode,
    },
    optics::{backproject_tile_source_roi, required_source_blur_halo_px},
    pipeline::dng_opcode::DngNoiseModel,
    presets::FilmStockId,
    recipe::FilmRecipe,
};

/// Grades an 8-bit `RGB8` buffer across `spatial_scale`-aware ROI-backprojected tiles on the CPU
/// reference pipeline using `max_storage_buffer_binding_size` as the per-tile budget.
#[must_use]
pub fn cpu_grade_rgb_tiled_with_limit_reference(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    max_storage_buffer_binding_size: u64,
) -> Vec<u8> {
    let pixel_count = (width as usize).saturating_mul(height as usize);
    let total_rgb_bytes = pixel_count.saturating_mul(RGB_CHANNELS);
    if pixel_count == 0 || rgb_bytes.len() < total_rgb_bytes {
        return vec![0u8; total_rgb_bytes];
    }
    let _air_guard = estimate_global_airlight_for_rgb8(
        rgb_bytes,
        width,
        height,
        recipe,
        recipe.effective_negative_scan_config(),
    )
    .map(TiledAirlightOverrideGuard::install);
    let plan = plan_tiles_for_recipe(width, height, max_storage_buffer_binding_size, recipe);
    let src_blur_halo = required_source_blur_halo_px(width, height, recipe, false);
    let mut full_out = vec![0u8; total_rgb_bytes];
    let mut src_rgb_buf = Vec::new();
    let mut graded_tile_buf = Vec::new();

    for tile in &plan.tiles {
        let base_roi = backproject_tile_source_roi(tile, (width, height), recipe, src_blur_halo);
        let roi = expand_and_align_roi_for_pyramid(base_roi, (width, height), recipe, false);
        let roi_rect = roi.as_extraction_tile_rect();
        extract_padded_tile_with_clamp_into(
            &mut src_rgb_buf,
            &rgb_bytes[..total_rgb_bytes],
            (width, height),
            &roi_rect,
            RGB_CHANNELS,
            clamp_rgb_coord,
        );
        let tile_rgb_bytes = (tile.padded_w as usize)
            .saturating_mul(tile.padded_h as usize)
            .saturating_mul(RGB_CHANNELS);
        graded_tile_buf.resize(tile_rgb_bytes, 0);
        let window = CpuTileWindow {
            out_dims: (tile.padded_w, tile.padded_h),
            tile_offset: (tile.padded_x, tile.padded_y),
            full_dims: (width, height),
            src_origin: (roi.src_x, roi.src_y),
            src_dims: (roi.src_w, roi.src_h),
        };
        cpu_grade_rgb_window_into_reference(
            &src_rgb_buf,
            &mut graded_tile_buf,
            window,
            recipe,
            stock_id,
        );
        copy_tile_interior_rgb(&mut full_out, width, &graded_tile_buf, tile);
    }
    full_out
}

fn grade_float_plane_tiled_with_mode_cpu(
    rgb_plane: &[[f32; RGB_CHANNELS]],
    (width, height): (u32, u32),
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
    working_space: WorkingSpaceMode,
    max_storage_buffer_binding_size: u64,
) -> Vec<u8> {
    let pixel_count = (width as usize).saturating_mul(height as usize);
    let total_rgb_bytes = pixel_count.saturating_mul(RGB_CHANNELS);
    if pixel_count == 0 || rgb_plane.len() < pixel_count {
        return vec![0u8; total_rgb_bytes];
    }
    let _air_guard = estimate_global_airlight_for_float_plane(
        &rgb_plane[..pixel_count],
        width,
        height,
        recipe,
        recipe.effective_negative_scan_config(),
    )
    .map(TiledAirlightOverrideGuard::install);
    let plan = plan_tiles_for_recipe(width, height, max_storage_buffer_binding_size, recipe);
    let src_blur_halo = required_source_blur_halo_px(width, height, recipe, false);
    let mut full_out = vec![0u8; total_rgb_bytes];
    let mut src_float_buf = Vec::new();
    let mut graded_tile_buf = Vec::new();

    for tile in &plan.tiles {
        let base_roi = backproject_tile_source_roi(tile, (width, height), recipe, src_blur_halo);
        let roi = expand_and_align_roi_for_pyramid(base_roi, (width, height), recipe, false);
        let roi_rect = roi.as_extraction_tile_rect();
        extract_padded_float_tile_into(
            &mut src_float_buf,
            &rgb_plane[..pixel_count],
            (width, height),
            &roi_rect,
        );
        let tile_rgb_bytes = (tile.padded_w as usize)
            .saturating_mul(tile.padded_h as usize)
            .saturating_mul(RGB_CHANNELS);
        graded_tile_buf.resize(tile_rgb_bytes, 0);
        let window = CpuTileWindow {
            out_dims: (tile.padded_w, tile.padded_h),
            tile_offset: (tile.padded_x, tile.padded_y),
            full_dims: (width, height),
            src_origin: (roi.src_x, roi.src_y),
            src_dims: (roi.src_w, roi.src_h),
        };
        cpu_grade_float_window_into_reference(
            &src_float_buf,
            &mut graded_tile_buf,
            window,
            recipe,
            stock_id,
            dng_noise,
            working_space,
        );
        copy_tile_interior_rgb(&mut full_out, width, &graded_tile_buf, tile);
    }
    full_out
}

/// Grades a `[f32; 3]` float plane across ROI-backprojected tiles on the CPU reference pipeline.
#[must_use]
pub fn cpu_grade_float_plane_tiled_with_limit_reference(
    rgb_plane: &[[f32; RGB_CHANNELS]],
    (width, height): (u32, u32),
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
    max_storage_buffer_binding_size: u64,
) -> Vec<u8> {
    grade_float_plane_tiled_with_mode_cpu(
        rgb_plane,
        (width, height),
        recipe,
        stock_id,
        dng_noise,
        WorkingSpaceMode::LegacySrgb,
        max_storage_buffer_binding_size,
    )
}

/// Grades a scene-referred `Linear Rec.2020 (D65)` float plane across ROI-backprojected tiles on
/// the CPU reference pipeline (running WB-adaptive VST wavelet denoise beforehand when active).
#[must_use]
pub fn cpu_grade_scene_rec2020_plane_tiled_with_limit_reference(
    mut rgb_plane: Vec<[f32; RGB_CHANNELS]>,
    (width, height): (u32, u32),
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
    max_storage_buffer_binding_size: u64,
) -> Vec<u8> {
    let mut raw_recipe = recipe.for_raw_input();
    let vst_cfg = WaveletDenoiseConfig::from_recipe_and_noise(
        &raw_recipe,
        dng_noise,
        stock_id,
        capture_wavelet_scale_mode_for_recipe(&raw_recipe),
    );
    if vst_cfg.is_active() {
        cpu_denoise_vst_atrous_in_place(&mut rgb_plane, width, height, &vst_cfg);
        raw_recipe.denoise_luma = 0.0;
        raw_recipe.denoise_chroma = 0.0;
    }
    grade_float_plane_tiled_with_mode_cpu(
        &rgb_plane,
        (width, height),
        &raw_recipe,
        stock_id,
        dng_noise,
        WorkingSpaceMode::SceneLinearRec2020,
        max_storage_buffer_binding_size,
    )
}

/// Grades a display-encoded wide-gamut `Rec.2020 (D65)` float plane across ROI-backprojected tiles
/// on the CPU reference pipeline.
#[must_use]
pub fn cpu_grade_display_rec2020_plane_tiled_with_limit_reference(
    rgb_plane: &[[f32; RGB_CHANNELS]],
    (width, height): (u32, u32),
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
    max_storage_buffer_binding_size: u64,
) -> Vec<u8> {
    let rgb_recipe = recipe.for_rgb_input();
    grade_float_plane_tiled_with_mode_cpu(
        rgb_plane,
        (width, height),
        &rgb_recipe,
        stock_id,
        dng_noise,
        WorkingSpaceMode::DisplayRec2020,
        max_storage_buffer_binding_size,
    )
}
