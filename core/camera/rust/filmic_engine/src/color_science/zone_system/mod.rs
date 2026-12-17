//! Ansel Adams 11-Zone System and Hurter & Driffield (H&D) D-logE Characteristic Curve Engine.
//!
//! Provides calibrated sensitometric tone transfer functions:
//! - **Ansel Adams Zone System**: Calibrated 11-zone scale (Zones 0 through X) where each
//!   step represents 1 EV stop. Supports $N\pm$ development expansion ($N+1, N+2$) and
//!   contraction ($N-1, N-2$).
//! - **Hurter & Driffield (H&D) Characteristic Curves**: Straight-line development contrast $\gamma$,
//!   toe curvature (shadow threshold inertia), and shoulder rolloff (Dmax saturation).

use serde::{Deserialize, Serialize};
use wide::f32x8;

use crate::constants::SHADOW_LIFT_BLACK_ANCHOR_TAU;

/// Number of discrete zones in the Ansel Adams Zone System (Zone 0 through Zone X).
pub const ZONE_COUNT: usize = 11;

/// Nominal display-referred anchor luminance for Zones 0 through X.
pub const NOMINAL_ZONE_ANCHORS: [f32; ZONE_COUNT] = [
    0.000, // Zone 0: Pure Black (Dmax)
    0.030, // Zone I: Threshold of exposure
    0.065, // Zone II: First Shadow Detail
    0.130, // Zone III: Textured Shadow
    0.250, // Zone IV: Dark Foliage / Dark Skin
    0.500, // Zone V: 18% Middle Gray
    0.650, // Zone VI: Caucasian Skin / Light Stone
    0.790, // Zone VII: Textured Snow / Pale Skin
    0.890, // Zone VIII: Highlight Texture
    0.960, // Zone IX: Glaring Highlight
    1.000, // Zone X: Pure White (Dmin)
];

pub const HD_NEUTRAL_GAMMA: f32 = 1.0;
pub const GAMMA_EQUALITY_EPSILON: f32 = 1e-3;
pub const MIN_EFFECTIVE_GAMMA: f32 = 1e-4;
pub const HD_MIN_DENOM: f32 = 1e-4;
pub const HD_TOE_POWER_SCALE: f32 = 2.0;
pub const HD_SHOULDER_POWER_SCALE: f32 = 2.0;
pub const HD_MIDPOINT_CLAMP_MIN: f32 = 0.05;
pub const HD_MIDPOINT_CLAMP_MAX: f32 = 0.95;
pub const HD_GAMMA_CLAMP_MIN: f32 = 0.05;
pub const HD_GAMMA_CLAMP_MAX: f32 = 20.0;

/// Ansel Adams 11-Zone System exposure and density scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum AnselAdamsZone {
    /// Zone 0: Maximum Black (Dmax), untextured film base.
    #[default]
    Zone0 = 0,
    /// Zone I: Near Black, first threshold above Dmax.
    ZoneI = 1,
    /// Zone II: First Shadow Detail with faint texture.
    ZoneII = 2,
    /// Zone III: Full Textured Shadow (dark foliage, dark clothing).
    ZoneIII = 3,
    /// Zone IV: Dark Gray (average landscape shadow, dark skin in open shade).
    ZoneIV = 4,
    /// Zone V: 18% Middle Gray (Key Anchor).
    ZoneV = 5,
    /// Zone VI: Light Gray (average Caucasian skin in sun, bright stone).
    ZoneVI = 6,
    /// Zone VII: Textured Highlight (pale skin, textured snow in sun).
    ZoneVII = 7,
    /// Zone VIII: Delicate Highlight (crystal snow sparkle, white linen).
    ZoneVIII = 8,
    /// Zone IX: Near White, glaring highlight before pure paper.
    ZoneIX = 9,
    /// Zone X: Pure White (Dmin, clear specular highlight).
    ZoneX = 10,
}

