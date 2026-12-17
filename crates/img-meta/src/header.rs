//! Zero-pixel-decode image container identification and header dimension extraction.

use serde::{Deserialize, Serialize};

use crate::{
    error::ImgMetaError,
    exif::is_bigtiff_magic,
    tiff_tags::{TiffEndian, TiffTagValue, decode_tiff_value, read_ifd_entry},
};

const JPEG_SOI: [u8; 2] = [0xFF, 0xD8];
const JXL_CODESTREAM_MAGIC: [u8; 2] = [0xFF, 0x0A];
const JXL_CONTAINER_MAGIC: [u8; 12] = [
    0x00, 0x00, 0x00, 0x0C, b'J', b'X', b'L', b' ', 0x0D, 0x0A, 0x87, 0x0A,
];
const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const RIFF_MAGIC: &[u8; 4] = b"RIFF";
const WEBP_MAGIC: &[u8; 4] = b"WEBP";
const BMP_MIN_HEADER: usize = 26;
const TAG_IMAGE_WIDTH: u16 = 0x0100;
const TAG_IMAGE_LENGTH: u16 = 0x0101;
const TAG_SUB_IFDS: u16 = 0x014A;

/// Image container format detected from magic bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ContainerKind {
    /// Baseline or progressive JPEG (`0xFFD8`, `.jpg`, `image/jpeg`).
    Jpeg,
    /// RIFF WebP (`VP8 `, `VP8L`, or `VP8X`, `.webp`, `image/webp`).
    Webp,
    /// JPEG XL bare codestream (`0xFF0A`) or ISOBMFF container (`.jxl`, `image/jxl`).
    Jxl,
    /// Portable Network Graphics (`.png`, `image/png`).
    Png,
    /// Little- or Big-Endian TIFF / DNG / TIFF-based RAW (`.tif`, `image/tiff`).
    Tiff,
    /// Uncompressed Windows/OS2 Bitmap (`BM`, `.bmp`, `image/bmp`).
    Bmp,
    /// Unrecognized or truncated byte buffer.
    Unknown,
}

impl ContainerKind {
    /// Canonical dot-prefixed file extension (`".jpg"`, `".jxl"`, etc.; defaults to `".jpg"` for `Unknown`).
    #[must_use]
    pub const fn extension_with_dot(self) -> &'static str {
        match self {
            Self::Jpeg | Self::Unknown => ".jpg",
            Self::Webp => ".webp",
            Self::Jxl => ".jxl",
            Self::Png => ".png",
            Self::Tiff => ".tif",
            Self::Bmp => ".bmp",
        }
    }

    /// Sidecar suffix for ungraded originals (`"_original.jpg"`, `"_original.jxl"`, etc.).
    #[must_use]
    pub const fn original_suffix(self) -> &'static str {
        match self {
            Self::Jpeg | Self::Unknown => "_original.jpg",
            Self::Webp => "_original.webp",
            Self::Jxl => "_original.jxl",
            Self::Png => "_original.png",
            Self::Tiff => "_original.tif",
            Self::Bmp => "_original.bmp",
        }
    }

    /// Canonical IANA media type (`"image/jpeg"`, `"image/jxl"`, etc.).
    #[must_use]
    pub const fn mime_type(self) -> &'static str {
        match self {
            Self::Jpeg | Self::Unknown => "image/jpeg",
            Self::Webp => "image/webp",
            Self::Jxl => "image/jxl",
            Self::Png => "image/png",
            Self::Tiff => "image/tiff",
            Self::Bmp => "image/bmp",
        }
    }
}

/// Container identity and pixel dimensions extracted from header bytes without pixel decoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContainerHeader {
    /// Detected container format.
    pub kind: ContainerKind,
    /// Stored pixel width (`0` if header is truncated or unreadable).
    pub width: u32,
    /// Stored pixel height (`0` if header is truncated or unreadable).
    pub height: u32,
}

impl ContainerHeader {
    /// Returns `true` iff `self.kind == ContainerKind::Jpeg`.
    #[must_use]
    pub const fn is_jpeg(self) -> bool {
        matches!(self.kind, ContainerKind::Jpeg)
    }
}

