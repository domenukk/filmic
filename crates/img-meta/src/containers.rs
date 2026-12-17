//! Lightweight JPEG `COM` comment splicer, CIPA DC-007 Multi-Picture Format (`MPF`) offset
//! maintenance, and spec-compliant ISO/IEC 14496-12 MP4 box utilities.

use serde::{Deserialize, Serialize};

use crate::error::ImgMetaError;

const JPEG_SOI: [u8; 2] = [0xFF, 0xD8];
const MAX_JPEG_COMMENT_BYTES: usize = (u16::MAX as usize) - 2;
const JPEG_MARKER_PREFIX: u8 = 0xFF;
const JPEG_TEM_MARKER: u8 = 0x01;
const JPEG_RST0_MARKER: u8 = 0xD0;
const JPEG_RST7_MARKER: u8 = 0xD7;
const JPEG_EOI_MARKER: u8 = 0xD9;
const JPEG_SOS_MARKER: u8 = 0xDA;
const JPEG_APP2_MARKER: u8 = 0xE2;
const JPEG_COM_MARKER: u8 = 0xFE;

const MPF_IDENTIFIER: &[u8; 4] = b"MPF\0";
const TIFF_LE_HEADER: [u8; 4] = [b'I', b'I', 0x2A, 0x00];
const TIFF_BE_HEADER: [u8; 4] = [b'M', b'M', 0x00, 0x2A];
const TIFF_HEADER_LEN: usize = 8;
const TIFF_IFD_ENTRY_LEN: usize = 12;
const MPF_TAG_NUMBER_OF_IMAGES: u16 = 0xB001;
const MPF_TAG_MP_ENTRY: u16 = 0xB002;
const MPF_ENTRY_LEN: usize = 16;
const MPF_ENTRY_SIZE_OFFSET: usize = 4;
const MPF_ENTRY_DATA_OFFSET: usize = 8;
const MPF_MAX_IMAGES: usize = 32;

const ISOBMFF_BOX_HEADER_LEN_U32: u32 = 8;
const ISOBMFF_BOX_HEADER_LEN: usize = ISOBMFF_BOX_HEADER_LEN_U32 as usize;
const ISOBMFF_EXTENDED_HEADER_LEN: usize = 16;
const MP4_FTYP_BOX_LEN: u32 = 20;
const MP4_MINOR_VERSION_ISOM: u32 = 0x0000_0200;
const MP4_MVHD_V0_BOX_LEN: u32 = 108;
const MP4_TKHD_V0_BOX_LEN: u32 = 92;
const MP4_MILLISECOND_TIMESCALE: u32 = 1_000;
const MP4_FIXED_16_16_ONE: i32 = 0x0001_0000;
const MP4_FIXED_2_30_ONE: i32 = 0x4000_0000;
const MP4_RATE_1X_16_16: u32 = 0x0001_0000;
const MP4_VOLUME_FULL_8_8: u16 = 0x0100;
const MP4_TKHD_FLAGS_ENABLED_IN_MOVIE: u32 = 0x0000_0003;
const MP4_PRIMARY_TRACK_ID: u32 = 1;
const MP4_NEXT_TRACK_ID: u32 = 2;
const MP4_MVHD_PREDEFINED_WORDS: usize = 6;

/// Parameters for [`build_minimal_mp4`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MinimalMp4Spec<'a> {
    /// Video frame width in pixels.
    pub width: u32,
    /// Video frame height in pixels.
    pub height: u32,
    /// Nominal frame rate in frames per second.
    pub fps: u32,
    /// Clip duration in milliseconds.
    pub duration_ms: u32,
    /// Signed display rotation in degrees (`0`, `90`, `180`, `270`, `-90`).
    pub orientation_degrees: i32,
    /// Optional 19-byte ISO BMFF `colr` (`nclx`) atom appended inside `moov`.
    pub colr_box_bytes: Option<&'a [u8]>,
    /// UTF-8 media payload tag stored in `mdat`.
    pub payload_tag: &'a str,
}

/// Top-level ISO BMFF box descriptor returned by [`inspect_mp4_boxes`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mp4BoxSummary {
    /// 4-character ASCII box code (e.g. `*b"ftyp"`, `*b"moov"`, `*b"mdat"`).
    pub fourcc: [u8; 4],
    /// Byte offset of the box header within the stream.
    pub offset: usize,
    /// Total box byte length (header + payload).
    pub size: usize,
}

