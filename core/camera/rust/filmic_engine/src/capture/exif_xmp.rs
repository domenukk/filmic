//! Standards-compliant JPEG APP1 EXIF (`Exif\0\0`) and APP1 XMP (`http://ns.adobe.com/xap/1.0/\0`)
//! recipe embedding and extraction (`S6`).
//!
//! Embeds camera acquisition metadata (`Make`, `Model`, `Orientation = 1`, `ExposureTime`,
//! `ISOSpeedRatings`, `FocalLength`, `FocalLengthIn35mmFilm`, `LensModel`) alongside the full
//! `.filmic` [`FilmRecipe`] in an Adobe XMP packet right after the JPEG SOI (`0xFFD8`) marker,
//! and extracts/validates the recipe from shared Filmic JPEG or DNG files.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::error::{CaptureError, CaptureErrorKind};
use crate::{
    constants::{JPEG_SOI_MARKER, MIN_TIFF_HEADER_BYTES, TIFF_BE_HEADER, TIFF_LE_HEADER},
    presets::FilmStockId,
    recipe::{FILMIC_FORMAT_VERSION, FilmRecipe, sanitize_recipe},
};

/// JPEG APP1 marker (`0xFF, 0xE1`) used for both EXIF and XMP metadata segments.
pub const JPEG_APP1_MARKER: [u8; 2] = [0xFF, 0xE1];

/// JPEG Start-Of-Scan marker (`0xFF, 0xDA`).
const JPEG_SOS_MARKER: u8 = 0xDA;

/// JPEG End-Of-Image marker (`0xFF, 0xD9`).
const JPEG_EOI_MARKER: u8 = 0xD9;

/// Standard 6-byte APP1 EXIF header (`"Exif\0\0"`).
pub const EXIF_APP1_HEADER: &[u8; 6] = b"Exif\0\0";

/// Standard 29-byte APP1 XMP namespace header (`"http://ns.adobe.com/xap/1.0/\0"`).
pub const XMP_APP1_HEADER: &[u8; 29] = b"http://ns.adobe.com/xap/1.0/\0";

/// TIFF IFD0 tag for camera manufacturer (`Make = 0x010F`).
pub const TAG_MAKE: u16 = 0x010F;
/// TIFF IFD0 tag for camera model (`Model = 0x0110`).
pub const TAG_MODEL: u16 = 0x0110;
/// TIFF IFD0 tag for image orientation (`Orientation = 0x0112`).
pub const TAG_ORIENTATION: u16 = 0x0112;
/// TIFF IFD0 tag pointing to the Exif `SubIFD` (`ExifIFDPointer = 0x8769`).
pub const TAG_EXIF_IFD_POINTER: u16 = 0x8769;

/// Exif `SubIFD` tag for exposure time in seconds (`ExposureTime = 0x829A`).
pub const TAG_EXPOSURE_TIME: u16 = 0x829A;
/// Exif `SubIFD` tag for ISO speed rating (`ISOSpeedRatings = 0x8827`).
pub const TAG_ISO_SPEED_RATINGS: u16 = 0x8827;
/// Exif `SubIFD` tag for physical lens focal length in mm (`FocalLength = 0x920A`).
pub const TAG_FOCAL_LENGTH: u16 = 0x920A;
/// Exif `SubIFD` tag for 35mm equivalent focal length (`FocalLengthIn35mmFilm = 0xA405`).
pub const TAG_FOCAL_LENGTH_35MM: u16 = 0xA405;
/// Exif `SubIFD` tag for lens model name (`LensModel = 0xA434`).
pub const TAG_LENS_MODEL: u16 = 0xA434;

/// Default upright EXIF orientation (`TopLeft = 1`) for developed JPEGs (`S4`).
pub const DEFAULT_DEVELOPED_ORIENTATION: u16 = 1;

const TIFF_TYPE_ASCII: u16 = 2;
const TIFF_TYPE_SHORT: u16 = 3;
const TIFF_TYPE_LONG: u16 = 4;
const TIFF_TYPE_RATIONAL: u16 = 5;

