//! Lossless, pixel-preserving **location-only** scrubber across JPEG (including `ExtendedXMP`
//! and Ultra HDR `MPF` gain maps), `WebP`, `PNG`, `JPEG XL`, and Classic `TIFF`/`DNG`.
//!
//! Removes `GPSInfoIFD` (`0x8825`) from EXIF/TIFF and strips `filmic:GpsIso6709`, `exif:GPS*`,
//! `photoshop:City`/`State`/`Country`, and `Iptc4xmpCore`/`Iptc4xmpExt` location properties from
//! XMP while keeping camera EXIF (`Make`, `Model`, `LensModel`, `ExposureTime`, `FNumber`, `ISO`,
//! `DateTimeOriginal`, `DigitalZoomRatio`, `PixelX/YDimension`, `Orientation`), ICC profiles, HDR
//! gain maps, pixel bitstreams, and `filmic:RecipeJson` XMP intact.

use super::{
    EXIF_APP1_HEADER, collect_preserved_jpeg_ranges, parser::trim_trailing_nuls,
    wrap_jpeg_app1_segment,
};
use crate::{
    capture::error::{CaptureError, CaptureErrorKind},
    color_science::filmic_hdr::{jpeg_has_iso21496_gain_map, recompute_mpf_offsets_in_place},
    constants::{JPEG_SOI_MARKER, TIFF_BE_HEADER, TIFF_LE_HEADER, XMP_ATTR_GPS_ISO6709},
};

const EXIF_GPS_ATTR_PREFIX_LOWER: &str = "exif:gps";
const LOCATION_XMP_EXACT_NAMES: &[&str] = &[
    XMP_ATTR_GPS_ISO6709,
    "photoshop:City",
    "photoshop:State",
    "photoshop:Country",
    "Iptc4xmpCore:Location",
    "Iptc4xmpCore:CountryCode",
    "Iptc4xmpExt:LocationShown",
    "Iptc4xmpExt:LocationCreated",
];

fn is_location_xmp_property(name: &str) -> bool {
    if LOCATION_XMP_EXACT_NAMES.contains(&name) {
        return true;
    }
    name.len() >= EXIF_GPS_ATTR_PREFIX_LOWER.len()
        && name[..EXIF_GPS_ATTR_PREFIX_LOWER.len()].eq_ignore_ascii_case(EXIF_GPS_ATTR_PREFIX_LOWER)
}

fn find_tag_close(bytes: &[u8], start: usize) -> Option<usize> {
    let mut pos = start;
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
            return Some(pos);
        }
        pos += 1;
    }
    None
}

fn skip_matching_close_tag(xml: &str, start: usize, tag_name: &str) -> usize {
    let open_prefix = format!("<{tag_name}");
    let close_tag = format!("</{tag_name}>");
    let bytes = xml.as_bytes();
    let mut depth = 1_usize;
    let mut pos = start;
    while pos < bytes.len() && depth > 0 {
        let Some(rel_lt) = xml.get(pos..).and_then(|s| s.find('<')) else {
            return xml.len();
        };
        let lt = pos + rel_lt;
        if xml[lt..].starts_with(&close_tag) {
            depth -= 1;
            pos = lt + close_tag.len();
            continue;
        }
        if xml[lt..].starts_with(&open_prefix) {
            let after_name = lt + open_prefix.len();
            if bytes
                .get(after_name)
                .is_some_and(|&b| b.is_ascii_whitespace() || b == b'>' || b == b'/')
            {
                if let Some(gt) = find_tag_close(bytes, after_name) {
                    if gt == 0 || bytes[gt - 1] != b'/' {
                        depth += 1;
                    }
                    pos = gt + 1;
                    continue;
                }
                return xml.len();
            }
        }
        pos = lt + 1;
    }
    pos
}

