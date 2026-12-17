//! Multi-container EXIF/TIFF/GPS reader delegating Little-Endian (`II*\0`) and Big-Endian
//! (`MM\0*`) TIFF parsing to [`img_meta`], plus Adobe XMP recipe/GPS packet extraction (`S6`).

use std::borrow::Cow;

use img_meta::{TiffCaptureExifFields, TiffIfdScope};

use super::{
    DEFAULT_DEVELOPED_ORIENTATION, EXIF_APP1_HEADER, JPEG_APP1_MARKER, MAX_TIFF_XMP_TAG_BYTES,
    PhotoExifMetadata, TAG_FOCAL_LENGTH_35MM, TAG_XMP, next_jpeg_segment,
    timestamp::CaptureTimestamp, webp::extract_webp_exif_tiff,
};
use crate::{
    capture::{
        error::{CaptureError, CaptureErrorKind},
        gps::GpsCoordinates,
    },
    constants::{JPEG_SOI_MARKER, TIFF_BE_HEADER, TIFF_LE_HEADER},
    recipe::FilmRecipe,
};

mod xmp;

pub use xmp::{
    CustomLutXmpIdentity, extract_custom_lut_identity_from_photo_xmp, extract_gps_from_photo_xmp,
    extract_recipe_from_photo_xmp, extract_user_caption_from_photo_xmp,
    import_recipe_from_photo_file,
};

/// JPEG marker prefix byte (`0xFF`).
const JPEG_MARKER_PREFIX: u8 = 0xFF;

pub(super) fn trim_trailing_nuls(mut bytes: &[u8]) -> &[u8] {
    while let Some((&0, prefix)) = bytes.split_last() {
        bytes = prefix;
    }
    bytes
}

/// Extracts the raw `TAG_XMP` (`0x02BC`) byte slice from IFD0 of a Little-Endian or Big-Endian
/// TIFF/DNG buffer in $O(1)$, trimming any trailing NUL padding bytes.
#[must_use]
pub fn extract_tiff_ifd0_xmp_slice(tiff: &[u8]) -> Option<&[u8]> {
    if !(tiff.starts_with(TIFF_LE_HEADER) || tiff.starts_with(TIFF_BE_HEADER)) {
        return None;
    }
    match img_meta::extract_tiff_ifd0_tag_bytes(tiff, TAG_XMP, MAX_TIFF_XMP_TAG_BYTES) {
        Ok(Some(raw)) => {
            let trimmed = trim_trailing_nuls(raw);
            (!trimmed.is_empty()).then_some(trimmed)
        }
        Ok(None) => None,
        Err(err) => {
            log::debug!("img_meta::extract_tiff_ifd0_tag_bytes(XMP) skipped: {err}");
            None
        }
    }
}

fn find_exif_tiff_slice(jpeg_bytes: &[u8]) -> Option<&[u8]> {
    let mut offset = JPEG_SOI_MARKER.len();
    while let Some((marker, payload, next_offset)) = next_jpeg_segment(jpeg_bytes, offset) {
        if [JPEG_MARKER_PREFIX, marker] == JPEG_APP1_MARKER
            && let Some(tiff) = payload.strip_prefix(EXIF_APP1_HEADER)
        {
            return Some(tiff);
        }
        offset = next_offset;
    }
    None
}

// SAFETY-OF-CAST: u32 rational numerator/denominator converted to f32 for focal length in mm.
#[expect(
    clippy::cast_precision_loss,
    reason = "u32 rational numerator/denominator converted to f32 for focal length in mm"
)]
fn rational_to_focal_mm(num: u32, den: u32) -> f32 {
    (num as f32) / (den as f32)
}

fn has_non_gps_tag(tiff: &[u8], target_tag: u16) -> bool {
    match img_meta::parse_tiff_ifd_tags(tiff) {
        Ok(tags) => tags
            .iter()
            .any(|entry| entry.scope != TiffIfdScope::GpsIfd && entry.tag == target_tag),
        Err(err) => {
            log::debug!("img_meta::parse_tiff_ifd_tags tag check failed: {err}");
            false
        }
    }
}

