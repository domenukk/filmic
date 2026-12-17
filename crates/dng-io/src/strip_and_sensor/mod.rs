//! MIPI CSI-2 `RAW10`/`RAW12`/`RAW16` sensor plane packing/unpacking, `[R, G_even, G_odd, B]`
//! black-level remapping, lossless DNG 1.4 Deflate + horizontal `Predictor = 2` parallel strip
//! encoder/decoder, and zero-copy in-memory `Compression = 8 / 32946` DNG normalizer.

mod deflate;
mod predictor;

pub use deflate::{
    collect_strips, compress_cfa_strips_deflate, compress_float_strips_deflate_pred3,
    inflate_strip, inflate_strip_exact, normalize_deflate_dng_for_rawloader,
};
pub(crate) use predictor::{undo_predictor2_rows, undo_predictor2_u16_rows};
use wide::{u8x16, u16x8};

use crate::types::{
    BayerCfa, DngError, DngErrorKind, DngSize, f64_to_f32, round_non_negative_f64_to_u32,
};

/// Android `ImageFormat.RAW_SENSOR` (`16-bit` unpacked little-endian Bayer).
pub const ANDROID_IMAGE_FORMAT_RAW_SENSOR: i32 = 0x20;
/// Android `ImageFormat.RAW10` (`10-bit` MIPI CSI-2 packed Bayer, 4 pixels in 5 bytes).
pub const ANDROID_IMAGE_FORMAT_RAW10: i32 = 0x25;
/// Android `ImageFormat.RAW12` (`12-bit` MIPI CSI-2 packed Bayer, 2 pixels in 3 bytes).
pub const ANDROID_IMAGE_FORMAT_RAW12: i32 = 0x26;

/// Maximum native 10-bit sample code (`1023`).
pub const RAW10_MAX_SAMPLE: u32 = 1_023;
/// Maximum native 12-bit sample code (`4095`).
pub const RAW12_MAX_SAMPLE: u32 = 4_095;
/// Maximum native 16-bit sample code (`65535`).
pub const RAW16_MAX_SAMPLE: u32 = 65_535;
pub(crate) const RAW8_MAX_SAMPLE: u32 = 255;

/// Default sensor black level (`0`) written when unspecified.
pub const DEFAULT_BLACK_LEVEL: u16 = 0;

pub(crate) const SAMPLE_BITS_8: u16 = 8;
pub(crate) const SAMPLE_BITS_16: u16 = 16;
const CFA_VERTICAL_REPEAT_ROWS: u32 = 2;
const OPTIMAL_STRIP_TARGET_BYTES: u32 = 256 * 1024;

/// Byte order of TIFF headers and multi-byte strip samples.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SampleByteOrder {
    /// Little-endian (`II*\0`).
    Little,
    /// Big-endian (`MM\0*`).
    Big,
}

impl SampleByteOrder {
    #[inline]
    pub(crate) fn read_u16(self, bytes: &[u8], off: usize) -> Option<u16> {
        let &[b0, b1] = bytes.get(off..off.checked_add(2)?)? else {
            return None;
        };
        Some(match self {
            Self::Little => u16::from_le_bytes([b0, b1]),
            Self::Big => u16::from_be_bytes([b0, b1]),
        })
    }

    #[inline]
    pub(crate) fn read_u32(self, bytes: &[u8], off: usize) -> Option<u32> {
        let &[b0, b1, b2, b3] = bytes.get(off..off.checked_add(4)?)? else {
            return None;
        };
        Some(match self {
            Self::Little => u32::from_le_bytes([b0, b1, b2, b3]),
            Self::Big => u32::from_be_bytes([b0, b1, b2, b3]),
        })
    }

    #[inline]
    pub(crate) fn u16_bytes(self, v: u16) -> [u8; 2] {
        match self {
            Self::Little => v.to_le_bytes(),
            Self::Big => v.to_be_bytes(),
        }
    }

