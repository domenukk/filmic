//! Development of negatives and encoded images into graded, finished RGB buffers.
//!
//! Negatives go through the shared RGGB alignment ([`RawMosaic::align_to_rggb`]) before the
//! RGGB-only demosaic/grade kernels; the alignment is then undone (stored geometry) or folded
//! into the capture orientation (finished geometry), so every CFA layout develops with correct
//! colours and without cropping a row or column.

use super::{
    error::{CaptureError, CaptureErrorKind},
    finishing::FinishingPlan,
    image_ops::{crop_and_orient, downscale_lanczos3, downscaled_lanczos3, rgb_size},
    transform::{PixelRect, PixelSize, TiffOrientation},
};
use crate::{
    pipeline::{
        RgbBuffer,
        grading::{grade_bayer_or_fallback, grade_rgb_or_fallback},
        negative::{RawMosaic, decode_raw_image, normalized_mosaic},
        raw::demosaic_rggb_u16_le,
    },
    presets::{FilmStockId, resolve_active_lut_33},
    recipe::FilmRecipe,
};

/// `FilmRecipe::is_raw` value telling the grade kernels the input is sensor-linear.
const RECIPE_RAW_INPUT: i32 = 1;

/// Geometry of the developed image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputGeometry {
    /// Stored sensor geometry: no crop, no rotation (Darkroom byte paths).
    Stored,
    /// Framing crop and orientation from a finishing plan (capture paths).
    Finished(FinishingPlan),
}

/// Graded and ungraded developments of the same pixels.
#[derive(Debug)]
pub struct DevelopedImage {
    /// Graded image.
    pub graded: RgbBuffer,
    /// Ungraded (demosaiced or decoded) image for before/after comparison.
    pub ungraded: RgbBuffer,
    /// Backend that graded the image.
    pub execution_backend: String,
}

/// Finished buffers ready for JPEG encoding.
#[derive(Debug)]
pub struct FinishedImages {
    /// Full-size output at the plan's output size.
    pub output: RgbBuffer,
    /// Graded UI preview at the plan's preview size.
    pub preview: RgbBuffer,
    /// Ungraded UI preview at the plan's preview size.
    pub ungraded_preview: RgbBuffer,
    /// Backend that graded the image.
    pub execution_backend: String,
}

fn check_plan_matches(plan: &FinishingPlan, stored: PixelSize) -> Result<(), CaptureError> {
    if plan.stored_size == stored {
        return Ok(());
    }
    Err(CaptureError::new(
        CaptureErrorKind::DimensionMismatch,
        format!(
            "finishing plan is for {:?}, the negative is {stored:?}",
            plan.stored_size
        ),
    ))
}

fn develop_error(err: &dyn std::fmt::Display) -> CaptureError {
    CaptureError::new(CaptureErrorKind::Develop, err.to_string())
}

/// Develops a Bayer negative of any 2×2 layout.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::UnsupportedCfa`] when the mosaic cannot be aligned to RGGB
/// pixel-exactly, [`CaptureErrorKind::DimensionMismatch`] when a finishing plan was made for a
/// different sensor size, and [`CaptureErrorKind::Develop`] when demosaicing fails.
pub fn develop_mosaic(
    mosaic: &RawMosaic,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    geometry: OutputGeometry,
) -> Result<DevelopedImage, CaptureError> {
    let aligned = mosaic.align_to_rggb()?;
    let (region, orientation) = match geometry {
        OutputGeometry::Stored => (
            PixelRect::full(aligned.aligned_size),
            aligned.alignment.inverse(),
        ),
        OutputGeometry::Finished(plan) => {
            check_plan_matches(&plan, mosaic.size)?;
            (
                aligned
                    .alignment
                    .stored_to_display_rect(plan.sensor_crop, mosaic.size)?,
                aligned.alignment.inverse().then(plan.orientation),
            )
        }
    };
    let PixelSize { width, height } = aligned.aligned_size;
    let demosaiced = demosaic_rggb_u16_le(&aligned.samples_le, width, height)
        .map_err(|err| develop_error(&err))?;
    let mut raw_recipe = recipe.clone();
    raw_recipe.is_raw = RECIPE_RAW_INPUT;
    let lut = resolve_active_lut_33(stock_id);
    let (graded, execution_backend) = grade_bayer_or_fallback(
        &aligned.samples_le,
        &demosaiced,
        width,
        height,
        &raw_recipe,
        lut.as_deref().map(Vec::as_slice),
        stock_id,
    );
    let to_buffer = |pixels| RgbBuffer {
        width,
        height,
        pixels,
    };
    Ok(DevelopedImage {
        graded: crop_and_orient(to_buffer(graded), region, orientation)?,
        ungraded: crop_and_orient(to_buffer(demosaiced), region, orientation)?,
        execution_backend,
    })
}

