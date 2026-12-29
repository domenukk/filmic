//! Strict-allowlist, offset-preserving, fail-closed Classic TIFF 6.0 / Adobe DNG 1.4–1.7 metadata
//! scrubber (`scrub_dng_bytes_for_share`).
//!
//! Keeps ONLY explicit structural, image-geometry, CFA, color-calibration, opcode, profile, and
//! radiometric ISO/exposure tags required to decode and develop the DNG identically. Every other
//! tag — including `GPSInfo` (`0x8825` + entire GPS IFD & values), `XMP` (`0x02BC`), `IPTC`
//! (`0x83BB`), `Photoshop` (`0x8649`), `DNGPrivateData` (`0xC634`), `MakerNote` (`0x927C`),
//! `InteroperabilityIFD` (`0xA005` + entire sub-IFD), `Make`, `Model`, `UniqueCameraModel`,
//! `LocalizedCameraModel`, `LensMake`/`LensModel`/`LensInfo`, `Software`, `Artist`, `HostComputer`,
//! `Copyright`, `CameraOwnerName`, all serial numbers, all `DateTime*`/`OffsetTime*`/`SubSecTime*`/
//! `PreviewDateTime`, `OriginalRawFileName`, `ImageUniqueID`, `RawDataUniqueID`, `ProfileName`,
//! `ProfileCopyright`, and every unknown vendor tag — is removed from the IFD and has its
//! out-of-line value payload overwritten with zero bytes (while protecting pixel/opcode spans).

use std::collections::HashSet;

use super::{BIGTIFF_BE_MAGIC, BIGTIFF_LE_MAGIC, TIFF_BE_MAGIC, TIFF_LE_MAGIC};
use crate::{error::ImgMetaError, tiff_tags::TiffEndian};

const TIFF_HEADER_LEN: usize = 8;
const IFD_COUNT_BYTES: usize = 2;
const IFD_ENTRY_BYTES: usize = 12;
const IFD_NEXT_BYTES: usize = 4;
const INLINE_VALUE_BYTES: usize = 4;
const MAX_IFD_CHAIN_DEPTH: usize = 64;
const MAX_SUB_IFD_COUNT: usize = 32;
const MAX_IFD_ENTRIES: usize = 4_096;
const MAX_STRIP_OR_TILE_COUNT: usize = 262_144;

const TAG_STRIP_OFFSETS: u16 = 0x0111;
const TAG_STRIP_BYTE_COUNTS: u16 = 0x0117;
const TAG_TILE_OFFSETS: u16 = 0x0144;
const TAG_TILE_BYTE_COUNTS: u16 = 0x0145;
const TAG_SUB_IFDS: u16 = 0x014A;
const TAG_JPEG_IF_OFFSET: u16 = 0x0201;
const TAG_JPEG_IF_BYTE_COUNT: u16 = 0x0202;
const TAG_XMP: u16 = 0x02BC;
const TAG_EXIF_IFD: u16 = 0x8769;
const TAG_GPS_IFD: u16 = 0x8825;
const TAG_INTEROP_IFD: u16 = 0xA005;

#[derive(Clone, Copy)]
struct ByteSpan {
    start: usize,
    end: usize,
}

impl ByteSpan {
    const fn overlaps(self, other: Self) -> bool {
        self.start < other.end && other.start < self.end
    }
}

#[derive(Clone, Copy)]
struct RawIfdEntry {
    tag: u16,
    field_type: u16,
    count: u32,
    value_or_offset: u32,
    raw: [u8; IFD_ENTRY_BYTES],
}

impl RawIfdEntry {
    fn total_bytes(self) -> Option<usize> {
        let unit = tiff_type_unit_bytes(self.field_type)?;
        usize::try_from(self.count).ok()?.checked_mul(unit)
    }

    fn out_of_line_span(self, file_len: usize) -> Option<ByteSpan> {
        let len = self.total_bytes()?;
        if len <= INLINE_VALUE_BYTES {
            return None;
        }
        let start = usize::try_from(self.value_or_offset).ok()?;
        let end = start.checked_add(len)?;
        (start >= TIFF_HEADER_LEN && end <= file_len).then_some(ByteSpan { start, end })
    }
}

const fn tiff_type_unit_bytes(field_type: u16) -> Option<usize> {
    match field_type {
        1 | 2 | 6 | 7 => Some(1),
        3 | 8 => Some(2),
        4 | 9 | 11 | 13 => Some(4),
        5 | 10 | 12 => Some(8),
        _ => None,
    }
}

