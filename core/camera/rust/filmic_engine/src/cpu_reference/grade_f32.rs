//! Unquantized 32-bit `f32` CPU reference grading entrypoints for genuine 16-bit PNG/TIFF/JXL
//! export without intermediate 8-bit rounding.
//!
//! Runs stock-intensity LUT/character blending, linear pre-grade spot healing & local adjustment
//! masks, optional 5-scale Generalized Anscombe VST + À-Trous wavelet denoising (for calibrated
//! scene-referred Rec.2020 DNGs), spatial optics/clarity/halation/CAS, SIMD 8-wide pixel grading,
//! and 32-bit `f32` post-grade 3-way `OKab` color balance wheels + targeted `OKLCH` color slices.

use super::{
    GrainRowCache, PixelGradeContext, SIMD_BLOCK_LANES, decode_base_plane_cpu, decode_rgb_px,
    dispatch::compute_guided_oklab_models_plane_cpu,
    grade_pixel_block_8_floats_with_guided, grade_pixel_rgb_floats_with_guided,
    has_spatial_filters, iec_oetf_extended_channel,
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
        GuidedOklabLinearModel, OutputColorSpace, apply_advanced_color_to_rgb_f32_in_place,
        apply_local_layers_to_float_plane_in_place, apply_local_layers_to_rgb8_in_place,
        apply_spot_heal_strokes_to_float_plane_in_place, apply_spot_heal_strokes_to_rgb8_in_place,
        filmic_hdr::{FILMIC_HDR_HEADROOM_EPSILON, sanitize_filmic_hdr_headroom},
        iec_61966_2_1_eotf,
    },
    constants::{
        LUMA_B, LUMA_G, LUMA_R, REC2020_LUMA_B, REC2020_LUMA_G, REC2020_LUMA_R, RGB_CHANNELS,
    },
    cpu_reference_spatial::{SpatialContext, apply_spatial_filters_with_context_cpu},
    pipeline::{dng_opcode::DngNoiseModel, grading::extensions::resolve_stock_and_blended_lut},
    presets::{FilmStockId, StockSensitometry},
    recipe::FilmRecipe,
};

const ISO_GAIN_MAP_OFFSET: f32 = 1.0 / 64.0;
const DIFFUSE_WHITE_FLOOR_LINEAR: f32 = 1.0;
const MIN_EXPOSURE_EV_CLAMP: f32 = -12.0;
const MAX_EXPOSURE_EV_CLAMP: f32 = 12.0;
const DISPLAY_P3_LUMA_WEIGHTS: [f32; RGB_CHANNELS] = [0.228_97, 0.691_74, 0.079_29];
const HDR_ONSET_CEILING: f32 = 0.98;
const HDR_SPAN_FLOOR: f32 = 1.0e-4;
const SMOOTHERSTEP_A: f32 = 6.0;
const SMOOTHERSTEP_B: f32 = 15.0;
const SMOOTHERSTEP_C: f32 = 10.0;

#[inline]
fn smootherstep01(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * x * (x * (x * SMOOTHERSTEP_A - SMOOTHERSTEP_B) + SMOOTHERSTEP_C)
}

fn capture_scene_linear_hdr_metric(
    scene_rec2020: &[[f32; RGB_CHANNELS]],
    exposure_ev: f32,
    headroom_stops: f32,
) -> Option<Vec<f32>> {
    let headroom = sanitize_filmic_hdr_headroom(headroom_stops);
    if headroom < FILMIC_HDR_HEADROOM_EPSILON || scene_rec2020.is_empty() {
        return None;
    }
    let cfg = gainmap_iso::ShoulderHeadroomConfig::with_headroom_stops(headroom);
    let peak_mix = cfg.peak_channel_mix.clamp(0.0, 1.0);
    let luma_mix = 1.0 - peak_mix;
    let ev_gain = if exposure_ev.is_finite() {
        exposure_ev
            .clamp(MIN_EXPOSURE_EV_CLAMP, MAX_EXPOSURE_EV_CLAMP)
            .exp2()
    } else {
        1.0
    };
    let compute = |&[r, g, b]: &[f32; RGB_CHANNELS]| -> f32 {
        let rc = if r.is_finite() { r.max(0.0) } else { 0.0 };
        let gc = if g.is_finite() { g.max(0.0) } else { 0.0 };
        let bc = if b.is_finite() { b.max(0.0) } else { 0.0 };
        let luma = REC2020_LUMA_R * rc + REC2020_LUMA_G * gc + REC2020_LUMA_B * bc;
        let peak = rc.max(gc).max(bc);
        (luma_mix * luma + peak_mix * peak) * ev_gain
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        use rayon::prelude::*;
        Some(scene_rec2020.par_iter().map(compute).collect())
    }
    #[cfg(target_arch = "wasm32")]
    Some(scene_rec2020.iter().map(compute).collect())
}

