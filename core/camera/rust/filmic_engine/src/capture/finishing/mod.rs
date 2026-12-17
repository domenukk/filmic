//! Framing (lens crop + aspect), output size, and the finishing plan shared by the viewfinder,
//! the JPEG developer, and the DNG `DefaultCrop` tags.
//!
//! All framing is decided in upright (display) space and then mapped to stored sensor pixels
//! through the capture [`TiffOrientation`], so the viewfinder crop, the JPEG crop, and the DNG
//! crop tags describe the same pixels.

use serde::{Deserialize, Serialize};

use super::{
    error::{CaptureError, CaptureErrorKind},
    gps::GpsCoordinates,
    transform::{PixelRect, PixelSize, TiffOrientation},
};
use crate::constants::{MAX_JPEG_QUALITY, MIN_JPEG_QUALITY};

/// Long edge of the developed preview returned to the UI.
pub const PREVIEW_LONG_EDGE_PX: u32 = 1080;
/// Pixel budget of [`OutputResolution::Mp24`].
const MP24_PIXELS: u64 = 24_000_000;
/// Pixel budget of [`OutputResolution::Mp16`].
const MP16_PIXELS: u64 = 16_000_000;
/// Pixel budget of [`OutputResolution::Mp12`].
const MP12_PIXELS: u64 = 12_000_000;
/// Smallest allowed lens crop factor (no crop).
pub(crate) const MIN_CROP_FACTOR: f32 = 1.0;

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
/// the upright image, so a portrait shot with `Ratio3x2` is 2:3 — except for scope formats
/// (≥ [`SCOPE_FORMAT_MIN_RATIO`]), which stay landscape bands exactly like the viewfinder mask.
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
    /// 65:24 (Ultra-wide panorama).
    Ratio65x24,
    /// 2.39:1 (`CinemaScope` / Panavision).
    Ratio2_39x1,
    /// 1.85:1 (Academy Flat theatrical).
    Ratio1_85x1,
    /// 4:5 (Large format sheet film / portrait print).
    Ratio4x5,
    /// 2.35:1 (classic anamorphic scope).
    Ratio2_35x1,
    /// 2.76:1 (Ultra Panavision 70).
    Ratio2_76x1,
    /// 5:3 ≈ 1.66:1 (European flat).
    Ratio1_66x1,
    /// 11:8 = 1.375:1 (Academy standard).
    Ratio1_375x1,
}