/// Strict allowlist of Classic TIFF 6.0, TIFF/EP, and Adobe DNG 1.4–1.7 tags needed for lossless
/// image/CFA decoding, orientation, color calibration, profile tables, and lens/gain opcodes.
const fn is_allowed_main_or_subifd_tag(tag: u16) -> bool {
    matches!(
        tag,
        // Baseline/Extended TIFF image structure, geometry, color & tiling
        0x00FE | 0x00FF | 0x0100 | 0x0101 | 0x0102 | 0x0103 | 0x0106 | 0x010A | 0x0111
            | 0x0112 | 0x0115 | 0x0116 | 0x0117 | 0x011A | 0x011B | 0x011C | 0x0128 | 0x013D
            | 0x013E | 0x013F | 0x0140 | 0x0142 | 0x0143 | 0x0144 | 0x0145 | 0x014A | 0x0152
            | 0x0153 | 0x015B | 0x0201 | 0x0202 | 0x0211 | 0x0212 | 0x0213 | 0x0214
            // TIFF/EP CFA, ICC profile, and radiometric ISO (for noise model)
            | 0x828D | 0x828E | 0x8773 | 0x8827 | 0x8830 | 0x8832 | 0x9217
            // Adobe DNG 1.4–1.7 core rendering, CFA, calibration, profile tables & opcodes
            | 0xC612 | 0xC613 | 0xC616 | 0xC617 | 0xC618 | 0xC619 | 0xC61A | 0xC61B | 0xC61C
            | 0xC61D | 0xC61E | 0xC61F | 0xC620 | 0xC621 | 0xC622 | 0xC623 | 0xC624 | 0xC625
            | 0xC626 | 0xC627 | 0xC628 | 0xC629 | 0xC62A | 0xC62B | 0xC62C | 0xC62D | 0xC62E
            | 0xC631 | 0xC632 | 0xC633 | 0xC65A | 0xC65B | 0xC65C | 0xC68D | 0xC68E | 0xC68F
            | 0xC690 | 0xC691 | 0xC692 | 0xC6BF | 0xC6F9 | 0xC6FA | 0xC6FB | 0xC6FC | 0xC6FD
            | 0xC714 | 0xC715 | 0xC71A | 0xC71E | 0xC71F | 0xC725 | 0xC726 | 0xC740 | 0xC741
            | 0xC74E | 0xC761 | 0xC78E | 0xC791 | 0xC792 | 0xC793 | 0xC7A1 | 0xC7B5 | 0xCD2D
            | 0xCD3F | 0xCD40 | 0xCD43 | 0xCD48
    )
}

/// Inside `ExifIFD` (`0x8769`), keep ONLY numeric ISO/sensitivity tags used by sensor noise models
/// (stripping all timestamps, timezones, serials, owner, lens names, `MakerNote`, `UserComment`, etc.).
const fn is_allowed_exif_subifd_tag(tag: u16) -> bool {
    matches!(tag, 0x8827 | 0x8830 | 0x8832 | 0xA302)
}

#[inline]
fn read_u16(bytes: &[u8], off: usize, endian: TiffEndian) -> u16 {
    let pair = [bytes[off], bytes[off + 1]];
    match endian {
        TiffEndian::Little => u16::from_le_bytes(pair),
        TiffEndian::Big => u16::from_be_bytes(pair),
    }
}

#[inline]
fn read_u32(bytes: &[u8], off: usize, endian: TiffEndian) -> u32 {
    let quad = [bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]];
    match endian {
        TiffEndian::Little => u32::from_le_bytes(quad),
        TiffEndian::Big => u32::from_be_bytes(quad),
    }
}

#[inline]
fn write_u16(bytes: &mut [u8], off: usize, val: u16, endian: TiffEndian) {
    let pair = match endian {
        TiffEndian::Little => val.to_le_bytes(),
        TiffEndian::Big => val.to_be_bytes(),
    };
    bytes[off..off + 2].copy_from_slice(&pair);
}

#[inline]
fn write_u32(bytes: &mut [u8], off: usize, val: u32, endian: TiffEndian) {
    let quad = match endian {
        TiffEndian::Little => val.to_le_bytes(),
        TiffEndian::Big => val.to_be_bytes(),
    };
    bytes[off..off + 4].copy_from_slice(&quad);
}

fn parse_ifd(
    bytes: &[u8],
    off: usize,
    endian: TiffEndian,
) -> Result<(Vec<RawIfdEntry>, u32, usize), ImgMetaError> {
    if off < TIFF_HEADER_LEN || off.saturating_add(IFD_COUNT_BYTES + IFD_NEXT_BYTES) > bytes.len() {
        return Err(ImgMetaError::MalformedContainer(format!(
            "out-of-bounds TIFF IFD offset {off} (len {})",
            bytes.len()
        )));
    }
    let count = usize::from(read_u16(bytes, off, endian));
    if count > MAX_IFD_ENTRIES {
        return Err(ImgMetaError::PayloadLimit(format!(
            "TIFF IFD entry count {count} exceeds {MAX_IFD_ENTRIES}"
        )));
    }
    let end = off
        .checked_add(IFD_COUNT_BYTES)
        .and_then(|p| p.checked_add(count.checked_mul(IFD_ENTRY_BYTES)?))
        .and_then(|p| p.checked_add(IFD_NEXT_BYTES))
        .filter(|&e| e <= bytes.len())
        .ok_or_else(|| {
            ImgMetaError::MalformedContainer(format!("truncated TIFF IFD at offset {off}"))
        })?;
    let mut entries = Vec::with_capacity(count);
    let mut cur = off + IFD_COUNT_BYTES;
    for _ in 0..count {
        let mut raw = [0_u8; IFD_ENTRY_BYTES];
        raw.copy_from_slice(&bytes[cur..cur + IFD_ENTRY_BYTES]);
        entries.push(RawIfdEntry {
            tag: read_u16(bytes, cur, endian),
            field_type: read_u16(bytes, cur + 2, endian),
            count: read_u32(bytes, cur + 4, endian),
            value_or_offset: read_u32(bytes, cur + 8, endian),
            raw,
        });
        cur += IFD_ENTRY_BYTES;
    }
    let next = read_u32(bytes, cur, endian);
    Ok((entries, next, end))
}

