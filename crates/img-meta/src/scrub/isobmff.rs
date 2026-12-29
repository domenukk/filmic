//! Strict-allowlist, streaming (`Read + Write + Seek`), chunk-offset-preserving ISO-BMFF and
//! `QuickTime` (`MP4`, `MOV`, `M4V`, `3GP`) metadata scrubber.
//!
//! Operates in `O(1)` heap memory (zero `mdat` frame buffering) and keeps exact file byte length
//! and all `stco`/`co64`/`tfhd`/`trun` sample offsets bit-identical:
//! - Converts all `udta`, `meta` (`keys`/`ilst`/`xml `/`bxml`/`iinf`), `uuid` (Adobe XMP,
//!   C2PA/JUMBF, Canon/Sony/GoPro/DJI telemetry), `XMP_`, `ID32`, `loci`, `cprt`, `prft`, and
//!   unrecognized boxes in place to zero-filled `free` boxes.
//! - Zeroes pre-existing `free`, `skip`, and `wide` payload slack space so remnants from earlier
//!   in-place edits cannot leak.
//! - Zeroes version-0 (32-bit) and version-1 (64-bit) `creation_time` and `modification_time` in
//!   `mvhd`, `tkhd`, and `mdhd`.
//! - Scrubs `hdlr` component manufacturer/reserved bytes and trailing free-form handler name
//!   strings while keeping `handler_type` (`vide`/`soun`/`auxv`) intact.
//! - Detects timed metadata/telemetry/timecode tracks (`hdlr` subtype other than `vide`, `soun`,
//!   or `auxv` — e.g. `meta`, `tmcd`, `text`, `gpmd`, `rtmd`, `camm`), zeroes their non-overlapping
//!   sample payloads inside `mdat`, and converts those `trak` boxes to zero-filled `free` boxes.

use std::io::{Cursor, Read, Seek, SeekFrom, Write};

use super::{read_exact_at, write_all_at, write_zeroes_chunked};
use crate::error::ImgMetaError;

pub(super) const MIN_BOX_HEADER: u64 = 8;
const EXT_BOX_HEADER: u64 = 16;
pub(super) const FULL_BOX_HEADER: u64 = 4;
const V0_TIMESTAMPS_LEN: u64 = 8;
const V1_TIMESTAMPS_LEN: u64 = 16;
const HDLR_FIXED_PREFIX_LEN: u64 = 12; // version/flags(4) + pre_defined/component_type(4) + handler_type(4)
const HDLR_MIN_PAYLOAD_LEN: u64 = 24;
pub(super) const STSD_HEADER_LEN: u64 = 8; // version/flags(4) + entry_count(4)
const VISUAL_SAMPLE_ENTRY_MIN_PAYLOAD: u64 = 78;
const VISUAL_COMPRESSOR_NAME_OFFSET: u64 = 42;
const VISUAL_COMPRESSOR_NAME_LEN: usize = 32;
pub(super) const MAX_STSD_ENTRIES: u32 = 256;
pub(super) const MAX_BOX_DEPTH: usize = 12;
const MAX_SAMPLE_TABLE_ENTRIES: usize = 2_000_000;
const TABLE_READ_CHUNK_BYTES: usize = 64 * 1024;
const FREE_FOURCC: [u8; 4] = *b"free";

#[derive(Clone, Copy)]
pub(super) struct BoxHeader {
    pub(super) offset: u64,
    pub(super) header_len: u64,
    pub(super) size: u64,
    pub(super) fourcc: [u8; 4],
}

impl BoxHeader {
    pub(super) const fn payload_offset(self) -> u64 {
        self.offset + self.header_len
    }

    pub(super) const fn payload_len(self) -> u64 {
        self.size - self.header_len
    }

