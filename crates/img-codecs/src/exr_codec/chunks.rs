//! Zero-allocation `OpenEXR` 2.0 offset-table, chunk-header, all-codec coordinate, `RLE`
//! token-length, `PIZ` Huffman header, and upstream short-seek desync validation with strict
//! cross-part span non-overlap enforcement and mathematically sound per-codec compressed-size
//! floors.

#![forbid(unsafe_code)]

use super::{
    MAX_EXR_LAYERS,
    prescan::{
        EXR_COMP_B44, EXR_COMP_B44A, EXR_COMP_PIZ, EXR_COMP_PXR24, EXR_COMP_RLE,
        EXR_COMP_UNCOMPRESSED, EXR_COMP_ZIP1, EXR_COMP_ZIP16, EXR_INT32_BYTES,
        EXR_LEVEL_MODE_MIPMAP, EXR_LEVEL_MODE_RIPMAP, EXR_LEVEL_MODE_SINGULAR, EXR_UINT64_BYTES,
        PrescannedTileDesc, level_count_u64, level_size_u64, read_le_i32, read_le_u16, read_le_u32,
        read_le_u64,
    },
};
use crate::types::PhotoEncodeError;

const EXR_OFFSET_TABLE_ENTRY_BYTES_U64: u64 = size_of::<u64>() as u64;
const EXR_SCANLINE_CHUNK_HEADER_BYTES: u64 = 8;
const EXR_TILE_CHUNK_HEADER_BYTES: u64 = 20;
const EXR_MULTIPART_CHUNK_PREFIX_BYTES: u64 = 4;
const EXR_MAX_LEVEL_INDEX: i32 = 31;

/// Upper bound (exclusive) of the upstream `exr 1.74.3` `Tracking::seek_read_to` double-increment
/// bug (`if delta > 0 && delta < 16 { skip_bytes(self, delta)?; self.position += delta; }`).
const EXR_UPSTREAM_SHORT_SEEK_BUG_LIMIT: u64 = 16;

const PIZ_BITMAP_SIZE: u16 = 8_192;
const PIZ_BITMAP_RANGE_BYTES: usize = 4;
const PIZ_HUFFMAN_HEADER_BYTES: usize = 20;
const PIZ_HUFFMAN_ENCODING_TABLE_SIZE: u32 = 65_537;
const PIZ_HUFFMAN_MAX_BIT_COUNT: u32 = i32::MAX as u32;
const PIZ_HUFFMAN_BITS_PER_BYTE: u64 = 8;

const RLE_MAX_CONSERVATIVE_RATIO: u64 = 128;
const ZIP_MAX_CONSERVATIVE_RATIO: u64 = 1_032;
const PIZ_MAX_CONSERVATIVE_RATIO: u64 = 512;
const PXR24_MAX_CONSERVATIVE_RATIO: u64 = 1_400;
const B44_MAX_CONSERVATIVE_RATIO: u64 = 16;

/// Validated per-part structural summary collected during flat header pre-scan.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PartSummary {
    pub(crate) chunk_count: u64,
    pub(crate) width: u64,
    pub(crate) height: u64,
    pub(crate) y_min: i32,
    pub(crate) lines_per_block: u64,
    pub(crate) bpp: u64,
    pub(crate) tiles: Option<PrescannedTileDesc>,
    pub(crate) comp_code: u8,
    pub(crate) layer_bytes: u64,
    pub(crate) max_block_bytes: u64,
}

#[derive(Debug, Clone, Copy)]
struct ChunkSpanInfo {
    start: u64,
    end: u64,
    data_size: u64,
    is_level_zero: bool,
}

const fn min_compressed_payload_bytes(comp_code: u8, layer_bytes: u64) -> u64 {
    match comp_code {
        EXR_COMP_UNCOMPRESSED => layer_bytes,
        EXR_COMP_RLE => layer_bytes / RLE_MAX_CONSERVATIVE_RATIO,
        EXR_COMP_ZIP1 | EXR_COMP_ZIP16 => layer_bytes / ZIP_MAX_CONSERVATIVE_RATIO,
        EXR_COMP_PIZ => layer_bytes / PIZ_MAX_CONSERVATIVE_RATIO,
        EXR_COMP_PXR24 => layer_bytes / PXR24_MAX_CONSERVATIVE_RATIO,
        EXR_COMP_B44 | EXR_COMP_B44A => layer_bytes / B44_MAX_CONSERVATIVE_RATIO,
        _ => 0,
    }
}

