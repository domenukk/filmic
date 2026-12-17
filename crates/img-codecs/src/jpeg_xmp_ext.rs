//! Adobe XMP Specification Part 3 §1.1.3.1 `ExtendedXMP` encoding, multi-segment `APP1` chunking,
//! and bounded out-of-order reassembly for JPEG streams.
//!
//! When an XMP packet fits in `<= 65,502` payload bytes after `http://ns.adobe.com/xap/1.0/\0`,
//! emits the exact single standard `APP1` segment with zero overhead. When it exceeds `65,502`
//! bytes (for example recipes carrying dense local adjustment masks, 48 spot heals, or large
//! curves), splits `filmic:RecipeJson` (and any other oversized attributes) into an `ExtendedXMP`
//! XML packet, computes its 32-char uppercase hex MD5 GUID via `md-5`, inserts
//! `xmpNote:HasExtendedXMP="<GUID>"` into the standard `APP1` segment, and emits
//! `http://ns.adobe.com/xmp/extension/\0` chunks (`<= 65,458` B payload each).

#![forbid(unsafe_code)]

use std::collections::HashMap;

use md5::{Digest as _, Md5};

use crate::types::{PhotoEncodeError, trim_trailing_nuls};

/// Standard 29-byte JPEG `APP1` XMP namespace header (`"http://ns.adobe.com/xap/1.0/\0"`).
pub const XMP_APP1_HEADER: &[u8; 29] = b"http://ns.adobe.com/xap/1.0/\0";

/// Extended 35-byte JPEG `APP1` `ExtendedXMP` namespace header
/// (`"http://ns.adobe.com/xmp/extension/\0"`).
pub const XMP_EXT_APP1_HEADER: &[u8; 35] = b"http://ns.adobe.com/xmp/extension/\0";

/// Maximum standard JPEG `APP1` XMP packet payload size (`65,502` bytes, Adobe XMP Part 3 §1.1.3.1).
pub const MAX_STANDARD_JPEG_XMP_BYTES: usize = 65_502;

/// Maximum payload bytes per `ExtendedXMP` `APP1` chunk
/// (`65,535 - 2 (len) - 35 (header) - 32 (GUID) - 4 (total) - 4 (offset) = 65,458` bytes).
pub const MAX_EXTENDED_XMP_CHUNK_BYTES: usize = 65_458;

/// Maximum total reassembled `ExtendedXMP` size accepted when decoding (`8 MiB`), bounding memory
/// against adversarial or corrupt JPEG files.
pub const MAX_EXTENDED_XMP_TOTAL_BYTES: usize = 8 * 1024 * 1024;

const JPEG_SOI: [u8; 2] = [0xFF, 0xD8];
const JPEG_MARKER_PREFIX: u8 = 0xFF;
const JPEG_APP1_MARKER: u8 = 0xE1;
const JPEG_SOS_MARKER: u8 = 0xDA;
const JPEG_EOI_MARKER: u8 = 0xD9;
const JPEG_TEM_MARKER: u8 = 0x01;
const JPEG_RST0_MARKER: u8 = 0xD0;
const JPEG_SOI_MARKER: u8 = 0xD8;
const EXTENDED_XMP_GUID_LEN: usize = 32;
const EXTENDED_XMP_HEADER_FIELDS_LEN: usize = EXTENDED_XMP_GUID_LEN + 8;
const MAX_EXTENDED_XMP_CHUNKS_PER_GUID: usize = 256;
const XMP_NOTE_XMLNS_NAME: &str = "xmlns:xmpNote";
const XMP_NOTE_XMLNS_DECL: &str = "xmlns:xmpNote=\"http://ns.adobe.com/xmp/note/\"";
const XMP_ATTR_HAS_EXTENDED: &str = "xmpNote:HasExtendedXMP";
const XMP_ATTR_RECIPE_JSON: &str = "filmic:RecipeJson";
const RDF_DESCRIPTION_TAG: &str = "rdf:Description";
const RDF_ABOUT_ATTR: &str = "rdf:about";
const XMLNS_PREFIX: &str = "xmlns:";

