//! Zero-dependency uncompressed 24-bit and 32-bit Windows BMP encoder and decoder (`BI_RGB`,
//! `BI_BITFIELDS`, and `BI_ALPHABITFIELDS`, top-down and bottom-up).
//!
//! Shared Single Source of Truth for fast UI preview bitmaps across `img-codecs`, `filmic_engine`,
//! and Flutter frontends (eliminating per-pixel Dart scalar loops).

#![forbid(unsafe_code)]

use crate::PhotoEncodeError;

const BMP_FILE_HEADER_LEN: usize = 14;
const BMP_DIB_HEADER_LEN: usize = 40;
const BMP_TOTAL_HEADER_LEN: usize = BMP_FILE_HEADER_LEN + BMP_DIB_HEADER_LEN;
const BMP_BITFIELD_MASKS_LEN: usize = 12;
const BMP_PLANES: u16 = 1;
const BMP_BPP_24: u16 = 24;
const BMP_BPP_32: u16 = 32;
const BMP_COMPRESSION_BI_RGB: u32 = 0;
const BMP_COMPRESSION_BI_BITFIELDS: u32 = 3;
const BMP_COMPRESSION_BI_ALPHA_BITFIELDS: u32 = 6;
const BMP_DEFAULT_PPM: u32 = 2_835; // 72 DPI
const BMP_MAX_DIMENSION: u32 = 32_768;
const BMP_MAX_PIXEL_COUNT: usize = 67_108_864;
const RGB_CHANNELS: usize = 3;
const RGBA_CHANNELS: usize = 4;
const MAX_CHANNEL_BYTE: u8 = 255;

#[derive(Clone, Copy)]
struct BitfieldChannel {
    mask: u32,
    shift: u32,
    max_val: u32,
}

impl BitfieldChannel {
    const fn from_mask(mask: u32) -> Option<Self> {
        if mask == 0 {
            return None;
        }
        let shift = mask.trailing_zeros();
        let max_val = mask >> shift;
        if max_val == 0 {
            return None;
        }
        Some(Self {
            mask,
            shift,
            max_val,
        })
    }

    #[inline]
    fn extract_byte(self, pixel: u32) -> u8 {
        let raw = (pixel & self.mask) >> self.shift;
        if self.max_val == u32::from(MAX_CHANNEL_BYTE) {
            return u8::try_from(raw).unwrap_or(MAX_CHANNEL_BYTE);
        }
        let scaled = (u64::from(raw) * u64::from(MAX_CHANNEL_BYTE) + u64::from(self.max_val >> 1))
            / u64::from(self.max_val);
        u8::try_from(scaled.min(u64::from(MAX_CHANNEL_BYTE))).unwrap_or(MAX_CHANNEL_BYTE)
    }
}

#[inline]
fn swizzle_rgb24_row_in_chunks(src: &[u8], dst: &mut [u8]) {
    let (src8, src_rem) = src.as_chunks::<24>();
    let (dst8, dst_rem) = dst.as_chunks_mut::<24>();
    for (s, d) in src8.iter().zip(dst8.iter_mut()) {
        for px in 0..8 {
            let base = px * RGB_CHANNELS;
            d[base] = s[base + 2];
            d[base + 1] = s[base + 1];
            d[base + 2] = s[base];
        }
    }
    for (s, d) in src_rem
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .zip(dst_rem.as_chunks_mut::<RGB_CHANNELS>().0.iter_mut())
    {
        d[0] = s[2];
        d[1] = s[1];
        d[2] = s[0];
    }
}

#[inline]
fn swizzle_rgb24_to_bgra32_row(src: &[u8], dst: &mut [u8]) {
    let (src8, src_rem) = src.as_chunks::<24>();
    let (dst8, dst_rem) = dst.as_chunks_mut::<32>();
    for (s, d) in src8.iter().zip(dst8.iter_mut()) {
        for px in 0..8 {
            let sb = px * RGB_CHANNELS;
            let db = px * RGBA_CHANNELS;
            d[db] = s[sb + 2];
            d[db + 1] = s[sb + 1];
            d[db + 2] = s[sb];
            d[db + 3] = MAX_CHANNEL_BYTE;
        }
    }
    for (s, d) in src_rem
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .zip(dst_rem.as_chunks_mut::<RGBA_CHANNELS>().0.iter_mut())
    {
        d[0] = s[2];
        d[1] = s[1];
        d[2] = s[0];
        d[3] = MAX_CHANNEL_BYTE;
    }
}