const fn full_chunk_header_len(part: PartSummary, is_multi_part: bool) -> u64 {
    let prefix = if is_multi_part {
        EXR_MULTIPART_CHUNK_PREFIX_BYTES
    } else {
        0
    };
    let body = if part.tiles.is_some() {
        EXR_TILE_CHUNK_HEADER_BYTES
    } else {
        EXR_SCANLINE_CHUNK_HEADER_BYTES
    };
    prefix + body
}

fn level0_chunk_count(part: PartSummary) -> Result<u64, PhotoEncodeError> {
    if let Some(tiles) = part.tiles {
        let tiles_x = part.width.div_ceil(u64::from(tiles.tile_w));
        let tiles_y = part.height.div_ceil(u64::from(tiles.tile_h));
        tiles_x
            .checked_mul(tiles_y)
            .filter(|&count| count <= part.chunk_count)
            .ok_or_else(|| {
                PhotoEncodeError::Exr(
                    "OpenEXR level-0 tile count exceeds part chunk count".to_owned(),
                )
            })
    } else {
        Ok(part.chunk_count)
    }
}

fn check_short_seek_delta(delta: u64) -> Result<(), PhotoEncodeError> {
    if delta > 0 && delta < EXR_UPSTREAM_SHORT_SEEK_BUG_LIMIT {
        return Err(PhotoEncodeError::Exr(format!(
            "OpenEXR level-0 chunk gap of {delta} B triggers upstream exr short-seek desync (must be 0 or >= {EXR_UPSTREAM_SHORT_SEEK_BUG_LIMIT} B)"
        )));
    }
    Ok(())
}

fn exact_tiled_chunk_uncompressed_bytes(
    bytes: &[u8],
    part: PartSummary,
    tiles: PrescannedTileDesc,
    coord_offset: usize,
) -> Result<(u64, bool), PhotoEncodeError> {
    let tx = read_le_i32(bytes, coord_offset, "tile x")?;
    let ty = read_le_i32(bytes, coord_offset + 4, "tile y")?;
    let lx = read_le_i32(bytes, coord_offset + 8, "tile level x")?;
    let ly = read_le_i32(bytes, coord_offset + 12, "tile level y")?;
    if tx < 0 || ty < 0 || lx < 0 || ly < 0 || lx > EXR_MAX_LEVEL_INDEX || ly > EXR_MAX_LEVEL_INDEX
    {
        return Err(PhotoEncodeError::Exr(format!(
            "invalid OpenEXR tile coordinates ({tx}, {ty}, L{lx}x{ly})"
        )));
    }
    let level_x = u32::try_from(lx)
        .map_err(|_| PhotoEncodeError::Exr("invalid OpenEXR tile level x".to_owned()))?;
    let level_y = u32::try_from(ly)
        .map_err(|_| PhotoEncodeError::Exr("invalid OpenEXR tile level y".to_owned()))?;
    match tiles.level_mode {
        EXR_LEVEL_MODE_SINGULAR => {
            if level_x != 0 || level_y != 0 {
                return Err(PhotoEncodeError::Exr(
                    "non-zero level index in singular OpenEXR tile chunk".to_owned(),
                ));
            }
        }
        EXR_LEVEL_MODE_MIPMAP => {
            let max_levels = level_count_u64(tiles.round_up, part.width.max(part.height));
            if level_x != level_y || level_x >= max_levels {
                return Err(PhotoEncodeError::Exr(
                    "invalid mipmap level index in OpenEXR tile chunk".to_owned(),
                ));
            }
        }
        EXR_LEVEL_MODE_RIPMAP => {
            let x_levels = level_count_u64(tiles.round_up, part.width);
            let y_levels = level_count_u64(tiles.round_up, part.height);
            if level_x >= x_levels || level_y >= y_levels {
                return Err(PhotoEncodeError::Exr(
                    "invalid ripmap level index in OpenEXR tile chunk".to_owned(),
                ));
            }
        }
        other => {
            return Err(PhotoEncodeError::Exr(format!(
                "invalid OpenEXR tile level mode {other}"
            )));
        }
    }
    let level_w = level_size_u64(tiles.round_up, part.width, level_x);
    let level_h = level_size_u64(tiles.round_up, part.height, level_y);
    let tile_col = u64::try_from(tx)
        .map_err(|_| PhotoEncodeError::Exr("invalid OpenEXR tile x".to_owned()))?;
    let tile_row = u64::try_from(ty)
        .map_err(|_| PhotoEncodeError::Exr("invalid OpenEXR tile y".to_owned()))?;
    let px_x = tile_col
        .checked_mul(u64::from(tiles.tile_w))
        .filter(|&x| x < level_w)
        .ok_or_else(|| PhotoEncodeError::Exr("OpenEXR tile x out of bounds".to_owned()))?;
    let px_y = tile_row
        .checked_mul(u64::from(tiles.tile_h))
        .filter(|&y| y < level_h)
        .ok_or_else(|| PhotoEncodeError::Exr("OpenEXR tile y out of bounds".to_owned()))?;
    let cur_w = u64::from(tiles.tile_w).min(level_w - px_x);
    let cur_h = u64::from(tiles.tile_h).min(level_h - px_y);
    let exact_bytes = cur_w
        .checked_mul(cur_h)
        .and_then(|area| area.checked_mul(part.bpp))
        .ok_or_else(|| PhotoEncodeError::Exr("OpenEXR tile byte size overflow".to_owned()))?;
    Ok((exact_bytes, level_x == 0 && level_y == 0))
}

