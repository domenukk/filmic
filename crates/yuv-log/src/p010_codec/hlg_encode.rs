//! `wide::f32x8` / `wide::i32x8` SIMD + Rayon ITU-R BT.2100 HLG `Rec.2020` narrow-range
//! `P010` (10-bit semi-planar) and `I420` (8-bit planar) encoders with `2×2` box-averaged `4:2:0`
//! chroma and zero intermediate full-frame allocations.

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::{f32x8, i32x8};

use super::{
    BOX_2X2_QUARTER, C8_LIMITED_MAX, C8_LIMITED_MIN, C8_LIMITED_SPAN, C8_NEUTRAL, C10_LIMITED_MAX,
    C10_LIMITED_MIN, C10_LIMITED_SPAN, C10_NEUTRAL, CHROMA_NORM_LIMIT, I420Planes, P010_MSB_SHIFT,
    Y8_LIMITED_MAX, Y8_LIMITED_MIN, Y8_LIMITED_SPAN, Y10_LIMITED_MAX, Y10_LIMITED_MIN,
    Y10_LIMITED_SPAN, YuvColorMatrix,
};
use crate::{
    YuvLogError,
    log_curves::{
        HLG_A, HLG_B, HLG_BT2408_DIFFUSE_WHITE_SCALE, HLG_C, HLG_HIGH_SCALE, HLG_LINEAR_SCALE,
        HLG_LOG_EPS, HLG_LOW_DIVISOR, encode_hlg_bt2408,
    },
};

struct Bt2020YcbcrCoeffs {
    kr: f32,
    kg: f32,
    kb: f32,
    inv_cb_div: f32,
    inv_cr_div: f32,
}

const BT2020_YCBCR: Bt2020YcbcrCoeffs = {
    let (kr, kb) = YuvColorMatrix::Bt2020.kr_kb();
    Bt2020YcbcrCoeffs {
        kr,
        kg: 1.0 - kr - kb,
        kb,
        inv_cb_div: 1.0 / (2.0 * (1.0 - kb)),
        inv_cr_div: 1.0 / (2.0 * (1.0 - kr)),
    }
};

const SIMD_CHROMA_LANES: usize = 8;
const SIMD_LUMA_BLOCK_PX: usize = SIMD_CHROMA_LANES * 2;
const P010_Y_BYTES_PER_PX: usize = 2;
const P010_UV_BYTES_PER_SAMPLE: usize = 4;

type I420RowPairItem<'a> = (usize, ((&'a mut [u8], &'a mut [u8]), &'a mut [u8]));

#[derive(Clone, Copy)]
struct YcbcrSimd {
    luma: f32x8,
    blue_diff: f32x8,
    red_diff: f32x8,
}

#[derive(Clone, Copy)]
struct YcbcrScalar {
    luma: f32,
    blue_diff: f32,
    red_diff: f32,
}

#[inline]
fn encode_hlg_bt2408_simd8(linear_rec2020: f32x8) -> f32x8 {
    let finite = linear_rec2020.abs().simd_lt(f32x8::splat(f32::INFINITY));
    let pos = finite & linear_rec2020.simd_gt(f32x8::ZERO);
    let e = pos
        .bitselect(
            linear_rec2020 / f32x8::splat(HLG_BT2408_DIFFUSE_WHITE_SCALE),
            f32x8::ZERO,
        )
        .max(f32x8::ZERO)
        .min(f32x8::ONE);
    let lo = (f32x8::splat(HLG_LOW_DIVISOR) * e).sqrt();
    let hi_arg =
        (f32x8::splat(HLG_HIGH_SCALE) * e - f32x8::splat(HLG_B)).max(f32x8::splat(HLG_LOG_EPS));
    let hi = (f32x8::splat(HLG_A) * hi_arg.ln() + f32x8::splat(HLG_C))
        .max(f32x8::ZERO)
        .min(f32x8::ONE);
    let use_hi = e.simd_gt(f32x8::splat(HLG_LINEAR_SCALE));
    pos.bitselect(use_hi.bitselect(hi, lo), f32x8::ZERO)
}

#[inline]
fn bt2020_ncl_ycbcr_scalar(hlg_rgb: [f32; 3]) -> YcbcrScalar {
    let (kr, kb) = YuvColorMatrix::Bt2020.kr_kb();
    let kg = 1.0 - kr - kb;
    let luma = (kr * hlg_rgb[0] + kg * hlg_rgb[1] + kb * hlg_rgb[2]).clamp(0.0, 1.0);
    let blue_diff =
        ((hlg_rgb[2] - luma) / (2.0 * (1.0 - kb))).clamp(-CHROMA_NORM_LIMIT, CHROMA_NORM_LIMIT);
    let red_diff =
        ((hlg_rgb[0] - luma) / (2.0 * (1.0 - kr))).clamp(-CHROMA_NORM_LIMIT, CHROMA_NORM_LIMIT);
    YcbcrScalar {
        luma,
        blue_diff,
        red_diff,
    }
}

