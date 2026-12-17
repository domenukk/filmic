//! `wide::f32x8` 8-pixel `SoA` SIMD wide-gamut color transforms (`sRGB`, `Display P3`, `Rec.2020`,
//! exact dyadic SMPTE ST 2084 `PQ`, `HLG`, `BT.709`, `DCI`, `Gamma`) and linear straight-alpha compositing.

#![forbid(unsafe_code)]

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use crate::icc::{DISPLAY_P3_TO_REC2020, REC2020_TO_DISPLAY_P3, SRGB_TO_REC2020};

const SIMD_CHUNK_PX: usize = 2048;

/// ITU-R BT.2100 reference mastering display peak luminance (`1000.0 cd/m²`) for HLG OOTF.
pub const HLG_REFERENCE_PEAK_NITS: f32 = 1_000.0;
const HLG_MIN_PEAK_NITS: f32 = 100.0;
const HLG_MAX_PEAK_NITS: f32 = 10_000.0;
const HLG_BASE_SYSTEM_GAMMA: f32 = 1.2;
const HLG_LOG10_GAMMA_SLOPE: f32 = 0.42;
const HLG_A: f32 = 0.178_832_77;
const HLG_B: f32 = 0.284_668_92;
const HLG_C: f32 = 0.559_910_7;
const HLG_DIFFUSE_WHITE_SIGNAL: f32 = 0.75;
const BT2020_LUMA_WEIGHTS: [f32; 3] = [0.262_700_2, 0.677_998_1, 0.059_301_7];
const P3_LUMA_WEIGHTS: [f32; 3] = [0.228_974_6, 0.691_738_5, 0.079_286_9];
const SRGB_LUMA_WEIGHTS: [f32; 3] = [0.212_672_9, 0.715_152_2, 0.072_175_0];

/// Computes the ITU-R BT.2100 Table 5 Note 5f HLG OOTF system gamma
/// `gamma = 1.2 + 0.42 * log10(Lw / 1000)` (`1.2` at `1000 cd/m²` reference peak).
#[inline]
#[must_use]
pub fn hlg_system_gamma_bt2100(peak_nits: f32) -> f32 {
    let lw = if peak_nits.is_finite() {
        peak_nits.clamp(HLG_MIN_PEAK_NITS, HLG_MAX_PEAK_NITS)
    } else {
        HLG_REFERENCE_PEAK_NITS
    };
    HLG_BASE_SYSTEM_GAMMA + HLG_LOG10_GAMMA_SLOPE * (lw / HLG_REFERENCE_PEAK_NITS).log10()
}

#[inline]
fn hlg_inv_oetf_scalar(e: f32) -> f32 {
    let x = e.clamp(0.0, 1.0);
    if x <= 0.5 {
        (x * x) / 3.0
    } else {
        (((x - HLG_C) / HLG_A).exp() + HLG_B) / 12.0
    }
}

#[inline]
fn hlg_inv_oetf_simd(v: f32x8) -> f32x8 {
    let e = v.max(f32x8::ZERO).min(f32x8::ONE);
    let lo = (e * e) * f32x8::splat(1.0 / 3.0);
    let hi = (((e - f32x8::splat(HLG_C)) * f32x8::splat(1.0 / HLG_A)).exp() + f32x8::splat(HLG_B))
        * f32x8::splat(1.0 / 12.0);
    e.simd_gt(f32x8::splat(0.5)).bitselect(hi, lo)
}

