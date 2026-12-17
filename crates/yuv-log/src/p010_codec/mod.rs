//! Safe 8-bit SDR (`I420`, `NV12`, `NV21`) and 10-bit `P010` plane encoding (ITU-R BT.709 /
//! BT.2100 HLG) and `wide::f32x8` SIMD 8/10-bit `P010` Log `Y'CbCr` -> `Linear Rec.2020` / `sRGB8`
//! decoding.

mod hlg_encode;

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::{f32x8, i32x8};

pub use hlg_encode::{encode_hlg_rec2020_to_i420_limited, encode_hlg_rec2020_to_p010_limited};

use crate::{
    YuvLogError,
    log_curves::{
        LogTransferKind, MAX_10BIT_CODE_VALUE, decode_log_linear_lanes_to_linear_rec2020,
        decode_log_linear_lanes_to_srgb8, decode_log_rgb10_pixel_to_linear_rec2020,
        decode_log_rgb10_pixel_to_srgb8, log_decode_lut,
    },
    yuv420_decode::YuvPlane,
};

const Y8_LIMITED_MIN: f32 = 16.0;
const Y8_LIMITED_MAX: f32 = 235.0;
const Y8_LIMITED_SPAN: f32 = 219.0;
const C8_LIMITED_MIN: f32 = 16.0;
const C8_LIMITED_MAX: f32 = 240.0;
const C8_LIMITED_SPAN: f32 = 224.0;
const C8_NEUTRAL: f32 = 128.0;
const U8_FULL_SPAN: f32 = 255.0;

const Y10_LIMITED_MIN: f32 = 64.0;
const Y10_LIMITED_MAX: f32 = 940.0;
const Y10_LIMITED_SPAN: f32 = 876.0;
const C10_LIMITED_MIN: f32 = 64.0;
const C10_LIMITED_MAX: f32 = 960.0;
const C10_LIMITED_SPAN: f32 = 896.0;
const C10_NEUTRAL: f32 = 512.0;
const U10_FULL_SPAN: f32 = 1023.0;
const P010_MSB_SHIFT: u32 = 6;
const CHROMA_NORM_LIMIT: f32 = 0.5;
const BOX_2X2_QUARTER: f32 = 0.25;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PARALLEL_PIXELS: usize = 65_536;

/// Sample format of encoded `YUV` video planes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum YuvSampleFormat {
    /// 8-bit limited-range ITU-R BT.709 (`Y in 16..=235`, `Cb/Cr in 16..=240`).
    Sdr8,
    /// 10-bit full-range `P010` (10 significant bits in MSBs `6..15` of little-endian `u16`).
    Log10,
}

/// Bit depth and packing of a decoded `Y'CbCr` video plane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum YuvBitLayout {
    /// 8-bit unsigned samples (`1` byte/sample, `[0..=255]`).
    U8,
    /// 10-bit `P010` little-endian `u16` (`2` bytes/sample, 10 MSBs `[0..=1023]` shifted left by `6`).
    P010Le,
    /// 10-bit low-aligned little-endian `u16` (`2` bytes/sample, `[0..=1023]` in bits `0..9`).
    U10Le,
}

impl YuvBitLayout {
    const fn bytes_per_sample(self) -> usize {
        match self {
            Self::U8 => 1,
            Self::P010Le | Self::U10Le => 2,
        }
    }

    #[inline]
    fn read_sample(self, data: &[u8], off: usize) -> f32 {
        match self {
            Self::U8 => f32::from(data[off]),
            Self::P010Le => f32::from(u16::from_le_bytes([data[off], data[off + 1]]) >> 6),
            Self::U10Le => f32::from(u16::from_le_bytes([data[off], data[off + 1]]) & 0x03FF),
        }
    }
}

/// ITU-R luma/chroma matrix coefficients of a `Y'CbCr` frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum YuvColorMatrix {
    /// ITU-R BT.601 (`Kr = 0.299`, `Kb = 0.114`).
    Bt601,
    /// ITU-R BT.709 (`Kr = 0.2126`, `Kb = 0.0722`).
    Bt709,
    /// ITU-R BT.2020 non-constant luminance (`Kr = 0.2627`, `Kb = 0.0593`).
    Bt2020,
}

impl YuvColorMatrix {
    pub(crate) const fn kr_kb(self) -> (f32, f32) {
        match self {
            Self::Bt601 => (0.299, 0.114),
            Self::Bt709 => (0.2126, 0.0722),
            Self::Bt2020 => (0.2627, 0.0593),
        }
    }
}

/// Signal quantization range of a `Y'CbCr` frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum YuvRange {
    /// Narrow / studio range (`16..=235` / `64..=940` luma, `16..=240` / `64..=960` chroma).
    Limited,
    /// Full / data range (`0..=255` / `0..=1023`).
    Full,
}