#[inline]
fn hlg_bt2020_ycbcr_scalar(linear_rgb: [f32; 3]) -> YcbcrScalar {
    bt2020_ncl_ycbcr_scalar(linear_rgb.map(encode_hlg_bt2408))
}

#[inline]
fn load_even_odd_8(row: &[[f32; 3]], x0: usize) -> ([f32x8; 3], [f32x8; 3]) {
    let (mut er, mut eg, mut eb) = ([0.0_f32; 8], [0.0_f32; 8], [0.0_f32; 8]);
    let (mut or, mut og, mut ob) = ([0.0_f32; 8], [0.0_f32; 8], [0.0_f32; 8]);
    for lane in 0..SIMD_CHROMA_LANES {
        let pe = row[x0 + lane * 2];
        let po = row[x0 + lane * 2 + 1];
        er[lane] = pe[0];
        eg[lane] = pe[1];
        eb[lane] = pe[2];
        or[lane] = po[0];
        og[lane] = po[1];
        ob[lane] = po[2];
    }
    (
        [f32x8::from(er), f32x8::from(eg), f32x8::from(eb)],
        [f32x8::from(or), f32x8::from(og), f32x8::from(ob)],
    )
}

#[inline]
fn hlg_bt2020_ycbcr_simd8(linear_rgb: [f32x8; 3]) -> YcbcrSimd {
    let r = encode_hlg_bt2408_simd8(linear_rgb[0]);
    let g = encode_hlg_bt2408_simd8(linear_rgb[1]);
    let b = encode_hlg_bt2408_simd8(linear_rgb[2]);
    let luma = (r * f32x8::splat(BT2020_YCBCR.kr)
        + g * f32x8::splat(BT2020_YCBCR.kg)
        + b * f32x8::splat(BT2020_YCBCR.kb))
    .max(f32x8::ZERO)
    .min(f32x8::ONE);
    let c_lo = f32x8::splat(-CHROMA_NORM_LIMIT);
    let c_hi = f32x8::splat(CHROMA_NORM_LIMIT);
    let blue_diff = ((b - luma) * f32x8::splat(BT2020_YCBCR.inv_cb_div))
        .max(c_lo)
        .min(c_hi);
    let red_diff = ((r - luma) * f32x8::splat(BT2020_YCBCR.inv_cr_div))
        .max(c_lo)
        .min(c_hi);
    YcbcrSimd {
        luma,
        blue_diff,
        red_diff,
    }
}

