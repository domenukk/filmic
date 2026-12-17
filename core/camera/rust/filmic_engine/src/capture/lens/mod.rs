//! Lens routing: maps a focal length to the physical camera that can deliver it, and plans the
//! device-specific focal stops offered on the viewfinder lens selector.
//!
//! For every physical camera the 35 mm-equivalent focal length is derived from its real focal
//! length and sensor size. A target focal is served by the camera with the longest equivalent
//! focal that does not exceed it (so the digital crop is ≥ 1); focals no camera reaches return
//! `None` instead of being faked.
//!
//! The selector stops are never a fixed list: [`plan_focal_stops`] derives them from the
//! phone's actual camera modules (each camera at its native field of view plus a
//! [`CROP_STOP_FACTOR`] crop where that doesn't collide with the next longer camera).

use serde::{Deserialize, Serialize};

use super::error::{CaptureError, CaptureErrorKind};

/// Diagonal of a 36 × 24 mm full-frame sensor in millimetres.
pub const FULL_FRAME_DIAGONAL_MM: f32 = 43.266_615;
/// Diagonal of a 36 × 24 mm full-frame sensor in `f64` millimetres.
pub const FULL_FRAME_DIAGONAL_F64_MM: f64 = 43.266_615_305_567_875;
/// Width of a 36 × 24 mm full-frame sensor in millimetres.
pub const FULL_FRAME_SENSOR_WIDTH_MM: f64 = 36.0;
/// Fallback 35 mm-equivalent focal length when hardware optics are unspecified.
pub const DEFAULT_EQUIVALENT_FOCAL_MM: f64 = 24.0;
/// Fallback physical focal length when hardware optics are unspecified.
pub const DEFAULT_PHYSICAL_FOCAL_MM: f64 = 4.5;
/// Minimum horizontal field of view in degrees accepted for FOV-to-focal conversion.
const MIN_VALID_FOV_DEGREES: f64 = 1.0;
/// Maximum horizontal field of view in degrees accepted for FOV-to-focal conversion.
const MAX_VALID_FOV_DEGREES: f64 = 175.0;
/// Rounding scale for tenths of a millimetre.
const TENTHS_ROUND_SCALE: f64 = 10.0;
/// Relative tolerance so a lens whose equivalent focal is a hair longer than the target
/// (e.g. 28.3 mm for a 28 mm pill) still serves it without crop.
pub const FOCAL_MATCH_TOLERANCE: f32 = 0.05;
/// Pixels per megapixel.
const PIXELS_PER_MEGAPIXEL: f64 = 1_000_000.0;
/// No digital crop.
const NO_CROP: f32 = 1.0;
/// Linear digital crop offered as an extra stop on top of every physical camera (2× = half the
/// field of view), mirroring the native-plus-2× steps of phone camera apps.
pub const CROP_STOP_FACTOR: f32 = 2.0;
/// A crop stop is dropped when it lands within this relative distance of (or beyond) the next
/// longer physical camera, whose native optics then serve that focal better.
pub const MIN_CROP_STOP_SEPARATION: f32 = 0.15;

/// One physical camera module with a single focal length (flatten multi-focal lenses into one
/// entry per focal length).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhysicalCamera {
    /// Platform camera identifier (Android physical camera id, iOS device unique id).
    pub camera_id: String,
    /// Real focal length in millimetres (`LENS_INFO_AVAILABLE_FOCAL_LENGTHS`).
    pub focal_length_mm: f32,
    /// Sensor width in millimetres (`SENSOR_INFO_PHYSICAL_SIZE`).
    pub sensor_width_mm: f32,
    /// Sensor height in millimetres.
    pub sensor_height_mm: f32,
    /// Full-resolution output width in pixels.
    pub pixel_width: u32,
    /// Full-resolution output height in pixels.
    pub pixel_height: u32,
}

impl PhysicalCamera {
    fn validate(&self) -> Result<(), CaptureError> {
        let positive = |value: f32| value.is_finite() && value > 0.0;
        if positive(self.focal_length_mm)
            && positive(self.sensor_width_mm)
            && positive(self.sensor_height_mm)
            && self.pixel_width > 0
            && self.pixel_height > 0
        {
            return Ok(());
        }
        Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!(
                "camera '{}' has invalid optics or size: {self:?}",
                self.camera_id
            ),
        ))
    }

    /// 35 mm-equivalent focal length (diagonal field-of-view match).
    #[must_use]
    pub fn equivalent_focal_mm(&self) -> f32 {
        let diagonal = self.sensor_width_mm.hypot(self.sensor_height_mm);
        self.focal_length_mm * FULL_FRAME_DIAGONAL_MM / diagonal
    }

    fn megapixels(&self) -> f64 {
        f64::from(self.pixel_width) * f64::from(self.pixel_height) / PIXELS_PER_MEGAPIXEL
    }
}