const IFD_ENTRY_BYTES: usize = 12;
const IFD_COUNT_BYTES: usize = 2;
const IFD_NEXT_OFFSET_BYTES: usize = 4;
const INLINE_VALUE_LIMIT: usize = 4;
const RATIONAL_BYTES: usize = 8;
const FOCAL_LENGTH_DENOMINATOR: u32 = 1000;
const NANOS_PER_SECOND: u64 = 1_000_000_000;
const DEFAULT_EXPOSURE_NUM: u32 = 1;
const DEFAULT_EXPOSURE_DEN: u32 = 60;
const DEFAULT_ISO_SPEED: u16 = 400;
const DEFAULT_FOCAL_MM: f32 = 6.8;
const DEFAULT_FOCAL_35MM: u16 = 24;

/// Camera acquisition EXIF metadata embedded into developed Filmic JPEGs (`S6`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhotoExifMetadata {
    /// Camera manufacturer (`0x010F`).
    pub make: String,
    /// Camera model (`0x0110`).
    pub model: String,
    /// Exposure time numerator in seconds (`0x829A`).
    pub exposure_time_num: u32,
    /// Exposure time denominator in seconds (`0x829A`).
    pub exposure_time_den: u32,
    /// ISO sensitivity (`0x8827`).
    pub iso_speed: u16,
    /// Physical focal length in millimeters (`0x920A`).
    pub focal_length_mm: f32,
    /// 35mm-equivalent focal length in millimeters (`0xA405`).
    pub focal_length_35mm_equiv: u16,
    /// Lens model identifier (`0xA434`).
    pub lens_model: String,
    /// TIFF/EXIF orientation code (`0x0112`), defaulting to `1` (`TopLeft`) for developed JPEGs.
    pub orientation: u16,
}

impl Default for PhotoExifMetadata {
    fn default() -> Self {
        Self {
            make: "Filmic".to_string(),
            model: "Filmic Pro".to_string(),
            exposure_time_num: DEFAULT_EXPOSURE_NUM,
            exposure_time_den: DEFAULT_EXPOSURE_DEN,
            iso_speed: DEFAULT_ISO_SPEED,
            focal_length_mm: DEFAULT_FOCAL_MM,
            focal_length_35mm_equiv: DEFAULT_FOCAL_35MM,
            lens_model: "Filmic Standard 24mm".to_string(),
            orientation: DEFAULT_DEVELOPED_ORIENTATION,
        }
    }
}

impl PhotoExifMetadata {
    /// Constructs [`PhotoExifMetadata`] from a [`FilmRecipe`] and optional camera make/model strings,
    /// setting `orientation = 1` (`TopLeft`) for already-rotated developed JPEGs (`S4`).
    #[must_use]
    pub fn from_recipe_and_camera(
        recipe: &FilmRecipe,
        make: Option<&str>,
        model: Option<&str>,
    ) -> Self {
        let (exposure_time_num, exposure_time_den) =
            exposure_ns_to_rational(recipe.exposure_time_ns);
        let iso_speed =
            u16::try_from(recipe.iso.clamp(1, u32::from(u16::MAX))).unwrap_or(DEFAULT_ISO_SPEED);
        let resolved_make = make
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Filmic")
            .to_string();
        let resolved_model = model
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Filmic Pro")
            .to_string();
        Self {
            make: resolved_make,
            model: resolved_model,
            exposure_time_num,
            exposure_time_den,
            iso_speed,
            ..Self::default()
        }
    }
}