/// Applies the full ITU-R BT.2100 HLG inverse OETF + luminance-coupled system-gamma OOTF
/// (`C_d = C_s * Y_s^(gamma - 1) / Y_white`), preserving exact chromaticity while anchoring `75%`
/// HLG to `1.0` ISO 22028-5 / BT.2408 diffuse white (`203 cd/m²`) and `100%` HLG to `~4.926` at
/// `1000 cd/m²`.
#[inline]
fn eval_hlg_ootf_triplet_simd(
    enc: [f32x8; 3],
    luma_weights: [f32; 3],
    peak_nits: f32,
    max_hdr: f32x8,
) -> [f32x8; 3] {
    let gamma = hlg_system_gamma_bt2100(peak_nits);
    let inv_white = 1.0 / hlg_inv_oetf_scalar(HLG_DIFFUSE_WHITE_SIGNAL).powf(gamma);
    let scene = enc.map(hlg_inv_oetf_simd);
    let ys = scene[0] * f32x8::splat(luma_weights[0])
        + scene[1] * f32x8::splat(luma_weights[1])
        + scene[2] * f32x8::splat(luma_weights[2]);
    let pos = ys.simd_gt(f32x8::splat(1.0e-12));
    let safe_ys = pos.bitselect(ys, f32x8::ONE);
    let ootf = pos.bitselect(
        safe_ys.powf_simd(f32x8::splat(gamma - 1.0)) * f32x8::splat(inv_white),
        f32x8::ZERO,
    );
    scene.map(|c| (c * ootf).max(f32x8::ZERO).min(max_hdr))
}

/// Electro-optical transfer curve of decoded JPEG XL float samples.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JxlTransferCurve {
    /// Linear light (`[0.0, max_hdr_linear]`).
    Linear,
    /// IEC 61966-2-1 piecewise `sRGB`.
    Srgb,
    /// ITU-R BT.709 / SMPTE 170M transfer curve.
    Bt709,
    /// DCI `2.6` pure power gamma.
    Dci,
    /// SMPTE ST 2084 Perceptual Quantizer (`203 cd/m^2` ISO 22028-5 diffuse white = `1.0`).
    Pq,
    /// ITU-R BT.2100 / BT.2408 Hybrid Log-Gamma (`75%` HLG = `1.0` diffuse white).
    Hlg,
    /// Explicit power-law gamma (`1 / g` when `g in (0, 1]`, or direct exponent `g > 1`).
    Gamma(f32),
}

/// Primary chromaticities of decoded JPEG XL float samples.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JxlSourcePrimaries {
    /// Rec.709 / `sRGB` (`D65`).
    Srgb,
    /// `Display P3` (`D65`).
    DisplayP3,
    /// ITU-R `BT.2020` / `BT.2100` (`D65`).
    Rec2020,
}

#[inline]
fn srgb_eotf_simd(v: f32x8) -> f32x8 {
    let x = v.max(f32x8::ZERO);
    let lo = x * f32x8::splat(1.0 / 12.92);
    let hi = ((x + f32x8::splat(0.055)) * f32x8::splat(1.0 / 1.055)).powf_simd(f32x8::splat(2.4));
    x.simd_gt(f32x8::splat(0.040_45)).bitselect(hi, lo)
}

#[inline]
fn srgb_oetf_simd(l: f32x8) -> f32x8 {
    let x = l.max(f32x8::ZERO).min(f32x8::ONE);
    let lo = x * f32x8::splat(12.92);
    let hi = x
        .powf_simd(f32x8::splat(1.0 / 2.4))
        .mul_add(f32x8::splat(1.055), f32x8::splat(-0.055));
    x.simd_gt(f32x8::splat(0.003_130_8)).bitselect(hi, lo)
}

const PQ_M1: f32 = 2_610.0 / 16_384.0;
const PQ_M2: f32 = 2_523.0 / 32.0;
const PQ_C1: f32 = 3_424.0 / 4_096.0;
const PQ_ONE_MINUS_C1: f32 = 1.0 - PQ_C1;
const PQ_C3: f32 = 2_392.0 / 128.0;
const PQ_DIFFUSE_TO_10K_SCALE: f32 = 203.0 / 10_000.0;
const PQ_LN_COEFF_3: f32 = 1.0 / 3.0;
const PQ_LN_COEFF_4: f32 = 0.25;
const PQ_LN_COEFF_5: f32 = 0.2;
const PQ_LN_COEFF_6: f32 = 1.0 / 6.0;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PARALLEL_PQ_PIXELS: usize = 65_536;

