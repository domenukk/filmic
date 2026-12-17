//! ISO/IEC 18181-2 JPEG XL signature checks, zero-pixel-decode ISOBMFF box inspection (`Exif`,
//! `xml `, Brotli `brob`, ISO 21496-1 `jhgm`), and lossless zero-reencode metadata re-stamping.

#![forbid(unsafe_code)]

use std::io::Read as _;

use crate::PhotoEncodeError;

/// 2-byte bare JPEG XL codestream signature (`0xFF 0x0A`, ISO/IEC 18181-1).
pub const JXL_CODESTREAM_MAGIC: [u8; 2] = [0xFF, 0x0A];

/// 12-byte ISO/IEC 18181-2 JPEG XL ISOBMFF container signature box (`JXL `).
pub const JXL_CONTAINER_SIGNATURE: [u8; 12] = [
    0x00, 0x00, 0x00, 0x0C, b'J', b'X', b'L', b' ', 0x0D, 0x0A, 0x87, 0x0A,
];

const JXL_FTYP_BOX: [u8; 20] = [
    0x00, 0x00, 0x00, 0x14, b'f', b't', b'y', b'p', b'j', b'x', b'l', b' ', 0x00, 0x00, 0x00, 0x00,
    b'j', b'x', b'l', b' ',
];

const MAX_META_BYTES: usize = 8 * 1024 * 1024;

/// Returns `true` when `bytes` starts with either a JPEG XL ISOBMFF container or bare codestream.
#[inline]
#[must_use]
pub fn is_jxl(bytes: &[u8]) -> bool {
    matches!(
        jxl::api::check_signature(bytes),
        jxl::api::JxlSignature::Codestream | jxl::api::JxlSignature::Container
    )
}

/// Returns `true` when `bytes` begins with the 12-byte ISO/IEC 18181-2 ISOBMFF container signature.
#[inline]
#[must_use]
pub fn is_jxl_container(bytes: &[u8]) -> bool {
    bytes.starts_with(&JXL_CONTAINER_SIGNATURE)
}

struct ParsedBox<'a> {
    box_type: [u8; 4],
    full_slice: &'a [u8],
    payload: &'a [u8],
    next_offset: usize,
}

fn next_box(bytes: &[u8], offset: usize) -> Option<ParsedBox<'_>> {
    let hdr = bytes.get(offset..offset.checked_add(8)?)?;
    let sz32 = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);
    let box_type = [hdr[4], hdr[5], hdr[6], hdr[7]];
    let (hlen, end) = match sz32 {
        0 => (8, bytes.len()),
        1 => {
            let ext = bytes.get(offset..offset.checked_add(16)?)?;
            let sz64 = u64::from_be_bytes([
                ext[8], ext[9], ext[10], ext[11], ext[12], ext[13], ext[14], ext[15],
            ]);
            if sz64 < 16 || sz64 > u64::try_from(bytes.len()).unwrap_or(u64::MAX) {
                return None;
            }
            let Ok(total) = usize::try_from(sz64) else {
                return None;
            };
            (16, offset.checked_add(total)?)
        }
        n => {
            let total = n as usize;
            if total < 8 {
                return None;
            }
            (8, offset.checked_add(total)?)
        }
    };
    if end > bytes.len() {
        return None;
    }
    Some(ParsedBox {
        box_type,
        full_slice: &bytes[offset..end],
        payload: &bytes[offset + hlen..end],
        next_offset: end,
    })
}

fn decompress_brob(payload: &[u8], target: [u8; 4]) -> Option<Vec<u8>> {
    if payload.get(..4)? != target {
        return None;
    }
    let mut reader = brotli_decompressor::Decompressor::new(&payload[4..], 4096);
    let mut out = Vec::new();
    if (&mut reader)
        .take((MAX_META_BYTES as u64) + 1)
        .read_to_end(&mut out)
        .is_err()
        || out.len() > MAX_META_BYTES
    {
        return None;
    }
    Some(out)
}

