//! Parallel `wide::f32x8` SIMD + Rayon CPU reference execution for the multi-scale Burt-Adelson
//! `B3`-spline log2-luminance, EIGF tone-equalizer, Wiener clarity, and red-transmission halation
//! pyramid (`src/shaders/multiscale_pyramid.tmpl.wgsl`).

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use wide::f32x8;

use super::{
    CLARITY_ACTIVE_EPS, HALATION_EXPOSURE_GAIN_FLOOR, MultiscalePyramidConfig,
    MultiscalePyramidDomain,
    filters::{
        ExpandStepInputs, convolve_b3_same_3ch, expand_and_accumulate_step, reduce_octave_b3,
    },
};
use crate::{
    constants::{
        RGB_CHANNELS, SRGB_EOTF_CUT, SRGB_EOTF_GAMMA, SRGB_EOTF_LINEAR_SLOPE, SRGB_EOTF_OFFSET,
        SRGB_EOTF_SCALE, SRGB_GAMMA_OFFSET, SRGB_GAMMA_SCALE, SRGB_INV_GAMMA, SRGB_LINEAR_CUT,
        SRGB_LINEAR_SLOPE, TONE_EQ_ACTIVE_EPS, TONE_EQ_CHROMA_LIFT_SPAN_EV,
        TONE_EQ_CHROMA_LIFT_START_EV, TONE_EQ_CHROMA_SHADOW_SPAN_EV,
        TONE_EQ_CHROMA_SHADOW_START_EV, TONE_EQ_EIGF_EPSILON, TONE_EQ_HIGHLIGHT_MAX_EV,
        TONE_EQ_HIGHLIGHT_SPAN_EV, TONE_EQ_HIGHLIGHT_START_EV, TONE_EQ_MAX_DELTA_EV,
        TONE_EQ_SHADOW_CHROMA_MAX_DESAT, TONE_EQ_SHADOW_MAX_EV, TONE_EQ_SHADOW_PIVOT_EV,
        TONE_EQ_SHADOW_SPAN_EV,
    },
    recipe::FilmRecipe,
};

pub(super) const SIMD_LANES: usize = 8;
#[cfg(not(target_arch = "wasm32"))]
const MIN_PARALLEL_PIXELS: usize = 65_536;

const LOG_LUMA_FLOOR: f32 = 1.0 / 16_384.0;
const LN2_SQ: f32 = std::f32::consts::LN_2 * std::f32::consts::LN_2;

const HALATION_TRANS_WEIGHTS: [f32; 3] = [0.75, 0.22, 0.03];
const HALATION_KNEE_THRESHOLD: f32 = 0.55;
const HALATION_KNEE_SOFTNESS: f32 = 0.35;
const HALATION_APPLY_GAIN: f32 = 0.72;

const CLARITY_WIENER_K: f32 = 6.0;
const CLARITY_MIN_LUMA_FOR_LOG_VAR: f32 = 0.008;
const CLARITY_DETAIL_SIGMA_EV: f32 = 1.15;
const CLARITY_GAIN_SCALE: f32 = 0.85;

const EIGF_LUT_INTERVALS_F32: f32 = 32.0;
const EIGF_LUT_STEP_INV: f32 = 4.0;
const EIGF_LUT_MAX_IDX: usize = 31;
const EIGF_LUT_MIN_EV: f32 = -8.0;
const SMOOTHSTEP_CUBIC_COEFF: f32 = 3.0;
const EIGF_LUT: [f32; 33] = [
    1.267_123_5,
    1.246_448_2,
    1.221_564_2,
    1.192_091_8,
    1.157_808_3,
    1.118_689_4,
    1.074_915_6,
    1.026_839_9,
    0.974_927_4,
    0.919_689_7,
    0.861_635,
    0.801_243,
    0.738_963_6,
    0.675_231_1,
    0.610_484_3,
    0.545_184_3,
    0.479_820_5,
    0.414_896_9,
    0.350_896_5,
    0.288_229_1,
    0.227_180_5,
    0.167_883_7,
    0.110_336_2,
    0.054_466_9,
    0.000_240_9,
    -0.052_233_9,
    -0.102_639_9,
    -0.150_457_2,
    -0.195_048_5,
    -0.235_792_9,
    -0.272_217_5,
    -0.304_082_7,
    -0.331_401_6,
];

