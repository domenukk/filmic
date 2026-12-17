//! Post-development downsampling (`finish_developed*`), ICC-aware JPEG / WebP delivery encoding
//! (`encode_finished_photo`), and [`FramingSpec`] helpers.

use super::{
    DevelopedImage, FinishedImages,
    downsample::{
        downsample_rgb_buffer_owned, downsample_ui_preview_rgb_buffer,
        downsample_ui_preview_rgb_buffer_owned,
    },
};
use crate::{
    capture::{
        error::{CaptureError, CaptureErrorKind},
        exif_xmp::{PhotoEmbedMetadata, PhotoExifMetadata},
        finishing::{AspectFrame, FinishingPlan, FramingSpec, MIN_CROP_FACTOR},
        image_ops::rgb_size,
    },
    color_science::{
        filmic_hdr::FilmicIsoGainMap,
        photo_encoder::{
            PhotoDeliveryFormat, PhotoEncodeError, PhotoEncodeRequest, PhotoMetadataPayloads,
            Rgb8Image, encode_preview_thumbnail_jpeg, encode_rgb8_photo_with_gain_map,
            encode_rgb8_photo_with_headroom,
        },
    },
    optics::FramingMaskOpacity,
    pipeline::RgbBuffer,
    presets::FilmStockId,
    recipe::FilmRecipe,
};

fn finish_developed_single_pass(
    developed: DevelopedImage,
    plan: &FinishingPlan,
) -> Result<FinishedImages, CaptureError> {
    let DevelopedImage {
        graded,
        ungraded,
        execution_backend,
        precomputed_preview,
        finished_display_crop_size,
        scene_gain_map,
    } = developed;
    let cropped = plan.display_crop.size();
    let effective_plan = if let Some(recorded_crop) = finished_display_crop_size {
        super::linear_raw::reconcile_plan_with_recorded_crop(plan, recorded_crop).ok_or_else(
            || {
                CaptureError::new(
                    CaptureErrorKind::DimensionMismatch,
                    format!(
                        "developed crop {recorded_crop:?} does not match planned crop {cropped:?}"
                    ),
                )
            },
        )?
    } else if rgb_size(&graded) != cropped
        || (!ungraded.pixels.is_empty() && rgb_size(&ungraded) != cropped)
    {
        return Err(CaptureError::new(
            CaptureErrorKind::DimensionMismatch,
            format!(
                "developed {:?} / {:?} does not match the planned crop {cropped:?}",
                rgb_size(&graded),
                rgb_size(&ungraded)
            ),
        ));
    } else {
        *plan
    };
    let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
    let output = downsample_rgb_buffer_owned(graded, effective_plan.output_size)?;
    let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
    let preview = match precomputed_preview {
        Some(prev) if rgb_size(&prev) == effective_plan.preview_size => prev,
        _ => downsample_ui_preview_rgb_buffer(&output, effective_plan.preview_size)?,
    };
    let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
    let ungraded_preview = if ungraded.pixels.is_empty() {
        ungraded
    } else {
        downsample_ui_preview_rgb_buffer_owned(ungraded, effective_plan.preview_size)?
    };
    Ok(FinishedImages {
        output,
        preview,
        ungraded_preview,
        execution_backend,
        scene_gain_map,
    })
}

/// Scales a finished development to the plan's output and preview sizes.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::DimensionMismatch`] when the developed image is not the plan's
/// crop size, or a resize error.
pub fn finish_developed(
    developed: DevelopedImage,
    plan: &FinishingPlan,
) -> Result<FinishedImages, CaptureError> {
    crate::workload_priority::run_in_background_photo_pool(move || {
        finish_developed_single_pass(developed, plan)
    })
}

pub(crate) fn finish_developed_regrading_preview(
    developed: DevelopedImage,
    plan: &FinishingPlan,
    _recipe: &FilmRecipe,
    _stock_id: Option<FilmStockId>,
) -> Result<FinishedImages, CaptureError> {
    crate::workload_priority::run_in_background_photo_pool(move || {
        finish_developed_single_pass(developed, plan)
    })
}

fn photo_encode_error(err: &PhotoEncodeError) -> CaptureError {
    CaptureError::new(CaptureErrorKind::Encode, err.to_string())
}

const fn rgb8_view(image: &RgbBuffer) -> Rgb8Image<'_> {
    Rgb8Image {
        pixels: image.pixels.as_slice(),
        width: image.width,
        height: image.height,
    }
}