const fn gcd_u64(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

fn exposure_ns_to_rational(exposure_ns: u64) -> (u32, u32) {
    if exposure_ns == 0 {
        return (DEFAULT_EXPOSURE_NUM, DEFAULT_EXPOSURE_DEN);
    }
    let divisor = gcd_u64(exposure_ns, NANOS_PER_SECOND).max(1);
    let mut num = exposure_ns / divisor;
    let mut den = NANOS_PER_SECOND / divisor;
    while num > u64::from(u32::MAX) || den > u64::from(u32::MAX) {
        num = (num / 2).max(1);
        den = (den / 2).max(1);
    }
    (
        u32::try_from(num).unwrap_or(DEFAULT_EXPOSURE_NUM),
        u32::try_from(den).unwrap_or(DEFAULT_EXPOSURE_DEN),
    )
}

#[derive(Clone)]
enum IfdValue {
    Short(u16),
    Long(u32),
    Rational(u32, u32),
    Ascii(Vec<u8>),
}

impl IfdValue {
    fn tiff_type(&self) -> u16 {
        match self {
            Self::Ascii(_) => TIFF_TYPE_ASCII,
            Self::Short(_) => TIFF_TYPE_SHORT,
            Self::Long(_) => TIFF_TYPE_LONG,
            Self::Rational(_, _) => TIFF_TYPE_RATIONAL,
        }
    }

    fn count(&self) -> u32 {
        match self {
            Self::Ascii(bytes) => u32::try_from(bytes.len()).unwrap_or(0),
            Self::Short(_) | Self::Long(_) | Self::Rational(_, _) => 1,
        }
    }

    fn encoded_bytes(&self) -> Vec<u8> {
        match self {
            Self::Short(v) => v.to_le_bytes().to_vec(),
            Self::Long(v) => v.to_le_bytes().to_vec(),
            Self::Rational(num, den) => {
                let mut buf = Vec::with_capacity(RATIONAL_BYTES);
                buf.extend_from_slice(&num.to_le_bytes());
                buf.extend_from_slice(&den.to_le_bytes());
                buf
            }
            Self::Ascii(bytes) => bytes.clone(),
        }
    }
}

fn ascii_with_nul(text: &str) -> Vec<u8> {
    let mut bytes: Vec<u8> = text.bytes().filter(|&b| b != 0 && b.is_ascii()).collect();
    bytes.push(0);
    bytes
}

fn write_ifd_section(
    tiff_buf: &mut Vec<u8>,
    entries: &[(u16, IfdValue)],
) -> Result<(), CaptureError> {
    let entry_count = u16::try_from(entries.len()).map_err(|_| {
        CaptureError::new(CaptureErrorKind::Encode, "IFD entry count exceeds u16::MAX")
    })?;
    tiff_buf.extend_from_slice(&entry_count.to_le_bytes());

    let entries_start = tiff_buf.len();
    let table_bytes = entries.len() * IFD_ENTRY_BYTES;
    tiff_buf.resize(entries_start + table_bytes + IFD_NEXT_OFFSET_BYTES, 0);

    for (idx, (tag, val)) in entries.iter().enumerate() {
        let entry_offset = entries_start + idx * IFD_ENTRY_BYTES;
        tiff_buf[entry_offset..entry_offset + 2].copy_from_slice(&tag.to_le_bytes());
        tiff_buf[entry_offset + 2..entry_offset + 4]
            .copy_from_slice(&val.tiff_type().to_le_bytes());
        tiff_buf[entry_offset + 4..entry_offset + 8].copy_from_slice(&val.count().to_le_bytes());

        let raw = val.encoded_bytes();
        if raw.len() <= INLINE_VALUE_LIMIT {
            let mut inline = [0u8; INLINE_VALUE_LIMIT];
            inline[..raw.len()].copy_from_slice(&raw);
            tiff_buf[entry_offset + 8..entry_offset + 12].copy_from_slice(&inline);
        } else {
            if !tiff_buf.len().is_multiple_of(2) {
                tiff_buf.push(0);
            }
            let data_offset = u32::try_from(tiff_buf.len()).map_err(|_| {
                CaptureError::new(CaptureErrorKind::Encode, "TIFF IFD data offset overflow")
            })?;
            tiff_buf[entry_offset + 8..entry_offset + 12]
                .copy_from_slice(&data_offset.to_le_bytes());
            tiff_buf.extend_from_slice(&raw);
        }
    }
    if !tiff_buf.len().is_multiple_of(2) {
        tiff_buf.push(0);
    }
    Ok(())
}

// SAFETY-OF-CAST: focal_length_mm is clamped to [0.0, 65535.0] before scaling by 1000.0.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "focal_length_mm is clamped to [0.0, 65535.0] before scaling by 1000.0"
)]
fn focal_length_rational(focal_mm: f32) -> (u32, u32) {
    const FOCAL_LENGTH_DENOM_F32: f32 = 1000.0;
    let clamped = focal_mm.clamp(0.0, 65_535.0);
    let num = (clamped * FOCAL_LENGTH_DENOM_F32).round() as u32;
    (num, FOCAL_LENGTH_DENOMINATOR)
}