fn push_app1_parts(out: &mut Vec<u8>, parts: &[&[u8]]) -> Result<(), PhotoEncodeError> {
    let payload_len: usize = parts.iter().map(|p| p.len()).sum();
    let seg_len = u16::try_from(
        payload_len
            .checked_add(2)
            .ok_or_else(|| PhotoEncodeError::Jpeg("JPEG APP1 XMP length overflow".to_owned()))?,
    )
    .map_err(|_| {
        PhotoEncodeError::Jpeg(format!(
            "JPEG APP1 XMP segment ({payload_len} B payload) exceeds 65535 B limit"
        ))
    })?;
    out.extend_from_slice(&[JPEG_MARKER_PREFIX, JPEG_APP1_MARKER]);
    out.extend_from_slice(&seg_len.to_be_bytes());
    for part in parts {
        out.extend_from_slice(part);
    }
    Ok(())
}

fn md5_upper_hex_guid(bytes: &[u8]) -> String {
    const HEX_UPPER: &[u8; 16] = b"0123456789ABCDEF";
    let digest = Md5::digest(bytes);
    let mut guid = String::with_capacity(EXTENDED_XMP_GUID_LEN);
    for byte in digest {
        guid.push(char::from(HEX_UPPER[usize::from(byte >> 4)]));
        guid.push(char::from(HEX_UPPER[usize::from(byte & 0x0F)]));
    }
    guid
}

#[derive(Debug, Clone)]
struct XmlAttr {
    name: String,
    raw: String,
}

#[derive(Debug)]
struct OpenTag {
    tag_start: usize,
    tag_end: usize,
    self_closing: bool,
    attrs: Vec<XmlAttr>,
}

fn parse_tag_attrs(slice: &str) -> Option<Vec<XmlAttr>> {
    let bytes = slice.as_bytes();
    let mut attrs = Vec::new();
    let mut pos = 0_usize;
    while pos < bytes.len() {
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        let name_start = pos;
        while pos < bytes.len()
            && !bytes[pos].is_ascii_whitespace()
            && bytes[pos] != b'='
            && bytes[pos] != b'/'
            && bytes[pos] != b'>'
        {
            pos += 1;
        }
        if pos == name_start {
            return None;
        }
        let name = &slice[name_start..pos];
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if bytes.get(pos) != Some(&b'=') {
            return None;
        }
        pos += 1;
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        let &quote = bytes.get(pos)?;
        if quote != b'"' && quote != b'\'' {
            return None;
        }
        pos += 1;
        while pos < bytes.len() && bytes[pos] != quote {
            pos += 1;
        }
        if pos >= bytes.len() {
            return None;
        }
        let attr_end = pos + 1;
        attrs.push(XmlAttr {
            name: name.to_owned(),
            raw: slice[name_start..attr_end].to_owned(),
        });
        pos = attr_end;
    }
    Some(attrs)
}

fn find_open_tag(xml: &str, tag_name: &str) -> Option<OpenTag> {
    let open_prefix = format!("<{tag_name}");
    let bytes = xml.as_bytes();
    let mut search_from = 0_usize;
    while let Some(rel) = xml.get(search_from..)?.find(&open_prefix) {
        let tag_start = search_from + rel;
        let after_name = tag_start + open_prefix.len();
        let &next_byte = bytes.get(after_name)?;
        if !next_byte.is_ascii_whitespace() && next_byte != b'>' && next_byte != b'/' {
            search_from = after_name;
            continue;
        }
        let mut pos = after_name;
        let mut in_quote: Option<u8> = None;
        while pos < bytes.len() {
            let b = bytes[pos];
            if let Some(q) = in_quote {
                if b == q {
                    in_quote = None;
                }
            } else if b == b'"' || b == b'\'' {
                in_quote = Some(b);
            } else if b == b'>' {
                let self_closing = pos > after_name && bytes[pos - 1] == b'/';
                let attrs_end = if self_closing { pos - 1 } else { pos };
                let attrs = parse_tag_attrs(&xml[after_name..attrs_end])?;
                return Some(OpenTag {
                    tag_start,
                    tag_end: pos + 1,
                    self_closing,
                    attrs,
                });
            }
            pos += 1;
        }
        return None;
    }
    None
}

