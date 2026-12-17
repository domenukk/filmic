//! Zero-allocation raw `OpenEXR` 2.0 header pre-scanner executed before [`exr`] crate metadata
//! parsing.
//!
//! Enforces strict bounds on header byte size, version/feature flags (strictly rejecting deep
//! images and deep flags), layer/part count, attribute count, channel count, `preview` payload
//! lengths, `dataWindow` / `displayWindow` coordinate ordering (blocking inverted rectangles),
//! supported compression codes `0..=7` across both scanline and tiled parts (defensively rejecting
//! `DWAA`/`DWAB` due to upstream `exr 1.74.3` header overflow hazards and unsupported `HTJ2K`),
//! `u64` pixel and output-buffer byte footprints (`12 B/px` `[f32; 3]` output storage), single-tile
//! / scanline-block raw decompression byte caps (`MAX_EXR_TILE_BYTES = 8 MiB`), tiled
//! `Singular`/`MipMap`/`RipMap` chunk counts in checked `u64` (preventing 32-bit `wasm32` `usize`
//! overflow in upstream `compute_chunk_count`), and delegates offset-table + strict non-overlapping
//! chunk-span + exact `RLE` token-length validation to [`super::chunks`].

#![forbid(unsafe_code)]

use super::{
    EXR_MAGIC_BYTES, MAX_EXR_CHANNELS, MAX_EXR_CHUNKS, MAX_EXR_DECODED_BYTES, MAX_EXR_DIMENSION,
    MAX_EXR_LAYERS, MAX_EXR_PIXELS,
    chunks::{PartSummary, validate_all_offset_tables_and_chunks},
};
use crate::types::PhotoEncodeError;

/// Maximum total byte length of the `OpenEXR` header section (magic + version + all part headers).
pub(crate) const MAX_EXR_HEADER_BYTES: usize = 1024 * 1024;
/// Maximum uncompressed byte footprint of a single tile or scanline compression block (`8` MiB).
pub(crate) const MAX_EXR_TILE_BYTES: usize = 8 * 1024 * 1024;
pub(crate) const MAX_EXR_TILE_BYTES_U64: u64 = MAX_EXR_TILE_BYTES as u64;

const MAX_EXR_ATTRS_PER_HEADER: usize = 512;
const MAX_EXR_SHORT_NAME_LEN: usize = 31;
const MAX_EXR_LONG_NAME_LEN: usize = 255;

const EXR_VERSION_2: u8 = 2;
const EXR_VERSION_MASK: u32 = 0xFF;
const EXR_FLAG_SINGLE_TILED: u32 = 1 << 9;
const EXR_FLAG_LONG_NAMES: u32 = 1 << 10;
const EXR_FLAG_NON_IMAGE_DEEP: u32 = 1 << 11;
const EXR_FLAG_MULTI_PART: u32 = 1 << 12;
const EXR_RESERVED_FLAGS_MASK: u32 = !(EXR_VERSION_MASK
    | EXR_FLAG_SINGLE_TILED
    | EXR_FLAG_LONG_NAMES
    | EXR_FLAG_NON_IMAGE_DEEP
    | EXR_FLAG_MULTI_PART);

const EXR_PREAMBLE_BYTES: usize = 8;
const EXR_BOX2I_BYTES: usize = 16;
const EXR_TILEDESC_BYTES: usize = 9;
const EXR_COMPRESSION_BYTES: usize = 1;
pub(crate) const EXR_INT32_BYTES: usize = 4;
pub(crate) const EXR_UINT64_BYTES: usize = 8;
const EXR_CHANNEL_FIXED_BYTES: usize = 16;
const EXR_PREVIEW_HEADER_BYTES: usize = 8;
const EXR_PREVIEW_RGBA_BYTES: u64 = 4;

const EXR_SAMPLE_TYPE_UINT: i32 = 0;
const EXR_SAMPLE_TYPE_HALF: i32 = 1;
const EXR_SAMPLE_TYPE_FLOAT: i32 = 2;
const EXR_BYTES_HALF: u64 = 2;
const EXR_BYTES_32BIT: u64 = 4;

pub(crate) const EXR_COMP_UNCOMPRESSED: u8 = 0;
pub(crate) const EXR_COMP_RLE: u8 = 1;
pub(crate) const EXR_COMP_ZIP1: u8 = 2;
pub(crate) const EXR_COMP_ZIP16: u8 = 3;
pub(crate) const EXR_COMP_PIZ: u8 = 4;
pub(crate) const EXR_COMP_PXR24: u8 = 5;
pub(crate) const EXR_COMP_B44: u8 = 6;
pub(crate) const EXR_COMP_B44A: u8 = 7;
const EXR_COMP_DWAA: u8 = 8;
const EXR_COMP_DWAB: u8 = 9;
const EXR_COMP_HTJ2K256: u8 = 10;
const EXR_COMP_HTJ2K32: u8 = 11;