/// Frame descriptor for decoding hardware 8/10-bit Log `Y'CbCr` planes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogYuvFrameSpec {
    /// Stored frame width in pixels.
    pub width: u32,
    /// Stored frame height in pixels.
    pub height: u32,
    /// Sample bit layout (`U8`, `P010Le`, or `U10Le`).
    pub bits: YuvBitLayout,
    /// Luma/chroma matrix standard (`Bt2020` for `HLG10` / `Apple Log`).
    pub matrix: YuvColorMatrix,
    /// Studio limited or full quantization range.
    pub range: YuvRange,
    /// Clockwise rotation in degrees (`0`, `90`, `180`, `270`).
    pub rotation_degrees: i32,
}

impl LogYuvFrameSpec {
    /// Returns upright `(width, height)` after applying [`Self::rotation_degrees`].
    #[must_use]
    pub const fn upright_dimensions(&self) -> (u32, u32) {
        let r = self.rotation_degrees.rem_euclid(360);
        if r == 90 || r == 270 {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        }
    }
}

#[inline]
fn weigh_bt709([r, g, b]: [i32; 3], [wr, wg, wb]: [i32; 3]) -> i32 {
    (wr * r + wg * g + wb * b + 128) >> 8
}

#[inline]
fn luma8_bt709_limited(rgb: [u8; 3]) -> u8 {
    let p = rgb.map(i32::from);
    let y = (weigh_bt709(p, [47, 157, 16]) + 16).clamp(16, 235);
    u8::try_from(y).unwrap_or(16)
}

#[inline]
fn chroma8_bt709_limited_avg(quad: [[u8; 3]; 4]) -> (u8, u8) {
    let avg = std::array::from_fn(|ch| {
        (i32::from(quad[0][ch])
            + i32::from(quad[1][ch])
            + i32::from(quad[2][ch])
            + i32::from(quad[3][ch])
            + 2)
            >> 2
    });
    let u = (weigh_bt709(avg, [-26, -86, 112]) + 128).clamp(16, 240);
    let v = (weigh_bt709(avg, [112, -102, -10]) + 128).clamp(16, 240);
    (
        u8::try_from(u).unwrap_or(128),
        u8::try_from(v).unwrap_or(128),
    )
}

fn validate_rgb8(rgb: &[u8], width: u32, height: u32) -> Result<(usize, usize), YuvLogError> {
    if width == 0 || height == 0 {
        return Err(YuvLogError::InvalidDimensions(
            "YUV encode dimensions must be positive".to_owned(),
        ));
    }
    let (w, h) = (width as usize, height as usize);
    let expected = w
        .checked_mul(h)
        .and_then(|px| px.checked_mul(3))
        .ok_or_else(|| YuvLogError::InvalidDimensions("RGB buffer size overflow".to_owned()))?;
    if rgb.len() != expected {
        return Err(YuvLogError::BufferMismatch(format!(
            "RGB8 len {} != expected {expected}",
            rgb.len()
        )));
    }
    Ok((w, h))
}

#[inline]
fn weigh_bt709_simd(r: i32x8, g: i32x8, b: i32x8, [wr, wg, wb]: [i32; 3]) -> i32x8 {
    (r * i32x8::splat(wr) + g * i32x8::splat(wg) + b * i32x8::splat(wb) + i32x8::splat(128)) >> 8
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [16, 235] i32x8 luma fits losslessly in u8"
)]
fn encode_luma8_row_simd(src_row: &[[u8; 3]], dst_row: &mut [u8]) {
    let (sb, sr) = src_row.as_chunks::<8>();
    let (db, dr) = dst_row.as_chunks_mut::<8>();
    let lo = i32x8::splat(16);
    let hi = i32x8::splat(235);
    for (dst_blk, src_blk) in db.iter_mut().zip(sb) {
        let r = i32x8::from(src_blk.map(|p| i32::from(p[0])));
        let g = i32x8::from(src_blk.map(|p| i32::from(p[1])));
        let b = i32x8::from(src_blk.map(|p| i32::from(p[2])));
        let y = (weigh_bt709_simd(r, g, b, [47, 157, 16]) + lo)
            .max(lo)
            .min(hi);
        let arr = y.to_array();
        *dst_blk = std::array::from_fn(|i| arr[i] as u8);
    }
    for (slot, &sample) in dr.iter_mut().zip(sr) {
        *slot = luma8_bt709_limited(sample);
    }
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [16, 240] i32x8 chroma fits losslessly in u8"
)]
fn encode_chroma8_row_simd(
    row0: &[[u8; 3]],
    row1: &[[u8; 3]],
    w: usize,
    u_row: &mut [u8],
    v_row: &mut [u8],
) {
    let cw = u_row.len();
    let full_simd = (w / 16).min(cw / 8);
    let lo = i32x8::splat(16);
    let hi = i32x8::splat(240);
    let bias = i32x8::splat(128);
    let two = i32x8::splat(2);
    for blk in 0..full_simd {
        let base_cx = blk * 8;
        let load_avg = |ch: usize| -> i32x8 {
            let sum: [i32; 8] = std::array::from_fn(|lane| {
                let c0 = (base_cx + lane) * 2;
                let c1 = c0 + 1;
                i32::from(row0[c0][ch])
                    + i32::from(row0[c1][ch])
                    + i32::from(row1[c0][ch])
                    + i32::from(row1[c1][ch])
            });
            (i32x8::from(sum) + two) >> 2
        };
        let ar = load_avg(0);
        let ag = load_avg(1);
        let ab = load_avg(2);
        let u = (weigh_bt709_simd(ar, ag, ab, [-26, -86, 112]) + bias)
            .max(lo)
            .min(hi)
            .to_array();
        let v = (weigh_bt709_simd(ar, ag, ab, [112, -102, -10]) + bias)
            .max(lo)
            .min(hi)
            .to_array();
        for lane in 0..8 {
            u_row[base_cx + lane] = u[lane] as u8;
            v_row[base_cx + lane] = v[lane] as u8;
        }
    }
    for cx in (full_simd * 8)..cw {
        let c0 = cx * 2;
        let c1 = (c0 + 1).min(w - 1);
        let (uv, vv) = chroma8_bt709_limited_avg([row0[c0], row0[c1], row1[c0], row1[c1]]);
        u_row[cx] = uv;
        v_row[cx] = vv;
    }
}

