//! Scalar, 3-channel RGB, and `wide::f32x8` SIMD tone transfer functions mirroring
//! `shaders/include/agx_tonemap.tmpl.wgsl`, `shaders/include/gamut_map_yrg.tmpl.wgsl`,
//! `shaders/include/color_science.tmpl.wgsl`, and `film_grade_image.tmpl.wgsl`.

use wide::f32x8;

pub use crate::color_science::{
    toning::{DarkroomToner, apply_chemical_darkroom_toner_cpu as apply_chemical_toning_scalar},
    zone_system::{
        AnselAdamsZone, HD_EXHAUSTION_COUPLING, apply_black_anchored_shadow_lift_scalar,
        apply_black_anchored_shadow_lift_simd, apply_hd_zone_curve_rgb, apply_hd_zone_curve_scalar,
        eval_exhaustion_zone_curve_scalar, eval_exhaustion_zone_curve_simd,
    },
};
use crate::{
    constants::{
        ACES_FIT_COEFFICIENTS, AGX_DEFAULT_MAX_EV_REL, AGX_DEFAULT_MIN_EV_REL,
        AGX_DEFAULT_SHOULDER_POWER, AGX_DEFAULT_SLOPE, AGX_DEFAULT_TOE_POWER, AGX_PIVOT_DISPLAY,
        AGX_PIVOT_LINEAR, CCD_HIGHLIGHT_KNEE_START, CCD_HIGHLIGHT_KNEE_STRENGTH, CONTRAST_EPSILON,
        HDR_CONTRAST_SCALE, HIGHLIGHT_ROLLOFF_START, LUMA_B, LUMA_G, LUMA_R, REC2020_LUMA_B,
        REC2020_LUMA_G, REC2020_LUMA_R, RGB_CHANNELS, S_CURVE_EPSILON, S_CURVE_MIN_DENOM,
        S_CURVE_NEUTRAL_MIDPOINT, S_CURVE_POW_FLOOR, SIGMOID_DEFAULT_CONTRAST,
        SIGMOID_PIVOT_DISPLAY, TONEMAP_MODE_ACES, TONEMAP_MODE_REINHARD, TONEMAP_MODE_SIGMOID,
        VIGNETTE_COS4_K1, VIGNETTE_COS4_K2,
    },
    recipe::FilmRecipe,
};

/// Number of binary-search iterations used by [`agx_inverse_tonemap_scalar`].
const AGX_INVERSE_BISECTION_STEPS: u32 = 20;
/// Shadow knee below which `contrast < 1.0` smoothly blends toward a black-anchored curve.
pub const CONTRAST_BLACK_ANCHOR_KNEE: f32 = 0.25;
/// Highlight knee above which `contrast < 1.0` smoothly blends toward a white-anchored curve (`1.0 -> 1.0`).
pub const CONTRAST_WHITE_ANCHOR_KNEE: f32 = 0.25;

/// Extended luminance-preserving Reinhard white point (`L_w = 4.0` linear = `+2 EV` above diffuse
/// white, mapping `L_w -> 1.0` monotonically while preserving RGB hue ratios).
pub const REINHARD_EXTENDED_WHITE_POINT: f32 = 4.0;
/// Precomputed inverse squared white point `1 / L_w^2` for extended luminance Reinhard.
pub const REINHARD_INV_WHITE_POINT_SQ: f32 =
    1.0 / (REINHARD_EXTENDED_WHITE_POINT * REINHARD_EXTENDED_WHITE_POINT);
const REINHARD_LUMA_EPS: f32 = 1.0e-7;

const AGX_WORK_GAMMA: f32 = 2.2;
const AGX_INV_WORK_GAMMA: f32 = 1.0 / 2.2;
const AGX_RGB_ROLLOFF_START: f32 = 0.72;
const AGX_RGB_ROLLOFF_FULL: f32 = 1.28;
const HIGHLIGHT_GAMUT_DESAT_SLOPE: f32 = 0.5;
const AGX_MIN_LOG_INPUT: f32 = 1.0e-12;
const AGX_SHOULDER_ATTEN_STRENGTH: f32 = 0.55;
const AGX_SHOULDER_ATTEN_LO: f32 = 0.62;
const AGX_SHOULDER_ATTEN_HI: f32 = 0.96;
const AGX_OKLAB_ALIGN_LO: f32 = 0.18;
const AGX_OKLAB_ALIGN_HI: f32 = 0.85;
const OPPONENT_RESCUE_PEAK_FLOOR_SCALE: f32 = 0.05;
const OPPONENT_RESCUE_MARGIN: f32 = 1.02;
const OPPONENT_RESCUE_EPS: f32 = 1.0e-10;
const SIGMOID_CHROMA_EPS: f32 = 1.0e-7;
const SIGMOID_DESAT_LINEAR: f32 = 0.40;
const SIGMOID_DESAT_QUAD: f32 = 1.00;
const SIGMOID_DESAT_MAX_PEAK: f32 = 1.0e8;
const SIMD_LANES: usize = 8;

/// Troy Sobotka `AgX` Inset matrix for sRGB / Rec.709 (row-major, exact unit row sums `1.0000000`).
pub const AGX_INSET_MATRIX: [[f32; 3]; 3] = [
    [0.842_364_2, 0.078_422_9, 0.079_212_9],
    [0.042_329_8, 0.878_501_1, 0.079_169_1],
    [0.042_377_7, 0.078_437_3, 0.879_185],
];

/// Exact inverse Sobotka `AgX` Outset matrix for sRGB / Rec.709 (row-major, exact unit row sums `1.0000000`).
pub const AGX_OUTSET_MATRIX: [[f32; 3]; 3] = [
    [1.197_042_2, -0.098_000_5, -0.099_041_7],
    [-0.052_905_5, 1.151_864, -0.098_958_6],
    [-0.052_980_5, -0.098_023_0, 1.151_003_5],
];

/// Clean-room ITU-R BT.2020 (`D65`) `AgX` Inset matrix derived from BT.2020 primaries
/// `R=(0.708, 0.292)`, `G=(0.170, 0.797)`, `B=(0.131, 0.046)`, `D65=(0.3127, 0.3290)` with
/// radial insets `(0.22, 0.16, 0.20)` and Abney-compensating outer rotations `(-2.5°, +1.5°, +2.5°)`.
/// Exact unit row sums (`1.0000000`) preserve `D65` neutrals identically.
pub const AGX_REC2020_INSET_MATRIX: [[f32; 3]; 3] = [
    [0.880_466_4, 0.061_631_9, 0.057_901_7],
    [0.082_662_8, 0.812_883_4, 0.104_453_8],
    [0.050_542_0, 0.033_963_0, 0.915_495],
];

/// Exact analytical inverse ITU-R BT.2020 (`D65`) `AgX` Outset matrix (`M_inset^-1`, exact unit
/// row sums `1.0000000`).
pub const AGX_REC2020_OUTSET_MATRIX: [[f32; 3]; 3] = [
    [1.147_294_4, -0.084_357_0, -0.062_937_4],
    [-0.109_050_3, 1.244_099_3, -0.135_049],
    [-0.059_293_5, -0.041_496_4, 1.100_789_9],
];

/// Parametric exposure headroom and hyperbolic-power toe/shoulder parameters for `AgX`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AgxCurveParams {
    pub min_ev_rel: f32,
    pub max_ev_rel: f32,
    pub slope: f32,
    pub toe_power: f32,
    pub shoulder_power: f32,
    pub pivot_linear: f32,
    pub pivot_display: f32,
}