pub(crate) const EXR_LEVEL_MODE_SINGULAR: u8 = 0;
pub(crate) const EXR_LEVEL_MODE_MIPMAP: u8 = 1;
pub(crate) const EXR_LEVEL_MODE_RIPMAP: u8 = 2;
const EXR_ROUNDING_DOWN: u8 = 0;
const EXR_ROUNDING_UP: u8 = 1;
const EXR_LEVEL_MODE_MASK: u8 = 0x0F;
const EXR_ROUNDING_SHIFT: u32 = 4;

pub(crate) const EXR_OUTPUT_PIXEL_BYTES_U64: u64 = size_of::<[f32; 3]>() as u64;
pub(crate) const MAX_EXR_DECODED_BYTES_U64: u64 = MAX_EXR_DECODED_BYTES as u64;
const MAX_EXR_CHUNKS_U64: u64 = MAX_EXR_CHUNKS as u64;

const ATTR_DATA_WINDOW: &[u8] = b"dataWindow";
const ATTR_DISPLAY_WINDOW: &[u8] = b"displayWindow";
const ATTR_CHANNELS: &[u8] = b"channels";
const ATTR_COMPRESSION: &[u8] = b"compression";
const ATTR_TILES: &[u8] = b"tiles";
const ATTR_TYPE: &[u8] = b"type";
const ATTR_CHUNK_COUNT: &[u8] = b"chunkCount";

const TYPE_BOX2I: &[u8] = b"box2i";
const TYPE_CHLIST: &[u8] = b"chlist";
const TYPE_COMPRESSION: &[u8] = b"compression";
const TYPE_TILEDESC: &[u8] = b"tiledesc";
const TYPE_STRING: &[u8] = b"string";
const TYPE_INT: &[u8] = b"int";
const TYPE_PREVIEW: &[u8] = b"preview";

const BLOCK_TYPE_SCANLINE: &[u8] = b"scanlineimage";
const BLOCK_TYPE_TILED: &[u8] = b"tiledimage";
const BLOCK_TYPE_DEEP_SCANLINE: &[u8] = b"deepscanline";
const BLOCK_TYPE_DEEP_TILED: &[u8] = b"deeptile";

/// Summary returned by [`prescan_exr_headers`] after validating raw headers and chunks.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PrescannedExr {
    /// Byte offset immediately following the header terminator(s), where offset tables begin.
    pub(crate) header_end_offset: usize,
    /// `true` when the `OpenEXR` file carries the multi-part flag (`0x1000`).
    pub(crate) is_multi_part: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PrescannedBlockType {
    ScanLine,
    Tile,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct PrescannedTileDesc {
    pub(crate) tile_w: u32,
    pub(crate) tile_h: u32,
    pub(crate) level_mode: u8,
    pub(crate) round_up: bool,
}

#[derive(Debug, Clone, Copy)]
struct PrescanLimits {
    max_dim: u32,
    max_pixels: u64,
    max_name_len: usize,
    is_single_tiled: bool,
    is_multi_part: bool,
}

#[derive(Debug, Default)]
struct ParsedPartAttrs {
    data_window: Option<(i32, u64, u64)>,
    bytes_per_pixel: Option<u64>,
    compression_code: Option<u8>,
    tile_desc: Option<PrescannedTileDesc>,
    block_type: Option<PrescannedBlockType>,
    explicit_chunks: Option<u64>,
}

pub(crate) fn dimensions_too_large_u64(width: u64, height: u64) -> PhotoEncodeError {
    if let (Ok(w), Ok(h)) = (u32::try_from(width), u32::try_from(height)) {
        PhotoEncodeError::DimensionsTooLarge {
            width: w,
            height: h,
        }
    } else {
        PhotoEncodeError::Exr(format!(
            "OpenEXR dimensions {width}x{height} exceed 32-bit coordinate range"
        ))
    }
}

pub(crate) fn read_le_u16(
    slice: &[u8],
    offset: usize,
    label: &str,
) -> Result<u16, PhotoEncodeError> {
    let end = offset
        .checked_add(size_of::<u16>())
        .ok_or_else(|| PhotoEncodeError::Exr(format!("OpenEXR {label} offset overflow")))?;
    let raw = slice
        .get(offset..end)
        .ok_or_else(|| PhotoEncodeError::Exr(format!("truncated OpenEXR {label}")))?;
    let arr: [u8; 2] = raw
        .try_into()
        .map_err(|_| PhotoEncodeError::Exr(format!("invalid OpenEXR {label} byte slice")))?;
    Ok(u16::from_le_bytes(arr))
}

pub(crate) fn read_le_i32(
    slice: &[u8],
    offset: usize,
    label: &str,
) -> Result<i32, PhotoEncodeError> {
    let raw = slice
        .get(offset..offset + EXR_INT32_BYTES)
        .ok_or_else(|| PhotoEncodeError::Exr(format!("truncated OpenEXR {label}")))?;
    let arr: [u8; 4] = raw
        .try_into()
        .map_err(|_| PhotoEncodeError::Exr(format!("invalid OpenEXR {label} byte slice")))?;
    Ok(i32::from_le_bytes(arr))
}

pub(crate) fn read_le_u32(
    slice: &[u8],
    offset: usize,
    label: &str,
) -> Result<u32, PhotoEncodeError> {
    let raw = slice
        .get(offset..offset + EXR_INT32_BYTES)
        .ok_or_else(|| PhotoEncodeError::Exr(format!("truncated OpenEXR {label}")))?;
    let arr: [u8; 4] = raw
        .try_into()
        .map_err(|_| PhotoEncodeError::Exr(format!("invalid OpenEXR {label} byte slice")))?;
    Ok(u32::from_le_bytes(arr))
}

pub(crate) fn read_le_u64(
    slice: &[u8],
    offset: usize,
    label: &str,
) -> Result<u64, PhotoEncodeError> {
    let raw = slice
        .get(offset..offset + EXR_UINT64_BYTES)
        .ok_or_else(|| PhotoEncodeError::Exr(format!("truncated OpenEXR {label}")))?;
    let arr: [u8; 8] = raw
        .try_into()
        .map_err(|_| PhotoEncodeError::Exr(format!("invalid OpenEXR {label} byte slice")))?;
    Ok(u64::from_le_bytes(arr))
}

fn read_nul_terminated<'a>(
    bytes: &'a [u8],
    cursor: &mut usize,
    limit: usize,
    max_len: usize,
    label: &str,
) -> Result<&'a [u8], PhotoEncodeError> {
    let start = *cursor;
    if start >= limit {
        return Err(PhotoEncodeError::Exr(format!(
            "truncated or oversized OpenEXR header before {label}"
        )));
    }
    let search_end = start.saturating_add(max_len + 1).min(limit);
    let rel_nul = bytes[start..search_end]
        .iter()
        .position(|&byte| byte == 0)
        .ok_or_else(|| {
            PhotoEncodeError::Exr(format!("unterminated or overlong OpenEXR {label}"))
        })?;
    if rel_nul == 0 || rel_nul > max_len {
        return Err(PhotoEncodeError::Exr(format!(
            "invalid OpenEXR {label} length {rel_nul}"
        )));
    }
    *cursor = start + rel_nul + 1;
    Ok(&bytes[start..start + rel_nul])
}

