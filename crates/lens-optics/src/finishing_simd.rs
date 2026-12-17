//! `wide::f32x8` + `wide::f32x4` SIMD optical finishing kernels matching `lens_optics.tmpl.wgsl`.

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::{f32x4, f32x8};

use crate::error::LensOpticsError;

/// Minimum allowed `dehaze_amount` (`-0.50` adds a gentle morning atmospheric veil).
pub const MIN_DEHAZE_AMOUNT: f32 = -0.5;
/// Maximum allowed `dehaze_amount` (`+1.00` removes strong atmospheric haze / lens veiling glare).
pub const MAX_DEHAZE_AMOUNT: f32 = 1.0;
/// Active threshold below which optical finishing passes short-circuit at zero cost.
pub const LENS_OPTICS_EPSILON: f32 = 1.0e-4;
/// Bit 1 (`0b10`) of `FilmSimUniforms::grain_seed_override` encodes `auto_lens_correction`.
pub const AUTO_LENS_CORRECTION_FLAG_BIT: u32 = 1 << 1;

/// Maximum scattered light fraction (`0.32`) at `diffusion_amount = 1.0` in physical optical diffusion.
pub const DIFFUSION_MAX_SCATTER_FRACTION: f32 = 0.32;
/// Gauge-normalized micro-contrast core radius factor (`1.40`) for physical optical diffusion PSF.
pub const DIFFUSION_CORE_RADIUS_FACTOR: f32 = 1.40;
/// Minimum pixel radius (`0.30 px`) for the micro-contrast core of physical optical diffusion.
pub const DIFFUSION_CORE_MIN_PX: f32 = 0.30;
/// Maximum pixel radius (`4.0 px`) for the micro-contrast core of physical optical diffusion.
pub const DIFFUSION_CORE_MAX_PX: f32 = 4.0;
/// Dyadic center tap weight (`6/32 = 0.1875`) of the isotropic `3×3` optical diffusion core kernel.
pub const DIFFUSION_CORE_TAP_CENTER: f32 = 0.1875;
/// Dyadic axial tap weight (`5/32 = 0.15625`) of the isotropic `3×3` optical diffusion core kernel.
pub const DIFFUSION_CORE_TAP_AXIAL: f32 = 0.15625;
/// Dyadic corner tap weight (`3/64 = 0.046875`) of the isotropic `3×3` optical diffusion core kernel.
pub const DIFFUSION_CORE_TAP_CORNER: f32 = 0.046_875;
/// Cool inner-core RGB scatter weights (`[12/32, 14/32, 17/32]`); sums with
/// [`DIFFUSION_WIDE_WEIGHT_RGB`] to exact `[1.0, 1.0, 1.0]`.
pub const DIFFUSION_CORE_WEIGHT_RGB: [f32; 3] = [0.375, 0.4375, 0.53125];
/// Warm wide-bloom RGB scatter weights (`[20/32, 18/32, 15/32]`); sums with
/// [`DIFFUSION_CORE_WEIGHT_RGB`] to exact `[1.0, 1.0, 1.0]`.
pub const DIFFUSION_WIDE_WEIGHT_RGB: [f32; 3] = [0.625, 0.5625, 0.46875];
/// Default reference film gate long-edge dimension (`36.0 mm`, full-frame 35mm).
pub const DIFFUSION_DEFAULT_GAUGE_MM: f32 = 36.0;
/// Minimum clamped physical film gate width (`2.0 mm`) for spatial gauge scaling.
pub const DIFFUSION_MIN_GAUGE_MM: f32 = 2.0;
/// Maximum clamped physical film gate width (`300.0 mm`) for spatial gauge scaling.
pub const DIFFUSION_MAX_GAUGE_MM: f32 = 300.0;
/// Minimum resolution-independent spatial scale (`0.5`) for diffusion core radius scaling.
pub const DIFFUSION_MIN_SPATIAL_SCALE: f32 = 0.5;
/// Maximum resolution-independent spatial scale (`16.0`) for diffusion core radius scaling.
pub const DIFFUSION_MAX_SPATIAL_SCALE: f32 = 16.0;

pub(crate) const LUMA_R: f32 = 0.212_672_9;
pub(crate) const LUMA_G: f32 = 0.715_152_2;
pub(crate) const LUMA_B: f32 = 0.072_175_0;
const INV_LUMA_G: f32 = 1.0 / LUMA_G;
const Q0_16_SCALE: f32 = 65_535.0;
const Q1_14_SCALE: f32 = 16_384.0;
const LOW_16_MASK: u32 = 0xFFFF;
const HIGH_16_SHIFT: u32 = 16;

const SMOOTHSTEP_MIN_SPAN: f32 = 1.0e-6;
const SMOOTHSTEP_COEFF_A: f32 = 3.0;
const SMOOTHSTEP_COEFF_B: f32 = 2.0;

const SRGB_EOTF_KNEE: f32 = 0.040_45;
const SRGB_OETF_KNEE: f32 = 0.003_130_8;
const SRGB_LINEAR_SLOPE: f32 = 12.92;
const SRGB_ALPHA_OFFSET: f32 = 0.055;
const SRGB_ALPHA_SCALE: f32 = 1.055;
const SRGB_GAMMA: f32 = 2.4;
const SRGB_INV_GAMMA: f32 = 1.0 / SRGB_GAMMA;

const MOIRE_OSC_ONSET: f32 = 0.025;
const MOIRE_OSC_FULL: f32 = 0.140;
const MOIRE_LUMA_SIM_SIGMA: f32 = 0.16;
const MOIRE_NYQUIST_NULL_BLEND: f32 = 0.5;
const MOIRE_MIN_WEIGHT_SUM: f32 = 1.0e-5;
const MOIRE_GAUSS_EXP_SCALE: f32 = -0.5;

const DEFRINGE_HIGHLIGHT_ONSET: f32 = 0.56;
const DEFRINGE_HIGHLIGHT_FULL: f32 = 0.84;
const DEFRINGE_EDGE_JUMP_ONSET: f32 = 0.12;
const DEFRINGE_EDGE_JUMP_FULL: f32 = 0.38;
const DEFRINGE_PURPLE_ONSET: f32 = 0.020;
const DEFRINGE_PURPLE_FULL: f32 = 0.120;
const DEFRINGE_GREEN_ONSET: f32 = 0.024;
const DEFRINGE_GREEN_FULL: f32 = 0.130;
const DEFRINGE_MAX_BLEND: f32 = 0.96;
const DEFRINGE_STRENGTH_GAIN: f32 = 1.15;
const DEFRINGE_NEG_CHANNEL_TOL: f32 = -1.0e-4;
const DEFRINGE_UNCLIPPED_ONSET: f32 = 0.78;
const DEFRINGE_UNCLIPPED_FULL: f32 = 0.96;
const DEFRINGE_MIN_TAP_WEIGHT: f32 = 0.05;
const DEFRINGE_MIN_CLEAN_WEIGHT: f32 = 0.25;
const DEFRINGE_MAX_CLEAN_BLEND: f32 = 0.65;

