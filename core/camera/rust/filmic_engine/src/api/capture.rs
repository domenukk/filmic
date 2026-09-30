//! FFI for the shooting experience: orientation, lens routing, framing plans, and developing
//! captured negatives (single frames and bursts) into finished JPEGs.

use std::{fs::File, io::BufWriter, path::Path, time::Instant};

use image::ImageFormat;
use serde::{Deserialize, Serialize};

use super::{
    RawMetadataInfo,
    manifest::{DevelopedFrameManifest, build_developed_frame_manifest},
    raw_metadata_from_image,
};
use crate::{
    capture::{
        develop::{
            FinishedImages, OutputGeometry, develop_mosaic, develop_rgb,
            encode_finished_jpeg_with_metadata, finish_developed,
        },
        error::{CaptureError, CaptureErrorKind},
        exif_xmp::PhotoExifMetadata,
        finishing::{
            CaptureFinishing, FinishingPlan, JpegQuality, PREVIEW_JPEG_QUALITY, plan_finishing,
        },
        image_ops::rgb_size,
        lens::{LensRoute, PhysicalCamera},
        orientation::{CaptureOrientation, GravityVector, LensFacing},
        transform::{PixelSize, TiffOrientation},
    },
    color_science::aces_cct,
    constants::MILLIS_PER_SECOND,
    pipeline::{
        RgbBuffer,
        dng::{DngExportOptions, export_dng_with_options},
        encode_jpeg,
        negative::{RawMosaic, decode_raw_image, merge_mosaics, normalized_mosaic},
    },
    presets::FilmStockId,
    recipe::{FilmRecipe, sanitize_recipe},
    scopes::{AwbAlgorithm, compute_frame_scopes},
};
pub use crate::{
    capture::{
        exif_xmp::{
            embed_jpeg_exif_and_recipe_xmp, extract_recipe_from_photo_xmp,
            import_recipe_from_photo_file, parse_jpeg_exif_metadata,
        },
        view_transform::{PreviewFit, SensorRegion, ViewPoint, ViewTransform},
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

/// How the delivered photo was produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CaptureTier {
    /// Developed from the RAW/DNG negative.
    Raw,
    /// Developed from the camera's hardware JPEG (the device offered no RAW).
    HardwareJpeg,
}

/// Result of developing a capture into a JPEG file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DevelopedCaptureFile {
    /// Path of the written JPEG.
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
}

/// Resolves the device orientation from a gravity sample with hysteresis (see
/// [`crate::capture::orientation`] for the gravity axis convention).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn resolve_capture_orientation(
    gravity: GravityVector,
    previous: CaptureOrientation,
) -> CaptureOrientation {
    crate::capture::orientation::resolve_capture_orientation(gravity, previous)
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
#[expect(
    clippy::needless_pass_by_value,
    reason = "flutter_rust_bridge passes owned String/Vec arguments across the FFI boundary"
)]
pub fn develop_capture_file(
    input_path: String,
    output_jpeg_path: String,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    finishing: CaptureFinishing,
    jpeg_quality: u8,
) -> Result<DevelopedCaptureFile, CaptureError> {
    let started = Instant::now();
    let quality = JpegQuality::new(jpeg_quality)?;
    let bytes = read_file(&input_path)?;
    let source = load_capture(&bytes)?;
    let target = OutputTarget {
        jpeg_path: output_jpeg_path,
        dng_path: None,
        quality,
    };
    develop_and_write(source, recipe, stock_id, finishing, target, started)
}

/// Merges burst DNG/RAW files sample by sample, optionally writes the merged negative as a DNG
/// (full sensor, `Orientation` and `DefaultCrop*` from `finishing`), and develops it like
/// [`develop_capture_file`].
///
/// # Errors
///
/// Returns `InvalidInput` for an empty burst, `DimensionMismatch` / `CfaMismatch` when frames
/// differ, and the errors of [`develop_capture_file`].
#[expect(
    clippy::needless_pass_by_value,
    reason = "flutter_rust_bridge passes owned String/Vec arguments across the FFI boundary"
)]
pub fn merge_and_develop_burst_dng_files(
    input_paths: Vec<String>,
    output_jpeg_path: String,
    output_dng_path: Option<String>,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    finishing: CaptureFinishing,
    jpeg_quality: u8,
) -> Result<DevelopedCaptureFile, CaptureError> {
    let started = Instant::now();
    let quality = JpegQuality::new(jpeg_quality)?;
    let mut raw_metadata = None;
    let mut frames = Vec::with_capacity(input_paths.len());
    for path in &input_paths {
        let image = decode_raw_image(&read_file(path)?)?;
        if raw_metadata.is_none() {
            raw_metadata = Some(raw_metadata_from_image(&image)?);
        }
        frames.push(normalized_mosaic(image)?);
    }
    let mosaic = merge_mosaics(frames)?;
    let source = CaptureSource::Raw {
        mosaic,
        metadata: raw_metadata,
    };
    let target = OutputTarget {
        jpeg_path: output_jpeg_path,
        dng_path: output_dng_path,
        quality,
    };
    develop_and_write(source, recipe, stock_id, finishing, target, started)
}

/// Decoded capture ready for development.
enum CaptureSource {
    /// Bayer negative with the sensor metadata of its (first) file.
    Raw {
        mosaic: RawMosaic,
        metadata: Option<RawMetadataInfo>,
    },
    /// Hardware JPEG (or other encoded image) decoded to RGB.
    Encoded(RgbBuffer),
}

/// Where and how the developed frame is written.
struct OutputTarget {
    jpeg_path: String,
    dng_path: Option<String>,
    quality: JpegQuality,
}

