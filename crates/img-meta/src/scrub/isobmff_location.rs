//! Streaming (`Read + Write + Seek`), `O(1)`-memory, chunk-offset-preserving **location-only**
//! metadata scrubber for ISO-BMFF and `QuickTime` (`MP4`, `MOV`, `M4V`, `3GP`) video containers.
//!
//! Overwrites location-bearing boxes in place with zero-filled `free` boxes (`©xyz`, `loci`,
//! `xyz `, `GPS `, `gps `, `QuickTime` `meta`/`keys`/`ilst` `mdta` location/GPS items, freeform
//! `----` location/GPS atoms) and zeroes timed GPS/telemetry tracks (`gpmd`, `rtmd`, `camm`,
//! `nmea`) plus their non-overlapping `mdat` sample spans while preserving exact file length,
//! `stco`/`co64`/`tfhd`/`trun` offsets, `vide`/`soun`/`auxv` tracks, `mvhd`/`tkhd`/`mdhd`
//! timestamps, HDR color atoms (`colr`/`clli`/`mdcv`), and non-location metadata (`©nam`,
//! `©day`, `©too`, `©cmt`).

use std::{
    collections::HashSet,
    io::{Cursor, Read, Seek, SeekFrom, Write},
};

use super::{
    isobmff::{
        BoxHeader, ByteRange, FULL_BOX_HEADER, MAX_BOX_DEPTH, MAX_STSD_ENTRIES, MIN_BOX_HEADER,
        STSD_HEADER_LEN, collect_top_level_mdat_and_protected_tracks, collect_track_sample_ranges,
        convert_box_to_free, find_child_box, is_valid_top_level_anchor, ranges_overlap_sorted,
        read_box_header, read_track_handler_type,
    },
    read_exact_at, write_zeroes_chunked,
};
use crate::error::ImgMetaError;

const FOURCC_COPYRIGHT_XYZ: [u8; 4] = [0xA9, b'x', b'y', b'z'];
const FOURCC_LOCI: [u8; 4] = *b"loci";
const FOURCC_XYZ_SPACE: [u8; 4] = *b"xyz ";
const FOURCC_GPS_UPPER: [u8; 4] = *b"GPS ";
const FOURCC_GPS_LOWER: [u8; 4] = *b"gps ";
const FOURCC_MDTA: [u8; 4] = *b"mdta";
const FOURCC_META: [u8; 4] = *b"meta";
const FOURCC_UDTA: [u8; 4] = *b"udta";
const FOURCC_FREEFORM_ITUNES: [u8; 4] = *b"----";
/// Standard Adobe XMP `uuid` box user-type identifier (`BE7ACFCB-97A9-42E8-9C71-999491E3AFAC`).
const ADOBE_XMP_UUID: [u8; 16] = [
    0xBE, 0x7A, 0xCF, 0xCB, 0x97, 0xA9, 0x42, 0xE8, 0x9C, 0x71, 0x99, 0x94, 0x91, 0xE3, 0xAF, 0xAC,
];
const KEYS_HEADER_LEN: u64 = 8; // version/flags(4) + entry_count(4)
const KEY_ENTRY_HEADER_LEN: u64 = 8; // key_size(4) + key_namespace(4)
const UDTA_TRAILING_NUL_LEN: u64 = 4;
const MAX_META_KEYS: u32 = 4_096;
const MAX_KEY_NAME_BYTES: usize = 512;
const KEY_SUBSTRING_LOCATION: &str = "location";
const KEY_SUBSTRING_GPS: &str = "gps";

const fn is_location_fourcc(fourcc: [u8; 4]) -> bool {
    matches!(
        fourcc,
        FOURCC_COPYRIGHT_XYZ | FOURCC_LOCI | FOURCC_XYZ_SPACE | FOURCC_GPS_UPPER | FOURCC_GPS_LOWER
    )
}

const fn is_timed_gps_handler(subtype: [u8; 4]) -> bool {
    matches!(&subtype, b"gpmd" | b"rtmd" | b"camm" | b"nmea")
}

const fn is_timed_gps_sample_entry(fourcc: [u8; 4]) -> bool {
    matches!(&fourcc, b"gpmd" | b"camm" | b"mebx" | b"rtmd" | b"nmea")
}