fn apply_hdr_headroom_to_display_f32_in_place(
    pixels: &mut [[f32; RGB_CHANNELS]],
    scene_metric: Option<&[f32]>,
    color_space: OutputColorSpace,
    headroom_stops: f32,
) {
    let headroom = sanitize_filmic_hdr_headroom(headroom_stops);
    if headroom < FILMIC_HDR_HEADROOM_EPSILON || pixels.is_empty() {
        return;
    }
    let cfg = gainmap_iso::ShoulderHeadroomConfig::with_headroom_stops(headroom);
    let onset = cfg.onset_linear.clamp(0.0, HDR_ONSET_CEILING);
    let inv_span = 1.0 / (cfg.ceiling_linear - onset).max(HDR_SPAN_FLOOR);
    let inv_white_denom = 1.0 / (DIFFUSE_WHITE_FLOOR_LINEAR + ISO_GAIN_MAP_OFFSET);
    let [wr, wg, wb] = match color_space {
        OutputColorSpace::Srgb => [LUMA_R, LUMA_G, LUMA_B],
        OutputColorSpace::DisplayP3 => DISPLAY_P3_LUMA_WEIGHTS,
    };
    let max_linear = headroom.exp2();
    let boost_pixel = |(idx, px): (usize, &mut [f32; RGB_CHANNELS])| {
        let lin = px.map(iec_61966_2_1_eotf);
        let sdr_y = wr * lin[0] + wg * lin[1] + wb * lin[2];
        if sdr_y <= onset {
            return;
        }
        let gate = smootherstep01((sdr_y - onset) * inv_span);
        let boost_stops = if let Some(metric) = scene_metric {
            let sy = metric.get(idx).copied().unwrap_or(0.0);
            if sy <= DIFFUSE_WHITE_FLOOR_LINEAR {
                0.0
            } else {
                let ratio = (sy + ISO_GAIN_MAP_OFFSET) * inv_white_denom;
                if ratio <= 1.0 {
                    0.0
                } else {
                    gate * headroom * (ratio.log2() / headroom).tanh()
                }
            }
        } else {
            gate * headroom
        };
        if boost_stops > 0.0 {
            let luts = super::context::TransferLutRefs::resolve();
            let scale = boost_stops.exp2().min(max_linear);
            *px = lin.map(|c| iec_oetf_extended_channel((c * scale).min(max_linear), luts));
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        use rayon::prelude::*;
        pixels.par_iter_mut().enumerate().for_each(boost_pixel);
    }
    #[cfg(target_arch = "wasm32")]
    pixels.iter_mut().enumerate().for_each(boost_pixel);
}

fn build_spatial_context_f32(
    recipe: &FilmRecipe,
    full_w: u32,
    full_h: u32,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
    working_space: WorkingSpaceMode,
) -> SpatialContext {
    let noise_override = dng_noise.map(|m| (m.noise_a, m.noise_b));
    SpatialContext::from_recipe(
        recipe,
        full_w as usize,
        full_h as usize,
        stock_id,
        noise_override,
    )
    .with_rec2020(working_space.is_rec2020())
}

fn evaluate_full_frame_spatial_f32(
    base_plane: Vec<[f32; RGB_CHANNELS]>,
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
    working_space: WorkingSpaceMode,
) -> Vec<[f32; RGB_CHANNELS]> {
    let window = CpuTileWindow::full_frame(width, height);
    let (noise_a, iso_norm) = resolve_recipe_noise_a_and_iso(recipe, dng_noise);
    let eff_recipe = resolve_effective_raw_chroma_recipe(recipe, noise_a, iso_norm);
    if needs_pregrade_optics_eval(&eff_recipe, &window) {
        let sp_ctx = build_spatial_context_f32(
            &eff_recipe,
            width,
            height,
            stock_id,
            dng_noise,
            working_space,
        );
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
        let sp_ctx = build_spatial_context_f32(
            &eff_recipe,
            width,
            height,
            stock_id,
            dng_noise,
            working_space,
        );
        return apply_spatial_filters_with_context_cpu(
            base_plane,
            width as usize,
            height as usize,
            &eff_recipe,
            sp_ctx,
        );
    }
    base_plane
}

fn apply_pregrade_float_edits_in_place(
    plane: &mut [[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
) {
    if recipe.has_active_spot_heals() {
        apply_spot_heal_strokes_to_float_plane_in_place(plane, width, height, &recipe.spot_heals);
    }
    if recipe.has_active_local_adjustments() {
        apply_local_layers_to_float_plane_in_place(
            plane,
            width,
            height,
            recipe.is_raw.is_raw(),
            &recipe.local_layers,
        );
    }
}

struct FloatRowGradeArgs<'a> {
    out_w: usize,
    inv_full_w: f32,
    inv_full_h: f32,
    decode_log: bool,
    rgb_bytes: &'a [u8],
    spatial_plane_opt: Option<&'a [[f32; RGB_CHANNELS]]>,
    guided_models_opt: Option<&'a [GuidedOklabLinearModel]>,
    ctx: &'a PixelGradeContext<'a>,
}

impl FloatRowGradeArgs<'_> {
    fn grade_row_stream<F>(&self, py: usize, row_out: &mut [[f32; RGB_CHANNELS]], mut fetch_px: F)
    where
        F: FnMut(usize) -> [f32; RGB_CHANNELS],
    {
        let py_f32 = f32::from(u16::try_from(py).unwrap_or(u16::MAX));
        let v_coord = (py_f32 + 0.5) * self.inv_full_h;
        let mut grain_cache = GrainRowCache::default();
        let mut x_plus_half = 0.5_f32;
        let row_guided = self
            .guided_models_opt
            .map(|plane| &plane[py * self.out_w..(py + 1) * self.out_w]);
        let mut px = 0_usize;

        while px + SIMD_BLOCK_LANES <= self.out_w {
            let uvs_8: [(f32, f32); SIMD_BLOCK_LANES] = std::array::from_fn(|_| {
                let u_coord = x_plus_half * self.inv_full_w;
                x_plus_half += 1.0_f32;
                (u_coord, v_coord)
            });
            let src_8: [[f32; RGB_CHANNELS]; SIMD_BLOCK_LANES] =
                std::array::from_fn(|lane| fetch_px(px + lane));
            let guided_8: [Option<GuidedOklabLinearModel>; SIMD_BLOCK_LANES] =
                std::array::from_fn(|lane| row_guided.map(|g| g[px + lane]));
            let floats_8 = grade_pixel_block_8_floats_with_guided(
                src_8,
                guided_8,
                (px, py),
                uvs_8,
                self.ctx,
                &mut grain_cache,
            );
            row_out[px..px + SIMD_BLOCK_LANES].copy_from_slice(&floats_8);
            px += SIMD_BLOCK_LANES;
        }
        while px < self.out_w {
            let u_coord = x_plus_half * self.inv_full_w;
            x_plus_half += 1.0_f32;
            row_out[px] = grade_pixel_rgb_floats_with_guided(
                fetch_px(px),
                row_guided.map(|g| g[px]),
                (px, py),
                (u_coord, v_coord),
                self.ctx,
                &mut grain_cache,
            );
            px += 1;
        }
    }

    fn grade_row_into(&self, py: usize, row_out: &mut [[f32; RGB_CHANNELS]]) {
        if let Some(spatial_plane) = self.spatial_plane_opt {
            let row_spatial = &spatial_plane[py * self.out_w..(py + 1) * self.out_w];
            self.grade_row_stream(py, row_out, |px| row_spatial[px]);
        } else {
            let row_bytes = self.out_w * RGB_CHANNELS;
            let row_in = self.rgb_bytes[py * row_bytes..(py + 1) * row_bytes]
                .as_chunks::<{ RGB_CHANNELS }>()
                .0;
            self.grade_row_stream(py, row_out, |px| decode_rgb_px(row_in[px], self.decode_log));
        }
    }
}

#[derive(Default, Clone, Copy)]
struct FloatGuidedOverrides<'a> {
    guided_pre_spatial_opt: Option<&'a [[f32; RGB_CHANNELS]]>,
    guided_already_neg_scanned: bool,
    hdr_scene_metric: Option<&'a [f32]>,
}

