//! FFI for the shooting experience: orientation, lens routing, framing plans, and developing
//! captured negatives (single frames and bursts) into finished JPEGs.

use std::path::Path;
#[cfg(test)]
use std::{
    fs::File,
    io::{BufWriter, Cursor},
};

#[cfg(test)]
use image::ImageFormat;
use serde::{Deserialize, Serialize};

use super::manifest::DevelopedFrameManifest;
#[cfg(test)]
use crate::pipeline::{
    RgbBuffer,
    dng::{DngExportOptions, export_dng_with_options},
};
pub use crate::{
    capture::{
        af_tracking::{
            AfTrackingMode, AfTrackingRequest, AfTrackingUpdate, HardwareFaceRect,
            TrackedSubjectKind,
        },
        exif_xmp::{
            CaptureTimestamp, embed_jpeg_exif_and_recipe_xmp, extract_recipe_from_photo_xmp,
            import_recipe_from_photo_file, parse_jpeg_exif_metadata,
        },
        focus_zone::DepthOfFieldZone,
        gps::{GpsCoordinates, GpsTaggingMode},
        orientation::{HorizonLevelMode, HorizonLevelState},
        view_transform::{PreviewFit, SensorRegion, ViewPoint, ViewTransform},
    },
    color_science::photo_encoder::{PhotoDeliveryFormat, PhotoQualityPreset},
    pipeline::{
        dng::{ArchivalDngOutcome, ArchivalDngReport},
        multi_exposure::{
            BorderCoveragePolicy, EvCompensationMode, MultiExposureBlendMode, MultiExposureConfig,
            RegistrationMode,
        },
    },
    roll_character::{FilmExpiry, PushPull, RollCharacter},
    video_pipeline::{
        LogTransferKind, Mp4ColrBox, VideoBenchmarkReport, VideoModeSpec, VideoTemporalSmoother,
        VideoTemporalState, benchmark_video_grading_mode, build_mp4_colr_box_10bit,
        default_180_degree_shutter_denominator, develop_log_clip_frames,
        develop_log_frame_10bit_to_graded_rgb8, encode_linear_srgb_to_aces_cct_10bit,
        grade_video_frame_rgb, next_video_frame_grain_seed, prepare_video_frame_recipe,
    },
};
use crate::{
    capture::{
        error::{CaptureError, CaptureErrorKind},
        exif_xmp::extract_capture_timestamp_from_photo,
        finishing::{CaptureFinishing, FinishingPlan, JpegQuality, plan_finishing},
        lens::{LensRoute, PhysicalCamera},
        orientation::{CaptureOrientation, GravityVector, LensFacing},
        transform::{PixelSize, TiffOrientation},
    },
    color_science::aces_cct,
    constants::Stopwatch,
    pipeline::{
        multi_exposure::{composite_raw_mosaics, composite_rgb_buffers},
        negative::{extract_dng_tiff_orientation, merge_mosaics},
    },
    presets::FilmStockId,
    recipe::{FilmRecipe, sanitize_recipe},
};

mod exif_preserve;
pub mod metadata_edit;
mod multi_frame;
mod pipeline;
mod share_strip;

pub use metadata_edit::{
    PhotoMetadataRestampRequest, delete_staged_share_file, extract_photo_user_caption,
    format_gps_dms, format_gps_dms_with_altitude, format_gps_iso6709, parse_user_capture_timestamp,
    parse_user_gps_coordinates, re_stamp_dng_metadata, re_stamp_dng_metadata_with_timestamp,
    re_stamp_encoded_photo_metadata, scrub_dng_metadata_for_share,
    scrub_video_location_file_for_share, scrub_video_location_for_share,
    scrub_video_metadata_for_share, stage_scrubbed_video_file_for_share, strip_metadata_for_share,
    strip_photo_location_for_share, sweep_expired_staged_share_files,
};
pub(crate) use multi_frame::merge_and_develop_burst_raw_impl;
use multi_frame::{
    decode_aligned_multi_exposure_rgb_frames, try_decode_homogeneous_multi_exposure_mosaics,
};
use pipeline::{
    CaptureSource, DeliverySettings, EncodedCapturePayload, OutputTarget,
    decode_mosaic_and_metadata, develop_and_write, extract_exif_prefix_bytes, read_file,
};