#[inline]
fn pq_oetf_from_diffuse_simd(v: f32x8) -> f32x8 {
    let y = (v.max(f32x8::ZERO) * f32x8::splat(PQ_DIFFUSE_TO_10K_SCALE)).min(f32x8::ONE);
    let pos = y.simd_gt(f32x8::ZERO);
    let safe_y = pos.bitselect(y, f32x8::ONE);
    let ym = (safe_y.ln() * f32x8::splat(PQ_M1)).exp();
    // Cancellation-safe u = 1 - (C1 + C2*ym)/(1 + C3*ym) = (1 - C1)*(1 - ym)/(1 + C3*ym) in [0, 0.1641].
    // 6-term Horner for -ln(1 - u) matches exact powf within 4e-10 while avoiding a second SIMD ln().
    let u = (f32x8::splat(PQ_ONE_MINUS_C1) * (f32x8::ONE - ym))
        / (f32x8::ONE + f32x8::splat(PQ_C3) * ym);
    let neg_ln = u * u.mul_add(
        u.mul_add(
            u.mul_add(
                u.mul_add(
                    u.mul_add(f32x8::splat(PQ_LN_COEFF_6), f32x8::splat(PQ_LN_COEFF_5)),
                    f32x8::splat(PQ_LN_COEFF_4),
                ),
                f32x8::splat(PQ_LN_COEFF_3),
            ),
            f32x8::splat(0.5),
        ),
        f32x8::ONE,
    );
    pos.bitselect((f32x8::splat(-PQ_M2) * neg_ln).exp(), f32x8::ZERO)
}

#[inline]
fn encode_pq_chunk_simd(src_chunk: &[[f32; 3]], dst_chunk: &mut [f32]) {
    let clean = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
    let (sb, sr) = src_chunk.as_chunks::<8>();
    let (db, dr) = dst_chunk.as_chunks_mut::<24>();
    for (d_blk, s_blk) in db.iter_mut().zip(sb) {
        let rv = pq_oetf_from_diffuse_simd(f32x8::from(s_blk.map(|p| clean(p[0])))).to_array();
        let gv = pq_oetf_from_diffuse_simd(f32x8::from(s_blk.map(|p| clean(p[1])))).to_array();
        let bv = pq_oetf_from_diffuse_simd(f32x8::from(s_blk.map(|p| clean(p[2])))).to_array();
        for l in 0..8 {
            let o = l * 3;
            d_blk[o] = rv[l];
            d_blk[o + 1] = gv[l];
            d_blk[o + 2] = bv[l];
        }
    }
    for (idx, &[r, g, b]) in sr.iter().enumerate() {
        let res = pq_oetf_from_diffuse_simd(f32x8::from([
            clean(r),
            clean(g),
            clean(b),
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
        ]))
        .to_array();
        let o = idx * 3;
        dr[o] = res[0];
        dr[o + 1] = res[1];
        dr[o + 2] = res[2];
    }
}

/// Converts `Linear Rec.2020 (D65)` HDR pixels (`1.0` = `203 cd/m²` diffuse white, up to `~49.26`
/// = `10,000 cd/m²`) into interleaved `[R, G, B]` SMPTE ST-2084 PQ `[0.0, 1.0]` floats using
/// `wide::f32x8` SIMD and bounded Rayon parallelism (`>= 65,536` px on native targets).
#[must_use]
pub fn encode_linear_rec2020_to_pq_flat_simd(linear_rec2020: &[[f32; 3]]) -> Vec<f32> {
    let mut out = vec![0.0_f32; linear_rec2020.len().saturating_mul(3)];
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if linear_rec2020.len() >= MIN_PARALLEL_PQ_PIXELS {
        linear_rec2020
            .par_chunks(SIMD_CHUNK_PX)
            .zip(out.par_chunks_mut(SIMD_CHUNK_PX * 3))
            .for_each(|(src, dst)| encode_pq_chunk_simd(src, dst));
        return out;
    }
    encode_pq_chunk_simd(linear_rec2020, &mut out);
    out
}