fn validate_preview_attr(val: &[u8]) -> Result<(), PhotoEncodeError> {
    if val.len() < EXR_PREVIEW_HEADER_BYTES {
        return Err(PhotoEncodeError::Exr(format!(
            "truncated OpenEXR preview attribute ({} bytes)",
            val.len()
        )));
    }
    let preview_w = u64::from(read_le_u32(val, 0, "preview width")?);
    let preview_h = u64::from(read_le_u32(val, 4, "preview height")?);
    let expected_rgba_bytes = preview_w
        .checked_mul(preview_h)
        .and_then(|px| px.checked_mul(EXR_PREVIEW_RGBA_BYTES))
        .ok_or_else(|| PhotoEncodeError::Exr("OpenEXR preview dimensions overflow".to_owned()))?;
    let actual_rgba_bytes = u64::try_from(val.len() - EXR_PREVIEW_HEADER_BYTES)
        .map_err(|_| PhotoEncodeError::Exr("OpenEXR preview byte length overflow".to_owned()))?;
    if expected_rgba_bytes != actual_rgba_bytes {
        return Err(PhotoEncodeError::Exr(format!(
            "OpenEXR preview payload mismatch: declared {preview_w}x{preview_h} ({expected_rgba_bytes} B), got {actual_rgba_bytes} B"
        )));
    }
    Ok(())
}

fn parse_box2i_bounds(val: &[u8], label: &str) -> Result<(i32, u64, u64), PhotoEncodeError> {
    if val.len() != EXR_BOX2I_BYTES {
        return Err(PhotoEncodeError::Exr(format!(
            "invalid OpenEXR {label} byte size {}",
            val.len()
        )));
    }
    let x_min = read_le_i32(val, 0, label)?;
    let y_min = read_le_i32(val, 4, label)?;
    let x_max = read_le_i32(val, 8, label)?;
    let y_max = read_le_i32(val, 12, label)?;
    if x_min > x_max || y_min > y_max {
        return Err(PhotoEncodeError::Exr(format!(
            "inverted OpenEXR {label}: ({x_min}, {y_min})..({x_max}, {y_max})"
        )));
    }
    let width_i64 = i64::from(x_max) - i64::from(x_min) + 1;
    let height_i64 = i64::from(y_max) - i64::from(y_min) + 1;
    let width = u64::try_from(width_i64)
        .map_err(|_| PhotoEncodeError::Exr(format!("invalid OpenEXR {label} width")))?;
    let height = u64::try_from(height_i64)
        .map_err(|_| PhotoEncodeError::Exr(format!("invalid OpenEXR {label} height")))?;
    Ok((y_min, width, height))
}