fn exact_scanline_chunk_uncompressed_bytes(
    bytes: &[u8],
    part: PartSummary,
    coord_offset: usize,
) -> Result<(u64, bool), PhotoEncodeError> {
    let y_coord = read_le_i32(bytes, coord_offset, "scanline y")?;
    let y_offset_i64 = i64::from(y_coord) - i64::from(part.y_min);
    let y_max = i64::try_from(part.height)
        .map_err(|_| PhotoEncodeError::Exr("OpenEXR scanline height overflow".to_owned()))?;
    if y_offset_i64 < 0 || y_offset_i64 >= y_max {
        return Err(PhotoEncodeError::Exr(format!(
            "OpenEXR scanline y={y_coord} outside dataWindow"
        )));
    }
    let y_offset = u64::try_from(y_offset_i64)
        .map_err(|_| PhotoEncodeError::Exr("OpenEXR scanline y offset overflow".to_owned()))?;
    let y_rem = y_offset
        .checked_rem(part.lines_per_block)
        .ok_or_else(|| PhotoEncodeError::Exr("invalid OpenEXR scanline block size".to_owned()))?;
    if y_rem != 0 {
        return Err(PhotoEncodeError::Exr(format!(
            "OpenEXR scanline y={y_coord} is not aligned to {}-line block boundary",
            part.lines_per_block
        )));
    }
    let cur_lines = part.lines_per_block.min(part.height - y_offset);
    let exact_bytes = cur_lines
        .checked_mul(part.width)
        .and_then(|px| px.checked_mul(part.bpp))
        .ok_or_else(|| PhotoEncodeError::Exr("OpenEXR scanline byte size overflow".to_owned()))?;
    Ok((exact_bytes, true))
}

fn exact_chunk_uncompressed_bytes(
    bytes: &[u8],
    part: PartSummary,
    coord_offset: usize,
) -> Result<(u64, bool), PhotoEncodeError> {
    if let Some(tiles) = part.tiles {
        exact_tiled_chunk_uncompressed_bytes(bytes, part, tiles, coord_offset)
    } else {
        exact_scanline_chunk_uncompressed_bytes(bytes, part, coord_offset)
    }
}