#[derive(Clone, Copy)]
struct FloatDispatchConfig<'a> {
    width: u32,
    height: u32,
    dng_noise: Option<DngNoiseModel>,
    recipe: &'a FilmRecipe,
    stock_id: Option<FilmStockId>,
    lut_slice: Option<&'a [f32]>,
    working_space: WorkingSpaceMode,
}

#[expect(
    clippy::cast_precision_loss,
    reason = "bounded image dimensions (< 65536) fit losslessly in f32"
)]
fn dispatch_cpu_grade_rows_to_f32(
    rgb_bytes: &[u8],
    spatial_plane_opt: Option<&[[f32; RGB_CHANNELS]]>,
    guided_overrides: FloatGuidedOverrides<'_>,
    cfg: FloatDispatchConfig<'_>,
) -> Vec<[f32; RGB_CHANNELS]> {
    let FloatDispatchConfig {
        width,
        height,
        dng_noise,
        recipe,
        stock_id,
        lut_slice,
        working_space,
    } = cfg;
    let (out_w, out_h) = (width as usize, height as usize);
    let pixel_count = out_w.saturating_mul(out_h);
    let mut out = vec![[0.0_f32; RGB_CHANNELS]; pixel_count];
    if pixel_count == 0 {
        return out;
    }

    let cm = recipe.color_matrix_array();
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
    if let Some(noise) = dng_noise {
        ctx.apply_noise_profile(noise.noise_a, noise.iso_norm);
    }
    let full_width_f = width.max(1) as f32;
    let full_height_f = height.max(1) as f32;
    ctx.grain_max_dim = full_width_f.max(full_height_f);
    ctx.tile_offset = (0, 0);
    ctx.full_aspect_ratio = full_width_f / full_height_f;

    let decode_log = !is_raw && recipe.log_mode == crate::recipe::SensorLogMode::AcesCct;
    let guided_plane_opt = guided_overrides
        .guided_pre_spatial_opt
        .or(if rgb_bytes.is_empty() {
            spatial_plane_opt
        } else {
            None
        });
    let guided_neg_scan = (!guided_overrides.guided_already_neg_scanned)
        .then(|| recipe.effective_negative_scan_config());
    let guided_models = compute_guided_oklab_models_plane_cpu(
        CpuTileWindow::full_frame(width, height),
        rgb_bytes,
        guided_plane_opt,
        decode_log,
        guided_neg_scan,
        &ctx,
    );
    let row_args = FloatRowGradeArgs {
        out_w,
        inv_full_w: 1.0 / full_width_f,
        inv_full_h: 1.0 / full_height_f,
        decode_log,
        rgb_bytes,
        spatial_plane_opt,
        guided_models_opt: guided_models.as_deref(),
        ctx: &ctx,
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        use rayon::prelude::*;
        out.par_chunks_exact_mut(out_w)
            .enumerate()
            .for_each(|(py, row_out)| row_args.grade_row_into(py, row_out));
    }
    #[cfg(target_arch = "wasm32")]
    {
        out.chunks_exact_mut(out_w)
            .enumerate()
            .for_each(|(py, row_out)| row_args.grade_row_into(py, row_out));
    }
    apply_hdr_headroom_to_display_f32_in_place(
        &mut out,
        guided_overrides.hdr_scene_metric,
        recipe.color_space,
        recipe.hdr_headroom,
    );
    apply_advanced_color_to_rgb_f32_in_place(&mut out, recipe);
    out
}