fn filter_opening_tag_attributes(tag_body: &str, out: &mut String) {
    let bytes = tag_body.as_bytes();
    let mut pos = 0_usize;
    while pos < bytes.len() {
        let ws_start = pos;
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
        let name = &tag_body[name_start..pos];
        let after_name = pos;
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if bytes.get(pos) != Some(&b'=') {
            out.push_str(&tag_body[ws_start..after_name]);
            pos = after_name;
            continue;
        }
        pos += 1;
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        let Some(&quote) = bytes.get(pos).filter(|&&b| b == b'"' || b == b'\'') else {
            out.push_str(&tag_body[ws_start..pos]);
            continue;
        };
        pos += 1;
        while pos < bytes.len() && bytes[pos] != quote {
            pos += 1;
        }
        if pos < bytes.len() {
            pos += 1;
        }
        if !is_location_xmp_property(name) {
            out.push_str(&tag_body[ws_start..pos]);
        }
    }
}

/// Structurally strips location-bearing XMP attributes and elements (`filmic:GpsIso6709`,
/// `exif:GPS*`, `photoshop:City`/`State`/`Country`, and `Iptc4xmpCore`/`Iptc4xmpExt` location
/// tags) while keeping `filmic:RecipeJson`, `filmic:UserCaption`, `filmic:CustomLut*`, HDR
/// `Container:Directory` / `hdrgm:*`, and all other XMP data intact.
#[must_use]
pub fn strip_xmp_location_metadata(xmp: &str) -> String {
    let bytes = xmp.as_bytes();
    let mut out = String::with_capacity(xmp.len());
    let mut pos = 0_usize;
    while pos < bytes.len() {
        let Some(rel_lt) = xmp.get(pos..).and_then(|s| s.find('<')) else {
            out.push_str(&xmp[pos..]);
            break;
        };
        let lt = pos + rel_lt;
        out.push_str(&xmp[pos..lt]);
        let rest = &xmp[lt..];
        if rest.starts_with("<!--") {
            let end = rest.find("-->").map_or(bytes.len(), |i| lt + i + 3);
            out.push_str(&xmp[lt..end]);
            pos = end;
            continue;
        }
        if rest.starts_with("<![CDATA[") {
            let end = rest.find("]]>").map_or(bytes.len(), |i| lt + i + 3);
            out.push_str(&xmp[lt..end]);
            pos = end;
            continue;
        }
        if rest.starts_with("<?") {
            let end = rest.find("?>").map_or(bytes.len(), |i| lt + i + 2);
            out.push_str(&xmp[lt..end]);
            pos = end;
            continue;
        }
        if rest.starts_with("</") || rest.starts_with("<!") {
            let end = find_tag_close(bytes, lt + 2).map_or(bytes.len(), |gt| gt + 1);
            out.push_str(&xmp[lt..end]);
            pos = end;
            continue;
        }
        let name_start = lt + 1;
        let mut name_end = name_start;
        while name_end < bytes.len()
            && !bytes[name_end].is_ascii_whitespace()
            && bytes[name_end] != b'>'
            && bytes[name_end] != b'/'
        {
            name_end += 1;
        }
        let Some(gt) = find_tag_close(bytes, name_end) else {
            out.push_str(&xmp[lt..]);
            break;
        };
        let tag_name = &xmp[name_start..name_end];
        let self_closing = gt > name_end && bytes[gt - 1] == b'/';
        if is_location_xmp_property(tag_name) {
            pos = if self_closing {
                gt + 1
            } else {
                skip_matching_close_tag(xmp, gt + 1, tag_name)
            };
            continue;
        }
        let attrs_end = if self_closing { gt - 1 } else { gt };
        out.push('<');
        out.push_str(tag_name);
        filter_opening_tag_attributes(&xmp[name_end..attrs_end], &mut out);
        if self_closing {
            out.push_str("/>");
        } else {
            out.push('>');
        }
        pos = gt + 1;
    }
    out
}

fn scrub_optional_xmp_bytes(raw_xmp: Option<&[u8]>) -> Result<Vec<u8>, CaptureError> {
    let Some(xmp) = raw_xmp.map(trim_trailing_nuls).filter(|b| !b.is_empty()) else {
        return Ok(Vec::new());
    };
    let text = core::str::from_utf8(xmp).map_err(|err| {
        CaptureError::new(
            CaptureErrorKind::Decode,
            format!("embedded XMP packet is not valid UTF-8: {err}"),
        )
    })?;
    Ok(strip_xmp_location_metadata(text).into_bytes())
}