    #[inline]
    pub(crate) fn u32_bytes(self, v: u32) -> [u8; 4] {
        match self {
            Self::Little => v.to_le_bytes(),
            Self::Big => v.to_be_bytes(),
        }
    }
}

/// Sensor RAW buffer packing format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SensorRawFormat {
    /// Unpacked 16-bit little-endian Bayer (`ImageFormat.RAW_SENSOR`, `0x20`).
    Raw16,
    /// MIPI CSI-2 10-bit packed Bayer (4 pixels in 5 bytes, `ImageFormat.RAW10`, `0x25`).
    Raw10,
    /// MIPI CSI-2 12-bit packed Bayer (2 pixels in 3 bytes, `ImageFormat.RAW12`, `0x26`).
    Raw12,
}

impl SensorRawFormat {
    /// Resolves an Android `ImageFormat` integer (`0x20`, `0x25`, `0x26`).
    ///
    /// # Errors
    ///
    /// Returns [`DngErrorKind::UnsupportedFormat`] for unknown format codes.
    pub fn from_android_image_format(format: i32) -> Result<Self, DngError> {
        match format {
            ANDROID_IMAGE_FORMAT_RAW_SENSOR => Ok(Self::Raw16),
            ANDROID_IMAGE_FORMAT_RAW10 => Ok(Self::Raw10),
            ANDROID_IMAGE_FORMAT_RAW12 => Ok(Self::Raw12),
            other => Err(DngError::new(
                DngErrorKind::UnsupportedFormat,
                format!("unsupported Android RAW ImageFormat 0x{other:02X} ({other})"),
            )),
        }
    }

    /// Native maximum sample code (`1023`, `4095`, or `65535`).
    #[must_use]
    pub const fn native_max_sample(self) -> u32 {
        match self {
            Self::Raw10 => RAW10_MAX_SAMPLE,
            Self::Raw12 => RAW12_MAX_SAMPLE,
            Self::Raw16 => RAW16_MAX_SAMPLE,
        }
    }

    /// Tightly packed byte width of one row of `width` samples.
    ///
    /// # Errors
    ///
    /// Returns [`DngErrorKind::InvalidInput`] if `width == 0`, violates group alignment, or overflows.
    pub fn packed_row_bytes(self, width: u32) -> Result<usize, DngError> {
        let invalid = |m: String| DngError::new(DngErrorKind::InvalidInput, m);
        if width == 0 {
            return Err(invalid("sensor RAW width must be non-zero".to_owned()));
        }
        let w = usize::try_from(width).map_err(|_| invalid("sensor width overflows".to_owned()))?;
        match self {
            Self::Raw10 if !w.is_multiple_of(4) => Err(invalid(format!(
                "RAW10 width {width} must be a multiple of 4 pixels"
            ))),
            Self::Raw10 => (w / 4)
                .checked_mul(5)
                .ok_or_else(|| invalid("RAW10 row bytes overflow".to_owned())),
            Self::Raw12 if !w.is_multiple_of(2) => Err(invalid(format!(
                "RAW12 width {width} must be a multiple of 2 pixels"
            ))),
            Self::Raw12 => (w / 2)
                .checked_mul(3)
                .ok_or_else(|| invalid("RAW12 row bytes overflow".to_owned())),
            Self::Raw16 => w
                .checked_mul(2)
                .ok_or_else(|| invalid("RAW16 row bytes overflow".to_owned())),
        }
    }
}

/// Raw sensor plane buffer descriptor.
#[derive(Debug, Clone, Copy)]
pub struct SensorPlaneInput<'a> {
    /// Raw strided plane bytes.
    pub plane_bytes: &'a [u8],
    /// Sensor pixel dimensions.
    pub size: DngSize,
    /// Byte stride between consecutive rows (`>= format.packed_row_bytes(size.width)`).
    pub row_stride: usize,
    /// Pixel bit-packing format.
    pub format: SensorRawFormat,
}

