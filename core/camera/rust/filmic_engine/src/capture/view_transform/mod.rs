//! Viewfinder-to-sensor coordinate mapper for tap-to-focus and spot metering (`S5`).
//!
//! Maps a normalized viewport tap [`ViewPoint`] through the preview [`PreviewFit`] (`Cover` or
//! `Contain`), lens [`FramingSpec`] (`crop_factor` + [`AspectFrame`]), device [`CaptureOrientation`],
//! sensor mount rotation, and front-camera horizontal mirroring into an active-array
//! [`SensorRegion`].

use serde::{Deserialize, Serialize};

use super::{
    error::{CaptureError, CaptureErrorKind},
    finishing::{AspectFrame, FramingSpec, display_crop_rect},
    orientation::{CaptureOrientation, LensFacing, dng_tiff_orientation},
    transform::{PixelSize, TiffOrientation},
};

/// Neutral midpoint in normalized `[0.0, 1.0]` coordinates.
const HALF_NORM: f64 = 0.5;
/// Lower bound of normalized `[0.0, 1.0]` coordinates.
const MIN_NORM: f64 = 0.0;
/// Upper bound of normalized `[0.0, 1.0]` coordinates.
const MAX_NORM: f64 = 1.0;
/// Smallest valid normalized metering region half-size (`> 0.0`).
const MIN_REGION_HALF_SIZE_NORM: f32 = 1e-4;
/// Largest valid normalized metering region half-size (`0.5` = full sensor width/height).
const MAX_REGION_HALF_SIZE_NORM: f32 = 0.5;
/// Minimum metering box half-size in sensor pixels.
const MIN_HALF_EXTENT_PX: f64 = 1.0;

/// How the upright framed camera preview is fitted inside the viewfinder viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PreviewFit {
    /// Scales uniformly so the preview fills the entire viewport, cropping the overhanging axis.
    Cover,
    /// Scales uniformly so the entire framed preview fits inside the viewport (letterbox/pillarbox).
    Contain,
}

/// Normalized `[0.0, 1.0]` tap coordinate inside the viewfinder widget (`(0, 0)` = top-left).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ViewPoint {
    /// Horizontal viewport coordinate (`0.0` = left edge, `1.0` = right edge).
    pub x_norm: f32,
    /// Vertical viewport coordinate (`0.0` = top edge, `1.0` = bottom edge).
    pub y_norm: f32,
}

/// Complete viewfinder-to-sensor geometric state at the moment of a focus/metering gesture.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ViewTransform {
    /// Viewfinder viewport width in logical or physical pixels (`> 0`).
    pub viewport_width: f32,
    /// Viewfinder viewport height in logical or physical pixels (`> 0`).
    pub viewport_height: f32,
    /// Active sensor pixel array width (`> 0`).
    pub sensor_width: u32,
    /// Active sensor pixel array height (`> 0`).
    pub sensor_height: u32,
    /// How the framed preview is scaled into the viewport.
    pub fit: PreviewFit,
    /// Digital lens crop factor (`>= 1.0`).
    pub crop_factor: f32,
    /// Active frame aspect ratio.
    pub aspect: AspectFrame,
    /// Sensor mount orientation in clockwise degrees (`0`, `90`, `180`, or `270`).
    pub sensor_orientation_degrees: i32,
    /// Which way the active camera faces (`Front` previews are horizontally mirrored).
    pub lens_facing: LensFacing,
    /// Resolved device capture orientation.
    pub capture_orientation: CaptureOrientation,
    /// Half-size of the AF/AE metering box as a fraction of the sensor (`(0.0, 0.5]`).
    pub region_half_size_norm: f32,
}

