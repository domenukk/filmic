//! Physical multi-gauge 3-layer CMY dye-density emulsion grain in optical density space, using
//! 0-ULP integer-hashed (`PCG32`) 4-sample Irwin-Hall standard normal noise (`wide::f32x8` + WGSL).

use wide::{f32x8, u32x8};

use crate::{
    constants::{
        CCD_SHOT_NOISE_CHROMA_RATIO, CCD_SHOT_NOISE_FREQ_PER_MM, CCD_SHOT_NOISE_HIGHLIGHT_EXP,
        CCD_SHOT_NOISE_NYQUIST_RATIO, CCD_SHOT_NOISE_SHADOW_FLOOR, CCD_SHOT_NOISE_SHADOW_FULL,
        CCD_SHOT_NOISE_SIGMA_SCALE, FILM_GAUGE_FULL_FRAME_35_MM, GRAIN_LINEAR_WEIGHT,
        GRAIN_OCTAVE_FREQ_0, GRAIN_OCTAVE_FREQ_1, GRAIN_OCTAVE_FREQ_2, GRAIN_QUADRATIC_WEIGHT,
        GRAIN_REFERENCE_LONG_EDGE, INV_24BIT_FLOAT, IRWIN_HALL_4_SCALE, LUMA_B, LUMA_G, LUMA_R,
        PCG_STATE_INC, PCG_STATE_MUL, RGB_CHANNELS,
    },
    cpu_reference_spatial::smoothstep,
    presets::{FilmFormatGauge, SensorEmulsionModel},
};

const SIMD_LANES: usize = 8;
const GRAIN_HERMITE_UNIT_VAR_COMP: f32 = 1.346_153_8;

pub(crate) const GRAIN_SELWYN_EXP_SHADOW: f32 = 1.10;
pub(crate) const GRAIN_SELWYN_EXP_HIGHLIGHT: f32 = 1.80;
pub(crate) const GRAIN_SELWYN_PEAK_NORM: f32 = 6.849_05;

const GRAIN_NYQUIST_SAFETY: f32 = 0.85;
const GRAIN_AA_START_RATIO: f32 = 0.55;
const GRAIN_AA_END_RATIO: f32 = 1.15;
const GRAIN_COARSE_AA_FLOOR: f32 = 0.35;
const GRAIN_AA_RENORM_BLEND: f32 = 0.85;
const GRAIN_AA_MAX_RENORM_BOOST: f32 = 4.8;
const GRAIN_COARSE_WEIGHT_BASE: f32 = 0.14;
const GRAIN_COARSE_WEIGHT_SLOPE: f32 = 0.32;

const GRAIN_ROUGH_FREQ_BASE: f32 = 0.72;
const GRAIN_ROUGH_FREQ_SLOPE: f32 = 0.55;
const GRAIN_CLUMP_SCALE: f32 = 0.55;
const GRAIN_CLUMP_MIN: f32 = 0.05;
const GRAIN_CLUMP_MAX: f32 = 0.75;

const GRAIN_LAYER_FREQ_C: f32 = 1.00;
const GRAIN_LAYER_FREQ_M: f32 = 1.176_470_6;
const GRAIN_LAYER_FREQ_Y: f32 = 0.80;

pub const GRAIN_SALT_OCT1_U32: u32 = 0x9E37_79B9;
pub const GRAIN_SALT_OCT2_U32: u32 = 0x85EB_CA6B;
pub const GRAIN_SALT_LAYER_C_U32: u32 = 0xC2B2_AE35;
pub const GRAIN_SALT_LAYER_M_U32: u32 = 0x27D4_EB2F;
pub const GRAIN_SALT_LAYER_Y_U32: u32 = 0x1656_67B1;

const IH_SALT_0: u32 = 0xA341_316C;
const IH_SALT_1: u32 = 0xC801_3EA4;
const IH_SALT_2: u32 = 0xAD90_777D;
const IH_SALT_3: u32 = 0x7E95_761E;

const WELLONS_MIX_A: u32 = 0x7FEB_352D;
const WELLONS_MIX_B: u32 = 0x846C_A68B;

pub(crate) const GRAIN_HASH_PRIME_X: u32 = 1_597_334_677;
pub(crate) const GRAIN_HASH_PRIME_Y: u32 = 3_812_015_801;