/// How a target focal length is delivered.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LensRoute {
    /// Camera that should stream and capture.
    pub physical_camera_id: String,
    /// Linear digital crop factor (≥ 1).
    pub crop_factor: f32,
    /// 35 mm-equivalent focal length of the physical camera.
    pub equivalent_focal_mm: f32,
    /// Megapixels left after the crop (`native MP / crop²`).
    pub effective_megapixels: f32,
}

/// Routes `target_focal_mm` (35 mm equivalent) to the best physical camera.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if the target is not a positive finite value or a
/// camera has invalid optics.
pub fn route_lens(
    target_focal_mm: f32,
    cameras: &[PhysicalCamera],
) -> Result<Option<LensRoute>, CaptureError> {
    if !target_focal_mm.is_finite() || target_focal_mm <= 0.0 {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("target focal {target_focal_mm} mm must be positive"),
        ));
    }
    let mut best: Option<(&PhysicalCamera, f32)> = None;
    for camera in cameras {
        camera.validate()?;
        let equivalent = camera.equivalent_focal_mm();
        if equivalent > target_focal_mm * (NO_CROP + FOCAL_MATCH_TOLERANCE) {
            continue;
        }
        if best.is_none_or(|(_, best_equivalent)| equivalent > best_equivalent) {
            best = Some((camera, equivalent));
        }
    }
    Ok(best.map(|(camera, equivalent)| {
        let crop_factor = (target_focal_mm / equivalent).max(NO_CROP);
        stop_route(camera, equivalent, crop_factor)
    }))
}

/// Plans the device-specific lens-selector stops for `cameras`, ordered from widest to longest.
///
/// Every physical camera contributes its native field of view (crop 1). Each camera
/// additionally offers a [`CROP_STOP_FACTOR`] digital crop unless that focal falls within
/// [`MIN_CROP_STOP_SEPARATION`] of (or beyond) the next longer camera, whose own optics serve it
/// better. Cameras duplicating another camera's equivalent focal (within
/// [`FOCAL_MATCH_TOLERANCE`]) collapse to the one with the most megapixels.
///
/// The framed focal of each stop is `equivalent_focal_mm × crop_factor`; a native stop is the
/// one with `crop_factor == 1`.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if a camera has invalid optics.
pub fn plan_focal_stops(cameras: &[PhysicalCamera]) -> Result<Vec<LensRoute>, CaptureError> {
    let mut modules: Vec<(&PhysicalCamera, f32)> = Vec::with_capacity(cameras.len());
    for camera in cameras {
        camera.validate()?;
        modules.push((camera, camera.equivalent_focal_mm()));
    }
    modules.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut distinct: Vec<(&PhysicalCamera, f32)> = Vec::with_capacity(modules.len());
    for (camera, equivalent) in modules {
        match distinct.last_mut() {
            Some((kept, kept_equivalent))
                if equivalent <= *kept_equivalent * (NO_CROP + FOCAL_MATCH_TOLERANCE) =>
            {
                if camera.megapixels() > kept.megapixels() {
                    *kept = camera;
                    *kept_equivalent = equivalent;
                }
            }
            _ => distinct.push((camera, equivalent)),
        }
    }

    let mut stops = Vec::with_capacity(distinct.len() * 2);
    for (index, &(camera, equivalent)) in distinct.iter().enumerate() {
        stops.push(stop_route(camera, equivalent, NO_CROP));
        let crop_focal = equivalent * CROP_STOP_FACTOR;
        let collides_with_next = distinct
            .get(index + 1)
            .is_some_and(|&(_, next)| crop_focal > next * (NO_CROP - MIN_CROP_STOP_SEPARATION));
        if !collides_with_next {
            stops.push(stop_route(camera, equivalent, CROP_STOP_FACTOR));
        }
    }
    stops.sort_by(|a, b| {
        (a.equivalent_focal_mm * a.crop_factor).total_cmp(&(b.equivalent_focal_mm * b.crop_factor))
    });
    Ok(stops)
}

fn stop_route(camera: &PhysicalCamera, equivalent: f32, crop_factor: f32) -> LensRoute {
    let crop_area = f64::from(crop_factor) * f64::from(crop_factor);
    LensRoute {
        physical_camera_id: camera.camera_id.clone(),
        crop_factor,
        equivalent_focal_mm: equivalent,
        effective_megapixels: megapixels_to_f32(camera.megapixels() / crop_area),
    }
}