fn read_uint_list(
    bytes: &[u8],
    endian: TiffEndian,
    entry: RawIfdEntry,
    max_items: usize,
) -> Result<Vec<usize>, ImgMetaError> {
    let unit = match entry.field_type {
        3 => 2_usize,
        4 | 13 => 4_usize,
        other => {
            return Err(ImgMetaError::MalformedContainer(format!(
                "unexpected TIFF integer field type {other} for tag 0x{:04X}",
                entry.tag
            )));
        }
    };
    let count = usize::try_from(entry.count).map_err(|_| {
        ImgMetaError::PayloadLimit(format!("TIFF tag 0x{:04X} count overflow", entry.tag))
    })?;
    if count > max_items {
        return Err(ImgMetaError::PayloadLimit(format!(
            "TIFF tag 0x{:04X} count {count} exceeds limit {max_items}",
            entry.tag
        )));
    }
    let total = count.checked_mul(unit).ok_or_else(|| {
        ImgMetaError::PayloadLimit(format!("TIFF tag 0x{:04X} byte size overflow", entry.tag))
    })?;
    let mut out = Vec::with_capacity(count);
    if total <= INLINE_VALUE_BYTES {
        for i in 0..count {
            let v = if unit == 2 {
                usize::from(read_u16(&entry.raw, 8 + i * 2, endian))
            } else {
                usize::try_from(read_u32(&entry.raw, 8, endian)).map_err(|_| {
                    ImgMetaError::PayloadLimit("TIFF offset exceeds address space".to_owned())
                })?
            };
            out.push(v);
        }
        return Ok(out);
    }
    let base = usize::try_from(entry.value_or_offset).map_err(|_| {
        ImgMetaError::PayloadLimit("TIFF out-of-line offset exceeds address space".to_owned())
    })?;
    if base < TIFF_HEADER_LEN || base.checked_add(total).is_none_or(|e| e > bytes.len()) {
        return Err(ImgMetaError::MalformedContainer(format!(
            "out-of-bounds TIFF array for tag 0x{:04X} at offset {base} (len {total})",
            entry.tag
        )));
    }
    for i in 0..count {
        let v = if unit == 2 {
            usize::from(read_u16(bytes, base + i * 2, endian))
        } else {
            usize::try_from(read_u32(bytes, base + i * 4, endian)).map_err(|_| {
                ImgMetaError::PayloadLimit("TIFF offset exceeds address space".to_owned())
            })?
        };
        out.push(v);
    }
    Ok(out)
}

fn zero_span_unprotected(bytes: &mut [u8], span: ByteSpan, protected: &[ByteSpan]) {
    if span.start >= span.end || span.end > bytes.len() {
        return;
    }
    if protected.iter().any(|p| p.overlaps(span)) {
        return;
    }
    bytes[span.start..span.end].fill(0);
}