const GRAIN_DENSITY_SCALE: f32 = 0.20;
const GRAIN_TOE_FOG_BASE: f32 = 0.04;
const GRAIN_MONO_CORR_THRESH: f32 = 0.9999;
const MIN_GAUGE_MM: f32 = 2.0;
const MAX_GAUGE_MM: f32 = 300.0;
const MAX_SCALED_SEED_F32: f32 = 2_147_483_520.0;

/// Pure 32-bit integer PCG LCG + Wellons `triple32` bijection (`0` ULP drift across CPU/GPU).
#[inline]
#[must_use]
pub const fn pcg_hash_u32(input: u32) -> u32 {
    let mut s = input
        .wrapping_mul(PCG_STATE_MUL)
        .wrapping_add(PCG_STATE_INC);
    s ^= s >> 16;
    s = s.wrapping_mul(WELLONS_MIX_A);
    s ^= s >> 15;
    s = s.wrapping_mul(WELLONS_MIX_B);
    s ^ (s >> 16)
}

/// Evaluates [`pcg_hash_u32`] across 8 `u32` lanes simultaneously (`wide::u32x8`).
#[inline]
#[must_use]
pub fn pcg_hash_u32_simd(input: u32x8) -> u32x8 {
    let mut s = input * u32x8::splat(PCG_STATE_MUL) + u32x8::splat(PCG_STATE_INC);
    s ^= s >> 16_u32;
    s *= u32x8::splat(WELLONS_MIX_A);
    s ^= s >> 15_u32;
    s *= u32x8::splat(WELLONS_MIX_B);
    s ^ (s >> 16_u32)
}

/// Converts a hashed `u32` into an exact `[0.0, 1.0)` float (`f32(h >> 8) * 2^-24`, 0-ULP rounding).
#[inline]
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    reason = "24-bit integer (h >> 8) fits in 24-bit IEEE-754 f32 significand with zero rounding"
)]
pub const fn u32_to_unit_f32_exact(h: u32) -> f32 {
    ((h >> 8) as f32) * INV_24BIT_FLOAT
}

/// Converts `time_sec` into a deterministic `u32` frame seed matching WGSL `i32(round(time * 1000.0))`.
#[inline]
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped millisecond seed fits in i32 and bitcasts cleanly to u32"
)]
pub fn grain_time_to_seed_u32(time_sec: f32) -> u32 {
    if !time_sec.is_finite() {
        return 0;
    }
    let scaled = (time_sec * 1000.0).clamp(-MAX_SCALED_SEED_F32, MAX_SCALED_SEED_F32);
    (scaled.round_ties_even() as i32) as u32
}

#[inline]
#[must_use]
pub const fn hash_lattice_2d_u32(cx: i32, cy: i32, seed_u32: u32) -> u32 {
    let ux = cx.cast_unsigned().wrapping_mul(GRAIN_HASH_PRIME_X);
    let uy = cy.cast_unsigned().wrapping_mul(GRAIN_HASH_PRIME_Y);
    pcg_hash_u32(ux ^ uy ^ seed_u32)
}

/// Evaluates 4-sample Irwin-Hall standard normal (`mean == 0`, `Var == 1`) from pure integer hashes.
#[inline]
#[must_use]
pub const fn irwin_hall_normal_u32(cx: i32, cy: i32, seed_u32: u32) -> f32 {
    let base = hash_lattice_2d_u32(cx, cy, seed_u32);
    let u0 = u32_to_unit_f32_exact(pcg_hash_u32(base ^ IH_SALT_0));
    let u1 = u32_to_unit_f32_exact(pcg_hash_u32(base ^ IH_SALT_1));
    let u2 = u32_to_unit_f32_exact(pcg_hash_u32(base ^ IH_SALT_2));
    let u3 = u32_to_unit_f32_exact(pcg_hash_u32(base ^ IH_SALT_3));
    ((u0 + u1) + (u2 + u3) - 2.0) * IRWIN_HALL_4_SCALE
}