impl AnselAdamsZone {
    /// Returns all canonical 11 zones (Zone 0 through Zone X).
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::Zone0,
            Self::ZoneI,
            Self::ZoneII,
            Self::ZoneIII,
            Self::ZoneIV,
            Self::ZoneV,
            Self::ZoneVI,
            Self::ZoneVII,
            Self::ZoneVIII,
            Self::ZoneIX,
            Self::ZoneX,
        ]
    }

    /// Zero-based integer index of the zone (0..=10).
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Reconstructs zone variant from integer index (0..=10).
    #[must_use]
    pub const fn from_index(index: usize) -> Self {
        match index {
            0 => Self::Zone0,
            1 => Self::ZoneI,
            2 => Self::ZoneII,
            3 => Self::ZoneIII,
            4 => Self::ZoneIV,
            5 => Self::ZoneV,
            6 => Self::ZoneVI,
            7 => Self::ZoneVII,
            8 => Self::ZoneVIII,
            9 => Self::ZoneIX,
            _ => Self::ZoneX,
        }
    }

    /// Classical Roman numeral designation string ("0", "I", "II", ..., "X").
    #[must_use]
    pub const fn roman_numeral(self) -> &'static str {
        match self {
            Self::Zone0 => "0",
            Self::ZoneI => "I",
            Self::ZoneII => "II",
            Self::ZoneIII => "III",
            Self::ZoneIV => "IV",
            Self::ZoneV => "V",
            Self::ZoneVI => "VI",
            Self::ZoneVII => "VII",
            Self::ZoneVIII => "VIII",
            Self::ZoneIX => "IX",
            Self::ZoneX => "X",
        }
    }

    /// Returns the nominal display-referred anchor luminance for this zone.
    #[must_use]
    pub const fn nominal_luma(self) -> f32 {
        NOMINAL_ZONE_ANCHORS[self as usize]
    }

    /// Resolves the zone category from a normalized display luminance `[0.0, 1.0]` using
    /// the midpoints between consecutive [`NOMINAL_ZONE_ANCHORS`].
    #[must_use]
    pub fn from_normalized_luma(luma: f32) -> Self {
        let l = luma.clamp(0.0, 1.0);
        for idx in 0..(ZONE_COUNT - 1) {
            let upper_boundary =
                f32::midpoint(NOMINAL_ZONE_ANCHORS[idx], NOMINAL_ZONE_ANCHORS[idx + 1]);
            if l < upper_boundary {
                return Self::from_index(idx);
            }
        }
        Self::ZoneX
    }

    /// Alias for [`Self::from_normalized_luma`].
    #[must_use]
    pub fn zone_for_luma(luma: f32) -> Self {
        Self::from_normalized_luma(luma)
    }
}

/// Applies Hurter & Driffield sensitometric curve to a scalar channel value.
#[must_use]
pub fn apply_hd_zone_curve_scalar(
    v: f32,
    gamma: f32,
    toe: f32,
    shoulder: f32,
    midpoint: f32,
) -> f32 {
    if !v.is_finite()
        || !gamma.is_finite()
        || !toe.is_finite()
        || !shoulder.is_finite()
        || !midpoint.is_finite()
    {
        return 0.0;
    }
    let mut x = v.clamp(0.0, 1.0);
    let m = midpoint.clamp(HD_MIDPOINT_CLAMP_MIN, HD_MIDPOINT_CLAMP_MAX);

    // 1. C^1-Continuous Zone System Toe (f'(m^-) == 1.0, strictly monotonic for all toe)
    if toe > 0.0 && x < m {
        let t = (x / m).clamp(0.0, 1.0);
        let one_minus_t = 1.0 - t;
        let denom = 1.0 + toe * HD_TOE_POWER_SCALE * one_minus_t * one_minus_t;
        x = m * (t / denom);
    } else if toe < 0.0 && x < m {
        let norm_shadow = 1.0 - x / m;
        let shadow_weight = norm_shadow * norm_shadow;
        x = crate::constants::clamp_ordered_f32(x - toe * shadow_weight * x, 0.0, m);
    }

    // 2. Smooth C^1 Compensating-Developer Zone Slope around Zone V anchor `m`:
    //    when push development (`gamma > 1.0`) combines with positive `shoulder > 0.0`, chemical
    //    developer exhaustion softly reduces upper-zone exponent `g_hi = g / (1 + k * eta)` while
    //    matching exact analytic slope `f'(m^+) = f'(m^-) = gamma` at Zone V.
    if (gamma - HD_NEUTRAL_GAMMA).abs() > GAMMA_EQUALITY_EPSILON && gamma > MIN_EFFECTIVE_GAMMA {
        let exh = if gamma > HD_NEUTRAL_GAMMA && shoulder > 0.0 {
            (gamma - HD_NEUTRAL_GAMMA) * shoulder
        } else {
            0.0
        };
        x = eval_exhaustion_zone_curve_scalar(x, m, gamma, exh);
    }

    // 3. C^1-Continuous Shoulder (f'(m^+) == 1.0, strictly monotonic for all shoulder)
    if shoulder > 0.0 && x >= m {
        let t = ((x - m) / (1.0 - m).max(HD_MIN_DENOM)).clamp(0.0, 1.0);
        let denom = 1.0 + shoulder * HD_SHOULDER_POWER_SCALE * t * t;
        x = m + (1.0 - m) * (1.0 - (1.0 - t) / denom);
    } else if shoulder < 0.0 && x >= m {
        let norm_high = (x - m) / (1.0 - m).max(HD_MIN_DENOM);
        let highlight_weight = norm_high * norm_high;
        x = crate::constants::clamp_ordered_f32(
            x + shoulder * highlight_weight * (1.0 - x),
            m,
            1.0,
        );
    }

    x.clamp(0.0, 1.0)
}