#[inline]
fn quantize_limited_simd8(val: f32x8, lo: f32, hi: f32) -> i32x8 {
    val.round()
        .max(f32x8::splat(lo))
        .min(f32x8::splat(hi))
        .trunc_int()
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped narrow-range [64, 940] P010 luma codes fit in u16"
)]
fn write_p010_luma_16(ey_even: f32x8, ey_odd: f32x8, dst: &mut [u8]) {
    let lo_v = f32x8::splat(Y10_LIMITED_MIN);
    let span_v = f32x8::splat(Y10_LIMITED_SPAN);
    let ye = (quantize_limited_simd8(lo_v + ey_even * span_v, Y10_LIMITED_MIN, Y10_LIMITED_MAX)
        << P010_MSB_SHIFT)
        .to_array();
    let yo = (quantize_limited_simd8(lo_v + ey_odd * span_v, Y10_LIMITED_MIN, Y10_LIMITED_MAX)
        << P010_MSB_SHIFT)
        .to_array();
    for lane in 0..SIMD_CHROMA_LANES {
        let eb = (ye[lane] as u16).to_le_bytes();
        let ob = (yo[lane] as u16).to_le_bytes();
        let off = lane * 4;
        dst[off] = eb[0];
        dst[off + 1] = eb[1];
        dst[off + 2] = ob[0];
        dst[off + 3] = ob[1];
    }
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped narrow-range [64, 960] P010 chroma codes fit in u16"
)]
fn write_p010_chroma_8(blue_sum: f32x8, red_sum: f32x8, dst: &mut [u8]) {
    let neutral = f32x8::splat(C10_NEUTRAL);
    let scale = f32x8::splat(BOX_2X2_QUARTER * C10_LIMITED_SPAN);
    let u_arr =
        (quantize_limited_simd8(neutral + blue_sum * scale, C10_LIMITED_MIN, C10_LIMITED_MAX)
            << P010_MSB_SHIFT)
            .to_array();
    let v_arr =
        (quantize_limited_simd8(neutral + red_sum * scale, C10_LIMITED_MIN, C10_LIMITED_MAX)
            << P010_MSB_SHIFT)
            .to_array();
    for lane in 0..SIMD_CHROMA_LANES {
        let ub = (u_arr[lane] as u16).to_le_bytes();
        let vb = (v_arr[lane] as u16).to_le_bytes();
        let off = lane * P010_UV_BYTES_PER_SAMPLE;
        dst[off] = ub[0];
        dst[off + 1] = ub[1];
        dst[off + 2] = vb[0];
        dst[off + 3] = vb[1];
    }
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped narrow-range [64, 940] P010 luma code fits in u16"
)]
fn write_p010_luma_scalar(ey: f32, dst_row: &mut [u8], col: usize) {
    let y10 = (Y10_LIMITED_MIN + ey * Y10_LIMITED_SPAN)
        .round()
        .clamp(Y10_LIMITED_MIN, Y10_LIMITED_MAX) as u16;
    let off = col * P010_Y_BYTES_PER_PX;
    dst_row[off..off + 2].copy_from_slice(&(y10 << P010_MSB_SHIFT).to_le_bytes());
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped narrow-range [64, 960] P010 chroma codes fit in u16"
)]
fn encode_hlg_p010_row_pair(
    src_row0: &[[f32; 3]],
    src_row1: &[[f32; 3]],
    y_row0: &mut [u8],
    mut y_row1: Option<&mut [u8]>,
    uv_row: &mut [u8],
) {
    let w = src_row0.len();
    let cw = uv_row.len() / P010_UV_BYTES_PER_SAMPLE;
    let full_simd = (w / SIMD_LUMA_BLOCK_PX).min(cw / SIMD_CHROMA_LANES);
    for blk in 0..full_simd {
        let base_cx = blk * SIMD_CHROMA_LANES;
        let x0 = base_cx * 2;
        let (r0_e, r0_o) = load_even_odd_8(src_row0, x0);
        let top_even = hlg_bt2020_ycbcr_simd8(r0_e);
        let top_odd = hlg_bt2020_ycbcr_simd8(r0_o);
        let y_off = x0 * P010_Y_BYTES_PER_PX;
        let y_end = (x0 + SIMD_LUMA_BLOCK_PX) * P010_Y_BYTES_PER_PX;
        write_p010_luma_16(top_even.luma, top_odd.luma, &mut y_row0[y_off..y_end]);
        let (bot_even, bot_odd) = if let Some(y1_dst) = y_row1.as_deref_mut() {
            let (r1_e, r1_o) = load_even_odd_8(src_row1, x0);
            let be = hlg_bt2020_ycbcr_simd8(r1_e);
            let bo = hlg_bt2020_ycbcr_simd8(r1_o);
            write_p010_luma_16(be.luma, bo.luma, &mut y1_dst[y_off..y_end]);
            (be, bo)
        } else {
            (top_even, top_odd)
        };
        let blue_sum =
            ((top_even.blue_diff + top_odd.blue_diff) + bot_even.blue_diff) + bot_odd.blue_diff;
        let red_sum =
            ((top_even.red_diff + top_odd.red_diff) + bot_even.red_diff) + bot_odd.red_diff;
        let uv_off = base_cx * P010_UV_BYTES_PER_SAMPLE;
        let uv_end = (base_cx + SIMD_CHROMA_LANES) * P010_UV_BYTES_PER_SAMPLE;
        write_p010_chroma_8(blue_sum, red_sum, &mut uv_row[uv_off..uv_end]);
    }
    for cx in (full_simd * SIMD_CHROMA_LANES)..cw {
        let c0 = cx * 2;
        let c1 = (c0 + 1).min(w - 1);
        let top_left = hlg_bt2020_ycbcr_scalar(src_row0[c0]);
        let top_right = if c1 == c0 {
            top_left
        } else {
            hlg_bt2020_ycbcr_scalar(src_row0[c1])
        };
        write_p010_luma_scalar(top_left.luma, y_row0, c0);
        if c0 + 1 < w {
            write_p010_luma_scalar(top_right.luma, y_row0, c0 + 1);
        }
        let (bot_left, bot_right) = if let Some(y1_dst) = y_row1.as_deref_mut() {
            let bl = hlg_bt2020_ycbcr_scalar(src_row1[c0]);
            let br = if c1 == c0 {
                bl
            } else {
                hlg_bt2020_ycbcr_scalar(src_row1[c1])
            };
            write_p010_luma_scalar(bl.luma, y1_dst, c0);
            if c0 + 1 < w {
                write_p010_luma_scalar(br.luma, y1_dst, c0 + 1);
            }
            (bl, br)
        } else {
            (top_left, top_right)
        };
        let blue_sum =
            ((top_left.blue_diff + top_right.blue_diff) + bot_left.blue_diff) + bot_right.blue_diff;
        let red_sum =
            ((top_left.red_diff + top_right.red_diff) + bot_left.red_diff) + bot_right.red_diff;
        let u_code10 = (C10_NEUTRAL + blue_sum * BOX_2X2_QUARTER * C10_LIMITED_SPAN)
            .round()
            .clamp(C10_LIMITED_MIN, C10_LIMITED_MAX) as u16;
        let v_code10 = (C10_NEUTRAL + red_sum * BOX_2X2_QUARTER * C10_LIMITED_SPAN)
            .round()
            .clamp(C10_LIMITED_MIN, C10_LIMITED_MAX) as u16;
        let co = cx * P010_UV_BYTES_PER_SAMPLE;
        uv_row[co..co + 2].copy_from_slice(&(u_code10 << P010_MSB_SHIFT).to_le_bytes());
        uv_row[co + 2..co + 4].copy_from_slice(&(v_code10 << P010_MSB_SHIFT).to_le_bytes());
    }
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped narrow-range [16, 235] I420 luma codes fit in u8"
)]
fn write_i420_luma_16(ey_even: f32x8, ey_odd: f32x8, dst: &mut [u8]) {
    let lo_v = f32x8::splat(Y8_LIMITED_MIN);
    let span_v = f32x8::splat(Y8_LIMITED_SPAN);
    let ye =
        quantize_limited_simd8(lo_v + ey_even * span_v, Y8_LIMITED_MIN, Y8_LIMITED_MAX).to_array();
    let yo =
        quantize_limited_simd8(lo_v + ey_odd * span_v, Y8_LIMITED_MIN, Y8_LIMITED_MAX).to_array();
    for lane in 0..SIMD_CHROMA_LANES {
        dst[lane * 2] = ye[lane] as u8;
        dst[lane * 2 + 1] = yo[lane] as u8;
    }
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped narrow-range [16, 240] I420 chroma codes fit in u8"
)]
fn write_i420_chroma_8(blue_sum: f32x8, red_sum: f32x8, u_dst: &mut [u8], v_dst: &mut [u8]) {
    let neutral = f32x8::splat(C8_NEUTRAL);
    let scale = f32x8::splat(BOX_2X2_QUARTER * C8_LIMITED_SPAN);
    let u_arr = quantize_limited_simd8(neutral + blue_sum * scale, C8_LIMITED_MIN, C8_LIMITED_MAX)
        .to_array();
    let v_arr = quantize_limited_simd8(neutral + red_sum * scale, C8_LIMITED_MIN, C8_LIMITED_MAX)
        .to_array();
    for lane in 0..SIMD_CHROMA_LANES {
        u_dst[lane] = u_arr[lane] as u8;
        v_dst[lane] = v_arr[lane] as u8;
    }
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped narrow-range [16, 235] I420 luma code fits in u8"
)]
fn quantize_i420_luma_scalar(ey: f32) -> u8 {
    (Y8_LIMITED_MIN + ey * Y8_LIMITED_SPAN)
        .round()
        .clamp(Y8_LIMITED_MIN, Y8_LIMITED_MAX) as u8
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped narrow-range [16, 240] I420 chroma codes fit in u8"
)]
fn encode_hlg_i420_row_pair(
    src_row0: &[[f32; 3]],
    src_row1: &[[f32; 3]],
    y_row0: &mut [u8],
    mut y_row1: Option<&mut [u8]>,
    u_row: &mut [u8],
    v_row: &mut [u8],
) {
    let w = src_row0.len();
    let cw = u_row.len();
    let full_simd = (w / SIMD_LUMA_BLOCK_PX).min(cw / SIMD_CHROMA_LANES);
    for blk in 0..full_simd {
        let base_cx = blk * SIMD_CHROMA_LANES;
        let x0 = base_cx * 2;
        let (r0_e, r0_o) = load_even_odd_8(src_row0, x0);
        let top_even = hlg_bt2020_ycbcr_simd8(r0_e);
        let top_odd = hlg_bt2020_ycbcr_simd8(r0_o);
        write_i420_luma_16(
            top_even.luma,
            top_odd.luma,
            &mut y_row0[x0..x0 + SIMD_LUMA_BLOCK_PX],
        );
        let (bot_even, bot_odd) = if let Some(y1_dst) = y_row1.as_deref_mut() {
            let (r1_e, r1_o) = load_even_odd_8(src_row1, x0);
            let be = hlg_bt2020_ycbcr_simd8(r1_e);
            let bo = hlg_bt2020_ycbcr_simd8(r1_o);
            write_i420_luma_16(be.luma, bo.luma, &mut y1_dst[x0..x0 + SIMD_LUMA_BLOCK_PX]);
            (be, bo)
        } else {
            (top_even, top_odd)
        };
        let blue_sum =
            ((top_even.blue_diff + top_odd.blue_diff) + bot_even.blue_diff) + bot_odd.blue_diff;
        let red_sum =
            ((top_even.red_diff + top_odd.red_diff) + bot_even.red_diff) + bot_odd.red_diff;
        write_i420_chroma_8(
            blue_sum,
            red_sum,
            &mut u_row[base_cx..base_cx + SIMD_CHROMA_LANES],
            &mut v_row[base_cx..base_cx + SIMD_CHROMA_LANES],
        );
    }
    for cx in (full_simd * SIMD_CHROMA_LANES)..cw {
        let c0 = cx * 2;
        let c1 = (c0 + 1).min(w - 1);
        let top_left = hlg_bt2020_ycbcr_scalar(src_row0[c0]);
        let top_right = if c1 == c0 {
            top_left
        } else {
            hlg_bt2020_ycbcr_scalar(src_row0[c1])
        };
        y_row0[c0] = quantize_i420_luma_scalar(top_left.luma);
        if c0 + 1 < w {
            y_row0[c0 + 1] = quantize_i420_luma_scalar(top_right.luma);
        }
        let (bot_left, bot_right) = if let Some(y1_dst) = y_row1.as_deref_mut() {
            let bl = hlg_bt2020_ycbcr_scalar(src_row1[c0]);
            let br = if c1 == c0 {
                bl
            } else {
                hlg_bt2020_ycbcr_scalar(src_row1[c1])
            };
            y1_dst[c0] = quantize_i420_luma_scalar(bl.luma);
            if c0 + 1 < w {
                y1_dst[c0 + 1] = quantize_i420_luma_scalar(br.luma);
            }
            (bl, br)
        } else {
            (top_left, top_right)
        };
        let blue_sum =
            ((top_left.blue_diff + top_right.blue_diff) + bot_left.blue_diff) + bot_right.blue_diff;
        let red_sum =
            ((top_left.red_diff + top_right.red_diff) + bot_left.red_diff) + bot_right.red_diff;
        u_row[cx] = (C8_NEUTRAL + blue_sum * BOX_2X2_QUARTER * C8_LIMITED_SPAN)
            .round()
            .clamp(C8_LIMITED_MIN, C8_LIMITED_MAX) as u8;
        v_row[cx] = (C8_NEUTRAL + red_sum * BOX_2X2_QUARTER * C8_LIMITED_SPAN)
            .round()
            .clamp(C8_LIMITED_MIN, C8_LIMITED_MAX) as u8;
    }
}