/// How the delivered photo was produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CaptureTier {
    /// Developed from the RAW/DNG negative.
    Raw,
    /// Developed from the camera's hardware JPEG (the device offered no RAW).
    HardwareJpeg,
}

/// Result of developing a capture into a JPEG or `WebP` file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DevelopedCaptureFile {
    /// Path of the written photo (JPEG or `WebP`, see [`DeliveredCaptureFile::delivery_format`]).
    pub output_jpeg_path: String,
    /// Path of the DNG negative written by this call (merged bursts), if any.
    pub output_dng_path: Option<String>,
    /// Graded preview JPEG (long edge at most 1080 px).
    pub preview_jpeg_bytes: Vec<u8>,
    /// Ungraded preview JPEG of the same framing, for before/after.
    pub ungraded_preview_jpeg_bytes: Vec<u8>,
    /// Source tier of the photo.
    pub tier: CaptureTier,
    /// Framing and size decisions applied to the JPEG.
    pub plan: FinishingPlan,
    /// Roll-index manifest of the developed frame.
    pub manifest: DevelopedFrameManifest,
    /// Exposure offset (EV) added to the recipe by the preview match
    /// ([`CaptureFinishing::preview_exposure_match`]); `0.0` when no match was requested or
    /// needed. The recipe embedded in the JPEG already includes it.
    pub exposure_match_ev: f32,
    /// Contrast offset added to `recipe.contrast` by the preview tone match
    /// ([`crate::capture::finishing::PreviewExposureMatch::target_luma_std_ire`]); `0.0` when
    /// omitted or already matched. The recipe embedded in the JPEG already includes it.
    #[serde(default)]
    pub contrast_match_delta: f32,
}

/// Result of the delivery-aware develop APIs: the developed file plus its delivery metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeliveredCaptureFile {
    /// The developed photo, previews, plan, and manifest.
    pub developed: DevelopedCaptureFile,
    /// Container format of the written photo.
    pub delivery_format: PhotoDeliveryFormat,
    /// Capture instant + UTC offset embedded as EXIF `DateTimeOriginal` / `OffsetTimeOriginal`
    /// (the same value names the `FMC_YYYYMMDD_HHMMSS` stem via [`format_fmc_capture_stem`]).
    pub capture_timestamp: Option<CaptureTimestamp>,
    /// Off-shutter lossless archival of the staged source DNG, when one was developed.
    pub source_dng_archival: Option<ArchivalDngReport>,
}

/// Delivery format, quality, and capture timestamp of a developed photo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureDeliveryOptions {
    /// Container format (JPEG by default).
    pub format: PhotoDeliveryFormat,
    /// Encoder quality (`1..=100`; JPEG switches to 4:4:4 chroma at `>= 95`).
    pub quality: u8,
    /// Capture instant + UTC offset; when `None`, the timestamp embedded in the source negative
    /// (`DateTimeOriginal` + `OffsetTimeOriginal`) is preserved.
    pub capture_timestamp: Option<CaptureTimestamp>,
}

impl CaptureDeliveryOptions {
    /// JPEG delivery at `quality` that preserves the source negative's capture timestamp.
    #[flutter_rust_bridge::frb(ignore)]
    #[must_use]
    pub const fn jpeg(quality: u8) -> Self {
        Self {
            format: PhotoDeliveryFormat::Jpeg,
            quality,
            capture_timestamp: None,
        }
    }

    /// Delivery at `quality` inferring [`PhotoDeliveryFormat`] from `output_path`'s extension
    /// (`.webp` -> `Webp`, anything else -> `Jpeg`) and preserving the source capture timestamp.
    #[flutter_rust_bridge::frb(ignore)]
    #[must_use]
    pub fn from_output_path(output_path: &str, quality: u8) -> Self {
        Self {
            format: PhotoDeliveryFormat::from_path(output_path),
            quality,
            capture_timestamp: None,
        }
    }

    fn settings(self, source_bytes: Option<&[u8]>) -> Result<DeliverySettings, CaptureError> {
        Ok(DeliverySettings {
            format: self.format,
            quality: JpegQuality::new(self.quality)?,
            capture_timestamp: self
                .capture_timestamp
                .or_else(|| source_bytes.and_then(extract_capture_timestamp_from_photo)),
        })
    }
}

