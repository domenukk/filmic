//! Pure-Rust `OpenEXR` (`.exr`) scene-linear HDR encoder and decoder built on the `BSD-3-Clause`,
//! `#![forbid(unsafe_code)]` [`exr`] crate.
//!
//! Supports `HALF` (`f16`), `FLOAT` (`f32`), and `UINT` (`u32`, converted via raw unnormalized
//! `u32 as f32` per the `OpenEXR` specification) channels across `RGB`, `RGBA`, and grayscale `Y`
//! layers; `OpenEXR` 2.0 compression modes `0..=7` (`Uncompressed`, `RLE`, `ZIP1`, `ZIP16`, `PIZ`,
//! `PXR24`, `B44`, `B44A`; `DWAA`/`DWAB` are rejected defensively due to upstream `exr 1.74.3`
//! `DwaHeader` `size_hint` and unchecked `dc_count`/`ac_count` overflow bugs, and `HTJ2K` is
//! unsupported); CIE 1931 `chromaticities` metadata (`Rec.2020`, `sRGB`/`Rec.709`, `Display P3`,
//! `ACES AP0`, `ACES AP1`); raw header & offset-table pre-scanning with strict non-overlapping
//! chunk spans, `8 MiB` single-tile/block caps, and `512 MiB` output-buffer (`12 B/px`) guards;
//! non-finite (`NaN`/`±Inf`) sanitization; and unbounded HDR (`> 1.0`) plus signed wide-gamut
//! linear values.

#![forbid(unsafe_code)]

mod chunks;
mod prescan;

use std::io::Cursor;

use exr::{
    block::reader::Reader as ExrBlockReader,
    compression::Compression,
    image::{
        Blocks, Encoding, Image, SpecificChannels,
        read::{
            image::ReadLayers as _, layers::ReadChannels as _, read as exr_read,
            specific_channels::ReadSpecificChannel as _,
        },
        write::WritableImage as _,
    },
    math::Vec2,
    meta::{
        BlockDescription,
        attribute::{ChannelList, Chromaticities, LineOrder, Text},
        header::Header,
        magic_number,
    },
    prelude::f16,
};

use self::prescan::{
    EXR_OUTPUT_PIXEL_BYTES_U64, MAX_EXR_DECODED_BYTES_U64, MAX_EXR_TILE_BYTES_U64, PrescannedExr,
    dimensions_too_large_u64, prescan_exr_headers,
};
use crate::{
    float_formats::{MAX_FLOAT_IMAGE_DIMENSION, MAX_FLOAT_IMAGE_PIXELS},
    types::PhotoEncodeError,
};

/// Canonical 4-byte `OpenEXR` file magic signature (`0x76, 0x2F, 0x31, 0x01`).
pub const EXR_MAGIC_BYTES: [u8; 4] = magic_number::BYTES;
/// Canonical lowercase file extension without dot (`"exr"`).
pub const EXR_FILE_EXTENSION: &str = "exr";
/// Canonical MIME type for `OpenEXR` images (`"image/x-exr"`).
pub const EXR_MIME_TYPE: &str = "image/x-exr";
/// Maximum width or height accepted by the `OpenEXR` encoder and decoder (`65,535` px).
pub const MAX_EXR_DIMENSION: u32 = MAX_FLOAT_IMAGE_DIMENSION;
/// Maximum total pixel count accepted by the `OpenEXR` encoder and decoder (`64` megapixels).
pub const MAX_EXR_PIXELS: usize = MAX_FLOAT_IMAGE_PIXELS;
/// Maximum number of layers inspected in a multi-part `OpenEXR` container.
pub const MAX_EXR_LAYERS: usize = 16;
/// Maximum number of channels permitted in the decoded `OpenEXR` layer before rejecting as hostile.
pub const MAX_EXR_CHANNELS: usize = 64;
/// Maximum decoded layer, tile, or `[f32; 3]` output-buffer footprint permitted before allocation (`512` MiB).
pub const MAX_EXR_DECODED_BYTES: usize = 512 * 1024 * 1024;
/// Maximum finite magnitude representable in IEEE-754 binary16 (`HALF`, `65,504.0`).
pub const EXR_HALF16_MAX_FINITE: f32 = 65_504.0;

