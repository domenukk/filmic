//! FFI bindings for lossless encoded-photo and DNG metadata re-stamping, user caption
//! extraction, and human coordinate / civil timestamp parsing (`S52.1a`).

use serde::{Deserialize, Serialize};

pub use crate::capture::header_inspect::{EncodedImageHeaderInfo, ParsedPhotoExifInfo};
use crate::{
    capture::{
        exif_xmp::{
            CaptureTimestamp, DEFAULT_EXIF_IDENTITY, PhotoExifMetadata, RestampExifFields,
            extract_user_caption_from_photo_xmp, overlay_source_bytes_capture_exif,
            parse_civil_capture_timestamp_input, parse_gps_coordinate_input,
            re_stamp_dng_xmp_bytes, re_stamp_encoded_photo_bytes,
        },
        gps::GpsCoordinates,
        header_inspect::{
            inspect_encoded_image_header as inspect_header_impl,
            inspect_photo_exif_bytes as inspect_exif_impl,
        },
        lens::FOCAL_MATCH_TOLERANCE,
    },
    presets::FilmStockId,
    recipe::{FilmRecipe, sanitize_recipe},
};

/// Strongly-typed FRB request for [`re_stamp_encoded_photo_metadata`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhotoMetadataRestampRequest {
    /// Camera manufacturer (`Make = 0x010F`).
    pub make: String,
    /// Camera model (`Model = 0x0110`).
    pub model: String,
    /// Lens model identifier (`LensModel = 0xA434`).
    pub lens_model: String,
    /// Exposure time in seconds (`ExposureTime = 0x829A`).
    pub shutter_speed_s: f64,
    /// ISO sensitivity (`ISOSpeedRatings = 0x8827`).
    pub iso: u32,
    /// Physical focal length in millimeters (`FocalLength = 0x920A`).
    pub focal_length_mm: f32,
    /// 35mm-equivalent focal length in millimeters (`FocalLengthIn35mmFilm = 0xA405`).
    pub focal_length_35mm_equiv: u16,
    /// Optional lens aperture f-number (`FNumber = 0x829D` & `ApertureValue = 0x9202`).
    pub aperture_f_number: Option<f64>,
    /// Optional capture instant and UTC offset (`DateTimeOriginal` / `OffsetTimeOriginal`).
    pub capture_timestamp: Option<CaptureTimestamp>,
    /// Optional geographic coordinates (`GPSInfoIFDPointer = 0x8825` & `filmic:GpsIso6709`).
    pub gps: Option<GpsCoordinates>,
    /// Optional user-authored frame caption (`filmic:UserCaption` XMP attribute).
    pub user_caption: Option<String>,
    /// Film recipe serialized into `filmic:RecipeJson`.
    pub recipe: FilmRecipe,
    /// Optional built-in film stock identifier (`filmic:StockId`).
    pub stock_id: Option<FilmStockId>,
}

fn preserve_existing_restamp_exif(
    exif: &mut PhotoExifMetadata,
    existing_exif: &PhotoExifMetadata,
    shutter_speed_s: f64,
    iso: u32,
    preserve_timestamp: bool,
) {
    if !shutter_speed_s.is_finite() || shutter_speed_s <= 0.0 {
        exif.exposure_time_num = existing_exif.exposure_time_num;
        exif.exposure_time_den = existing_exif.exposure_time_den;
    }
    if iso == 0 {
        exif.iso_speed = existing_exif.iso_speed;
        exif.recommended_exposure_index = existing_exif.recommended_exposure_index;
    }
    if exif.f_number.is_none() {
        exif.f_number = existing_exif.f_number;
        exif.max_aperture_f_number = existing_exif.max_aperture_f_number.or(exif.f_number);
    }
    if preserve_timestamp {
        exif.date_time_original
            .clone_from(&existing_exif.date_time_original);
        exif.offset_time_original
            .clone_from(&existing_exif.offset_time_original);
        exif.subsec_time_original
            .clone_from(&existing_exif.subsec_time_original);
    }
    if exif.digital_zoom_ratio.is_none() {
        exif.digital_zoom_ratio = existing_exif.digital_zoom_ratio;
    }
    if exif.exposure_bias_ev.is_none() {
        exif.exposure_bias_ev = existing_exif.exposure_bias_ev;
    }
    if exif.white_balance.is_none() {
        exif.white_balance = existing_exif.white_balance;
    }
    if exif.lens_make.is_none() {
        exif.lens_make.clone_from(&existing_exif.lens_make);
    }
    if exif.lens_specification.is_none() {
        exif.lens_specification = existing_exif.lens_specification;
    }
    if exif.flash.is_none() {
        exif.flash = existing_exif.flash;
    }
    if exif.metering_mode.is_none() {
        exif.metering_mode = existing_exif.metering_mode;
    }
    if exif.exposure_program.is_none() {
        exif.exposure_program = existing_exif.exposure_program;
    }
    if exif.exposure_mode.is_none() {
        exif.exposure_mode = existing_exif.exposure_mode;
    }
    if exif.pixel_x_dimension.is_none() {
        exif.pixel_x_dimension = existing_exif.pixel_x_dimension;
    }
    if exif.pixel_y_dimension.is_none() {
        exif.pixel_y_dimension = existing_exif.pixel_y_dimension;
    }
}

