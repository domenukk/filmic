//! Perceptual OKLab/OKLCH 8-band `C^1` partition-of-unity selective color (Hue, Saturation,
//! Luminance), Helmholtz-Kohlrausch brightness-chroma compensation, output-gamut-aware (`sRGB` /
//! `Display P3`) ray projection without white ceiling clipping, Beer-Lambert Color Chrome dye
//! absorption, skin protection, and `OKLab` luminance-invariant (`ΔL == 0`) print split-toning.

use wide::f32x8;

use super::{
    context::TransferLutRefs,
    fast_transfer::{
        fast_cbrt_nonneg_f32, fast_hk_chroma_pow_f32, fast_srgb_eotf_f32, fast_srgb_oetf_unit_f32,
    },
};
use crate::{
    color_science::{
        OutputColorSpace, linear_display_p3_to_rec2020, linear_rec2020_to_srgb,
        linear_srgb_to_rec2020, working_space::mat3_mul_vec3,
    },
    constants::{
        DISPLAY_P3_TO_SRGB, OKLCH_HK_EXP, OKLCH_HK_SCALE, OKLCH_HUE_SHIFT_CHROMA_EPS, RGB_CHANNELS,
        SRGB_TO_DISPLAY_P3,
    },
    cpu_reference_spatial::smoothstep,
};

const SIMD_LANES: usize = 8;
const FULL_CIRCLE_DEG: f32 = 360.0;
const DEG_TO_RAD: f32 = std::f32::consts::PI / 180.0;
const OKLAB_RAD_TO_DEG: f32 = 180.0 / std::f32::consts::PI;

const SATURATION_EPSILON: f32 = 0.01;
const OKLAB_SKIN_WEIGHT_EPSILON: f32 = 1e-5;
const GAMUT_IN_BOUNDS_TOL: f32 = 1.0e-5;
const GAMUT_OUT_MIN_LIN: f32 = 0.0008;
const GAMUT_OUT_CHROMA_SOFT_PAD: f32 = 0.010;
const GAMUT_RAY_BISECT_ITERS: u32 = 16;

const OKLCH_SKIN_HUE_LOW_MIN_DEG: f32 = 10.0;
const OKLCH_SKIN_HUE_LOW_FULL_DEG: f32 = 31.0;
const OKLCH_SKIN_HUE_HIGH_FULL_DEG: f32 = 85.0;
const OKLCH_SKIN_HUE_HIGH_MAX_DEG: f32 = 112.0;
const OKLCH_SKIN_CHROMA_MIN: f32 = 0.0042;
const OKLCH_SKIN_CHROMA_LOW_FULL: f32 = 0.0078;
const OKLCH_SKIN_CHROMA_HIGH_FULL_CAP: f32 = 0.082;
const OKLCH_SKIN_CHROMA_MAX_CAP: f32 = 0.138;
const OKLCH_SKIN_SAT_LUMA_FLOOR: f32 = 0.42;
const OKLCH_SKIN_SAT_HIGH_FULL_WARM: f32 = 0.145;
const OKLCH_SKIN_SAT_HIGH_FULL_GOLD: f32 = 0.130;
const OKLCH_SKIN_SAT_MAX_WARM: f32 = 0.205;
const OKLCH_SKIN_SAT_MAX_GOLD: f32 = 0.165;
const OKLCH_SKIN_GOLD_TAPER_START_DEG: f32 = 54.0;
const OKLCH_SKIN_GOLD_TAPER_END_DEG: f32 = 65.0;
const OKLCH_SKIN_LUMA_MIN: f32 = 0.12;
const OKLCH_SKIN_LUMA_LOW_FULL: f32 = 0.19;
const OKLCH_SKIN_LUMA_HIGH_FULL: f32 = 0.975;
const OKLCH_SKIN_LUMA_MAX: f32 = 0.996;
const OKLCH_SKIN_SAT_BOOST_ATTENUATION: f32 = 0.68;
const OKLCH_SKIN_CHROMA_GUARD_STRENGTH: f32 = 0.16;
const OKLCH_SKIN_CHROMA_GUARD_MAX_BOOST: f32 = 0.30;
const OKLCH_SKIN_CHROMA_KNEE: f32 = 0.068;
const OKLCH_SKIN_EXCESS_COMPRESS: f32 = 0.36;
const OKLCH_SKIN_HSL_SAT_ATTENUATION: f32 = 0.78;
const OKLCH_SKIN_RED_HUE_GUARD_EDGE_DEG: f32 = 29.0;
const OKLCH_SKIN_RED_HUE_TARGET_DEG: f32 = 31.0;
const OKLCH_SKIN_RED_HUE_GUARD_STRENGTH: f32 = 0.30;

const SKIN_FIDELITY_MAX_CHROMA_RATIO: f32 = 1.05;
const SKIN_FIDELITY_CHROMA_HEADROOM: f32 = 0.0014;
const SKIN_FIDELITY_MIN_CHROMA_RATIO: f32 = 0.93;
const SKIN_FIDELITY_CHROMA_KNEE: f32 = 0.006;
const SKIN_FIDELITY_EXCESS_COMPRESS: f32 = 0.74;
const SKIN_FIDELITY_DRAIN_RESTORE: f32 = 0.74;
const SKIN_FIDELITY_WARM_DEADBAND_DEG: f32 = 2.4;
const SKIN_FIDELITY_COOL_DEADBAND_DEG: f32 = 1.8;
const SKIN_FIDELITY_HUE_KNEE_DEG: f32 = 1.5;
const SKIN_FIDELITY_WARM_HUE_DAMP: f32 = 0.72;
const SKIN_FIDELITY_COOL_HUE_DAMP: f32 = 0.76;
const SKIN_RGB_ACHROMATIC_SPAN_MAX: f32 = 0.004;
const COLOR_CHROME_EPSILON: f32 = 1e-5;
const SPLIT_OKLAB_WHITE_CEIL: f32 = 0.9995;
const HALF_CIRCLE_DEG: f32 = 180.0;

/// Canonical OKLCH hue centers (`Reds, Oranges, Yellows, Greens, Cyans, Blues, Purples, Magentas`).
pub const OKLCH_BAND_CENTERS_DEG: [f32; 8] = [24.0, 56.0, 96.0, 142.0, 195.0, 255.0, 302.0, 344.0];
const OKLCH_REL_KNOTS: [f32; 9] = [0.0, 32.0, 72.0, 118.0, 171.0, 231.0, 278.0, 320.0, 360.0];

const OKLCH_NEUTRAL_CHROMA_FLOOR: f32 = 0.008;
const OKLCH_NEUTRAL_CHROMA_FULL: f32 = 0.048;
const OKLCH_SELECTIVE_EPSILON: f32 = 1e-4;
const OKLCH_HUE_SHIFT_EPSILON_DEG: f32 = 1e-3;
const OKLCH_SAT_POS_GAIN: f32 = 0.92;
const OKLCH_SAT_NEG_GAIN: f32 = 1.00;
const OKLCH_LUM_GAIN: f32 = 0.30;
const MAX_HUE_SHIFT_DEG: f32 = 180.0;

