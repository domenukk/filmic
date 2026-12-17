//! Auto-exposure guardrails (`Max ISO`, `Min Shutter`, `Min ISO`, `Max Shutter`) and
//! scene-energy-preserving bounded exposure solver.

use serde::{Deserialize, Serialize};

use crate::scopes::SyntheticScenePreset;

/// Nanoseconds per second for shutter duration conversion.
const NANOS_PER_SECOND: f64 = 1_000_000_000.0;
/// Minimum absolute sensor shutter bound (`1/32000s`).
const ABSOLUTE_MIN_SHUTTER_S: f64 = 1.0 / 32_000.0;
/// Maximum absolute sensor shutter bound (`30s`).
const ABSOLUTE_MAX_SHUTTER_S: f64 = 30.0;
/// Minimum absolute sensor ISO sensitivity.
const ABSOLUTE_MIN_ISO: u32 = 25;
/// Maximum absolute sensor ISO sensitivity.
const ABSOLUTE_MAX_ISO: u32 = 102_400;
/// Minimum focal length (mm) used when computing the `1/f` hand-holding shutter rule.
const MIN_RECIPROCAL_FOCAL_MM: f32 = 12.0;
/// Base ISO (`100`) used for Calibration Bench scene EV metering.
const BENCH_BASE_ISO: u32 = 100;
/// Small relative tolerance to avoid false clamp flags from floating-point rounding.
const CLAMP_EPSILON_RATIO: f64 = 1e-4;

/// Baseline shutter speed at ISO 100 (`EV_100`) for each Calibration Bench scene.
const BENCH_COLOR_CHECKER_SHUTTER_AT_ISO100_S: f64 = 1.0 / 125.0;
const BENCH_PORTRAIT_SHUTTER_AT_ISO100_S: f64 = 1.0 / 80.0;
const BENCH_TUNGSTEN_NIGHT_SHUTTER_AT_ISO100_S: f64 = 1.0 / 8.0;
const BENCH_HIGH_CONTRAST_SUN_SHUTTER_AT_ISO100_S: f64 = 1.0 / 500.0;
const BENCH_MONO_STILL_LIFE_SHUTTER_AT_ISO100_S: f64 = 1.0 / 40.0;
/// Default comfortable ISO target for low-light Calibration Bench metering before limits apply.
const BENCH_DEFAULT_NIGHT_ISO: u32 = 1600;
const BENCH_DEFAULT_INDOOR_ISO: u32 = 400;
const BENCH_DEFAULT_DAYLIGHT_ISO: u32 = 100;

/// Classic 1/3-stop photographic ISO sensitivity readout scale.
pub const PHOTOGRAPHIC_ISO_THIRD_STOPS: [u32; 29] = [
    50, 64, 80, 100, 125, 160, 200, 250, 320, 400, 500, 640, 800, 1000, 1250, 1600, 2000, 2500,
    3200, 4000, 5000, 6400, 8000, 10_000, 12_800, 16_000, 25_600, 51_200, 102_400,
];

/// Classic 1/3-stop photographic shutter duration readout scale in seconds (slowest to fastest).
pub const PHOTOGRAPHIC_SHUTTER_THIRD_STOPS_S: [f64; 57] = [
    30.0,
    25.0,
    20.0,
    15.0,
    13.0,
    10.0,
    8.0,
    6.0,
    5.0,
    4.0,
    3.2,
    2.5,
    2.0,
    1.6,
    1.3,
    1.0,
    0.8,
    0.6,
    0.5,
    0.4,
    1.0 / 3.0,
    1.0 / 4.0,
    1.0 / 5.0,
    1.0 / 6.0,
    1.0 / 8.0,
    1.0 / 10.0,
    1.0 / 13.0,
    1.0 / 15.0,
    1.0 / 20.0,
    1.0 / 25.0,
    1.0 / 30.0,
    1.0 / 40.0,
    1.0 / 50.0,
    1.0 / 60.0,
    1.0 / 80.0,
    1.0 / 100.0,
    1.0 / 125.0,
    1.0 / 160.0,
    1.0 / 200.0,
    1.0 / 250.0,
    1.0 / 320.0,
    1.0 / 400.0,
    1.0 / 500.0,
    1.0 / 640.0,
    1.0 / 800.0,
    1.0 / 1000.0,
    1.0 / 1250.0,
    1.0 / 1600.0,
    1.0 / 2000.0,
    1.0 / 2500.0,
    1.0 / 3200.0,
    1.0 / 4000.0,
    1.0 / 5000.0,
    1.0 / 6400.0,
    1.0 / 8000.0,
    1.0 / 16_000.0,
    1.0 / 32_000.0,
];