/// Losslessly re-stamps EXIF and Adobe XMP metadata into a JPEG or `WebP` buffer without pixel
/// re-encoding.
///
/// # Errors
///
/// Returns an error string for unsupported containers, invalid GPS, or EXIF/XMP encoding errors.
#[flutter_rust_bridge::frb(sync)]
pub fn re_stamp_encoded_photo_metadata(
    encoded_bytes: Vec<u8>,
    request: PhotoMetadataRestampRequest,
) -> Result<Vec<u8>, String> {
    let sanitized = sanitize_recipe(request.recipe);
    let mut existing_exif = PhotoExifMetadata {
        focal_length_mm: 0.0,
        focal_length_35mm_equiv: 0,
        lens_model: String::new(),
        ..PhotoExifMetadata::from_recipe_and_camera(&sanitized, None, None)
    };
    let had_existing = overlay_source_bytes_capture_exif(&encoded_bytes, &mut existing_exif);
    let effective_make = if !request.make.trim().is_empty() {
        request.make.as_str()
    } else if had_existing && existing_exif.make != DEFAULT_EXIF_IDENTITY {
        existing_exif.make.as_str()
    } else {
        ""
    };
    let effective_model = if !request.model.trim().is_empty() {
        request.model.as_str()
    } else if had_existing && existing_exif.model != DEFAULT_EXIF_IDENTITY {
        existing_exif.model.as_str()
    } else {
        ""
    };
    let trimmed_lens = request.lens_model.trim();
    let effective_lens_model = if trimmed_lens.is_empty() {
        if had_existing {
            existing_exif.lens_model.as_str()
        } else {
            ""
        }
    } else if had_existing
        && !existing_exif.lens_model.trim().is_empty()
        && !existing_exif.lens_model.starts_with(DEFAULT_EXIF_IDENTITY)
        && trimmed_lens.ends_with("mm")
        && !trimmed_lens.contains(' ')
    {
        existing_exif.lens_model.as_str()
    } else {
        request.lens_model.as_str()
    };
    let effective_focal_35mm = if request.focal_length_35mm_equiv > 0 {
        request.focal_length_35mm_equiv
    } else if had_existing {
        existing_exif.focal_length_35mm_equiv
    } else {
        0
    };
    let effective_focal_mm = if had_existing
        && existing_exif.focal_length_mm > 0.0
        && (!request.focal_length_mm.is_finite()
            || request.focal_length_mm <= 0.0
            || ((f64::from(request.focal_length_mm) - f64::from(effective_focal_35mm)).abs()
                < f64::from(FOCAL_MATCH_TOLERANCE)
                && (existing_exif.focal_length_mm - request.focal_length_mm).abs() > 0.5))
    {
        existing_exif.focal_length_mm
    } else {
        request.focal_length_mm
    };
    let mut exif = PhotoExifMetadata::from_restamp_fields(&RestampExifFields {
        make: effective_make,
        model: effective_model,
        lens_model: effective_lens_model,
        shutter_speed_s: request.shutter_speed_s,
        iso: request.iso,
        focal_length_mm: effective_focal_mm,
        focal_length_35mm_equiv: effective_focal_35mm,
        aperture_f_number: request.aperture_f_number,
        capture_timestamp: request.capture_timestamp,
        gps: request.gps,
        fallback_recipe: &sanitized,
    })
    .map_err(|err| err.to_string())?;
    if had_existing {
        preserve_existing_restamp_exif(
            &mut exif,
            &existing_exif,
            request.shutter_speed_s,
            request.iso,
            request.capture_timestamp.is_none(),
        );
    }
    re_stamp_encoded_photo_bytes(
        &encoded_bytes,
        &exif,
        request.capture_timestamp,
        &sanitized,
        request.stock_id,
        request.user_caption.as_deref(),
    )
    .map_err(|err| err.to_string())
}

/// Losslessly updates `TAG_XMP` (`0x02BC`) and `GPSInfoIFD` (`0x8825`) inside a DNG negative
/// without re-encoding Bayer pixel strips.
///
/// # Errors
///
/// Returns an error string for invalid DNG headers, invalid GPS, or XMP/GPS encoding failures.
#[flutter_rust_bridge::frb(sync)]
pub fn re_stamp_dng_metadata(
    dng_bytes: Vec<u8>,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    gps: Option<GpsCoordinates>,
    user_caption: Option<String>,
) -> Result<Vec<u8>, String> {
    re_stamp_dng_metadata_with_timestamp(dng_bytes, recipe, stock_id, gps, user_caption, None)
}