/// DNG strip compression mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DngCompressionMode {
    /// Uncompressed (`Compression = 1`) streaming write for zero-stall real-time burst capture.
    FastCaptureStaging,
    /// Lossless archival Deflate (`Compression = 8`) with horizontal `Predictor = 2`.
    #[default]
    ArchivalLossless,
}

impl DngCompressionMode {
    /// Maps integer wire code `0` to `FastCaptureStaging` and any non-zero value to `ArchivalLossless`.
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        if code == 0 {
            Self::FastCaptureStaging
        } else {
            Self::ArchivalLossless
        }
    }
}

/// Sensor black-level layout before writing DNG `BlackLevel` (`0xC61A`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SensorBlackLevels {
    /// Uniform scalar black level across all phases.
    Scalar(u16),
    /// Pre-ordered 2×2 CFA cell `[row0_col0, row0_col1, row1_col0, row1_col1]`.
    CfaQuad([f32; 4]),
    /// `[R, G_even, G_odd, B]` order remapped automatically to the sensor's [`BayerCfa`].
    RggbChannels([f32; 4]),
}

impl Default for SensorBlackLevels {
    fn default() -> Self {
        Self::Scalar(DEFAULT_BLACK_LEVEL)
    }
}

pub(crate) fn quantize_cfa_black_levels(
    cfa_ordered: [f32; 4],
    white_level: u32,
    scale: f32,
) -> [u16; 4] {
    let ceil = u16::try_from(white_level.saturating_sub(1)).unwrap_or(u16::MAX);
    let upper = f64::from(ceil);
    let sf = f64::from(scale);
    cfa_ordered.map(|v| {
        if !v.is_finite() {
            return 0;
        }
        u16::try_from(round_non_negative_f64_to_u32(
            (f64::from(v) * sf).clamp(0.0, upper),
        ))
        .unwrap_or(ceil)
    })
}

pub(crate) fn scale_cfa_black_levels_f32(
    cfa_ordered: [f32; 4],
    white_level: u32,
    scale: f32,
) -> [f32; 4] {
    let upper = f64::from(white_level.saturating_sub(1));
    let sf = f64::from(scale);
    cfa_ordered.map(|v| {
        if v.is_finite() {
            f64_to_f32((f64::from(v) * sf).clamp(0.0, upper))
        } else {
            0.0
        }
    })
}

pub(crate) fn order_rggb_black_levels_to_cfa_f32(
    rggb: [f32; 4],
    cfa: BayerCfa,
    white_level: u32,
    scale: f32,
) -> [f32; 4] {
    let [r, ge, go, b] = rggb;
    let ordered = match cfa {
        BayerCfa::Rggb => [r, ge, go, b],
        BayerCfa::Bggr => [b, ge, go, r],
        BayerCfa::Grbg => [ge, r, b, go],
        BayerCfa::Gbrg => [ge, b, r, go],
    };
    scale_cfa_black_levels_f32(ordered, white_level, scale)
}

/// Remaps `[R, G_even, G_odd, B]` black levels into the exact 2×2 [`BayerCfa`] phase order.
#[must_use]
pub fn remap_rggb_black_levels_to_cfa(
    rggb: [f32; 4],
    cfa: BayerCfa,
    white_level: u32,
    scale: f32,
) -> [u16; 4] {
    let [r, ge, go, b] = rggb;
    let ordered = match cfa {
        BayerCfa::Rggb => [r, ge, go, b],
        BayerCfa::Bggr => [b, ge, go, r],
        BayerCfa::Grbg => [ge, r, b, go],
        BayerCfa::Gbrg => [ge, b, r, go],
    };
    quantize_cfa_black_levels(ordered, white_level, scale)
}

/// Resolves `(effective_white_level, black_level_scale)` for lossless native sample storage.
#[must_use]
pub fn resolve_native_white_and_black_scale(
    format: SensorRawFormat,
    camera_white_level: Option<u32>,
) -> (u32, f32) {
    let native = format.native_max_sample();
    let Some(cam) = camera_white_level.filter(|&w| w > 0) else {
        return (native, 1.0);
    };
    if cam <= native {
        (cam, 1.0)
    } else {
        let ratio = (f64::from(native) / f64::from(cam)).clamp(0.0, 1.0);
        let scale = f64_to_f32(ratio);
        (native, scale)
    }
}