    pub(super) const fn end_offset(self) -> u64 {
        self.offset + self.size
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ByteRange {
    pub(super) start: u64,
    pub(super) end: u64,
}

/// Sorts `ranges` by `(start, end)` and merges overlapping or adjacent non-empty spans in place.
pub(super) fn sort_and_merge_ranges(ranges: &mut Vec<ByteRange>) {
    ranges.retain(|r| r.start < r.end);
    if ranges.len() <= 1 {
        return;
    }
    ranges.sort_unstable_by_key(|r| (r.start, r.end));
    let mut write = 0_usize;
    for read in 1..ranges.len() {
        let next = ranges[read];
        if next.start <= ranges[write].end {
            ranges[write].end = ranges[write].end.max(next.end);
        } else {
            write += 1;
            ranges[write] = next;
        }
    }
    ranges.truncate(write + 1);
}

/// Returns `true` if `target` overlaps any span in `sorted_merged` (which must be sorted and
/// disjoint, as produced by [`sort_and_merge_ranges`]).
pub(super) fn ranges_overlap_sorted(sorted_merged: &[ByteRange], target: ByteRange) -> bool {
    if target.start >= target.end || sorted_merged.is_empty() {
        return false;
    }
    let idx = sorted_merged.partition_point(|r| r.end <= target.start);
    sorted_merged.get(idx).is_some_and(|r| r.start < target.end)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BoxAction {
    /// Recurse into child boxes and enforce the allowlist on every child.
    Recurse,
    /// Inspect `trak` handler subtype; wipe timed metadata tracks + their `mdat` samples.
    InspectTrack,
    /// Zero `FullBox` `creation_time` and `modification_time` in place.
    ZeroTimestamps,
    /// Keep `handler_type` in `hdlr`, zeroing manufacturer/reserved bytes and trailing name string.
    ScrubHandler,
    /// Scrub `VisualSampleEntry.compressorname` (`Lavc libx264` etc.) inside `stbl/stsd`.
    ScrubSampleTable,
    /// Zero payload slack bytes inside pre-existing `free`/`skip`/`wide` boxes.
    ZeroSlackPayload,
    /// Keep structural/codec/sample-table/color/media payload box untouched.
    KeepOpaque,
    /// Overwrite `FourCC` with `free` and zero the entire box payload in place.
    ScrubToFree,
}

const fn is_media_handler_type(handler: [u8; 4]) -> bool {
    matches!(&handler, b"vide" | b"soun" | b"auxv")
}

/// Strict ISO/IEC 14496-12 + `QuickTime` File Format structural/playback allowlist.
const fn classify_box(fourcc: [u8; 4]) -> BoxAction {
    match &fourcc {
        b"trak" => BoxAction::InspectTrack,
        b"moov" | b"moof" | b"mdia" | b"minf" | b"edts" | b"dinf" | b"mvex" | b"traf" | b"mfra" => {
            BoxAction::Recurse
        }
        b"mvhd" | b"tkhd" | b"mdhd" => BoxAction::ZeroTimestamps,
        b"hdlr" => BoxAction::ScrubHandler,
        b"stbl" => BoxAction::ScrubSampleTable,
        b"free" | b"skip" | b"wide" => BoxAction::ZeroSlackPayload,
        b"ftyp" | b"styp" | b"sidx" | b"ssix" | b"mdat" | b"elst" | b"tref" | b"tapt" | b"load"
        | b"imap" | b"vmhd" | b"smhd" | b"hmhd" | b"nmhd" | b"gmhd" | b"sthd" | b"dref"
        | b"mehd" | b"trex" | b"leva" | b"mfhd" | b"tfhd" | b"tfdt" | b"trun" | b"sbgp"
        | b"sgpd" | b"subs" | b"saiz" | b"saio" | b"tfra" | b"mfro" => BoxAction::KeepOpaque,
        _ => BoxAction::ScrubToFree,
    }
}

pub(super) const fn is_valid_top_level_anchor(fourcc: [u8; 4]) -> bool {
    matches!(
        &fourcc,
        b"ftyp" | b"styp" | b"moov" | b"mdat" | b"wide" | b"free" | b"skip"
    )
}

pub(super) fn read_box_header<S: Read + Seek>(
    stream: &mut S,
    offset: u64,
    parent_end: u64,
) -> Result<BoxHeader, ImgMetaError> {
    let remaining = parent_end.saturating_sub(offset);
    if remaining < MIN_BOX_HEADER {
        return Err(ImgMetaError::MalformedContainer(format!(
            "truncated ISO-BMFF box header at offset {offset} ({remaining} bytes remaining)"
        )));
    }
    let mut hdr = [0_u8; 8];
    read_exact_at(stream, offset, &mut hdr)?;
    let sz32 = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);
    let fourcc = [hdr[4], hdr[5], hdr[6], hdr[7]];
    match sz32 {
        0 => Ok(BoxHeader {
            offset,
            header_len: MIN_BOX_HEADER,
            size: remaining,
            fourcc,
        }),
        1 => {
            if remaining < EXT_BOX_HEADER {
                return Err(ImgMetaError::MalformedContainer(format!(
                    "truncated 64-bit largesize box at offset {offset}"
                )));
            }
            let mut ext = [0_u8; 8];
            read_exact_at(stream, offset + MIN_BOX_HEADER, &mut ext)?;
            let sz64 = u64::from_be_bytes(ext);
            if sz64 < EXT_BOX_HEADER || sz64 > remaining {
                return Err(ImgMetaError::MalformedContainer(format!(
                    "invalid 64-bit box size {sz64} at offset {offset} (remaining {remaining})"
                )));
            }
            Ok(BoxHeader {
                offset,
                header_len: EXT_BOX_HEADER,
                size: sz64,
                fourcc,
            })
        }
        n => {
            let sz = u64::from(n);
            if sz < MIN_BOX_HEADER || sz > remaining {
                return Err(ImgMetaError::MalformedContainer(format!(
                    "invalid ISO-BMFF box size {sz} at offset {offset} (remaining {remaining})"
                )));
            }
            Ok(BoxHeader {
                offset,
                header_len: MIN_BOX_HEADER,
                size: sz,
                fourcc,
            })
        }
    }
}

pub(super) fn find_child_box<S: Read + Seek>(
    stream: &mut S,
    start: u64,
    end: u64,
    target: [u8; 4],
) -> Result<Option<BoxHeader>, ImgMetaError> {
    let mut cursor = start;
    while cursor < end {
        let hdr = read_box_header(stream, cursor, end)?;
        if hdr.fourcc == target {
            return Ok(Some(hdr));
        }
        cursor = hdr.end_offset();
    }
    Ok(None)
}

pub(super) fn read_track_handler_type<S: Read + Seek>(
    stream: &mut S,
    trak: BoxHeader,
) -> Result<Option<[u8; 4]>, ImgMetaError> {
    let Some(mdia) = find_child_box(stream, trak.payload_offset(), trak.end_offset(), *b"mdia")?
    else {
        return Ok(None);
    };
    let Some(hdlr) = find_child_box(stream, mdia.payload_offset(), mdia.end_offset(), *b"hdlr")?
    else {
        return Ok(None);
    };
    if hdlr.payload_len() < HDLR_FIXED_PREFIX_LEN {
        return Err(ImgMetaError::MalformedContainer(format!(
            "truncated hdlr box at offset {}",
            hdlr.offset
        )));
    }
    let mut subtype = [0_u8; 4];
    read_exact_at(stream, hdlr.payload_offset() + 8, &mut subtype)?;
    Ok(Some(subtype))
}

struct StblSampleTables {
    chunk_offsets: Vec<u64>,
    stsc_entries: Vec<(u32, u32)>,
    sample_sizes: Vec<u64>,
    constant_sample_size: u64,
    total_samples: usize,
}

fn read_be_u32_count<S: Read + Seek>(
    stream: &mut S,
    offset: u64,
    entry_bytes: u64,
    available: u64,
    label: &str,
) -> Result<usize, ImgMetaError> {
    let mut cb = [0_u8; 4];
    read_exact_at(stream, offset, &mut cb)?;
    let count = usize::try_from(u32::from_be_bytes(cb)).unwrap_or(0);
    if count > MAX_SAMPLE_TABLE_ENTRIES
        || u64::try_from(count).unwrap_or(0) * entry_bytes > available
    {
        return Err(ImgMetaError::MalformedContainer(format!(
            "invalid {label} count"
        )));
    }
    Ok(count)
}

fn read_chunked_records<S: Read + Seek>(
    stream: &mut S,
    offset: u64,
    count: usize,
    record_bytes: usize,
    mut on_record: impl FnMut(&[u8]),
) -> Result<(), ImgMetaError> {
    if count == 0 {
        return Ok(());
    }
    stream
        .seek(SeekFrom::Start(offset))
        .map_err(|e| ImgMetaError::Io(e.to_string()))?;
    let records_per_chunk = (TABLE_READ_CHUNK_BYTES / record_bytes).max(1);
    let mut buf = vec![0_u8; records_per_chunk * record_bytes];
    let mut remaining = count;
    let mut cur_off = offset;
    while remaining > 0 {
        let take = remaining.min(records_per_chunk);
        let byte_len = take * record_bytes;
        stream.read_exact(&mut buf[..byte_len]).map_err(|e| {
            ImgMetaError::MalformedContainer(format!("truncated table read at {cur_off}: {e}"))
        })?;
        for rec in buf[..byte_len].chunks_exact(record_bytes) {
            on_record(rec);
        }
        remaining -= take;
        cur_off = cur_off.saturating_add(byte_len as u64);
    }
    Ok(())
}

fn parse_stbl_sample_tables<S: Read + Seek>(
    stream: &mut S,
    stbl: BoxHeader,
) -> Result<StblSampleTables, ImgMetaError> {
    let mut tables = StblSampleTables {
        chunk_offsets: Vec::new(),
        stsc_entries: Vec::new(),
        sample_sizes: Vec::new(),
        constant_sample_size: 0,
        total_samples: 0,
    };
    let mut cur = stbl.payload_offset();
    while cur < stbl.end_offset() {
        let hdr = read_box_header(stream, cur, stbl.end_offset())?;
        let base = hdr.payload_offset();
        let plen = hdr.payload_len();
        match &hdr.fourcc {
            b"stco" if plen >= 8 => {
                let count = read_be_u32_count(stream, base + 4, 4, plen - 8, "stco")?;
                tables
                    .chunk_offsets
                    .try_reserve_exact(count)
                    .map_err(|_| ImgMetaError::PayloadLimit("stco allocation failed".into()))?;
                read_chunked_records(stream, base + 8, count, 4, |rec| {
                    tables.chunk_offsets.push(u64::from(u32::from_be_bytes([
                        rec[0], rec[1], rec[2], rec[3],
                    ])));
                })?;
            }
            b"co64" if plen >= 8 => {
                let count = read_be_u32_count(stream, base + 4, 8, plen - 8, "co64")?;
                tables
                    .chunk_offsets
                    .try_reserve_exact(count)
                    .map_err(|_| ImgMetaError::PayloadLimit("co64 allocation failed".into()))?;
                read_chunked_records(stream, base + 8, count, 8, |rec| {
                    tables.chunk_offsets.push(u64::from_be_bytes([
                        rec[0], rec[1], rec[2], rec[3], rec[4], rec[5], rec[6], rec[7],
                    ]));
                })?;
            }
            b"stsc" if plen >= 8 => {
                let count = read_be_u32_count(stream, base + 4, 12, plen - 8, "stsc")?;
                tables
                    .stsc_entries
                    .try_reserve_exact(count)
                    .map_err(|_| ImgMetaError::PayloadLimit("stsc allocation failed".into()))?;
                read_chunked_records(stream, base + 8, count, 12, |rec| {
                    tables.stsc_entries.push((
                        u32::from_be_bytes([rec[0], rec[1], rec[2], rec[3]]),
                        u32::from_be_bytes([rec[4], rec[5], rec[6], rec[7]]),
                    ));
                })?;
            }
            b"stsz" if plen >= 12 => {
                let mut hb = [0_u8; 8];
                read_exact_at(stream, base + 4, &mut hb)?;
                tables.constant_sample_size =
                    u64::from(u32::from_be_bytes([hb[0], hb[1], hb[2], hb[3]]));
                tables.total_samples =
                    usize::try_from(u32::from_be_bytes([hb[4], hb[5], hb[6], hb[7]])).unwrap_or(0);
                if tables.total_samples > MAX_SAMPLE_TABLE_ENTRIES {
                    return Err(ImgMetaError::PayloadLimit(
                        "stsz sample count exceeds limit".into(),
                    ));
                }
                if tables.constant_sample_size == 0 {
                    let count = read_be_u32_count(stream, base + 8, 4, plen - 12, "stsz")?;
                    tables
                        .sample_sizes
                        .try_reserve_exact(count)
                        .map_err(|_| ImgMetaError::PayloadLimit("stsz allocation failed".into()))?;
                    read_chunked_records(stream, base + 12, count, 4, |rec| {
                        tables.sample_sizes.push(u64::from(u32::from_be_bytes([
                            rec[0], rec[1], rec[2], rec[3],
                        ])));
                    })?;
                }
            }
            _ => {}
        }
        cur = hdr.end_offset();
    }
    Ok(tables)
}

pub(super) fn collect_track_sample_ranges<S: Read + Seek>(
    stream: &mut S,
    trak: BoxHeader,
    mdat_ranges: &[ByteRange],
    out: &mut Vec<ByteRange>,
) -> Result<(), ImgMetaError> {
    let Some(mdia) = find_child_box(stream, trak.payload_offset(), trak.end_offset(), *b"mdia")?
    else {
        return Ok(());
    };
    let Some(minf) = find_child_box(stream, mdia.payload_offset(), mdia.end_offset(), *b"minf")?
    else {
        return Ok(());
    };
    let Some(stbl) = find_child_box(stream, minf.payload_offset(), minf.end_offset(), *b"stbl")?
    else {
        return Ok(());
    };
    let tables = parse_stbl_sample_tables(stream, stbl)?;
    if tables.chunk_offsets.is_empty()
        || tables.total_samples == 0
        || tables.stsc_entries.is_empty()
    {
        return Ok(());
    }
    let mut sample_idx = 0_usize;
    let mut stsc_idx = 0_usize;
    for (zero_chunk, &chunk_off) in tables.chunk_offsets.iter().enumerate() {
        let one_chunk = u32::try_from(zero_chunk + 1).unwrap_or(u32::MAX);
        while stsc_idx + 1 < tables.stsc_entries.len()
            && tables.stsc_entries[stsc_idx + 1].0 <= one_chunk
        {
            stsc_idx += 1;
        }
        let spc = usize::try_from(tables.stsc_entries[stsc_idx].1).unwrap_or(0);
        let mut chunk_bytes = 0_u64;
        for _ in 0..spc {
            if sample_idx >= tables.total_samples {
                break;
            }
            let sz = if tables.constant_sample_size > 0 {
                tables.constant_sample_size
            } else {
                tables.sample_sizes.get(sample_idx).copied().unwrap_or(0)
            };
            chunk_bytes = chunk_bytes.saturating_add(sz);
            sample_idx += 1;
        }
        if chunk_bytes > 0
            && let Some(chunk_end) = chunk_off.checked_add(chunk_bytes)
        {
            let range = ByteRange {
                start: chunk_off,
                end: chunk_end,
            };
            if mdat_ranges
                .iter()
                .any(|m| range.start >= m.start && range.end <= m.end)
            {
                out.push(range);
            }
        }
    }
    Ok(())
}

pub(super) fn collect_top_level_mdat_and_protected_tracks<S: Read + Seek>(
    stream: &mut S,
    total_len: u64,
) -> Result<(Vec<ByteRange>, Vec<ByteRange>), ImgMetaError> {
    let mut mdat_ranges = Vec::new();
    let mut moov_boxes = Vec::new();
    let mut cur = 0_u64;
    while cur < total_len {
        let hdr = read_box_header(stream, cur, total_len)?;
        if &hdr.fourcc == b"mdat" {
            mdat_ranges.push(ByteRange {
                start: hdr.payload_offset(),
                end: hdr.end_offset(),
            });
        } else if &hdr.fourcc == b"moov" {
            moov_boxes.push(hdr);
        }
        cur = hdr.end_offset();
    }
    let mut protected_media = Vec::new();
    for moov in moov_boxes {
        let mut mc = moov.payload_offset();
        while mc < moov.end_offset() {
            let child = read_box_header(stream, mc, moov.end_offset())?;
            if &child.fourcc == b"trak"
                && let Some(subtype) = read_track_handler_type(stream, child)?
                && is_media_handler_type(subtype)
            {
                collect_track_sample_ranges(stream, child, &mdat_ranges, &mut protected_media)?;
            }
            mc = child.end_offset();
        }
    }
    sort_and_merge_ranges(&mut mdat_ranges);
    sort_and_merge_ranges(&mut protected_media);
    Ok((mdat_ranges, protected_media))
}

pub(super) fn convert_box_to_free<S: Write + Seek>(
    stream: &mut S,
    header: BoxHeader,
) -> Result<(), ImgMetaError> {
    write_all_at(stream, header.offset + 4, &FREE_FOURCC)?;
    stream
        .seek(SeekFrom::Start(header.payload_offset()))
        .map_err(|e| ImgMetaError::Io(e.to_string()))?;
    write_zeroes_chunked(stream, header.payload_len())
}

fn zero_payload_in_place<S: Write + Seek>(
    stream: &mut S,
    header: BoxHeader,
) -> Result<(), ImgMetaError> {
    if header.payload_len() == 0 {
        return Ok(());
    }
    stream
        .seek(SeekFrom::Start(header.payload_offset()))
        .map_err(|e| ImgMetaError::Io(e.to_string()))?;
    write_zeroes_chunked(stream, header.payload_len())
}

fn scrub_hdlr_box<S: Write + Seek>(stream: &mut S, header: BoxHeader) -> Result<(), ImgMetaError> {
    if header.payload_len() < HDLR_MIN_PAYLOAD_LEN {
        return Err(ImgMetaError::MalformedContainer(format!(
            "truncated hdlr box at offset {}",
            header.offset
        )));
    }
    let zero_start = header.payload_offset() + HDLR_FIXED_PREFIX_LEN;
    let zero_len = header.payload_len() - HDLR_FIXED_PREFIX_LEN;
    stream
        .seek(SeekFrom::Start(zero_start))
        .map_err(|e| ImgMetaError::Io(e.to_string()))?;
    write_zeroes_chunked(stream, zero_len)
}

const fn is_visual_sample_entry(fourcc: [u8; 4]) -> bool {
    matches!(
        &fourcc,
        b"avc1"
            | b"avc2"
            | b"avc3"
            | b"avc4"
            | b"hvc1"
            | b"hev1"
            | b"mp4v"
            | b"vp08"
            | b"vp09"
            | b"av01"
            | b"apch"
            | b"apcn"
            | b"apcs"
            | b"apco"
            | b"ap4h"
            | b"ap4x"
            | b"jpeg"
            | b"mjpa"
            | b"mjpb"
    )
}

const fn is_allowed_stbl_opaque_child(fourcc: [u8; 4]) -> bool {
    matches!(
        &fourcc,
        b"stts"
            | b"ctts"
            | b"cslg"
            | b"stsc"
            | b"stsz"
            | b"stz2"
            | b"stco"
            | b"co64"
            | b"stss"
            | b"stsh"
            | b"padb"
            | b"stdp"
            | b"sdtp"
            | b"sbgp"
            | b"sgpd"
            | b"subs"
            | b"saiz"
            | b"saio"
            | b"stps"
            | b"colr"
            | b"mdcv"
            | b"clli"
            | b"pasp"
            | b"clap"
            | b"fiel"
            | b"gama"
    )
}

fn scrub_stbl_sample_descriptions<S: Read + Write + Seek>(
    stream: &mut S,
    stbl: BoxHeader,
) -> Result<(), ImgMetaError> {
    let mut cur = stbl.payload_offset();
    while cur < stbl.end_offset() {
        let hdr = read_box_header(stream, cur, stbl.end_offset())?;
        match &hdr.fourcc {
            b"stsd" if hdr.payload_len() >= STSD_HEADER_LEN => {
                let mut count_bytes = [0_u8; 4];
                read_exact_at(stream, hdr.payload_offset() + 4, &mut count_bytes)?;
                let count = u32::from_be_bytes(count_bytes).min(MAX_STSD_ENTRIES);
                let mut entry_cur = hdr.payload_offset() + STSD_HEADER_LEN;
                for _ in 0..count {
                    if entry_cur >= hdr.end_offset() {
                        break;
                    }
                    let entry = read_box_header(stream, entry_cur, hdr.end_offset())?;
                    if is_visual_sample_entry(entry.fourcc)
                        && entry.payload_len() >= VISUAL_SAMPLE_ENTRY_MIN_PAYLOAD
                    {
                        write_all_at(
                            stream,
                            entry.payload_offset() + VISUAL_COMPRESSOR_NAME_OFFSET,
                            &[0_u8; VISUAL_COMPRESSOR_NAME_LEN],
                        )?;
                    }
                    entry_cur = entry.end_offset();
                }
            }
            b"free" | b"skip" | b"wide" => zero_payload_in_place(stream, hdr)?,
            _ if is_allowed_stbl_opaque_child(hdr.fourcc) => {}
            _ => convert_box_to_free(stream, hdr)?,
        }
        cur = hdr.end_offset();
    }
    Ok(())
}

fn zero_fullbox_timestamps<S: Read + Write + Seek>(
    stream: &mut S,
    header: BoxHeader,
) -> Result<(), ImgMetaError> {
    if header.payload_len() < FULL_BOX_HEADER + V0_TIMESTAMPS_LEN {
        return Err(ImgMetaError::MalformedContainer(format!(
            "truncated FullBox timestamp header at offset {}",
            header.offset
        )));
    }
    let mut ver = [0_u8; 1];
    read_exact_at(stream, header.payload_offset(), &mut ver)?;
    let ts_offset = header.payload_offset() + FULL_BOX_HEADER;
    match ver[0] {
        0 => write_all_at(stream, ts_offset, &[0_u8; 8]),
        1 => {
            if header.payload_len() < FULL_BOX_HEADER + V1_TIMESTAMPS_LEN {
                return Err(ImgMetaError::MalformedContainer(format!(
                    "truncated version-1 FullBox header at offset {}",
                    header.offset
                )));
            }
            write_all_at(stream, ts_offset, &[0_u8; 16])
        }
        other => Err(ImgMetaError::UnsupportedFeature(format!(
            "unsupported ISO-BMFF header box version {other} at offset {}",
            header.offset
        ))),
    }
}

fn scrub_box_range<S: Read + Write + Seek>(
    stream: &mut S,
    start: u64,
    end: u64,
    depth: usize,
    mdat_ranges: &[ByteRange],
    protected_media: &[ByteRange],
) -> Result<(), ImgMetaError> {
    if depth > MAX_BOX_DEPTH {
        return Err(ImgMetaError::PayloadLimit(format!(
            "ISO-BMFF box nesting exceeds max depth {MAX_BOX_DEPTH}"
        )));
    }
    let mut cursor = start;
    while cursor < end {
        let hdr = read_box_header(stream, cursor, end)?;
        match classify_box(hdr.fourcc) {
            BoxAction::InspectTrack => {
                let is_non_media_track = read_track_handler_type(stream, hdr)?
                    .is_some_and(|subtype| !is_media_handler_type(subtype));
                if is_non_media_track {
                    let mut meta_samples = Vec::new();
                    collect_track_sample_ranges(stream, hdr, mdat_ranges, &mut meta_samples)?;
                    for range in meta_samples {
                        if !ranges_overlap_sorted(protected_media, range) {
                            stream
                                .seek(SeekFrom::Start(range.start))
                                .map_err(|e| ImgMetaError::Io(e.to_string()))?;
                            write_zeroes_chunked(stream, range.end - range.start)?;
                        }
                    }
                    convert_box_to_free(stream, hdr)?;
                } else {
                    scrub_box_range(
                        stream,
                        hdr.payload_offset(),
                        hdr.end_offset(),
                        depth + 1,
                        mdat_ranges,
                        protected_media,
                    )?;
                }
            }
            BoxAction::Recurse => {
                scrub_box_range(
                    stream,
                    hdr.payload_offset(),
                    hdr.end_offset(),
                    depth + 1,
                    mdat_ranges,
                    protected_media,
                )?;
            }
            BoxAction::ZeroTimestamps => zero_fullbox_timestamps(stream, hdr)?,
            BoxAction::ScrubHandler => scrub_hdlr_box(stream, hdr)?,
            BoxAction::ScrubSampleTable => scrub_stbl_sample_descriptions(stream, hdr)?,
            BoxAction::ZeroSlackPayload => zero_payload_in_place(stream, hdr)?,
            BoxAction::KeepOpaque => {}
            BoxAction::ScrubToFree => convert_box_to_free(stream, hdr)?,
        }
        cursor = hdr.end_offset();
    }
    Ok(())
}

/// Scrubs an ISO-BMFF / `QuickTime` (`MP4`, `MOV`, `M4V`, `3GP`) stream in place using a strict
/// structural allowlist, keeping exact file length and `mdat` chunk offsets without loading media
/// frames into memory.
///
/// # Errors
///
/// Returns [`ImgMetaError`] if the stream is not a valid ISO-BMFF/QuickTime container, contains
/// truncated or out-of-bounds box headers, or encounters an I/O failure.
pub fn scrub_isobmff_stream_in_place<S: Read + Write + Seek>(
    stream: &mut S,
) -> Result<(), ImgMetaError> {
    let total_len = stream
        .seek(SeekFrom::End(0))
        .map_err(|e| ImgMetaError::Io(e.to_string()))?;
    if total_len < MIN_BOX_HEADER {
        return Err(ImgMetaError::MalformedContainer(
            "ISO-BMFF stream shorter than 8-byte box header".to_owned(),
        ));
    }
    let first = read_box_header(stream, 0, total_len)?;
    if !is_valid_top_level_anchor(first.fourcc) {
        return Err(ImgMetaError::MalformedContainer(
            "stream does not start with a recognized ISO-BMFF/QuickTime root box".to_owned(),
        ));
    }
    let (mdat_ranges, protected_media) =
        collect_top_level_mdat_and_protected_tracks(stream, total_len)?;
    scrub_box_range(stream, 0, total_len, 0, &mdat_ranges, &protected_media)
}

/// In-memory counterpart to [`scrub_isobmff_stream_in_place`] sharing the exact same engine.
///
/// # Errors
///
/// Returns [`ImgMetaError`] if `bytes` is malformed, truncated, or not an ISO-BMFF/QuickTime file.
pub fn scrub_isobmff_bytes_for_share(bytes: &[u8]) -> Result<Vec<u8>, ImgMetaError> {
    let mut copy = bytes.to_vec();
    let mut cursor = Cursor::new(copy.as_mut_slice());
    scrub_isobmff_stream_in_place(&mut cursor)?;
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn range(start: u64, end: u64) -> ByteRange {
        ByteRange { start, end }
    }

    #[test]
    fn sort_and_merge_ranges_and_binary_search_overlap() {
        let mut ranges = vec![
            range(50, 60),
            range(10, 20),
            range(20, 30), // adjacent to [10, 20)
            range(15, 25), // nested inside [10, 30)
            range(40, 40), // empty -> dropped
            range(80, 70), // inverted -> dropped
            range(55, 65), // overlapping [50, 60)
            range(100, 110),
        ];
        sort_and_merge_ranges(&mut ranges);
        assert_eq!(ranges, vec![range(10, 30), range(50, 65), range(100, 110)]);

        assert!(!ranges_overlap_sorted(&ranges, range(0, 10)));
        assert!(ranges_overlap_sorted(&ranges, range(0, 11)));
        assert!(ranges_overlap_sorted(&ranges, range(29, 40)));
        assert!(!ranges_overlap_sorted(&ranges, range(30, 50)));
        assert!(ranges_overlap_sorted(&ranges, range(49, 51)));
        assert!(ranges_overlap_sorted(&ranges, range(64, 65)));
        assert!(!ranges_overlap_sorted(&ranges, range(65, 100)));
        assert!(ranges_overlap_sorted(&ranges, range(105, 120)));
        assert!(!ranges_overlap_sorted(&ranges, range(110, 120)));
        assert!(!ranges_overlap_sorted(&ranges, range(15, 15)));
        assert!(!ranges_overlap_sorted(&[], range(0, 100)));
    }
}
