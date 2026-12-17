//! Multi-lens rear close-focus Schmitt handoff routing and infallible `f64` thin-lens `DoF` solver.
//!
//! NOTE: Never declare module-level `const` items inside `src/api/**`.

use super::{
    CameraLensRoutingCandidate, CloseFocusHandoffRequest, CloseFocusHandoffResult,
    ThinLensDofResult,
};
use crate::capture::focus_zone::{
    COC_DIAGONAL_DIVISOR, DEFAULT_APERTURE_F_NUMBER, DEFAULT_CIRCLE_OF_CONFUSION_MM,
    FULL_FRAME_SENSOR_HEIGHT_MM, FULL_FRAME_SENSOR_WIDTH_MM, INFINITY_FOCUS_THRESHOLD_M,
    MAX_MANUAL_FOCUS_DISTANCE_M, MIN_DOF_NEAR_DISTANCE_M, MIN_MANUAL_FOCUS_DISTANCE_M,
    MM_PER_METER,
};

const fn nominal_main_equiv_mm() -> f64 {
    24.0
}
const fn default_focal_mm() -> f64 {
    35.0
}
const fn macro_enter_distance_m() -> f64 {
    0.17
}
const fn macro_exit_distance_m() -> f64 {
    0.38
}
const fn macro_min_ultrawide_diopters() -> f64 {
    5.0
}
const fn macro_ultrawide_max_equiv_ratio() -> f64 {
    0.85
}
const fn tele_close_focus_max_diopters() -> f64 {
    4.0
}
const fn tele_close_focus_min_target_diopter_ratio() -> f64 {
    2.0
}
const fn tele_close_focus_near_limit_ratio() -> f64 {
    0.92
}
const fn tele_close_focus_exit_scale() -> f64 {
    1.35
}
const fn tele_close_focus_exit_margin_m() -> f64 {
    0.25
}
const fn close_focus_max_crop_factor() -> f64 {
    5.0
}
const fn min_valid_focal_mm() -> f64 {
    0.5
}
const fn min_valid_aperture() -> f64 {
    0.5
}
const fn min_valid_coc_mm() -> f64 {
    0.0005
}
const fn dof_asymptote_epsilon_mm() -> f64 {
    0.001
}

fn finite_pos(opt: Option<f64>) -> Option<f64> {
    opt.filter(|v| v.is_finite() && *v > 0.0)
}

fn evaluate_handoff_schmitt(
    is_tele_close_focus: bool,
    min_trigger_diopters: Option<f64>,
    exit_distance_m: f64,
    focus_distance_m: Option<f64>,
    sensor_diopters: Option<f64>,
) -> (bool, bool) {
    let should_enter = match focus_distance_m {
        Some(dist) if dist.is_finite() && dist > 0.0 => {
            if is_tele_close_focus {
                min_trigger_diopters.is_some_and(|min_d| {
                    sensor_diopters.is_some_and(|sd| sd.is_finite() && sd > 0.0 && sd >= min_d)
                })
            } else {
                dist <= macro_enter_distance_m()
            }
        }
        _ => false,
    };
    let should_exit = focus_distance_m.is_some_and(|dist| {
        dist > 0.0 && (dist.is_infinite() || (dist.is_finite() && dist >= exit_distance_m))
    });
    (should_enter, should_exit)
}

fn resolve_main_to_macro_ultrawide(
    request: &CloseFocusHandoffRequest,
    native_stops: &[&CameraLensRoutingCandidate],
    resolved_default: &CameraLensRoutingCandidate,
) -> Option<CloseFocusHandoffResult> {
    let widest = native_stops[0];
    if widest.camera_id == resolved_default.camera_id
        || widest.equivalent_focal_mm
            > resolved_default.equivalent_focal_mm * macro_ultrawide_max_equiv_ratio()
    {
        return None;
    }
    let widest_min_d = finite_pos(widest.min_focus_distance_diopters)?;
    let main_min_d = finite_pos(resolved_default.min_focus_distance_diopters).unwrap_or(0.0);
    if widest_min_d < macro_min_ultrawide_diopters() || widest_min_d <= main_min_d {
        return None;
    }
    let desired_focal = finite_pos(request.framed_focal_mm_override)
        .unwrap_or(resolved_default.equivalent_focal_mm)
        .max(widest.equivalent_focal_mm);
    let crop = desired_focal / widest.equivalent_focal_mm;
    if crop > close_focus_max_crop_factor() {
        return None;
    }
    let exit_m = macro_exit_distance_m();
    let (should_enter, should_exit) = evaluate_handoff_schmitt(
        false,
        None,
        exit_m,
        request.focus_distance_m,
        request.sensor_diopters,
    );
    Some(CloseFocusHandoffResult {
        target_camera_id: widest.camera_id.clone(),
        target_equivalent_focal_mm: widest.equivalent_focal_mm,
        crop_factor: crop,
        exit_distance_m: exit_m,
        is_tele_close_focus: false,
        min_trigger_diopters: None,
        should_enter,
        should_exit,
    })
}

