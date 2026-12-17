//! Pure-Rust HDR floating-point image I/O: Portable `FloatMap` (`.pfm`, `PF` RGB and `Pf`
//! grayscale, little- and big-endian, Netpbm bottom-to-top scanlines) and Radiance RGBE (`.hdr`,
//! `#?RADIANCE` / `#?RGBE`, `FORMAT=32-bit_rle_rgbe`, adaptive RLE and uncompressed scanlines,
//! Ward shared-exponent encode/decode with `wide::f32x8` SIMD row conversion).

#![forbid(unsafe_code)]

use std::sync::OnceLock;

#[cfg(feature = "icc")]
use wide::f32x8;

use crate::types::PhotoEncodeError;

/// Maximum width or height accepted by `.pfm` and `.hdr` codecs (`65,535` px).
pub const MAX_FLOAT_IMAGE_DIMENSION: u32 = u16::MAX as u32;
/// Maximum total pixel count accepted by `.pfm` and `.hdr` decoders (`64` megapixels).
pub const MAX_FLOAT_IMAGE_PIXELS: usize = 64 * 1024 * 1024;
/// Maximum ASCII header byte budget accepted by `.pfm` and `.hdr` parsers (`16` KiB).
pub const MAX_FLOAT_HEADER_BYTES: usize = 16 * 1024;

/// Minimum scanline width for Radiance adaptive RLE encoding (`8` px per Ward spec).
pub const RGBE_MIN_RLE_WIDTH: usize = 8;
/// Maximum scanline width for Radiance adaptive RLE encoding (`32,767` px per 15-bit RLE header).
pub const RGBE_MAX_RLE_WIDTH: usize = 32_767;

const PFM_RGB_MAGIC: &[u8] = b"PF";
const PFM_GRAY_MAGIC: &[u8] = b"Pf";
const PFM_BYTES_PER_SAMPLE: usize = 4;
const PFM_RGB_CHANNELS: usize = 3;
const PFM_GRAY_CHANNELS: usize = 1;

const HDR_MAGIC_RADIANCE: &[u8] = b"#?RADIANCE";
const HDR_MAGIC_RGBE: &[u8] = b"#?RGBE";
const HDR_FORMAT_PREFIX: &str = "FORMAT=";
const HDR_FORMAT_RGBE: &str = "32-bit_rle_rgbe";
const HDR_EXPOSURE_PREFIX: &str = "EXPOSURE=";

const RGBE_EXP_BIAS: i32 = 128;
const RGBE_DECODE_EXP_OFFSET: i32 = 136;
const RGBE_EXP_LUT_LEN: usize = 256;
const RGBE_MIN_VALUE: f32 = 1.0e-32;
const RGBE_MAX_EXP: i32 = 127;
const RGBE_HALF_MANTISSA_SCALE: f32 = 128.0;
const RGBE_RLE_MARKER: u8 = 2;
const RGBE_RLE_RUN_THRESHOLD: u8 = 128;
const RGBE_RLE_MIN_RUN: usize = 4;
const RGBE_RLE_MAX_RUN: usize = 127;
const RGBE_RLE_MAX_LITERAL: usize = 128;
const RGBE_OLD_RLE_MARKER: u8 = 1;
const RGBE_OLD_RLE_MAX_SHIFT: u32 = 24;
const F32_EXP_SHIFT: u32 = 23;
const F32_EXP_MASK: u32 = 0xFF;
const F32_EXP_BIAS: i32 = 127;
const F32_FREXP_BIAS: i32 = 126;
const U8_MAX_F32: f32 = 255.0;
#[cfg(feature = "icc")]
const SIMD_LANES: usize = 8;

/// Byte order of IEEE-754 `f32` samples in a Portable `FloatMap` (`.pfm`) file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PfmEndianness {
    /// Little-endian samples (negative scale factor, `-1.0`).
    #[default]
    Little,
    /// Big-endian samples (positive scale factor, `1.0`).
    Big,
}

/// Channel layout declared by a Portable `FloatMap` (`.pfm`) magic header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PfmColorType {
    /// 3-channel RGB (`PF`).
    Rgb,
    /// 1-channel grayscale (`Pf`, expanded to `[v, v, v]` in `pixels`).
    Grayscale,
}

/// Decoded Portable `FloatMap` (`.pfm`) image in top-to-bottom row-major linear float `[R, G, B]`.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedPfmImage {
    /// Image width in pixels (`>= 1`).
    pub width: u32,
    /// Image height in pixels (`>= 1`).
    pub height: u32,
    /// Declared channel format (`PF` RGB or `Pf` grayscale).
    pub color_type: PfmColorType,
    /// Byte order declared by the sign of the header scale factor.
    pub endianness: PfmEndianness,
    /// Positive scale factor magnitude (`|scale|`) from the header.
    pub scale: f32,
    /// Row-major top-to-bottom `[R, G, B]` finite float triples (grayscale replicated to `[v, v, v]`).
    pub pixels: Vec<[f32; 3]>,
}

/// Decoded Radiance RGBE (`.hdr`) image in top-to-bottom row-major linear radiance `[R, G, B]`.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedRadianceHdr {
    /// Image width in pixels (`>= 1`).
    pub width: u32,
    /// Image height in pixels (`>= 1`).
    pub height: u32,
    /// Cumulative `EXPOSURE` multiplier declared in the header (`1.0` when absent).
    pub exposure: f32,
    /// Row-major top-to-bottom linear radiance `[R, G, B]` float triples (already divided by `exposure`).
    pub pixels: Vec<[f32; 3]>,
}