fn build_exif_app1_segment(exif: &PhotoExifMetadata) -> Result<Vec<u8>, CaptureError> {
    let mut tiff_buf = Vec::with_capacity(256);
    tiff_buf.extend_from_slice(TIFF_LE_HEADER);
    let ifd0_offset = u32::try_from(MIN_TIFF_HEADER_BYTES).unwrap_or(8);
    tiff_buf.extend_from_slice(&ifd0_offset.to_le_bytes());

    // Placeholder for ExifIFDPointer value, patched once IFD0 out-of-line data is written.
    let ifd0_entries = [
        (TAG_MAKE, IfdValue::Ascii(ascii_with_nul(&exif.make))),
        (TAG_MODEL, IfdValue::Ascii(ascii_with_nul(&exif.model))),
        (TAG_ORIENTATION, IfdValue::Short(exif.orientation)),
        (TAG_EXIF_IFD_POINTER, IfdValue::Long(0)),
    ];
    write_ifd_section(&mut tiff_buf, &ifd0_entries)?;

    let exif_sub_ifd_offset = u32::try_from(tiff_buf.len())
        .map_err(|_| CaptureError::new(CaptureErrorKind::Encode, "Exif SubIFD offset overflow"))?;
    // Patch IFD0 entry #3 (TAG_EXIF_IFD_POINTER) value at its 4-byte value slot.
    let pointer_entry_value_offset =
        MIN_TIFF_HEADER_BYTES + IFD_COUNT_BYTES + 3 * IFD_ENTRY_BYTES + 8;
    tiff_buf[pointer_entry_value_offset..pointer_entry_value_offset + 4]
        .copy_from_slice(&exif_sub_ifd_offset.to_le_bytes());

    let (focal_num, focal_den) = focal_length_rational(exif.focal_length_mm);
    let exif_entries = [
        (
            TAG_EXPOSURE_TIME,
            IfdValue::Rational(exif.exposure_time_num, exif.exposure_time_den.max(1)),
        ),
        (TAG_ISO_SPEED_RATINGS, IfdValue::Short(exif.iso_speed)),
        (TAG_FOCAL_LENGTH, IfdValue::Rational(focal_num, focal_den)),
        (
            TAG_FOCAL_LENGTH_35MM,
            IfdValue::Short(exif.focal_length_35mm_equiv),
        ),
        (
            TAG_LENS_MODEL,
            IfdValue::Ascii(ascii_with_nul(&exif.lens_model)),
        ),
    ];
    write_ifd_section(&mut tiff_buf, &exif_entries)?;

    let payload_len = 2 + EXIF_APP1_HEADER.len() + tiff_buf.len();
    let seg_len = u16::try_from(payload_len).map_err(|_| {
        CaptureError::new(
            CaptureErrorKind::Encode,
            "EXIF APP1 segment exceeds 65535 bytes",
        )
    })?;

    let mut seg = Vec::with_capacity(2 + payload_len);
    seg.extend_from_slice(&JPEG_APP1_MARKER);
    seg.extend_from_slice(&seg_len.to_be_bytes());
    seg.extend_from_slice(EXIF_APP1_HEADER);
    seg.extend_from_slice(&tiff_buf);
    Ok(seg)
}