fn resolve_tele_to_wider_af(
    request: &CloseFocusHandoffRequest,
    native_stops: &[&CameraLensRoutingCandidate],
    resolved_default: &CameraLensRoutingCandidate,
) -> Option<CloseFocusHandoffResult> {
    let source_stop = native_stops
        .iter()
        .copied()
        .find(|c| c.camera_id == request.source_camera_id)?;
    if source_stop.equivalent_focal_mm <= resolved_default.equivalent_focal_mm {
        return None;
    }
    let source_min_d = finite_pos(source_stop.min_focus_distance_diopters)?;
    if source_min_d > tele_close_focus_max_diopters() {
        return None;
    }
    let desired_focal = finite_pos(request.framed_focal_mm_override)
        .unwrap_or(source_stop.equivalent_focal_mm)
        .max(source_stop.equivalent_focal_mm);
    let min_target_d = macro_min_ultrawide_diopters()
        .max(source_min_d * tele_close_focus_min_target_diopter_ratio());
    for cand in native_stops.iter().copied().rev() {
        if cand.camera_id == request.source_camera_id
            || cand.equivalent_focal_mm >= source_stop.equivalent_focal_mm
        {
            continue;
        }
        let Some(cand_min_d) = finite_pos(cand.min_focus_distance_diopters) else {
            continue;
        };
        if cand_min_d < min_target_d {
            continue;
        }
        let crop = desired_focal / cand.equivalent_focal_mm;
        if (1.0..=close_focus_max_crop_factor()).contains(&crop) {
            let source_min_dist_m = 1.0 / source_min_d;
            let exit_m = (tele_close_focus_exit_scale() / source_min_d)
                .max(source_min_dist_m + tele_close_focus_exit_margin_m());
            let min_trigger_d = Some(source_min_d * tele_close_focus_near_limit_ratio());
            let (should_enter, should_exit) = evaluate_handoff_schmitt(
                true,
                min_trigger_d,
                exit_m,
                request.focus_distance_m,
                request.sensor_diopters,
            );
            return Some(CloseFocusHandoffResult {
                target_camera_id: cand.camera_id.clone(),
                target_equivalent_focal_mm: cand.equivalent_focal_mm,
                crop_factor: crop,
                exit_distance_m: exit_m,
                is_tele_close_focus: true,
                min_trigger_diopters: min_trigger_d,
                should_enter,
                should_exit,
            });
        }
    }
    None
}

pub(super) fn resolve_close_focus_handoff_impl(
    request: &CloseFocusHandoffRequest,
) -> Option<CloseFocusHandoffResult> {
    if !request.is_rear_camera || request.source_camera_id.is_empty() {
        return None;
    }
    let mut native_stops: Vec<&CameraLensRoutingCandidate> = request
        .candidates
        .iter()
        .filter(|c| {
            !c.camera_id.is_empty()
                && c.equivalent_focal_mm.is_finite()
                && c.equivalent_focal_mm > 0.0
        })
        .collect();
    if native_stops.len() < 2 {
        return None;
    }
    native_stops.sort_by(|a, b| a.equivalent_focal_mm.total_cmp(&b.equivalent_focal_mm));

    let resolved_default = request
        .default_main_camera_id
        .as_deref()
        .and_then(|id| native_stops.iter().copied().find(|c| c.camera_id == id))
        .unwrap_or_else(|| {
            let mut best = native_stops[0];
            let mut best_dist = (best.equivalent_focal_mm - nominal_main_equiv_mm()).abs();
            for cand in native_stops.iter().copied().skip(1) {
                let dist = (cand.equivalent_focal_mm - nominal_main_equiv_mm()).abs();
                if dist < best_dist {
                    best = cand;
                    best_dist = dist;
                }
            }
            best
        });

    if request.source_camera_id == resolved_default.camera_id {
        resolve_main_to_macro_ultrawide(request, &native_stops, resolved_default)
    } else {
        resolve_tele_to_wider_af(request, &native_stops, resolved_default)
    }
}