/// Grades an owned unbounded `Linear Rec.2020 (D65)` scene-referred float plane directly to
/// unquantized display-encoded `[0.0, 1.0]` `f32` RGB pixels, including 5-scale VST wavelet
/// denoising, stock-intensity blending, spot heal / local mask layers, and 32-bit `f32`
/// post-grade 3-way wheels + targeted `OKLCH` color slices.
#[must_use]
pub fn cpu_grade_scene_rec2020_plane_to_rgb_f32(
    mut base_plane: Vec<[f32; RGB_CHANNELS]>,
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
) -> Vec<[f32; RGB_CHANNELS]> {
    let pixel_count = (width as usize).saturating_mul(height as usize);
    if pixel_count == 0 || base_plane.len() < pixel_count {
        log::warn!(
            "cpu_grade_scene_rec2020_plane_to_rgb_f32 length mismatch: got {}, expected {pixel_count}",
            base_plane.len()
        );
        return vec![[0.0_f32; RGB_CHANNELS]; pixel_count];
    }
    base_plane.truncate(pixel_count);
    let mut effective_recipe = recipe.without_range_isolation_preview().for_raw_input();
    let (resolved_stock, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, None);
    apply_pregrade_float_edits_in_place(&mut base_plane, width, height, &effective_recipe);

    let vst_cfg = WaveletDenoiseConfig::from_recipe_and_noise(
        &effective_recipe,
        dng_noise,
        resolved_stock,
        capture_wavelet_scale_mode_for_recipe(&effective_recipe),
    );
    if vst_cfg.is_active() {
        cpu_denoise_vst_atrous_in_place(&mut base_plane, width, height, &vst_cfg);
        effective_recipe.denoise_luma = 0.0;
        effective_recipe.denoise_chroma = 0.0;
    }

    let hdr_scene_metric = capture_scene_linear_hdr_metric(
        &base_plane,
        effective_recipe.exposure_compensation,
        effective_recipe.hdr_headroom,
    );
    let window = CpuTileWindow::full_frame(width, height);
    let guided_pre_spatial = (effective_recipe.effective_guided_oklab_chroma_smooth() > 0.0
        && !needs_pregrade_optics_eval(&effective_recipe, &window))
    .then(|| base_plane.clone());
    let spatial = evaluate_full_frame_spatial_f32(
        base_plane,
        width,
        height,
        &effective_recipe,
        resolved_stock,
        dng_noise,
        WorkingSpaceMode::SceneLinearRec2020,
    );
    dispatch_cpu_grade_rows_to_f32(
        &[],
        Some(&spatial),
        FloatGuidedOverrides {
            guided_pre_spatial_opt: guided_pre_spatial.as_deref(),
            guided_already_neg_scanned: guided_pre_spatial.is_none(),
            hdr_scene_metric: hdr_scene_metric.as_deref(),
        },
        FloatDispatchConfig {
            width,
            height,
            dng_noise,
            recipe: &effective_recipe,
            stock_id: resolved_stock,
            lut_slice: resolved_lut.as_slice(),
            working_space: WorkingSpaceMode::SceneLinearRec2020,
        },
    )
}