#[inline]
fn sanitize_finite(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

#[inline]
fn sanitize_non_negative(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

fn validate_float_dims(
    width: u32,
    height: u32,
    actual_pixels: usize,
    make_err: fn(String) -> PhotoEncodeError,
) -> Result<(usize, usize), PhotoEncodeError> {
    if width == 0 || height == 0 {
        return Err(make_err(format!(
            "float image dimensions must be positive, got {width}x{height}"
        )));
    }
    if width > MAX_FLOAT_IMAGE_DIMENSION || height > MAX_FLOAT_IMAGE_DIMENSION {
        return Err(PhotoEncodeError::DimensionsTooLarge { width, height });
    }
    let px = (width as usize)
        .checked_mul(height as usize)
        .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?;
    if px != actual_pixels {
        return Err(PhotoEncodeError::BufferMismatch {
            width,
            height,
            expected: px,
            actual: actual_pixels,
        });
    }
    Ok((width as usize, height as usize))
}

/// Encodes row-major top-to-bottom `[R, G, B]` floats as a little-endian `PF` Portable `FloatMap`
/// (`.pfm`, Netpbm bottom-to-top scanlines). Non-finite values are sanitized to `0.0`; finite
/// negative and unbounded HDR (`> 1.0`) values are preserved bit-for-bit.
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] when dimensions are zero/oversized or `pixels.len() != width * height`.
pub fn encode_pfm_rgb(
    pixels: &[[f32; 3]],
    width: u32,
    height: u32,
) -> Result<Vec<u8>, PhotoEncodeError> {
    encode_pfm_rgb_with_endianness(pixels, width, height, PfmEndianness::Little)
}

/// Encodes row-major top-to-bottom `[R, G, B]` floats as a `PF` Portable `FloatMap` (`.pfm`) using
/// the requested [`PfmEndianness`] (`-1.0` for little-endian, `1.0` for big-endian).
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] when dimensions are zero/oversized or `pixels.len() != width * height`.
pub fn encode_pfm_rgb_with_endianness(
    pixels: &[[f32; 3]],
    width: u32,
    height: u32,
    endianness: PfmEndianness,
) -> Result<Vec<u8>, PhotoEncodeError> {
    let (w, h) = validate_float_dims(width, height, pixels.len(), PhotoEncodeError::Pfm)?;
    let scale_str = match endianness {
        PfmEndianness::Little => "-1.0",
        PfmEndianness::Big => "1.0",
    };
    let header = format!("PF\n{width} {height}\n{scale_str}\n");
    let data_bytes = w
        .checked_mul(h)
        .and_then(|px| px.checked_mul(PFM_RGB_CHANNELS * PFM_BYTES_PER_SAMPLE))
        .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?;
    let mut out = Vec::with_capacity(header.len() + data_bytes);
    out.extend_from_slice(header.as_bytes());
    // Netpbm PFM stores scanlines bottom-to-top.
    for y in (0..h).rev() {
        let row = &pixels[y * w..(y + 1) * w];
        for &[r, g, b] in row {
            for ch in [sanitize_finite(r), sanitize_finite(g), sanitize_finite(b)] {
                let bytes = match endianness {
                    PfmEndianness::Little => ch.to_le_bytes(),
                    PfmEndianness::Big => ch.to_be_bytes(),
                };
                out.extend_from_slice(&bytes);
            }
        }
    }
    Ok(out)
}

/// Encodes row-major top-to-bottom single-channel floats as a `Pf` grayscale Portable `FloatMap`
/// (`.pfm`) using the requested [`PfmEndianness`].
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] when dimensions are zero/oversized or `samples.len() != width * height`.
pub fn encode_pfm_grayscale(
    samples: &[f32],
    width: u32,
    height: u32,
    endianness: PfmEndianness,
) -> Result<Vec<u8>, PhotoEncodeError> {
    let (w, h) = validate_float_dims(width, height, samples.len(), PhotoEncodeError::Pfm)?;
    let scale_str = match endianness {
        PfmEndianness::Little => "-1.0",
        PfmEndianness::Big => "1.0",
    };
    let header = format!("Pf\n{width} {height}\n{scale_str}\n");
    let data_bytes = w
        .checked_mul(h)
        .and_then(|px| px.checked_mul(PFM_GRAY_CHANNELS * PFM_BYTES_PER_SAMPLE))
        .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?;
    let mut out = Vec::with_capacity(header.len() + data_bytes);
    out.extend_from_slice(header.as_bytes());
    for y in (0..h).rev() {
        let row = &samples[y * w..(y + 1) * w];
        for &v in row {
            let clean = sanitize_finite(v);
            let bytes = match endianness {
                PfmEndianness::Little => clean.to_le_bytes(),
                PfmEndianness::Big => clean.to_be_bytes(),
            };
            out.extend_from_slice(&bytes);
        }
    }
    Ok(out)
}

fn next_pfm_header_line<'a>(
    bytes: &'a [u8],
    cursor: &mut usize,
) -> Result<&'a str, PhotoEncodeError> {
    let limit = bytes.len().min(MAX_FLOAT_HEADER_BYTES);
    loop {
        if *cursor >= limit {
            return Err(PhotoEncodeError::Pfm(
                "truncated or oversized PFM header".to_owned(),
            ));
        }
        let start = *cursor;
        let rel_nl = bytes[start..limit]
            .iter()
            .position(|&b| b == b'\n')
            .ok_or_else(|| PhotoEncodeError::Pfm("unterminated PFM header line".to_owned()))?;
        let end = start + rel_nl;
        *cursor = end + 1;
        let line_bytes = bytes[start..end]
            .strip_suffix(b"\r")
            .unwrap_or(&bytes[start..end]);
        let line = std::str::from_utf8(line_bytes)
            .map_err(|_| PhotoEncodeError::Pfm("non-UTF-8 PFM header".to_owned()))?
            .trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        return Ok(line);
    }
}

