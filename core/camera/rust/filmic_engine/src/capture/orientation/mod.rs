//! Device orientation from gravity, with hysteresis, and the capture → TIFF orientation mapping.
//!
//! Gravity convention (shared with every native plugin):
//! - Right-handed device axes in units of `g`:
//!   - `+x` → right edge of the portrait screen (viewer's right hand when looking at the glass),
//!   - `+y` → top edge of the portrait screen (away from the viewer's chest / toward forehead),
//!   - `+z` → out of the screen toward the viewer's face;
//! - The vector points toward the ground (Core Motion convention), so:
//!   - Upright portrait reads `(0, -1, 0)`;
//!   - Screen-up flat-lay (looking down at table, rear lens pointing nadir) reads `(0, 0, -1)`;
//!   - Screen-down overhead (holding phone overhead looking up at screen toward ceiling, rear lens
//!     pointing zenith) reads `(0, 0, +1)`.
//! - **2D Plumb Spirit Level sign invariance across screen-up (`z < 0`) and screen-down (`z > 0`)**:
//!   Because the viewer always looks at the `+z` glass face, lowering the right edge (`+x`) gives
//!   `g · (+x) = x > 0` and lowering the bottom edge (`-y`) gives `g · (-y) = -y > 0` in **both**
//!   screen-up (`z < 0`) and screen-down (`z > 0`) poses. Therefore `(portrait_x, portrait_y) =
//!   (x / denom, -y / denom)` moves identically downhill toward the physically lowered edge in both
//!   poses, and `rotate_portrait_plumb_to_orientation` maps it into `previous.orientation`'s UI
//!   frame (paired with `ViewfinderGridPainter.effectiveHorizonBaseTurns` on portrait-locked vs.
//!   auto-rotated landscape viewports).
//! - Samples are unfiltered; all smoothing/hysteresis happens in [`resolve_capture_orientation`]
//!   and [`evaluate_horizon_level`].

use serde::{Deserialize, Serialize};

use super::{
    error::{CaptureError, CaptureErrorKind},
    transform::TiffOrientation,
};

/// Degrees in a quarter turn.
const QUARTER_TURN_DEG: f32 = 90.0;
/// Degrees in a half turn.
const HALF_TURN_DEG: f32 = 180.0;
/// Degrees in a full turn.
const FULL_TURN_DEG: f32 = 360.0;
/// Half of a quarter turn: the nominal boundary between two orientations.
const ORIENTATION_BOUNDARY_DEG: f32 = 45.0;
/// Extra rotation past the 45° boundary needed before the orientation changes.
pub const ORIENTATION_HYSTERESIS_DEG: f32 = 7.5;
/// Tilt from flat (screen facing up or down) below which the last orientation is kept and
/// [`HorizonLevelMode::Plumb`] engages.
pub const FLAT_TILT_MAX_DEG: f32 = 25.0;
/// Tilt from flat above which [`HorizonLevelMode::Plumb`] exits back to [`HorizonLevelMode::Horizon`].
pub const FLAT_TILT_EXIT_DEG: f32 = 28.0;
/// Gravity magnitude (in g) below which a sample carries no usable direction.
const MIN_GRAVITY_MAGNITUDE_G: f32 = 0.1;
/// Number of quarter turns in a full rotation.
const QUARTER_TURNS_PER_REVOLUTION: u8 = 4;
/// Quarter-turn index of [`CaptureOrientation::Deg270`].
const DEG_270_QUARTER_TURNS: u8 = 3;
/// Fractional turn of 90°.
const QUARTER_TURN_FRACTION: f32 = 0.25;
/// Fractional turn of 180°.
const HALF_TURN_FRACTION: f32 = 0.5;
/// Signed integer degrees in 90°.
const QUARTER_TURN_SIGNED_DEG: i32 = 90;
/// Signed integer degrees in 180°.
const HALF_TURN_SIGNED_DEG: i32 = 180;
/// Degrees in a quarter turn, as an integer sensor-mount step.
const SENSOR_ORIENTATION_STEP_DEG: u32 = 90;
/// Sensor mounts are one of four quarter turns.
const SENSOR_ORIENTATION_LIMIT_DEG: u32 = 360;
/// Maximum displayed horizon roll angle in degrees.
pub const HORIZON_ROLL_CLAMP_DEG: f32 = 45.0;
/// Quantization scale (`0.1°` step) for electronic horizon roll readouts.
const HORIZON_ROLL_QUANTIZATION_SCALE: f32 = 10.0;
/// Minimum change in degrees required to update a settled horizon roll readout.
pub const HORIZON_ROLL_MIN_DELTA_DEG: f32 = 0.15;
/// Roll angle below which the horizon readout snaps cleanly to `0.0°`.
const HORIZON_ROLL_ZERO_SNAP_DEG: f32 = 0.05;
/// Roll angle at or above which [`HorizonLevelMode::DutchAngle`] engages.
pub const DUTCH_ANGLE_ENTER_DEG: f32 = 25.0;
/// Roll angle below which [`HorizonLevelMode::DutchAngle`] returns to [`HorizonLevelMode::Horizon`].
pub const DUTCH_ANGLE_EXIT_DEG: f32 = 22.0;
/// Roll threshold in degrees to enter level lock (`is_level = true`) in [`HorizonLevelMode::Horizon`].
pub const HORIZON_LEVEL_ENTER_DEG: f32 = 0.6;
/// Roll threshold in degrees to retain level lock (`is_level = true`) in [`HorizonLevelMode::Horizon`].
pub const HORIZON_LEVEL_EXIT_DEG: f32 = 0.9;
/// Tilt threshold in degrees from horizontal to enter level lock in [`HorizonLevelMode::Plumb`].
pub const PLUMB_LEVEL_ENTER_DEG: f32 = 1.0;
/// Tilt threshold in degrees from horizontal to retain level lock in [`HorizonLevelMode::Plumb`].
pub const PLUMB_LEVEL_EXIT_DEG: f32 = 1.4;
/// Quantization scale (`0.01` step) for normalized 2D plumb coordinates.
const PLUMB_NORM_QUANTIZATION_SCALE: f32 = 100.0;
/// Minimum change required to update a settled normalized plumb coordinate.
const PLUMB_NORM_MIN_DELTA: f32 = 0.015;
/// Normalized plumb offset below which the coordinate snaps cleanly to `0.0`.
const PLUMB_NORM_ZERO_SNAP: f32 = 0.005;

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
#[flutter_rust_bridge::frb(dart_code = "
  /// Stationary upright portrait sample for desktop/web devices without motion sensors.
  static const GravityVector fixedUpright = GravityVector(
    x: 0.0,
    y: -1.0,
    z: 0.0,
    source: GravitySource.fixed,
  );