pub(super) fn compute_thin_lens_dof_impl(
    focal_length_mm: f64,
    aperture_f_number: f64,
    focus_distance_m: f64,
    sensor_width_mm: f64,
    sensor_height_mm: f64,
) -> ThinLensDofResult {
    let safe_focal_mm = if focal_length_mm.is_finite() && focal_length_mm > min_valid_focal_mm() {
        focal_length_mm
    } else {
        default_focal_mm()
    };
    let safe_aperture = if aperture_f_number.is_finite() && aperture_f_number > min_valid_aperture()
    {
        aperture_f_number
    } else {
        f64::from(DEFAULT_APERTURE_F_NUMBER)
    };
    let diag_mm = if sensor_width_mm.is_finite()
        && sensor_width_mm > 0.0
        && sensor_height_mm.is_finite()
        && sensor_height_mm > 0.0
    {
        sensor_width_mm.hypot(sensor_height_mm)
    } else {
        f64::from(FULL_FRAME_SENSOR_WIDTH_MM).hypot(f64::from(FULL_FRAME_SENSOR_HEIGHT_MM))
    };
    let raw_coc = diag_mm / f64::from(COC_DIAGONAL_DIVISOR);
    let safe_coc_mm = if raw_coc.is_finite() && raw_coc > min_valid_coc_mm() {
        raw_coc
    } else {
        f64::from(DEFAULT_CIRCLE_OF_CONFUSION_MM)
    };

    let mm_per_m = f64::from(MM_PER_METER);
    let min_near_m = f64::from(MIN_DOF_NEAR_DISTANCE_M);
    let h0_mm = (safe_focal_mm * safe_focal_mm) / (safe_aperture * safe_coc_mm);
    let hyperfocal_mm = h0_mm + safe_focal_mm;
    let hyperfocal_m = hyperfocal_mm / mm_per_m;

    let is_optical_infinity = !focus_distance_m.is_finite()
        || (focus_distance_m >= f64::from(INFINITY_FOCUS_THRESHOLD_M)
            && focus_distance_m <= f64::from(MAX_MANUAL_FOCUS_DISTANCE_M) + 1e-3);
    if is_optical_infinity {
        return ThinLensDofResult {
            near_limit_m: hyperfocal_m.max(min_near_m),
            far_limit_m: f64::INFINITY,
            hyperfocal_distance_m: hyperfocal_m,
            circle_of_confusion_mm: safe_coc_mm,
            is_far_infinite: true,
        };
    }

    let safe_focus_m = focus_distance_m.max(f64::from(MIN_MANUAL_FOCUS_DISTANCE_M));
    let focus_mm = safe_focus_m * mm_per_m;
    let s_minus_f = focus_mm - safe_focal_mm;
    let near_denom = h0_mm + s_minus_f.max(0.0);
    let near_m = ((h0_mm * focus_mm) / near_denom / mm_per_m).clamp(min_near_m, safe_focus_m);

    let (far_m, is_far_infinite) = if focus_mm >= hyperfocal_mm {
        (f64::INFINITY, true)
    } else {
        let denom = h0_mm - s_minus_f;
        if denom <= dof_asymptote_epsilon_mm() {
            (f64::INFINITY, true)
        } else {
            ((h0_mm * focus_mm) / denom / mm_per_m, false)
        }
    };

    ThinLensDofResult {
        near_limit_m: near_m,
        far_limit_m: far_m,
        hyperfocal_distance_m: hyperfocal_m,
        circle_of_confusion_mm: safe_coc_mm,
        is_far_infinite,
    }
}
