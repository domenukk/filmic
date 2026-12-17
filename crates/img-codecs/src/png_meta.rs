//! PNG chunk framing, `iCCP` / `eXIf` / `iTXt` XMP injection, uncompressed & zlib-compressed
//! `iTXt` (`XML:com.adobe.xmp`) extraction, and lossless zero-reencode `eXIf` + XMP replacement.

#![forbid(unsafe_code)]

use std::io::{Read as _, Write as _};

use crate::types::{PhotoEncodeError, trim_trailing_nuls};

/// Standard 8-byte PNG file signature.
pub const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// Standard Adobe XMP `iTXt` chunk keyword.
pub const XMP_ITXT_KEYWORD: &str = "XML:com.adobe.xmp";

const PNG_CHUNK_HEADER_BYTES: usize = 8;
const PNG_CHUNK_CRC_BYTES: usize = 4;
const PNG_CHUNK_OVERHEAD_BYTES: usize = PNG_CHUNK_HEADER_BYTES + PNG_CHUNK_CRC_BYTES;
const PNG_IHDR_DATA_LEN: usize = 13;
const AFTER_IHDR_OFFSET: usize = PNG_MAGIC.len() + PNG_CHUNK_OVERHEAD_BYTES + PNG_IHDR_DATA_LEN;
const MAX_PNG_XMP_BYTES: usize = 8 * 1024 * 1024;
const PNG_ITXT_UNCOMPRESSED: u8 = 0;
const PNG_ITXT_COMPRESSED: u8 = 1;
const PNG_DEFLATE_METHOD: u8 = 0;

/// Returns `true` when `bytes` begins with the 8-byte PNG signature.
#[inline]
#[must_use]
pub fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(&PNG_MAGIC)
}

fn png_crc32(chunk_type: [u8; 4], data: &[u8]) -> u32 {
    const CRC_POLY: u32 = 0xEDB8_8320;
    let mut crc = !0_u32;
    for &byte in chunk_type.iter().chain(data.iter()) {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = if crc & 1 != 0 { CRC_POLY } else { 0 };
            crc = (crc >> 1) ^ mask;
        }
    }
    !crc
}

fn write_png_chunk(
    out: &mut Vec<u8>,
    chunk_type: [u8; 4],
    data: &[u8],
) -> Result<(), PhotoEncodeError> {
    let len = u32::try_from(data.len())
        .map_err(|_| PhotoEncodeError::Png("PNG chunk exceeds 4 GiB".to_owned()))?;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&chunk_type);
    out.extend_from_slice(data);
    out.extend_from_slice(&png_crc32(chunk_type, data).to_be_bytes());
    Ok(())
}

fn build_png_iccp_payload(name: &str, icc: &[u8]) -> Result<Vec<u8>, PhotoEncodeError> {
    let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(icc)
        .map_err(|e| PhotoEncodeError::Png(format!("PNG iCCP zlib compress: {e}")))?;
    let compressed = enc
        .finish()
        .map_err(|e| PhotoEncodeError::Png(format!("PNG iCCP zlib finish: {e}")))?;
    let mut payload = Vec::with_capacity(name.len() + 2 + compressed.len());
    payload.extend_from_slice(name.as_bytes());
    payload.push(0); // NUL terminator
    payload.push(PNG_DEFLATE_METHOD);
    payload.extend_from_slice(&compressed);
    Ok(payload)
}

fn build_xmp_itxt_payload(xmp_bytes: &[u8]) -> Vec<u8> {
    let mut itxt = Vec::with_capacity(XMP_ITXT_KEYWORD.len() + 5 + xmp_bytes.len());
    itxt.extend_from_slice(XMP_ITXT_KEYWORD.as_bytes());
    // NUL, uncompressed(0), deflate method(0), empty language NUL, empty translated keyword NUL
    itxt.extend_from_slice(&[0, PNG_ITXT_UNCOMPRESSED, PNG_DEFLATE_METHOD, 0, 0]);
    itxt.extend_from_slice(xmp_bytes);
    itxt
}

