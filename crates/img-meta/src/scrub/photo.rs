//! Strict-allowlist, fail-closed metadata scrubbers for JPEG (including Ultra HDR MPF secondary
//! gain-map streams), PNG, WebP, and JPEG XL (bare codestream and ISOBMFF container).

use super::{JXL_CODESTREAM_MAGIC, JXL_CONTAINER_MAGIC, PNG_SIGNATURE, RIFF_HEADER_LEN};
use crate::{
    containers::{recompute_jpeg_mpf_offsets_in_place, try_find_jpeg_primary_end},
    error::ImgMetaError,
};

const JPEG_PREFIX: u8 = 0xFF;
const JPEG_SOI_SECOND: u8 = 0xD8;
const JPEG_EOI_SECOND: u8 = 0xD9;
const JPEG_SOS_SECOND: u8 = 0xDA;
const JPEG_TEM: u8 = 0x01;
const JPEG_RST0: u8 = 0xD0;
const JPEG_RST7: u8 = 0xD7;
const JPEG_APP0: u8 = 0xE0;
const JPEG_APP2: u8 = 0xE2;
const JPEG_APP14: u8 = 0xEE;
const JPEG_SOF0: u8 = 0xC0;
const JPEG_DFN_END: u8 = 0xDF;
const JFIF_ID: &[u8; 5] = b"JFIF\0";
const ICC_PROFILE_ID: &[u8; 12] = b"ICC_PROFILE\0";
const ISO_21496_GAIN_MAP_ID: &[u8; 28] = b"urn:iso:std:iso:ts:21496:-1\0";
const MPF_ID: &[u8; 4] = b"MPF\0";
const ADOBE_ID: &[u8; 5] = b"Adobe";

const PNG_CHUNK_HEADER_LEN: usize = 8;
const PNG_CRC_LEN: usize = 4;
const PNG_CHUNK_OVERHEAD: usize = PNG_CHUNK_HEADER_LEN + PNG_CRC_LEN;

const RIFF_CHUNK_HEADER_LEN: usize = 8;
const VP8X_FLAGS_OFFSET: usize = 8;
const VP8X_EXIF_FLAG: u8 = 0x08;
const VP8X_XMP_FLAG: u8 = 0x04;
const VP8X_MIN_CHUNK_BYTES: usize = 10;

const JXL_BOX_HEADER_LEN: usize = 8;
const JXL_EXT_BOX_HEADER_LEN: usize = 16;

/// Returns `true` iff a JPEG marker segment before `SOS` is on the strict rendering allowlist:
/// - Standard frame/Huffman/quantization/restart/arithmetic markers (`0xC0..=0xDF`);
/// - `APP0` with exact `JFIF\0` density header (rejects `JFXX` thumbnails);
/// - `APP2` with `ICC_PROFILE\0` (color profile), `urn:iso:std:iso:ts:21496:-1\0` (ISO/TS 21496-1
///   Ultra HDR gain-map binary metadata on primary and secondary streams), or `MPF\0` (when
///   `keep_mpf` is true);
/// - `APP14` with `Adobe` color-transform header.
///
/// Drops `APP1` (EXIF/GPS/XMP/ExtendedXMP), `APP3`–`APP13` (IPTC/Photoshop/JUMBF/C2PA/Ducky/vendor),
/// `APP15`, and `COM` (`0xFE`).
fn is_allowed_jpeg_segment(marker: u8, payload: &[u8], keep_mpf: bool) -> bool {
    match marker {
        JPEG_SOF0..=JPEG_DFN_END => true,
        JPEG_APP0 => payload.starts_with(JFIF_ID),
        JPEG_APP2 => {
            payload.starts_with(ICC_PROFILE_ID)
                || payload.starts_with(ISO_21496_GAIN_MAP_ID)
                || (keep_mpf && payload.starts_with(MPF_ID))
        }
        JPEG_APP14 => payload.starts_with(ADOBE_ID),
        _ => false,
    }
}

const JFIF_MIN_HEADER_BYTES: usize = 14;
const JFIF_THUMB_X_OFFSET: usize = 12;
const JFIF_THUMB_Y_OFFSET: usize = 13;

