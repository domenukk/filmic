//! Single-Source-of-Truth camera control, optical routing, thin-lens depth-of-field, and 3D IMU
//! complementary orientation filter FFI APIs.
//!
//! Consolidates Web bounded auto-exposure recovery, rear multi-lens macro/telephoto close-focus
//! Schmitt handoff planning, infallible `f64` thin-lens `DoF` fallback, and accelerometer/gyroscope
//! complementary filtering in Rust so Flutter/Web/native frontends share one exact implementation.
//!
//! NOTE: Never declare module-level `const` items inside `src/api/**` (`flutter_rust_bridge` 2.8
//! exports module-level `const` items in `src/api/**` as broken getters).

use serde::{Deserialize, Serialize};

use crate::capture::exposure_limits::AutoExposureLimits;

mod handoff_and_dof;
mod imu;
mod web_ae;

/// Action the Web `MediaStreamTrack` bounded auto-exposure controller should apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WebAutoExposureAction {
    /// Keep the active track exposure mode and manual/continuous values unchanged.
    NoChange,
    /// Apply manual track exposure at `(target_exposure_ns, target_iso)`.
    ApplyManual,
    /// Release the track back to `exposureMode: 'continuous'`.
    ReleaseContinuous,
}

/// Complete stateless step input for [`solve_web_bounded_auto_exposure_step`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WebAutoExposureInput {
    /// Active auto-exposure guardrails (`min/max ISO`, `min/max shutter`, `1/f`).
    pub limits: AutoExposureLimits,
    /// Effective 35mm-equivalent focal length in mm (incorporating any safety factor).
    pub effective_focal_length_mm: f64,
    /// Track fastest supported exposure time in nanoseconds (`0` when unsupported).
    pub sensor_min_exposure_ns: u64,
    /// Track slowest supported exposure time in nanoseconds (`0` when unsupported).
    pub sensor_max_exposure_ns: u64,
    /// Track lowest supported ISO sensitivity (`0` when unsupported).
    pub sensor_min_iso: u32,
    /// Track highest supported ISO sensitivity (`0` when unsupported).
    pub sensor_max_iso: u32,
    /// Whether bounded-manual clamping is currently active on the track.
    pub bounded_active: bool,
    /// Current unclamped metered exposure duration in nanoseconds (live track reading when `!bounded_active`).
    pub metered_exposure_ns: u64,
    /// Current unclamped metered ISO sensitivity (live track reading when `!bounded_active`).
    pub metered_iso: u32,
    /// Currently applied clamped manual exposure duration in nanoseconds.
    pub applied_clamped_exposure_ns: u64,
    /// Currently applied clamped manual ISO sensitivity.
    pub applied_clamped_iso: u32,
    /// Current EMA-converged reference preview luma (`[24.0, 220.0]`, default `112.0`).
    pub reference_converged_luma_y: f64,
    /// Optional live ungraded preview mean luma sample (`[0.0, 255.0]`).
    /// `Some(luma)` executes preview-luma re-metering; `None` executes guardrail reconciliation.
    pub measured_luma_y: Option<f64>,
    /// Anti-chatter release hysteresis ratio (`<= 0.0` uses default `0.12`).
    pub hysteresis_ratio: f64,
}

/// Pure track-control decision and updated tracker state produced by
/// [`solve_web_bounded_auto_exposure_step`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WebAutoExposureDecision {
    /// Exposure mode/value transition to execute on the browser `MediaStreamTrack`.
    pub action: WebAutoExposureAction,
    /// Updated `bounded_active` state assuming `action` succeeds.
    pub next_bounded_active: bool,
    /// Updated unclamped scene-metered exposure duration in nanoseconds.
    pub unclamped_metered_exposure_ns: u64,
    /// Updated unclamped scene-metered ISO sensitivity.
    pub unclamped_metered_iso: u32,
    /// Target clamped manual exposure duration in nanoseconds (used when `ApplyManual`).
    pub target_exposure_ns: u64,
    /// Target clamped manual ISO sensitivity (used when `ApplyManual`).
    pub target_iso: u32,
    /// Updated EMA-converged reference preview luma (`[24.0, 220.0]`).
    pub next_reference_converged_luma_y: f64,
    /// Whether the unconstrained scene exposure currently satisfies release hysteresis.
    pub can_release_to_continuous: bool,
}