#[inline]
#[expect(
    clippy::cast_precision_loss,
    reason = "24-bit integer lanes fit in IEEE-754 f32 with zero rounding"
)]
fn u32x8_to_unit_f32x8_exact(h: u32x8) -> f32x8 {
    let shifted: [u32; SIMD_LANES] = (h >> 8_u32).to_array();
    f32x8::from(shifted.map(|v| (v as f32) * INV_24BIT_FLOAT))
}

/// Evaluates [`irwin_hall_normal_u32`] across 8 lattice coordinates simultaneously (`wide::u32x8` + `f32x8`).
#[inline]
#[must_use]
pub fn irwin_hall_normal_simd(
    cx: [i32; SIMD_LANES],
    cy: [i32; SIMD_LANES],
    seed_u32: u32,
) -> f32x8 {
    let ux = u32x8::from(cx.map(i32::cast_unsigned)) * u32x8::splat(GRAIN_HASH_PRIME_X);
    let uy = u32x8::from(cy.map(i32::cast_unsigned)) * u32x8::splat(GRAIN_HASH_PRIME_Y);
    let base = pcg_hash_u32_simd(ux ^ uy ^ u32x8::splat(seed_u32));
    let u0 = u32x8_to_unit_f32x8_exact(pcg_hash_u32_simd(base ^ u32x8::splat(IH_SALT_0)));
    let u1 = u32x8_to_unit_f32x8_exact(pcg_hash_u32_simd(base ^ u32x8::splat(IH_SALT_1)));
    let u2 = u32x8_to_unit_f32x8_exact(pcg_hash_u32_simd(base ^ u32x8::splat(IH_SALT_2)));
    let u3 = u32x8_to_unit_f32x8_exact(pcg_hash_u32_simd(base ^ u32x8::splat(IH_SALT_3)));
    ((u0 + u1) + (u2 + u3) - f32x8::splat(2.0)) * f32x8::splat(IRWIN_HALL_4_SCALE)
}

/// Shadow-weighted digital shot-noise envelope for `CompactCcd2005`, matching `ccd_shot_noise_weight`
/// in `grain_emulsion.tmpl.wgsl`.
#[inline]
#[must_use]
pub fn ccd_shot_noise_weight_reference(luma: f32) -> f32 {
    let l = luma.clamp(0.0, 1.0);
    if l <= 1e-6 || l >= 0.999_999 {
        return 0.0;
    }
    let shadow_onset = smoothstep(CCD_SHOT_NOISE_SHADOW_FLOOR, CCD_SHOT_NOISE_SHADOW_FULL, l);
    let highlight_fade = (1.0 - l).max(0.0).powf(CCD_SHOT_NOISE_HIGHLIGHT_EXP);
    (shadow_onset * highlight_fade).clamp(0.0, 1.0)
}

/// Asymmetric Selwyn optical-density envelope peaking at `L ≈ 0.38` (`W(0) = 0`, `W(0.38) ≈ 1.0`, `W(1) = 0`).
#[inline]
#[must_use]
pub fn grain_tonal_weight_reference(luma: f32) -> f32 {
    crate::cpu_reference::fast_transfer::fast_selwyn_tonal_weight_f32(luma)
}

/// Evaluates independent per-layer C/M/Y Selwyn dye-density weights (`W_C(R)`, `W_M(G)`, `W_Y(B)`),
/// blending toward silver-halide monochrome luma weight `W(Y)` as `color_correlation -> 1.0`.
#[inline]
#[must_use]
pub fn per_layer_cmy_selwyn_weights(rgb: [f32; RGB_CHANNELS], color_correlation: f32) -> [f32; 3] {
    let rho = color_correlation.clamp(0.0, 1.0);
    let luma = LUMA_R * rgb[0] + LUMA_G * rgb[1] + LUMA_B * rgb[2];
    let w_luma = grain_tonal_weight_reference(luma);
    if rho >= GRAIN_MONO_CORR_THRESH {
        return [w_luma; 3];
    }
    let blend = rho * rho;
    let w_c = grain_tonal_weight_reference(rgb[0]);
    let w_m = grain_tonal_weight_reference(rgb[1]);
    let w_y = grain_tonal_weight_reference(rgb[2]);
    [
        w_c + (w_luma - w_c) * blend,
        w_m + (w_luma - w_m) * blend,
        w_y + (w_luma - w_y) * blend,
    ]
}

