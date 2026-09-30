//! RGB image finishing steps: crop + orient in one pass, and Lanczos3 downscaling via
//! `fast_image_resize`.

use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer, images};

use super::{
    error::{CaptureError, CaptureErrorKind},
    transform::{PixelRect, PixelSize, TiffOrientation, orient_region},
};
use crate::{constants::RGB_CHANNELS, pipeline::RgbBuffer};

/// Size of an [`RgbBuffer`].
#[must_use]
pub const fn rgb_size(image: &RgbBuffer) -> PixelSize {
    PixelSize {
        width: image.width,
        height: image.height,
    }
}

/// Crops `region` from `image` and applies `orientation`. The buffer is returned unchanged
/// (no copy) when the region is the whole image and the orientation is the identity.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if the buffer or region is inconsistent.
pub fn crop_and_orient(
    image: RgbBuffer,
    region: PixelRect,
    orientation: TiffOrientation,
) -> Result<RgbBuffer, CaptureError> {
    let size = rgb_size(&image);
    let len_matches = usize::try_from(size.pixel_count())
        .is_ok_and(|pixels| pixels.checked_mul(RGB_CHANNELS) == Some(image.pixels.len()));
    let is_identity =
        region == PixelRect::full(size) && orientation == TiffOrientation::TopLeft && len_matches;
    if is_identity {
        return Ok(image);
    }
    let (pixels, oriented) = orient_region(&image.pixels, RGB_CHANNELS, size, region, orientation)?;
    Ok(RgbBuffer {
        width: oriented.width,
        height: oriented.height,
        pixels,
    })
}

/// Downscales `image` to `target` with a Lanczos3 filter, returning `image` unchanged when the
/// size already matches.
///
/// # Errors
///
/// See [`downscaled_lanczos3`].
pub fn downscale_lanczos3(image: RgbBuffer, target: PixelSize) -> Result<RgbBuffer, CaptureError> {
    if rgb_size(&image) == target {
        return Ok(image);
    }
    downscaled_lanczos3(&image, target)
}

/// Returns a Lanczos3-downscaled copy of `image` at `target` (a plain copy at equal size).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] when `target` would upscale or is empty, and
/// [`CaptureErrorKind::Develop`] if resizing fails.
pub fn downscaled_lanczos3(
    image: &RgbBuffer,
    target: PixelSize,
) -> Result<RgbBuffer, CaptureError> {
    let source = rgb_size(image);
    if target.is_empty() || target.width > source.width || target.height > source.height {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("refusing to resize {source:?} to {target:?} (empty or upscaling)"),
        ));
    }
    let develop_error = |err: &dyn std::fmt::Display| {
        CaptureError::new(
            CaptureErrorKind::Develop,
            format!("Lanczos3 resize {source:?} -> {target:?} failed: {err}"),
        )
    };
    let src = images::ImageRef::new(source.width, source.height, &image.pixels, PixelType::U8x3)
        .map_err(|err| develop_error(&err))?;
    let mut dst = images::Image::new(target.width, target.height, PixelType::U8x3);
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));
    Resizer::new()
        .resize(&src, &mut dst, &options)
        .map_err(|err| develop_error(&err))?;
    Ok(RgbBuffer {
        width: target.width,
        height: target.height,
        pixels: dst.into_vec(),
    })
}

#[cfg(test)]
#[path = "image_ops_tests.rs"]
mod tests;
