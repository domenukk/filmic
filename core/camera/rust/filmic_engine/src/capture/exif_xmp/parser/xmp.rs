//! Adobe XMP packet scanning, single-pass XML entity unescaping, and `FilmRecipe`/GPS extraction.

use std::{borrow::Cow, path::Path};

use serde::{Deserialize, Serialize};

use super::{extract_tiff_ifd0_xmp_slice, trim_trailing_nuls};
use crate::{
    capture::{
        error::{CaptureError, CaptureErrorKind},
        exif_xmp::webp::extract_webp_xmp_packet,
        gps::GpsCoordinates,
    },
    constants::{
        JPEG_SOI_MARKER, TIFF_BE_HEADER, TIFF_LE_HEADER, XMP_ATTR_AWB_SHIFT_KELVIN,
        XMP_ATTR_AWB_SHIFT_TINT, XMP_ATTR_CUSTOM_LUT_BLAKE3, XMP_ATTR_CUSTOM_LUT_TITLE,
        XMP_ATTR_DEFAULT_EXPOSURE_EV, XMP_ATTR_FORMAT_VERSION, XMP_ATTR_GPS_ISO6709,
        XMP_ATTR_RECIPE_JSON, XMP_ATTR_USER_CAPTION,
    },
    recipe::{FILMIC_FORMAT_VERSION, FilmRecipe, sanitize_recipe},
};

/// Pre-match byte count to search around XMP GPS attribute markers.
const XMP_SEARCH_WINDOW_PRE_BYTES: usize = 64;

/// Post-match byte count to search around XMP GPS attribute markers.
const XMP_SEARCH_WINDOW_POST_BYTES: usize = 128;

/// Maximum pre-match byte window (`<= 4096`) when locating `<x:xmpmeta` / `<?xpacket` before `filmic:RecipeJson`.
const XMP_FALLBACK_MAX_PRE_BYTES: usize = 4_096;

/// Maximum post-match byte window (`<= 65536`) when locating `</x:xmpmeta>` / `<?xpacket end` after `filmic:RecipeJson`.
const XMP_FALLBACK_MAX_POST_BYTES: usize = 65_536;

/// Maximum head/tail byte window (`64 KiB`) scanned when searching for embedded/trailing XMP packets.
const XMP_BOUNDED_EDGE_SCAN_BYTES: usize = 65_536;

/// Maximum character length of a supported XML entity body between `&` and `;`.
const MAX_XML_ENTITY_BODY_BYTES: usize = 12;

/// Decimal radix for `&#dec;` numeric character references.
const DEC_ENTITY_RADIX: u32 = 10;

/// Hexadecimal radix for `&#xhex;` / `&#Xhex;` numeric character references.
const HEX_ENTITY_RADIX: u32 = 16;

fn parse_numeric_entity_code(entity_body: &str) -> Option<u32> {
    let num_str = entity_body.strip_prefix('#')?;
    if let Some(hex_str) = num_str
        .strip_prefix('x')
        .or_else(|| num_str.strip_prefix('X'))
    {
        match u32::from_str_radix(hex_str, HEX_ENTITY_RADIX) {
            Ok(code) => Some(code),
            Err(err) => {
                log::debug!("skipping invalid hex XML numeric entity '&#x{hex_str};': {err}");
                None
            }
        }
    } else {
        match u32::from_str_radix(num_str, DEC_ENTITY_RADIX) {
            Ok(code) => Some(code),
            Err(err) => {
                log::debug!("skipping invalid decimal XML numeric entity '&#{num_str};': {err}");
                None
            }
        }
    }
}

fn decode_xml_entity(entity_body: &str) -> Option<char> {
    match entity_body {
        "quot" => Some('"'),
        "apos" => Some('\''),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "amp" => Some('&'),
        _ => {
            let code = parse_numeric_entity_code(entity_body)?;
            char::from_u32(code).filter(|&c| c != '\0')
        }
    }
}