fn xml_escape_attribute(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len() + 64);
    for ch in input.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '\n' => escaped.push_str("&#10;"),
            '\r' => escaped.push_str("&#13;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

fn xml_unescape(input: &str) -> String {
    input
        .replace("&#10;", "\n")
        .replace("&#xA;", "\n")
        .replace("&#xa;", "\n")
        .replace("&#13;", "\r")
        .replace("&#xD;", "\r")
        .replace("&#xd;", "\r")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

const fn stock_id_label(stock_id: FilmStockId) -> &'static str {
    match stock_id {
        FilmStockId::Standard => "standard",
        FilmStockId::FadedNewsprint => "faded-newsprint",
        FilmStockId::SundayMorning => "sunday-morning",
        FilmStockId::IronAndSilver => "iron-and-silver",
        FilmStockId::NostalgicSun => "nostalgic-sun",
        FilmStockId::Vivid400 => "vivid-400",
        FilmStockId::Golden200 => "golden-200",
        FilmStockId::ClassicBw => "classic-bw",
        FilmStockId::Kodachrome64 => "kodachrome-64",
        FilmStockId::Cinestill800T => "cinestill-800t",
    }
}

/// Builds the UTF-8 Adobe XMP XML packet containing `filmic:FormatVersion`, `filmic:StockId`,
/// and `filmic:RecipeJson`.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Encode`] if serializing `recipe` to `.filmic` JSON fails.
pub fn build_recipe_xmp_packet(
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<String, CaptureError> {
    let json = recipe.to_json().map_err(|err| {
        CaptureError::new(
            CaptureErrorKind::Encode,
            format!("serializing FilmRecipe to JSON failed: {err}"),
        )
    })?;
    let escaped_json = xml_escape_attribute(&json);
    let stock_slug = stock_id.map_or("custom", stock_id_label);
    Ok(format!(
        concat!(
            "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>",
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">",
            "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
            "<rdf:Description rdf:about=\"\" ",
            "xmlns:filmic=\"https://filmic.app/ns/recipe/1.0/\" ",
            "filmic:FormatVersion=\"{format_ver}\" ",
            "filmic:StockId=\"{stock_slug}\" ",
            "filmic:RecipeJson=\"{escaped_json}\"/>",
            "</rdf:RDF>",
            "</x:xmpmeta>",
            "<?xpacket end=\"w\"?>"
        ),
        format_ver = FILMIC_FORMAT_VERSION,
        stock_slug = stock_slug,
        escaped_json = escaped_json,
    ))
}

fn build_xmp_app1_segment(
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<Vec<u8>, CaptureError> {
    let packet = build_recipe_xmp_packet(recipe, stock_id)?;
    let packet_bytes = packet.as_bytes();
    let payload_len = 2 + XMP_APP1_HEADER.len() + packet_bytes.len();
    let seg_len = u16::try_from(payload_len).map_err(|_| {
        CaptureError::new(
            CaptureErrorKind::Encode,
            "XMP APP1 segment exceeds 65535 bytes",
        )
    })?;

    let mut seg = Vec::with_capacity(2 + payload_len);
    seg.extend_from_slice(&JPEG_APP1_MARKER);
    seg.extend_from_slice(&seg_len.to_be_bytes());
    seg.extend_from_slice(XMP_APP1_HEADER);
    seg.extend_from_slice(packet_bytes);
    Ok(seg)
}

/// Strips any existing `APP1 Exif\0\0` or `APP1 http://ns.adobe.com/xap/1.0/\0` segments immediately
/// following SOI so re-embedding replaces rather than duplicates metadata.
fn strip_existing_exif_and_xmp_segments(jpeg_bytes: &[u8]) -> &[u8] {
    let mut offset = JPEG_SOI_MARKER.len();
    while offset + 4 <= jpeg_bytes.len() {
        if jpeg_bytes[offset] != 0xFF {
            break;
        }
        let marker = jpeg_bytes[offset + 1];
        if marker == JPEG_SOS_MARKER || marker == JPEG_EOI_MARKER {
            break;
        }
        let seg_len = usize::from(u16::from_be_bytes([
            jpeg_bytes[offset + 2],
            jpeg_bytes[offset + 3],
        ]));
        if seg_len < 2 || offset + 2 + seg_len > jpeg_bytes.len() {
            break;
        }
        let payload = &jpeg_bytes[offset + 4..offset + 2 + seg_len];
        let is_exif_or_xmp = [0xFF, marker] == JPEG_APP1_MARKER
            && (payload.starts_with(EXIF_APP1_HEADER) || payload.starts_with(XMP_APP1_HEADER));
        if is_exif_or_xmp {
            offset += 2 + seg_len;
        } else {
            break;
        }
    }
    &jpeg_bytes[offset..]
}

/// Embeds standard APP1 `Exif\0\0` metadata and an APP1 XMP packet (`http://ns.adobe.com/xap/1.0/\0`)
/// carrying `filmic:FormatVersion="filmic-recipe-v1"`, `filmic:StockId`, and `filmic:RecipeJson`
/// immediately after the JPEG SOI (`0xFFD8`) marker.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if `jpeg_bytes` does not begin with a valid JPEG SOI
/// marker, or [`CaptureErrorKind::Encode`] if building the EXIF/XMP segments fails.
pub fn embed_jpeg_exif_and_recipe_xmp(
    jpeg_bytes: &[u8],
    exif: &PhotoExifMetadata,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<Vec<u8>, CaptureError> {
    if !jpeg_bytes.starts_with(&JPEG_SOI_MARKER) {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            "input bytes do not start with JPEG SOI marker (0xFFD8)",
        ));
    }
    let exif_segment = build_exif_app1_segment(exif)?;
    let xmp_segment = build_xmp_app1_segment(recipe, stock_id)?;
    let body = strip_existing_exif_and_xmp_segments(jpeg_bytes);

    let mut out = Vec::with_capacity(
        JPEG_SOI_MARKER.len() + exif_segment.len() + xmp_segment.len() + body.len(),
    );
    out.extend_from_slice(&JPEG_SOI_MARKER);
    out.extend_from_slice(&exif_segment);
    out.extend_from_slice(&xmp_segment);
    out.extend_from_slice(body);
    Ok(out)
}

fn extract_attribute_value<'a>(xml: &'a str, attr_name: &str) -> Option<&'a str> {
    let double_quote_key = format!("{attr_name}=\"");
    if let Some(start) = xml.find(&double_quote_key) {
        let rest = &xml[start + double_quote_key.len()..];
        let end = rest.find('"')?;
        return Some(&rest[..end]);
    }
    let single_quote_key = format!("{attr_name}='");
    if let Some(start) = xml.find(&single_quote_key) {
        let rest = &xml[start + single_quote_key.len()..];
        let end = rest.find('\'')?;
        return Some(&rest[..end]);
    }
    None
}

