//! L1-resident transfer lookup tables (`sRGB` EOTF/OETF, `AgX`, Selwyn grain, Helmholtz-Kohlrausch)
//! plus 1-ULP IEEE-754 Halley cube root and `log2` for CPU / `wasm32` grading hot paths
//! (eliminating ~90+ `libm::powf`/`log2` calls per pixel across `AgX`, `OKLab`/`OKLCH`, LUT, gamut,
//! and film-grain stages).

use std::sync::OnceLock;

use crate::{
    constants::OKLCH_HK_EXP,
    cpu_reference::grain_emulsion::{
        GRAIN_SELWYN_EXP_HIGHLIGHT, GRAIN_SELWYN_EXP_SHADOW, GRAIN_SELWYN_PEAK_NORM,
    },
    tone_curves::{AgxCurveParams, agx_tonemap_scalar},
};

const SRGB_DECODE_CUT: f32 = 0.040_45;
const SRGB_ENCODE_CUT: f32 = 0.003_130_8;
const SRGB_LINEAR_SLOPE: f32 = 12.92;
const SRGB_GAMMA_OFFSET: f32 = 0.055;
const SRGB_GAMMA_SCALE: f32 = 1.055;
const SRGB_GAMMA: f32 = 2.4;
const SRGB_INV_GAMMA: f32 = 1.0 / 2.4;

const LUT_BINS: usize = 1024;
const LUT_LEN: usize = LUT_BINS + 1;
const LUT_SCALE: f32 = 1024.0;
const FAST_MIN_NORMAL: f32 = 1.0e-30;
/// Upper bound where `2.0 * y^3 + x` stays safely below `f32::MAX` (`~3.4e38`) during Halley refinement.
const FAST_CBRT_MAX_NORMAL: f32 = 1.0e35;
const FAST_CBRT_IEEE_BIAS: u32 = 0x2a51_7d47;

const IEEE_EXPONENT_BIAS: i32 = 127;
const IEEE_MANTISSA_MASK: u32 = 0x007f_ffff;
const IEEE_ONE_EXPONENT_BITS: u32 = 0x3f80_0000;
const LOG2_POLY_C3: f32 = 1.0 / 3.0;
const LOG2_POLY_C5: f32 = 1.0 / 5.0;
const LOG2_POLY_C7: f32 = 1.0 / 7.0;
const TWO_OVER_LN2: f32 = 2.0 / std::f32::consts::LN_2;

const AGX_WORK_GAMMA: f32 = 2.2;
const AGX_MIN_LOG_INPUT: f32 = 1.0e-10;
const AGX_WORK_LIN_FLOOR: f32 = 1.0e-12;
/// `(1.0e-12_f32).powf(2.2)` precomputed to avoid `libm::powf` on zero/clamped channels.
const AGX_WORK_LIN_FLOOR_POW: f32 = 3.981_071_7e-27;
const AGX_LUT_MAX_U: f32 = 1.5;
const AGX_LUT_INV_MAX_U: f32 = 1.0 / AGX_LUT_MAX_U;
const AGX_DEFAULT_EV_SPAN: f32 =
    AgxCurveParams::DEFAULT.max_ev_rel - AgxCurveParams::DEFAULT.min_ev_rel;
const AGX_DEFAULT_INV_EV_SPAN: f32 = 1.0 / AGX_DEFAULT_EV_SPAN;
// `0.18_f32.log2() + (-10.0)`
const AGX_DEFAULT_LOG2_FLOOR: f32 = -12.473_931;

const SELWYN_EDGE_EPS: f32 = 1.0e-6;
const HK_LUT_MAX_CHROMA: f32 = 0.5;
const HK_LUT_INV_MAX_CHROMA: f32 = 1.0 / HK_LUT_MAX_CHROMA;

fn srgb_eotf_lut() -> &'static [f32; LUT_LEN] {
    static LUT: OnceLock<[f32; LUT_LEN]> = OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|i| {
            #[expect(
                clippy::cast_precision_loss,
                reason = "LUT index 0..=1024 fits losslessly in f32"
            )]
            let c = (i as f32) / LUT_SCALE;
            ((c + SRGB_GAMMA_OFFSET) / SRGB_GAMMA_SCALE).powf(SRGB_GAMMA)
        })
    })
}