fn xml_unescape(input: &str) -> Cow<'_, str> {
    let Some(first_amp) = input.find('&') else {
        return Cow::Borrowed(input);
    };
    let mut out = String::with_capacity(input.len());
    out.push_str(&input[..first_amp]);
    let mut rest = &input[first_amp..];
    while !rest.is_empty() {
        let Some(amp_pos) = rest.find('&') else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..amp_pos]);
        let after_amp = &rest[amp_pos + 1..];
        let search_len = after_amp.len().min(MAX_XML_ENTITY_BODY_BYTES + 1);
        if let Some(semi_pos) = after_amp.as_bytes()[..search_len]
            .iter()
            .position(|&b| b == b';')
            && let Some(entity_body) = after_amp.get(..semi_pos)
        {
            if let Some(decoded) = decode_xml_entity(entity_body) {
                out.push(decoded);
                rest = &after_amp[semi_pos + 1..];
                continue;
            }
            if parse_numeric_entity_code(entity_body) == Some(0) {
                rest = &after_amp[semi_pos + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after_amp;
    }
    Cow::Owned(out)
}

fn extract_attribute_value<'a>(xml: &'a str, attr_name: &str) -> Option<&'a str> {
    for quote in ['"', '\''] {
        let key = format!("{attr_name}={quote}");
        let mut search_from = 0_usize;
        while let Some(rel_pos) = xml.get(search_from..)?.find(&key) {
            let match_pos = search_from + rel_pos;
            let valid_boundary = match_pos == 0
                || matches!(
                    xml.as_bytes()[match_pos - 1],
                    b if b.is_ascii_whitespace() || b == b'<'
                );
            let value_start = match_pos + key.len();
            if valid_boundary {
                let rest = xml.get(value_start..)?;
                let end = rest.find(quote)?;
                return Some(&rest[..end]);
            }
            search_from = value_start;
        }
    }
    None
}

fn find_opening_tag_body_offset(after_name: &str) -> Option<usize> {
    let bytes = after_name.as_bytes();
    let &first = bytes.first()?;
    if first == b'>' {
        return Some(1);
    }
    if !first.is_ascii_whitespace() {
        return None;
    }
    let mut in_quote: Option<u8> = None;
    for (idx, &b) in bytes.iter().enumerate() {
        if let Some(q) = in_quote {
            if b == q {
                in_quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            in_quote = Some(b);
        } else if b == b'>' {
            if idx > 0 && bytes[idx - 1] == b'/' {
                return None;
            }
            return Some(idx + 1);
        }
    }
    None
}

fn extract_element_value<'a>(xml: &'a str, tag_name: &str) -> Option<&'a str> {
    let open_prefix = format!("<{tag_name}");
    let close = format!("</{tag_name}>");
    let mut search_from = 0_usize;
    while let Some(rel_pos) = xml.get(search_from..)?.find(&open_prefix) {
        let after_name_pos = search_from + rel_pos + open_prefix.len();
        let after_name = xml.get(after_name_pos..)?;
        if let Some(body_rel_offset) = find_opening_tag_body_offset(after_name) {
            let body_rest = after_name.get(body_rel_offset..)?;
            let end = body_rest.find(&close)?;
            return Some(&body_rest[..end]);
        }
        search_from = after_name_pos;
    }
    None
}

fn extract_f32_xmp_field(xmp_xml: &str, attr_or_tag: &str) -> Option<f32> {
    let raw = extract_attribute_value(xmp_xml, attr_or_tag)
        .or_else(|| extract_element_value(xmp_xml, attr_or_tag))?;
    let unescaped = xml_unescape(raw);
    let trimmed = unescaped.trim();
    match trimmed.parse::<f32>() {
        Ok(val) if val.is_finite() => Some(val),
        Ok(non_finite) => {
            log::debug!("skipping non-finite XMP float field '{attr_or_tag}'='{non_finite}'");
            None
        }
        Err(err) => {
            log::debug!("skipping invalid XMP float field '{attr_or_tag}'='{trimmed}': {err}");
            None
        }
    }
}