fn io_error(path: &str, action: &str, err: &dyn std::fmt::Display) -> CaptureError {
    CaptureError::new(
        CaptureErrorKind::Io,
        format!("{action} '{path}' failed: {err}"),
    )
}

fn read_file(path: &str) -> Result<Vec<u8>, CaptureError> {
    std::fs::read(Path::new(path)).map_err(|err| io_error(path, "reading", &err))
}

/// TIFF-based files (DNG and most camera RAWs) and unknown formats go to rawloader; other
/// recognized image formats are decoded as encoded images (hardware JPEG tier).
fn load_capture(bytes: &[u8]) -> Result<CaptureSource, CaptureError> {
    match image::guess_format(bytes) {
        Ok(format) if format != ImageFormat::Tiff => {
            let decoded = image::load_from_memory_with_format(bytes, format).map_err(|err| {
                CaptureError::new(
                    CaptureErrorKind::Decode,
                    format!("decoding {format:?} capture failed: {err}"),
                )
            })?;
            let rgb = decoded.to_rgb8();
            Ok(CaptureSource::Encoded(RgbBuffer {
                width: rgb.width(),
                height: rgb.height(),
                pixels: rgb.into_raw(),
            }))
        }
        _ => {
            let image = decode_raw_image(bytes)?;
            let metadata = Some(raw_metadata_from_image(&image)?);
            Ok(CaptureSource::Raw {
                mosaic: normalized_mosaic(image)?,
                metadata,
            })
        }
    }
}

fn encode(image: &RgbBuffer, quality: JpegQuality) -> Result<Vec<u8>, CaptureError> {
    encode_jpeg(image, quality.get()).map_err(|err| {
        CaptureError::new(
            CaptureErrorKind::Encode,
            format!("JPEG encoding failed: {err}"),
        )
    })
}

fn write_negative_dng(
    path: &str,
    mosaic: &RawMosaic,
    plan: &FinishingPlan,
) -> Result<(), CaptureError> {
    let file = File::create(Path::new(path)).map_err(|err| io_error(path, "creating", &err))?;
    let options = DngExportOptions {
        cfa: mosaic.cfa,
        orientation: plan.orientation,
        default_crop: Some(plan.sensor_crop),
    };
    export_dng_with_options(
        BufWriter::new(file),
        &mosaic.to_le_bytes(),
        mosaic.size,
        &options,
    )
}

fn develop_and_write(
    source: CaptureSource,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    finishing: CaptureFinishing,
    target: OutputTarget,
    started: Instant,
) -> Result<DevelopedCaptureFile, CaptureError> {
    let recipe = sanitize_recipe(recipe);
    let (developed, plan, tier, raw_metadata) = match source {
        CaptureSource::Raw { mosaic, metadata } => {
            let plan = plan_finishing(mosaic.size, finishing)?;
            if let Some(path) = &target.dng_path {
                write_negative_dng(path, &mosaic, &plan)?;
            }
            let developed =
                develop_mosaic(&mosaic, &recipe, stock_id, OutputGeometry::Finished(plan))?;
            (developed, plan, CaptureTier::Raw, metadata)
        }
        CaptureSource::Encoded(image) => {
            let plan = plan_finishing(rgb_size(&image), finishing)?;
            let developed = develop_rgb(image, &recipe, stock_id, OutputGeometry::Finished(plan))?;
            (developed, plan, CaptureTier::HardwareJpeg, None)
        }
    };
    let FinishedImages {
        output,
        preview,
        ungraded_preview,
        execution_backend,
    } = finish_developed(developed, &plan)?;
    let exif = PhotoExifMetadata::from_recipe_and_camera(
        &recipe,
        raw_metadata.as_ref().map(|m| m.make.as_str()),
        raw_metadata.as_ref().map(|m| m.model.as_str()),
    );
    let jpeg = encode_finished_jpeg_with_metadata(
        &output,
        target.quality.get(),
        &exif,
        &recipe,
        stock_id,
    )?;
    std::fs::write(Path::new(&target.jpeg_path), &jpeg)
        .map_err(|err| io_error(&target.jpeg_path, "writing", &err))?;
    let scopes = compute_frame_scopes(
        &preview.pixels,
        preview.width,
        preview.height,
        AwbAlgorithm::WeightedGrayWorld,
    )
    .map_err(|err| CaptureError::new(CaptureErrorKind::Develop, err))?;
    let manifest = build_developed_frame_manifest(
        output.width,
        output.height,
        execution_backend,
        started.elapsed().as_secs_f32() * MILLIS_PER_SECOND,
        scopes,
        raw_metadata,
    );
    let preview_jpeg_bytes = encode_finished_jpeg_with_metadata(
        &preview,
        PREVIEW_JPEG_QUALITY.get(),
        &exif,
        &recipe,
        stock_id,
    )?;
    Ok(DevelopedCaptureFile {
        output_jpeg_path: target.jpeg_path,
        output_dng_path: target.dng_path,
        preview_jpeg_bytes,
        ungraded_preview_jpeg_bytes: encode(&ungraded_preview, PREVIEW_JPEG_QUALITY)?,
        tier,
        plan,
        manifest,
    })
}

/// Extracts and validates an embedded `.filmic` [`FilmRecipe`] from a shared Filmic JPEG or DNG
/// byte buffer (`S6`).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`], [`CaptureErrorKind::UnsupportedFormat`], or
/// [`CaptureErrorKind::Decode`] if no valid Filmic XMP recipe is found.
#[flutter_rust_bridge::frb(sync)]
pub fn extract_recipe_from_photo_bytes(
    jpeg_or_dng_bytes: &[u8],
) -> Result<FilmRecipe, CaptureError> {
    extract_recipe_from_photo_xmp(jpeg_or_dng_bytes)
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
#[path = "capture_tests.rs"]
mod tests;