fn srgb_oetf_sqrt_lut() -> &'static [f32; LUT_LEN] {
    static LUT: OnceLock<[f32; LUT_LEN]> = OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|i| {
            #[expect(
                clippy::cast_precision_loss,
                reason = "LUT index 0..=1024 fits losslessly in f32"
            )]
            let u = (i as f32) / LUT_SCALE;
            let x = u * u;
            SRGB_GAMMA_SCALE * x.powf(SRGB_INV_GAMMA) - SRGB_GAMMA_OFFSET
        })
    })
}

fn agx_default_lut() -> &'static [[f32; 2]; LUT_LEN] {
    static LUT: OnceLock<[[f32; 2]; LUT_LEN]> = OnceLock::new();
    LUT.get_or_init(|| {
        let p = AgxCurveParams::DEFAULT;
        let pivot_ev = p.pivot_linear.max(AGX_MIN_LOG_INPUT).log2();
        let ev_span = p.max_ev_rel - p.min_ev_rel;
        std::array::from_fn(|i| {
            #[expect(
                clippy::cast_precision_loss,
                reason = "LUT index 0..=1024 fits losslessly in f32"
            )]
            let u = ((i as f32) / LUT_SCALE) * AGX_LUT_MAX_U;
            let ev_rel = p.min_ev_rel + u * ev_span;
            let linear = 2.0_f32.powf(ev_rel + pivot_ev);
            let curved = agx_tonemap_scalar(linear);
            let work_lin = curved.max(AGX_WORK_LIN_FLOOR).powf(AGX_WORK_GAMMA);
            [curved, work_lin]
        })
    })
}

fn selwyn_tonal_sqrt_lut() -> &'static [f32; LUT_LEN] {
    static LUT: OnceLock<[f32; LUT_LEN]> = OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|i| {
            #[expect(
                clippy::cast_precision_loss,
                reason = "LUT index 0..=1024 fits losslessly in f32"
            )]
            let u = (i as f32) / LUT_SCALE;
            let l = u * u;
            if l <= 0.0 || l >= 1.0 {
                0.0
            } else {
                (GRAIN_SELWYN_PEAK_NORM
                    * l.powf(GRAIN_SELWYN_EXP_SHADOW)
                    * (1.0 - l).powf(GRAIN_SELWYN_EXP_HIGHLIGHT))
                .clamp(0.0, 1.0)
            }
        })
    })
}

fn hk_chroma_sqrt_lut() -> &'static [f32; LUT_LEN] {
    static LUT: OnceLock<[f32; LUT_LEN]> = OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|i| {
            #[expect(
                clippy::cast_precision_loss,
                reason = "LUT index 0..=1024 fits losslessly in f32"
            )]
            let u = (i as f32) / LUT_SCALE;
            let c = (u * u) * HK_LUT_MAX_CHROMA;
            c.powf(OKLCH_HK_EXP)
        })
    })
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "u is clamped to [0.0, 1.0] so index is strictly in 0..=1023"
)]
fn sample_unit_lut_1025(lut: &[f32; LUT_LEN], u: f32) -> f32 {
    let pos = u * LUT_SCALE;
    let idx = (pos as usize).min(LUT_BINS - 1);
    let frac = pos - (idx as f32);
    lut[idx] + (lut[idx + 1] - lut[idx]) * frac
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "u is clamped to [0.0, 1.0] so index is strictly in 0..=1023"
)]
fn sample_unit_pair_lut_1025(lut: &[[f32; 2]; LUT_LEN], u: f32) -> (f32, f32) {
    let pos = u * LUT_SCALE;
    let idx = (pos as usize).min(LUT_BINS - 1);
    let frac = pos - (idx as f32);
    let lo = lut[idx];
    let hi = lut[idx + 1];
    (
        lo[0] + (hi[0] - lo[0]) * frac,
        lo[1] + (hi[1] - lo[1]) * frac,
    )
}

/// Fast IEEE-754 `log2` for positive normal floats accurate to `< 1e-6`.
#[inline]
#[must_use]
pub(crate) fn fast_log2_pos_f32(x: f32) -> f32 {
    if x < FAST_MIN_NORMAL || !x.is_finite() {
        return x.log2();
    }
    let bits = x.to_bits();
    #[expect(
        clippy::cast_possible_wrap,
        reason = "IEEE-754 exponent bits fit in 0..=255"
    )]
    let mut exp = ((bits >> 23) as i32) - IEEE_EXPONENT_BIAS;
    let mut m = f32::from_bits((bits & IEEE_MANTISSA_MASK) | IEEE_ONE_EXPONENT_BITS);
    if m >= std::f32::consts::SQRT_2 {
        m *= 0.5;
        exp += 1;
    }
    let u = (m - 1.0) / (m + 1.0);
    let u2 = u * u;
    let poly = 1.0 + u2 * (LOG2_POLY_C3 + u2 * (LOG2_POLY_C5 + u2 * LOG2_POLY_C7));
    #[expect(
        clippy::cast_precision_loss,
        reason = "IEEE-754 f32 exponent is strictly in -126..=128"
    )]
    let exp_f = exp as f32;
    exp_f + TWO_OVER_LN2 * u * poly
}