fn extract_element_value<'a>(xml: &'a str, tag_name: &str) -> Option<&'a str> {
    let open = format!("<{tag_name}>");
    let close = format!("</{tag_name}>");
    let start = xml.find(&open)?;
    let rest = &xml[start + open.len()..];
    let end = rest.find(&close)?;
    Some(&rest[..end])
}

fn parse_recipe_from_xmp_str(xmp_xml: &str) -> Result<FilmRecipe, CaptureError> {
    if let Some(version) = extract_attribute_value(xmp_xml, "filmic:FormatVersion")
        && version != FILMIC_FORMAT_VERSION
    {
        return Err(CaptureError::new(
            CaptureErrorKind::Decode,
            format!("unsupported Filmic XMP recipe format version '{version}'"),
        ));
    }

    let raw_recipe_escaped = extract_attribute_value(xmp_xml, "filmic:RecipeJson")
        .or_else(|| extract_element_value(xmp_xml, "filmic:RecipeJson"))
        .ok_or_else(|| {
            CaptureError::new(
                CaptureErrorKind::Decode,
                "XMP packet does not contain a filmic:RecipeJson attribute or element",
            )
        })?;
    let json = xml_unescape(raw_recipe_escaped);
    let parsed = FilmRecipe::from_json(&json).map_err(|err| {
        CaptureError::new(
            CaptureErrorKind::Decode,
            format!("invalid filmic:RecipeJson in XMP packet: {err}"),
        )
    })?;
    Ok(sanitize_recipe(parsed))
}