fn attr_value_unquoted(raw_attr: &str) -> Option<&str> {
    let eq = raw_attr.find('=')?;
    let rest = raw_attr.get(eq + 1..)?.trim();
    if rest.len() < 2 {
        return None;
    }
    let first = rest.as_bytes()[0];
    let last = rest.as_bytes()[rest.len() - 1];
    if (first == b'"' || first == b'\'') && first == last {
        Some(&rest[1..rest.len() - 1])
    } else {
        None
    }
}

fn collect_ancestor_xmlns(xml: &str, existing: &[XmlAttr]) -> Vec<String> {
    let mut extra = Vec::new();
    for ancestor in ["x:xmpmeta", "rdf:RDF"] {
        if let Some(tag) = find_open_tag(xml, ancestor) {
            for attr in tag.attrs {
                if attr.name.starts_with(XMLNS_PREFIX)
                    && attr.name != "xmlns:x"
                    && attr.name != "xmlns:rdf"
                    && !existing.iter().any(|e| e.name == attr.name)
                    && !extra.iter().any(|r: &String| r == &attr.raw)
                {
                    extra.push(attr.raw);
                }
            }
        }
    }
    extra
}

fn rebuild_description_tag(attrs: &[&str], self_closing: bool) -> String {
    let mut out = String::from("<rdf:Description");
    for attr in attrs {
        out.push(' ');
        out.push_str(attr);
    }
    if self_closing {
        out.push_str("/>");
    } else {
        out.push('>');
    }
    out
}

fn build_extended_xmp_document(
    xmp_str: &str,
    kept: &[XmlAttr],
    moved: &[XmlAttr],
) -> Result<String, PhotoEncodeError> {
    let mut ext_desc_attrs: Vec<String> = vec![format!("{RDF_ABOUT_ATTR}=\"\"")];
    for attr in kept {
        if attr.name.starts_with(XMLNS_PREFIX) {
            ext_desc_attrs.push(attr.raw.clone());
        }
    }
    ext_desc_attrs.extend(collect_ancestor_xmlns(xmp_str, kept));
    for attr in moved {
        ext_desc_attrs.push(attr.raw.clone());
    }
    let ext_desc_refs: Vec<&str> = ext_desc_attrs.iter().map(String::as_str).collect();
    let ext_xmp = format!(
        concat!(
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">",
            "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
            "{}",
            "</rdf:RDF>",
            "</x:xmpmeta>"
        ),
        rebuild_description_tag(&ext_desc_refs, true)
    );
    if ext_xmp.len() > MAX_EXTENDED_XMP_TOTAL_BYTES {
        return Err(PhotoEncodeError::Jpeg(format!(
            "ExtendedXMP payload ({} B) exceeds {MAX_EXTENDED_XMP_TOTAL_BYTES} B limit",
            ext_xmp.len()
        )));
    }
    Ok(ext_xmp)
}

