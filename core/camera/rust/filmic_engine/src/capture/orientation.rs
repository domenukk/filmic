//! Device orientation from gravity, with hysteresis, and the capture → TIFF orientation mapping.
//!
//! Gravity convention (shared with every native plugin):
//! - units of g, device axes: `x` → right edge, `y` → top edge, `z` → out of the screen;
//! - the vector points toward the ground, so an upright portrait phone reads about `(0, -1, 0)`
//!   (Core Motion convention);
//! - samples are unfiltered; all smoothing/hysteresis happens in [`resolve_capture_orientation`].

use serde::{Deserialize, Serialize};

use super::{
    error::{CaptureError, CaptureErrorKind},
    transform::TiffOrientation,
};

/// Degrees in a quarter turn.
const QUARTER_TURN_DEG: f32 = 90.0;
/// Degrees in a full turn.
const FULL_TURN_DEG: f32 = 360.0;
/// Half of a quarter turn: the nominal boundary between two orientations.
const ORIENTATION_BOUNDARY_DEG: f32 = 45.0;
/// Extra rotation past the 45° boundary needed before the orientation changes.
pub const ORIENTATION_HYSTERESIS_DEG: f32 = 15.0;
/// Tilt from flat (screen facing up or down) below which the last orientation is kept.
pub const FLAT_TILT_MAX_DEG: f32 = 25.0;
/// Gravity magnitude (in g) below which a sample carries no usable direction.
const MIN_GRAVITY_MAGNITUDE_G: f32 = 0.1;
/// Number of quarter turns in a full rotation.
const QUARTER_TURNS_PER_REVOLUTION: u8 = 4;
/// Degrees in a quarter turn, as an integer sensor-mount step.
const SENSOR_ORIENTATION_STEP_DEG: u32 = 90;
/// Sensor mounts are one of four quarter turns.
const SENSOR_ORIENTATION_LIMIT_DEG: u32 = 360;

/// Where a gravity sample came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GravitySource {
    /// Fused gravity sensor (Android `TYPE_GRAVITY`, iOS `CMDeviceMotion.gravity`).
    Gravity,
    /// Raw accelerometer (includes hand motion).
    Accelerometer,
    /// Fixed orientation reported by a desktop or a device without motion sensors.
    Fixed,
}

/// Gravity vector in units of g, in device axes (see the module docs for the convention).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GravityVector {
    /// Component along the device's right edge.
    pub x: f32,
    /// Component along the device's top edge.
    pub y: f32,
    /// Component out of the screen.
    pub z: f32,
    /// Sensor that produced the sample.
    pub source: GravitySource,
}

/// Device rotation from its natural portrait orientation, clockwise, in quarter turns
/// (same convention as Android `OrientationEventListener`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CaptureOrientation {
    /// Upright portrait.
    Deg0,
    /// Rotated 90° clockwise: the top edge points right (landscape).
    Deg90,
    /// Upside-down portrait.
    Deg180,
    /// Rotated 270° clockwise: the top edge points left (landscape).
    Deg270,
}

impl CaptureOrientation {
    /// All orientations in clockwise order.
    pub const ALL: [Self; 4] = [Self::Deg0, Self::Deg90, Self::Deg180, Self::Deg270];

    /// Clockwise quarter turns (0–3).
    #[must_use]
    pub const fn quarter_turns(self) -> u8 {
        match self {
            Self::Deg0 => 0,
            Self::Deg90 => 1,
            Self::Deg180 => 2,
            Self::Deg270 => 3,
        }
    }

    fn center_deg(self) -> f32 {
        f32::from(self.quarter_turns()) * QUARTER_TURN_DEG
    }
}

/// Which way the capturing camera faces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LensFacing {
    /// Rear camera: rotates with the device.
    Back,
    /// Selfie camera: rotates with the device in the opposite direction.
    Front,
    /// External camera (USB/tethered): does not rotate with the device.
    External,
}