pub(crate) const MAX_EXR_CHUNKS: usize = 262_144;
const EXR_OFFSET_TABLE_ENTRY_BYTES_U64: u64 = size_of::<u64>() as u64;
const EXR_SCANLINE_CHUNK_HEADER_BYTES_U64: u64 = 8;
const EXR_TILE_CHUNK_HEADER_BYTES_U64: u64 = 20;
const EXR_MULTIPART_CHUNK_PREFIX_BYTES_U64: u64 = 4;
const EXR_PARALLEL_MIN_PIXELS: usize = 256 * 256;
const EXR_UNIT_SAMPLING: Vec2<usize> = Vec2(1, 1);

const CHANNEL_RED: &[u8] = b"R";
const CHANNEL_GREEN: &[u8] = b"G";
const CHANNEL_BLUE: &[u8] = b"B";
const CHANNEL_LUMA: &[u8] = b"Y";

/// Floating-point sample representation stored per channel in an encoded `OpenEXR` (`.exr`) image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ExrSampleFormat {
    /// IEEE-754 16-bit half float (`HALF`, 2 bytes/sample; finite values clamped to
    /// `[-EXR_HALF16_MAX_FINITE, EXR_HALF16_MAX_FINITE]`).
    #[default]
    Half16,
    /// IEEE-754 32-bit float (`FLOAT`, 4 bytes/sample; full single-precision linear fidelity).
    Float32,
}

/// Lossless scanline compression mode for encoded `OpenEXR` (`.exr`) images.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ExrCompressionMode {
    /// Uncompressed scanlines (`NO_COMPRESSION`).
    Uncompressed,
    /// 16-scanline Deflate blocks (`ZIP_COMPRESSION`).
    Zip16,
    /// Wavelet + Huffman lossless compression (`PIZ_COMPRESSION`).
    #[default]
    Piz,
}

impl ExrCompressionMode {
    const fn to_exr_encoding(self) -> Encoding {
        let compression = match self {
            Self::Uncompressed => Compression::Uncompressed,
            Self::Zip16 => Compression::ZIP16,
            Self::Piz => Compression::PIZ,
        };
        Encoding {
            compression,
            blocks: Blocks::ScanLines,
            line_order: LineOrder::Increasing,
        }
    }
}

/// CIE 1931 `(x, y)` primary and white-point chromaticities carried by `OpenEXR`'s
/// `chromaticities` header attribute.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExrChromaticities {
    /// Red primary `(x, y)`.
    pub red: [f32; 2],
    /// Green primary `(x, y)`.
    pub green: [f32; 2],
    /// Blue primary `(x, y)`.
    pub blue: [f32; 2],
    /// Reference white point `(x, y)`.
    pub white: [f32; 2],
}

impl ExrChromaticities {
    /// ITU-R `BT.2020` primaries with CIE `D65` white point.
    pub const REC2020_D65: Self = Self {
        red: [0.708, 0.292],
        green: [0.170, 0.797],
        blue: [0.131, 0.046],
        white: [0.3127, 0.3290],
    };

    /// IEC `61966-2-1` `sRGB` / ITU-R `BT.709` primaries with CIE `D65` white point.
    pub const SRGB_REC709_D65: Self = Self {
        red: [0.640, 0.330],
        green: [0.300, 0.600],
        blue: [0.150, 0.060],
        white: [0.3127, 0.3290],
    };

    /// SMPTE `EG 432-1` `Display P3` primaries with CIE `D65` white point.
    pub const DISPLAY_P3_D65: Self = Self {
        red: [0.680, 0.320],
        green: [0.265, 0.690],
        blue: [0.150, 0.060],
        white: [0.3127, 0.3290],
    };

    /// SMPTE `ST 2065-1` `ACES AP0` (`ACES2065-1`) primaries with `ACES D60` white point.
    pub const ACES_AP0_D60: Self = Self {
        red: [0.7347, 0.2653],
        green: [0.0000, 1.0000],
        blue: [0.0001, -0.0770],
        white: [0.32168, 0.33767],
    };

    /// Academy `S-2014-004` `ACES AP1` (`ACEScg`) primaries with `ACES D60` white point.
    pub const ACES_AP1_D60: Self = Self {
        red: [0.713, 0.293],
        green: [0.165, 0.830],
        blue: [0.128, 0.044],
        white: [0.32168, 0.33767],
    };