/// Computes an even-CFA-row `RowsPerStrip` targeting ~256 KiB uncompressed per strip.
#[must_use]
pub const fn optimal_cfa_rows_per_strip(width: u32, height: u32, bytes_per_sample: u32) -> u32 {
    let raw_rb = width.saturating_mul(bytes_per_sample);
    let rb = if raw_rb == 0 { 1 } else { raw_rb };
    let rounded = OPTIMAL_STRIP_TARGET_BYTES
        .div_ceil(rb)
        .div_ceil(CFA_VERTICAL_REPEAT_ROWS)
        .saturating_mul(CFA_VERTICAL_REPEAT_ROWS);
    let even = if rounded < CFA_VERTICAL_REPEAT_ROWS {
        CFA_VERTICAL_REPEAT_ROWS
    } else {
        rounded
    };
    if height > 0 && even >= height {
        height
    } else {
        even
    }
}

const RAW10_SIMD8_IN_BYTES: usize = 10;
const RAW10_SIMD8_OUT_BYTES: usize = 16;
const RAW10_SIMD16_IN_BYTES: usize = 20;
const RAW10_SIMD16_OUT_BYTES: usize = 32;
const RAW10_MSB_SHIFT: u32 = 2;
const RAW10_LSB_SHIFT: u32 = 6;
const RAW10_LSB_MASK: u16 = 0x03;
const RAW10_LSB_MUL: [u16; 8] = [64, 16, 4, 1, 64, 16, 4, 1];
const RAW10_SHUF_LO: [u8; 16] = [0, 1, 2, 3, 5, 6, 7, 8, 4, 4, 4, 4, 9, 9, 9, 9];
const RAW10_SHUF_HI: [u8; 16] = [6, 7, 8, 9, 11, 12, 13, 14, 10, 10, 10, 10, 15, 15, 15, 15];

const RAW12_SIMD8_IN_BYTES: usize = 12;
const RAW12_SIMD8_OUT_BYTES: usize = 16;
const RAW12_SIMD16_IN_BYTES: usize = 24;
const RAW12_SIMD16_OUT_BYTES: usize = 32;
const RAW12_SHIFT: u32 = 4;
const RAW12_LSB_MASK: u16 = 0x0F;
const RAW12_LSB_MUL: [u16; 8] = [16, 1, 16, 1, 16, 1, 16, 1];
const RAW12_SHUF_LO: [u8; 16] = [0, 1, 3, 4, 6, 7, 9, 10, 2, 2, 5, 5, 8, 8, 11, 11];
const RAW12_SHUF_HI: [u8; 16] = [4, 5, 7, 8, 10, 11, 13, 14, 6, 6, 9, 9, 12, 12, 15, 15];

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const PARALLEL_UNPACK_MIN_ROWS: usize = 64;

#[inline]
fn store_u16x8_le(v: u16x8, dst_le: &mut [u8]) {
    for (slot, sample) in dst_le[..16]
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip(v.to_array())
    {
        *slot = sample.to_le_bytes();
    }
}

#[inline]
fn load_u8x16_window(src: &[u8]) -> u8x16 {
    let mut buf = [0_u8; 16];
    buf.copy_from_slice(&src[..16]);
    u8x16::from(buf)
}

#[inline]
fn unpack_raw10_8_from_shuffled(shuf: u8x16) -> u16x8 {
    let msb = u16x8::from_u8x16_low(shuf) << RAW10_MSB_SHIFT;
    let lsb = ((u16x8::from_u8x16_high(shuf) * u16x8::from(RAW10_LSB_MUL)) >> RAW10_LSB_SHIFT)
        & u16x8::splat(RAW10_LSB_MASK);
    msb | lsb
}