const DEHAZE_OMEGA: f32 = 0.44;
const DEHAZE_MIN_TRANSMISSION: f32 = 0.40;
const DEHAZE_DARK_CHANNEL_MAX: f32 = 0.92;
const DEHAZE_SKY_GUARD_ONSET: f32 = 0.55;
const DEHAZE_SKY_GUARD_FULL: f32 = 0.92;
const DEHAZE_SKY_GUARD_ATTENUATION: f32 = 0.55;
const DEHAZE_SHADOW_PROTECT_ONSET: f32 = 0.01;
const DEHAZE_SHADOW_PROTECT_FULL: f32 = 0.12;
const DEHAZE_VEIL_AIRLIGHT: f32 = 0.86;
const DEHAZE_VEIL_GAIN: f32 = 0.28;
const DEHAZE_VEIL_LUMA_ATTENUATION: f32 = 0.45;

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const PARALLEL_ROW_BAND_CHUNK_PIXELS: usize = 2_048;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const PARALLEL_ROW_BAND_MIN_PIXELS: usize = 65_536;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TransferDomain {
    Srgb,
    Linear,
}

impl TransferDomain {
    #[inline]
    const fn from_is_raw_linear(is_raw_linear: bool) -> Self {
        if is_raw_linear {
            Self::Linear
        } else {
            Self::Srgb
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct PhysicalFinishingConfig {
    diffusion_amount: Option<f32>,
    dehaze_amount: Option<f32>,
    domain: TransferDomain,
}

impl PhysicalFinishingConfig {
    #[inline]
    fn from_amounts(diffusion_amount: f32, dehaze_amount: f32, is_raw_linear: bool) -> Self {
        let diffusion = if diffusion_amount.is_finite() && diffusion_amount > LENS_OPTICS_EPSILON {
            Some(diffusion_amount.clamp(0.0, 1.0))
        } else {
            None
        };
        let dehaze = if dehaze_amount.is_finite() && dehaze_amount.abs() > LENS_OPTICS_EPSILON {
            Some(dehaze_amount.clamp(MIN_DEHAZE_AMOUNT, MAX_DEHAZE_AMOUNT))
        } else {
            None
        };
        Self {
            diffusion_amount: diffusion,
            dehaze_amount: dehaze,
            domain: TransferDomain::from_is_raw_linear(is_raw_linear),
        }
    }

    #[inline]
    const fn is_noop(self) -> bool {
        self.diffusion_amount.is_none() && self.dehaze_amount.is_none()
    }
}

#[inline]
pub(crate) fn clamp_f32(v: f32, lo: f32, hi: f32) -> f32 {
    if v.is_finite() { v.clamp(lo, hi) } else { lo }
}

#[inline]
pub(crate) fn sanitize_nonneg_scalar(v: f32) -> f32 {
    if v.is_finite() { v.max(0.0) } else { 0.0 }
}

#[inline]
pub(crate) fn sanitize_nonneg_simd8(v: f32x8) -> f32x8 {
    v.is_finite().bitselect(v, f32x8::ZERO).max(f32x8::ZERO)
}

#[inline]
pub(crate) fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = clamp_f32(
        (x - edge0) / (edge1 - edge0).max(SMOOTHSTEP_MIN_SPAN),
        0.0,
        1.0,
    );
    t * t * (SMOOTHSTEP_COEFF_A - SMOOTHSTEP_COEFF_B * t)
}

#[inline]
pub(crate) fn smoothstep_simd8(edge0: f32, edge1: f32, x: f32x8) -> f32x8 {
    let inv = f32x8::splat(1.0 / (edge1 - edge0).max(SMOOTHSTEP_MIN_SPAN));
    let raw_t = (x - f32x8::splat(edge0)) * inv;
    let t = raw_t
        .is_finite()
        .bitselect(raw_t, f32x8::ZERO)
        .max(f32x8::ZERO)
        .min(f32x8::ONE);
    t * t * (f32x8::splat(SMOOTHSTEP_COEFF_A) - f32x8::splat(SMOOTHSTEP_COEFF_B) * t)
}

#[inline]
fn smoothstep_simd4(edge0: f32, edge1: f32, x: f32x4) -> f32x4 {
    let inv = f32x4::splat(1.0 / (edge1 - edge0).max(SMOOTHSTEP_MIN_SPAN));
    let t = ((x - f32x4::splat(edge0)) * inv)
        .max(f32x4::ZERO)
        .min(f32x4::ONE);
    t * t * (f32x4::splat(SMOOTHSTEP_COEFF_A) - f32x4::splat(SMOOTHSTEP_COEFF_B) * t)
}

#[inline]
fn srgb_eotf_scalar(v: f32) -> f32 {
    let c = clamp_f32(v, 0.0, 1.0);
    if c <= SRGB_EOTF_KNEE {
        c / SRGB_LINEAR_SLOPE
    } else {
        ((c + SRGB_ALPHA_OFFSET) / SRGB_ALPHA_SCALE).powf(SRGB_GAMMA)
    }
}

#[inline]
fn srgb_oetf_scalar(l: f32) -> f32 {
    let c = clamp_f32(l, 0.0, 1.0);
    if c <= SRGB_OETF_KNEE {
        c * SRGB_LINEAR_SLOPE
    } else {
        SRGB_ALPHA_SCALE * c.powf(SRGB_INV_GAMMA) - SRGB_ALPHA_OFFSET
    }
}

#[inline]
fn srgb_eotf_simd8(v: f32x8) -> f32x8 {
    let c = v
        .is_finite()
        .bitselect(v, f32x8::ZERO)
        .max(f32x8::ZERO)
        .min(f32x8::ONE);
    let lo = c * f32x8::splat(1.0 / SRGB_LINEAR_SLOPE);
    let hi = ((c + f32x8::splat(SRGB_ALPHA_OFFSET)) * f32x8::splat(1.0 / SRGB_ALPHA_SCALE))
        .powf_simd(f32x8::splat(SRGB_GAMMA));
    c.simd_gt(f32x8::splat(SRGB_EOTF_KNEE)).bitselect(hi, lo)
}

#[inline]
fn srgb_oetf_simd8(l: f32x8) -> f32x8 {
    let c = l
        .is_finite()
        .bitselect(l, f32x8::ZERO)
        .max(f32x8::ZERO)
        .min(f32x8::ONE);
    let lo = c * f32x8::splat(SRGB_LINEAR_SLOPE);
    let hi = c.powf_simd(f32x8::splat(SRGB_INV_GAMMA)).mul_add(
        f32x8::splat(SRGB_ALPHA_SCALE),
        f32x8::splat(-SRGB_ALPHA_OFFSET),
    );
    c.simd_gt(f32x8::splat(SRGB_OETF_KNEE)).bitselect(hi, lo)
}

#[inline]
pub(crate) fn luma709(c: [f32; 3]) -> f32 {
    LUMA_R * c[0] + LUMA_G * c[1] + LUMA_B * c[2]
}

#[inline]
fn ycbcr_to_rgb(y: f32, cb: f32, cr: f32) -> [f32; 3] {
    let r = (y + cr).max(0.0);
    let b = (y + cb).max(0.0);
    let g = (y - (LUMA_R * cr + LUMA_B * cb) * INV_LUMA_G).max(0.0);
    [r, g, b]
}

#[inline]
fn to_linear_pixel(color: [f32; 3], domain: TransferDomain) -> [f32; 3] {
    match domain {
        TransferDomain::Linear => color.map(sanitize_nonneg_scalar),
        TransferDomain::Srgb => color.map(srgb_eotf_scalar),
    }
}

#[inline]
fn from_linear_pixel(lin: [f32; 3], domain: TransferDomain) -> [f32; 3] {
    match domain {
        TransferDomain::Linear => lin,
        TransferDomain::Srgb => lin.map(srgb_oetf_scalar),
    }
}

/// Computes the gauge- and resolution-normalized micro-contrast core radius in pixels for 2-scale
/// physical optical diffusion, matching `compute_diffusion_core_radius_px` in
/// `lens_optics.tmpl.wgsl` 1:1.
#[inline]
#[must_use]
pub fn compute_diffusion_core_radius_px(spatial_scale: f32, film_gauge_mm: f32) -> f32 {
    let eff_scale = if spatial_scale.is_finite() {
        spatial_scale.clamp(DIFFUSION_MIN_SPATIAL_SCALE, DIFFUSION_MAX_SPATIAL_SCALE)
    } else {
        1.0
    };
    let eff_gauge = if film_gauge_mm.is_finite() && film_gauge_mm > 0.0 {
        film_gauge_mm.clamp(DIFFUSION_MIN_GAUGE_MM, DIFFUSION_MAX_GAUGE_MM)
    } else {
        DIFFUSION_DEFAULT_GAUGE_MM
    };
    (DIFFUSION_CORE_RADIUS_FACTOR * eff_scale * (DIFFUSION_DEFAULT_GAUGE_MM / eff_gauge))
        .clamp(DIFFUSION_CORE_MIN_PX, DIFFUSION_CORE_MAX_PX)
}

/// Packs an unsigned unit float `[0.0, 1.0]` into the high 16 bits alongside `low16`.
#[inline]
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 65535.0] rounded value fits u16"
)]
pub fn pack_low16_with_unit_hi(low16: u32, unit_val: f32) -> u32 {
    let safe = clamp_f32(unit_val, 0.0, 1.0);
    let q = u32::from((safe * Q0_16_SCALE).round() as u16);
    (low16 & LOW_16_MASK) | (q << HIGH_16_SHIFT)
}