    /// Returns `true` when all 8 CIE `(x, y)` coordinates are finite.
    #[must_use]
    pub const fn is_finite(self) -> bool {
        self.red[0].is_finite()
            && self.red[1].is_finite()
            && self.green[0].is_finite()
            && self.green[1].is_finite()
            && self.blue[0].is_finite()
            && self.blue[1].is_finite()
            && self.white[0].is_finite()
            && self.white[1].is_finite()
    }

    const fn to_exr(self) -> Chromaticities {
        Chromaticities {
            red: Vec2(self.red[0], self.red[1]),
            green: Vec2(self.green[0], self.green[1]),
            blue: Vec2(self.blue[0], self.blue[1]),
            white: Vec2(self.white[0], self.white[1]),
        }
    }

    const fn from_exr(c: Chromaticities) -> Option<Self> {
        let converted = Self {
            red: [c.red.0, c.red.1],
            green: [c.green.0, c.green.1],
            blue: [c.blue.0, c.blue.1],
            white: [c.white.0, c.white.1],
        };
        if converted.is_finite() {
            Some(converted)
        } else {
            None
        }
    }
}

impl Default for ExrChromaticities {
    fn default() -> Self {
        Self::REC2020_D65
    }
}

/// Decoded `OpenEXR` (`.exr`) image in top-to-bottom row-major linear `[R, G, B]` floats.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedExrImage {
    /// Image width in pixels (`>= 1`).
    pub width: u32,
    /// Image height in pixels (`>= 1`).
    pub height: u32,
    /// Row-major top-to-bottom linear `[R, G, B]` finite float triples (unbounded HDR `> 1.0` and
    /// signed wide-gamut values preserved; grayscale `Y` layers replicated to `[y, y, y]`).
    pub pixels_linear_rgb: Vec<[f32; 3]>,
    /// Optional CIE 1931 chromaticities declared in the `OpenEXR` header (`None` when omitted or non-finite).
    pub chromaticities: Option<ExrChromaticities>,
}

/// Returns `true` when `bytes` begins with the canonical 4-byte `OpenEXR` magic signature.
#[must_use]
pub fn is_exr(bytes: &[u8]) -> bool {
    bytes.starts_with(&EXR_MAGIC_BYTES)
}

#[inline]
const fn sanitize_finite(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

#[inline]
fn sanitize_half16(v: f32) -> f16 {
    let finite = if v.is_finite() {
        v.clamp(-EXR_HALF16_MAX_FINITE, EXR_HALF16_MAX_FINITE)
    } else {
        0.0
    };
    f16::from_f32(finite)
}

fn validate_encode_request(
    pixels: &[[f32; 3]],
    width: u32,
    height: u32,
    chromaticities: Option<ExrChromaticities>,
) -> Result<(usize, usize, usize), PhotoEncodeError> {
    if width == 0 || height == 0 {
        return Err(PhotoEncodeError::Exr(format!(
            "OpenEXR dimensions must be positive, got {width}x{height}"
        )));
    }
    if width > MAX_EXR_DIMENSION || height > MAX_EXR_DIMENSION {
        return Err(PhotoEncodeError::DimensionsTooLarge { width, height });
    }
    let w = usize::try_from(width)
        .map_err(|_| PhotoEncodeError::DimensionsTooLarge { width, height })?;
    let h = usize::try_from(height)
        .map_err(|_| PhotoEncodeError::DimensionsTooLarge { width, height })?;
    let px_count = w
        .checked_mul(h)
        .filter(|&n| n <= MAX_EXR_PIXELS)
        .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?;
    if pixels.len() != px_count {
        return Err(PhotoEncodeError::BufferMismatch {
            width,
            height,
            expected: px_count,
            actual: pixels.len(),
        });
    }
    if let Some(chrm) = chromaticities
        && !chrm.is_finite()
    {
        return Err(PhotoEncodeError::Exr(
            "OpenEXR chromaticities must contain only finite coordinates".to_owned(),
        ));
    }
    Ok((w, h, px_count))
}

/// Encodes row-major top-to-bottom scene-linear `[R, G, B]` floats as a scanline `OpenEXR`
/// (`.exr`) image using the requested [`ExrSampleFormat`], [`ExrCompressionMode`], and optional
/// CIE 1931 [`ExrChromaticities`] header attribute.
///
/// Non-finite (`NaN`/`±Inf`) channel values are sanitized to `0.0`. Unbounded HDR (`> 1.0`) and
/// signed wide-gamut values are preserved (`Float32` preserves exact single-precision values;
/// `Half16` clamps finite inputs to `[-EXR_HALF16_MAX_FINITE, EXR_HALF16_MAX_FINITE]` before
/// binary16 rounding so extreme speculars never overflow to `±Inf`).
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] when dimensions are zero or exceed [`MAX_EXR_DIMENSION`] /
/// [`MAX_EXR_PIXELS`], `pixels.len() != width * height`, chromaticities contain non-finite values,
/// or `OpenEXR` serialization fails.
pub fn encode_linear_rgb_exr(
    pixels: &[[f32; 3]],
    width: u32,
    height: u32,
    sample_format: ExrSampleFormat,
    compression: ExrCompressionMode,
    chromaticities: Option<ExrChromaticities>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    let (width_px, height_px, px_count) =
        validate_encode_request(pixels, width, height, chromaticities)?;
    let encoding = compression.to_exr_encoding();
    let exr_chrm = chromaticities.map(ExrChromaticities::to_exr);
    let mut out = Cursor::new(Vec::new());

    match sample_format {
        ExrSampleFormat::Half16 => {
            let channels = SpecificChannels::rgb(|Vec2(col, row)| {
                let [red, green, blue] = pixels[row * width_px + col];
                (
                    sanitize_half16(red),
                    sanitize_half16(green),
                    sanitize_half16(blue),
                )
            });
            let mut image = Image::from_encoded_channels((width_px, height_px), encoding, channels);
            image.attributes.chromaticities = exr_chrm;
            write_exr_image(&image, px_count, &mut out)?;
        }
        ExrSampleFormat::Float32 => {
            let channels = SpecificChannels::rgb(|Vec2(col, row)| {
                let [red, green, blue] = pixels[row * width_px + col];
                (
                    sanitize_finite(red),
                    sanitize_finite(green),
                    sanitize_finite(blue),
                )
            });
            let mut image = Image::from_encoded_channels((width_px, height_px), encoding, channels);
            image.attributes.chromaticities = exr_chrm;
            write_exr_image(&image, px_count, &mut out)?;
        }
    }

    Ok(out.into_inner())
}

