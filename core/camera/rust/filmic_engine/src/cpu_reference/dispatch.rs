//! Frame-level and ROI-tile CPU reference row dispatchers and public grading entrypoints.

use super::{
    GrainRowCache, PixelGradeContext, decode_base_plane_cpu, decode_rgb_px,
    grade_pixel_block_8_floats_with_guided, grade_pixel_rgb_floats_with_guided,
    has_spatial_filters,
    pregrade_optics::{
        CpuTileWindow, PregradeOpticsOptions,
        evaluate_pregrade_optics_and_spatial_with_options_cpu, needs_pregrade_optics_eval,
        unpack_raw_rgb8_plane,
    },
    rec2020_science::WorkingSpaceMode,
    resolve_effective_raw_chroma_recipe, resolve_recipe_noise_a_and_iso,
    wavelet_denoise::{
        WaveletDenoiseConfig, WaveletDenoiseRecipeExt, capture_wavelet_scale_mode_for_recipe,
        cpu_denoise_vst_atrous_in_place,
    },
};
use crate::{
    color_science::{
        GuidedOklabLinearModel, NegativeScanConfig, advanced_color::AdvancedColorContext,
        apply_negative_scan_inversion_scalar_rgb, fit_guided_oklab_ab_model_3x3,
        iec_61966_2_1_eotf, iec_61966_2_1_oetf, quantize_rgb_tpdf_dither_scalar,
        quantize_rgb_tpdf_dither_simd,
    },
    constants::RGB_CHANNELS,
    cpu_reference_spatial::{SpatialContext, apply_spatial_filters_with_context_cpu},
    pipeline::dng_opcode::DngNoiseModel,
    presets::{FilmStockId, StockSensitometry, resolve_recipe_active_lut},
    recipe::FilmRecipe,
};

/// Deterministic CPU reference grading pipeline matching `film_grade_image.tmpl.wgsl` + 1-LSB R2-TPDF dither.
#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "bounded global image coordinates (< 65536) fit in i32"
)]
fn grade_pixel_rgb_with_guided(
    spatial_rgb: [f32; 3],
    guided_model: Option<GuidedOklabLinearModel>,
    coords: (usize, usize),
    uv: (f32, f32),
    ctx: &PixelGradeContext<'_>,
    advanced_color_opt: Option<&AdvancedColorContext>,
    grain_cache: &mut GrainRowCache,
) -> [u8; RGB_CHANNELS] {
    let mut graded =
        grade_pixel_rgb_floats_with_guided(spatial_rgb, guided_model, coords, uv, ctx, grain_cache);
    if let Some(adv) = advanced_color_opt {
        graded = adv.process_rgb_f32_pixel(graded);
    }
    let gx = coords.0.saturating_add(ctx.tile_offset.0) as i32;
    let gy = coords.1.saturating_add(ctx.tile_offset.1) as i32;
    quantize_rgb_tpdf_dither_scalar(graded, (gx, gy))
}

#[inline]
fn apply_neg_scan_for_guided_sample(
    sample: [f32; 3],
    is_raw: bool,
    neg: &NegativeScanConfig,
) -> [f32; 3] {
    if is_raw {
        apply_negative_scan_inversion_scalar_rgb(sample, neg)
    } else {
        let lin = sample.map(iec_61966_2_1_eotf);
        apply_negative_scan_inversion_scalar_rgb(lin, neg)
            .map(|c| iec_61966_2_1_oetf(c.clamp(0.0, 1.0)))
    }
}