fn track_has_timed_gps_stsd_entry<S: Read + Seek>(
    stream: &mut S,
    trak: BoxHeader,
) -> Result<bool, ImgMetaError> {
    let Some(mdia) = find_child_box(stream, trak.payload_offset(), trak.end_offset(), *b"mdia")?
    else {
        return Ok(false);
    };
    let Some(minf) = find_child_box(stream, mdia.payload_offset(), mdia.end_offset(), *b"minf")?
    else {
        return Ok(false);
    };
    let Some(stbl) = find_child_box(stream, minf.payload_offset(), minf.end_offset(), *b"stbl")?
    else {
        return Ok(false);
    };
    let Some(stsd) = find_child_box(stream, stbl.payload_offset(), stbl.end_offset(), *b"stsd")?
    else {
        return Ok(false);
    };
    if stsd.payload_len() < STSD_HEADER_LEN {
        return Ok(false);
    }
    let mut count_bytes = [0_u8; 4];
    read_exact_at(
        stream,
        stsd.payload_offset() + FULL_BOX_HEADER,
        &mut count_bytes,
    )?;
    let count = u32::from_be_bytes(count_bytes).min(MAX_STSD_ENTRIES);
    let mut cur = stsd.payload_offset() + STSD_HEADER_LEN;
    for _ in 0..count {
        if cur >= stsd.end_offset() {
            break;
        }
        let entry = read_box_header(stream, cur, stsd.end_offset())?;
        if is_timed_gps_sample_entry(entry.fourcc) {
            return Ok(true);
        }
        cur = entry.end_offset();
    }
    Ok(false)
}

fn is_adobe_xmp_uuid_box<S: Read + Seek>(
    stream: &mut S,
    hdr: BoxHeader,
) -> Result<bool, ImgMetaError> {
    if hdr.payload_len() < ADOBE_XMP_UUID.len() as u64 {
        return Ok(false);
    }
    let mut uuid = [0_u8; 16];
    read_exact_at(stream, hdr.payload_offset(), &mut uuid)?;
    Ok(uuid == ADOBE_XMP_UUID)
}

const fn is_location_recurse_container(fourcc: [u8; 4]) -> bool {
    matches!(
        &fourcc,
        b"moov" | b"moof" | b"mdia" | b"minf" | b"edts" | b"dinf" | b"mvex" | b"traf" | b"mfra"
    )
}

const fn is_plausible_fourcc(fourcc: [u8; 4]) -> bool {
    let mut idx = 0;
    while idx < 4 {
        let b = fourcc[idx];
        let valid = matches!(b, 0x20..=0x7E) || (idx == 0 && b == 0xA9);
        if !valid {
            return false;
        }
        idx += 1;
    }
    true
}

const fn is_known_meta_child(fourcc: [u8; 4]) -> bool {
    matches!(
        &fourcc,
        b"hdlr"
            | b"keys"
            | b"ilst"
            | b"free"
            | b"skip"
            | b"dinf"
            | b"pitm"
            | b"iloc"
            | b"ipro"
            | b"iinf"
            | b"iref"
            | b"xml "
            | b"bxml"
            | b"idat"
            | b"udta"
            | b"meta"
    ) || is_location_fourcc(fourcc)
}

fn contains_location_or_gps_ascii(bytes: &[u8]) -> bool {
    let lower: String = bytes
        .iter()
        .map(|&b| char::from(b.to_ascii_lowercase()))
        .collect();
    lower.contains(KEY_SUBSTRING_LOCATION) || lower.contains(KEY_SUBSTRING_GPS)
}

fn is_location_meta_key(namespace: [u8; 4], value: &[u8]) -> bool {
    if namespace == FOURCC_MDTA {
        return contains_location_or_gps_ascii(value);
    }
    if namespace == FOURCC_UDTA && value.len() == 4 {
        return is_location_fourcc([value[0], value[1], value[2], value[3]]);
    }
    contains_location_or_gps_ascii(value)
}

fn validate_box_sequence<S: Read + Seek>(
    stream: &mut S,
    start: u64,
    end: u64,
    require_known_first: bool,
) -> Result<bool, ImgMetaError> {
    if start >= end {
        return Ok(false);
    }
    let mut cur = start;
    let mut count = 0_u32;
    while cur < end {
        let hdr = match read_box_header(stream, cur, end) {
            Ok(h) => h,
            Err(ImgMetaError::Io(io_err)) => return Err(ImgMetaError::Io(io_err)),
            Err(
                ImgMetaError::MalformedContainer(_)
                | ImgMetaError::PayloadLimit(_)
                | ImgMetaError::UnsupportedFeature(_),
            ) => return Ok(false),
        };
        if !is_plausible_fourcc(hdr.fourcc) {
            return Ok(false);
        }
        if count == 0 && require_known_first && !is_known_meta_child(hdr.fourcc) {
            return Ok(false);
        }
        count = count.saturating_add(1);
        cur = hdr.end_offset();
    }
    Ok(count > 0 && cur == end)
}