/// Rear physical lens candidate considered by [`resolve_close_focus_handoff`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CameraLensRoutingCandidate {
    /// Platform physical camera identifier.
    pub camera_id: String,
    /// Native 35mm-equivalent focal length in millimeters.
    pub equivalent_focal_mm: f64,
    /// Native sensor resolution in megapixels.
    pub effective_megapixels: f64,
    /// Calibrated minimum focus distance in diopters (`1 / min_focus_m`); `None` or `<= 0.0`
    /// indicates a fixed-focus lens (never eligible as a close-focus handoff target).
    pub min_focus_distance_diopters: Option<f64>,
}

/// Request parameters for [`resolve_close_focus_handoff`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CloseFocusHandoffRequest {
    /// `true` when the active camera faces rear (`CameraLensFacing.back`); front/external return `None`.
    pub is_rear_camera: bool,
    /// Physical camera ID of the currently streaming origin lens.
    pub source_camera_id: String,
    /// Optional explicit default/main rear camera ID (otherwise closest to `24.0 mm`).
    pub default_main_camera_id: Option<String>,
    /// Optional active framed equivalent focal length (mm) for digital crop preservation.
    pub framed_focal_mm_override: Option<f64>,
    /// Native rear camera candidates available on the device.
    pub candidates: Vec<CameraLensRoutingCandidate>,
    /// Optional settled live AF focus distance in meters (for Schmitt entry/exit evaluation).
    pub focus_distance_m: Option<f64>,
    /// Optional settled live AF lens diopters (`1 / focus_distance_m`, for tele near-limit entry).
    pub sensor_diopters: Option<f64>,
}

/// Resolved automatic close-focus lens handoff plan and Schmitt hysteresis decision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CloseFocusHandoffResult {
    /// Wider autofocusing native physical camera ID to hand off to and crop into.
    pub target_camera_id: String,
    /// Native 35mm-equivalent focal length (mm) of `target_camera_id`.
    pub target_equivalent_focal_mm: f64,
    /// Linear digital crop factor (`>= 1.0`) needed on `target_camera_id` to preserve framing.
    pub crop_factor: f64,
    /// Schmitt-trigger exit distance in meters restoring the origin camera.
    pub exit_distance_m: f64,
    /// `true` for telephoto -> wider AF handoff; `false` for main -> macro-AF ultrawide.
    pub is_tele_close_focus: bool,
    /// Minimum settled sensor diopters triggering a telephoto near-limit handoff.
    pub min_trigger_diopters: Option<f64>,
    /// `true` when supplied live AF `(focus_distance_m, sensor_diopters)` satisfies entry criteria.
    pub should_enter: bool,
    /// `true` when supplied live AF `focus_distance_m` exceeds `exit_distance_m` (hysteresis exit).
    pub should_exit: bool,
}

/// Thin-lens depth-of-field and hyperfocal zone computed in `f64` precision.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ThinLensDofResult {
    /// Nearest distance in meters that remains acceptably sharp.
    pub near_limit_m: f64,
    /// Farthest distance in meters that remains acceptably sharp (`f64::INFINITY` at/past hyperfocal).
    pub far_limit_m: f64,
    /// Hyperfocal distance in meters (`H = f^2 / (N * c) + f`).
    pub hyperfocal_distance_m: f64,
    /// Derived physical Circle of Confusion diameter in millimeters (`diagonal / 1500`).
    pub circle_of_confusion_mm: f64,
    /// `true` when `far_limit_m` extends to optical infinity (`∞`).
    pub is_far_infinite: bool,
}

