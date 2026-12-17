//! CPU reference spatial filters: shared 5-octave Burt-Adelson multi-scale pyramid (9-band EIGF
//! Tone Equalizer, Wiener-gated multiplicative Clarity/Texture, and isotropic 3-bounce
//! red-transmission Halation), ISO-adaptive 5×5 YCbCr NLM+Wiener denoise, and CAS + Eberhard acutance.

pub use crate::cpu_reference::{
    grain_emulsion::{
        CpuGrainParams, GrainRowCache, OctaveTripleCache, SmoothGaussianRowCache,
        apply_cpu_film_grain_pixel, apply_cpu_film_grain_pixel_cached, grain_time_to_seed_u32,
        grain_tonal_weight_reference, irwin_hall_normal_simd, irwin_hall_normal_u32, pcg_hash_u32,
        pcg_hash_u32_simd, per_layer_cmy_selwyn_weights, sample_smooth_gaussian_cached,
        sample_smooth_gaussian_cpu, u32_to_unit_f32_exact,
    },
    spatial_denoise::denoise_bayer_plane_cpu,
};
use crate::{
    color_science::{
        DirCouplerMode, DirNeutralWarpLut, MultiscalePyramidConfig, NegativeScanConfig,
        apply_dir_coupler_pixel_with_mode, apply_dir_coupler_plane_scaled_with_mode_cpu,
        apply_multiscale_pyramid_in_place_cpu, apply_negative_scan_stage_plane_simd,
        compute_dir_coupler_radius_px, gaussian_3x3_scaled_at,
    },
    constants::{
        BLUR_MAX_SCALE, BLUR_MIN_SCALE, CAS_DENOM_MIN, CAS_MAX_SHARPENING, CAS_MIN_CONTRAST,
        CAS_NEIGHBOR_COUNT, CAS_WEIGHT_SCALE, EBERHARD_DARK_REL_UNDERSHOOT,
        EBERHARD_HALO_OVERSHOOT, EBERHARD_NOISE_CORE_MULT, EBERHARD_NOISE_LUMA_FLOOR,
        EBERHARD_NOISE_VAR_FLOOR, EBERHARD_SURROUND_WEIGHT, LUMA_B, LUMA_G, LUMA_R, RGB_CHANNELS,
        SPEC_RING_DARK_CUTOFF, SPEC_RING_DARK_FLOOR, SPEC_RING_DARK_FULL, SPEC_RING_HI_FULL,
        SPEC_RING_HI_ONSET, SPEC_RING_RATIO_FULL, SPEC_RING_RATIO_ONSET,
    },
    gpu_compute_kernels::FilmSimUniforms,
    presets::{FilmStockId, StockSensitometry},
    recipe::FilmRecipe,
};

const SUBPIXEL_SCALE_CAP: f32 = 1.0;

/// Spatial evaluation context carrying resolution-normalized scale, noise model, and stock sensitometry.
#[derive(Clone, Copy, Debug)]
pub struct SpatialContext {
    pub spatial_scale: f32,
    pub full_long_edge_px: u32,
    pub film_gauge_mm: f32,
    pub noise_a: f32,
    pub noise_b: f32,
    pub luma_detail_preserve: f32,
    pub eberhard_acutance: f32,
    pub dir_coupler_strength: f32,
    pub dir_coupler_mode: DirCouplerMode,
    pub negative_scan: NegativeScanConfig,
    pub halation_tint: [f32; 3],
    pub is_raw: bool,
    pub is_rec2020: bool,
}