fn parse_chlist_summary(val: &[u8]) -> Result<u64, PhotoEncodeError> {
    let mut pos = 0_usize;
    let mut count = 0_usize;
    let mut bytes_per_pixel = 0_u64;
    let mut saw_end = false;
    while pos < val.len() {
        if val[pos] == 0 {
            pos += 1;
            saw_end = true;
            break;
        }
        if count >= MAX_EXR_CHANNELS {
            return Err(PhotoEncodeError::Exr(format!(
                "OpenEXR channel count exceeds maximum {MAX_EXR_CHANNELS}"
            )));
        }
        let _name = read_nul_terminated(
            val,
            &mut pos,
            val.len(),
            MAX_EXR_LONG_NAME_LEN,
            "channel name",
        )?;
        let entry_end = pos
            .checked_add(EXR_CHANNEL_FIXED_BYTES)
            .filter(|&end| end <= val.len())
            .ok_or_else(|| PhotoEncodeError::Exr("truncated OpenEXR channel entry".to_owned()))?;
        let pixel_type = read_le_i32(val, pos, "channel pixel type")?;
        let sample_bytes = match pixel_type {
            EXR_SAMPLE_TYPE_HALF => EXR_BYTES_HALF,
            EXR_SAMPLE_TYPE_UINT | EXR_SAMPLE_TYPE_FLOAT => EXR_BYTES_32BIT,
            other => {
                return Err(PhotoEncodeError::Exr(format!(
                    "invalid OpenEXR channel sample type {other}"
                )));
            }
        };
        let p_linear = val[pos + 4];
        if p_linear > 1 {
            return Err(PhotoEncodeError::Exr(format!(
                "invalid OpenEXR channel linearity flag {p_linear}"
            )));
        }
        let x_sampling = read_le_i32(val, pos + 8, "channel x sampling")?;
        let y_sampling = read_le_i32(val, pos + 12, "channel y sampling")?;
        if x_sampling <= 0 || y_sampling <= 0 {
            return Err(PhotoEncodeError::Exr(format!(
                "non-positive OpenEXR channel sampling ({x_sampling}x{y_sampling})"
            )));
        }
        bytes_per_pixel = bytes_per_pixel
            .checked_add(sample_bytes)
            .ok_or_else(|| PhotoEncodeError::Exr("OpenEXR bytes-per-pixel overflow".to_owned()))?;
        pos = entry_end;
        count += 1;
    }
    if !saw_end || pos != val.len() || count == 0 {
        return Err(PhotoEncodeError::Exr(
            "malformed or empty OpenEXR channel list".to_owned(),
        ));
    }
    Ok(bytes_per_pixel)
}

fn parse_tiledesc(val: &[u8], max_dim: u32) -> Result<PrescannedTileDesc, PhotoEncodeError> {
    if val.len() != EXR_TILEDESC_BYTES {
        return Err(PhotoEncodeError::Exr(format!(
            "invalid OpenEXR tiles attribute length {}",
            val.len()
        )));
    }
    let tile_w = read_le_u32(val, 0, "tile xSize")?;
    let tile_h = read_le_u32(val, 4, "tile ySize")?;
    let mode = val[8];
    let level_mode = mode & EXR_LEVEL_MODE_MASK;
    let rounding = mode >> EXR_ROUNDING_SHIFT;
    if tile_w == 0 || tile_h == 0 {
        return Err(PhotoEncodeError::Exr(format!(
            "OpenEXR tile dimensions must be positive, got {tile_w}x{tile_h}"
        )));
    }
    if level_mode > EXR_LEVEL_MODE_RIPMAP {
        return Err(PhotoEncodeError::Exr(format!(
            "invalid OpenEXR tile level mode {level_mode}"
        )));
    }
    let round_up = match rounding {
        EXR_ROUNDING_DOWN => false,
        EXR_ROUNDING_UP => true,
        other => {
            return Err(PhotoEncodeError::Exr(format!(
                "invalid OpenEXR tile rounding mode {other}"
            )));
        }
    };
    if tile_w > max_dim || tile_h > max_dim {
        return Err(PhotoEncodeError::DimensionsTooLarge {
            width: tile_w,
            height: tile_h,
        });
    }
    Ok(PrescannedTileDesc {
        tile_w,
        tile_h,
        level_mode,
        round_up,
    })
}

pub(crate) const fn level_count_u64(round_up: bool, full_res: u64) -> u32 {
    if full_res <= 1 {
        return 1;
    }
    let log2 = if round_up {
        (full_res - 1).ilog2() + 1
    } else {
        full_res.ilog2()
    };
    log2 + 1
}

