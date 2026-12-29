//! Strict-allowlist, streaming (`Read + Write + Seek`), offset-preserving EBML / Matroska /
//! `WebM` (`0x1A 0x45 0xDF 0xA3`) metadata scrubber.
//!
//! Operates in `O(1)` heap memory without buffering `Cluster` media payloads and preserves exact
//! byte offsets for every `Cluster`, `SeekHead`, and `Cues` entry. Every metadata, tag, chapter,
//! attachment, timestamp, application-name, title, filename, UID, track-name, or unrecognized
//! element is overwritten in place with an exact-length EBML `Void` (`0xEC`) element whose payload
//! is zero-filled. Supports both fixed-size and unknown-size streaming `Segment` containers
//! (as emitted by browser `MediaRecorder`).

use std::io::{Cursor, Read, Seek, SeekFrom, Write};

use super::{read_exact_at, write_all_at, write_zeroes_chunked};
use crate::error::ImgMetaError;

/// Canonical 4-byte EBML header element ID (`WebM` / `Matroska`).
pub const EBML_MAGIC: [u8; 4] = [0x1A, 0x45, 0xDF, 0xA3];

const ID_EBML: u32 = 0x1A45_DFA3;
const ID_SEGMENT: u32 = 0x1853_8067;
const ID_VOID: u32 = 0xEC;
const ID_CRC32: u32 = 0xBF;
const ID_SEEK_HEAD: u32 = 0x114D_9B74;
const ID_INFO: u32 = 0x1549_A966;
const ID_TRACKS: u32 = 0x1654_AE6B;
const ID_TRACK_ENTRY: u32 = 0xAE;
const ID_CLUSTER: u32 = 0x1F43_B675;
const ID_CUES: u32 = 0x1C53_BB6B;
const ID_CHAPTERS: u32 = 0x1043_A770;
const ID_ATTACHMENTS: u32 = 0x1941_A469;
const ID_TAGS: u32 = 0x1254_C367;

// Info child allowlist: only playback timing scale & duration (drops DateUTC, Title,
// SegmentUID, PrevUID, NextUID, SegmentFamily, *Filename, ChapterTranslate).
// Mandatory Matroska UTF-8 app identifiers (`MuxingApp` 0x4D80, `WritingApp` 0x5741) are emptied
// in place to `""` + trailing `Void` so strict RFC 9559 demuxers (`matroska-demuxer`) still open
// the container cleanly with zero leaked app/muxer strings.
const ID_INFO_TIMESTAMP_SCALE: u32 = 0x002A_D7B1;
const ID_INFO_DURATION: u32 = 0x4489;
const ID_INFO_MUXING_APP: u32 = 0x4D80;
const ID_INFO_WRITING_APP: u32 = 0x5741;
const ID_TRACK_UID: u32 = 0x73C5;

// TrackEntry child allowlist: structural/codec/color/audio/video parameters only (drops Name
// 0x536E, CodecName 0x258688, Language/LanguageBCP47, AttachmentLink, etc.; TrackUID 0x73C5 is
// neutralized in place to deterministic non-identifying bytes).
const fn is_allowed_track_entry_child(id: u32) -> bool {
    matches!(
        id,
        0xD7            // TrackNumber
            | 0x83      // TrackType
            | 0xB9      // FlagEnabled
            | 0x88      // FlagDefault
            | 0x55AA    // FlagForced
            | 0x9C      // FlagLacing
            | 0x0023_E383 // DefaultDuration
            | 0x0023_4E7A // DefaultDecodedFieldDuration
            | 0x0023_314F // TrackTimestampScale
            | 0x55EE    // MaxBlockAdditionID
            | 0x86      // CodecID
            | 0x63A2    // CodecPrivate
            | 0x56AA    // CodecDelay
            | 0x56BB    // SeekPreRoll
            | 0xAA      // CodecDecodeAll
            | 0xE0      // Video (PixelWidth/Height, Display*, Colour/MasteringMetadata)
            | 0xE1      // Audio (SamplingFrequency, Channels, BitDepth)
            | 0x6D80 // ContentEncodings
    )
}

#[derive(Clone, Copy)]
struct EbmlElement {
    offset: u64,
    header_len: u64,
    id: u32,
    /// `None` denotes an EBML unknown-size streaming element (all data bits `1`).
    data_len: Option<u64>,
}

impl EbmlElement {
    const fn payload_offset(self) -> u64 {
        self.offset + self.header_len
    }