fn write_exr_image<'img, L>(
    image: &'img Image<L>,
    px_count: usize,
    out: &mut Cursor<Vec<u8>>,
) -> Result<(), PhotoEncodeError>
where
    L: exr::image::write::layers::WritableLayers<'img>,
{
    let writer = image.write();
    let write_res = if px_count < EXR_PARALLEL_MIN_PIXELS {
        writer.non_parallel().to_buffered(out)
    } else {
        writer.to_buffered(out)
    };
    write_res.map_err(|err| PhotoEncodeError::Exr(err.to_string()))
}

enum ExrChannelPlan {
    Rgb { red: Text, green: Text, blue: Text },
    Luminance { luma: Text },
}

fn find_channel_name(channels: &ChannelList, target: &[u8]) -> Option<Text> {
    if let Some(exact) = channels.list.iter().find(|ch| ch.name.as_slice() == target) {
        return Some(exact.name.clone());
    }
    channels
        .list
        .iter()
        .find(|ch| ch.name.as_slice().eq_ignore_ascii_case(target))
        .map(|ch| ch.name.clone())
}

fn resolve_channel_plan(channels: &ChannelList) -> Option<ExrChannelPlan> {
    if let (Some(red), Some(green), Some(blue)) = (
        find_channel_name(channels, CHANNEL_RED),
        find_channel_name(channels, CHANNEL_GREEN),
        find_channel_name(channels, CHANNEL_BLUE),
    ) && red != green
        && red != blue
        && green != blue
    {
        return Some(ExrChannelPlan::Rgb { red, green, blue });
    }
    find_channel_name(channels, CHANNEL_LUMA).map(|luma| ExrChannelPlan::Luminance { luma })
}

struct ValidatedExrLayer {
    width: u32,
    height: u32,
    px_count: usize,
    channel_plan: ExrChannelPlan,
}