impl SpatialContext {
    /// Builds [`SpatialContext`] from `recipe`, frame `(img_w, img_h)`, optional `stock_id`, and optional `(noise_a, noise_b)`.
    #[must_use]
    pub fn from_recipe(
        recipe: &FilmRecipe,
        img_w: usize,
        img_h: usize,
        stock_id: Option<FilmStockId>,
        noise_override: Option<(f32, f32)>,
    ) -> Self {
        let w_u32 = u32::try_from(img_w).unwrap_or(u32::MAX);
        let h_u32 = u32::try_from(img_h).unwrap_or(u32::MAX);
        let uniforms = FilmSimUniforms::from_recipe(recipe, (w_u32, h_u32), stock_id);
        let (noise_a, noise_b) = noise_override.unwrap_or((uniforms.noise_a, uniforms.noise_b));
        Self {
            spatial_scale: uniforms.spatial_scale.clamp(BLUR_MIN_SCALE, BLUR_MAX_SCALE),
            full_long_edge_px: w_u32.max(h_u32).max(1),
            film_gauge_mm: uniforms.film_gauge_mm,
            noise_a,
            noise_b,
            luma_detail_preserve: uniforms.luma_detail_preserve,
            eberhard_acutance: uniforms.eberhard_acutance,
            dir_coupler_strength: uniforms.dir_coupler_strength,
            dir_coupler_mode: recipe.dir_coupler_mode,
            negative_scan: uniforms.negative_scan_config(),
            halation_tint: [
                uniforms.halation_tint_r,
                uniforms.halation_tint_g,
                uniforms.halation_tint_b,
            ],
            is_raw: recipe.is_raw.is_raw(),
            is_rec2020: false,
        }
    }

    /// Overrides the DIR coupler interlayer inhibition strength.
    #[inline]
    #[must_use]
    pub const fn with_dir_coupler(mut self, dir_coupler_strength: f32) -> Self {
        self.dir_coupler_strength = dir_coupler_strength;
        self
    }

    /// Overrides the DIR coupler operating mode (`EdgeOnly` vs `FullDensityNeutralPreserving`).
    #[inline]
    #[must_use]
    pub const fn with_dir_coupler_mode(mut self, mode: DirCouplerMode) -> Self {
        self.dir_coupler_mode = mode;
        self
    }

    /// Overrides the pre-optics Beer-Lambert [`NegativeScanConfig`].
    #[inline]
    #[must_use]
    pub const fn with_negative_scan(mut self, negative_scan: NegativeScanConfig) -> Self {
        self.negative_scan = negative_scan;
        self
    }

    /// Overrides the physical film gate long-edge dimension in millimeters (`film_gauge_mm`).
    #[inline]
    #[must_use]
    pub const fn with_film_gauge_mm(mut self, film_gauge_mm: f32) -> Self {
        self.film_gauge_mm = film_gauge_mm;
        self
    }

    /// Marks whether the evaluated plane uses `ITU-R BT.2020` working-space luminance weights.
    #[inline]
    #[must_use]
    pub const fn with_rec2020(mut self, is_rec2020: bool) -> Self {
        self.is_rec2020 = is_rec2020;
        self
    }
}

#[inline]
#[must_use]
pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = (edge1 - edge0).abs().max(1e-6);
    let t = ((x - edge0) / (if edge1 >= edge0 { denom } else { -denom })).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
#[must_use]
pub fn luma_of(c: [f32; 3]) -> f32 {
    LUMA_R * c[0] + LUMA_G * c[1] + LUMA_B * c[2]
}

#[inline]
#[must_use]
pub fn has_spatial_filters(recipe: &FilmRecipe) -> bool {
    let sens = StockSensitometry::resolve(recipe, recipe.film_stock);
    recipe.denoise_luma > 0.0
        || recipe.denoise_chroma > 0.0
        || MultiscalePyramidConfig::has_active_stages(recipe)
        || recipe.effective_negative_scan_config().enabled
        || recipe.sharpening > 0.0
        || sens.eberhard_acutance > 0.0
        || sens.dir_coupler_strength > 0.0
}

#[inline]
fn read_clamped(plane: &[[f32; 3]], img_w: usize, img_h: usize, x: isize, y: isize) -> [f32; 3] {
    let cx = x
        .clamp(0, img_w.saturating_sub(1).cast_signed())
        .cast_unsigned();
    let cy = y
        .clamp(0, img_h.saturating_sub(1).cast_signed())
        .cast_unsigned();
    plane[cy * img_w + cx]
}