    fn total_len(self, parent_end: u64) -> Option<u64> {
        self.data_len
            .map(|d| self.header_len.saturating_add(d))
            .or_else(|| parent_end.checked_sub(self.offset))
    }

    fn end_offset(self, parent_end: u64) -> Result<u64, ImgMetaError> {
        let Some(d) = self.data_len else {
            return Ok(parent_end);
        };
        let end = self
            .offset
            .checked_add(self.header_len)
            .and_then(|p| p.checked_add(d))
            .ok_or_else(|| {
                ImgMetaError::MalformedContainer("EBML element offset overflow".into())
            })?;
        if end > parent_end {
            return Err(ImgMetaError::MalformedContainer(format!(
                "EBML element 0x{:X} at {} extends past parent end {parent_end}",
                self.id, self.offset
            )));
        }
        Ok(end)
    }
}

fn read_vint_id<S: Read + Seek>(
    stream: &mut S,
    offset: u64,
    limit: u64,
) -> Result<(u32, u64), ImgMetaError> {
    if offset >= limit {
        return Err(ImgMetaError::MalformedContainer(format!(
            "unexpected EOF reading EBML ID at {offset}"
        )));
    }
    let mut first = [0_u8; 1];
    read_exact_at(stream, offset, &mut first)?;
    let leading = first[0].leading_zeros();
    if leading >= 4 {
        return Err(ImgMetaError::MalformedContainer(format!(
            "invalid EBML element ID lead byte 0x{:02X} at {offset}",
            first[0]
        )));
    }
    let width = usize::try_from(leading + 1).unwrap_or(1);
    let width_u64 = u64::try_from(width).unwrap_or(1);
    if offset.saturating_add(width_u64) > limit {
        return Err(ImgMetaError::MalformedContainer(format!(
            "truncated {width}-byte EBML ID at {offset}"
        )));
    }
    let mut buf = [0_u8; 4];
    buf[0] = first[0];
    if width > 1 {
        read_exact_at(stream, offset + 1, &mut buf[1..width])?;
    }
    let mut id = 0_u32;
    for &b in &buf[..width] {
        id = (id << 8) | u32::from(b);
    }
    Ok((id, width_u64))
}

fn read_vint_size<S: Read + Seek>(
    stream: &mut S,
    offset: u64,
    limit: u64,
) -> Result<(Option<u64>, u64), ImgMetaError> {
    if offset >= limit {
        return Err(ImgMetaError::MalformedContainer(format!(
            "unexpected EOF reading EBML size at {offset}"
        )));
    }
    let mut first = [0_u8; 1];
    read_exact_at(stream, offset, &mut first)?;
    if first[0] == 0 {
        return Err(ImgMetaError::MalformedContainer(format!(
            "invalid zero EBML size VINT at {offset}"
        )));
    }
    let width = usize::try_from(first[0].leading_zeros() + 1).unwrap_or(8);
    let width_u64 = u64::try_from(width).unwrap_or(8);
    if offset.saturating_add(width_u64) > limit {
        return Err(ImgMetaError::MalformedContainer(format!(
            "truncated {width}-byte EBML size at {offset}"
        )));
    }
    let mut buf = [0_u8; 8];
    buf[0] = first[0];
    if width > 1 {
        read_exact_at(stream, offset + 1, &mut buf[1..width])?;
    }
    let mask = if width == 8 {
        0_u8
    } else {
        (1_u8 << (8 - width)) - 1
    };
    let mut value = u64::from(buf[0] & mask);
    for &b in &buf[1..width] {
        value = (value << 8) | u64::from(b);
    }
    let all_ones = (1_u64 << (7 * width)) - 1;
    let decoded = (value != all_ones).then_some(value);
    Ok((decoded, width_u64))
}

fn read_element<S: Read + Seek>(
    stream: &mut S,
    offset: u64,
    limit: u64,
) -> Result<EbmlElement, ImgMetaError> {
    let (id, id_len) = read_vint_id(stream, offset, limit)?;
    let (data_len, sz_len) = read_vint_size(stream, offset + id_len, limit)?;
    Ok(EbmlElement {
        offset,
        header_len: id_len + sz_len,
        id,
        data_len,
    })
}

