//! Cached-axis `wide::i32x8` fixed-point bilinear crop-scale for `BGRA8888` and `RGB8` frames.

use std::sync::{Arc, Mutex, PoisonError};

use wide::i32x8;

use crate::yuv420_decode::{
    MAX_CHANNEL_I32, RGB_CHANNELS, RGBA_CHANNELS, SIMD_LANES, center_crop_window_coords,
    for_each_row_zip,
};

const BILINEAR_FP_BITS: u32 = 8;
const BILINEAR_FP_ONE: u32 = 1 << BILINEAR_FP_BITS;
const BILINEAR_FP_MASK: u64 = (BILINEAR_FP_ONE as u64) - 1;
const BILINEAR_WEIGHT_BITS: u32 = BILINEAR_FP_BITS * 2;
const BILINEAR_WEIGHT_ROUND: u32 = 1 << (BILINEAR_WEIGHT_BITS - 1);
const BILINEAR_WEIGHT_ROUND_I32: i32 = 1 << (BILINEAR_WEIGHT_BITS - 1);
const BGRA_PAIR_PIXELS: usize = 2;
const BGRA_PAIR_BYTES: usize = BGRA_PAIR_PIXELS * RGBA_CHANNELS;
const CACHE_SLOTS: usize = 4;

/// Borrowed strided `BGRA8888` image plane.
#[derive(Debug, Clone, Copy)]
pub struct BgraPlane<'a> {
    /// Raw `BGRA8888` bytes.
    pub data: &'a [u8],
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Byte stride between rows.
    pub row_stride: usize,
}

/// Mutable strided `BGRA8888` image plane.
#[derive(Debug)]
pub struct BgraPlaneMut<'a> {
    /// Raw mutable `BGRA8888` bytes.
    pub data: &'a mut [u8],
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Byte stride between rows.
    pub row_stride: usize,
}

/// Borrowed tightly packed `RGB8` image plane (`width * height * 3` bytes).
#[derive(Debug, Clone, Copy)]
pub struct RgbPlane<'a> {
    /// Raw packed `RGB8` bytes.
    pub data: &'a [u8],
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// Mutable tightly packed `RGB8` image plane (`width * height * 3` bytes).
#[derive(Debug)]
pub struct RgbPlaneMut<'a> {
    /// Raw mutable packed `RGB8` bytes.
    pub data: &'a mut [u8],
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// Precomputed 1D bilinear interpolation tap (`idx0`, `idx1`, and `0..=255` fractional weight).
#[derive(Clone, Copy, Debug)]
pub struct BilinearTap {
    /// Lower source coordinate index.
    pub idx0: usize,
    /// Upper clamped source coordinate index.
    pub idx1: usize,
    /// 8-bit fractional weight toward `idx1` (`0..=255`).
    pub frac: u32,
}

/// Horizontal and vertical 1D bilinear tap lookup tables.
#[derive(Debug)]
pub struct BilinearAxisLuts {
    /// Horizontal destination-to-source bilinear taps.
    pub x_lut: Vec<BilinearTap>,
    /// Vertical destination-to-source bilinear taps.
    pub y_lut: Vec<BilinearTap>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BilinearKey {
    src_dims: (u32, u32),
    dst_dims: (u32, u32),
    crop_window: (u32, u32, u32, u32),
}

static BILINEAR_CACHE: Mutex<Vec<(BilinearKey, Arc<BilinearAxisLuts>)>> = Mutex::new(Vec::new());

#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped u32 index and 8-bit frac"
)]
fn build_axis(target_len: u32, src_len: u32, start: u32, span: u32) -> Vec<BilinearTap> {
    let max_src = src_len.saturating_sub(1);
    let span_u64 = u64::from(span.clamp(1, src_len.max(1)));
    let start_u64 = u64::from(start.min(max_src));
    let n = u64::from(target_len.max(1));
    let fp_one = u64::from(BILINEAR_FP_ONE);
    (0..target_len)
        .map(|i| {
            let pos_fp = start_u64 * fp_one + (u64::from(i) * span_u64 * fp_one) / n;
            let idx0 = ((pos_fp >> BILINEAR_FP_BITS) as u32).min(max_src) as usize;
            BilinearTap {
                idx0,
                idx1: (idx0 + 1).min(max_src as usize),
                frac: (pos_fp & BILINEAR_FP_MASK) as u32,
            }
        })
        .collect()
}