fn validate_exr_headers(
    headers: &[Header],
    input_len: usize,
    prescanned: PrescannedExr,
    max_dim: u32,
    max_pixels: usize,
) -> Result<ValidatedExrLayer, PhotoEncodeError> {
    if headers.is_empty() {
        return Err(PhotoEncodeError::Exr(
            "OpenEXR container contains no image layers".to_owned(),
        ));
    }
    if headers.len() > MAX_EXR_LAYERS {
        return Err(PhotoEncodeError::Exr(format!(
            "OpenEXR layer count {} exceeds maximum {MAX_EXR_LAYERS}",
            headers.len()
        )));
    }
    let remaining_bytes = u64::try_from(input_len.saturating_sub(prescanned.header_end_offset))
        .map_err(|_| PhotoEncodeError::Exr("OpenEXR remaining byte count overflow".to_owned()))?;
    let max_chunks_u64 = u64::try_from(MAX_EXR_CHUNKS)
        .map_err(|_| PhotoEncodeError::Exr("OpenEXR max chunk bound overflow".to_owned()))?;
    let mut total_chunks = 0_u64;
    let mut total_chunk_overhead = 0_u64;
    for header in headers {
        let h_chunks = u64::try_from(header.chunk_count)
            .map_err(|_| PhotoEncodeError::Exr("OpenEXR chunk count overflow".to_owned()))?;
        total_chunks = total_chunks
            .checked_add(h_chunks)
            .filter(|&sum| sum <= max_chunks_u64)
            .ok_or_else(|| PhotoEncodeError::Exr("OpenEXR chunk count overflow".to_owned()))?;
        let hdr_min = if header.blocks.has_tiles() {
            EXR_TILE_CHUNK_HEADER_BYTES_U64
        } else {
            EXR_SCANLINE_CHUNK_HEADER_BYTES_U64
        } + if prescanned.is_multi_part {
            EXR_MULTIPART_CHUNK_PREFIX_BYTES_U64
        } else {
            0
        };
        let overhead = h_chunks
            .checked_mul(EXR_OFFSET_TABLE_ENTRY_BYTES_U64 + hdr_min)
            .ok_or_else(|| PhotoEncodeError::Exr("OpenEXR chunk overhead overflow".to_owned()))?;
        total_chunk_overhead = total_chunk_overhead
            .checked_add(overhead)
            .ok_or_else(|| PhotoEncodeError::Exr("OpenEXR chunk overhead overflow".to_owned()))?;
    }
    if total_chunk_overhead > remaining_bytes {
        return Err(PhotoEncodeError::Exr(format!(
            "OpenEXR chunk count {total_chunks} requires at least {total_chunk_overhead} bytes after headers, got {remaining_bytes}"
        )));
    }

    let mut matched: Option<(&Header, ExrChannelPlan)> = None;
    for header in headers {
        if header.deep {
            continue;
        }
        if let Some(plan) = resolve_channel_plan(&header.channels) {
            matched = Some((header, plan));
            break;
        }
    }
    let (header, channel_plan) = matched.ok_or_else(|| {
        PhotoEncodeError::Exr(
            "OpenEXR container has no flat RGB, RGBA, or Y luminance layer".to_owned(),
        )
    })?;

    validate_selected_header(
        header,
        channel_plan,
        remaining_bytes,
        total_chunk_overhead,
        max_dim,
        max_pixels,
    )
}

fn validate_selected_tiles(
    header: &Header,
    width: u32,
    height: u32,
    eff_max_dim_u64: u64,
    bpp_u64: u64,
) -> Result<(), PhotoEncodeError> {
    match header.blocks {
        BlockDescription::Tiles(tile_desc) => {
            let tile_width = u64::try_from(tile_desc.tile_size.width())
                .map_err(|_| PhotoEncodeError::DimensionsTooLarge { width, height })?;
            let tile_height = u64::try_from(tile_desc.tile_size.height())
                .map_err(|_| PhotoEncodeError::DimensionsTooLarge { width, height })?;
            let tile_bytes = tile_width
                .checked_mul(tile_height)
                .and_then(|area| area.checked_mul(bpp_u64));
            if tile_width == 0
                || tile_height == 0
                || tile_width > eff_max_dim_u64
                || tile_height > eff_max_dim_u64
                || tile_bytes.is_none_or(|b| b > MAX_EXR_TILE_BYTES_U64)
            {
                return Err(PhotoEncodeError::DimensionsTooLarge { width, height });
            }
        }
        BlockDescription::ScanLines => {
            let block_lines = u64::try_from(header.compression.scan_lines_per_block())
                .map_err(|_| PhotoEncodeError::DimensionsTooLarge { width, height })?
                .min(u64::from(height));
            let block_bytes = block_lines
                .checked_mul(u64::from(width))
                .and_then(|px| px.checked_mul(bpp_u64));
            if block_bytes.is_none_or(|b| b > MAX_EXR_TILE_BYTES_U64) {
                return Err(PhotoEncodeError::DimensionsTooLarge { width, height });
            }
        }
    }
    Ok(())
}