/// Overwrites `[offset .. offset + total_len]` in place with an exact-length EBML `Void` (`0xEC`)
/// element whose payload is zero-filled.
fn overwrite_with_void<S: Write + Seek>(
    stream: &mut S,
    offset: u64,
    total_len: u64,
) -> Result<(), ImgMetaError> {
    if total_len < 2 {
        return Err(ImgMetaError::MalformedContainer(format!(
            "EBML element at {offset} too short ({total_len} bytes) for Void rewrite"
        )));
    }
    for width in 1_u32..=8 {
        let header_len = 1 + u64::from(width);
        if total_len < header_len {
            continue;
        }
        let payload_len = total_len - header_len;
        let max_val = (1_u64 << (7 * width)) - 2; // reserve all-ones sentinel
        if payload_len <= max_val {
            let mut hdr = [0_u8; 9];
            hdr[0] = 0xEC;
            let w_usize = usize::try_from(width).unwrap_or(1);
            let be = payload_len.to_be_bytes();
            hdr[1..=w_usize].copy_from_slice(&be[8 - w_usize..8]);
            hdr[1] |= 1_u8 << (8 - width);
            write_all_at(stream, offset, &hdr[..=w_usize])?;
            stream
                .seek(SeekFrom::Start(offset + header_len))
                .map_err(|e| ImgMetaError::Io(e.to_string()))?;
            return write_zeroes_chunked(stream, payload_len);
        }
    }
    Err(ImgMetaError::PayloadLimit(format!(
        "EBML element length {total_len} at {offset} exceeds 56-bit VINT limit"
    )))
}

/// Rewrites a mandatory 2-byte-ID UTF-8 element (`MuxingApp` / `WritingApp`) in place to an empty
/// string (`""`) plus a trailing zero-filled `Void` element preserving exact total byte length.
fn empty_mandatory_two_byte_string<S: Write + Seek>(
    stream: &mut S,
    id: u32,
    offset: u64,
    total_len: u64,
) -> Result<(), ImgMetaError> {
    let id_be = id.to_be_bytes();
    let id_pair = [id_be[2], id_be[3]];
    match total_len {
        0..=2 => Err(ImgMetaError::MalformedContainer(format!(
            "truncated mandatory EBML element 0x{id:04X} at {offset}"
        ))),
        3 => write_all_at(stream, offset, &[id_pair[0], id_pair[1], 0x80]),
        4 => write_all_at(stream, offset, &[id_pair[0], id_pair[1], 0x81, 0x00]),
        n => {
            write_all_at(stream, offset, &[id_pair[0], id_pair[1], 0x80])?;
            overwrite_with_void(stream, offset + 3, n - 3)
        }
    }
}

/// Neutralizes a mandatory `TrackUID` unsigned integer element in place to deterministic value
/// `track_ordinal` (keeping exact header + byte width so offsets never shift).
fn neutralize_uint_element<S: Write + Seek>(
    stream: &mut S,
    elem: EbmlElement,
    track_ordinal: u8,
) -> Result<(), ImgMetaError> {
    let Some(payload_len) = elem.data_len else {
        return Err(ImgMetaError::MalformedContainer(
            "unknown-size TrackUID element is invalid".to_owned(),
        ));
    };
    if payload_len == 0 {
        return Ok(());
    }
    stream
        .seek(SeekFrom::Start(elem.payload_offset()))
        .map_err(|e| ImgMetaError::Io(e.to_string()))?;
    write_zeroes_chunked(stream, payload_len - 1)?;
    write_all_at(
        stream,
        elem.payload_offset() + payload_len - 1,
        &[track_ordinal.max(1)],
    )
}

fn scrub_info_master<S: Read + Write + Seek>(
    stream: &mut S,
    start: u64,
    end: u64,
) -> Result<(), ImgMetaError> {
    let mut cursor = start;
    while cursor < end {
        let elem = read_element(stream, cursor, end)?;
        let elem_end = elem.end_offset(end)?;
        let total = elem_end - elem.offset;
        match elem.id {
            ID_INFO_TIMESTAMP_SCALE | ID_INFO_DURATION => {}
            ID_INFO_MUXING_APP | ID_INFO_WRITING_APP => {
                empty_mandatory_two_byte_string(stream, elem.id, elem.offset, total)?;
            }
            ID_VOID => {
                if let Some(payload) = elem.data_len {
                    stream
                        .seek(SeekFrom::Start(elem.payload_offset()))
                        .map_err(|e| ImgMetaError::Io(e.to_string()))?;
                    write_zeroes_chunked(stream, payload)?;
                }
            }
            _ => overwrite_with_void(stream, elem.offset, total)?,
        }
        cursor = elem_end;
    }
    Ok(())
}

