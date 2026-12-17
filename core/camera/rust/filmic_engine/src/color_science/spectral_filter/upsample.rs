//! Clean-room non-linear 41-band (`380..=780 nm`) sigmoid-Gaussian spectral upsampling,
//! dual-CMF reflectance projection, monochromatic chromaticity lookup, and purity-gated
//! narrowband rejection (`589 nm` sodium notch + custom notch/bandpass, scalar + `wide::f32x8`).

use std::sync::LazyLock;

use wide::f32x8;

use super::{
    DET_EPS_F64, DualCmfSpace, NarrowbandSpectralParams, ONE_F64, SPACE_REC709, SPACE_REC2020,
    SPECTRAL_TABLES, ZERO_F64, cie_1931_2deg_xyz_wyman_nm, invert_mat3_f64,
};
use crate::constants::{RGB_CHANNELS, SPECTRAL_BAND_COUNT, XYZ_D65_TO_REC2020};

const SODIUM_D_LINE_NM: f64 = 589.0;
/// Chromaticity Gaussian inverse variance (`55.0`) for `589 nm` narrowband sodium notch (WGSL 1:1).
pub const SODIUM_CHROMA_INV_VAR: f32 = 55.0;
/// Purity onset (`0.72`) below which narrowband sodium notch is exact `0-ULP` identity (WGSL 1:1).
pub const SODIUM_PURITY_ONSET: f32 = 0.72;
/// Purity ramp span (`0.24`) from onset to full narrowband attenuation (WGSL 1:1).
pub const SODIUM_PURITY_SPAN: f32 = 0.24;
/// Peak narrowband attenuation fraction (`0.62`) at `strength = 1.0` for `589 nm` sodium (WGSL 1:1).
pub const SODIUM_NOTCH_ATTEN: f32 = 0.62;
const SODIUM_SUM_EPS: f32 = 1.0e-6;
const SODIUM_SIMD_LANES: usize = 8;

const SIGMOID_SEED_FLOOR: f64 = 1.0e-6;
const SIGMOID_MAX_SPECTRAL_DENSITY: f64 = 64.0;
const SIGMOID_AFFINITY_BASE_BETA: f64 = 2.0;
const SIGMOID_AFFINITY_PURITY_BETA: f64 = 80.0;
const SIGMOID_JAC_REG: f64 = 1.0e-9;
const SIGMOID_NEWTON_STEPS: usize = 10;
const SIGMOID_MAX_LOG_STEP: f64 = 4.0;
const SIGMOID_RESIDUAL_TOL: f64 = 1.0e-9;
const LOCUS_KNEE_POWER: i32 = 6;
const LOCUS_KNEE_INV_POWER: f64 = 1.0 / 6.0;
const LOCUS_LUMA_FLOOR_FRAC: f64 = 0.04;
const LOCUS_SAFETY_MARGIN: f64 = 0.998;

/// Smooth $C^\infty$ constant-luminance, constant-hue Reinhard knee (`p = 6`) pulling wide-gamut
/// negative-channel RGB inputs gently inside the non-negative cone before 41-band spectral
/// upsampling. Exact `0-ULP` identity for every in-gamut (`r, g, b >= 0`) input.
#[inline]
fn soft_compress_wide_gamut_to_cone(
    sp: &DualCmfSpace,
    rgb: [f32; RGB_CHANNELS],
) -> [f64; RGB_CHANNELS] {
    let raw = rgb.map(|c| {
        if c.is_finite() {
            f64::from(c)
        } else {
            ZERO_F64
        }
    });
    let min_ch = raw[0].min(raw[1]).min(raw[2]);
    if min_ch >= ZERO_F64 {
        return raw;
    }
    let peak = raw[0].max(raw[1]).max(raw[2]);
    if peak <= DET_EPS_F64 {
        return [ZERO_F64; RGB_CHANNELS];
    }
    let raw_luma = sp.luma[0] * raw[0] + sp.luma[1] * raw[1] + sp.luma[2] * raw[2];
    let anchor = raw_luma.max(peak * LOCUS_LUMA_FLOOR_FRAC).max(DET_EPS_F64);
    let excursion = ((anchor - min_ch) / anchor).max(ONE_F64);
    // Power-6 Reinhard curve `r / (1 + r^6)^(1/6) < 1`: compute in ratio form `(1 + r^-6)^(-1/6)`
    // so arbitrarily large negative excursions never overflow `f64`.
    let inv_exc = ONE_F64 / excursion;
    let compressed =
        LOCUS_SAFETY_MARGIN / (ONE_F64 + inv_exc.powi(LOCUS_KNEE_POWER)).powf(LOCUS_KNEE_INV_POWER);
    let scale = compressed * inv_exc;
    std::array::from_fn(|ch| (anchor + scale * (raw[ch] - anchor)).max(ZERO_F64))
}