/// Privacy-preserving default GPS tagging mode ([`GpsTaggingMode::Off`]) shared by every
/// frontend.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn default_gps_tagging_mode() -> GpsTaggingMode {
    GpsTaggingMode::default()
}

/// Canonical media stem `FMC_YYYYMMDD_HHMMSS` (local civil time of `timestamp`), with a `_NN`
/// suffix for same-second burst frames (`sequence > 1`).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn format_fmc_capture_stem(timestamp: CaptureTimestamp, sequence: u32) -> String {
    crate::capture::exif_xmp::format_fmc_capture_stem(timestamp, sequence)
}

/// Capture timestamp embedded in a JPEG, WebP, or DNG buffer (`DateTimeOriginal` +
/// `OffsetTimeOriginal` + `SubSecTimeOriginal`), if any.
#[flutter_rust_bridge::frb(ignore)]
#[must_use]
pub fn read_capture_timestamp_from_photo_bytes(photo_bytes: &[u8]) -> Option<CaptureTimestamp> {
    extract_capture_timestamp_from_photo(photo_bytes)
}

/// File extension (no dot) of `format` (`"jpg"` / `"webp"` / `"jxl"`).
#[flutter_rust_bridge::frb(ignore)]
#[must_use]
pub fn photo_delivery_file_extension(format: PhotoDeliveryFormat) -> String {
    format.file_extension().to_owned()
}

/// MIME type of `format` (`"image/jpeg"` / `"image/webp"` / `"image/jxl"`).
#[flutter_rust_bridge::frb(ignore)]
#[must_use]
pub fn photo_delivery_mime_type(format: PhotoDeliveryFormat) -> String {
    format.mime_type().to_owned()
}

/// Losslessly recompresses the staged DNG negative at `path` in place (DNG 1.4 Deflate +
/// horizontal predictor; atomic rename; no-op for already compressed files) for background roll
/// archival.
///
/// # Errors
///
/// Returns `Io` for unreadable/unwritable files and `Decode` for malformed DNGs.
pub fn compress_dng_archival_lossless(path: String) -> Result<ArchivalDngReport, CaptureError> {
    let _photo_guard = crate::workload_priority::PhotoDevelopmentGuard::enter();
    crate::workload_priority::run_in_background_photo_pool(move || {
        crate::pipeline::dng::compress_dng_archival_lossless_file(Path::new(&path))
    })
}

/// Evaluates the complete electronic horizon / 2D plumb level state from a gravity sample.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn evaluate_horizon_level(
    gravity: GravityVector,
    previous: HorizonLevelState,
) -> HorizonLevelState {
    crate::capture::orientation::evaluate_horizon_level(gravity, previous)
}

/// TIFF/EXIF orientation for the DNG `Orientation` tag and the JPEG rotation.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if the sensor orientation is not 0/90/180/270.
#[flutter_rust_bridge::frb(sync)]
pub fn dng_tiff_orientation(
    sensor_orientation_degrees: u32,
    lens_facing: LensFacing,
    capture_orientation: CaptureOrientation,
) -> Result<TiffOrientation, CaptureError> {
    crate::capture::orientation::dng_tiff_orientation(
        sensor_orientation_degrees,
        lens_facing,
        capture_orientation,
    )
}

/// Routes a 35 mm-equivalent focal length to a physical camera, or `None` if unreachable.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] for a non-positive target or invalid optics.
#[flutter_rust_bridge::frb(sync)]
pub fn route_lens(
    target_focal_mm: f32,
    cameras: Vec<PhysicalCamera>,
) -> Result<Option<LensRoute>, CaptureError> {
    crate::capture::lens::route_lens(target_focal_mm, &cameras)
}

/// Device-specific lens-selector stops (each camera native plus 2× crops), widest first.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if a camera has invalid optics.
#[flutter_rust_bridge::frb(sync)]
pub fn plan_focal_stops(cameras: Vec<PhysicalCamera>) -> Result<Vec<LensRoute>, CaptureError> {
    crate::capture::lens::plan_focal_stops(&cameras)
}