fn skip_jpeg_entropy_scan(bytes: &[u8], start: usize) -> Result<usize, ImgMetaError> {
    let mut pos = start;
    while pos < bytes.len() {
        if bytes[pos] != JPEG_PREFIX {
            pos += 1;
            continue;
        }
        let marker_start = pos;
        while pos < bytes.len() && bytes[pos] == JPEG_PREFIX {
            pos += 1;
        }
        let Some(&next) = bytes.get(pos) else {
            return Err(ImgMetaError::MalformedContainer(
                "truncated JPEG entropy scan before EOI".to_owned(),
            ));
        };
        if next == 0x00 || (JPEG_RST0..=JPEG_RST7).contains(&next) {
            pos += 1;
            continue;
        }
        return Ok(marker_start);
    }
    Err(ImgMetaError::MalformedContainer(
        "unterminated JPEG entropy scan before EOI".to_owned(),
    ))
}

fn emit_scrubbed_jfif_segment(out: &mut Vec<u8>, payload: &[u8]) -> Result<(), ImgMetaError> {
    if payload.len() < JFIF_MIN_HEADER_BYTES {
        return Err(ImgMetaError::MalformedContainer(
            "truncated JPEG APP0 JFIF header".to_owned(),
        ));
    }
    let seg_len = u16::try_from(JFIF_MIN_HEADER_BYTES + 2).unwrap_or(16);
    out.extend_from_slice(&[JPEG_PREFIX, JPEG_APP0]);
    out.extend_from_slice(&seg_len.to_be_bytes());
    let mut hdr = [0_u8; JFIF_MIN_HEADER_BYTES];
    hdr.copy_from_slice(&payload[..JFIF_MIN_HEADER_BYTES]);
    // Strip any embedded uncompressed RGB JFIF thumbnail bytes.
    hdr[JFIF_THUMB_X_OFFSET] = 0;
    hdr[JFIF_THUMB_Y_OFFSET] = 0;
    out.extend_from_slice(&hdr);
    Ok(())
}

fn scrub_single_jpeg_stream(bytes: &[u8], keep_mpf: bool) -> Result<(Vec<u8>, bool), ImgMetaError> {
    if bytes.len() < 4 || bytes[0] != JPEG_PREFIX || bytes[1] != JPEG_SOI_SECOND {
        return Err(ImgMetaError::MalformedContainer(
            "JPEG stream missing SOI marker".to_owned(),
        ));
    }
    let primary_end = try_find_jpeg_primary_end(bytes)?;
    let primary = &bytes[..primary_end];
    let mut out = Vec::with_capacity(primary.len());
    out.extend_from_slice(&primary[0..2]);
    let mut kept_mpf = false;
    let mut saw_sos = false;
    let mut pos = 2_usize;
    while pos < primary.len() {
        if primary[pos] != JPEG_PREFIX {
            return Err(ImgMetaError::MalformedContainer(format!(
                "invalid JPEG byte 0x{:02X} outside entropy scan at offset {pos}",
                primary[pos]
            )));
        }
        while pos + 1 < primary.len() && primary[pos + 1] == JPEG_PREFIX {
            pos += 1;
        }
        let Some(&marker) = primary.get(pos + 1) else {
            return Err(ImgMetaError::MalformedContainer(
                "truncated JPEG marker prefix at EOF".to_owned(),
            ));
        };
        if marker == JPEG_EOI_SECOND {
            if !saw_sos {
                return Err(ImgMetaError::MalformedContainer(
                    "JPEG stream ended at EOI without SOS image data".to_owned(),
                ));
            }
            out.extend_from_slice(&[JPEG_PREFIX, JPEG_EOI_SECOND]);
            return Ok((out, kept_mpf));
        }
        if marker == JPEG_TEM || (JPEG_RST0..=JPEG_RST7).contains(&marker) {
            out.extend_from_slice(&primary[pos..pos + 2]);
            pos += 2;
            continue;
        }
        let Some(len_bytes) = primary.get(pos + 2..pos + 4) else {
            return Err(ImgMetaError::MalformedContainer(
                "truncated JPEG segment length".to_owned(),
            ));
        };
        let seg_len = usize::from(u16::from_be_bytes([len_bytes[0], len_bytes[1]]));
        let seg_end = pos
            .checked_add(2)
            .and_then(|p| p.checked_add(seg_len))
            .filter(|&end| seg_len >= 2 && end <= primary.len())
            .ok_or_else(|| {
                ImgMetaError::MalformedContainer(format!(
                    "out-of-bounds JPEG segment 0x{marker:02X} len {seg_len} at {pos}"
                ))
            })?;
        if marker == JPEG_SOS_SECOND {
            saw_sos = true;
            let scan_end = skip_jpeg_entropy_scan(primary, seg_end)?;
            out.extend_from_slice(&primary[pos..scan_end]);
            pos = scan_end;
            continue;
        }
        let payload = &primary[pos + 4..seg_end];
        if is_allowed_jpeg_segment(marker, payload, keep_mpf) {
            if marker == JPEG_APP0 {
                emit_scrubbed_jfif_segment(&mut out, payload)?;
            } else {
                if marker == JPEG_APP2 && payload.starts_with(MPF_ID) {
                    kept_mpf = true;
                }
                out.extend_from_slice(&primary[pos..seg_end]);
            }
        }
        pos = seg_end;
    }
    Err(ImgMetaError::MalformedContainer(
        "unterminated JPEG stream missing EOI".to_owned(),
    ))
}