fn scrub_track_entry_children<S: Read + Write + Seek>(
    stream: &mut S,
    start: u64,
    end: u64,
    track_ordinal: u8,
) -> Result<(), ImgMetaError> {
    let mut cursor = start;
    while cursor < end {
        let elem = read_element(stream, cursor, end)?;
        let elem_end = elem.end_offset(end)?;
        let total = elem_end - elem.offset;
        if elem.id == ID_TRACK_UID {
            neutralize_uint_element(stream, elem, track_ordinal)?;
        } else if elem.id == ID_VOID {
            if let Some(payload) = elem.data_len {
                stream
                    .seek(SeekFrom::Start(elem.payload_offset()))
                    .map_err(|e| ImgMetaError::Io(e.to_string()))?;
                write_zeroes_chunked(stream, payload)?;
            }
        } else if elem.id == ID_CRC32 || !is_allowed_track_entry_child(elem.id) {
            overwrite_with_void(stream, elem.offset, total)?;
        }
        cursor = elem_end;
    }
    Ok(())
}

fn scrub_tracks_master<S: Read + Write + Seek>(
    stream: &mut S,
    start: u64,
    end: u64,
) -> Result<(), ImgMetaError> {
    let mut cursor = start;
    let mut track_ordinal = 1_u8;
    while cursor < end {
        let elem = read_element(stream, cursor, end)?;
        let elem_end = elem.end_offset(end)?;
        let total = elem_end - elem.offset;
        match elem.id {
            ID_TRACK_ENTRY => {
                scrub_track_entry_children(stream, elem.payload_offset(), elem_end, track_ordinal)?;
                track_ordinal = track_ordinal.saturating_add(1);
            }
            ID_VOID => {
                if let Some(payload) = elem.data_len {
                    stream
                        .seek(SeekFrom::Start(elem.payload_offset()))
                        .map_err(|e| ImgMetaError::Io(e.to_string()))?;
                    write_zeroes_chunked(stream, payload)?;
                }
            }
            _ => overwrite_with_void(stream, elem.offset, total)?,
        }
        cursor = elem_end;
    }
    Ok(())
}

const fn is_segment_level_child(id: u32) -> bool {
    matches!(
        id,
        ID_SEEK_HEAD
            | ID_INFO
            | ID_TRACKS
            | ID_CLUSTER
            | ID_CUES
            | ID_CHAPTERS
            | ID_ATTACHMENTS
            | ID_TAGS
    )
}

const fn is_cluster_child(id: u32) -> bool {
    matches!(
        id,
        0xE7        // Timestamp
            | 0x5854 // SilentTracks
            | 0xA7   // Position
            | 0xAB   // PrevSize
            | 0xA3   // SimpleBlock
            | 0xA0   // BlockGroup
            | 0xAF   // EncryptedBlock
            | ID_CRC32
            | ID_VOID
    )
}

/// Walks an unknown-size `Cluster` by stepping over known-size direct child elements until either
/// `end` or the next level-1 `Segment` child element is reached (zeroing any `Void` slack along
/// the way). Fails closed on unknown-size or unrecognized children so trailing metadata can never
/// hide behind an unbounded `Cluster`.
fn advance_past_unknown_size_cluster<S: Read + Write + Seek>(
    stream: &mut S,
    start: u64,
    end: u64,
) -> Result<u64, ImgMetaError> {
    let mut cur = start;
    while cur < end {
        let child = read_element(stream, cur, end)?;
        if is_segment_level_child(child.id) {
            return Ok(cur);
        }
        if !is_cluster_child(child.id) {
            return Err(ImgMetaError::MalformedContainer(format!(
                "unrecognized EBML element 0x{:X} inside unknown-size Cluster at {cur}",
                child.id
            )));
        }
        let Some(payload) = child.data_len else {
            return Err(ImgMetaError::MalformedContainer(format!(
                "unsupported unknown-size Cluster child 0x{:X} at {cur}",
                child.id
            )));
        };
        let child_end = child.end_offset(end)?;
        if child.id == ID_VOID {
            stream
                .seek(SeekFrom::Start(child.payload_offset()))
                .map_err(|e| ImgMetaError::Io(e.to_string()))?;
            write_zeroes_chunked(stream, payload)?;
        }
        cur = child_end;
    }
    Ok(end)
}