/// Scanline-local 2×2 corner cache for bilinear smoothstep Irwin-Hall grain interpolation.
#[derive(Default, Clone, Copy, Debug)]
pub struct SmoothGaussianRowCache {
    base_x: i32,
    base_y: i32,
    seed_u32: u32,
    valid: bool,
    n00: f32,
    n10: f32,
    n01: f32,
    n11: f32,
}

/// Per-layer 3-octave scanline cache.
#[derive(Default, Clone, Copy, Debug)]
pub struct OctaveTripleCache {
    pub oct: [SmoothGaussianRowCache; 3],
}

/// Scanline-local cache holding base + 3 CMY dye-cloud layer octave corner states.
#[derive(Default, Clone, Copy, Debug)]
pub struct GrainRowCache {
    pub base: OctaveTripleCache,
    pub layers: [OctaveTripleCache; 3],
}

/// Per-pixel film grain parameters for CPU reference evaluation.
#[derive(Clone, Copy, Debug)]
pub struct CpuGrainParams {
    pub max_dim: f32,
    pub amount: f32,
    pub roughness: f32,
    pub color_correlation: f32,
    pub time_sec: f32,
    pub gauge_mm: f32,
    pub seed_u32_override: Option<u32>,
    pub sensor_model: SensorEmulsionModel,
}

impl CpuGrainParams {
    /// Constructs [`CpuGrainParams`] from legacy `coord_scale` (`min(1.0, 1080.0 / max_dim)`).
    #[must_use]
    pub fn from_coord_scale(
        coord_scale: f32,
        amount: f32,
        roughness: f32,
        color_correlation: f32,
        time_sec: f32,
    ) -> Self {
        let max_dim = if coord_scale > 0.0 && coord_scale < 1.0 {
            GRAIN_REFERENCE_LONG_EDGE / coord_scale
        } else {
            GRAIN_REFERENCE_LONG_EDGE
        };
        Self {
            max_dim,
            amount,
            roughness,
            color_correlation,
            time_sec,
            gauge_mm: FILM_GAUGE_FULL_FRAME_35_MM,
            seed_u32_override: None,
            sensor_model: SensorEmulsionModel::FilmEmulsion,
        }
    }

    /// Overrides the capture medium texture model (`FilmEmulsion` vs `CompactCcd2005`).
    #[must_use]
    pub const fn with_sensor_model(mut self, sensor_model: SensorEmulsionModel) -> Self {
        self.sensor_model = sensor_model;
        self
    }

    /// Sets the physical [`FilmFormatGauge`] gate width (`mm`).
    #[must_use]
    pub const fn with_format_gauge(mut self, gauge: FilmFormatGauge) -> Self {
        self.gauge_mm = gauge.gauge_mm();
        self
    }

    /// Sets an explicit deterministic `u32` frame seed override.
    #[must_use]
    pub const fn with_seed_u32(mut self, seed_u32: u32) -> Self {
        self.seed_u32_override = Some(seed_u32);
        self
    }

    #[inline]
    #[must_use]
    pub fn resolved_seed_u32(self) -> u32 {
        self.seed_u32_override
            .unwrap_or_else(|| grain_time_to_seed_u32(self.time_sec))
    }

