//! Framing (lens crop + aspect), output size, and the finishing plan shared by the viewfinder,
//! the JPEG developer, and the DNG `DefaultCrop` tags.
//!
//! All framing is decided in upright (display) space and then mapped to stored sensor pixels
//! through the capture [`TiffOrientation`], so the viewfinder crop, the JPEG crop, and the DNG
//! crop tags describe the same pixels.

use serde::{Deserialize, Serialize};

use super::{
    error::{CaptureError, CaptureErrorKind},
    transform::{PixelRect, PixelSize, TiffOrientation},
};

/// Long edge of the developed preview returned to the UI.
pub const PREVIEW_LONG_EDGE_PX: u32 = 1080;
/// Pixel budget of [`OutputResolution::Mp24`].
const MP24_PIXELS: u64 = 24_000_000;
/// Pixel budget of [`OutputResolution::Mp16`].
const MP16_PIXELS: u64 = 16_000_000;
/// Pixel budget of [`OutputResolution::Mp12`].
const MP12_PIXELS: u64 = 12_000_000;
/// Smallest allowed lens crop factor (no crop).
const MIN_CROP_FACTOR: f32 = 1.0;
/// Lowest JPEG quality accepted by the encoder.
const MIN_JPEG_QUALITY: u8 = 1;
/// Highest JPEG quality accepted by the encoder.
const MAX_JPEG_QUALITY: u8 = 100;
/// JPEG quality of the UI previews.
pub const PREVIEW_JPEG_QUALITY: JpegQuality = JpegQuality(85);

/// JPEG quality in `1..=100`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JpegQuality(u8);

impl JpegQuality {
    /// Validates a caller-supplied quality.
    ///
    /// # Errors
    ///
    /// Returns [`CaptureErrorKind::InvalidInput`] outside `1..=100`.
    pub fn new(quality: u8) -> Result<Self, CaptureError> {
        if (MIN_JPEG_QUALITY..=MAX_JPEG_QUALITY).contains(&quality) {
            return Ok(Self(quality));
        }
        Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("JPEG quality {quality} is outside {MIN_JPEG_QUALITY}..={MAX_JPEG_QUALITY}"),
        ))
    }

    /// The quality value.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

/// Frame aspect ratio, expressed long edge : short edge. The long edge follows the long edge of
/// the upright image, so a portrait shot with `Ratio3x2` is 2:3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AspectFrame {
    /// Keep the sensor's own aspect ratio.
    Native,
    /// 3:2 (35 mm film).
    Ratio3x2,
    /// 4:3.
    Ratio4x3,
    /// 1:1 (square).
    Ratio1x1,
    /// 16:9.
    Ratio16x9,
    /// 65:24 (Hasselblad `XPan` panorama).
    Ratio65x24,
}

impl AspectFrame {
    /// `(long, short)` ratio terms, or `None` for [`AspectFrame::Native`].
    #[must_use]
    pub const fn long_short(self) -> Option<(u32, u32)> {
        match self {
            Self::Native => None,
            Self::Ratio3x2 => Some((3, 2)),
            Self::Ratio4x3 => Some((4, 3)),
            Self::Ratio1x1 => Some((1, 1)),
            Self::Ratio16x9 => Some((16, 9)),
            Self::Ratio65x24 => Some((65, 24)),
        }
    }
}

/// Framing recorded at capture: lens crop factor (≥ 1) and frame aspect.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FramingSpec {
    /// Linear crop factor of the chosen focal length versus the physical lens (1.0 = no crop).
    pub crop_factor: f32,
    /// Frame aspect ratio.
    pub aspect: AspectFrame,
}

/// Size of the developed JPEG. The DNG always keeps every sensor pixel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OutputResolution {
    /// Every pixel left after cropping.
    Native,
    /// At most 24 megapixels.
    Mp24,
    /// At most 16 megapixels.
    Mp16,
    /// At most 12 megapixels.
    Mp12,
}

impl OutputResolution {
    /// Pixel budget, or `None` for [`OutputResolution::Native`].
    #[must_use]
    pub const fn max_pixels(self) -> Option<u64> {
        match self {
            Self::Native => None,
            Self::Mp24 => Some(MP24_PIXELS),
            Self::Mp16 => Some(MP16_PIXELS),
            Self::Mp12 => Some(MP12_PIXELS),
        }
    }
}

/// Everything needed to finish a developed negative into the delivered JPEG.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CaptureFinishing {
    /// Lens crop and aspect.
    pub framing: FramingSpec,
    /// Transform from stored negative pixels to upright; the same value is written as the DNG
    /// `Orientation` tag. The JPEG gets it applied to its pixels.
    pub orientation: TiffOrientation,
    /// JPEG size limit.
    pub output: OutputResolution,
}