#[inline]
fn unpack_raw12_8_from_shuffled(shuf: u8x16) -> u16x8 {
    let msb = u16x8::from_u8x16_low(shuf) << RAW12_SHIFT;
    let lsb = ((u16x8::from_u8x16_high(shuf) * u16x8::from(RAW12_LSB_MUL)) >> RAW12_SHIFT)
        & u16x8::splat(RAW12_LSB_MASK);
    msb | lsb
}

#[inline]
fn unpack_raw10_group4(p: [u8; 5]) -> [u16; 4] {
    let b4 = u16::from(p[4]);
    [
        (u16::from(p[0]) << 2) | (b4 & 0x03),
        (u16::from(p[1]) << 2) | ((b4 >> 2) & 0x03),
        (u16::from(p[2]) << 2) | ((b4 >> 4) & 0x03),
        (u16::from(p[3]) << 2) | ((b4 >> 6) & 0x03),
    ]
}

#[inline]
fn unpack_raw12_group2(p: [u8; 3]) -> [u16; 2] {
    let b2 = u16::from(p[2]);
    [
        (u16::from(p[0]) << 4) | (b2 & 0x0f),
        (u16::from(p[1]) << 4) | ((b2 >> 4) & 0x0f),
    ]
}

pub(crate) fn unpack_raw10_row_to_le(src: &[u8], dst_le: &mut [u8]) {
    let blocks16 = (src.len() / RAW10_SIMD16_IN_BYTES).min(dst_le.len() / RAW10_SIMD16_OUT_BYTES);
    let shuf_lo = u8x16::from(RAW10_SHUF_LO);
    let shuf_hi = u8x16::from(RAW10_SHUF_HI);
    for blk in 0..blocks16 {
        let s_off = blk * RAW10_SIMD16_IN_BYTES;
        let d_off = blk * RAW10_SIMD16_OUT_BYTES;
        let v_lo = load_u8x16_window(&src[s_off..]);
        let v_hi = load_u8x16_window(&src[s_off + 4..]);
        store_u16x8_le(
            unpack_raw10_8_from_shuffled(v_lo.shuffle_zeroing(shuf_lo)),
            &mut dst_le[d_off..],
        );
        store_u16x8_le(
            unpack_raw10_8_from_shuffled(v_hi.shuffle_zeroing(shuf_hi)),
            &mut dst_le[d_off + RAW10_SIMD8_OUT_BYTES..],
        );
    }
    let mut rem_src = &src[blocks16 * RAW10_SIMD16_IN_BYTES..];
    let mut rem_dst = &mut dst_le[blocks16 * RAW10_SIMD16_OUT_BYTES..];
    if rem_src.len() >= RAW10_SIMD8_IN_BYTES && rem_dst.len() >= RAW10_SIMD8_OUT_BYTES {
        let mut padded = [0_u8; 16];
        padded[..RAW10_SIMD8_IN_BYTES].copy_from_slice(&rem_src[..RAW10_SIMD8_IN_BYTES]);
        store_u16x8_le(
            unpack_raw10_8_from_shuffled(u8x16::from(padded).shuffle_zeroing(shuf_lo)),
            rem_dst,
        );
        rem_src = &rem_src[RAW10_SIMD8_IN_BYTES..];
        rem_dst = &mut rem_dst[RAW10_SIMD8_OUT_BYTES..];
    }
    for (p5, d8) in rem_src
        .as_chunks::<5>()
        .0
        .iter()
        .zip(rem_dst.as_chunks_mut::<8>().0.iter_mut())
    {
        for (slot, sample) in d8
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(unpack_raw10_group4(*p5))
        {
            *slot = sample.to_le_bytes();
        }
    }
}