")]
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
            Self::Deg270 => DEG_270_QUARTER_TURNS,
        }
    }

    /// Counter-rotation in turns (`-0.25`, `0.0`, `0.25`, `0.5`) to keep UI badges upright
    /// in world space when the device is rotated clockwise by `self`.
    #[must_use]
    pub const fn counter_rotation_turns(self) -> f32 {
        match self {
            Self::Deg0 => 0.0,
            Self::Deg90 => -QUARTER_TURN_FRACTION,
            Self::Deg180 => HALF_TURN_FRACTION,
            Self::Deg270 => QUARTER_TURN_FRACTION,
        }
    }

    /// Counter-rotation in degrees (`-90`, `0`, `90`, `180`) to keep UI badges upright
    /// in world space when the device is rotated clockwise by `self`.
    #[must_use]
    pub const fn counter_rotation_degrees(self) -> i32 {
        match self {
            Self::Deg0 => 0,
            Self::Deg90 => -QUARTER_TURN_SIGNED_DEG,
            Self::Deg180 => HALF_TURN_SIGNED_DEG,
            Self::Deg270 => QUARTER_TURN_SIGNED_DEG,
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

/// Computes the clockwise preview rotation (`0`, `90`, `180`, `270`) aligning a sensor-native frame
/// with `display_rotation_degrees` (`Surface.ROTATION_*`), delegating to the shared `yuv-log` `SSoT`
/// so [`LensFacing::External`] stays invariant across non-zero display rotations just like
/// [`dng_tiff_orientation`].
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if `sensor_orientation_degrees` is not `0/90/180/270`.
pub fn relative_preview_rotation_degrees(
    sensor_orientation_degrees: u32,
    lens_facing: LensFacing,
    display_rotation_degrees: i32,
) -> Result<u32, CaptureError> {
    if !sensor_orientation_degrees.is_multiple_of(SENSOR_ORIENTATION_STEP_DEG)
        || sensor_orientation_degrees >= SENSOR_ORIENTATION_LIMIT_DEG
    {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("sensor orientation {sensor_orientation_degrees}° is not 0/90/180/270"),
        ));
    }
    let yuv_facing = match lens_facing {
        LensFacing::Back => yuv_log::CameraLensFacing::Back,
        LensFacing::Front => yuv_log::CameraLensFacing::Front,
        LensFacing::External => yuv_log::CameraLensFacing::External,
    };
    let sensor_i32 = i32::try_from(sensor_orientation_degrees).map_err(|_| {
        CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("sensor orientation {sensor_orientation_degrees}° overflows i32"),
        )
    })?;
    let deg = yuv_log::compute_relative_preview_rotation_degrees_for_facing(
        sensor_i32,
        display_rotation_degrees,
        yuv_facing,
    );
    u32::try_from(deg).map_err(|_| {
        CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("normalized rotation {deg}° is negative"),
        )
    })
}