    #[inline]
    #[must_use]
    pub fn resolved_gauge_mm(self) -> f32 {
        if self.gauge_mm.is_finite() && self.gauge_mm > 0.0 {
            self.gauge_mm.clamp(MIN_GAUGE_MM, MAX_GAUGE_MM)
        } else {
            FILM_GAUGE_FULL_FRAME_35_MM
        }
    }
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "floored f32 coordinates fit in i32"
)]
pub fn sample_smooth_gaussian_u32_cached(
    pos_x: f32,
    pos_y: f32,
    seed_u32: u32,
    cache: &mut SmoothGaussianRowCache,
) -> f32 {
    let bx = pos_x.floor();
    let by = pos_y.floor();
    let base_x = bx as i32;
    let base_y = by as i32;
    let fx = smoothstep(0.0, 1.0, pos_x - bx);
    let fy = smoothstep(0.0, 1.0, pos_y - by);
    if !cache.valid
        || cache.seed_u32 != seed_u32
        || cache.base_y != base_y
        || (base_x != cache.base_x && base_x != cache.base_x.wrapping_add(1))
    {
        cache.base_x = base_x;
        cache.base_y = base_y;
        cache.seed_u32 = seed_u32;
        cache.valid = true;
        cache.n00 = irwin_hall_normal_u32(base_x, base_y, seed_u32);
        cache.n10 = irwin_hall_normal_u32(base_x.wrapping_add(1), base_y, seed_u32);
        cache.n01 = irwin_hall_normal_u32(base_x, base_y.wrapping_add(1), seed_u32);
        cache.n11 = irwin_hall_normal_u32(base_x.wrapping_add(1), base_y.wrapping_add(1), seed_u32);
    } else if base_x == cache.base_x.wrapping_add(1) {
        cache.base_x = base_x;
        cache.n00 = cache.n10;
        cache.n01 = cache.n11;
        cache.n10 = irwin_hall_normal_u32(base_x.wrapping_add(1), base_y, seed_u32);
        cache.n11 = irwin_hall_normal_u32(base_x.wrapping_add(1), base_y.wrapping_add(1), seed_u32);
    }
    let nx0 = cache.n00 + (cache.n10 - cache.n00) * fx;
    let nx1 = cache.n01 + (cache.n11 - cache.n01) * fx;
    nx0 + (nx1 - nx0) * fy
}

#[inline]
pub fn sample_smooth_gaussian_cached(
    pos_x: f32,
    pos_y: f32,
    time_sec: f32,
    cache: &mut SmoothGaussianRowCache,
) -> f32 {
    sample_smooth_gaussian_u32_cached(pos_x, pos_y, grain_time_to_seed_u32(time_sec), cache)
}

#[inline]
#[must_use]
pub fn sample_smooth_gaussian_cpu(pos_x: f32, pos_y: f32, time_sec: f32) -> f32 {
    let mut cache = SmoothGaussianRowCache::default();
    sample_smooth_gaussian_cached(pos_x, pos_y, time_sec, &mut cache)
}