#[inline]
// SAFETY-OF-CAST: Floored f32 coordinates fit in isize.
#[expect(
    clippy::cast_possible_truncation,
    reason = "floored f32 coordinates fit in isize"
)]
fn sample_plane_bilinear(
    plane: &[[f32; 3]],
    img_w: usize,
    img_h: usize,
    fx: f32,
    fy: f32,
) -> [f32; 3] {
    let bx = fx.floor();
    let by = fy.floor();
    let ix = bx as isize;
    let iy = by as isize;
    let tx = fx - bx;
    let ty = fy - by;
    let c00 = read_clamped(plane, img_w, img_h, ix, iy);
    let c10 = read_clamped(plane, img_w, img_h, ix + 1, iy);
    let c01 = read_clamped(plane, img_w, img_h, ix, iy + 1);
    let c11 = read_clamped(plane, img_w, img_h, ix + 1, iy + 1);
    std::array::from_fn(|ch| {
        let top = c00[ch] + (c10[ch] - c00[ch]) * tx;
        let bot = c01[ch] + (c11[ch] - c01[ch]) * tx;
        top + (bot - top) * ty
    })
}

/// Smooth $C^1$ pinpoint specular-ring damping factor (`[0.0, 1.0]`) suppressing dark-cross
/// undershoot on dark pupils (`y_0 <= 0.18`) adjacent to bright catchlights (`y_max >= 0.80`)
/// while preserving **exact `1.0` (`0-ULP` identity)** on all midtone and bright edges (`y_0 >= 0.36`).
#[inline]
#[must_use]
pub fn compute_specular_undershoot_damping(y_0: f32, y_sur: f32, y_max: f32) -> f32 {
    if y_0 >= y_sur || y_max <= SPEC_RING_HI_ONSET || y_0 >= SPEC_RING_DARK_CUTOFF {
        return 1.0;
    }
    let g_hi = smoothstep(SPEC_RING_HI_ONSET, SPEC_RING_HI_FULL, y_max);
    let g_dark = 1.0 - smoothstep(SPEC_RING_DARK_FULL, SPEC_RING_DARK_CUTOFF, y_0);
    let r_spec = (y_max - y_0) / y_0.max(SPEC_RING_DARK_FLOOR);
    let g_ratio = smoothstep(SPEC_RING_RATIO_ONSET, SPEC_RING_RATIO_FULL, r_spec);
    (1.0 - g_hi * g_dark * g_ratio).clamp(0.0, 1.0)
}