/// Unpacks the high-16-bit `Q0.16` unsigned unit float from `word`.
#[inline]
#[must_use]
pub fn unpack_unit_hi(word: u32) -> f32 {
    let hi = u16::try_from(word >> HIGH_16_SHIFT).unwrap_or(0);
    f32::from(hi) / Q0_16_SCALE
}

/// Packs `seed_override` (bit 0), `auto_lens_correction` (bit 1), and signed `dehaze_amount`
/// (`[-0.5, +1.0]` in `Q1.14` signed high 16 bits) into a single `u32`.
#[inline]
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped [-16384.0, 16384.0] rounded value fits i16"
)]
pub fn pack_seed_flags_and_dehaze(
    seed_override: bool,
    auto_lens_correction: bool,
    dehaze_amount: f32,
) -> u32 {
    let safe = if dehaze_amount.is_finite() {
        dehaze_amount.clamp(MIN_DEHAZE_AMOUNT, MAX_DEHAZE_AMOUNT)
    } else {
        0.0
    };
    let qi = (safe * Q1_14_SCALE).round() as i16;
    let hi = u32::from(qi.cast_unsigned());
    let flags = u32::from(seed_override)
        | if auto_lens_correction {
            AUTO_LENS_CORRECTION_FLAG_BIT
        } else {
            0
        };
    flags | (hi << HIGH_16_SHIFT)
}

/// Unpacks the signed `Q1.14` `dehaze_amount` from the high 16 bits of `word`.
#[inline]
#[must_use]
pub fn unpack_dehaze_hi(word: u32) -> f32 {
    let hi = u16::try_from(word >> HIGH_16_SHIFT)
        .unwrap_or(0)
        .cast_signed();
    f32::from(hi) / Q1_14_SCALE
}