/// Chemical compensating-developer highlight exhaustion coupling constant (`g_hi = g / (1 + k*eta)`).
pub const HD_EXHAUSTION_COUPLING: f32 = 0.45;
const HD_EXHAUSTION_MAX: f32 = 8.0;

#[inline]
fn resolve_exhaustion_upper_exponents(mid: f32, gam: f32, exhaustion: f32) -> (f32, f32) {
    let eta = if exhaustion.is_finite() && exhaustion > 0.0 {
        exhaustion.min(HD_EXHAUSTION_MAX)
    } else {
        return (gam, gam);
    };
    let g_hi = (gam / (1.0 + HD_EXHAUSTION_COUPLING * eta)).max(HD_GAMMA_CLAMP_MIN);
    // Exact C^1 match: f_hi'(m^+) = (1 - m) * a_hi + m * g_hi == gam == f_lo'(m^-), with a_hi >= gam > 0.
    let a_hi = (gam - mid * g_hi) / (1.0 - mid).max(HD_MIN_DENOM);
    (a_hi, g_hi)
}

/// Evaluates the exact $C^1$ compensating-developer exhaustion Zone curve on `[0.0, 1.0]`:
/// - Strictly monotonically increasing with `f(0) = 0`, `f(m) = m`, `f(1) = 1`;
/// - Exact finite positive derivative `f'(m^-) == f'(m^+) == gamma` at Zone V anchor `m`;
/// - Reduces to the smooth $C^\infty$ rational log-odds Zone curve when `exhaustion <= 0.0`;
/// - Softly lowers Zone VII–IX highlight contrast exponent `g_hi = gamma / (1 + 0.45 * eta)`
///   when `exhaustion > 0.0` (modeling dilute two-bath developer depletion in dense highlights).
#[inline]
#[must_use]
pub fn eval_exhaustion_zone_curve_scalar(
    val: f32,
    midpoint: f32,
    gamma: f32,
    exhaustion: f32,
) -> f32 {
    if !val.is_finite() || !midpoint.is_finite() || !gamma.is_finite() {
        return 0.0;
    }
    let clamped = val.clamp(0.0, 1.0);
    let mid = midpoint.clamp(HD_MIDPOINT_CLAMP_MIN, HD_MIDPOINT_CLAMP_MAX);
    let gam = gamma.clamp(HD_GAMMA_CLAMP_MIN, HD_GAMMA_CLAMP_MAX);
    let has_exh = exhaustion.is_finite() && exhaustion > 0.0;
    if !has_exh && (gam - HD_NEUTRAL_GAMMA).abs() <= GAMMA_EQUALITY_EPSILON {
        return clamped;
    }
    if clamped <= 0.0 {
        return 0.0;
    }
    if clamped >= 1.0 {
        return 1.0;
    }
    let (exp_num, exp_den) = if has_exh && clamped > mid {
        resolve_exhaustion_upper_exponents(mid, gam, exhaustion)
    } else {
        (gam, gam)
    };
    let num_term = mid * (clamped / mid).powf(exp_num);
    let den_term = (1.0 - mid) * ((1.0 - clamped) / (1.0 - mid)).powf(exp_den);
    (num_term / (num_term + den_term).max(HD_MIN_DENOM)).clamp(0.0, 1.0)
}