fn validate_selected_header(
    header: &Header,
    channel_plan: ExrChannelPlan,
    remaining_bytes: u64,
    total_chunk_overhead: u64,
    max_dim: u32,
    max_pixels: usize,
) -> Result<ValidatedExrLayer, PhotoEncodeError> {
    let raw_w = header.layer_size.width();
    let raw_h = header.layer_size.height();
    if raw_w == 0 || raw_h == 0 {
        return Err(PhotoEncodeError::Exr(format!(
            "OpenEXR layer dimensions must be positive, got {raw_w}x{raw_h}"
        )));
    }
    let layer_width = u64::try_from(raw_w)
        .map_err(|_| PhotoEncodeError::Exr("OpenEXR width conversion overflow".to_owned()))?;
    let layer_height = u64::try_from(raw_h)
        .map_err(|_| PhotoEncodeError::Exr("OpenEXR height conversion overflow".to_owned()))?;
    let eff_max_dim_u64 = u64::from(max_dim.min(MAX_EXR_DIMENSION));
    let eff_max_px_u64 = u64::try_from(max_pixels.min(MAX_EXR_PIXELS))
        .map_err(|_| PhotoEncodeError::Exr("OpenEXR max pixel bound overflow".to_owned()))?;
    if layer_width > eff_max_dim_u64 || layer_height > eff_max_dim_u64 {
        return Err(dimensions_too_large_u64(layer_width, layer_height));
    }
    let width = u32::try_from(layer_width)
        .map_err(|_| PhotoEncodeError::Exr("OpenEXR width conversion overflow".to_owned()))?;
    let height = u32::try_from(layer_height)
        .map_err(|_| PhotoEncodeError::Exr("OpenEXR height conversion overflow".to_owned()))?;
    let px_u64 = layer_width
        .checked_mul(layer_height)
        .filter(|&n| n <= eff_max_px_u64)
        .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?;
    if px_u64
        .checked_mul(EXR_OUTPUT_PIXEL_BYTES_U64)
        .is_none_or(|out_bytes| out_bytes > MAX_EXR_DECODED_BYTES_U64)
    {
        return Err(PhotoEncodeError::DimensionsTooLarge { width, height });
    }
    let px_count = usize::try_from(px_u64)
        .map_err(|_| PhotoEncodeError::DimensionsTooLarge { width, height })?;

    let channel_count = header.channels.list.len();
    if channel_count == 0 || channel_count > MAX_EXR_CHANNELS {
        return Err(PhotoEncodeError::Exr(format!(
            "OpenEXR channel count {channel_count} is outside 1..={MAX_EXR_CHANNELS}"
        )));
    }
    if header.channels.bytes_per_pixel == 0 {
        return Err(PhotoEncodeError::Exr(
            "OpenEXR layer declares zero bytes per pixel".to_owned(),
        ));
    }
    for ch in &header.channels.list {
        if ch.sampling != EXR_UNIT_SAMPLING {
            return Err(PhotoEncodeError::Exr(format!(
                "unsupported subsampled OpenEXR channel `{}` ({}x{})",
                ch.name,
                ch.sampling.x(),
                ch.sampling.y()
            )));
        }
    }
    let bpp_u64 = u64::try_from(header.channels.bytes_per_pixel)
        .map_err(|_| PhotoEncodeError::Exr("OpenEXR bytes-per-pixel overflow".to_owned()))?;
    let layer_bytes = px_u64
        .checked_mul(bpp_u64)
        .filter(|&b| b <= MAX_EXR_DECODED_BYTES_U64)
        .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?;
    if matches!(
        header.compression,
        Compression::DWAA(_) | Compression::DWAB(_) | Compression::HTJ2K32 | Compression::HTJ2K256
    ) {
        return Err(PhotoEncodeError::Exr(format!(
            "unsupported OpenEXR compression mode: {}",
            header.compression
        )));
    }
    if header.compression == Compression::Uncompressed {
        let min_uncompressed_bytes = total_chunk_overhead
            .checked_add(layer_bytes)
            .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?;
        if min_uncompressed_bytes > remaining_bytes {
            return Err(PhotoEncodeError::Exr(format!(
                "truncated uncompressed OpenEXR payload: need at least {min_uncompressed_bytes} bytes, got {remaining_bytes}"
            )));
        }
    }
    validate_selected_tiles(header, width, height, eff_max_dim_u64, bpp_u64)?;

    Ok(ValidatedExrLayer {
        width,
        height,
        px_count,
        channel_plan,
    })
}