/// Owned planar `I420` `(Y, U, V)` byte buffers returned by [`encode_rgb8_to_i420`].
pub type I420Planes = (Vec<u8>, Vec<u8>, Vec<u8>);

#[inline]
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const fn should_run_parallel(pixels: usize) -> bool {
    pixels >= MIN_PARALLEL_PIXELS
}

#[inline]
#[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
const fn should_run_parallel(_pixels: usize) -> bool {
    false
}

/// Encodes packed `RGB8` into planar `I420` `(Y, U, V)` planes (ITU-R BT.709 limited range
/// `16..=235` luma, `16..=240` chroma) with `wide::i32x8` SIMD `2×2` box-averaged `4:2:0` chroma.
///
/// # Errors
///
/// Returns [`YuvLogError`] if dimensions are zero or `rgb.len() != width * height * 3`.
pub fn encode_rgb8_to_i420(rgb: &[u8], width: u32, height: u32) -> Result<I420Planes, YuvLogError> {
    let (img_w, img_h) = validate_rgb8(rgb, width, height)?;
    let (cw, ch) = (img_w.div_ceil(2), img_h.div_ceil(2));
    let px = rgb.as_chunks::<3>().0;
    let mut y_plane = vec![0_u8; img_w * img_h];
    let use_par = should_run_parallel(img_w.saturating_mul(img_h));
    if use_par {
        #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
        y_plane
            .par_chunks_mut(img_w)
            .zip(px.par_chunks(img_w))
            .for_each(|(dst_row, src_row)| encode_luma8_row_simd(src_row, dst_row));
    } else {
        for (dst_row, src_row) in y_plane.chunks_mut(img_w).zip(px.chunks(img_w)) {
            encode_luma8_row_simd(src_row, dst_row);
        }
    }

    let mut u_plane = vec![0_u8; cw * ch];
    let mut v_plane = vec![0_u8; cw * ch];
    let run_chroma_row = |(cy, (u_row, v_row)): (usize, (&mut [u8], &mut [u8]))| {
        let r0 = cy * 2;
        let r1 = (r0 + 1).min(img_h - 1);
        let row0 = &px[r0 * img_w..(r0 + 1) * img_w];
        let row1 = &px[r1 * img_w..(r1 + 1) * img_w];
        encode_chroma8_row_simd(row0, row1, img_w, u_row, v_row);
    };
    if use_par {
        #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
        u_plane
            .par_chunks_mut(cw)
            .zip(v_plane.par_chunks_mut(cw))
            .enumerate()
            .for_each(run_chroma_row);
    } else {
        for item in u_plane
            .chunks_mut(cw)
            .zip(v_plane.chunks_mut(cw))
            .enumerate()
        {
            run_chroma_row(item);
        }
    }
    Ok((y_plane, u_plane, v_plane))
}

fn encode_semiplanar_8(
    rgb: &[u8],
    width: u32,
    height: u32,
    vu_order: bool,
) -> Result<(Vec<u8>, Vec<u8>), YuvLogError> {
    let (y, u, v) = encode_rgb8_to_i420(rgb, width, height)?;
    let mut uv = Vec::with_capacity(u.len() * 2);
    for (&ub, &vb) in u.iter().zip(&v) {
        if vu_order {
            uv.extend_from_slice(&[vb, ub]);
        } else {
            uv.extend_from_slice(&[ub, vb]);
        }
    }
    Ok((y, uv))
}

/// Encodes packed `RGB8` into semi-planar `NV12` `(Y, interleaved UV)` planes (BT.709 limited range).
///
/// # Errors
///
/// Returns [`YuvLogError`] if dimensions are zero or `rgb.len() != width * height * 3`.
pub fn encode_rgb8_to_nv12(
    rgb: &[u8],
    width: u32,
    height: u32,
) -> Result<(Vec<u8>, Vec<u8>), YuvLogError> {
    encode_semiplanar_8(rgb, width, height, false)
}