fn collect_protected_spans(
    bytes: &[u8],
    endian: TiffEndian,
    start_off: usize,
    is_exif_subifd: bool,
    protected: &mut Vec<ByteSpan>,
    visited: &mut HashSet<usize>,
) -> Result<(), ImgMetaError> {
    let mut cur = start_off;
    let mut depth = 0_usize;
    while cur != 0 && depth < MAX_IFD_CHAIN_DEPTH {
        if !visited.insert(cur) {
            break;
        }
        depth += 1;
        let (entries, next, end) = parse_ifd(bytes, cur, endian)?;
        protected.push(ByteSpan { start: cur, end });
        for pair in [
            (TAG_STRIP_OFFSETS, TAG_STRIP_BYTE_COUNTS),
            (TAG_TILE_OFFSETS, TAG_TILE_BYTE_COUNTS),
            (TAG_JPEG_IF_OFFSET, TAG_JPEG_IF_BYTE_COUNT),
        ] {
            if let (Some(oe), Some(ce)) = (
                entries.iter().find(|e| e.tag == pair.0).copied(),
                entries.iter().find(|e| e.tag == pair.1).copied(),
            ) {
                let max_chunks = MAX_STRIP_OR_TILE_COUNT.min(bytes.len() / 2).max(1);
                let offs = read_uint_list(bytes, endian, oe, max_chunks)?;
                let lens = read_uint_list(bytes, endian, ce, max_chunks)?;
                for (o, l) in offs.into_iter().zip(lens) {
                    if let Some(e) = o.checked_add(l)
                        && e <= bytes.len()
                        && l > 0
                    {
                        protected.push(ByteSpan { start: o, end: e });
                    }
                }
            }
        }
        for entry in entries {
            let allowed = if is_exif_subifd {
                is_allowed_exif_subifd_tag(entry.tag)
            } else {
                is_allowed_main_or_subifd_tag(entry.tag)
            };
            if allowed && let Some(sp) = entry.out_of_line_span(bytes.len()) {
                protected.push(sp);
            }
            if !is_exif_subifd && entry.tag == TAG_SUB_IFDS {
                for sub in read_uint_list(bytes, endian, entry, MAX_SUB_IFD_COUNT)? {
                    if sub != 0 {
                        collect_protected_spans(bytes, endian, sub, false, protected, visited)?;
                    }
                }
            }
            if !is_exif_subifd && entry.tag == TAG_EXIF_IFD {
                for sub in read_uint_list(bytes, endian, entry, 1)? {
                    if sub != 0 {
                        collect_protected_spans(bytes, endian, sub, true, protected, visited)?;
                    }
                }
            }
        }
        cur = usize::try_from(next).unwrap_or(0);
    }
    if cur != 0 && !visited.contains(&cur) {
        return Err(ImgMetaError::PayloadLimit(format!(
            "TIFF IFD chain exceeds maximum depth {MAX_IFD_CHAIN_DEPTH}"
        )));
    }
    Ok(())
}

fn wipe_entire_sub_ifd(
    bytes: &mut [u8],
    endian: TiffEndian,
    start_off: usize,
    protected: &[ByteSpan],
    wiped: &mut HashSet<usize>,
) -> Result<(), ImgMetaError> {
    let mut cur = start_off;
    let mut depth = 0_usize;
    while cur != 0 && depth < MAX_IFD_CHAIN_DEPTH {
        if !wiped.insert(cur) {
            break;
        }
        depth += 1;
        let (entries, next, end) = parse_ifd(bytes, cur, endian)?;
        for entry in entries {
            if let Some(sp) = entry.out_of_line_span(bytes.len()) {
                zero_span_unprotected(bytes, sp, protected);
            }
        }
        zero_span_unprotected(bytes, ByteSpan { start: cur, end }, protected);
        cur = usize::try_from(next).unwrap_or(0);
    }
    if cur != 0 && !wiped.contains(&cur) {
        return Err(ImgMetaError::PayloadLimit(format!(
            "TIFF sub-IFD chain exceeds maximum depth {MAX_IFD_CHAIN_DEPTH}"
        )));
    }
    Ok(())
}

fn scrub_embedded_jpeg_preview(
    bytes: &mut [u8],
    endian: TiffEndian,
    entries: &[RawIfdEntry],
) -> Result<Option<u32>, ImgMetaError> {
    let (Some(oe), Some(ce)) = (
        entries
            .iter()
            .find(|e| e.tag == TAG_JPEG_IF_OFFSET)
            .copied(),
        entries
            .iter()
            .find(|e| e.tag == TAG_JPEG_IF_BYTE_COUNT)
            .copied(),
    ) else {
        return Ok(None);
    };
    let offs = read_uint_list(bytes, endian, oe, 1)?;
    let lens = read_uint_list(bytes, endian, ce, 1)?;
    let (Some(&off), Some(&len)) = (offs.first(), lens.first()) else {
        return Ok(None);
    };
    if len == 0 {
        return Ok(None);
    }
    let end = off
        .checked_add(len)
        .filter(|&e| off >= TIFF_HEADER_LEN && e <= bytes.len())
        .ok_or_else(|| {
            ImgMetaError::MalformedContainer("out-of-bounds TIFF embedded JPEG preview".to_owned())
        })?;
    let clean = super::photo::scrub_jpeg_for_share(&bytes[off..end])?;
    if clean.len() > len {
        return Err(ImgMetaError::MalformedContainer(
            "scrubbed embedded JPEG preview exceeded original span".to_owned(),
        ));
    }
    bytes[off..off + clean.len()].copy_from_slice(&clean);
    bytes[off + clean.len()..end].fill(0);
    let new_len = u32::try_from(clean.len()).map_err(|_| {
        ImgMetaError::PayloadLimit("embedded JPEG preview exceeds u32 length".to_owned())
    })?;
    Ok(Some(new_len))
}