/// Looks up or builds cached [`BilinearAxisLuts`] for `(src_dims, dst_dims, crop_window)`.
#[must_use]
pub fn cached_bilinear_axis_luts(
    src_dims: (u32, u32),
    dst_dims: (u32, u32),
    crop_window: (u32, u32, u32, u32),
) -> Arc<BilinearAxisLuts> {
    let key = BilinearKey {
        src_dims,
        dst_dims,
        crop_window,
    };
    let mut cache = BILINEAR_CACHE
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(pos) = cache.iter().position(|(k, _)| *k == key) {
        let entry = cache.remove(pos);
        let arc = Arc::clone(&entry.1);
        cache.insert(0, entry);
        return arc;
    }
    let (cx, cw, cy, ch) = crop_window;
    let luts = Arc::new(BilinearAxisLuts {
        x_lut: build_axis(dst_dims.0, src_dims.0, cx, cw),
        y_lut: build_axis(dst_dims.1, src_dims.1, cy, ch),
    });
    cache.insert(0, (key, Arc::clone(&luts)));
    cache.truncate(CACHE_SLOTS);
    luts
}

#[inline]
fn sample_bgra_pair_simd(
    (row0, row1): (&[u8], &[u8]),
    taps: &[BilinearTap; 2],
    (fy, ify): (u32, u32),
    dst_pair: &mut [u8; BGRA_PAIR_BYTES],
) {
    let (fx0, fx1) = (taps[0].frac, taps[1].frac);
    let (ifx0, ifx1) = (BILINEAR_FP_ONE - fx0, BILINEAR_FP_ONE - fx1);
    let splat_pair = |a: u32, b: u32| {
        let (sa, sb) = (a.cast_signed(), b.cast_signed());
        i32x8::from([sa, sa, sa, sa, sb, sb, sb, sb])
    };
    let w00 = splat_pair(ifx0 * ify, ifx1 * ify);
    let w10 = splat_pair(fx0 * ify, fx1 * ify);
    let w01 = splat_pair(ifx0 * fy, ifx1 * fy);
    let w11 = splat_pair(fx0 * fy, fx1 * fy);
    let load = |r: &[u8], a: usize, b: usize| {
        i32x8::from([
            i32::from(r[a]),
            i32::from(r[a + 1]),
            i32::from(r[a + 2]),
            i32::from(r[a + 3]),
            i32::from(r[b]),
            i32::from(r[b + 1]),
            i32::from(r[b + 2]),
            i32::from(r[b + 3]),
        ])
    };
    let (o00, o10) = (taps[0].idx0 * 4, taps[0].idx1 * 4);
    let (o01, o11) = (taps[1].idx0 * 4, taps[1].idx1 * 4);
    let acc = load(row0, o00, o01) * w00
        + load(row0, o10, o11) * w10
        + load(row1, o00, o01) * w01
        + load(row1, o10, o11) * w11
        + i32x8::splat(BILINEAR_WEIGHT_ROUND_I32);
    let out = (acc >> BILINEAR_WEIGHT_BITS).to_array();
    for (d, &v) in dst_pair.iter_mut().zip(&out) {
        *d = u8::try_from(v.clamp(0, MAX_CHANNEL_I32)).unwrap_or(0);
    }
}

