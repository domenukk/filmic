//! Lens routing: maps a turret focal length to the physical camera that can deliver it.
//!
//! For every physical camera the 35 mm-equivalent focal length is derived from its real focal
//! length and sensor size. A target focal is served by the camera with the longest equivalent
//! focal that does not exceed it (so the digital crop is ≥ 1); focals no camera reaches return
//! `None` instead of being faked.

use serde::{Deserialize, Serialize};

use super::error::{CaptureError, CaptureErrorKind};

/// Diagonal of a 36 × 24 mm full-frame sensor in millimetres.
pub const FULL_FRAME_DIAGONAL_MM: f32 = 43.266_615;
/// Relative tolerance so a lens whose equivalent focal is a hair longer than the target
/// (e.g. 28.3 mm for a 28 mm pill) still serves it without crop.
pub const FOCAL_MATCH_TOLERANCE: f32 = 0.05;
/// Pixels per megapixel.
const PIXELS_PER_MEGAPIXEL: f64 = 1_000_000.0;
/// No digital crop.
const NO_CROP: f32 = 1.0;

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
        let crop_area = f64::from(crop_factor) * f64::from(crop_factor);
        LensRoute {
            physical_camera_id: camera.camera_id.clone(),
            crop_factor,
            equivalent_focal_mm: equivalent,
            effective_megapixels: megapixels_to_f32(camera.megapixels() / crop_area),
        }
    }))
}

// SAFETY-OF-CAST: megapixel counts of real sensors (< 10^4) are representable in f32.
#[expect(
    clippy::cast_possible_truncation,
    reason = "megapixel counts of real sensors are small and representable in f32"
)]
const fn megapixels_to_f32(value: f64) -> f32 {
    value as f32
}

#[cfg(test)]
#[path = "lens_tests.rs"]
mod tests;