/// Decodes an `OpenEXR` (`.exr`) byte slice into top-to-bottom row-major linear `[R, G, B]` floats
/// using the crate's default [`MAX_EXR_DIMENSION`], [`MAX_EXR_PIXELS`], and
/// [`MAX_EXR_DECODED_BYTES`] `OOM` guards.
///
/// Supports `HALF` (`f16`), `FLOAT` (`f32`), and `UINT` (`u32`) channels across `RGB`, `RGBA`,
/// and grayscale `Y` layers (both scanline and tiled flat images) for compression modes `0..=7`
/// (`Uncompressed`, `RLE`, `ZIP1`, `ZIP16`, `PIZ`, `PXR24`, `B44`, `B44A`). `DWAA` (`8`) and
/// `DWAB` (`9`) are rejected defensively due to upstream `exr 1.74.3` unbounded `DwaHeader`
/// `size_hint` and unchecked `dc_count * 2` / `ac_count * 2` overflow bugs, and `HTJ2K` (`10`/`11`)
/// is unsupported. Per the `OpenEXR` specification, `UINT` (`u32`) channels convert via raw
/// unnormalized `u32 as f32` (matching `exr::block::samples::FromNativeSample`).
///
/// A raw header and offset-table pre-scan validates magic/version/flags, header byte size,
/// `preview` payload lengths, non-inverted `dataWindow`/`displayWindow` bounds, layer/channel
/// counts, `u64` tiled `Singular`/`MipMap`/`RipMap` chunk counts, `8 MiB` single-tile/block caps,
/// `12 B/px` `[f32; 3]` output-buffer bytes, strict cross-part chunk-span non-overlap, and
/// conservative per-codec compressed payload floors before allocating the output pixel buffer.
/// Non-finite (`NaN`/`±Inf`) samples are sanitized to `0.0`, while unbounded HDR (`> 1.0`) and
/// signed wide-gamut linear values are preserved.
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] on invalid `OpenEXR` magic, malformed or inverted headers/chunks,
/// duplicate/overlapping chunk spans, unsupported compression modes (`DWAA`/`DWAB`/`HTJ2K`),
/// missing flat `RGB`/`RGBA`/`Y` layer, subsampled channels, truncated payloads, or
/// dimensions/memory exceeding `OOM` bounds.
pub fn decode_exr_to_linear_rgb(bytes: &[u8]) -> Result<DecodedExrImage, PhotoEncodeError> {
    decode_exr_to_linear_rgb_with_limits(bytes, MAX_EXR_DIMENSION, MAX_EXR_PIXELS)
}

fn decode_rgb_chunks(
    chunks: ExrBlockReader<Cursor<&[u8]>>,
    (red, green, blue): (Text, Text, Text),
    width_px: usize,
    px_count: usize,
) -> Result<(Vec<[f32; 3]>, Option<Chromaticities>), PhotoEncodeError> {
    let reader = exr_read()
        .no_deep_data()
        .largest_resolution_level()
        .specific_channels()
        .required::<f32>(red)
        .required::<f32>(green)
        .required::<f32>(blue)
        .collect_pixels(
            |_, _| Vec::<[f32; 3]>::new(),
            move |pixels, Vec2(col, row), (red_val, green_val, blue_val): (f32, f32, f32)| {
                if pixels.is_empty() {
                    pixels.resize(px_count, [0.0_f32; 3]);
                }
                if let Some(idx) = row
                    .checked_mul(width_px)
                    .and_then(|off| off.checked_add(col))
                    && let Some(slot) = pixels.get_mut(idx)
                {
                    *slot = [
                        sanitize_finite(red_val),
                        sanitize_finite(green_val),
                        sanitize_finite(blue_val),
                    ];
                }
            },
        )
        .first_valid_layer()
        .all_attributes();
    let image = if px_count < EXR_PARALLEL_MIN_PIXELS {
        reader.non_parallel().from_chunks(chunks)
    } else {
        reader.from_chunks(chunks)
    }
    .map_err(|err| PhotoEncodeError::Exr(err.to_string()))?;
    Ok((
        image.layer_data.channel_data.pixels,
        image.attributes.chromaticities,
    ))
}