/// Grades an owned display-encoded `Rec.2020 (D65)` wide-gamut float plane directly to unquantized
/// `[0.0, 1.0]` `f32` RGB pixels.
#[must_use]
pub fn cpu_grade_display_rec2020_plane_to_rgb_f32(
    mut base_plane: Vec<[f32; RGB_CHANNELS]>,
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
) -> Vec<[f32; RGB_CHANNELS]> {
    let pixel_count = (width as usize).saturating_mul(height as usize);
    if pixel_count == 0 || base_plane.len() < pixel_count {
        log::warn!(
            "cpu_grade_display_rec2020_plane_to_rgb_f32 length mismatch: got {}, expected {pixel_count}",
            base_plane.len()
        );
        return vec![[0.0_f32; RGB_CHANNELS]; pixel_count];
    }
    base_plane.truncate(pixel_count);
    let mut effective_recipe = recipe.without_range_isolation_preview().for_rgb_input();
    let (resolved_stock, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, None);
    apply_pregrade_float_edits_in_place(&mut base_plane, width, height, &effective_recipe);

    let window = CpuTileWindow::full_frame(width, height);
    let guided_pre_spatial = (effective_recipe.effective_guided_oklab_chroma_smooth() > 0.0
        && !needs_pregrade_optics_eval(&effective_recipe, &window))
    .then(|| base_plane.clone());
    let spatial = evaluate_full_frame_spatial_f32(
        base_plane,
        width,
        height,
        &effective_recipe,
        resolved_stock,
        dng_noise,
        WorkingSpaceMode::DisplayRec2020,
    );
    dispatch_cpu_grade_rows_to_f32(
        &[],
        Some(&spatial),
        FloatGuidedOverrides {
            guided_pre_spatial_opt: guided_pre_spatial.as_deref(),
            guided_already_neg_scanned: guided_pre_spatial.is_none(),
            hdr_scene_metric: None,
        },
        FloatDispatchConfig {
            width,
            height,
            dng_noise,
            recipe: &effective_recipe,
            stock_id: resolved_stock,
            lut_slice: resolved_lut.as_slice(),
            working_space: WorkingSpaceMode::DisplayRec2020,
        },
    )
}

/// Grades an owned display-referred `sRGB` float plane (uncalibrated archival DNGs or 32-bit
/// float TIFF fallbacks) directly to unquantized `[0.0, 1.0]` `f32` RGB pixels.
#[must_use]
pub fn cpu_grade_float_plane_to_rgb_f32(
    mut base_plane: Vec<[f32; RGB_CHANNELS]>,
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
) -> Vec<[f32; RGB_CHANNELS]> {
    let pixel_count = (width as usize).saturating_mul(height as usize);
    if pixel_count == 0 || base_plane.len() < pixel_count {
        log::warn!(
            "cpu_grade_float_plane_to_rgb_f32 length mismatch: got {}, expected {pixel_count}",
            base_plane.len()
        );
        return vec![[0.0_f32; RGB_CHANNELS]; pixel_count];
    }
    base_plane.truncate(pixel_count);
    let mut effective_recipe = recipe.without_range_isolation_preview().for_rgb_input();
    let (resolved_stock, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, None);
    apply_pregrade_float_edits_in_place(&mut base_plane, width, height, &effective_recipe);

    let window = CpuTileWindow::full_frame(width, height);
    let guided_pre_spatial = (effective_recipe.effective_guided_oklab_chroma_smooth() > 0.0
        && !needs_pregrade_optics_eval(&effective_recipe, &window))
    .then(|| base_plane.clone());
    let spatial = evaluate_full_frame_spatial_f32(
        base_plane,
        width,
        height,
        &effective_recipe,
        resolved_stock,
        dng_noise,
        WorkingSpaceMode::LegacySrgb,
    );
    dispatch_cpu_grade_rows_to_f32(
        &[],
        Some(&spatial),
        FloatGuidedOverrides {
            guided_pre_spatial_opt: guided_pre_spatial.as_deref(),
            guided_already_neg_scanned: guided_pre_spatial.is_none(),
            hdr_scene_metric: None,
        },
        FloatDispatchConfig {
            width,
            height,
            dng_noise,
            recipe: &effective_recipe,
            stock_id: resolved_stock,
            lut_slice: resolved_lut.as_slice(),
            working_space: WorkingSpaceMode::LegacySrgb,
        },
    )
}

