//! Stateless Y-plane preview luma sampling, energy-preserving bounded auto-exposure factorization,
//! `1/f` reciprocal shutter-floor resolution, hysteresis release gating, and effective ISO math.

/// Default handheld shutter knee (`1/60 s` = `16,666,667 ns`) before ISO ramps up.
pub const DEFAULT_HANDHELD_SHUTTER_KNEE_NS: u64 = 16_666_667;
/// Floor applied to measured 8-bit preview luma `Y` to avoid division blow-up in pitch-black scenes.
pub const MIN_MEASURED_LUMA_Y: f64 = 4.0;
/// Minimum clamped target reference 8-bit luma `Y`.
pub const MIN_TARGET_LUMA_Y: f64 = 16.0;
/// Maximum clamped target reference 8-bit luma `Y`.
pub const MAX_TARGET_LUMA_Y: f64 = 220.0;
/// Fallback reference 8-bit luma `Y` when an incoming target is non-finite.
pub const FALLBACK_TARGET_LUMA_Y: f64 = 112.0;
/// Minimum per-step multiplicative luma-ratio adjustment (`-3 EV`).
pub const MIN_LUMA_RATIO_STEP: f64 = 0.125;
/// Maximum per-step multiplicative luma-ratio adjustment (`+3 EV`).
pub const MAX_LUMA_RATIO_STEP: f64 = 8.0;
/// Number of uniform grid taps per axis when sampling preview Y-plane luma.
pub const LUMA_SAMPLE_GRID_STEPS: usize = 16;
/// Relative hysteresis margin (`5%`) required before releasing a clamped bounded-AE hold.
pub const CLAMP_RELEASE_HYSTERESIS_RATIO: f64 = 0.05;
/// Neutral Android Camera2 `CONTROL_POST_RAW_SENSITIVITY_BOOST` (`100` = `1.0×`).
pub const NEUTRAL_POST_RAW_SENSITIVITY_BOOST: u32 = 100;
/// Default safety multiplier (`1.0×`) for the `1 / (f * safety)` reciprocal handheld rule.
pub const DEFAULT_RECIPROCAL_SAFETY_FACTOR: f64 = 1.0;

const MIN_RECIPROCAL_SAFETY_FACTOR: f64 = 0.25;
const MIN_RECIPROCAL_FOCAL_DENOM_MM: f64 = 1.0;
const NANOS_PER_SECOND_F64: f64 = 1_000_000_000.0;
const MIN_PIXEL_SPAN: usize = 1;

/// Normalized `[0.0, 1.0]` sub-rectangle inside an unrotated preview buffer.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(feature = "gpu", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct NormalizedLumaRoi {
    /// Inclusive normalized left coordinate (`[0.0, 1.0]`).
    pub left: f64,
    /// Inclusive normalized top coordinate (`[0.0, 1.0]`).
    pub top: f64,
    /// Exclusive normalized right coordinate (`> left`).
    pub right: f64,
    /// Exclusive normalized bottom coordinate (`> top`).
    pub bottom: f64,
}

impl NormalizedLumaRoi {
    /// Returns `true` when all edges are finite and define a positive-area rectangle.
    #[inline]
    #[must_use]
    pub fn is_valid(self) -> bool {
        self.left.is_finite()
            && self.top.is_finite()
            && self.right.is_finite()
            && self.bottom.is_finite()
            && self.right > self.left
            && self.bottom > self.top
    }
}

/// Hardware sensor exposure-time (`ns`) and ISO sensitivity bounds.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "gpu", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct SensorExposureBounds {
    /// Shortest hardware-supported shutter time in nanoseconds.
    pub min_exposure_time_ns: u64,
    /// Longest hardware-supported shutter time in nanoseconds.
    pub max_exposure_time_ns: u64,
    /// Minimum hardware-supported base ISO sensitivity.
    pub min_iso: u32,
    /// Maximum hardware-supported base ISO sensitivity.
    pub max_iso: u32,
}