/// Locates the exact byte offset immediately following the primary JPEG image's `EOI` (`0xFFD9`),
/// returning a typed [`ImgMetaError`] when the stream is not a valid JPEG or lacks an `EOI`.
///
/// Correctly traverses baseline and progressive multi-scan entropy data (ignoring byte-stuffed
/// `0xFF00` literals and `RST0..=RST7` restart markers) so trailing Ultra HDR / CIPA DC-007 `MPF`
/// secondary images stay cleanly separated from the primary JPEG.
///
/// # Errors
///
/// Returns [`ImgMetaError::MalformedContainer`] when `jpeg_bytes` does not start with `SOI`,
/// contains a truncated or invalid marker segment, or terminates before `EOI` (`0xFFD9`).
pub fn try_find_jpeg_primary_end(jpeg_bytes: &[u8]) -> Result<usize, ImgMetaError> {
    if !jpeg_bytes.starts_with(&JPEG_SOI) {
        return Err(ImgMetaError::MalformedContainer(
            "input does not start with JPEG SOI (0xFFD8)".to_owned(),
        ));
    }
    let mut pos = JPEG_SOI.len();
    while pos < jpeg_bytes.len() {
        if jpeg_bytes[pos] != JPEG_MARKER_PREFIX {
            pos += 1;
            continue;
        }
        while pos < jpeg_bytes.len() && jpeg_bytes[pos] == JPEG_MARKER_PREFIX {
            pos += 1;
        }
        let &marker = jpeg_bytes.get(pos).ok_or_else(|| {
            ImgMetaError::MalformedContainer("truncated JPEG marker prefix at EOF".to_owned())
        })?;
        pos += 1;
        if marker == JPEG_EOI_MARKER {
            return Ok(pos);
        }
        if marker == 0x00
            || marker == JPEG_TEM_MARKER
            || (JPEG_RST0_MARKER..=JPEG_RST7_MARKER).contains(&marker)
        {
            continue;
        }
        let seg_b = jpeg_bytes.get(pos..pos + 2).ok_or_else(|| {
            ImgMetaError::MalformedContainer(format!(
                "truncated JPEG segment length for marker 0x{marker:02X}"
            ))
        })?;
        let seg_len = usize::from(u16::from_be_bytes([seg_b[0], seg_b[1]]));
        if seg_len < 2 {
            return Err(ImgMetaError::MalformedContainer(format!(
                "invalid JPEG segment length {seg_len} for marker 0x{marker:02X}"
            )));
        }
        pos = pos.checked_add(seg_len).ok_or_else(|| {
            ImgMetaError::MalformedContainer("JPEG segment offset overflow".to_owned())
        })?;
        if pos > jpeg_bytes.len() {
            return Err(ImgMetaError::MalformedContainer(format!(
                "JPEG segment 0x{marker:02X} extends past EOF"
            )));
        }
        if marker == JPEG_SOS_MARKER {
            while pos < jpeg_bytes.len() {
                if jpeg_bytes[pos] != JPEG_MARKER_PREFIX {
                    pos += 1;
                    continue;
                }
                let marker_start = pos;
                while pos < jpeg_bytes.len() && jpeg_bytes[pos] == JPEG_MARKER_PREFIX {
                    pos += 1;
                }
                let &next = jpeg_bytes.get(pos).ok_or_else(|| {
                    ImgMetaError::MalformedContainer(
                        "truncated JPEG entropy scan before EOI".to_owned(),
                    )
                })?;
                if next == 0x00 || (JPEG_RST0_MARKER..=JPEG_RST7_MARKER).contains(&next) {
                    pos += 1;
                    continue;
                }
                pos = marker_start;
                break;
            }
        }
    }
    Err(ImgMetaError::MalformedContainer(
        "JPEG stream terminated without EOI (0xFFD9)".to_owned(),
    ))
}