/// Smallest absolute angle between two directions in degrees (0–180).
fn angular_distance_deg(a: f32, b: f32) -> f32 {
    let diff = (a - b).rem_euclid(FULL_TURN_DEG);
    diff.min(FULL_TURN_DEG - diff)
}

/// Resolves the device orientation from a gravity sample.
///
/// - The orientation only changes once the device is more than
///   `45° + ORIENTATION_HYSTERESIS_DEG` away from the previous orientation, so it never flickers
///   around the diagonal.
/// - When the phone lies within [`FLAT_TILT_MAX_DEG`] of flat (face up or face down), or the
///   sample has no usable direction (non-finite or near-zero magnitude), `previous` is kept.
#[must_use]
pub fn resolve_capture_orientation(
    gravity: GravityVector,
    previous: CaptureOrientation,
) -> CaptureOrientation {
    let GravityVector { x, y, z, source } = gravity;
    if !(x.is_finite() && y.is_finite() && z.is_finite()) {
        log::warn!("non-finite {source:?} gravity sample ({x}, {y}, {z}); keeping {previous:?}");
        return previous;
    }
    let magnitude = (x * x + y * y + z * z).sqrt();
    if magnitude < MIN_GRAVITY_MAGNITUDE_G {
        log::debug!("{source:?} gravity magnitude {magnitude} g too small; keeping {previous:?}");
        return previous;
    }
    let planar = x.hypot(y);
    if planar / magnitude < FLAT_TILT_MAX_DEG.to_radians().sin() {
        return previous;
    }
    // Clockwise device rotation: upright (0, -1) → 0°, top edge right (1, 0) → 90°.
    let rotation_deg = x.atan2(-y).to_degrees().rem_euclid(FULL_TURN_DEG);
    if angular_distance_deg(rotation_deg, previous.center_deg())
        <= ORIENTATION_BOUNDARY_DEG + ORIENTATION_HYSTERESIS_DEG
    {
        return previous;
    }
    CaptureOrientation::ALL
        .into_iter()
        .fold(CaptureOrientation::Deg0, |nearest, candidate| {
            if angular_distance_deg(rotation_deg, candidate.center_deg())
                < angular_distance_deg(rotation_deg, nearest.center_deg())
            {
                candidate
            } else {
                nearest
            }
        })
}

/// TIFF/EXIF orientation of a still from the sensor mount, lens facing, and device orientation.
///
/// Follows the Android `JPEG_ORIENTATION` convention: the clockwise rotation is
/// `sensor_orientation + device_orientation` for the back camera and
/// `sensor_orientation − device_orientation` for the front camera (its rotation direction is
/// mirrored because it faces the user). External cameras do not rotate with the device, so only
/// their sensor mount counts. Stills are never pixel-mirrored, so the result is always one of
/// the four pure rotations.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if `sensor_orientation_degrees` is not one of
/// 0, 90, 180, 270.
pub fn dng_tiff_orientation(
    sensor_orientation_degrees: u32,
    lens_facing: LensFacing,
    capture_orientation: CaptureOrientation,
) -> Result<TiffOrientation, CaptureError> {
    let invalid = || {
        CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("sensor orientation {sensor_orientation_degrees}° is not 0/90/180/270"),
        )
    };
    if !sensor_orientation_degrees.is_multiple_of(SENSOR_ORIENTATION_STEP_DEG)
        || sensor_orientation_degrees >= SENSOR_ORIENTATION_LIMIT_DEG
    {
        return Err(invalid());
    }
    let sensor_turns = u8::try_from(sensor_orientation_degrees / SENSOR_ORIENTATION_STEP_DEG)
        .map_err(|_| invalid())?;
    let device_turns = capture_orientation.quarter_turns();
    let total_turns = match lens_facing {
        LensFacing::Back => sensor_turns + device_turns,
        LensFacing::Front => sensor_turns + QUARTER_TURNS_PER_REVOLUTION - device_turns,
        LensFacing::External => sensor_turns,
    };
    Ok(TiffOrientation::from_clockwise_quarter_turns(total_turns))
}

#[cfg(test)]
#[path = "orientation_tests.rs"]
mod tests;