/// User-configured auto-exposure guardrail bounds (`0` = unconstrained on that axis).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "gpu", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct AutoExposureLimits {
    /// Fastest allowed shutter time in nanoseconds (`0` = sensor minimum).
    pub min_exposure_time_ns: u64,
    /// Slowest allowed shutter time in nanoseconds (`0` = sensor maximum).
    pub max_exposure_time_ns: u64,
    /// Minimum allowed ISO sensitivity (`0` = sensor minimum).
    pub min_iso: u32,
    /// Maximum allowed ISO sensitivity (`0` = sensor maximum).
    pub max_iso: u32,
}

impl AutoExposureLimits {
    /// Returns `true` when at least one shutter or ISO bound is active (`> 0`).
    #[inline]
    #[must_use]
    pub const fn is_active(self) -> bool {
        self.min_exposure_time_ns > 0
            || self.max_exposure_time_ns > 0
            || self.min_iso > 0
            || self.max_iso > 0
    }
}

/// Resolved `(exposure_time_ns, iso)` exposure pair.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "gpu", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct ExposurePair {
    /// Exposure duration in nanoseconds.
    pub exposure_time_ns: u64,
    /// ISO sensitivity.
    pub iso: u32,
    /// Explicit struct tail padding for `#[repr(C)]` `Pod` alignment.
    pub reserved_pad: u32,
}

impl ExposurePair {
    /// Creates a new [`ExposurePair`].
    #[inline]
    #[must_use]
    pub const fn new(exposure_time_ns: u64, iso: u32) -> Self {
        Self {
            exposure_time_ns,
            iso,
            reserved_pad: 0,
        }
    }
}

/// Effective sensor ISO incorporating `CONTROL_POST_RAW_SENSITIVITY_BOOST` (`100` = `1.0×`).
#[inline]
#[must_use]
pub fn effective_preview_iso(base_iso: u32, post_raw_sensitivity_boost: u32) -> u32 {
    let boost = u64::from(post_raw_sensitivity_boost.max(NEUTRAL_POST_RAW_SENSITIVITY_BOOST));
    let scaled = (u64::from(base_iso) * boost) / u64::from(NEUTRAL_POST_RAW_SENSITIVITY_BOOST);
    u32::try_from(scaled.min(u64::from(i32::MAX as u32))).unwrap_or(i32::MAX as u32)
}

#[inline]
fn usize_to_f64(val: usize) -> f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "image dimensions fit losslessly in IEEE-754 f64 mantissa"
    )]
    {
        val as f64
    }
}

#[inline]
fn u64_to_f64(val: u64) -> f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "exposure nanosecond durations fit within f64 dynamic range"
    )]
    {
        val as f64
    }
}

#[inline]
fn round_f64_to_u64_clamped(val: f64, lo: u64, hi: u64) -> u64 {
    if !val.is_finite() || val <= 0.0 {
        return lo;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "value is finite, positive, and clamped to [lo, hi]"
    )]
    let rounded = val.round().min(u64_to_f64(hi)) as u64;
    rounded.clamp(lo, hi)
}

#[inline]
fn round_f64_to_u32_clamped(val: f64, lo: u32, hi: u32) -> u32 {
    if !val.is_finite() || val <= 0.0 {
        return lo;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "value is finite, positive, and clamped to [lo, hi]"
    )]
    let rounded = val.round().min(f64::from(hi)) as u32;
    rounded.clamp(lo, hi)
}

#[inline]
fn trunc_f64_to_usize(val: f64, max_inclusive: usize) -> usize {
    if !val.is_finite() || val <= 0.0 {
        return 0;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped positive pixel coordinate fits cleanly in usize"
    )]
    let raw = val as usize;
    raw.min(max_inclusive)
}