fn unpack_pfm_raster(
    payload: &[u8],
    width: usize,
    height: usize,
    color_type: PfmColorType,
    endianness: PfmEndianness,
) -> Vec<[f32; 3]> {
    let read_f32 = |chunk: [u8; 4]| -> f32 {
        let v = match endianness {
            PfmEndianness::Little => f32::from_le_bytes(chunk),
            PfmEndianness::Big => f32::from_be_bytes(chunk),
        };
        sanitize_finite(v)
    };
    let channels = match color_type {
        PfmColorType::Rgb => PFM_RGB_CHANNELS,
        PfmColorType::Grayscale => PFM_GRAY_CHANNELS,
    };
    let mut pixels = vec![[0.0_f32; 3]; width * height];
    let row_bytes = width * channels * PFM_BYTES_PER_SAMPLE;
    for src_row in 0..height {
        // Netpbm PFM row 0 is the bottom row; flip back to top-to-bottom.
        let dst_row = height - 1 - src_row;
        let src_slice = &payload[src_row * row_bytes..(src_row + 1) * row_bytes];
        let dst_slice = &mut pixels[dst_row * width..(dst_row + 1) * width];
        match color_type {
            PfmColorType::Rgb => {
                for (dst, raw) in dst_slice.iter_mut().zip(src_slice.as_chunks::<12>().0) {
                    *dst = [
                        read_f32([raw[0], raw[1], raw[2], raw[3]]),
                        read_f32([raw[4], raw[5], raw[6], raw[7]]),
                        read_f32([raw[8], raw[9], raw[10], raw[11]]),
                    ];
                }
            }
            PfmColorType::Grayscale => {
                for (dst, &raw) in dst_slice.iter_mut().zip(src_slice.as_chunks::<4>().0) {
                    let v = read_f32(raw);
                    *dst = [v, v, v];
                }
            }
        }
    }
    pixels
}

/// Decodes a Portable `FloatMap` (`.pfm`, `PF` RGB or `Pf` grayscale, little- or big-endian) into
/// top-to-bottom row-major linear `[R, G, B]` floats.
///
/// # Errors
///
/// Returns [`PhotoEncodeError::Pfm`] on invalid magic, malformed dimensions/scale, dimension
/// overflow above [`MAX_FLOAT_IMAGE_PIXELS`], or truncated raster payload.
pub fn decode_pfm(bytes: &[u8]) -> Result<DecodedPfmImage, PhotoEncodeError> {
    let mut cursor = 0_usize;
    let magic_line = next_pfm_header_line(bytes, &mut cursor)?;
    let color_type = if magic_line.as_bytes() == PFM_RGB_MAGIC {
        PfmColorType::Rgb
    } else if magic_line.as_bytes() == PFM_GRAY_MAGIC {
        PfmColorType::Grayscale
    } else {
        return Err(PhotoEncodeError::Pfm(format!(
            "invalid PFM magic `{magic_line}` (expected PF or Pf)"
        )));
    };
    let dims_line = next_pfm_header_line(bytes, &mut cursor)?;
    let mut dim_parts = dims_line.split_whitespace();
    let width: u32 = dim_parts
        .next()
        .ok_or_else(|| PhotoEncodeError::Pfm("missing PFM width".to_owned()))?
        .parse()
        .map_err(|_| PhotoEncodeError::Pfm("invalid PFM width".to_owned()))?;
    let height: u32 = dim_parts
        .next()
        .ok_or_else(|| PhotoEncodeError::Pfm("missing PFM height".to_owned()))?
        .parse()
        .map_err(|_| PhotoEncodeError::Pfm("invalid PFM height".to_owned()))?;
    if dim_parts.next().is_some() {
        return Err(PhotoEncodeError::Pfm(
            "unexpected trailing token in PFM dimensions line".to_owned(),
        ));
    }
    if width == 0 || height == 0 {
        return Err(PhotoEncodeError::Pfm(format!(
            "PFM dimensions must be positive, got {width}x{height}"
        )));
    }
    if width > MAX_FLOAT_IMAGE_DIMENSION || height > MAX_FLOAT_IMAGE_DIMENSION {
        return Err(PhotoEncodeError::DimensionsTooLarge { width, height });
    }
    let px_count = (width as usize)
        .checked_mul(height as usize)
        .filter(|&n| n <= MAX_FLOAT_IMAGE_PIXELS)
        .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?;

    let scale_line = next_pfm_header_line(bytes, &mut cursor)?;
    let raw_scale: f32 = scale_line
        .parse()
        .map_err(|_| PhotoEncodeError::Pfm(format!("invalid PFM scale `{scale_line}`")))?;
    if !raw_scale.is_finite() || raw_scale == 0.0 {
        return Err(PhotoEncodeError::Pfm(format!(
            "PFM scale must be finite and non-zero, got {raw_scale}"
        )));
    }
    let endianness = if raw_scale < 0.0 {
        PfmEndianness::Little
    } else {
        PfmEndianness::Big
    };
    let channels = match color_type {
        PfmColorType::Rgb => PFM_RGB_CHANNELS,
        PfmColorType::Grayscale => PFM_GRAY_CHANNELS,
    };
    let expected_bytes = px_count
        .checked_mul(channels * PFM_BYTES_PER_SAMPLE)
        .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?;
    let payload = bytes
        .get(cursor..cursor.saturating_add(expected_bytes))
        .filter(|s| s.len() == expected_bytes)
        .ok_or_else(|| {
            PhotoEncodeError::Pfm(format!(
                "truncated PFM raster payload: need {expected_bytes} bytes, got {}",
                bytes.len().saturating_sub(cursor)
            ))
        })?;

    let pixels = unpack_pfm_raster(
        payload,
        width as usize,
        height as usize,
        color_type,
        endianness,
    );
    Ok(DecodedPfmImage {
        width,
        height,
        color_type,
        endianness,
        scale: raw_scale.abs(),
        pixels,
    })
}