fn scrub_segment_children<S: Read + Write + Seek>(
    stream: &mut S,
    start: u64,
    end: u64,
) -> Result<(), ImgMetaError> {
    let mut cursor = start;
    while cursor < end {
        let elem = read_element(stream, cursor, end)?;
        if elem.data_len.is_none() {
            if elem.id == ID_CLUSTER {
                cursor = advance_past_unknown_size_cluster(stream, elem.payload_offset(), end)?;
                continue;
            }
            return Err(ImgMetaError::MalformedContainer(format!(
                "unsupported unknown-size EBML element 0x{:X} at {}",
                elem.id, elem.offset
            )));
        }
        let elem_end = elem.end_offset(end)?;
        let total = elem.total_len(end).unwrap_or(0);
        match elem.id {
            ID_SEEK_HEAD | ID_CLUSTER | ID_CUES => {}
            ID_INFO => scrub_info_master(stream, elem.payload_offset(), elem_end)?,
            ID_TRACKS => scrub_tracks_master(stream, elem.payload_offset(), elem_end)?,
            ID_VOID => {
                if let Some(payload) = elem.data_len {
                    stream
                        .seek(SeekFrom::Start(elem.payload_offset()))
                        .map_err(|e| ImgMetaError::Io(e.to_string()))?;
                    write_zeroes_chunked(stream, payload)?;
                }
            }
            _ => overwrite_with_void(stream, elem.offset, total)?,
        }
        cursor = elem_end;
    }
    Ok(())
}

/// Scrubs an EBML / `Matroska` / `WebM` stream in place via a strict structural allowlist, keeping
/// exact byte length and all `Cluster`/`SeekHead`/`Cues` byte offsets in `O(1)` heap memory.
///
/// # Errors
///
/// Returns [`ImgMetaError::MalformedContainer`] if the stream lacks a valid EBML header and
/// `Segment` or contains truncated/out-of-bounds VINT headers.
pub fn scrub_webm_stream_in_place<S: Read + Write + Seek>(
    stream: &mut S,
) -> Result<(), ImgMetaError> {
    let total_len = stream
        .seek(SeekFrom::End(0))
        .map_err(|e| ImgMetaError::Io(e.to_string()))?;
    if total_len < 8 {
        return Err(ImgMetaError::MalformedContainer(
            "WebM/Matroska stream shorter than 8 bytes".to_owned(),
        ));
    }
    let first = read_element(stream, 0, total_len)?;
    if first.id != ID_EBML || first.data_len.is_none() {
        return Err(ImgMetaError::MalformedContainer(
            "stream does not start with a valid EBML header".to_owned(),
        ));
    }
    let mut cursor = first.end_offset(total_len)?;
    let mut saw_segment = false;
    while cursor < total_len {
        let elem = read_element(stream, cursor, total_len)?;
        let elem_end = elem.end_offset(total_len)?;
        match elem.id {
            ID_EBML => {
                if elem.data_len.is_none() {
                    return Err(ImgMetaError::MalformedContainer(
                        "unknown-size EBML header is invalid".to_owned(),
                    ));
                }
            }
            ID_SEGMENT => {
                saw_segment = true;
                scrub_segment_children(stream, elem.payload_offset(), elem_end)?;
            }
            ID_VOID => {
                if let Some(payload) = elem.data_len {
                    stream
                        .seek(SeekFrom::Start(elem.payload_offset()))
                        .map_err(|e| ImgMetaError::Io(e.to_string()))?;
                    write_zeroes_chunked(stream, payload)?;
                }
            }
            _ => {
                let total = elem_end - elem.offset;
                overwrite_with_void(stream, elem.offset, total)?;
            }
        }
        cursor = elem_end;
    }
    if !saw_segment {
        return Err(ImgMetaError::MalformedContainer(
            "WebM/Matroska container missing Segment element".to_owned(),
        ));
    }
    Ok(())
}

/// In-memory counterpart to [`scrub_webm_stream_in_place`].
///
/// # Errors
///
/// Returns [`ImgMetaError`] if `bytes` is not a valid `WebM`/`Matroska` container.
pub fn scrub_webm_bytes_for_share(bytes: &[u8]) -> Result<Vec<u8>, ImgMetaError> {
    let mut copy = bytes.to_vec();
    let mut cursor = Cursor::new(copy.as_mut_slice());
    scrub_webm_stream_in_place(&mut cursor)?;
    Ok(copy)
}