/// Computes the mean 8-bit luma `Y` over a `16×16` grid covering either the full Y-plane or
/// `spot_roi`, supporting arbitrary `row_stride` and `pixel_stride` (`>= 1`).
#[must_use]
pub fn sample_y_plane_luma(
    plane: &[u8],
    width: usize,
    height: usize,
    row_stride: usize,
    pixel_stride: usize,
    spot_roi: Option<NormalizedLumaRoi>,
) -> Option<f64> {
    if width == 0 || height == 0 || plane.is_empty() {
        return None;
    }
    let safe_pixel_stride = pixel_stride.max(MIN_PIXEL_SPAN);
    let valid_spot = spot_roi.filter(|r| r.is_valid());
    let (roi_left, roi_top, roi_right, roi_bottom) = if let Some(spot) = valid_spot {
        let left = trunc_f64_to_usize(spot.left.clamp(0.0, 1.0) * usize_to_f64(width), width - 1);
        let top = trunc_f64_to_usize(spot.top.clamp(0.0, 1.0) * usize_to_f64(height), height - 1);
        let right = trunc_f64_to_usize(
            (spot.right.clamp(0.0, 1.0) * usize_to_f64(width)).ceil(),
            width,
        )
        .max(left + MIN_PIXEL_SPAN);
        let bottom = trunc_f64_to_usize(
            (spot.bottom.clamp(0.0, 1.0) * usize_to_f64(height)).ceil(),
            height,
        )
        .max(top + MIN_PIXEL_SPAN);
        (left, top, right, bottom)
    } else {
        (0, 0, width, height)
    };

    let span_x = (roi_right - roi_left).max(MIN_PIXEL_SPAN);
    let span_y = (roi_bottom - roi_top).max(MIN_PIXEL_SPAN);
    let step_x = (span_x / LUMA_SAMPLE_GRID_STEPS).max(MIN_PIXEL_SPAN);
    let step_y = (span_y / LUMA_SAMPLE_GRID_STEPS).max(MIN_PIXEL_SPAN);

    let mut sum = 0_u64;
    let mut count = 0_u64;
    let mut y = roi_top + (step_y / 2).min(span_y - MIN_PIXEL_SPAN);
    while y < roi_bottom {
        let row_offset = y.saturating_mul(row_stride);
        let mut x = roi_left + (step_x / 2).min(span_x - MIN_PIXEL_SPAN);
        while x < roi_right {
            let idx = row_offset.saturating_add(x.saturating_mul(safe_pixel_stride));
            if let Some(&sample) = plane.get(idx) {
                sum += u64::from(sample);
                count += 1;
            }
            x += step_x;
        }
        y += step_y;
    }
    (count > 0).then(|| u64_to_f64(sum) / u64_to_f64(count))
}

/// Estimates an unconstrained scene-metered `(exposure_time_ns, iso)` pair from an applied manual
/// override and the resulting measured preview luma `Y` relative to `target_luma_y`.
#[must_use]
pub fn estimate_scene_metered_exposure_from_luma(
    applied: ExposurePair,
    measured_luma_y: f64,
    target_luma_y: f64,
    bounds: SensorExposureBounds,
) -> ExposurePair {
    let s_min = bounds.min_exposure_time_ns.max(1);
    let s_max = bounds.max_exposure_time_ns.max(s_min);
    let i_min = bounds.min_iso.max(1);
    let i_max = bounds.max_iso.max(i_min);
    let safe_exp = applied.exposure_time_ns.clamp(s_min, s_max);
    let safe_iso = applied.iso.clamp(i_min, i_max);

    let effective_target = if target_luma_y.is_finite() {
        target_luma_y.clamp(MIN_TARGET_LUMA_Y, MAX_TARGET_LUMA_Y)
    } else {
        FALLBACK_TARGET_LUMA_Y
    };
    let safe_measured = if measured_luma_y.is_finite() {
        measured_luma_y.max(MIN_MEASURED_LUMA_Y)
    } else {
        effective_target
    };
    let luma_ratio =
        (effective_target / safe_measured).clamp(MIN_LUMA_RATIO_STEP, MAX_LUMA_RATIO_STEP);
    let scene_energy = u64_to_f64(safe_exp) * f64::from(safe_iso) * luma_ratio;

    let knee_ns = DEFAULT_HANDHELD_SHUTTER_KNEE_NS.clamp(s_min, s_max);
    let shutter_at_base_f64 = (scene_energy / f64::from(i_min)).round();
    if shutter_at_base_f64 <= u64_to_f64(knee_ns) {
        let clamped_shutter = round_f64_to_u64_clamped(shutter_at_base_f64, s_min, s_max);
        let iso =
            round_f64_to_u32_clamped(scene_energy / u64_to_f64(clamped_shutter), i_min, i_max);
        ExposurePair::new(clamped_shutter, iso)
    } else {
        let iso_at_knee_f64 = (scene_energy / u64_to_f64(knee_ns)).round();
        if iso_at_knee_f64 <= f64::from(i_max) {
            ExposurePair::new(
                knee_ns,
                round_f64_to_u32_clamped(iso_at_knee_f64, i_min, i_max),
            )
        } else {
            let slow_shutter =
                round_f64_to_u64_clamped(scene_energy / f64::from(i_max), s_min, s_max);
            ExposurePair::new(slow_shutter, i_max)
        }
    }
}