/// Framing plan (viewfinder crop, sensor crop, output and preview sizes) for a sensor.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] for an empty sensor or invalid framing.
#[flutter_rust_bridge::frb(sync)]
pub fn plan_capture_framing(
    sensor_width: u32,
    sensor_height: u32,
    finishing: CaptureFinishing,
) -> Result<FinishingPlan, CaptureError> {
    plan_finishing(
        PixelSize {
            width: sensor_width,
            height: sensor_height,
        },
        finishing,
    )
}

/// Maps a normalized viewfinder tap (`point`) to a [`SensorRegion`] in sensor active-array space.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if the viewport/sensor dimensions, `point`,
/// `crop_factor`, `sensor_orientation_degrees`, or `region_half_size_norm` are invalid.
#[flutter_rust_bridge::frb(sync)]
pub fn map_view_point_to_sensor(
    point: ViewPoint,
    transform: ViewTransform,
) -> Result<SensorRegion, CaptureError> {
    crate::capture::view_transform::map_view_point_to_sensor(point, &transform)
}

/// Evaluates autofocus face and/or object subject tracking (`S5`) on an 8-bit RGB preview frame
/// and/or hardware Camera2 face rectangles.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn evaluate_af_subject_tracking(
    rgb_bytes: Vec<u8>,
    mut request: AfTrackingRequest,
) -> AfTrackingUpdate {
    if rgb_bytes.is_empty() {
        if let Some(native_arc) =
            crate::preview_buffer::latest_native_preview_rgb(request.width, request.height)
        {
            return crate::capture::af_tracking::evaluate_af_subject_tracking(
                &native_arc,
                &request,
            );
        }
        if let Some((latest_w, latest_h, native_arc)) =
            crate::preview_buffer::latest_native_preview_rgb_any()
        {
            request.width = latest_w;
            request.height = latest_h;
            return crate::capture::af_tracking::evaluate_af_subject_tracking(
                &native_arc,
                &request,
            );
        }
    }
    crate::capture::af_tracking::evaluate_af_subject_tracking(&rgb_bytes, &request)
}

/// Exports a 33³ `.cube` 3D LUT mapping `ACEScct` AP1 `[0.0, 1.0]` inputs to Rec.709 / sRGB
/// through `recipe` and `stock_id`.
///
/// # Errors
///
/// Returns a descriptive error string if LUT generation or validation fails.
#[flutter_rust_bridge::frb(sync)]
pub fn export_aces_cct_look_cube_lut(
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    title: String,
) -> Result<String, String> {
    aces_cct::export_aces_cct_look_cube_lut(&recipe, stock_id, &title)
}

/// Applies deterministic [`RollCharacter`] adjustments (batch seed, film expiry, push/pull,
/// and frame-1 authentic leader fog) to `base` and returns the sanitized [`FilmRecipe`].
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn apply_roll_character(
    base: FilmRecipe,
    character: RollCharacter,
    frame_index_one_based: u32,
) -> FilmRecipe {
    crate::roll_character::apply_roll_character(&base, &character, frame_index_one_based)
}

/// Develops a captured DNG/RAW negative (or a hardware JPEG when the device has no RAW) into a
/// cropped, rotated, resized JPEG at `output_jpeg_path`.
///
/// `finishing.orientation` is the transform from the file's stored pixels to upright (the value
/// written as the DNG `Orientation` tag); EXIF orientation inside encoded images is not read.
///
/// # Errors
///
/// Returns a typed [`CaptureError`]: `Io` for unreadable/unwritable paths, `Decode` /
/// `UnsupportedFormat` / `UnsupportedCfa` for negatives that cannot be developed,
/// `InvalidInput` for bad framing or quality, `Encode` when JPEG encoding fails.
pub fn develop_capture_file(
    input_path: String,
    output_jpeg_path: String,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    finishing: CaptureFinishing,
    jpeg_quality: u8,
) -> Result<DevelopedCaptureFile, CaptureError> {
    let delivery = CaptureDeliveryOptions::from_output_path(&output_jpeg_path, jpeg_quality);
    develop_capture_file_with_delivery(
        input_path,
        output_jpeg_path,
        recipe,
        stock_id,
        finishing,
        delivery,
    )
    .map(|delivered| delivered.developed)
}