pub(crate) const fn level_size_u64(round_up: bool, full_res: u64, level_index: u32) -> u64 {
    if level_index >= 63 {
        return 1;
    }
    let divisor = 1_u64 << level_index;
    let scaled = if round_up {
        full_res.div_ceil(divisor)
    } else {
        full_res / divisor
    };
    if scaled == 0 { 1 } else { scaled }
}

/// Validates that `comp_code` is a supported `OpenEXR` 2.0 compression algorithm (`0..=7`) and
/// returns its scanline block height.
///
/// Strictly rejects `DWAA` (`8`) and `DWAB` (`9`) across both scanline and tiled layers because
/// upstream `exr 1.74.3` trusts attacker-controlled `DwaHeader` `unknown_uncompressed_size` /
/// `dc_count` / `ac_count` fields without bounds checks, and rejects unsupported `HTJ2K` (`10`/`11`).
fn validate_supported_compression_code(comp_code: u8) -> Result<u64, PhotoEncodeError> {
    match comp_code {
        EXR_COMP_UNCOMPRESSED | EXR_COMP_RLE | EXR_COMP_ZIP1 => Ok(1),
        EXR_COMP_ZIP16 | EXR_COMP_PXR24 => Ok(16),
        EXR_COMP_PIZ | EXR_COMP_B44 | EXR_COMP_B44A => Ok(32),
        EXR_COMP_DWAA | EXR_COMP_DWAB => Err(PhotoEncodeError::Exr(format!(
            "unsupported OpenEXR DWA compression code {comp_code} (disabled defensively against upstream header overflow hazards)"
        ))),
        EXR_COMP_HTJ2K256 | EXR_COMP_HTJ2K32 => Err(PhotoEncodeError::Exr(format!(
            "unsupported OpenEXR HTJ2K compression code {comp_code}"
        ))),
        other => Err(PhotoEncodeError::Exr(format!(
            "unsupported OpenEXR compression code {other}"
        ))),
    }
}

fn compute_tiled_chunk_count_checked(
    width: u64,
    height: u64,
    tiles: PrescannedTileDesc,
) -> Result<u64, PhotoEncodeError> {
    let tw = u64::from(tiles.tile_w);
    let th = u64::from(tiles.tile_h);
    let max_chunks = MAX_EXR_CHUNKS_U64.min(u64::from(u32::MAX));
    let mut sum = 0_u64;

    let mut add_level = |lw: u64, lh: u64| -> Result<(), PhotoEncodeError> {
        let count = lw
            .div_ceil(tw)
            .checked_mul(lh.div_ceil(th))
            .ok_or_else(|| PhotoEncodeError::Exr("OpenEXR tile chunk count overflow".to_owned()))?;
        sum = sum
            .checked_add(count)
            .filter(|&total| total <= max_chunks)
            .ok_or_else(|| {
                PhotoEncodeError::Exr(format!(
                    "OpenEXR tile chunk count exceeds safe limit {max_chunks}"
                ))
            })?;
        Ok(())
    };

    match tiles.level_mode {
        EXR_LEVEL_MODE_SINGULAR => add_level(width, height)?,
        EXR_LEVEL_MODE_MIPMAP => {
            let levels = level_count_u64(tiles.round_up, width.max(height));
            for lv in 0..levels {
                add_level(
                    level_size_u64(tiles.round_up, width, lv),
                    level_size_u64(tiles.round_up, height, lv),
                )?;
            }
        }
        EXR_LEVEL_MODE_RIPMAP => {
            let x_levels = level_count_u64(tiles.round_up, width);
            let y_levels = level_count_u64(tiles.round_up, height);
            for ly in 0..y_levels {
                let lh = level_size_u64(tiles.round_up, height, ly);
                for lx in 0..x_levels {
                    let lw = level_size_u64(tiles.round_up, width, lx);
                    add_level(lw, lh)?;
                }
            }
        }
        other => {
            return Err(PhotoEncodeError::Exr(format!(
                "invalid OpenEXR tile level mode {other}"
            )));
        }
    }

    Ok(sum)
}

fn validate_data_window_bounds(
    width: u64,
    height: u64,
    limits: PrescanLimits,
) -> Result<u64, PhotoEncodeError> {
    if width > u64::from(limits.max_dim) || height > u64::from(limits.max_dim) {
        return Err(dimensions_too_large_u64(width, height));
    }
    let px_count = width
        .checked_mul(height)
        .filter(|&px| px <= limits.max_pixels)
        .ok_or_else(|| dimensions_too_large_u64(width, height))?;
    if px_count
        .checked_mul(EXR_OUTPUT_PIXEL_BYTES_U64)
        .is_none_or(|out_bytes| out_bytes > MAX_EXR_DECODED_BYTES_U64)
    {
        return Err(dimensions_too_large_u64(width, height));
    }
    Ok(px_count)
}