fn validate_rec2020_plane(
    plane: &[[f32; 3]],
    width: u32,
    height: u32,
) -> Result<(usize, usize), YuvLogError> {
    if width == 0 || height == 0 {
        return Err(YuvLogError::InvalidDimensions(
            "HLG YUV encode dimensions must be positive".to_owned(),
        ));
    }
    let (w, h) = (width as usize, height as usize);
    let expected = w
        .checked_mul(h)
        .ok_or_else(|| YuvLogError::InvalidDimensions("HLG plane size overflow".to_owned()))?;
    if plane.len() != expected {
        return Err(YuvLogError::BufferMismatch(format!(
            "Linear Rec.2020 len {} != expected {expected}",
            plane.len()
        )));
    }
    Ok((w, h))
}

/// Encodes unbounded scene-linear `Rec.2020` (`1.0` = `75%` HLG diffuse white) into ITU-R BT.2100
/// narrow-range 10-bit `P010` `(Y, UV)` planes (`Y in 64..=940`, `Cb/Cr in 64..=960`, `2×2`
/// box-averaged `4:2:0` chroma) using `wide::f32x8` / `wide::i32x8` SIMD and parallel row-pair
/// dispatch when the `rayon` feature is enabled.
///
/// # Errors
///
/// Returns [`YuvLogError`] if dimensions are zero or `linear_rec2020.len() != width * height`.
pub fn encode_hlg_rec2020_to_p010_limited(
    linear_rec2020: &[[f32; 3]],
    width: u32,
    height: u32,
) -> Result<(Vec<u8>, Vec<u8>), YuvLogError> {
    let (w, h) = validate_rec2020_plane(linear_rec2020, width, height)?;
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let y_row_bytes = w * P010_Y_BYTES_PER_PX;
    let y_pair_bytes = y_row_bytes * 2;
    let uv_row_bytes = cw * P010_UV_BYTES_PER_SAMPLE;
    let mut y_plane = vec![0_u8; h * y_row_bytes];
    let mut uv_plane = vec![0_u8; ch * uv_row_bytes];

    let process_pair = |(cy, (y_pair, uv_row)): (usize, (&mut [u8], &mut [u8]))| {
        let r0 = cy * 2;
        let r1 = (r0 + 1).min(h - 1);
        let src_row0 = &linear_rec2020[r0 * w..(r0 + 1) * w];
        let src_row1 = &linear_rec2020[r1 * w..(r1 + 1) * w];
        let (y_row0, y_row1_tail) = y_pair.split_at_mut(y_row_bytes);
        let y_row1 = (!y_row1_tail.is_empty()).then_some(y_row1_tail);
        encode_hlg_p010_row_pair(src_row0, src_row1, y_row0, y_row1, uv_row);
    };

    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    y_plane
        .par_chunks_mut(y_pair_bytes)
        .zip(uv_plane.par_chunks_mut(uv_row_bytes))
        .enumerate()
        .for_each(process_pair);
    #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
    for item in y_plane
        .chunks_mut(y_pair_bytes)
        .zip(uv_plane.chunks_mut(uv_row_bytes))
        .enumerate()
    {
        process_pair(item);
    }

    Ok((y_plane, uv_plane))
}