/// Like [`develop_capture_file`], with explicit delivery format (JPEG/WebP), quality, and
/// capture timestamp; an uncompressed staged source DNG is losslessly archived afterwards.
///
/// # Errors
///
/// See [`develop_capture_file`].
pub fn develop_capture_file_with_delivery(
    input_path: String,
    output_photo_path: String,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    finishing: CaptureFinishing,
    delivery: CaptureDeliveryOptions,
) -> Result<DeliveredCaptureFile, CaptureError> {
    let _photo_guard = crate::workload_priority::PhotoDevelopmentGuard::enter();
    crate::workload_priority::run_in_background_photo_pool(move || {
        let started = Stopwatch::start();
        let (source, settings) = {
            let bytes = read_file(&input_path)?;
            log::debug!("capture stage read: {:.1} ms", started.elapsed_ms_f64());
            let settings = delivery.settings(Some(&bytes))?;
            let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
            let decode = Stopwatch::start();
            let loaded = pipeline::load_capture_with_options(&bytes, false, Some(&recipe))?;
            log::debug!("capture stage decode: {:.1} ms", decode.elapsed_ms_f64());
            (loaded, settings)
        };
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        let target = OutputTarget {
            jpeg_path: output_photo_path,
            dng_path: None,
            source_dng_path: Some(input_path),
            delivery: settings,
        };
        develop_and_write(source, recipe, stock_id, finishing, target, started)
    })
}

/// Merges burst DNG/RAW files sample by sample, optionally writes the merged negative as a DNG
/// (full sensor, `Orientation` and `DefaultCrop*` from `finishing`), and develops it like
/// [`develop_capture_file`].
///
/// # Errors
///
/// Returns `InvalidInput` for an empty burst, `DimensionMismatch` / `CfaMismatch` when frames
/// differ, and the errors of [`develop_capture_file`].
#[flutter_rust_bridge::frb(ignore)]
pub fn merge_and_develop_burst_dng_files(
    input_paths: Vec<String>,
    output_jpeg_path: String,
    output_dng_path: Option<String>,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    finishing: CaptureFinishing,
    jpeg_quality: u8,
) -> Result<DevelopedCaptureFile, CaptureError> {
    let delivery = CaptureDeliveryOptions::from_output_path(&output_jpeg_path, jpeg_quality);
    merge_and_develop_burst_dng_files_with_delivery(
        input_paths,
        output_jpeg_path,
        output_dng_path,
        recipe,
        stock_id,
        finishing,
        delivery,
    )
    .map(|delivered| delivered.developed)
}

/// Like [`merge_and_develop_burst_dng_files`], with explicit delivery format, quality, and
/// capture timestamp (defaulting to the first frame's embedded timestamp, which is also written
/// into the merged DNG).
///
/// # Errors
///
/// See [`merge_and_develop_burst_dng_files`].
pub fn merge_and_develop_burst_dng_files_with_delivery(
    input_paths: Vec<String>,
    output_photo_path: String,
    output_dng_path: Option<String>,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    finishing: CaptureFinishing,
    delivery: CaptureDeliveryOptions,
) -> Result<DeliveredCaptureFile, CaptureError> {
    let _photo_guard = crate::workload_priority::PhotoDevelopmentGuard::enter();
    crate::workload_priority::run_in_background_photo_pool(move || {
        let started = Stopwatch::start();
        let mut settings = delivery.settings(None)?;
        let mut raw_metadata = None;
        let mut embedded_orientation = TiffOrientation::TopLeft;
        let mut exif_prefix: Option<Vec<u8>> = None;
        let mut frames = Vec::with_capacity(input_paths.len());
        for path in input_paths {
            let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
            let bytes = read_file(&path)?;
            if raw_metadata.is_none() {
                embedded_orientation = extract_dng_tiff_orientation(&bytes);
                settings.capture_timestamp = settings
                    .capture_timestamp
                    .or_else(|| extract_capture_timestamp_from_photo(&bytes));
                exif_prefix = Some(extract_exif_prefix_bytes(&bytes));
            }
            let (mosaic, frame_meta) = decode_mosaic_and_metadata(&bytes)?;
            drop(bytes);
            if raw_metadata.is_none() {
                raw_metadata = frame_meta;
            }
            frames.push(mosaic);
        }
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        let mosaic = merge_mosaics(frames)?;
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        let source = CaptureSource::Raw {
            mosaic,
            metadata: raw_metadata,
            embedded_orientation,
            exif_bytes: exif_prefix,
        };
        let target = OutputTarget {
            jpeg_path: output_photo_path,
            dng_path: output_dng_path,
            source_dng_path: None,
            delivery: settings,
        };
        develop_and_write(source, recipe, stock_id, finishing, target, started)
    })
}