fn strip_jpeg_location_bytes(jpeg_bytes: &[u8]) -> Result<Vec<u8>, CaptureError> {
    let _primary_end = img_meta::try_find_jpeg_primary_end(jpeg_bytes)
        .map_err(|err| CaptureError::new(CaptureErrorKind::Decode, err.to_string()))?;
    let exif_seg = match img_codecs::extract_jpeg_exif_tiff(jpeg_bytes) {
        Some(raw_exif) => {
            let clean_exif = img_meta::scrub_tiff_gps_only(&raw_exif)
                .map_err(|err| CaptureError::new(CaptureErrorKind::Decode, err.to_string()))?;
            wrap_jpeg_app1_segment(EXIF_APP1_HEADER, &clean_exif, "EXIF")?
        }
        None => Vec::new(),
    };
    let xmp_packets = img_codecs::extract_jpeg_xmp_packets_with_extended(jpeg_bytes);
    let mut xmp_segs = Vec::new();
    for packet in &xmp_packets {
        let cleaned = scrub_optional_xmp_bytes(Some(packet.as_slice()))?;
        if !cleaned.is_empty() {
            let segs = img_codecs::build_jpeg_xmp_app1_segments(&cleaned)
                .map_err(|err| CaptureError::new(CaptureErrorKind::Encode, err.to_string()))?;
            xmp_segs.extend_from_slice(&segs);
        }
    }
    let has_gain_map = jpeg_has_iso21496_gain_map(jpeg_bytes);
    let (ranges, preserved_len) = collect_preserved_jpeg_ranges(jpeg_bytes);
    let mut out =
        Vec::with_capacity(JPEG_SOI_MARKER.len() + exif_seg.len() + xmp_segs.len() + preserved_len);
    out.extend_from_slice(&JPEG_SOI_MARKER);
    out.extend_from_slice(&exif_seg);
    out.extend_from_slice(&xmp_segs);
    for range in ranges {
        out.extend_from_slice(&jpeg_bytes[range]);
    }
    if has_gain_map && !recompute_mpf_offsets_in_place(&mut out) {
        return Err(CaptureError::new(
            CaptureErrorKind::Encode,
            "failed recomputing JPEG APP2 MPF gain-map offsets after GPS scrub",
        ));
    }
    Ok(out)
}

fn strip_webp_location_bytes(webp_bytes: &[u8]) -> Result<Vec<u8>, CaptureError> {
    let clean_exif = match img_codecs::extract_webp_exif_tiff(webp_bytes) {
        Some(raw_exif) => img_meta::scrub_tiff_gps_only(&raw_exif)
            .map_err(|err| CaptureError::new(CaptureErrorKind::Decode, err.to_string()))?,
        None => Vec::new(),
    };
    let clean_xmp =
        scrub_optional_xmp_bytes(img_codecs::extract_webp_xmp_packet(webp_bytes).as_deref())?;
    img_codecs::replace_webp_exif_and_xmp(webp_bytes, &clean_exif, &clean_xmp)
        .map_err(|err| CaptureError::new(CaptureErrorKind::Encode, err.to_string()))
}

fn strip_png_location_bytes(png_bytes: &[u8]) -> Result<Vec<u8>, CaptureError> {
    let clean_exif = match img_meta::extract_container_exif_tiff(png_bytes) {
        Some(raw_exif) => img_meta::scrub_tiff_gps_only(raw_exif.as_ref())
            .map_err(|err| CaptureError::new(CaptureErrorKind::Decode, err.to_string()))?,
        None => Vec::new(),
    };
    let clean_xmp =
        scrub_optional_xmp_bytes(img_codecs::extract_png_xmp_packet(png_bytes).as_deref())?;
    img_codecs::replace_png_exif_and_xmp(png_bytes, &clean_exif, &clean_xmp)
        .map_err(|err| CaptureError::new(CaptureErrorKind::Encode, err.to_string()))
}