/// Resolves an energy-preserving `(exposure_time_ns, iso)` override clamped to `limits` inside
/// `bounds`, returning `None` when no limits are active or `metered` is already in-bounds and
/// `force_resolve == false`.
#[must_use]
pub fn resolve_bounded_auto_exposure(
    metered: ExposurePair,
    bounds: SensorExposureBounds,
    limits: AutoExposureLimits,
    force_resolve: bool,
) -> Option<ExposurePair> {
    if !limits.is_active() {
        return None;
    }
    let s_min = bounds.min_exposure_time_ns.max(1);
    let s_max = bounds.max_exposure_time_ns.max(s_min);
    let fastest_ns = if limits.min_exposure_time_ns > 0 {
        limits.min_exposure_time_ns.clamp(s_min, s_max)
    } else {
        s_min
    };
    let has_slowest_guard = limits.max_exposure_time_ns > 0;
    let slowest_ns = if has_slowest_guard {
        limits.max_exposure_time_ns.clamp(fastest_ns, s_max)
    } else {
        s_max
    };

    let i_min = bounds.min_iso.max(1);
    let i_max = bounds.max_iso.max(i_min);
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

    let has_pinned_shutter =
        limits.min_exposure_time_ns > 0 && has_slowest_guard && fastest_ns == slowest_ns;
    let has_pinned_iso = limits.min_iso > 0 && limits.max_iso > 0 && floor_iso == ceil_iso;

    if !force_resolve
        && !has_pinned_shutter
        && !has_pinned_iso
        && (fastest_ns..=slowest_ns).contains(&metered.exposure_time_ns)
        && (floor_iso..=ceil_iso).contains(&metered.iso)
    {
        return None;
    }

    let safe_exp = metered.exposure_time_ns.max(1);
    let safe_iso = metered.iso.max(1);
    let target_energy = u64_to_f64(safe_exp) * f64::from(safe_iso);

    let mut shutter_ns = safe_exp.clamp(fastest_ns, slowest_ns);
    let mut iso_f = if shutter_ns == safe_exp {
        f64::from(safe_iso)
    } else {
        target_energy / u64_to_f64(shutter_ns)
    };
    if iso_f > f64::from(ceil_iso) {
        iso_f = f64::from(ceil_iso);
        let max_recovery_ns = if has_slowest_guard { slowest_ns } else { s_max };
        shutter_ns = round_f64_to_u64_clamped(target_energy / iso_f, fastest_ns, max_recovery_ns);
    } else if iso_f < f64::from(floor_iso) {
        iso_f = f64::from(floor_iso);
        shutter_ns = round_f64_to_u64_clamped(target_energy / iso_f, fastest_ns, slowest_ns);
    }
    Some(ExposurePair::new(
        shutter_ns.clamp(fastest_ns, slowest_ns.max(fastest_ns)),
        round_f64_to_u32_clamped(iso_f, floor_iso, ceil_iso),
    ))
}

