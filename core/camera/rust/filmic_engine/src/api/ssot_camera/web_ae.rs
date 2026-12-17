//! Pure Web `MediaStreamTrack` bounded auto-exposure recovery solver (`S31.2`).
//!
//! NOTE: Never declare module-level `const` items inside `src/api/**`.

use super::{WebAutoExposureAction, WebAutoExposureDecision, WebAutoExposureInput};
use crate::capture::exposure_limits::{
    AutoExposureLimits, MeteredExposureInput, SensorExposureCapabilities,
    solve_bounded_auto_exposure,
};

#[derive(Clone, Copy)]
struct WebAeBounds {
    sensor_min_ns: u64,
    sensor_max_ns: u64,
    sensor_min_iso: u32,
    sensor_max_iso: u32,
    focal_mm: f64,
    hysteresis_ratio: f64,
}

const fn nanos_per_second_f64() -> f64 {
    1_000_000_000.0
}
const fn nanos_per_hundred_micros() -> u64 {
    100_000
}
const fn min_track_100us() -> u64 {
    1
}
const fn max_track_100us() -> u64 {
    100_000
}
const fn default_focal_mm() -> f64 {
    35.0
}
const fn min_reciprocal_focal_mm() -> f64 {
    12.0
}
const fn min_sensor_exp_ns() -> u64 {
    100_000
}
const fn max_sensor_exp_ns() -> u64 {
    500_000_000
}
const fn min_sensor_iso() -> u32 {
    25
}
const fn max_sensor_iso() -> u32 {
    25_600
}
const fn default_base_iso() -> u32 {
    100
}
const fn default_knee_iso_cap() -> u32 {
    200
}
const fn default_handheld_knee_ns() -> u64 {
    16_666_667
}
const fn default_ref_luma_y() -> f64 {
    112.0
}
const fn min_ref_luma_y() -> f64 {
    24.0
}
const fn max_ref_luma_y() -> f64 {
    220.0
}
const fn min_measured_luma_y() -> f64 {
    2.0
}
const fn max_measured_luma_y() -> f64 {
    255.0
}
const fn ref_luma_keep_weight() -> f64 {
    0.85
}
const fn ref_luma_sample_weight() -> f64 {
    0.15
}
const fn min_luma_ratio_step() -> f64 {
    1.0 / 64.0
}
const fn max_luma_ratio_step() -> f64 {
    64.0
}
const fn manual_deadband_ratio() -> f64 {
    0.05
}
const fn default_hysteresis_ratio() -> f64 {
    0.12
}

const fn max_representable_ns_f64() -> f64 {
    1.0e15
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded non-negative nanosecond shutter durations (<= 1e15) fit losslessly in f64 and u64"
)]
fn f64_to_u64_clamped(val: f64, lo: u64, hi: u64) -> u64 {
    if !val.is_finite() || val <= 0.0 {
        return lo;
    }
    let rounded = val.round();
    if rounded >= max_representable_ns_f64() {
        return hi;
    }
    (rounded as u64).clamp(lo, hi)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded positive ISO values fit cleanly in u32"
)]
fn f64_to_u32_clamped(val: f64, lo: u32, hi: u32) -> u32 {
    if !val.is_finite() || val <= 0.0 {
        return lo;
    }
    let rounded = val.round();
    if rounded >= f64::from(u32::MAX) {
        return hi;
    }
    (rounded as u32).clamp(lo, hi)
}