/// Evaluates specular-damped 5-tap `CAS` + noise-cored, Weber-bounded `Eberhard` micro-acutance
/// from pre-sampled `[up, left, right, down]` cardinal taps at step `spatial_scale`.
#[inline]
#[must_use]
pub fn eval_cas_and_eberhard_from_taps(
    color: [f32; RGB_CHANNELS],
    taps: [[f32; RGB_CHANNELS]; 4],
    spatial_scale: f32,
    sharpening: f32,
    ctx: &SpatialContext,
) -> [f32; RGB_CHANNELS] {
    if sharpening <= 0.0 && ctx.eberhard_acutance <= 0.0 {
        return color;
    }
    let [n_up, n_left, n_right, n_down] = taps;
    let y_0 = luma_of(color);
    let (y_a, y_b, y_d, y_e) = (
        luma_of(n_up),
        luma_of(n_left),
        luma_of(n_right),
        luma_of(n_down),
    );
    let y_sur = EBERHARD_SURROUND_WEIGHT * (y_a + y_b + y_d + y_e);
    let y_tap_max = y_a.max(y_b).max(y_d).max(y_e).max(y_0);
    let inv_subpx = 1.0 / spatial_scale.clamp(BLUR_MIN_SCALE, SUBPIXEL_SCALE_CAP);
    let y_peak = y_0 + (y_tap_max - y_0).max(0.0) * inv_subpx;
    let dark_damp = compute_specular_undershoot_damping(y_0, y_sur, y_peak);
    let mut out = color;

    if sharpening > 0.0 {
        let safe_sharp = sharpening.clamp(0.0, CAS_MAX_SHARPENING) * dark_damp;
        for ch in 0..RGB_CHANNELS {
            let mn = n_up[ch]
                .min(n_left[ch])
                .min(n_right[ch])
                .min(n_down[ch])
                .min(out[ch]);
            let mx = n_up[ch]
                .max(n_left[ch])
                .max(n_right[ch])
                .max(n_down[ch])
                .max(out[ch]);
            let amp = (mn.min(1.0 - mx) / (mx - mn).max(CAS_MIN_CONTRAST)).clamp(0.0, 1.0);
            let w = amp.sqrt() * (CAS_WEIGHT_SCALE * safe_sharp);
            let sum_n = n_up[ch] + n_left[ch] + n_right[ch] + n_down[ch];
            let denom = (1.0 + CAS_NEIGHBOR_COUNT * w).max(CAS_DENOM_MIN);
            out[ch] = ((out[ch] + sum_n * w) / denom).max(0.0);
        }
    }

    if ctx.eberhard_acutance > 0.0 {
        let y_c = luma_of(out);
        let hf = y_c - y_sur;
        let sigma_n = (ctx.noise_a * y_c.max(EBERHARD_NOISE_LUMA_FLOOR) + ctx.noise_b)
            .max(EBERHARD_NOISE_VAR_FLOOR)
            .sqrt();
        let cored_mag = (hf.abs() - EBERHARD_NOISE_CORE_MULT * sigma_n).max(0.0);
        let cored_hf = if hf >= 0.0 {
            cored_mag
        } else {
            -cored_mag * dark_damp
        };
        let y_min = y_a.min(y_b).min(y_d).min(y_e).min(y_c);
        let y_max = y_a.max(y_b).max(y_d).max(y_e).max(y_c);
        let span = y_max - y_min;
        let max_drop =
            (EBERHARD_HALO_OVERSHOOT * span).min(EBERHARD_DARK_REL_UNDERSHOOT * y_min.max(0.0));
        let lo = (y_min - max_drop).max(0.0);
        let hi = (y_max + EBERHARD_HALO_OVERSHOOT * span).max(lo);
        let target_y = crate::constants::clamp_ordered_f32(
            y_c + cored_hf * ctx.eberhard_acutance.clamp(0.0, 1.0),
            lo,
            hi,
        );
        let dy = target_y - y_c;
        out = out.map(|v| (v + dy).max(0.0));
    }
    out
}

fn apply_cas_and_eberhard_scaled(
    plane: &[[f32; 3]],
    (img_w, img_h): (usize, usize),
    (fx, fy): (f32, f32),
    color: [f32; 3],
    sharpening: f32,
    ctx: &SpatialContext,
) -> [f32; 3] {
    if sharpening <= 0.0 && ctx.eberhard_acutance <= 0.0 {
        return color;
    }
    let s = ctx.spatial_scale.clamp(BLUR_MIN_SCALE, BLUR_MAX_SCALE);
    let taps = [
        sample_plane_bilinear(plane, img_w, img_h, fx, fy - s),
        sample_plane_bilinear(plane, img_w, img_h, fx - s, fy),
        sample_plane_bilinear(plane, img_w, img_h, fx + s, fy),
        sample_plane_bilinear(plane, img_w, img_h, fx, fy + s),
    ];
    eval_cas_and_eberhard_from_taps(color, taps, s, sharpening, ctx)
}

/// Maximum chroma denoise strength (with `denoise_luma <= LIGHT_CHROMA_DENOISE_LUMA_EPS`) routed
/// to the single-pass 3×3 Opponent `YCbCr` bilateral fast path on both GPU and CPU.
/// Explicit luma NR (`denoise_luma > 1e-4`) or stronger chroma NR (`denoise_chroma > 0.15`) keeps
/// full 5×5 patch NLM + Wiener + 5-scale VST.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) const WASM_FAST_MAX_CHROMA_DENOISE: f32 =
    crate::constants::LIGHT_CHROMA_DENOISE_BILATERAL_THRESHOLD;