fn split_xmp_into_standard_and_extended(
    xmp_str: &str,
) -> Result<(String, String), PhotoEncodeError> {
    let desc = find_open_tag(xmp_str, RDF_DESCRIPTION_TAG).ok_or_else(|| {
        PhotoEncodeError::Jpeg(
            "cannot split >64 KiB XMP into ExtendedXMP: missing <rdf:Description>".to_owned(),
        )
    })?;
    let prefix = &xmp_str[..desc.tag_start];
    let suffix = &xmp_str[desc.tag_end..];

    let mut kept: Vec<XmlAttr> = Vec::with_capacity(desc.attrs.len());
    let mut moved: Vec<XmlAttr> = Vec::new();
    for attr in desc.attrs {
        if attr.name == XMP_ATTR_HAS_EXTENDED {
            continue;
        }
        if attr.name == XMP_ATTR_RECIPE_JSON {
            moved.push(attr);
        } else {
            kept.push(attr);
        }
    }

    let needs_xmp_note_xmlns = !kept.iter().any(|a| a.name == XMP_NOTE_XMLNS_NAME);
    let fixed_overhead = prefix.len()
        + "<rdf:Description".len()
        + if needs_xmp_note_xmlns {
            1 + XMP_NOTE_XMLNS_DECL.len()
        } else {
            0
        }
        + (1 + XMP_ATTR_HAS_EXTENDED.len() + 2 + EXTENDED_XMP_GUID_LEN + 1)
        + if desc.self_closing { 2 } else { 1 }
        + suffix.len();
    let estimate_std_len = |kept_attrs: &[XmlAttr]| -> usize {
        fixed_overhead + kept_attrs.iter().map(|a| 1 + a.raw.len()).sum::<usize>()
    };

    while estimate_std_len(&kept) > MAX_STANDARD_JPEG_XMP_BYTES {
        let candidate_idx = kept
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                a.name != RDF_ABOUT_ATTR
                    && !a.name.starts_with(XMLNS_PREFIX)
                    && !a.name.starts_with("xmpNote:")
            })
            .max_by_key(|(_, a)| a.raw.len())
            .map(|(idx, _)| idx);
        let Some(idx) = candidate_idx else {
            break;
        };
        moved.push(kept.remove(idx));
    }

    if moved.is_empty() || estimate_std_len(&kept) > MAX_STANDARD_JPEG_XMP_BYTES {
        return Err(PhotoEncodeError::Jpeg(format!(
            "XMP standard packet ({} B) exceeds {MAX_STANDARD_JPEG_XMP_BYTES} B even after ExtendedXMP split",
            estimate_std_len(&kept)
        )));
    }

    let ext_xmp = build_extended_xmp_document(xmp_str, &kept, &moved)?;
    let guid = md5_upper_hex_guid(ext_xmp.as_bytes());
    let guid_attr = format!("{XMP_ATTR_HAS_EXTENDED}=\"{guid}\"");
    let mut std_attrs: Vec<&str> = kept.iter().map(|a| a.raw.as_str()).collect();
    if needs_xmp_note_xmlns {
        std_attrs.push(XMP_NOTE_XMLNS_DECL);
    }
    std_attrs.push(&guid_attr);
    let std_xmp = format!(
        "{prefix}{}{suffix}",
        rebuild_description_tag(&std_attrs, desc.self_closing)
    );
    if std_xmp.len() > MAX_STANDARD_JPEG_XMP_BYTES {
        return Err(PhotoEncodeError::Jpeg(format!(
            "Standard XMP packet ({} B) exceeds {MAX_STANDARD_JPEG_XMP_BYTES} B after ExtendedXMP split",
            std_xmp.len()
        )));
    }
    Ok((std_xmp, ext_xmp))
}