fn evaluate_rgb_spatial_plane_f32(
    src_bytes: &[u8],
    width: u32,
    height: u32,
    effective_recipe: &FilmRecipe,
    resolved_stock: Option<FilmStockId>,
) -> (Option<Vec<[f32; RGB_CHANNELS]>>, bool) {
    let (img_w, img_h) = (width as usize, height as usize);
    let pixel_count = img_w.saturating_mul(img_h);
    let window = CpuTileWindow::full_frame(width, height);
    let is_raw = effective_recipe.is_raw.is_raw();
    let (noise_a, iso_norm) = resolve_recipe_noise_a_and_iso(effective_recipe, None);
    let eff_spatial = resolve_effective_raw_chroma_recipe(effective_recipe, noise_a, iso_norm);
    let use_pregrade_optics = needs_pregrade_optics_eval(&eff_spatial, &window);
    let needs_spatial =
        use_pregrade_optics || has_spatial_filters(&eff_spatial) || resolved_stock.is_some();

    let spatial_plane_opt = if use_pregrade_optics {
        let raw_plane = unpack_raw_rgb8_plane(src_bytes, pixel_count);
        let sp_ctx = build_spatial_context_f32(
            &eff_spatial,
            width,
            height,
            resolved_stock,
            None,
            WorkingSpaceMode::LegacySrgb,
        );
        let sensor_model = StockSensitometry::resolve(&eff_spatial, resolved_stock).sensor_model;
        Some(evaluate_pregrade_optics_and_spatial_with_options_cpu(
            &raw_plane,
            window,
            &eff_spatial,
            sp_ctx,
            PregradeOpticsOptions {
                keystone_inv: None,
                sensor_model,
            },
        ))
    } else if needs_spatial {
        let base_plane = decode_base_plane_cpu(
            src_bytes,
            pixel_count,
            is_raw,
            effective_recipe.log_mode.code(),
        );
        let sp_ctx = build_spatial_context_f32(
            &eff_spatial,
            width,
            height,
            resolved_stock,
            None,
            WorkingSpaceMode::LegacySrgb,
        );
        Some(apply_spatial_filters_with_context_cpu(
            base_plane,
            img_w,
            img_h,
            &eff_spatial,
            sp_ctx,
        ))
    } else {
        None
    };
    (spatial_plane_opt, use_pregrade_optics)
}