impl AgxCurveParams {
    /// Canonical parametric hyperbolic-power `AgX` curve centered at `0.18 -> 0.50`.
    pub const DEFAULT: Self = Self {
        min_ev_rel: AGX_DEFAULT_MIN_EV_REL,
        max_ev_rel: AGX_DEFAULT_MAX_EV_REL,
        slope: AGX_DEFAULT_SLOPE,
        toe_power: AGX_DEFAULT_TOE_POWER,
        shoulder_power: AGX_DEFAULT_SHOULDER_POWER,
        pivot_linear: AGX_PIVOT_LINEAR,
        pivot_display: AGX_PIVOT_DISPLAY,
    };
}

impl Default for AgxCurveParams {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Parametric generalized log-logistic curve parameters for `Sigmoid` (`tonemap_mode == 3`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SigmoidCurveParams {
    pub contrast: f32,
    pub pivot_linear: f32,
    pub pivot_display: f32,
}

impl SigmoidCurveParams {
    /// Canonical energy-conserving filmic `Sigmoid` configuration (`c = 1.45`, `0.18 -> 0.48`).
    pub const DEFAULT: Self = Self {
        contrast: SIGMOID_DEFAULT_CONTRAST,
        pivot_linear: AGX_PIVOT_LINEAR,
        pivot_display: SIGMOID_PIVOT_DISPLAY,
    };
}

impl Default for SigmoidCurveParams {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[inline]
fn mat3_mul_rgb(m: &[[f32; 3]; 3], c: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * c[0] + m[0][1] * c[1] + m[0][2] * c[2],
        m[1][0] * c[0] + m[1][1] * c[1] + m[1][2] * c[2],
        m[2][0] * c[0] + m[2][1] * c[1] + m[2][2] * c[2],
    ]
}

#[inline]
fn agx_display_shoulder_curve(t: f32, max_display: f32) -> f32 {
    t * (1.0 - (1.0 - max_display) * t * t * t)
}

#[inline]
fn bisect_monotonic(mut lo: f32, mut hi: f32, target: f32, eval: impl Fn(f32) -> f32) -> f32 {
    for _ in 0..AGX_INVERSE_BISECTION_STEPS {
        let mid = f32::midpoint(lo, hi);
        if eval(mid) < target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    f32::midpoint(lo, hi)
}

/// Softly rescues out-of-gamut negative RGB excursions (`min(R, G, B) < 0`) along the
/// constant-luminance opponent ray toward positive luminance `Y` before `log2` encoding,
/// leaving all non-negative in-gamut colors (`min >= 0`) strictly untouched.
#[inline]
#[must_use]
pub fn rescue_opponent_negative_luma_rgb(
    rgb: [f32; RGB_CHANNELS],
    luma_weights: [f32; RGB_CHANNELS],
) -> [f32; RGB_CHANNELS] {
    let clean = rgb.map(|v| if v.is_finite() { v } else { 0.0 });
    let min_ch = clean[0].min(clean[1]).min(clean[2]);
    if min_ch >= 0.0 {
        return clean;
    }
    let peak = clean[0].max(clean[1]).max(clean[2]);
    let y_raw =
        luma_weights[0] * clean[0] + luma_weights[1] * clean[1] + luma_weights[2] * clean[2];
    if peak <= OPPONENT_RESCUE_EPS && y_raw <= OPPONENT_RESCUE_EPS {
        return [0.0, 0.0, 0.0];
    }
    let y_pos = y_raw.max((peak * OPPONENT_RESCUE_PEAK_FLOOR_SCALE).max(OPPONENT_RESCUE_EPS));
    let neg_ex = -min_ch;
    let alpha = y_pos / (y_pos + OPPONENT_RESCUE_MARGIN * neg_ex);
    clean.map(|ch| (y_pos + (ch - y_pos) * alpha).max(0.0))
}

/// Evaluates parametric hyperbolic-power `AgX` on a single scene-linear channel.
#[inline]
#[must_use]
pub fn agx_tonemap_scalar_with_params(linear: f32, params: AgxCurveParams) -> f32 {
    if !linear.is_finite() || linear <= 0.0 {
        return 0.0;
    }
    let min_ev = params.min_ev_rel.min(-0.5);
    let max_ev = params.max_ev_rel.max(1.0);
    let ev_span = (max_ev - min_ev).max(1.0);
    let pivot_ev = params.pivot_linear.max(AGX_MIN_LOG_INPUT).log2();
    let ev_rel = linear.max(AGX_MIN_LOG_INPUT).log2() - pivot_ev;
    if ev_rel <= min_ev {
        return 0.0;
    }
    let u = (ev_rel - min_ev) / ev_span;
    let xp = -min_ev / ev_span;
    let yp = params.pivot_display.clamp(0.1, 0.9);
    let slope = params.slope.max(0.5);
    if u < xp {
        let pt = params.toe_power.max(1.05);
        let sx = (slope * xp).max(yp + 1.0e-3);
        let scale_denom = (1.0 - (yp / sx).powf(pt)).max(1.0e-6).powf(1.0 / pt);
        let at = yp / scale_denom;
        let z = slope * (xp - u);
        let curved = z / (1.0 + (z / at).powf(pt)).powf(1.0 / pt);
        (yp - curved).clamp(0.0, 1.0)
    } else {
        let ps = params.shoulder_power.max(1.05);
        let asymp = 1.0 - yp;
        let z = slope * (u - xp);
        let curved = z / (1.0 + (z / asymp).powf(ps)).powf(1.0 / ps);
        (yp + curved).clamp(0.0, 1.0)
    }
}

/// `AgX` default-contrast parametric hyperbolic-power tonemap of one scene-linear channel.
#[inline]
#[must_use]
pub fn agx_tonemap_scalar(linear: f32) -> f32 {
    agx_tonemap_scalar_with_params(linear, AgxCurveParams::DEFAULT)
}

/// Evaluates [`agx_tonemap_scalar`] across 8 `f32` lanes (`wide::f32x8`).
#[inline]
#[must_use]
pub fn agx_tonemap_simd(linear: f32x8) -> f32x8 {
    let p = AgxCurveParams::DEFAULT;
    let ev_span = p.max_ev_rel - p.min_ev_rel;
    let xp = -p.min_ev_rel / ev_span;
    let yp = p.pivot_display;
    let pt = p.toe_power;
    let ps = p.shoulder_power;
    let at = yp
        / (1.0 - (yp / (p.slope * xp)).powf(pt))
            .max(1.0e-6)
            .powf(1.0 / pt);
    let asymp = 1.0 - yp;
    let inv_ln2 = 1.0 / std::f32::consts::LN_2;
    let pivot_ev = p.pivot_linear.log2();

    let clean = linear.max(f32x8::ZERO);
    let ev_rel = clean.max(f32x8::splat(AGX_MIN_LOG_INPUT)).ln() * f32x8::splat(inv_ln2)
        - f32x8::splat(pivot_ev);
    let u = (ev_rel - f32x8::splat(p.min_ev_rel)) * f32x8::splat(1.0 / ev_span);

    let z_toe = (f32x8::splat(xp) - u).max(f32x8::splat(1.0e-12)) * f32x8::splat(p.slope);
    let ratio_t = ((z_toe * f32x8::splat(1.0 / at)).ln() * f32x8::splat(pt)).exp();
    let denom_t = ((f32x8::ONE + ratio_t).ln() * f32x8::splat(1.0 / pt)).exp();
    let val_toe = (f32x8::splat(yp) - z_toe / denom_t)
        .max(f32x8::ZERO)
        .min(f32x8::ONE);

    let z_sh = (u - f32x8::splat(xp)).max(f32x8::splat(1.0e-12)) * f32x8::splat(p.slope);
    let ratio_s = ((z_sh * f32x8::splat(1.0 / asymp)).ln() * f32x8::splat(ps)).exp();
    let denom_s = ((f32x8::ONE + ratio_s).ln() * f32x8::splat(1.0 / ps)).exp();
    let val_sh = (f32x8::splat(yp) + z_sh / denom_s)
        .max(f32x8::ZERO)
        .min(f32x8::ONE);

    let curved = u.simd_lt(f32x8::splat(xp)).bitselect(val_toe, val_sh);
    let above_min = ev_rel
        .simd_gt(f32x8::splat(p.min_ev_rel))
        .bitselect(curved, f32x8::ZERO);
    clean.simd_gt(f32x8::ZERO).bitselect(above_min, f32x8::ZERO)
}

/// 3-channel Sobotka `AgX` Inset + opponent negative-luma rescue + parametric hyperbolic-power
/// sigmoid + Outset tonemap matching `agx_tonemap_with_inset` in `agx_tonemap.tmpl.wgsl`.
#[must_use]
pub fn agx_tonemap_with_inset_rgb(linear_rgb: [f32; 3], inset_strength: f32) -> [f32; 3] {
    let pos = rescue_opponent_negative_luma_rgb(linear_rgb, [LUMA_R, LUMA_G, LUMA_B]);
    let s = inset_strength.clamp(0.0, 1.0);
    if s <= 1e-5 {
        return pos.map(agx_tonemap_scalar);
    }
    let peak_in = pos[0].max(pos[1]).max(pos[2]);
    let min_in = pos[0].min(pos[1]).min(pos[2]);
    if peak_in - min_in <= 1e-7 {
        return pos.map(agx_tonemap_scalar);
    }

    let inset = mat3_mul_rgb(&AGX_INSET_MATRIX, pos);
    let c_inset = std::array::from_fn(|i| pos[i] + (inset[i] - pos[i]) * s);
    let curved = c_inset.map(agx_tonemap_scalar);
    let lin_curved = curved.map(|v| v.max(0.0).powf(AGX_WORK_GAMMA));

    let peak_d = curved[0].max(curved[1]).max(curved[2]);
    let shoulder_atten = 1.0 - 0.55 * smoothstep_scalar(0.62, 0.96, peak_d);
    let outset_raw = mat3_mul_rgb(&AGX_OUTSET_MATRIX, lin_curved);
    let out_blend = s * shoulder_atten;
    let mut outset_lin: [f32; 3] = std::array::from_fn(|i| {
        (lin_curved[i] + (outset_raw[i] - lin_curved[i]) * out_blend).max(0.0)
    });
    let max_out = outset_lin[0].max(outset_lin[1]).max(outset_lin[2]);
    if max_out > 1.0 {
        let y_out =
            (LUMA_R * outset_lin[0] + LUMA_G * outset_lin[1] + LUMA_B * outset_lin[2]).min(1.0);
        let inv_max = 1.0 / max_out;
        outset_lin = outset_lin.map(|v| y_out + (v - y_out) * inv_max);
    }
    let outset_srgb = outset_lin.map(|v| v.max(0.0).powf(AGX_INV_WORK_GAMMA).clamp(0.0, 1.0));

    let ref_srgb = pos.map(|v| {
        crate::cpu_reference::oklch_science::linear_channel_to_srgb_oklab(v / peak_in.max(1e-6))
    });
    let lab_ref = crate::cpu_reference::oklch_science::srgb_to_oklab_cpu(ref_srgb);
    let lab_out = crate::cpu_reference::oklch_science::srgb_to_oklab_cpu(outset_srgb);
    let c_ref = lab_ref[1].hypot(lab_ref[2]);
    let c_out = lab_out[1].hypot(lab_out[2]);
    if c_ref > 1e-5 && c_out > 1e-5 {
        let dir_ref = [lab_ref[1] / c_ref, lab_ref[2] / c_ref];
        let dir_out = [lab_out[1] / c_out, lab_out[2] / c_out];
        let align_w = s * smoothstep_scalar(0.18, 0.85, peak_in);
        let bx = dir_out[0] + (dir_ref[0] - dir_out[0]) * align_w;
        let by = dir_out[1] + (dir_ref[1] - dir_out[1]) * align_w;
        let blen = bx.hypot(by).max(1e-6);
        return crate::cpu_reference::oklch_science::gamut_safe_oklab_to_srgb_cpu([
            lab_out[0],
            (bx / blen) * c_out,
            (by / blen) * c_out,
        ]);
    }
    outset_srgb
}

/// Evaluates generalized log-logistic `Sigmoid` on a scalar channel (`tonemap_mode == 3`).
#[inline]
#[must_use]
pub fn sigmoid_tonemap_scalar_with_params(linear: f32, params: SigmoidCurveParams) -> f32 {
    if !linear.is_finite() || linear <= 0.0 {
        return 0.0;
    }
    let c = params.contrast.clamp(0.3, 4.0);
    let yp = params.pivot_display.clamp(0.1, 0.9);
    let k = (1.0 - yp) / yp;
    let xc = linear.powf(c);
    let pc = params.pivot_linear.max(1.0e-6).powf(c);
    (xc / (xc + k * pc)).clamp(0.0, 1.0)
}

/// Default scalar `Sigmoid` view transform (`tonemap_mode == 3`).
#[inline]
#[must_use]
pub fn sigmoid_tonemap_scalar(linear: f32) -> f32 {
    sigmoid_tonemap_scalar_with_params(linear, SigmoidCurveParams::DEFAULT)
}

/// Fold-free, exact middle-channel HSV hue-preserving `Sigmoid` 3-channel view transform
/// (`tonemap_mode == 3`), parameterized by working-space `luma_weights`.
///
/// Smoothly attenuates chroma toward the compressed peak (`p_max`) via the `C^∞` rational
/// path-to-white envelope `1 / (1 + a*c_max + b*c_max^2)`, yielding `0` negative-Jacobian folds
/// across the full `ACEScct` cube while holding HSV hue drift strictly at `0.0°`.
#[inline]
#[must_use]
pub fn sigmoid_tonemap_with_luma_rgb(
    linear_rgb: [f32; RGB_CHANNELS],
    _luma_weights: [f32; RGB_CHANNELS],
    params: SigmoidCurveParams,
) -> [f32; RGB_CHANNELS] {
    let c = linear_rgb.map(|v| if v.is_finite() { v.max(0.0) } else { 0.0 });
    let p = c.map(|ch| sigmoid_tonemap_scalar_with_params(ch, params));
    let c_max = c[0].max(c[1]).max(c[2]);
    let c_min = c[0].min(c[1]).min(c[2]);
    let span = c_max - c_min;
    if span <= SIGMOID_CHROMA_EPS {
        return p;
    }
    let p_max = p[0].max(p[1]).max(p[2]);
    if c_max > SIGMOID_DESAT_MAX_PEAK {
        return [p_max; RGB_CHANNELS];
    }
    let p_min = p[0].min(p[1]).min(p[2]);
    let atten = 1.0 / (1.0 + SIGMOID_DESAT_LINEAR * c_max + SIGMOID_DESAT_QUAD * c_max * c_max);
    let chroma_scale = ((p_max - p_min) / span) * atten;
    std::array::from_fn(|i| (p_max - (c_max - c[i]) * chroma_scale).clamp(0.0, 1.0))
}

/// 3-channel energy-conserving hue-preserving `Sigmoid` tonemap (`sRGB` / `Rec.709` luma).
#[inline]
#[must_use]
pub fn sigmoid_tonemap_rgb(linear_rgb: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
    sigmoid_tonemap_with_luma_rgb(
        linear_rgb,
        [LUMA_R, LUMA_G, LUMA_B],
        SigmoidCurveParams::DEFAULT,
    )
}

/// Evaluates [`sigmoid_tonemap_with_luma_rgb`] across 8 RGB pixels simultaneously using `wide::f32x8`.
#[inline]
#[must_use]
pub fn sigmoid_tonemap_block_simd(
    block: &[[f32; RGB_CHANNELS]; SIMD_LANES],
    _luma_weights: [f32; RGB_CHANNELS],
) -> [[f32; RGB_CHANNELS]; SIMD_LANES] {
    let params = SigmoidCurveParams::DEFAULT;
    let c_exp = f32x8::splat(params.contrast);
    let k_pc = f32x8::splat(
        ((1.0 - params.pivot_display) / params.pivot_display)
            * params.pivot_linear.powf(params.contrast),
    );
    let eval_sig = |x: f32x8| -> f32x8 {
        let pos = x.max(f32x8::splat(1.0e-20));
        let xc = (pos.ln() * c_exp).exp();
        let raw = (xc / (xc + k_pc)).max(f32x8::ZERO).min(f32x8::ONE);
        x.simd_gt(f32x8::ZERO).bitselect(raw, f32x8::ZERO)
    };

    let sanitized: [[f32; RGB_CHANNELS]; SIMD_LANES] =
        std::array::from_fn(|i| block[i].map(|v| if v.is_finite() { v.max(0.0) } else { 0.0 }));
    let cr = f32x8::from(sanitized.map(|px| px[0]));
    let cg = f32x8::from(sanitized.map(|px| px[1]));
    let cb = f32x8::from(sanitized.map(|px| px[2]));
    let pr = eval_sig(cr);
    let pg = eval_sig(cg);
    let pb = eval_sig(cb);

    let c_max = cr.max(cg).max(cb);
    let c_min = cr.min(cg).min(cb);
    let raw_span = c_max - c_min;
    let safe_span = raw_span.max(f32x8::splat(SIGMOID_CHROMA_EPS));
    let p_max = pr.max(pg).max(pb);
    let p_min = pr.min(pg).min(pb);
    let safe_c_max = c_max.min(f32x8::splat(SIGMOID_DESAT_MAX_PEAK));
    let atten_raw = f32x8::ONE
        / (f32x8::ONE
            + f32x8::splat(SIGMOID_DESAT_LINEAR) * safe_c_max
            + f32x8::splat(SIGMOID_DESAT_QUAD) * safe_c_max * safe_c_max);
    let atten = c_max
        .simd_gt(f32x8::splat(SIGMOID_DESAT_MAX_PEAK))
        .bitselect(f32x8::ZERO, atten_raw);
    let chroma_scale = ((p_max - p_min) / safe_span) * atten;

    let qr = (p_max - (c_max - cr) * chroma_scale)
        .max(f32x8::ZERO)
        .min(f32x8::ONE);
    let qg = (p_max - (c_max - cg) * chroma_scale)
        .max(f32x8::ZERO)
        .min(f32x8::ONE);
    let qb = (p_max - (c_max - cb) * chroma_scale)
        .max(f32x8::ZERO)
        .min(f32x8::ONE);

    let is_chroma = raw_span.simd_gt(f32x8::splat(SIGMOID_CHROMA_EPS));
    let or = is_chroma.bitselect(qr, pr).to_array();
    let og = is_chroma.bitselect(qg, pg).to_array();
    let ob = is_chroma.bitselect(qb, pb).to_array();
    std::array::from_fn(|lane| [or[lane], og[lane], ob[lane]])
}

/// Gentle highlight-only (`> 0.72`) `AgX` inset + gamut compression for display-referred (`is_raw == 0`) RGB inputs.
#[must_use]
pub fn apply_highlight_gamut_compression_agx_rgb(c: [f32; 3], inset_strength: f32) -> [f32; 3] {
    let pos = rescue_opponent_negative_luma_rgb(c, [LUMA_R, LUMA_G, LUMA_B]);
    let peak = pos[0].max(pos[1]).max(pos[2]);
    if peak <= AGX_RGB_ROLLOFF_START {
        return pos;
    }
    let s = inset_strength.clamp(0.0, 1.0);
    let hi_t = smoothstep_scalar(AGX_RGB_ROLLOFF_START, AGX_RGB_ROLLOFF_FULL, peak) * s * 0.45;
    let inset = mat3_mul_rgb(&AGX_INSET_MATRIX, pos);
    let inset_pos: [f32; 3] = std::array::from_fn(|i| pos[i] + (inset[i] - pos[i]) * hi_t);
    let adj_peak = inset_pos[0].max(inset_pos[1]).max(inset_pos[2]);
    if adj_peak <= 1.0 {
        return inset_pos;
    }
    let excess = adj_peak - 1.0;
    let desat_t = excess / (HIGHLIGHT_GAMUT_DESAT_SLOPE + excess);
    inset_pos.map(|v| {
        let ratio = v / adj_peak;
        ratio + (1.0 - ratio) * desat_t
    })
}

/// Smoothly maps a perceptual `[0.0, 1.0]` scene value into a scene-linear `[0.0, 1.0]` sensor
/// reflectance such that [`agx_tonemap_scalar`] reproduces natural shadow density, midtone
/// placement, and unclipped specular separation across `[0.0, 1.0]`.
#[must_use]
pub fn agx_inverse_tonemap_scalar(perceptual: f32) -> f32 {
    let t = perceptual.clamp(0.0, 1.0);
    if t <= 0.0 {
        return 0.0;
    }
    let max_display = agx_tonemap_scalar(1.0);
    let target_display = agx_display_shoulder_curve(t, max_display);
    bisect_monotonic(0.0, 1.0, target_display, agx_tonemap_scalar).clamp(0.0, 1.0)
}

/// Maps a scene-linear `[0.0, 1.0]` channel value to a display-referred `[0.0, 1.0]` preview value
/// using [`agx_tonemap_scalar`] with exact cubic highlight shoulder inversion.
#[must_use]
pub fn agx_display_from_linear_scalar(linear: f32) -> f32 {
    let l = linear.clamp(0.0, 1.0);
    if l <= 0.0 {
        return 0.0;
    }
    let max_display = agx_tonemap_scalar(1.0);
    let d = crate::constants::clamp_ordered_f32(agx_tonemap_scalar(l), 0.0, max_display);
    bisect_monotonic(0.0, 1.0, d, |mid| {
        agx_display_shoulder_curve(mid, max_display)
    })
}

/// ACES filmic fit of one scene-linear channel (`aces_tonemap`), clamped to `[0, 1]`.
#[must_use]
pub fn aces_tonemap_scalar(linear: f32) -> f32 {
    let [
        numerator_slope,
        numerator_offset,
        denominator_slope,
        denominator_offset,
        denominator_bias,
    ] = ACES_FIT_COEFFICIENTS;
    let x = linear.max(0.0);
    let numerator = x * (numerator_slope * x + numerator_offset);
    let denominator = x * (denominator_slope * x + denominator_offset) + denominator_bias;
    (numerator / denominator).clamp(0.0, 1.0)
}

/// Channel peak above which [`reinhard_tonemap_with_luma_rgb`] normalizes by peak before
/// evaluating the `L_out = 1.0` high-luminance limit so `dot(pos, luma_weights)` cannot overflow
/// and `1.0 / luma_in` cannot underflow into subnormal FTZ blackout.
const REINHARD_HUGE_SCALE_THRESHOLD: f32 = 1.0e18;
/// Exact power-of-two downscale (`2^-16`) matching `agx_tonemap.tmpl.wgsl` before dividing by
/// `peak > 1e18` so reciprocal division stays `>= 1.92e-34 >> f32::MIN_POSITIVE`.
const REINHARD_HUGE_PRESCALE: f32 = 1.0 / 65_536.0;

#[inline]
fn reinhard_sanitize_pos_channel(value: f32) -> f32 {
    if value.is_nan() || value <= 0.0 {
        0.0
    } else {
        value
    }
}

/// Extended Reinhard luminance curve (`L * (1 + L / L_w^2) / (1 + L)` clamped to `[0, 1]`)
/// with white point [`REINHARD_EXTENDED_WHITE_POINT`] (`4.0` linear = `+2 EV` above diffuse white).
/// Maps `NaN` / `<= 0.0` (including `-Inf`) to `0.0` and `>= L_w` (including `+Inf` and huge
/// finite floats) to `1.0` without intermediate `L^2` overflow.
#[inline]
#[must_use]
pub fn reinhard_tonemap_scalar(linear: f32) -> f32 {
    let luma = reinhard_sanitize_pos_channel(linear);
    if luma <= 0.0 {
        return 0.0;
    }
    if luma.is_infinite() || luma >= REINHARD_EXTENDED_WHITE_POINT {
        return 1.0;
    }
    ((luma * (1.0 + luma * REINHARD_INV_WHITE_POINT_SQ)) / (1.0 + luma)).clamp(0.0, 1.0)
}

/// Extended luminance-preserving Reinhard 3-channel tonemap parameterized by working-space
/// `luma_weights`: computes `L = dot(max(rgb, 0), luma_weights)`, compresses `L` via
/// [`reinhard_tonemap_scalar`], and scales `rgb` by `L_out / L` to preserve exact RGB hue ratios.
/// Handles `NaN`, `-Inf`, `+Inf`, and huge finite channels (`> 1e18`) via exact analytical limits.
#[inline]
#[must_use]
pub fn reinhard_tonemap_with_luma_rgb(
    linear_rgb: [f32; RGB_CHANNELS],
    luma_weights: [f32; RGB_CHANNELS],
) -> [f32; RGB_CHANNELS] {
    let pos = linear_rgb.map(reinhard_sanitize_pos_channel);
    if pos.iter().any(|ch| ch.is_infinite()) {
        return pos.map(|ch| if ch.is_infinite() { 1.0 } else { 0.0 });
    }
    let peak = pos[0].max(pos[1]).max(pos[2]);
    if peak > REINHARD_HUGE_SCALE_THRESHOLD {
        let scaled_peak = peak * REINHARD_HUGE_PRESCALE;
        let norm_rgb = pos.map(|ch| (ch * REINHARD_HUGE_PRESCALE) / scaled_peak);
        let norm_luma = luma_weights[0] * norm_rgb[0]
            + luma_weights[1] * norm_rgb[1]
            + luma_weights[2] * norm_rgb[2];
        if !norm_luma.is_finite() || norm_luma <= REINHARD_LUMA_EPS {
            return [0.0; RGB_CHANNELS];
        }
        return norm_rgb.map(|ch| (ch / norm_luma).clamp(0.0, 1.0));
    }
    let luma_in = luma_weights[0] * pos[0] + luma_weights[1] * pos[1] + luma_weights[2] * pos[2];
    if !luma_in.is_finite() || luma_in <= REINHARD_LUMA_EPS {
        return [0.0; RGB_CHANNELS];
    }
    let luma_out = reinhard_tonemap_scalar(luma_in);
    let scale = luma_out / luma_in;
    let scaled = pos.map(|ch| ch * scale);
    let peak_scaled = scaled[0].max(scaled[1]).max(scaled[2]);
    if peak_scaled <= 1.0 {
        return scaled.map(|ch| ch.clamp(0.0, 1.0));
    }
    let keep = ((1.0 - luma_out) / (peak_scaled - luma_out).max(REINHARD_LUMA_EPS)).clamp(0.0, 1.0);
    scaled.map(|ch| (luma_out + (ch - luma_out) * keep).clamp(0.0, 1.0))
}

/// Extended luminance-preserving Reinhard 3-channel tonemap (`Rec.709` / `sRGB` luminance weights).
#[inline]
#[must_use]
pub fn reinhard_tonemap_rgb(linear_rgb: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
    reinhard_tonemap_with_luma_rgb(linear_rgb, [LUMA_R, LUMA_G, LUMA_B])
}

/// Extended luminance-preserving Reinhard 3-channel tonemap selecting `Rec.2020` (`is_rec2020 = true`)
/// or `Rec.709` (`is_rec2020 = false`) luminance weights.
#[inline]
#[must_use]
pub fn reinhard_tonemap_rgb_for_space(
    linear_rgb: [f32; RGB_CHANNELS],
    is_rec2020: bool,
) -> [f32; RGB_CHANNELS] {
    let weights = if is_rec2020 {
        [REC2020_LUMA_R, REC2020_LUMA_G, REC2020_LUMA_B]
    } else {
        [LUMA_R, LUMA_G, LUMA_B]
    };
    reinhard_tonemap_with_luma_rgb(linear_rgb, weights)
}

#[inline]
fn smoothstep_simd(edge0: f32, edge1: f32, val: f32x8) -> f32x8 {
    let inv_span = f32x8::splat(1.0 / (edge1 - edge0));
    let frac = ((val - f32x8::splat(edge0)) * inv_span)
        .max(f32x8::ZERO)
        .min(f32x8::ONE);
    frac * frac * (f32x8::splat(3.0) - f32x8::splat(2.0) * frac)
}

#[inline]
fn mat3_mul_simd_rgb(
    mat: &[[f32; 3]; 3],
    red: f32x8,
    green: f32x8,
    blue: f32x8,
) -> (f32x8, f32x8, f32x8) {
    let out_r = f32x8::splat(mat[0][0]) * red
        + f32x8::splat(mat[0][1]) * green
        + f32x8::splat(mat[0][2]) * blue;
    let out_g = f32x8::splat(mat[1][0]) * red
        + f32x8::splat(mat[1][1]) * green
        + f32x8::splat(mat[1][2]) * blue;
    let out_b = f32x8::splat(mat[2][0]) * red
        + f32x8::splat(mat[2][1]) * green
        + f32x8::splat(mat[2][2]) * blue;
    (out_r, out_g, out_b)
}

#[inline]
fn finish_agx_inset_lane(
    pos: [f32; RGB_CHANNELS],
    curved: [f32; RGB_CHANNELS],
    out_lin_raw: [f32; RGB_CHANNELS],
    strength: f32,
) -> [f32; RGB_CHANNELS] {
    let peak_in = pos[0].max(pos[1]).max(pos[2]);
    let min_in = pos[0].min(pos[1]).min(pos[2]);
    if peak_in - min_in <= SIGMOID_CHROMA_EPS {
        return curved;
    }
    let mut outset_lin = out_lin_raw;
    let max_out = outset_lin[0].max(outset_lin[1]).max(outset_lin[2]);
    if max_out > 1.0 {
        let y_out =
            (LUMA_R * outset_lin[0] + LUMA_G * outset_lin[1] + LUMA_B * outset_lin[2]).min(1.0);
        let inv_max = 1.0 / max_out;
        outset_lin = outset_lin.map(|v| y_out + (v - y_out) * inv_max);
    }
    let outset_srgb = outset_lin.map(|v| v.max(0.0).powf(AGX_INV_WORK_GAMMA).clamp(0.0, 1.0));
    let ref_srgb = pos.map(|v| {
        crate::cpu_reference::oklch_science::linear_channel_to_srgb_oklab(v / peak_in.max(1e-6))
    });
    let lab_ref = crate::cpu_reference::oklch_science::srgb_to_oklab_cpu(ref_srgb);
    let lab_out = crate::cpu_reference::oklch_science::srgb_to_oklab_cpu(outset_srgb);
    let chroma_ref = lab_ref[1].hypot(lab_ref[2]);
    let chroma_out = lab_out[1].hypot(lab_out[2]);
    if chroma_ref > 1e-5 && chroma_out > 1e-5 {
        let dir_ref = [lab_ref[1] / chroma_ref, lab_ref[2] / chroma_ref];
        let dir_out = [lab_out[1] / chroma_out, lab_out[2] / chroma_out];
        let align_w = strength * smoothstep_scalar(AGX_OKLAB_ALIGN_LO, AGX_OKLAB_ALIGN_HI, peak_in);
        let bx = dir_out[0] + (dir_ref[0] - dir_out[0]) * align_w;
        let by = dir_out[1] + (dir_ref[1] - dir_out[1]) * align_w;
        let blen = bx.hypot(by).max(1e-6);
        return crate::cpu_reference::oklch_science::gamut_safe_oklab_to_srgb_cpu([
            lab_out[0],
            (bx / blen) * chroma_out,
            (by / blen) * chroma_out,
        ]);
    }
    outset_srgb
}

/// Evaluates [`agx_tonemap_with_inset_rgb`] across 8 RGB pixels simultaneously using `wide::f32x8`
/// and [`agx_tonemap_simd`], achieving `<= 1e-5` parity with scalar evaluation.
#[inline]
#[must_use]
pub fn agx_tonemap_with_inset_block_simd(
    block: &[[f32; RGB_CHANNELS]; SIMD_LANES],
    inset_strength: f32,
) -> [[f32; RGB_CHANNELS]; SIMD_LANES] {
    let rescued: [[f32; RGB_CHANNELS]; SIMD_LANES] = std::array::from_fn(|i| {
        rescue_opponent_negative_luma_rgb(block[i], [LUMA_R, LUMA_G, LUMA_B])
    });
    let pos_r = f32x8::from(rescued.map(|px| px[0]));
    let pos_g = f32x8::from(rescued.map(|px| px[1]));
    let pos_b = f32x8::from(rescued.map(|px| px[2]));
    let strength = inset_strength.clamp(0.0, 1.0);
    if strength <= 1e-5 {
        let cr = agx_tonemap_simd(pos_r).to_array();
        let cg = agx_tonemap_simd(pos_g).to_array();
        let cb = agx_tonemap_simd(pos_b).to_array();
        return std::array::from_fn(|lane| [cr[lane], cg[lane], cb[lane]]);
    }

    let str_v = f32x8::splat(strength);
    let (ins_r, ins_g, ins_b) = mat3_mul_simd_rgb(&AGX_INSET_MATRIX, pos_r, pos_g, pos_b);
    let curved_r = agx_tonemap_simd(pos_r + (ins_r - pos_r) * str_v);
    let curved_g = agx_tonemap_simd(pos_g + (ins_g - pos_g) * str_v);
    let curved_b = agx_tonemap_simd(pos_b + (ins_b - pos_b) * str_v);

    let floor_v = f32x8::splat(AGX_MIN_LOG_INPUT);
    let gamma_v = f32x8::splat(AGX_WORK_GAMMA);
    let lin_r = (curved_r.max(floor_v).ln() * gamma_v).exp();
    let lin_g = (curved_g.max(floor_v).ln() * gamma_v).exp();
    let lin_b = (curved_b.max(floor_v).ln() * gamma_v).exp();

    let peak_d = curved_r.max(curved_g).max(curved_b);
    let shoulder_atten = f32x8::ONE
        - f32x8::splat(AGX_SHOULDER_ATTEN_STRENGTH)
            * smoothstep_simd(AGX_SHOULDER_ATTEN_LO, AGX_SHOULDER_ATTEN_HI, peak_d);
    let out_blend = str_v * shoulder_atten;
    let (raw_r, raw_g, raw_b) = mat3_mul_simd_rgb(&AGX_OUTSET_MATRIX, lin_r, lin_g, lin_b);
    let out_r = (lin_r + (raw_r - lin_r) * out_blend)
        .max(f32x8::ZERO)
        .to_array();
    let out_g = (lin_g + (raw_g - lin_g) * out_blend)
        .max(f32x8::ZERO)
        .to_array();
    let out_b = (lin_b + (raw_b - lin_b) * out_blend)
        .max(f32x8::ZERO)
        .to_array();
    let (curved_red, curved_green, curved_blue) = (
        curved_r.to_array(),
        curved_g.to_array(),
        curved_b.to_array(),
    );

    std::array::from_fn(|lane| {
        finish_agx_inset_lane(
            rescued[lane],
            [curved_red[lane], curved_green[lane], curved_blue[lane]],
            [out_r[lane], out_g[lane], out_b[lane]],
            strength,
        )
    })
}

#[inline]
fn apply_hd_zone_curve_channel_simd(
    val: f32x8,
    gamma: f32,
    toe: f32,
    shoulder: f32,
    midpoint: f32,
) -> f32x8 {
    use crate::color_science::zone_system::{
        GAMMA_EQUALITY_EPSILON, HD_MIDPOINT_CLAMP_MAX, HD_MIDPOINT_CLAMP_MIN, HD_MIN_DENOM,
        HD_NEUTRAL_GAMMA, HD_SHOULDER_POWER_SCALE, HD_TOE_POWER_SCALE, MIN_EFFECTIVE_GAMMA,
    };
    if !gamma.is_finite() || !toe.is_finite() || !shoulder.is_finite() || !midpoint.is_finite() {
        return f32x8::ZERO;
    }
    let finite_mask = (val * f32x8::ZERO).simd_eq(f32x8::ZERO);
    let mut curve = finite_mask
        .bitselect(val, f32x8::ZERO)
        .max(f32x8::ZERO)
        .min(f32x8::ONE);
    let mid = midpoint.clamp(HD_MIDPOINT_CLAMP_MIN, HD_MIDPOINT_CLAMP_MAX);
    let mid_v = f32x8::splat(mid);
    let inv_mid_v = f32x8::splat(1.0 / mid);
    let comp_mid_v = f32x8::splat(1.0 - mid);
    let inv_upper_v = f32x8::splat(1.0 / (1.0 - mid).max(HD_MIN_DENOM));

    if toe > 0.0 {
        let below = curve.simd_lt(mid_v);
        let norm_t = (curve * inv_mid_v).max(f32x8::ZERO).min(f32x8::ONE);
        let one_minus_t = f32x8::ONE - norm_t;
        let denom = f32x8::ONE + f32x8::splat(toe * HD_TOE_POWER_SCALE) * one_minus_t * one_minus_t;
        curve = below.bitselect(mid_v * (norm_t / denom), curve);
    } else if toe < 0.0 {
        let below = curve.simd_lt(mid_v);
        let norm_shadow = f32x8::ONE - curve * inv_mid_v;
        let mapped = (curve - f32x8::splat(toe) * norm_shadow * norm_shadow * curve)
            .max(f32x8::ZERO)
            .min(mid_v);
        curve = below.bitselect(mapped, curve);
    }

    if (gamma - HD_NEUTRAL_GAMMA).abs() > GAMMA_EQUALITY_EPSILON && gamma > MIN_EFFECTIVE_GAMMA {
        let exh = if gamma > HD_NEUTRAL_GAMMA && shoulder > 0.0 {
            (gamma - HD_NEUTRAL_GAMMA) * shoulder
        } else {
            0.0
        };
        curve = eval_exhaustion_zone_curve_simd(curve, mid, gamma, exh);
    }

    if shoulder > 0.0 {
        let above = curve.simd_ge(mid_v);
        let norm_t = ((curve - mid_v) * inv_upper_v)
            .max(f32x8::ZERO)
            .min(f32x8::ONE);
        let denom = f32x8::ONE + f32x8::splat(shoulder * HD_SHOULDER_POWER_SCALE) * norm_t * norm_t;
        let mapped = mid_v + comp_mid_v * (f32x8::ONE - (f32x8::ONE - norm_t) / denom);
        curve = above.bitselect(mapped, curve);
    } else if shoulder < 0.0 {
        let above = curve.simd_ge(mid_v);
        let norm_high = (curve - mid_v) * inv_upper_v;
        let mapped = (curve
            + f32x8::splat(shoulder) * norm_high * norm_high * (f32x8::ONE - curve))
            .max(mid_v)
            .min(f32x8::ONE);
        curve = above.bitselect(mapped, curve);
    }

    curve.max(f32x8::ZERO).min(f32x8::ONE)
}

/// Evaluates [`apply_hd_zone_curve_rgb`] across 8 RGB pixels simultaneously using `wide::f32x8`
/// and [`eval_exhaustion_zone_curve_simd`].
#[inline]
#[must_use]
pub fn apply_hd_zone_curve_block_simd(
    block: &[[f32; RGB_CHANNELS]; SIMD_LANES],
    gamma: f32,
    toe: f32,
    shoulder: f32,
    midpoint: f32,
) -> [[f32; RGB_CHANNELS]; SIMD_LANES] {
    let out_r = apply_hd_zone_curve_channel_simd(
        f32x8::from(block.map(|px| px[0])),
        gamma,
        toe,
        shoulder,
        midpoint,
    )
    .to_array();
    let out_g = apply_hd_zone_curve_channel_simd(
        f32x8::from(block.map(|px| px[1])),
        gamma,
        toe,
        shoulder,
        midpoint,
    )
    .to_array();
    let out_b = apply_hd_zone_curve_channel_simd(
        f32x8::from(block.map(|px| px[2])),
        gamma,
        toe,
        shoulder,
        midpoint,
    )
    .to_array();
    std::array::from_fn(|lane| [out_r[lane], out_g[lane], out_b[lane]])
}

/// Tonemap selected by [`FilmRecipe::tonemap_mode`] (`0 = AgX`, `1 = ACES`, `2 = Reinhard`, `3 = Sigmoid`).
#[must_use]
pub fn tonemap_scalar(linear: f32, tonemap_mode: i32) -> f32 {
    if tonemap_mode == TONEMAP_MODE_ACES {
        aces_tonemap_scalar(linear)
    } else if tonemap_mode == TONEMAP_MODE_REINHARD {
        reinhard_tonemap_scalar(linear)
    } else if tonemap_mode == TONEMAP_MODE_SIGMOID {
        sigmoid_tonemap_scalar(linear)
    } else {
        agx_tonemap_scalar(linear)
    }
}

/// Evaluates standard cubic Hermite smoothstep between `edge0` and `edge1`.
#[inline]
#[must_use]
pub fn smoothstep_scalar(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = (edge1 - edge0).abs();
    if span < 1e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

const VIGNETTE_DEFAULT_SHAPE: f32 = 0.5;
const VIGNETTE_SHAPE_EPS: f32 = 1.0e-4;
const VIGNETTE_MIDPOINT_SCALE_EXP: f32 = 1.6;
const VIGNETTE_FEATHER_POW_EXP: f32 = 1.4;
const VIGNETTE_BASE_RADIAL_POW: f32 = 2.0;

/// Computes shaped physical `cos⁴(θ)` scene-linear optical vignette attenuation,
/// matching `compute_optical_vignette_cos4_gain_shaped` in `color_science.tmpl.wgsl` 1:1
/// (exact 0-ULP identity with legacy `cos⁴(θ)` at `midpoint = 0.50`, `feather = 0.50`).
#[inline]
#[must_use]
pub fn compute_optical_vignette_cos4_gain_shaped_cpu(
    uv: [f32; 2],
    aspect: f32,
    amount: f32,
    midpoint: f32,
    feather: f32,
) -> f32 {
    let amount_clamped = amount.clamp(0.0, 1.0);
    if amount_clamped <= 0.0 {
        return 1.0;
    }
    let r2 = crate::optics::aspect_normalized_half_diag_r2(uv, aspect);
    let falloff_k =
        VIGNETTE_COS4_K1 * amount_clamped + VIGNETTE_COS4_K2 * amount_clamped * amount_clamped;
    let mid = if midpoint.is_finite() {
        midpoint.clamp(0.0, 1.0)
    } else {
        VIGNETTE_DEFAULT_SHAPE
    };
    let feather_clamped = if feather.is_finite() {
        feather.clamp(0.0, 1.0)
    } else {
        VIGNETTE_DEFAULT_SHAPE
    };
    let r_eff_sq = if (mid - VIGNETTE_DEFAULT_SHAPE).abs() > VIGNETTE_SHAPE_EPS
        || (feather_clamped - VIGNETTE_DEFAULT_SHAPE).abs() > VIGNETTE_SHAPE_EPS
    {
        let radius = r2.max(0.0).sqrt();
        let mid_scale = 2.0_f32.powf((VIGNETTE_DEFAULT_SHAPE - mid) * VIGNETTE_MIDPOINT_SCALE_EXP);
        let feather_pow = VIGNETTE_BASE_RADIAL_POW
            * 2.0_f32.powf((VIGNETTE_DEFAULT_SHAPE - feather_clamped) * VIGNETTE_FEATHER_POW_EXP);
        let r_scaled = (radius * mid_scale).max(0.0);
        if r_scaled > 0.0 {
            r_scaled.powf(feather_pow)
        } else {
            0.0
        }
    } else {
        r2
    };
    let cos_sq = 1.0 / (1.0 + falloff_k * r_eff_sq);
    cos_sq * cos_sq
}

/// Computes physical `cos⁴(θ)` scene-linear optical vignette attenuation (`1 / (1 + k·r²)²`),
/// matching `compute_optical_vignette_cos4_gain` in `color_science.tmpl.wgsl`.
#[inline]
#[must_use]
pub fn compute_optical_vignette_cos4_gain_cpu(uv: [f32; 2], aspect: f32, amount: f32) -> f32 {
    compute_optical_vignette_cos4_gain_shaped_cpu(
        uv,
        aspect,
        amount,
        VIGNETTE_DEFAULT_SHAPE,
        VIGNETTE_DEFAULT_SHAPE,
    )
}

/// Applies the `C^1`-smooth, strictly monotonic 2005 pocket CCD highlight knee above `0.55`
/// (leaving shadows and Zone V middle-gray `0.50` untouched), matching
/// `apply_ccd_highlight_knee_scalar` in `color_science.tmpl.wgsl`.
#[inline]
#[must_use]
pub fn apply_ccd_highlight_knee_scalar(v: f32) -> f32 {
    const SPAN: f32 = 1.0 - CCD_HIGHLIGHT_KNEE_START;
    let x = v.clamp(0.0, 1.0);
    if x <= CCD_HIGHLIGHT_KNEE_START {
        return x;
    }
    let t = (x - CCD_HIGHLIGHT_KNEE_START) / SPAN;
    let lifted = t + CCD_HIGHLIGHT_KNEE_STRENGTH * t * t * (1.0 - t);
    (CCD_HIGHLIGHT_KNEE_START + SPAN * lifted).clamp(0.0, 1.0)
}

/// Evaluates a mid-grey contrast curve anchored at true black (`0.0 -> 0.0`), Zone V middle grey
/// (`0.5 -> 0.5`, exact `f'(0.5) = contrast`, `f''(0.5) = 0`), and pure white (`1.0 -> 1.0`).
///
/// - For `contrast > 1.0`, evaluates the `C^inf` symmetric hyperbolic-quartic filmic S-curve
///   `h(u) = c*u / (1 + (c^4 - 1)*u^4)^(1/4)` (`u = 2|x - 0.5|`), preserving full linear midtone
///   separation while rolling off smoothly into black and white without flat clipping.
/// - For `contrast < 1.0`, smoothly anchors black and white via cubic Hermite knees so low-contrast
///   stocks keep crisp blacks and luminous specular whites.
#[inline]
#[must_use]
pub fn apply_contrast_pivot_scalar(display: f32, contrast: f32) -> f32 {
    if contrast > 1.0 + CONTRAST_EPSILON {
        if display <= 0.0 || display >= 1.0 {
            return display;
        }
        let d = display - S_CURVE_NEUTRAL_MIDPOINT;
        let u = 2.0 * d.abs();
        let u2 = u * u;
        let c2 = contrast * contrast;
        let curved = (contrast * u) / (1.0 + (c2 * c2 - 1.0) * (u2 * u2)).sqrt().sqrt();
        return (S_CURVE_NEUTRAL_MIDPOINT + d.signum() * S_CURVE_NEUTRAL_MIDPOINT * curved)
            .clamp(0.0, 1.0);
    }
    let linear = (display - S_CURVE_NEUTRAL_MIDPOINT) * contrast + S_CURVE_NEUTRAL_MIDPOINT;
    if contrast < 1.0 {
        let clamped = display.max(0.0);
        let black_anchor = smoothstep_scalar(0.0, CONTRAST_BLACK_ANCHOR_KNEE, clamped);
        let white_anchor =
            smoothstep_scalar(0.0, CONTRAST_WHITE_ANCHOR_KNEE, (1.0 - clamped).max(0.0));
        clamped + (linear - clamped) * (black_anchor * white_anchor)
    } else {
        linear
    }
}

/// Display-referred stage of `apply_display_adjustments`: black-anchored shadow lift, highlight
/// roll-off, and black-anchored contrast around the mid-grey pivot.
#[must_use]
pub fn apply_display_adjustments_scalar(display: f32, recipe: &FilmRecipe) -> f32 {
    let mut c = apply_black_anchored_shadow_lift_scalar(display, recipe.shadow_lift);
    let smooth = smoothstep_scalar(HIGHLIGHT_ROLLOFF_START, 1.0, c);
    c += (1.0 - c) * (recipe.highlight_rolloff * smooth);
    if (recipe.contrast - 1.0).abs() > CONTRAST_EPSILON {
        c = apply_contrast_pivot_scalar(c, recipe.contrast);
    }
    c
}

/// HDR contrast adjustment matching `film_grade_image.tmpl.wgsl`.
#[must_use]
pub fn apply_hdr_contrast_scalar(display: f32, recipe: &FilmRecipe) -> f32 {
    let hdr_contrast = 1.0 + recipe.hdr_intensity * HDR_CONTRAST_SCALE;
    apply_contrast_pivot_scalar(display, hdr_contrast)
}

/// Master S-curve around the mid-grey pivot (`apply_s_curve`).
#[must_use]
pub fn apply_s_curve_scalar(display: f32, midpoint: f32) -> f32 {
    if (midpoint - S_CURVE_NEUTRAL_MIDPOINT).abs() <= S_CURVE_EPSILON {
        return display;
    }
    let c = display.clamp(0.0, 1.0);
    let m = midpoint.clamp(0.05, 0.95);
    let k = m / (1.0 - m).max(S_CURVE_MIN_DENOM);
    if c < S_CURVE_NEUTRAL_MIDPOINT {
        S_CURVE_NEUTRAL_MIDPOINT * (2.0 * c).max(S_CURVE_POW_FLOOR).powf(k)
    } else {
        1.0 - S_CURVE_NEUTRAL_MIDPOINT * (2.0 * (1.0 - c)).max(S_CURVE_POW_FLOOR).powf(k)
    }
}

/// RAW capture tone chain of `film_grade_image.tmpl.wgsl` for one neutral scene-linear value.
///
/// Mirrors the `BUFFER_MODE` RAW capture path (`multiscale_pyramid.tmpl.wgsl` flat-field
/// pre-tonemap Tone Equalizer -> `tonemap_scalar` -> contrast-only `apply_contrast_pivot_scalar`
/// -> `apply_hdr_contrast_scalar` -> `apply_s_curve_scalar`).
#[must_use]
pub fn raw_tone_reference_scalar(linear: f32, recipe: &FilmRecipe) -> f32 {
    let eq_linear = crate::color_science::multiscale_pyramid::apply_flat_field_tone_eq_rgb(
        [linear; RGB_CHANNELS],
        [LUMA_R, LUMA_G, LUMA_B],
        recipe,
    )[0];
    let display = tonemap_scalar(eq_linear, recipe.tonemap_mode.code());
    let adjusted = if (recipe.contrast - 1.0).abs() > CONTRAST_EPSILON {
        apply_contrast_pivot_scalar(display, recipe.contrast)
    } else {
        display
    };
    let punched = apply_hdr_contrast_scalar(adjusted, recipe);
    apply_s_curve_scalar(punched, recipe.curves_midpoint).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests;