/// Appends one standard JPEG `APP1` XMP segment when `raw_xmp` fits in `<= 65,502` bytes, or
/// splits into a standard `APP1` segment (`xmpNote:HasExtendedXMP="<MD5>"`) plus chunked
/// `http://ns.adobe.com/xmp/extension/\0` `APP1` segments (`<= 65,458` B each) per Adobe XMP
/// Specification Part 3 §1.1.3.1.
///
/// # Errors
///
/// Returns [`PhotoEncodeError::Jpeg`] if an oversized packet is not valid UTF-8, cannot be split
/// under `65,502` B, or exceeds `8 MiB`.
pub fn append_jpeg_xmp_app1_segments(
    out: &mut Vec<u8>,
    raw_xmp: &[u8],
) -> Result<(), PhotoEncodeError> {
    let clean = trim_trailing_nuls(raw_xmp);
    if clean.is_empty() {
        return Ok(());
    }
    if clean.len() <= MAX_STANDARD_JPEG_XMP_BYTES {
        return push_app1_parts(out, &[XMP_APP1_HEADER, clean]);
    }
    let xmp_str = core::str::from_utf8(clean).map_err(|err| {
        PhotoEncodeError::Jpeg(format!(
            "oversized JPEG XMP packet ({} B) is not valid UTF-8: {err}",
            clean.len()
        ))
    })?;
    let (std_xmp, ext_xmp) = split_xmp_into_standard_and_extended(xmp_str)?;
    let ext_bytes = ext_xmp.as_bytes();
    let guid = md5_upper_hex_guid(ext_bytes);
    let total_len = u32::try_from(ext_bytes.len())
        .map_err(|_| PhotoEncodeError::Jpeg("ExtendedXMP length exceeds u32".to_owned()))?;
    let total_len_be = total_len.to_be_bytes();

    push_app1_parts(out, &[XMP_APP1_HEADER, std_xmp.as_bytes()])?;
    for (chunk_idx, chunk) in ext_bytes.chunks(MAX_EXTENDED_XMP_CHUNK_BYTES).enumerate() {
        let offset = u32::try_from(chunk_idx.saturating_mul(MAX_EXTENDED_XMP_CHUNK_BYTES))
            .map_err(|_| PhotoEncodeError::Jpeg("ExtendedXMP offset exceeds u32".to_owned()))?;
        let offset_be = offset.to_be_bytes();
        push_app1_parts(
            out,
            &[
                XMP_EXT_APP1_HEADER,
                guid.as_bytes(),
                &total_len_be,
                &offset_be,
                chunk,
            ],
        )?;
    }
    Ok(())
}

/// Builds the serialized JPEG `APP1` XMP byte sequence (single segment for `<= 65,502` B, or
/// standard + `ExtendedXMP` extension segments for larger packets).
///
/// # Errors
///
/// See [`append_jpeg_xmp_app1_segments`].
pub fn build_jpeg_xmp_app1_segments(raw_xmp: &[u8]) -> Result<Vec<u8>, PhotoEncodeError> {
    let mut out = Vec::with_capacity(raw_xmp.len().saturating_add(128));
    append_jpeg_xmp_app1_segments(&mut out, raw_xmp)?;
    Ok(out)
}

fn parse_guid_32_upper(bytes: &[u8]) -> Option<[u8; EXTENDED_XMP_GUID_LEN]> {
    if bytes.len() != EXTENDED_XMP_GUID_LEN || !bytes.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let mut out = [0_u8; EXTENDED_XMP_GUID_LEN];
    for (dst, &src) in out.iter_mut().zip(bytes) {
        *dst = src.to_ascii_uppercase();
    }
    Some(out)
}

fn extract_has_extended_xmp_guid(std_xmp: &str) -> Option<[u8; EXTENDED_XMP_GUID_LEN]> {
    if let Some(desc) = find_open_tag(std_xmp, RDF_DESCRIPTION_TAG) {
        for attr in &desc.attrs {
            if attr.name == XMP_ATTR_HAS_EXTENDED
                && let Some(val) = attr_value_unquoted(&attr.raw)
            {
                return parse_guid_32_upper(val.trim().as_bytes());
            }
        }
    }
    // Also support element form `<xmpNote:HasExtendedXMP>GUID</xmpNote:HasExtendedXMP>`.
    let open = format!("<{XMP_ATTR_HAS_EXTENDED}>");
    let close = format!("</{XMP_ATTR_HAS_EXTENDED}>");
    let start = std_xmp.find(&open)? + open.len();
    let end = start + std_xmp.get(start..)?.find(&close)?;
    parse_guid_32_upper(std_xmp[start..end].trim().as_bytes())
}