/// Active display mode of the electronic viewfinder spirit level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HorizonLevelMode {
    /// Device has no live motion sensor ([`GravitySource::Fixed`]).
    Unavailable,
    /// Standard 1D electronic horizon roll bar within the engagement band.
    Horizon,
    /// Intentional steep tilt outside the horizon engagement band.
    DutchAngle,
    /// Overhead / flat-lay 2D bullseye plumb level when the screen is nearly horizontal.
    Plumb,
}

/// Complete resolved device orientation and electronic horizon / plumb level state.
#[flutter_rust_bridge::frb(dart_code = "
  /// Stationary initial state before live sensor telemetry arrives or on fixed desktop mounts.
  static const HorizonLevelState initial = HorizonLevelState(
    orientation: CaptureOrientation.deg0,
    mode: HorizonLevelMode.unavailable,
    rollDegrees: 0.0,
    plumbXNorm: 0.0,
    plumbYNorm: 0.0,
    isLevel: true,
  );
")]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HorizonLevelState {
    /// Hysteresis-stabilized cardinal capture orientation.
    pub orientation: CaptureOrientation,
    /// Active spirit-level display mode.
    pub mode: HorizonLevelMode,
    /// Counter-rotation roll angle in degrees (`[-45.0, 45.0]`, quantized to `0.1°`).
    pub roll_degrees: f32,
    /// Normalized flat-lay X tilt in `[-1.0, 1.0]` (`+x` = right edge tilted down).
    pub plumb_x_norm: f32,
    /// Normalized flat-lay Y tilt in `[-1.0, 1.0]` (`+y` = bottom edge tilted down in screen space).
    pub plumb_y_norm: f32,
    /// Hysteresis-stabilized level indicator (`true` when within level tolerance).
    pub is_level: bool,
}

impl HorizonLevelState {
    /// Stationary initial state before live sensor telemetry arrives or on fixed desktop mounts.
    #[must_use]
    pub const fn initial() -> Self {
        Self {
            orientation: CaptureOrientation::Deg0,
            mode: HorizonLevelMode::Unavailable,
            roll_degrees: 0.0,
            plumb_x_norm: 0.0,
            plumb_y_norm: 0.0,
            is_level: true,
        }
    }
}

impl Default for HorizonLevelState {
    fn default() -> Self {
        Self::initial()
    }
}

fn quantize_with_deadband(
    raw: f32,
    previous_value: Option<f32>,
    scale: f32,
    min_delta: f32,
    zero_snap: f32,
) -> f32 {
    if raw.abs() < zero_snap {
        return 0.0;
    }
    let rounded = (raw * scale).round() / scale;
    let quantized = if rounded == 0.0 { 0.0 } else { rounded };
    if let Some(prev) = previous_value
        && (quantized - prev).abs() < min_delta
    {
        return prev;
    }
    quantized
}

fn rotate_portrait_plumb_to_orientation(
    portrait_x: f32,
    portrait_y: f32,
    orientation: CaptureOrientation,
) -> (f32, f32) {
    match orientation {
        CaptureOrientation::Deg0 => (portrait_x, portrait_y),
        CaptureOrientation::Deg90 => (-portrait_y, portrait_x),
        CaptureOrientation::Deg180 => (-portrait_x, -portrait_y),
        CaptureOrientation::Deg270 => (portrait_y, -portrait_x),
    }
}

fn evaluate_plumb_level(
    (x, y): (f32, f32),
    magnitude: f32,
    planar_sin: f32,
    max_planar_sin: f32,
    previous: HorizonLevelState,
) -> HorizonLevelState {
    let denom = (magnitude * max_planar_sin).max(f32::EPSILON);
    let portrait_x = (x / denom).clamp(-1.0, 1.0);
    let portrait_y = (-y / denom).clamp(-1.0, 1.0);
    let (raw_x, raw_y) =
        rotate_portrait_plumb_to_orientation(portrait_x, portrait_y, previous.orientation);
    let was_plumb = previous.mode == HorizonLevelMode::Plumb;
    let horiz_plumb_norm = quantize_with_deadband(
        raw_x,
        was_plumb.then_some(previous.plumb_x_norm),
        PLUMB_NORM_QUANTIZATION_SCALE,
        PLUMB_NORM_MIN_DELTA,
        PLUMB_NORM_ZERO_SNAP,
    );
    let vert_plumb_norm = quantize_with_deadband(
        raw_y,
        was_plumb.then_some(previous.plumb_y_norm),
        PLUMB_NORM_QUANTIZATION_SCALE,
        PLUMB_NORM_MIN_DELTA,
        PLUMB_NORM_ZERO_SNAP,
    );
    let tilt_from_flat_deg = planar_sin.clamp(0.0, 1.0).asin().to_degrees();
    let level_limit = if was_plumb && previous.is_level {
        PLUMB_LEVEL_EXIT_DEG
    } else {
        PLUMB_LEVEL_ENTER_DEG
    };
    HorizonLevelState {
        orientation: previous.orientation,
        mode: HorizonLevelMode::Plumb,
        roll_degrees: 0.0,
        plumb_x_norm: horiz_plumb_norm,
        plumb_y_norm: vert_plumb_norm,
        is_level: tilt_from_flat_deg <= level_limit,
    }
}