/// Minimum log2 (EV) shift required to step a displayed Auto-Exposure readout once hold time elapses.
pub const AUTO_EXPOSURE_READOUT_HYSTERESIS_EV: f64 = 0.28;
/// Scene-brightness EV jump that bypasses hold-time damping for instant pan responsiveness.
pub const AUTO_EXPOSURE_READOUT_FAST_JUMP_EV: f64 = 0.75;
/// Minimum dwell duration in milliseconds between non-fast-jump displayed Auto-Exposure updates.
pub const AUTO_EXPOSURE_READOUT_MIN_HOLD_MS: u32 = 350;

/// User-configurable auto-exposure guardrails shared across Rust, mobile Camera2/AVFoundation,
/// Web camera constraints, and Calibration Bench metering.
#[flutter_rust_bridge::frb(dart_code = "
  static const AutoExposureLimits unrestricted = AutoExposureLimits();

  bool get isActive =>
      minIso > 0 ||
      maxIso > 0 ||
      minShutterSpeedS > 0.0 ||
      maxShutterSpeedS > 0.0 ||
      reciprocalFocalMinShutter;
")]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct AutoExposureLimits {
    /// Minimum ISO floor (`0` = unconstrained / hardware sensor floor).
    #[frb(default = 0)]
    pub min_iso: u32,
    /// Maximum ISO ceiling (`0` = unconstrained / hardware sensor ceiling).
    #[frb(default = 0)]
    pub max_iso: u32,
    /// Slowest allowed shutter duration in seconds (`<= 0.0` = unconstrained).
    /// For example, `1.0 / 125.0` prevents shutter timings slower than `1/125s`.
    #[frb(default = 0.0)]
    pub min_shutter_speed_s: f64,
    /// Fastest allowed shutter duration in seconds (`<= 0.0` = unconstrained).
    /// For example, `1.0 / 4000.0` prevents shutter timings faster than `1/4000s`.
    #[frb(default = 0.0)]
    pub max_shutter_speed_s: f64,
    /// When `true` and `min_shutter_speed_s <= 0.0`, sets the slowest allowed shutter
    /// duration to `1 / focal_length_mm` (classic rangefinder hand-holding rule).
    #[frb(default = false)]
    pub reciprocal_focal_min_shutter: bool,
}

impl AutoExposureLimits {
    /// Returns `true` when at least one ISO or shutter guardrail is active.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.min_iso > 0
            || self.max_iso > 0
            || self.min_shutter_speed_s > 0.0
            || self.max_shutter_speed_s > 0.0
            || self.reciprocal_focal_min_shutter
    }

    /// Resolves the effective slowest allowed shutter speed in seconds, if constrained.
    #[must_use]
    pub fn resolved_slowest_shutter_s(&self, focal_length_mm: f32) -> Option<f64> {
        if self.min_shutter_speed_s.is_finite() && self.min_shutter_speed_s > 0.0 {
            Some(self.min_shutter_speed_s)
        } else if self.reciprocal_focal_min_shutter
            && focal_length_mm.is_finite()
            && focal_length_mm > 0.0
        {
            Some(1.0 / f64::from(focal_length_mm.max(MIN_RECIPROCAL_FOCAL_MM)))
        } else {
            None
        }
    }
}