/// Resolved finishing geometry for a negative of a given stored size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinishingPlan {
    /// Stored (sensor) pixel size of the negative.
    pub stored_size: PixelSize,
    /// Crop rectangle in upright coordinates (what the viewfinder shows).
    pub display_crop: PixelRect,
    /// The same crop in stored sensor coordinates (DNG `DefaultCropOrigin`/`DefaultCropSize`).
    pub sensor_crop: PixelRect,
    /// Transform from stored pixels to upright.
    pub orientation: TiffOrientation,
    /// Size of the delivered JPEG (never larger than the crop).
    pub output_size: PixelSize,
    /// Size of the UI preview (long edge at most [`PREVIEW_LONG_EDGE_PX`]).
    pub preview_size: PixelSize,
}

/// Centered crop in upright coordinates for `framing` on an upright image of `display` size.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] for an empty image or a crop factor that is not a
/// finite value ≥ 1.
pub fn display_crop_rect(
    display: PixelSize,
    framing: FramingSpec,
) -> Result<PixelRect, CaptureError> {
    if display.is_empty() {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("cannot frame an empty image {display:?}"),
        ));
    }
    if !framing.crop_factor.is_finite() || framing.crop_factor < MIN_CROP_FACTOR {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!(
                "crop factor {} must be a finite value >= 1",
                framing.crop_factor
            ),
        ));
    }
    let crop = f64::from(framing.crop_factor);
    let lens_w = f64::from(display.width) / crop;
    let lens_h = f64::from(display.height) / crop;
    let (width, height) = match framing.aspect.long_short() {
        None => (lens_w, lens_h),
        Some((long, short)) => {
            let ratio_wh = if display.width >= display.height {
                f64::from(long) / f64::from(short)
            } else {
                f64::from(short) / f64::from(long)
            };
            if lens_w / lens_h > ratio_wh {
                (lens_h * ratio_wh, lens_h)
            } else {
                (lens_w, lens_w / ratio_wh)
            }
        }
    };
    let width = floor_to_pixels(width, display.width);
    let height = floor_to_pixels(height, display.height);
    Ok(PixelRect {
        x: (display.width - width) / 2,
        y: (display.height - height) / 2,
        width,
        height,
    })
}

/// Floors a positive pixel extent to an integer in `1..=limit`.
// SAFETY-OF-CAST: the value is floored and clamped to [1, limit] before the cast.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "value is floored and clamped to [1, limit] (a u32) before the cast"
)]
fn floor_to_pixels(extent: f64, limit: u32) -> u32 {
    extent.floor().clamp(1.0, f64::from(limit)) as u32
}

/// Largest size with the aspect of `size` and at most `max_pixels` pixels; never upscales.
#[must_use]
pub fn fit_pixel_budget(size: PixelSize, max_pixels: u64) -> PixelSize {
    if size.pixel_count() <= max_pixels || size.is_empty() {
        return size;
    }
    let scale = (u64_to_f64(max_pixels) / u64_to_f64(size.pixel_count())).sqrt();
    PixelSize {
        width: floor_to_pixels(f64::from(size.width) * scale, size.width),
        height: floor_to_pixels(f64::from(size.height) * scale, size.height),
    }
}

/// Largest size with the aspect of `size` whose long edge is at most `long_edge`; never upscales.
#[must_use]
pub fn fit_long_edge(size: PixelSize, long_edge: u32) -> PixelSize {
    let current = size.width.max(size.height);
    if current <= long_edge || size.is_empty() {
        return size;
    }
    let scale = f64::from(long_edge) / f64::from(current);
    PixelSize {
        width: floor_to_pixels(f64::from(size.width) * scale, size.width),
        height: floor_to_pixels(f64::from(size.height) * scale, size.height),
    }
}

// SAFETY-OF-CAST: pixel counts are products of two u32 values far below 2^53, exact in f64.
#[expect(
    clippy::cast_precision_loss,
    reason = "pixel counts of real images are far below 2^53 and convert to f64 exactly"
)]
const fn u64_to_f64(value: u64) -> f64 {
    value as f64
}

/// Resolves the finishing geometry for a negative with `stored_size` pixels.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] for an empty negative or invalid framing.
pub fn plan_finishing(
    stored_size: PixelSize,
    finishing: CaptureFinishing,
) -> Result<FinishingPlan, CaptureError> {
    let display = finishing.orientation.display_size(stored_size);
    let display_crop = display_crop_rect(display, finishing.framing)?;
    let sensor_crop = finishing
        .orientation
        .display_to_stored_rect(display_crop, stored_size)?;
    let cropped = display_crop.size();
    let output_size = finishing
        .output
        .max_pixels()
        .map_or(cropped, |budget| fit_pixel_budget(cropped, budget));
    Ok(FinishingPlan {
        stored_size,
        display_crop,
        sensor_crop,
        orientation: finishing.orientation,
        output_size,
        preview_size: fit_long_edge(output_size, PREVIEW_LONG_EDGE_PX),
    })
}

#[cfg(test)]
#[path = "finishing_tests.rs"]
mod tests;