fn rgbe_exp_scale_lut() -> &'static [f32; RGBE_EXP_LUT_LEN] {
    static LUT: OnceLock<[f32; RGBE_EXP_LUT_LEN]> = OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|e| {
            if e == 0 {
                0.0
            } else {
                let exp = i32::try_from(e).unwrap_or(0) - RGBE_DECODE_EXP_OFFSET;
                2.0_f32.powi(exp)
            }
        })
    })
}

/// Encodes one linear `[R, G, B]` pixel into Greg Ward's 4-byte shared-exponent Radiance RGBE.
/// Negative and non-finite channels clamp to `0.0`.
#[inline]
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    reason = "IEEE-754 biased exponent fits i32; scaled RGB mantissas and biased E fit u8"
)]
pub fn rgbe_encode_pixel_scalar(rgb: [f32; 3]) -> [u8; 4] {
    let r = sanitize_non_negative(rgb[0]);
    let g = sanitize_non_negative(rgb[1]);
    let b = sanitize_non_negative(rgb[2]);
    let max_c = r.max(g).max(b);
    if max_c < RGBE_MIN_VALUE {
        return [0, 0, 0, 0];
    }
    let biased_exp = ((max_c.to_bits() >> F32_EXP_SHIFT) & F32_EXP_MASK) as i32;
    let exp = biased_exp - F32_FREXP_BIAS;
    if exp > RGBE_MAX_EXP {
        return [u8::MAX, u8::MAX, u8::MAX, u8::MAX];
    }
    // `2^(1 - exp)` has biased exponent `128 - exp` in `1..=233` (always normal `f32`), mapping
    // `max_c` into `[1.0, 2.0)` so multiplying by `128.0` yields `[128.0, 256.0)` with zero overflow.
    let pow2_half = f32::from_bits(((F32_EXP_BIAS + 1 - exp) as u32) << F32_EXP_SHIFT);
    let to_byte = |v: f32| -> u8 {
        ((v * pow2_half) * RGBE_HALF_MANTISSA_SCALE)
            .round()
            .clamp(0.0, U8_MAX_F32) as u8
    };
    let e_byte = (exp + RGBE_EXP_BIAS) as u8;
    [to_byte(r), to_byte(g), to_byte(b), e_byte]
}

/// Decodes one Greg Ward 4-byte shared-exponent Radiance RGBE quad into linear `[R, G, B]`.
#[inline]
#[must_use]
pub fn rgbe_decode_pixel_scalar(rgbe: [u8; 4]) -> [f32; 3] {
    if rgbe[3] == 0 {
        return [0.0; 3];
    }
    let scale = rgbe_exp_scale_lut()[usize::from(rgbe[3])];
    [
        f32::from(rgbe[0]) * scale,
        f32::from(rgbe[1]) * scale,
        f32::from(rgbe[2]) * scale,
    ]
}