/// Losslessly updates `TAG_XMP` (`0x02BC`), `GPSInfoIFD` (`0x8825`), and optionally EXIF
/// `DateTimeOriginal` / `OffsetTimeOriginal` / `SubSecTimeOriginal` inside a DNG negative without
/// re-encoding Bayer pixel strips.
///
/// # Errors
///
/// Returns an error string for invalid DNG headers, invalid GPS, or XMP/GPS/timestamp failures.
#[flutter_rust_bridge::frb(sync)]
pub fn re_stamp_dng_metadata_with_timestamp(
    dng_bytes: Vec<u8>,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    gps: Option<GpsCoordinates>,
    user_caption: Option<String>,
    capture_timestamp: Option<CaptureTimestamp>,
) -> Result<Vec<u8>, String> {
    let sanitized = sanitize_recipe(recipe);
    let mut updated = re_stamp_dng_xmp_bytes(
        dng_bytes,
        &sanitized,
        stock_id,
        gps.as_ref(),
        user_caption.as_deref(),
    )
    .map_err(|err| err.to_string())?;
    if crate::pipeline::dng::xmp_update::is_true_adobe_dng(&updated) {
        match crate::pipeline::dng::stamp_dng_gps_and_timestamp_bytes(
            &updated,
            gps,
            capture_timestamp,
        ) {
            Ok(std::borrow::Cow::Owned(restamped)) => updated = restamped,
            Ok(std::borrow::Cow::Borrowed(_)) => {}
            Err(err) if err.kind == crate::capture::error::CaptureErrorKind::UnsupportedFormat => {
                log::debug!(
                    "re_stamp_dng_metadata_with_timestamp: skipped EXIF/GPS SubIFD update on non-relocatable DNG: {err}"
                );
            }
            Err(err) => return Err(err.to_string()),
        }
    }
    Ok(updated)
}

/// Extracts `filmic:UserCaption` from the XMP packet of a JPEG, `WebP`, or DNG buffer, if present.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn extract_photo_user_caption(photo_bytes: Vec<u8>) -> Option<String> {
    extract_user_caption_from_photo_xmp(&photo_bytes)
}

/// Parses human GPS coordinate input (decimal, hemisphere, ISO-6709, or DMS) into [`GpsCoordinates`].
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn parse_user_gps_coordinates(input: String) -> Option<GpsCoordinates> {
    parse_gps_coordinate_input(&input)
}

/// Parses human civil capture timestamp input into [`CaptureTimestamp`].
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn parse_user_capture_timestamp(
    input: String,
    default_utc_offset_minutes: i16,
) -> Option<CaptureTimestamp> {
    parse_civil_capture_timestamp_input(&input, default_utc_offset_minutes)
}

/// Inspects EXIF optical, exposure, camera identity, civil timestamp, and GPS metadata from any
/// supported image buffer (`JPEG`, `WebP`, `JPEG XL`, `PNG`, or `TIFF`/`DNG`) in Rust.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn inspect_photo_exif(photo_bytes: Vec<u8>) -> ParsedPhotoExifInfo {
    inspect_exif_impl(&photo_bytes)
}

/// Sniffs image container magic bytes (`JPEG XL`, `WebP`, `PNG`, `TIFF`, `BMP`, or `JPEG`) and
/// extracts header pixel dimensions `(width, height)` in O(1) in Rust.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn inspect_encoded_image_header(photo_bytes: Vec<u8>) -> EncodedImageHeaderInfo {
    inspect_header_impl(&photo_bytes)
}

/// Fail-closed, strict-allowlist metadata scrubber across JPEG (including MPF gain maps), PNG,
/// `WebP`, `JPEG XL`, Classic TIFF/DNG, and `MP4`/`MOV` containers. Preserves pixel bitstreams,
/// color profiles (`ICC`/`colr`/`cICP`), HDR gain maps, and DNG calibration tags while removing
/// all GPS, EXIF, XMP, IPTC, COM, C2PA/JUMBF, `MakerNote`, serial, timestamp, and author metadata.
///
/// # Errors
///
/// Returns an error string if the container is empty, malformed, truncated, or unsupported.
#[flutter_rust_bridge::frb(sync)]
pub fn strip_metadata_for_share(encoded_bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    super::share_strip::strip_metadata_for_share_impl(&encoded_bytes)
}

/// Losslessly strips ONLY location metadata (`GPSInfoIFD` `0x8825`, `filmic:GpsIso6709`,
/// `exif:GPS*`, `photoshop:City`/`State`/`Country`, and `Iptc4xmpCore`/`Iptc4xmpExt` location)
/// across JPEG (including `ExtendedXMP` and Ultra HDR gain maps), `WebP`, `PNG`, `JPEG XL`, and
/// Classic `TIFF`/`DNG`, preserving camera EXIF, ICC profiles, HDR gain maps, pixels, and
/// `filmic:RecipeJson` XMP.
///
/// # Errors
///
/// Returns an error string if the container is empty, malformed, `BigTIFF`, or unsupported.
#[flutter_rust_bridge::frb(sync)]
pub fn strip_photo_location_for_share(photo_bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    super::share_strip::strip_photo_location_for_share_impl(&photo_bytes)
}

/// Fail-closed, offset-preserving, strict-allowlist Classic TIFF / Adobe DNG metadata scrubber.
///
/// # Errors
///
/// Returns an error if `dng_bytes` is malformed, `BigTIFF`, or not a Classic TIFF/DNG container.
#[flutter_rust_bridge::frb(sync)]
pub fn scrub_dng_metadata_for_share(dng_bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    super::share_strip::scrub_dng_metadata_for_share_impl(&dng_bytes)
}