/// Grades an 8-bit RGB raster directly to unquantized `[0.0, 1.0]` `f32` RGB pixels so post-grade
/// film curves, 3D LUTs, 3-way wheels, and targeted `OKLCH` slices keep full 16-bit precision.
#[must_use]
pub fn cpu_grade_rgb_to_rgb_f32(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Vec<[f32; RGB_CHANNELS]> {
    let pixel_count = (width as usize).saturating_mul(height as usize);
    let expected_bytes = pixel_count.saturating_mul(RGB_CHANNELS);
    if pixel_count == 0 || rgb_bytes.len() < expected_bytes {
        log::warn!(
            "cpu_grade_rgb_to_rgb_f32 length mismatch: got {} bytes, expected {expected_bytes}",
            rgb_bytes.len()
        );
        return vec![[0.0_f32; RGB_CHANNELS]; pixel_count];
    }
    let mut effective_recipe = recipe.without_range_isolation_preview().for_rgb_input();
    let (resolved_stock, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, None);

    let healed_owned;
    let src_bytes: &[u8] = if effective_recipe.has_active_spot_heals()
        || effective_recipe.has_active_local_adjustments()
    {
        let mut owned = rgb_bytes[..expected_bytes].to_vec();
        if effective_recipe.has_active_spot_heals() {
            apply_spot_heal_strokes_to_rgb8_in_place(
                &mut owned,
                width,
                height,
                &effective_recipe.spot_heals,
            );
        }
        if effective_recipe.has_active_local_adjustments() {
            apply_local_layers_to_rgb8_in_place(
                &mut owned,
                width,
                height,
                &effective_recipe.local_layers,
            );
        }
        healed_owned = owned;
        &healed_owned
    } else {
        &rgb_bytes[..expected_bytes]
    };

    let (spatial_plane_opt, use_pregrade_optics) =
        evaluate_rgb_spatial_plane_f32(src_bytes, width, height, &effective_recipe, resolved_stock);
    let guided_overrides = if use_pregrade_optics {
        FloatGuidedOverrides {
            guided_pre_spatial_opt: spatial_plane_opt.as_deref(),
            guided_already_neg_scanned: true,
            hdr_scene_metric: None,
        }
    } else {
        FloatGuidedOverrides::default()
    };

    dispatch_cpu_grade_rows_to_f32(
        src_bytes,
        spatial_plane_opt.as_deref(),
        guided_overrides,
        FloatDispatchConfig {
            width,
            height,
            dng_noise: None,
            recipe: &effective_recipe,
            stock_id: resolved_stock,
            lut_slice: resolved_lut.as_slice(),
            working_space: WorkingSpaceMode::LegacySrgb,
        },
    )
}

/// Grades a flat slice of normalized `[f32; 3]` pixels point-wise in floating-point space
/// (zero 2D spatial filters, zero intermediate 8-bit quantization) with full `stock_intensity`
/// blending and 32-bit `f32` post-grade 3-way `OKab` wheels + targeted `OKLCH` color slices.
#[must_use]
pub(super) fn cpu_grade_rgb_floats_in_working_space(
    rgb_floats: &[[f32; RGB_CHANNELS]],
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    working_space: WorkingSpaceMode,
) -> Vec<[f32; RGB_CHANNELS]> {
    let pixel_count = rgb_floats.len();
    if pixel_count == 0 {
        return Vec::new();
    }
    let mut effective_recipe = recipe.without_range_isolation_preview();
    let (resolved_stock, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, None);
    let cm = effective_recipe.color_matrix_array();
    let mut ctx = PixelGradeContext::from_recipe_with_working_space(
        &effective_recipe,
        &cm,
        resolved_lut.as_slice(),
        resolved_stock,
        0.0,
        None,
        working_space,
    );
    // Point-wise evaluation bypasses the 2D spatial pre-pass, so enable single-pixel negative-scan
    // inversion directly when configured on the recipe.
    ctx.neg_scan = effective_recipe.effective_negative_scan_config();
    let mut grain_cache = GrainRowCache::default();
    let center_uvs = [(0.5_f32, 0.5_f32); SIMD_BLOCK_LANES];
    let no_guided = [None; SIMD_BLOCK_LANES];

    let mut out = Vec::with_capacity(pixel_count);
    let (blocks, tail) = rgb_floats.as_chunks::<SIMD_BLOCK_LANES>();
    for (blk_idx, &blk) in blocks.iter().enumerate() {
        let graded_8 = grade_pixel_block_8_floats_with_guided(
            blk,
            no_guided,
            (blk_idx * SIMD_BLOCK_LANES, 0),
            center_uvs,
            &ctx,
            &mut grain_cache,
        );
        out.extend_from_slice(&graded_8);
    }
    let tail_base = blocks.len() * SIMD_BLOCK_LANES;
    for (offset, &px) in tail.iter().enumerate() {
        let graded = grade_pixel_rgb_floats_with_guided(
            px,
            None,
            (tail_base + offset, 0),
            (0.5_f32, 0.5_f32),
            &ctx,
            &mut grain_cache,
        );
        out.push(graded);
    }
    apply_advanced_color_to_rgb_f32_in_place(&mut out, &effective_recipe);
    out
}

/// Grades a flat slice of scene-linear `ITU-R BT.2020 (D65)` `[f32; 3]` pixels point-wise into
/// display-encoded `[f32; 3]` outputs using Filmic's full RAW/scene-referred tonemapper (`AgX`,
/// `Sigmoid`, or `AnalyticalPrintCascade`), stock-intensity LUT blending, and `f32` advanced color.
#[must_use]
pub fn cpu_grade_scene_rec2020_floats(
    scene_rec2020_floats: &[[f32; RGB_CHANNELS]],
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Vec<[f32; RGB_CHANNELS]> {
    let raw_recipe = recipe.clone().for_raw_input();
    cpu_grade_rgb_floats_in_working_space(
        scene_rec2020_floats,
        &raw_recipe,
        stock_id,
        WorkingSpaceMode::SceneLinearRec2020,
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::{
        cpu_reference::cpu_grade_scene_rec2020_plane_owned_with_noise_reference,
        pipeline::Rgb16Buffer,
        recipe::{ColorBalanceThreeWay, TargetedColorSlice},
    };

    const GRADIENT_W: u32 = 512;
    const GRADIENT_H: u32 = 2;
    const WIDEN_MULTIPLIER_U16: u16 = 257;
    const MIN_UNIQUE_U16_LEVELS: usize = 350;
    const MIN_NON_WIDENED_SAMPLES: usize = 400;
    const MAX_MEAN_PARITY_DIFF_LSB: f32 = 1.5;

    fn build_graded_test_recipe() -> FilmRecipe {
        let mut recipe = FilmRecipe {
            grain_amount: 0.0,
            color_balance_three_way: ColorBalanceThreeWay {
                midtone_hue_deg: 35.0,
                midtone_saturation: 0.28,
                shadow_luma: -0.05,
                midtone_luma: 0.04,
                highlight_luma: 0.03,
            },
            ..FilmRecipe::default()
        };
        recipe.color_slices.push(TargetedColorSlice {
            target_hue_deg: 35.0,
            target_chroma: 0.08,
            target_lightness: 0.55,
            smoothness_deg: 65.0,
            hue_shift_deg: 8.0,
            saturation_delta: 0.20,
            lightness_delta: 0.08,
            uniformity: 0.10,
            isolate_range_preview: false,
        });
        recipe
    }

    #[test]
    fn scene_rec2020_f32_grade_produces_genuine_16bit_ramp_and_matches_8bit() {
        let recipe = build_graded_test_recipe();
        let pixel_count = (GRADIENT_W * GRADIENT_H) as usize;
        #[expect(clippy::cast_precision_loss, reason = "511 fits losslessly in f32")]
        let denom = (GRADIENT_W - 1) as f32;
        let plane: Vec<[f32; RGB_CHANNELS]> = (0..pixel_count)
            .map(|idx| {
                #[expect(clippy::cast_precision_loss, reason = "x < 512 fits losslessly in f32")]
                let t = (idx % (GRADIENT_W as usize)) as f32 / denom;
                let lin = 0.02 + t * 0.90;
                [lin * 1.05, lin * 0.94, lin * 0.80]
            })
            .collect();

        let graded_f32 = cpu_grade_scene_rec2020_plane_to_rgb_f32(
            plane.clone(),
            GRADIENT_W,
            GRADIENT_H,
            &recipe,
            None,
            None,
        );
        let rgb16 = Rgb16Buffer::from_rgb_f32_plane(GRADIENT_W, GRADIENT_H, &graded_f32)
            .expect("valid RGB16 plane");
        let unique_red: BTreeSet<u16> = rgb16
            .samples
            .as_chunks::<RGB_CHANNELS>()
            .0
            .iter()
            .take(GRADIENT_W as usize)
            .map(|px| px[0])
            .collect();
        let non_widened_count = rgb16
            .samples
            .iter()
            .filter(|&&s| s % WIDEN_MULTIPLIER_U16 != 0)
            .count();
        assert!(
            unique_red.len() > MIN_UNIQUE_U16_LEVELS,
            "expected > {MIN_UNIQUE_U16_LEVELS} unique 16-bit red levels, got {}",
            unique_red.len()
        );
        assert!(
            non_widened_count > MIN_NON_WIDENED_SAMPLES,
            "expected genuine non-u8*257 16-bit samples (> {MIN_NON_WIDENED_SAMPLES}), got {non_widened_count}"
        );

        let graded_u8 = cpu_grade_scene_rec2020_plane_owned_with_noise_reference(
            plane, GRADIENT_W, GRADIENT_H, &recipe, None, None,
        );
        let total_diff: f32 = graded_f32
            .iter()
            .flat_map(|px| px.iter())
            .zip(graded_u8.iter())
            .map(|(&f, &u)| (f * 255.0 - f32::from(u)).abs())
            .sum();
        #[expect(clippy::cast_precision_loss, reason = "3072 fits losslessly in f32")]
        let mean_diff = total_diff / (graded_u8.len() as f32);
        assert!(
            mean_diff <= MAX_MEAN_PARITY_DIFF_LSB,
            "mean 32f-vs-8bit parity diff {mean_diff} exceeded {MAX_MEAN_PARITY_DIFF_LSB} LSB"
        );
    }
}