/// Encodes a row of linear `[R, G, B]` pixels to Ward RGBE quads using `wide::f32x8` SIMD
/// (bit-identical to [`rgbe_encode_pixel_scalar`]).
pub fn rgbe_encode_row_simd(src: &[[f32; 3]], dst: &mut [[u8; 4]]) {
    let len = src.len().min(dst.len());
    #[cfg(feature = "icc")]
    {
        let (sb, sr) = src[..len].as_chunks::<SIMD_LANES>();
        let (db, dr) = dst[..len].as_chunks_mut::<SIMD_LANES>();
        let half_scale = f32x8::splat(RGBE_HALF_MANTISSA_SCALE);
        let max_u8 = f32x8::splat(U8_MAX_F32);
        for (d_blk, s_blk) in db.iter_mut().zip(sb) {
            let rv = f32x8::from(s_blk.map(|p| sanitize_non_negative(p[0])));
            let gv = f32x8::from(s_blk.map(|p| sanitize_non_negative(p[1])));
            let bv = f32x8::from(s_blk.map(|p| sanitize_non_negative(p[2])));
            let max_arr = rv.max(gv).max(bv).to_array();
            let mut pow2_arr = [0.0_f32; SIMD_LANES];
            let mut e_arr = [0_u8; SIMD_LANES];
            let mut overflow_mask = [false; SIMD_LANES];
            for l in 0..SIMD_LANES {
                let mc = max_arr[l];
                if mc >= RGBE_MIN_VALUE {
                    #[expect(
                        clippy::cast_possible_wrap,
                        reason = "8-bit IEEE-754 biased exponent fits i32"
                    )]
                    let biased = ((mc.to_bits() >> F32_EXP_SHIFT) & F32_EXP_MASK) as i32;
                    let exp = biased - F32_FREXP_BIAS;
                    if exp > RGBE_MAX_EXP {
                        overflow_mask[l] = true;
                        e_arr[l] = u8::MAX;
                    } else {
                        #[expect(
                            clippy::cast_sign_loss,
                            clippy::cast_possible_truncation,
                            reason = "128 - exp in 1..=233 and exp + 128 in 1..=255"
                        )]
                        {
                            pow2_arr[l] =
                                f32::from_bits(((F32_EXP_BIAS + 1 - exp) as u32) << F32_EXP_SHIFT);
                            e_arr[l] = (exp + RGBE_EXP_BIAS) as u8;
                        }
                    }
                }
            }
            let p2 = f32x8::from(pow2_arr);
            let rs = ((rv * p2) * half_scale)
                .round()
                .max(f32x8::ZERO)
                .min(max_u8)
                .to_array();
            let gs = ((gv * p2) * half_scale)
                .round()
                .max(f32x8::ZERO)
                .min(max_u8)
                .to_array();
            let bs = ((bv * p2) * half_scale)
                .round()
                .max(f32x8::ZERO)
                .min(max_u8)
                .to_array();
            for l in 0..SIMD_LANES {
                if overflow_mask[l] {
                    d_blk[l] = [u8::MAX; 4];
                } else if e_arr[l] == 0 {
                    d_blk[l] = [0; 4];
                } else {
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "rounded and clamped [0.0, 255.0] f32 fits in u8"
                    )]
                    {
                        d_blk[l] = [rs[l] as u8, gs[l] as u8, bs[l] as u8, e_arr[l]];
                    }
                }
            }
        }
        for (d, &s) in dr.iter_mut().zip(sr) {
            *d = rgbe_encode_pixel_scalar(s);
        }
    }
    #[cfg(not(feature = "icc"))]
    for (d, &s) in dst[..len].iter_mut().zip(&src[..len]) {
        *d = rgbe_encode_pixel_scalar(s);
    }
}

/// Decodes a row of Ward RGBE quads to linear `[R, G, B]` floats using `wide::f32x8` SIMD
/// (bit-identical to [`rgbe_decode_pixel_scalar`]).
pub fn rgbe_decode_row_simd(src: &[[u8; 4]], dst: &mut [[f32; 3]]) {
    let len = src.len().min(dst.len());
    #[cfg(feature = "icc")]
    {
        let lut = rgbe_exp_scale_lut();
        let (sb, sr) = src[..len].as_chunks::<SIMD_LANES>();
        let (db, dr) = dst[..len].as_chunks_mut::<SIMD_LANES>();
        for (d_blk, s_blk) in db.iter_mut().zip(sb) {
            let scale = f32x8::from(s_blk.map(|p| lut[usize::from(p[3])]));
            let r = (f32x8::from(s_blk.map(|p| f32::from(p[0]))) * scale).to_array();
            let g = (f32x8::from(s_blk.map(|p| f32::from(p[1]))) * scale).to_array();
            let b = (f32x8::from(s_blk.map(|p| f32::from(p[2]))) * scale).to_array();
            *d_blk = std::array::from_fn(|l| [r[l], g[l], b[l]]);
        }
        for (d, &s) in dr.iter_mut().zip(sr) {
            *d = rgbe_decode_pixel_scalar(s);
        }
    }
    #[cfg(not(feature = "icc"))]
    for (d, &s) in dst[..len].iter_mut().zip(&src[..len]) {
        *d = rgbe_decode_pixel_scalar(s);
    }
}

fn encode_rgbe_rle_channel(channel: &[u8], out: &mut Vec<u8>) {
    let len = channel.len();
    let mut cur = 0_usize;
    while cur < len {
        // Measure run of identical bytes starting at `cur`.
        let mut run_len = 1_usize;
        while cur + run_len < len
            && run_len < RGBE_RLE_MAX_RUN
            && channel[cur + run_len] == channel[cur]
        {
            run_len += 1;
        }
        if run_len >= RGBE_RLE_MIN_RUN {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "run_len <= 127 so 128 + run_len <= 255 fits u8"
            )]
            out.push(RGBE_RLE_RUN_THRESHOLD + (run_len as u8));
            out.push(channel[cur]);
            cur += run_len;
            continue;
        }
        // Accumulate non-run literal segment until next >=4-byte run or max literal length 128.
        let lit_start = cur;
        cur += 1;
        while cur < len && cur - lit_start < RGBE_RLE_MAX_LITERAL {
            let mut next_run = 1_usize;
            while cur + next_run < len
                && next_run < RGBE_RLE_MIN_RUN
                && channel[cur + next_run] == channel[cur]
            {
                next_run += 1;
            }
            if next_run >= RGBE_RLE_MIN_RUN {
                break;
            }
            cur += 1;
        }
        let lit_len = cur - lit_start;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "lit_len in 1..=128 fits u8"
        )]
        out.push(lit_len as u8);
        out.extend_from_slice(&channel[lit_start..cur]);
    }
}