type ExtendedXmpGuid = [u8; EXTENDED_XMP_GUID_LEN];

#[derive(Clone, Copy)]
struct ExtendedXmpChunk<'a> {
    total_len: usize,
    offset: usize,
    data: &'a [u8],
}

fn reassemble_extended_xmp_chunks(chunks: &[ExtendedXmpChunk<'_>]) -> Option<Vec<u8>> {
    let total_len = chunks.first()?.total_len;
    if total_len == 0 || total_len > MAX_EXTENDED_XMP_TOTAL_BYTES {
        return None;
    }
    let mut ordered: Vec<(usize, &[u8])> = Vec::with_capacity(chunks.len());
    for &chunk in chunks {
        if chunk.total_len != total_len {
            return None;
        }
        if chunk.offset.checked_add(chunk.data.len())? > total_len {
            return None;
        }
        ordered.push((chunk.offset, chunk.data));
    }
    ordered.sort_by_key(|&(offset, data)| (offset, data.len()));
    let mut covered_end = 0_usize;
    for &(offset, data) in &ordered {
        if offset > covered_end {
            return None;
        }
        covered_end = covered_end.max(offset + data.len());
    }
    if covered_end != total_len {
        return None;
    }
    let mut buf = vec![0_u8; total_len];
    for (offset, data) in ordered {
        buf[offset..offset + data.len()].copy_from_slice(data);
    }
    Some(buf)
}

fn extract_description_inner_body<'a>(xml: &'a str, desc: &OpenTag) -> Option<&'a str> {
    if desc.self_closing {
        return None;
    }
    let close_tag = "</rdf:Description>";
    let rest = xml.get(desc.tag_end..)?;
    let close_rel = rest.find(close_tag)?;
    let inner = rest[..close_rel].trim();
    (!inner.is_empty()).then_some(inner)
}

fn merge_standard_and_extended_xmp(std_bytes: &[u8], ext_bytes: &[u8]) -> Vec<u8> {
    let (Ok(std_str), Ok(ext_str)) = (
        core::str::from_utf8(std_bytes),
        core::str::from_utf8(ext_bytes),
    ) else {
        return std_bytes.to_vec();
    };
    let (Some(std_desc), Some(ext_desc)) = (
        find_open_tag(std_str, RDF_DESCRIPTION_TAG),
        find_open_tag(ext_str, RDF_DESCRIPTION_TAG),
    ) else {
        return std_bytes.to_vec();
    };
    let mut merged_attrs: Vec<XmlAttr> = std_desc
        .attrs
        .into_iter()
        .filter(|a| a.name != XMP_ATTR_HAS_EXTENDED)
        .collect();
    for attr in &ext_desc.attrs {
        if attr.name == RDF_ABOUT_ATTR {
            continue;
        }
        if !merged_attrs
            .iter()
            .any(|existing| existing.name == attr.name)
        {
            merged_attrs.push(attr.clone());
        }
    }
    let ext_inner = extract_description_inner_body(ext_str, &ext_desc);
    let prefix = &std_str[..std_desc.tag_start];
    let suffix = &std_str[std_desc.tag_end..];
    let attr_refs: Vec<&str> = merged_attrs.iter().map(|a| a.raw.as_str()).collect();
    let merged = match (std_desc.self_closing, ext_inner) {
        (true, Some(inner)) => format!(
            "{prefix}{}{inner}</rdf:Description>{suffix}",
            rebuild_description_tag(&attr_refs, false)
        ),
        (false, Some(inner)) => format!(
            "{prefix}{}{inner}{suffix}",
            rebuild_description_tag(&attr_refs, false)
        ),
        (self_closing, None) => format!(
            "{prefix}{}{suffix}",
            rebuild_description_tag(&attr_refs, self_closing)
        ),
    };
    merged.into_bytes()
}

