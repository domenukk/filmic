//! Explicit [`FilmSimUniforms`]-driven CPU reference grading entrypoints (untiled & ROI-tiled,
//! including $3 \times 3$ `HorizonKeystoneConfig` `H^{-1}` + `6×6` `Lanczos3` primary resampling).

use super::{
    PixelGradeContext, PreviewOverlayPass, decode_base_plane_cpu,
    dispatch::{RowGradeConfig, compute_guided_oklab_models_plane_cpu},
    has_spatial_filters,
    pregrade_optics::{
        CpuTileWindow, PregradeOpticsOptions,
        evaluate_pregrade_optics_and_spatial_with_options_cpu, needs_pregrade_optics_eval,
        unpack_raw_rgb8_plane,
    },
    rec2020_science::WorkingSpaceMode,
    resolve_effective_raw_chroma_recipe,
};
use crate::{
    constants::RGB_CHANNELS,
    cpu_reference_spatial::{SpatialContext, apply_spatial_filters_with_context_cpu},
    gpu_compute_kernels::FilmSimUniforms,
    optics::{backproject_tile_source_roi_with_keystone, required_source_blur_halo_px},
    presets::SensorEmulsionModel,
    recipe::FilmRecipe,
    tiling::{
        copy_tile_interior_rgb, expand_and_align_roi_for_pyramid, extract_padded_rgb_tile,
        plan_tiles_for_recipe,
    },
};

#[expect(
    clippy::cast_precision_loss,
    reason = "bounded image dimensions (< 65536) fit losslessly in f32"
)]
fn grade_spatial_window_with_uniforms_into_cpu(
    (spatial_plane, guided_source_plane, guided_already_neg_scanned): (
        &[[f32; 3]],
        &[[f32; 3]],
        bool,
    ),
    window: CpuTileWindow,
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    uniforms: &FilmSimUniforms,
    preview_overlay_pass: PreviewOverlayPass,
    out: &mut [u8],
) {
    let (out_w, out_h) = (window.out_dims.0 as usize, window.out_dims.1 as usize);
    let pixel_count = out_w.saturating_mul(out_h);
    let total_bytes = pixel_count.saturating_mul(RGB_CHANNELS);
    if pixel_count == 0 || spatial_plane.len() < pixel_count || out.len() < total_bytes {
        out.fill(0);
        return;
    }
    let cm = recipe.color_matrix_array();
    let mut ctx = PixelGradeContext::from_recipe_with_working_space(
        recipe,
        &cm,
        lut_floats,
        recipe.film_stock,
        0.0,
        None,
        WorkingSpaceMode::LegacySrgb,
    );
    ctx.apply_uniforms_overrides(uniforms);
    ctx.preview_overlay_pass = preview_overlay_pass;
    // Pre-grade optics / spatial evaluation already applied `NegativeScanConfig` before halation,
    // optical mist, clarity, DIR couplers, and diffusion; never re-invert in the pixel stage.
    ctx.neg_scan.enabled = false;
    let full_width_f = window.full_dims.0.max(1) as f32;
    let full_height_f = window.full_dims.1.max(1) as f32;
    ctx.grain_max_dim = full_width_f.max(full_height_f);
    ctx.tile_offset = (window.tile_offset.0 as usize, window.tile_offset.1 as usize);
    ctx.full_aspect_ratio = full_width_f / full_height_f;
    let row_bytes = out_w * RGB_CHANNELS;
    let out_slice = &mut out[..total_bytes];
    let guided_neg_scan = (!guided_already_neg_scanned).then(|| uniforms.negative_scan_config());
    let guided_models = compute_guided_oklab_models_plane_cpu(
        window,
        &[],
        Some(&guided_source_plane[..pixel_count]),
        false,
        guided_neg_scan,
        &ctx,
    );
    let advanced_color =
        crate::color_science::advanced_color::AdvancedColorContext::from_recipe_if_active(recipe);
    let row_config = RowGradeConfig {
        out_w,
        tile_off_x: window.tile_offset.0 as f32,
        tile_off_y: window.tile_offset.1 as f32,
        inv_full_w: 1.0 / full_width_f,
        inv_full_h: 1.0 / full_height_f,
        decode_log: false,
        rgb_bytes: &[],
        spatial_plane_opt: Some(&spatial_plane[..pixel_count]),
        guided_models_opt: guided_models.as_deref(),
        advanced_color_opt: advanced_color.as_ref(),
        ctx: &ctx,
    };
    #[cfg(not(target_arch = "wasm32"))]
    if pixel_count >= super::MIN_CPU_PARALLEL_PIXELS {
        use rayon::prelude::*;
        out_slice
            .par_chunks_exact_mut(row_bytes)
            .enumerate()
            .for_each(|(py, row_out)| row_config.grade_row_into(py, row_out));
        return;
    }
    out_slice
        .chunks_exact_mut(row_bytes)
        .enumerate()
        .for_each(|(py, row_out)| row_config.grade_row_into(py, row_out));
}