#[inline]
pub(super) fn load8(s: &[f32], off: usize) -> f32x8 {
    let mut tmp = [0.0_f32; SIMD_LANES];
    tmp.copy_from_slice(&s[off..off + SIMD_LANES]);
    f32x8::from(tmp)
}

#[inline]
fn iec_eotf_ext(enc: f32) -> f32 {
    if enc <= 0.0 {
        0.0
    } else if enc <= SRGB_EOTF_CUT {
        enc / SRGB_EOTF_LINEAR_SLOPE
    } else {
        ((enc + SRGB_EOTF_OFFSET) / SRGB_EOTF_SCALE).powf(SRGB_EOTF_GAMMA)
    }
}

#[inline]
fn iec_oetf_ext(lin: f32) -> f32 {
    if lin <= 0.0 {
        0.0
    } else if lin <= SRGB_LINEAR_CUT {
        lin * SRGB_LINEAR_SLOPE
    } else {
        SRGB_GAMMA_SCALE * lin.powf(SRGB_INV_GAMMA) - SRGB_GAMMA_OFFSET
    }
}

#[inline]
pub(super) fn decode_px(rgb: [f32; 3], domain: MultiscalePyramidDomain) -> [f32; 3] {
    match domain {
        MultiscalePyramidDomain::Linear => rgb,
        MultiscalePyramidDomain::SrgbOetf => rgb.map(iec_eotf_ext),
        MultiscalePyramidDomain::Log2Curve => rgb.map(|c| (c.max(0.0).exp2() - 1.0).max(0.0)),
    }
}

#[inline]
pub(super) fn encode_px(lin: [f32; 3], domain: MultiscalePyramidDomain) -> [f32; 3] {
    match domain {
        MultiscalePyramidDomain::Linear => lin,
        MultiscalePyramidDomain::SrgbOetf => lin.map(iec_oetf_ext),
        MultiscalePyramidDomain::Log2Curve => lin.map(|c| (c.max(0.0) + 1.0).log2()),
    }
}

#[inline]
pub(super) fn eigf_ab(mu: f32, m2: f32) -> [f32; 2] {
    let variance = (m2 - mu * mu).max(0.0);
    let a = variance / (variance + TONE_EQ_EIGF_EPSILON);
    [a, (1.0 - a) * mu]
}

fn extract_l0_chunk(
    raw_out: &mut [[f32; 2]],
    l0_out: &mut [[f32; 3]],
    src_in: &[[f32; 3]],
    cfg: &MultiscalePyramidConfig,
) {
    let hal_gain = if cfg.halation_exposure_gain > HALATION_EXPOSURE_GAIN_FLOOR {
        cfg.halation_exposure_gain
    } else {
        1.0
    };
    for (ro, (lo, &px)) in raw_out.iter_mut().zip(l0_out.iter_mut().zip(src_in.iter())) {
        let lin = decode_px(px, cfg.domain);
        let pos = lin.map(|v| v.max(0.0));
        let y_lin = cfg.luma_weights[0] * pos[0]
            + cfg.luma_weights[1] * pos[1]
            + cfg.luma_weights[2] * pos[2];
        let l_val = y_lin.max(LOG_LUMA_FLOOR).log2();
        let hal_pos = crate::color_science::apply_pre_halation_highlight_boost_rgb(
            pos,
            cfg.halation_highlight_boost,
        );
        let e_trans = (HALATION_TRANS_WEIGHTS[0] * hal_pos[0]
            + HALATION_TRANS_WEIGHTS[1] * hal_pos[1]
            + HALATION_TRANS_WEIGHTS[2] * hal_pos[2])
            * hal_gain;
        let ex = (e_trans - HALATION_KNEE_THRESHOLD).max(0.0);
        let h_val = ((ex * ex) / (ex + HALATION_KNEE_SOFTNESS)) / hal_gain;
        *ro = [l_val, y_lin];
        *lo = [l_val, l_val * l_val, h_val];
    }
}