/// Scans a JPEG or DNG byte buffer for an APP1 XMP segment (`http://ns.adobe.com/xap/1.0/\0`)
/// or embedded XMP packet, extracts `filmic:RecipeJson`, validates and sanitizes it via
/// [`FilmRecipe::from_json`] and [`sanitize_recipe`], and returns the [`FilmRecipe`].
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

    // 1. Fast path for JPEG containers: scan APP1 XMP segments right after SOI.
    if jpeg_or_dng_bytes.starts_with(&JPEG_SOI_MARKER) {
        let mut offset = JPEG_SOI_MARKER.len();
        while offset + 4 <= jpeg_or_dng_bytes.len() {
            if jpeg_or_dng_bytes[offset] != 0xFF {
                break;
            }
            let marker = jpeg_or_dng_bytes[offset + 1];
            if marker == JPEG_SOS_MARKER || marker == JPEG_EOI_MARKER {
                break;
            }
            let seg_len = usize::from(u16::from_be_bytes([
                jpeg_or_dng_bytes[offset + 2],
                jpeg_or_dng_bytes[offset + 3],
            ]));
            if seg_len < 2 || offset + 2 + seg_len > jpeg_or_dng_bytes.len() {
                break;
            }
            let payload = &jpeg_or_dng_bytes[offset + 4..offset + 2 + seg_len];
            if [0xFF, marker] == JPEG_APP1_MARKER
                && let Some(xmp_bytes) = payload.strip_prefix(XMP_APP1_HEADER)
                && let Ok(xmp_str) = std::str::from_utf8(xmp_bytes)
            {
                return parse_recipe_from_xmp_str(xmp_str);
            }
            offset += 2 + seg_len;
        }
    }

    // 2. Fallback for DNG/TIFF containers (or embedded XMP packets): scan for `<x:xmpmeta` or `filmic:RecipeJson`.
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
    if let Some(pos) = jpeg_or_dng_bytes
        .windows(needle.len())
        .position(|w| w == needle)
    {
        let window_start = pos.saturating_sub(256);
        let slice = &jpeg_or_dng_bytes[window_start..];
        let text = String::from_utf8_lossy(slice);
        return parse_recipe_from_xmp_str(&text);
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

fn read_tiff_ascii(tiff: &[u8], count: usize, value_or_offset: &[u8]) -> String {
    let raw = if count <= INLINE_VALUE_LIMIT {
        &value_or_offset[..count.min(value_or_offset.len())]
    } else {
        let offset = u32::from_le_bytes([
            value_or_offset[0],
            value_or_offset[1],
            value_or_offset[2],
            value_or_offset[3],
        ]) as usize;
        if offset + count <= tiff.len() {
            &tiff[offset..offset + count]
        } else {
            &[]
        }
    };
    let trimmed = raw.strip_suffix(&[0]).unwrap_or(raw);
    String::from_utf8_lossy(trimmed).into_owned()
}

fn read_tiff_rational(tiff: &[u8], value_or_offset: &[u8]) -> Option<(u32, u32)> {
    let offset = u32::from_le_bytes([
        value_or_offset[0],
        value_or_offset[1],
        value_or_offset[2],
        value_or_offset[3],
    ]) as usize;
    if offset + RATIONAL_BYTES > tiff.len() {
        return None;
    }
    let num = u32::from_le_bytes([
        tiff[offset],
        tiff[offset + 1],
        tiff[offset + 2],
        tiff[offset + 3],
    ]);
    let den = u32::from_le_bytes([
        tiff[offset + 4],
        tiff[offset + 5],
        tiff[offset + 6],
        tiff[offset + 7],
    ]);
    Some((num, den))
}

fn find_exif_tiff_slice(jpeg_bytes: &[u8]) -> Option<&[u8]> {
    let mut offset = JPEG_SOI_MARKER.len();
    while offset + 4 <= jpeg_bytes.len() {
        if jpeg_bytes[offset] != 0xFF {
            break;
        }
        let marker = jpeg_bytes[offset + 1];
        if marker == JPEG_SOS_MARKER || marker == JPEG_EOI_MARKER {
            break;
        }
        let seg_len = usize::from(u16::from_be_bytes([
            jpeg_bytes[offset + 2],
            jpeg_bytes[offset + 3],
        ]));
        if seg_len < 2 || offset + 2 + seg_len > jpeg_bytes.len() {
            break;
        }
        let payload = &jpeg_bytes[offset + 4..offset + 2 + seg_len];
        if [0xFF, marker] == JPEG_APP1_MARKER
            && let Some(tiff) = payload.strip_prefix(EXIF_APP1_HEADER)
        {
            return Some(tiff);
        }
        offset += 2 + seg_len;
    }
    None
}

// SAFETY-OF-CAST: u32 rational numerator/denominator converted to f32 for focal length in mm.
#[expect(
    clippy::cast_precision_loss,
    reason = "u32 rational numerator/denominator converted to f32 for focal length in mm"
)]
fn parse_exif_sub_ifd(tiff: &[u8], sub_offset: usize, meta: &mut PhotoExifMetadata) {
    if sub_offset + IFD_COUNT_BYTES > tiff.len() {
        return;
    }
    let sub_count = usize::from(u16::from_le_bytes([tiff[sub_offset], tiff[sub_offset + 1]]));
    let sub_entries_start = sub_offset + IFD_COUNT_BYTES;
    for i in 0..sub_count {
        let entry_pos = sub_entries_start + i * IFD_ENTRY_BYTES;
        if entry_pos + IFD_ENTRY_BYTES > tiff.len() {
            break;
        }
        let tag = u16::from_le_bytes([tiff[entry_pos], tiff[entry_pos + 1]]);
        let count = u32::from_le_bytes([
            tiff[entry_pos + 4],
            tiff[entry_pos + 5],
            tiff[entry_pos + 6],
            tiff[entry_pos + 7],
        ]) as usize;
        let val_bytes = &tiff[entry_pos + 8..entry_pos + 12];
        match tag {
            TAG_EXPOSURE_TIME => {
                if let Some((num, den)) = read_tiff_rational(tiff, val_bytes) {
                    meta.exposure_time_num = num;
                    meta.exposure_time_den = den;
                }
            }
            TAG_ISO_SPEED_RATINGS => {
                meta.iso_speed = u16::from_le_bytes([val_bytes[0], val_bytes[1]]);
            }
            TAG_FOCAL_LENGTH => {
                if let Some((num, den)) = read_tiff_rational(tiff, val_bytes)
                    && den > 0
                {
                    meta.focal_length_mm = (num as f32) / (den as f32);
                }
            }
            TAG_FOCAL_LENGTH_35MM => {
                meta.focal_length_35mm_equiv = u16::from_le_bytes([val_bytes[0], val_bytes[1]]);
            }
            TAG_LENS_MODEL => {
                meta.lens_model = read_tiff_ascii(tiff, count, val_bytes);
            }
            _ => {}
        }
    }
}

