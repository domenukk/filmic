//! Lossless zero-pixel-reencode metadata re-stamping for JPEG, `WebP`, and DNG containers, plus
//! Single-Source-of-Truth human coordinate and civil timestamp parsers (`S52.1a`).

pub use super::location_strip::{strip_photo_location_bytes, strip_xmp_location_metadata};
use super::{
    CaptureTimestamp, PhotoExifMetadata, build_exif_app1_segment_for_color_space,
    build_exif_tiff_body_for_color_space, build_recipe_xmp_packet_with_metadata,
    collect_preserved_jpeg_ranges, embed_or_update_dng_xmp_in_place, extract_tiff_ifd0_xmp_slice,
    parser, webp,
};
use crate::{
    capture::{
        error::{CaptureError, CaptureErrorKind},
        gps::{GpsCoordinates, MINUTES_PER_DEGREE, SECONDS_PER_MINUTE},
    },
    color_science::filmic_hdr::{
        extract_jpeg_gain_map, jpeg_has_iso21496_gain_map, merge_ultrahdr_directory_into_xmp,
        recompute_mpf_offsets_in_place,
    },
    constants::{JPEG_SOI_MARKER, parse_civil_datetime_to_unix_ms},
    presets::FilmStockId,
    recipe::FilmRecipe,
};

/// Losslessly replaces `APP1 Exif` and `APP1 XMP` in `jpeg_bytes` while keeping `DQT`, `SOF`,
/// `DHT`, `APP2 ICC_PROFILE`, `COM`, Ultra HDR `MPF`/gain-map secondary images, and compressed
/// entropy scan bytes untouched (`0` pixel loss).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if `jpeg_bytes` lacks a JPEG SOI marker or contains
/// invalid GPS coordinates, or [`CaptureErrorKind::Encode`] if EXIF/XMP segment encoding fails.
pub fn embed_jpeg_exif_and_xmp_with_timestamp(
    jpeg_bytes: &[u8],
    exif: &PhotoExifMetadata,
    capture_time: Option<CaptureTimestamp>,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    user_caption: Option<&str>,
) -> Result<Vec<u8>, CaptureError> {
    if !jpeg_bytes.starts_with(&JPEG_SOI_MARKER) {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            "input bytes do not start with JPEG SOI marker (0xFFD8)",
        ));
    }
    if let Some(ref coords) = exif.gps {
        coords.validate()?;
    }
    let output_space = recipe.color_space;
    let exif_seg = build_exif_app1_segment_for_color_space(exif, capture_time, output_space)?;
    let mut xmp_packet =
        build_recipe_xmp_packet_with_metadata(recipe, stock_id, exif.gps.as_ref(), user_caption)?;
    let has_gain_map = jpeg_has_iso21496_gain_map(jpeg_bytes);
    if has_gain_map && let Some(extracted) = extract_jpeg_gain_map(jpeg_bytes) {
        xmp_packet =
            merge_ultrahdr_directory_into_xmp(Some(&xmp_packet), extracted.secondary_jpeg.len());
    }
    let xmp_seg =
        img_codecs::build_jpeg_xmp_app1_segments(parser::trim_trailing_nuls(xmp_packet.as_bytes()))
            .map_err(|err| CaptureError::new(CaptureErrorKind::Encode, err.to_string()))?;
    let (ranges, preserved_len) = collect_preserved_jpeg_ranges(jpeg_bytes);
    let mut out =
        Vec::with_capacity(JPEG_SOI_MARKER.len() + exif_seg.len() + xmp_seg.len() + preserved_len);
    out.extend_from_slice(&JPEG_SOI_MARKER);
    out.extend_from_slice(&exif_seg);
    out.extend_from_slice(&xmp_seg);
    for range in ranges {
        out.extend_from_slice(&jpeg_bytes[range]);
    }
    if has_gain_map && !recompute_mpf_offsets_in_place(&mut out) {
        log::warn!("MPF offset recomputation after JPEG EXIF/XMP re-stamp returned false");
    }
    Ok(out)
}

