//! Closed-form `Kirk 2019 CIE 2006 LMS Yrg / Ych` constant-luminance, constant-hue ray-plane
//! gamut mapping (zero iterative loops, scalar + `wide::f32x8` SIMD).
//!
//! Reference: Richard Kirk (2019), *"Perceptually uniform color space for image signals including
//! high dynamic range and wide gamut"* (`CIE 170-1:2006` 2-degree cone fundamentals `LMS -> Yrg`).

#![forbid(unsafe_code)]
#![deny(missing_docs)]

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use crate::{
    icc::{REC2020_TO_DISPLAY_P3, iec_61966_2_1_oetf, srgb_linear_to_f32_lut_4096},
    types::OutputColorSpace,
};

const RGB_CHANNELS: usize = 3;
const SIMD_LANES: usize = 8;
const OETF_LUT_LEN: usize = 4_096;
const OETF_LUT_MAX_INDEX: u16 = 4_095;
const U8_MAX_F32: f32 = 255.0;
const CONE_SUM_EPSILON: f32 = 1e-7;
const RAY_DIR_EPSILON: f32 = 1e-7;
const HUGE_LAMBDA: f32 = 1.0e9;

/// Row-major `3×3` matrix from linear `ITU-R BT.2020 (D65)` to linear `IEC 61966-2-1 sRGB (D65)`
/// with exact unit row sums (`1.0000000`) so achromatic neutrals remain strictly invariant.
pub const REC2020_TO_SRGB: [[f32; RGB_CHANNELS]; RGB_CHANNELS] = [
    [1.660_491, -0.587_641_1, -0.072_849_9],
    [-0.124_550_5, 1.132_899_9, -0.008_349_4],
    [-0.018_150_8, -0.100_578_9, 1.118_729_7],
];

/// Kirk 2019 / CIE 170-1:2006 2-degree cone fundamentals from linear `ITU-R BT.2020 (D65)`,
/// uniformly normalized so D65 white `[1.0, 1.0, 1.0]` produces exact luminance `Y = 1.0`.
pub const REC2020_TO_LMS_2006_D65: [[f32; RGB_CHANNELS]; RGB_CHANNELS] = [
    [0.368_346_1, 0.585_469_7, 0.058_096],
    [0.054_496_2, 0.702_489, 0.109_682_4],
    [0.020_115_7, -0.025_167_3, 0.566_796_5],
];

/// Exact `3×3` inverse of [`REC2020_TO_LMS_2006_D65`].
pub const LMS_2006_D65_TO_REC2020: [[f32; RGB_CHANNELS]; RGB_CHANNELS] = [
    [3.084_363_6, -2.564_125_8, 0.180_047_6],
    [-0.220_651_2, 1.597_143, -0.286_451_2],
    [-0.119_262_1, 0.161_918_8, 1.745_192_4],
];

/// CIE 2006 LMS long-wavelength (`L`) luminance weight in Kirk 2019 `Yrg` (`Y = c_L * L + c_M * M`).
pub const YRG_LUMA_WEIGHT_L: f32 = 0.689_902_7;

/// CIE 2006 LMS medium-wavelength (`M`) luminance weight in Kirk 2019 `Yrg` (`Y = c_L * L + c_M * M`).
pub const YRG_LUMA_WEIGHT_M: f32 = 0.348_321_9;

/// Kirk 2019 `(l, m) -> (r, g)` forward affine coefficients `[r_l, r_m, r_bias]`.
pub const YRG_R_FROM_LM: [f32; RGB_CHANNELS] = [1.067_1, -0.687_3, 0.020_62];

/// Kirk 2019 `(l, m) -> (r, g)` forward affine coefficients `[g_l, g_m, g_bias]`.
pub const YRG_G_FROM_LM: [f32; RGB_CHANNELS] = [-0.036_2, 1.718_2, -0.051_55];

/// Kirk 2019 `(r, g) -> (l, m)` exact `2×2` inverse matrix row 0 (`l` from `[r - r_bias, g - g_bias]`).
pub const YRG_L_FROM_RG: [f32; 2] = [0.950_010_8, 0.380_015_4];

/// Kirk 2019 `(r, g) -> (l, m)` exact `2×2` inverse matrix row 1 (`m` from `[r - r_bias, g - g_bias]`).
pub const YRG_M_FROM_RG: [f32; 2] = [0.020_015_4, 0.590_010_8];

/// Exact Kirk 2019 `r` chromaticity of D65 achromatic white `[1.0, 1.0, 1.0]`.
pub const YRG_D65_WHITE_R: f32 = 0.219_015_9;

/// Exact Kirk 2019 `g` chromaticity of D65 achromatic white `[1.0, 1.0, 1.0]`.
pub const YRG_D65_WHITE_G: f32 = 0.543_648_4;

/// SDR peak white luminance ceiling (`1.0`) for [`OutputColorSpace`] ray-plane gamut mapping.
pub const YRG_SDR_WHITE_LUMINANCE: f32 = 1.0;