/// Parses the embedded APP1 `Exif\0\0` segment from `jpeg_bytes` into [`PhotoExifMetadata`].
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if `jpeg_bytes` is not a JPEG, or
/// [`CaptureErrorKind::Decode`] if no valid APP1 EXIF segment is found.
pub fn parse_jpeg_exif_metadata(jpeg_bytes: &[u8]) -> Result<PhotoExifMetadata, CaptureError> {
    if !jpeg_bytes.starts_with(&JPEG_SOI_MARKER) {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            "input bytes do not start with JPEG SOI marker (0xFFD8)",
        ));
    }
    let tiff = find_exif_tiff_slice(jpeg_bytes).ok_or_else(|| {
        CaptureError::new(
            CaptureErrorKind::Decode,
            "JPEG does not contain an APP1 Exif segment",
        )
    })?;
    if tiff.len() < MIN_TIFF_HEADER_BYTES || !tiff.starts_with(TIFF_LE_HEADER) {
        return Err(CaptureError::new(
            CaptureErrorKind::Decode,
            "unsupported or truncated TIFF header in APP1 Exif segment",
        ));
    }

    let ifd0_offset = u32::from_le_bytes([tiff[4], tiff[5], tiff[6], tiff[7]]) as usize;
    if ifd0_offset + IFD_COUNT_BYTES > tiff.len() {
        return Err(CaptureError::new(
            CaptureErrorKind::Decode,
            "IFD0 offset out of bounds in APP1 Exif segment",
        ));
    }

    let mut meta = PhotoExifMetadata::default();
    let mut exif_sub_ifd_offset: Option<usize> = None;

    let ifd0_count = usize::from(u16::from_le_bytes([
        tiff[ifd0_offset],
        tiff[ifd0_offset + 1],
    ]));
    let ifd0_entries_start = ifd0_offset + IFD_COUNT_BYTES;
    for i in 0..ifd0_count {
        let entry_pos = ifd0_entries_start + i * IFD_ENTRY_BYTES;
        if entry_pos + IFD_ENTRY_BYTES > tiff.len() {
            break;
        }
        let tag = u16::from_le_bytes([tiff[entry_pos], tiff[entry_pos + 1]]);
        let count = u32::from_le_bytes([
            tiff[entry_pos + 4],
            tiff[entry_pos + 5],
            tiff[entry_pos + 6],
            tiff[entry_pos + 7],
        ]) as usize;
        let val_bytes = &tiff[entry_pos + 8..entry_pos + 12];
        match tag {
            TAG_MAKE => meta.make = read_tiff_ascii(tiff, count, val_bytes),
            TAG_MODEL => meta.model = read_tiff_ascii(tiff, count, val_bytes),
            TAG_ORIENTATION => {
                meta.orientation = u16::from_le_bytes([val_bytes[0], val_bytes[1]]);
            }
            TAG_EXIF_IFD_POINTER => {
                let ptr =
                    u32::from_le_bytes([val_bytes[0], val_bytes[1], val_bytes[2], val_bytes[3]])
                        as usize;
                exif_sub_ifd_offset = Some(ptr);
            }
            _ => {}
        }
    }

    if let Some(sub_offset) = exif_sub_ifd_offset {
        parse_exif_sub_ifd(tiff, sub_offset, &mut meta);
    }

    Ok(meta)
}

#[cfg(test)]
#[path = "exif_xmp_tests.rs"]
mod tests;