fn apply_xmp_offset_fallbacks(parsed: &mut FilmRecipe, xmp_xml: &str, json: &str) {
    if (parsed.default_exposure_ev.abs() <= f32::EPSILON
        || !json.contains("\"default_exposure_ev\""))
        && let Some(ev) = extract_f32_xmp_field(xmp_xml, XMP_ATTR_DEFAULT_EXPOSURE_EV)
    {
        parsed.default_exposure_ev = ev;
    }
    if (parsed.awb_shift_kelvin.abs() <= f32::EPSILON || !json.contains("\"awb_shift_kelvin\""))
        && let Some(shift_k) = extract_f32_xmp_field(xmp_xml, XMP_ATTR_AWB_SHIFT_KELVIN)
    {
        parsed.awb_shift_kelvin = shift_k;
    }
    if (parsed.awb_shift_tint.abs() <= f32::EPSILON || !json.contains("\"awb_shift_tint\""))
        && let Some(shift_t) = extract_f32_xmp_field(xmp_xml, XMP_ATTR_AWB_SHIFT_TINT)
    {
        parsed.awb_shift_tint = shift_t;
    }
}

fn parse_recipe_from_xmp_str(xmp_xml: &str) -> Result<FilmRecipe, CaptureError> {
    if let Some(version) = extract_attribute_value(xmp_xml, XMP_ATTR_FORMAT_VERSION)
        && version != FILMIC_FORMAT_VERSION
    {
        return Err(CaptureError::new(
            CaptureErrorKind::Decode,
            format!("unsupported Filmic XMP recipe format version '{version}'"),
        ));
    }

    let raw_recipe_escaped = extract_attribute_value(xmp_xml, XMP_ATTR_RECIPE_JSON)
        .or_else(|| extract_element_value(xmp_xml, XMP_ATTR_RECIPE_JSON))
        .ok_or_else(|| {
            CaptureError::new(
                CaptureErrorKind::Decode,
                "XMP packet does not contain a filmic:RecipeJson attribute or element",
            )
        })?;
    let json = xml_unescape(raw_recipe_escaped);
    let mut parsed = FilmRecipe::from_json(&json).map_err(|err| {
        CaptureError::new(
            CaptureErrorKind::Decode,
            format!("invalid filmic:RecipeJson in XMP packet: {err}"),
        )
    })?;
    apply_xmp_offset_fallbacks(&mut parsed, xmp_xml, &json);
    if parsed.name.trim().is_empty()
        && let Some(raw_name) = extract_attribute_value(xmp_xml, "filmic:RecipeName")
            .or_else(|| extract_element_value(xmp_xml, "filmic:RecipeName"))
    {
        let unescaped = xml_unescape(raw_name);
        if !unescaped.trim().is_empty() {
            parsed.name = unescaped.trim().to_string();
        }
    }
    if parsed.description.trim().is_empty()
        && let Some(raw_exp) = extract_attribute_value(xmp_xml, "filmic:Explanation")
            .or_else(|| extract_element_value(xmp_xml, "filmic:Explanation"))
    {
        let unescaped = xml_unescape(raw_exp);
        if !unescaped.trim().is_empty() {
            parsed.description = unescaped.trim().to_string();
        }
    }
    Ok(sanitize_recipe(parsed))
}

fn find_last_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).rposition(|w| w == needle)
}

fn find_first_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn find_subslice_in_bounded_edges(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    if haystack.len() <= XMP_BOUNDED_EDGE_SCAN_BYTES.saturating_mul(2) {
        return find_first_subslice(haystack, needle);
    }
    let head_end = XMP_BOUNDED_EDGE_SCAN_BYTES
        .saturating_add(needle.len())
        .min(haystack.len());
    if let Some(pos) = find_first_subslice(&haystack[..head_end], needle) {
        return Some(pos);
    }
    let tail_start = haystack
        .len()
        .saturating_sub(XMP_BOUNDED_EDGE_SCAN_BYTES)
        .max(head_end.saturating_sub(needle.len()));
    find_first_subslice(&haystack[tail_start..], needle).map(|rel| tail_start + rel)
}