fn scrub_ifd_chain(
    bytes: &mut [u8],
    endian: TiffEndian,
    start_off: usize,
    is_exif_subifd: bool,
    protected: &[ByteSpan],
    visited: &mut HashSet<usize>,
    wiped: &mut HashSet<usize>,
) -> Result<usize, ImgMetaError> {
    let mut cur = start_off;
    let mut head_kept: Option<usize> = None;
    let mut depth = 0_usize;
    while cur != 0 && depth < MAX_IFD_CHAIN_DEPTH {
        if !visited.insert(cur) {
            break;
        }
        depth += 1;
        let (entries, next, end) = parse_ifd(bytes, cur, endian)?;
        let scrubbed_jpeg_len = if is_exif_subifd {
            None
        } else {
            scrub_embedded_jpeg_preview(bytes, endian, &entries)?
        };
        let mut kept: Vec<RawIfdEntry> = Vec::with_capacity(entries.len());
        for mut entry in entries {
            if matches!(entry.tag, TAG_GPS_IFD | TAG_INTEROP_IFD) {
                for sub in read_uint_list(bytes, endian, entry, 1)? {
                    wipe_entire_sub_ifd(bytes, endian, sub, protected, wiped)?;
                }
                if let Some(sp) = entry.out_of_line_span(bytes.len()) {
                    zero_span_unprotected(bytes, sp, protected);
                }
                continue;
            }
            if !is_exif_subifd && entry.tag == TAG_SUB_IFDS {
                for sub in read_uint_list(bytes, endian, entry, MAX_SUB_IFD_COUNT)? {
                    if sub != 0 {
                        scrub_ifd_chain(bytes, endian, sub, false, protected, visited, wiped)?;
                    }
                }
                kept.push(entry);
                continue;
            }
            if !is_exif_subifd && entry.tag == TAG_EXIF_IFD {
                let subs = read_uint_list(bytes, endian, entry, 1)?;
                if let Some(&exif_off) = subs.first()
                    && exif_off != 0
                {
                    let rem =
                        scrub_ifd_chain(bytes, endian, exif_off, true, protected, visited, wiped)?;
                    if rem == 0 {
                        let empty_end = exif_off + IFD_COUNT_BYTES + IFD_NEXT_BYTES;
                        if empty_end <= bytes.len() {
                            bytes[exif_off..empty_end].fill(0);
                        }
                        continue;
                    }
                    kept.push(entry);
                }
                continue;
            }
            let allowed = if is_exif_subifd {
                is_allowed_exif_subifd_tag(entry.tag)
            } else {
                is_allowed_main_or_subifd_tag(entry.tag)
            };
            if allowed {
                if entry.tag == TAG_JPEG_IF_BYTE_COUNT
                    && let Some(new_len) = scrubbed_jpeg_len
                {
                    if entry.field_type == 3 {
                        let new_u16 = u16::try_from(new_len).unwrap_or(u16::MAX);
                        write_u16(&mut entry.raw, 8, new_u16, endian);
                    } else {
                        write_u32(&mut entry.raw, 8, new_len, endian);
                    }
                }
                kept.push(entry);
            } else if let Some(sp) = entry.out_of_line_span(bytes.len()) {
                zero_span_unprotected(bytes, sp, protected);
            }
        }
        let kept_u16 = u16::try_from(kept.len()).unwrap_or(u16::MAX);
        write_u16(bytes, cur, kept_u16, endian);
        let mut wr = cur + IFD_COUNT_BYTES;
        for entry in &kept {
            bytes[wr..wr + IFD_ENTRY_BYTES].copy_from_slice(&entry.raw);
            wr += IFD_ENTRY_BYTES;
        }
        write_u32(bytes, wr, next, endian);
        wr += IFD_NEXT_BYTES;
        if wr < end {
            bytes[wr..end].fill(0);
        }
        if head_kept.is_none() {
            head_kept = Some(kept.len());
        }
        cur = usize::try_from(next).unwrap_or(0);
    }
    if cur != 0 && !visited.contains(&cur) {
        return Err(ImgMetaError::PayloadLimit(format!(
            "TIFF IFD chain exceeds maximum depth {MAX_IFD_CHAIN_DEPTH}"
        )));
    }
    Ok(head_kept.unwrap_or(0))
}