fn resolve_guardrail_exposure_bounds_ns(
    limits: AutoExposureLimits,
    focal_length_mm: f64,
) -> (u64, u64) {
    let min_exp_ns = if limits.max_shutter_speed_s.is_finite() && limits.max_shutter_speed_s > 0.0 {
        f64_to_u64_clamped(
            limits.max_shutter_speed_s * nanos_per_second_f64(),
            0,
            u64::MAX,
        )
    } else {
        0
    };
    let mut max_exp_ns =
        if limits.min_shutter_speed_s.is_finite() && limits.min_shutter_speed_s > 0.0 {
            f64_to_u64_clamped(
                limits.min_shutter_speed_s * nanos_per_second_f64(),
                0,
                u64::MAX,
            )
        } else {
            0
        };
    if max_exp_ns == 0
        && limits.reciprocal_focal_min_shutter
        && focal_length_mm.is_finite()
        && focal_length_mm > 0.0
    {
        let safe_focal = focal_length_mm.max(min_reciprocal_focal_mm());
        max_exp_ns = f64_to_u64_clamped(nanos_per_second_f64() / safe_focal, 0, u64::MAX);
    }
    (min_exp_ns, max_exp_ns)
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "100us track exposure units (1..=100_000) fit losslessly in f64 and u64"
)]
fn resolve_metering_knee_ns(min_exp_ns: u64, max_exp_ns: u64, bounds: WebAeBounds) -> u64 {
    let min_100 = if min_exp_ns > 0 {
        (min_exp_ns / nanos_per_hundred_micros()).clamp(min_track_100us(), max_track_100us())
    } else {
        min_track_100us()
    };
    let mut knee_ns = default_handheld_knee_ns();
    if max_exp_ns > 0 {
        let max_100 = (max_exp_ns / nanos_per_hundred_micros()).clamp(min_100, max_track_100us());
        let safe_max_100 = ((max_100 as f64) * (1.0 - bounds.hysteresis_ratio))
            .floor()
            .clamp(min_track_100us() as f64, max_track_100us() as f64)
            as u64;
        let safe_max_ns = safe_max_100 * nanos_per_hundred_micros();
        if safe_max_ns < knee_ns {
            knee_ns = safe_max_ns;
        }
    }
    if min_exp_ns > 0 {
        let safe_min_100 = ((min_100 as f64) * (1.0 + bounds.hysteresis_ratio))
            .ceil()
            .clamp(min_track_100us() as f64, max_track_100us() as f64)
            as u64;
        let safe_min_ns = safe_min_100 * nanos_per_hundred_micros();
        if knee_ns < safe_min_ns {
            knee_ns = safe_min_ns;
        }
    }
    knee_ns.clamp(bounds.sensor_min_ns, bounds.sensor_max_ns)
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded 100us exposure units (<= 100_000) and ISO (<= 25_600) convert losslessly"
)]
fn evaluate_clamped_ae_release(
    metered_exposure_ns: u64,
    metered_iso: u32,
    limits: AutoExposureLimits,
    bounds: WebAeBounds,
) -> bool {
    if !limits.is_active() {
        return true;
    }
    let (min_exp_ns, max_exp_ns) = resolve_guardrail_exposure_bounds_ns(limits, bounds.focal_mm);
    let min_100 = if min_exp_ns > 0 {
        (min_exp_ns / nanos_per_hundred_micros()).clamp(min_track_100us(), max_track_100us())
    } else {
        min_track_100us()
    };
    let max_100 = if max_exp_ns > 0 {
        (max_exp_ns / nanos_per_hundred_micros()).clamp(min_100, max_track_100us())
    } else {
        max_track_100us()
    };
    let lo_iso = if limits.min_iso > 0 {
        limits.min_iso.clamp(min_sensor_iso(), max_sensor_iso())
    } else {
        min_sensor_iso()
    };
    let hi_iso = if limits.max_iso > 0 {
        limits.max_iso.clamp(lo_iso, max_sensor_iso())
    } else {
        max_sensor_iso()
    };
    let m_100us = (metered_exposure_ns / nanos_per_hundred_micros())
        .clamp(min_track_100us(), max_track_100us());
    let h_plus = 1.0 + bounds.hysteresis_ratio;
    let h_minus = 1.0 - bounds.hysteresis_ratio;

    let min_exp_blocked = min_exp_ns > 0
        && min_100 < max_track_100us()
        && m_100us < ((min_100 as f64) * h_plus).ceil() as u64;
    let max_exp_blocked = max_exp_ns > 0
        && max_100 > min_track_100us()
        && m_100us > ((max_100 as f64) * h_minus).floor() as u64;
    let min_iso_blocked = limits.min_iso > 0
        && lo_iso < max_sensor_iso()
        && metered_iso < (f64::from(lo_iso) * h_plus).ceil() as u32;
    let max_iso_blocked = limits.max_iso > 0
        && hi_iso > min_sensor_iso()
        && metered_iso > (f64::from(hi_iso) * h_minus).floor() as u32;

    !(min_exp_blocked || max_exp_blocked || min_iso_blocked || max_iso_blocked)
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped sensor exposure bounds and ISO fit cleanly in f64/u32/u64"
)]
fn estimate_scene_metered_exposure_from_luma(
    input: &WebAutoExposureInput,
    measured_luma_y: f64,
    bounds: WebAeBounds,
) -> (u64, u32) {
    let safe_exp = input
        .applied_clamped_exposure_ns
        .clamp(bounds.sensor_min_ns, bounds.sensor_max_ns);
    let safe_iso = input
        .applied_clamped_iso
        .clamp(bounds.sensor_min_iso, bounds.sensor_max_iso);
    let safe_target = if input.reference_converged_luma_y.is_finite() {
        input
            .reference_converged_luma_y
            .clamp(min_ref_luma_y(), max_ref_luma_y())
    } else {
        default_ref_luma_y()
    };
    let safe_measured = if measured_luma_y.is_finite() {
        measured_luma_y.clamp(min_measured_luma_y(), max_measured_luma_y())
    } else {
        safe_target
    };
    let luma_ratio =
        (safe_target / safe_measured).clamp(min_luma_ratio_step(), max_luma_ratio_step());
    let scene_energy = (safe_exp as f64) * f64::from(safe_iso) * luma_ratio;

    let (min_exp_ns, max_exp_ns) =
        resolve_guardrail_exposure_bounds_ns(input.limits, bounds.focal_mm);
    let effective_min_iso = if input.limits.min_iso > 0 {
        input
            .limits
            .min_iso
            .clamp(min_sensor_iso(), max_sensor_iso())
    } else {
        min_sensor_iso()
    };
    let base_iso = if input.limits.min_iso > 0 {
        ((f64::from(effective_min_iso) * (1.0 + bounds.hysteresis_ratio)).ceil() as u32)
            .clamp(bounds.sensor_min_iso, bounds.sensor_max_iso)
    } else {
        default_base_iso().clamp(bounds.sensor_min_iso, bounds.sensor_max_iso)
    };
    let knee_ns = resolve_metering_knee_ns(min_exp_ns, max_exp_ns, bounds);
    let iso_cap_at_knee = if input.limits.max_iso > 0 {
        bounds.sensor_max_iso
    } else if max_exp_ns > 0 {
        default_knee_iso_cap().clamp(base_iso, bounds.sensor_max_iso)
    } else {
        bounds.sensor_max_iso
    };

    let shutter_at_base_iso = f64_to_u64_clamped(scene_energy / f64::from(base_iso), 1, u64::MAX);
    if shutter_at_base_iso <= knee_ns {
        let clamped_shutter = shutter_at_base_iso.clamp(bounds.sensor_min_ns, bounds.sensor_max_ns);
        let solved_iso = f64_to_u32_clamped(
            scene_energy / (clamped_shutter as f64),
            bounds.sensor_min_iso,
            bounds.sensor_max_iso,
        );
        return (clamped_shutter, solved_iso);
    }
    let iso_at_knee = f64_to_u32_clamped(scene_energy / (knee_ns as f64), 1, u32::MAX);
    if iso_at_knee <= iso_cap_at_knee {
        return (
            knee_ns,
            iso_at_knee.clamp(bounds.sensor_min_iso, bounds.sensor_max_iso),
        );
    }
    let slow_shutter = f64_to_u64_clamped(
        scene_energy / f64::from(iso_cap_at_knee),
        bounds.sensor_min_ns,
        bounds.sensor_max_ns,
    );
    let final_iso = f64_to_u32_clamped(
        scene_energy / (slow_shutter as f64),
        bounds.sensor_min_iso,
        bounds.sensor_max_iso,
    );
    (slow_shutter, final_iso)
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "sensor ns exposure converted to seconds and focal mm fits in f32"
)]
fn clamp_web_exposure(
    metered_ns: u64,
    metered_iso: u32,
    bounds: WebAeBounds,
    limits: AutoExposureLimits,
) -> (u64, u32) {
    let solved = solve_bounded_auto_exposure(
        MeteredExposureInput {
            shutter_s: (metered_ns as f64) / nanos_per_second_f64(),
            iso: metered_iso,
            focal_length_mm: bounds.focal_mm as f32,
        },
        SensorExposureCapabilities {
            min_shutter_s: (bounds.sensor_min_ns as f64) / nanos_per_second_f64(),
            max_shutter_s: (bounds.sensor_max_ns as f64) / nanos_per_second_f64(),
            min_iso: bounds.sensor_min_iso,
            max_iso: bounds.sensor_max_iso,
        },
        limits,
    );
    (solved.exposure_time_ns, solved.iso)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "bounded exposure ns and ISO ratios fit accurately in f64"
)]
fn exceeds_manual_deadband(cur_ns: u64, cur_iso: u32, next_ns: u64, next_iso: u32) -> bool {
    let denom_ns = cur_ns.max(1) as f64;
    let denom_iso = f64::from(cur_iso.max(1));
    ((next_ns as f64) - denom_ns).abs() / denom_ns >= manual_deadband_ratio()
        || (f64::from(next_iso) - denom_iso).abs() / denom_iso >= manual_deadband_ratio()
}