/// Zero-allocation `O(payload.len())` `OpenEXR` `RLE` token-length walk matching upstream
/// `exr::compression::rle::unpack_rle_tokens` signed `i8` token rules, strictly rejecting any
/// overshoot (`decoded > expected_bytes`) before upstream `exr 1.74.3`'s `!=` loop can expand
/// misaligned runs by `64x` and leak up to `512 MiB` into `thread_local! SCRATCH_SPACE`.
fn validate_rle_tokens(payload: &[u8], expected_bytes: u64) -> Result<(), PhotoEncodeError> {
    let mut pos = 0_usize;
    let mut decoded = 0_u64;
    while pos < payload.len() && decoded < expected_bytes {
        let count = i8::from_le_bytes([payload[pos]]);
        if count < 0 {
            let lit_abs = count.unsigned_abs();
            let lit_len = usize::from(lit_abs);
            let next_pos = pos
                .checked_add(1)
                .and_then(|p| p.checked_add(lit_len))
                .filter(|&end| end <= payload.len())
                .ok_or_else(|| {
                    PhotoEncodeError::Exr("truncated OpenEXR RLE literal token".to_owned())
                })?;
            pos = next_pos;
            decoded = decoded.checked_add(u64::from(lit_abs)).ok_or_else(|| {
                PhotoEncodeError::Exr("OpenEXR RLE decoded length overflow".to_owned())
            })?;
        } else {
            let next_pos = pos
                .checked_add(2)
                .filter(|&end| end <= payload.len())
                .ok_or_else(|| {
                    PhotoEncodeError::Exr("truncated OpenEXR RLE repeat token".to_owned())
                })?;
            pos = next_pos;
            let run_len = u64::from(count.unsigned_abs()) + 1;
            decoded = decoded.checked_add(run_len).ok_or_else(|| {
                PhotoEncodeError::Exr("OpenEXR RLE decoded length overflow".to_owned())
            })?;
        }
        if decoded > expected_bytes {
            return Err(PhotoEncodeError::Exr(format!(
                "OpenEXR RLE token stream overshoots expected {expected_bytes} B (reached {decoded} B)"
            )));
        }
    }
    if decoded != expected_bytes {
        return Err(PhotoEncodeError::Exr(format!(
            "OpenEXR RLE token stream decoded {decoded} B, expected {expected_bytes} B"
        )));
    }
    Ok(())
}