/// Resolves the child-box start offset inside a `meta` box, transparently handling both ISO
/// 14496-12 `FullBox` `meta` (4-byte version/flags prefix) and legacy `QuickTime` non-`FullBox`
/// `meta` (child boxes starting immediately at `payload_offset`).
fn resolve_meta_children_start<S: Read + Seek>(
    stream: &mut S,
    hdr: BoxHeader,
) -> Result<Option<u64>, ImgMetaError> {
    let plen = hdr.payload_len();
    if plen == 0 || plen == FULL_BOX_HEADER {
        return Ok(None);
    }
    let payload_start = hdr.payload_offset();
    let end = hdr.end_offset();
    // Prefer ISO FullBox check when payload starts with 4-byte version/flags followed by valid
    // child boxes, and check QuickTime non-FullBox when payload begins directly with a known child.
    if plen >= FULL_BOX_HEADER + MIN_BOX_HEADER
        && validate_box_sequence(stream, payload_start + FULL_BOX_HEADER, end, false)?
    {
        return Ok(Some(payload_start + FULL_BOX_HEADER));
    }
    if plen >= MIN_BOX_HEADER && validate_box_sequence(stream, payload_start, end, true)? {
        return Ok(Some(payload_start));
    }
    if plen >= MIN_BOX_HEADER && validate_box_sequence(stream, payload_start, end, false)? {
        return Ok(Some(payload_start));
    }
    Err(ImgMetaError::MalformedContainer(format!(
        "malformed ISO-BMFF/QuickTime meta box at offset {}",
        hdr.offset
    )))
}

fn parse_meta_location_keys<S: Read + Seek>(
    stream: &mut S,
    keys_hdr: BoxHeader,
) -> Result<HashSet<u32>, ImgMetaError> {
    if keys_hdr.payload_len() < KEYS_HEADER_LEN {
        return Err(ImgMetaError::MalformedContainer(format!(
            "truncated meta keys box at offset {}",
            keys_hdr.offset
        )));
    }
    let mut count_bytes = [0_u8; 4];
    read_exact_at(
        stream,
        keys_hdr.payload_offset() + FULL_BOX_HEADER,
        &mut count_bytes,
    )?;
    let entry_count = u32::from_be_bytes(count_bytes);
    if entry_count > MAX_META_KEYS {
        return Err(ImgMetaError::PayloadLimit(format!(
            "meta keys entry count {entry_count} exceeds limit {MAX_META_KEYS}"
        )));
    }
    let mut location_indices = HashSet::new();
    let mut cur = keys_hdr.payload_offset() + KEYS_HEADER_LEN;
    let end = keys_hdr.end_offset();
    let mut name_buf = [0_u8; MAX_KEY_NAME_BYTES];
    for idx in 1..=entry_count {
        if end.saturating_sub(cur) < KEY_ENTRY_HEADER_LEN {
            return Err(ImgMetaError::MalformedContainer(format!(
                "truncated meta keys entry {idx} at offset {cur}"
            )));
        }
        let mut entry_hdr = [0_u8; 8];
        read_exact_at(stream, cur, &mut entry_hdr)?;
        let key_size = u64::from(u32::from_be_bytes([
            entry_hdr[0],
            entry_hdr[1],
            entry_hdr[2],
            entry_hdr[3],
        ]));
        let namespace = [entry_hdr[4], entry_hdr[5], entry_hdr[6], entry_hdr[7]];
        if key_size < KEY_ENTRY_HEADER_LEN || cur.saturating_add(key_size) > end {
            return Err(ImgMetaError::MalformedContainer(format!(
                "invalid meta keys entry size {key_size} at offset {cur}"
            )));
        }
        let raw_val_len = key_size - KEY_ENTRY_HEADER_LEN;
        let read_len = usize::try_from(raw_val_len)
            .unwrap_or(MAX_KEY_NAME_BYTES)
            .min(MAX_KEY_NAME_BYTES);
        if read_len > 0 {
            read_exact_at(
                stream,
                cur + KEY_ENTRY_HEADER_LEN,
                &mut name_buf[..read_len],
            )?;
            if is_location_meta_key(namespace, &name_buf[..read_len]) {
                location_indices.insert(idx);
            }
        }
        cur += key_size;
    }
    Ok(location_indices)
}