/// Result of solving bounded auto-exposure for a metered scene exposure.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoundedExposureResult {
    /// Resolved shutter speed in seconds.
    pub shutter_speed_s: f64,
    /// Resolved exposure duration in nanoseconds.
    pub exposure_time_ns: u64,
    /// Resolved sensor ISO sensitivity.
    pub iso: u32,
    /// True when ISO was constrained by `min_iso` or `max_iso`.
    pub clamped_iso: bool,
    /// True when shutter timing was constrained by `min_shutter_speed_s`, `1/f`, or `max_shutter_speed_s`.
    pub clamped_shutter: bool,
    /// Signed EV difference (`resolved_ev - metered_ev`) when hard bounds prevent full compensation.
    pub residual_ev_offset: f32,
}

/// Metered scene exposure and active lens focal length input to bounded AE solving.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeteredExposureInput {
    /// Unclamped metered shutter duration in seconds.
    pub shutter_s: f64,
    /// Unclamped metered sensor ISO sensitivity.
    pub iso: u32,
    /// Active 35mm-equivalent focal length in millimeters (for `1/f` hand-holding rule).
    pub focal_length_mm: f32,
}

/// Hardware sensor shutter and ISO capability bounds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SensorExposureCapabilities {
    /// Fastest supported sensor shutter duration in seconds.
    pub min_shutter_s: f64,
    /// Slowest supported sensor shutter duration in seconds.
    pub max_shutter_s: f64,
    /// Lowest supported sensor ISO sensitivity.
    pub min_iso: u32,
    /// Highest supported sensor ISO sensitivity.
    pub max_iso: u32,
}

struct EffectiveBounds {
    sensor_max_s: f64,
    fastest_s: f64,
    slowest_s: f64,
    has_slowest_guard: bool,
    floor_iso: u32,
    ceil_iso: u32,
}

fn resolve_effective_bounds(
    focal_length_mm: f32,
    sensor: SensorExposureCapabilities,
    limits: AutoExposureLimits,
) -> EffectiveBounds {
    let s_min = if sensor.min_shutter_s.is_finite() && sensor.min_shutter_s > 0.0 {
        sensor
            .min_shutter_s
            .clamp(ABSOLUTE_MIN_SHUTTER_S, ABSOLUTE_MAX_SHUTTER_S)
    } else {
        ABSOLUTE_MIN_SHUTTER_S
    };
    let s_max = if sensor.max_shutter_s.is_finite() && sensor.max_shutter_s >= s_min {
        sensor.max_shutter_s.min(ABSOLUTE_MAX_SHUTTER_S).max(s_min)
    } else {
        ABSOLUTE_MAX_SHUTTER_S.max(s_min)
    };
    let fastest_s = if limits.max_shutter_speed_s.is_finite() && limits.max_shutter_speed_s > 0.0 {
        crate::constants::clamp_ordered_f64(limits.max_shutter_speed_s, s_min, s_max)
    } else {
        s_min
    };
    let slowest_guard = limits.resolved_slowest_shutter_s(focal_length_mm);
    let slowest_s = slowest_guard.map_or(s_max, |limit_s| {
        crate::constants::clamp_ordered_f64(limit_s, fastest_s, s_max)
    });

    let i_min = if sensor.min_iso > 0 {
        sensor.min_iso.clamp(ABSOLUTE_MIN_ISO, ABSOLUTE_MAX_ISO)
    } else {
        ABSOLUTE_MIN_ISO
    };
    let i_max = if sensor.max_iso >= i_min {
        sensor.max_iso.min(ABSOLUTE_MAX_ISO).max(i_min)
    } else {
        ABSOLUTE_MAX_ISO.max(i_min)
    };
    let floor_iso = if limits.min_iso > 0 {
        limits.min_iso.clamp(i_min, i_max)
    } else {
        i_min
    };
    let ceil_iso = if limits.max_iso > 0 {
        limits.max_iso.clamp(floor_iso, i_max)
    } else {
        i_max
    };

    EffectiveBounds {
        sensor_max_s: s_max,
        fastest_s,
        slowest_s,
        has_slowest_guard: slowest_guard.is_some(),
        floor_iso,
        ceil_iso,
    }
}