/// Locates the exact byte offset immediately following the primary JPEG image's `EOI` (`0xFFD9`),
/// returning `None` on malformed streams (use [`try_find_jpeg_primary_end`] for typed diagnostics).
///
/// Correctly traverses baseline and progressive multi-scan entropy data (ignoring byte-stuffed
/// `0xFF00` literals and `RST0..=RST7` restart markers) so trailing Ultra HDR / CIPA DC-007 `MPF`
/// secondary images stay cleanly separated from the primary JPEG.
#[must_use]
pub fn find_jpeg_primary_end(jpeg_bytes: &[u8]) -> Option<usize> {
    try_find_jpeg_primary_end(jpeg_bytes).ok()
}

#[inline]
fn read_mpf_u16(buf: &[u8], off: usize, le: bool) -> Option<u16> {
    let b = buf.get(off..off + 2)?;
    Some(if le {
        u16::from_le_bytes([b[0], b[1]])
    } else {
        u16::from_be_bytes([b[0], b[1]])
    })
}

#[inline]
fn read_mpf_u32(buf: &[u8], off: usize, le: bool) -> Option<u32> {
    let b = buf.get(off..off + 4)?;
    Some(if le {
        u32::from_le_bytes([b[0], b[1], b[2], b[3]])
    } else {
        u32::from_be_bytes([b[0], b[1], b[2], b[3]])
    })
}

#[inline]
fn write_mpf_u32(buf: &mut [u8], off: usize, val: u32, le: bool) {
    let bytes = if le {
        val.to_le_bytes()
    } else {
        val.to_be_bytes()
    };
    buf[off..off + 4].copy_from_slice(&bytes);
}

fn find_mpf_entry_table(tiff: &[u8], le: bool) -> Option<(usize, usize)> {
    let ifd_off = read_mpf_u32(tiff, 4, le)? as usize;
    let entry_count = usize::from(read_mpf_u16(tiff, ifd_off, le)?);
    let mut declared_images: Option<usize> = None;
    let mut mp_entry_range: Option<(usize, usize)> = None;
    for idx in 0..entry_count {
        let e_off = ifd_off
            .checked_add(2)
            .and_then(|base| base.checked_add(idx.checked_mul(TIFF_IFD_ENTRY_LEN)?))?;
        if e_off.saturating_add(TIFF_IFD_ENTRY_LEN) > tiff.len() {
            return None;
        }
        let tag = read_mpf_u16(tiff, e_off, le)?;
        let count = read_mpf_u32(tiff, e_off + 4, le)?;
        let val_off = read_mpf_u32(tiff, e_off + 8, le)?;
        if tag == MPF_TAG_NUMBER_OF_IMAGES && count == 1 {
            declared_images = Some((val_off as usize).min(MPF_MAX_IMAGES));
        } else if tag == MPF_TAG_MP_ENTRY {
            let byte_len = count as usize;
            let start = val_off as usize;
            if byte_len >= MPF_ENTRY_LEN
                && byte_len.is_multiple_of(MPF_ENTRY_LEN)
                && start
                    .checked_add(byte_len)
                    .is_some_and(|end| end <= tiff.len())
            {
                mp_entry_range = Some((start, byte_len / MPF_ENTRY_LEN));
            }
        }
    }
    let (entry_start, entry_images) = mp_entry_range?;
    let image_count = declared_images
        .map_or(entry_images, |n| n.min(entry_images))
        .min(MPF_MAX_IMAGES);
    (image_count > 0).then_some((entry_start, image_count))
}