/// Suppresses Nyquist rainbow moiré across a `3×3` neighborhood using `wide::f32x8` 8-lane
/// bilateral Gaussian evaluation while preserving exact luminance `Y` and leaving uniform patches
/// and monotonic edges untouched.
#[must_use]
pub fn apply_moire_suppression_3x3_simd(
    center: [f32; 3],
    neighbors_3x3: &[[f32; 3]; 8],
    amount: f32,
) -> [f32; 3] {
    if !amount.is_finite() || amount <= LENS_OPTICS_EPSILON {
        return center;
    }
    let yc = luma709(center);
    let blue_diff = center[2] - yc;
    let red_diff = center[0] - yc;

    let mut nr = [0.0_f32; 8];
    let mut ng = [0.0_f32; 8];
    let mut nb = [0.0_f32; 8];
    for (i, &px) in neighbors_3x3.iter().enumerate() {
        nr[i] = px[0];
        ng[i] = px[1];
        nb[i] = px[2];
    }
    let r_v = f32x8::from(nr);
    let g_v = f32x8::from(ng);
    let b_v = f32x8::from(nb);
    let ny_v = r_v * f32x8::splat(LUMA_R) + g_v * f32x8::splat(LUMA_G) + b_v * f32x8::splat(LUMA_B);
    let nb_blue_v = b_v - ny_v;
    let nb_red_v = r_v - ny_v;
    let nb_blue_arr = nb_blue_v.to_array();
    let nb_red_arr = nb_red_v.to_array();

    let peak_1d = |c: f32, a: f32, b: f32| -> f32 {
        let (da, db) = (c - a, c - b);
        if da * db > 0.0 {
            da.abs().min(db.abs())
        } else {
            0.0
        }
    };
    let osc_h = peak_1d(red_diff, nb_red_arr[2], nb_red_arr[3]).max(peak_1d(
        blue_diff,
        nb_blue_arr[2],
        nb_blue_arr[3],
    ));
    let osc_v = peak_1d(red_diff, nb_red_arr[0], nb_red_arr[1]).max(peak_1d(
        blue_diff,
        nb_blue_arr[0],
        nb_blue_arr[1],
    ));
    let alias_gate = smoothstep(MOIRE_OSC_ONSET, MOIRE_OSC_FULL, osc_h.max(osc_v));
    if alias_gate <= LENS_OPTICS_EPSILON {
        return center;
    }

    let dy_v = (ny_v - f32x8::splat(yc)) * f32x8::splat(1.0 / MOIRE_LUMA_SIM_SIGMA);
    let wt_v = (dy_v * dy_v * f32x8::splat(MOIRE_GAUSS_EXP_SCALE)).exp();
    let sum_w = wt_v.reduce_add();
    if sum_w <= MOIRE_MIN_WEIGHT_SUM {
        return center;
    }
    let accum_blue = (nb_blue_v * wt_v).reduce_add();
    let accum_red = (nb_red_v * wt_v).reduce_add();
    let blend = clamp_f32(amount * alias_gate, 0.0, 1.0) * MOIRE_NYQUIST_NULL_BLEND;
    let out_blue = blue_diff + (accum_blue / sum_w - blue_diff) * blend;
    let out_red = red_diff + (accum_red / sum_w - red_diff) * blend;
    ycbcr_to_rgb(yc, out_blue, out_red)
}

#[inline]
fn fringe_score_scalar(rgb: [f32; 3]) -> f32 {
    if rgb[0].min(rgb[1]).min(rgb[2]) < DEFRINGE_NEG_CHANNEL_TOL {
        return 0.0;
    }
    let r = rgb[0].max(0.0);
    let g = rgb[1].max(0.0);
    let b = rgb[2].max(0.0);
    let purple = r.min(b) - g;
    let green = g - r.max(b);
    smoothstep(DEFRINGE_PURPLE_ONSET, DEFRINGE_PURPLE_FULL, purple).max(smoothstep(
        DEFRINGE_GREEN_ONSET,
        DEFRINGE_GREEN_FULL,
        green,
    ))
}

struct DefringeRingStats {
    max_y: f32,
    clean_w: f32,
    clean_blue: f32,
    clean_red: f32,
}

#[inline]
fn eval_defringe_8_lanes(ring: &[[f32; 3]]) -> DefringeRingStats {
    let mut r8 = [0.0_f32; 8];
    let mut g8 = [0.0_f32; 8];
    let mut b8 = [0.0_f32; 8];
    for (i, px) in ring.iter().take(8).enumerate() {
        r8[i] = px[0];
        g8[i] = px[1];
        b8[i] = px[2];
    }
    let rv = f32x8::from(r8);
    let gv = f32x8::from(g8);
    let bv = f32x8::from(b8);
    let ny = rv * f32x8::splat(LUMA_R) + gv * f32x8::splat(LUMA_G) + bv * f32x8::splat(LUMA_B);
    let pr = rv.max(f32x8::ZERO);
    let pg = gv.max(f32x8::ZERO);
    let pb = bv.max(f32x8::ZERO);
    let valid = rv
        .min(gv)
        .min(bv)
        .simd_ge(f32x8::splat(DEFRINGE_NEG_CHANNEL_TOL));
    let nf = valid.bitselect(
        smoothstep_simd8(DEFRINGE_PURPLE_ONSET, DEFRINGE_PURPLE_FULL, pr.min(pb) - pg).max(
            smoothstep_simd8(DEFRINGE_GREEN_ONSET, DEFRINGE_GREEN_FULL, pg - pr.max(pb)),
        ),
        f32x8::ZERO,
    );
    let wt = (f32x8::ONE - nf)
        * (f32x8::ONE - smoothstep_simd8(DEFRINGE_UNCLIPPED_ONSET, DEFRINGE_UNCLIPPED_FULL, ny));
    let masked = wt
        .simd_gt(f32x8::splat(DEFRINGE_MIN_TAP_WEIGHT))
        .bitselect(wt, f32x8::ZERO);
    let max_y = ny.to_array().into_iter().fold(f32::NEG_INFINITY, f32::max);
    DefringeRingStats {
        max_y,
        clean_w: masked.reduce_add(),
        clean_blue: ((bv - ny) * masked).reduce_add(),
        clean_red: ((rv - ny) * masked).reduce_add(),
    }
}

#[inline]
fn eval_defringe_4_lanes(ring: &[[f32; 3]]) -> DefringeRingStats {
    let mut r4 = [0.0_f32; 4];
    let mut g4 = [0.0_f32; 4];
    let mut b4 = [0.0_f32; 4];
    for (i, px) in ring.iter().take(4).enumerate() {
        r4[i] = px[0];
        g4[i] = px[1];
        b4[i] = px[2];
    }
    let rv = f32x4::from(r4);
    let gv = f32x4::from(g4);
    let bv = f32x4::from(b4);
    let ny = rv * f32x4::splat(LUMA_R) + gv * f32x4::splat(LUMA_G) + bv * f32x4::splat(LUMA_B);
    let pr = rv.max(f32x4::ZERO);
    let pg = gv.max(f32x4::ZERO);
    let pb = bv.max(f32x4::ZERO);
    let valid = rv
        .min(gv)
        .min(bv)
        .simd_ge(f32x4::splat(DEFRINGE_NEG_CHANNEL_TOL));
    let nf = valid.bitselect(
        smoothstep_simd4(DEFRINGE_PURPLE_ONSET, DEFRINGE_PURPLE_FULL, pr.min(pb) - pg).max(
            smoothstep_simd4(DEFRINGE_GREEN_ONSET, DEFRINGE_GREEN_FULL, pg - pr.max(pb)),
        ),
        f32x4::ZERO,
    );
    let wt = (f32x4::ONE - nf)
        * (f32x4::ONE - smoothstep_simd4(DEFRINGE_UNCLIPPED_ONSET, DEFRINGE_UNCLIPPED_FULL, ny));
    let masked = wt
        .simd_gt(f32x4::splat(DEFRINGE_MIN_TAP_WEIGHT))
        .bitselect(wt, f32x4::ZERO);
    let max_y = ny.to_array().into_iter().fold(f32::NEG_INFINITY, f32::max);
    DefringeRingStats {
        max_y,
        clean_w: masked.reduce_add(),
        clean_blue: ((bv - ny) * masked).reduce_add(),
        clean_red: ((rv - ny) * masked).reduce_add(),
    }
}