/// Center-crops (`crop_factor`) and bilinearly resamples a strided `BGRA8888` plane via `i32x8` SIMD.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "normalized 16-bit bilinear sum fits u8"
)]
pub fn crop_scale_bgra_cpu_into(
    src: &BgraPlane<'_>,
    dst: &mut BgraPlaneMut<'_>,
    crop_factor: f64,
) -> bool {
    if src.width == 0 || src.height == 0 || dst.width == 0 || dst.height == 0 {
        return false;
    }
    let min_src_row = (src.width as usize).saturating_mul(RGBA_CHANNELS);
    let min_dst_row = (dst.width as usize).saturating_mul(RGBA_CHANNELS);
    if src.row_stride < min_src_row || dst.row_stride < min_dst_row {
        return false;
    }
    let min_src = (src.height as usize - 1)
        .saturating_mul(src.row_stride)
        .saturating_add(min_src_row);
    let min_dst = (dst.height as usize - 1)
        .saturating_mul(dst.row_stride)
        .saturating_add(min_dst_row);
    if src.data.len() < min_src || dst.data.len() < min_dst {
        return false;
    }
    let crop = center_crop_window_coords(src.width, src.height, dst.width, dst.height, crop_factor);
    if crop == (0, src.width, 0, src.height) && src.width == dst.width && src.height == dst.height {
        for y in 0..dst.height as usize {
            dst.data[y * dst.row_stride..y * dst.row_stride + min_dst_row]
                .copy_from_slice(&src.data[y * src.row_stride..y * src.row_stride + min_src_row]);
        }
        return true;
    }
    let luts = cached_bilinear_axis_luts((src.width, src.height), (dst.width, dst.height), crop);
    let usable = dst
        .data
        .len()
        .min((dst.height as usize).saturating_mul(dst.row_stride));
    let dst_stride = dst.row_stride;
    for_each_row_zip(
        &mut dst.data[..usable],
        dst_stride,
        &luts.y_lut,
        |dst_row, yt| {
            let r0 = &src.data[yt.idx0 * src.row_stride..yt.idx0 * src.row_stride + min_src_row];
            let r1 = &src.data[yt.idx1 * src.row_stride..yt.idx1 * src.row_stride + min_src_row];
            let (fy, ify) = (yt.frac, BILINEAR_FP_ONE - yt.frac);
            let active = &mut dst_row[..min_dst_row];
            let pairs = luts.x_lut.len() / BGRA_PAIR_PIXELS;
            let dp = active[..pairs * BGRA_PAIR_BYTES]
                .as_chunks_mut::<BGRA_PAIR_BYTES>()
                .0;
            let tp = luts.x_lut[..pairs * BGRA_PAIR_PIXELS]
                .as_chunks::<BGRA_PAIR_PIXELS>()
                .0;
            for (d, t) in dp.iter_mut().zip(tp) {
                sample_bgra_pair_simd((r0, r1), t, (fy, ify), d);
            }
            for (px, xt) in active[pairs * BGRA_PAIR_BYTES..]
                .as_chunks_mut::<RGBA_CHANNELS>()
                .0
                .iter_mut()
                .zip(&luts.x_lut[pairs * BGRA_PAIR_PIXELS..])
            {
                let (fx, ifx) = (xt.frac, BILINEAR_FP_ONE - xt.frac);
                let (o0, o1) = (xt.idx0 * 4, xt.idx1 * 4);
                for c in 0..RGBA_CHANNELS {
                    let s = u32::from(r0[o0 + c]) * (ifx * ify)
                        + u32::from(r0[o1 + c]) * (fx * ify)
                        + u32::from(r1[o0 + c]) * (ifx * fy)
                        + u32::from(r1[o1 + c]) * (fx * fy)
                        + BILINEAR_WEIGHT_ROUND;
                    px[c] = (s >> BILINEAR_WEIGHT_BITS) as u8;
                }
            }
        },
    );
    true
}