const COLOR_CHROME_CHROMA_NORM: f32 = 3.5;
const COLOR_CHROME_YELLOW_CENTER_DEG: f32 = 95.0;
const COLOR_CHROME_YELLOW_HALF_WIDTH_DEG: f32 = 34.0;
const COLOR_CHROME_BLUE_CENTER_DEG: f32 = 248.0;
const COLOR_CHROME_BLUE_HALF_WIDTH_DEG: f32 = 58.0;
const COLOR_CHROME_ABSORPTION_EXP_SCALE: f32 = 0.42;
const COLOR_CHROME_CHROMA_RETENTION_EXP: f32 = 0.20;

const SPLIT_OKLAB_MIDPOINT: f32 = 0.50;
const SPLIT_OKLAB_BALANCE_SCALE: f32 = 0.35;
const SPLIT_OKLAB_TRANSITION_SPAN: f32 = 0.28;
const SPLIT_OKLAB_BLACK_FLOOR: f32 = 0.08;
const SPLIT_OKLAB_BLACK_FULL: f32 = 0.24;
const SPLIT_OKLAB_SHADOW_CONE_REF_LUMA: f32 = 0.45;
const SPLIT_OKLAB_WHITE_TAPER_START: f32 = 0.78;
const SPLIT_OKLAB_WHITE_TAPER_END: f32 = 0.94;
const SPLIT_OKLAB_CHROMA_SCALE: f32 = 0.18;
const SPLIT_SKIN_ATTENUATION: f32 = 0.85;
const SPLIT_WHEEL_PHASE_OFFSET: f32 = 2.094_395_1;
const SPLIT_WHEEL_PROBE_AMP: f32 = 0.20;

#[inline]
pub(super) fn oklab_chroma_fast(a: f32, b: f32) -> f32 {
    (a * a + b * b).sqrt()
}

/// Evaluates Helmholtz-Kohlrausch perceptual brightness `B_HK(L, C) = L * (1 + k_HK * C^p_HK)`.
#[inline]
#[must_use]
pub fn oklch_hk_brightness_cpu(l: f32, chroma: f32) -> f32 {
    l.max(0.0) * (1.0 + OKLCH_HK_SCALE * fast_hk_chroma_pow_f32(chroma))
}

#[inline]
pub(super) fn oklch_hk_compensate_lightness_with_luts(
    l: f32,
    c_before: f32,
    c_after: f32,
    luts: TransferLutRefs,
) -> f32 {
    if (c_before - c_after).abs() <= 1.0e-7 {
        return l;
    }
    let num = 1.0 + OKLCH_HK_SCALE * luts.hk_chroma_pow_f32(c_before);
    let den = 1.0 + OKLCH_HK_SCALE * luts.hk_chroma_pow_f32(c_after);
    (l * (num / den)).clamp(0.0, 1.0)
}

/// Adjusts `OKLab L` so Helmholtz-Kohlrausch brightness `B_HK(L, C)` remains invariant when
/// chroma changes `c_before -> c_after`, keeping `c_before == c_after` (`C = 0`) bit-identical.
#[inline]
#[must_use]
pub fn oklch_hk_compensate_lightness_cpu(l: f32, c_before: f32, c_after: f32) -> f32 {
    oklch_hk_compensate_lightness_with_luts(l, c_before, c_after, TransferLutRefs::resolve())
}

/// Evaluates [`oklch_hk_compensate_lightness_cpu`] across 8 `f32` lanes (`wide::f32x8`).
#[inline]
#[must_use]
pub fn oklch_hk_compensate_lightness_simd(l: f32x8, c_before: f32x8, c_after: f32x8) -> f32x8 {
    const LOG_FLOOR: f32 = 1.0e-20;
    let diff = (c_before - c_after).abs();
    let changed = diff.simd_gt(f32x8::splat(1.0e-7));
    let floor_v = f32x8::splat(LOG_FLOOR);
    let exp_v = f32x8::splat(OKLCH_HK_EXP);
    let k_v = f32x8::splat(OKLCH_HK_SCALE);
    let before_pow = c_before
        .simd_gt(floor_v)
        .bitselect((c_before.max(floor_v).ln() * exp_v).exp(), f32x8::ZERO);
    let after_pow = c_after
        .simd_gt(floor_v)
        .bitselect((c_after.max(floor_v).ln() * exp_v).exp(), f32x8::ZERO);
    let compensated = ((l * (f32x8::ONE + k_v * before_pow)) / (f32x8::ONE + k_v * after_pow))
        .max(f32x8::ZERO)
        .min(f32x8::ONE);
    changed.bitselect(compensated, l)
}

#[inline]
#[must_use]
pub fn srgb_channel_to_linear_oklab(c: f32) -> f32 {
    fast_srgb_eotf_f32(c)
}

#[inline]
#[must_use]
pub fn linear_channel_to_srgb_oklab(c: f32) -> f32 {
    fast_srgb_oetf_unit_f32(c)
}

/// Converts unclamped linear sRGB (`D65`, including wide-gamut `Display P3` / `Rec.2020` colors
/// whose LMS cone excitations are non-negative) into Ottosson `OKLab`.
#[inline]
#[must_use]
pub fn linear_srgb_to_oklab_cpu(lin_srgb: [f32; 3]) -> [f32; 3] {
    let [red_lin, green_lin, blue_lin] = lin_srgb;
    let l_cone =
        (0.412_221_47 * red_lin + 0.536_332_55 * green_lin + 0.051_445_995 * blue_lin).max(0.0);
    let m_cone =
        (0.211_903_5 * red_lin + 0.680_699_5 * green_lin + 0.107_396_96 * blue_lin).max(0.0);
    let s_cone =
        (0.088_302_46 * red_lin + 0.281_718_85 * green_lin + 0.629_978_7 * blue_lin).max(0.0);

    let l_root = fast_cbrt_nonneg_f32(l_cone);
    let m_root = fast_cbrt_nonneg_f32(m_cone);
    let s_root = fast_cbrt_nonneg_f32(s_cone);

    [
        0.210_454_26 * l_root + 0.793_617_8 * m_root - 0.004_072_047 * s_root,
        1.977_998_5 * l_root - 2.428_592_2 * m_root + 0.450_593_7 * s_root,
        0.025_904_037 * l_root + 0.782_771_77 * m_root - 0.808_675_77 * s_root,
    ]
}

#[inline]
#[must_use]
pub fn srgb_to_oklab_cpu(rgb: [f32; 3]) -> [f32; 3] {
    linear_srgb_to_oklab_cpu(rgb.map(|c| srgb_channel_to_linear_oklab(c.clamp(0.0, 1.0))))
}

/// Converts an IEC 61966-2-1 nonlinear `[0.0, 1.0]^3` color in `output_space` (`sRGB` or `Display P3`)
/// into device-independent `OKLab`.
#[inline]
#[must_use]
pub fn output_rgb_to_oklab_cpu(rgb: [f32; 3], output_space: OutputColorSpace) -> [f32; 3] {
    let lin_target = rgb.map(|c| srgb_channel_to_linear_oklab(c.clamp(0.0, 1.0)));
    let lin_srgb = match output_space {
        OutputColorSpace::Srgb => lin_target,
        OutputColorSpace::DisplayP3 => mat3_mul_vec3(&DISPLAY_P3_TO_SRGB, lin_target),
    };
    linear_srgb_to_oklab_cpu(lin_srgb)
}