/// Suppresses purple/green longitudinal chromatic aberration (`LoCA`) across a `12`-tap (`5×5`)
/// neighborhood via `wide::f32x8` + `wide::f32x4` SIMD, leaving uniform colors, wide-gamut
/// negative Rec.2020 channels, and skin untouched.
#[must_use]
pub fn apply_axial_defringe_12tap_simd(
    center: [f32; 3],
    ring_12: &[[f32; 3]; 12],
    amount: f32,
) -> [f32; 3] {
    if !amount.is_finite() || amount <= LENS_OPTICS_EPSILON {
        return center;
    }
    let f_gate = fringe_score_scalar(center);
    if f_gate <= LENS_OPTICS_EPSILON {
        return center;
    }
    let yc = luma709(center);
    let s8 = eval_defringe_8_lanes(&ring_12[..8]);
    let s4 = eval_defringe_4_lanes(&ring_12[8..]);
    let max_y = yc.max(s8.max_y).max(s4.max_y);
    let hi_gate = smoothstep(DEFRINGE_HIGHLIGHT_ONSET, DEFRINGE_HIGHLIGHT_FULL, max_y);
    let edge_gate = smoothstep(
        DEFRINGE_EDGE_JUMP_ONSET,
        DEFRINGE_EDGE_JUMP_FULL,
        max_y - yc,
    );
    let blend = clamp_f32(
        amount * f_gate * hi_gate * edge_gate * DEFRINGE_STRENGTH_GAIN,
        0.0,
        DEFRINGE_MAX_BLEND,
    );
    if blend <= LENS_OPTICS_EPSILON {
        return center;
    }

    let clean_w = s8.clean_w + s4.clean_w;
    let clean_blue = s8.clean_blue + s4.clean_blue;
    let clean_red = s8.clean_red + s4.clean_red;
    let (ref_blue, ref_red) = if clean_w > DEFRINGE_MIN_CLEAN_WEIGHT {
        let s = clamp_f32(
            (clean_w - DEFRINGE_MIN_CLEAN_WEIGHT) * 0.5,
            0.0,
            DEFRINGE_MAX_CLEAN_BLEND,
        ) / clean_w;
        (clean_blue * s, clean_red * s)
    } else {
        (0.0, 0.0)
    };
    let blue_diff = center[2] - yc;
    let red_diff = center[0] - yc;
    ycbcr_to_rgb(
        yc,
        blue_diff + (ref_blue - blue_diff) * blend,
        red_diff + (ref_red - red_diff) * blend,
    )
}

#[inline]
fn load_linear_rgb_8(slice: &[[f32; 3]], domain: TransferDomain) -> [f32x8; 3] {
    let (mut r, mut g, mut b) = ([0.0_f32; 8], [0.0_f32; 8], [0.0_f32; 8]);
    for (k, px) in slice.iter().take(8).enumerate() {
        r[k] = px[0];
        g[k] = px[1];
        b[k] = px[2];
    }
    match domain {
        TransferDomain::Linear => [
            sanitize_nonneg_simd8(f32x8::from(r)),
            sanitize_nonneg_simd8(f32x8::from(g)),
            sanitize_nonneg_simd8(f32x8::from(b)),
        ],
        TransferDomain::Srgb => [
            srgb_eotf_simd8(f32x8::from(r)),
            srgb_eotf_simd8(f32x8::from(g)),
            srgb_eotf_simd8(f32x8::from(b)),
        ],
    }
}

#[inline]
fn apply_dehaze_linear_simd8(
    lin: [f32x8; 3],
    wide_lin: [f32x8; 3],
    dehaze_clamped: f32,
) -> [f32x8; 3] {
    let [lr, lg, lb] = lin;
    let [wlr, wlg, wlb] = wide_lin;
    if dehaze_clamped > 0.0 {
        let dark = wlr
            .min(wlg)
            .min(wlb)
            .max(f32x8::ZERO)
            .min(f32x8::splat(DEHAZE_DARK_CHANNEL_MAX));
        let sky_guard = f32x8::ONE
            - f32x8::splat(DEHAZE_SKY_GUARD_ATTENUATION)
                * smoothstep_simd8(DEHAZE_SKY_GUARD_ONSET, DEHAZE_SKY_GUARD_FULL, dark);
        let veil = dark * sky_guard * f32x8::splat(DEHAZE_OMEGA * dehaze_clamped);
        let inv_t = f32x8::ONE / (f32x8::ONE - veil).max(f32x8::splat(DEHAZE_MIN_TRANSMISSION));
        let out_r = ((lr
            - veil
                * smoothstep_simd8(DEHAZE_SHADOW_PROTECT_ONSET, DEHAZE_SHADOW_PROTECT_FULL, lr))
        .max(f32x8::ZERO)
            * inv_t)
            .max(f32x8::ZERO);
        let out_g = ((lg
            - veil
                * smoothstep_simd8(DEHAZE_SHADOW_PROTECT_ONSET, DEHAZE_SHADOW_PROTECT_FULL, lg))
        .max(f32x8::ZERO)
            * inv_t)
            .max(f32x8::ZERO);
        let out_b = ((lb
            - veil
                * smoothstep_simd8(DEHAZE_SHADOW_PROTECT_ONSET, DEHAZE_SHADOW_PROTECT_FULL, lb))
        .max(f32x8::ZERO)
            * inv_t)
            .max(f32x8::ZERO);
        [out_r, out_g, out_b]
    } else {
        let y = (lr * f32x8::splat(LUMA_R) + lg * f32x8::splat(LUMA_G) + lb * f32x8::splat(LUMA_B))
            .max(f32x8::ZERO)
            .min(f32x8::ONE);
        let fog = f32x8::splat((-dehaze_clamped) * DEHAZE_VEIL_GAIN)
            * (f32x8::ONE - f32x8::splat(DEHAZE_VEIL_LUMA_ATTENUATION) * y);
        let air = f32x8::splat(DEHAZE_VEIL_AIRLIGHT);
        [
            lr + (air - lr.min(air)) * fog,
            lg + (air - lg.min(air)) * fog,
            lb + (air - lb.min(air)) * fog,
        ]
    }
}