/// Dispatches lossless zero-pixel-reencode metadata re-stamping across JPEG (`0xFFD8`) and `WebP`
/// (`RIFF....WEBP`) containers by magic header.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::UnsupportedFormat`] for unsupported containers, or propagates
/// container/encoding errors.
pub fn re_stamp_encoded_photo_bytes(
    encoded_bytes: &[u8],
    exif: &PhotoExifMetadata,
    capture_time: Option<CaptureTimestamp>,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    user_caption: Option<&str>,
) -> Result<Vec<u8>, CaptureError> {
    if encoded_bytes.starts_with(&JPEG_SOI_MARKER) {
        return embed_jpeg_exif_and_xmp_with_timestamp(
            encoded_bytes,
            exif,
            capture_time,
            recipe,
            stock_id,
            user_caption,
        );
    }
    let output_space = recipe.color_space;
    if webp::is_webp(encoded_bytes) {
        if let Some(ref coords) = exif.gps {
            coords.validate()?;
        }
        let exif_tiff = build_exif_tiff_body_for_color_space(exif, capture_time, output_space)?;
        let xmp = build_recipe_xmp_packet_with_metadata(
            recipe,
            stock_id,
            exif.gps.as_ref(),
            user_caption,
        )?;
        return webp::replace_webp_exif_and_xmp(encoded_bytes, &exif_tiff, xmp.as_bytes());
    }
    if crate::pipeline::jxl::is_jxl(encoded_bytes) {
        if let Some(ref coords) = exif.gps {
            coords.validate()?;
        }
        let exif_tiff = build_exif_tiff_body_for_color_space(exif, capture_time, output_space)?;
        let xmp = build_recipe_xmp_packet_with_metadata(
            recipe,
            stock_id,
            exif.gps.as_ref(),
            user_caption,
        )?;
        return crate::pipeline::jxl::replace_jxl_exif_and_xmp(
            encoded_bytes,
            &exif_tiff,
            xmp.as_bytes(),
        );
    }
    if img_codecs::is_png(encoded_bytes) {
        if let Some(ref coords) = exif.gps {
            coords.validate()?;
        }
        let exif_tiff = build_exif_tiff_body_for_color_space(exif, capture_time, output_space)?;
        let xmp = build_recipe_xmp_packet_with_metadata(
            recipe,
            stock_id,
            exif.gps.as_ref(),
            user_caption,
        )?;
        return img_codecs::replace_png_exif_and_xmp(encoded_bytes, &exif_tiff, xmp.as_bytes())
            .map_err(|err| CaptureError::new(CaptureErrorKind::Encode, err.to_string()));
    }
    Err(CaptureError::new(
        CaptureErrorKind::UnsupportedFormat,
        "encoded photo container is neither JPEG (0xFFD8), RIFF/WebP, JPEG XL, nor PNG",
    ))
}