/// Scrubs a JPEG image via a strict segment allowlist (including across multi-scan progressive
/// entropy segments), preserving `JFIF` (without embedded thumbnails), `ICC_PROFILE`, `Adobe`
/// color transform, and (when present) a recursively scrubbed MPF secondary gain-map image with
/// recomputed `APP2 MPF` offsets. Truncates trailing non-MPF payloads (e.g. embedded video clips).
///
/// Note: Callers sharing non-Filmic JPEGs that rely on EXIF `Orientation` (`0x0112`) should bake
/// orientation into pixels first, as `APP1` is stripped unconditionally.
///
/// # Errors
///
/// Returns [`ImgMetaError::MalformedContainer`] on missing `SOI`/`SOS`/`EOI`, invalid segment
/// lengths, or an un-recomputable `APP2 MPF` offset directory.
pub fn scrub_jpeg_for_share(bytes: &[u8]) -> Result<Vec<u8>, ImgMetaError> {
    let primary_end = try_find_jpeg_primary_end(bytes)?;
    let tail = &bytes[primary_end..];
    let has_secondary_jpeg =
        tail.len() >= 4 && tail[0] == JPEG_PREFIX && tail[1] == JPEG_SOI_SECOND;
    let (mut clean_primary, kept_mpf) = scrub_single_jpeg_stream(bytes, has_secondary_jpeg)?;
    if kept_mpf && has_secondary_jpeg {
        let (clean_secondary, _) = scrub_single_jpeg_stream(tail, false)?;
        clean_primary.extend_from_slice(&clean_secondary);
        if !recompute_jpeg_mpf_offsets_in_place(&mut clean_primary) {
            return Err(ImgMetaError::MalformedContainer(
                "failed recomputing JPEG APP2 MPF gain-map offsets".to_owned(),
            ));
        }
    }
    Ok(clean_primary)
}

const fn is_allowed_png_chunk(chunk_type: [u8; 4]) -> bool {
    matches!(
        &chunk_type,
        b"IHDR"
            | b"PLTE"
            | b"IDAT"
            | b"IEND"
            | b"tRNS"
            | b"cHRM"
            | b"gAMA"
            | b"iCCP"
            | b"sBIT"
            | b"sRGB"
            | b"cICP"
            | b"mDCV"
            | b"cLLI"
            | b"pHYs"
            | b"acTL"
            | b"fcTL"
            | b"fdAT"
    )
}

/// Scrubs a PNG image via a strict chunk allowlist, preserving critical image chunks and color/HDR
/// descriptors while removing `eXIf`, `tEXt`, `iTXt`, `zTXt`, `tIME`, `caBX` (C2PA), and vendor chunks.
///
/// # Errors
///
/// Returns [`ImgMetaError::MalformedContainer`] on invalid signature, truncated chunks, missing
/// `IHDR`/`IEND`, or invalid structure.
pub fn scrub_png_for_share(bytes: &[u8]) -> Result<Vec<u8>, ImgMetaError> {
    if !bytes.starts_with(&PNG_SIGNATURE) {
        return Err(ImgMetaError::MalformedContainer(
            "invalid PNG signature".to_owned(),
        ));
    }
    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(&PNG_SIGNATURE);
    let mut pos = PNG_SIGNATURE.len();
    let mut saw_ihdr = false;
    let mut saw_iend = false;
    while pos < bytes.len() {
        let hdr = bytes.get(pos..pos + PNG_CHUNK_HEADER_LEN).ok_or_else(|| {
            ImgMetaError::MalformedContainer(format!("truncated PNG chunk header at {pos}"))
        })?;
        let data_len = usize::try_from(u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]))
            .map_err(|_| {
                ImgMetaError::PayloadLimit("PNG chunk exceeds address space".to_owned())
            })?;
        let chunk_type = [hdr[4], hdr[5], hdr[6], hdr[7]];
        let chunk_end = pos
            .checked_add(PNG_CHUNK_OVERHEAD)
            .and_then(|p| p.checked_add(data_len))
            .filter(|&end| end <= bytes.len())
            .ok_or_else(|| {
                ImgMetaError::MalformedContainer(format!("truncated PNG chunk at offset {pos}"))
            })?;
        if !saw_ihdr {
            if &chunk_type != b"IHDR" {
                return Err(ImgMetaError::MalformedContainer(
                    "PNG first chunk is not IHDR".to_owned(),
                ));
            }
            saw_ihdr = true;
        }
        if is_allowed_png_chunk(chunk_type) {
            out.extend_from_slice(&bytes[pos..chunk_end]);
        }
        if &chunk_type == b"IEND" {
            saw_iend = true;
            break;
        }
        pos = chunk_end;
    }
    if !saw_ihdr || !saw_iend {
        return Err(ImgMetaError::MalformedContainer(
            "PNG stream missing IHDR or IEND".to_owned(),
        ));
    }
    Ok(out)
}