#[inline]
fn pq_eotf_simd(v: f32x8, max_hdr: f32x8) -> f32x8 {
    const INV_M2: f32 = 32.0 / 2523.0;
    const INV_M1: f32 = 16_384.0 / 2610.0;
    const C1: f32 = 3424.0 / 4096.0;
    const C2: f32 = 2413.0 / 128.0;
    const C3: f32 = 2392.0 / 128.0;
    let e = v.max(f32x8::ZERO).min(f32x8::ONE);
    let ep = e.powf_simd(f32x8::splat(INV_M2));
    let num = (ep - f32x8::splat(C1)).max(f32x8::ZERO);
    let den = ep
        .mul_add(f32x8::splat(-C3), f32x8::splat(C2))
        .max(f32x8::splat(1.0e-6));
    ((num / den).powf_simd(f32x8::splat(INV_M1)) * f32x8::splat(10_000.0 / 203.0)).min(max_hdr)
}

#[inline]
fn eval_eotf_simd(v: f32x8, curve: JxlTransferCurve, max_hdr: f32x8) -> f32x8 {
    match curve {
        JxlTransferCurve::Linear => v.max(f32x8::ZERO).min(max_hdr),
        JxlTransferCurve::Srgb => srgb_eotf_simd(v).min(max_hdr),
        JxlTransferCurve::Bt709 => {
            let x = v.max(f32x8::ZERO);
            let lo = x * f32x8::splat(1.0 / 4.5);
            let hi = ((x + f32x8::splat(0.099)) * f32x8::splat(1.0 / 1.099))
                .powf_simd(f32x8::splat(1.0 / 0.45));
            x.simd_gt(f32x8::splat(0.081))
                .bitselect(hi, lo)
                .min(max_hdr)
        }
        JxlTransferCurve::Dci => v.max(f32x8::ZERO).powf_simd(f32x8::splat(2.6)).min(max_hdr),
        JxlTransferCurve::Pq => pq_eotf_simd(v, max_hdr),
        JxlTransferCurve::Hlg => {
            let gamma = hlg_system_gamma_bt2100(HLG_REFERENCE_PEAK_NITS);
            let inv_white = 1.0 / hlg_inv_oetf_scalar(HLG_DIFFUSE_WHITE_SIGNAL).powf(gamma);
            (hlg_inv_oetf_simd(v).powf_simd(f32x8::splat(gamma)) * f32x8::splat(inv_white))
                .min(max_hdr)
        }
        JxlTransferCurve::Gamma(g) => {
            let exp = if g > 0.0 && g <= 1.0 {
                1.0 / g
            } else if g > 1.0 {
                g
            } else {
                2.2
            };
            v.max(f32x8::ZERO)
                .powf_simd(f32x8::splat(exp.clamp(0.2, 8.0)))
                .min(max_hdr)
        }
    }
}

#[inline]
fn mat3_simd([r, g, b]: [f32x8; 3], m: &[[f32; 3]; 3]) -> [f32x8; 3] {
    [
        r * f32x8::splat(m[0][0]) + g * f32x8::splat(m[0][1]) + b * f32x8::splat(m[0][2]),
        r * f32x8::splat(m[1][0]) + g * f32x8::splat(m[1][1]) + b * f32x8::splat(m[1][2]),
        r * f32x8::splat(m[2][0]) + g * f32x8::splat(m[2][1]) + b * f32x8::splat(m[2][2]),
    ]
}