#[inline]
pub(super) fn working_color_to_oklab_with_luts(
    rgb: [f32; 3],
    working_is_rec2020: bool,
    luts: TransferLutRefs,
) -> [f32; 3] {
    let lin = rgb.map(|c| luts.srgb_eotf_f32(c.clamp(0.0, 1.0)));
    if working_is_rec2020 {
        linear_srgb_to_oklab_cpu(linear_rec2020_to_srgb(lin))
    } else {
        linear_srgb_to_oklab_cpu(lin)
    }
}

#[inline]
fn oklab_to_linear_srgb_raw(lab: [f32; 3]) -> [f32; 3] {
    let l_root = lab[0] + 0.396_337_78 * lab[1] + 0.215_803_76 * lab[2];
    let m_root = lab[0] - 0.105_561_35 * lab[1] - 0.063_854_17 * lab[2];
    let s_root = lab[0] - 0.089_484_18 * lab[1] - 1.291_485_5 * lab[2];

    let l_cone = l_root * l_root * l_root;
    let m_cone = m_root * m_root * m_root;
    let s_cone = s_root * s_root * s_root;

    [
        4.076_741_7 * l_cone - 3.307_711_6 * m_cone + 0.230_969_93 * s_cone,
        -1.268_438 * l_cone + 2.609_757_4 * m_cone - 0.341_319_4 * s_cone,
        -0.004_196_086_4 * l_cone - 0.703_418_6 * m_cone + 1.707_614_7 * s_cone,
    ]
}

#[inline]
fn oklab_to_linear_target_raw(lab: [f32; 3], output_space: OutputColorSpace) -> [f32; 3] {
    let lin_srgb = oklab_to_linear_srgb_raw(lab);
    match output_space {
        OutputColorSpace::Srgb => lin_srgb,
        OutputColorSpace::DisplayP3 => mat3_mul_vec3(&SRGB_TO_DISPLAY_P3, lin_srgb),
    }
}

#[inline]
fn project_oklab_to_linear_target(lab_in: [f32; 3], output_space: OutputColorSpace) -> [f32; 3] {
    let l_clamped = lab_in[0].clamp(0.0, 1.0);
    if l_clamped <= 1.0e-5 {
        return [0.0; 3];
    }
    if l_clamped >= 0.999_99 {
        return [1.0; 3];
    }
    let a = lab_in[1];
    let b = lab_in[2];
    let gray = (l_clamped * l_clamped * l_clamped).clamp(0.0, 1.0);
    let chroma = oklab_chroma_fast(a, b);
    let min_floor = GAMUT_OUT_MIN_LIN.min(gray * 0.5) - GAMUT_IN_BOUNDS_TOL;
    let max_ceil = (1.0 - GAMUT_OUT_CHROMA_SOFT_PAD * smoothstep(0.015, 0.08, chroma)).max(gray)
        + GAMUT_IN_BOUNDS_TOL;
    let lin0 = oklab_to_linear_target_raw([l_clamped, a, b], output_space);
    let min_ch0 = lin0[0].min(lin0[1]).min(lin0[2]);
    let max_ch0 = lin0[0].max(lin0[1]).max(lin0[2]);
    if min_ch0 >= min_floor && max_ch0 <= max_ceil {
        return lin0.map(|v| v.clamp(0.0, 1.0));
    }
    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    let mut best = oklab_to_linear_target_raw([l_clamped, 0.0, 0.0], output_space);
    for _ in 0..GAMUT_RAY_BISECT_ITERS {
        let mid = f32::midpoint(lo, hi);
        let cand = oklab_to_linear_target_raw([l_clamped, mid * a, mid * b], output_space);
        let min_ch = cand[0].min(cand[1]).min(cand[2]);
        let max_ch = cand[0].max(cand[1]).max(cand[2]);
        if min_ch >= min_floor && max_ch <= max_ceil {
            lo = mid;
            best = cand;
        } else {
            hi = mid;
        }
    }
    best.map(|v| v.clamp(0.0, 1.0))
}

/// Gamut-safe `OKLab -> OutputColorSpace` (`sRGB` or `Display P3`) projection preserving `L` and
/// hue angle, mapping pure D65 white `L = 1.0` to `[1.0, 1.0, 1.0]` (`255`) and retaining full
/// wide-gamut `Display P3` chroma when `output_space == OutputColorSpace::DisplayP3`.
#[inline]
#[must_use]
pub fn gamut_safe_oklab_to_output_rgb(
    lab_in: [f32; 3],
    output_space: OutputColorSpace,
) -> [f32; 3] {
    project_oklab_to_linear_target(lab_in, output_space).map(linear_channel_to_srgb_oklab)
}

#[inline]
#[must_use]
pub fn gamut_safe_oklab_to_srgb_cpu(lab_in: [f32; 3]) -> [f32; 3] {
    gamut_safe_oklab_to_output_rgb(lab_in, OutputColorSpace::Srgb)
}

#[inline]
pub(super) fn gamut_safe_oklab_to_working_rgb_with_luts(
    lab_in: [f32; 3],
    working_is_rec2020: bool,
    output_space: OutputColorSpace,
    luts: TransferLutRefs,
) -> [f32; 3] {
    let lin_target = project_oklab_to_linear_target(lab_in, output_space);
    let lin_work = if working_is_rec2020 {
        match output_space {
            OutputColorSpace::Srgb => linear_srgb_to_rec2020(lin_target),
            OutputColorSpace::DisplayP3 => linear_display_p3_to_rec2020(lin_target),
        }
    } else {
        lin_target
    };
    lin_work.map(|c| luts.srgb_oetf_unit_f32(c))
}

#[inline]
fn hue_distance_deg(a: f32, b: f32) -> f32 {
    let d = (a - b).abs();
    d.min(FULL_CIRCLE_DEG - d)
}

#[inline]
fn oklab_hue_deg(lab: [f32; 3]) -> f32 {
    let mut hue_deg = lab[2].atan2(lab[1]) * OKLAB_RAD_TO_DEG;
    if hue_deg < 0.0 {
        hue_deg += FULL_CIRCLE_DEG;
    }
    hue_deg
}

/// Evaluates one symmetric `C^1` raised-cosine hue kernel centered at `center_deg`.
#[inline]
#[must_use]
pub fn oklch_raised_cosine_weight(hue_deg: f32, center_deg: f32, half_width_deg: f32) -> f32 {
    let d = hue_distance_deg(hue_deg, center_deg);
    if d >= half_width_deg {
        0.0
    } else {
        f32::midpoint(1.0, (std::f32::consts::PI * (d / half_width_deg)).cos())
    }
}

/// Evaluates all 8 partition-of-unity OKLCH selective-color band weights (`Σ w_i == 1.0 >= 0.5` everywhere).
#[must_use]
pub fn oklch_band_weights(hue_deg: f32) -> [f32; 8] {
    let h_rel =
        ((hue_deg - OKLCH_BAND_CENTERS_DEG[0]) / FULL_CIRCLE_DEG).rem_euclid(1.0) * FULL_CIRCLE_DEG;
    let mut weights = [0.0_f32; 8];
    for seg in 0..8 {
        if h_rel < OKLCH_REL_KNOTS[seg + 1] || seg == 7 {
            let span = (OKLCH_REL_KNOTS[seg + 1] - OKLCH_REL_KNOTS[seg]).max(1e-5);
            let t = ((h_rel - OKLCH_REL_KNOTS[seg]) / span).clamp(0.0, 1.0);
            let w0 = f32::midpoint(1.0, (std::f32::consts::PI * t).cos());
            weights[seg] = w0;
            weights[(seg + 1) % 8] = 1.0 - w0;
            break;
        }
    }
    weights
}