#[inline]
fn apply_physical_diffusion_linear_simd8(
    lin: [f32x8; 3],
    core_lin: [f32x8; 3],
    wide_lin: [f32x8; 3],
    diff_clamped: f32,
) -> [f32x8; 3] {
    let p_s = f32x8::splat(diff_clamped * DIFFUSION_MAX_SCATTER_FRACTION);
    let inv_p = f32x8::ONE - p_s;
    let sr = core_lin[0] * f32x8::splat(DIFFUSION_CORE_WEIGHT_RGB[0])
        + wide_lin[0] * f32x8::splat(DIFFUSION_WIDE_WEIGHT_RGB[0]);
    let sg = core_lin[1] * f32x8::splat(DIFFUSION_CORE_WEIGHT_RGB[1])
        + wide_lin[1] * f32x8::splat(DIFFUSION_WIDE_WEIGHT_RGB[1]);
    let sb = core_lin[2] * f32x8::splat(DIFFUSION_CORE_WEIGHT_RGB[2])
        + wide_lin[2] * f32x8::splat(DIFFUSION_WIDE_WEIGHT_RGB[2]);
    [
        (inv_p * lin[0] + p_s * sr).max(f32x8::ZERO),
        (inv_p * lin[1] + p_s * sg).max(f32x8::ZERO),
        (inv_p * lin[2] + p_s * sb).max(f32x8::ZERO),
    ]
}

#[inline]
fn apply_dehaze_linear_scalar(lin: [f32; 3], wide_lin: [f32; 3], dehaze_clamped: f32) -> [f32; 3] {
    if dehaze_clamped > 0.0 {
        let dark_ch = wide_lin[0]
            .min(wide_lin[1])
            .min(wide_lin[2])
            .clamp(0.0, DEHAZE_DARK_CHANNEL_MAX);
        let sky_guard = 1.0
            - DEHAZE_SKY_GUARD_ATTENUATION
                * smoothstep(DEHAZE_SKY_GUARD_ONSET, DEHAZE_SKY_GUARD_FULL, dark_ch);
        let veil = DEHAZE_OMEGA * dehaze_clamped * dark_ch * sky_guard;
        let inv_trans = 1.0 / (1.0 - veil).max(DEHAZE_MIN_TRANSMISSION);
        lin.map(|c| {
            ((c - veil * smoothstep(DEHAZE_SHADOW_PROTECT_ONSET, DEHAZE_SHADOW_PROTECT_FULL, c))
                .max(0.0)
                * inv_trans)
                .max(0.0)
        })
    } else {
        let y = luma709(lin).clamp(0.0, 1.0);
        let fog = (-dehaze_clamped) * DEHAZE_VEIL_GAIN * (1.0 - DEHAZE_VEIL_LUMA_ATTENUATION * y);
        lin.map(|c| c + (DEHAZE_VEIL_AIRLIGHT - c.min(DEHAZE_VEIL_AIRLIGHT)) * fog)
    }
}

#[inline]
fn apply_physical_diffusion_linear_scalar(
    lin: [f32; 3],
    core_lin: [f32; 3],
    wide_lin: [f32; 3],
    diff_clamped: f32,
) -> [f32; 3] {
    let p_s = diff_clamped * DIFFUSION_MAX_SCATTER_FRACTION;
    let inv_p = 1.0 - p_s;
    std::array::from_fn(|ch| {
        let scattered = DIFFUSION_CORE_WEIGHT_RGB[ch] * core_lin[ch]
            + DIFFUSION_WIDE_WEIGHT_RGB[ch] * wide_lin[ch];
        (inv_p * lin[ch] + p_s * scattered).max(0.0)
    })
}

#[inline]
fn apply_physical_pixel_impl(
    color: [f32; 3],
    core_blurred: Option<[f32; 3]>,
    wide_blurred: [f32; 3],
    config: PhysicalFinishingConfig,
) -> [f32; 3] {
    if config.is_noop() {
        return color;
    }
    let mut lin = to_linear_pixel(color, config.domain);
    let wide_lin = to_linear_pixel(wide_blurred, config.domain);
    if let Some(dehaze_clamped) = config.dehaze_amount {
        lin = apply_dehaze_linear_scalar(lin, wide_lin, dehaze_clamped);
    }
    if let Some(diff_clamped) = config.diffusion_amount {
        let core_lin = match core_blurred {
            Some(core) => to_linear_pixel(core, config.domain),
            None => lin,
        };
        lin = apply_physical_diffusion_linear_scalar(lin, core_lin, wide_lin, diff_clamped);
    }
    from_linear_pixel(lin, config.domain)
}

fn apply_physical_span_simd(
    row: &mut [[f32; 3]],
    core_row: Option<&[[f32; 3]]>,
    wide_row: &[[f32; 3]],
    config: PhysicalFinishingConfig,
) {
    let len = row.len();
    let mut x = 0_usize;

    while x + 8 <= len {
        let mut lin = load_linear_rgb_8(&row[x..x + 8], config.domain);
        let wide_lin = load_linear_rgb_8(&wide_row[x..x + 8], config.domain);

        if let Some(dehaze_clamped) = config.dehaze_amount {
            lin = apply_dehaze_linear_simd8(lin, wide_lin, dehaze_clamped);
        }
        if let Some(diff_clamped) = config.diffusion_amount {
            let core_lin = match core_row {
                Some(core) => load_linear_rgb_8(&core[x..x + 8], config.domain),
                None => lin,
            };
            lin = apply_physical_diffusion_linear_simd8(lin, core_lin, wide_lin, diff_clamped);
        }

        let (or, og, ob) = match config.domain {
            TransferDomain::Linear => (lin[0].to_array(), lin[1].to_array(), lin[2].to_array()),
            TransferDomain::Srgb => (
                srgb_oetf_simd8(lin[0]).to_array(),
                srgb_oetf_simd8(lin[1]).to_array(),
                srgb_oetf_simd8(lin[2]).to_array(),
            ),
        };
        for k in 0..8 {
            row[x + k] = [or[k], og[k], ob[k]];
        }
        x += 8;
    }

    while x < len {
        let core_px = core_row.map(|core| core[x]);
        row[x] = apply_physical_pixel_impl(row[x], core_px, wide_row[x], config);
        x += 1;
    }
}