/// Solves for `(shutter_speed_s, iso)` preserving metered scene exposure `metered.shutter_s * metered.iso`
/// while strictly honoring [`AutoExposureLimits`] and [`SensorExposureCapabilities`].
#[must_use]
// SAFETY-OF-CAST: Clamped positive ISO and nanosecond durations fit lossless within u32/u64/f32.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded positive exposure values fit in u32/u64 and residual EV fits in f32"
)]
pub fn solve_bounded_auto_exposure(
    metered: MeteredExposureInput,
    sensor: SensorExposureCapabilities,
    limits: AutoExposureLimits,
) -> BoundedExposureResult {
    let bounds = resolve_effective_bounds(metered.focal_length_mm, sensor, limits);
    let safe_metered_s = if metered.shutter_s.is_finite() && metered.shutter_s > 0.0 {
        metered.shutter_s
    } else {
        BENCH_COLOR_CHECKER_SHUTTER_AT_ISO100_S
    };
    let safe_metered_iso = metered.iso.max(ABSOLUTE_MIN_ISO);
    let target_energy = safe_metered_s * f64::from(safe_metered_iso);

    let mut shutter_s = safe_metered_s;
    let mut iso_f = f64::from(safe_metered_iso);
    let mut clamped_shutter = false;
    let mut clamped_iso = false;

    if shutter_s > bounds.slowest_s * (1.0 + CLAMP_EPSILON_RATIO) {
        shutter_s = bounds.slowest_s;
        iso_f = target_energy / shutter_s;
        clamped_shutter = true;
    } else if shutter_s < bounds.fastest_s * (1.0 - CLAMP_EPSILON_RATIO) {
        shutter_s = bounds.fastest_s;
        iso_f = target_energy / shutter_s;
        clamped_shutter = true;
    }

    let ceil_iso_f = f64::from(bounds.ceil_iso);
    let floor_iso_f = f64::from(bounds.floor_iso);
    if iso_f > ceil_iso_f * (1.0 + CLAMP_EPSILON_RATIO) {
        iso_f = ceil_iso_f;
        clamped_iso = true;
        let max_recovery_s = if bounds.has_slowest_guard {
            bounds.slowest_s
        } else {
            bounds.sensor_max_s
        };
        let desired_s = target_energy / iso_f;
        if desired_s > max_recovery_s * (1.0 + CLAMP_EPSILON_RATIO)
            || desired_s < bounds.fastest_s * (1.0 - CLAMP_EPSILON_RATIO)
        {
            clamped_shutter = true;
        }
        shutter_s =
            crate::constants::clamp_ordered_f64(desired_s, bounds.fastest_s, max_recovery_s);
    } else if iso_f < floor_iso_f * (1.0 - CLAMP_EPSILON_RATIO) {
        iso_f = floor_iso_f;
        clamped_iso = true;
        let desired_s = target_energy / iso_f;
        if desired_s < bounds.fastest_s * (1.0 - CLAMP_EPSILON_RATIO)
            || desired_s > bounds.slowest_s * (1.0 + CLAMP_EPSILON_RATIO)
        {
            clamped_shutter = true;
        }
        shutter_s =
            crate::constants::clamp_ordered_f64(desired_s, bounds.fastest_s, bounds.slowest_s);
    }

    shutter_s = crate::constants::clamp_ordered_f64(shutter_s, bounds.fastest_s, bounds.slowest_s);
    let resolved_iso = (iso_f.round() as u32).clamp(bounds.floor_iso, bounds.ceil_iso);
    let resolved_energy = shutter_s * f64::from(resolved_iso);
    let residual_ev_offset = if target_energy > 0.0 && resolved_energy > 0.0 {
        (resolved_energy / target_energy).log2() as f32
    } else {
        0.0
    };
    let exposure_time_ns = (shutter_s * NANOS_PER_SECOND).round().max(1.0) as u64;

    BoundedExposureResult {
        shutter_speed_s: shutter_s,
        exposure_time_ns,
        iso: resolved_iso,
        clamped_iso,
        clamped_shutter,
        residual_ev_offset,
    }
}