/// Identifies the image container of `bytes` and validates positive `(width, height)` dimensions
/// directly from its header without pixel decoding.
///
/// # Errors
///
/// Returns [`ImgMetaError::UnsupportedFeature`] for `BigTIFF` (`II+\0` / `MM\0+`) or for JPEG XL
/// streams when the `jxl` feature is disabled, and [`ImgMetaError::MalformedContainer`] when
/// magic bytes are unrecognized or the header is truncated/malformed.
pub fn try_inspect_container(bytes: &[u8]) -> Result<ContainerHeader, ImgMetaError> {
    if is_bigtiff_magic(bytes) {
        return Err(ImgMetaError::UnsupportedFeature(
            "BigTIFF (64-bit TIFF version 43) is not supported".to_owned(),
        ));
    }
    #[cfg(not(feature = "jxl"))]
    if bytes.starts_with(&JXL_CODESTREAM_MAGIC) || bytes.starts_with(&JXL_CONTAINER_MAGIC) {
        return Err(ImgMetaError::UnsupportedFeature(
            "JPEG XL header inspection requires the `jxl` feature".to_owned(),
        ));
    }
    let header = inspect_container(bytes);
    if header.kind == ContainerKind::Unknown {
        return Err(ImgMetaError::MalformedContainer(
            "unrecognized image container header".to_owned(),
        ));
    }
    if header.width == 0 || header.height == 0 {
        return Err(ImgMetaError::MalformedContainer(format!(
            "truncated or malformed {:?} container header dimensions",
            header.kind
        )));
    }
    Ok(header)
}

/// Identifies the image container of `bytes` and reads `(width, height)` directly from its header.
#[must_use]
pub fn inspect_container(bytes: &[u8]) -> ContainerHeader {
    if bytes.starts_with(&JXL_CODESTREAM_MAGIC) || bytes.starts_with(&JXL_CONTAINER_MAGIC) {
        let (width, height) = parse_jxl_dimensions(bytes);
        return ContainerHeader {
            kind: ContainerKind::Jxl,
            width,
            height,
        };
    }
    if bytes.len() >= 12 && &bytes[0..4] == RIFF_MAGIC && &bytes[8..12] == WEBP_MAGIC {
        let (width, height) = parse_webp_dimensions(bytes);
        return ContainerHeader {
            kind: ContainerKind::Webp,
            width,
            height,
        };
    }
    if bytes.starts_with(&PNG_MAGIC) {
        let (width, height) = if bytes.len() >= 24 && &bytes[12..16] == b"IHDR" {
            (
                u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]),
                u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]),
            )
        } else {
            (0, 0)
        };
        return ContainerHeader {
            kind: ContainerKind::Png,
            width,
            height,
        };
    }
    if let Ok(endian) = TiffEndian::detect(bytes) {
        let (width, height) = parse_tiff_max_dimensions(bytes, endian);
        return ContainerHeader {
            kind: ContainerKind::Tiff,
            width,
            height,
        };
    }
    if bytes.len() >= BMP_MIN_HEADER && &bytes[0..2] == b"BM" {
        let raw_w = i32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]);
        let raw_h = i32::from_le_bytes([bytes[22], bytes[23], bytes[24], bytes[25]]);
        let width = u32::try_from(raw_w).unwrap_or(0);
        let height = if raw_w > 0 && raw_h != 0 {
            raw_h.unsigned_abs()
        } else {
            0
        };
        return ContainerHeader {
            kind: ContainerKind::Bmp,
            width,
            height,
        };
    }
    if bytes.starts_with(&JPEG_SOI) {
        let (width, height) = parse_jpeg_sof_dimensions(bytes);
        return ContainerHeader {
            kind: ContainerKind::Jpeg,
            width,
            height,
        };
    }
    ContainerHeader {
        kind: ContainerKind::Unknown,
        width: 0,
        height: 0,
    }
}

#[cfg(feature = "jxl")]
fn parse_jxl_dimensions(bytes: &[u8]) -> (u32, u32) {
    use jxl::api::{Event, JxlDecoder, JxlDecoderOptions};
    let mut options = JxlDecoderOptions::default();
    options.adjust_orientation = false;
    let mut decoder = JxlDecoder::new(options);
    let mut input = bytes;
    for _ in 0..8 {
        match decoder.process(&mut input, None, None) {
            Ok(Event::BasicInfo) => {
                if let Some(info) = decoder.basic_info() {
                    return (
                        u32::try_from(info.size.0).unwrap_or(0),
                        u32::try_from(info.size.1).unwrap_or(0),
                    );
                }
                break;
            }
            Ok(Event::NeedMoreInput { .. }) if input.is_empty() => break,
            Ok(_) => {}
            Err(_) => break,
        }
    }
    (0, 0)
}

#[cfg(not(feature = "jxl"))]
const fn parse_jxl_dimensions(_bytes: &[u8]) -> (u32, u32) {
    (0, 0)
}