#[expect(clippy::cast_possible_truncation, reason = "basis fits f32")]
fn eval_phi(sp: &DualCmfSpace, rgb: [f32; 3]) -> [f32; SPECTRAL_BAND_COUNT] {
    let r = rgb.map(f64::from);
    std::array::from_fn(|k| {
        (sp.phi[k][0] * r[0] + sp.phi[k][1] * r[1] + sp.phi[k][2] * r[2]) as f32
    })
}

#[expect(clippy::cast_possible_truncation, reason = "tristimulus fits f32")]
fn eval_s(sp: &DualCmfSpace, spec: &[f32; SPECTRAL_BAND_COUNT]) -> [f32; 3] {
    std::array::from_fn(|ch| {
        (0..SPECTRAL_BAND_COUNT)
            .map(|k| sp.s_mat[ch][k] * f64::from(spec[k]))
            .sum::<f64>() as f32
    })
}

#[must_use]
pub fn rgb_to_reflectance_41_rec2020(rgb: [f32; RGB_CHANNELS]) -> [f32; SPECTRAL_BAND_COUNT] {
    eval_phi(&SPECTRAL_TABLES.spaces[SPACE_REC2020], rgb)
}

#[must_use]
pub fn reflectance_41_to_rgb_rec2020(spectrum: &[f32; SPECTRAL_BAND_COUNT]) -> [f32; RGB_CHANNELS] {
    eval_s(&SPECTRAL_TABLES.spaces[SPACE_REC2020], spectrum)
}

#[must_use]
pub fn rgb_to_reflectance_41_rec709(rgb: [f32; RGB_CHANNELS]) -> [f32; SPECTRAL_BAND_COUNT] {
    eval_phi(&SPECTRAL_TABLES.spaces[SPACE_REC709], rgb)
}