const fn is_allowed_webp_chunk(fourcc: [u8; 4]) -> bool {
    matches!(
        &fourcc,
        b"VP8 " | b"VP8L" | b"VP8X" | b"ICCP" | b"ALPH" | b"ANIM" | b"ANMF"
    )
}

/// Scrubs a RIFF `WebP` image via a strict chunk allowlist, removing `EXIF`, `XMP `, `C2PA`, and
/// all unknown RIFF chunks while clearing `VP8X` metadata flags and preserving `ICCP` color data.
///
/// # Errors
///
/// Returns [`ImgMetaError::MalformedContainer`] on invalid/truncated RIFF `WebP` layout.
pub fn scrub_webp_for_share(bytes: &[u8]) -> Result<Vec<u8>, ImgMetaError> {
    if bytes.len() < RIFF_HEADER_LEN || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return Err(ImgMetaError::MalformedContainer(
            "invalid RIFF WEBP header".to_owned(),
        ));
    }
    let declared = usize::try_from(u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]))
        .map_err(|_| ImgMetaError::PayloadLimit("WebP RIFF size overflow".to_owned()))?;
    let riff_end = declared
        .checked_add(RIFF_CHUNK_HEADER_LEN)
        .filter(|&end| end >= RIFF_HEADER_LEN && end <= bytes.len())
        .ok_or_else(|| {
            ImgMetaError::MalformedContainer("truncated WebP RIFF payload".to_owned())
        })?;

    let mut payload = Vec::with_capacity(riff_end - RIFF_HEADER_LEN);
    let mut vp8x_off: Option<usize> = None;
    let mut saw_image = false;
    let mut pos = RIFF_HEADER_LEN;
    while pos < riff_end {
        let hdr = bytes.get(pos..pos + RIFF_CHUNK_HEADER_LEN).ok_or_else(|| {
            ImgMetaError::MalformedContainer(format!("truncated WebP chunk header at {pos}"))
        })?;
        let fourcc = [hdr[0], hdr[1], hdr[2], hdr[3]];
        let chunk_len = usize::try_from(u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]))
            .map_err(|_| ImgMetaError::PayloadLimit("WebP chunk size overflow".to_owned()))?;
        let pad = chunk_len & 1;
        let padded_end = pos
            .checked_add(RIFF_CHUNK_HEADER_LEN)
            .and_then(|p| p.checked_add(chunk_len))
            .and_then(|p| p.checked_add(pad))
            .filter(|&end| end <= riff_end)
            .ok_or_else(|| {
                ImgMetaError::MalformedContainer(format!("out-of-bounds WebP chunk at {pos}"))
            })?;
        if is_allowed_webp_chunk(fourcc) {
            if &fourcc == b"VP8X" {
                if chunk_len < VP8X_MIN_CHUNK_BYTES {
                    return Err(ImgMetaError::MalformedContainer(
                        "truncated VP8X chunk".to_owned(),
                    ));
                }
                vp8x_off = Some(payload.len());
            }
            if matches!(&fourcc, b"VP8 " | b"VP8L" | b"ANMF") {
                saw_image = true;
            }
            payload.extend_from_slice(&bytes[pos..padded_end]);
        }
        pos = padded_end;
    }
    if !saw_image {
        return Err(ImgMetaError::MalformedContainer(
            "WebP container contains no image bitstream chunk".to_owned(),
        ));
    }
    if let Some(off) = vp8x_off {
        payload[off + VP8X_FLAGS_OFFSET] &= !(VP8X_EXIF_FLAG | VP8X_XMP_FLAG);
    }
    let out_riff_size = payload
        .len()
        .checked_add(4)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| ImgMetaError::PayloadLimit("scrubbed WebP exceeds 4 GiB".to_owned()))?;
    let mut out = Vec::with_capacity(RIFF_HEADER_LEN + payload.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&out_riff_size.to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend_from_slice(&payload);
    Ok(out)
}