/// Aspect ratios at or above this long:short value are scope formats: their crop stays a
/// landscape band in portrait captures, matching the viewfinder mask.
pub const SCOPE_FORMAT_MIN_RATIO: f64 = 2.0;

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
            Self::Ratio2_39x1 => Some((239, 100)),
            Self::Ratio1_85x1 => Some((185, 100)),
            Self::Ratio4x5 => Some((5, 4)),
            Self::Ratio2_35x1 => Some((235, 100)),
            Self::Ratio2_76x1 => Some((276, 100)),
            Self::Ratio1_66x1 => Some((5, 3)),
            Self::Ratio1_375x1 => Some((11, 8)),
        }
    }

    /// Whether this frame is a scope format whose crop stays landscape in portrait captures.
    #[must_use]
    pub fn is_scope_format(self) -> bool {
        self.long_short().is_some_and(|(long, short)| {
            f64::from(long) / f64::from(short) >= SCOPE_FORMAT_MIN_RATIO
        })
    }

    /// Maps an optical [`crate::optics::types::FramingAspectRatio`] onto the exact finishing
    /// [`AspectFrame`] the viewfinder mask shows.
    #[must_use]
    pub const fn from_framing_aspect_ratio(
        ratio: crate::optics::types::FramingAspectRatio,
    ) -> Self {
        use crate::optics::types::FramingAspectRatio;
        match ratio {
            FramingAspectRatio::OpenGate => Self::Native,
            FramingAspectRatio::Ratio16x9 => Self::Ratio16x9,
            FramingAspectRatio::Ratio1_85x1 => Self::Ratio1_85x1,
            FramingAspectRatio::Ratio1_66x1 => Self::Ratio1_66x1,
            FramingAspectRatio::Ratio2_35x1 => Self::Ratio2_35x1,
            FramingAspectRatio::Ratio2_39x1 => Self::Ratio2_39x1,
            FramingAspectRatio::Ratio2_76x1 => Self::Ratio2_76x1,
            FramingAspectRatio::Ratio1_375x1 => Self::Ratio1_375x1,
            FramingAspectRatio::Ratio4x3 => Self::Ratio4x3,
            FramingAspectRatio::Ratio1x1 => Self::Ratio1x1,
            FramingAspectRatio::Ratio4x5 => Self::Ratio4x5,
            FramingAspectRatio::Ratio65x24 => Self::Ratio65x24,
            FramingAspectRatio::Ratio3x2 => Self::Ratio3x2,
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
    /// Optional GPS coordinates for geotagging the developed JPEG and DNG.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gps: Option<GpsCoordinates>,
    /// Live-viewfinder brightness at shutter release. When set, RAW negatives are developed with
    /// a global exposure offset solved so the delivered frame matches what the viewfinder showed
    /// (see [`crate::capture::exposure_match`]). Ignored for hardware JPEG sources.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_exposure_match: Option<PreviewExposureMatch>,
}

/// Viewfinder reference for preview-matched RAW development, shared by every platform.
///
/// The platform ISP auto-exposes and tone-maps the live preview, while RAW negatives are metered
/// for highlight headroom and lack the ISP's rendering, so a straight development is typically
/// darker (or, on some front sensors, brighter) than what the user framed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PreviewExposureMatch {
    /// Mean Rec. 709 luma (IRE, 0–100) of the graded live viewfinder frame at shutter release,
    /// as reported by `compute_frame_scopes`.
    pub target_mean_luma_ire: f32,
    /// Exposure offset (EV) from the development recipe to the recipe the viewfinder rendered
    /// with, e.g. a roll-character push/pull that is applied to the negative but not the preview.
    /// The solve renders at `recipe.exposure_compensation + preview_recipe_offset_ev` so such
    /// intentional offsets survive the match.
    pub preview_recipe_offset_ev: f32,
    /// Optional Rec. 709 luma population standard deviation (IRE, `0.0..=50.0`) of the graded
    /// live viewfinder frame inside the active aspect crop. When set, RAW development also
    /// solves a bounded global contrast adjustment (clipped-pixel guarded) so the finished
    /// render matches both the brightness and tonal contrast of what the viewfinder showed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_luma_std_ire: Option<f32>,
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
            let landscape_band =
                display.width >= display.height || framing.aspect.is_scope_format();
            let ratio_wh = if landscape_band {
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

fn scale_pixel_size(size: PixelSize, scale: f64) -> PixelSize {
    PixelSize {
        width: floor_to_pixels(f64::from(size.width) * scale, size.width),
        height: floor_to_pixels(f64::from(size.height) * scale, size.height),
    }
}

/// Largest size with the aspect of `size` and at most `max_pixels` pixels; never upscales.
#[must_use]
pub fn fit_pixel_budget(size: PixelSize, max_pixels: u64) -> PixelSize {
    if size.pixel_count() <= max_pixels || size.is_empty() {
        return size;
    }
    let scale = (u64_to_f64(max_pixels) / u64_to_f64(size.pixel_count())).sqrt();
    scale_pixel_size(size, scale)
}

/// Largest size with the aspect of `size` whose long edge is at most `long_edge`; never upscales.
#[must_use]
pub fn fit_long_edge(size: PixelSize, long_edge: u32) -> PixelSize {
    let current = size.width.max(size.height);
    if current <= long_edge || size.is_empty() {
        return size;
    }
    scale_pixel_size(size, f64::from(long_edge) / f64::from(current))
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
mod tests;