/// Encodes row-major top-to-bottom linear `[R, G, B]` radiance into Radiance RGBE (`.hdr`) with
/// `#?RADIANCE` header, `FORMAT=32-bit_rle_rgbe`, and adaptive Ward RLE scanlines (falling back
/// to uncompressed scanlines when `width < 8` or `width > 32767` per spec).
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] when dimensions are zero/oversized or `pixels.len() != width * height`.
pub fn encode_radiance_hdr(
    pixels: &[[f32; 3]],
    width: u32,
    height: u32,
) -> Result<Vec<u8>, PhotoEncodeError> {
    let (w, h) = validate_float_dims(width, height, pixels.len(), PhotoEncodeError::Hdr)?;
    let header = format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y {height} +X {width}\n");
    let use_rle = (RGBE_MIN_RLE_WIDTH..=RGBE_MAX_RLE_WIDTH).contains(&w);
    let mut out = Vec::with_capacity(header.len() + w * h * 4);
    out.extend_from_slice(header.as_bytes());

    let mut rgbe_row = vec![[0_u8; 4]; w];
    let mut planes = if use_rle {
        [vec![0_u8; w], vec![0_u8; w], vec![0_u8; w], vec![0_u8; w]]
    } else {
        [Vec::new(), Vec::new(), Vec::new(), Vec::new()]
    };
    for y in 0..h {
        rgbe_encode_row_simd(&pixels[y * w..(y + 1) * w], &mut rgbe_row);
        if use_rle {
            let w_u16 = u16::try_from(w)
                .map_err(|_| PhotoEncodeError::Hdr("RLE scanline width overflow".to_owned()))?;
            let [hi, lo] = w_u16.to_be_bytes();
            out.extend_from_slice(&[RGBE_RLE_MARKER, RGBE_RLE_MARKER, hi, lo]);
            for (x, &[r, g, b, e]) in rgbe_row.iter().enumerate() {
                planes[0][x] = r;
                planes[1][x] = g;
                planes[2][x] = b;
                planes[3][x] = e;
            }
            for plane in &planes {
                encode_rgbe_rle_channel(plane, &mut out);
            }
        } else {
            for quad in &rgbe_row {
                out.extend_from_slice(quad);
            }
        }
    }
    Ok(out)
}

struct ParsedHdrHeader {
    width: u32,
    height: u32,
    flip_y: bool,
    flip_x: bool,
    exposure: f32,
    data_offset: usize,
}

fn parse_hdr_resolution_line(res_str: &str) -> Result<(u32, u32, bool, bool), PhotoEncodeError> {
    let tokens: Vec<&str> = res_str.split_whitespace().collect();
    if tokens.len() != 4 {
        return Err(PhotoEncodeError::Hdr(format!(
            "invalid HDR resolution string `{res_str}`"
        )));
    }
    let flip_y = match tokens[0] {
        "-Y" => false,
        "+Y" => true,
        other => {
            return Err(PhotoEncodeError::Hdr(format!(
                "unsupported HDR Y axis `{other}`"
            )));
        }
    };
    let height: u32 = tokens[1]
        .parse()
        .map_err(|_| PhotoEncodeError::Hdr("invalid HDR height".to_owned()))?;
    let flip_x = match tokens[2] {
        "+X" => false,
        "-X" => true,
        other => {
            return Err(PhotoEncodeError::Hdr(format!(
                "unsupported HDR X axis `{other}`"
            )));
        }
    };
    let width: u32 = tokens[3]
        .parse()
        .map_err(|_| PhotoEncodeError::Hdr("invalid HDR width".to_owned()))?;
    if width == 0 || height == 0 {
        return Err(PhotoEncodeError::Hdr(format!(
            "HDR dimensions must be positive, got {width}x{height}"
        )));
    }
    if width > MAX_FLOAT_IMAGE_DIMENSION
        || height > MAX_FLOAT_IMAGE_DIMENSION
        || (width as usize)
            .checked_mul(height as usize)
            .is_none_or(|n| n > MAX_FLOAT_IMAGE_PIXELS)
    {
        return Err(PhotoEncodeError::DimensionsTooLarge { width, height });
    }
    Ok((width, height, flip_y, flip_x))
}