/// Chroma-ratio threshold (`0.96` of target gamut boundary) where `C^1` soft-knee cusp
/// compression engages along the constant-`Y`, constant-hue Kirk `Yrg` ray, leaving in-gamut
/// primaries (`<= 0.96`) untouched and avoiding a hard `C^0` wall at the gamut boundary.
pub const YRG_CUSP_KNEE_START: f32 = 0.96;

const YRG_CUSP_KNEE_HEADROOM: f32 = 1.0 - YRG_CUSP_KNEE_START;

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PARALLEL_BLOCKS: usize = 4_096;

#[inline]
const fn mat3_mul_vec3(
    m: &[[f32; RGB_CHANNELS]; RGB_CHANNELS],
    v: [f32; RGB_CHANNELS],
) -> [f32; RGB_CHANNELS] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

#[inline]
const fn clamp_ordered_f32(x: f32, lo: f32, hi: f32) -> f32 {
    let safe_lo = if lo.is_finite() { lo } else { 0.0 };
    let safe_hi = if hi.is_finite() {
        hi.max(safe_lo)
    } else {
        safe_lo
    };
    if x.is_finite() {
        x.clamp(safe_lo, safe_hi)
    } else {
        safe_lo
    }
}

#[inline]
const fn rec2020_to_target_matrix(
    target: OutputColorSpace,
) -> &'static [[f32; RGB_CHANNELS]; RGB_CHANNELS] {
    match target {
        OutputColorSpace::Srgb => &REC2020_TO_SRGB,
        OutputColorSpace::DisplayP3 => &REC2020_TO_DISPLAY_P3,
    }
}

/// Maps an analytical ray-plane boundary distance `lambda_bound = C_boundary / C_input` through a
/// `C^1`-continuous hyperbolic soft-knee cusp (`r = 1 / lambda_bound`, untouched for
/// `r <= YRG_CUSP_KNEE_START`, smoothly rolling `(YRG_CUSP_KNEE_START, +inf)` into
/// `(YRG_CUSP_KNEE_START, 1.0)` without hard-clipping chroma gradients).
#[inline]
#[must_use]
pub fn yrg_soft_knee_ray_scale(lambda_bound: f32) -> f32 {
    if !lambda_bound.is_finite() || lambda_bound <= 0.0 {
        return 0.0;
    }
    let ratio = 1.0 / lambda_bound;
    if ratio <= YRG_CUSP_KNEE_START {
        return 1.0;
    }
    let excess = ratio - YRG_CUSP_KNEE_START;
    let mapped_ratio =
        YRG_CUSP_KNEE_START + (YRG_CUSP_KNEE_HEADROOM * excess) / (YRG_CUSP_KNEE_HEADROOM + excess);
    (mapped_ratio / ratio).clamp(0.0, lambda_bound.min(1.0))
}

/// Converts linear ITU-R BT.2020 (`D65`) to normalized CIE 170-1:2006 `(L, M, S)` cone responses.
#[inline]
#[must_use]
pub const fn rec2020_to_lms_2006(rec2020: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
    mat3_mul_vec3(&REC2020_TO_LMS_2006_D65, rec2020)
}

/// Converts normalized CIE 170-1:2006 `(L, M, S)` cone responses back to linear ITU-R BT.2020 (`D65`).
#[inline]
#[must_use]
pub const fn lms_2006_to_rec2020(lms: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
    mat3_mul_vec3(&LMS_2006_D65_TO_REC2020, lms)
}

/// Converts CIE 2006 `(L, M, S)` cone responses to Kirk 2019 `(Y, r, g)` opponent chromaticity.
#[inline]
#[must_use]
pub fn lms_2006_to_yrg(lms: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
    if !lms[0].is_finite() || !lms[1].is_finite() || !lms[2].is_finite() {
        return [0.0, YRG_D65_WHITE_R, YRG_D65_WHITE_G];
    }
    let y_lum = (YRG_LUMA_WEIGHT_L * lms[0] + YRG_LUMA_WEIGHT_M * lms[1]).max(0.0);
    let sum = lms[0] + lms[1] + lms[2];
    if !y_lum.is_finite() || !sum.is_finite() || sum <= CONE_SUM_EPSILON || y_lum <= 0.0 {
        return [0.0, YRG_D65_WHITE_R, YRG_D65_WHITE_G];
    }
    let inv_sum = 1.0 / sum;
    let cone_l = lms[0] * inv_sum;
    let cone_m = lms[1] * inv_sum;
    let opp_r = YRG_R_FROM_LM[0] * cone_l + YRG_R_FROM_LM[1] * cone_m + YRG_R_FROM_LM[2];
    let opp_g = YRG_G_FROM_LM[0] * cone_l + YRG_G_FROM_LM[1] * cone_m + YRG_G_FROM_LM[2];
    [y_lum, opp_r, opp_g]
}