// SAFETY-OF-CAST: megapixel counts of real sensors (< 10^4) are representable in f32.
#[expect(
    clippy::cast_possible_truncation,
    reason = "megapixel counts of real sensors are small and representable in f32"
)]
const fn megapixels_to_f32(value: f64) -> f32 {
    value as f32
}

fn valid_focal_and_sensor_diagonal(
    focal_mm: f64,
    sensor_width_mm: f64,
    sensor_height_mm: f64,
) -> Option<f64> {
    if !focal_mm.is_finite()
        || !sensor_width_mm.is_finite()
        || !sensor_height_mm.is_finite()
        || focal_mm <= 0.0
        || sensor_width_mm <= 0.0
        || sensor_height_mm <= 0.0
    {
        return None;
    }
    let diag = sensor_width_mm.hypot(sensor_height_mm);
    (diag > 0.0 && diag.is_finite()).then_some(diag)
}

/// Computes the 35 mm-equivalent focal length from physical `focal_length_mm` and sensor
/// dimensions (`sensor_width_mm × sensor_height_mm`), falling back to [`DEFAULT_EQUIVALENT_FOCAL_MM`]
/// when any input is non-finite or non-positive.
#[must_use]
pub fn equivalent_focal_from_sensor_mm(
    focal_length_mm: f64,
    sensor_width_mm: f64,
    sensor_height_mm: f64,
) -> f64 {
    valid_focal_and_sensor_diagonal(focal_length_mm, sensor_width_mm, sensor_height_mm)
        .map_or(DEFAULT_EQUIVALENT_FOCAL_MM, |diag| {
            focal_length_mm * (FULL_FRAME_DIAGONAL_F64_MM / diag)
        })
}

/// Computes the physical focal length (`mm`) from a 35 mm-equivalent focal length and sensor
/// dimensions (`sensor_width_mm × sensor_height_mm`).
#[must_use]
pub fn focal_length_from_equivalent_mm(
    equivalent_focal_mm: f64,
    sensor_width_mm: f64,
    sensor_height_mm: f64,
) -> f64 {
    valid_focal_and_sensor_diagonal(equivalent_focal_mm, sensor_width_mm, sensor_height_mm)
        .map_or(DEFAULT_PHYSICAL_FOCAL_MM, |diag| {
            equivalent_focal_mm * (diag / FULL_FRAME_DIAGONAL_F64_MM)
        })
}

/// Computes the 35 mm-equivalent focal length from a horizontal field-of-view angle in degrees
/// (`36.0 / (2 * tan(fov_rad / 2))`), rounded to 0.1 mm, or `0.0` if `fov_degrees` is outside
/// `(1.0, 175.0)`.
#[must_use]
pub fn equivalent_focal_from_horizontal_fov_deg(fov_degrees: f64) -> f64 {
    equivalent_focal_from_horizontal_fov_and_aspect_deg(fov_degrees, 3, 2)
}

/// Computes the diagonal-matched 35 mm-equivalent focal length from a horizontal field-of-view
/// angle in degrees and active frame aspect (`width_px × height_px`), rounded to 0.1 mm, or `0.0`
/// if `fov_degrees` is outside `(1.0, 175.0)` or dimensions are zero.
#[must_use]
pub fn equivalent_focal_from_horizontal_fov_and_aspect_deg(
    fov_degrees: f64,
    width_px: u32,
    height_px: u32,
) -> f64 {
    if !fov_degrees.is_finite()
        || fov_degrees <= MIN_VALID_FOV_DEGREES
        || fov_degrees >= MAX_VALID_FOV_DEGREES
        || width_px == 0
        || height_px == 0
    {
        return 0.0;
    }
    let half_rad = fov_degrees.to_radians() * 0.5;
    let tan_half = half_rad.tan();
    if tan_half <= 0.0 || !tan_half.is_finite() {
        return 0.0;
    }
    let w = f64::from(width_px.max(height_px));
    let h = f64::from(width_px.min(height_px));
    let diag = w.hypot(h);
    let equiv_half_width_mm = 0.5 * FULL_FRAME_DIAGONAL_F64_MM * (w / diag);
    let computed = equiv_half_width_mm / tan_half;
    if computed.is_finite() && computed > 1.0 {
        (computed * TENTHS_ROUND_SCALE).round() / TENTHS_ROUND_SCALE
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests;