/// Mapped AF/AE metering region in sensor active-array coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SensorRegion {
    /// Left edge in sensor pixels (`0 <= left < right <= sensor_width`).
    pub left: u32,
    /// Top edge in sensor pixels (`0 <= top < bottom <= sensor_height`).
    pub top: u32,
    /// Right edge in sensor pixels (`left < right <= sensor_width`).
    pub right: u32,
    /// Bottom edge in sensor pixels (`top < bottom <= sensor_height`).
    pub bottom: u32,
    /// Center X in sensor pixels (`left <= center_x <= right`).
    pub center_x: u32,
    /// Center Y in sensor pixels (`top <= center_y <= bottom`).
    pub center_y: u32,
    /// Normalized center X in `[0.0, 1.0]` sensor coordinates.
    pub norm_x: f32,
    /// Normalized center Y in `[0.0, 1.0]` sensor coordinates.
    pub norm_y: f32,
}

fn validate_view_point_and_transform(
    point: ViewPoint,
    transform: &ViewTransform,
) -> Result<u32, CaptureError> {
    if !point.x_norm.is_finite() || !point.y_norm.is_finite() {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("non-finite view point ({}, {})", point.x_norm, point.y_norm),
        ));
    }
    if !transform.viewport_width.is_finite()
        || !transform.viewport_height.is_finite()
        || transform.viewport_width <= 0.0
        || transform.viewport_height <= 0.0
    {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!(
                "viewport dimensions ({}, {}) must be finite and positive",
                transform.viewport_width, transform.viewport_height
            ),
        ));
    }
    if !transform.region_half_size_norm.is_finite()
        || !(MIN_REGION_HALF_SIZE_NORM..=MAX_REGION_HALF_SIZE_NORM)
            .contains(&transform.region_half_size_norm)
    {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!(
                "region_half_size_norm {} must be in [{MIN_REGION_HALF_SIZE_NORM}, {MAX_REGION_HALF_SIZE_NORM}]",
                transform.region_half_size_norm
            ),
        ));
    }
    u32::try_from(transform.sensor_orientation_degrees).map_err(|_| {
        CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!(
                "sensor orientation {}° cannot be negative",
                transform.sensor_orientation_degrees
            ),
        )
    })
}

/// Maps a normalized viewfinder tap [`ViewPoint`] to a [`SensorRegion`] in sensor active-array space.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if the viewport/sensor dimensions, `point`,
/// `crop_factor`, `sensor_orientation_degrees`, or `region_half_size_norm` are invalid.
pub fn map_view_point_to_sensor(
    point: ViewPoint,
    transform: &ViewTransform,
) -> Result<SensorRegion, CaptureError> {
    let sensor_deg = validate_view_point_and_transform(point, transform)?;
    let base_orientation = dng_tiff_orientation(
        sensor_deg,
        transform.lens_facing,
        transform.capture_orientation,
    )?;
    // Front-facing live viewfinder previews are mirrored horizontally in upright display space.
    let view_orientation = match transform.lens_facing {
        LensFacing::Front => base_orientation.then(TiffOrientation::TopRight),
        LensFacing::Back | LensFacing::External => base_orientation,
    };

    let stored_size = PixelSize {
        width: transform.sensor_width,
        height: transform.sensor_height,
    };
    let display_size = view_orientation.display_size(stored_size);
    let display_crop = display_crop_rect(
        display_size,
        FramingSpec {
            crop_factor: transform.crop_factor,
            aspect: transform.aspect,
        },
    )?;

    let vp_w = f64::from(transform.viewport_width);
    let vp_h = f64::from(transform.viewport_height);
    let crop_w = f64::from(display_crop.width);
    let crop_h = f64::from(display_crop.height);
    let scale = match transform.fit {
        PreviewFit::Cover => (vp_w / crop_w).max(vp_h / crop_h),
        PreviewFit::Contain => (vp_w / crop_w).min(vp_h / crop_h),
    };
    let scaled_w = crop_w * scale;
    let scaled_h = crop_h * scale;

    let x_vp = f64::from(point.x_norm).clamp(MIN_NORM, MAX_NORM);
    let y_vp = f64::from(point.y_norm).clamp(MIN_NORM, MAX_NORM);
    let u_crop = (HALF_NORM + (x_vp - HALF_NORM) * (vp_w / scaled_w)).clamp(MIN_NORM, MAX_NORM);
    let v_crop = (HALF_NORM + (y_vp - HALF_NORM) * (vp_h / scaled_h)).clamp(MIN_NORM, MAX_NORM);

    let crop_origin_x = (f64::from(display_size.width) - crop_w) * HALF_NORM;
    let crop_origin_y = (f64::from(display_size.height) - crop_h) * HALF_NORM;
    let display_x = crop_origin_x + u_crop * crop_w;
    let display_y = crop_origin_y + v_crop * crop_h;
    let display_u = (display_x / f64::from(display_size.width)).clamp(MIN_NORM, MAX_NORM);
    let display_v = (display_y / f64::from(display_size.height)).clamp(MIN_NORM, MAX_NORM);

    let (sensor_u, sensor_v) = display_uv_to_sensor_uv(view_orientation, display_u, display_v);
    Ok(build_sensor_region(
        stored_size,
        sensor_u,
        sensor_v,
        f64::from(transform.region_half_size_norm),
    ))
}