/// Converts Kirk 2019 `(Y, r, g)` opponent chromaticity back to CIE 2006 `(L, M, S)`.
#[inline]
#[must_use]
pub fn yrg_to_lms_2006(yrg: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
    let [y_lum, opp_r, opp_g] = yrg;
    if !y_lum.is_finite() || !opp_r.is_finite() || !opp_g.is_finite() || y_lum <= 0.0 {
        return [0.0, 0.0, 0.0];
    }
    let dr = opp_r - YRG_R_FROM_LM[2];
    let dg = opp_g - YRG_G_FROM_LM[2];
    let cone_l = YRG_L_FROM_RG[0] * dr + YRG_L_FROM_RG[1] * dg;
    let cone_m = YRG_M_FROM_RG[0] * dr + YRG_M_FROM_RG[1] * dg;
    let denom = YRG_LUMA_WEIGHT_L * cone_l + YRG_LUMA_WEIGHT_M * cone_m;
    if !denom.is_finite() || denom <= CONE_SUM_EPSILON {
        return [0.0, 0.0, 0.0];
    }
    let total = y_lum / denom;
    let cone_s = 1.0 - cone_l - cone_m;
    [cone_l * total, cone_m * total, cone_s * total]
}

/// Converts Kirk 2019 `(Y, r, g)` to cylindrical `(Y, C, h_radians)` anchored at D65 achromatic white.
#[inline]
#[must_use]
pub fn yrg_to_ych(yrg: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
    let dr = yrg[1] - YRG_D65_WHITE_R;
    let dg = yrg[2] - YRG_D65_WHITE_G;
    [yrg[0], dr.hypot(dg), dg.atan2(dr)]
}

/// Converts cylindrical Kirk 2019 `(Y, C, h_radians)` back to `(Y, r, g)`.
#[inline]
#[must_use]
pub fn ych_to_yrg(ych: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
    let [y, c, h] = ych;
    [
        y,
        YRG_D65_WHITE_R + c * h.cos(),
        YRG_D65_WHITE_G + c * h.sin(),
    ]
}

/// Converts linear ITU-R BT.2020 (`D65`) directly to Kirk 2019 `(Y, r, g)`.
#[inline]
#[must_use]
pub fn rec2020_to_yrg(rec2020: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
    lms_2006_to_yrg(rec2020_to_lms_2006(rec2020))
}

/// Converts Kirk 2019 `(Y, r, g)` directly to linear ITU-R BT.2020 (`D65`).
#[inline]
#[must_use]
pub fn yrg_to_rec2020(yrg: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
    lms_2006_to_rec2020(yrg_to_lms_2006(yrg))
}

/// Closed-form Kirk 2019 CIE 2006 LMS `Yrg` constant-luminance, constant-hue analytical ray-plane
/// gamut mapping from linear ITU-R BT.2020 (`D65`) into linear `target` RGB (`[0.0, Y_white]^3`,
/// zero iterative loops).
///
/// Because `LMS -> TargetRGB` is linear and `Y = c_L * L + c_M * M` equals `1.0` at D65 unit white
/// `[1, 1, 1]`, any ray of constant CIE 2006 luminance `Y` and constant Kirk `Yrg` hue angle `h`
/// from the D65 achromatic axis `(Y, Y, Y)` to `c_target` is an exact straight line in 3D target
/// linear RGB. Intersecting that ray analytically with the 6 cube planes `R_i = 0` and
/// `R_i = Y_white` leaves interior in-gamut colors untouched (`lambda = 1.0`) and smoothly
/// compresses boundary/out-of-gamut colors via [`yrg_soft_knee_ray_scale`] with zero hue drift
/// and zero luminance shift.
#[inline]
#[must_use]
pub fn gamut_map_linear_rec2020_yrg(
    rec2020: [f32; RGB_CHANNELS],
    target: OutputColorSpace,
) -> [f32; RGB_CHANNELS] {
    if !rec2020[0].is_finite() || !rec2020[1].is_finite() || !rec2020[2].is_finite() {
        return [0.0, 0.0, 0.0];
    }
    let y_white = YRG_SDR_WHITE_LUMINANCE;
    let yrg = rec2020_to_yrg(rec2020);
    let y = clamp_ordered_f32(yrg[0], 0.0, y_white);
    if y <= 0.0 {
        return [0.0, 0.0, 0.0];
    }
    if y >= y_white {
        return [y_white, y_white, y_white];
    }
    let rec2020_at_y = if (yrg[0] - y).abs() > CONE_SUM_EPSILON {
        yrg_to_rec2020([y, yrg[1], yrg[2]])
    } else {
        rec2020
    };
    let c_target = mat3_mul_vec3(rec2020_to_target_matrix(target), rec2020_at_y);
    let mut lambda_bound = HUGE_LAMBDA;
    for &ch in &c_target {
        let d = ch - y;
        if d < -RAY_DIR_EPSILON {
            lambda_bound = lambda_bound.min(y / (-d));
        } else if d > RAY_DIR_EPSILON {
            lambda_bound = lambda_bound.min((y_white - y) / d);
        }
    }
    let t = yrg_soft_knee_ray_scale(lambda_bound);
    [
        clamp_ordered_f32(y + t * (c_target[0] - y), 0.0, y_white),
        clamp_ordered_f32(y + t * (c_target[1] - y), 0.0, y_white),
        clamp_ordered_f32(y + t * (c_target[2] - y), 0.0, y_white),
    ]
}