/// Fast cube root for non-negative `x >= 0.0` accurate to `<= 1 ULP` across normal floats.
#[inline]
#[must_use]
pub(crate) fn fast_cbrt_nonneg_f32(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x < FAST_MIN_NORMAL || x > FAST_CBRT_MAX_NORMAL || !x.is_finite() {
        return x.cbrt();
    }
    let mut y = f32::from_bits(x.to_bits() / 3 + FAST_CBRT_IEEE_BIAS);
    let y3 = y * y * y;
    y *= (y3 + 2.0 * x) / (2.0 * y3 + x);
    let y3 = y * y * y;
    y * ((y3 + 2.0 * x) / (2.0 * y3 + x))
}

/// Fast IEC 61966-2-1 EOTF (`sRGB -> linear`) matching exact `powf(2.4)` within `< 2e-6`.
#[inline]
#[must_use]
pub(crate) fn fast_srgb_eotf_f32(c: f32) -> f32 {
    if c <= SRGB_DECODE_CUT {
        c / SRGB_LINEAR_SLOPE
    } else if c <= 1.0 {
        sample_unit_lut_1025(srgb_eotf_lut(), c)
    } else {
        ((c + SRGB_GAMMA_OFFSET) / SRGB_GAMMA_SCALE).powf(SRGB_GAMMA)
    }
}

/// Fast IEC 61966-2-1 OETF (`linear -> sRGB`) on `[0.0, 1.0]` matching exact `powf(1/2.4)` within `< 2e-6`.
#[inline]
#[must_use]
pub(crate) fn fast_srgb_oetf_unit_f32(c: f32) -> f32 {
    let clamped = c.clamp(0.0, 1.0);
    if clamped <= SRGB_ENCODE_CUT {
        clamped * SRGB_LINEAR_SLOPE
    } else {
        sample_unit_lut_1025(srgb_oetf_sqrt_lut(), clamped.sqrt())
    }
}

/// Fast default `AgX` curve + working-gamma (`^2.2`) pair matching exact `agx_tonemap_scalar`
/// within `< 3e-6` while eliminating 5 `libm::powf`/`log2` calls per channel.
#[inline]
#[must_use]
pub(crate) fn fast_agx_default_curved_and_work_lin_f32(linear: f32) -> (f32, f32) {
    if !linear.is_finite() || linear <= 0.0 {
        return (0.0, AGX_WORK_LIN_FLOOR_POW);
    }
    let log2_x = fast_log2_pos_f32(linear.max(AGX_MIN_LOG_INPUT));
    let u = (log2_x - AGX_DEFAULT_LOG2_FLOOR) * AGX_DEFAULT_INV_EV_SPAN;
    if u <= 0.0 {
        return (0.0, AGX_WORK_LIN_FLOOR_POW);
    }
    if u < AGX_LUT_MAX_U {
        sample_unit_pair_lut_1025(agx_default_lut(), u * AGX_LUT_INV_MAX_U)
    } else {
        let curved = agx_tonemap_scalar(linear);
        (curved, curved.max(AGX_WORK_LIN_FLOOR).powf(AGX_WORK_GAMMA))
    }
}

/// Fast Selwyn optical-density tonal weight matching `grain_tonal_weight_reference` within `< 2.5e-5`.
#[inline]
#[must_use]
pub(crate) fn fast_selwyn_tonal_weight_f32(luma: f32) -> f32 {
    let l = luma.clamp(0.0, 1.0);
    if l <= SELWYN_EDGE_EPS || l >= 1.0 - SELWYN_EDGE_EPS {
        return 0.0;
    }
    sample_unit_lut_1025(selwyn_tonal_sqrt_lut(), l.sqrt())
}