#[inline]
fn oklch_signed_hue_delta_deg(h_from: f32, h_to: f32) -> f32 {
    (h_to - h_from + HALF_CIRCLE_DEG).rem_euclid(FULL_CIRCLE_DEG) - HALF_CIRCLE_DEG
}

#[inline]
fn oklch_skin_weight_from_lch(luma: f32, chroma: f32, hue_deg: f32) -> f32 {
    if hue_deg <= OKLCH_SKIN_HUE_LOW_MIN_DEG || hue_deg >= OKLCH_SKIN_HUE_HIGH_MAX_DEG {
        return 0.0;
    }
    let gold_t = smoothstep(
        OKLCH_SKIN_GOLD_TAPER_START_DEG,
        OKLCH_SKIN_GOLD_TAPER_END_DEG,
        hue_deg,
    );
    let l_eff = luma.max(OKLCH_SKIN_SAT_LUMA_FLOOR);
    let s_high_full = OKLCH_SKIN_SAT_HIGH_FULL_WARM
        + (OKLCH_SKIN_SAT_HIGH_FULL_GOLD - OKLCH_SKIN_SAT_HIGH_FULL_WARM) * gold_t;
    let s_max =
        OKLCH_SKIN_SAT_MAX_WARM + (OKLCH_SKIN_SAT_MAX_GOLD - OKLCH_SKIN_SAT_MAX_WARM) * gold_t;
    let c_high_full = OKLCH_SKIN_CHROMA_HIGH_FULL_CAP.min(l_eff * s_high_full);
    let c_max = OKLCH_SKIN_CHROMA_MAX_CAP.min(l_eff * s_max);
    if chroma >= c_max {
        return 0.0;
    }
    let h_win = smoothstep(
        OKLCH_SKIN_HUE_LOW_MIN_DEG,
        OKLCH_SKIN_HUE_LOW_FULL_DEG,
        hue_deg,
    ) * (1.0
        - smoothstep(
            OKLCH_SKIN_HUE_HIGH_FULL_DEG,
            OKLCH_SKIN_HUE_HIGH_MAX_DEG,
            hue_deg,
        ));
    let c_win = smoothstep(OKLCH_SKIN_CHROMA_MIN, OKLCH_SKIN_CHROMA_LOW_FULL, chroma)
        * (1.0 - smoothstep(c_high_full, c_max, chroma));
    let l_win = smoothstep(OKLCH_SKIN_LUMA_MIN, OKLCH_SKIN_LUMA_LOW_FULL, luma)
        * (1.0 - smoothstep(OKLCH_SKIN_LUMA_HIGH_FULL, OKLCH_SKIN_LUMA_MAX, luma));
    h_win * c_win * l_win
}

#[inline]
fn oklch_skin_weight_and_lch(lab: [f32; 3]) -> Option<(f32, f32, f32)> {
    if lab[0] <= OKLCH_SKIN_LUMA_MIN || lab[0] >= OKLCH_SKIN_LUMA_MAX {
        return None;
    }
    let chroma = oklab_chroma_fast(lab[1], lab[2]);
    if chroma <= OKLCH_SKIN_CHROMA_MIN || chroma >= OKLCH_SKIN_CHROMA_MAX_CAP {
        return None;
    }
    let hue_deg = oklab_hue_deg(lab);
    let weight = oklch_skin_weight_from_lch(lab[0], chroma, hue_deg);
    (weight > OKLAB_SKIN_WEIGHT_EPSILON).then_some((weight, chroma, hue_deg))
}

#[inline]
#[must_use]
pub fn oklch_skin_protection_weight_cpu(lab: [f32; 3]) -> f32 {
    if lab[0] <= OKLCH_SKIN_LUMA_MIN || lab[0] >= OKLCH_SKIN_LUMA_MAX {
        return 0.0;
    }
    let chroma = oklab_chroma_fast(lab[1], lab[2]);
    if chroma <= OKLCH_SKIN_CHROMA_MIN || chroma >= OKLCH_SKIN_CHROMA_MAX_CAP {
        return 0.0;
    }
    oklch_skin_weight_from_lch(lab[0], chroma, oklab_hue_deg(lab))
}

#[inline]
pub(super) fn apply_oklch_skin_protection_with_luts(
    pre_sat: [f32; 3],
    saturated: [f32; 3],
    saturation: f32,
    working_is_rec2020: bool,
    output_space: OutputColorSpace,
    luts: TransferLutRefs,
) -> [f32; 3] {
    if saturation <= 1.0 + SATURATION_EPSILON {
        return saturated;
    }
    let lab_sat = working_color_to_oklab_with_luts(saturated, working_is_rec2020, luts);
    let Some((skin_w, c_sat, hue_deg)) = oklch_skin_weight_and_lch(lab_sat) else {
        return saturated;
    };
    let lab_pre = working_color_to_oklab_with_luts(pre_sat, working_is_rec2020, luts);
    let c_pre = oklab_chroma_fast(lab_pre[1], lab_pre[2]);
    let boost = (saturation - 1.0).min(OKLCH_SKIN_CHROMA_GUARD_MAX_BOOST);
    let excess_c = (c_sat - c_pre).max(0.0);
    let mut target_c = c_sat - excess_c * (skin_w * OKLCH_SKIN_SAT_BOOST_ATTENUATION);
    target_c *= 1.0 - skin_w * boost * OKLCH_SKIN_CHROMA_GUARD_STRENGTH;
    let above_knee = (target_c - OKLCH_SKIN_CHROMA_KNEE).max(0.0);
    target_c -= above_knee * (skin_w * OKLCH_SKIN_EXCESS_COMPRESS);

    let target_hue_deg = if hue_deg < OKLCH_SKIN_RED_HUE_GUARD_EDGE_DEG {
        let red_t = 1.0
            - smoothstep(
                OKLCH_SKIN_HUE_LOW_MIN_DEG,
                OKLCH_SKIN_RED_HUE_GUARD_EDGE_DEG,
                hue_deg,
            );
        hue_deg
            + (OKLCH_SKIN_RED_HUE_TARGET_DEG - hue_deg)
                * (red_t * skin_w * OKLCH_SKIN_RED_HUE_GUARD_STRENGTH)
    } else {
        hue_deg
    };
    let target_rad = target_hue_deg * DEG_TO_RAD;
    let protected_lab = [
        lab_sat[0],
        target_c * target_rad.cos(),
        target_c * target_rad.sin(),
    ];
    gamut_safe_oklab_to_working_rgb_with_luts(protected_lab, working_is_rec2020, output_space, luts)
        .map(|v| v.clamp(0.0, 1.0))
}