fn extract_l0_samples(
    plane: &[[f32; 3]],
    cfg: &MultiscalePyramidConfig,
) -> (Vec<[f32; 2]>, Vec<[f32; 3]>) {
    let n = plane.len();
    let mut raw_l0 = vec![[0.0_f32; 2]; n];
    let mut unsmoothed = vec![[0.0_f32; 3]; n];
    #[cfg(not(target_arch = "wasm32"))]
    if n >= MIN_PARALLEL_PIXELS {
        raw_l0
            .par_chunks_mut(256)
            .zip(unsmoothed.par_chunks_mut(256).zip(plane.par_chunks(256)))
            .for_each(|(raw_out, (l0_out, src_in))| {
                extract_l0_chunk(raw_out, l0_out, src_in, cfg);
            });
        return (raw_l0, unsmoothed);
    }
    extract_l0_chunk(&mut raw_l0, &mut unsmoothed, plane, cfg);
    (raw_l0, unsmoothed)
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "clamped [0.0, 32.0] EIGF LUT position fits in usize"
)]
fn eval_9band_eigf_simd(l_base: f32x8, strength: f32) -> f32x8 {
    let pos = ((l_base.max(f32x8::splat(EIGF_LUT_MIN_EV)).min(f32x8::ZERO)
        - f32x8::splat(EIGF_LUT_MIN_EV))
        * f32x8::splat(EIGF_LUT_STEP_INV))
    .max(f32x8::ZERO)
    .min(f32x8::splat(EIGF_LUT_INTERVALS_F32))
    .to_array();
    let vals = std::array::from_fn::<f32, SIMD_LANES, _>(|i| {
        let p = pos[i];
        let idx = (p.floor() as usize).min(EIGF_LUT_MAX_IDX);
        let frac = p - (idx as f32);
        EIGF_LUT[idx] + (EIGF_LUT[idx + 1] - EIGF_LUT[idx]) * frac
    });
    f32x8::splat(strength) * f32x8::from(vals)
}

#[inline]
fn smoothstep01_simd(x: f32x8) -> f32x8 {
    let t = x.max(f32x8::ZERO).min(f32x8::ONE);
    t * t * (f32x8::splat(SMOOTHSTEP_CUBIC_COEFF) - f32x8::splat(2.0) * t)
}

#[inline]
fn smoothstep01_scalar(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (SMOOTHSTEP_CUBIC_COEFF - 2.0 * t)
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "clamped [0.0, 32.0] EIGF LUT position fits in usize"
)]
fn eval_9band_eigf_scalar(l_base: f32, strength: f32) -> f32 {
    let pos = ((l_base.clamp(EIGF_LUT_MIN_EV, 0.0) - EIGF_LUT_MIN_EV) * EIGF_LUT_STEP_INV)
        .clamp(0.0, EIGF_LUT_INTERVALS_F32);
    let idx = (pos.floor() as usize).min(EIGF_LUT_MAX_IDX);
    let frac = pos - (idx as f32);
    strength * (EIGF_LUT[idx] + (EIGF_LUT[idx + 1] - EIGF_LUT[idx]) * frac)
}