fn bounded_xmp_packet_window(bytes: &[u8], recipe_attr_pos: usize) -> &[u8] {
    const XPACKET_BEGIN: &[u8] = b"<?xpacket";
    const XMPMETA_OPEN: &[u8] = b"<x:xmpmeta";
    const XPACKET_END: &[u8] = b"<?xpacket end";
    const XPACKET_CLOSE: &[u8] = b"?>";
    const XMPMETA_CLOSE: &[u8] = b"</x:xmpmeta>";

    let min_start = recipe_attr_pos.saturating_sub(XMP_FALLBACK_MAX_PRE_BYTES);
    let pre_slice = &bytes[min_start..recipe_attr_pos];
    let window_start = find_last_subslice(pre_slice, XPACKET_BEGIN)
        .or_else(|| find_last_subslice(pre_slice, XMPMETA_OPEN))
        .map_or(min_start, |rel| min_start + rel);

    let max_end = recipe_attr_pos
        .saturating_add(XMP_FALLBACK_MAX_POST_BYTES)
        .min(bytes.len());
    let post_slice = &bytes[recipe_attr_pos..max_end];
    let window_end = if let Some(rel_end) = find_first_subslice(post_slice, XPACKET_END) {
        let after_marker = &post_slice[rel_end..];
        let close_len = find_first_subslice(after_marker, XPACKET_CLOSE)
            .map_or(XPACKET_END.len(), |c| c + XPACKET_CLOSE.len());
        (recipe_attr_pos + rel_end + close_len).min(max_end)
    } else if let Some(rel_meta) = find_first_subslice(post_slice, XMPMETA_CLOSE) {
        (recipe_attr_pos + rel_meta + XMPMETA_CLOSE.len()).min(max_end)
    } else {
        max_end
    };

    &bytes[window_start..window_end]
}