/// Encodes unbounded scene-linear `Rec.2020` (`1.0` = `75%` HLG diffuse white) into ITU-R BT.2100
/// narrow-range 8-bit `I420` `(Y, U, V)` planes (`Y in 16..=235`, `Cb/Cr in 16..=240`, `2×2`
/// box-averaged `4:2:0` chroma) using `wide::f32x8` / `wide::i32x8` SIMD and parallel row-pair
/// dispatch when the `rayon` feature is enabled.
///
/// # Errors
///
/// Returns [`YuvLogError`] if dimensions are zero or `linear_rec2020.len() != width * height`.
pub fn encode_hlg_rec2020_to_i420_limited(
    linear_rec2020: &[[f32; 3]],
    width: u32,
    height: u32,
) -> Result<I420Planes, YuvLogError> {
    let (w, h) = validate_rec2020_plane(linear_rec2020, width, height)?;
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let y_pair_bytes = w * 2;
    let mut y_plane = vec![0_u8; w * h];
    let mut u_plane = vec![0_u8; cw * ch];
    let mut v_plane = vec![0_u8; cw * ch];

    let process_pair = |(cy, ((y_pair, u_row), v_row)): I420RowPairItem<'_>| {
        let r0 = cy * 2;
        let r1 = (r0 + 1).min(h - 1);
        let src_row0 = &linear_rec2020[r0 * w..(r0 + 1) * w];
        let src_row1 = &linear_rec2020[r1 * w..(r1 + 1) * w];
        let (y_row0, y_row1_tail) = y_pair.split_at_mut(w);
        let y_row1 = (!y_row1_tail.is_empty()).then_some(y_row1_tail);
        encode_hlg_i420_row_pair(src_row0, src_row1, y_row0, y_row1, u_row, v_row);
    };

    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    y_plane
        .par_chunks_mut(y_pair_bytes)
        .zip(u_plane.par_chunks_mut(cw))
        .zip(v_plane.par_chunks_mut(cw))
        .enumerate()
        .for_each(process_pair);
    #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
    for item in y_plane
        .chunks_mut(y_pair_bytes)
        .zip(u_plane.chunks_mut(cw))
        .zip(v_plane.chunks_mut(cw))
        .enumerate()
    {
        process_pair(item);
    }

    Ok((y_plane, u_plane, v_plane))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gather_2x2_ref(
        plane: &[[f32; 3]],
        w: usize,
        h: usize,
        cy: usize,
        cx: usize,
    ) -> [[f32; 3]; 4] {
        let (r0, r1) = (cy * 2, (cy * 2 + 1).min(h - 1));
        let (c0, c1) = (cx * 2, (cx * 2 + 1).min(w - 1));
        [
            plane[r0 * w + c0],
            plane[r0 * w + c1],
            plane[r1 * w + c0],
            plane[r1 * w + c1],
        ]
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped narrow-range [64, 960] codes fit in u16"
    )]
    fn scalar_p010_oracle(linear_rec2020: &[[f32; 3]], w: usize, h: usize) -> (Vec<u8>, Vec<u8>) {
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        let hlg_px: Vec<[f32; 3]> = linear_rec2020
            .iter()
            .map(|&px| px.map(encode_hlg_bt2408))
            .collect();
        let mut y = vec![0_u8; w * h * 2];
        for (idx, &prime) in hlg_px.iter().enumerate() {
            let ycc = bt2020_ncl_ycbcr_scalar(prime);
            let y10 = (Y10_LIMITED_MIN + ycc.luma * Y10_LIMITED_SPAN)
                .round()
                .clamp(Y10_LIMITED_MIN, Y10_LIMITED_MAX) as u16;
            y[idx * 2..idx * 2 + 2].copy_from_slice(&(y10 << P010_MSB_SHIFT).to_le_bytes());
        }
        let mut uv = vec![0_u8; cw * ch * 4];
        for cy in 0..ch {
            for cx in 0..cw {
                let quad = gather_2x2_ref(&hlg_px, w, h, cy, cx);
                let (mut blue_sum, mut red_sum) = (0.0_f32, 0.0_f32);
                for sample in quad {
                    let ycc = bt2020_ncl_ycbcr_scalar(sample);
                    blue_sum += ycc.blue_diff;
                    red_sum += ycc.red_diff;
                }
                let u10 = (C10_NEUTRAL + blue_sum * BOX_2X2_QUARTER * C10_LIMITED_SPAN)
                    .round()
                    .clamp(C10_LIMITED_MIN, C10_LIMITED_MAX) as u16;
                let v10 = (C10_NEUTRAL + red_sum * BOX_2X2_QUARTER * C10_LIMITED_SPAN)
                    .round()
                    .clamp(C10_LIMITED_MIN, C10_LIMITED_MAX) as u16;
                let co = (cy * cw + cx) * 4;
                uv[co..co + 2].copy_from_slice(&(u10 << P010_MSB_SHIFT).to_le_bytes());
                uv[co + 2..co + 4].copy_from_slice(&(v10 << P010_MSB_SHIFT).to_le_bytes());
            }
        }
        (y, uv)
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped narrow-range [16, 240] codes fit in u8"
    )]
    fn scalar_i420_oracle(linear_rec2020: &[[f32; 3]], w: usize, h: usize) -> I420Planes {
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        let hlg_px: Vec<[f32; 3]> = linear_rec2020
            .iter()
            .map(|&px| px.map(encode_hlg_bt2408))
            .collect();
        let mut y_plane = vec![0_u8; w * h];
        for (slot, &prime) in y_plane.iter_mut().zip(&hlg_px) {
            let ycc = bt2020_ncl_ycbcr_scalar(prime);
            *slot = (Y8_LIMITED_MIN + ycc.luma * Y8_LIMITED_SPAN)
                .round()
                .clamp(Y8_LIMITED_MIN, Y8_LIMITED_MAX) as u8;
        }
        let (mut u_plane, mut v_plane) = (vec![0_u8; cw * ch], vec![0_u8; cw * ch]);
        for cy in 0..ch {
            for cx in 0..cw {
                let quad = gather_2x2_ref(&hlg_px, w, h, cy, cx);
                let (mut blue_sum, mut red_sum) = (0.0_f32, 0.0_f32);
                for sample in quad {
                    let ycc = bt2020_ncl_ycbcr_scalar(sample);
                    blue_sum += ycc.blue_diff;
                    red_sum += ycc.red_diff;
                }
                let ci = cy * cw + cx;
                u_plane[ci] = (C8_NEUTRAL + blue_sum * BOX_2X2_QUARTER * C8_LIMITED_SPAN)
                    .round()
                    .clamp(C8_LIMITED_MIN, C8_LIMITED_MAX) as u8;
                v_plane[ci] = (C8_NEUTRAL + red_sum * BOX_2X2_QUARTER * C8_LIMITED_SPAN)
                    .round()
                    .clamp(C8_LIMITED_MIN, C8_LIMITED_MAX) as u8;
            }
        }
        (y_plane, u_plane, v_plane)
    }

    fn build_specular_test_frame(width: usize, height: usize) -> Vec<[f32; 3]> {
        let mut frame = Vec::with_capacity(width * height);
        for row in 0..height {
            for col in 0..width {
                let idx = row * width + col;
                let px = match idx % 17 {
                    0 => [0.0, 0.0, 0.0],
                    1 => [-0.25, 0.01, 0.05],
                    2 => [0.02, 0.04, 0.08],
                    3 => [0.18, 0.18, 0.18],
                    4 => [1.0, 1.0, 1.0],
                    5 => [HLG_BT2408_DIFFUSE_WHITE_SCALE, 0.0, 0.0],
                    6 => [0.0, HLG_BT2408_DIFFUSE_WHITE_SCALE, 0.0],
                    7 => [0.0, 0.0, HLG_BT2408_DIFFUSE_WHITE_SCALE],
                    8 => [6.5, 4.2, 2.1],
                    9 => [12.0, 12.0, 12.0],
                    10 => [f32::NAN, f32::INFINITY, f32::NEG_INFINITY],
                    _ => {
                        let red = f32::from(u16::try_from((idx * 37) % 1000).unwrap_or(0)) / 100.0;
                        let green =
                            f32::from(u16::try_from((idx * 71) % 1200).unwrap_or(0)) / 100.0;
                        let blue = f32::from(u16::try_from((idx * 113) % 600).unwrap_or(0)) / 100.0;
                        [red, green, blue]
                    }
                };
                frame.push(px);
            }
        }
        frame
    }

    #[test]
    fn hlg_p010_and_i420_simd_match_scalar_oracle_across_edge_dims_and_speculars() {
        for &(w, h) in &[
            (1_u32, 1_u32),
            (3, 3),
            (6, 4),
            (10, 5),
            (16, 4),
            (18, 7),
            (31, 9),
            (34, 11),
            (64, 16),
        ] {
            let (wu, hu) = (w as usize, h as usize);
            let frame = build_specular_test_frame(wu, hu);

            let (got_y10, got_uv10) = encode_hlg_rec2020_to_p010_limited(&frame, w, h).unwrap();
            let (exp_y10, exp_uv10) = scalar_p010_oracle(&frame, wu, hu);
            assert_eq!(got_y10.len(), exp_y10.len());
            assert_eq!(got_uv10.len(), exp_uv10.len());
            for (idx, (g, e)) in got_y10
                .as_chunks::<2>()
                .0
                .iter()
                .zip(exp_y10.as_chunks::<2>().0)
                .enumerate()
            {
                let gv = u16::from_le_bytes(*g);
                let ev = u16::from_le_bytes(*e);
                assert_eq!(gv & 0x3F, 0, "P010 low 6 bits must be zero");
                let g10 = gv >> P010_MSB_SHIFT;
                let e10 = ev >> P010_MSB_SHIFT;
                assert!(
                    (64..=940).contains(&g10) && g10.abs_diff(e10) <= 1,
                    "P010 Y mismatch ({w}x{h}) at {idx}: got={g10} exp={e10}"
                );
            }
            for (idx, (g, e)) in got_uv10
                .as_chunks::<2>()
                .0
                .iter()
                .zip(exp_uv10.as_chunks::<2>().0)
                .enumerate()
            {
                let gv = u16::from_le_bytes(*g);
                let ev = u16::from_le_bytes(*e);
                assert_eq!(gv & 0x3F, 0, "P010 UV low 6 bits must be zero");
                let g10 = gv >> P010_MSB_SHIFT;
                let e10 = ev >> P010_MSB_SHIFT;
                assert!(
                    (64..=960).contains(&g10) && g10.abs_diff(e10) <= 1,
                    "P010 UV mismatch ({w}x{h}) at {idx}: got={g10} exp={e10}"
                );
            }

            let (got_luma8, got_blue8, got_red8) =
                encode_hlg_rec2020_to_i420_limited(&frame, w, h).unwrap();
            let (exp_luma8, exp_blue8, exp_red8) = scalar_i420_oracle(&frame, wu, hu);
            assert_eq!(got_luma8.len(), exp_luma8.len());
            assert_eq!(got_blue8.len(), exp_blue8.len());
            assert_eq!(got_red8.len(), exp_red8.len());
            for (idx, (&g, &e)) in got_luma8.iter().zip(&exp_luma8).enumerate() {
                assert!(
                    (16..=235).contains(&g) && g.abs_diff(e) <= 1,
                    "I420 Y mismatch ({w}x{h}) at {idx}: got={g} exp={e}"
                );
            }
            for (idx, (&g, &e)) in got_blue8.iter().zip(&exp_blue8).enumerate() {
                assert!(
                    (16..=240).contains(&g) && g.abs_diff(e) <= 1,
                    "I420 U mismatch ({w}x{h}) at {idx}: got={g} exp={e}"
                );
            }
            for (idx, (&g, &e)) in got_red8.iter().zip(&exp_red8).enumerate() {
                assert!(
                    (16..=240).contains(&g) && g.abs_diff(e) <= 1,
                    "I420 V mismatch ({w}x{h}) at {idx}: got={g} exp={e}"
                );
            }
        }
    }
}