fn resolve_bounds(input: &WebAutoExposureInput) -> WebAeBounds {
    let sensor_min_ns = if input.sensor_max_exposure_ns > 0 && input.sensor_min_exposure_ns > 0 {
        input.sensor_min_exposure_ns
    } else {
        min_sensor_exp_ns()
    };
    let sensor_max_ns = if input.sensor_max_exposure_ns > 0 {
        input
            .sensor_max_exposure_ns
            .clamp(sensor_min_ns, max_sensor_exp_ns())
    } else {
        max_sensor_exp_ns().max(sensor_min_ns)
    };
    let sensor_min_iso = if input.sensor_max_iso > 0 && input.sensor_min_iso > 0 {
        input.sensor_min_iso
    } else {
        min_sensor_iso()
    };
    let sensor_max_iso = if input.sensor_max_iso > 0 {
        input.sensor_max_iso.clamp(sensor_min_iso, max_sensor_iso())
    } else {
        max_sensor_iso().max(sensor_min_iso)
    };
    let focal_mm =
        if input.effective_focal_length_mm.is_finite() && input.effective_focal_length_mm > 0.0 {
            input.effective_focal_length_mm
        } else {
            default_focal_mm()
        };
    let hysteresis_ratio = if input.hysteresis_ratio.is_finite()
        && input.hysteresis_ratio > 0.0
        && input.hysteresis_ratio < 0.9
    {
        input.hysteresis_ratio
    } else {
        default_hysteresis_ratio()
    };
    WebAeBounds {
        sensor_min_ns,
        sensor_max_ns,
        sensor_min_iso,
        sensor_max_iso,
        focal_mm,
        hysteresis_ratio,
    }
}