#[must_use]
pub fn reflectance_41_to_rgb_rec709(spectrum: &[f32; SPECTRAL_BAND_COUNT]) -> [f32; RGB_CHANNELS] {
    eval_s(&SPECTRAL_TABLES.spaces[SPACE_REC709], spectrum)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "normalized non-negative spectral reflectance fits in f32"
)]
fn rgb_to_spectral_sigmoid_41_in_space(
    sp: &DualCmfSpace,
    rgb: [f32; RGB_CHANNELS],
) -> [f32; SPECTRAL_BAND_COUNT] {
    let pos = soft_compress_wide_gamut_to_cone(sp, rgb);
    let peak = pos[0].max(pos[1]).max(pos[2]);
    if !peak.is_finite() || peak <= DET_EPS_F64 {
        return [0.0; SPECTRAL_BAND_COUNT];
    }
    let u = [pos[0] / peak, pos[1] / peak, pos[2] / peak];
    let low = u[0].min(u[1]).min(u[2]);
    let purity = (ONE_F64 - low).clamp(ZERO_F64, ONE_F64);
    if purity <= 1.0e-6 {
        return [peak as f32; SPECTRAL_BAND_COUNT];
    }

    // Target CIE XYZ -> Rec.2020 normalized chromaticity for smooth C^inf locus affinity.
    let target_xyz: [f64; 3] = std::array::from_fn(|i| {
        (sp.rgb_to_xyz[i][0] * u[0] + sp.rgb_to_xyz[i][1] * u[1] + sp.rgb_to_xyz[i][2] * u[2])
            .max(DET_EPS_F64)
    });
    let rec2020_sp = &SPECTRAL_TABLES.spaces[SPACE_REC2020];
    let r2020: [f64; 3] = std::array::from_fn(|r| {
        (rec2020_sp.xyz_to_rgb[r][0] * target_xyz[0]
            + rec2020_sp.xyz_to_rgb[r][1] * target_xyz[1]
            + rec2020_sp.xyz_to_rgb[r][2] * target_xyz[2])
            .max(ZERO_F64)
    });
    let r_sum = (r2020[0] + r2020[1] + r2020[2]).max(DET_EPS_F64);
    let u_chroma = [r2020[0] / r_sum, r2020[1] / r_sum, r2020[2] / r_sum];

    // Pure C^inf Gaussian chromaticity-affinity prior (zero discrete argmin, zero purple flip):
    // reduces smoothly to a flat broadband seed at low/mid purity and localizes sharply onto
    // narrowband emitters (e.g. 589 nm Na D-line) as purity -> 1.
    let p2 = purity * purity;
    let lobe_mix = p2 * purity;
    let beta = SIGMOID_AFFINITY_BASE_BETA + SIGMOID_AFFINITY_PURITY_BETA * p2 * p2;
    let mut spec: [f64; SPECTRAL_BAND_COUNT] = std::array::from_fn(|k| {
        let bc = SPECTRAL_TABLES.band_chroma_rec2020[k];
        let d2 = (u_chroma[0] - bc[0]).powi(2)
            + (u_chroma[1] - bc[1]).powi(2)
            + (u_chroma[2] - bc[2]).powi(2);
        let lobe = (-beta * d2).exp();
        (ONE_F64 - lobe_mix + lobe_mix * lobe).max(SIGMOID_SEED_FLOOR)
    });
    let target_y = sp.luma[0] * u[0] + sp.luma[1] * u[1] + sp.luma[2] * u[2];
    let seed_y: f64 = (0..3)
        .map(|r| {
            sp.luma[r]
                * (0..SPECTRAL_BAND_COUNT)
                    .map(|k| sp.s_mat[r][k] * spec[k])
                    .sum::<f64>()
        })
        .sum();
    if seed_y > DET_EPS_F64 && target_y > DET_EPS_F64 {
        let gain = (target_y / seed_y).clamp(1.0e-3, SIGMOID_MAX_SPECTRAL_DENSITY);
        for slot in &mut spec {
            *slot = (*slot * gain).clamp(SIGMOID_SEED_FLOOR, SIGMOID_MAX_SPECTRAL_DENSITY);
        }
    }

    // Maximum-entropy damped Newton projection `s_k <- s_k * exp((S^T delta)_k)` preserves strict
    // non-negativity and peak localization while achieving exact tristimulus round-trip.
    for _ in 0..SIGMOID_NEWTON_STEPS {
        let cur_rgb: [f64; 3] = std::array::from_fn(|r| {
            (0..SPECTRAL_BAND_COUNT)
                .map(|k| sp.s_mat[r][k] * spec[k])
                .sum()
        });
        let res = [u[0] - cur_rgb[0], u[1] - cur_rgb[1], u[2] - cur_rgb[2]];
        if res[0].abs().max(res[1].abs()).max(res[2].abs()) <= SIGMOID_RESIDUAL_TOL {
            break;
        }
        let jac: [[f64; 3]; 3] = std::array::from_fn(|r| {
            std::array::from_fn(|c| {
                (0..SPECTRAL_BAND_COUNT)
                    .map(|k| sp.s_mat[r][k] * spec[k] * sp.s_mat[c][k])
                    .sum::<f64>()
                    + if r == c { SIGMOID_JAC_REG } else { ZERO_F64 }
            })
        });
        let j_inv = invert_mat3_f64(jac);
        let delta: [f64; 3] = std::array::from_fn(|i| {
            j_inv[i][0] * res[0] + j_inv[i][1] * res[1] + j_inv[i][2] * res[2]
        });
        for (k, slot) in spec.iter_mut().enumerate() {
            let step =
                (sp.s_mat[0][k] * delta[0] + sp.s_mat[1][k] * delta[1] + sp.s_mat[2][k] * delta[2])
                    .clamp(-SIGMOID_MAX_LOG_STEP, SIGMOID_MAX_LOG_STEP);
            *slot = (*slot * step.exp()).clamp(ZERO_F64, SIGMOID_MAX_SPECTRAL_DENSITY);
        }
    }
    std::array::from_fn(|k| (spec[k] * peak) as f32)
}

