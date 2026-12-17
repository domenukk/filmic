//! Fast pyramid box-averaged airlight estimation for multi-megapixel float planes and `RGB8`
//! buffers with fused domain decoding, negative-scan inversion, `wide::f32x8` SIMD, and `rayon`
//! row parallelism (`<= 512 px` long edge, `<= 3 MiB` temporary plane, zero full-frame clones).

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use wide::f32x8;

use super::{GLOBAL_AIRLIGHT_SAMPLE_MAX_EDGE, decode_domain_px};
use crate::{
    color_science::{
        MultiscalePyramidDomain, NegativeScanConfig, apply_negative_scan_inversion_scalar_rgb,
        srgb_u8_to_linear_lut,
    },
    constants::{
        RGB_CHANNELS, SRGB_EOTF_CUT, SRGB_EOTF_GAMMA, SRGB_EOTF_LINEAR_SLOPE, SRGB_EOTF_OFFSET,
        SRGB_EOTF_SCALE, U8_MAX_F32,
    },
};

const SIMD_LANES: usize = 8;
const EOTF_LOG_FLOOR: f32 = 1.0e-7;
#[cfg(not(target_arch = "wasm32"))]
const MIN_PARALLEL_AIRLIGHT_PIXELS: usize = 65_536;

#[inline]
fn sanitize_nonneg_finite_scalar(v: f32) -> f32 {
    if v.is_finite() { v.max(0.0) } else { 0.0 }
}

#[inline]
fn sanitize_nonneg_finite_simd8(v: f32x8) -> f32x8 {
    let finite = v.is_finite();
    finite.bitselect(v.max(f32x8::ZERO), f32x8::ZERO)
}

#[inline]
fn iec_eotf_ext_simd8(enc: f32x8) -> f32x8 {
    let pos = sanitize_nonneg_finite_simd8(enc);
    let cut = f32x8::splat(SRGB_EOTF_CUT);
    let linear_branch = pos * f32x8::splat(1.0 / SRGB_EOTF_LINEAR_SLOPE);
    let base = ((pos + f32x8::splat(SRGB_EOTF_OFFSET)) * f32x8::splat(1.0 / SRGB_EOTF_SCALE))
        .max(f32x8::splat(EOTF_LOG_FLOOR));
    let gamma_branch = (base.ln() * f32x8::splat(SRGB_EOTF_GAMMA)).exp();
    pos.simd_le(cut).bitselect(linear_branch, gamma_branch)
}