fn step_unbounded_mode(
    input: &WebAutoExposureInput,
    bounds: WebAeBounds,
    next_ref_luma: f64,
) -> WebAutoExposureDecision {
    let (clamped_ns, clamped_iso) = clamp_web_exposure(
        input.metered_exposure_ns,
        input.metered_iso,
        bounds,
        input.limits,
    );
    if clamped_ns == input.metered_exposure_ns && clamped_iso == input.metered_iso {
        return WebAutoExposureDecision {
            action: WebAutoExposureAction::NoChange,
            next_bounded_active: false,
            unclamped_metered_exposure_ns: input.metered_exposure_ns,
            unclamped_metered_iso: input.metered_iso,
            target_exposure_ns: input.applied_clamped_exposure_ns,
            target_iso: input.applied_clamped_iso,
            next_reference_converged_luma_y: next_ref_luma,
            can_release_to_continuous: true,
        };
    }
    WebAutoExposureDecision {
        action: WebAutoExposureAction::ApplyManual,
        next_bounded_active: true,
        unclamped_metered_exposure_ns: input.metered_exposure_ns,
        unclamped_metered_iso: input.metered_iso,
        target_exposure_ns: clamped_ns,
        target_iso: clamped_iso,
        next_reference_converged_luma_y: next_ref_luma,
        can_release_to_continuous: false,
    }
}