/// Encodes packed `RGB8` into semi-planar `NV21` `(Y, interleaved VU)` planes (BT.709 limited range).
///
/// # Errors
///
/// Returns [`YuvLogError`] if dimensions are zero or `rgb.len() != width * height * 3`.
pub fn encode_rgb8_to_nv21(
    rgb: &[u8],
    width: u32,
    height: u32,
) -> Result<(Vec<u8>, Vec<u8>), YuvLogError> {
    encode_semiplanar_8(rgb, width, height, true)
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0, 1023] i32x8 P010 code fits in u16"
)]
fn encode_p010_luma_row_simd(src_row: &[[u8; 3]], dst_row: &mut [u8]) {
    let widen10 = |c: u8| {
        let ci = i32::from(c);
        (ci << 2) | (ci >> 6)
    };
    let max_v = i32x8::splat(i32::from(MAX_10BIT_CODE_VALUE));
    let (sb, sr) = src_row.as_chunks::<8>();
    for (bi, src_blk) in sb.iter().enumerate() {
        let r = i32x8::from(src_blk.map(|p| widen10(p[0])));
        let g = i32x8::from(src_blk.map(|p| widen10(p[1])));
        let b = i32x8::from(src_blk.map(|p| widen10(p[2])));
        let y = weigh_bt709_simd(r, g, b, [54, 183, 19])
            .max(i32x8::ZERO)
            .min(max_v)
            .to_array();
        let base = bi * 16;
        for lane in 0..8 {
            let packed = ((y[lane] as u16) << P010_MSB_SHIFT).to_le_bytes();
            dst_row[base + lane * 2] = packed[0];
            dst_row[base + lane * 2 + 1] = packed[1];
        }
    }
    let rem_base = sb.len() * 8;
    for (k, &sample) in sr.iter().enumerate() {
        let y = weigh_bt709(sample.map(widen10), [54, 183, 19])
            .clamp(0, i32::from(MAX_10BIT_CODE_VALUE));
        let packed = ((y as u16) << P010_MSB_SHIFT).to_le_bytes();
        let off = (rem_base + k) * 2;
        dst_row[off] = packed[0];
        dst_row[off + 1] = packed[1];
    }
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0, 1023] i32x8 P010 chroma fits in u16"
)]
fn encode_p010_chroma_row_simd(row0: &[[u8; 3]], row1: &[[u8; 3]], w: usize, uv_row: &mut [u8]) {
    let cw = uv_row.len() / 4;
    let widen10 = |c: u8| {
        let ci = i32::from(c);
        (ci << 2) | (ci >> 6)
    };
    let full_simd = (w / 16).min(cw / 8);
    let max_v = i32x8::splat(i32::from(MAX_10BIT_CODE_VALUE));
    let bias = i32x8::splat(512);
    let two = i32x8::splat(2);
    for blk in 0..full_simd {
        let base_cx = blk * 8;
        let load_avg = |ch: usize| -> i32x8 {
            let sum: [i32; 8] = std::array::from_fn(|lane| {
                let c0 = (base_cx + lane) * 2;
                let c1 = c0 + 1;
                widen10(row0[c0][ch])
                    + widen10(row0[c1][ch])
                    + widen10(row1[c0][ch])
                    + widen10(row1[c1][ch])
            });
            (i32x8::from(sum) + two) >> 2
        };
        let ar = load_avg(0);
        let ag = load_avg(1);
        let ab = load_avg(2);
        let u = (weigh_bt709_simd(ar, ag, ab, [-29, -99, 128]) + bias)
            .max(i32x8::ZERO)
            .min(max_v)
            .to_array();
        let v = (weigh_bt709_simd(ar, ag, ab, [128, -116, -12]) + bias)
            .max(i32x8::ZERO)
            .min(max_v)
            .to_array();
        for lane in 0..8 {
            let ub = ((u[lane] as u16) << P010_MSB_SHIFT).to_le_bytes();
            let vb = ((v[lane] as u16) << P010_MSB_SHIFT).to_le_bytes();
            let co = (base_cx + lane) * 4;
            uv_row[co] = ub[0];
            uv_row[co + 1] = ub[1];
            uv_row[co + 2] = vb[0];
            uv_row[co + 3] = vb[1];
        }
    }
    for cx in (full_simd * 8)..cw {
        let c0 = cx * 2;
        let c1 = (c0 + 1).min(w - 1);
        let quad = [row0[c0], row0[c1], row1[c0], row1[c1]].map(|s| s.map(widen10));
        let avg =
            std::array::from_fn(|c| (quad[0][c] + quad[1][c] + quad[2][c] + quad[3][c] + 2) >> 2);
        let u = (weigh_bt709(avg, [-29, -99, 128]) + 512).clamp(0, i32::from(MAX_10BIT_CODE_VALUE));
        let v =
            (weigh_bt709(avg, [128, -116, -12]) + 512).clamp(0, i32::from(MAX_10BIT_CODE_VALUE));
        let ub = ((u as u16) << P010_MSB_SHIFT).to_le_bytes();
        let vb = ((v as u16) << P010_MSB_SHIFT).to_le_bytes();
        let co = cx * 4;
        uv_row[co..co + 2].copy_from_slice(&ub);
        uv_row[co + 2..co + 4].copy_from_slice(&vb);
    }
}