#[inline]
fn decode_and_invert_px(
    px: [f32; RGB_CHANNELS],
    domain: MultiscalePyramidDomain,
    neg_scan: &NegativeScanConfig,
) -> [f32; RGB_CHANNELS] {
    let mut lin = decode_domain_px(px, domain);
    if neg_scan.enabled {
        lin = apply_negative_scan_inversion_scalar_rgb(lin, neg_scan);
        if domain == MultiscalePyramidDomain::SrgbOetf {
            lin = lin.map(|c| c.clamp(0.0, 1.0));
        }
    }
    lin.map(sanitize_nonneg_finite_scalar)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "averaged linear RGB pixel fits cleanly in f32"
)]
#[expect(
    clippy::cast_precision_loss,
    reason = "small box area count fits losslessly in f64"
)]
fn box_average_float_block(
    plane: &[[f32; RGB_CHANNELS]],
    width: usize,
    (x0, x1): (usize, usize),
    (y0, y1): (usize, usize),
    domain: MultiscalePyramidDomain,
    neg_scan: &NegativeScanConfig,
) -> [f32; RGB_CHANNELS] {
    let mut sum_r = 0.0_f64;
    let mut sum_g = 0.0_f64;
    let mut sum_b = 0.0_f64;
    let use_srgb_simd = domain == MultiscalePyramidDomain::SrgbOetf && !neg_scan.enabled;

    for y in y0..y1 {
        let row = &plane[y * width + x0..y * width + x1];
        if use_srgb_simd {
            let mut x = 0_usize;
            let mut vr = f32x8::ZERO;
            let mut vg = f32x8::ZERO;
            let mut vb = f32x8::ZERO;
            while x + SIMD_LANES <= row.len() {
                let mut lr = [0.0_f32; SIMD_LANES];
                let mut lg = [0.0_f32; SIMD_LANES];
                let mut lb = [0.0_f32; SIMD_LANES];
                for lane in 0..SIMD_LANES {
                    let px = row[x + lane];
                    lr[lane] = px[0];
                    lg[lane] = px[1];
                    lb[lane] = px[2];
                }
                vr += iec_eotf_ext_simd8(f32x8::from(lr));
                vg += iec_eotf_ext_simd8(f32x8::from(lg));
                vb += iec_eotf_ext_simd8(f32x8::from(lb));
                x += SIMD_LANES;
            }
            sum_r += f64::from(vr.reduce_add());
            sum_g += f64::from(vg.reduce_add());
            sum_b += f64::from(vb.reduce_add());
            while x < row.len() {
                let lin = decode_and_invert_px(row[x], domain, neg_scan);
                sum_r += f64::from(lin[0]);
                sum_g += f64::from(lin[1]);
                sum_b += f64::from(lin[2]);
                x += 1;
            }
        } else {
            for &px in row {
                let lin = decode_and_invert_px(px, domain, neg_scan);
                sum_r += f64::from(lin[0]);
                sum_g += f64::from(lin[1]);
                sum_b += f64::from(lin[2]);
            }
        }
    }
    let inv = 1.0 / (((y1 - y0).saturating_mul(x1 - x0).max(1)) as f64);
    [
        (sum_r * inv) as f32,
        (sum_g * inv) as f32,
        (sum_b * inv) as f32,
    ]
}

/// Fuses domain decoding, optional `Negadoctor` negative-scan inversion, and `stride × stride`
/// box-average downsampling of a borrowed float plane into a compact `<= 512`-long-edge buffer
/// without cloning the full-resolution input plane.
#[must_use]
pub(super) fn downsample_decoded_float_plane_for_airlight(
    plane: &[[f32; RGB_CHANNELS]],
    (width, height): (u32, u32),
    domain: MultiscalePyramidDomain,
    neg_scan: NegativeScanConfig,
) -> (Vec<[f32; RGB_CHANNELS]>, usize, usize, usize) {
    let w = width as usize;
    let h = height as usize;
    let max_edge = GLOBAL_AIRLIGHT_SAMPLE_MAX_EDGE as usize;
    let stride = w.max(h).div_ceil(max_edge).max(1);
    let dw = w.div_ceil(stride).max(1);
    let dh = h.div_ceil(stride).max(1);
    let mut small = vec![[0.0_f32; RGB_CHANNELS]; dw * dh];

    let fill_row = |(dy, dst_row): (usize, &mut [[f32; RGB_CHANNELS]])| {
        let y0 = dy * stride;
        let y1 = (y0 + stride).min(h);
        for (dx, dst_px) in dst_row.iter_mut().enumerate() {
            let x0 = dx * stride;
            let x1 = (x0 + stride).min(w);
            *dst_px = box_average_float_block(plane, w, (x0, x1), (y0, y1), domain, &neg_scan);
        }
    };

    #[cfg(not(target_arch = "wasm32"))]
    if w.saturating_mul(h) >= MIN_PARALLEL_AIRLIGHT_PIXELS {
        small
            .par_chunks_exact_mut(dw)
            .enumerate()
            .for_each(fill_row);
        return (small, dw, dh, stride);
    }
    small.chunks_exact_mut(dw).enumerate().for_each(fill_row);
    (small, dw, dh, stride)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "averaged linear RGB pixel fits cleanly in f32"
)]
#[expect(
    clippy::cast_precision_loss,
    reason = "small box area count fits losslessly in f64"
)]
fn box_average_rgb8_block(
    rgb_bytes: &[u8],
    width: usize,
    (x0, x1): (usize, usize),
    (y0, y1): (usize, usize),
    domain: MultiscalePyramidDomain,
    neg_scan: &NegativeScanConfig,
    u8_lut: &[f32; 256],
) -> [f32; RGB_CHANNELS] {
    let mut sum_r = 0.0_f64;
    let mut sum_g = 0.0_f64;
    let mut sum_b = 0.0_f64;
    let use_srgb_lut = domain == MultiscalePyramidDomain::SrgbOetf;

    for y in y0..y1 {
        let start = (y * width + x0) * RGB_CHANNELS;
        let end = (y * width + x1) * RGB_CHANNELS;
        let (row_px, _) = rgb_bytes[start..end].as_chunks::<RGB_CHANNELS>();
        for &[r, g, b] in row_px {
            let mut lin = if use_srgb_lut {
                [
                    u8_lut[usize::from(r)],
                    u8_lut[usize::from(g)],
                    u8_lut[usize::from(b)],
                ]
            } else {
                decode_domain_px(
                    [
                        f32::from(r) / U8_MAX_F32,
                        f32::from(g) / U8_MAX_F32,
                        f32::from(b) / U8_MAX_F32,
                    ],
                    domain,
                )
            };
            if neg_scan.enabled {
                lin = apply_negative_scan_inversion_scalar_rgb(lin, neg_scan);
                if use_srgb_lut {
                    lin = lin.map(|c| c.clamp(0.0, 1.0));
                }
            }
            sum_r += f64::from(sanitize_nonneg_finite_scalar(lin[0]));
            sum_g += f64::from(sanitize_nonneg_finite_scalar(lin[1]));
            sum_b += f64::from(sanitize_nonneg_finite_scalar(lin[2]));
        }
    }
    let inv = 1.0 / (((y1 - y0).saturating_mul(x1 - x0).max(1)) as f64);
    [
        (sum_r * inv) as f32,
        (sum_g * inv) as f32,
        (sum_b * inv) as f32,
    ]
}