#[inline]
fn sample_grain_3octave_cached(
    u_mm: (f32, f32),
    layer_freq_mul: f32,
    safe_roughness: f32,
    (max_dim, gauge_mm): (f32, f32),
    seed_u32: u32,
    cache: &mut OctaveTripleCache,
) -> f32 {
    let freq_scale =
        layer_freq_mul / (GRAIN_ROUGH_FREQ_BASE + GRAIN_ROUGH_FREQ_SLOPE * safe_roughness);
    let f0 = GRAIN_OCTAVE_FREQ_0 * freq_scale;
    let f1 = GRAIN_OCTAVE_FREQ_1 * freq_scale;
    let f2 = GRAIN_OCTAVE_FREQ_2 * freq_scale;

    let f_cutoff = (max_dim / gauge_mm) * GRAIN_NYQUIST_SAFETY;
    let aa_lo = f_cutoff * GRAIN_AA_START_RATIO;
    let aa_hi = (f_cutoff * GRAIN_AA_END_RATIO).max(aa_lo + 1e-4);

    let aa0 = 1.0 - smoothstep(aa_lo, aa_hi, f0);
    let aa1 = 1.0 - smoothstep(aa_lo, aa_hi, f1);
    let aa2 = (1.0 - smoothstep(aa_lo, aa_hi, f2)).max(GRAIN_COARSE_AA_FLOOR);

    let clump = (safe_roughness * GRAIN_CLUMP_SCALE).clamp(GRAIN_CLUMP_MIN, GRAIN_CLUMP_MAX);
    let bw0 = 1.0 - 0.55 * clump;
    let bw1 = 0.65 + 0.20 * clump;
    let bw2 = GRAIN_COARSE_WEIGHT_BASE + GRAIN_COARSE_WEIGHT_SLOPE * clump;
    let w0 = bw0 * aa0;
    let w1 = bw1 * aa1;
    let w2 = bw2 * aa2;
    let inv_raw = 1.0 / (bw0 * bw0 + bw1 * bw1 + bw2 * bw2).max(1.0e-10).sqrt();
    let inv_aa = 1.0 / (w0 * w0 + w1 * w1 + w2 * w2).max(1.0e-10).sqrt();
    let inv_norm = (inv_raw + (inv_aa - inv_raw) * GRAIN_AA_RENORM_BLEND)
        .min(inv_raw * GRAIN_AA_MAX_RENORM_BOOST);

    let mut acc = 0.0_f32;
    if w0 > 1e-4 {
        acc += w0
            * sample_smooth_gaussian_u32_cached(
                u_mm.0 * f0,
                u_mm.1 * f0,
                seed_u32,
                &mut cache.oct[0],
            );
    }
    if w1 > 1e-4 {
        acc += w1
            * sample_smooth_gaussian_u32_cached(
                u_mm.0 * f1,
                u_mm.1 * f1,
                seed_u32 ^ GRAIN_SALT_OCT1_U32,
                &mut cache.oct[1],
            );
    }
    acc += w2
        * sample_smooth_gaussian_u32_cached(
            u_mm.0 * f2,
            u_mm.1 * f2,
            seed_u32 ^ GRAIN_SALT_OCT2_U32,
            &mut cache.oct[2],
        );
    acc * (inv_norm * GRAIN_HERMITE_UNIT_VAR_COMP)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "pixel coordinates (< 65536) fit losslessly in f32"
)]
fn apply_ccd_shot_noise_pixel_cached(
    rgb: [f32; 3],
    coords: (usize, usize),
    params: CpuGrainParams,
    cache: &mut GrainRowCache,
) -> [f32; 3] {
    let luma = LUMA_R * rgb[0] + LUMA_G * rgb[1] + LUMA_B * rgb[2];
    let w_ccd = ccd_shot_noise_weight_reference(luma);
    if w_ccd <= 1e-6 {
        return rgb;
    }
    let max_dim = params.max_dim.max(1.0);
    let gauge_mm = params.resolved_gauge_mm();
    let seed_u32 = params.resolved_seed_u32();
    let f_cutoff = (max_dim / gauge_mm) * GRAIN_NYQUIST_SAFETY;
    let ccd_freq = CCD_SHOT_NOISE_FREQ_PER_MM
        .min(f_cutoff * CCD_SHOT_NOISE_NYQUIST_RATIO)
        .max(1.0);
    let scale_xy = (gauge_mm / max_dim) * ccd_freq;
    let ux = (coords.0 as f32 + 0.5) * scale_xy;
    let uy = (coords.1 as f32 + 0.5) * scale_xy;
    let g_luma = sample_smooth_gaussian_u32_cached(ux, uy, seed_u32, &mut cache.base.oct[0])
        * GRAIN_HERMITE_UNIT_VAR_COMP;
    let rho = params.color_correlation.clamp(0.0, 1.0);
    let g_rgb = if rho < GRAIN_MONO_CORR_THRESH {
        let base_scale = rho.sqrt();
        let chroma_scale = (1.0 - rho).max(0.0).sqrt() * CCD_SHOT_NOISE_CHROMA_RATIO;
        let g_r = sample_smooth_gaussian_u32_cached(
            ux,
            uy,
            seed_u32 ^ GRAIN_SALT_LAYER_C_U32,
            &mut cache.layers[0].oct[0],
        ) * GRAIN_HERMITE_UNIT_VAR_COMP;
        let g_g = sample_smooth_gaussian_u32_cached(
            ux,
            uy,
            seed_u32 ^ GRAIN_SALT_LAYER_M_U32,
            &mut cache.layers[1].oct[0],
        ) * GRAIN_HERMITE_UNIT_VAR_COMP;
        let g_b = sample_smooth_gaussian_u32_cached(
            ux,
            uy,
            seed_u32 ^ GRAIN_SALT_LAYER_Y_U32,
            &mut cache.layers[2].oct[0],
        ) * GRAIN_HERMITE_UNIT_VAR_COMP;
        [
            base_scale * g_luma + chroma_scale * g_r,
            base_scale * g_luma + chroma_scale * g_g,
            base_scale * g_luma + chroma_scale * g_b,
        ]
    } else {
        [g_luma; 3]
    };
    let effective_amount = params.amount
        * (GRAIN_LINEAR_WEIGHT + GRAIN_QUADRATIC_WEIGHT * params.amount.clamp(0.0, 1.0));
    let sigma = effective_amount * CCD_SHOT_NOISE_SIGMA_SCALE * w_ccd;
    std::array::from_fn(|ch| (rgb[ch] + g_rgb[ch] * sigma).clamp(0.0, 1.0))
}