pub(crate) fn unpack_raw12_row_to_le(src: &[u8], dst_le: &mut [u8]) {
    let blocks16 = (src.len() / RAW12_SIMD16_IN_BYTES).min(dst_le.len() / RAW12_SIMD16_OUT_BYTES);
    let shuf_lo = u8x16::from(RAW12_SHUF_LO);
    let shuf_hi = u8x16::from(RAW12_SHUF_HI);
    for blk in 0..blocks16 {
        let s_off = blk * RAW12_SIMD16_IN_BYTES;
        let d_off = blk * RAW12_SIMD16_OUT_BYTES;
        let v_lo = load_u8x16_window(&src[s_off..]);
        let v_hi = load_u8x16_window(&src[s_off + 8..]);
        store_u16x8_le(
            unpack_raw12_8_from_shuffled(v_lo.shuffle_zeroing(shuf_lo)),
            &mut dst_le[d_off..],
        );
        store_u16x8_le(
            unpack_raw12_8_from_shuffled(v_hi.shuffle_zeroing(shuf_hi)),
            &mut dst_le[d_off + RAW12_SIMD8_OUT_BYTES..],
        );
    }
    let mut rem_src = &src[blocks16 * RAW12_SIMD16_IN_BYTES..];
    let mut rem_dst = &mut dst_le[blocks16 * RAW12_SIMD16_OUT_BYTES..];
    if rem_src.len() >= RAW12_SIMD8_IN_BYTES && rem_dst.len() >= RAW12_SIMD8_OUT_BYTES {
        let mut padded = [0_u8; 16];
        padded[..RAW12_SIMD8_IN_BYTES].copy_from_slice(&rem_src[..RAW12_SIMD8_IN_BYTES]);
        store_u16x8_le(
            unpack_raw12_8_from_shuffled(u8x16::from(padded).shuffle_zeroing(shuf_lo)),
            rem_dst,
        );
        rem_src = &rem_src[RAW12_SIMD8_IN_BYTES..];
        rem_dst = &mut rem_dst[RAW12_SIMD8_OUT_BYTES..];
    }
    for (p3, d4) in rem_src
        .as_chunks::<3>()
        .0
        .iter()
        .zip(rem_dst.as_chunks_mut::<4>().0.iter_mut())
    {
        let [s0, s1] = unpack_raw12_group2(*p3);
        d4[0..2].copy_from_slice(&s0.to_le_bytes());
        d4[2..4].copy_from_slice(&s1.to_le_bytes());
    }
}

/// Packs 10-bit samples (`0..=1023`, length a multiple of 4) into MIPI CSI-2 `RAW10` bytes.
#[must_use]
pub fn pack_raw10_samples(samples: &[u16]) -> Vec<u8> {
    let chunks = samples.as_chunks::<4>().0;
    let mut out = Vec::with_capacity(chunks.len() * 5);
    for &[s0, s1, s2, s3] in chunks {
        let [c0, c1, c2, c3] = [s0 & 0x3ff, s1 & 0x3ff, s2 & 0x3ff, s3 & 0x3ff];
        let lsbs =
            ((c0 & 3) | ((c1 & 3) << 2) | ((c2 & 3) << 4) | ((c3 & 3) << 6)).to_le_bytes()[0];
        out.extend_from_slice(&[
            (c0 >> 2).to_le_bytes()[0],
            (c1 >> 2).to_le_bytes()[0],
            (c2 >> 2).to_le_bytes()[0],
            (c3 >> 2).to_le_bytes()[0],
            lsbs,
        ]);
    }
    out
}

/// Packs 12-bit samples (`0..=4095`, length a multiple of 2) into MIPI CSI-2 `RAW12` bytes.
#[must_use]
pub fn pack_raw12_samples(samples: &[u16]) -> Vec<u8> {
    let chunks = samples.as_chunks::<2>().0;
    let mut out = Vec::with_capacity(chunks.len() * 3);
    for &[s0, s1] in chunks {
        let [c0, c1] = [s0 & 0xfff, s1 & 0xfff];
        out.extend_from_slice(&[
            (c0 >> 4).to_le_bytes()[0],
            (c1 >> 4).to_le_bytes()[0],
            ((c0 & 0x0f) | ((c1 & 0x0f) << 4)).to_le_bytes()[0],
        ]);
    }
    out
}