/// Scans a JPEG or DNG byte buffer for an APP1 XMP segment (`http://ns.adobe.com/xap/1.0/\0`),
/// a TIFF IFD0 `TAG_XMP` (`0x02BC`, LE or BE) packet, or a bounded embedded XMP packet, extracts
/// `filmic:RecipeJson`, validates and sanitizes it via [`FilmRecipe::from_json`] and
/// [`sanitize_recipe`], and returns the [`FilmRecipe`].
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if the buffer is empty, or
/// [`CaptureErrorKind::Decode`] if no valid Filmic XMP recipe packet is present.
pub fn extract_recipe_from_photo_xmp(jpeg_or_dng_bytes: &[u8]) -> Result<FilmRecipe, CaptureError> {
    if jpeg_or_dng_bytes.len() < JPEG_SOI_MARKER.len() {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            "photo buffer is too short to contain EXIF/XMP metadata",
        ));
    }

    // 1. Fast path for JPEG containers: scan APP1 XMP segments (with transparent ExtendedXMP
    //    reassembly when `xmpNote:HasExtendedXMP` is declared), skipping preceding vendor packets.
    let mut fallback_app1_err: Option<CaptureError> = None;
    if jpeg_or_dng_bytes.starts_with(&JPEG_SOI_MARKER) {
        for xmp_bytes in img_codecs::extract_jpeg_xmp_packets_with_extended(jpeg_or_dng_bytes) {
            let clean = trim_trailing_nuls(&xmp_bytes);
            if !clean.is_empty() {
                let xmp_str = String::from_utf8_lossy(clean);
                if xmp_str.contains(XMP_ATTR_RECIPE_JSON) {
                    return parse_recipe_from_xmp_str(&xmp_str);
                }
                if fallback_app1_err.is_none() {
                    fallback_app1_err = parse_recipe_from_xmp_str(&xmp_str).err();
                }
            }
        }
    }

    // 2. WebP (`XMP ` chunk), PNG (`iTXt` XMP), and JPEG XL (all `xml ` / `brob(xml )` boxes).
    if let Some(xmp_packet) = extract_webp_xmp_packet(jpeg_or_dng_bytes)
        .or_else(|| img_codecs::extract_png_xmp_packet(jpeg_or_dng_bytes))
    {
        return parse_recipe_from_xmp_str(&String::from_utf8_lossy(trim_trailing_nuls(
            &xmp_packet,
        )));
    }
    let jxl_packets = crate::pipeline::jxl::extract_jxl_xmp_packets(jpeg_or_dng_bytes);
    if !jxl_packets.is_empty() {
        let mut first_jxl_err: Option<CaptureError> = None;
        for packet in jxl_packets {
            let xmp_str = String::from_utf8_lossy(trim_trailing_nuls(&packet));
            if xmp_str.contains(XMP_ATTR_RECIPE_JSON) {
                return parse_recipe_from_xmp_str(&xmp_str);
            }
            if first_jxl_err.is_none() {
                first_jxl_err = parse_recipe_from_xmp_str(&xmp_str).err();
            }
        }
        if let Some(err) = first_jxl_err {
            return Err(err);
        }
    }

    // 3. Fast path for TIFF/DNG containers: read IFD0 `TAG_XMP` (`0x02BC`, LE & BE) directly in O(1).
    if let Some(xmp_slice) = extract_tiff_ifd0_xmp_slice(jpeg_or_dng_bytes) {
        let xmp_cow = String::from_utf8_lossy(xmp_slice);
        if xmp_cow.contains("filmic:RecipeJson") {
            return parse_recipe_from_xmp_str(&xmp_cow);
        }
    }

    // 4. Bounded fallback for embedded XMP packets (<= 64 KiB head/tail scan + bounded packet window).
    let is_tiff_or_jpeg = jpeg_or_dng_bytes.starts_with(&JPEG_SOI_MARKER)
        || jpeg_or_dng_bytes.starts_with(TIFF_LE_HEADER)
        || jpeg_or_dng_bytes.starts_with(TIFF_BE_HEADER);
    if !is_tiff_or_jpeg {
        return Err(CaptureError::new(
            CaptureErrorKind::UnsupportedFormat,
            "photo buffer is neither a JPEG nor a TIFF/DNG container",
        ));
    }

    let needle = b"filmic:RecipeJson";
    if let Some(pos) = find_subslice_in_bounded_edges(jpeg_or_dng_bytes, needle) {
        let bounded_slice = bounded_xmp_packet_window(jpeg_or_dng_bytes, pos);
        let text = String::from_utf8_lossy(bounded_slice);
        return parse_recipe_from_xmp_str(&text);
    }

    if let Some(err) = fallback_app1_err {
        return Err(err);
    }

    Err(CaptureError::new(
        CaptureErrorKind::Decode,
        "photo does not contain a Filmic XMP recipe packet",
    ))
}