/// Extracts all JPEG `APP1` XMP packets before `SOS` in order, transparently reassembling any
/// matching `http://ns.adobe.com/xmp/extension/\0` (`ExtendedXMP`) chunks referenced via
/// `xmpNote:HasExtendedXMP` (validated against `8 MiB` total size and strict offset bounds).
#[must_use]
pub fn extract_jpeg_xmp_packets_with_extended(jpeg_bytes: &[u8]) -> Vec<Vec<u8>> {
    if !jpeg_bytes.starts_with(&JPEG_SOI) {
        return Vec::new();
    }
    let mut std_packets: Vec<&[u8]> = Vec::new();
    let mut ext_chunks: HashMap<ExtendedXmpGuid, Vec<ExtendedXmpChunk<'_>>> = HashMap::new();

    let mut off = JPEG_SOI.len();
    while off < jpeg_bytes.len() && jpeg_bytes[off] == JPEG_MARKER_PREFIX {
        let mut mp = off + 1;
        while mp < jpeg_bytes.len() && jpeg_bytes[mp] == JPEG_MARKER_PREFIX {
            mp += 1;
        }
        let Some(&marker) = jpeg_bytes.get(mp) else {
            break;
        };
        if marker == JPEG_SOS_MARKER || marker == JPEG_EOI_MARKER || marker == 0x00 {
            break;
        }
        let after = mp + 1;
        if marker == JPEG_TEM_MARKER || (JPEG_RST0_MARKER..=JPEG_SOI_MARKER).contains(&marker) {
            off = after;
            continue;
        }
        let (Some(&hi), Some(&lo)) = (jpeg_bytes.get(after), jpeg_bytes.get(after + 1)) else {
            break;
        };
        let seg_len = usize::from(u16::from_be_bytes([hi, lo]));
        if seg_len < 2 {
            break;
        }
        let Some(next) = after.checked_add(seg_len) else {
            break;
        };
        let Some(payload) = jpeg_bytes.get(after + 2..next) else {
            break;
        };
        if marker == JPEG_APP1_MARKER {
            if let Some(body) = payload.strip_prefix(XMP_APP1_HEADER) {
                let clean = trim_trailing_nuls(body);
                if !clean.is_empty() {
                    std_packets.push(clean);
                }
            } else if let Some(ext_body) = payload.strip_prefix(XMP_EXT_APP1_HEADER)
                && ext_body.len() >= EXTENDED_XMP_HEADER_FIELDS_LEN
                && let Some(guid) = parse_guid_32_upper(&ext_body[..EXTENDED_XMP_GUID_LEN])
            {
                let total_len =
                    u32::from_be_bytes([ext_body[32], ext_body[33], ext_body[34], ext_body[35]])
                        as usize;
                let chunk_off =
                    u32::from_be_bytes([ext_body[36], ext_body[37], ext_body[38], ext_body[39]])
                        as usize;
                let data = &ext_body[EXTENDED_XMP_HEADER_FIELDS_LEN..];
                if total_len > 0
                    && total_len <= MAX_EXTENDED_XMP_TOTAL_BYTES
                    && chunk_off
                        .checked_add(data.len())
                        .is_some_and(|end| end <= total_len)
                {
                    let entry = ext_chunks.entry(guid).or_default();
                    if entry.len() < MAX_EXTENDED_XMP_CHUNKS_PER_GUID {
                        entry.push(ExtendedXmpChunk {
                            total_len,
                            offset: chunk_off,
                            data,
                        });
                    }
                }
            }
        }
        off = next;
    }

    std_packets
        .into_iter()
        .map(|std_bytes| {
            if let Ok(std_str) = core::str::from_utf8(std_bytes)
                && let Some(guid) = extract_has_extended_xmp_guid(std_str)
                && let Some(chunks) = ext_chunks.get(&guid)
                && let Some(ext_bytes) = reassemble_extended_xmp_chunks(chunks)
            {
                return merge_standard_and_extended_xmp(std_bytes, &ext_bytes);
            }
            std_bytes.to_vec()
        })
        .collect()
}