/// Encodes packed `RGB8` into little-endian 10-bit `P010` `(Y, UV)` byte planes with 10
/// significant bits in MSBs `6..15` (full-range BT.709) and `wide::i32x8` SIMD `2×2` box-averaged
/// `4:2:0` chroma.
///
/// # Errors
///
/// Returns [`YuvLogError`] if dimensions are zero or `rgb.len() != width * height * 3`.
pub fn encode_rgb8_to_p010(
    rgb: &[u8],
    width: u32,
    height: u32,
) -> Result<(Vec<u8>, Vec<u8>), YuvLogError> {
    let (w, h) = validate_rgb8(rgb, width, height)?;
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let px = rgb.as_chunks::<3>().0;
    let mut y = vec![0_u8; w * h * 2];
    let use_par = should_run_parallel(w.saturating_mul(h));
    if use_par {
        #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
        y.par_chunks_mut(w * 2)
            .zip(px.par_chunks(w))
            .for_each(|(dst_row, src_row)| encode_p010_luma_row_simd(src_row, dst_row));
    } else {
        for (dst_row, src_row) in y.chunks_mut(w * 2).zip(px.chunks(w)) {
            encode_p010_luma_row_simd(src_row, dst_row);
        }
    }

    let mut uv = vec![0_u8; cw * ch * 4];
    let run_chroma_row = |(cy, uv_row): (usize, &mut [u8])| {
        let r0 = cy * 2;
        let r1 = (r0 + 1).min(h - 1);
        let row0 = &px[r0 * w..(r0 + 1) * w];
        let row1 = &px[r1 * w..(r1 + 1) * w];
        encode_p010_chroma_row_simd(row0, row1, w, uv_row);
    };
    if use_par {
        #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
        uv.par_chunks_mut(cw * 4)
            .enumerate()
            .for_each(run_chroma_row);
    } else {
        for item in uv.chunks_mut(cw * 4).enumerate() {
            run_chroma_row(item);
        }
    }
    Ok((y, uv))
}

struct YcbcrCoeffs {
    y_off: f32,
    y_inv: f32,
    c_off: f32,
    c_inv: f32,
    r_cr: f32,
    g_cb: f32,
    g_cr: f32,
    b_cb: f32,
    limited: bool,
}

impl YcbcrCoeffs {
    fn from_spec(spec: &LogYuvFrameSpec) -> Self {
        let is_10 = !matches!(spec.bits, YuvBitLayout::U8);
        let limited = matches!(spec.range, YuvRange::Limited);
        let (y_off, y_span, c_off, c_span) = match (is_10, spec.range) {
            (true, YuvRange::Limited) => (
                Y10_LIMITED_MIN,
                Y10_LIMITED_SPAN,
                C10_NEUTRAL,
                C10_LIMITED_SPAN,
            ),
            (true, YuvRange::Full) => (0.0, U10_FULL_SPAN, C10_NEUTRAL, U10_FULL_SPAN),
            (false, YuvRange::Limited) => {
                (Y8_LIMITED_MIN, Y8_LIMITED_SPAN, C8_NEUTRAL, C8_LIMITED_SPAN)
            }
            (false, YuvRange::Full) => (0.0, U8_FULL_SPAN, C8_NEUTRAL, U8_FULL_SPAN),
        };
        let (kr, kb) = spec.matrix.kr_kb();
        let kg = 1.0 - kr - kb;
        let r_cr = 2.0 * (1.0 - kr);
        let b_cb = 2.0 * (1.0 - kb);
        Self {
            y_off,
            y_inv: 1.0 / y_span,
            c_off,
            c_inv: 1.0 / c_span,
            r_cr,
            g_cb: b_cb * (kb / kg),
            g_cr: r_cr * (kr / kg),
            b_cb,
            limited,
        }
    }
}

fn plane_extent(p: &YuvPlane<'_>, rows: usize, cols: usize, bps: usize) -> usize {
    rows.saturating_sub(1)
        .saturating_mul(p.row_stride)
        .saturating_add(cols.saturating_sub(1).saturating_mul(p.pixel_stride))
        .saturating_add(bps)
}