fn apply_capture_exif_fields(
    tiff: &[u8],
    fields: TiffCaptureExifFields,
    meta: &mut PhotoExifMetadata,
) {
    if let Some(make) = fields.make {
        meta.make = make;
    }
    if let Some(model) = fields.model {
        meta.model = model;
    }
    if let Some(lens) = fields.lens {
        meta.lens_model = lens;
    }
    if let Some((num, den)) = fields.exposure_time {
        meta.exposure_time_num = num;
        meta.exposure_time_den = den;
    }
    if let Some(iso) = fields.iso {
        meta.iso_speed = u16::try_from(iso).unwrap_or(u16::MAX);
        if iso > u32::from(u16::MAX) {
            meta.recommended_exposure_index = Some(iso);
        }
    }
    if let Some(rei) = fields.recommended_exposure_index {
        meta.recommended_exposure_index = Some(rei);
    }
    if let Some((num, den)) = fields.focal_length {
        meta.focal_length_mm = rational_to_focal_mm(num, den);
    }
    if let Some(focal_35) = fields.focal_length_35mm {
        meta.focal_length_35mm_equiv = focal_35;
    } else if has_non_gps_tag(tiff, TAG_FOCAL_LENGTH_35MM) {
        meta.focal_length_35mm_equiv = 0;
    }
    if let Some(orientation) = fields.orientation {
        meta.orientation = orientation;
    }
    if let Some(f_num) = fields.f_number {
        meta.f_number = Some(f_num);
    }
    if let Some(max_f) = fields.max_aperture_f_number {
        meta.max_aperture_f_number = Some(max_f);
    }
    if let Some(dt) = fields.datetime_original {
        meta.date_time_original = Some(dt);
    }
    if let Some(off) = fields.offset_time_original {
        meta.offset_time_original = Some(off);
    }
    if let Some(subsec) = fields.subsec_time_original {
        meta.subsec_time_original = Some(subsec);
    }
    if let Some(dz) = fields.digital_zoom_ratio {
        meta.digital_zoom_ratio = Some(dz);
    }
    if let Some(bias) = fields.exposure_bias {
        meta.exposure_bias_ev = Some(bias);
    }
    if let Some(wb) = fields.white_balance {
        meta.white_balance = Some(wb);
    }
    if let Some(lens_make) = fields.lens_make {
        meta.lens_make = Some(lens_make);
    }
    if let Some(lens_spec) = fields.lens_specification {
        meta.lens_specification = Some(lens_spec);
    }
    if let Some(flash) = fields.flash {
        meta.flash = Some(flash);
    }
    if let Some(metering) = fields.metering_mode {
        meta.metering_mode = Some(metering);
    }
    if let Some(program) = fields.exposure_program {
        meta.exposure_program = Some(program);
    }
    if let Some(mode) = fields.exposure_mode {
        meta.exposure_mode = Some(mode);
    }
    if let Some(px) = fields.pixel_x_dimension {
        meta.pixel_x_dimension = Some(px);
    }
    if let Some(py) = fields.pixel_y_dimension {
        meta.pixel_y_dimension = Some(py);
    }
    if let Some(gps) = fields.gps {
        match GpsCoordinates::new(gps.latitude_deg, gps.longitude_deg, gps.altitude_m) {
            Ok(coords) => meta.gps = Some(coords),
            Err(err) => log::debug!("skipping invalid EXIF GPS coordinates: {err}"),
        }
    }
}

/// Parses the embedded APP1 `Exif\0\0` segment (either Little-Endian `II*\0` or Big-Endian
/// `MM\0*`) from `jpeg_bytes` into [`PhotoExifMetadata`].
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
    parse_tiff_exif_metadata(tiff)
}

/// Overlays any camera EXIF fields actually present in `tiff` (IFD0 + `SubIFDs` + Exif `SubIFD` +
/// GPS `SubIFD`) onto `meta`, leaving missing tags at `meta`'s caller-supplied defaults. Returns
/// `false` if `tiff` does not start with a valid TIFF header + IFD0.
pub fn overlay_tiff_capture_exif(tiff: &[u8], meta: &mut PhotoExifMetadata) -> bool {
    let fields = match img_meta::parse_tiff_capture_exif_fields(tiff) {
        Ok(fields) => fields,
        Err(err) => {
            log::debug!("img_meta::parse_tiff_capture_exif_fields skipped: {err}");
            return false;
        }
    };
    apply_capture_exif_fields(tiff, fields, meta);
    true
}

/// Parses camera [`PhotoExifMetadata`] from a little- or big-endian TIFF/DNG byte stream (or any
/// prefix of one that contains IFD0 and its Exif sub-IFD, such as a DNG header without strips).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Decode`] for an unsupported/truncated TIFF header or IFD0 offset.
pub fn parse_tiff_exif_metadata(tiff: &[u8]) -> Result<PhotoExifMetadata, CaptureError> {
    let fields = img_meta::parse_tiff_capture_exif_fields(tiff).map_err(|err| {
        CaptureError::new(
            CaptureErrorKind::Decode,
            format!("invalid or truncated TIFF EXIF segment: {err}"),
        )
    })?;
    let mut meta = PhotoExifMetadata::default();
    apply_capture_exif_fields(tiff, fields, &mut meta);
    Ok(meta)
}