fn decode_exif_box(payload: &[u8]) -> Option<Vec<u8>> {
    let p = payload.get(..4)?;
    let off = u32::from_be_bytes([p[0], p[1], p[2], p[3]]) as usize;
    let raw = payload.get(4_usize.checked_add(off)?..)?;
    let tiff = raw.strip_prefix(b"Exif\0\0").unwrap_or(raw);
    (tiff.len() >= 8).then(|| tiff.to_vec())
}

/// Extracts the raw TIFF EXIF slice (`II*\0...` or `MM\0*...`) from an `Exif` or `brob(Exif)` box.
#[must_use]
pub fn extract_jxl_exif_tiff(jxl_bytes: &[u8]) -> Option<Vec<u8>> {
    if !is_jxl_container(jxl_bytes) {
        return None;
    }
    let mut off = JXL_CONTAINER_SIGNATURE.len();
    while let Some(b) = next_box(jxl_bytes, off) {
        off = b.next_offset;
        if b.box_type == *b"Exif"
            && let Some(t) = decode_exif_box(b.payload)
        {
            return Some(t);
        }
        if b.box_type == *b"brob"
            && let Some(dec) = decompress_brob(b.payload, *b"Exif")
            && let Some(t) = decode_exif_box(&dec)
        {
            return Some(t);
        }
    }
    None
}

/// Extracts all XMP XML box payloads (`xml ` and Brotli-compressed `brob(xml )`) from a JPEG XL
/// container in container order so callers can locate Filmic XMP even when vendor/HDR XMP boxes
/// precede it.
#[must_use]
pub fn extract_jxl_xmp_packets(jxl_bytes: &[u8]) -> Vec<Vec<u8>> {
    if !is_jxl_container(jxl_bytes) {
        return Vec::new();
    }
    let mut packets = Vec::new();
    let mut off = JXL_CONTAINER_SIGNATURE.len();
    while let Some(b) = next_box(jxl_bytes, off) {
        off = b.next_offset;
        if b.box_type == *b"xml " {
            packets.push(b.payload.to_vec());
        } else if b.box_type == *b"brob"
            && let Some(dec) = decompress_brob(b.payload, *b"xml ")
        {
            packets.push(dec);
        }
    }
    packets
}

/// Extracts the first raw XMP XML bytes from a JPEG XL `xml ` or Brotli `brob(xml )` box.
#[must_use]
pub fn extract_jxl_xmp_packet(jxl_bytes: &[u8]) -> Option<Vec<u8>> {
    extract_jxl_xmp_packets(jxl_bytes).into_iter().next()
}

/// Returns `true` when `jxl_bytes` embeds an ISO 21496-1 `jhgm` (or Brotli `brob(jhgm)`) gain-map box.
#[must_use]
pub fn has_jxl_gain_map_box(jxl_bytes: &[u8]) -> bool {
    if !is_jxl_container(jxl_bytes) {
        return false;
    }
    let mut off = JXL_CONTAINER_SIGNATURE.len();
    while let Some(b) = next_box(jxl_bytes, off) {
        off = b.next_offset;
        if b.box_type == *b"jhgm"
            || (b.box_type == *b"brob" && b.payload.get(..4) == Some(b"jhgm".as_slice()))
        {
            return true;
        }
    }
    false
}

/// Extracts the raw ISO 21496-1 `jhgm` gain-map bundle payload from a JPEG XL container
/// (decompressing Brotli `brob(jhgm)` boxes transparently).
#[must_use]
pub fn extract_jxl_gain_map_box(jxl_bytes: &[u8]) -> Option<Vec<u8>> {
    if !is_jxl_container(jxl_bytes) {
        return None;
    }
    let mut off = JXL_CONTAINER_SIGNATURE.len();
    while let Some(b) = next_box(jxl_bytes, off) {
        off = b.next_offset;
        if b.box_type == *b"jhgm" {
            return Some(b.payload.to_vec());
        }
        if b.box_type == *b"brob"
            && let Some(dec) = decompress_brob(b.payload, *b"jhgm")
        {
            return Some(dec);
        }
    }
    None
}