fn validate_log_planes(
    planes: [YuvPlane<'_>; 3],
    spec: &LogYuvFrameSpec,
) -> Option<(usize, usize)> {
    let (w, h) = (spec.width as usize, spec.height as usize);
    let bps = spec.bits.bytes_per_sample();
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    if w == 0
        || h == 0
        || planes.iter().any(|p| p.pixel_stride < bps)
        || planes[0].data.len() < plane_extent(&planes[0], h, w, bps)
        || planes[1].data.len() < plane_extent(&planes[1], ch, cw, bps)
        || planes[2].data.len() < plane_extent(&planes[2], ch, cw, bps)
    {
        return None;
    }
    Some((w, h))
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 1023.0] rounded f32 fits in u16/usize"
)]
fn sample_row_codes_simd(
    planes: [YuvPlane<'_>; 3],
    spec: &LogYuvFrameSpec,
    cf: &YcbcrCoeffs,
    src_row: usize,
    col_base: usize,
) -> ([usize; 8], [usize; 8], [usize; 8]) {
    let [y, u, v] = planes;
    let (yb, ub, vb) = (
        src_row * y.row_stride,
        (src_row / 2) * u.row_stride,
        (src_row / 2) * v.row_stride,
    );
    let yv = f32x8::from(std::array::from_fn(|l| {
        spec.bits
            .read_sample(y.data, yb + (col_base + l) * y.pixel_stride)
    }));
    let uv = f32x8::from(std::array::from_fn(|l| {
        spec.bits
            .read_sample(u.data, ub + usize::midpoint(col_base, l) * u.pixel_stride)
    }));
    let vv = f32x8::from(std::array::from_fn(|l| {
        spec.bits
            .read_sample(v.data, vb + usize::midpoint(col_base, l) * v.pixel_stride)
    }));
    let luma_unclamped = (yv - f32x8::splat(cf.y_off)) * f32x8::splat(cf.y_inv);
    let blue_unclamped = (uv - f32x8::splat(cf.c_off)) * f32x8::splat(cf.c_inv);
    let red_unclamped = (vv - f32x8::splat(cf.c_off)) * f32x8::splat(cf.c_inv);
    let (yn, cb, cr) = if cf.limited {
        let c_hi = f32x8::splat(CHROMA_NORM_LIMIT);
        let c_lo = f32x8::splat(-CHROMA_NORM_LIMIT);
        (
            luma_unclamped.max(f32x8::ZERO).min(f32x8::ONE),
            blue_unclamped.max(c_lo).min(c_hi),
            red_unclamped.max(c_lo).min(c_hi),
        )
    } else {
        (luma_unclamped, blue_unclamped, red_unclamped)
    };
    let max_c = f32x8::splat(1023.0);
    let q = |x: f32x8| {
        (x * max_c)
            .round()
            .max(f32x8::ZERO)
            .min(max_c)
            .to_array()
            .map(|c| c as usize)
    };
    (
        q(yn + f32x8::splat(cf.r_cr) * cr),
        q(yn - f32x8::splat(cf.g_cb) * cb - f32x8::splat(cf.g_cr) * cr),
        q(yn + f32x8::splat(cf.b_cb) * cb),
    )
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 1023.0] rounded f32 fits in u16"
)]
fn sample_scalar_code(
    planes: [YuvPlane<'_>; 3],
    spec: &LogYuvFrameSpec,
    cf: &YcbcrCoeffs,
    src_row: usize,
    col: usize,
) -> [u16; 3] {
    let [y, u, v] = planes;
    let yv = spec
        .bits
        .read_sample(y.data, src_row * y.row_stride + col * y.pixel_stride);
    let uv = spec.bits.read_sample(
        u.data,
        (src_row / 2) * u.row_stride + (col / 2) * u.pixel_stride,
    );
    let vv = spec.bits.read_sample(
        v.data,
        (src_row / 2) * v.row_stride + (col / 2) * v.pixel_stride,
    );
    let luma_unclamped = (yv - cf.y_off) * cf.y_inv;
    let blue_unclamped = (uv - cf.c_off) * cf.c_inv;
    let red_unclamped = (vv - cf.c_off) * cf.c_inv;
    let (yn, cb, cr) = if cf.limited {
        (
            luma_unclamped.clamp(0.0, 1.0),
            blue_unclamped.clamp(-CHROMA_NORM_LIMIT, CHROMA_NORM_LIMIT),
            red_unclamped.clamp(-CHROMA_NORM_LIMIT, CHROMA_NORM_LIMIT),
        )
    } else {
        (luma_unclamped, blue_unclamped, red_unclamped)
    };
    [
        yn + cf.r_cr * cr,
        yn - cf.g_cb * cb - cf.g_cr * cr,
        yn + cf.b_cb * cb,
    ]
    .map(|x| ((x * 1023.0).round().clamp(0.0, 1023.0) as u16).min(MAX_10BIT_CODE_VALUE))
}

fn transpose_quarter<T: Copy + Send + Sync>(
    src: &[T],
    src_w: usize,
    src_h: usize,
    cw_90: bool,
    dst: &mut [T],
) {
    let dst_w = src_h;
    let write = |(dy, row): (usize, &mut [T])| {
        if cw_90 {
            for (dx, slot) in row.iter_mut().enumerate() {
                *slot = src[(src_h - 1 - dx) * src_w + dy];
            }
        } else {
            let sx = src_w - 1 - dy;
            for (dx, slot) in row.iter_mut().enumerate() {
                *slot = src[dx * src_w + sx];
            }
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if dst_w.saturating_mul(src_w) >= MIN_PARALLEL_PIXELS {
        dst[..dst_w * src_w]
            .par_chunks_mut(dst_w)
            .enumerate()
            .for_each(write);
        return;
    }
    for pair in dst[..dst_w * src_w].chunks_mut(dst_w).enumerate() {
        write(pair);
    }
}

/// Decodes an 8-bit or 10-bit `P010` Log `Y'CbCr` frame into upright unbounded `Linear Rec.2020 (D65)`
/// using `wide::f32x8` SIMD + Rayon, honoring `0°`, `90°`, `180°`, and `270°` rotations while
/// reusing caller-provided `scratch` for `90°`/`270°` transposes (zero per-frame heap allocation).
#[must_use]
pub fn decode_log_yuv420_to_linear_rec2020_with_scratch(
    planes: [YuvPlane<'_>; 3],
    spec: &LogYuvFrameSpec,
    transfer: LogTransferKind,
    dst: &mut [[f32; 3]],
    scratch: &mut Vec<[f32; 3]>,
) -> bool {
    let Some((w, h)) = validate_log_planes(planes, spec) else {
        return false;
    };
    let pixel_count = w.saturating_mul(h);
    if dst.len() < pixel_count {
        return false;
    }
    let cf = YcbcrCoeffs::from_spec(spec);
    let lut = log_decode_lut(transfer);
    let decode_rows = |out_buf: &mut [[f32; 3]], rot_180: bool| {
        let do_row = |(ri, out_row): (usize, &mut [[f32; 3]])| {
            let sr = if rot_180 { h - 1 - ri } else { ri };
            let (blks, rem) = out_row.as_chunks_mut::<8>();
            for (bi, blk) in blks.iter_mut().enumerate() {
                let (rc, gc, bc) = sample_row_codes_simd(planes, spec, &cf, sr, bi * 8);
                *blk = decode_log_linear_lanes_to_linear_rec2020(
                    f32x8::from(rc.map(|i| lut[i])),
                    f32x8::from(gc.map(|i| lut[i])),
                    f32x8::from(bc.map(|i| lut[i])),
                    transfer,
                );
            }
            let base = blks.len() * 8;
            for (k, slot) in rem.iter_mut().enumerate() {
                let codes = sample_scalar_code(planes, spec, &cf, sr, base + k);
                *slot = decode_log_rgb10_pixel_to_linear_rec2020(codes, transfer, lut);
            }
            if rot_180 {
                out_row.reverse();
            }
        };
        #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
        if pixel_count >= MIN_PARALLEL_PIXELS {
            out_buf[..pixel_count]
                .par_chunks_mut(w)
                .enumerate()
                .for_each(do_row);
            return;
        }
        for pair in out_buf[..pixel_count].chunks_mut(w).enumerate() {
            do_row(pair);
        }
    };
    match spec.rotation_degrees.rem_euclid(360) {
        90 => {
            scratch.resize(pixel_count, [0.0_f32; 3]);
            decode_rows(&mut scratch[..pixel_count], false);
            transpose_quarter(&scratch[..pixel_count], w, h, true, dst);
        }
        180 => decode_rows(dst, true),
        270 => {
            scratch.resize(pixel_count, [0.0_f32; 3]);
            decode_rows(&mut scratch[..pixel_count], false);
            transpose_quarter(&scratch[..pixel_count], w, h, false, dst);
        }
        _ => decode_rows(dst, false),
    }
    true
}

/// Decodes an 8-bit or 10-bit `P010` Log `Y'CbCr` frame into upright unbounded `Linear Rec.2020 (D65)`
/// using `wide::f32x8` SIMD + Rayon, honoring `0°`, `90°`, `180°`, and `270°` rotations.
#[must_use]
pub fn decode_log_yuv420_to_linear_rec2020_into(
    planes: [YuvPlane<'_>; 3],
    spec: &LogYuvFrameSpec,
    transfer: LogTransferKind,
    dst: &mut [[f32; 3]],
) -> bool {
    let mut scratch = Vec::new();
    decode_log_yuv420_to_linear_rec2020_with_scratch(planes, spec, transfer, dst, &mut scratch)
}

/// Decodes an 8-bit or 10-bit `P010` Log `Y'CbCr` frame directly into upright `sRGB8` bytes,
/// reusing caller-provided `scratch` for `90°`/`270°` transposes (zero per-frame heap allocation).
#[must_use]
pub fn decode_log_yuv420_to_srgb8_with_scratch(
    planes: [YuvPlane<'_>; 3],
    spec: &LogYuvFrameSpec,
    transfer: LogTransferKind,
    dst_rgb: &mut [u8],
    scratch: &mut Vec<[u8; 3]>,
) -> bool {
    let Some((w, h)) = validate_log_planes(planes, spec) else {
        return false;
    };
    let pixel_count = w.saturating_mul(h);
    if dst_rgb.len() < pixel_count.saturating_mul(3) {
        return false;
    }
    let cf = YcbcrCoeffs::from_spec(spec);
    let lut = log_decode_lut(transfer);
    let decode_rows = |out_px: &mut [[u8; 3]], rot_180: bool| {
        let do_row = |(ri, out_row): (usize, &mut [[u8; 3]])| {
            let sr = if rot_180 { h - 1 - ri } else { ri };
            let (blks, rem) = out_row.as_chunks_mut::<8>();
            for (bi, blk) in blks.iter_mut().enumerate() {
                let (rc, gc, bc) = sample_row_codes_simd(planes, spec, &cf, sr, bi * 8);
                *blk = decode_log_linear_lanes_to_srgb8(
                    f32x8::from(rc.map(|i| lut[i])),
                    f32x8::from(gc.map(|i| lut[i])),
                    f32x8::from(bc.map(|i| lut[i])),
                    transfer,
                );
            }
            let base = blks.len() * 8;
            for (k, slot) in rem.iter_mut().enumerate() {
                let codes = sample_scalar_code(planes, spec, &cf, sr, base + k);
                *slot = decode_log_rgb10_pixel_to_srgb8(codes, transfer, lut);
            }
            if rot_180 {
                out_row.reverse();
            }
        };
        #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
        if pixel_count >= MIN_PARALLEL_PIXELS {
            out_px[..pixel_count]
                .par_chunks_mut(w)
                .enumerate()
                .for_each(do_row);
            return;
        }
        for pair in out_px[..pixel_count].chunks_mut(w).enumerate() {
            do_row(pair);
        }
    };
    let dst_px = &mut dst_rgb.as_chunks_mut::<3>().0[..pixel_count];
    match spec.rotation_degrees.rem_euclid(360) {
        90 => {
            scratch.resize(pixel_count, [0_u8; 3]);
            decode_rows(&mut scratch[..pixel_count], false);
            transpose_quarter(&scratch[..pixel_count], w, h, true, dst_px);
        }
        180 => decode_rows(dst_px, true),
        270 => {
            scratch.resize(pixel_count, [0_u8; 3]);
            decode_rows(&mut scratch[..pixel_count], false);
            transpose_quarter(&scratch[..pixel_count], w, h, false, dst_px);
        }
        _ => decode_rows(dst_px, false),
    }
    true
}

/// Decodes an 8-bit or 10-bit `P010` Log `Y'CbCr` frame directly into upright `sRGB8` bytes.
#[must_use]
pub fn decode_log_yuv420_to_srgb8_into(
    planes: [YuvPlane<'_>; 3],
    spec: &LogYuvFrameSpec,
    transfer: LogTransferKind,
    dst_rgb: &mut [u8],
) -> bool {
    let mut scratch = Vec::new();
    decode_log_yuv420_to_srgb8_with_scratch(planes, spec, transfer, dst_rgb, &mut scratch)
}

#[cfg(test)]
mod scratch_tests {
    use super::*;

    #[test]
    fn scratch_variants_reuse_capacity_and_match_wrappers_on_quarter_turns() {
        let (w, h) = (16_u32, 12_u32);
        let pixel_count = (w * h) as usize;
        let (cw, ch) = ((w as usize).div_ceil(2), (h as usize).div_ceil(2));
        let mut y_bytes = vec![0_u8; pixel_count * 2];
        for (idx, chunk) in y_bytes.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let code = u16::try_from((idx * 5) % 1024).expect("10-bit code");
            *chunk = (code << P010_MSB_SHIFT).to_le_bytes();
        }
        let u_bytes = vec![0_u8; cw * ch * 2];
        let v_bytes = vec![0_u8; cw * ch * 2];
        let planes = [
            YuvPlane {
                data: &y_bytes,
                row_stride: (w as usize) * 2,
                pixel_stride: 2,
            },
            YuvPlane {
                data: &u_bytes,
                row_stride: cw * 2,
                pixel_stride: 2,
            },
            YuvPlane {
                data: &v_bytes,
                row_stride: cw * 2,
                pixel_stride: 2,
            },
        ];
        let mut rec_scratch = Vec::with_capacity(pixel_count);
        let initial_rec_ptr = rec_scratch.as_ptr();
        let mut srgb_scratch = Vec::with_capacity(pixel_count);
        let initial_srgb_ptr = srgb_scratch.as_ptr();
        for rot in [90, 270] {
            let spec = LogYuvFrameSpec {
                width: w,
                height: h,
                bits: YuvBitLayout::P010Le,
                matrix: YuvColorMatrix::Bt2020,
                range: YuvRange::Full,
                rotation_degrees: rot,
            };
            let mut rec_a = vec![[0.0_f32; 3]; pixel_count];
            let mut rec_b = vec![[0.0_f32; 3]; pixel_count];
            assert!(decode_log_yuv420_to_linear_rec2020_into(
                planes,
                &spec,
                LogTransferKind::Hlg10Bt2020,
                &mut rec_a
            ));
            assert!(decode_log_yuv420_to_linear_rec2020_with_scratch(
                planes,
                &spec,
                LogTransferKind::Hlg10Bt2020,
                &mut rec_b,
                &mut rec_scratch
            ));
            assert_eq!(rec_a, rec_b);
            assert_eq!(
                rec_scratch.as_ptr(),
                initial_rec_ptr,
                "Rec.2020 scratch must not reallocate once sized"
            );

            let mut rgb_a = vec![0_u8; pixel_count * 3];
            let mut rgb_b = vec![0_u8; pixel_count * 3];
            assert!(decode_log_yuv420_to_srgb8_into(
                planes,
                &spec,
                LogTransferKind::Hlg10Bt2020,
                &mut rgb_a
            ));
            assert!(decode_log_yuv420_to_srgb8_with_scratch(
                planes,
                &spec,
                LogTransferKind::Hlg10Bt2020,
                &mut rgb_b,
                &mut srgb_scratch
            ));
            assert_eq!(rgb_a, rgb_b);
            assert_eq!(
                srgb_scratch.as_ptr(),
                initial_srgb_ptr,
                "sRGB8 scratch must not reallocate once sized"
            );
        }
    }
}