/// Computes scene-metered auto-exposure for a synthetic Calibration Bench scene, applying
/// `exposure_bias_ev` and enforcing [`AutoExposureLimits`].
#[must_use]
pub fn metered_bench_auto_exposure(
    scene: SyntheticScenePreset,
    exposure_bias_ev: f32,
    focal_length_mm: f32,
    limits: AutoExposureLimits,
) -> BoundedExposureResult {
    let (base_shutter_iso100_s, preferred_iso) = match scene {
        SyntheticScenePreset::ColorCheckerStudio => (
            BENCH_COLOR_CHECKER_SHUTTER_AT_ISO100_S,
            BENCH_DEFAULT_INDOOR_ISO,
        ),
        SyntheticScenePreset::GoldenHourPortrait => {
            (BENCH_PORTRAIT_SHUTTER_AT_ISO100_S, BENCH_DEFAULT_INDOOR_ISO)
        }
        SyntheticScenePreset::NeonNightStreet => (
            BENCH_TUNGSTEN_NIGHT_SHUTTER_AT_ISO100_S,
            BENCH_DEFAULT_NIGHT_ISO,
        ),
        SyntheticScenePreset::HighContrastArchitecture => (
            BENCH_HIGH_CONTRAST_SUN_SHUTTER_AT_ISO100_S,
            BENCH_DEFAULT_DAYLIGHT_ISO,
        ),
        SyntheticScenePreset::MonochromeStillLife => (
            BENCH_MONO_STILL_LIFE_SHUTTER_AT_ISO100_S,
            BENCH_DEFAULT_INDOOR_ISO,
        ),
    };
    let bias_factor = if exposure_bias_ev.is_finite() {
        2.0_f64.powf(f64::from(exposure_bias_ev.clamp(-4.0, 4.0)))
    } else {
        1.0
    };
    let iso_scale = f64::from(preferred_iso) / f64::from(BENCH_BASE_ISO);
    let metered_shutter_s = (base_shutter_iso100_s * bias_factor) / iso_scale;
    solve_bounded_auto_exposure(
        MeteredExposureInput {
            shutter_s: metered_shutter_s,
            iso: preferred_iso,
            focal_length_mm,
        },
        SensorExposureCapabilities {
            min_shutter_s: ABSOLUTE_MIN_SHUTTER_S,
            max_shutter_s: ABSOLUTE_MAX_SHUTTER_S,
            min_iso: ABSOLUTE_MIN_ISO,
            max_iso: ABSOLUTE_MAX_ISO,
        },
        limits,
    )
}

/// Input telemetry and damping state for stabilizing live Auto-Exposure HUD readouts.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AutoExposureReadoutInput {
    /// Exact raw sensor ISO sensitivity reported for the current live frame.
    pub raw_iso: u32,
    /// Exact raw sensor shutter duration in seconds reported for the current live frame.
    pub raw_shutter_s: f64,
    /// Previously displayed 1/3-stop ISO readout (`0` when uninitialized).
    pub prev_display_iso: u32,
    /// Previously displayed 1/3-stop shutter duration in seconds (`<= 0.0` when uninitialized).
    pub prev_display_shutter_s: f64,
    /// Milliseconds elapsed since `display_iso` last changed.
    pub elapsed_since_iso_change_ms: u32,
    /// Milliseconds elapsed since `display_shutter_s` last changed.
    pub elapsed_since_shutter_change_ms: u32,
    /// Active auto-exposure guardrails (`min_iso`, `max_iso`, `min_shutter_speed_s`, `1/f`, `max_shutter_speed_s`).
    pub limits: AutoExposureLimits,
    /// Active 35mm-equivalent lens focal length in millimeters (used for `1/f` shutter bounds).
    pub focal_length_mm: f32,
}