fn parse_webp_dimensions(bytes: &[u8]) -> (u32, u32) {
    let mut pos = 12_usize;
    while pos.saturating_add(8) <= bytes.len() {
        let Some(fourcc) = bytes.get(pos..pos + 4) else {
            break;
        };
        let Some(len_bytes) = bytes.get(pos + 4..pos + 8) else {
            break;
        };
        let chunk_len =
            u32::from_le_bytes([len_bytes[0], len_bytes[1], len_bytes[2], len_bytes[3]]) as usize;
        let data_start = pos + 8;
        let Some(data_end) = data_start.checked_add(chunk_len) else {
            break;
        };
        if data_end > bytes.len() {
            break;
        }
        let chunk = &bytes[data_start..data_end];
        if fourcc == b"VP8X" && chunk.len() >= 10 {
            let w = 1
                + (u32::from(chunk[4]) | (u32::from(chunk[5]) << 8) | (u32::from(chunk[6]) << 16));
            let h = 1
                + (u32::from(chunk[7]) | (u32::from(chunk[8]) << 8) | (u32::from(chunk[9]) << 16));
            return (w, h);
        }
        if fourcc == b"VP8L" && chunk.len() >= 5 && chunk[0] == 0x2F {
            let bits = u32::from_le_bytes([chunk[1], chunk[2], chunk[3], chunk[4]]);
            let w = (bits & 0x3FFF) + 1;
            let h = ((bits >> 14) & 0x3FFF) + 1;
            return (w, h);
        }
        if fourcc == b"VP8 " && chunk.len() >= 10 && chunk[3..6] == [0x9D, 0x01, 0x2A] {
            let w = u32::from(u16::from_le_bytes([chunk[6], chunk[7]]) & 0x3FFF);
            let h = u32::from(u16::from_le_bytes([chunk[8], chunk[9]]) & 0x3FFF);
            return (w, h);
        }
        pos = data_end.saturating_add(chunk_len & 1);
    }
    (0, 0)
}

fn parse_jpeg_sof_dimensions(bytes: &[u8]) -> (u32, u32) {
    let mut off = JPEG_SOI.len();
    while off + 9 <= bytes.len() {
        if bytes[off] != 0xFF {
            off += 1;
            continue;
        }
        while off < bytes.len() && bytes[off] == 0xFF {
            off += 1;
        }
        let Some(&marker) = bytes.get(off) else {
            break;
        };
        off += 1;
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        if marker == 0x00 || (0xD0..=0xD7).contains(&marker) {
            continue;
        }
        let Some(seg_b) = bytes.get(off..off + 2) else {
            break;
        };
        let seg_len = usize::from(u16::from_be_bytes([seg_b[0], seg_b[1]]));
        if seg_len < 2 || off + seg_len > bytes.len() {
            break;
        }
        let is_sof = matches!(marker, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF);
        if is_sof && let Some(sof) = bytes.get(off + 3..off + 7) {
            let h = u32::from(u16::from_be_bytes([sof[0], sof[1]]));
            let w = u32::from(u16::from_be_bytes([sof[2], sof[3]]));
            if w > 0 && h > 0 {
                return (w, h);
            }
        }
        off += seg_len;
    }
    (0, 0)
}

fn parse_tiff_max_dimensions(bytes: &[u8], endian: TiffEndian) -> (u32, u32) {
    let Some(ifd0) = endian.read_u32(bytes, 4).map(|v| v as usize) else {
        return (0, 0);
    };
    let mut stack = vec![ifd0];
    let mut visited = Vec::with_capacity(8);
    let mut best = (0_u32, 0_u32);
    while let Some(ifd_off) = stack.pop() {
        if ifd_off == 0 || visited.len() >= 8 || visited.contains(&ifd_off) {
            continue;
        }
        visited.push(ifd_off);
        let Some(n) = endian
            .read_u16(bytes, ifd_off)
            .map(|v| usize::from(v).min(256))
        else {
            continue;
        };
        let (mut w, mut h) = (0_u32, 0_u32);
        for i in 0..n {
            let Some((tag, ft, cnt, val_bytes)) = read_ifd_entry(bytes, endian, ifd_off, i) else {
                break;
            };
            if tag == TAG_IMAGE_WIDTH {
                w = decode_tiff_value(bytes, endian, ft, cnt as usize, val_bytes)
                    .first_uint()
                    .unwrap_or(0);
            } else if tag == TAG_IMAGE_LENGTH {
                h = decode_tiff_value(bytes, endian, ft, cnt as usize, val_bytes)
                    .first_uint()
                    .unwrap_or(0);
            } else if tag == TAG_SUB_IFDS {
                match decode_tiff_value(bytes, endian, ft, cnt as usize, val_bytes) {
                    TiffTagValue::Longs(ptrs) => {
                        stack.extend(ptrs.into_iter().filter(|&p| p > 0).map(|p| p as usize));
                    }
                    TiffTagValue::Shorts(ptrs) => {
                        stack.extend(ptrs.into_iter().filter(|&p| p > 0).map(usize::from));
                    }
                    _ => {}
                }
            }
        }
        if u64::from(w) * u64::from(h) > u64::from(best.0) * u64::from(best.1) {
            best = (w, h);
        }
    }
    best
}