fn push_box(out: &mut Vec<u8>, box_type: [u8; 4], payload: &[u8]) {
    if let Ok(sz32) = u32::try_from(8_usize.saturating_add(payload.len())) {
        out.extend_from_slice(&sz32.to_be_bytes());
        out.extend_from_slice(&box_type);
    } else {
        out.extend_from_slice(&1_u32.to_be_bytes());
        out.extend_from_slice(&box_type);
        out.extend_from_slice(&((16 + payload.len()) as u64).to_be_bytes());
    }
    out.extend_from_slice(payload);
}

/// Losslessly replaces (or inserts) `Exif` and `xml ` XMP boxes inside a bare or ISOBMFF JPEG XL
/// stream without touching compressed codestream or `jhgm` gain-map bytes.
///
/// # Errors
///
/// Returns [`PhotoEncodeError::Jxl`] if `jxl_bytes` is invalid, truncated, or `xmp_bytes` is
/// invalid UTF-8.
pub fn replace_jxl_exif_and_xmp(
    jxl_bytes: &[u8],
    tiff_exif: &[u8],
    xmp_bytes: &[u8],
) -> Result<Vec<u8>, PhotoEncodeError> {
    if !is_jxl(jxl_bytes) {
        return Err(PhotoEncodeError::Jxl(
            "input is not a valid JPEG XL codestream or container".to_owned(),
        ));
    }
    let clean_xmp = crate::types::trim_trailing_nuls(xmp_bytes);
    if std::str::from_utf8(clean_xmp).is_err() {
        return Err(PhotoEncodeError::Jxl("invalid UTF-8 XMP packet".to_owned()));
    }
    let mut out = Vec::with_capacity(jxl_bytes.len() + tiff_exif.len() + clean_xmp.len() + 64);
    out.extend_from_slice(&JXL_CONTAINER_SIGNATURE);
    let push_meta = |buf: &mut Vec<u8>| {
        if !tiff_exif.is_empty() {
            let mut ep = Vec::with_capacity(4 + tiff_exif.len());
            ep.extend_from_slice(&0_u32.to_be_bytes());
            ep.extend_from_slice(tiff_exif);
            push_box(buf, *b"Exif", &ep);
        }
        if !clean_xmp.is_empty() {
            push_box(buf, *b"xml ", clean_xmp);
        }
    };
    if !is_jxl_container(jxl_bytes) {
        out.extend_from_slice(&JXL_FTYP_BOX);
        push_meta(&mut out);
        push_box(&mut out, *b"jxlc", jxl_bytes);
        return Ok(out);
    }
    let mut off = JXL_CONTAINER_SIGNATURE.len();
    let mut inserted = false;
    while let Some(b) = next_box(jxl_bytes, off) {
        off = b.next_offset;
        let is_meta = b.box_type == *b"Exif"
            || b.box_type == *b"xml "
            || (b.box_type == *b"brob"
                && b.payload
                    .get(..4)
                    .is_some_and(|i| i == b"Exif" || i == b"xml "));
        if is_meta {
            continue;
        }
        if b.box_type == *b"ftyp" {
            out.extend_from_slice(b.full_slice);
            if !inserted {
                push_meta(&mut out);
                inserted = true;
            }
            continue;
        }
        if !inserted {
            push_meta(&mut out);
            inserted = true;
        }
        out.extend_from_slice(b.full_slice);
    }
    if off != jxl_bytes.len() {
        return Err(PhotoEncodeError::Jxl(
            "malformed or truncated JPEG XL ISOBMFF box stream".to_owned(),
        ));
    }
    if !inserted {
        push_meta(&mut out);
    }
    Ok(out)
}