fn strip_jxl_location_bytes(jxl_bytes: &[u8]) -> Result<Vec<u8>, CaptureError> {
    if !img_codecs::is_jxl_container(jxl_bytes) {
        if jxl_bytes.len() < 4 {
            return Err(CaptureError::new(
                CaptureErrorKind::Decode,
                "truncated bare JPEG XL codestream",
            ));
        }
        return Ok(jxl_bytes.to_vec());
    }
    let clean_exif = match img_codecs::extract_jxl_exif_tiff(jxl_bytes) {
        Some(raw_exif) => img_meta::scrub_tiff_gps_only(&raw_exif)
            .map_err(|err| CaptureError::new(CaptureErrorKind::Decode, err.to_string()))?,
        None => Vec::new(),
    };
    let raw_packets = img_codecs::extract_jxl_xmp_packets(jxl_bytes);
    let primary_xmp = raw_packets
        .iter()
        .find(|p| {
            p.windows(b"filmic:RecipeJson".len())
                .any(|w| w == b"filmic:RecipeJson")
        })
        .or_else(|| raw_packets.first());
    let clean_xmp = scrub_optional_xmp_bytes(primary_xmp.map(Vec::as_slice))?;
    img_codecs::replace_jxl_exif_and_xmp(jxl_bytes, &clean_exif, &clean_xmp)
        .map_err(|err| CaptureError::new(CaptureErrorKind::Encode, err.to_string()))
}

fn strip_tiff_dng_location_bytes(tiff_bytes: &[u8]) -> Result<Vec<u8>, CaptureError> {
    let mut xmp_err: Option<CaptureError> = None;
    let scrubbed = img_meta::scrub_tiff_gps_and_rewrite_xmp(tiff_bytes, |raw_xmp| {
        let trimmed = trim_trailing_nuls(raw_xmp);
        if trimmed.is_empty() {
            return None;
        }
        match core::str::from_utf8(trimmed) {
            Ok(text) => {
                let cleaned = strip_xmp_location_metadata(text);
                (cleaned.as_bytes() != trimmed).then(|| cleaned.into_bytes())
            }
            Err(err) => {
                xmp_err = Some(CaptureError::new(
                    CaptureErrorKind::Decode,
                    format!("TIFF/DNG XMP packet is not valid UTF-8: {err}"),
                ));
                None
            }
        }
    })
    .map_err(|err| CaptureError::new(CaptureErrorKind::Decode, err.to_string()))?;
    if let Some(err) = xmp_err {
        return Err(err);
    }
    Ok(scrubbed)
}

/// Losslessly strips ONLY location metadata (`GPSInfoIFD` `0x8825`, `filmic:GpsIso6709`,
/// `exif:GPS*`, `photoshop:City`/`State`/`Country`, `Iptc4xmpCore`/`Iptc4xmpExt` location) from
/// a JPEG (including `ExtendedXMP` & Ultra HDR gain maps), `WebP`, `PNG`, `JPEG XL`, or Classic
/// `TIFF`/`DNG` buffer while preserving camera EXIF, ICC profiles, HDR gain maps, pixels, and
/// `filmic:RecipeJson` XMP.
///
/// # Errors
///
/// Returns [`CaptureError`] on empty, malformed, `BigTIFF`, or unsupported containers.
pub fn strip_photo_location_bytes(photo_bytes: &[u8]) -> Result<Vec<u8>, CaptureError> {
    if photo_bytes.is_empty() {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            "cannot strip location from empty photo buffer",
        ));
    }
    if photo_bytes.starts_with(&JPEG_SOI_MARKER) {
        return strip_jpeg_location_bytes(photo_bytes);
    }
    if super::webp::is_webp(photo_bytes) {
        return strip_webp_location_bytes(photo_bytes);
    }
    if img_codecs::is_png(photo_bytes) {
        return strip_png_location_bytes(photo_bytes);
    }
    if crate::pipeline::jxl::is_jxl(photo_bytes) {
        return strip_jxl_location_bytes(photo_bytes);
    }
    if photo_bytes.starts_with(TIFF_LE_HEADER) || photo_bytes.starts_with(TIFF_BE_HEADER) {
        return strip_tiff_dng_location_bytes(photo_bytes);
    }
    Err(CaptureError::new(
        CaptureErrorKind::UnsupportedFormat,
        "photo buffer is not a supported JPEG, WebP, PNG, JPEG XL, or Classic TIFF/DNG container",
    ))
}