#[inline]
fn eval_intended_hsl_hue_shift_deg(h_ref: f32, c_ref: f32, hue_shift_bands_deg: &[f32; 8]) -> f32 {
    if c_ref <= OKLCH_NEUTRAL_CHROMA_FLOOR
        || !hue_shift_bands_deg
            .iter()
            .any(|v| v.abs() >= OKLCH_HUE_SHIFT_EPSILON_DEG)
    {
        return 0.0;
    }
    let weights = oklch_band_weights(h_ref);
    let mut hue_adj_deg = 0.0_f32;
    for i in 0..8 {
        hue_adj_deg +=
            weights[i] * hue_shift_bands_deg[i].clamp(-MAX_HUE_SHIFT_DEG, MAX_HUE_SHIFT_DEG);
    }
    if hue_adj_deg.abs() < OKLCH_HUE_SHIFT_EPSILON_DEG {
        return 0.0;
    }
    let c_sq = c_ref * c_ref;
    let eps_sq = OKLCH_HUE_SHIFT_CHROMA_EPS * OKLCH_HUE_SHIFT_CHROMA_EPS;
    hue_adj_deg * (c_sq / (c_sq + eps_sq))
}

#[inline]
pub(super) fn apply_portrait_skin_fidelity_with_luts(
    ref_rgb: [f32; 3],
    graded_rgb: [f32; 3],
    saturation: f32,
    hue_shift_bands_deg: &[f32; 8],
    working_is_rec2020: bool,
    output_space: OutputColorSpace,
    luts: TransferLutRefs,
) -> [f32; 3] {
    let clamped_ref = ref_rgb.map(|c| c.clamp(0.0, 1.0));
    let ref_max = clamped_ref[0].max(clamped_ref[1]).max(clamped_ref[2]);
    let ref_min = clamped_ref[0].min(clamped_ref[1]).min(clamped_ref[2]);
    if clamped_ref[0] <= clamped_ref[2] || (ref_max - ref_min) <= SKIN_RGB_ACHROMATIC_SPAN_MAX {
        return graded_rgb;
    }
    let lab_ref = working_color_to_oklab_with_luts(clamped_ref, working_is_rec2020, luts);
    let Some((skin_w, c_ref, h_ref)) = oklch_skin_weight_and_lch(lab_ref) else {
        return graded_rgb;
    };
    let clamped_out = graded_rgb.map(|c| c.clamp(0.0, 1.0));
    let lab_out = working_color_to_oklab_with_luts(clamped_out, working_is_rec2020, luts);
    let c_out = oklab_chroma_fast(lab_out[1], lab_out[2]);
    let sat_floor_scale = saturation.clamp(0.0, 1.0);
    let c_max = c_ref * SKIN_FIDELITY_MAX_CHROMA_RATIO + SKIN_FIDELITY_CHROMA_HEADROOM;
    let c_min = c_ref * sat_floor_scale * SKIN_FIDELITY_MIN_CHROMA_RATIO;
    let target_c = if c_out > c_max {
        let ex_c = c_out - c_max;
        let smooth_ex_c = (ex_c * ex_c) / (ex_c + SKIN_FIDELITY_CHROMA_KNEE);
        c_out - smooth_ex_c * (skin_w * SKIN_FIDELITY_EXCESS_COMPRESS)
    } else if c_out < c_min {
        let def_c = c_min - c_out;
        let smooth_def_c = (def_c * def_c) / (def_c + SKIN_FIDELITY_CHROMA_KNEE);
        c_out + smooth_def_c * (skin_w * SKIN_FIDELITY_DRAIN_RESTORE)
    } else {
        c_out
    };

    let h_expected = h_ref + eval_intended_hsl_hue_shift_deg(h_ref, c_ref, hue_shift_bands_deg);
    let h_out = if c_out > 1.0e-5 {
        oklab_hue_deg(lab_out)
    } else {
        h_expected
    };
    let dh = oklch_signed_hue_delta_deg(h_expected, h_out);
    let guarded_dh = if dh > SKIN_FIDELITY_WARM_DEADBAND_DEG {
        let ex_h = dh - SKIN_FIDELITY_WARM_DEADBAND_DEG;
        let smooth_ex_h = (ex_h * ex_h) / (ex_h + SKIN_FIDELITY_HUE_KNEE_DEG);
        dh - smooth_ex_h * (skin_w * SKIN_FIDELITY_WARM_HUE_DAMP)
    } else if dh < -SKIN_FIDELITY_COOL_DEADBAND_DEG {
        let ex_h = -SKIN_FIDELITY_COOL_DEADBAND_DEG - dh;
        let smooth_ex_h = (ex_h * ex_h) / (ex_h + SKIN_FIDELITY_HUE_KNEE_DEG);
        dh + smooth_ex_h * (skin_w * SKIN_FIDELITY_COOL_HUE_DAMP)
    } else {
        dh
    };
    if (target_c - c_out).abs() <= 1.0e-6 && (guarded_dh - dh).abs() <= 1.0e-4 {
        return graded_rgb;
    }
    let target_l = oklch_hk_compensate_lightness_with_luts(lab_out[0], c_out, target_c, luts);
    let target_rad = (h_expected + guarded_dh) * DEG_TO_RAD;
    let out_lab = [
        target_l,
        target_c * target_rad.cos(),
        target_c * target_rad.sin(),
    ];
    gamut_safe_oklab_to_working_rgb_with_luts(out_lab, working_is_rec2020, output_space, luts)
        .map(|c| c.clamp(0.0, 1.0))
}

#[inline]
fn transform_oklab_selective_bands(
    lab: [f32; 3],
    sat_bands: &[f32; 8],
    lum_bands: &[f32; 8],
    hue_shift_bands_deg: &[f32; 8],
    luts: TransferLutRefs,
) -> Option<[f32; 3]> {
    let chroma = oklab_chroma_fast(lab[1], lab[2]);
    if chroma <= OKLCH_NEUTRAL_CHROMA_FLOOR {
        return None;
    }
    let hue_deg = oklab_hue_deg(lab);
    let weights = oklch_band_weights(hue_deg);
    let mut sat_adj = 0.0_f32;
    let mut lum_adj = 0.0_f32;
    let mut hue_adj_deg = 0.0_f32;
    for i in 0..8 {
        sat_adj += weights[i] * sat_bands[i];
        lum_adj += weights[i] * lum_bands[i];
        hue_adj_deg +=
            weights[i] * hue_shift_bands_deg[i].clamp(-MAX_HUE_SHIFT_DEG, MAX_HUE_SHIFT_DEG);
    }
    if sat_adj.abs() < OKLCH_SELECTIVE_EPSILON
        && lum_adj.abs() < OKLCH_SELECTIVE_EPSILON
        && hue_adj_deg.abs() < OKLCH_HUE_SHIFT_EPSILON_DEG
    {
        return None;
    }

    let neutral_taper = smoothstep(
        OKLCH_NEUTRAL_CHROMA_FLOOR,
        OKLCH_NEUTRAL_CHROMA_FULL,
        chroma,
    );
    let skin_w = if lab[0] > OKLCH_SKIN_LUMA_MIN
        && lab[0] < OKLCH_SKIN_LUMA_MAX
        && chroma < OKLCH_SKIN_CHROMA_MAX_CAP
    {
        oklch_skin_weight_from_lch(lab[0], chroma, hue_deg)
    } else {
        0.0
    };
    let skin_sat_guard = if sat_adj > 0.0 {
        1.0 - OKLCH_SKIN_HSL_SAT_ATTENUATION * skin_w
    } else {
        1.0
    };
    let skin_lum_guard = 1.0 - 0.50 * skin_w;
    let sat_gain = if sat_adj >= 0.0 {
        OKLCH_SAT_POS_GAIN * skin_sat_guard
    } else {
        OKLCH_SAT_NEG_GAIN
    };
    let c_scale = (1.0 + sat_adj * sat_gain * neutral_taper).max(0.0);
    let c_after = chroma * c_scale;
    let l_hk = oklch_hk_compensate_lightness_with_luts(lab[0], chroma, c_after, luts);
    let l_envelope = 4.0 * l_hk * (1.0 - l_hk);
    let new_l = (l_hk + lum_adj * OKLCH_LUM_GAIN * neutral_taper * skin_lum_guard * l_envelope)
        .clamp(0.0, 1.0);

    let mut na = lab[1] * c_scale;
    let mut nb = lab[2] * c_scale;
    if hue_adj_deg.abs() >= OKLCH_HUE_SHIFT_EPSILON_DEG {
        let c_sq = chroma * chroma;
        let eps_sq = OKLCH_HUE_SHIFT_CHROMA_EPS * OKLCH_HUE_SHIFT_CHROMA_EPS;
        let hue_taper = c_sq / (c_sq + eps_sq);
        let d_rad = (hue_adj_deg * hue_taper) * DEG_TO_RAD;
        let (sin_r, cos_r) = d_rad.sin_cos();
        let (ra, rb) = (na * cos_r - nb * sin_r, na * sin_r + nb * cos_r);
        na = ra;
        nb = rb;
    }
    Some([new_l, na, nb])
}