#[inline]
fn swizzle_bgra32_to_rgb24_row(src: &[u8], dst: &mut [u8]) {
    let (src8, src_rem) = src.as_chunks::<32>();
    let (dst8, dst_rem) = dst.as_chunks_mut::<24>();
    for (s, d) in src8.iter().zip(dst8.iter_mut()) {
        for px in 0..8 {
            let sb = px * RGBA_CHANNELS;
            let db = px * RGB_CHANNELS;
            d[db] = s[sb + 2];
            d[db + 1] = s[sb + 1];
            d[db + 2] = s[sb];
        }
    }
    for (s, d) in src_rem
        .as_chunks::<RGBA_CHANNELS>()
        .0
        .iter()
        .zip(dst_rem.as_chunks_mut::<RGB_CHANNELS>().0.iter_mut())
    {
        d[0] = s[2];
        d[1] = s[1];
        d[2] = s[0];
    }
}

/// Encodes packed row-major `RGB8` pixels into a top-down or bottom-up, 24-bit or 32-bit `BI_RGB`
/// BMP byte buffer.
///
/// # Errors
///
/// Returns [`PhotoEncodeError::Bmp`] on unsupported `bits_per_pixel` (must be `24` or `32`),
/// [`PhotoEncodeError::BufferMismatch`] when `width`/`height` are zero or `rgb.len()` does not
/// match `width * height * 3`, or [`PhotoEncodeError::DimensionsTooLarge`] on overflow.
pub fn encode_rgb8_to_bmp_with_options(
    rgb: &[u8],
    width: u32,
    height: u32,
    top_down: bool,
    bits_per_pixel: u16,
) -> Result<Vec<u8>, PhotoEncodeError> {
    if bits_per_pixel != BMP_BPP_24 && bits_per_pixel != BMP_BPP_32 {
        return Err(PhotoEncodeError::Bmp(format!(
            "unsupported BMP bits_per_pixel {bits_per_pixel} (expected 24 or 32)"
        )));
    }
    let w = usize::try_from(width).unwrap_or(0);
    let h = usize::try_from(height).unwrap_or(0);
    let expected = w
        .checked_mul(h)
        .and_then(|n| n.checked_mul(RGB_CHANNELS))
        .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?;
    if width == 0 || height == 0 || rgb.len() != expected {
        return Err(PhotoEncodeError::BufferMismatch {
            width,
            height,
            expected,
            actual: rgb.len(),
        });
    }
    let src_row_bytes = w
        .checked_mul(RGB_CHANNELS)
        .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?;
    let dst_bpp = if bits_per_pixel == BMP_BPP_32 {
        RGBA_CHANNELS
    } else {
        RGB_CHANNELS
    };
    let raw_dst_row = w
        .checked_mul(dst_bpp)
        .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?;
    let padded_row_bytes = if bits_per_pixel == BMP_BPP_32 {
        raw_dst_row
    } else {
        (raw_dst_row + 3) & !3
    };
    let pixel_data_len = padded_row_bytes
        .checked_mul(h)
        .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?;
    let file_size = BMP_TOTAL_HEADER_LEN
        .checked_add(pixel_data_len)
        .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?;
    let file_size_u32 = u32::try_from(file_size)
        .map_err(|_| PhotoEncodeError::DimensionsTooLarge { width, height })?;
    let pixel_data_u32 = u32::try_from(pixel_data_len)
        .map_err(|_| PhotoEncodeError::DimensionsTooLarge { width, height })?;
    let header_len_u32 = u32::try_from(BMP_TOTAL_HEADER_LEN).unwrap_or(54);
    let dib_len_u32 = u32::try_from(BMP_DIB_HEADER_LEN).unwrap_or(40);
    let height_i32 = i32::try_from(height)
        .map_err(|_| PhotoEncodeError::DimensionsTooLarge { width, height })?;
    let signed_height = if top_down {
        height_i32
            .checked_neg()
            .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?
    } else {
        height_i32
    };

    let mut out = vec![0_u8; file_size];
    out[0..2].copy_from_slice(b"BM");
    out[2..6].copy_from_slice(&file_size_u32.to_le_bytes());
    out[10..14].copy_from_slice(&header_len_u32.to_le_bytes());
    out[14..18].copy_from_slice(&dib_len_u32.to_le_bytes());
    out[18..22].copy_from_slice(&width.to_le_bytes());
    out[22..26].copy_from_slice(&signed_height.to_le_bytes());
    out[26..28].copy_from_slice(&BMP_PLANES.to_le_bytes());
    out[28..30].copy_from_slice(&bits_per_pixel.to_le_bytes());
    out[30..34].copy_from_slice(&BMP_COMPRESSION_BI_RGB.to_le_bytes());
    out[34..38].copy_from_slice(&pixel_data_u32.to_le_bytes());
    out[38..42].copy_from_slice(&BMP_DEFAULT_PPM.to_le_bytes());
    out[42..46].copy_from_slice(&BMP_DEFAULT_PPM.to_le_bytes());

    let pixel_plane = &mut out[BMP_TOTAL_HEADER_LEN..];
    for y in 0..h {
        let dst_y = if top_down { y } else { h - 1 - y };
        let src_row = &rgb[y * src_row_bytes..(y + 1) * src_row_bytes];
        let dst_row =
            &mut pixel_plane[dst_y * padded_row_bytes..dst_y * padded_row_bytes + raw_dst_row];
        if bits_per_pixel == BMP_BPP_32 {
            swizzle_rgb24_to_bgra32_row(src_row, dst_row);
        } else {
            swizzle_rgb24_row_in_chunks(src_row, dst_row);
        }
    }
    Ok(out)
}