/// Applies the flat-field scene-linear Tone Equalizer exposure gain (and deep-shadow chroma
/// safety roll-off on chromatic inputs) matching `multiscale_pyramid.tmpl.wgsl` when local
/// luminance equals the guided base `l_base = log2(max(Y, LOG_LUMA_FLOOR))`.
#[must_use]
pub fn apply_flat_field_tone_eq_rgb(
    linear_rgb: [f32; RGB_CHANNELS],
    luma_weights: [f32; RGB_CHANNELS],
    recipe: &FilmRecipe,
) -> [f32; RGB_CHANNELS] {
    let ltm = if recipe.local_tonemap_strength.is_finite() {
        recipe.local_tonemap_strength.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let shadows = if recipe.shadow_lift.is_finite() {
        recipe.shadow_lift.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let highlights = if recipe.highlight_rolloff.is_finite() {
        recipe.highlight_rolloff.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if ltm <= 0.0 && shadows.abs() <= TONE_EQ_ACTIVE_EPS && highlights <= TONE_EQ_ACTIVE_EPS {
        return linear_rgb;
    }
    let pos = linear_rgb.map(|v| v.max(0.0));
    let y_lin = luma_weights[0] * pos[0] + luma_weights[1] * pos[1] + luma_weights[2] * pos[2];
    let l_base = y_lin.max(LOG_LUMA_FLOOR).log2();
    let mut delta_ev = if ltm > 0.0 {
        eval_9band_eigf_scalar(l_base, ltm)
    } else {
        0.0
    };
    if shadows.abs() > TONE_EQ_ACTIVE_EPS {
        let u_sh = (-l_base - TONE_EQ_SHADOW_PIVOT_EV) / TONE_EQ_SHADOW_SPAN_EV;
        delta_ev += shadows * TONE_EQ_SHADOW_MAX_EV * smoothstep01_scalar(u_sh);
    }
    if highlights > TONE_EQ_ACTIVE_EPS {
        let u_hi = (l_base - TONE_EQ_HIGHLIGHT_START_EV) / TONE_EQ_HIGHLIGHT_SPAN_EV;
        delta_ev -= highlights * TONE_EQ_HIGHLIGHT_MAX_EV * smoothstep01_scalar(u_hi);
    }
    let delta_ev = delta_ev.clamp(-TONE_EQ_MAX_DELTA_EV, TONE_EQ_MAX_DELTA_EV);
    let gain = (delta_ev * std::f32::consts::LN_2).exp();
    let rgb = [
        linear_rgb[0] * gain,
        linear_rgb[1] * gain,
        linear_rgb[2] * gain,
    ];
    let s_lift = smoothstep01_scalar(
        (delta_ev - TONE_EQ_CHROMA_LIFT_START_EV) / TONE_EQ_CHROMA_LIFT_SPAN_EV,
    );
    let s_deep = smoothstep01_scalar(
        (-l_base - TONE_EQ_CHROMA_SHADOW_START_EV) / TONE_EQ_CHROMA_SHADOW_SPAN_EV,
    );
    let desat = TONE_EQ_SHADOW_CHROMA_MAX_DESAT * s_lift * s_deep;
    let y_out = luma_weights[0] * rgb[0] + luma_weights[1] * rgb[1] + luma_weights[2] * rgb[2];
    [
        rgb[0] + (y_out - rgb[0]) * desat,
        rgb[1] + (y_out - rgb[1]) * desat,
        rgb[2] + (y_out - rgb[2]) * desat,
    ]
}

#[inline]
fn eval_tone_eq_ev_simd(l_base: f32x8, cfg: &MultiscalePyramidConfig) -> f32x8 {
    let mut delta_ev = if cfg.local_tonemap_strength > 0.0 {
        eval_9band_eigf_simd(l_base, cfg.local_tonemap_strength)
    } else {
        f32x8::ZERO
    };
    if cfg.tone_eq_shadows != 0.0 {
        let u_sh = (-l_base - f32x8::splat(TONE_EQ_SHADOW_PIVOT_EV))
            * f32x8::splat(1.0 / TONE_EQ_SHADOW_SPAN_EV);
        delta_ev +=
            f32x8::splat(cfg.tone_eq_shadows * TONE_EQ_SHADOW_MAX_EV) * smoothstep01_simd(u_sh);
    }
    if cfg.tone_eq_highlights > 0.0 {
        let u_hi = (l_base - f32x8::splat(TONE_EQ_HIGHLIGHT_START_EV))
            * f32x8::splat(1.0 / TONE_EQ_HIGHLIGHT_SPAN_EV);
        delta_ev -= f32x8::splat(cfg.tone_eq_highlights * TONE_EQ_HIGHLIGHT_MAX_EV)
            * smoothstep01_simd(u_hi);
    }
    delta_ev
        .max(f32x8::splat(-TONE_EQ_MAX_DELTA_EV))
        .min(f32x8::splat(TONE_EQ_MAX_DELTA_EV))
}

#[inline]
fn apply_tone_eq_block(
    rgb: &mut [f32x8; 3],
    l_base: f32x8,
    cfg: &MultiscalePyramidConfig,
    ln2: f32x8,
) {
    let delta_ev = eval_tone_eq_ev_simd(l_base, cfg);
    let gain = (delta_ev * ln2).exp();
    rgb[0] *= gain;
    rgb[1] *= gain;
    rgb[2] *= gain;
    let s_lift = smoothstep01_simd(
        (delta_ev - f32x8::splat(TONE_EQ_CHROMA_LIFT_START_EV))
            * f32x8::splat(1.0 / TONE_EQ_CHROMA_LIFT_SPAN_EV),
    );
    let s_deep = smoothstep01_simd(
        (-l_base - f32x8::splat(TONE_EQ_CHROMA_SHADOW_START_EV))
            * f32x8::splat(1.0 / TONE_EQ_CHROMA_SHADOW_SPAN_EV),
    );
    let desat = f32x8::splat(TONE_EQ_SHADOW_CHROMA_MAX_DESAT) * s_lift * s_deep;
    let y_out = f32x8::splat(cfg.luma_weights[0]) * rgb[0]
        + f32x8::splat(cfg.luma_weights[1]) * rgb[1]
        + f32x8::splat(cfg.luma_weights[2]) * rgb[2];
    rgb[0] += (y_out - rgb[0]) * desat;
    rgb[1] += (y_out - rgb[1]) * desat;
    rgb[2] += (y_out - rgb[2]) * desat;
}

fn apply_final_l0_row(
    row_px: &mut [[f32; 3]],
    raw_row: &[[f32; 2]],
    exp_row: &[[f32; 4]],
    cfg: &MultiscalePyramidConfig,
) {
    let ln2 = f32x8::splat(std::f32::consts::LN_2);
    let (px_blks, px_rem) = row_px.as_chunks_mut::<SIMD_LANES>();
    let (raw_blks, raw_rem) = raw_row.as_chunks::<SIMD_LANES>();
    let (exp_blks, exp_rem) = exp_row.as_chunks::<SIMD_LANES>();

    for ((p_blk, r_blk), e_blk) in px_blks.iter_mut().zip(raw_blks.iter()).zip(exp_blks.iter()) {
        let lin_in: [[f32; 3]; SIMD_LANES] =
            std::array::from_fn(|i| decode_px(p_blk[i], cfg.domain));
        let mut rgb = [
            f32x8::from(lin_in.map(|p| p[0])),
            f32x8::from(lin_in.map(|p| p[1])),
            f32x8::from(lin_in.map(|p| p[2])),
        ];

        let l_raw = f32x8::from(r_blk.map(|r| r[0]));
        let y_lin = f32x8::from(r_blk.map(|r| r[1]));
        let a_bar = f32x8::from(e_blk.map(|e| e[0]));
        let b_bar = f32x8::from(e_blk.map(|e| e[1]));
        let hal_e = f32x8::from(e_blk.map(|e| e[2]));
        let dl = f32x8::from(e_blk.map(|e| e[3]));

        if cfg.has_tone_eq() {
            let l_base = a_bar * l_raw + b_bar;
            apply_tone_eq_block(&mut rgb, l_base, cfg, ln2);
        }
        if cfg.clarity.abs() > CLARITY_ACTIVE_EPS {
            let y_safe = y_lin.max(f32x8::splat(CLARITY_MIN_LUMA_FOR_LOG_VAR));
            let var_y = (f32x8::splat(cfg.noise_a) * y_lin.max(f32x8::splat(1.0e-4))
                + f32x8::splat(cfg.noise_b))
            .max(f32x8::splat(1.0e-10));
            let var_log = var_y / (f32x8::splat(LN2_SQ) * y_safe * y_safe);
            let dl_sq = dl * dl;
            let w_wiener = if cfg.clarity > 0.0 {
                dl_sq / (dl_sq + f32x8::splat(CLARITY_WIENER_K) * var_log)
            } else {
                f32x8::ONE
            };
            let inv_2sig2 =
                f32x8::splat(-1.0 / (2.0 * CLARITY_DETAIL_SIGMA_EV * CLARITY_DETAIL_SIGMA_EV));
            let range_guard = (dl_sq * inv_2sig2).exp();
            let c_ev = f32x8::splat(cfg.clarity * CLARITY_GAIN_SCALE) * w_wiener * dl * range_guard;
            let c_gain = (c_ev * ln2).exp();
            rgb[0] *= c_gain;
            rgb[1] *= c_gain;
            rgb[2] *= c_gain;
        }
        if cfg.halation_amount > 0.0 {
            let h_scalar = hal_e.max(f32x8::ZERO);
            let base_gain = cfg.halation_amount * HALATION_APPLY_GAIN;
            if cfg.halation_energy_conserving {
                for ch in 0..RGB_CHANNELS {
                    let hs = f32x8::splat((base_gain * cfg.halation_tint[ch].max(0.0)).max(0.0));
                    rgb[ch] = ((rgb[ch] + hs * h_scalar) / (f32x8::ONE + hs)).max(f32x8::ZERO);
                }
            } else {
                let h_pos = h_scalar * f32x8::splat(base_gain);
                rgb[0] = (rgb[0] + h_pos * f32x8::splat(cfg.halation_tint[0])).max(f32x8::ZERO);
                rgb[1] = (rgb[1] + h_pos * f32x8::splat(cfg.halation_tint[1])).max(f32x8::ZERO);
                rgb[2] = (rgb[2] + h_pos * f32x8::splat(cfg.halation_tint[2])).max(f32x8::ZERO);
            }
        }
        let ra = rgb[0].to_array();
        let ga = rgb[1].to_array();
        let ba = rgb[2].to_array();
        for i in 0..SIMD_LANES {
            p_blk[i] = encode_px([ra[i], ga[i], ba[i]], cfg.domain);
        }
    }

    for ((px, &raw), &exp0) in px_rem.iter_mut().zip(raw_rem.iter()).zip(exp_rem.iter()) {
        let mut single = [*px; SIMD_LANES];
        let raw8 = [raw; SIMD_LANES];
        let exp8 = [exp0; SIMD_LANES];
        apply_final_l0_row(&mut single, &raw8, &exp8, cfg);
        *px = single[0];
    }
}

fn invert_negative_in_pyramid_domain_in_place(
    plane_slice: &mut [[f32; RGB_CHANNELS]],
    cfg: &MultiscalePyramidConfig,
) {
    if !cfg.negative_scan.enabled {
        return;
    }
    if cfg.domain == MultiscalePyramidDomain::Linear {
        crate::color_science::apply_negative_scan_inversion_plane_simd(
            plane_slice,
            &cfg.negative_scan,
        );
        return;
    }
    for px in plane_slice.iter_mut() {
        let lin = decode_px(*px, cfg.domain);
        let inv =
            crate::color_science::apply_negative_scan_inversion_scalar_rgb(lin, &cfg.negative_scan);
        let bounded = if cfg.domain == MultiscalePyramidDomain::SrgbOetf {
            inv.map(|v| v.clamp(0.0, 1.0))
        } else {
            inv
        };
        *px = encode_px(bounded, cfg.domain);
    }
}

/// Applies the shared multi-scale pyramid in place over `plane` (`width × height`) using
/// `wide::f32x8` SIMD and `rayon` parallel row execution:
/// 1. Pre-pyramid Beer-Lambert negative-scan inversion (when `cfg.negative_scan.enabled`), so
///    optical mist, Tone Equalizer, clarity, and halation act on **positive highlights**.
/// 2. Linear pre-tonemap 7-octave `OpticalMistProfile` RGB PSF (when `cfg.has_optical_mist()`).
/// 3. Shared log2-luminance & red-transmission pyramid (EIGF Tone Eq + Wiener Clarity +
///    multi-bounce Halation, when `cfg.has_luma_or_halation()`).
pub fn apply_multiscale_pyramid_in_place_cpu(
    plane: &mut [[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    cfg: &MultiscalePyramidConfig,
) {
    let (w0, h0) = (width as usize, height as usize);
    let n = w0.saturating_mul(h0);
    if !cfg.is_active() || n == 0 || plane.len() < n {
        return;
    }
    let plane_slice = &mut plane[..n];
    invert_negative_in_pyramid_domain_in_place(plane_slice, cfg);

    if cfg.has_optical_mist() {
        let long_edge = cfg.resolved_mist_long_edge_px(width, height);
        super::mist_cpu::apply_optical_mist_pyramid_with_boost_in_place_cpu(
            plane_slice,
            width,
            height,
            cfg.domain,
            cfg.optical_mist,
            Some(long_edge),
            cfg.halation_highlight_boost,
        );
    }
    if !cfg.has_luma_or_halation() {
        return;
    }

    let num_octaves = cfg.active_octave_count(width, height);
    let oct_dims = MultiscalePyramidConfig::compute_octave_dims(width, height, num_octaves);

    let (raw_l0, l0_unsmoothed) = extract_l0_samples(plane_slice, cfg);
    let mut levels: Vec<Vec<[f32; 3]>> = Vec::with_capacity(num_octaves);
    levels.push(convolve_b3_same_3ch(&l0_unsmoothed, w0, h0));
    for lvl in 1..num_octaves {
        let (sw, sh) = (oct_dims[lvl - 1].0 as usize, oct_dims[lvl - 1].1 as usize);
        let (dw, dh) = (oct_dims[lvl].0 as usize, oct_dims[lvl].1 as usize);
        levels.push(reduce_octave_b3(&levels[lvl - 1], (sw, sh), (dw, dh)));
    }

    let top = num_octaves - 1;
    let seed_step = cfg.scaled_expand_step_weights(num_octaves, top - 1);
    let mut cur_state: Vec<[f32; 4]> = levels[top]
        .iter()
        .map(|&c| {
            let ab = eigf_ab(c[0], c[1]);
            [ab[0], ab[1], c[2] * seed_step.top_hal_seed_w, 0.0]
        })
        .collect();

    for dst_lvl in (0..top).rev() {
        let step = cfg.scaled_expand_step_weights(num_octaves, dst_lvl);
        let (cw, ch) = (
            oct_dims[dst_lvl + 1].0 as usize,
            oct_dims[dst_lvl + 1].1 as usize,
        );
        let (dw, dh) = (oct_dims[dst_lvl].0 as usize, oct_dims[dst_lvl].1 as usize);
        cur_state = expand_and_accumulate_step(
            &ExpandStepInputs {
                coarse_state: &cur_state,
                coarse_level: &levels[dst_lvl + 1],
                cur_level: &levels[dst_lvl],
                raw_l0_guide: (dst_lvl == 0).then_some(raw_l0.as_slice()),
                coarse_dims: (cw, ch),
                dst_dims: (dw, dh),
            },
            step,
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    if n >= MIN_PARALLEL_PIXELS {
        plane_slice
            .par_chunks_exact_mut(w0)
            .zip(
                raw_l0
                    .par_chunks_exact(w0)
                    .zip(cur_state.par_chunks_exact(w0)),
            )
            .for_each(|(p_row, (r_row, e_row))| apply_final_l0_row(p_row, r_row, e_row, cfg));
        return;
    }
    for ((p_row, r_row), e_row) in plane_slice
        .chunks_exact_mut(w0)
        .zip(raw_l0.chunks_exact(w0))
        .zip(cur_state.chunks_exact(w0))
    {
        apply_final_l0_row(p_row, r_row, e_row, cfg);
    }
}

/// Out-of-place wrapper around [`apply_multiscale_pyramid_in_place_cpu`].
#[must_use]
pub fn apply_multiscale_pyramid_cpu(
    plane: &[[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    cfg: &MultiscalePyramidConfig,
) -> Vec<[f32; RGB_CHANNELS]> {
    let mut out = plane.to_vec();
    apply_multiscale_pyramid_in_place_cpu(&mut out, width, height, cfg);
    out
}