/// Stabilized photographic 1/3-stop Auto-Exposure readout for calm viewfinder telemetry.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StabilizedExposureReadout {
    /// Snapped, hysteresis-stabilized ISO sensitivity for HUD display.
    pub display_iso: u32,
    /// Snapped, hysteresis-stabilized shutter duration in seconds for HUD display.
    pub display_shutter_s: f64,
    /// True when `display_iso` stepped on this frame so callers should reset the ISO dwell timer.
    pub iso_changed: bool,
    /// True when `display_shutter_s` stepped on this frame so callers should reset the shutter dwell timer.
    pub shutter_changed: bool,
}

fn snap_iso_third_stop(raw_iso: u32, min_iso_bound: u32, max_iso_bound: u32) -> u32 {
    let clamped_raw = raw_iso.clamp(min_iso_bound, max_iso_bound);
    let raw_log2 = f64::from(clamped_raw).log2();
    let mut best_stop: Option<u32> = None;
    let mut best_dist = f64::INFINITY;
    for stop in PHOTOGRAPHIC_ISO_THIRD_STOPS {
        if stop < min_iso_bound || stop > max_iso_bound {
            continue;
        }
        let dist = (f64::from(stop).log2() - raw_log2).abs();
        if dist < best_dist {
            best_dist = dist;
            best_stop = Some(stop);
        }
    }
    best_stop.unwrap_or(clamped_raw)
}

fn snap_shutter_third_stop(raw_shutter_s: f64, fastest_s: f64, slowest_s: f64) -> f64 {
    let clamped_raw = crate::constants::clamp_ordered_f64(raw_shutter_s, fastest_s, slowest_s);
    let raw_log2 = clamped_raw.log2();
    let fastest_tol = fastest_s * (1.0 - CLAMP_EPSILON_RATIO);
    let slowest_tol = slowest_s * (1.0 + CLAMP_EPSILON_RATIO);
    let mut best_stop: Option<f64> = None;
    let mut best_dist = f64::INFINITY;
    for stop in PHOTOGRAPHIC_SHUTTER_THIRD_STOPS_S {
        if stop < fastest_tol || stop > slowest_tol {
            continue;
        }
        let dist = (stop.log2() - raw_log2).abs();
        if dist < best_dist {
            best_dist = dist;
            best_stop = Some(stop);
        }
    }
    best_stop.unwrap_or(clamped_raw)
}

fn stabilize_iso_axis(
    raw_iso: u32,
    prev_display_iso: u32,
    elapsed_ms: u32,
    min_iso_bound: u32,
    max_iso_bound: u32,
) -> (u32, bool) {
    let safe_raw = if raw_iso > 0 {
        raw_iso.clamp(min_iso_bound, max_iso_bound)
    } else {
        BENCH_BASE_ISO.clamp(min_iso_bound, max_iso_bound)
    };
    let snapped = snap_iso_third_stop(safe_raw, min_iso_bound, max_iso_bound);
    let prev_violates = prev_display_iso == 0
        || prev_display_iso < min_iso_bound
        || prev_display_iso > max_iso_bound;
    if prev_violates {
        return (snapped, snapped != prev_display_iso);
    }
    let delta_ev = (f64::from(safe_raw) / f64::from(prev_display_iso))
        .log2()
        .abs();
    let should_step = delta_ev >= AUTO_EXPOSURE_READOUT_FAST_JUMP_EV
        || (delta_ev >= AUTO_EXPOSURE_READOUT_HYSTERESIS_EV
            && elapsed_ms >= AUTO_EXPOSURE_READOUT_MIN_HOLD_MS);
    if should_step && snapped != prev_display_iso {
        (snapped, true)
    } else {
        (prev_display_iso, false)
    }
}