/// Returns `true` when `metered` has retreated past the `5%` hysteresis band inside every active
/// exposure guardrail so hardware auto-exposure may safely resume without oscillation.
#[must_use]
pub fn evaluate_clamped_ae_release(
    metered: ExposurePair,
    bounds: SensorExposureBounds,
    limits: AutoExposureLimits,
) -> bool {
    if !limits.is_active() {
        return true;
    }
    let s_min = bounds.min_exposure_time_ns.max(1);
    let s_max = bounds.max_exposure_time_ns.max(s_min);
    let fastest_ns = if limits.min_exposure_time_ns > 0 {
        limits.min_exposure_time_ns.clamp(s_min, s_max)
    } else {
        s_min
    };
    let slowest_ns = if limits.max_exposure_time_ns > 0 {
        limits.max_exposure_time_ns.clamp(fastest_ns, s_max)
    } else {
        s_max
    };
    let i_min = bounds.min_iso.max(1);
    let i_max = bounds.max_iso.max(i_min);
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
    let has_pinned_shutter = limits.min_exposure_time_ns > 0
        && limits.max_exposure_time_ns > 0
        && fastest_ns == slowest_ns;
    let has_pinned_iso = limits.min_iso > 0 && limits.max_iso > 0 && floor_iso == ceil_iso;
    if has_pinned_shutter || has_pinned_iso {
        return false;
    }
    let h_plus = 1.0 + CLAMP_RELEASE_HYSTERESIS_RATIO;
    let h_minus = 1.0 - CLAMP_RELEASE_HYSTERESIS_RATIO;

    if limits.min_exposure_time_ns > 0 && fastest_ns < s_max {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "hysteresis-scaled exposure nanoseconds stay finite and non-negative"
        )]
        let threshold = (u64_to_f64(fastest_ns) * h_plus).ceil() as u64;
        if metered.exposure_time_ns < threshold {
            return false;
        }
    }
    if limits.max_exposure_time_ns > 0 && slowest_ns > s_min {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "hysteresis-scaled exposure nanoseconds stay finite and non-negative"
        )]
        let threshold = (u64_to_f64(slowest_ns) * h_minus).floor() as u64;
        if metered.exposure_time_ns > threshold {
            return false;
        }
    }
    if limits.min_iso > 0 && floor_iso < i_max {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "hysteresis-scaled ISO fits cleanly in u32"
        )]
        let threshold = (f64::from(floor_iso) * h_plus).ceil() as u32;
        if metered.iso < threshold {
            return false;
        }
    }
    if limits.max_iso > 0 && ceil_iso > i_min {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "hysteresis-scaled ISO fits cleanly in u32"
        )]
        let threshold = (f64::from(ceil_iso) * h_minus).floor() as u32;
        if metered.iso > threshold {
            return false;
        }
    }
    true
}