/// Returns `true` when `recipe` requests only light chroma-only NR (`denoise_luma <= 1e-4 &&
/// denoise_chroma <= 0.15`), matching the 3×3 Opponent `YCbCr` bilateral fast path.
#[cfg(any(target_arch = "wasm32", test))]
#[inline]
#[must_use]
pub(crate) fn use_wasm_light_chroma_fast_denoise(recipe: &FilmRecipe) -> bool {
    recipe.denoise_luma <= crate::constants::LIGHT_CHROMA_DENOISE_LUMA_EPS
        && recipe.denoise_chroma <= WASM_FAST_MAX_CHROMA_DENOISE
}

#[inline]
pub(crate) fn apply_opponent_denoise_pixel(
    plane: &[[f32; 3]],
    dims: (usize, usize),
    coords: (usize, usize),
    color: [f32; 3],
    recipe: &FilmRecipe,
    ctx: &SpatialContext,
) -> [f32; 3] {
    if crate::constants::is_light_chroma_only_denoise(recipe.denoise_luma, recipe.denoise_chroma) {
        return crate::cpu_reference::spatial_denoise::apply_opponent_ycbcr_3x3_preview_bilateral_and_wiener_pixel(
            plane,
            dims,
            coords,
            color,
            recipe,
            (ctx.noise_a, ctx.noise_b, ctx.luma_detail_preserve),
        );
    }
    crate::cpu_reference::spatial_denoise::apply_opponent_ycbcr_5x5_nlm_and_wiener_pixel(
        plane,
        dims,
        coords,
        color,
        recipe,
        (ctx.noise_a, ctx.noise_b, ctx.luma_detail_preserve),
    )
}

fn apply_pyramid_or_negative_scan_in_place(
    plane: &mut [[f32; 3]],
    (img_w, img_h): (usize, usize),
    recipe: &FilmRecipe,
    ctx: &SpatialContext,
) {
    let pyr_cfg = MultiscalePyramidConfig::from_resolved_parts(
        recipe,
        ctx.halation_tint,
        (ctx.noise_a, ctx.noise_b),
        ctx.is_rec2020,
        ctx.spatial_scale,
    )
    .with_full_long_edge_px(ctx.full_long_edge_px)
    .with_film_gauge_mm(ctx.film_gauge_mm)
    .with_negative_scan(ctx.negative_scan);
    if pyr_cfg.is_active() {
        let w_u32 = u32::try_from(img_w).unwrap_or(u32::MAX);
        let h_u32 = u32::try_from(img_h).unwrap_or(u32::MAX);
        apply_multiscale_pyramid_in_place_cpu(plane, w_u32, h_u32, &pyr_cfg);
    } else if ctx.negative_scan.enabled {
        apply_negative_scan_stage_plane_simd(plane, &ctx.negative_scan, ctx.is_raw);
    }
}