/// Encodes a finished development as a JPEG, WebP, or JPEG XL (`format`) at `quality` with
/// APP1/`EXIF` acquisition metadata (`ColorSpace = 0xFFFF` on Display P3, `1` on sRGB), unified
/// `.filmic` recipe XMP, target gamut ICC profile, and an explicit pre-synthesized ISO 21496-1
/// gain map when provided (falling back to shoulder-only display synthesis when `gain_map` is
/// `None` and `metadata.recipe.hdr_headroom > 0`).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Encode`] if metadata serialization or encoding fails.
pub fn encode_finished_photo_with_gain_map(
    image: &RgbBuffer,
    format: PhotoDeliveryFormat,
    quality: u8,
    metadata: &PhotoEmbedMetadata<'_>,
    gain_map: Option<&FilmicIsoGainMap>,
) -> Result<Vec<u8>, CaptureError> {
    let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
    let blobs = if metadata.exif.pixel_x_dimension == Some(image.width)
        && metadata.exif.pixel_y_dimension == Some(image.height)
    {
        metadata.to_blobs()?
    } else {
        let mut sized_exif = metadata.exif.clone();
        sized_exif.set_pixel_dimensions(image.width, image.height);
        PhotoEmbedMetadata {
            exif: &sized_exif,
            ..*metadata
        }
        .to_blobs()?
    };
    let target_space = metadata.recipe.color_space;
    let icc_profile = target_space.icc_profile_bytes();
    let request = PhotoEncodeRequest {
        format,
        quality,
        metadata: PhotoMetadataPayloads {
            exif_tiff: Some(&blobs.exif_tiff),
            xmp_packet: Some(blobs.xmp_packet.as_bytes()),
            icc_profile: Some(icc_profile),
        },
    };
    if let Some(gm) = gain_map {
        return encode_rgb8_photo_with_gain_map(rgb8_view(image), &request, Some(gm))
            .map_err(|err| photo_encode_error(&err));
    }
    encode_rgb8_photo_with_headroom(
        rgb8_view(image),
        &request,
        target_space,
        metadata.recipe.hdr_headroom,
    )
    .map_err(|err| photo_encode_error(&err))
}

/// Encodes a finished development as a JPEG, WebP, or JPEG XL (`format`) at `quality` with
/// APP1/`EXIF` acquisition metadata, the `.filmic` recipe XMP packet, and the target gamut ICC
/// profile (`DISPLAY_P3_ICC_PROFILE` when `metadata.recipe.color_space` resolves to
/// [`crate::color_science::OutputColorSpace::DisplayP3`], or `SRGB_ICC_PROFILE` for
/// [`crate::color_science::OutputColorSpace::Srgb`]).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Encode`] if metadata serialization or encoding fails.
pub fn encode_finished_photo(
    image: &RgbBuffer,
    format: PhotoDeliveryFormat,
    quality: u8,
    metadata: &PhotoEmbedMetadata<'_>,
) -> Result<Vec<u8>, CaptureError> {
    encode_finished_photo_with_gain_map(image, format, quality, metadata, None)
}

/// Encodes an [`RgbBuffer`] as an optimized JPEG with target ICC profile, APP1 EXIF, and APP1 XMP.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Encode`] if JPEG encoding or EXIF/XMP segment construction fails.
pub fn encode_finished_jpeg_with_metadata(
    image: &RgbBuffer,
    quality: u8,
    exif: &PhotoExifMetadata,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<Vec<u8>, CaptureError> {
    encode_finished_photo(
        image,
        PhotoDeliveryFormat::Jpeg,
        quality,
        &PhotoEmbedMetadata {
            exif,
            capture_time: None,
            recipe,
            stock_id,
            user_caption: None,
        },
    )
}

/// Encodes packed RGB8 `pixels` as a compact metadata-free UI thumbnail JPEG.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Encode`] if the buffer does not match the dimensions or encoding fails.
pub fn encode_preview_thumbnail(
    pixels: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<u8>, CaptureError> {
    encode_preview_thumbnail_jpeg(Rgb8Image {
        pixels,
        width,
        height,
    })
    .map_err(|err| photo_encode_error(&err))
}

/// Builds a [`FramingSpec`] from `recipe`'s framing mask and an explicit digital `crop_factor`.
#[must_use]
pub fn recipe_framing_spec(recipe: &FilmRecipe, crop_factor: f32) -> FramingSpec {
    let clamped_crop = if crop_factor.is_finite() {
        crop_factor.max(MIN_CROP_FACTOR)
    } else {
        MIN_CROP_FACTOR
    };
    let aspect = if recipe.framing_mask_mode == FramingMaskOpacity::LinesOnly {
        AspectFrame::Native
    } else {
        AspectFrame::from_framing_aspect_ratio(recipe.framing_mask)
    };
    FramingSpec {
        crop_factor: clamped_crop,
        aspect,
    }
}