fn build_spatial_context_for_uniforms(
    recipe: &FilmRecipe,
    full_dims: (u32, u32),
    uniforms: &FilmSimUniforms,
) -> SpatialContext {
    let mut sp_ctx = SpatialContext::from_recipe(
        recipe,
        full_dims.0 as usize,
        full_dims.1 as usize,
        recipe.film_stock,
        Some((uniforms.noise_a, uniforms.noise_b)),
    )
    .with_rec2020(uniforms.working_space_mode >= 0.5)
    .with_dir_coupler(uniforms.dir_coupler_strength)
    .with_dir_coupler_mode(uniforms.dir_coupler_mode())
    .with_negative_scan(uniforms.negative_scan_config());
    if uniforms.film_gauge_mm.is_finite() && uniforms.film_gauge_mm > 0.0 {
        sp_ctx = sp_ctx.with_film_gauge_mm(uniforms.film_gauge_mm);
    }
    if uniforms.spatial_scale.is_finite() && uniforms.spatial_scale > 0.0 {
        sp_ctx.spatial_scale = uniforms.spatial_scale;
    }
    sp_ctx.luma_detail_preserve = uniforms.luma_detail_preserve;
    sp_ctx.eberhard_acutance = uniforms.eberhard_acutance;
    sp_ctx.halation_tint = [
        uniforms.halation_tint_r,
        uniforms.halation_tint_g,
        uniforms.halation_tint_b,
    ];
    sp_ctx
}

/// Grades a pre-demosaiced 8-bit `RGB8` buffer using explicit [`FilmSimUniforms`] overrides
/// (8-band `OKLCH` hue shifts, dynamic $17^3\text{–}65^3$ `LutColorSpace` + `LutInterpolationMode`,
/// `FilmFormatGauge`, DIR coupler, `NegativeScanConfig`, and $3\times 3$ `HorizonKeystoneConfig`).
#[must_use]
pub fn cpu_grade_rgb_with_uniforms_reference(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    uniforms: &FilmSimUniforms,
) -> Vec<u8> {
    let pixel_count = (width as usize).saturating_mul(height as usize);
    if pixel_count == 0 || rgb_bytes.len() < pixel_count * RGB_CHANNELS {
        return vec![0u8; pixel_count * RGB_CHANNELS];
    }
    let window = CpuTileWindow::full_frame(width, height);
    let is_raw = recipe.is_raw.is_raw();
    let base_plane =
        if needs_pregrade_optics_eval(recipe, &window) || uniforms.has_keystone_homography() {
            unpack_raw_rgb8_plane(rgb_bytes, pixel_count)
        } else {
            decode_base_plane_cpu(rgb_bytes, pixel_count, is_raw, recipe.log_mode.code())
        };
    cpu_grade_float_plane_with_uniforms_reference(
        &base_plane,
        width,
        height,
        recipe,
        lut_floats,
        uniforms,
    )
}