fn record_part_attribute(
    attrs: &mut ParsedPartAttrs,
    attr_name: &[u8],
    attr_type: &[u8],
    val: &[u8],
    limits: PrescanLimits,
) -> Result<(), PhotoEncodeError> {
    if attr_type == TYPE_PREVIEW {
        validate_preview_attr(val)?;
        return Ok(());
    }
    match (attr_name, attr_type) {
        (ATTR_DATA_WINDOW, TYPE_BOX2I) => {
            let (y_min, w, h) = parse_box2i_bounds(val, "dataWindow")?;
            let _px = validate_data_window_bounds(w, h, limits)?;
            attrs.data_window = Some((y_min, w, h));
        }
        (ATTR_DISPLAY_WINDOW, TYPE_BOX2I) => {
            let _disp = parse_box2i_bounds(val, "displayWindow")?;
        }
        (ATTR_CHANNELS, TYPE_CHLIST) => {
            attrs.bytes_per_pixel = Some(parse_chlist_summary(val)?);
        }
        (ATTR_COMPRESSION, TYPE_COMPRESSION) => {
            if val.len() != EXR_COMPRESSION_BYTES {
                return Err(PhotoEncodeError::Exr(format!(
                    "invalid OpenEXR compression attribute length {}",
                    val.len()
                )));
            }
            attrs.compression_code = Some(val[0]);
        }
        (ATTR_TILES, TYPE_TILEDESC) => {
            attrs.tile_desc = Some(parse_tiledesc(val, limits.max_dim)?);
        }
        (ATTR_TYPE, TYPE_STRING) => {
            attrs.block_type = Some(match val {
                BLOCK_TYPE_SCANLINE => PrescannedBlockType::ScanLine,
                BLOCK_TYPE_TILED => PrescannedBlockType::Tile,
                BLOCK_TYPE_DEEP_SCANLINE | BLOCK_TYPE_DEEP_TILED => {
                    return Err(PhotoEncodeError::Exr(
                        "unsupported OpenEXR deep image layer".to_owned(),
                    ));
                }
                _ => {
                    return Err(PhotoEncodeError::Exr(
                        "unsupported OpenEXR part block type".to_owned(),
                    ));
                }
            });
        }
        (ATTR_CHUNK_COUNT, TYPE_INT) => {
            if val.len() != EXR_INT32_BYTES {
                return Err(PhotoEncodeError::Exr(
                    "invalid OpenEXR chunkCount attribute length".to_owned(),
                ));
            }
            let raw_chunks = read_le_i32(val, 0, "chunkCount")?;
            let chunks_u64 = u64::try_from(raw_chunks).map_err(|_| {
                PhotoEncodeError::Exr(format!("negative OpenEXR chunkCount {raw_chunks}"))
            })?;
            if chunks_u64 > MAX_EXR_CHUNKS_U64 {
                return Err(PhotoEncodeError::Exr(format!(
                    "OpenEXR chunkCount {chunks_u64} exceeds safe limit {MAX_EXR_CHUNKS}"
                )));
            }
            attrs.explicit_chunks = Some(chunks_u64);
        }
        _ => {}
    }
    Ok(())
}

fn parse_part_attributes(
    bytes: &[u8],
    cursor: &mut usize,
    header_limit: usize,
    limits: PrescanLimits,
) -> Result<ParsedPartAttrs, PhotoEncodeError> {
    let mut attrs = ParsedPartAttrs::default();
    let mut attr_count = 0_usize;
    let mut saw_header_end = false;

    while *cursor < header_limit {
        if bytes[*cursor] == 0 {
            *cursor += 1;
            saw_header_end = true;
            break;
        }
        if attr_count >= MAX_EXR_ATTRS_PER_HEADER {
            return Err(PhotoEncodeError::Exr(format!(
                "OpenEXR header exceeds {MAX_EXR_ATTRS_PER_HEADER} attributes"
            )));
        }
        attr_count += 1;

        let attr_name = read_nul_terminated(
            bytes,
            cursor,
            header_limit,
            limits.max_name_len,
            "attr name",
        )?;
        let attr_type = read_nul_terminated(
            bytes,
            cursor,
            header_limit,
            limits.max_name_len,
            "attr type",
        )?;
        if *cursor + EXR_INT32_BYTES > header_limit {
            return Err(PhotoEncodeError::Exr(
                "truncated or oversized OpenEXR header before attribute length".to_owned(),
            ));
        }
        let raw_size = read_le_i32(bytes, *cursor, "attribute length")?;
        *cursor += EXR_INT32_BYTES;
        let attr_size = usize::try_from(raw_size).map_err(|_| {
            PhotoEncodeError::Exr(format!("negative OpenEXR attribute length {raw_size}"))
        })?;
        let val_end = cursor
            .checked_add(attr_size)
            .filter(|&end| end <= header_limit)
            .ok_or_else(|| {
                PhotoEncodeError::Exr(format!(
                    "OpenEXR header exceeds {MAX_EXR_HEADER_BYTES}-byte limit or is truncated"
                ))
            })?;
        let val = &bytes[*cursor..val_end];
        *cursor = val_end;
        record_part_attribute(&mut attrs, attr_name, attr_type, val, limits)?;
    }

    if !saw_header_end {
        return Err(PhotoEncodeError::Exr(format!(
            "unterminated or oversized OpenEXR header (limit {MAX_EXR_HEADER_BYTES} bytes)"
        )));
    }
    Ok(attrs)
}