/// Strongly-typed request for [`composite_and_develop_multi_exposure_dng_files`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MultiExposureDevelopDngFilesRequest {
    /// Ordered paths of the source DNG/RAW files to composite.
    pub input_paths: Vec<String>,
    /// Destination path for the finished JPEG output.
    pub output_jpeg_path: String,
    /// Optional destination path for the merged 16-bit DNG negative.
    pub output_dng_path: Option<String>,
    /// Film recipe to apply during darkroom development.
    pub recipe: FilmRecipe,
    /// Optional film stock preset ID for LUT resolution.
    pub stock_id: Option<FilmStockId>,
    /// Framing, aspect ratio, orientation, and date-stamp finishing options.
    pub finishing: CaptureFinishing,
    /// Output JPEG quality (`1..=100`).
    pub jpeg_quality: u8,
    /// Multi-exposure blend operator, EV compensation, and registration configuration.
    pub config: MultiExposureConfig,
}

/// Merges multiple burst or multi-exposure DNG/RAW files with selectable blend operator,
/// auto-gain EV compensation, and phase-locked Bayer registration, then develops the result.
///
/// Not exported over FRB: its data-carrying `EvCompensationMode` would require Dart `freezed`.
///
/// # Errors
///
/// Returns `InvalidInput` for empty frames, `DimensionMismatch` / `CfaMismatch` when frames
/// differ, and the errors of [`develop_capture_file`].
#[flutter_rust_bridge::frb(ignore)]
pub fn composite_and_develop_multi_exposure_dng_files(
    request: MultiExposureDevelopDngFilesRequest,
) -> Result<DevelopedCaptureFile, CaptureError> {
    let MultiExposureDevelopDngFilesRequest {
        input_paths,
        output_jpeg_path,
        output_dng_path,
        recipe,
        stock_id,
        finishing,
        jpeg_quality,
        config,
    } = request;
    if input_paths.is_empty() {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            "multi-exposure requires at least 1 input file",
        ));
    }
    let _photo_guard = crate::workload_priority::PhotoDevelopmentGuard::enter();
    crate::workload_priority::run_in_background_photo_pool(move || {
        let started = Stopwatch::start();
        let raw_bytes_list: Vec<Vec<u8>> = input_paths
            .iter()
            .map(|path| read_file(path))
            .collect::<Result<Vec<_>, CaptureError>>()?;

        if let Some((mosaics, raw_metadata)) =
            try_decode_homogeneous_multi_exposure_mosaics(&raw_bytes_list)
        {
            let delivery = CaptureDeliveryOptions::jpeg(jpeg_quality)
                .settings(raw_bytes_list.first().map(Vec::as_slice))?;
            let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
            if let Ok(mosaic) = composite_raw_mosaics(&mosaics, &config) {
                let embedded_orientation = raw_bytes_list
                    .first()
                    .map_or(TiffOrientation::TopLeft, |bytes| {
                        extract_dng_tiff_orientation(bytes)
                    });
                let exif_bytes = raw_bytes_list
                    .first()
                    .map(|bytes| extract_exif_prefix_bytes(bytes));
                drop(raw_bytes_list);
                let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
                let source = CaptureSource::Raw {
                    mosaic,
                    metadata: raw_metadata,
                    embedded_orientation,
                    exif_bytes,
                };
                let target = OutputTarget {
                    jpeg_path: output_jpeg_path,
                    dng_path: output_dng_path,
                    source_dng_path: None,
                    delivery,
                };
                return develop_and_write(source, recipe, stock_id, finishing, target, started)
                    .map(|delivered| delivered.developed);
            }
        }

        // Heterogeneous fallback: decode each file to RGB (either via RAW demosaic or encoded image
        // decode), resize secondary frames to match frame 0's dimensions, and composite in RGB space.
        let grading_recipe = sanitize_recipe(recipe.clone()).without_framing_matte();
        let rgb_frames =
            decode_aligned_multi_exposure_rgb_frames(&raw_bytes_list, &grading_recipe)?;
        let exif_bytes = raw_bytes_list
            .first()
            .map(|bytes| extract_exif_prefix_bytes(bytes));
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        let composited = composite_rgb_buffers(&rgb_frames, &config)?;
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        let target = OutputTarget {
            jpeg_path: output_jpeg_path,
            dng_path: None,
            source_dng_path: None,
            delivery: CaptureDeliveryOptions::jpeg(jpeg_quality)
                .settings(raw_bytes_list.first().map(Vec::as_slice))?,
        };
        develop_and_write(
            CaptureSource::Encoded {
                payload: EncodedCapturePayload::Rgb(composited),
                exif_bytes,
            },
            recipe,
            stock_id,
            finishing,
            target,
            started,
        )
        .map(|delivered| delivered.developed)
    })
}