/// Scrubs a Classic TIFF 6.0 / Adobe DNG 1.4–1.7 byte slice in place via a strict rendering and
/// calibration tag allowlist while keeping exact byte length and pixel/strip/tile offsets.
///
/// # Errors
///
/// Returns [`ImgMetaError::UnsupportedFeature`] on `BigTIFF` or [`ImgMetaError::MalformedContainer`]
/// on non-TIFF headers or out-of-bounds IFD structures.
pub fn scrub_dng_bytes_for_share(bytes: &[u8]) -> Result<Vec<u8>, ImgMetaError> {
    if bytes.len() < TIFF_HEADER_LEN {
        return Err(ImgMetaError::MalformedContainer(
            "DNG/TIFF buffer shorter than 8-byte header".to_owned(),
        ));
    }
    if bytes.starts_with(&BIGTIFF_LE_MAGIC) || bytes.starts_with(&BIGTIFF_BE_MAGIC) {
        return Err(ImgMetaError::UnsupportedFeature(
            "BigTIFF metadata scrubbing is not supported".to_owned(),
        ));
    }
    let endian = if bytes.starts_with(&TIFF_LE_MAGIC) {
        TiffEndian::Little
    } else if bytes.starts_with(&TIFF_BE_MAGIC) {
        TiffEndian::Big
    } else {
        return Err(ImgMetaError::MalformedContainer(
            "input is not a Classic TIFF or Adobe DNG container".to_owned(),
        ));
    };
    let first_ifd = usize::try_from(read_u32(bytes, 4, endian)).map_err(|_| {
        ImgMetaError::MalformedContainer("TIFF first IFD offset overflow".to_owned())
    })?;
    let mut out = bytes.to_vec();
    let mut protected = vec![ByteSpan {
        start: 0,
        end: TIFF_HEADER_LEN,
    }];
    let mut collect_visited = HashSet::new();
    collect_protected_spans(
        &out,
        endian,
        first_ifd,
        false,
        &mut protected,
        &mut collect_visited,
    )?;
    let mut scrub_visited = HashSet::new();
    let mut wiped = HashSet::new();
    scrub_ifd_chain(
        &mut out,
        endian,
        first_ifd,
        false,
        &protected,
        &mut scrub_visited,
        &mut wiped,
    )?;
    Ok(out)
}

fn validate_classic_tiff_header(bytes: &[u8]) -> Result<(TiffEndian, usize), ImgMetaError> {
    if bytes.len() < TIFF_HEADER_LEN {
        return Err(ImgMetaError::MalformedContainer(
            "DNG/TIFF buffer shorter than 8-byte header".to_owned(),
        ));
    }
    if bytes.starts_with(&BIGTIFF_LE_MAGIC) || bytes.starts_with(&BIGTIFF_BE_MAGIC) {
        return Err(ImgMetaError::UnsupportedFeature(
            "BigTIFF metadata scrubbing is not supported".to_owned(),
        ));
    }
    let endian = if bytes.starts_with(&TIFF_LE_MAGIC) {
        TiffEndian::Little
    } else if bytes.starts_with(&TIFF_BE_MAGIC) {
        TiffEndian::Big
    } else {
        return Err(ImgMetaError::MalformedContainer(
            "input is not a Classic TIFF or Adobe DNG container".to_owned(),
        ));
    };
    let first_ifd = usize::try_from(read_u32(bytes, 4, endian)).map_err(|_| {
        ImgMetaError::MalformedContainer("TIFF first IFD offset overflow".to_owned())
    })?;
    Ok((endian, first_ifd))
}

fn collect_non_gps_protected_spans(
    bytes: &[u8],
    endian: TiffEndian,
    start_off: usize,
    is_exif_subifd: bool,
    exclude_xmp: bool,
    protected: &mut Vec<ByteSpan>,
    visited: &mut HashSet<usize>,
) -> Result<(), ImgMetaError> {
    let mut cur = start_off;
    let mut depth = 0_usize;
    while cur != 0 && depth < MAX_IFD_CHAIN_DEPTH {
        if !visited.insert(cur) {
            break;
        }
        depth += 1;
        let (entries, next, end) = parse_ifd(bytes, cur, endian)?;
        protected.push(ByteSpan { start: cur, end });
        for pair in [
            (TAG_STRIP_OFFSETS, TAG_STRIP_BYTE_COUNTS),
            (TAG_TILE_OFFSETS, TAG_TILE_BYTE_COUNTS),
            (TAG_JPEG_IF_OFFSET, TAG_JPEG_IF_BYTE_COUNT),
        ] {
            if let (Some(oe), Some(ce)) = (
                entries.iter().find(|e| e.tag == pair.0).copied(),
                entries.iter().find(|e| e.tag == pair.1).copied(),
            ) {
                let max_chunks = MAX_STRIP_OR_TILE_COUNT.min(bytes.len() / 2).max(1);
                let offs = read_uint_list(bytes, endian, oe, max_chunks)?;
                let lens = read_uint_list(bytes, endian, ce, max_chunks)?;
                for (o, l) in offs.into_iter().zip(lens) {
                    if let Some(e) = o.checked_add(l)
                        && e <= bytes.len()
                        && l > 0
                    {
                        protected.push(ByteSpan { start: o, end: e });
                    }
                }
            }
        }
        for entry in entries {
            if entry.tag == TAG_GPS_IFD {
                continue;
            }
            let skip_xmp = exclude_xmp && !is_exif_subifd && entry.tag == TAG_XMP;
            if !skip_xmp && let Some(sp) = entry.out_of_line_span(bytes.len()) {
                protected.push(sp);
            }
            if !is_exif_subifd && entry.tag == TAG_SUB_IFDS {
                for sub in read_uint_list(bytes, endian, entry, MAX_SUB_IFD_COUNT)? {
                    if sub != 0 {
                        collect_non_gps_protected_spans(
                            bytes,
                            endian,
                            sub,
                            false,
                            exclude_xmp,
                            protected,
                            visited,
                        )?;
                    }
                }
            }
            if !is_exif_subifd && entry.tag == TAG_EXIF_IFD {
                for sub in read_uint_list(bytes, endian, entry, 1)? {
                    if sub != 0 {
                        collect_non_gps_protected_spans(
                            bytes,
                            endian,
                            sub,
                            true,
                            exclude_xmp,
                            protected,
                            visited,
                        )?;
                    }
                }
            }
        }
        cur = usize::try_from(next).unwrap_or(0);
    }
    if cur != 0 && !visited.contains(&cur) {
        return Err(ImgMetaError::PayloadLimit(format!(
            "TIFF IFD chain exceeds maximum depth {MAX_IFD_CHAIN_DEPTH}"
        )));
    }
    Ok(())
}