pub(crate) fn inject_png_ancillary_chunks(
    raw_png: &[u8],
    icc_name: &str,
    icc_bytes: &[u8],
    exif_tiff: Option<&[u8]>,
    xmp_utf8: Option<&str>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    if raw_png.len() < AFTER_IHDR_OFFSET || !is_png(raw_png) {
        return Err(PhotoEncodeError::Png("invalid PNG header".to_owned()));
    }
    let mut out = Vec::with_capacity(raw_png.len() + icc_bytes.len() + 512);
    out.extend_from_slice(&raw_png[..AFTER_IHDR_OFFSET]);
    if !icc_bytes.is_empty() {
        let iccp = build_png_iccp_payload(icc_name, icc_bytes)?;
        write_png_chunk(&mut out, *b"iCCP", &iccp)?;
    }
    if let Some(exif) = exif_tiff.filter(|b| !b.is_empty()) {
        write_png_chunk(&mut out, *b"eXIf", exif)?;
    }
    if let Some(xmp) = xmp_utf8.filter(|s| !s.is_empty()) {
        let itxt = build_xmp_itxt_payload(xmp.as_bytes());
        write_png_chunk(&mut out, *b"iTXt", &itxt)?;
    }
    out.extend_from_slice(&raw_png[AFTER_IHDR_OFFSET..]);
    Ok(out)
}

struct PngChunk<'a> {
    chunk_type: [u8; 4],
    data: &'a [u8],
    full_slice: &'a [u8],
    next_offset: usize,
}

fn next_png_chunk(png_bytes: &[u8], offset: usize) -> Option<PngChunk<'_>> {
    let header = png_bytes.get(offset..offset.checked_add(PNG_CHUNK_HEADER_BYTES)?)?;
    let len = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
    let chunk_type = [header[4], header[5], header[6], header[7]];
    let data_start = offset.checked_add(PNG_CHUNK_HEADER_BYTES)?;
    let data_end = data_start.checked_add(len)?;
    let chunk_end = data_end.checked_add(PNG_CHUNK_CRC_BYTES)?;
    if chunk_end > png_bytes.len() {
        return None;
    }
    Some(PngChunk {
        chunk_type,
        data: &png_bytes[data_start..data_end],
        full_slice: &png_bytes[offset..chunk_end],
        next_offset: chunk_end,
    })
}

fn is_xmp_itxt_chunk(data: &[u8]) -> bool {
    data.split(|&b| b == 0)
        .next()
        .is_some_and(|kw| kw == XMP_ITXT_KEYWORD.as_bytes())
}

fn decode_xmp_itxt_payload(data: &[u8]) -> Option<Vec<u8>> {
    let kw_end = data.iter().position(|&b| b == 0)?;
    if &data[..kw_end] != XMP_ITXT_KEYWORD.as_bytes() {
        return None;
    }
    let after_kw = data.get(kw_end + 1..)?;
    if after_kw.len() < 2 {
        return None;
    }
    let compression_flag = after_kw[0];
    let compression_method = after_kw[1];
    let rest = &after_kw[2..];
    let lang_end = rest.iter().position(|&b| b == 0)?;
    let after_lang = rest.get(lang_end + 1..)?;
    let trans_end = after_lang.iter().position(|&b| b == 0)?;
    let text_bytes = after_lang.get(trans_end + 1..)?;
    match (compression_flag, compression_method) {
        (PNG_ITXT_UNCOMPRESSED, _) => {
            if text_bytes.len() > MAX_PNG_XMP_BYTES {
                return None;
            }
            Some(text_bytes.to_vec())
        }
        (PNG_ITXT_COMPRESSED, PNG_DEFLATE_METHOD) => {
            let mut decoder = flate2::read::ZlibDecoder::new(text_bytes);
            let mut out = Vec::new();
            let limit = (MAX_PNG_XMP_BYTES as u64) + 1;
            if (&mut decoder).take(limit).read_to_end(&mut out).is_err()
                || out.len() > MAX_PNG_XMP_BYTES
            {
                return None;
            }
            Some(out)
        }
        _ => None,
    }
}