#[expect(
    clippy::cast_precision_loss,
    reason = "pixel coordinates (< 65536) fit losslessly in f32"
)]
#[must_use]
pub fn apply_cpu_film_grain_pixel_cached(
    rgb: [f32; 3],
    coords: (usize, usize),
    params: CpuGrainParams,
    cache: &mut GrainRowCache,
) -> [f32; 3] {
    if params.amount <= 0.0 {
        return rgb;
    }
    if params.sensor_model.is_compact_ccd() {
        return apply_ccd_shot_noise_pixel_cached(rgb, coords, params, cache);
    }
    let w_layers = per_layer_cmy_selwyn_weights(rgb, params.color_correlation);
    if w_layers[0].max(w_layers[1]).max(w_layers[2]) <= 1e-6 {
        return rgb;
    }
    let max_dim = params.max_dim.max(1.0);
    let gauge_mm = params.resolved_gauge_mm();
    let seed_u32 = params.resolved_seed_u32();
    let u_mm = (
        ((coords.0 as f32 + 0.5) / max_dim) * gauge_mm,
        ((coords.1 as f32 + 0.5) / max_dim) * gauge_mm,
    );
    let safe_rough = params.roughness.clamp(0.0, 2.0);
    let g_base = sample_grain_3octave_cached(
        u_mm,
        GRAIN_LAYER_FREQ_C,
        safe_rough,
        (max_dim, gauge_mm),
        seed_u32,
        &mut cache.base,
    );
    let rho = params.color_correlation.clamp(0.0, 1.0);
    let g_rgb = if rho < GRAIN_MONO_CORR_THRESH {
        let base_scale = rho.sqrt();
        let indep = (1.0 - rho).max(0.0).sqrt();
        let g_r = sample_grain_3octave_cached(
            u_mm,
            GRAIN_LAYER_FREQ_C,
            safe_rough,
            (max_dim, gauge_mm),
            seed_u32 ^ GRAIN_SALT_LAYER_C_U32,
            &mut cache.layers[0],
        );
        let g_g = sample_grain_3octave_cached(
            u_mm,
            GRAIN_LAYER_FREQ_M,
            safe_rough,
            (max_dim, gauge_mm),
            seed_u32 ^ GRAIN_SALT_LAYER_M_U32,
            &mut cache.layers[1],
        );
        let g_b = sample_grain_3octave_cached(
            u_mm,
            GRAIN_LAYER_FREQ_Y,
            safe_rough,
            (max_dim, gauge_mm),
            seed_u32 ^ GRAIN_SALT_LAYER_Y_U32,
            &mut cache.layers[2],
        );
        [
            base_scale * g_base + indep * g_r,
            base_scale * g_base + indep * g_g,
            base_scale * g_base + indep * g_b,
        ]
    } else {
        [g_base; 3]
    };

    let effective_amount = params.amount
        * (GRAIN_LINEAR_WEIGHT + GRAIN_QUADRATIC_WEIGHT * params.amount.clamp(0.0, 1.0));
    std::array::from_fn(|ch| {
        let sigma_d = effective_amount * w_layers[ch] * GRAIN_DENSITY_SCALE;
        let drift = 0.5 * sigma_d * sigma_d;
        let delta_d = g_rgb[ch] * sigma_d + drift;
        ((rgb[ch] + GRAIN_TOE_FOG_BASE) * (-delta_d).exp() - GRAIN_TOE_FOG_BASE).clamp(0.0, 1.0)
    })
}

#[must_use]
pub fn apply_cpu_film_grain_pixel(
    rgb: [f32; 3],
    coords: (usize, usize),
    grain_coord_scale: f32,
    amount: f32,
    roughness: f32,
    color_correlation: f32,
    time_sec: f32,
) -> [f32; 3] {
    let mut cache = GrainRowCache::default();
    apply_cpu_film_grain_pixel_cached(
        rgb,
        coords,
        CpuGrainParams::from_coord_scale(
            grain_coord_scale,
            amount,
            roughness,
            color_correlation,
            time_sec,
        ),
        &mut cache,
    )
}