/// Evaluates [`eval_exhaustion_zone_curve_scalar`] across 8 `f32` lanes (`wide::f32x8`).
#[inline]
#[must_use]
pub fn eval_exhaustion_zone_curve_simd(
    val: f32x8,
    midpoint: f32,
    gamma: f32,
    exhaustion: f32,
) -> f32x8 {
    const LOG_FLOOR: f32 = 1.0e-20;
    let clamped = val.max(f32x8::ZERO).min(f32x8::ONE);
    let mid = midpoint.clamp(HD_MIDPOINT_CLAMP_MIN, HD_MIDPOINT_CLAMP_MAX);
    let gam = gamma.clamp(HD_GAMMA_CLAMP_MIN, HD_GAMMA_CLAMP_MAX);
    let has_exh = exhaustion.is_finite() && exhaustion > 0.0;
    if !has_exh && (gam - HD_NEUTRAL_GAMMA).abs() <= GAMMA_EQUALITY_EPSILON {
        return clamped;
    }
    let (a_hi, g_hi) = resolve_exhaustion_upper_exponents(mid, gam, exhaustion);
    let mid_v = f32x8::splat(mid);
    let comp_mid_v = f32x8::splat(1.0 - mid);
    let gam_v = f32x8::splat(gam);
    let upper = clamped.simd_gt(mid_v);
    let exp_num = upper.bitselect(f32x8::splat(a_hi), gam_v);
    let exp_den = upper.bitselect(f32x8::splat(g_hi), gam_v);
    let floor_v = f32x8::splat(LOG_FLOOR);
    let num_term = mid_v * ((clamped / mid_v).max(floor_v).ln() * exp_num).exp();
    let den_term =
        comp_mid_v * (((f32x8::ONE - clamped) / comp_mid_v).max(floor_v).ln() * exp_den).exp();
    let interior = (num_term / (num_term + den_term).max(f32x8::splat(HD_MIN_DENOM)))
        .max(f32x8::ZERO)
        .min(f32x8::ONE);
    let zero_clamped = clamped
        .simd_gt(f32x8::ZERO)
        .bitselect(interior, f32x8::ZERO);
    clamped
        .simd_lt(f32x8::ONE)
        .bitselect(zero_clamped, f32x8::ONE)
}

/// Evaluates a smooth black-anchored shadow lift (`0.0 -> 0.0`, `1.0 -> 1.0`), lifting Zone I–III
/// shadow detail via `x + s * (x / (x + tau_0)) * (1 - x)^2` (`s >= 0`) without washing out Dmax black.
#[inline]
#[must_use]
pub fn apply_black_anchored_shadow_lift_scalar(x: f32, shadow_lift: f32) -> f32 {
    let s = shadow_lift.clamp(-1.0, 1.0);
    if s.abs() <= 1.0e-6 {
        return x;
    }
    let xc = x.clamp(0.0, 1.0);
    let one_m_x = 1.0 - xc;
    let weight = one_m_x * one_m_x;
    if s >= 0.0 {
        x + s * (xc / (xc + SHADOW_LIFT_BLACK_ANCHOR_TAU)) * weight
    } else {
        x + s * xc * weight
    }
}

/// Evaluates [`apply_black_anchored_shadow_lift_scalar`] across 8 `f32` lanes (`wide::f32x8`).
#[inline]
#[must_use]
pub fn apply_black_anchored_shadow_lift_simd(x: f32x8, shadow_lift: f32) -> f32x8 {
    let s = shadow_lift.clamp(-1.0, 1.0);
    if s.abs() <= 1.0e-6 {
        return x;
    }
    let xc = x.max(f32x8::ZERO).min(f32x8::ONE);
    let one_m_x = f32x8::ONE - xc;
    let weight = one_m_x * one_m_x;
    let s_v = f32x8::splat(s);
    if s >= 0.0 {
        x + s_v * (xc / (xc + f32x8::splat(SHADOW_LIFT_BLACK_ANCHOR_TAU))) * weight
    } else {
        x + s_v * xc * weight
    }
}

/// Applies Hurter & Driffield sensitometric curve to an RGB triple.
#[must_use]
pub fn apply_hd_zone_curve_rgb(
    rgb: [f32; 3],
    gamma: f32,
    toe: f32,
    shoulder: f32,
    midpoint: f32,
) -> [f32; 3] {
    rgb.map(|ch| apply_hd_zone_curve_scalar(ch, gamma, toe, shoulder, midpoint))
}

#[cfg(test)]
mod tests;