fn step_bounded_mode(
    input: &WebAutoExposureInput,
    bounds: WebAeBounds,
    next_ref_luma: f64,
) -> WebAutoExposureDecision {
    let (est_ns, est_iso) = match input.measured_luma_y {
        Some(luma) => estimate_scene_metered_exposure_from_luma(input, luma, bounds),
        None => (input.metered_exposure_ns, input.metered_iso),
    };
    let (clamped_ns, clamped_iso) = clamp_web_exposure(est_ns, est_iso, bounds, input.limits);
    let can_release = clamped_ns == est_ns
        && clamped_iso == est_iso
        && evaluate_clamped_ae_release(est_ns, est_iso, input.limits, bounds);
    if can_release {
        return WebAutoExposureDecision {
            action: WebAutoExposureAction::ReleaseContinuous,
            next_bounded_active: false,
            unclamped_metered_exposure_ns: est_ns,
            unclamped_metered_iso: est_iso,
            target_exposure_ns: clamped_ns,
            target_iso: clamped_iso,
            next_reference_converged_luma_y: next_ref_luma,
            can_release_to_continuous: true,
        };
    }
    let should_apply = input.measured_luma_y.is_none()
        || exceeds_manual_deadband(
            input.applied_clamped_exposure_ns,
            input.applied_clamped_iso,
            clamped_ns,
            clamped_iso,
        );
    WebAutoExposureDecision {
        action: if should_apply {
            WebAutoExposureAction::ApplyManual
        } else {
            WebAutoExposureAction::NoChange
        },
        next_bounded_active: true,
        unclamped_metered_exposure_ns: est_ns,
        unclamped_metered_iso: est_iso,
        target_exposure_ns: if should_apply {
            clamped_ns
        } else {
            input.applied_clamped_exposure_ns
        },
        target_iso: if should_apply {
            clamped_iso
        } else {
            input.applied_clamped_iso
        },
        next_reference_converged_luma_y: next_ref_luma,
        can_release_to_continuous: false,
    }
}

pub(super) fn solve_web_bounded_auto_exposure_step_impl(
    input: WebAutoExposureInput,
) -> WebAutoExposureDecision {
    let safe_ref_luma = if input.reference_converged_luma_y.is_finite() {
        input
            .reference_converged_luma_y
            .clamp(min_ref_luma_y(), max_ref_luma_y())
    } else {
        default_ref_luma_y()
    };
    let noop = |next_ref: f64, can_release: bool| WebAutoExposureDecision {
        action: WebAutoExposureAction::NoChange,
        next_bounded_active: input.bounded_active,
        unclamped_metered_exposure_ns: input.metered_exposure_ns,
        unclamped_metered_iso: input.metered_iso,
        target_exposure_ns: input.applied_clamped_exposure_ns,
        target_iso: input.applied_clamped_iso,
        next_reference_converged_luma_y: next_ref,
        can_release_to_continuous: can_release,
    };

    if input.sensor_max_exposure_ns == 0 && input.sensor_max_iso == 0 {
        return noop(safe_ref_luma, !input.limits.is_active());
    }
    if let Some(luma) = input.measured_luma_y
        && (!luma.is_finite() || luma <= 0.0)
    {
        return noop(safe_ref_luma, false);
    }

    let next_ref_luma = match (input.bounded_active, input.measured_luma_y) {
        (false, Some(luma)) => (ref_luma_keep_weight() * safe_ref_luma
            + ref_luma_sample_weight() * luma)
            .clamp(min_ref_luma_y(), max_ref_luma_y()),
        _ => safe_ref_luma,
    };
    if !input.limits.is_active() {
        if input.bounded_active {
            return WebAutoExposureDecision {
                action: WebAutoExposureAction::ReleaseContinuous,
                next_bounded_active: false,
                unclamped_metered_exposure_ns: input.metered_exposure_ns,
                unclamped_metered_iso: input.metered_iso,
                target_exposure_ns: input.applied_clamped_exposure_ns,
                target_iso: input.applied_clamped_iso,
                next_reference_converged_luma_y: next_ref_luma,
                can_release_to_continuous: true,
            };
        }
        return noop(next_ref_luma, true);
    }

    let bounds = resolve_bounds(&input);
    if input.bounded_active {
        step_bounded_mode(&input, bounds, next_ref_luma)
    } else {
        step_unbounded_mode(&input, bounds, next_ref_luma)
    }
}