fn validate_finishing_amounts(
    diffusion_amount: f32,
    dehaze_amount: f32,
) -> Result<(), LensOpticsError> {
    if !diffusion_amount.is_finite() || !(0.0..=1.0).contains(&diffusion_amount) {
        return Err(LensOpticsError::InvalidParameter(format!(
            "diffusion_amount {diffusion_amount} must be finite and within [0.0, 1.0]"
        )));
    }
    if !dehaze_amount.is_finite()
        || !(MIN_DEHAZE_AMOUNT..=MAX_DEHAZE_AMOUNT).contains(&dehaze_amount)
    {
        return Err(LensOpticsError::InvalidParameter(format!(
            "dehaze_amount {dehaze_amount} must be finite and within [{MIN_DEHAZE_AMOUNT}, {MAX_DEHAZE_AMOUNT}]"
        )));
    }
    Ok(())
}

/// Checked variant of [`apply_physical_diffusion_and_dehaze_row_simd`] validating non-empty
/// matching row slices (`row`, `core_row`, `wide_row`) and finite, in-bounds `diffusion_amount`
/// (`[0.0, 1.0]`) and `dehaze_amount` (`[MIN_DEHAZE_AMOUNT, MAX_DEHAZE_AMOUNT]`).
///
/// # Errors
///
/// Returns [`LensOpticsError::InvalidDimensions`] when `row` is empty or either `core_row` /
/// `wide_row` length differs from `row.len()`, and [`LensOpticsError::InvalidParameter`] when
/// `diffusion_amount` or `dehaze_amount` is non-finite or out of bounds.
pub fn try_apply_physical_diffusion_and_dehaze_row_simd(
    row: &mut [[f32; 3]],
    core_row: &[[f32; 3]],
    wide_row: &[[f32; 3]],
    diffusion_amount: f32,
    dehaze_amount: f32,
    is_raw_linear: bool,
) -> Result<(), LensOpticsError> {
    if row.is_empty() {
        return Err(LensOpticsError::InvalidDimensions(
            "row buffer must not be empty".to_owned(),
        ));
    }
    if core_row.len() != row.len() {
        return Err(LensOpticsError::InvalidDimensions(format!(
            "core_row length {} does not match row length {}",
            core_row.len(),
            row.len()
        )));
    }
    if wide_row.len() != row.len() {
        return Err(LensOpticsError::InvalidDimensions(format!(
            "wide_row length {} does not match row length {}",
            wide_row.len(),
            row.len()
        )));
    }
    validate_finishing_amounts(diffusion_amount, dehaze_amount)?;
    apply_physical_diffusion_and_dehaze_row_simd(
        row,
        core_row,
        wide_row,
        diffusion_amount,
        dehaze_amount,
        is_raw_linear,
    );
    Ok(())
}

/// Applies scene-linear veiling-glare dehaze (`dehaze != 0`) followed by flux-conserving,
/// flat-field-neutral 2-scale physical optical diffusion (`diffusion > 0`, blending cool
/// `core_row` and warm `wide_row` taps) across a contiguous RGB float band using `wide::f32x8`
/// SIMD, matching `apply_optical_diffusion_and_dehaze` in `lens_optics.tmpl.wgsl` 1:1.
pub fn apply_physical_diffusion_and_dehaze_row_simd(
    row: &mut [[f32; 3]],
    core_row: &[[f32; 3]],
    wide_row: &[[f32; 3]],
    diffusion_amount: f32,
    dehaze_amount: f32,
    is_raw_linear: bool,
) {
    let config =
        PhysicalFinishingConfig::from_amounts(diffusion_amount, dehaze_amount, is_raw_linear);
    let len = row.len();
    if config.is_noop() || len == 0 || core_row.len() < len || wide_row.len() < len {
        return;
    }
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if len >= PARALLEL_ROW_BAND_MIN_PIXELS {
        row.par_chunks_mut(PARALLEL_ROW_BAND_CHUNK_PIXELS)
            .zip(core_row[..len].par_chunks(PARALLEL_ROW_BAND_CHUNK_PIXELS))
            .zip(wide_row[..len].par_chunks(PARALLEL_ROW_BAND_CHUNK_PIXELS))
            .for_each(|((dst_band, core_band), wide_band)| {
                apply_physical_span_simd(dst_band, Some(core_band), wide_band, config);
            });
        return;
    }
    apply_physical_span_simd(row, Some(&core_row[..len]), &wide_row[..len], config);
}

/// Scalar single-pixel twin of [`apply_physical_diffusion_and_dehaze_row_simd`] matching
/// `apply_optical_diffusion_and_dehaze` in `lens_optics.tmpl.wgsl` 1:1.
#[inline]
#[must_use]
pub fn apply_physical_diffusion_and_dehaze_pixel(
    color: [f32; 3],
    core_blurred: [f32; 3],
    wide_blurred: [f32; 3],
    diffusion_amount: f32,
    dehaze_amount: f32,
    is_raw_linear: bool,
) -> [f32; 3] {
    let config =
        PhysicalFinishingConfig::from_amounts(diffusion_amount, dehaze_amount, is_raw_linear);
    apply_physical_pixel_impl(color, Some(core_blurred), wide_blurred, config)
}

/// Checked variant of [`apply_diffusion_and_dehaze_row_simd`] that validates non-empty matching
/// row slices and finite, in-bounds `diffusion_amount` (`[0.0, 1.0]`) and `dehaze_amount`
/// (`[MIN_DEHAZE_AMOUNT, MAX_DEHAZE_AMOUNT]`).
///
/// # Errors
///
/// Returns [`LensOpticsError::InvalidDimensions`] when `row` is empty or `blurred_row.len() != row.len()`,
/// and [`LensOpticsError::InvalidParameter`] when `diffusion_amount` or `dehaze_amount` is non-finite
/// or outside its physical bounds.
pub fn try_apply_diffusion_and_dehaze_row_simd(
    row: &mut [[f32; 3]],
    blurred_row: &[[f32; 3]],
    diffusion_amount: f32,
    dehaze_amount: f32,
    is_raw_linear: bool,
) -> Result<(), LensOpticsError> {
    if row.is_empty() {
        return Err(LensOpticsError::InvalidDimensions(
            "row buffer must not be empty".to_owned(),
        ));
    }
    if blurred_row.len() != row.len() {
        return Err(LensOpticsError::InvalidDimensions(format!(
            "blurred_row length {} does not match row length {}",
            blurred_row.len(),
            row.len()
        )));
    }
    validate_finishing_amounts(diffusion_amount, dehaze_amount)?;
    apply_diffusion_and_dehaze_row_simd(
        row,
        blurred_row,
        diffusion_amount,
        dehaze_amount,
        is_raw_linear,
    );
    Ok(())
}