#[inline]
fn load_8(samples: &[f32], base: usize, has_alpha: bool, n: usize) -> ([f32x8; 3], f32x8) {
    let (mut red, mut green, mut blue, mut alpha) = ([0.0; 8], [0.0; 8], [0.0; 8], [1.0; 8]);
    let stride = if has_alpha { 4 } else { 3 };
    for k in 0..n {
        let o = (base + k) * stride;
        (red[k], green[k], blue[k]) = (samples[o], samples[o + 1], samples[o + 2]);
        if has_alpha {
            let av = samples[o + 3];
            alpha[k] = if av.is_finite() {
                av.clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
    }
    (
        [f32x8::from(red), f32x8::from(green), f32x8::from(blue)],
        f32x8::from(alpha),
    )
}

/// Converts interleaved `RGB` or `RGBA` float samples into `Linear Rec.2020 (D65)` via `f32x8` SIMD,
/// compositing straight alpha in linear light.
#[must_use]
pub fn convert_float_frame_to_rec2020_simd(
    samples: &[f32],
    has_alpha: bool,
    curve: JxlTransferCurve,
    primaries: JxlSourcePrimaries,
    max_hdr_linear: f32,
) -> Vec<[f32; 3]> {
    let px = samples.len() / if has_alpha { 4 } else { 3 };
    let mut out = vec![[0.0_f32; 3]; px];
    if px == 0 {
        return out;
    }
    let max_v = f32x8::splat(max_hdr_linear.max(1.0));
    let work = |(ci, chunk): (usize, &mut [[f32; 3]])| {
        let base = ci * SIMD_CHUNK_PX;
        let mut i = 0;
        while i < chunk.len() {
            let n = (chunk.len() - i).min(8);
            let (enc, av) = load_8(samples, base + i, has_alpha, n);
            let lin_unpremul = if matches!(curve, JxlTransferCurve::Hlg) {
                let lw = match primaries {
                    JxlSourcePrimaries::Rec2020 => BT2020_LUMA_WEIGHTS,
                    JxlSourcePrimaries::DisplayP3 => P3_LUMA_WEIGHTS,
                    JxlSourcePrimaries::Srgb => SRGB_LUMA_WEIGHTS,
                };
                eval_hlg_ootf_triplet_simd(enc, lw, HLG_REFERENCE_PEAK_NITS, max_v)
            } else {
                [
                    eval_eotf_simd(enc[0], curve, max_v),
                    eval_eotf_simd(enc[1], curve, max_v),
                    eval_eotf_simd(enc[2], curve, max_v),
                ]
            };
            let lin = lin_unpremul.map(|c| c * av);
            let rec = match primaries {
                JxlSourcePrimaries::Rec2020 => lin,
                JxlSourcePrimaries::DisplayP3 => mat3_simd(lin, &DISPLAY_P3_TO_REC2020),
                JxlSourcePrimaries::Srgb => mat3_simd(lin, &SRGB_TO_REC2020),
            };
            let (ra, ga, ba) = (rec[0].to_array(), rec[1].to_array(), rec[2].to_array());
            for k in 0..n {
                chunk[i + k] = [ra[k], ga[k], ba[k]];
            }
            i += 8;
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    out.par_chunks_mut(SIMD_CHUNK_PX).enumerate().for_each(work);
    #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
    for p in out.chunks_mut(SIMD_CHUNK_PX).enumerate() {
        work(p);
    }
    out
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 255.0] rounded f32 fits u8"
)]
#[inline]
fn to_u8_lanes(v: f32x8) -> [u8; 8] {
    (v.max(f32x8::ZERO).min(f32x8::ONE) * f32x8::splat(255.0) + f32x8::splat(0.5))
        .to_array()
        .map(|x| (x.floor() as u32).min(255) as u8)
}

/// Converts interleaved `RGB` or `RGBA` float samples into packed `RGB8` bytes via `f32x8` SIMD.
#[must_use]
pub fn convert_float_frame_to_rgb8_simd(
    samples: &[f32],
    has_alpha: bool,
    linearize_with: Option<JxlTransferCurve>,
    bt2020_to_p3: bool,
    max_hdr_linear: f32,
) -> Vec<u8> {
    let px = samples.len() / if has_alpha { 4 } else { 3 };
    let mut out = vec![0_u8; px * 3];
    if px == 0 {
        return out;
    }
    let max_v = f32x8::splat(max_hdr_linear.max(1.0));
    let work = |(ci, bytes): (usize, &mut [u8])| {
        let base = ci * SIMD_CHUNK_PX;
        let len = bytes.len() / 3;
        let mut i = 0;
        while i < len {
            let n = (len - i).min(8);
            let (raw, av) = load_8(samples, base + i, has_alpha, n);
            let enc = if let Some(curve) = linearize_with {
                let mut lin = if matches!(curve, JxlTransferCurve::Hlg) {
                    let lw = if bt2020_to_p3 {
                        BT2020_LUMA_WEIGHTS
                    } else {
                        P3_LUMA_WEIGHTS
                    };
                    eval_hlg_ootf_triplet_simd(raw, lw, HLG_REFERENCE_PEAK_NITS, max_v)
                        .map(|c| c * av)
                } else {
                    [
                        eval_eotf_simd(raw[0], curve, max_v) * av,
                        eval_eotf_simd(raw[1], curve, max_v) * av,
                        eval_eotf_simd(raw[2], curve, max_v) * av,
                    ]
                };
                for c in &mut lin {
                    let rolled = *c / (f32x8::ONE + f32x8::splat(0.35) * (*c - f32x8::ONE));
                    *c = c.simd_gt(f32x8::ONE).bitselect(rolled, *c);
                }
                if bt2020_to_p3 {
                    lin = mat3_simd(lin, &REC2020_TO_DISPLAY_P3);
                }
                lin.map(srgb_oetf_simd)
            } else if has_alpha {
                raw.map(|c| srgb_oetf_simd(srgb_eotf_simd(c) * av))
            } else {
                raw
            };
            let (rb, gb, bb) = (
                to_u8_lanes(enc[0]),
                to_u8_lanes(enc[1]),
                to_u8_lanes(enc[2]),
            );
            for k in 0..n {
                let o = (i + k) * 3;
                (bytes[o], bytes[o + 1], bytes[o + 2]) = (rb[k], gb[k], bb[k]);
            }
            i += 8;
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    out.par_chunks_mut(SIMD_CHUNK_PX * 3)
        .enumerate()
        .for_each(work);
    #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
    for p in out.chunks_mut(SIMD_CHUNK_PX * 3).enumerate() {
        work(p);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jxl_color_simd_multi_chunk_roundtrip_matches_single_pixel() {
        let count = SIMD_CHUNK_PX + 19;
        let mut samples = Vec::with_capacity(count * 3);
        for i in 0..count {
            let t = f32::from(u16::try_from(i % 256).unwrap_or(0)) / 255.0;
            samples.extend_from_slice(&[t, (t * 0.7).min(1.0), (1.0 - t * 0.5).max(0.0)]);
        }
        let rec = convert_float_frame_to_rec2020_simd(
            &samples,
            false,
            JxlTransferCurve::Hlg,
            JxlSourcePrimaries::Rec2020,
            64.0,
        );
        assert_eq!(rec.len(), count);
        let single = convert_float_frame_to_rec2020_simd(
            &samples[3 * SIMD_CHUNK_PX..3 * (SIMD_CHUNK_PX + 1)],
            false,
            JxlTransferCurve::Hlg,
            JxlSourcePrimaries::Rec2020,
            64.0,
        );
        assert_eq!(
            rec[SIMD_CHUNK_PX].map(f32::to_bits),
            single[0].map(f32::to_bits)
        );

        let rgb8 = convert_float_frame_to_rgb8_simd(
            &samples,
            false,
            Some(JxlTransferCurve::Srgb),
            false,
            64.0,
        );
        assert_eq!(rgb8.len(), count * 3);
    }
}