/// Evaluates the complete [`HorizonLevelState`] (cardinal [`CaptureOrientation`], `Horizon` /
/// `DutchAngle` / `Plumb` / `Unavailable` mode, quantized roll/plumb offsets, and Schmitt-trigger
/// `is_level` hysteresis) from an unfiltered [`GravityVector`] sample.
#[must_use]
pub fn evaluate_horizon_level(
    gravity: GravityVector,
    previous: HorizonLevelState,
) -> HorizonLevelState {
    let GravityVector { x, y, z, source } = gravity;
    if !(x.is_finite() && y.is_finite() && z.is_finite()) {
        log::warn!("non-finite {source:?} gravity sample ({x}, {y}, {z}); keeping {previous:?}");
        return previous;
    }
    if source == GravitySource::Fixed {
        return HorizonLevelState::initial();
    }
    let magnitude = (x * x + y * y + z * z).sqrt();
    if magnitude < MIN_GRAVITY_MAGNITUDE_G {
        log::debug!("{source:?} gravity magnitude {magnitude} g too small; keeping {previous:?}");
        return previous;
    }

    let planar_sin = (x.hypot(y) / magnitude).clamp(0.0, 1.0);
    let enter_plumb_sin = FLAT_TILT_MAX_DEG.to_radians().sin();
    let exit_plumb_sin = FLAT_TILT_EXIT_DEG.to_radians().sin();
    let in_plumb = if previous.mode == HorizonLevelMode::Plumb {
        planar_sin <= exit_plumb_sin
    } else {
        planar_sin < enter_plumb_sin
    };
    if in_plumb {
        return evaluate_plumb_level((x, y), magnitude, planar_sin, enter_plumb_sin, previous);
    }

    let orientation = resolve_capture_orientation(gravity, previous.orientation);
    let rotation_deg = x.atan2(-y).to_degrees().rem_euclid(FULL_TURN_DEG);
    let cw_delta_deg = (rotation_deg - orientation.center_deg() + HALF_TURN_DEG)
        .rem_euclid(FULL_TURN_DEG)
        - HALF_TURN_DEG;
    let raw_roll_deg = (-cw_delta_deg).clamp(-HORIZON_ROLL_CLAMP_DEG, HORIZON_ROLL_CLAMP_DEG);
    let abs_roll_deg = raw_roll_deg.abs();

    let same_cardinal_mode = matches!(
        previous.mode,
        HorizonLevelMode::Horizon | HorizonLevelMode::DutchAngle
    ) && orientation == previous.orientation;
    let roll_degrees = quantize_with_deadband(
        raw_roll_deg,
        same_cardinal_mode.then_some(previous.roll_degrees),
        HORIZON_ROLL_QUANTIZATION_SCALE,
        HORIZON_ROLL_MIN_DELTA_DEG,
        HORIZON_ROLL_ZERO_SNAP_DEG,
    );

    let was_dutch =
        previous.mode == HorizonLevelMode::DutchAngle && orientation == previous.orientation;
    let mode = if was_dutch {
        if abs_roll_deg < DUTCH_ANGLE_EXIT_DEG {
            HorizonLevelMode::Horizon
        } else {
            HorizonLevelMode::DutchAngle
        }
    } else if abs_roll_deg >= DUTCH_ANGLE_ENTER_DEG {
        HorizonLevelMode::DutchAngle
    } else {
        HorizonLevelMode::Horizon
    };

    let was_level = previous.mode == HorizonLevelMode::Horizon
        && previous.is_level
        && orientation == previous.orientation;
    let level_limit = if was_level {
        HORIZON_LEVEL_EXIT_DEG
    } else {
        HORIZON_LEVEL_ENTER_DEG
    };
    let is_level = mode == HorizonLevelMode::Horizon && abs_roll_deg <= level_limit;

    HorizonLevelState {
        orientation,
        mode,
        roll_degrees,
        plumb_x_norm: 0.0,
        plumb_y_norm: 0.0,
        is_level,
    }
}

#[cfg(test)]
mod tests;