fn stabilize_shutter_axis(
    raw_shutter_s: f64,
    prev_display_shutter_s: f64,
    elapsed_ms: u32,
    fastest_s: f64,
    slowest_s: f64,
) -> (f64, bool) {
    let safe_raw = if raw_shutter_s.is_finite() && raw_shutter_s > 0.0 {
        crate::constants::clamp_ordered_f64(raw_shutter_s, fastest_s, slowest_s)
    } else {
        crate::constants::clamp_ordered_f64(
            BENCH_COLOR_CHECKER_SHUTTER_AT_ISO100_S,
            fastest_s,
            slowest_s,
        )
    };
    let snapped = snap_shutter_third_stop(safe_raw, fastest_s, slowest_s);
    let prev_invalid = !prev_display_shutter_s.is_finite() || prev_display_shutter_s <= 0.0;
    let prev_violates = prev_invalid
        || prev_display_shutter_s < fastest_s * (1.0 - CLAMP_EPSILON_RATIO)
        || prev_display_shutter_s > slowest_s * (1.0 + CLAMP_EPSILON_RATIO);
    if prev_violates {
        let changed = prev_invalid
            || (snapped - prev_display_shutter_s).abs()
                > prev_display_shutter_s.abs() * CLAMP_EPSILON_RATIO;
        return (snapped, changed);
    }
    let delta_ev = (safe_raw / prev_display_shutter_s).log2().abs();
    let should_step = delta_ev >= AUTO_EXPOSURE_READOUT_FAST_JUMP_EV
        || (delta_ev >= AUTO_EXPOSURE_READOUT_HYSTERESIS_EV
            && elapsed_ms >= AUTO_EXPOSURE_READOUT_MIN_HOLD_MS);
    let differs = (snapped - prev_display_shutter_s).abs()
        > prev_display_shutter_s.abs() * CLAMP_EPSILON_RATIO;
    if should_step && differs {
        (snapped, true)
    } else {
        (prev_display_shutter_s, false)
    }
}

/// Stabilizes live Auto-Exposure ISO and shutter speed readouts onto classic 1/3-stop
/// photographic scales with EV hysteresis, dwell-time damping, fast-pan bypass, and
/// strict [`AutoExposureLimits`] clamping.
#[must_use]
pub fn stabilize_auto_exposure_readout(
    input: AutoExposureReadoutInput,
) -> StabilizedExposureReadout {
    let min_iso_bound = if input.limits.min_iso > 0 {
        input
            .limits
            .min_iso
            .clamp(ABSOLUTE_MIN_ISO, ABSOLUTE_MAX_ISO)
    } else {
        ABSOLUTE_MIN_ISO
    };
    let max_iso_bound = if input.limits.max_iso > 0 {
        input.limits.max_iso.clamp(min_iso_bound, ABSOLUTE_MAX_ISO)
    } else {
        ABSOLUTE_MAX_ISO
    };
    let fastest_s =
        if input.limits.max_shutter_speed_s.is_finite() && input.limits.max_shutter_speed_s > 0.0 {
            input
                .limits
                .max_shutter_speed_s
                .clamp(ABSOLUTE_MIN_SHUTTER_S, ABSOLUTE_MAX_SHUTTER_S)
        } else {
            ABSOLUTE_MIN_SHUTTER_S
        };
    let slowest_s = input
        .limits
        .resolved_slowest_shutter_s(input.focal_length_mm)
        .map_or(ABSOLUTE_MAX_SHUTTER_S, |limit_s| {
            crate::constants::clamp_ordered_f64(limit_s, fastest_s, ABSOLUTE_MAX_SHUTTER_S)
        });

    let (display_iso, iso_changed) = stabilize_iso_axis(
        input.raw_iso,
        input.prev_display_iso,
        input.elapsed_since_iso_change_ms,
        min_iso_bound,
        max_iso_bound,
    );
    let (display_shutter_s, shutter_changed) = stabilize_shutter_axis(
        input.raw_shutter_s,
        input.prev_display_shutter_s,
        input.elapsed_since_shutter_change_ms,
        fastest_s,
        slowest_s,
    );

    StabilizedExposureReadout {
        display_iso,
        display_shutter_s,
        iso_changed,
        shutter_changed,
    }
}