fn patch_mpf_tiff(
    tiff: &mut [u8],
    tiff_abs_start: usize,
    primary_end: usize,
    total_len: usize,
) -> bool {
    if tiff.len() < TIFF_HEADER_LEN {
        return false;
    }
    let le = if tiff[..4] == TIFF_LE_HEADER {
        true
    } else if tiff[..4] == TIFF_BE_HEADER {
        false
    } else {
        return false;
    };
    let Some((entry_start, image_count)) = find_mpf_entry_table(tiff, le) else {
        return false;
    };
    let Ok(new_primary_u32) = u32::try_from(primary_end) else {
        return false;
    };
    let Some(old_primary_u32) = read_mpf_u32(tiff, entry_start + MPF_ENTRY_SIZE_OFFSET, le) else {
        return false;
    };
    write_mpf_u32(
        tiff,
        entry_start + MPF_ENTRY_SIZE_OFFSET,
        new_primary_u32,
        le,
    );

    let trailing_len = total_len.saturating_sub(primary_end);
    if image_count == 2 && trailing_len > JPEG_SOI.len() {
        let Some(rel_off) = primary_end.checked_sub(tiff_abs_start) else {
            return false;
        };
        let (Ok(rel_u32), Ok(sec_size_u32)) = (u32::try_from(rel_off), u32::try_from(trailing_len))
        else {
            return false;
        };
        let sec_entry = entry_start + MPF_ENTRY_LEN;
        write_mpf_u32(tiff, sec_entry + MPF_ENTRY_SIZE_OFFSET, sec_size_u32, le);
        write_mpf_u32(tiff, sec_entry + MPF_ENTRY_DATA_OFFSET, rel_u32, le);
        return true;
    }

    let delta = i64::from(new_primary_u32) - i64::from(old_primary_u32);
    if delta == 0 {
        return true;
    }
    for img_idx in 1..image_count {
        let off_field = entry_start + img_idx * MPF_ENTRY_LEN + MPF_ENTRY_DATA_OFFSET;
        let Some(old_off) = read_mpf_u32(tiff, off_field, le) else {
            return false;
        };
        if old_off == 0 {
            continue;
        }
        let Ok(updated_off) = u32::try_from(i64::from(old_off) + delta) else {
            return false;
        };
        write_mpf_u32(tiff, off_field, updated_off, le);
    }
    true
}

/// Recomputes CIPA DC-007 `MPF` (`APP2` `MPF\0`) primary image byte size and secondary image data
/// offsets in place after primary JPEG header insertions, removals, or updates (`EXIF`, `XMP`,
/// `ICC`, `COM`).
///
/// Returns `true` when an `MPF` directory was found in the primary image and updated.
pub fn recompute_jpeg_mpf_offsets_in_place(jpeg_bytes: &mut [u8]) -> bool {
    let total_len = jpeg_bytes.len();
    let Some(primary_end) = find_jpeg_primary_end(jpeg_bytes) else {
        return false;
    };
    let mut pos = JPEG_SOI.len();
    let mut updated = false;
    while pos + 4 <= primary_end {
        if jpeg_bytes[pos] != JPEG_MARKER_PREFIX {
            pos += 1;
            continue;
        }
        while pos < primary_end && jpeg_bytes[pos] == JPEG_MARKER_PREFIX {
            pos += 1;
        }
        let Some(&marker) = jpeg_bytes.get(pos) else {
            break;
        };
        pos += 1;
        if marker == JPEG_SOS_MARKER || marker == JPEG_EOI_MARKER {
            break;
        }
        if marker == 0x00
            || marker == JPEG_TEM_MARKER
            || (JPEG_RST0_MARKER..=JPEG_RST7_MARKER).contains(&marker)
        {
            continue;
        }
        let Some(seg_b) = jpeg_bytes.get(pos..pos + 2) else {
            break;
        };
        let seg_len = usize::from(u16::from_be_bytes([seg_b[0], seg_b[1]]));
        if seg_len < 2 || pos + seg_len > primary_end {
            break;
        }
        let payload_start = pos + 2;
        let payload_end = pos + seg_len;
        if marker == JPEG_APP2_MARKER
            && payload_end >= payload_start + MPF_IDENTIFIER.len() + TIFF_HEADER_LEN
            && &jpeg_bytes[payload_start..payload_start + MPF_IDENTIFIER.len()] == MPF_IDENTIFIER
        {
            let tiff_start = payload_start + MPF_IDENTIFIER.len();
            if patch_mpf_tiff(
                &mut jpeg_bytes[tiff_start..payload_end],
                tiff_start,
                primary_end,
                total_len,
            ) {
                updated = true;
            }
        }
        pos = payload_end;
    }
    updated
}