/// Maps linear ITU-R BT.2020 (`D65`) into `target` (`sRGB` or `Display P3`) via closed-form
/// Kirk 2019 `Yrg` ray-plane gamut mapping and applies the IEC 61966-2-1 OETF (`[0.0, 1.0]`).
#[inline]
#[must_use]
pub fn gamut_map_and_encode_rec2020_yrg(
    rec2020: [f32; RGB_CHANNELS],
    target: OutputColorSpace,
) -> [f32; RGB_CHANNELS] {
    gamut_map_linear_rec2020_yrg(rec2020, target).map(iec_61966_2_1_oetf)
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped finite [0.0, 4095.0] LUT index fits losslessly in u16"
)]
fn iec_oetf_lanes(lin: f32x8) -> f32x8 {
    let lut: &'static [f32; OETF_LUT_LEN] = srgb_linear_to_f32_lut_4096();
    let max_idx = f32::from(OETF_LUT_MAX_INDEX);
    let scaled = (lin.max(f32x8::ZERO).min(f32x8::ONE) * f32x8::splat(max_idx)).to_array();
    f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| {
        let pos = if scaled[i].is_finite() {
            scaled[i].clamp(0.0, max_idx)
        } else {
            0.0
        };
        let lo_u16 = pos as u16;
        let lo = usize::from(lo_u16);
        let hi = (lo + 1).min(OETF_LUT_LEN - 1);
        let frac = pos - f32::from(lo_u16);
        lut[lo] + (lut[hi] - lut[lo]) * frac
    }))
}

#[inline]
fn ray_bound_lanes(dir: f32x8, luma: f32x8, peak_white: f32x8) -> f32x8 {
    let dir_arr = dir.to_array();
    let luma_arr = luma.to_array();
    let peak_arr = peak_white.to_array();
    f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| {
        let di = dir_arr[i];
        if di < -RAY_DIR_EPSILON {
            luma_arr[i] / (-di)
        } else if di > RAY_DIR_EPSILON {
            (peak_arr[i] - luma_arr[i]) / di
        } else {
            HUGE_LAMBDA
        }
    }))
}

#[inline]
fn gamut_map_and_encode_block_simd(
    block: &[[f32; RGB_CHANNELS]; SIMD_LANES],
    target_mat: &[[f32; RGB_CHANNELS]; RGB_CHANNELS],
) -> [[f32; RGB_CHANNELS]; SIMD_LANES] {
    let r20 = f32x8::from(block.map(|p| p[0]));
    let g20 = f32x8::from(block.map(|p| p[1]));
    let b20 = f32x8::from(block.map(|p| p[2]));

    let l = f32x8::splat(REC2020_TO_LMS_2006_D65[0][0]) * r20
        + f32x8::splat(REC2020_TO_LMS_2006_D65[0][1]) * g20
        + f32x8::splat(REC2020_TO_LMS_2006_D65[0][2]) * b20;
    let m = f32x8::splat(REC2020_TO_LMS_2006_D65[1][0]) * r20
        + f32x8::splat(REC2020_TO_LMS_2006_D65[1][1]) * g20
        + f32x8::splat(REC2020_TO_LMS_2006_D65[1][2]) * b20;
    let s = f32x8::splat(REC2020_TO_LMS_2006_D65[2][0]) * r20
        + f32x8::splat(REC2020_TO_LMS_2006_D65[2][1]) * g20
        + f32x8::splat(REC2020_TO_LMS_2006_D65[2][2]) * b20;

    let y_raw = f32x8::splat(YRG_LUMA_WEIGHT_L) * l + f32x8::splat(YRG_LUMA_WEIGHT_M) * m;
    let sum_lms = l + m + s;
    let y_white = f32x8::splat(YRG_SDR_WHITE_LUMINANCE);
    let y = y_raw.max(f32x8::ZERO).min(y_white);

    let rt = f32x8::splat(target_mat[0][0]) * r20
        + f32x8::splat(target_mat[0][1]) * g20
        + f32x8::splat(target_mat[0][2]) * b20;
    let gt = f32x8::splat(target_mat[1][0]) * r20
        + f32x8::splat(target_mat[1][1]) * g20
        + f32x8::splat(target_mat[1][2]) * b20;
    let bt = f32x8::splat(target_mat[2][0]) * r20
        + f32x8::splat(target_mat[2][1]) * g20
        + f32x8::splat(target_mat[2][2]) * b20;

    let dr = rt - y;
    let dg = gt - y;
    let db = bt - y;
    let lam_bound = ray_bound_lanes(dr, y, y_white)
        .min(ray_bound_lanes(dg, y, y_white))
        .min(ray_bound_lanes(db, y, y_white));
    let lam = f32x8::from(lam_bound.to_array().map(yrg_soft_knee_ray_scale));

    let r_enc = iec_oetf_lanes((y + lam * dr).max(f32x8::ZERO).min(y_white)).to_array();
    let g_enc = iec_oetf_lanes((y + lam * dg).max(f32x8::ZERO).min(y_white)).to_array();
    let b_enc = iec_oetf_lanes((y + lam * db).max(f32x8::ZERO).min(y_white)).to_array();
    let y_raw_arr = y_raw.to_array();
    let sum_arr = sum_lms.to_array();
    std::array::from_fn(|i| {
        let finite_in =
            block[i][0].is_finite() && block[i][1].is_finite() && block[i][2].is_finite();
        if !finite_in
            || !y_raw_arr[i].is_finite()
            || !sum_arr[i].is_finite()
            || sum_arr[i] <= CONE_SUM_EPSILON
            || y_raw_arr[i] <= 0.0
        {
            [0.0, 0.0, 0.0]
        } else if y_raw_arr[i] >= YRG_SDR_WHITE_LUMINANCE {
            [1.0, 1.0, 1.0]
        } else {
            [r_enc[i], g_enc[i], b_enc[i]]
        }
    })
}