/// Develops a decoded 8-bit RGB image (hardware JPEG tier or imported photo).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::DimensionMismatch`] when a finishing plan was made for a
/// different image size, or [`CaptureErrorKind::InvalidInput`] for an inconsistent buffer.
pub fn develop_rgb(
    image: RgbBuffer,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    geometry: OutputGeometry,
) -> Result<DevelopedImage, CaptureError> {
    let size = rgb_size(&image);
    let (region, orientation) = match geometry {
        OutputGeometry::Stored => (PixelRect::full(size), TiffOrientation::TopLeft),
        OutputGeometry::Finished(plan) => {
            check_plan_matches(&plan, size)?;
            (plan.sensor_crop, plan.orientation)
        }
    };
    let lut = resolve_active_lut_33(stock_id);
    let (graded, execution_backend) = grade_rgb_or_fallback(
        &image.pixels,
        size.width,
        size.height,
        recipe,
        lut.as_deref().map(Vec::as_slice),
        stock_id,
    );
    let graded = RgbBuffer {
        width: size.width,
        height: size.height,
        pixels: graded,
    };
    Ok(DevelopedImage {
        graded: crop_and_orient(graded, region, orientation)?,
        ungraded: crop_and_orient(image, region, orientation)?,
        execution_backend,
    })
}

/// Scales a finished development to the plan's output and preview sizes (Lanczos3, never
/// upscaling).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::DimensionMismatch`] when the developed image is not the plan's
/// crop size, or a resize error.
pub fn finish_developed(
    developed: DevelopedImage,
    plan: &FinishingPlan,
) -> Result<FinishedImages, CaptureError> {
    let DevelopedImage {
        graded,
        ungraded,
        execution_backend,
    } = developed;
    let cropped = plan.display_crop.size();
    if rgb_size(&graded) != cropped || rgb_size(&ungraded) != cropped {
        return Err(CaptureError::new(
            CaptureErrorKind::DimensionMismatch,
            format!(
                "developed {:?} / {:?} does not match the planned crop {cropped:?}",
                rgb_size(&graded),
                rgb_size(&ungraded)
            ),
        ));
    }
    let output = downscale_lanczos3(graded, plan.output_size)?;
    let preview = downscaled_lanczos3(&output, plan.preview_size)?;
    let ungraded_preview = downscale_lanczos3(ungraded, plan.preview_size)?;
    Ok(FinishedImages {
        output,
        preview,
        ungraded_preview,
        execution_backend,
    })
}

/// Encodes an [`RgbBuffer`] as a JPEG with sRGB ICC profile and embeds APP1 EXIF (`Orientation = 1`)
/// plus APP1 XMP `.filmic` [`FilmRecipe`] metadata (`S6`).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Encode`] if JPEG encoding or EXIF/XMP segment construction fails.
pub fn encode_finished_jpeg_with_metadata(
    image: &RgbBuffer,
    quality: u8,
    exif: &super::exif_xmp::PhotoExifMetadata,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<Vec<u8>, CaptureError> {
    let raw_jpeg = crate::pipeline::encode_jpeg(image, quality).map_err(|err| {
        CaptureError::new(
            CaptureErrorKind::Encode,
            format!("JPEG encoding failed: {err}"),
        )
    })?;
    super::exif_xmp::embed_jpeg_exif_and_recipe_xmp(&raw_jpeg, exif, recipe, stock_id)
}

/// Develops a RAW/DNG byte buffer, attempting Bayer mosaic development first, and falling back
/// to TIFF/RGB decoding if the RAW is linear/ProRAW or unsupported by rawloader.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Decode`] if both Bayer RAW decode and fallback TIFF decode fail.
pub fn develop_raw_or_fallback(
    bytes: &[u8],
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    geometry: OutputGeometry,
) -> Result<DevelopedImage, CaptureError> {
    match decode_raw_image(bytes).and_then(normalized_mosaic) {
        Ok(mosaic) => develop_mosaic(&mosaic, recipe, stock_id, geometry),
        Err(raw_err) => {
            log::warn!(
                "Bayer raw decode failed ({raw_err}); attempting fallback TIFF/RGB decoding"
            );
            match image::load_from_memory_with_format(bytes, image::ImageFormat::Tiff) {
                Ok(img) => {
                    let rgb = img.to_rgb8();
                    let buffer = RgbBuffer {
                        width: rgb.width(),
                        height: rgb.height(),
                        pixels: rgb.into_raw(),
                    };
                    develop_rgb(buffer, recipe, stock_id, geometry)
                }
                Err(tiff_err) => Err(CaptureError::new(
                    CaptureErrorKind::Decode,
                    format!("RAW decode error: {raw_err}; fallback TIFF decode failed: {tiff_err}"),
                )),
            }
        }
    }
}

#[cfg(test)]
#[path = "develop_tests.rs"]
mod tests;