/// Fail-closed, chunk-offset-preserving, strict-allowlist in-memory `MP4`/`MOV` metadata scrubber.
///
/// # Errors
///
/// Returns an error if `video_bytes` is malformed, truncated, or not an ISO-BMFF/`QuickTime` file.
#[flutter_rust_bridge::frb(sync)]
pub fn scrub_video_metadata_for_share(video_bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    super::share_strip::scrub_video_metadata_for_share_impl(&video_bytes)
}

/// Fail-closed, chunk-offset-preserving in-memory `MP4`/`MOV` **location-only** scrubber: wipes
/// `©xyz`, `loci`, `xyz `, `GPS `, `gps `, `QuickTime` `meta`/`keys`/`ilst` location items, and
/// timed GPS tracks (`gpmd`/`rtmd`/`camm`/`nmea`) while keeping `vide`/`soun`/`auxv` tracks,
/// `mvhd`/`tkhd`/`mdhd` timestamps, color atoms (`colr`/`clli`/`mdcv`), and non-location tags.
///
/// # Errors
///
/// Returns an error if `video_bytes` is malformed, truncated, or not an ISO-BMFF/`QuickTime` file.
#[flutter_rust_bridge::frb(sync)]
pub fn scrub_video_location_for_share(video_bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    super::share_strip::scrub_video_location_for_share_impl(&video_bytes)
}

/// Streaming `O(1)`-memory `MP4`/`MOV` **location-only** scrubber for files on disk using atomic
/// sibling temporary staging + rename (safe both when `input_path == output_path` and for distinct
/// output paths).
///
/// # Errors
///
/// Returns an error if `input_path` is unavailable, I/O fails, or the video container is malformed.
#[flutter_rust_bridge::frb(sync)]
pub fn scrub_video_location_file_for_share(
    input_path: String,
    output_path: String,
) -> Result<(), String> {
    super::share_strip::scrub_video_location_file_for_share_impl(&input_path, &output_path)
}

/// Copies `source_path` into `filmic_share_staging` and scrubs all non-allowlisted `MP4`/`MOV`
/// metadata boxes in place in `O(1)` memory without buffering `mdat` video frames. Deletes any
/// partial staged file and returns `Err` on failure.
///
/// # Errors
///
/// Returns an error if `source_path` cannot be copied/opened or if scrubbing fails.
pub fn stage_scrubbed_video_file_for_share(
    source_path: String,
    display_file_name: String,
) -> Result<String, String> {
    super::share_strip::stage_scrubbed_video_file_impl(source_path, display_file_name)
}

/// Deletes a staged share file strictly confined to `filmic_share_staging`.
///
/// # Errors
///
/// Returns an error if the filesystem fails to remove an existing file inside staging.
#[flutter_rust_bridge::frb(sync)]
pub fn delete_staged_share_file(staged_path: String) -> Result<bool, String> {
    super::share_strip::delete_staged_share_file_impl(&staged_path)
}

/// Removes staged share files older than `max_age_seconds` from `filmic_share_staging`.
///
/// # Errors
///
/// Returns an error if directory listing or file deletion fails.
#[flutter_rust_bridge::frb(sync)]
pub fn sweep_expired_staged_share_files(max_age_seconds: u64) -> Result<u64, String> {
    super::share_strip::sweep_expired_staged_share_files_impl(max_age_seconds)
}

fn sanitize_coordinate(value: f64, min_deg: f64, max_deg: f64) -> f64 {
    if value.is_finite() {
        value.clamp(min_deg, max_deg)
    } else {
        0.0
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "non-negative bounded degrees (<= 180), minutes (<= 60), and seconds (<= 60) fit in u32"
)]
fn decimal_to_dms_components(abs_degrees: f64) -> (u32, u32, u32) {
    let sexagesimal_base = 60_u32;
    let mut deg = abs_degrees.floor() as u32;
    let min_float = (abs_degrees - f64::from(deg)) * crate::capture::gps::MINUTES_PER_DEGREE;
    let mut min = min_float.floor() as u32;
    let mut sec =
        ((min_float - f64::from(min)) * crate::capture::gps::SECONDS_PER_MINUTE).round() as u32;
    if sec >= sexagesimal_base {
        sec = 0;
        min += 1;
    }
    if min >= sexagesimal_base {
        min = 0;
        deg += 1;
    }
    (deg, min, sec)
}

/// Formats decimal GPS coordinates into a human-readable DMS string (e.g. `47°22'35"N 8°32'53"E`).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn format_gps_dms(latitude: f64, longitude: f64) -> String {
    format_gps_dms_with_altitude(latitude, longitude, None)
}