/// Losslessly updates `TAG_XMP` (`0x02BC`) inside a Little-Endian or Big-Endian DNG buffer with
/// `recipe`, `stock_id`, `gps`, and `user_caption`, moving zero Bayer pixel strips.
///
/// # Errors
///
/// Returns [`CaptureError`] if `gps` is invalid, `dng_bytes` is not a valid TIFF/DNG container,
/// or XMP serialization fails.
pub fn re_stamp_dng_xmp_bytes(
    mut dng_bytes: Vec<u8>,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    gps: Option<&GpsCoordinates>,
    user_caption: Option<&str>,
) -> Result<Vec<u8>, CaptureError> {
    if let Some(coords) = gps {
        coords.validate()?;
    }
    if !crate::pipeline::dng::xmp_update::is_true_adobe_dng(&dng_bytes) {
        log::debug!(
            "re_stamp_dng_xmp_bytes: preserving proprietary non-DNG vendor RAW container untouched"
        );
        return Ok(dng_bytes);
    }
    let xmp = build_recipe_xmp_packet_with_metadata(recipe, stock_id, gps, user_caption)?;
    if extract_tiff_ifd0_xmp_slice(&dng_bytes) != Some(xmp.as_bytes()) {
        embed_or_update_dng_xmp_in_place(&mut dng_bytes, xmp.as_bytes())?;
    }
    Ok(dng_bytes)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CoordAxis {
    Lat,
    Lon,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum GpsToken {
    Num(f64, bool, bool),
    Deg,
    Min,
    Sec,
    Hemi(CoordAxis, f64),
    Meters,
    Sep,
}

fn scan_decimal_number(input: &str) -> Option<(GpsToken, &str)> {
    let bytes = input.as_bytes();
    let start = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let neg = bytes.first() == Some(&b'-');
    let int_len = bytes
        .get(start..)?
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .count();
    if int_len == 0 {
        return None;
    }
    let (mut end, mut is_int) = (start + int_len, true);
    if bytes.get(end) == Some(&b'.') {
        let frac = bytes[end + 1..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        if frac == 0 {
            return None;
        }
        is_int = false;
        end += 1 + frac;
    }
    let val: f64 = input[..end].parse().ok()?;
    val.is_finite()
        .then_some((GpsToken::Num(val, neg, is_int), &input[end..]))
}

fn tokenize_gps_input(mut rest: &str) -> Option<Vec<GpsToken>> {
    let mut tokens = Vec::with_capacity(8);
    while !rest.trim_start().is_empty() {
        rest = rest.trim_start();
        let first = rest.as_bytes()[0];
        if first.is_ascii_digit()
            || (matches!(first, b'+' | b'-')
                && rest.as_bytes().get(1).is_some_and(u8::is_ascii_digit))
        {
            let (tok, next) = scan_decimal_number(rest)?;
            tokens.push(tok);
            rest = next;
        } else if let Some(next) = rest.strip_prefix("''") {
            tokens.push(GpsToken::Sec);
            rest = next;
        } else if first.is_ascii_alphabetic() {
            let len = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
            let tok = match rest[..len].to_ascii_lowercase().as_str() {
                "n" | "north" => GpsToken::Hemi(CoordAxis::Lat, 1.0),
                "s" | "south" => GpsToken::Hemi(CoordAxis::Lat, -1.0),
                "e" | "east" => GpsToken::Hemi(CoordAxis::Lon, 1.0),
                "w" | "west" => GpsToken::Hemi(CoordAxis::Lon, -1.0),
                "m" | "meter" | "meters" => GpsToken::Meters,
                "d" | "deg" | "degrees" => GpsToken::Deg,
                _ => return None,
            };
            tokens.push(tok);
            rest = &rest[len..];
        } else {
            let ch = rest.chars().next()?;
            let tok = match ch {
                '°' => GpsToken::Deg,
                '\'' | '\u{2032}' | '\u{2019}' => GpsToken::Min,
                '"' | '\u{2033}' | '\u{201D}' => GpsToken::Sec,
                ',' | ';' => GpsToken::Sep,
                _ => return None,
            };
            tokens.push(tok);
            rest = &rest[ch.len_utf8()..];
        }
    }
    Some(tokens)
}

fn parse_coord_component(tokens: &[GpsToken], pos: &mut usize) -> Option<(f64, Option<CoordAxis>)> {
    let mut hemi = if let Some(&GpsToken::Hemi(axis, sign)) = tokens.get(*pos) {
        *pos += 1;
        Some((axis, sign))
    } else {
        None
    };
    let &GpsToken::Num(deg, deg_neg, deg_int) = tokens.get(*pos)? else {
        return None;
    };
    *pos += 1;

    let (mut min, mut sec) = (0.0_f64, 0.0_f64);
    if tokens.get(*pos) == Some(&GpsToken::Deg) {
        *pos += 1;
        if let Some(&GpsToken::Num(m, false, m_int)) = tokens.get(*pos)
            && tokens.get(*pos + 1) == Some(&GpsToken::Min)
        {
            if !deg_int || !(0.0..MINUTES_PER_DEGREE).contains(&m) {
                return None;
            }
            min = m;
            *pos += 2;
            if let Some(&GpsToken::Num(s, false, _)) = tokens.get(*pos)
                && tokens.get(*pos + 1) == Some(&GpsToken::Sec)
            {
                if !m_int || !(0.0..SECONDS_PER_MINUTE).contains(&s) {
                    return None;
                }
                sec = s;
                *pos += 2;
            }
        } else if matches!(tokens.get(*pos), Some(GpsToken::Min | GpsToken::Sec)) {
            return None;
        }
    } else if matches!(tokens.get(*pos), Some(GpsToken::Min | GpsToken::Sec)) {
        return None;
    }

    if let Some(&GpsToken::Hemi(axis, sign)) = tokens.get(*pos) {
        if hemi.replace((axis, sign)).is_some() {
            return None;
        }
        *pos += 1;
    }
    if hemi.is_some() && deg_neg {
        return None;
    }
    let mag =
        deg.abs() + (min / MINUTES_PER_DEGREE) + (sec / (MINUTES_PER_DEGREE * SECONDS_PER_MINUTE));
    Some(match hemi {
        Some((axis, sign)) => (sign * mag, Some(axis)),
        None => (if deg_neg { -mag } else { mag }, None),
    })
}

/// Parses human GPS coordinate input across decimal pairs, hemisphere-annotated degrees, ISO-6709,
/// and DMS strings into a validated [`GpsCoordinates`].
#[must_use]
pub fn parse_gps_coordinate_input(input: &str) -> Option<GpsCoordinates> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    if (trimmed.starts_with('+') || trimmed.starts_with('-'))
        && !trimmed.contains([',', ' ', '\t', ';'])
        && let Ok(coords) = GpsCoordinates::from_iso6709(trimmed)
    {
        return Some(coords);
    }
    let tokens = tokenize_gps_input(trimmed)?;
    let mut pos = 0_usize;
    let (v1, a1) = parse_coord_component(&tokens, &mut pos)?;
    pos += usize::from(tokens.get(pos) == Some(&GpsToken::Sep));
    let (v2, a2) = parse_coord_component(&tokens, &mut pos)?;
    let (lat, lon) = match (a1, a2) {
        (None, None) | (Some(CoordAxis::Lat), Some(CoordAxis::Lon)) => (v1, v2),
        (Some(CoordAxis::Lon), Some(CoordAxis::Lat)) => (v2, v1),
        _ => return None,
    };
    let mut alt = None;
    if pos < tokens.len() {
        let had_sep = tokens.get(pos) == Some(&GpsToken::Sep);
        pos += usize::from(had_sep);
        let &GpsToken::Num(val, neg, _) = tokens.get(pos)? else {
            return None;
        };
        pos += 1;
        let had_m = tokens.get(pos) == Some(&GpsToken::Meters);
        pos += usize::from(had_m);
        if !had_sep && !had_m {
            return None;
        }
        alt = Some(if neg { -val.abs() } else { val.abs() });
    }
    (pos == tokens.len())
        .then(|| GpsCoordinates::new(lat, lon, alt).ok())
        .flatten()
}

/// Parses human civil capture timestamps (`"YYYY-MM-DD HH:MM[:SS]"`, `"YYYY:MM:DD HH:MM:SS"`, or
/// ISO-8601 `"YYYY-MM-DDTHH:MM:SS±HH:MM"` / `"Z"`), validating calendar month/day/leap-year bounds
/// and converting civil time + UTC offset into [`CaptureTimestamp`].
#[must_use]
pub fn parse_civil_capture_timestamp_input(
    input: &str,
    default_utc_offset_minutes: i16,
) -> Option<CaptureTimestamp> {
    let (unix_epoch_ms, utc_offset_minutes) =
        parse_civil_datetime_to_unix_ms(input, default_utc_offset_minutes)?;
    Some(CaptureTimestamp::new(unix_epoch_ms, utc_offset_minutes))
}