/// Clean-room smooth non-linear 41-band (`380..=780 nm`) algebraic-sigmoid spectral upsampling
/// in `Linear Rec.2020 (D65)`: reconstructs narrow emission/reflectance peaks for high-purity
/// colors and smooth broadband SPDs for low-purity colors with exact tristimulus round-trip.
#[must_use]
pub fn rgb_to_spectral_sigmoid_41_rec2020(rgb: [f32; RGB_CHANNELS]) -> [f32; SPECTRAL_BAND_COUNT] {
    rgb_to_spectral_sigmoid_41_in_space(&SPECTRAL_TABLES.spaces[SPACE_REC2020], rgb)
}

/// Clean-room smooth non-linear 41-band (`380..=780 nm`) algebraic-sigmoid spectral upsampling
/// in `Linear Rec.709 (D65)`.
#[must_use]
pub fn rgb_to_spectral_sigmoid_41_rec709(rgb: [f32; RGB_CHANNELS]) -> [f32; SPECTRAL_BAND_COUNT] {
    rgb_to_spectral_sigmoid_41_in_space(&SPECTRAL_TABLES.spaces[SPACE_REC709], rgb)
}

/// Evaluates a 41-band spectral transmittance curve `trans_41` non-linearly on a `Linear Rec.2020`
/// pixel via [`rgb_to_spectral_sigmoid_41_rec2020`] -> spectral multiplication -> CIE projection.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "normalized filtered spectral tristimulus fits in f32"
)]
pub fn apply_spectral_transmittance_41_nonlinear_rec2020(
    rgb: [f32; RGB_CHANNELS],
    trans_41: &[f64; SPECTRAL_BAND_COUNT],
    compensate_exposure: bool,
) -> [f32; RGB_CHANNELS] {
    let sp = &SPECTRAL_TABLES.spaces[SPACE_REC2020];
    let spec = rgb_to_spectral_sigmoid_41_in_space(sp, rgb);
    let comp = if compensate_exposure {
        let d65_y: f64 = (0..3)
            .map(|r| {
                sp.luma[r]
                    * (0..SPECTRAL_BAND_COUNT)
                        .map(|k| trans_41[k] * sp.s_mat[r][k])
                        .sum::<f64>()
            })
            .sum();
        ONE_F64 / d65_y.max(DET_EPS_F64)
    } else {
        ONE_F64
    };
    let filtered: [f32; SPECTRAL_BAND_COUNT] =
        std::array::from_fn(|k| (f64::from(spec[k]) * trans_41[k] * comp) as f32);
    eval_s(sp, &filtered).map(|c| c.max(0.0))
}