fn finalize_part_summary(
    attrs: &ParsedPartAttrs,
    limits: PrescanLimits,
) -> Result<PartSummary, PhotoEncodeError> {
    let (y_min, width, height) = attrs
        .data_window
        .ok_or_else(|| PhotoEncodeError::Exr("missing OpenEXR dataWindow attribute".to_owned()))?;
    let px_count = validate_data_window_bounds(width, height, limits)?;
    let bpp = attrs
        .bytes_per_pixel
        .ok_or_else(|| PhotoEncodeError::Exr("missing OpenEXR channels attribute".to_owned()))?;
    let comp_code = attrs
        .compression_code
        .ok_or_else(|| PhotoEncodeError::Exr("missing OpenEXR compression attribute".to_owned()))?;
    let lines_per_block = validate_supported_compression_code(comp_code)?;

    let is_tiled = match attrs.block_type {
        Some(PrescannedBlockType::Tile) => true,
        Some(PrescannedBlockType::ScanLine) => false,
        None => limits.is_single_tiled,
    };

    let layer_bytes = px_count
        .checked_mul(bpp)
        .filter(|&total| total <= MAX_EXR_DECODED_BYTES_U64)
        .ok_or_else(|| dimensions_too_large_u64(width, height))?;

    let (chunk_count, max_block_bytes, resolved_tiles) = if is_tiled {
        let tiles = attrs
            .tile_desc
            .ok_or_else(|| PhotoEncodeError::Exr("missing OpenEXR tiles attribute".to_owned()))?;
        let tile_bytes = u64::from(tiles.tile_w)
            .checked_mul(u64::from(tiles.tile_h))
            .and_then(|area| area.checked_mul(bpp))
            .filter(|&bytes_needed| bytes_needed <= MAX_EXR_TILE_BYTES_U64)
            .ok_or_else(|| dimensions_too_large_u64(width, height))?;
        (
            compute_tiled_chunk_count_checked(width, height, tiles)?,
            tile_bytes,
            Some(tiles),
        )
    } else {
        let count = height.div_ceil(lines_per_block);
        if count > MAX_EXR_CHUNKS_U64 {
            return Err(PhotoEncodeError::Exr(format!(
                "OpenEXR scanline chunk count {count} exceeds safe limit {MAX_EXR_CHUNKS}"
            )));
        }
        let block_lines = lines_per_block.min(height);
        let block_bytes = block_lines
            .checked_mul(width)
            .and_then(|px| px.checked_mul(bpp))
            .filter(|&bytes_needed| bytes_needed <= MAX_EXR_TILE_BYTES_U64)
            .ok_or_else(|| dimensions_too_large_u64(width, height))?;
        (count, block_bytes, None)
    };

    if let Some(declared) = attrs.explicit_chunks
        && declared != chunk_count
    {
        return Err(PhotoEncodeError::Exr(format!(
            "OpenEXR chunkCount ({declared}) does not match computed chunk count ({chunk_count})"
        )));
    }

    Ok(PartSummary {
        chunk_count,
        width,
        height,
        y_min,
        lines_per_block,
        bpp,
        tiles: resolved_tiles,
        comp_code,
        layer_bytes,
        max_block_bytes,
    })
}