/// Center-crops (`crop_factor`) and bilinearly resamples packed `RGB8` bytes via `i32x8` SIMD.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "normalized 16-bit bilinear sum fits in u8"
)]
pub fn crop_scale_rgb_cpu_into(
    src_rgb: &[u8],
    src_width: u32,
    src_height: u32,
    dst_rgb: &mut [u8],
    dst_width: u32,
    dst_height: u32,
    crop_factor: f64,
) -> bool {
    if src_width == 0 || src_height == 0 || dst_width == 0 || dst_height == 0 {
        return false;
    }
    let src_row = (src_width as usize).saturating_mul(RGB_CHANNELS);
    let dst_row = (dst_width as usize).saturating_mul(RGB_CHANNELS);
    let min_src = src_row.saturating_mul(src_height as usize);
    let min_dst = dst_row.saturating_mul(dst_height as usize);
    if src_rgb.len() < min_src || dst_rgb.len() < min_dst {
        return false;
    }
    let crop = center_crop_window_coords(src_width, src_height, dst_width, dst_height, crop_factor);
    if crop == (0, src_width, 0, src_height) && src_width == dst_width && src_height == dst_height {
        dst_rgb[..min_dst].copy_from_slice(&src_rgb[..min_dst]);
        return true;
    }
    let luts = cached_bilinear_axis_luts((src_width, src_height), (dst_width, dst_height), crop);
    let round_v = i32x8::splat(BILINEAR_WEIGHT_ROUND_I32);
    let fp_one_v = i32x8::splat(BILINEAR_FP_ONE.cast_signed());
    for_each_row_zip(
        &mut dst_rgb[..min_dst],
        dst_row,
        &luts.y_lut,
        |out_row, yt| {
            let r0 = &src_rgb[yt.idx0 * src_row..(yt.idx0 + 1) * src_row];
            let r1 = &src_rgb[yt.idx1 * src_row..(yt.idx1 + 1) * src_row];
            let (fy, ify) = (yt.frac, BILINEAR_FP_ONE - yt.frac);
            let (fy_v, ify_v) = (
                i32x8::splat(fy.cast_signed()),
                i32x8::splat(ify.cast_signed()),
            );
            let (db, dr) = out_row
                .as_chunks_mut::<RGB_CHANNELS>()
                .0
                .as_chunks_mut::<SIMD_LANES>();
            let (tb, tr) = luts.x_lut.as_chunks::<SIMD_LANES>();
            for (blk, taps) in db.iter_mut().zip(tb) {
                let fx = i32x8::from(taps.map(|t| t.frac.cast_signed()));
                let ifx = fp_one_v - fx;
                let (w00, w10, w01, w11) = (ifx * ify_v, fx * ify_v, ifx * fy_v, fx * fy_v);
                let mut ch = [[0_i32; SIMD_LANES]; RGB_CHANNELS];
                for (c, slot) in ch.iter_mut().enumerate() {
                    let s00 =
                        i32x8::from(std::array::from_fn(|l| i32::from(r0[taps[l].idx0 * 3 + c])));
                    let s10 =
                        i32x8::from(std::array::from_fn(|l| i32::from(r0[taps[l].idx1 * 3 + c])));
                    let s01 =
                        i32x8::from(std::array::from_fn(|l| i32::from(r1[taps[l].idx0 * 3 + c])));
                    let s11 =
                        i32x8::from(std::array::from_fn(|l| i32::from(r1[taps[l].idx1 * 3 + c])));
                    *slot = ((s00 * w00 + s10 * w10 + s01 * w01 + s11 * w11 + round_v)
                        >> BILINEAR_WEIGHT_BITS)
                        .to_array();
                }
                *blk = std::array::from_fn(|l| [ch[0][l] as u8, ch[1][l] as u8, ch[2][l] as u8]);
            }
            for (px, xt) in dr.iter_mut().zip(tr) {
                let (fx, ifx) = (xt.frac, BILINEAR_FP_ONE - xt.frac);
                let (o0, o1) = (xt.idx0 * 3, xt.idx1 * 3);
                for (c, dst_c) in px.iter_mut().enumerate() {
                    let s = u32::from(r0[o0 + c]) * (ifx * ify)
                        + u32::from(r0[o1 + c]) * (fx * ify)
                        + u32::from(r1[o0 + c]) * (ifx * fy)
                        + u32::from(r1[o1 + c]) * (fx * fy)
                        + BILINEAR_WEIGHT_ROUND;
                    *dst_c = (s >> BILINEAR_WEIGHT_BITS) as u8;
                }
            }
        },
    );
    true
}