/// Normalized `(r, g, b)` (`r + g + b == 1`) `Linear Rec.2020 (D65)` chromaticity of a pure
/// monochromatic emission line at `wavelength_nm` (clamped non-negative on the Rec.2020 simplex).
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "normalized chromaticity in [0.0, 1.0] fits in f32"
)]
pub fn monochromatic_rec2020_chromaticity_nm(wavelength_nm: f64) -> [f32; RGB_CHANNELS] {
    let xyz = cie_1931_2deg_xyz_wyman_nm(wavelength_nm);
    let rgb_pos: [f64; RGB_CHANNELS] = std::array::from_fn(|r| {
        let m = XYZ_D65_TO_REC2020[r];
        (f64::from(m[0]) * xyz[0] + f64::from(m[1]) * xyz[1] + f64::from(m[2]) * xyz[2])
            .max(ZERO_F64)
    });
    let sum = (rgb_pos[0] + rgb_pos[1] + rgb_pos[2]).max(DET_EPS_F64);
    let r = (rgb_pos[0] / sum) as f32;
    let g = (rgb_pos[1] / sum) as f32;
    let b = (1.0_f32 - r - g).max(0.0);
    [r, g, b]
}

static SODIUM_589_REC2020_CHROMA: LazyLock<[f32; RGB_CHANNELS]> =
    LazyLock::new(|| monochromatic_rec2020_chromaticity_nm(SODIUM_D_LINE_NM));

/// Returns the canonical `589 nm` sodium-D monochromatic chromaticity in `Linear Rec.2020 (D65)`.
#[inline]
#[must_use]
pub fn sodium_589_rec2020_chromaticity() -> [f32; RGB_CHANNELS] {
    *SODIUM_589_REC2020_CHROMA
}

/// Purity-gated narrowband `589 nm` sodium-vapor emission suppression in `Linear Rec.2020 (D65)`:
/// exact `0-ULP` identity on D65 neutrals, broadband low-purity skin/foliage (`purity <= 0.72`),
/// and non-amber hues, while deeply attenuating monochromatic `589 nm` orange-amber streetlamps.
#[inline]
#[must_use]
pub fn apply_narrowband_sodium_notch_rec2020(
    rgb: [f32; RGB_CHANNELS],
    strength: f32,
) -> [f32; RGB_CHANNELS] {
    if !strength.is_finite() || strength <= 0.0 {
        return rgb;
    }
    let s = strength.clamp(0.0, 1.0);
    let pos = rgb.map(|c| c.max(0.0));
    let peak = pos[0].max(pos[1]).max(pos[2]);
    let low = pos[0].min(pos[1]).min(pos[2]);
    if peak <= SODIUM_SUM_EPS {
        return rgb;
    }
    let purity = 1.0 - low / peak;
    if purity <= SODIUM_PURITY_ONSET {
        return rgb;
    }
    let sum = (pos[0] + pos[1] + pos[2]).max(SODIUM_SUM_EPS);
    let target = *SODIUM_589_REC2020_CHROMA;
    let dr = pos[0] / sum - target[0];
    let dg = pos[1] / sum - target[1];
    let db = pos[2] / sum - target[2];
    let d2 = dr * dr + dg * dg + db * db;
    let p_t = ((purity - SODIUM_PURITY_ONSET) / SODIUM_PURITY_SPAN).clamp(0.0, 1.0);
    let p_gate = p_t * p_t * (3.0 - 2.0 * p_t);
    let notch = s * SODIUM_NOTCH_ATTEN * p_gate * (-SODIUM_CHROMA_INV_VAR * d2).exp();
    if notch <= SODIUM_SUM_EPS {
        return rgb;
    }
    let atten_rg = 1.0 - notch;
    [rgb[0] * atten_rg, rgb[1] * atten_rg, rgb[2]]
}