/// Photographic exposure control mode spanning Auto (`AE`), Shutter Priority (`Tv`),
/// ISO Priority (`ISO`), and full Manual (`M`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ExposureControlMode {
    /// Both shutter speed and ISO auto-meter within active [`AutoExposureLimits`].
    #[default]
    Auto,
    /// Shutter speed is locked to the user's chosen value while ISO auto-meters within `[min_iso, max_iso]`.
    ShutterPriority,
    /// ISO is locked to the user's chosen value while shutter speed auto-meters within `[max_shutter, min_shutter / 1/f]`.
    IsoPriority,
    /// Both shutter speed and ISO are locked to manual values.
    Manual,
}

impl ExposureControlMode {
    /// Returns `true` when at least one exposure axis is automatically metered by AE.
    #[must_use]
    pub const fn uses_auto_metering(self) -> bool {
        !matches!(self, Self::Manual)
    }

    /// Returns `true` when shutter speed is locked to the user's chosen duration.
    #[must_use]
    pub const fn locks_shutter(self) -> bool {
        matches!(self, Self::ShutterPriority | Self::Manual)
    }

    /// Returns `true` when ISO sensitivity is locked to the user's chosen value.
    #[must_use]
    pub const fn locks_iso(self) -> bool {
        matches!(self, Self::IsoPriority | Self::Manual)
    }
}

/// Resolves the effective [`AutoExposureLimits`] enforcing [`ExposureControlMode`] (`Auto`,
/// `ShutterPriority`, `IsoPriority`, or `Manual`) on top of the user's baseline guardrails.
///
/// In [`ExposureControlMode::ShutterPriority`], both `min_shutter_speed_s` and
/// `max_shutter_speed_s` pin to `locked_shutter_s` while ISO floats freely within
/// `[guardrails.min_iso, guardrails.max_iso]`. In [`ExposureControlMode::IsoPriority`], both
/// `min_iso` and `max_iso` pin to `locked_iso` while shutter floats freely within the shutter
/// guardrails (including `1/f`).
#[must_use]
pub fn resolve_exposure_priority_limits(
    mode: ExposureControlMode,
    locked_shutter_s: f64,
    locked_iso: u32,
    guardrails: AutoExposureLimits,
) -> AutoExposureLimits {
    let safe_shutter_s = if locked_shutter_s.is_finite() && locked_shutter_s > 0.0 {
        locked_shutter_s.clamp(ABSOLUTE_MIN_SHUTTER_S, ABSOLUTE_MAX_SHUTTER_S)
    } else {
        BENCH_COLOR_CHECKER_SHUTTER_AT_ISO100_S
    };
    let safe_iso = if locked_iso > 0 {
        locked_iso.clamp(ABSOLUTE_MIN_ISO, ABSOLUTE_MAX_ISO)
    } else {
        BENCH_BASE_ISO
    };
    match mode {
        ExposureControlMode::Auto => guardrails,
        ExposureControlMode::ShutterPriority => AutoExposureLimits {
            min_iso: guardrails.min_iso,
            max_iso: guardrails.max_iso,
            min_shutter_speed_s: safe_shutter_s,
            max_shutter_speed_s: safe_shutter_s,
            reciprocal_focal_min_shutter: false,
        },
        ExposureControlMode::IsoPriority => AutoExposureLimits {
            min_iso: safe_iso,
            max_iso: safe_iso,
            min_shutter_speed_s: guardrails.min_shutter_speed_s,
            max_shutter_speed_s: guardrails.max_shutter_speed_s,
            reciprocal_focal_min_shutter: guardrails.reciprocal_focal_min_shutter,
        },
        ExposureControlMode::Manual => AutoExposureLimits {
            min_iso: safe_iso,
            max_iso: safe_iso,
            min_shutter_speed_s: safe_shutter_s,
            max_shutter_speed_s: safe_shutter_s,
            reciprocal_focal_min_shutter: false,
        },
    }
}

#[cfg(test)]
mod tests;