/// Extracts the Adobe XMP XML payload from a PNG `iTXt` chunk with keyword `"XML:com.adobe.xmp"`,
/// transparently supporting both uncompressed (`compression_flag = 0`) and zlib-compressed
/// (`compression_flag = 1`) `iTXt` chunks.
#[must_use]
pub fn extract_png_xmp_packet(png_bytes: &[u8]) -> Option<Vec<u8>> {
    if !is_png(png_bytes) {
        return None;
    }
    let mut offset = PNG_MAGIC.len();
    while let Some(chunk) = next_png_chunk(png_bytes, offset) {
        offset = chunk.next_offset;
        if chunk.chunk_type == *b"iTXt"
            && let Some(payload) = decode_xmp_itxt_payload(chunk.data)
        {
            return Some(payload);
        }
        if chunk.chunk_type == *b"IEND" {
            break;
        }
    }
    None
}

/// Losslessly replaces (or inserts) the `eXIf` chunk and XMP `iTXt` (`"XML:com.adobe.xmp"`) chunk
/// in `png_bytes` while preserving `IHDR`, `iCCP`, `cICP`, `IDAT`, non-XMP `iTXt`, and `IEND`
/// chunks byte-for-byte with zero pixel re-encoding.
///
/// # Errors
///
/// Returns [`PhotoEncodeError::Png`] if `png_bytes` is not a valid PNG, is truncated before
/// `IEND`, lacks a leading `IHDR`, or `xmp_bytes` is not valid UTF-8.
pub fn replace_png_exif_and_xmp(
    png_bytes: &[u8],
    tiff_exif: &[u8],
    xmp_bytes: &[u8],
) -> Result<Vec<u8>, PhotoEncodeError> {
    if !is_png(png_bytes) {
        return Err(PhotoEncodeError::Png(
            "input bytes do not start with a valid PNG signature".to_owned(),
        ));
    }
    let clean_xmp = trim_trailing_nuls(xmp_bytes);
    if std::str::from_utf8(clean_xmp).is_err() {
        return Err(PhotoEncodeError::Png("invalid UTF-8 XMP packet".to_owned()));
    }
    let mut out = Vec::with_capacity(png_bytes.len() + tiff_exif.len() + clean_xmp.len() + 64);
    out.extend_from_slice(&PNG_MAGIC);

    let mut offset = PNG_MAGIC.len();
    let Some(first) = next_png_chunk(png_bytes, offset) else {
        return Err(PhotoEncodeError::Png(
            "truncated PNG missing IHDR chunk".to_owned(),
        ));
    };
    if first.chunk_type != *b"IHDR" || first.data.len() != PNG_IHDR_DATA_LEN {
        return Err(PhotoEncodeError::Png(
            "PNG does not begin with a valid 13-byte IHDR chunk".to_owned(),
        ));
    }
    out.extend_from_slice(first.full_slice);
    offset = first.next_offset;

    if !tiff_exif.is_empty() {
        write_png_chunk(&mut out, *b"eXIf", tiff_exif)?;
    }
    if !clean_xmp.is_empty() {
        let itxt = build_xmp_itxt_payload(clean_xmp);
        write_png_chunk(&mut out, *b"iTXt", &itxt)?;
    }

    let mut saw_iend = false;
    while let Some(chunk) = next_png_chunk(png_bytes, offset) {
        offset = chunk.next_offset;
        if chunk.chunk_type == *b"eXIf"
            || (chunk.chunk_type == *b"iTXt" && is_xmp_itxt_chunk(chunk.data))
        {
            continue;
        }
        out.extend_from_slice(chunk.full_slice);
        if chunk.chunk_type == *b"IEND" {
            saw_iend = true;
            break;
        }
    }
    if !saw_iend {
        return Err(PhotoEncodeError::Png(
            "malformed or truncated PNG stream missing IEND chunk".to_owned(),
        ));
    }
    Ok(out)
}