fn parse_exr_preamble(
    bytes: &[u8],
    max_dimension: u32,
    max_pixels: usize,
) -> Result<PrescanLimits, PhotoEncodeError> {
    if bytes.len() < EXR_PREAMBLE_BYTES || !bytes.starts_with(&EXR_MAGIC_BYTES) {
        return Err(PhotoEncodeError::Exr(
            "invalid or truncated OpenEXR magic header".to_owned(),
        ));
    }
    let version_and_flags = read_le_u32(bytes, 4, "version and flags")?;
    let version = u8::try_from(version_and_flags & EXR_VERSION_MASK)
        .map_err(|_| PhotoEncodeError::Exr("invalid OpenEXR version byte".to_owned()))?;
    if version != EXR_VERSION_2 {
        return Err(PhotoEncodeError::Exr(format!(
            "unsupported OpenEXR format version {version} (expected {EXR_VERSION_2})"
        )));
    }
    if (version_and_flags & EXR_RESERVED_FLAGS_MASK) != 0 {
        return Err(PhotoEncodeError::Exr(
            "unsupported OpenEXR feature flags".to_owned(),
        ));
    }
    if (version_and_flags & EXR_FLAG_NON_IMAGE_DEEP) != 0 {
        return Err(PhotoEncodeError::Exr(
            "unsupported OpenEXR deep data flag".to_owned(),
        ));
    }
    let is_single_tiled = (version_and_flags & EXR_FLAG_SINGLE_TILED) != 0;
    let has_long_names = (version_and_flags & EXR_FLAG_LONG_NAMES) != 0;
    let is_multi_part = (version_and_flags & EXR_FLAG_MULTI_PART) != 0;
    if is_single_tiled && is_multi_part {
        return Err(PhotoEncodeError::Exr(
            "invalid OpenEXR single-tile feature flag combination".to_owned(),
        ));
    }
    let eff_max_px = u64::try_from(max_pixels.min(MAX_EXR_PIXELS))
        .map_err(|_| PhotoEncodeError::Exr("OpenEXR max pixel bound overflow".to_owned()))?;
    Ok(PrescanLimits {
        max_dim: max_dimension.min(MAX_EXR_DIMENSION),
        max_pixels: eff_max_px,
        max_name_len: if has_long_names {
            MAX_EXR_LONG_NAME_LEN
        } else {
            MAX_EXR_SHORT_NAME_LEN
        },
        is_single_tiled,
        is_multi_part,
    })
}

/// Performs a structural, offset-table, chunk-header, strict non-overlap, short-seek desync,
/// `RLE` token-length, `PIZ` Huffman header, and `OOM`-bound pre-scan of raw `OpenEXR` bytes
/// before passing them to [`exr::block::reader::Reader::read_from_buffered`].
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] on invalid magic/version/flags, deep data flags/layers, truncated
/// or oversized headers, malformed `preview` attributes, inverted `dataWindow`/`displayWindow`
/// bounds, unsupported compression modes (`DWAA`/`DWAB`/`HTJ2K`), excessive dimensions/pixel
/// counts/channels/tiles/block bytes, `u64` chunk-count overflow, out-of-bounds/empty/duplicate/
/// overlapping chunks, `1..=15`-byte level-0 short-seek desync gaps, out-of-bounds scanline/tile
/// chunk coordinates, `RLE` overshoot/undershoot tokens, `PIZ` Huffman `bit_count` overflow, or
/// compressed payload totals below mathematically sound codec floors.
pub(crate) fn prescan_exr_headers(
    bytes: &[u8],
    max_dimension: u32,
    max_pixels: usize,
) -> Result<PrescannedExr, PhotoEncodeError> {
    let limits = parse_exr_preamble(bytes, max_dimension, max_pixels)?;
    let header_limit = bytes.len().min(MAX_EXR_HEADER_BYTES);
    let mut cursor = EXR_PREAMBLE_BYTES;
    let mut parts: [Option<PartSummary>; MAX_EXR_LAYERS] = [None; MAX_EXR_LAYERS];
    let mut part_count = 0_usize;
    let mut total_chunks = 0_u64;
    let mut saw_multipart_end = !limits.is_multi_part;

    loop {
        if limits.is_multi_part {
            if cursor >= header_limit {
                return Err(PhotoEncodeError::Exr(format!(
                    "unterminated or oversized OpenEXR multi-part header (limit {MAX_EXR_HEADER_BYTES} bytes)"
                )));
            }
            if bytes[cursor] == 0 {
                cursor += 1;
                saw_multipart_end = true;
                break;
            }
        }
        if part_count >= MAX_EXR_LAYERS {
            return Err(PhotoEncodeError::Exr(format!(
                "OpenEXR layer count exceeds maximum {MAX_EXR_LAYERS}"
            )));
        }
        let attrs = parse_part_attributes(bytes, &mut cursor, header_limit, limits)?;
        let summary = finalize_part_summary(&attrs, limits)?;
        total_chunks = total_chunks
            .checked_add(summary.chunk_count)
            .filter(|&sum| sum <= MAX_EXR_CHUNKS_U64)
            .ok_or_else(|| {
                PhotoEncodeError::Exr(format!(
                    "OpenEXR total chunk count exceeds safe limit {MAX_EXR_CHUNKS}"
                ))
            })?;
        parts[part_count] = Some(summary);
        part_count += 1;
        if !limits.is_multi_part {
            break;
        }
    }

    if !saw_multipart_end || part_count == 0 {
        return Err(PhotoEncodeError::Exr(
            "OpenEXR container contains no valid image headers".to_owned(),
        ));
    }

    validate_all_offset_tables_and_chunks(
        bytes,
        &parts[..part_count],
        limits.is_multi_part,
        cursor,
        total_chunks,
    )?;

    Ok(PrescannedExr {
        header_end_offset: cursor,
        is_multi_part: limits.is_multi_part,
    })
}