/// Validates a compressed `PIZ` chunk's bitmap range and Huffman header before upstream
/// `exr 1.74.3`'s `huffman::decompress`, preventing 32-bit `wasm32` `(bit_count + 7) / 8`
/// `usize` overflow when `bit_count > u32::MAX - 7`.
fn validate_piz_huffman_header(payload: &[u8]) -> Result<(), PhotoEncodeError> {
    if payload.len() < PIZ_BITMAP_RANGE_BYTES {
        return Err(PhotoEncodeError::Exr(
            "truncated OpenEXR PIZ bitmap range header".to_owned(),
        ));
    }
    let min_non_zero = read_le_u16(payload, 0, "PIZ min_non_zero")?;
    let max_non_zero = read_le_u16(payload, 2, "PIZ max_non_zero")?;
    if min_non_zero >= PIZ_BITMAP_SIZE || max_non_zero >= PIZ_BITMAP_SIZE {
        return Err(PhotoEncodeError::Exr(format!(
            "OpenEXR PIZ bitmap range {min_non_zero}..={max_non_zero} exceeds {PIZ_BITMAP_SIZE}"
        )));
    }
    let bitmap_bytes = if min_non_zero <= max_non_zero {
        usize::from(max_non_zero - min_non_zero) + 1
    } else {
        0
    };
    let huf_len_offset = PIZ_BITMAP_RANGE_BYTES
        .checked_add(bitmap_bytes)
        .ok_or_else(|| PhotoEncodeError::Exr("OpenEXR PIZ bitmap offset overflow".to_owned()))?;
    let huf_hdr_offset = huf_len_offset
        .checked_add(EXR_INT32_BYTES)
        .filter(|&off| off <= payload.len())
        .ok_or_else(|| {
            PhotoEncodeError::Exr("truncated OpenEXR PIZ bitmap or Huffman length".to_owned())
        })?;
    let huf_len = read_le_i32(payload, huf_len_offset, "PIZ Huffman length")?;
    if huf_len < 0 {
        return Err(PhotoEncodeError::Exr(format!(
            "negative OpenEXR PIZ Huffman payload length {huf_len}"
        )));
    }
    let remaining = &payload[huf_hdr_offset..];
    if remaining.len() < PIZ_HUFFMAN_HEADER_BYTES {
        return Err(PhotoEncodeError::Exr(
            "truncated OpenEXR PIZ Huffman header".to_owned(),
        ));
    }
    let min_code = read_le_u32(remaining, 0, "PIZ Huffman min_code_index")?;
    let max_code = read_le_u32(remaining, 4, "PIZ Huffman max_code_index")?;
    let bit_count = read_le_u32(remaining, 12, "PIZ Huffman bit_count")?;
    if min_code >= PIZ_HUFFMAN_ENCODING_TABLE_SIZE
        || max_code >= PIZ_HUFFMAN_ENCODING_TABLE_SIZE
        || min_code > max_code
    {
        return Err(PhotoEncodeError::Exr(format!(
            "invalid OpenEXR PIZ Huffman code index range {min_code}..={max_code} (limit {PIZ_HUFFMAN_ENCODING_TABLE_SIZE})"
        )));
    }
    if bit_count > PIZ_HUFFMAN_MAX_BIT_COUNT {
        return Err(PhotoEncodeError::Exr(format!(
            "OpenEXR PIZ Huffman bit_count {bit_count} exceeds safe limit {PIZ_HUFFMAN_MAX_BIT_COUNT}"
        )));
    }
    let data_bytes_avail = u64::try_from(remaining.len() - PIZ_HUFFMAN_HEADER_BYTES)
        .map_err(|_| PhotoEncodeError::Exr("OpenEXR PIZ Huffman length overflow".to_owned()))?;
    let min_bit_bytes = u64::from(bit_count).div_ceil(PIZ_HUFFMAN_BITS_PER_BYTE);
    if min_bit_bytes > data_bytes_avail {
        return Err(PhotoEncodeError::Exr(format!(
            "OpenEXR PIZ Huffman bit_count {bit_count} requires {min_bit_bytes} B, only {data_bytes_avail} B remain"
        )));
    }
    Ok(())
}