/// Fuses `RGB8` domain decode (using the 256-entry sRGB EOTF LUT), optional negative-scan
/// inversion, and `stride × stride` box-average downsampling into `<= 512`-long-edge pixels with
/// zero full-frame float allocation.
#[must_use]
pub(super) fn downsample_decoded_rgb8_for_airlight(
    rgb_bytes: &[u8],
    (width, height): (u32, u32),
    domain: MultiscalePyramidDomain,
    neg_scan: NegativeScanConfig,
) -> (Vec<[f32; RGB_CHANNELS]>, usize, usize, usize) {
    let w = width as usize;
    let h = height as usize;
    let max_edge = GLOBAL_AIRLIGHT_SAMPLE_MAX_EDGE as usize;
    let stride = w.max(h).div_ceil(max_edge).max(1);
    let dw = w.div_ceil(stride).max(1);
    let dh = h.div_ceil(stride).max(1);
    let u8_lut = srgb_u8_to_linear_lut();
    let mut small = vec![[0.0_f32; RGB_CHANNELS]; dw * dh];

    let fill_row = |(dy, dst_row): (usize, &mut [[f32; RGB_CHANNELS]])| {
        let y0 = dy * stride;
        let y1 = (y0 + stride).min(h);
        for (dx, dst_px) in dst_row.iter_mut().enumerate() {
            let x0 = dx * stride;
            let x1 = (x0 + stride).min(w);
            *dst_px =
                box_average_rgb8_block(rgb_bytes, w, (x0, x1), (y0, y1), domain, &neg_scan, u8_lut);
        }
    };

    #[cfg(not(target_arch = "wasm32"))]
    if w.saturating_mul(h) >= MIN_PARALLEL_AIRLIGHT_PIXELS {
        small
            .par_chunks_exact_mut(dw)
            .enumerate()
            .for_each(fill_row);
        return (small, dw, dh, stride);
    }
    small.chunks_exact_mut(dw).enumerate().for_each(fill_row);
    (small, dw, dh, stride)
}