/// Encodes packed row-major `RGB8` pixels into a top-down 24-bit `BI_RGB` BMP byte buffer.
///
/// # Errors
///
/// Returns [`PhotoEncodeError::BufferMismatch`] when `width`/`height` are zero or `rgb.len()`
/// does not equal `width * height * 3`, or [`PhotoEncodeError::DimensionsTooLarge`] on `u32`
/// file-size overflow.
pub fn encode_rgb8_to_bmp(
    rgb: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<u8>, PhotoEncodeError> {
    encode_rgb8_to_bmp_with_options(rgb, width, height, true, BMP_BPP_24)
}

fn decode_bitfield32_bmp(
    bmp: &[u8],
    pixel_offset: usize,
    w: usize,
    h: usize,
    top_down: bool,
    rgb: &mut [u8],
) -> Result<(), PhotoEncodeError> {
    let masks_end = BMP_TOTAL_HEADER_LEN + BMP_BITFIELD_MASKS_LEN;
    if bmp.len() < masks_end || pixel_offset < masks_end {
        return Err(PhotoEncodeError::Bmp(
            "truncated BMP BI_BITFIELDS channel masks".to_owned(),
        ));
    }
    let r_ch = BitfieldChannel::from_mask(u32::from_le_bytes([bmp[54], bmp[55], bmp[56], bmp[57]]))
        .ok_or_else(|| PhotoEncodeError::Bmp("zero red BMP bitfield mask".to_owned()))?;
    let g_ch = BitfieldChannel::from_mask(u32::from_le_bytes([bmp[58], bmp[59], bmp[60], bmp[61]]))
        .ok_or_else(|| PhotoEncodeError::Bmp("zero green BMP bitfield mask".to_owned()))?;
    let b_ch = BitfieldChannel::from_mask(u32::from_le_bytes([bmp[62], bmp[63], bmp[64], bmp[65]]))
        .ok_or_else(|| PhotoEncodeError::Bmp("zero blue BMP bitfield mask".to_owned()))?;
    let src_row_bytes = w
        .checked_mul(RGBA_CHANNELS)
        .ok_or_else(|| PhotoEncodeError::Bmp("BMP 32-bit stride overflow".to_owned()))?;
    let required_end = src_row_bytes
        .checked_mul(h)
        .and_then(|n| pixel_offset.checked_add(n))
        .ok_or_else(|| PhotoEncodeError::Bmp("BMP payload size overflow".to_owned()))?;
    if required_end > bmp.len() {
        return Err(PhotoEncodeError::Bmp(format!(
            "truncated 32-bit bitfield BMP payload: need {required_end}, got {}",
            bmp.len()
        )));
    }
    let dst_row_bytes = w * RGB_CHANNELS;
    let pixel_bytes = &bmp[pixel_offset..required_end];
    for y in 0..h {
        let src_y = if top_down { y } else { h - 1 - y };
        let src_row = &pixel_bytes[src_y * src_row_bytes..(src_y + 1) * src_row_bytes];
        let dst_row = &mut rgb[y * dst_row_bytes..(y + 1) * dst_row_bytes];
        for (src_px, dst_px) in src_row
            .as_chunks::<RGBA_CHANNELS>()
            .0
            .iter()
            .zip(dst_row.as_chunks_mut::<RGB_CHANNELS>().0.iter_mut())
        {
            let px = u32::from_le_bytes(*src_px);
            dst_px[0] = r_ch.extract_byte(px);
            dst_px[1] = g_ch.extract_byte(px);
            dst_px[2] = b_ch.extract_byte(px);
        }
    }
    Ok(())
}

fn decode_bi_rgb_bmp(
    bmp: &[u8],
    pixel_offset: usize,
    w: usize,
    h: usize,
    top_down: bool,
    is_32bpp: bool,
    rgb: &mut [u8],
) -> Result<(), PhotoEncodeError> {
    let dst_row_bytes = w * RGB_CHANNELS;
    let src_stride = if is_32bpp {
        w.checked_mul(RGBA_CHANNELS)
            .ok_or_else(|| PhotoEncodeError::Bmp("BMP 32-bit stride overflow".to_owned()))?
    } else {
        (dst_row_bytes + 3) & !3
    };
    let required_end = src_stride
        .checked_mul(h)
        .and_then(|n| pixel_offset.checked_add(n))
        .ok_or_else(|| PhotoEncodeError::Bmp("BMP payload size overflow".to_owned()))?;
    if required_end > bmp.len() {
        return Err(PhotoEncodeError::Bmp(format!(
            "truncated BMP payload: need {required_end}, got {}",
            bmp.len()
        )));
    }
    let src_active = if is_32bpp { src_stride } else { dst_row_bytes };
    let pixel_bytes = &bmp[pixel_offset..required_end];
    for y in 0..h {
        let src_y = if top_down { y } else { h - 1 - y };
        let src_row = &pixel_bytes[src_y * src_stride..src_y * src_stride + src_active];
        let dst_row = &mut rgb[y * dst_row_bytes..(y + 1) * dst_row_bytes];
        if is_32bpp {
            swizzle_bgra32_to_rgb24_row(src_row, dst_row);
        } else {
            swizzle_rgb24_row_in_chunks(src_row, dst_row);
        }
    }
    Ok(())
}

/// Decodes an uncompressed 24-bit `BI_RGB`, 32-bit `BI_RGB`, or 32-bit `BI_BITFIELDS` /
/// `BI_ALPHABITFIELDS` BMP buffer (top-down or bottom-up) into tightly packed top-down `RGB8`
/// pixels alongside `(width, height)`.
///
/// # Errors
///
/// Returns [`PhotoEncodeError::Bmp`] when `bmp` is truncated, compressed, has unsupported depth,
/// exceeds dimension/pixel bounds, or has invalid bitfield channel masks.
pub fn decode_bmp_to_rgb8(bmp: &[u8]) -> Result<(Vec<u8>, u32, u32), PhotoEncodeError> {
    if bmp.len() < BMP_TOTAL_HEADER_LEN || &bmp[0..2] != b"BM" {
        return Err(PhotoEncodeError::Bmp(
            "invalid BMP header signature or truncated buffer".to_owned(),
        ));
    }
    let pixel_offset = usize::try_from(u32::from_le_bytes([bmp[10], bmp[11], bmp[12], bmp[13]]))
        .map_err(|_| PhotoEncodeError::Bmp("BMP pixel offset overflow".to_owned()))?;
    let dib_size = usize::try_from(u32::from_le_bytes([bmp[14], bmp[15], bmp[16], bmp[17]]))
        .map_err(|_| PhotoEncodeError::Bmp("BMP DIB header overflow".to_owned()))?;
    if dib_size < BMP_DIB_HEADER_LEN
        || pixel_offset < BMP_FILE_HEADER_LEN.saturating_add(dib_size)
        || pixel_offset > bmp.len()
    {
        return Err(PhotoEncodeError::Bmp(format!(
            "invalid BMP DIB size {dib_size} or pixel offset {pixel_offset}"
        )));
    }
    let raw_w = i32::from_le_bytes([bmp[18], bmp[19], bmp[20], bmp[21]]);
    let raw_h = i32::from_le_bytes([bmp[22], bmp[23], bmp[24], bmp[25]]);
    let planes = u16::from_le_bytes([bmp[26], bmp[27]]);
    let bpp = u16::from_le_bytes([bmp[28], bmp[29]]);
    let compression = u32::from_le_bytes([bmp[30], bmp[31], bmp[32], bmp[33]]);
    if planes != BMP_PLANES || raw_w <= 0 || raw_h == 0 || raw_h == i32::MIN {
        return Err(PhotoEncodeError::Bmp(format!(
            "invalid BMP geometry: {raw_w}x{raw_h} planes={planes}"
        )));
    }
    let top_down = raw_h < 0;
    let width =
        u32::try_from(raw_w).map_err(|_| PhotoEncodeError::Bmp("negative BMP width".to_owned()))?;
    let height = raw_h.unsigned_abs();
    if width > BMP_MAX_DIMENSION || height > BMP_MAX_DIMENSION {
        return Err(PhotoEncodeError::Bmp(format!(
            "BMP dimensions {width}x{height} exceed limit {BMP_MAX_DIMENSION}"
        )));
    }
    let w = usize::try_from(width)
        .map_err(|_| PhotoEncodeError::Bmp("BMP width overflow".to_owned()))?;
    let h = usize::try_from(height)
        .map_err(|_| PhotoEncodeError::Bmp("BMP height overflow".to_owned()))?;
    let pixel_count = w
        .checked_mul(h)
        .filter(|&n| n > 0 && n <= BMP_MAX_PIXEL_COUNT)
        .ok_or_else(|| PhotoEncodeError::Bmp("BMP pixel count exceeds limit".to_owned()))?;
    let dst_row_bytes = w
        .checked_mul(RGB_CHANNELS)
        .ok_or_else(|| PhotoEncodeError::Bmp("BMP RGB stride overflow".to_owned()))?;
    let src_stride = match (bpp, compression) {
        (BMP_BPP_24, BMP_COMPRESSION_BI_RGB) => dst_row_bytes
            .checked_add(3)
            .map(|n| n & !3)
            .ok_or_else(|| PhotoEncodeError::Bmp("BMP 24-bit stride overflow".to_owned()))?,
        (
            BMP_BPP_32,
            BMP_COMPRESSION_BI_RGB
            | BMP_COMPRESSION_BI_BITFIELDS
            | BMP_COMPRESSION_BI_ALPHA_BITFIELDS,
        ) => w
            .checked_mul(RGBA_CHANNELS)
            .ok_or_else(|| PhotoEncodeError::Bmp("BMP 32-bit stride overflow".to_owned()))?,
        _ => {
            return Err(PhotoEncodeError::Bmp(format!(
                "unsupported BMP format: {width}x{height} bpp={bpp} compression={compression}"
            )));
        }
    };
    let required_end = src_stride
        .checked_mul(h)
        .and_then(|n| pixel_offset.checked_add(n))
        .ok_or_else(|| PhotoEncodeError::Bmp("BMP payload size overflow".to_owned()))?;
    if required_end > bmp.len() {
        return Err(PhotoEncodeError::Bmp(format!(
            "truncated BMP payload: need {required_end}, got {}",
            bmp.len()
        )));
    }
    let rgb_len = pixel_count
        .checked_mul(RGB_CHANNELS)
        .ok_or_else(|| PhotoEncodeError::Bmp("BMP output byte count overflow".to_owned()))?;
    let mut rgb = Vec::new();
    rgb.try_reserve_exact(rgb_len)
        .map_err(|err| PhotoEncodeError::Bmp(format!("BMP output allocation failed: {err}")))?;
    rgb.resize(rgb_len, 0);

    match (bpp, compression) {
        (BMP_BPP_24, BMP_COMPRESSION_BI_RGB) => {
            decode_bi_rgb_bmp(bmp, pixel_offset, w, h, top_down, false, &mut rgb)?;
            Ok((rgb, width, height))
        }
        (BMP_BPP_32, BMP_COMPRESSION_BI_RGB) => {
            decode_bi_rgb_bmp(bmp, pixel_offset, w, h, top_down, true, &mut rgb)?;
            Ok((rgb, width, height))
        }
        (BMP_BPP_32, BMP_COMPRESSION_BI_BITFIELDS | BMP_COMPRESSION_BI_ALPHA_BITFIELDS) => {
            decode_bitfield32_bmp(bmp, pixel_offset, w, h, top_down, &mut rgb)?;
            Ok((rgb, width, height))
        }
        _ => Err(PhotoEncodeError::Bmp(format!(
            "unsupported BMP format: {width}x{height} bpp={bpp} compression={compression}"
        ))),
    }
}