/// Maps normalized `[0.0, 1.0]` upright display coordinates `(du, dv)` back to normalized stored
/// sensor coordinates `(su, sv)` using the exact dihedral action of [`TiffOrientation`].
const fn display_uv_to_sensor_uv(orientation: TiffOrientation, du: f64, dv: f64) -> (f64, f64) {
    match orientation {
        TiffOrientation::TopLeft => (du, dv),
        TiffOrientation::TopRight => (MAX_NORM - du, dv),
        TiffOrientation::BottomRight => (MAX_NORM - du, MAX_NORM - dv),
        TiffOrientation::BottomLeft => (du, MAX_NORM - dv),
        TiffOrientation::LeftTop => (dv, du),
        TiffOrientation::RightTop => (dv, MAX_NORM - du),
        TiffOrientation::RightBottom => (MAX_NORM - dv, MAX_NORM - du),
        TiffOrientation::LeftBottom => (MAX_NORM - dv, du),
    }
}

// SAFETY-OF-CAST: Clamped sensor coordinates and normalized [0.0, 1.0] values fit in u32 and f32.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "sensor pixel bounds are clamped to [0, width/height] (u32) and norm_x/norm_y to [0.0, 1.0] (f32)"
)]
fn build_sensor_region(
    stored: PixelSize,
    sensor_u: f64,
    sensor_v: f64,
    half_size_norm: f64,
) -> SensorRegion {
    let width_f = f64::from(stored.width);
    let height_f = f64::from(stored.height);
    let target_px_x = (sensor_u * width_f).clamp(MIN_NORM, width_f);
    let target_px_y = (sensor_v * height_f).clamp(MIN_NORM, height_f);
    let half_w = (half_size_norm * width_f).round().max(MIN_HALF_EXTENT_PX);
    let half_h = (half_size_norm * height_f).round().max(MIN_HALF_EXTENT_PX);

    let max_left = f64::from(stored.width - 1);
    let max_top = f64::from(stored.height - 1);
    let left = (target_px_x - half_w).round().clamp(MIN_NORM, max_left) as u32;
    let top = (target_px_y - half_h).round().clamp(MIN_NORM, max_top) as u32;
    let right = (target_px_x + half_w)
        .round()
        .clamp(f64::from(left + 1), width_f) as u32;
    let bottom = (target_px_y + half_h)
        .round()
        .clamp(f64::from(top + 1), height_f) as u32;
    let center_x = target_px_x.round().clamp(f64::from(left), f64::from(right)) as u32;
    let center_y = target_px_y.round().clamp(f64::from(top), f64::from(bottom)) as u32;

    SensorRegion {
        left,
        top,
        right,
        bottom,
        center_x,
        center_y,
        norm_x: sensor_u.clamp(MIN_NORM, MAX_NORM) as f32,
        norm_y: sensor_v.clamp(MIN_NORM, MAX_NORM) as f32,
    }
}

#[cfg(test)]
mod tests;