pub(super) fn compute_guided_oklab_models_plane_cpu(
    window: CpuTileWindow,
    rgb_bytes: &[u8],
    guided_plane_opt: Option<&[[f32; 3]]>,
    decode_log: bool,
    neg_scan_opt: Option<NegativeScanConfig>,
    ctx: &PixelGradeContext<'_>,
) -> Option<Vec<GuidedOklabLinearModel>> {
    if !ctx.needs_guided_oklab_chroma_smooth() {
        return None;
    }
    let (out_w, out_h) = (window.out_dims.0 as usize, window.out_dims.1 as usize);
    let pixel_count = out_w.saturating_mul(out_h);
    if pixel_count == 0 {
        return None;
    }
    let inv_full_w = 1.0 / f32::from(u16::try_from(window.full_dims.0.max(1)).unwrap_or(u16::MAX));
    let inv_full_h = 1.0 / f32::from(u16::try_from(window.full_dims.1.max(1)).unwrap_or(u16::MAX));
    let tile_off_x = f32::from(u16::try_from(window.tile_offset.0).unwrap_or(u16::MAX));
    let tile_off_y = f32::from(u16::try_from(window.tile_offset.1).unwrap_or(u16::MAX));
    let active_neg = neg_scan_opt.filter(|cfg| cfg.enabled);
    let mut lab_plane = vec![[0.0_f32; RGB_CHANNELS]; pixel_count];

    if let Some(guided_plane) = guided_plane_opt {
        let eval_guided_row = |py: usize, lab_row: &mut [[f32; RGB_CHANNELS]]| {
            let row_f = f32::from(u16::try_from(py).unwrap_or(u16::MAX));
            let v_coord = (row_f + tile_off_y + 0.5) * inv_full_h;
            let src_row = &guided_plane[py * out_w..(py + 1) * out_w];
            for (px, dst) in lab_row.iter_mut().enumerate() {
                let col_f = f32::from(u16::try_from(px).unwrap_or(u16::MAX));
                let u_coord = (col_f + tile_off_x + 0.5) * inv_full_w;
                let mut src = src_row[px];
                if let Some(ref neg) = active_neg {
                    src = apply_neg_scan_for_guided_sample(src, ctx.is_raw, neg);
                }
                *dst = ctx.guided_tile_sample_to_oklab(src, (u_coord, v_coord));
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        if pixel_count >= super::MIN_CPU_PARALLEL_PIXELS {
            use rayon::prelude::*;
            lab_plane
                .par_chunks_exact_mut(out_w)
                .enumerate()
                .for_each(|(py, lab_row)| eval_guided_row(py, lab_row));
        } else {
            lab_plane
                .chunks_exact_mut(out_w)
                .enumerate()
                .for_each(|(py, lab_row)| eval_guided_row(py, lab_row));
        }
        #[cfg(target_arch = "wasm32")]
        lab_plane
            .chunks_exact_mut(out_w)
            .enumerate()
            .for_each(|(py, lab_row)| eval_guided_row(py, lab_row));
    } else if rgb_bytes.len() >= pixel_count.saturating_mul(RGB_CHANNELS) {
        let chunks = rgb_bytes.as_chunks::<{ RGB_CHANNELS }>().0;
        let eval_rgb_row = |py: usize, lab_row: &mut [[f32; RGB_CHANNELS]]| {
            let row_f = f32::from(u16::try_from(py).unwrap_or(u16::MAX));
            let v_coord = (row_f + tile_off_y + 0.5) * inv_full_h;
            let src_row = &chunks[py * out_w..(py + 1) * out_w];
            for (px, dst) in lab_row.iter_mut().enumerate() {
                let col_f = f32::from(u16::try_from(px).unwrap_or(u16::MAX));
                let u_coord = (col_f + tile_off_x + 0.5) * inv_full_w;
                let mut src = decode_rgb_px(src_row[px], decode_log);
                if let Some(ref neg) = active_neg {
                    src = apply_neg_scan_for_guided_sample(src, ctx.is_raw, neg);
                }
                *dst = ctx.guided_tile_sample_to_oklab(src, (u_coord, v_coord));
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        if pixel_count >= super::MIN_CPU_PARALLEL_PIXELS {
            use rayon::prelude::*;
            lab_plane
                .par_chunks_exact_mut(out_w)
                .enumerate()
                .for_each(|(py, lab_row)| eval_rgb_row(py, lab_row));
        } else {
            lab_plane
                .chunks_exact_mut(out_w)
                .enumerate()
                .for_each(|(py, lab_row)| eval_rgb_row(py, lab_row));
        }
        #[cfg(target_arch = "wasm32")]
        lab_plane
            .chunks_exact_mut(out_w)
            .enumerate()
            .for_each(|(py, lab_row)| eval_rgb_row(py, lab_row));
    } else {
        return None;
    }

    Some(fit_guided_oklab_models_from_lab_plane(
        &lab_plane, out_w, out_h,
    ))
}

fn fit_guided_oklab_models_from_lab_plane(
    lab_plane: &[[f32; RGB_CHANNELS]],
    out_w: usize,
    out_h: usize,
) -> Vec<GuidedOklabLinearModel> {
    let pixel_count = out_w.saturating_mul(out_h);
    let max_x = out_w.saturating_sub(1);
    let max_y = out_h.saturating_sub(1);
    let mut models = vec![GuidedOklabLinearModel::default(); pixel_count];
    let fit_row = |py: usize, model_row: &mut [GuidedOklabLinearModel]| {
        let y0 = py.saturating_sub(1);
        let y2 = (py + 1).min(max_y);
        for (px, dst) in model_row.iter_mut().enumerate() {
            let x0 = px.saturating_sub(1);
            let x2 = (px + 1).min(max_x);
            let center = lab_plane[py * out_w + px];
            let neighbors = [
                lab_plane[y0 * out_w + x0],
                lab_plane[y0 * out_w + px],
                lab_plane[y0 * out_w + x2],
                lab_plane[py * out_w + x0],
                center,
                lab_plane[py * out_w + x2],
                lab_plane[y2 * out_w + x0],
                lab_plane[y2 * out_w + px],
                lab_plane[y2 * out_w + x2],
            ];
            *dst = fit_guided_oklab_ab_model_3x3(&neighbors);
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if pixel_count >= super::MIN_CPU_PARALLEL_PIXELS {
        use rayon::prelude::*;
        models
            .par_chunks_exact_mut(out_w)
            .enumerate()
            .for_each(|(py, model_row)| fit_row(py, model_row));
        return models;
    }
    models
        .chunks_exact_mut(out_w)
        .enumerate()
        .for_each(|(py, model_row)| fit_row(py, model_row));
    models
}

fn resolve_recipe_lut(
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Option<std::sync::Arc<Vec<f32>>> {
    resolve_recipe_active_lut(recipe, stock_id).map(|lut| lut.floats)
}

/// Grades a sequence of normalized `[f32; 3]` pixels directly in floating-point space without
/// intermediate 8-bit integer quantization.
#[must_use]
pub fn cpu_grade_rgb_floats(
    rgb_floats: &[[f32; 3]],
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Vec<[f32; 3]> {
    super::grade_f32::cpu_grade_rgb_floats_in_working_space(
        rgb_floats,
        recipe,
        stock_id,
        WorkingSpaceMode::LegacySrgb,
    )
}

pub(super) struct RowGradeConfig<'a> {
    pub(super) out_w: usize,
    pub(super) tile_off_x: f32,
    pub(super) tile_off_y: f32,
    pub(super) inv_full_w: f32,
    pub(super) inv_full_h: f32,
    pub(super) decode_log: bool,
    pub(super) rgb_bytes: &'a [u8],
    pub(super) spatial_plane_opt: Option<&'a [[f32; 3]]>,
    pub(super) guided_models_opt: Option<&'a [GuidedOklabLinearModel]>,
    pub(super) advanced_color_opt: Option<&'a AdvancedColorContext>,
    pub(super) ctx: &'a PixelGradeContext<'a>,
}

impl RowGradeConfig<'_> {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        reason = "bounded global pixel coordinates (< 65536) fit in i32"
    )]
    fn quantize_row_stream<F>(&self, py: usize, row_out: &mut [u8], mut fetch_px: F)
    where
        F: FnMut(usize) -> [f32; 3],
    {
        const SIMD_BLOCK: usize = 8;
        let py_f32 = f32::from(u16::try_from(py).unwrap_or(u16::MAX));
        let v_coord = (py_f32 + self.tile_off_y + 0.5) * self.inv_full_h;
        let global_y = py.saturating_add(self.ctx.tile_offset.1) as i32;
        let base_gx = self.ctx.tile_offset.0 as i32;
        let mut grain_cache = GrainRowCache::default();
        let mut x_plus_half = self.tile_off_x + 0.5_f32;
        let row_guided = self
            .guided_models_opt
            .map(|plane| &plane[py * self.out_w..(py + 1) * self.out_w]);
        let mut px = 0_usize;

        while px + SIMD_BLOCK <= self.out_w {
            let uvs_8: [(f32, f32); SIMD_BLOCK] = std::array::from_fn(|_| {
                let u_coord = x_plus_half * self.inv_full_w;
                x_plus_half += 1.0_f32;
                (u_coord, v_coord)
            });
            let src_8: [[f32; 3]; SIMD_BLOCK] = std::array::from_fn(|lane| fetch_px(px + lane));
            let guided_8: [Option<GuidedOklabLinearModel>; SIMD_BLOCK] =
                std::array::from_fn(|lane| row_guided.map(|g| g[px + lane]));
            let mut floats_8 = grade_pixel_block_8_floats_with_guided(
                src_8,
                guided_8,
                (px, py),
                uvs_8,
                self.ctx,
                &mut grain_cache,
            );
            if let Some(adv) = self.advanced_color_opt {
                adv.process_rgb_f32_chunk(&mut floats_8);
            }
            let byte_off = px * RGB_CHANNELS;
            quantize_rgb_tpdf_dither_simd(
                &floats_8,
                base_gx.saturating_add(px as i32),
                global_y,
                &mut row_out[byte_off..byte_off + SIMD_BLOCK * RGB_CHANNELS],
            );
            px += SIMD_BLOCK;
        }
        while px < self.out_w {
            let u_coord = x_plus_half * self.inv_full_w;
            x_plus_half += 1.0_f32;
            let byte_off = px * RGB_CHANNELS;
            let src_c = fetch_px(px);
            let guided_px = row_guided.map(|g| g[px]);
            let q = grade_pixel_rgb_with_guided(
                src_c,
                guided_px,
                (px, py),
                (u_coord, v_coord),
                self.ctx,
                self.advanced_color_opt,
                &mut grain_cache,
            );
            row_out[byte_off..byte_off + RGB_CHANNELS].copy_from_slice(&q);
            px += 1;
        }
    }

    pub(super) fn grade_row_into(&self, py: usize, row_out: &mut [u8]) {
        if let Some(spatial_plane) = self.spatial_plane_opt {
            let row_spatial = &spatial_plane[py * self.out_w..(py + 1) * self.out_w];
            self.quantize_row_stream(py, row_out, |px| row_spatial[px]);
        } else {
            let row_bytes = self.out_w * RGB_CHANNELS;
            let row_in = self.rgb_bytes[py * row_bytes..(py + 1) * row_bytes]
                .as_chunks::<{ RGB_CHANNELS }>()
                .0;
            self.quantize_row_stream(py, row_out, |px| decode_rgb_px(row_in[px], self.decode_log));
        }
    }
}

#[derive(Default, Clone, Copy)]
struct RowGradeOverrides<'a> {
    dng_noise: Option<DngNoiseModel>,
    guided_pre_spatial_opt: Option<&'a [[f32; 3]]>,
    guided_already_neg_scanned: bool,
}

#[expect(
    clippy::cast_precision_loss,
    reason = "bounded image dimensions (< 65536) fit losslessly in f32"
)]
fn dispatch_cpu_grade_window_rows_with_mode_into(
    window: CpuTileWindow,
    rgb_bytes: &[u8],
    spatial_plane_opt: Option<&[[f32; 3]]>,
    overrides: RowGradeOverrides<'_>,
    (recipe, stock_id): (&FilmRecipe, Option<FilmStockId>),
    working_space: WorkingSpaceMode,
    out: &mut [u8],
) {
    let (out_w, out_h) = (window.out_dims.0 as usize, window.out_dims.1 as usize);
    let cm = recipe.color_matrix_array();
    let lut_opt = resolve_recipe_lut(recipe, stock_id);
    let lut_slice = lut_opt.as_deref().map(Vec::as_slice);
    let is_raw = recipe.is_raw.is_raw();

    let mut ctx = PixelGradeContext::from_recipe_with_working_space(
        recipe,
        &cm,
        lut_slice,
        stock_id,
        0.0,
        None,
        working_space,
    );
    if let Some(noise) = overrides.dng_noise {
        ctx.apply_noise_profile(noise.noise_a, noise.iso_norm);
    }
    let full_width_f = window.full_dims.0.max(1) as f32;
    let full_height_f = window.full_dims.1.max(1) as f32;
    ctx.grain_max_dim = full_width_f.max(full_height_f);
    ctx.tile_offset = (window.tile_offset.0 as usize, window.tile_offset.1 as usize);
    ctx.full_aspect_ratio = full_width_f / full_height_f;

    let row_bytes = out_w * RGB_CHANNELS;
    let total_bytes = out_h * row_bytes;
    let out_slice = &mut out[..total_bytes];
    let decode_log = !is_raw && recipe.log_mode == crate::recipe::SensorLogMode::AcesCct;
    let guided_plane_opt = overrides
        .guided_pre_spatial_opt
        .or(if rgb_bytes.is_empty() {
            spatial_plane_opt
        } else {
            None
        });
    let guided_neg_scan =
        (!overrides.guided_already_neg_scanned).then(|| recipe.effective_negative_scan_config());
    let guided_models = compute_guided_oklab_models_plane_cpu(
        window,
        rgb_bytes,
        guided_plane_opt,
        decode_log,
        guided_neg_scan,
        &ctx,
    );
    let advanced_color = AdvancedColorContext::from_recipe_if_active(recipe);
    let row_config = RowGradeConfig {
        out_w,
        tile_off_x: window.tile_offset.0 as f32,
        tile_off_y: window.tile_offset.1 as f32,
        inv_full_w: 1.0 / full_width_f,
        inv_full_h: 1.0 / full_height_f,
        decode_log,
        rgb_bytes,
        spatial_plane_opt,
        guided_models_opt: guided_models.as_deref(),
        advanced_color_opt: advanced_color.as_ref(),
        ctx: &ctx,
    };
    #[cfg(not(target_arch = "wasm32"))]
    if out_slice.len() >= super::MIN_CPU_PARALLEL_PIXELS * RGB_CHANNELS {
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

#[expect(
    clippy::cast_possible_truncation,
    reason = "bounded image dimensions fit in u32"
)]
fn dispatch_cpu_grade_rows_with_mode(
    (img_w, img_h): (usize, usize),
    rgb_bytes: &[u8],
    spatial_plane_opt: Option<&[[f32; 3]]>,
    overrides: RowGradeOverrides<'_>,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    working_space: WorkingSpaceMode,
) -> Vec<u8> {
    let pixel_count = img_w * img_h;
    let mut out = vec![0u8; pixel_count * RGB_CHANNELS];
    dispatch_cpu_grade_window_rows_with_mode_into(
        CpuTileWindow::full_frame(img_w as u32, img_h as u32),
        rgb_bytes,
        spatial_plane_opt,
        overrides,
        (recipe, stock_id),
        working_space,
        &mut out,
    );
    out
}

fn dispatch_cpu_grade_rows(
    (img_w, img_h): (usize, usize),
    rgb_bytes: &[u8],
    spatial_plane_opt: Option<&[[f32; 3]]>,
    overrides: RowGradeOverrides<'_>,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Vec<u8> {
    dispatch_cpu_grade_rows_with_mode(
        (img_w, img_h),
        rgb_bytes,
        spatial_plane_opt,
        overrides,
        recipe,
        stock_id,
        WorkingSpaceMode::LegacySrgb,
    )
}

fn build_spatial_context(
    recipe: &FilmRecipe,
    full_w: u32,
    full_h: u32,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
) -> SpatialContext {
    let noise_override = dng_noise.map(|m| (m.noise_a, m.noise_b));
    SpatialContext::from_recipe(
        recipe,
        full_w as usize,
        full_h as usize,
        stock_id,
        noise_override,
    )
}

fn evaluate_float_spatial_or_optics_with_mode(
    base_plane: Vec<[f32; 3]>,
    window: CpuTileWindow,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
    working_space: WorkingSpaceMode,
) -> Vec<[f32; 3]> {
    let (full_w, full_h) = window.full_dims;
    let (out_w, out_h) = (window.out_dims.0 as usize, window.out_dims.1 as usize);
    let (noise_a, iso_norm) = resolve_recipe_noise_a_and_iso(recipe, dng_noise);
    let eff_recipe = resolve_effective_raw_chroma_recipe(recipe, noise_a, iso_norm);
    if needs_pregrade_optics_eval(&eff_recipe, &window) {
        let sp_ctx = build_spatial_context(&eff_recipe, full_w, full_h, stock_id, dng_noise)
            .with_rec2020(working_space.is_rec2020());
        let sensor_model = StockSensitometry::resolve(&eff_recipe, stock_id).sensor_model;
        return evaluate_pregrade_optics_and_spatial_with_options_cpu(
            &base_plane,
            window,
            &eff_recipe,
            sp_ctx,
            PregradeOpticsOptions {
                keystone_inv: None,
                sensor_model,
            },
        );
    }
    if has_spatial_filters(&eff_recipe) || stock_id.is_some() {
        let sp_ctx = build_spatial_context(&eff_recipe, full_w, full_h, stock_id, dng_noise)
            .with_rec2020(working_space.is_rec2020());
        return apply_spatial_filters_with_context_cpu(
            base_plane,
            out_w,
            out_h,
            &eff_recipe,
            sp_ctx,
        );
    }
    base_plane
}

fn evaluate_float_spatial_or_optics(
    base_plane: Vec<[f32; 3]>,
    window: CpuTileWindow,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
) -> Vec<[f32; 3]> {
    evaluate_float_spatial_or_optics_with_mode(
        base_plane,
        window,
        recipe,
        stock_id,
        dng_noise,
        WorkingSpaceMode::LegacySrgb,
    )
}

/// Grades a backprojected ROI source RGB8 window into `dst_rgb` (`window.out_dims`).
pub(crate) fn cpu_grade_rgb_window_into_reference(
    src_rgb_bytes: &[u8],
    dst_rgb: &mut [u8],
    window: CpuTileWindow,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) {
    let src_pixels = (window.src_dims.0 as usize).saturating_mul(window.src_dims.1 as usize);
    let out_pixels = (window.out_dims.0 as usize).saturating_mul(window.out_dims.1 as usize);
    let src_bytes = src_pixels.saturating_mul(RGB_CHANNELS);
    let dst_bytes = out_pixels.saturating_mul(RGB_CHANNELS);
    if out_pixels == 0 || src_rgb_bytes.len() < src_bytes || dst_rgb.len() < dst_bytes {
        dst_rgb.fill(0);
        return;
    }
    let raw_plane = unpack_raw_rgb8_plane(src_rgb_bytes, src_pixels);
    let (noise_a, iso_norm) = resolve_recipe_noise_a_and_iso(recipe, None);
    let eff_recipe = resolve_effective_raw_chroma_recipe(recipe, noise_a, iso_norm);
    let sp_ctx = build_spatial_context(
        &eff_recipe,
        window.full_dims.0,
        window.full_dims.1,
        stock_id,
        None,
    );
    let sensor_model = StockSensitometry::resolve(&eff_recipe, stock_id).sensor_model;
    let sp = evaluate_pregrade_optics_and_spatial_with_options_cpu(
        &raw_plane,
        window,
        &eff_recipe,
        sp_ctx,
        PregradeOpticsOptions {
            keystone_inv: None,
            sensor_model,
        },
    );
    dispatch_cpu_grade_window_rows_with_mode_into(
        window,
        &[],
        Some(&sp),
        RowGradeOverrides {
            dng_noise: None,
            guided_pre_spatial_opt: None,
            guided_already_neg_scanned: true,
        },
        (recipe, stock_id),
        WorkingSpaceMode::LegacySrgb,
        dst_rgb,
    );
}

/// Grades a backprojected ROI source float plane window into `dst_rgb` (`window.out_dims`).
pub(crate) fn cpu_grade_float_window_into_reference(
    src_plane: &[[f32; 3]],
    dst_rgb: &mut [u8],
    window: CpuTileWindow,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
    working_space: WorkingSpaceMode,
) {
    let src_pixels = (window.src_dims.0 as usize).saturating_mul(window.src_dims.1 as usize);
    let out_pixels = (window.out_dims.0 as usize).saturating_mul(window.out_dims.1 as usize);
    let dst_bytes = out_pixels.saturating_mul(RGB_CHANNELS);
    if out_pixels == 0 || src_plane.len() < src_pixels || dst_rgb.len() < dst_bytes {
        dst_rgb.fill(0);
        return;
    }
    let (noise_a, iso_norm) = resolve_recipe_noise_a_and_iso(recipe, dng_noise);
    let eff_recipe = resolve_effective_raw_chroma_recipe(recipe, noise_a, iso_norm);
    let sp_ctx = build_spatial_context(
        &eff_recipe,
        window.full_dims.0,
        window.full_dims.1,
        stock_id,
        dng_noise,
    )
    .with_rec2020(working_space.is_rec2020());
    let sensor_model = StockSensitometry::resolve(&eff_recipe, stock_id).sensor_model;
    let sp = evaluate_pregrade_optics_and_spatial_with_options_cpu(
        &src_plane[..src_pixels],
        window,
        &eff_recipe,
        sp_ctx,
        PregradeOpticsOptions {
            keystone_inv: None,
            sensor_model,
        },
    );
    dispatch_cpu_grade_window_rows_with_mode_into(
        window,
        &[],
        Some(&sp),
        RowGradeOverrides {
            dng_noise,
            guided_pre_spatial_opt: None,
            guided_already_neg_scanned: true,
        },
        (recipe, stock_id),
        working_space,
        dst_rgb,
    );
}

/// Grades an owned high-precision `[f32; 3]` plane directly in floating-point space.
#[must_use]
pub fn cpu_grade_float_plane_owned_reference(
    base_plane: Vec<[f32; 3]>,
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Vec<u8> {
    cpu_grade_float_plane_owned_with_noise_reference(
        base_plane, width, height, recipe, stock_id, None,
    )
}

/// Grades an owned high-precision `[f32; 3]` plane with an explicit optional [`DngNoiseModel`].
#[must_use]
pub fn cpu_grade_float_plane_owned_with_noise_reference(
    mut base_plane: Vec<[f32; 3]>,
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
) -> Vec<u8> {
    let (img_w, img_h) = (width as usize, height as usize);
    let pixel_count = img_w * img_h;
    if pixel_count == 0 || base_plane.len() < pixel_count {
        log::warn!(
            "cpu_grade_float_plane_owned_reference buffer length mismatch: got {} pixels, expected {pixel_count}",
            base_plane.len()
        );
        return vec![0u8; pixel_count * RGB_CHANNELS];
    }
    base_plane.truncate(pixel_count);
    let window = CpuTileWindow::full_frame(width, height);
    let guided_pre_spatial = (recipe.effective_guided_oklab_chroma_smooth() > 0.0
        && !needs_pregrade_optics_eval(recipe, &window))
    .then(|| base_plane.clone());
    base_plane = evaluate_float_spatial_or_optics(base_plane, window, recipe, stock_id, dng_noise);
    dispatch_cpu_grade_rows(
        (img_w, img_h),
        &[],
        Some(&base_plane),
        RowGradeOverrides {
            dng_noise,
            guided_pre_spatial_opt: guided_pre_spatial.as_deref(),
            guided_already_neg_scanned: guided_pre_spatial.is_none(),
        },
        recipe,
        stock_id,
    )
}

/// Grades a pre-demosaiced high-precision `[f32; 3]` plane slice directly in floating-point space.
#[must_use]
pub fn cpu_grade_float_plane_reference(
    base_plane: &[[f32; 3]],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Vec<u8> {
    cpu_grade_float_plane_with_noise_reference(base_plane, width, height, recipe, stock_id, None)
}

/// Grades a pre-demosaiced high-precision `[f32; 3]` plane slice with an explicit [`DngNoiseModel`].
#[must_use]
pub fn cpu_grade_float_plane_with_noise_reference(
    base_plane: &[[f32; 3]],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
) -> Vec<u8> {
    let (img_w, img_h) = (width as usize, height as usize);
    let pixel_count = img_w * img_h;
    if pixel_count == 0 || base_plane.len() < pixel_count {
        log::warn!(
            "cpu_grade_float_plane_reference buffer length mismatch: got {} pixels, expected {pixel_count}",
            base_plane.len()
        );
        return vec![0u8; pixel_count * RGB_CHANNELS];
    }
    let plane_slice = &base_plane[..pixel_count];
    let window = CpuTileWindow::full_frame(width, height);
    let (noise_a, iso_norm) = resolve_recipe_noise_a_and_iso(recipe, dng_noise);
    let eff_recipe = resolve_effective_raw_chroma_recipe(recipe, noise_a, iso_norm);
    if has_spatial_filters(&eff_recipe)
        || stock_id.is_some()
        || needs_pregrade_optics_eval(&eff_recipe, &window)
    {
        return cpu_grade_float_plane_owned_with_noise_reference(
            plane_slice.to_vec(),
            width,
            height,
            recipe,
            stock_id,
            dng_noise,
        );
    }
    dispatch_cpu_grade_rows(
        (img_w, img_h),
        &[],
        Some(plane_slice),
        RowGradeOverrides {
            dng_noise,
            ..RowGradeOverrides::default()
        },
        recipe,
        stock_id,
    )
}

/// Grades an 8-bit RGB buffer directly into a pre-allocated destination slice `dst_rgb`.
pub fn cpu_grade_rgb_into_reference(
    rgb_bytes: &[u8],
    dst_rgb: &mut [u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) {
    let (img_w, img_h) = (width as usize, height as usize);
    let pixel_count = img_w * img_h;
    let expected_bytes = pixel_count * RGB_CHANNELS;
    if pixel_count == 0 || rgb_bytes.len() < expected_bytes || dst_rgb.len() < expected_bytes {
        log::warn!(
            "cpu_grade_rgb_into_reference buffer length mismatch: src={} dst={} expected={expected_bytes}",
            rgb_bytes.len(),
            dst_rgb.len()
        );
        dst_rgb.fill(0);
        return;
    }

    let window = CpuTileWindow::full_frame(width, height);
    let is_raw = recipe.is_raw.is_raw();
    let (noise_a, iso_norm) = resolve_recipe_noise_a_and_iso(recipe, None);
    let eff_recipe = resolve_effective_raw_chroma_recipe(recipe, noise_a, iso_norm);
    let use_pregrade_optics = needs_pregrade_optics_eval(&eff_recipe, &window);
    let needs_spatial =
        use_pregrade_optics || has_spatial_filters(&eff_recipe) || stock_id.is_some();

    let spatial_plane_opt = if use_pregrade_optics {
        let raw_plane = unpack_raw_rgb8_plane(rgb_bytes, pixel_count);
        let sp_ctx = build_spatial_context(&eff_recipe, width, height, stock_id, None);
        let sensor_model = StockSensitometry::resolve(&eff_recipe, stock_id).sensor_model;
        let sp = evaluate_pregrade_optics_and_spatial_with_options_cpu(
            &raw_plane,
            window,
            &eff_recipe,
            sp_ctx,
            PregradeOpticsOptions {
                keystone_inv: None,
                sensor_model,
            },
        );
        Some(sp)
    } else if needs_spatial {
        let base_plane =
            decode_base_plane_cpu(rgb_bytes, pixel_count, is_raw, recipe.log_mode.code());
        let sp_ctx = build_spatial_context(&eff_recipe, width, height, stock_id, None);
        let sp =
            apply_spatial_filters_with_context_cpu(base_plane, img_w, img_h, &eff_recipe, sp_ctx);
        Some(sp)
    } else {
        None
    };
    let overrides = if use_pregrade_optics {
        RowGradeOverrides {
            dng_noise: None,
            guided_pre_spatial_opt: spatial_plane_opt.as_deref(),
            guided_already_neg_scanned: true,
        }
    } else {
        RowGradeOverrides::default()
    };
    dispatch_cpu_grade_window_rows_with_mode_into(
        window,
        rgb_bytes,
        spatial_plane_opt.as_deref(),
        overrides,
        (recipe, stock_id),
        WorkingSpaceMode::LegacySrgb,
        dst_rgb,
    );
}

/// Fast single-thread CPU scope/thumbnail grader (`<= 160px`): evaluates a cached `17³` baked
/// point-grade LUT + fast radial vignette on cache hits (`< 0.5 ms`), falling back to single-thread
/// 4-tap [`crate::color_science::LutInterpolationMode::Tetrahedral`] per-pixel grading when
/// non-point effects (grain, light leak, framing matte, or Log input) are active.
pub fn cpu_grade_rgb_scope_fast_into(
    rgb_bytes: &[u8],
    dst_rgb: &mut [u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    lut_slice: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) {
    let (img_w, img_h) = (width as usize, height as usize);
    let pixel_count = img_w.saturating_mul(img_h);
    let expected_bytes = pixel_count.saturating_mul(RGB_CHANNELS);
    if pixel_count == 0 || rgb_bytes.len() < expected_bytes || dst_rgb.len() < expected_bytes {
        dst_rgb.fill(0);
        return;
    }
    if super::scope_lut::try_grade_rgb_scope_lut_into(
        rgb_bytes, dst_rgb, width, height, recipe, lut_slice, stock_id,
    ) {
        return;
    }
    cpu_grade_rgb_scope_direct_into(
        rgb_bytes, dst_rgb, width, height, recipe, lut_slice, stock_id,
    );
}

#[expect(
    clippy::cast_precision_loss,
    reason = "thumbnail dimensions (< 65536) fit losslessly in f32"
)]
pub(super) fn cpu_grade_rgb_scope_direct_into(
    rgb_bytes: &[u8],
    dst_rgb: &mut [u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    lut_slice: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) {
    let (img_w, img_h) = (width as usize, height as usize);
    let pixel_count = img_w.saturating_mul(img_h);
    let expected_bytes = pixel_count.saturating_mul(RGB_CHANNELS);
    if pixel_count == 0 || rgb_bytes.len() < expected_bytes || dst_rgb.len() < expected_bytes {
        dst_rgb.fill(0);
        return;
    }
    let cm = recipe.color_matrix_array();
    let fallback_lut = lut_slice
        .is_none()
        .then(|| resolve_recipe_lut(recipe, stock_id))
        .flatten();
    let effective_lut = lut_slice.or(fallback_lut.as_deref().map(Vec::as_slice));
    let mut ctx = PixelGradeContext::from_recipe_with_working_space(
        recipe,
        &cm,
        effective_lut,
        stock_id,
        0.0,
        None,
        WorkingSpaceMode::LegacySrgb,
    );
    ctx.lut_interp = crate::color_science::lut_3d::LutInterpolationMode::Tetrahedral;
    let full_width_f = width.max(1) as f32;
    let full_height_f = height.max(1) as f32;
    ctx.grain_max_dim = full_width_f.max(full_height_f);
    ctx.full_aspect_ratio = full_width_f / full_height_f;
    let advanced_color = AdvancedColorContext::from_recipe_if_active(recipe);
    let row_config = RowGradeConfig {
        out_w: img_w,
        tile_off_x: 0.0,
        tile_off_y: 0.0,
        inv_full_w: 1.0 / full_width_f,
        inv_full_h: 1.0 / full_height_f,
        decode_log: !recipe.is_raw.is_raw()
            && recipe.log_mode == crate::recipe::SensorLogMode::AcesCct,
        rgb_bytes,
        spatial_plane_opt: None,
        guided_models_opt: None,
        advanced_color_opt: advanced_color.as_ref(),
        ctx: &ctx,
    };
    let row_bytes = img_w * RGB_CHANNELS;
    dst_rgb[..expected_bytes]
        .chunks_exact_mut(row_bytes)
        .enumerate()
        .for_each(|(py, row_out)| row_config.grade_row_into(py, row_out));
}

#[must_use]
pub fn cpu_grade_rgb_reference(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Vec<u8> {
    let (img_w, img_h) = (width as usize, height as usize);
    let pixel_count = img_w * img_h;
    let mut out = vec![0u8; pixel_count * RGB_CHANNELS];
    if pixel_count == 0 || rgb_bytes.len() < pixel_count * RGB_CHANNELS {
        log::warn!(
            "cpu_grade_rgb_reference buffer length mismatch: got {} bytes, expected {}",
            rgb_bytes.len(),
            pixel_count * RGB_CHANNELS
        );
        return out;
    }
    cpu_grade_rgb_into_reference(rgb_bytes, &mut out, width, height, recipe, stock_id);
    out
}

/// Grades an owned unbounded `Linear Rec.2020 (D65)` scene-referred (`is_raw = 1`) float plane
/// with host-fused CIE `CAT16` `(temperature, tint)` adaptation, WB-adaptive Generalized Anscombe
/// VST + 5-scale `Y0U0V0` À-Trous wavelet denoising (suppressing redundant post-optics NLM),
/// smooth $C^1$ gamut compression, wide-gamut `AgX`, and `Kirk 2019 CIE 2006 LMS Yrg` output mapping.
#[must_use]
pub fn cpu_grade_scene_rec2020_plane_owned_with_noise_reference(
    mut base_plane: Vec<[f32; 3]>,
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
) -> Vec<u8> {
    let mut raw_recipe = recipe.for_raw_input();
    let (img_w, img_h) = (width as usize, height as usize);
    let pixel_count = img_w * img_h;
    if pixel_count == 0 || base_plane.len() < pixel_count {
        return vec![0u8; pixel_count * RGB_CHANNELS];
    }
    base_plane.truncate(pixel_count);

    let vst_cfg = WaveletDenoiseConfig::from_recipe_and_noise(
        &raw_recipe,
        dng_noise,
        stock_id,
        capture_wavelet_scale_mode_for_recipe(&raw_recipe),
    );
    if vst_cfg.is_active() {
        cpu_denoise_vst_atrous_in_place(&mut base_plane, width, height, &vst_cfg);
        raw_recipe.denoise_luma = 0.0;
        raw_recipe.denoise_chroma = 0.0;
    }

    let window = CpuTileWindow::full_frame(width, height);
    let guided_pre_spatial = (raw_recipe.effective_guided_oklab_chroma_smooth() > 0.0
        && !needs_pregrade_optics_eval(&raw_recipe, &window))
    .then(|| base_plane.clone());
    base_plane = evaluate_float_spatial_or_optics_with_mode(
        base_plane,
        window,
        &raw_recipe,
        stock_id,
        dng_noise,
        WorkingSpaceMode::SceneLinearRec2020,
    );
    dispatch_cpu_grade_rows_with_mode(
        (img_w, img_h),
        &[],
        Some(&base_plane),
        RowGradeOverrides {
            dng_noise,
            guided_pre_spatial_opt: guided_pre_spatial.as_deref(),
            guided_already_neg_scanned: guided_pre_spatial.is_none(),
        },
        &raw_recipe,
        stock_id,
        WorkingSpaceMode::SceneLinearRec2020,
    )
}

/// Grades a borrowed unbounded `Linear Rec.2020 (D65)` scene-referred (`is_raw = 1`) float plane.
#[must_use]
pub fn cpu_grade_scene_rec2020_plane_with_noise_reference(
    base_plane: &[[f32; 3]],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
) -> Vec<u8> {
    let raw_recipe = recipe.for_raw_input();
    let (img_w, img_h) = (width as usize, height as usize);
    let pixel_count = img_w * img_h;
    if pixel_count == 0 || base_plane.len() < pixel_count {
        return vec![0u8; pixel_count * RGB_CHANNELS];
    }
    let plane_slice = &base_plane[..pixel_count];
    let window = CpuTileWindow::full_frame(width, height);
    let (noise_a, iso_norm) = resolve_recipe_noise_a_and_iso(&raw_recipe, dng_noise);
    let eff_recipe = resolve_effective_raw_chroma_recipe(&raw_recipe, noise_a, iso_norm);
    if has_spatial_filters(&eff_recipe)
        || stock_id.is_some()
        || needs_pregrade_optics_eval(&eff_recipe, &window)
    {
        return cpu_grade_scene_rec2020_plane_owned_with_noise_reference(
            plane_slice.to_vec(),
            width,
            height,
            &raw_recipe,
            stock_id,
            dng_noise,
        );
    }
    dispatch_cpu_grade_rows_with_mode(
        (img_w, img_h),
        &[],
        Some(plane_slice),
        RowGradeOverrides {
            dng_noise,
            ..RowGradeOverrides::default()
        },
        &raw_recipe,
        stock_id,
        WorkingSpaceMode::SceneLinearRec2020,
    )
}

/// Grades an owned display-encoded `Rec.2020 (D65)` float plane (`is_raw = 0`, e.g. imported
/// `Display P3` photos) while preserving wide-gamut `Display P3` chroma into `OutputColorSpace`.
#[must_use]
pub fn cpu_grade_display_rec2020_plane_owned_with_noise_reference(
    mut base_plane: Vec<[f32; 3]>,
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
) -> Vec<u8> {
    let rgb_recipe = recipe.for_rgb_input();
    let (img_w, img_h) = (width as usize, height as usize);
    let pixel_count = img_w * img_h;
    if pixel_count == 0 || base_plane.len() < pixel_count {
        return vec![0u8; pixel_count * RGB_CHANNELS];
    }
    base_plane.truncate(pixel_count);
    let window = CpuTileWindow::full_frame(width, height);
    let guided_pre_spatial = (rgb_recipe.effective_guided_oklab_chroma_smooth() > 0.0
        && !needs_pregrade_optics_eval(&rgb_recipe, &window))
    .then(|| base_plane.clone());
    base_plane = evaluate_float_spatial_or_optics_with_mode(
        base_plane,
        window,
        &rgb_recipe,
        stock_id,
        dng_noise,
        WorkingSpaceMode::DisplayRec2020,
    );
    dispatch_cpu_grade_rows_with_mode(
        (img_w, img_h),
        &[],
        Some(&base_plane),
        RowGradeOverrides {
            dng_noise,
            guided_pre_spatial_opt: guided_pre_spatial.as_deref(),
            guided_already_neg_scanned: guided_pre_spatial.is_none(),
        },
        &rgb_recipe,
        stock_id,
        WorkingSpaceMode::DisplayRec2020,
    )
}

/// Evaluates the post-matrix pre-clip out-of-gamut warning mask from an unclipped pre-grade
/// `RGB8` or floating-point working-space plane, matching `eval_post_matrix_gamut_warning_preview`
/// in `shaders/include/preview_overlays.tmpl.wgsl` 1:1.
#[must_use]
pub(crate) fn evaluate_preclip_gamut_mask_cpu(
    preclip_rgb8: Option<&[u8]>,
    preclip_float_plane: Option<(&[[f32; 3]], WorkingSpaceMode)>,
    pixel_count: usize,
    recipe: &FilmRecipe,
) -> Vec<bool> {
    if pixel_count == 0 || !recipe.gamut_warning_space.is_active() {
        return Vec::new();
    }
    let working_space = preclip_float_plane.map_or(WorkingSpaceMode::LegacySrgb, |(_, ws)| ws);
    let effective_recipe = match working_space {
        WorkingSpaceMode::SceneLinearRec2020 => recipe.for_raw_input(),
        WorkingSpaceMode::DisplayRec2020 | WorkingSpaceMode::LegacySrgb => recipe.for_rgb_input(),
    };
    let cm = effective_recipe.color_matrix_array();
    let mut ctx = PixelGradeContext::from_recipe_with_working_space(
        &effective_recipe,
        &cm,
        None,
        effective_recipe.film_stock,
        0.0,
        None,
        working_space,
    );
    ctx.preview_overlay_pass = super::PreviewOverlayPass::Enabled;

    if let Some((plane, _)) = preclip_float_plane {
        let len = plane.len().min(pixel_count);
        let mut mask = vec![false; pixel_count];
        for (dst, &sample) in mask.iter_mut().zip(plane.iter().take(len)) {
            *dst = super::eval_post_matrix_gamut_warning_cpu(sample, &ctx);
        }
        return mask;
    }
    if let Some(bytes) = preclip_rgb8 {
        let decode_log = !effective_recipe.is_raw.is_raw()
            && effective_recipe.log_mode == crate::recipe::SensorLogMode::AcesCct;
        let chunks = bytes.as_chunks::<{ RGB_CHANNELS }>().0;
        let len = chunks.len().min(pixel_count);
        let mut mask = vec![false; pixel_count];
        for (dst, &px) in mask.iter_mut().zip(chunks.iter().take(len)) {
            let sample = decode_rgb_px(px, decode_log);
            *dst = super::eval_post_matrix_gamut_warning_cpu(sample, &ctx);
        }
        return mask;
    }
    Vec::new()
}