/// Persistent state of the 3D accelerometer + gyroscope complementary orientation filter.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ImuOrientationState {
    /// Whether at least one valid gravity/accelerometer sample has initialized the filter.
    pub initialized: bool,
    /// Filtered roll angle in degrees (`[-180.0, 180.0]`; upright portrait `(0, -1, 0)` = `0.0°`).
    pub roll_deg: f64,
    /// Filtered pitch angle in degrees (`[-90.0, 90.0]`; upright = `0.0°`, screen-up flat = `-90.0°`).
    pub pitch_deg: f64,
    /// Instantaneous 3D gyroscope angular velocity norm (`sqrt(gx^2 + gy^2 + gz^2)`) in `rad/s`.
    pub gyro_motion_magnitude_rad_s: f64,
    /// Unit-normalized EMA-filtered gravity X component (device right edge).
    pub filtered_gravity_x: f64,
    /// Unit-normalized EMA-filtered gravity Y component (device top edge).
    pub filtered_gravity_y: f64,
    /// Unit-normalized EMA-filtered gravity Z component (out of screen toward viewer).
    pub filtered_gravity_z: f64,
}

/// Synchronized 3D accelerometer/gravity + gyroscope sample fed to [`step_imu_orientation_filter`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ImuSampleInput {
    /// Accelerometer / gravity X component (right-handed device axes).
    pub accel_x: f64,
    /// Accelerometer / gravity Y component (upright portrait reads `-1g`).
    pub accel_y: f64,
    /// Accelerometer / gravity Z component (out of screen).
    pub accel_z: f64,
    /// Gyroscope pitch angular rate around device X axis in `rad/s`.
    pub gyro_x_rad_s: f64,
    /// Gyroscope yaw angular rate around device Y axis in `rad/s`.
    pub gyro_y_rad_s: f64,
    /// Gyroscope roll angular rate around device Z axis in `rad/s`.
    pub gyro_z_rad_s: f64,
    /// Elapsed time since the previous sample in seconds (clamped to `[0.001, 0.25]`; `<= 0` disables integration).
    pub dt_seconds: f64,
    /// Complementary filter gyroscope weight in `(0.0, 1.0]` (`<= 0.0` uses default `0.96`).
    pub complementary_alpha: f64,
}

/// Evaluates a single pure step of the Web `MediaStreamTrack` bounded auto-exposure recovery
/// state machine (preventing manual-mode self-poisoning and releasing back to continuous AE with
/// anti-chatter hysteresis once scene brightness returns inside guardrails).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn solve_web_bounded_auto_exposure_step(
    input: WebAutoExposureInput,
) -> WebAutoExposureDecision {
    web_ae::solve_web_bounded_auto_exposure_step_impl(input)
}

/// Resolves an automatic rear close-focus lens handoff plan (main -> macro-AF ultrawide `>= 5.0 D`
/// or close-limited telephoto -> closer-focusing wider AF lens, never selecting a `0.0 D`
/// fixed-focus lens) together with Schmitt hysteresis entry/exit flags.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn resolve_close_focus_handoff(
    request: CloseFocusHandoffRequest,
) -> Option<CloseFocusHandoffResult> {
    handoff_and_dof::resolve_close_focus_handoff_impl(&request)
}

/// Computes thin-lens depth of field and hyperfocal distance in `f64` for a physical sensor
/// (`c = sqrt(w^2 + h^2) / 1500`), falling back safely to 35mm full-frame defaults when optional
/// sensor dimensions or optical inputs are zero/non-finite.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn compute_thin_lens_dof(
    focal_length_mm: f64,
    aperture_f_number: f64,
    focus_distance_m: f64,
    sensor_width_mm: f64,
    sensor_height_mm: f64,
) -> ThinLensDofResult {
    handoff_and_dof::compute_thin_lens_dof_impl(
        focal_length_mm,
        aperture_f_number,
        focus_distance_m,
        sensor_width_mm,
        sensor_height_mm,
    )
}

/// Advances the `dt`-clamped 3D IMU complementary orientation filter by one accelerometer +
/// gyroscope sample, updating roll, pitch, 3D gyroscope motion magnitude (`rad/s`), and
/// micro-tremor EMA-smoothed unit gravity vector.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn step_imu_orientation_filter(
    prev: ImuOrientationState,
    sample: ImuSampleInput,
) -> ImuOrientationState {
    imu::step_imu_orientation_filter_impl(prev, sample)
}

#[cfg(test)]
mod tests;