fn grade_float_plane_with_uniforms_mode_reference(
    base_plane: &[[f32; 3]],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    uniforms: &FilmSimUniforms,
    preview_overlay_pass: PreviewOverlayPass,
) -> Vec<u8> {
    let (img_w, img_h) = (width as usize, height as usize);
    let pixel_count = img_w.saturating_mul(img_h);
    if pixel_count == 0 || base_plane.len() < pixel_count {
        return vec![0u8; pixel_count * RGB_CHANNELS];
    }
    let eff_recipe =
        resolve_effective_raw_chroma_recipe(recipe, uniforms.noise_a, uniforms.iso_norm);
    let sp_ctx = build_spatial_context_for_uniforms(&eff_recipe, (width, height), uniforms);
    let window = CpuTileWindow::full_frame(width, height);
    let aspect = f32::from(u16::try_from(width.max(1)).unwrap_or(u16::MAX))
        / f32::from(u16::try_from(height.max(1)).unwrap_or(u16::MAX));
    let keystone_opt = uniforms.keystone_inv_matrix_for_aspect(aspect);
    let sensor_model = if uniforms.is_compact_ccd_sensor() {
        SensorEmulsionModel::CompactCcd2005
    } else {
        SensorEmulsionModel::FilmEmulsion
    };
    let used_pregrade_optics =
        needs_pregrade_optics_eval(&eff_recipe, &window) || keystone_opt.is_some();
    let spatial = if used_pregrade_optics {
        evaluate_pregrade_optics_and_spatial_with_options_cpu(
            &base_plane[..pixel_count],
            window,
            &eff_recipe,
            sp_ctx,
            PregradeOpticsOptions {
                keystone_inv: keystone_opt,
                sensor_model,
            },
        )
    } else if has_spatial_filters(&eff_recipe)
        || sp_ctx.negative_scan.enabled
        || uniforms.dir_coupler_strength > 0.0
        || uniforms.eberhard_acutance > 0.0
    {
        apply_spatial_filters_with_context_cpu(
            base_plane[..pixel_count].to_vec(),
            img_w,
            img_h,
            &eff_recipe,
            sp_ctx,
        )
    } else {
        base_plane[..pixel_count].to_vec()
    };
    let guided_source = if used_pregrade_optics {
        spatial.as_slice()
    } else {
        &base_plane[..pixel_count]
    };
    let mut out = vec![0u8; pixel_count * RGB_CHANNELS];
    grade_spatial_window_with_uniforms_into_cpu(
        (&spatial, guided_source, used_pregrade_optics),
        window,
        recipe,
        lut_floats,
        uniforms,
        preview_overlay_pass,
        &mut out,
    );
    out
}

/// Grades a `[f32; 3]` float plane using explicit [`FilmSimUniforms`] overrides.
#[must_use]
pub fn cpu_grade_float_plane_with_uniforms_reference(
    base_plane: &[[f32; 3]],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    uniforms: &FilmSimUniforms,
) -> Vec<u8> {
    grade_float_plane_with_uniforms_mode_reference(
        base_plane,
        width,
        height,
        recipe,
        lut_floats,
        uniforms,
        PreviewOverlayPass::Disabled,
    )
}

/// Grades a `[f32; 3]` float plane using explicit [`FilmSimUniforms`] overrides WITH `PREVIEW = true`
/// overlays (out-of-gamut checkerboard, RGB channel isolation, false color, zebra) matching
/// `film_grade_preview` 1:1.
#[must_use]
pub fn cpu_grade_float_plane_preview_with_uniforms_reference(
    base_plane: &[[f32; 3]],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    uniforms: &FilmSimUniforms,
) -> Vec<u8> {
    grade_float_plane_with_uniforms_mode_reference(
        base_plane,
        width,
        height,
        recipe,
        lut_floats,
        uniforms,
        PreviewOverlayPass::Enabled,
    )
}

