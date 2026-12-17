//! UTF-8 Adobe XMP XML packet builder and JPEG `APP1` XMP segment wrapper.

use super::{FILMIC_XMP_NAMESPACE, FILMIC_XMP_TOOLKIT, GpsCoordinates, xml_escape_attribute};
#[cfg(test)]
use super::{XMP_APP1_HEADER, parser, wrap_jpeg_app1_segment};
use crate::{
    capture::error::{CaptureError, CaptureErrorKind},
    constants::{
        XMP_ATTR_AWB_SHIFT_KELVIN, XMP_ATTR_AWB_SHIFT_TINT, XMP_ATTR_CUSTOM_LUT_BLAKE3,
        XMP_ATTR_CUSTOM_LUT_TITLE, XMP_ATTR_DEFAULT_EXPOSURE_EV, XMP_ATTR_GPS_ISO6709,
        XMP_ATTR_USER_CAPTION,
    },
    presets::{FilmStockId, get_effective_custom_lut},
    recipe::{FILMIC_FORMAT_VERSION, FilmRecipe},
};

const fn stock_id_label(stock_id: FilmStockId) -> &'static str {
    stock_id.id_str()
}

/// Builds the UTF-8 Adobe XMP XML packet containing `filmic:FormatVersion`, `filmic:StockId`,
/// Film Sim default offsets, and `filmic:RecipeJson`.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Encode`] if serializing `recipe` to `.filmic` JSON fails.
pub fn build_recipe_xmp_packet(
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<String, CaptureError> {
    build_recipe_xmp_packet_with_gps(recipe, stock_id, None)
}

/// Builds the UTF-8 Adobe XMP XML packet containing `filmic:FormatVersion`, `filmic:StockId`,
/// `filmic:RecipeName`, Film Sim default offsets, optional `filmic:Explanation`, optional
/// `filmic:GpsIso6709`, and `filmic:RecipeJson` (keeping `ImageDescription` `0x010E` and
/// `dc:description` omitted).
///
/// Emits ASCII `<?xpacket begin="" ...?>` (Adobe XMP Part 1 §7.3.2 UTF-8 form) and
/// `x:xmptk="Filmic 1.0"` with zero NUL bytes so Android `MediaProvider` / `ExifInterface`
/// (`org.kxml2.io.KXmlParser`) never raises `XmlPullParserException`.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Encode`] if serializing `recipe` to `.filmic` JSON fails.
pub fn build_recipe_xmp_packet_with_gps(
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    gps: Option<&GpsCoordinates>,
) -> Result<String, CaptureError> {
    build_recipe_xmp_packet_with_metadata(recipe, stock_id, gps, None)
}

/// Builds the UTF-8 Adobe XMP XML packet containing `filmic:FormatVersion`, `filmic:StockId`,
/// `filmic:RecipeName`, `filmic:DefaultExposureEv`, `filmic:AwbShiftKelvin`, `filmic:AwbShiftTint`,
/// optional `filmic:Explanation`, optional `filmic:GpsIso6709`, optional `filmic:UserCaption`, and
/// `filmic:RecipeJson` while keeping `dc:description` and `ImageDescription` (`0x010E`) omitted.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Encode`] if serializing `recipe` to `.filmic` JSON fails.
pub fn build_recipe_xmp_packet_with_metadata(
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    gps: Option<&GpsCoordinates>,
    user_caption: Option<&str>,
) -> Result<String, CaptureError> {
    let json = recipe.to_compact_json().map_err(|err| {
        CaptureError::new(
            CaptureErrorKind::Encode,
            format!("serializing FilmRecipe to JSON failed: {err}"),
        )
    })?;
    let escaped_json = xml_escape_attribute(&json);
    let escaped_name = xml_escape_attribute(recipe.name.trim());
    let explanation = recipe.explanation();
    let explanation_attr = if explanation.is_empty() {
        String::new()
    } else {
        format!(
            "filmic:Explanation=\"{}\" ",
            xml_escape_attribute(explanation)
        )
    };
    let stock_slug = stock_id.map_or("custom", stock_id_label);
    let offsets_attr = format!(
        "{XMP_ATTR_DEFAULT_EXPOSURE_EV}=\"{}\" {XMP_ATTR_AWB_SHIFT_KELVIN}=\"{}\" {XMP_ATTR_AWB_SHIFT_TINT}=\"{}\" ",
        recipe.default_exposure_ev, recipe.awb_shift_kelvin, recipe.awb_shift_tint,
    );
    let gps_attr = match gps {
        Some(coords) => format!("{XMP_ATTR_GPS_ISO6709}=\"{}\" ", coords.to_iso6709()),
        None => String::new(),
    };
    let user_caption_attr = user_caption
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(xml_escape_attribute)
        .filter(|escaped| !escaped.is_empty())
        .map_or_else(String::new, |escaped| {
            format!("{XMP_ATTR_USER_CAPTION}=\"{escaped}\" ")
        });
    let custom_lut_attrs = match get_effective_custom_lut() {
        Some(custom_lut) => {
            let mut attrs = String::new();
            if let Some(title) = custom_lut
                .title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let escaped_title = xml_escape_attribute(title);
                if !escaped_title.is_empty() {
                    attrs.push_str(XMP_ATTR_CUSTOM_LUT_TITLE);
                    attrs.push_str("=\"");
                    attrs.push_str(&escaped_title);
                    attrs.push_str("\" ");
                }
            }
            let hash_trimmed = custom_lut.blake3_hex.trim();
            if !hash_trimmed.is_empty() {
                let escaped_hash = xml_escape_attribute(hash_trimmed);
                if !escaped_hash.is_empty() {
                    attrs.push_str(XMP_ATTR_CUSTOM_LUT_BLAKE3);
                    attrs.push_str("=\"");
                    attrs.push_str(&escaped_hash);
                    attrs.push_str("\" ");
                }
            }
            attrs
        }
        None => String::new(),
    };
    Ok(format!(
        concat!(
            "<?xpacket begin=\"\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>",
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\" x:xmptk=\"{xmptk}\">",
            "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
            "<rdf:Description rdf:about=\"\" ",
            "xmlns:filmic=\"{xmp_ns}\" ",
            "filmic:FormatVersion=\"{format_ver}\" ",
            "filmic:StockId=\"{stock_slug}\" ",
            "filmic:RecipeName=\"{escaped_name}\" ",
            "{offsets_attr}",
            "{explanation_attr}",
            "{gps_attr}",
            "{user_caption_attr}",
            "{custom_lut_attrs}",
            "filmic:RecipeJson=\"{escaped_json}\"/>",
            "</rdf:RDF>",
            "</x:xmpmeta>",
            "<?xpacket end=\"w\"?>"
        ),
        xmptk = FILMIC_XMP_TOOLKIT,
        xmp_ns = FILMIC_XMP_NAMESPACE,
        format_ver = FILMIC_FORMAT_VERSION,
        stock_slug = stock_slug,
        escaped_name = escaped_name,
        offsets_attr = offsets_attr,
        explanation_attr = explanation_attr,
        gps_attr = gps_attr,
        user_caption_attr = user_caption_attr,
        custom_lut_attrs = custom_lut_attrs,
        escaped_json = escaped_json,
    ))
}

#[cfg(test)]
pub(super) fn build_xmp_app1_segment(
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    gps: Option<&GpsCoordinates>,
) -> Result<Vec<u8>, CaptureError> {
    build_xmp_app1_segment_with_metadata(recipe, stock_id, gps, None)
}

#[cfg(test)]
pub(super) fn build_xmp_app1_segment_with_metadata(
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    gps: Option<&GpsCoordinates>,
    user_caption: Option<&str>,
) -> Result<Vec<u8>, CaptureError> {
    let packet = build_recipe_xmp_packet_with_metadata(recipe, stock_id, gps, user_caption)?;
    wrap_jpeg_app1_segment(
        XMP_APP1_HEADER,
        parser::trim_trailing_nuls(packet.as_bytes()),
        "XMP",
    )
}