/// Evaluates 8-band `OKLCH` selective color (`sat_bands`, `lum_bands`, `hue_shift_bands_deg`)
/// with Helmholtz-Kohlrausch brightness compensation and output-gamut projection (`sRGB`/`Display P3`).
#[must_use]
pub fn apply_oklch_selective_color_full_cpu(
    rgb: [f32; 3],
    has_hsl: bool,
    sat_bands: &[f32; 8],
    lum_bands: &[f32; 8],
    hue_shift_bands_deg: &[f32; 8],
    working_is_rec2020: bool,
    output_space: OutputColorSpace,
) -> [f32; 3] {
    if !has_hsl {
        return rgb;
    }
    let luts = TransferLutRefs::resolve();
    let clamped = rgb.map(|c| c.clamp(0.0, 1.0));
    let lab = working_color_to_oklab_with_luts(clamped, working_is_rec2020, luts);
    let Some(new_lab) =
        transform_oklab_selective_bands(lab, sat_bands, lum_bands, hue_shift_bands_deg, luts)
    else {
        return rgb;
    };
    gamut_safe_oklab_to_working_rgb_with_luts(new_lab, working_is_rec2020, output_space, luts)
}

/// Evaluates 8-band `OKLCH` hue shifts + H-K chroma compensation across 8 pixels (`wide::f32x8`).
#[must_use]
pub fn apply_oklch_selective_color_block_simd(
    pixels: &[[f32; RGB_CHANNELS]; SIMD_LANES],
    sat_bands: &[f32; 8],
    lum_bands: &[f32; 8],
    hue_shift_bands_deg: &[f32; 8],
    output_space: OutputColorSpace,
) -> [[f32; RGB_CHANNELS]; SIMD_LANES] {
    let labs: [[f32; 3]; SIMD_LANES] =
        std::array::from_fn(|i| output_rgb_to_oklab_cpu(pixels[i], output_space));
    let l_v = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| labs[i][0]));
    let a_v = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| labs[i][1]));
    let b_v = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| labs[i][2]));
    let c_sq = a_v * a_v + b_v * b_v;
    let chroma_v = c_sq.sqrt();
    let chroma_arr = chroma_v.to_array();

    let (mut c_scale_a, mut lum_delta_a, mut hue_deg_a) = (
        [1.0_f32; SIMD_LANES],
        [0.0_f32; SIMD_LANES],
        [0.0_f32; SIMD_LANES],
    );
    let mut active = [false; SIMD_LANES];
    for lane in 0..SIMD_LANES {
        let c = chroma_arr[lane];
        if c <= OKLCH_NEUTRAL_CHROMA_FLOOR {
            continue;
        }
        let w = oklch_band_weights(oklab_hue_deg(labs[lane]));
        let (mut sa, mut la, mut ha) = (0.0_f32, 0.0_f32, 0.0_f32);
        for k in 0..8 {
            sa += w[k] * sat_bands[k];
            la += w[k] * lum_bands[k];
            ha += w[k] * hue_shift_bands_deg[k].clamp(-MAX_HUE_SHIFT_DEG, MAX_HUE_SHIFT_DEG);
        }
        if sa.abs() < OKLCH_SELECTIVE_EPSILON
            && la.abs() < OKLCH_SELECTIVE_EPSILON
            && ha.abs() < OKLCH_HUE_SHIFT_EPSILON_DEG
        {
            continue;
        }
        active[lane] = true;
        let nt = smoothstep(OKLCH_NEUTRAL_CHROMA_FLOOR, OKLCH_NEUTRAL_CHROMA_FULL, c);
        let sw = oklch_skin_protection_weight_cpu(labs[lane]);
        let sg = if sa >= 0.0 {
            OKLCH_SAT_POS_GAIN
                * (1.0 - OKLCH_SKIN_HSL_SAT_ATTENUATION * f32::from(u8::from(sa > 0.0)) * sw)
        } else {
            OKLCH_SAT_NEG_GAIN
        };
        c_scale_a[lane] = (1.0 + sa * sg * nt).max(0.0);
        lum_delta_a[lane] = la * OKLCH_LUM_GAIN * nt * (1.0 - 0.50 * sw);
        hue_deg_a[lane] = ha;
    }

    let c_scale_v = f32x8::from(c_scale_a);
    let c_after_v = chroma_v * c_scale_v;
    let l_hk_v = oklch_hk_compensate_lightness_simd(l_v, chroma_v, c_after_v);
    let l_env_v = f32x8::splat(4.0) * l_hk_v * (f32x8::ONE - l_hk_v);
    let new_l_v = (l_hk_v + f32x8::from(lum_delta_a) * l_env_v)
        .max(f32x8::ZERO)
        .min(f32x8::ONE);

    let eps_sq = f32x8::splat(OKLCH_HUE_SHIFT_CHROMA_EPS * OKLCH_HUE_SHIFT_CHROMA_EPS);
    let hue_taper = c_sq / (c_sq + eps_sq);
    let rad_v = f32x8::from(hue_deg_a) * hue_taper * f32x8::splat(DEG_TO_RAD);
    let (sin_v, cos_v) = (rad_v.sin(), rad_v.cos());
    let scaled_a = a_v * c_scale_v;
    let scaled_b = b_v * c_scale_v;
    let rot_a = (scaled_a * cos_v - scaled_b * sin_v).to_array();
    let rot_b = (scaled_a * sin_v + scaled_b * cos_v).to_array();
    let new_l_a = new_l_v.to_array();

    std::array::from_fn(|lane| {
        if active[lane] {
            gamut_safe_oklab_to_output_rgb([new_l_a[lane], rot_a[lane], rot_b[lane]], output_space)
        } else {
            pixels[lane]
        }
    })
}