fn is_freeform_location_atom<S: Read + Seek>(
    stream: &mut S,
    item: BoxHeader,
) -> Result<bool, ImgMetaError> {
    let mut cur = item.payload_offset();
    let end = item.end_offset();
    let mut text_buf = [0_u8; MAX_KEY_NAME_BYTES];
    while cur < end {
        let child = read_box_header(stream, cur, end)?;
        if matches!(&child.fourcc, b"name" | b"mean") && child.payload_len() > FULL_BOX_HEADER {
            let text_len = usize::try_from(child.payload_len() - FULL_BOX_HEADER)
                .unwrap_or(MAX_KEY_NAME_BYTES)
                .min(MAX_KEY_NAME_BYTES);
            read_exact_at(
                stream,
                child.payload_offset() + FULL_BOX_HEADER,
                &mut text_buf[..text_len],
            )?;
            if contains_location_or_gps_ascii(&text_buf[..text_len]) {
                return Ok(true);
            }
        }
        cur = child.end_offset();
    }
    Ok(false)
}

fn scrub_ilst_location_items<S: Read + Write + Seek>(
    stream: &mut S,
    ilst: BoxHeader,
    location_key_indices: &HashSet<u32>,
) -> Result<(), ImgMetaError> {
    let mut cur = ilst.payload_offset();
    let end = ilst.end_offset();
    while cur < end {
        let item = read_box_header(stream, cur, end)?;
        let key_idx = u32::from_be_bytes(item.fourcc);
        let is_location = location_key_indices.contains(&key_idx)
            || is_location_fourcc(item.fourcc)
            || (item.fourcc == FOURCC_FREEFORM_ITUNES && is_freeform_location_atom(stream, item)?);
        if is_location {
            convert_box_to_free(stream, item)?;
        }
        cur = item.end_offset();
    }
    Ok(())
}

fn scrub_meta_location_box<S: Read + Write + Seek>(
    stream: &mut S,
    meta: BoxHeader,
    depth: usize,
    mdat_ranges: &[ByteRange],
    protected_media: &[ByteRange],
) -> Result<(), ImgMetaError> {
    if depth > MAX_BOX_DEPTH {
        return Err(ImgMetaError::PayloadLimit(format!(
            "ISO-BMFF box nesting exceeds max depth {MAX_BOX_DEPTH}"
        )));
    }
    let Some(children_start) = resolve_meta_children_start(stream, meta)? else {
        return Ok(());
    };
    let end = meta.end_offset();
    // Pass 1: collect all 1-based `keys` indices whose `mdta`/`udta` name indicates location/GPS.
    let mut location_key_indices = HashSet::new();
    let mut scan = children_start;
    while scan < end {
        let child = read_box_header(stream, scan, end)?;
        if &child.fourcc == b"keys" {
            location_key_indices.extend(parse_meta_location_keys(stream, child)?);
        }
        scan = child.end_offset();
    }
    // Pass 2: overwrite matching `ilst` items and direct location children with zeroed `free`.
    let mut cur = children_start;
    while cur < end {
        let child = read_box_header(stream, cur, end)?;
        match &child.fourcc {
            b"ilst" => scrub_ilst_location_items(stream, child, &location_key_indices)?,
            b"udta" => {
                scrub_udta_location_box(stream, child, depth + 1, mdat_ranges, protected_media)?;
            }
            b"meta" => {
                scrub_meta_location_box(stream, child, depth + 1, mdat_ranges, protected_media)?;
            }
            b"xml " | b"bxml" => convert_box_to_free(stream, child)?,
            b"uuid" if is_adobe_xmp_uuid_box(stream, child)? => {
                convert_box_to_free(stream, child)?;
            }
            _ if is_location_fourcc(child.fourcc) => convert_box_to_free(stream, child)?,
            _ => {}
        }
        cur = child.end_offset();
    }
    Ok(())
}

fn scrub_udta_location_box<S: Read + Write + Seek>(
    stream: &mut S,
    udta: BoxHeader,
    depth: usize,
    mdat_ranges: &[ByteRange],
    protected_media: &[ByteRange],
) -> Result<(), ImgMetaError> {
    if depth > MAX_BOX_DEPTH {
        return Err(ImgMetaError::PayloadLimit(format!(
            "ISO-BMFF box nesting exceeds max depth {MAX_BOX_DEPTH}"
        )));
    }
    let mut cur = udta.payload_offset();
    let end = udta.end_offset();
    while cur < end {
        // Legacy QuickTime `udta` atoms may end with an optional 4-byte NUL terminator (`0x00000000`).
        if end - cur == UDTA_TRAILING_NUL_LEN {
            let mut tail = [0_u8; 4];
            read_exact_at(stream, cur, &mut tail)?;
            if tail == [0_u8; 4] {
                break;
            }
        }
        let child = read_box_header(stream, cur, end)?;
        match &child.fourcc {
            b"meta" => {
                scrub_meta_location_box(stream, child, depth + 1, mdat_ranges, protected_media)?;
            }
            b"udta" => {
                scrub_udta_location_box(stream, child, depth + 1, mdat_ranges, protected_media)?;
            }
            _ if is_location_fourcc(child.fourcc) => convert_box_to_free(stream, child)?,
            _ => {}
        }
        cur = child.end_offset();
    }
    Ok(())
}