/// Inserts a JPEG `COM` (`0xFFFE`) comment segment immediately after `SOI` (`0xFFD8`), returning
/// a typed [`ImgMetaError`] if `jpeg_bytes` is not a JPEG or `comment` exceeds `65533` bytes.
///
/// Automatically updates any CIPA DC-007 `MPF` (`APP2`) primary size and secondary gain-map offset
/// so Ultra HDR JPEGs remain valid after comment injection.
///
/// # Errors
///
/// Returns [`ImgMetaError::MalformedContainer`] when `jpeg_bytes` does not start with `SOI`
/// (`0xFFD8`), or [`ImgMetaError::PayloadLimit`] when `comment.len() > 65533`.
pub fn try_inject_jpeg_comment(jpeg_bytes: &[u8], comment: &[u8]) -> Result<Vec<u8>, ImgMetaError> {
    if !jpeg_bytes.starts_with(&JPEG_SOI) {
        return Err(ImgMetaError::MalformedContainer(
            "input does not start with JPEG SOI (0xFFD8)".to_owned(),
        ));
    }
    if comment.len() > MAX_JPEG_COMMENT_BYTES {
        return Err(ImgMetaError::PayloadLimit(format!(
            "JPEG COM payload {} bytes exceeds maximum {MAX_JPEG_COMMENT_BYTES} bytes",
            comment.len()
        )));
    }
    let seg_len = u16::try_from(comment.len() + 2).map_err(|_| {
        ImgMetaError::PayloadLimit(format!(
            "JPEG COM segment length overflow for {} byte payload",
            comment.len()
        ))
    })?;
    let mut out = Vec::with_capacity(jpeg_bytes.len() + 4 + comment.len());
    out.extend_from_slice(&JPEG_SOI);
    out.extend_from_slice(&[JPEG_MARKER_PREFIX, JPEG_COM_MARKER]);
    out.extend_from_slice(&seg_len.to_be_bytes());
    out.extend_from_slice(comment);
    out.extend_from_slice(&jpeg_bytes[JPEG_SOI.len()..]);
    let _mpf_updated = recompute_jpeg_mpf_offsets_in_place(&mut out);
    Ok(out)
}

/// Inserts a JPEG `COM` (`0xFFFE`) comment segment immediately after `SOI` (`0xFFD8`), returning
/// `jpeg_bytes` unchanged if `jpeg_bytes` does not start with `SOI` or `comment` exceeds `65533` B.
///
/// Automatically updates any CIPA DC-007 `MPF` (`APP2`) primary size and secondary gain-map offset
/// so Ultra HDR JPEGs remain valid after comment injection.
#[must_use]
pub fn inject_jpeg_comment(jpeg_bytes: &[u8], comment: &str) -> Vec<u8> {
    match try_inject_jpeg_comment(jpeg_bytes, comment.as_bytes()) {
        Ok(out) => out,
        Err(_err) => jpeg_bytes.to_vec(),
    }
}

/// Reads all UTF-8 `COM` (`0xFFFE`) comment segments before `SOS` (`0xFFDA`) in `jpeg_bytes`.
#[must_use]
pub fn extract_jpeg_comments(jpeg_bytes: &[u8]) -> Vec<String> {
    let mut comments = Vec::new();
    if !jpeg_bytes.starts_with(&JPEG_SOI) {
        return comments;
    }
    let mut pos = JPEG_SOI.len();
    while pos + 4 <= jpeg_bytes.len() {
        if jpeg_bytes[pos] != JPEG_MARKER_PREFIX {
            pos += 1;
            continue;
        }
        while pos < jpeg_bytes.len() && jpeg_bytes[pos] == JPEG_MARKER_PREFIX {
            pos += 1;
        }
        let Some(&marker) = jpeg_bytes.get(pos) else {
            break;
        };
        pos += 1;
        if marker == JPEG_SOS_MARKER || marker == JPEG_EOI_MARKER {
            break;
        }
        if marker == 0x00 || (JPEG_RST0_MARKER..=JPEG_RST7_MARKER).contains(&marker) {
            continue;
        }
        let Some(seg_b) = jpeg_bytes.get(pos..pos + 2) else {
            break;
        };
        let seg_len = usize::from(u16::from_be_bytes([seg_b[0], seg_b[1]]));
        if seg_len < 2 || pos + seg_len > jpeg_bytes.len() {
            break;
        }
        if marker == JPEG_COM_MARKER {
            comments
                .push(String::from_utf8_lossy(&jpeg_bytes[pos + 2..pos + seg_len]).into_owned());
        }
        pos += seg_len;
    }
    comments
}