/// Formats decimal GPS coordinates with an optional altitude in meters into a human-readable DMS
/// string (e.g. `47°22'35"N 8°32'53"E 408m`).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn format_gps_dms_with_altitude(
    latitude: f64,
    longitude: f64,
    altitude_m: Option<f64>,
) -> String {
    let lat = sanitize_coordinate(
        latitude,
        crate::capture::gps::MIN_LATITUDE_DEG,
        crate::capture::gps::MAX_LATITUDE_DEG,
    );
    let lon = sanitize_coordinate(
        longitude,
        crate::capture::gps::MIN_LONGITUDE_DEG,
        crate::capture::gps::MAX_LONGITUDE_DEG,
    );
    let lat_hemi = if lat >= 0.0 { 'N' } else { 'S' };
    let lon_hemi = if lon >= 0.0 { 'E' } else { 'W' };
    let (lat_deg, lat_min, lat_sec) = decimal_to_dms_components(lat.abs());
    let (lon_deg, lon_min, lon_sec) = decimal_to_dms_components(lon.abs());
    match altitude_m.filter(|alt| alt.is_finite()) {
        Some(alt) => format!(
            "{lat_deg}°{lat_min}'{lat_sec}\"{lat_hemi} {lon_deg}°{lon_min}'{lon_sec}\"{lon_hemi} {alt:.0}m"
        ),
        None => {
            format!(
                "{lat_deg}°{lat_min}'{lat_sec}\"{lat_hemi} {lon_deg}°{lon_min}'{lon_sec}\"{lon_hemi}"
            )
        }
    }
}