/// Resolves `(min_exposure_time_ns, max_exposure_time_ns)` from explicit nanosecond or second
/// bounds combined with the optional `1 / (effective_focal_length_mm * safety_factor)` handheld rule.
#[must_use]
pub fn resolve_auto_exposure_limit_exposure_nanos(
    min_exposure_time_ns: u64,
    max_exposure_time_ns: u64,
    slowest_shutter_seconds: f64,
    fastest_shutter_seconds: f64,
    enforce_reciprocal_shutter: bool,
    reciprocal_safety_factor: f64,
    effective_focal_length_mm: f64,
) -> (u64, u64) {
    let mut min_ns = min_exposure_time_ns;
    let mut max_ns = max_exposure_time_ns;
    if min_ns == 0 && fastest_shutter_seconds.is_finite() && fastest_shutter_seconds > 0.0 {
        min_ns = round_f64_to_u64_clamped(
            fastest_shutter_seconds * NANOS_PER_SECOND_F64,
            0,
            i64::MAX as u64,
        );
    }
    if max_ns == 0 && slowest_shutter_seconds.is_finite() && slowest_shutter_seconds > 0.0 {
        max_ns = round_f64_to_u64_clamped(
            slowest_shutter_seconds * NANOS_PER_SECOND_F64,
            0,
            i64::MAX as u64,
        );
    }
    if enforce_reciprocal_shutter
        && effective_focal_length_mm.is_finite()
        && effective_focal_length_mm > 0.0
    {
        let safe_factor = if reciprocal_safety_factor.is_finite() && reciprocal_safety_factor > 0.0
        {
            reciprocal_safety_factor.max(MIN_RECIPROCAL_SAFETY_FACTOR)
        } else {
            DEFAULT_RECIPROCAL_SAFETY_FACTOR
        };
        let denom = (effective_focal_length_mm * safe_factor).max(MIN_RECIPROCAL_FOCAL_DENOM_MM);
        let reciprocal_ns =
            round_f64_to_u64_clamped(NANOS_PER_SECOND_F64 / denom, 0, i64::MAX as u64);
        max_ns = if max_ns > 0 {
            max_ns.min(reciprocal_ns)
        } else {
            reciprocal_ns
        };
    }
    (min_ns, max_ns)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_full_and_spot_y_plane_with_row_and_pixel_strides() {
        let mut buf = vec![0_u8; 32 * 40];
        for y in 0..32 {
            for x in 0..32 {
                buf[y * 40 + x] = if x >= 16 && y >= 16 { 200 } else { 40 };
            }
        }
        let full = sample_y_plane_luma(&buf, 32, 32, 40, 1, None).expect("full mean");
        assert!((full - 80.0).abs() < 1.0);
        let spot = sample_y_plane_luma(
            &buf,
            32,
            32,
            40,
            1,
            Some(NormalizedLumaRoi {
                left: 0.5,
                top: 0.5,
                right: 1.0,
                bottom: 1.0,
            }),
        )
        .expect("spot mean");
        assert!((spot - 200.0).abs() < 1e-6);
    }

    #[test]
    fn bounded_ae_preserves_energy_and_respects_hysteresis_release() {
        let bounds = SensorExposureBounds {
            min_exposure_time_ns: 100_000,
            max_exposure_time_ns: 1_000_000_000,
            min_iso: 50,
            max_iso: 6400,
        };
        let limits = AutoExposureLimits {
            min_exposure_time_ns: 0,
            max_exposure_time_ns: 16_666_667,
            min_iso: 0,
            max_iso: 1600,
        };
        let clamped = resolve_bounded_auto_exposure(
            ExposurePair::new(33_333_334, 400),
            bounds,
            limits,
            false,
        )
        .expect("should clamp slow shutter");
        assert_eq!(clamped.exposure_time_ns, 16_666_667);
        assert_eq!(clamped.iso, 800);
        assert!(!evaluate_clamped_ae_release(
            ExposurePair::new(16_000_000, 400),
            bounds,
            limits,
        ));
        assert!(evaluate_clamped_ae_release(
            ExposurePair::new(15_000_000, 400),
            bounds,
            limits,
        ));
        assert_eq!(
            resolve_auto_exposure_limit_exposure_nanos(0, 0, 0.0, 0.0, true, 2.0, 50.0),
            (0, 10_000_000)
        );
        assert_eq!(effective_preview_iso(400, 150), 600);
    }

    #[test]
    fn pinned_shutter_and_iso_priority_lock_on_frame_one_and_never_release() {
        let bounds = SensorExposureBounds {
            min_exposure_time_ns: 100_000,
            max_exposure_time_ns: 1_000_000_000,
            min_iso: 50,
            max_iso: 6400,
        };
        let tv_limits = AutoExposureLimits {
            min_exposure_time_ns: 8_000_000,
            max_exposure_time_ns: 8_000_000,
            min_iso: 0,
            max_iso: 1600,
        };
        // Even when metered shutter already equals the pinned Tv stop, lock immediately.
        let tv_locked = resolve_bounded_auto_exposure(
            ExposurePair::new(8_000_000, 200),
            bounds,
            tv_limits,
            false,
        )
        .expect("pinned Tv must lock on frame 1");
        assert_eq!(tv_locked, ExposurePair::new(8_000_000, 200));
        assert!(!evaluate_clamped_ae_release(
            ExposurePair::new(8_000_000, 200),
            bounds,
            tv_limits,
        ));

        let iso_limits = AutoExposureLimits {
            min_exposure_time_ns: 0,
            max_exposure_time_ns: 0,
            min_iso: 400,
            max_iso: 400,
        };
        let iso_locked = resolve_bounded_auto_exposure(
            ExposurePair::new(4_000_000, 400),
            bounds,
            iso_limits,
            false,
        )
        .expect("pinned ISO must lock on frame 1");
        assert_eq!(iso_locked, ExposurePair::new(4_000_000, 400));
        assert!(!evaluate_clamped_ae_release(
            ExposurePair::new(4_000_000, 400),
            bounds,
            iso_limits,
        ));
    }
}