/// Reads a shared Filmic JPEG or DNG file from `path` and extracts its embedded [`FilmRecipe`].
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Io`] if reading `path` fails, or [`CaptureErrorKind::Decode`] if
/// no valid Filmic XMP recipe packet is present.
pub fn import_recipe_from_photo_file(path: &Path) -> Result<FilmRecipe, CaptureError> {
    let bytes = std::fs::read(path).map_err(|err| {
        CaptureError::new(
            CaptureErrorKind::Io,
            format!("reading '{}' failed: {err}", path.display()),
        )
    })?;
    extract_recipe_from_photo_xmp(&bytes)
}

enum GpsAttributeLookup {
    Absent,
    Invalid,
    Parsed(GpsCoordinates),
}

fn is_filmic_xmp_packet(xmp_text: &str) -> bool {
    xmp_text.contains(XMP_ATTR_FORMAT_VERSION) || xmp_text.contains(XMP_ATTR_RECIPE_JSON)
}

fn parse_gps_iso6709_attribute(xmp_text: &str) -> GpsAttributeLookup {
    let Some(raw_val) = extract_attribute_value(xmp_text, XMP_ATTR_GPS_ISO6709)
        .or_else(|| extract_element_value(xmp_text, XMP_ATTR_GPS_ISO6709))
    else {
        return GpsAttributeLookup::Absent;
    };
    let unescaped = xml_unescape(raw_val);
    match GpsCoordinates::from_iso6709(&unescaped) {
        Ok(coords) => GpsAttributeLookup::Parsed(coords),
        Err(err) => {
            log::debug!("skipping invalid XMP GPS ISO 6709 string '{unescaped}': {err}");
            GpsAttributeLookup::Invalid
        }
    }
}

/// Extracts embedded GPS coordinates from the XMP packet of a JPEG, `WebP`, or DNG byte buffer, if
/// present.
#[must_use]
pub fn extract_gps_from_photo_xmp(jpeg_or_dng_bytes: &[u8]) -> Option<GpsCoordinates> {
    // 1. Fast path for JPEG containers: scan APP1 XMP + ExtendedXMP packets before SOS.
    if jpeg_or_dng_bytes.starts_with(&JPEG_SOI_MARKER) {
        let mut found_filmic_xmp = false;
        for xmp_bytes in img_codecs::extract_jpeg_xmp_packets_with_extended(jpeg_or_dng_bytes) {
            let text = String::from_utf8_lossy(trim_trailing_nuls(&xmp_bytes));
            match parse_gps_iso6709_attribute(&text) {
                GpsAttributeLookup::Parsed(coords) => return Some(coords),
                GpsAttributeLookup::Invalid => return None,
                GpsAttributeLookup::Absent => {
                    found_filmic_xmp |= is_filmic_xmp_packet(&text);
                }
            }
        }
        if found_filmic_xmp {
            return None;
        }
    }

    // 2. WebP `XMP ` chunk, PNG `iTXt` XMP, JPEG XL (all `xml ` / `brob(xml )` boxes), then TIFF/DNG IFD0.
    if let Some(container_xmp) = extract_webp_xmp_packet(jpeg_or_dng_bytes)
        .or_else(|| img_codecs::extract_png_xmp_packet(jpeg_or_dng_bytes))
    {
        let text = String::from_utf8_lossy(trim_trailing_nuls(&container_xmp));
        return match parse_gps_iso6709_attribute(&text) {
            GpsAttributeLookup::Parsed(coords) => Some(coords),
            GpsAttributeLookup::Invalid | GpsAttributeLookup::Absent => None,
        };
    }
    let jxl_packets = crate::pipeline::jxl::extract_jxl_xmp_packets(jpeg_or_dng_bytes);
    if !jxl_packets.is_empty() {
        for packet in jxl_packets {
            let text = String::from_utf8_lossy(trim_trailing_nuls(&packet));
            match parse_gps_iso6709_attribute(&text) {
                GpsAttributeLookup::Parsed(coords) => return Some(coords),
                GpsAttributeLookup::Invalid => return None,
                GpsAttributeLookup::Absent => {}
            }
        }
        return None;
    }
    if let Some(xmp_slice) = extract_tiff_ifd0_xmp_slice(jpeg_or_dng_bytes) {
        let text = String::from_utf8_lossy(xmp_slice);
        match parse_gps_iso6709_attribute(&text) {
            GpsAttributeLookup::Parsed(coords) => return Some(coords),
            GpsAttributeLookup::Invalid => return None,
            GpsAttributeLookup::Absent if is_filmic_xmp_packet(&text) => return None,
            GpsAttributeLookup::Absent => {}
        }
    }

    // 3. Bounded fallback (<= 64 KiB head/tail scan + bounded_xmp_packet_window).
    let needle = XMP_ATTR_GPS_ISO6709.as_bytes();
    if let Some(pos) = find_subslice_in_bounded_edges(jpeg_or_dng_bytes, needle) {
        let window_start = pos.saturating_sub(XMP_SEARCH_WINDOW_PRE_BYTES);
        let window_end = pos
            .saturating_add(XMP_SEARCH_WINDOW_POST_BYTES)
            .min(jpeg_or_dng_bytes.len());
        let bounded = bounded_xmp_packet_window(jpeg_or_dng_bytes, pos);
        let slice = if bounded.len() >= window_end.saturating_sub(window_start) {
            bounded
        } else {
            &jpeg_or_dng_bytes[window_start..window_end]
        };
        let text = String::from_utf8_lossy(slice);
        if let GpsAttributeLookup::Parsed(coords) = parse_gps_iso6709_attribute(&text) {
            return Some(coords);
        }
    }
    None
}

fn parse_user_caption_attribute(xmp_text: &str) -> Option<String> {
    let raw_val = extract_attribute_value(xmp_text, XMP_ATTR_USER_CAPTION)
        .or_else(|| extract_element_value(xmp_text, XMP_ATTR_USER_CAPTION))?;
    let unescaped = xml_unescape(raw_val);
    let trimmed = unescaped.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// Extracts the optional user-authored `filmic:UserCaption` from the XMP packet of a JPEG
/// (multi-`APP1`), `WebP` (`XMP ` chunk), or TIFF/DNG (`TAG_XMP` `0x02BC` + bounded edge scan)
/// buffer, unescaping XML character entities.
#[must_use]
pub fn extract_user_caption_from_photo_xmp(photo_bytes: &[u8]) -> Option<String> {
    if photo_bytes.len() < JPEG_SOI_MARKER.len() {
        return None;
    }

    if photo_bytes.starts_with(&JPEG_SOI_MARKER) {
        let mut found_filmic_xmp = false;
        for xmp_bytes in img_codecs::extract_jpeg_xmp_packets_with_extended(photo_bytes) {
            let text = String::from_utf8_lossy(trim_trailing_nuls(&xmp_bytes));
            if let Some(caption) = parse_user_caption_attribute(&text) {
                return Some(caption);
            }
            found_filmic_xmp |= is_filmic_xmp_packet(&text);
        }
        if found_filmic_xmp {
            return None;
        }
    }

    if let Some(container_xmp) = extract_webp_xmp_packet(photo_bytes)
        .or_else(|| img_codecs::extract_png_xmp_packet(photo_bytes))
    {
        let text = String::from_utf8_lossy(trim_trailing_nuls(&container_xmp));
        return parse_user_caption_attribute(&text);
    }
    let jxl_packets = crate::pipeline::jxl::extract_jxl_xmp_packets(photo_bytes);
    if !jxl_packets.is_empty() {
        for packet in jxl_packets {
            let text = String::from_utf8_lossy(trim_trailing_nuls(&packet));
            if let Some(caption) = parse_user_caption_attribute(&text) {
                return Some(caption);
            }
        }
        return None;
    }

    if let Some(xmp_slice) = extract_tiff_ifd0_xmp_slice(photo_bytes) {
        let text = String::from_utf8_lossy(xmp_slice);
        if let Some(caption) = parse_user_caption_attribute(&text) {
            return Some(caption);
        }
        if is_filmic_xmp_packet(&text) {
            return None;
        }
    }

    let is_tiff_or_jpeg = photo_bytes.starts_with(&JPEG_SOI_MARKER)
        || photo_bytes.starts_with(TIFF_LE_HEADER)
        || photo_bytes.starts_with(TIFF_BE_HEADER);
    if !is_tiff_or_jpeg {
        return None;
    }

    let pos = find_subslice_in_bounded_edges(photo_bytes, XMP_ATTR_USER_CAPTION.as_bytes())?;
    let bounded = bounded_xmp_packet_window(photo_bytes, pos);
    parse_user_caption_attribute(&String::from_utf8_lossy(bounded))
}

/// Typed custom `.cube` 3D LUT identity extracted from a photo's Adobe XMP packet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomLutXmpIdentity {
    /// Optional human-readable `.cube` `TITLE` (`filmic:CustomLutTitle`).
    pub title: Option<String>,
    /// Hex-encoded BLAKE3 digest of the custom 3D LUT lattice (`filmic:CustomLutBlake3`).
    pub blake3_hex: String,
}

fn parse_custom_lut_identity_attributes(xmp_text: &str) -> Option<CustomLutXmpIdentity> {
    let raw_hash = extract_attribute_value(xmp_text, XMP_ATTR_CUSTOM_LUT_BLAKE3)
        .or_else(|| extract_element_value(xmp_text, XMP_ATTR_CUSTOM_LUT_BLAKE3))?;
    let hash_unescaped = xml_unescape(raw_hash);
    let blake3_hex = hash_unescaped.trim();
    if blake3_hex.is_empty() {
        return None;
    }
    let title = extract_attribute_value(xmp_text, XMP_ATTR_CUSTOM_LUT_TITLE)
        .or_else(|| extract_element_value(xmp_text, XMP_ATTR_CUSTOM_LUT_TITLE))
        .map(xml_unescape)
        .and_then(|s| {
            let trimmed = s.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        });
    Some(CustomLutXmpIdentity {
        title,
        blake3_hex: blake3_hex.to_owned(),
    })
}

/// Extracts [`CustomLutXmpIdentity`] (`filmic:CustomLutTitle` + `filmic:CustomLutBlake3`) from
/// the XMP packet of a JPEG (including `ExtendedXMP`), `WebP`, `PNG`, `JPEG XL`, or `TIFF`/`DNG`
/// buffer, if an active custom `.cube` LUT was recorded.
#[must_use]
pub fn extract_custom_lut_identity_from_photo_xmp(
    photo_bytes: &[u8],
) -> Option<CustomLutXmpIdentity> {
    if photo_bytes.len() < JPEG_SOI_MARKER.len() {
        return None;
    }
    if photo_bytes.starts_with(&JPEG_SOI_MARKER) {
        let mut found_filmic_xmp = false;
        for xmp_bytes in img_codecs::extract_jpeg_xmp_packets_with_extended(photo_bytes) {
            let text = String::from_utf8_lossy(trim_trailing_nuls(&xmp_bytes));
            if let Some(identity) = parse_custom_lut_identity_attributes(&text) {
                return Some(identity);
            }
            found_filmic_xmp |= is_filmic_xmp_packet(&text);
        }
        if found_filmic_xmp {
            return None;
        }
    }
    if let Some(container_xmp) = extract_webp_xmp_packet(photo_bytes)
        .or_else(|| img_codecs::extract_png_xmp_packet(photo_bytes))
    {
        let text = String::from_utf8_lossy(trim_trailing_nuls(&container_xmp));
        return parse_custom_lut_identity_attributes(&text);
    }
    let jxl_packets = crate::pipeline::jxl::extract_jxl_xmp_packets(photo_bytes);
    if !jxl_packets.is_empty() {
        for packet in jxl_packets {
            let text = String::from_utf8_lossy(trim_trailing_nuls(&packet));
            if let Some(identity) = parse_custom_lut_identity_attributes(&text) {
                return Some(identity);
            }
        }
        return None;
    }
    if let Some(xmp_slice) = extract_tiff_ifd0_xmp_slice(photo_bytes) {
        let text = String::from_utf8_lossy(xmp_slice);
        if let Some(identity) = parse_custom_lut_identity_attributes(&text) {
            return Some(identity);
        }
        if is_filmic_xmp_packet(&text) {
            return None;
        }
    }
    let is_tiff_or_jpeg = photo_bytes.starts_with(&JPEG_SOI_MARKER)
        || photo_bytes.starts_with(TIFF_LE_HEADER)
        || photo_bytes.starts_with(TIFF_BE_HEADER);
    if !is_tiff_or_jpeg {
        return None;
    }
    let pos = find_subslice_in_bounded_edges(photo_bytes, XMP_ATTR_CUSTOM_LUT_BLAKE3.as_bytes())?;
    let bounded = bounded_xmp_packet_window(photo_bytes, pos);
    parse_custom_lut_identity_attributes(&String::from_utf8_lossy(bounded))
}