fn extract_container_tiff(source_bytes: &[u8]) -> Option<Cow<'_, [u8]>> {
    if source_bytes.starts_with(&JPEG_SOI_MARKER) {
        return find_exif_tiff_slice(source_bytes).map(Cow::Borrowed);
    }
    img_meta::extract_container_exif_tiff(source_bytes)
        .or_else(|| extract_webp_exif_tiff(source_bytes).map(Cow::Owned))
        .or_else(|| crate::pipeline::jxl::extract_jxl_exif_tiff(source_bytes).map(Cow::Owned))
}

fn finalize_extracted_exif(meta: &mut PhotoExifMetadata, source_bytes: &[u8]) {
    meta.orientation = DEFAULT_DEVELOPED_ORIENTATION;
    if meta.gps.is_none() {
        meta.gps = extract_gps_from_photo_xmp(source_bytes);
    }
}

/// Overlays camera EXIF tags actually present in `source_bytes` (JPEG `APP1 Exif`, WebP `EXIF`,
/// JPEG XL `Exif`/`brob`, PNG `eXIf`, or LE/BE TIFF/DNG/RAW container) onto `meta`, leaving
/// missing tags untouched at `meta`'s caller-supplied defaults and normalizing
/// `meta.orientation = DEFAULT_DEVELOPED_ORIENTATION`.
pub fn overlay_source_bytes_capture_exif(
    source_bytes: &[u8],
    meta: &mut PhotoExifMetadata,
) -> bool {
    let Some(tiff) = extract_container_tiff(source_bytes) else {
        return false;
    };
    if !overlay_tiff_capture_exif(&tiff, meta) {
        return false;
    }
    meta.orientation = DEFAULT_DEVELOPED_ORIENTATION;
    true
}

/// Extracts camera [`PhotoExifMetadata`] from a source JPEG, WebP, JPEG XL, PNG, DNG, or TIFF
/// container (preserving `Make`, `Model`, `LensModel`, `ExposureTime`, `ISO`, `FocalLength`,
/// `FocalLengthIn35mmFilm`, `FNumber` / `ApertureValue`, `MaxApertureValue`, and `GPS`), falling
/// back to `recipe` defaults with upright `orientation = 1`.
#[must_use]
pub fn extract_source_photo_exif(source_bytes: &[u8], recipe: &FilmRecipe) -> PhotoExifMetadata {
    if let Ok(mut jpeg_meta) = parse_jpeg_exif_metadata(source_bytes) {
        finalize_extracted_exif(&mut jpeg_meta, source_bytes);
        return jpeg_meta;
    }
    if let Some(container_tiff) = extract_webp_exif_tiff(source_bytes)
        .or_else(|| crate::pipeline::jxl::extract_jxl_exif_tiff(source_bytes))
        && let Ok(mut container_meta) = parse_tiff_exif_metadata(&container_tiff)
    {
        finalize_extracted_exif(&mut container_meta, source_bytes);
        return container_meta;
    }
    if let Some(container_tiff) = img_meta::extract_container_exif_tiff(source_bytes) {
        let mut meta = PhotoExifMetadata::from_recipe_and_camera(recipe, None, None);
        if overlay_tiff_capture_exif(&container_tiff, &mut meta) {
            finalize_extracted_exif(&mut meta, source_bytes);
            return meta;
        }
    }
    let mut fallback = PhotoExifMetadata::from_recipe_and_camera(recipe, None, None);
    fallback.gps = extract_gps_from_photo_xmp(source_bytes);
    fallback
}

fn read_capture_timestamp_from_tiff(tiff: &[u8]) -> Option<CaptureTimestamp> {
    let fields = match img_meta::parse_tiff_capture_exif_fields(tiff) {
        Ok(fields) => fields,
        Err(err) => {
            log::debug!("img_meta::parse_tiff_capture_exif_fields timestamp skipped: {err}");
            return None;
        }
    };
    let datetime = fields.datetime_original.or(fields.datetime)?;
    CaptureTimestamp::from_exif_fields(
        &datetime,
        fields.offset_time_original.as_deref(),
        fields.subsec_time_original.as_deref(),
    )
}

/// Reads the capture instant (`DateTimeOriginal` in local civil time + `OffsetTimeOriginal` +
/// `SubSecTimeOriginal`, falling back to IFD0 `DateTime`) from a JPEG, WebP, JPEG XL, PNG, or
/// TIFF/DNG buffer.
#[must_use]
pub fn extract_capture_timestamp_from_photo(bytes: &[u8]) -> Option<CaptureTimestamp> {
    let tiff = extract_container_tiff(bytes)?;
    read_capture_timestamp_from_tiff(&tiff)
}