/// Applies all spatial pre-grade filters with explicit [`SpatialContext`].
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    reason = "pixel coordinates (< 65536) fit losslessly in f32"
)]
pub fn apply_spatial_filters_with_context_cpu(
    mut plane: Vec<[f32; 3]>,
    img_w: usize,
    img_h: usize,
    recipe: &FilmRecipe,
    ctx: SpatialContext,
) -> Vec<[f32; 3]> {
    if img_w == 0 || img_h == 0 || plane.len() < img_w.saturating_mul(img_h) {
        return plane;
    }

    if recipe.defringe_amount > crate::color_science::LENS_OPTICS_EPSILON
        || recipe.moire_suppression > crate::color_science::LENS_OPTICS_EPSILON
        || recipe.diffusion_amount > crate::color_science::LENS_OPTICS_EPSILON
        || recipe.dehaze_amount.abs() > crate::color_science::LENS_OPTICS_EPSILON
    {
        let w_u32 = u32::try_from(img_w).unwrap_or(u32::MAX);
        let h_u32 = u32::try_from(img_h).unwrap_or(u32::MAX);
        return crate::cpu_reference::pregrade_optics::evaluate_pregrade_optics_and_spatial_cpu(
            &plane,
            crate::cpu_reference::pregrade_optics::CpuTileWindow::full_frame(w_u32, h_u32),
            recipe,
            ctx,
        );
    }

    apply_pyramid_or_negative_scan_in_place(&mut plane, (img_w, img_h), recipe, &ctx);

    let has_nlm = recipe.denoise_luma > 0.0 || recipe.denoise_chroma > 0.0;
    let has_dir = ctx.dir_coupler_strength > 0.0;
    let has_sharp = recipe.sharpening > 0.0 || ctx.eberhard_acutance > 0.0;
    if !has_nlm && !has_dir && !has_sharp {
        return plane;
    }
    let r_dir = compute_dir_coupler_radius_px(ctx.spatial_scale, ctx.film_gauge_mm);
    if has_dir && !has_nlm && !has_sharp {
        return apply_dir_coupler_plane_scaled_with_mode_cpu(
            &plane,
            (img_w, img_h),
            ctx.dir_coupler_strength,
            r_dir,
            ctx.dir_coupler_mode,
        );
    }
    let dirlut = (has_dir && ctx.dir_coupler_mode.is_full_density())
        .then(|| DirNeutralWarpLut::for_dir_coupler(ctx.dir_coupler_strength));

    let mut out = vec![[0.0_f32; 3]; plane.len()];
    let process_row = |(py, row_out): (usize, &mut [[f32; 3]])| {
        let fy = py as f32;
        let row_mid = &plane[py * img_w..(py + 1) * img_w];
        for (px, slot) in row_out.iter_mut().enumerate() {
            let fx = px as f32;
            let mut color = row_mid[px];
            if has_nlm {
                color = apply_opponent_denoise_pixel(
                    &plane,
                    (img_w, img_h),
                    (px, py),
                    color,
                    recipe,
                    &ctx,
                );
            }
            if has_dir {
                color = apply_dir_coupler_pixel_with_mode(
                    color,
                    gaussian_3x3_scaled_at(&plane, (img_w, img_h), (px, py), r_dir),
                    ctx.dir_coupler_strength,
                    ctx.dir_coupler_mode,
                    dirlut.as_ref(),
                );
            }
            if has_sharp {
                color = apply_cas_and_eberhard_scaled(
                    &plane,
                    (img_w, img_h),
                    (fx, fy),
                    color,
                    recipe.sharpening,
                    &ctx,
                );
            }
            *slot = color;
        }
    };

    #[cfg(not(target_arch = "wasm32"))]
    if img_w.saturating_mul(img_h) >= crate::cpu_reference::MIN_CPU_PARALLEL_PIXELS {
        use rayon::prelude::*;
        out.par_chunks_exact_mut(img_w)
            .enumerate()
            .for_each(process_row);
        return out;
    }
    out.chunks_exact_mut(img_w)
        .enumerate()
        .for_each(process_row);
    out
}

#[must_use]
pub fn apply_spatial_clarity_halation_cas_cpu(
    plane: Vec<[f32; 3]>,
    img_w: usize,
    img_h: usize,
    recipe: &FilmRecipe,
) -> Vec<[f32; 3]> {
    let ctx = SpatialContext::from_recipe(recipe, img_w, img_h, recipe.film_stock, None);
    apply_spatial_filters_with_context_cpu(plane, img_w, img_h, recipe, ctx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasm_fast_denoise_gate_only_matches_light_chroma_without_luma_nr() {
        let light_chroma = FilmRecipe {
            denoise_luma: 0.0,
            denoise_chroma: 0.04,
            ..FilmRecipe::default()
        };
        let boundary_chroma = FilmRecipe {
            denoise_luma: 0.0,
            denoise_chroma: WASM_FAST_MAX_CHROMA_DENOISE,
            ..FilmRecipe::default()
        };
        let heavy_chroma = FilmRecipe {
            denoise_luma: 0.0,
            denoise_chroma: 0.25,
            ..FilmRecipe::default()
        };
        let with_luma = FilmRecipe {
            denoise_luma: 0.10,
            denoise_chroma: 0.04,
            ..FilmRecipe::default()
        };
        assert!(use_wasm_light_chroma_fast_denoise(&light_chroma));
        assert!(use_wasm_light_chroma_fast_denoise(&boundary_chroma));
        assert!(!use_wasm_light_chroma_fast_denoise(&heavy_chroma));
        assert!(!use_wasm_light_chroma_fast_denoise(&with_luma));
    }
}