fn scrub_location_box_range<S: Read + Write + Seek>(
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
    let mut cur = start;
    while cur < end {
        let hdr = read_box_header(stream, cur, end)?;
        match &hdr.fourcc {
            b"trak" => {
                let is_gps_track = match read_track_handler_type(stream, hdr)? {
                    Some(subtype) if is_timed_gps_handler(subtype) => true,
                    Some(FOURCC_META) => track_has_timed_gps_stsd_entry(stream, hdr)?,
                    _ => false,
                };
                if is_gps_track {
                    let mut gps_samples = Vec::new();
                    collect_track_sample_ranges(stream, hdr, mdat_ranges, &mut gps_samples)?;
                    for range in gps_samples {
                        if !ranges_overlap_sorted(protected_media, range) {
                            stream
                                .seek(SeekFrom::Start(range.start))
                                .map_err(|e| ImgMetaError::Io(e.to_string()))?;
                            write_zeroes_chunked(stream, range.end - range.start)?;
                        }
                    }
                    convert_box_to_free(stream, hdr)?;
                } else {
                    scrub_location_box_range(
                        stream,
                        hdr.payload_offset(),
                        hdr.end_offset(),
                        depth + 1,
                        mdat_ranges,
                        protected_media,
                    )?;
                }
            }
            b"udta" => {
                scrub_udta_location_box(stream, hdr, depth + 1, mdat_ranges, protected_media)?;
            }
            b"meta" => {
                scrub_meta_location_box(stream, hdr, depth + 1, mdat_ranges, protected_media)?;
            }
            _ if is_location_fourcc(hdr.fourcc) => convert_box_to_free(stream, hdr)?,
            _ if is_location_recurse_container(hdr.fourcc) => {
                scrub_location_box_range(
                    stream,
                    hdr.payload_offset(),
                    hdr.end_offset(),
                    depth + 1,
                    mdat_ranges,
                    protected_media,
                )?;
            }
            _ => {}
        }
        cur = hdr.end_offset();
    }
    Ok(())
}

/// Scrubs ONLY location-bearing metadata (`©xyz`, `loci`, `xyz `, `GPS `, `gps `, `QuickTime`
/// `meta`/`keys`/`ilst` location items, and timed GPS tracks `gpmd`/`rtmd`/`camm`/`nmea` + their
/// `mdat` samples) in place on an ISO-BMFF/`QuickTime` stream (`O(1)` heap memory, exact file
/// length and `stco`/`co64`/`tfhd`/`trun` offsets preserved).
///
/// Preserves all `vide`/`soun`/`auxv` tracks, `mvhd`/`tkhd`/`mdhd` timestamps, color atoms
/// (`colr`/`clli`/`mdcv`), and non-location metadata (`©nam`, `©day`, `©too`, `©cmt`, etc.).
///
/// # Errors
///
/// Returns [`ImgMetaError`] if the stream is not a valid ISO-BMFF/`QuickTime` container, has
/// truncated/out-of-bounds box headers, exceeds box nesting or key limits, or encounters I/O errors.
pub fn scrub_isobmff_location_only<S: Read + Write + Seek>(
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
    scrub_location_box_range(stream, 0, total_len, 0, &mdat_ranges, &protected_media)
}

/// In-memory counterpart to [`scrub_isobmff_location_only`] for `MP4`/`MOV`/`M4V`/`3GP` buffers.
///
/// # Errors
///
/// Returns [`ImgMetaError`] if `bytes` is malformed, truncated, or not an ISO-BMFF/`QuickTime` file.
pub fn scrub_video_location_only_bytes(bytes: &[u8]) -> Result<Vec<u8>, ImgMetaError> {
    let mut copy = bytes.to_vec();
    let mut cursor = Cursor::new(copy.as_mut_slice());
    scrub_isobmff_location_only(&mut cursor)?;
    Ok(copy)
}