fn read_validated_chunk_span(
    bytes: &[u8],
    part_idx: usize,
    part: PartSummary,
    is_multi_part: bool,
    ot_offset: usize,
    chunk_data_start: u64,
    validate_details: bool,
) -> Result<ChunkSpanInfo, PhotoEncodeError> {
    let file_len_u64 = u64::try_from(bytes.len())
        .map_err(|_| PhotoEncodeError::Exr("OpenEXR file length overflow".to_owned()))?;
    let full_hdr_len = full_chunk_header_len(part, is_multi_part);
    let data_size_rel_off = usize::try_from(full_hdr_len - EXR_INT32_BYTES as u64)
        .map_err(|_| PhotoEncodeError::Exr("OpenEXR chunk header offset overflow".to_owned()))?;
    let part_idx_i32 = i32::try_from(part_idx)
        .map_err(|_| PhotoEncodeError::Exr("OpenEXR part index overflow".to_owned()))?;

    let offset = read_le_u64(bytes, ot_offset, "chunk offset table entry")?;
    if offset < chunk_data_start || offset >= file_len_u64 {
        return Err(PhotoEncodeError::Exr(format!(
            "OpenEXR chunk offset {offset} outside payload bounds {chunk_data_start}..{file_len_u64}"
        )));
    }
    let chunk_hdr_end = offset
        .checked_add(full_hdr_len)
        .filter(|&end| end <= file_len_u64)
        .ok_or_else(|| PhotoEncodeError::Exr("truncated OpenEXR chunk header".to_owned()))?;
    let offset_usize = usize::try_from(offset)
        .map_err(|_| PhotoEncodeError::Exr("OpenEXR chunk offset exceeds usize".to_owned()))?;
    let coord_offset = if is_multi_part {
        let chunk_part = read_le_i32(bytes, offset_usize, "chunk part number")?;
        if chunk_part != part_idx_i32 {
            return Err(PhotoEncodeError::Exr(format!(
                "OpenEXR chunk part number {chunk_part} does not match expected part {part_idx_i32}"
            )));
        }
        offset_usize + EXR_INT32_BYTES
    } else {
        offset_usize
    };

    let data_size_i32 = read_le_i32(
        bytes,
        offset_usize + data_size_rel_off,
        "chunk payload byte size",
    )?;
    if data_size_i32 <= 0 {
        return Err(PhotoEncodeError::Exr(format!(
            "OpenEXR chunk payload byte size must be positive, got {data_size_i32}"
        )));
    }
    let data_size = u64::try_from(data_size_i32).map_err(|_| {
        PhotoEncodeError::Exr("OpenEXR chunk payload size conversion failed".to_owned())
    })?;
    if data_size > part.max_block_bytes {
        return Err(PhotoEncodeError::Exr(format!(
            "OpenEXR chunk payload size {data_size} exceeds block limit {}",
            part.max_block_bytes
        )));
    }
    let span_end = chunk_hdr_end
        .checked_add(data_size)
        .filter(|&end| end <= file_len_u64)
        .ok_or_else(|| {
            PhotoEncodeError::Exr(format!(
                "truncated OpenEXR chunk payload: offset {offset} + size {data_size} exceeds {file_len_u64}"
            ))
        })?;

    let mut is_level_zero = false;
    if validate_details {
        let (exact_bytes, chunk_is_l0) = exact_chunk_uncompressed_bytes(bytes, part, coord_offset)?;
        is_level_zero = chunk_is_l0;
        if data_size > exact_bytes {
            return Err(PhotoEncodeError::Exr(format!(
                "OpenEXR chunk payload {data_size} B exceeds exact block size {exact_bytes} B"
            )));
        }
        // Raw uncompressed fallback occurs iff `data_size == exact_bytes`.
        if data_size < exact_bytes {
            let payload_start = usize::try_from(chunk_hdr_end).map_err(|_| {
                PhotoEncodeError::Exr("OpenEXR chunk payload start exceeds usize".to_owned())
            })?;
            let payload_end = usize::try_from(span_end).map_err(|_| {
                PhotoEncodeError::Exr("OpenEXR chunk payload end exceeds usize".to_owned())
            })?;
            let payload = &bytes[payload_start..payload_end];
            if part.comp_code == EXR_COMP_RLE {
                validate_rle_tokens(payload, exact_bytes)?;
            } else if part.comp_code == EXR_COMP_PIZ {
                validate_piz_huffman_header(payload)?;
            }
        }
    }

    Ok(ChunkSpanInfo {
        start: offset,
        end: span_end,
        data_size,
        is_level_zero,
    })
}

fn verify_non_overlapping_sorted_spans(
    bytes: &[u8],
    parts: &[Option<PartSummary>],
    is_multi_part: bool,
    header_end: usize,
    chunk_data_start: u64,
    total_chunks: u64,
) -> Result<(), PhotoEncodeError> {
    let cap = usize::try_from(total_chunks)
        .map_err(|_| PhotoEncodeError::Exr("OpenEXR chunk span count exceeds usize".to_owned()))?;
    let mut spans: Vec<(u64, u64)> = Vec::with_capacity(cap);
    let mut ot_cursor = header_end;
    for (part_idx, part_opt) in parts.iter().enumerate() {
        let Some(part) = *part_opt else {
            continue;
        };
        for _ in 0..part.chunk_count {
            let span = read_validated_chunk_span(
                bytes,
                part_idx,
                part,
                is_multi_part,
                ot_cursor,
                chunk_data_start,
                false,
            )?;
            ot_cursor += EXR_UINT64_BYTES;
            spans.push((span.start, span.end));
        }
    }
    spans.sort_unstable_by_key(|&(start, _)| start);
    let mut last_end = chunk_data_start;
    for &(start, end) in &spans {
        if start < last_end {
            return Err(PhotoEncodeError::Exr(format!(
                "duplicate or overlapping OpenEXR chunk span [{start}..{end}) overlaps previous end {last_end}"
            )));
        }
        last_end = end;
    }
    Ok(())
}