/// Maps an entire `Linear Rec.2020 (D65)` float plane in place to IEC 61966-2-1 encoded
/// `target` (`sRGB` or `Display P3`) `[0.0, 1.0]` values using `wide::f32x8` SIMD
/// (+ `rayon` when enabled on non-WASM targets).
pub fn gamut_map_and_encode_rec2020_plane_in_place_simd(
    plane: &mut [[f32; RGB_CHANNELS]],
    target: OutputColorSpace,
) {
    let target_mat = rec2020_to_target_matrix(target);
    let (blocks, remainder) = plane.as_chunks_mut::<SIMD_LANES>();
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    {
        if blocks.len() >= MIN_PARALLEL_BLOCKS {
            blocks
                .par_iter_mut()
                .for_each(|blk| *blk = gamut_map_and_encode_block_simd(blk, target_mat));
        } else {
            for blk in blocks {
                *blk = gamut_map_and_encode_block_simd(blk, target_mat);
            }
        }
    }
    #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
    {
        for blk in blocks {
            *blk = gamut_map_and_encode_block_simd(blk, target_mat);
        }
    }
    for px in remainder {
        *px = gamut_map_and_encode_rec2020_yrg(*px, target);
    }
}

/// Maps a `Linear Rec.2020 (D65)` float plane into packed 8-bit `RGB8` bytes in `target`
/// ([`OutputColorSpace::Srgb`] or [`OutputColorSpace::DisplayP3`]) using `wide::f32x8` SIMD.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "OETF channels are clamped to [0.0, 255.0] before rounding to u8"
)]
pub fn gamut_map_rec2020_plane_to_rgb8_simd(
    plane: &[[f32; RGB_CHANNELS]],
    target: OutputColorSpace,
) -> Vec<u8> {
    let mut encoded = plane.to_vec();
    gamut_map_and_encode_rec2020_plane_in_place_simd(&mut encoded, target);
    let mut out = vec![0_u8; encoded.len() * RGB_CHANNELS];
    let out_pixels = out.as_chunks_mut::<RGB_CHANNELS>().0;
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if out_pixels.len() >= MIN_PARALLEL_BLOCKS * SIMD_LANES {
        out_pixels
            .par_iter_mut()
            .zip(encoded.par_iter())
            .for_each(|(dst, &[r, g, b])| {
                *dst = [
                    (r * U8_MAX_F32).round().clamp(0.0, U8_MAX_F32) as u8,
                    (g * U8_MAX_F32).round().clamp(0.0, U8_MAX_F32) as u8,
                    (b * U8_MAX_F32).round().clamp(0.0, U8_MAX_F32) as u8,
                ];
            });
        return out;
    }
    for (dst, &[r, g, b]) in out_pixels.iter_mut().zip(encoded.iter()) {
        *dst = [
            (r * U8_MAX_F32).round().clamp(0.0, U8_MAX_F32) as u8,
            (g * U8_MAX_F32).round().clamp(0.0, U8_MAX_F32) as u8,
            (b * U8_MAX_F32).round().clamp(0.0, U8_MAX_F32) as u8,
        ];
    }
    out
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use super::*;
    use crate::icc::{DISPLAY_P3_TO_REC2020, SRGB_TO_REC2020};

    const ROUNDTRIP_TOL: f32 = 1.0e-4;
    const IDENTITY_TOL: f32 = 2.0e-5;
    const LUMA_PRESERVE_TOL: f32 = 1.0e-3;
    const HUE_PRESERVE_TOL_DEG: f32 = 0.1;
    const SIMD_OETF_LUT_TOL: f32 = 5.0e-5;

    fn wrapped_hue_diff_deg(h_a: f32, h_b: f32) -> f32 {
        let mut diff = (h_a - h_b).rem_euclid(2.0 * PI);
        if diff > PI {
            diff -= 2.0 * PI;
        }
        diff.abs().to_degrees()
    }

    fn target_to_rec2020(rgb: [f32; RGB_CHANNELS], space: OutputColorSpace) -> [f32; RGB_CHANNELS] {
        match space {
            OutputColorSpace::Srgb => mat3_mul_vec3(&SRGB_TO_REC2020, rgb),
            OutputColorSpace::DisplayP3 => mat3_mul_vec3(&DISPLAY_P3_TO_REC2020, rgb),
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped [0.0, 255.0] rounded f32 fits losslessly in u8"
    )]
    fn quantize_unit_u8(v: f32) -> u8 {
        (v * U8_MAX_F32).round().clamp(0.0, U8_MAX_F32) as u8
    }

    #[test]
    fn lms_yrg_ych_roundtrips_and_d65_white_invariants() {
        let white_yrg = rec2020_to_yrg([1.0, 1.0, 1.0]);
        assert!((white_yrg[0] - 1.0).abs() <= ROUNDTRIP_TOL);
        assert!((white_yrg[1] - YRG_D65_WHITE_R).abs() <= ROUNDTRIP_TOL);
        assert!((white_yrg[2] - YRG_D65_WHITE_G).abs() <= ROUNDTRIP_TOL);
        let white_ych = yrg_to_ych(white_yrg);
        assert!(white_ych[1] <= ROUNDTRIP_TOL);

        let black_yrg = rec2020_to_yrg([0.0, 0.0, 0.0]);
        assert_eq!(
            black_yrg.map(f32::to_bits),
            [0.0_f32, YRG_D65_WHITE_R, YRG_D65_WHITE_G].map(f32::to_bits)
        );
        assert_eq!(
            yrg_to_rec2020(black_yrg).map(f32::to_bits),
            [0.0_f32; 3].map(f32::to_bits)
        );

        for sample in [
            [0.18_f32, 0.18, 0.18],
            [0.05, 0.82, 0.14],
            [0.75, 0.22, 0.08],
            [0.12, 0.34, 0.78],
            [0.62, 0.58, 0.11],
        ] {
            let lms_rt = lms_2006_to_rec2020(rec2020_to_lms_2006(sample));
            let ych_rt = yrg_to_rec2020(ych_to_yrg(yrg_to_ych(rec2020_to_yrg(sample))));
            for ch in 0..RGB_CHANNELS {
                assert!(
                    (lms_rt[ch] - sample[ch]).abs() <= ROUNDTRIP_TOL,
                    "LMS roundtrip mismatch on {sample:?} ch={ch}: got {}",
                    lms_rt[ch]
                );
                assert!(
                    (ych_rt[ch] - sample[ch]).abs() <= ROUNDTRIP_TOL,
                    "Yrg/Ych roundtrip mismatch on {sample:?} ch={ch}: got {}",
                    ych_rt[ch]
                );
            }
        }
    }

    #[test]
    fn in_gamut_colors_are_exact_identity_in_target_space() {
        let interior_colors = [
            [0.18_f32, 0.18, 0.18],
            [0.50, 0.50, 0.50],
            [0.65, 0.42, 0.31],
            [0.24, 0.52, 0.38],
            [0.28, 0.36, 0.62],
            [0.72, 0.64, 0.25],
        ];
        for space in [OutputColorSpace::Srgb, OutputColorSpace::DisplayP3] {
            for target_rgb in interior_colors {
                let rec2020 = target_to_rec2020(target_rgb, space);
                let mapped = gamut_map_linear_rec2020_yrg(rec2020, space);
                for ch in 0..RGB_CHANNELS {
                    assert!(
                        (mapped[ch] - target_rgb[ch]).abs() <= IDENTITY_TOL,
                        "in-gamut {target_rgb:?} in {space:?} drifted on ch={ch}: got {}",
                        mapped[ch]
                    );
                }
            }
        }

        // Wide Display P3 green inside P3 knee but outside sRGB stays intact in P3 and compresses in sRGB.
        let p3_vivid_green = [0.06_f32, 0.72, 0.08];
        let rec2020_p3_green = target_to_rec2020(p3_vivid_green, OutputColorSpace::DisplayP3);
        let mapped_p3 = gamut_map_linear_rec2020_yrg(rec2020_p3_green, OutputColorSpace::DisplayP3);
        let mapped_srgb = gamut_map_linear_rec2020_yrg(rec2020_p3_green, OutputColorSpace::Srgb);
        for ch in 0..RGB_CHANNELS {
            assert!((mapped_p3[ch] - p3_vivid_green[ch]).abs() <= IDENTITY_TOL);
            assert!((0.0..=1.0).contains(&mapped_srgb[ch]));
        }
    }

    #[test]
    fn out_of_gamut_rec2020_preserves_constant_luminance_and_hue() {
        let out_of_gamut_samples = [
            [0.05_f32, 0.82, 0.14],
            [0.85, 0.02, 0.02],
            [0.01, 0.90, 0.01],
            [0.02, 0.02, 0.92],
            [0.01, 0.75, 0.80],
            [0.78, 0.02, 0.78],
            [0.85, 0.82, 0.01],
            [0.70, -0.04, 0.65],
        ];
        for space in [OutputColorSpace::Srgb, OutputColorSpace::DisplayP3] {
            for sample in out_of_gamut_samples {
                let ych_in = yrg_to_ych(rec2020_to_yrg(sample));
                let mapped_target = gamut_map_linear_rec2020_yrg(sample, space);
                assert!(
                    mapped_target
                        .iter()
                        .all(|&c| c.is_finite() && (0.0..=1.0).contains(&c)),
                    "out-of-range mapped output {mapped_target:?} for {sample:?} in {space:?}"
                );
                let mapped_rec2020 = target_to_rec2020(mapped_target, space);
                let ych_out = yrg_to_ych(rec2020_to_yrg(mapped_rec2020));
                let hue_err = wrapped_hue_diff_deg(ych_out[2], ych_in[2]);
                assert!(
                    (ych_out[0] - ych_in[0]).abs() <= LUMA_PRESERVE_TOL,
                    "Y drift for {sample:?} in {space:?}: in={} out={}",
                    ych_in[0],
                    ych_out[0]
                );
                assert!(
                    hue_err <= HUE_PRESERVE_TOL_DEG,
                    "hue drift for {sample:?} in {space:?}: {hue_err:.4} deg"
                );
                assert!(
                    ych_out[1] <= ych_in[1] + ROUNDTRIP_TOL,
                    "chroma expanded for {sample:?} in {space:?}: in={} out={}",
                    ych_in[1],
                    ych_out[1]
                );
            }
        }
    }

    #[test]
    fn soft_knee_cusp_is_c1_continuous_monotonic_and_bounded() {
        for invalid in [0.0_f32, -0.5, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                yrg_soft_knee_ray_scale(invalid).to_bits(),
                0.0_f32.to_bits()
            );
        }

        for r in [0.1_f32, 0.5, 0.85, YRG_CUSP_KNEE_START] {
            let scale = yrg_soft_knee_ray_scale(1.0 / r);
            assert!((scale - 1.0).abs() <= 1.0e-7, "scale below knee at r={r}");
        }

        let mapped_r = |r: f32| r * yrg_soft_knee_ray_scale(1.0 / r);
        let step = 1.0e-4_f32;
        let at_knee = mapped_r(YRG_CUSP_KNEE_START);
        let slope_left = (at_knee - mapped_r(YRG_CUSP_KNEE_START - step)) / step;
        let slope_right = (mapped_r(YRG_CUSP_KNEE_START + step) - at_knee) / step;
        // Analytical f''(k+) = -2 / headroom = -50 gives O(step) chord offset ~2.5e-3 at step=1e-4.
        assert!(
            (slope_left - 1.0).abs() <= 5.0e-3
                && (slope_right - 1.0).abs() <= 5.0e-3
                && (slope_left - slope_right).abs() <= 5.0e-3,
            "C^1 knee discontinuity: left={slope_left:.5}, right={slope_right:.5}"
        );

        let mut prev = 0.0_f32;
        for step_idx in 1..=500_u16 {
            let r = f32::from(step_idx) * 0.01;
            let mr = mapped_r(r);
            assert!(mr > prev, "non-monotonic knee at r={r}: {mr} <= {prev}");
            assert!(mr < 1.0, "soft knee reached/exceeded 1.0 at r={r}: {mr}");
            prev = mr;
        }
    }

    #[test]
    fn negative_nan_inf_and_hdr_superwhite_inputs_are_safe_and_consistent() {
        let adversarial = [
            [f32::NAN, 0.5, 0.5],
            [0.5, f32::NAN, 0.5],
            [0.5, 0.5, f32::NAN],
            [-1.0, f32::NAN, 2.0],
            [f32::INFINITY, 0.5, 0.5],
            [0.5, f32::NEG_INFINITY, 0.5],
            [0.0, f32::INFINITY, 0.0],
            [-1.0, -0.5, -0.2],
            [0.2, 0.3, -10.0],
            [0.0, 0.0, 0.0],
            [2.5, 2.0, 1.5],
            [1.0e38, 1.0e38, 1.0e38],
        ];
        for space in [OutputColorSpace::Srgb, OutputColorSpace::DisplayP3] {
            let mut simd_plane = adversarial.to_vec();
            gamut_map_and_encode_rec2020_plane_in_place_simd(&mut simd_plane, space);
            let rgb8 = gamut_map_rec2020_plane_to_rgb8_simd(&adversarial, space);

            for (idx, &px) in adversarial.iter().enumerate() {
                let scalar_lin = gamut_map_linear_rec2020_yrg(px, space);
                let scalar_enc = gamut_map_and_encode_rec2020_yrg(px, space);
                assert!(
                    scalar_lin
                        .iter()
                        .all(|&c| c.is_finite() && (0.0..=1.0).contains(&c)),
                    "scalar_lin non-finite/out-of-range at {idx} ({px:?}): {scalar_lin:?}"
                );
                assert!(
                    simd_plane[idx]
                        .iter()
                        .all(|&c| c.is_finite() && (0.0..=1.0).contains(&c)),
                    "simd non-finite/out-of-range at {idx} ({px:?}): {:?}",
                    simd_plane[idx]
                );
                for ch in 0..RGB_CHANNELS {
                    assert!(
                        (simd_plane[idx][ch] - scalar_enc[ch]).abs() <= SIMD_OETF_LUT_TOL,
                        "adversarial scalar/SIMD mismatch at {idx} ch={ch} ({px:?}): simd={} scalar={}",
                        simd_plane[idx][ch],
                        scalar_enc[ch]
                    );
                    let exp_u8 = quantize_unit_u8(scalar_enc[ch]);
                    assert!(
                        rgb8[idx * RGB_CHANNELS + ch].abs_diff(exp_u8) <= 1,
                        "adversarial rgb8 mismatch at {idx} ch={ch}"
                    );
                }
            }
            // Finite HDR super-white maps to exact linear peak white [1, 1, 1] (OETF within 1 ULP).
            assert_eq!(
                gamut_map_linear_rec2020_yrg(adversarial[10], space).map(f32::to_bits),
                [1.0_f32; 3].map(f32::to_bits)
            );
            assert!(simd_plane[10].iter().all(|&c| (c - 1.0).abs() <= 1.0e-6));
            // Non-finite and negative-cone-sum inputs map safely to black [0, 0, 0].
            let zero_bits = [0.0_f32; 3].map(f32::to_bits);
            assert_eq!(simd_plane[0].map(f32::to_bits), zero_bits);
            assert_eq!(simd_plane[4].map(f32::to_bits), zero_bits);
            assert_eq!(simd_plane[8].map(f32::to_bits), zero_bits);
        }
    }

    #[test]
    fn simd_matches_scalar_across_non_multiple_of_eight_and_parallel_widths() {
        let make_plane = |len: usize| -> Vec<[f32; RGB_CHANNELS]> {
            (0..len)
                .map(|i| {
                    let phase = i % 13;
                    match phase {
                        0 => [0.0, 0.0, 0.0],
                        1 => [0.05, 0.82, 0.14],
                        2 => [0.85, 0.02, 0.02],
                        3 => [0.02, 0.02, 0.92],
                        4 => [0.18, 0.18, 0.18],
                        5 => [1.0, 1.0, 1.0],
                        6 => [1.8, 1.4, 1.2],
                        7 => [0.70, -0.03, 0.62],
                        8 => [0.000_5, 0.002_5, 0.003_2],
                        9 => [0.01, 0.72, 0.78],
                        10 => [f32::NAN, 0.2, 0.4],
                        11 => [0.3, 0.3, -8.0],
                        _ => {
                            let r = f32::from(u16::try_from((i * 37) % 1000).unwrap_or(0)) / 950.0;
                            let g = f32::from(u16::try_from((i * 73) % 1000).unwrap_or(0)) / 950.0;
                            let b = f32::from(u16::try_from((i * 113) % 1000).unwrap_or(0)) / 950.0;
                            [r, g, b]
                        }
                    }
                })
                .collect()
        };

        for space in [OutputColorSpace::Srgb, OutputColorSpace::DisplayP3] {
            for len in [0_usize, 1, 7, 8, 9, 15, 16, 17, 31, 63, 32_773] {
                let src = make_plane(len);
                let mut simd_enc = src.clone();
                gamut_map_and_encode_rec2020_plane_in_place_simd(&mut simd_enc, space);
                let rgb8 = gamut_map_rec2020_plane_to_rgb8_simd(&src, space);
                assert_eq!(rgb8.len(), len * RGB_CHANNELS);

                for (idx, (&px, &got)) in src.iter().zip(&simd_enc).enumerate() {
                    let expected = gamut_map_and_encode_rec2020_yrg(px, space);
                    for ch in 0..RGB_CHANNELS {
                        assert!(
                            (got[ch] - expected[ch]).abs() <= SIMD_OETF_LUT_TOL,
                            "len={len} {space:?} px[{idx}] ch={ch}: got={} expected={}",
                            got[ch],
                            expected[ch]
                        );
                        let exp_u8 = quantize_unit_u8(expected[ch]);
                        assert!(
                            rgb8[idx * RGB_CHANNELS + ch].abs_diff(exp_u8) <= 1,
                            "len={len} {space:?} rgb8[{idx}] ch={ch}: got={} expected={exp_u8}",
                            rgb8[idx * RGB_CHANNELS + ch]
                        );
                    }
                }
            }
        }
    }
}