/// Purity-gated non-linear narrowband spectral rejection/bandpass for custom optical filters in
/// `Linear Rec.2020 (D65)`, mirrored 1:1 in `shaders/include/color_science.tmpl.wgsl`.
#[inline]
#[must_use]
pub fn apply_narrowband_custom_filter_rec2020(
    rgb: [f32; RGB_CHANNELS],
    params: &NarrowbandSpectralParams,
) -> [f32; RGB_CHANNELS] {
    if !params.strength.is_finite() || params.strength <= 0.0 {
        return rgb;
    }
    let s = params.strength.clamp(0.0, 1.0);
    let pos = rgb.map(|c| c.max(0.0));
    let peak = pos[0].max(pos[1]).max(pos[2]);
    let low = pos[0].min(pos[1]).min(pos[2]);
    if peak <= SODIUM_SUM_EPS {
        return rgb;
    }
    let purity = 1.0 - low / peak;
    if purity <= SODIUM_PURITY_ONSET {
        return rgb;
    }
    let sum = (pos[0] + pos[1] + pos[2]).max(SODIUM_SUM_EPS);
    let target = params.target_chroma_rec2020;
    let dr = pos[0] / sum - target[0];
    let dg = pos[1] / sum - target[1];
    let db = pos[2] / sum - target[2];
    let d2 = dr * dr + dg * dg + db * db;
    let p_t = ((purity - SODIUM_PURITY_ONSET) / SODIUM_PURITY_SPAN).clamp(0.0, 1.0);
    let p_gate = p_t * p_t * (3.0 - 2.0 * p_t);
    let match_w = (-params.chroma_inv_var.max(1.0) * d2).exp();
    let reject_w = if params.is_bandpass {
        1.0 - match_w
    } else {
        match_w
    };
    let atten = s * SODIUM_NOTCH_ATTEN * p_gate * reject_w;
    if atten <= SODIUM_SUM_EPS {
        return rgb;
    }
    let gain = 1.0 - atten;
    [rgb[0] * gain, rgb[1] * gain, rgb[2] * gain]
}

/// `wide::f32x8` 8-pixel SIMD narrowband `589 nm` sodium-vapor emission notch across a
/// `Linear Rec.2020 (D65)` plane (`0-ULP` identity on neutral D65 and low-purity broadband colors).
pub fn apply_narrowband_sodium_notch_rec2020_in_place_simd(
    plane: &mut [[f32; RGB_CHANNELS]],
    strength: f32,
) {
    if !strength.is_finite() || strength <= 0.0 {
        return;
    }
    let s = strength.clamp(0.0, 1.0);
    let target = *SODIUM_589_REC2020_CHROMA;
    let (tr, tg, tb) = (
        f32x8::splat(target[0]),
        f32x8::splat(target[1]),
        f32x8::splat(target[2]),
    );
    let eps = f32x8::splat(SODIUM_SUM_EPS);
    let onset = f32x8::splat(SODIUM_PURITY_ONSET);
    let inv_span = f32x8::splat(1.0 / SODIUM_PURITY_SPAN);
    let neg_inv_var = f32x8::splat(-SODIUM_CHROMA_INV_VAR);
    let gain_k = f32x8::splat(s * SODIUM_NOTCH_ATTEN);
    let (chunks, rem) = plane.as_chunks_mut::<SODIUM_SIMD_LANES>();
    for chunk in chunks {
        let r = f32x8::from(std::array::from_fn(|i| chunk[i][0]));
        let g = f32x8::from(std::array::from_fn(|i| chunk[i][1]));
        let b = f32x8::from(std::array::from_fn(|i| chunk[i][2]));
        let (pr, pg, pb) = (r.max(f32x8::ZERO), g.max(f32x8::ZERO), b.max(f32x8::ZERO));
        let peak = pr.max(pg).max(pb);
        let low = pr.min(pg).min(pb);
        let purity = f32x8::ONE - low / peak.max(eps);
        let active = peak.simd_gt(eps) & purity.simd_gt(onset);
        if !active.any() {
            continue;
        }
        let inv_sum = f32x8::ONE / (pr + pg + pb).max(eps);
        let (dr, dg, db) = (pr * inv_sum - tr, pg * inv_sum - tg, pb * inv_sum - tb);
        let d2 = dr * dr + dg * dg + db * db;
        let pt = ((purity - onset) * inv_span)
            .max(f32x8::ZERO)
            .min(f32x8::ONE);
        let p_gate = pt * pt * (f32x8::splat(3.0) - f32x8::splat(2.0) * pt);
        let notch = gain_k * p_gate * (neg_inv_var * d2).exp();
        let apply = active & notch.simd_gt(eps);
        let scale = f32x8::ONE - notch;
        let nr = apply.bitselect(r * scale, r).to_array();
        let ng = apply.bitselect(g * scale, g).to_array();
        for i in 0..SODIUM_SIMD_LANES {
            chunk[i][0] = nr[i];
            chunk[i][1] = ng[i];
        }
    }
    for px in rem {
        *px = apply_narrowband_sodium_notch_rec2020(*px, s);
    }
}