fn verify_part_level0_no_short_seek_gaps(
    bytes: &[u8],
    part_idx: usize,
    part: PartSummary,
    is_multi_part: bool,
    part_ot_start: usize,
    level0_count: u64,
    chunk_data_start: u64,
) -> Result<(), PhotoEncodeError> {
    let cap = usize::try_from(level0_count).map_err(|_| {
        PhotoEncodeError::Exr("OpenEXR level-0 chunk count exceeds usize".to_owned())
    })?;
    let mut spans: Vec<(u64, u64)> = Vec::with_capacity(cap);
    let mut ot_cursor = part_ot_start;
    for _ in 0..level0_count {
        let span = read_validated_chunk_span(
            bytes,
            part_idx,
            part,
            is_multi_part,
            ot_cursor,
            chunk_data_start,
            false,
        )?;
        ot_cursor += EXR_UINT64_BYTES;
        spans.push((span.start, span.end));
    }
    spans.sort_unstable_by_key(|&(start, _)| start);
    let mut cursor_pos = chunk_data_start;
    for &(start, end) in &spans {
        let delta = start.checked_sub(cursor_pos).ok_or_else(|| {
            PhotoEncodeError::Exr(format!(
                "overlapping OpenEXR level-0 chunk span [{start}..{end}) before cursor {cursor_pos}"
            ))
        })?;
        check_short_seek_delta(delta)?;
        cursor_pos = end;
    }
    Ok(())
}

struct GlobalChunkScanState {
    ot_cursor: usize,
    total_chunk_span_bytes: u64,
    prev_end: u64,
    monotonic_non_overlapping: bool,
    chunk_data_start: u64,
    available_chunk_bytes: u64,
    is_multi_part: bool,
}

fn scan_part_offset_table(
    bytes: &[u8],
    part_idx: usize,
    part: PartSummary,
    state: &mut GlobalChunkScanState,
) -> Result<Option<(usize, u64)>, PhotoEncodeError> {
    let level0_count = level0_chunk_count(part)?;
    let part_ot_start = state.ot_cursor;
    let mut part_total_data_bytes = 0_u64;
    let mut part_l0_prev_end = state.chunk_data_start;
    let mut part_l0_monotonic = true;
    let mut part_l0_short_gap_delta: Option<u64> = None;

    for chunk_idx in 0..part.chunk_count {
        let span = read_validated_chunk_span(
            bytes,
            part_idx,
            part,
            state.is_multi_part,
            state.ot_cursor,
            state.chunk_data_start,
            true,
        )?;
        state.ot_cursor += EXR_UINT64_BYTES;

        let expected_l0 = chunk_idx < level0_count;
        if span.is_level_zero != expected_l0 {
            return Err(PhotoEncodeError::Exr(format!(
                "OpenEXR chunk {chunk_idx} level-0 flag ({}) disagrees with offset table order (expected {expected_l0})",
                span.is_level_zero
            )));
        }

        let span_len = span.end - span.start;
        state.total_chunk_span_bytes = state
            .total_chunk_span_bytes
            .checked_add(span_len)
            .filter(|&sum| sum <= state.available_chunk_bytes)
            .ok_or_else(|| {
                PhotoEncodeError::Exr(format!(
                    "OpenEXR cumulative chunk spans exceed available payload bytes ({} B)",
                    state.available_chunk_bytes
                ))
            })?;

        if span.start < state.prev_end {
            state.monotonic_non_overlapping = false;
        }
        state.prev_end = span.end;

        if expected_l0 {
            if span.start < part_l0_prev_end {
                part_l0_monotonic = false;
            } else {
                let delta = span.start - part_l0_prev_end;
                if delta > 0
                    && delta < EXR_UPSTREAM_SHORT_SEEK_BUG_LIMIT
                    && part_l0_short_gap_delta.is_none()
                {
                    part_l0_short_gap_delta = Some(delta);
                }
            }
            part_l0_prev_end = span.end;
        }

        part_total_data_bytes = part_total_data_bytes
            .checked_add(span.data_size)
            .ok_or_else(|| {
                PhotoEncodeError::Exr("OpenEXR total chunk byte size overflow".to_owned())
            })?;
    }

    let min_payload = min_compressed_payload_bytes(part.comp_code, part.layer_bytes);
    if part_total_data_bytes < min_payload {
        return Err(PhotoEncodeError::Exr(format!(
            "OpenEXR compressed payload {part_total_data_bytes} B below minimum possible floor {min_payload} B for {} B layer",
            part.layer_bytes
        )));
    }

    if part_l0_monotonic {
        if let Some(delta) = part_l0_short_gap_delta {
            check_short_seek_delta(delta)?;
        }
        Ok(None)
    } else {
        Ok(Some((part_ot_start, level0_count)))
    }
}