/// Applies `3×3` chroma-guided bilateral `(a, b)` smoothing in low-chroma (`C < 0.06`) shadows
/// before 8-band `OKLCH` hue shifts so noisy neutral shadows never fracture into rainbow specks.
pub fn smooth_oklab_chroma_3x3_cpu(
    lab_plane: &mut [[f32; RGB_CHANNELS]],
    width: usize,
    height: usize,
) {
    const LOW_CHROMA_SMOOTH_CEIL: f32 = 0.060;
    const LUMA_SIGMA_INV_SQ: f32 = 1.0 / (2.0 * 0.08 * 0.08);
    if width < 2 || height < 2 || lab_plane.len() < width.saturating_mul(height) {
        return;
    }
    let src = lab_plane.to_vec();
    for y in 0..height {
        for x in 0..width {
            let center = src[y * width + x];
            let c0 = oklab_chroma_fast(center[1], center[2]);
            if c0 >= LOW_CHROMA_SMOOTH_CEIL {
                continue;
            }
            let blend = 1.0 - smoothstep(0.012, LOW_CHROMA_SMOOTH_CEIL, c0);
            let (mut sum_a, mut sum_b, mut sum_w) = (0.0_f32, 0.0_f32, 0.0_f32);
            for dy in -1_isize..=1 {
                let ny = (y.cast_signed() + dy)
                    .clamp(0, height.saturating_sub(1).cast_signed())
                    .cast_unsigned();
                for dx in -1_isize..=1 {
                    let nx = (x.cast_signed() + dx)
                        .clamp(0, width.saturating_sub(1).cast_signed())
                        .cast_unsigned();
                    let n = src[ny * width + nx];
                    let dl = n[0] - center[0];
                    let w = (-dl * dl * LUMA_SIGMA_INV_SQ).exp();
                    sum_a += n[1] * w;
                    sum_b += n[2] * w;
                    sum_w += w;
                }
            }
            if sum_w > 1.0e-6 {
                let idx = y * width + x;
                lab_plane[idx][1] = center[1] + (sum_a / sum_w - center[1]) * blend;
                lab_plane[idx][2] = center[2] + (sum_b / sum_w - center[2]) * blend;
            }
        }
    }
}

/// Applies Beer-Lambert Color Chrome absorption directly in `OKLab`, matching
/// `apply_subtractive_color_chrome_lab` in `oklch_grading.tmpl.wgsl`.
#[inline]
#[must_use]
fn apply_subtractive_color_chrome_lab_cpu(
    lab: [f32; 3],
    cc_strength: f32,
    cc_blue: f32,
) -> Option<[f32; 3]> {
    if cc_strength <= COLOR_CHROME_EPSILON && cc_blue <= COLOR_CHROME_EPSILON {
        return None;
    }
    let chroma = oklab_chroma_fast(lab[1], lab[2]);
    if chroma <= OKLCH_NEUTRAL_CHROMA_FLOOR {
        return None;
    }
    let hue_deg = oklab_hue_deg(lab);
    let skin_w = if lab[0] > OKLCH_SKIN_LUMA_MIN
        && lab[0] < OKLCH_SKIN_LUMA_MAX
        && chroma < OKLCH_SKIN_CHROMA_MAX_CAP
    {
        oklch_skin_weight_from_lch(lab[0], chroma, hue_deg)
    } else {
        0.0
    };
    let yellow_w = oklch_raised_cosine_weight(
        hue_deg,
        COLOR_CHROME_YELLOW_CENTER_DEG,
        COLOR_CHROME_YELLOW_HALF_WIDTH_DEG,
    );
    let shadow_gate = smoothstep(0.08, 0.42, lab[0]);
    let w_dye = ((1.0 - 0.88 * skin_w) * (1.0 - 0.88 * yellow_w) * shadow_gate).clamp(0.0, 1.0);

    let c_norm = chroma * COLOR_CHROME_CHROMA_NORM;
    let blue_win = oklch_raised_cosine_weight(
        hue_deg,
        COLOR_CHROME_BLUE_CENTER_DEG,
        COLOR_CHROME_BLUE_HALF_WIDTH_DEG,
    );
    let b_excess = (-lab[2] * COLOR_CHROME_CHROMA_NORM).max(0.0) * blue_win * shadow_gate;

    let scale = (-cc_strength.max(0.0) * c_norm * c_norm * w_dye).exp()
        * (-cc_blue.max(0.0) * b_excess * b_excess).exp();
    let clamped_scale = scale.clamp(0.35, 1.0);
    let l_scale = clamped_scale.powf(COLOR_CHROME_ABSORPTION_EXP_SCALE);
    let c_scale = clamped_scale.powf(COLOR_CHROME_CHROMA_RETENTION_EXP);
    let out = [lab[0] * l_scale, lab[1] * c_scale, lab[2] * c_scale];
    let changed = out[0].to_bits() != lab[0].to_bits()
        || out[1].to_bits() != lab[1].to_bits()
        || out[2].to_bits() != lab[2].to_bits();
    changed.then_some(out)
}

#[must_use]
pub fn split_hue_unit_oklab_dir(hue_deg: f32, saturation: f32) -> [f32; 2] {
    if saturation <= 0.0 {
        return [0.0, 0.0];
    }
    let rad = hue_deg * DEG_TO_RAD;
    let probe = [
        0.5 + SPLIT_WHEEL_PROBE_AMP * rad.cos(),
        0.5 + SPLIT_WHEEL_PROBE_AMP * (rad - SPLIT_WHEEL_PHASE_OFFSET).cos(),
        0.5 + SPLIT_WHEEL_PROBE_AMP * (rad + SPLIT_WHEEL_PHASE_OFFSET).cos(),
    ];
    let lab = srgb_to_oklab_cpu(probe);
    let len = oklab_chroma_fast(lab[1], lab[2]).max(1e-6);
    [lab[1] / len, lab[2] / len]
}

/// Applies `OKLab` print split-toning directly in `OKLab`, matching `apply_split_toning_lab`
/// in `oklch_grading.tmpl.wgsl`.
#[inline]
#[must_use]
fn apply_oklab_split_toning_lab_cpu(
    lab: [f32; 3],
    (sh_sat, hi_sat, balance): (f32, f32, f32),
    sh_dir: [f32; 2],
    hi_dir: [f32; 2],
) -> Option<[f32; 3]> {
    let l = lab[0];
    if l <= SPLIT_OKLAB_BLACK_FLOOR || l >= SPLIT_OKLAB_WHITE_CEIL {
        return None;
    }
    let skin_guard = 1.0 - SPLIT_SKIN_ATTENUATION * oklch_skin_protection_weight_cpu(lab);
    let midpoint = (SPLIT_OKLAB_MIDPOINT + balance * SPLIT_OKLAB_BALANCE_SCALE).clamp(0.15, 0.85);
    let black_anchor = smoothstep(SPLIT_OKLAB_BLACK_FLOOR, SPLIT_OKLAB_BLACK_FULL, l);
    let shadow_cone = (l / SPLIT_OKLAB_SHADOW_CONE_REF_LUMA).clamp(0.0, 1.0);
    let white_anchor = 1.0
        - smoothstep(
            SPLIT_OKLAB_WHITE_TAPER_START,
            SPLIT_OKLAB_WHITE_TAPER_END,
            l,
        );

    let shadow_w = black_anchor
        * shadow_cone
        * (1.0
            - smoothstep(
                (midpoint - SPLIT_OKLAB_TRANSITION_SPAN).max(0.02),
                (midpoint + 0.04).min(0.95),
                l,
            ))
        * skin_guard;
    let highlight_w = white_anchor
        * smoothstep(
            (midpoint - 0.04).max(0.05),
            (midpoint + SPLIT_OKLAB_TRANSITION_SPAN).min(0.92),
            l,
        )
        * skin_guard;

    let mut da = 0.0_f32;
    let mut db = 0.0_f32;
    if sh_sat > 0.0 && shadow_w > 0.0 {
        let amp = (sh_sat * shadow_w).clamp(0.0, 1.0) * SPLIT_OKLAB_CHROMA_SCALE;
        da += sh_dir[0] * amp;
        db += sh_dir[1] * amp;
    }
    if hi_sat > 0.0 && highlight_w > 0.0 {
        let amp = (hi_sat * highlight_w).clamp(0.0, 1.0) * SPLIT_OKLAB_CHROMA_SCALE;
        da += hi_dir[0] * amp;
        db += hi_dir[1] * amp;
    }
    Some([l, lab[1] + da, lab[2] + db])
}