/// Grades an 8-bit `RGB8` buffer across ROI-backprojected multi-tile windows using explicit
/// [`FilmSimUniforms`] overrides (including $3\times 3$ `HorizonKeystoneConfig` `H^{-1}`
/// backprojection with zero multi-tile seam tearing).
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    reason = "bounded image dimensions (< 65536) fit losslessly in f32"
)]
pub fn cpu_grade_rgb_tiled_with_uniforms_reference(
    rgb_bytes: &[u8],
    (width, height): (u32, u32),
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    uniforms: &FilmSimUniforms,
    max_storage_buffer_binding_size: u64,
) -> Vec<u8> {
    let pixel_count = (width as usize).saturating_mul(height as usize);
    let total_rgb_bytes = pixel_count.saturating_mul(RGB_CHANNELS);
    if pixel_count == 0 || rgb_bytes.len() < total_rgb_bytes {
        return vec![0u8; total_rgb_bytes];
    }
    let _air_guard = crate::color_science::estimate_global_airlight_for_rgb8(
        rgb_bytes,
        width,
        height,
        recipe,
        uniforms.negative_scan_config(),
    )
    .map(crate::color_science::TiledAirlightOverrideGuard::install);
    let plan = plan_tiles_for_recipe(width, height, max_storage_buffer_binding_size, recipe);
    let src_blur_halo = required_source_blur_halo_px(width, height, recipe, false);
    let aspect = (width.max(1) as f32) / (height.max(1) as f32);
    let keystone_opt = uniforms.keystone_inv_matrix_for_aspect(aspect);
    let mut full_out = vec![0u8; total_rgb_bytes];
    let mut graded_tile_buf = Vec::new();

    for tile in &plan.tiles {
        let base_roi = backproject_tile_source_roi_with_keystone(
            tile,
            (width, height),
            recipe,
            src_blur_halo,
            keystone_opt.as_ref(),
        );
        let roi = expand_and_align_roi_for_pyramid(base_roi, (width, height), recipe, false);
        let roi_rect = roi.as_extraction_tile_rect();
        let src_rgb =
            extract_padded_rgb_tile(&rgb_bytes[..total_rgb_bytes], width, height, &roi_rect);
        let src_pixels = (roi.src_w as usize).saturating_mul(roi.src_h as usize);
        let raw_plane = unpack_raw_rgb8_plane(&src_rgb, src_pixels);
        let window = CpuTileWindow {
            out_dims: (tile.padded_w, tile.padded_h),
            tile_offset: (tile.padded_x, tile.padded_y),
            full_dims: (width, height),
            src_origin: (roi.src_x, roi.src_y),
            src_dims: (roi.src_w, roi.src_h),
        };
        let eff_recipe =
            resolve_effective_raw_chroma_recipe(recipe, uniforms.noise_a, uniforms.iso_norm);
        let sp_ctx = build_spatial_context_for_uniforms(&eff_recipe, (width, height), uniforms);
        let sensor_model = if uniforms.is_compact_ccd_sensor() {
            SensorEmulsionModel::CompactCcd2005
        } else {
            SensorEmulsionModel::FilmEmulsion
        };
        let sp = evaluate_pregrade_optics_and_spatial_with_options_cpu(
            &raw_plane,
            window,
            &eff_recipe,
            sp_ctx,
            PregradeOpticsOptions {
                keystone_inv: keystone_opt,
                sensor_model,
            },
        );
        let tile_bytes = (tile.padded_w as usize)
            .saturating_mul(tile.padded_h as usize)
            .saturating_mul(RGB_CHANNELS);
        graded_tile_buf.resize(tile_bytes, 0);
        grade_spatial_window_with_uniforms_into_cpu(
            (&sp, &sp, true),
            window,
            recipe,
            lut_floats,
            uniforms,
            PreviewOverlayPass::Disabled,
            &mut graded_tile_buf,
        );
        copy_tile_interior_rgb(&mut full_out, width, &graded_tile_buf, tile);
    }
    full_out
}