const fn mp4_orientation_matrix(orientation_degrees: i32) -> [i32; 9] {
    match orientation_degrees.rem_euclid(360) {
        90 => [
            0,
            MP4_FIXED_16_16_ONE,
            0,
            -MP4_FIXED_16_16_ONE,
            0,
            0,
            0,
            0,
            MP4_FIXED_2_30_ONE,
        ],
        180 => [
            -MP4_FIXED_16_16_ONE,
            0,
            0,
            0,
            -MP4_FIXED_16_16_ONE,
            0,
            0,
            0,
            MP4_FIXED_2_30_ONE,
        ],
        270 => [
            0,
            -MP4_FIXED_16_16_ONE,
            0,
            MP4_FIXED_16_16_ONE,
            0,
            0,
            0,
            0,
            MP4_FIXED_2_30_ONE,
        ],
        _ => [
            MP4_FIXED_16_16_ONE,
            0,
            0,
            0,
            MP4_FIXED_16_16_ONE,
            0,
            0,
            0,
            MP4_FIXED_2_30_ONE,
        ],
    }
}

fn push_mvhd_v0(out: &mut Vec<u8>, duration_ms: u32, timescale: u32, matrix: &[i32; 9]) {
    let scaled_duration = u32::try_from(
        (u64::from(duration_ms) * u64::from(timescale)) / u64::from(MP4_MILLISECOND_TIMESCALE),
    )
    .unwrap_or(u32::MAX);
    out.extend_from_slice(&MP4_MVHD_V0_BOX_LEN.to_be_bytes());
    out.extend_from_slice(b"mvhd");
    out.extend_from_slice(&0_u32.to_be_bytes()); // version 0, flags 0
    out.extend_from_slice(&0_u32.to_be_bytes()); // creation_time
    out.extend_from_slice(&0_u32.to_be_bytes()); // modification_time
    out.extend_from_slice(&timescale.to_be_bytes());
    out.extend_from_slice(&scaled_duration.to_be_bytes());
    out.extend_from_slice(&MP4_RATE_1X_16_16.to_be_bytes());
    out.extend_from_slice(&MP4_VOLUME_FULL_8_8.to_be_bytes());
    out.extend_from_slice(&0_u16.to_be_bytes()); // reserved
    out.extend_from_slice(&0_u64.to_be_bytes()); // reserved[2]
    for &elem in matrix {
        out.extend_from_slice(&elem.to_be_bytes());
    }
    for _ in 0..MP4_MVHD_PREDEFINED_WORDS {
        out.extend_from_slice(&0_u32.to_be_bytes());
    }
    out.extend_from_slice(&MP4_NEXT_TRACK_ID.to_be_bytes());
}

fn push_trak_with_tkhd_v0(
    out: &mut Vec<u8>,
    width: u32,
    height: u32,
    duration_scaled: u32,
    matrix: &[i32; 9],
) {
    let trak_len = ISOBMFF_BOX_HEADER_LEN_U32 + MP4_TKHD_V0_BOX_LEN;
    out.extend_from_slice(&trak_len.to_be_bytes());
    out.extend_from_slice(b"trak");
    out.extend_from_slice(&MP4_TKHD_V0_BOX_LEN.to_be_bytes());
    out.extend_from_slice(b"tkhd");
    out.extend_from_slice(&MP4_TKHD_FLAGS_ENABLED_IN_MOVIE.to_be_bytes());
    out.extend_from_slice(&0_u32.to_be_bytes()); // creation_time
    out.extend_from_slice(&0_u32.to_be_bytes()); // modification_time
    out.extend_from_slice(&MP4_PRIMARY_TRACK_ID.to_be_bytes());
    out.extend_from_slice(&0_u32.to_be_bytes()); // reserved
    out.extend_from_slice(&duration_scaled.to_be_bytes());
    out.extend_from_slice(&0_u64.to_be_bytes()); // reserved[2]
    out.extend_from_slice(&0_u64.to_be_bytes()); // layer, alternate_group, volume=0, reserved
    for &elem in matrix {
        out.extend_from_slice(&elem.to_be_bytes());
    }
    let width_16_16 = width.min(u32::from(u16::MAX)) << 16;
    let height_16_16 = height.min(u32::from(u16::MAX)) << 16;
    out.extend_from_slice(&width_16_16.to_be_bytes());
    out.extend_from_slice(&height_16_16.to_be_bytes());
}