#[inline]
pub(super) fn apply_oklab_split_toning_with_luts(
    rgb: [f32; 3],
    (sh_sat, hi_sat, balance): (f32, f32, f32),
    sh_dir: [f32; 2],
    hi_dir: [f32; 2],
    working_is_rec2020: bool,
    output_space: OutputColorSpace,
    luts: TransferLutRefs,
) -> [f32; 3] {
    if sh_sat <= 0.0 && hi_sat <= 0.0 {
        return rgb;
    }
    let clamped = rgb.map(|c| c.clamp(0.0, 1.0));
    let lab = working_color_to_oklab_with_luts(clamped, working_is_rec2020, luts);
    let Some(out_lab) =
        apply_oklab_split_toning_lab_cpu(lab, (sh_sat, hi_sat, balance), sh_dir, hi_dir)
    else {
        return rgb;
    };
    gamut_safe_oklab_to_working_rgb_with_luts(out_lab, working_is_rec2020, output_space, luts)
        .map(|c| c.clamp(0.0, 1.0))
}

/// Borrowed 8-band `OKLCH` selective color arrays for chained grading.
#[derive(Debug, Clone, Copy)]
pub(crate) struct HslBandRefs<'a> {
    pub(crate) sat: &'a [f32; 8],
    pub(crate) lum: &'a [f32; 8],
    pub(crate) hue: &'a [f32; 8],
}

/// Split-toning configuration evaluated inside [`apply_chained_oklab_pre_sat_cpu`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct ChainedSplitToningParams {
    pub(crate) shadow_saturation: f32,
    pub(crate) highlight_saturation: f32,
    pub(crate) balance: f32,
    pub(crate) shadow_dir: [f32; 2],
    pub(crate) highlight_dir: [f32; 2],
}

/// Parameters for [`apply_chained_oklab_pre_sat_cpu`], mirroring `apply_chained_oklab_grading`
/// in `oklch_grading.tmpl.wgsl` inside a single `OKLab -> working_rgb` gamut projection.
#[derive(Clone, Copy)]
pub(crate) struct ChainedOklabPreSatParams<'a> {
    pub(crate) hsl_bands: Option<HslBandRefs<'a>>,
    pub(crate) color_curves_lut: Option<&'a crate::color_science::PackedColorCurvesLut>,
    pub(crate) guided_oklab_model: Option<crate::color_science::GuidedOklabLinearModel>,
    pub(crate) guided_oklab_strength: f32,
    pub(crate) cc_strength: f32,
    pub(crate) cc_blue: f32,
    pub(crate) chained_split: Option<ChainedSplitToningParams>,
    pub(crate) working_is_rec2020: bool,
    pub(crate) output_space: OutputColorSpace,
    pub(crate) luts: TransferLutRefs,
}

const CHROMA_CURVE_SCALE_MAX: f32 = 4.0;

/// Evaluates chained `OKLab` guided pre-smoothing + HSL selective color + `C/Y` & `C/C` chroma
/// curves + Color Chrome (+ optional split toning when saturation and chemical toning are inactive)
/// in a single gamut projection, matching `apply_chained_oklab_grading` in `oklch_grading.tmpl.wgsl`.
#[inline]
#[must_use]
pub(crate) fn apply_chained_oklab_pre_sat_cpu(
    rgb: [f32; 3],
    params: &ChainedOklabPreSatParams<'_>,
) -> [f32; 3] {
    let has_cc = params.cc_strength > COLOR_CHROME_EPSILON || params.cc_blue > COLOR_CHROME_EPSILON;
    let has_chroma_curves = params
        .color_curves_lut
        .is_some_and(|lut| lut.has_chroma_curves);
    if params.hsl_bands.is_none() && !has_chroma_curves && !has_cc && params.chained_split.is_none()
    {
        return rgb;
    }
    let clamped = rgb.map(|c| c.clamp(0.0, 1.0));
    let span =
        clamped[0].max(clamped[1]).max(clamped[2]) - clamped[0].min(clamped[1]).min(clamped[2]);
    if span <= SKIN_RGB_ACHROMATIC_SPAN_MAX && params.chained_split.is_none() {
        return rgb;
    }
    let luts = params.luts;
    let mut lab = working_color_to_oklab_with_luts(clamped, params.working_is_rec2020, luts);
    let mut modified = false;
    if span > SKIN_RGB_ACHROMATIC_SPAN_MAX {
        if let Some(model) = params.guided_oklab_model {
            let [guided_a, guided_b] = model.evaluate_ab_at_luma(lab[0]);
            let strength = params.guided_oklab_strength;
            lab[1] += (guided_a - lab[1]) * strength;
            lab[2] += (guided_b - lab[2]) * strength;
            modified = true;
        }
        if let Some(bands) = params.hsl_bands
            && let Some(hsl_lab) =
                transform_oklab_selective_bands(lab, bands.sat, bands.lum, bands.hue, luts)
        {
            lab = hsl_lab;
            modified = true;
        }
        if let Some(lut) = params.color_curves_lut.filter(|lut| lut.has_chroma_curves) {
            let chroma_cc = oklab_chroma_fast(lab[1], lab[2]);
            if chroma_cc > OKLCH_NEUTRAL_CHROMA_FLOOR {
                let scale = (lut.sample_c_by_y(lab[0]) * lut.sample_c_by_c(chroma_cc))
                    .clamp(0.0, CHROMA_CURVE_SCALE_MAX);
                if (scale - 1.0).abs() > OKLCH_SELECTIVE_EPSILON {
                    lab[1] *= scale;
                    lab[2] *= scale;
                    modified = true;
                }
            }
        }
    }
    if has_cc
        && let Some(cc_lab) =
            apply_subtractive_color_chrome_lab_cpu(lab, params.cc_strength, params.cc_blue)
    {
        lab = cc_lab;
        modified = true;
    }
    if let Some(split) = params.chained_split
        && let Some(split_lab) = apply_oklab_split_toning_lab_cpu(
            lab,
            (
                split.shadow_saturation,
                split.highlight_saturation,
                split.balance,
            ),
            split.shadow_dir,
            split.highlight_dir,
        )
    {
        lab = split_lab;
        modified = true;
    }
    if modified {
        gamut_safe_oklab_to_working_rgb_with_luts(
            lab,
            params.working_is_rec2020,
            params.output_space,
            luts,
        )
        .map(|c| c.clamp(0.0, 1.0))
    } else {
        rgb
    }
}