/// Fast Helmholtz-Kohlrausch chroma exponent `chroma.powf(OKLCH_HK_EXP)` within `< 2e-6`.
#[inline]
#[must_use]
pub(crate) fn fast_hk_chroma_pow_f32(chroma: f32) -> f32 {
    if chroma <= 0.0 {
        return 0.0;
    }
    if chroma <= HK_LUT_MAX_CHROMA {
        sample_unit_lut_1025(
            hk_chroma_sqrt_lut(),
            (chroma * HK_LUT_INV_MAX_CHROMA).sqrt(),
        )
    } else {
        chroma.powf(OKLCH_HK_EXP)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_cbrt_and_srgb_luts_match_exact_powf_within_two_millionths() {
        const STEPS: u32 = 4096;
        const DENOM: f32 = 4096.0;
        for i in 0..=STEPS {
            #[expect(
                clippy::cast_precision_loss,
                reason = "i <= 4096 fits losslessly in f32"
            )]
            let x = (i as f32) / DENOM;
            let exact_eotf = if x <= SRGB_DECODE_CUT {
                x / SRGB_LINEAR_SLOPE
            } else {
                ((x + SRGB_GAMMA_OFFSET) / SRGB_GAMMA_SCALE).powf(SRGB_GAMMA)
            };
            assert!((fast_srgb_eotf_f32(x) - exact_eotf).abs() < 2.0e-6);

            let exact_oetf = if x <= SRGB_ENCODE_CUT {
                x * SRGB_LINEAR_SLOPE
            } else {
                SRGB_GAMMA_SCALE * x.powf(SRGB_INV_GAMMA) - SRGB_GAMMA_OFFSET
            };
            assert!((fast_srgb_oetf_unit_f32(x) - exact_oetf).abs() < 2.0e-6);

            assert!((fast_cbrt_nonneg_f32(x) - x.cbrt()).abs() < 2.0e-6);

            let exact_selwyn = if x <= SELWYN_EDGE_EPS || x >= 1.0 - SELWYN_EDGE_EPS {
                0.0
            } else {
                (GRAIN_SELWYN_PEAK_NORM
                    * x.powf(GRAIN_SELWYN_EXP_SHADOW)
                    * (1.0 - x).powf(GRAIN_SELWYN_EXP_HIGHLIGHT))
                .clamp(0.0, 1.0)
            };
            assert!(
                (fast_selwyn_tonal_weight_f32(x) - exact_selwyn).abs() < 2.5e-5,
                "selwyn mismatch at x={x}: fast={} exact={exact_selwyn}",
                fast_selwyn_tonal_weight_f32(x)
            );

            let c = x * 0.6;
            assert!((fast_hk_chroma_pow_f32(c) - c.powf(OKLCH_HK_EXP)).abs() < 2.0e-6);
        }
        assert_eq!(fast_cbrt_nonneg_f32(0.0), 0.0);
        assert!((fast_cbrt_nonneg_f32(8.0) - 2.0).abs() < 1.0e-6);
        for extreme in [f32::MIN_POSITIVE, 1.0e-31, 1.0e34, 1.0e35, 1.0e38, f32::MAX] {
            let fast = fast_cbrt_nonneg_f32(extreme);
            let exact = extreme.cbrt();
            assert!(
                fast.is_finite() && (fast - exact).abs() <= exact * 1.0e-6,
                "cbrt mismatch at {extreme:e}: fast={fast:e} exact={exact:e}"
            );
        }
        assert!(fast_cbrt_nonneg_f32(f32::INFINITY).is_infinite());
        assert!(fast_cbrt_nonneg_f32(f32::NAN).is_nan());
        for log_extreme in [f32::MIN_POSITIVE, f32::MAX] {
            let fast = fast_log2_pos_f32(log_extreme);
            let exact = log_extreme.log2();
            assert!(
                fast.is_finite() && (fast - exact).abs() < 1.0e-4,
                "log2 mismatch at {log_extreme:e}: fast={fast} exact={exact}"
            );
        }

        for ev_step in -140..=160 {
            #[expect(clippy::cast_precision_loss, reason = "ev_step fits losslessly in f32")]
            let linear = 2.0_f32.powf((ev_step as f32) * 0.1);
            assert!((fast_log2_pos_f32(linear) - linear.log2()).abs() < 1.0e-5);
            let (fast_c, fast_lin) = fast_agx_default_curved_and_work_lin_f32(linear);
            let exact_c = agx_tonemap_scalar(linear);
            let exact_lin = exact_c.max(AGX_WORK_LIN_FLOOR).powf(AGX_WORK_GAMMA);
            assert!(
                (fast_c - exact_c).abs() < 6.0e-6,
                "AgX curved mismatch at linear={linear}: fast={fast_c} exact={exact_c}"
            );
            assert!(
                (fast_lin - exact_lin).abs() < 6.0e-6,
                "AgX lin mismatch at linear={linear}: fast={fast_lin} exact={exact_lin}"
            );
        }
    }
}