/// Validates all parts' chunk offset tables, chunk headers, all-codec chunk coordinates, `RLE`
/// token lengths, `PIZ` Huffman headers, compressed payload floors, total chunk span byte budget,
/// strict cross-part chunk span non-overlap, and absence of `1..=15`-byte level-0 short-seek gaps
/// that trigger upstream `exr 1.74.3`'s `Tracking::seek_read_to` double-increment desync bug.
///
/// Uses a zero-allocation `O(1)`-space fast path when chunk spans are monotonically non-overlapping
/// (`LineOrder::Increasing`), falling back to bounded sorted-span passes (only after
/// `total_chunk_span_bytes <= file_len - chunk_data_start` succeeds) for `LineOrder::Decreasing`
/// or `LineOrder::Unspecified`.
pub(crate) fn validate_all_offset_tables_and_chunks(
    bytes: &[u8],
    parts: &[Option<PartSummary>],
    is_multi_part: bool,
    header_end: usize,
    total_chunks: u64,
) -> Result<(), PhotoEncodeError> {
    let header_end_u64 = u64::try_from(header_end)
        .map_err(|_| PhotoEncodeError::Exr("OpenEXR header end offset overflow".to_owned()))?;
    let file_len_u64 = u64::try_from(bytes.len())
        .map_err(|_| PhotoEncodeError::Exr("OpenEXR file length overflow".to_owned()))?;
    let total_offset_table_bytes = total_chunks
        .checked_mul(EXR_OFFSET_TABLE_ENTRY_BYTES_U64)
        .ok_or_else(|| PhotoEncodeError::Exr("OpenEXR offset table size overflow".to_owned()))?;
    let chunk_data_start = header_end_u64
        .checked_add(total_offset_table_bytes)
        .filter(|&end| end <= file_len_u64)
        .ok_or_else(|| PhotoEncodeError::Exr("truncated OpenEXR chunk offset table".to_owned()))?;

    let mut state = GlobalChunkScanState {
        ot_cursor: header_end,
        total_chunk_span_bytes: 0,
        prev_end: chunk_data_start,
        monotonic_non_overlapping: true,
        chunk_data_start,
        available_chunk_bytes: file_len_u64 - chunk_data_start,
        is_multi_part,
    };
    let mut non_monotonic_l0_parts: [Option<(usize, u64)>; MAX_EXR_LAYERS] = [None; MAX_EXR_LAYERS];

    for (part_idx, part_opt) in parts.iter().enumerate() {
        let Some(part) = *part_opt else {
            continue;
        };
        if let Some(non_monotonic_entry) =
            scan_part_offset_table(bytes, part_idx, part, &mut state)?
        {
            let slot = non_monotonic_l0_parts.get_mut(part_idx).ok_or_else(|| {
                PhotoEncodeError::Exr("OpenEXR part index out of bounds".to_owned())
            })?;
            *slot = Some(non_monotonic_entry);
        }
    }

    if !state.monotonic_non_overlapping {
        verify_non_overlapping_sorted_spans(
            bytes,
            parts,
            is_multi_part,
            header_end,
            chunk_data_start,
            total_chunks,
        )?;
    }

    for (part_idx, entry) in non_monotonic_l0_parts.iter().enumerate() {
        let Some((part_ot_start, level0_count)) = *entry else {
            continue;
        };
        let Some(Some(part)) = parts.get(part_idx) else {
            continue;
        };
        verify_part_level0_no_short_seek_gaps(
            bytes,
            part_idx,
            *part,
            is_multi_part,
            part_ot_start,
            level0_count,
            chunk_data_start,
        )?;
    }

    Ok(())
}