/// Unpacks a strided `RAW10`, `RAW12`, or `RAW16` plane into tightly packed 16-bit LE bytes.
///
/// # Errors
///
/// Returns [`DngErrorKind::InvalidInput`] if dimensions, stride, or plane byte length are invalid.
pub fn unpack_sensor_raw_to_le_bytes(
    plane_bytes: &[u8],
    size: DngSize,
    row_stride: usize,
    format: SensorRawFormat,
) -> Result<Vec<u8>, DngError> {
    let invalid = |m: String| DngError::new(DngErrorKind::InvalidInput, m);
    if size.is_empty() {
        return Err(invalid(format!(
            "sensor RAW dimensions {size:?} must be non-empty"
        )));
    }
    let packed_rb = format.packed_row_bytes(size.width)?;
    if row_stride < packed_rb {
        return Err(invalid(format!(
            "sensor RAW row_stride ({row_stride}) < packed row bytes ({packed_rb})"
        )));
    }
    let (w, h) = (size.width as usize, size.height as usize);
    let needed = h
        .saturating_sub(1)
        .checked_mul(row_stride)
        .and_then(|o| o.checked_add(packed_rb))
        .ok_or_else(|| invalid("sensor plane stride*height overflows".to_owned()))?;
    if plane_bytes.len() < needed {
        return Err(invalid(format!(
            "sensor plane buffer ({} bytes) shorter than required {needed} bytes",
            plane_bytes.len()
        )));
    }
    let dst_rb = w
        .checked_mul(2)
        .ok_or_else(|| invalid("unpacked row overflows".to_owned()))?;
    let mut out = vec![
        0_u8;
        dst_rb
            .checked_mul(h)
            .ok_or_else(|| invalid("unpacked frame overflows".to_owned()))?
    ];
    let unpack_row = |(row, dst_row): (usize, &mut [u8])| {
        let src_row = &plane_bytes[row * row_stride..row * row_stride + packed_rb];
        match format {
            SensorRawFormat::Raw10 => unpack_raw10_row_to_le(src_row, dst_row),
            SensorRawFormat::Raw12 => unpack_raw12_row_to_le(src_row, dst_row),
            SensorRawFormat::Raw16 => dst_row.copy_from_slice(src_row),
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if h >= PARALLEL_UNPACK_MIN_ROWS {
        use rayon::prelude::*;
        out.par_chunks_exact_mut(dst_rb)
            .enumerate()
            .for_each(unpack_row);
        return Ok(out);
    }
    out.chunks_exact_mut(dst_rb)
        .enumerate()
        .for_each(unpack_row);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scalar_unpack_raw10_row_to_le(src: &[u8], dst_le: &mut [u8]) {
        for (p5, d8) in src
            .as_chunks::<5>()
            .0
            .iter()
            .zip(dst_le.as_chunks_mut::<8>().0.iter_mut())
        {
            for (slot, sample) in d8
                .as_chunks_mut::<2>()
                .0
                .iter_mut()
                .zip(unpack_raw10_group4(*p5))
            {
                *slot = sample.to_le_bytes();
            }
        }
    }

    fn scalar_unpack_raw12_row_to_le(src: &[u8], dst_le: &mut [u8]) {
        for (p3, d4) in src
            .as_chunks::<3>()
            .0
            .iter()
            .zip(dst_le.as_chunks_mut::<4>().0.iter_mut())
        {
            let [s0, s1] = unpack_raw12_group2(*p3);
            d4[0..2].copy_from_slice(&s0.to_le_bytes());
            d4[2..4].copy_from_slice(&s1.to_le_bytes());
        }
    }

    #[test]
    fn raw10_and_raw12_simd_unpack_bit_exact_across_edge_widths_and_all_bit_patterns() {
        const EDGE_WIDTHS: [usize; 12] = [1, 3, 4, 5, 7, 8, 15, 16, 17, 31, 33, 64];

        for &w in &EDGE_WIDTHS {
            for extra_src_group in [false, true] {
                let raw10_groups = if extra_src_group {
                    w.div_ceil(4)
                } else {
                    w / 4
                };
                let src10: Vec<u8> = (0..raw10_groups * 5)
                    .map(|i| u8::try_from((i * 73 + 0x5B) & 0xFF).unwrap_or(0))
                    .collect();
                let mut got10 = vec![0xCC_u8; w * 2];
                let mut exp10 = vec![0xCC_u8; w * 2];
                unpack_raw10_row_to_le(&src10, &mut got10);
                scalar_unpack_raw10_row_to_le(&src10, &mut exp10);
                assert_eq!(got10, exp10, "RAW10 mismatch w={w} extra={extra_src_group}");

                let raw12_groups = if extra_src_group {
                    w.div_ceil(2)
                } else {
                    w / 2
                };
                let src12: Vec<u8> = (0..raw12_groups * 3)
                    .map(|i| u8::try_from((i * 109 + 0x3D) & 0xFF).unwrap_or(0))
                    .collect();
                let mut got12 = vec![0xCC_u8; w * 2];
                let mut exp12 = vec![0xCC_u8; w * 2];
                unpack_raw12_row_to_le(&src12, &mut got12);
                scalar_unpack_raw12_row_to_le(&src12, &mut exp12);
                assert_eq!(got12, exp12, "RAW12 mismatch w={w} extra={extra_src_group}");
            }
        }

        // Exhaustive bit-pattern coverage: all 1024 10-bit values across all 4 RAW10 lane phases.
        for phase in 0..4_usize {
            let mut samples10 = vec![0_u16; 1_024 + 4];
            for code in 0_u16..=1_023 {
                samples10[usize::from(code) + phase] = code;
            }
            let packed = pack_raw10_samples(&samples10);
            let mut got = vec![0_u8; samples10.len() * 2];
            unpack_raw10_row_to_le(&packed, &mut got);
            let unpacked: Vec<u16> = got
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_le_bytes(*b))
                .collect();
            assert_eq!(unpacked, samples10, "RAW10 exhaustive phase={phase}");
        }

        // Exhaustive bit-pattern coverage: all 4096 12-bit values across both RAW12 lane phases.
        for phase in 0..2_usize {
            let mut samples12 = vec![0_u16; 4_096 + 2];
            for code in 0_u16..=4_095 {
                samples12[usize::from(code) + phase] = code;
            }
            let packed = pack_raw12_samples(&samples12);
            let mut got = vec![0_u8; samples12.len() * 2];
            unpack_raw12_row_to_le(&packed, &mut got);
            let unpacked: Vec<u16> = got
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_le_bytes(*b))
                .collect();
            assert_eq!(unpacked, samples12, "RAW12 exhaustive phase={phase}");
        }

        // Multi-row parallel strided plane unpack (>= 64 rows).
        let (w, h) = (32_u32, 72_u32);
        let plane10_samples: Vec<u16> = (0..(w * h) as usize)
            .map(|i| u16::try_from((i * 19 + 5) & 0x3FF).unwrap_or(0))
            .collect();
        let packed_tight = pack_raw10_samples(&plane10_samples);
        let packed_rb = SensorRawFormat::Raw10.packed_row_bytes(w).unwrap();
        let stride = packed_rb + 7;
        let mut strided = vec![0x5A_u8; stride * (h as usize)];
        for r in 0..(h as usize) {
            strided[r * stride..r * stride + packed_rb]
                .copy_from_slice(&packed_tight[r * packed_rb..(r + 1) * packed_rb]);
        }
        let unpacked_bytes = unpack_sensor_raw_to_le_bytes(
            &strided,
            DngSize {
                width: w,
                height: h,
            },
            stride,
            SensorRawFormat::Raw10,
        )
        .unwrap();
        let unpacked_u16: Vec<u16> = unpacked_bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b))
            .collect();
        assert_eq!(unpacked_u16, plane10_samples);
    }
}