/// Applies scene-linear veiling-glare dehaze (`dehaze != 0`) and flux-conserving physical glass
/// diffusion (`diffusion > 0`, with `core_lin = lin` when only a single `blurred_row` tap is
/// available) across a contiguous RGB float band using 8-pixel `wide::f32x8` `SoA` SIMD,
/// dispatching parallel row-band chunks via Rayon when the `rayon` feature is enabled.
pub fn apply_diffusion_and_dehaze_row_simd(
    row: &mut [[f32; 3]],
    blurred_row: &[[f32; 3]],
    diffusion_amount: f32,
    dehaze_amount: f32,
    is_raw_linear: bool,
) {
    let config =
        PhysicalFinishingConfig::from_amounts(diffusion_amount, dehaze_amount, is_raw_linear);
    let len = row.len();
    if config.is_noop() || len == 0 || blurred_row.len() < len {
        return;
    }
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if len >= PARALLEL_ROW_BAND_MIN_PIXELS {
        row.par_chunks_mut(PARALLEL_ROW_BAND_CHUNK_PIXELS)
            .zip(blurred_row[..len].par_chunks(PARALLEL_ROW_BAND_CHUNK_PIXELS))
            .for_each(|(dst_band, blur_band)| {
                apply_physical_span_simd(dst_band, None, blur_band, config);
            });
        return;
    }
    apply_physical_span_simd(row, None, &blurred_row[..len], config);
}

/// Scalar single-pixel flux-conserving optical diffusion kernel (`core_lin = lin`, wide tap
/// weighted by [`DIFFUSION_WIDE_WEIGHT_RGB`], strictly `1:1` flat-field neutral).
#[must_use]
pub fn apply_optical_diffusion_pixel(
    color: [f32; 3],
    blurred: [f32; 3],
    amount: f32,
    is_raw_linear: bool,
) -> [f32; 3] {
    if !amount.is_finite() || amount <= LENS_OPTICS_EPSILON {
        return color;
    }
    let domain = TransferDomain::from_is_raw_linear(is_raw_linear);
    let lin = to_linear_pixel(color, domain);
    let wide_lin = to_linear_pixel(blurred, domain);
    let diff_clamped = amount.clamp(0.0, 1.0);
    let out_lin = apply_physical_diffusion_linear_scalar(lin, lin, wide_lin, diff_clamped);
    from_linear_pixel(out_lin, domain)
}

/// Scalar single-pixel twin of [`apply_diffusion_and_dehaze_row_simd`] for optical dehaze.
#[must_use]
pub fn apply_optical_dehaze_pixel(
    color: [f32; 3],
    blurred: [f32; 3],
    amount: f32,
    is_raw_linear: bool,
) -> [f32; 3] {
    if !amount.is_finite() || amount.abs() <= LENS_OPTICS_EPSILON {
        return color;
    }
    let domain = TransferDomain::from_is_raw_linear(is_raw_linear);
    let lin = to_linear_pixel(color, domain);
    let wide_lin = to_linear_pixel(blurred, domain);
    let dehaze_clamped = amount.clamp(MIN_DEHAZE_AMOUNT, MAX_DEHAZE_AMOUNT);
    let out_lin = apply_dehaze_linear_scalar(lin, wide_lin, dehaze_clamped);
    from_linear_pixel(out_lin, domain)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_BAND_PIXELS: usize = 8_197;
    const TEST_RAMP_MODULUS: usize = 257;
    const TEST_RAMP_DENOM: f32 = 256.0;
    const TEST_DIFFUSION_AMOUNT: f32 = 0.55;
    const TEST_PARITY_TOL: f32 = 1.0e-5;

    #[test]
    fn physical_two_scale_diffusion_and_dehaze_parallel_band_matches_scalar_reference() {
        let base: Vec<[f32; 3]> = (0..TEST_BAND_PIXELS)
            .map(|i| {
                let t =
                    f32::from(u16::try_from(i % TEST_RAMP_MODULUS).unwrap_or(0)) / TEST_RAMP_DENOM;
                [0.05 + 0.90 * t, 0.10 + 0.80 * t, 0.15 + 0.70 * t]
            })
            .collect();
        let core: Vec<[f32; 3]> = base
            .iter()
            .map(|c| {
                [
                    c[0] * 0.95 + 0.025,
                    c[1] * 0.95 + 0.025,
                    c[2] * 0.95 + 0.025,
                ]
            })
            .collect();
        let wide: Vec<[f32; 3]> = base
            .iter()
            .map(|c| {
                [
                    c[0] * 0.85 + 0.075,
                    c[1] * 0.85 + 0.075,
                    c[2] * 0.85 + 0.075,
                ]
            })
            .collect();
        for is_raw_linear in [false, true] {
            for dehaze in [-0.40_f32, 0.0, 0.75] {
                let mut got_2scale = base.clone();
                apply_physical_diffusion_and_dehaze_row_simd(
                    &mut got_2scale,
                    &core,
                    &wide,
                    TEST_DIFFUSION_AMOUNT,
                    dehaze,
                    is_raw_linear,
                );
                let mut got_single = base.clone();
                apply_diffusion_and_dehaze_row_simd(
                    &mut got_single,
                    &wide,
                    TEST_DIFFUSION_AMOUNT,
                    dehaze,
                    is_raw_linear,
                );
                let single_cfg = PhysicalFinishingConfig::from_amounts(
                    TEST_DIFFUSION_AMOUNT,
                    dehaze,
                    is_raw_linear,
                );
                for i in 0..TEST_BAND_PIXELS {
                    let expected_2scale = apply_physical_diffusion_and_dehaze_pixel(
                        base[i],
                        core[i],
                        wide[i],
                        TEST_DIFFUSION_AMOUNT,
                        dehaze,
                        is_raw_linear,
                    );
                    let expected_single =
                        apply_physical_pixel_impl(base[i], None, wide[i], single_cfg);
                    for c in 0..3 {
                        assert!(
                            (got_2scale[i][c] - expected_2scale[c]).abs() < TEST_PARITY_TOL,
                            "2-scale mismatch at i={i} ch={c} linear={is_raw_linear} dehaze={dehaze}: got={} exp={}",
                            got_2scale[i][c],
                            expected_2scale[c]
                        );
                        assert!(
                            (got_single[i][c] - expected_single[c]).abs() < TEST_PARITY_TOL,
                            "single-tap mismatch at i={i} ch={c} linear={is_raw_linear} dehaze={dehaze}: got={} exp={}",
                            got_single[i][c],
                            expected_single[c]
                        );
                    }
                }
            }
        }
    }
}