fn decode_luma_chunks(
    chunks: ExrBlockReader<Cursor<&[u8]>>,
    luma: Text,
    width_px: usize,
    px_count: usize,
) -> Result<(Vec<[f32; 3]>, Option<Chromaticities>), PhotoEncodeError> {
    let reader = exr_read()
        .no_deep_data()
        .largest_resolution_level()
        .specific_channels()
        .required::<f32>(luma)
        .collect_pixels(
            |_, _| Vec::<[f32; 3]>::new(),
            move |pixels, Vec2(col, row), (luma_val,): (f32,)| {
                if pixels.is_empty() {
                    pixels.resize(px_count, [0.0_f32; 3]);
                }
                if let Some(idx) = row
                    .checked_mul(width_px)
                    .and_then(|off| off.checked_add(col))
                    && let Some(slot) = pixels.get_mut(idx)
                {
                    let clean = sanitize_finite(luma_val);
                    *slot = [clean, clean, clean];
                }
            },
        )
        .first_valid_layer()
        .all_attributes();
    let image = if px_count < EXR_PARALLEL_MIN_PIXELS {
        reader.non_parallel().from_chunks(chunks)
    } else {
        reader.from_chunks(chunks)
    }
    .map_err(|err| PhotoEncodeError::Exr(err.to_string()))?;
    Ok((
        image.layer_data.channel_data.pixels,
        image.attributes.chromaticities,
    ))
}

/// Decodes an `OpenEXR` (`.exr`) byte slice into linear `[R, G, B]` floats with caller-supplied
/// `max_dimension` and `max_pixels` ceilings (clamped above by [`MAX_EXR_DIMENSION`],
/// [`MAX_EXR_PIXELS`], and [`MAX_EXR_DECODED_BYTES`] for both raw layer bytes and the `12 B/px`
/// `[f32; 3]` output buffer), rejecting hostile or oversized headers before any allocation.
///
/// Per the `OpenEXR` specification, `UINT` (`u32`) channels convert via raw unnormalized
/// `u32 as f32` (matching `exr::block::samples::FromNativeSample`).
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] on invalid `OpenEXR` syntax, inverted windows, unsupported layer
/// layouts, truncated uncompressed payloads, or dimensions/memory exceeding the enforced limits.
pub fn decode_exr_to_linear_rgb_with_limits(
    bytes: &[u8],
    max_dimension: u32,
    max_pixels: usize,
) -> Result<DecodedExrImage, PhotoEncodeError> {
    let prescanned = prescan_exr_headers(bytes, max_dimension, max_pixels)?;

    let chunks = ExrBlockReader::read_from_buffered(Cursor::new(bytes), false)
        .map_err(|err| PhotoEncodeError::Exr(err.to_string()))?;
    let validated = validate_exr_headers(
        chunks.headers(),
        bytes.len(),
        prescanned,
        max_dimension,
        max_pixels,
    )?;
    let width_px =
        usize::try_from(validated.width).map_err(|_| PhotoEncodeError::DimensionsTooLarge {
            width: validated.width,
            height: validated.height,
        })?;
    let px_count = validated.px_count;

    let (pixels_linear_rgb, exr_chrm) = match validated.channel_plan {
        ExrChannelPlan::Rgb { red, green, blue } => {
            decode_rgb_chunks(chunks, (red, green, blue), width_px, px_count)?
        }
        ExrChannelPlan::Luminance { luma } => decode_luma_chunks(chunks, luma, width_px, px_count)?,
    };

    if pixels_linear_rgb.len() != px_count {
        return Err(PhotoEncodeError::Exr(format!(
            "OpenEXR decode produced {} pixels, expected {px_count}",
            pixels_linear_rgb.len()
        )));
    }

    Ok(DecodedExrImage {
        width: validated.width,
        height: validated.height,
        pixels_linear_rgb,
        chromaticities: exr_chrm.and_then(ExrChromaticities::from_exr),
    })
}