/// Builds a spec-compliant ISO/IEC 14496-12 minimal MP4 container (`ftyp` + `moov` containing
/// version-0 `mvhd`, `trak`/`tkhd`, and optional `colr` + `mdat`).
#[must_use]
pub fn build_minimal_mp4(spec: &MinimalMp4Spec<'_>) -> Vec<u8> {
    let colr = spec.colr_box_bytes.unwrap_or(&[]);
    let valid_colr = if colr.len() >= ISOBMFF_BOX_HEADER_LEN
        && u32::from_be_bytes([colr[0], colr[1], colr[2], colr[3]]) as usize == colr.len()
    {
        colr
    } else {
        &[]
    };
    let payload = spec.payload_tag.as_bytes();
    let timescale = spec
        .fps
        .max(1)
        .saturating_mul(MP4_MILLISECOND_TIMESCALE)
        .max(MP4_MILLISECOND_TIMESCALE);
    let duration_scaled = u32::try_from(
        (u64::from(spec.duration_ms) * u64::from(timescale)) / u64::from(MP4_MILLISECOND_TIMESCALE),
    )
    .unwrap_or(u32::MAX);
    let matrix = mp4_orientation_matrix(spec.orientation_degrees);
    let trak_len = ISOBMFF_BOX_HEADER_LEN + (MP4_TKHD_V0_BOX_LEN as usize);
    let moov_len =
        ISOBMFF_BOX_HEADER_LEN + (MP4_MVHD_V0_BOX_LEN as usize) + trak_len + valid_colr.len();
    let mdat_len = ISOBMFF_BOX_HEADER_LEN + payload.len();
    let mut out = Vec::with_capacity((MP4_FTYP_BOX_LEN as usize) + moov_len + mdat_len);

    out.extend_from_slice(&MP4_FTYP_BOX_LEN.to_be_bytes());
    out.extend_from_slice(b"ftyp");
    out.extend_from_slice(b"isom");
    out.extend_from_slice(&MP4_MINOR_VERSION_ISOM.to_be_bytes());
    out.extend_from_slice(b"isom");

    out.extend_from_slice(&u32::try_from(moov_len).unwrap_or(u32::MAX).to_be_bytes());
    out.extend_from_slice(b"moov");
    push_mvhd_v0(&mut out, spec.duration_ms, timescale, &matrix);
    push_trak_with_tkhd_v0(&mut out, spec.width, spec.height, duration_scaled, &matrix);
    out.extend_from_slice(valid_colr);

    out.extend_from_slice(&u32::try_from(mdat_len).unwrap_or(u32::MAX).to_be_bytes());
    out.extend_from_slice(b"mdat");
    out.extend_from_slice(payload);
    out
}

/// Iterates consecutive ISO BMFF / MP4 / JPEG XL container boxes in `bytes`.
#[must_use]
pub fn inspect_mp4_boxes(bytes: &[u8]) -> Vec<Mp4BoxSummary> {
    let mut boxes = Vec::new();
    let mut pos = 0_usize;
    while pos.saturating_add(ISOBMFF_BOX_HEADER_LEN) <= bytes.len() {
        let Some(hdr) = bytes.get(pos..pos + ISOBMFF_BOX_HEADER_LEN) else {
            break;
        };
        let raw_size = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);
        let fourcc = [hdr[4], hdr[5], hdr[6], hdr[7]];
        let box_size = if raw_size == 1 {
            let Some(ext) =
                bytes.get(pos + ISOBMFF_BOX_HEADER_LEN..pos + ISOBMFF_EXTENDED_HEADER_LEN)
            else {
                break;
            };
            let Ok(sz) = usize::try_from(u64::from_be_bytes([
                ext[0], ext[1], ext[2], ext[3], ext[4], ext[5], ext[6], ext[7],
            ])) else {
                break;
            };
            if sz < ISOBMFF_EXTENDED_HEADER_LEN {
                break;
            }
            sz
        } else if raw_size == 0 {
            bytes.len() - pos
        } else {
            let sz = raw_size as usize;
            if sz < ISOBMFF_BOX_HEADER_LEN {
                break;
            }
            sz
        };
        let Some(end) = pos.checked_add(box_size) else {
            break;
        };
        if end > bytes.len() {
            break;
        }
        boxes.push(Mp4BoxSummary {
            fourcc,
            offset: pos,
            size: box_size,
        });
        pos = end;
    }
    boxes
}
