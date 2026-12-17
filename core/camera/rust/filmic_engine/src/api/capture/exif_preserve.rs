//! Source EXIF & `CaptureAcquisition` extraction helpers ensuring `FNumber` (`0x829D`),
//! `ApertureValue` (`0x9202`), `MaxApertureValue` (`0x9205`), and camera optics tags are
//! preserved across `HardwareJpeg`, single RAW, burst merges, HDR brackets, multi-exposure
//! composites, and merged DNG outputs (`B4`, `B5`, `B9`).
//!
//! NOTE: Never declare `const` items inside `src/api/**` (`flutter_rust_bridge` 2.8 exports every
//! `const` in `src/api/**` as a broken getter); import constants from domain modules instead.

use std::{fs::File, io::Read, path::Path};

use crate::{
    api::RawMetadataInfo,
    capture::{
        exif_xmp::{
            DEFAULT_DEVELOPED_ORIENTATION, DEFAULT_EXIF_IDENTITY, PhotoExifMetadata,
            overlay_source_bytes_capture_exif, overlay_tiff_capture_exif,
        },
        gps::GpsCoordinates,
    },
    constants::DNG_EXIF_HEADER_READ_BYTES,
    pipeline::dng::CaptureAcquisition,
    recipe::FilmRecipe,
};

/// Overlays camera Exif tags from a single source buffer (`JPEG`, `WebP`, `DNG`, or `RAW`) onto
/// a recipe-seeded [`PhotoExifMetadata`], returning `Some(meta)` when any container EXIF was found.
pub(super) fn extract_source_exif_for_recipe(
    bytes: &[u8],
    recipe: &FilmRecipe,
    raw_metadata: Option<&RawMetadataInfo>,
) -> Option<PhotoExifMetadata> {
    let mut exif = PhotoExifMetadata::from_recipe_and_camera(
        recipe,
        raw_metadata.map(|m| m.make.as_str()),
        raw_metadata.map(|m| m.model.as_str()),
    );
    if overlay_source_bytes_capture_exif(bytes, &mut exif) {
        Some(exif)
    } else {
        None
    }
}

/// Scans an ordered list of burst / HDR / multi-exposure frame buffers and extracts the primary
/// [`PhotoExifMetadata`], backfilling `f_number` / `max_aperture_f_number` from any sibling frame
/// if frame 0 omitted aperture metadata.
pub(super) fn extract_multi_frame_exif(
    frames: &[Vec<u8>],
    recipe: &FilmRecipe,
    raw_metadata: Option<&RawMetadataInfo>,
) -> Option<PhotoExifMetadata> {
    let mut resolved: Option<PhotoExifMetadata> = None;
    for bytes in frames {
        if let Some(frame_exif) = extract_source_exif_for_recipe(bytes, recipe, raw_metadata) {
            match &mut resolved {
                None => resolved = Some(frame_exif),
                Some(primary) => {
                    if primary.f_number.is_none() && frame_exif.f_number.is_some() {
                        primary.f_number = frame_exif.f_number;
                    }
                    if primary.max_aperture_f_number.is_none()
                        && frame_exif.max_aperture_f_number.is_some()
                    {
                        primary.max_aperture_f_number = frame_exif.max_aperture_f_number;
                    }
                    if primary.gps.is_none() && frame_exif.gps.is_some() {
                        primary.gps = frame_exif.gps;
                    }
                }
            }
            if resolved.as_ref().is_some_and(|e| {
                e.f_number.is_some() && e.max_aperture_f_number.is_some() && e.gps.is_some()
            }) {
                break;
            }
        }
    }
    resolved
}

/// Builds `(CaptureAcquisition, Option<String>, Option<String>)` (`(acquisition, make, model)`)
/// from an optional extracted [`PhotoExifMetadata`] and [`RawMetadataInfo`] for merged DNG writers.
pub(super) fn merged_dng_acquisition_and_camera(
    source_exif: Option<&PhotoExifMetadata>,
    raw_metadata: Option<&RawMetadataInfo>,
) -> (CaptureAcquisition, Option<String>, Option<String>) {
    let acquisition = source_exif
        .map(crate::pipeline::dng::acquisition_from_photo_exif)
        .unwrap_or_default();
    let non_default = |s: &str| {
        let trimmed = s.trim();
        (!trimmed.is_empty() && trimmed != DEFAULT_EXIF_IDENTITY).then(|| trimmed.to_string())
    };
    let make = source_exif
        .and_then(|e| non_default(&e.make))
        .or_else(|| raw_metadata.and_then(|m| non_default(&m.make)));
    let model = source_exif
        .and_then(|e| non_default(&e.model))
        .or_else(|| raw_metadata.and_then(|m| non_default(&m.model)));
    (acquisition, make, model)
}

/// Resolves the final delivered [`PhotoExifMetadata`] for `develop_and_write` across both
/// `CaptureTier::Raw` and `CaptureTier::HardwareJpeg`, never wiping source `FNumber`!
pub(super) fn resolve_developed_capture_exif(
    recipe: &FilmRecipe,
    raw_metadata: Option<&RawMetadataInfo>,
    source_exif_bytes: Option<&[u8]>,
    source_dng_path: Option<&str>,
    gps: Option<GpsCoordinates>,
) -> PhotoExifMetadata {
    let mut exif = PhotoExifMetadata::from_recipe_and_camera(
        recipe,
        raw_metadata.map(|m| m.make.as_str()),
        raw_metadata.map(|m| m.model.as_str()),
    );
    let mut overlaid = false;
    if let Some(bytes) = source_exif_bytes {
        overlaid = overlay_source_bytes_capture_exif(bytes, &mut exif);
    }
    if (!overlaid || exif.f_number.is_none())
        && let Some(src_dng) = source_dng_path
    {
        read_dng_capture_exif(Path::new(src_dng), &mut exif);
    }
    exif.orientation = DEFAULT_DEVELOPED_ORIENTATION;
    exif.gps = gps;
    exif
}

fn read_dng_capture_exif(path: &Path, exif: &mut PhotoExifMetadata) {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(err) => {
            log::debug!("DNG Exif read skipped for {}: {err}", path.display());
            return;
        }
    };
    let mut header = Vec::new();
    if let Err(err) = file
        .take(DNG_EXIF_HEADER_READ_BYTES)
        .read_to_end(&mut header)
    {
        log::debug!("DNG Exif header read failed for {}: {err}", path.display());
        return;
    }
    if overlay_tiff_capture_exif(&header, exif) {
        exif.orientation = DEFAULT_DEVELOPED_ORIENTATION;
    }
}