fn rewrite_xmp_entry_in_place(
    bytes: &mut [u8],
    endian: TiffEndian,
    mut entry: RawIfdEntry,
    protected: &[ByteSpan],
    rewrite_xmp: &mut dyn FnMut(&[u8]) -> Option<Vec<u8>>,
) -> Result<Option<RawIfdEntry>, ImgMetaError> {
    let Some(old_len) = entry.total_bytes() else {
        return Ok(Some(entry));
    };
    let old_span = entry.out_of_line_span(bytes.len());
    let old_slice: Vec<u8> = if old_len <= INLINE_VALUE_BYTES {
        entry.raw[8..8 + old_len].to_vec()
    } else if let Some(sp) = old_span {
        bytes[sp.start..sp.end].to_vec()
    } else {
        return Ok(Some(entry));
    };
    let Some(new_xmp) = rewrite_xmp(&old_slice) else {
        return Ok(Some(entry));
    };
    if new_xmp.len() > old_len {
        return Err(ImgMetaError::PayloadLimit(format!(
            "rewritten TIFF XMP ({} B) exceeds existing in-place slot ({old_len} B)",
            new_xmp.len()
        )));
    }
    if new_xmp.is_empty() {
        if let Some(sp) = old_span {
            zero_span_unprotected(bytes, sp, protected);
        }
        return Ok(None);
    }
    let new_count = u32::try_from(new_xmp.len()).map_err(|_| {
        ImgMetaError::PayloadLimit("rewritten TIFF XMP length exceeds u32".to_owned())
    })?;
    // Normalize to TYPE_BYTE (1) with exact byte count.
    write_u16(&mut entry.raw, 2, 1, endian);
    write_u32(&mut entry.raw, 4, new_count, endian);
    if new_xmp.len() <= INLINE_VALUE_BYTES {
        if let Some(sp) = old_span {
            zero_span_unprotected(bytes, sp, protected);
        }
        entry.raw[8..12].fill(0);
        entry.raw[8..8 + new_xmp.len()].copy_from_slice(&new_xmp);
    } else if let Some(sp) = old_span {
        bytes[sp.start..sp.start + new_xmp.len()].copy_from_slice(&new_xmp);
        bytes[sp.start + new_xmp.len()..sp.end].fill(0);
    }
    Ok(Some(entry))
}

type XmpRewriter<'a> = &'a mut dyn FnMut(&[u8]) -> Option<Vec<u8>>;

struct GpsScrubCtx<'a> {
    endian: TiffEndian,
    protected: &'a [ByteSpan],
    visited: HashSet<usize>,
    wiped: HashSet<usize>,
}