const fn is_allowed_jxl_box(box_type: [u8; 4]) -> bool {
    matches!(
        &box_type,
        b"JXL " | b"ftyp" | b"jxll" | b"jxlc" | b"jxlp" | b"colr" | b"jhgm" | b"hrgm" | b"jxli"
    )
}

/// Scrubs a JPEG XL file (either bare codestream or ISOBMFF container) via a strict box allowlist,
/// keeping only `JXL `, `ftyp`, `jxll`, `jxlc`/`jxlp`, `colr`, `jhgm`/`hrgm`, and `jxli` while
/// removing `Exif`, `xml `, `jumb` (C2PA/JUMBF), all `brob` metadata wrappers, and vendor boxes.
///
/// # Errors
///
/// Returns [`ImgMetaError::MalformedContainer`] on invalid/truncated JXL container or missing codestream.
pub fn scrub_jxl_for_share(bytes: &[u8]) -> Result<Vec<u8>, ImgMetaError> {
    if bytes.starts_with(&JXL_CODESTREAM_MAGIC) {
        if bytes.len() < 4 {
            return Err(ImgMetaError::MalformedContainer(
                "truncated bare JPEG XL codestream".to_owned(),
            ));
        }
        return Ok(bytes.to_vec());
    }
    if !bytes.starts_with(&JXL_CONTAINER_MAGIC) {
        return Err(ImgMetaError::MalformedContainer(
            "invalid JPEG XL container signature".to_owned(),
        ));
    }
    let mut out = Vec::with_capacity(bytes.len());
    let mut off = 0_usize;
    let mut saw_codestream = false;
    while off < bytes.len() {
        let hdr = bytes.get(off..off + JXL_BOX_HEADER_LEN).ok_or_else(|| {
            ImgMetaError::MalformedContainer(format!("truncated JXL box header at {off}"))
        })?;
        let sz32 = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);
        let box_type = [hdr[4], hdr[5], hdr[6], hdr[7]];
        let end = match sz32 {
            0 => bytes.len(),
            1 => {
                let ext = bytes
                    .get(off + JXL_BOX_HEADER_LEN..off + JXL_EXT_BOX_HEADER_LEN)
                    .ok_or_else(|| {
                        ImgMetaError::MalformedContainer(
                            "truncated JXL largesize header".to_owned(),
                        )
                    })?;
                let sz64 = u64::from_be_bytes([
                    ext[0], ext[1], ext[2], ext[3], ext[4], ext[5], ext[6], ext[7],
                ]);
                let total = usize::try_from(sz64).map_err(|_| {
                    ImgMetaError::PayloadLimit("JXL box exceeds address space".to_owned())
                })?;
                if total < JXL_EXT_BOX_HEADER_LEN {
                    return Err(ImgMetaError::MalformedContainer(
                        "JXL largesize smaller than 16 bytes".to_owned(),
                    ));
                }
                off.checked_add(total)
                    .filter(|&e| e <= bytes.len())
                    .ok_or_else(|| {
                        ImgMetaError::MalformedContainer("JXL largesize exceeds EOF".to_owned())
                    })?
            }
            n => {
                let total = usize::try_from(n)
                    .map_err(|_| ImgMetaError::PayloadLimit("JXL box size overflow".to_owned()))?;
                if total < JXL_BOX_HEADER_LEN {
                    return Err(ImgMetaError::MalformedContainer(
                        "JXL box size smaller than 8 bytes".to_owned(),
                    ));
                }
                off.checked_add(total)
                    .filter(|&e| e <= bytes.len())
                    .ok_or_else(|| {
                        ImgMetaError::MalformedContainer("JXL box exceeds EOF".to_owned())
                    })?
            }
        };
        if matches!(&box_type, b"jxlc" | b"jxlp") {
            saw_codestream = true;
        }
        if is_allowed_jxl_box(box_type) {
            out.extend_from_slice(&bytes[off..end]);
        }
        off = end;
    }
    if !saw_codestream {
        return Err(ImgMetaError::MalformedContainer(
            "JXL container missing jxlc/jxlp codestream".to_owned(),
        ));
    }
    Ok(out)
}