fn parse_hdr_header(bytes: &[u8]) -> Result<ParsedHdrHeader, PhotoEncodeError> {
    let limit = bytes.len().min(MAX_FLOAT_HEADER_BYTES);
    let first_nl = bytes[..limit]
        .iter()
        .position(|&b| b == b'\n')
        .ok_or_else(|| PhotoEncodeError::Hdr("unterminated Radiance HDR magic line".to_owned()))?;
    let magic = bytes[..first_nl]
        .strip_suffix(b"\r")
        .unwrap_or(&bytes[..first_nl]);
    if !magic.starts_with(HDR_MAGIC_RADIANCE) && !magic.starts_with(HDR_MAGIC_RGBE) {
        return Err(PhotoEncodeError::Hdr(
            "invalid Radiance HDR magic (expected #?RADIANCE or #?RGBE)".to_owned(),
        ));
    }
    let mut cursor = first_nl + 1;
    let mut has_rgbe_format = false;
    let mut exposure = 1.0_f32;
    loop {
        if cursor >= limit {
            return Err(PhotoEncodeError::Hdr(
                "truncated or oversized Radiance HDR header".to_owned(),
            ));
        }
        let rel_nl = bytes[cursor..limit]
            .iter()
            .position(|&b| b == b'\n')
            .ok_or_else(|| {
                PhotoEncodeError::Hdr("unterminated Radiance HDR header line".to_owned())
            })?;
        let raw_line = &bytes[cursor..cursor + rel_nl];
        cursor += rel_nl + 1;
        let line_bytes = raw_line.strip_suffix(b"\r").unwrap_or(raw_line);
        if line_bytes.is_empty() {
            break;
        }
        let line = std::str::from_utf8(line_bytes)
            .map_err(|_| PhotoEncodeError::Hdr("non-UTF-8 Radiance HDR header".to_owned()))?
            .trim();
        if let Some(fmt) = line.strip_prefix(HDR_FORMAT_PREFIX) {
            if fmt.trim() == HDR_FORMAT_RGBE {
                has_rgbe_format = true;
            } else {
                return Err(PhotoEncodeError::Hdr(format!(
                    "unsupported Radiance HDR format `{}`",
                    fmt.trim()
                )));
            }
        } else if let Some(exp_str) = line.strip_prefix(HDR_EXPOSURE_PREFIX) {
            let val: f32 = exp_str
                .trim()
                .parse()
                .map_err(|_| PhotoEncodeError::Hdr(format!("invalid HDR EXPOSURE `{exp_str}`")))?;
            if !val.is_finite() || val <= 0.0 {
                return Err(PhotoEncodeError::Hdr(format!(
                    "HDR EXPOSURE must be finite and positive, got {val}"
                )));
            }
            exposure *= val;
            if !exposure.is_finite() || exposure <= 0.0 || !(1.0 / exposure).is_finite() {
                return Err(PhotoEncodeError::Hdr(format!(
                    "cumulative HDR EXPOSURE out of representable positive range: {exposure}"
                )));
            }
        }
    }
    if !has_rgbe_format {
        return Err(PhotoEncodeError::Hdr(
            "missing required FORMAT=32-bit_rle_rgbe header".to_owned(),
        ));
    }
    let rel_nl = bytes[cursor..limit]
        .iter()
        .position(|&b| b == b'\n')
        .ok_or_else(|| PhotoEncodeError::Hdr("missing Radiance HDR resolution line".to_owned()))?;
    let res_raw = &bytes[cursor..cursor + rel_nl];
    cursor += rel_nl + 1;
    let res_str = std::str::from_utf8(res_raw.strip_suffix(b"\r").unwrap_or(res_raw))
        .map_err(|_| PhotoEncodeError::Hdr("non-UTF-8 HDR resolution line".to_owned()))?
        .trim();
    let (width, height, flip_y, flip_x) = parse_hdr_resolution_line(res_str)?;
    Ok(ParsedHdrHeader {
        width,
        height,
        flip_y,
        flip_x,
        exposure,
        data_offset: cursor,
    })
}

fn decode_rgbe_rle_scanline(
    data: &[u8],
    cursor: &mut usize,
    width: usize,
    out_row: &mut [[u8; 4]],
) -> Result<(), PhotoEncodeError> {
    for ch in 0..4 {
        let mut x = 0_usize;
        while x < width {
            let code = *data.get(*cursor).ok_or_else(|| {
                PhotoEncodeError::Hdr("truncated Radiance HDR RLE scanline".to_owned())
            })?;
            *cursor += 1;
            if code == 0 {
                return Err(PhotoEncodeError::Hdr(
                    "invalid zero-length run in Radiance HDR RLE scanline".to_owned(),
                ));
            }
            if code > RGBE_RLE_RUN_THRESHOLD {
                let count = usize::from(code - RGBE_RLE_RUN_THRESHOLD);
                if x.checked_add(count).is_none_or(|end| end > width) {
                    return Err(PhotoEncodeError::Hdr(
                        "Radiance HDR RLE repeat run overflows scanline width".to_owned(),
                    ));
                }
                let val = *data.get(*cursor).ok_or_else(|| {
                    PhotoEncodeError::Hdr("truncated Radiance HDR RLE repeat byte".to_owned())
                })?;
                *cursor += 1;
                for px in &mut out_row[x..x + count] {
                    px[ch] = val;
                }
                x += count;
            } else {
                let count = usize::from(code);
                if x.checked_add(count).is_none_or(|end| end > width) {
                    return Err(PhotoEncodeError::Hdr(
                        "Radiance HDR RLE literal run overflows scanline width".to_owned(),
                    ));
                }
                let end_byte = cursor.checked_add(count).ok_or_else(|| {
                    PhotoEncodeError::Hdr("Radiance HDR RLE offset overflow".to_owned())
                })?;
                let slice = data.get(*cursor..end_byte).ok_or_else(|| {
                    PhotoEncodeError::Hdr("truncated Radiance HDR RLE literal run".to_owned())
                })?;
                *cursor = end_byte;
                for (px, &val) in out_row[x..x + count].iter_mut().zip(slice) {
                    px[ch] = val;
                }
                x += count;
            }
        }
    }
    Ok(())
}

fn decode_rgbe_flat_or_legacy_scanline(
    data: &[u8],
    cursor: &mut usize,
    first_quad: [u8; 4],
    width: usize,
    out_row: &mut [[u8; 4]],
) -> Result<(), PhotoEncodeError> {
    out_row[0] = first_quad;
    let mut x = 1_usize;
    let mut rle_shift = 0_u32;
    while x < width {
        let end = cursor.checked_add(4).ok_or_else(|| {
            PhotoEncodeError::Hdr("Radiance HDR uncompressed offset overflow".to_owned())
        })?;
        let quad_slice = data.get(*cursor..end).ok_or_else(|| {
            PhotoEncodeError::Hdr("truncated Radiance HDR uncompressed scanline".to_owned())
        })?;
        *cursor = end;
        let q = [quad_slice[0], quad_slice[1], quad_slice[2], quad_slice[3]];
        if q[0] == RGBE_OLD_RLE_MARKER && q[1] == RGBE_OLD_RLE_MARKER && q[2] == RGBE_OLD_RLE_MARKER
        {
            if rle_shift > RGBE_OLD_RLE_MAX_SHIFT {
                return Err(PhotoEncodeError::Hdr(
                    "Radiance HDR legacy RLE shift overflow".to_owned(),
                ));
            }
            let count = usize::from(q[3]) << rle_shift;
            if count == 0 || x.checked_add(count).is_none_or(|e| e > width) {
                return Err(PhotoEncodeError::Hdr(
                    "Radiance HDR legacy RLE run exceeds scanline width".to_owned(),
                ));
            }
            let prev = out_row[x - 1];
            for slot in &mut out_row[x..x + count] {
                *slot = prev;
            }
            x += count;
            rle_shift += 8;
        } else {
            out_row[x] = q;
            x += 1;
            rle_shift = 0;
        }
    }
    Ok(())
}