/// Formats decimal GPS coordinates (with optional altitude in meters) into standard ISO-6709
/// representation (e.g. `+47.376900+008.541700+408.0/` or `+47.376900+008.541700/`).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn format_gps_iso6709(latitude: f64, longitude: f64, altitude_m: Option<f64>) -> String {
    let coords = GpsCoordinates {
        latitude_deg: sanitize_coordinate(
            latitude,
            crate::capture::gps::MIN_LATITUDE_DEG,
            crate::capture::gps::MAX_LATITUDE_DEG,
        ),
        longitude_deg: sanitize_coordinate(
            longitude,
            crate::capture::gps::MIN_LONGITUDE_DEG,
            crate::capture::gps::MAX_LONGITUDE_DEG,
        ),
        altitude_m: altitude_m.filter(|alt| alt.is_finite()),
        timestamp_utc_unix_s: None,
    };
    coords.to_iso6709()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::capture::read_capture_timestamp_from_photo_bytes,
        capture::{
            exif_xmp::{
                extract_gps_from_photo_xmp, extract_recipe_from_photo_xmp,
                extract_source_photo_exif,
            },
            transform::PixelSize,
        },
        constants::{MID_GRAY_U8, PHOTO_QUALITY_BALANCED, RGB_CHANNELS},
        pipeline::{
            RgbBuffer,
            dng::{DngExportOptions, export_dng_with_options},
            encode_jpeg,
            webp::{WebpMetadata, encode_webp_lossy},
        },
    };

    #[test]
    fn frb_metadata_edit_api_restamps_jpeg_webp_and_dng_and_parses_user_inputs() {
        let gps =
            parse_user_gps_coordinates("47°22'35\"N 8°32'53\"E 408m".to_string()).expect("DMS GPS");
        let ts = parse_user_capture_timestamp("2024-02-29 21:15:30".to_string(), 480)
            .expect("leap-day timestamp");
        assert_eq!(
            (ts.exif_datetime().as_str(), ts.exif_offset().as_str()),
            ("2024:02:29 21:15:30", "+08:00")
        );

        let img = RgbBuffer {
            width: 16,
            height: 16,
            pixels: vec![MID_GRAY_U8; 16 * 16 * RGB_CHANNELS],
        };
        let recipe = FilmRecipe {
            name: "Overview Edit".to_string(),
            ..FilmRecipe::default()
        };
        let req = PhotoMetadataRestampRequest {
            make: "Filmic".to_string(),
            model: "Studio".to_string(),
            lens_model: "35mm f/1.4".to_string(),
            shutter_speed_s: 1.0 / 250.0,
            iso: 400,
            focal_length_mm: 7.2,
            focal_length_35mm_equiv: 35,
            aperture_f_number: Some(1.68),
            capture_timestamp: Some(ts),
            gps: Some(gps),
            user_caption: Some("Rain & <Neon> \"Shinjuku\" '24".to_string()),
            recipe: recipe.clone(),
            stock_id: Some(FilmStockId::Tungsten800T),
        };
        for raw in [
            encode_jpeg(&img, PHOTO_QUALITY_BALANCED).expect("jpeg"),
            encode_webp_lossy(&img, PHOTO_QUALITY_BALANCED, WebpMetadata::default()).expect("webp"),
        ] {
            let stamped = re_stamp_encoded_photo_metadata(raw, req.clone()).expect("restamp");
            assert_eq!(
                extract_photo_user_caption(stamped.clone()).as_deref(),
                Some("Rain & <Neon> \"Shinjuku\" '24")
            );
            assert_eq!(read_capture_timestamp_from_photo_bytes(&stamped), Some(ts));
        }

        let mut base_dng = Vec::new();
        export_dng_with_options(
            std::io::Cursor::new(&mut base_dng),
            &[0x34_u8; 16 * 16 * 2],
            PixelSize {
                width: 16,
                height: 16,
            },
            &DngExportOptions::default(),
        )
        .expect("dng");
        let stamped_dng = re_stamp_dng_metadata(
            base_dng,
            recipe.clone(),
            Some(FilmStockId::Tungsten800T),
            Some(gps),
            Some("Negative #1 & \"Note\"".to_string()),
        )
        .expect("restamp dng");
        assert_eq!(
            extract_photo_user_caption(stamped_dng.clone()).as_deref(),
            Some("Negative #1 & \"Note\"")
        );
        assert!(extract_gps_from_photo_xmp(&stamped_dng).is_some());
        assert_eq!(
            extract_recipe_from_photo_xmp(&stamped_dng).unwrap().name,
            recipe.name
        );
    }

    #[test]
    fn restamp_preserves_existing_camera_make_model_lens_and_physical_focal_across_jpeg_and_webp() {
        let img = RgbBuffer {
            width: 16,
            height: 16,
            pixels: vec![MID_GRAY_U8; 16 * 16 * RGB_CHANNELS],
        };
        let initial_recipe = FilmRecipe::default();
        let sony_exif = PhotoExifMetadata {
            make: "Sony".to_string(),
            model: "ILCE-7CR".to_string(),
            lens_model: "FE 24mm F2.8 G".to_string(),
            focal_length_mm: 6.9,
            focal_length_35mm_equiv: 24,
            f_number: Some((280, 100)),
            max_aperture_f_number: Some((280, 100)),
            date_time_original: Some("2026:11:17 18:05:12".to_string()),
            offset_time_original: Some("+01:00".to_string()),
            ..PhotoExifMetadata::default()
        };
        let raw_jpeg = encode_jpeg(&img, PHOTO_QUALITY_BALANCED).expect("raw jpeg");
        let raw_webp =
            encode_webp_lossy(&img, PHOTO_QUALITY_BALANCED, WebpMetadata::default()).expect("webp");
        let seeded_jpeg = re_stamp_encoded_photo_bytes(
            &raw_jpeg,
            &sony_exif,
            None,
            &initial_recipe,
            Some(FilmStockId::Standard),
            None,
        )
        .expect("seed jpeg exif");
        let seeded_webp = re_stamp_encoded_photo_bytes(
            &raw_webp,
            &sony_exif,
            None,
            &initial_recipe,
            Some(FilmStockId::Standard),
            None,
        )
        .expect("seed webp exif");

        let updated_recipe = FilmRecipe {
            name: "Sony Restamp".to_string(),
            ..FilmRecipe::default()
        };
        for lens_input in ["", "24mm"] {
            let req = PhotoMetadataRestampRequest {
                make: String::new(),
                model: String::new(),
                lens_model: lens_input.to_string(),
                shutter_speed_s: 1.0 / 500.0,
                iso: 200,
                focal_length_mm: 24.0,
                focal_length_35mm_equiv: 24,
                aperture_f_number: None,
                capture_timestamp: None,
                gps: None,
                user_caption: Some("Preserved Camera Optics".to_string()),
                recipe: updated_recipe.clone(),
                stock_id: Some(FilmStockId::Chrome64),
            };
            for (container, seeded) in [("jpeg", &seeded_jpeg), ("webp", &seeded_webp)] {
                let stamped =
                    re_stamp_encoded_photo_metadata(seeded.clone(), req.clone()).expect("restamp");
                let parsed = extract_source_photo_exif(&stamped, &FilmRecipe::default());
                assert_eq!(parsed.make, "Sony", "{container}/{lens_input}: Make");
                assert_eq!(parsed.model, "ILCE-7CR", "{container}/{lens_input}: Model");
                assert_eq!(
                    parsed.lens_model, "FE 24mm F2.8 G",
                    "{container}/{lens_input}: LensModel"
                );
                assert!(
                    (parsed.focal_length_mm - 6.9).abs() < FOCAL_MATCH_TOLERANCE,
                    "{container}/{lens_input}: physical FocalLength got {}",
                    parsed.focal_length_mm
                );
                assert_eq!(
                    parsed.focal_length_35mm_equiv, 24,
                    "{container}/{lens_input}: FocalLengthIn35mmFilm"
                );
                assert_eq!(
                    parsed.f_number,
                    Some((280, 100)),
                    "{container}/{lens_input}: FNumber"
                );
                assert_eq!(
                    parsed.date_time_original.as_deref(),
                    Some("2026:11:17 18:05:12"),
                    "{container}/{lens_input}: DateTimeOriginal"
                );
                assert_eq!(
                    extract_photo_user_caption(stamped.clone()).as_deref(),
                    Some("Preserved Camera Optics")
                );
                assert_eq!(
                    extract_recipe_from_photo_xmp(&stamped).unwrap().name,
                    "Sony Restamp"
                );
            }
        }
    }

    #[test]
    fn restamp_untagged_full_frame_containers_preserve_explicit_focal_length() {
        let img = RgbBuffer {
            width: 16,
            height: 16,
            pixels: vec![MID_GRAY_U8; 16 * 16 * RGB_CHANNELS],
        };
        let raw_jpeg = encode_jpeg(&img, PHOTO_QUALITY_BALANCED).expect("raw jpeg");
        let raw_webp =
            encode_webp_lossy(&img, PHOTO_QUALITY_BALANCED, WebpMetadata::default()).expect("webp");
        let fresh_full_frame_req = PhotoMetadataRestampRequest {
            make: String::new(),
            model: String::new(),
            lens_model: String::new(),
            shutter_speed_s: 1.0 / 125.0,
            iso: 400,
            focal_length_mm: 35.0,
            focal_length_35mm_equiv: 35,
            aperture_f_number: Some(2.0),
            capture_timestamp: None,
            gps: None,
            user_caption: None,
            recipe: FilmRecipe::default(),
            stock_id: None,
        };
        for (container, raw) in [("jpeg", raw_jpeg), ("webp", raw_webp)] {
            let stamped =
                re_stamp_encoded_photo_metadata(raw, fresh_full_frame_req.clone()).expect("fresh");
            let parsed = extract_source_photo_exif(&stamped, &FilmRecipe::default());
            assert_eq!(parsed.make, "Filmic", "{container}: default Make");
            assert_eq!(parsed.model, "Filmic", "{container}: default Model");
            assert!(
                (parsed.focal_length_mm - 35.0).abs() < FOCAL_MATCH_TOLERANCE,
                "{container}: fresh full-frame FocalLength got {}",
                parsed.focal_length_mm
            );
            assert_eq!(parsed.focal_length_35mm_equiv, 35);
        }
    }

    fn build_png_chunk(chunk_type: [u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(12 + data.len());
        out.extend_from_slice(&u32::try_from(data.len()).expect("len").to_be_bytes());
        out.extend_from_slice(&chunk_type);
        out.extend_from_slice(data);
        // CRC-32 placeholder (tests validate chunk filtering and ICC preservation).
        out.extend_from_slice(&0_u32.to_be_bytes());
        out
    }

    #[test]
    fn strip_metadata_for_share_removes_gps_exif_xmp_com_for_jpeg_and_webp() {
        let img = RgbBuffer {
            width: 16,
            height: 16,
            pixels: vec![MID_GRAY_U8; 16 * 16 * RGB_CHANNELS],
        };
        let gps = GpsCoordinates::new(47.3769, 8.5417, Some(408.0)).expect("gps");
        let recipe = FilmRecipe {
            name: "Private Location Shot".to_string(),
            ..FilmRecipe::default()
        };
        let req = PhotoMetadataRestampRequest {
            make: "SecretMake".to_string(),
            model: "SecretModel".to_string(),
            lens_model: "35mm".to_string(),
            shutter_speed_s: 1.0 / 125.0,
            iso: 400,
            focal_length_mm: 35.0,
            focal_length_35mm_equiv: 35,
            aperture_f_number: Some(2.0),
            capture_timestamp: None,
            gps: Some(gps),
            user_caption: Some("Home Address".to_string()),
            recipe,
            stock_id: Some(FilmStockId::Standard),
        };

        // 1. JPEG: EXIF + GPS + XMP + COM stripped, ICC_PROFILE survives, still decodes.
        let jpeg_base = encode_jpeg(&img, PHOTO_QUALITY_BALANCED).expect("jpeg");
        let jpeg_stamped =
            re_stamp_encoded_photo_metadata(jpeg_base, req.clone()).expect("restamp jpeg");
        let jpeg_with_com = img_meta::inject_jpeg_comment(&jpeg_stamped, "FILMIC-BORDER:TEST");
        assert!(extract_gps_from_photo_xmp(&jpeg_with_com).is_some());
        assert_ne!(
            img_meta::extract_jpeg_comments(&jpeg_with_com),
            Vec::<String>::new()
        );
        assert!(img_codecs::extract_jpeg_icc_profile(&jpeg_with_com).is_some());

        let jpeg_clean = strip_metadata_for_share(jpeg_with_com).expect("scrub jpeg");
        assert!(extract_gps_from_photo_xmp(&jpeg_clean).is_none());
        assert!(extract_recipe_from_photo_xmp(&jpeg_clean).is_err());
        assert!(img_codecs::extract_jpeg_exif_tiff(&jpeg_clean).is_none());
        assert_eq!(
            img_meta::extract_jpeg_comments(&jpeg_clean),
            Vec::<String>::new()
        );
        assert!(img_codecs::extract_jpeg_icc_profile(&jpeg_clean).is_some());
        assert!(image::load_from_memory(&jpeg_clean).is_ok());

        // 2. WebP: EXIF + XMP stripped, VP8X flags cleared, ICCP survives, still decodes.
        let webp_base = encode_webp_lossy(
            &img,
            PHOTO_QUALITY_BALANCED,
            WebpMetadata {
                icc_profile: Some(img_codecs::SRGB_ICC_PROFILE),
                exif_tiff: None,
                xmp: None,
            },
        )
        .expect("webp");
        let webp_stamped = re_stamp_encoded_photo_metadata(webp_base, req).expect("restamp webp");
        assert!(img_codecs::extract_webp_exif_tiff(&webp_stamped).is_some());
        assert!(img_codecs::extract_webp_xmp_packet(&webp_stamped).is_some());
        assert!(img_codecs::extract_webp_icc_profile(&webp_stamped).is_some());

        let webp_clean = strip_metadata_for_share(webp_stamped).expect("scrub webp");
        assert!(img_codecs::extract_webp_exif_tiff(&webp_clean).is_none());
        assert!(img_codecs::extract_webp_xmp_packet(&webp_clean).is_none());
        assert!(img_codecs::extract_webp_icc_profile(&webp_clean).is_some());
        assert_eq!(
            u32::from_le_bytes([webp_clean[4], webp_clean[5], webp_clean[6], webp_clean[7]])
                as usize
                + 8,
            webp_clean.len()
        );
        assert!(image::load_from_memory(&webp_clean).is_ok());
    }

    #[test]
    fn strip_metadata_for_share_removes_metadata_for_png_and_jxl_and_preserves_icc() {
        let img = RgbBuffer {
            width: 16,
            height: 16,
            pixels: vec![MID_GRAY_U8; 16 * 16 * RGB_CHANNELS],
        };

        // 1. PNG: eXIf, tEXt, iTXt, zTXt, tIME stripped while iCCP & IDAT/IEND survive.
        let mut png_bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut png_bytes, img.width, img.height);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header().expect("png header");
            writer.write_image_data(&img.pixels).expect("png pixels");
        }
        // Splice iCCP + eXIf + tEXt + tIME right after IHDR (byte 33).
        let ihdr_end = 8 + 12 + 13;
        let mut crafted_png = Vec::new();
        crafted_png.extend_from_slice(&png_bytes[..ihdr_end]);
        crafted_png.extend_from_slice(&build_png_chunk(*b"iCCP", b"sRGB\0\0payload"));
        crafted_png.extend_from_slice(&build_png_chunk(*b"eXIf", b"II*\0gps-secret"));
        crafted_png.extend_from_slice(&build_png_chunk(*b"tEXt", b"Comment\0secret"));
        crafted_png.extend_from_slice(&build_png_chunk(*b"iTXt", b"XML:com.adobe.xmp\0secret"));
        crafted_png.extend_from_slice(&build_png_chunk(*b"tIME", &[0x07, 0xEA, 11, 24, 4, 30, 0]));
        crafted_png.extend_from_slice(&png_bytes[ihdr_end..]);

        let png_clean = strip_metadata_for_share(crafted_png).expect("scrub png");
        assert!(png_clean.windows(4).any(|w| w == b"iCCP"));
        assert!(!png_clean.windows(4).any(|w| w == b"eXIf"));
        assert!(!png_clean.windows(4).any(|w| w == b"tEXt"));
        assert!(!png_clean.windows(4).any(|w| w == b"iTXt"));
        assert!(!png_clean.windows(4).any(|w| w == b"tIME"));
        assert!(png_clean.windows(4).any(|w| w == b"IDAT"));

        // 2. JXL container: Exif & xml  boxes stripped while jxlc & colr survive.
        let jxl = img_codecs::encode_rgb8_photo(
            img_codecs::Rgb8Image {
                pixels: &img.pixels,
                width: img.width,
                height: img.height,
            },
            &img_codecs::PhotoEncodeRequest {
                format: img_codecs::PhotoDeliveryFormat::Jxl,
                quality: 90,
                metadata: img_codecs::PhotoMetadataPayloads {
                    exif_tiff: Some(b"II\x2A\x00\x08\x00\x00\x00"),
                    xmp_packet: Some(b"<x:xmpmeta/>"),
                    icc_profile: Some(img_codecs::SRGB_ICC_PROFILE),
                },
            },
        )
        .expect("jxl encode");
        assert!(img_codecs::extract_jxl_exif_tiff(&jxl).is_some());
        assert!(img_codecs::extract_jxl_xmp_packet(&jxl).is_some());
        let jxl_clean = strip_metadata_for_share(jxl).expect("scrub jxl");
        assert!(img_codecs::extract_jxl_exif_tiff(&jxl_clean).is_none());
        assert!(img_codecs::extract_jxl_xmp_packet(&jxl_clean).is_none());
        assert!(img_codecs::decode_jxl_raw_rgb8(&jxl_clean).is_ok());
    }

    #[test]
    fn format_gps_dms_and_iso6709_handle_hemispheres_carries_and_padding() {
        assert_eq!(
            format_gps_dms(47.376_389, 8.548_056),
            "47°22'35\"N 8°32'53\"E"
        );
        assert_eq!(
            format_gps_dms_with_altitude(47.376_389, 8.548_056, Some(408.2)),
            "47°22'35\"N 8°32'53\"E 408m"
        );
        assert_eq!(
            format_gps_dms(-33.8688, -151.2093),
            "33°52'8\"S 151°12'33\"W"
        );
        // Sexagesimal carry: 12°59'59.99" -> 13°0'0".
        assert_eq!(format_gps_dms(12.999_999, 0.0), "13°0'0\"N 0°0'0\"E");

        assert_eq!(
            format_gps_iso6709(47.3769, 8.5417, Some(408.0)),
            "+47.376900+008.541700+408.0/"
        );
        assert_eq!(
            format_gps_iso6709(5.5, -3.25, None),
            "+05.500000-003.250000/"
        );
        assert_eq!(
            format_gps_iso6709(-33.8688, 151.2093, Some(-15.5)),
            "-33.868800+151.209300-15.5/"
        );
    }
}