/// `wide::f32x8` 8-pixel SIMD narrowband custom notch/bandpass rejection across a
/// `Linear Rec.2020 (D65)` plane (`0-ULP` identity on D65 neutrals & low-purity broadband colors).
pub fn apply_narrowband_custom_filter_rec2020_in_place_simd(
    plane: &mut [[f32; RGB_CHANNELS]],
    params: &NarrowbandSpectralParams,
) {
    if !params.strength.is_finite() || params.strength <= 0.0 {
        return;
    }
    let s = params.strength.clamp(0.0, 1.0);
    let target = params.target_chroma_rec2020;
    let (tr, tg, tb) = (
        f32x8::splat(target[0]),
        f32x8::splat(target[1]),
        f32x8::splat(target[2]),
    );
    let eps = f32x8::splat(SODIUM_SUM_EPS);
    let onset = f32x8::splat(SODIUM_PURITY_ONSET);
    let inv_span = f32x8::splat(1.0 / SODIUM_PURITY_SPAN);
    let neg_inv_var = f32x8::splat(-params.chroma_inv_var.max(1.0));
    let gain_k = f32x8::splat(s * SODIUM_NOTCH_ATTEN);
    let (chunks, rem) = plane.as_chunks_mut::<SODIUM_SIMD_LANES>();
    for chunk in chunks {
        let r = f32x8::from(std::array::from_fn(|i| chunk[i][0]));
        let g = f32x8::from(std::array::from_fn(|i| chunk[i][1]));
        let b = f32x8::from(std::array::from_fn(|i| chunk[i][2]));
        let (pr, pg, pb) = (r.max(f32x8::ZERO), g.max(f32x8::ZERO), b.max(f32x8::ZERO));
        let peak = pr.max(pg).max(pb);
        let low = pr.min(pg).min(pb);
        let purity = f32x8::ONE - low / peak.max(eps);
        let active = peak.simd_gt(eps) & purity.simd_gt(onset);
        if !active.any() {
            continue;
        }
        let inv_sum = f32x8::ONE / (pr + pg + pb).max(eps);
        let (dr, dg, db) = (pr * inv_sum - tr, pg * inv_sum - tg, pb * inv_sum - tb);
        let d2 = dr * dr + dg * dg + db * db;
        let pt = ((purity - onset) * inv_span)
            .max(f32x8::ZERO)
            .min(f32x8::ONE);
        let p_gate = pt * pt * (f32x8::splat(3.0) - f32x8::splat(2.0) * pt);
        let match_w = (neg_inv_var * d2).exp();
        let reject_w = if params.is_bandpass {
            f32x8::ONE - match_w
        } else {
            match_w
        };
        let atten = gain_k * p_gate * reject_w;
        let apply = active & atten.simd_gt(eps);
        let scale = f32x8::ONE - atten;
        let nr = apply.bitselect(r * scale, r).to_array();
        let ng = apply.bitselect(g * scale, g).to_array();
        let nb = apply.bitselect(b * scale, b).to_array();
        for i in 0..SODIUM_SIMD_LANES {
            chunk[i] = [nr[i], ng[i], nb[i]];
        }
    }
    for px in rem {
        *px = apply_narrowband_custom_filter_rec2020(*px, params);
    }
}