const RGBE_MIN_SCANLINE_BYTES_WIDE: usize = 12;
const RGBE_MIN_SCANLINE_BYTES_MEDIUM: usize = 8;
const RGBE_MIN_SCANLINE_BYTES_SINGLE: usize = 4;
const RGBE_OLD_RLE_SINGLE_RUN_MAX: usize = 256;

#[inline]
fn sanitize_scaled_radiance(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 {
        v
    } else if v.is_infinite() && v.is_sign_positive() {
        f32::MAX
    } else {
        0.0
    }
}

#[inline]
const fn min_hdr_scanline_bytes(width: usize) -> usize {
    if width <= 1 {
        RGBE_MIN_SCANLINE_BYTES_SINGLE
    } else if width <= RGBE_OLD_RLE_SINGLE_RUN_MAX {
        RGBE_MIN_SCANLINE_BYTES_MEDIUM
    } else {
        RGBE_MIN_SCANLINE_BYTES_WIDE
    }
}

/// Decodes a Radiance RGBE (`.hdr`) image (adaptive RLE, uncompressed, or legacy RLE scanlines)
/// into top-to-bottom row-major linear radiance `[R, G, B]` using `wide::f32x8` SIMD row conversion.
///
/// # Errors
///
/// Returns [`PhotoEncodeError::Hdr`] (or [`PhotoEncodeError::DimensionsTooLarge`]) on corrupt
/// headers, unsupported formats, malformed or truncated RLE/flat scanlines, or oversized bounds.
pub fn decode_radiance_hdr(bytes: &[u8]) -> Result<DecodedRadianceHdr, PhotoEncodeError> {
    let hdr = parse_hdr_header(bytes)?;
    let (w, h) = (hdr.width as usize, hdr.height as usize);
    let remaining_bytes = bytes.len().saturating_sub(hdr.data_offset);
    let min_payload =
        h.checked_mul(min_hdr_scanline_bytes(w))
            .ok_or(PhotoEncodeError::DimensionsTooLarge {
                width: hdr.width,
                height: hdr.height,
            })?;
    if remaining_bytes < min_payload {
        return Err(PhotoEncodeError::Hdr(format!(
            "truncated Radiance HDR payload: need at least {min_payload} bytes for {}x{}, got {remaining_bytes}",
            hdr.width, hdr.height
        )));
    }
    let mut cursor = hdr.data_offset;
    let mut pixels = vec![[0.0_f32; 3]; w * h];
    let mut rgbe_row = vec![[0_u8; 4]; w];
    let mut linear_row = vec![[0.0_f32; 3]; w];
    let inv_exposure = if (hdr.exposure - 1.0).abs() > f32::EPSILON {
        Some(1.0 / hdr.exposure)
    } else {
        None
    };

    for src_y in 0..h {
        let head_end = cursor
            .checked_add(4)
            .ok_or_else(|| PhotoEncodeError::Hdr("HDR scanline offset overflow".to_owned()))?;
        let head = bytes.get(cursor..head_end).ok_or_else(|| {
            PhotoEncodeError::Hdr("truncated Radiance HDR scanline header".to_owned())
        })?;
        cursor = head_end;
        let q = [head[0], head[1], head[2], head[3]];
        let is_new_rle = (RGBE_MIN_RLE_WIDTH..=RGBE_MAX_RLE_WIDTH).contains(&w)
            && q[0] == RGBE_RLE_MARKER
            && q[1] == RGBE_RLE_MARKER
            && (q[2] & 0x80) == 0
            && usize::from(u16::from_be_bytes([q[2], q[3]])) == w;
        if is_new_rle {
            decode_rgbe_rle_scanline(bytes, &mut cursor, w, &mut rgbe_row)?;
        } else {
            decode_rgbe_flat_or_legacy_scanline(bytes, &mut cursor, q, w, &mut rgbe_row)?;
        }
        rgbe_decode_row_simd(&rgbe_row, &mut linear_row);
        if let Some(inv_exp) = inv_exposure {
            for px in &mut linear_row {
                *px = [
                    sanitize_scaled_radiance(px[0] * inv_exp),
                    sanitize_scaled_radiance(px[1] * inv_exp),
                    sanitize_scaled_radiance(px[2] * inv_exp),
                ];
            }
        }
        if hdr.flip_x {
            linear_row.reverse();
        }
        let dst_y = if hdr.flip_y { h - 1 - src_y } else { src_y };
        pixels[dst_y * w..(dst_y + 1) * w].copy_from_slice(&linear_row);
    }
    Ok(DecodedRadianceHdr {
        width: hdr.width,
        height: hdr.height,
        exposure: hdr.exposure,
        pixels,
    })
}