fn scrub_gps_ifd_chain(
    bytes: &mut [u8],
    ctx: &mut GpsScrubCtx<'_>,
    start_off: usize,
    is_exif_subifd: bool,
    mut rewrite_xmp: Option<XmpRewriter<'_>>,
) -> Result<(), ImgMetaError> {
    let endian = ctx.endian;
    let mut cur = start_off;
    let mut depth = 0_usize;
    while cur != 0 && depth < MAX_IFD_CHAIN_DEPTH {
        if !ctx.visited.insert(cur) {
            break;
        }
        depth += 1;
        let (entries, next, end) = parse_ifd(bytes, cur, endian)?;
        let mut kept = Vec::with_capacity(entries.len());
        for entry in entries {
            if entry.tag == TAG_GPS_IFD {
                for sub in read_uint_list(bytes, endian, entry, 1)? {
                    wipe_entire_sub_ifd(bytes, endian, sub, ctx.protected, &mut ctx.wiped)?;
                }
                if let Some(sp) = entry.out_of_line_span(bytes.len()) {
                    zero_span_unprotected(bytes, sp, ctx.protected);
                }
                continue;
            }
            if !is_exif_subifd
                && entry.tag == TAG_XMP
                && let Some(rewriter) = rewrite_xmp.as_deref_mut()
            {
                if let Some(updated) =
                    rewrite_xmp_entry_in_place(bytes, endian, entry, ctx.protected, rewriter)?
                {
                    kept.push(updated);
                }
                continue;
            }
            if !is_exif_subifd && entry.tag == TAG_SUB_IFDS {
                for sub in read_uint_list(bytes, endian, entry, MAX_SUB_IFD_COUNT)? {
                    if sub != 0 {
                        scrub_gps_ifd_chain(bytes, ctx, sub, false, None)?;
                    }
                }
            } else if !is_exif_subifd && entry.tag == TAG_EXIF_IFD {
                for sub in read_uint_list(bytes, endian, entry, 1)? {
                    if sub != 0 {
                        scrub_gps_ifd_chain(bytes, ctx, sub, true, None)?;
                    }
                }
            }
            kept.push(entry);
        }
        let kept_u16 = u16::try_from(kept.len()).unwrap_or(u16::MAX);
        write_u16(bytes, cur, kept_u16, endian);
        let mut wr = cur + IFD_COUNT_BYTES;
        for entry in &kept {
            bytes[wr..wr + IFD_ENTRY_BYTES].copy_from_slice(&entry.raw);
            wr += IFD_ENTRY_BYTES;
        }
        write_u32(bytes, wr, next, endian);
        wr += IFD_NEXT_BYTES;
        if wr < end {
            bytes[wr..end].fill(0);
        }
        cur = usize::try_from(next).unwrap_or(0);
    }
    if cur != 0 && !ctx.visited.contains(&cur) {
        return Err(ImgMetaError::PayloadLimit(format!(
            "TIFF IFD chain exceeds maximum depth {MAX_IFD_CHAIN_DEPTH}"
        )));
    }
    Ok(())
}

/// Removes ONLY `GPSInfoIFD` (`0x8825` pointer + entire GPS sub-IFD + out-of-line GPS values)
/// from a Classic TIFF/DNG or EXIF TIFF payload in place while keeping every other EXIF, camera,
/// lens, timestamp, calibration, and pixel tag byte-for-byte intact with exact offsets preserved.
///
/// # Errors
///
/// Returns [`ImgMetaError::UnsupportedFeature`] on `BigTIFF` or [`ImgMetaError::MalformedContainer`]
/// on invalid/truncated TIFF headers or out-of-bounds IFD structures.
pub fn scrub_tiff_gps_only(bytes: &[u8]) -> Result<Vec<u8>, ImgMetaError> {
    let (endian, first_ifd) = validate_classic_tiff_header(bytes)?;
    let mut out = bytes.to_vec();
    let mut protected = vec![ByteSpan {
        start: 0,
        end: TIFF_HEADER_LEN,
    }];
    let mut collect_visited = HashSet::new();
    collect_non_gps_protected_spans(
        &out,
        endian,
        first_ifd,
        false,
        false,
        &mut protected,
        &mut collect_visited,
    )?;
    let mut ctx = GpsScrubCtx {
        endian,
        protected: &protected,
        visited: HashSet::new(),
        wiped: HashSet::new(),
    };
    scrub_gps_ifd_chain(&mut out, &mut ctx, first_ifd, false, None)?;
    Ok(out)
}

/// Removes `GPSInfoIFD` (`0x8825`) in place AND optionally rewrites `IFD0` `TAG_XMP` (`0x02BC`)
/// in place (zero-filling any freed trailing slack so zero prior GPS bytes remain anywhere in the
/// file) while preserving exact file length, all strip/tile offsets, and every non-GPS tag.
///
/// # Errors
///
/// Returns [`ImgMetaError`] if `bytes` is not a valid Classic TIFF/DNG or if the rewritten XMP
/// exceeds the original `TAG_XMP` byte length.
pub fn scrub_tiff_gps_and_rewrite_xmp<F>(
    bytes: &[u8],
    mut rewrite_xmp: F,
) -> Result<Vec<u8>, ImgMetaError>
where
    F: FnMut(&[u8]) -> Option<Vec<u8>>,
{
    let (endian, first_ifd) = validate_classic_tiff_header(bytes)?;
    let mut out = bytes.to_vec();
    let mut protected = vec![ByteSpan {
        start: 0,
        end: TIFF_HEADER_LEN,
    }];
    let mut collect_visited = HashSet::new();
    collect_non_gps_protected_spans(
        &out,
        endian,
        first_ifd,
        false,
        true,
        &mut protected,
        &mut collect_visited,
    )?;
    let mut ctx = GpsScrubCtx {
        endian,
        protected: &protected,
        visited: HashSet::new(),
        wiped: HashSet::new(),
    };
    scrub_gps_ifd_chain(&mut out, &mut ctx, first_ifd, false, Some(&mut rewrite_xmp))?;
    Ok(out)
}