/// Strongly-typed FRB request for [`composite_and_develop_frames`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompositeFramesRequest {
    /// Ordered source DNG/RAW or encoded JPEG/WebP/PNG/BMP frame buffers (`>= 2` frames).
    pub frames: Vec<Vec<u8>>,
    /// Scene-linear or perceptual blend operator (`Additive`, `Average`, `Darken`, `Lighten`, `Screen`, `Multiply`, `Photometric`).
    pub blend_mode: MultiExposureBlendMode,
    /// Whether to apply automatic `1/N` EV attenuation on additive exposures.
    pub auto_ev: bool,
    /// Film recipe to apply during darkroom development.
    pub recipe: FilmRecipe,
    /// Optional film stock preset ID for 3D LUT resolution.
    pub stock_id: Option<FilmStockId>,
    /// Output container format (`Jpeg` or `Webp`).
    pub format: PhotoDeliveryFormat,
    /// Lossy encoder quality (`1..=100`).
    pub quality: u8,
}

/// Composites 2 or more DNG/RAW or encoded image frames in Rust using [`MultiExposureBlendMode`]
/// (`pipeline::multi_exposure`) and develops the result in `request.format` (`Jpeg` or `Webp`).
///
/// # Errors
///
/// Returns a descriptive error string if fewer than 2 frames are supplied, decoding fails, or
/// pipeline grading/encoding fails.
#[flutter_rust_bridge::frb(sync)]
pub fn composite_and_develop_frames(
    request: CompositeFramesRequest,
) -> Result<crate::api::DevelopedPhotoResult, String> {
    multi_frame::composite_and_develop_frames_impl(request)
}

/// Extracts and validates an embedded `.filmic` [`FilmRecipe`] from a shared Filmic JPEG, PNG,
/// WebP, JXL, or DNG byte buffer (`S6`), falling back to scanning an embedded Filmic QR code
/// when messaging/social apps stripped the image's XMP metadata.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`], [`CaptureErrorKind::UnsupportedFormat`], or
/// [`CaptureErrorKind::Decode`] if neither Filmic XMP nor a Filmic QR recipe is found.
#[flutter_rust_bridge::frb(sync)]
pub fn extract_recipe_from_photo_bytes(
    jpeg_or_dng_bytes: &[u8],
) -> Result<FilmRecipe, CaptureError> {
    match extract_recipe_from_photo_xmp(jpeg_or_dng_bytes) {
        Ok(recipe) => Ok(recipe),
        Err(xmp_err) => {
            if let Ok(Some(detection)) =
                crate::capture::qr::scan_qr_from_encoded_image(jpeg_or_dng_bytes)
            {
                if detection.kind == crate::capture::qr::QrPayloadKind::FilmicRecipe {
                    if let Some(json) = detection.recipe_json {
                        if let Ok(recipe) = FilmRecipe::from_json(&json) {
                            return Ok(sanitize_recipe(recipe));
                        }
                    }
                }
            }
            Err(xmp_err)
        }
    }
}

/// Reads a shared Filmic JPEG or DNG file at `path` and returns its embedded [`FilmRecipe`] (`S6`).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Io`] if reading `path` fails, or [`CaptureErrorKind::Decode`] if
/// no valid Filmic XMP recipe is present.
#[flutter_rust_bridge::frb(sync)]
pub fn import_recipe_from_photo_path(path: &str) -> Result<FilmRecipe, CaptureError> {
    import_recipe_from_photo_file(Path::new(path))
}

#[cfg(test)]
mod tests;
