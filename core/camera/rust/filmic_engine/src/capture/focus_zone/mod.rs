//! Thin-lens depth-of-field and hyperfocal distance calculations.
//!
//! Evaluates physical optical zones given the real focal length, f-number aperture,
//! physical sensor dimensions (or explicit circle of confusion), and target focus distance.

use serde::{Deserialize, Serialize};

use super::error::{CaptureError, CaptureErrorKind};

/// Default f-number aperture for depth-of-field calculation when unspecified.
pub const DEFAULT_APERTURE_F_NUMBER: f32 = 2.0;
/// Full-frame 35 mm reference sensor width in millimetres.
pub const FULL_FRAME_SENSOR_WIDTH_MM: f32 = 36.0;
/// Full-frame 35 mm reference sensor height in millimetres.
pub const FULL_FRAME_SENSOR_HEIGHT_MM: f32 = 24.0;
/// Full-frame 35 mm reference sensor diagonal in millimetres (`sqrt(36^2 + 24^2)`).
pub const FULL_FRAME_SENSOR_DIAGONAL_MM: f32 = 43.266_617;
/// Standard Zeiss / Oskar Barnack Circle-of-Confusion divisor (`c = d / 1500`).
pub const COC_DIAGONAL_DIVISOR: f32 = 1500.0;
/// Default circle of confusion in millimetres for 35 mm full-frame equivalent sensors.
pub const DEFAULT_CIRCLE_OF_CONFUSION_MM: f32 = 0.029;
/// Minimum supported focus distance in metres (10 cm macro threshold).
pub const MIN_MANUAL_FOCUS_DISTANCE_M: f32 = 0.10;
/// Maximum supported focus distance in metres before infinity clamping.
pub const MAX_MANUAL_FOCUS_DISTANCE_M: f32 = 100.0;
/// Focus-distance threshold in metres at or above which focus is treated as optical infinity (`∞`, `0.0 D`).
pub const INFINITY_FOCUS_THRESHOLD_M: f32 = 99.5;
/// Conversion factor from metres to millimetres.
pub const MM_PER_METER: f32 = 1000.0;
/// Minimum practical near distance limit in metres.
pub const MIN_DOF_NEAR_DISTANCE_M: f32 = 0.01;
/// Summary label delta threshold below which two decimal places are formatted.
const SUMMARY_FINE_PRECISION_DELTA_M: f32 = 0.15;
/// Denominator threshold for asymptotic infinity divergence.
const ASYMPTOTE_EPSILON_MM: f64 = 0.001;

/// Thin-lens depth-of-field and hyperfocal zone metrics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DepthOfFieldZone {
    /// Nearest point in metres that remains acceptably sharp.
    pub near_limit_m: f32,
    /// Farthest point in metres that remains acceptably sharp (`f32::INFINITY` at/past hyperfocal).
    pub far_limit_m: f32,
    /// Hyperfocal distance in metres (`H = f² / (N · c) + f`).
    pub hyperfocal_distance_m: f32,
}

impl DepthOfFieldZone {
    /// Compact summary string for viewfinder HUD badges (e.g., `"DoF 1.14–1.27 m"` or `"DoF 10.6 m–∞"`).
    #[must_use]
    pub fn summary_label(&self) -> String {
        if self.far_limit_m.is_infinite() {
            format!("DoF {:.1} m–∞", self.near_limit_m)
        } else {
            let delta = (self.far_limit_m - self.near_limit_m).abs();
            if delta < SUMMARY_FINE_PRECISION_DELTA_M {
                format!("DoF {:.2}–{:.2} m", self.near_limit_m, self.far_limit_m)
            } else {
                format!("DoF {:.1}–{:.1} m", self.near_limit_m, self.far_limit_m)
            }
        }
    }
}

/// Computes thin-lens depth of field and hyperfocal distance for a physical sensor format.
///
/// Derives the physical sensor diagonal `d = sqrt(w² + h²)` and standard Circle of Confusion
/// `c = d / 1500.0` (falling back to full-frame `43.2666 / 1500.0` only when `sensor_width_mm`
/// or `sensor_height_mm` is non-positive or non-finite).
///
/// # Optics Equations
/// - `c = sqrt(sensor_width_mm² + sensor_height_mm²) / 1500`
/// - `H0 = f² / (N · c)`
/// - Hyperfocal distance: `H = H0 + f`
/// - Near limit: `Dn = H0 · s / (H0 + (s - f))`
/// - Far limit: `Df = H0 · s / (H0 - (s - f))` when `s < H`, and infinity when `s >= H`
///
/// # Errors
/// Returns [`CaptureErrorKind::InvalidInput`] if `focal_length_mm`, `aperture_f_number`, or
/// `focus_distance_m` is non-finite, zero, or negative.
// SAFETY-OF-CAST: Positive optical distances in metres fit within finite f32.
#[expect(
    clippy::cast_possible_truncation,
    reason = "validated positive optical distances in metres fit cleanly in f32"
)]
pub fn calculate_depth_of_field_zone_for_sensor(
    focus_distance_m: f32,
    aperture_f_number: f32,
    focal_length_mm: f32,
    sensor_width_mm: f32,
    sensor_height_mm: f32,
) -> Result<DepthOfFieldZone, CaptureError> {
    let coc_mm = resolve_physical_coc_mm(sensor_width_mm, sensor_height_mm);
    validate_optical_inputs(focal_length_mm, aperture_f_number, focus_distance_m, coc_mm)?;

    let focal_f64 = f64::from(focal_length_mm);
    let aperture_f64 = f64::from(aperture_f_number);
    let coc_f64 = f64::from(coc_mm);
    let mm_per_m = f64::from(MM_PER_METER);

    let h0_mm = (focal_f64 * focal_f64) / (aperture_f64 * coc_f64);
    let hyperfocal_mm = h0_mm + focal_f64;
    let hyperfocal_m = (hyperfocal_mm / mm_per_m) as f32;

    let is_optical_infinity = !focus_distance_m.is_finite()
        || (INFINITY_FOCUS_THRESHOLD_M..=MAX_MANUAL_FOCUS_DISTANCE_M).contains(&focus_distance_m);
    if is_optical_infinity {
        return Ok(DepthOfFieldZone {
            near_limit_m: hyperfocal_m.max(MIN_DOF_NEAR_DISTANCE_M),
            far_limit_m: f32::INFINITY,
            hyperfocal_distance_m: hyperfocal_m,
        });
    }

    let safe_focus_m = focus_distance_m.max(MIN_MANUAL_FOCUS_DISTANCE_M);
    let focus_mm = f64::from(safe_focus_m) * mm_per_m;

    let s_minus_f = focus_mm - focal_f64;
    let near_denom = h0_mm + s_minus_f.max(0.0);
    let near_mm = (h0_mm * focus_mm) / near_denom;
    let near_m = ((near_mm / mm_per_m) as f32).clamp(MIN_DOF_NEAR_DISTANCE_M, safe_focus_m);

    let far_m = if focus_mm >= hyperfocal_mm {
        f32::INFINITY
    } else {
        let far_denom = h0_mm - s_minus_f;
        if far_denom <= ASYMPTOTE_EPSILON_MM {
            f32::INFINITY
        } else {
            ((h0_mm * focus_mm) / far_denom / mm_per_m) as f32
        }
    };

    Ok(DepthOfFieldZone {
        near_limit_m: near_m,
        far_limit_m: far_m,
        hyperfocal_distance_m: hyperfocal_m,
    })
}

/// Computes thin-lens depth of field and hyperfocal distance for an explicit
/// `circle_of_confusion_mm` by delegating to [`calculate_depth_of_field_zone_for_sensor`].
///
/// # Errors
/// Returns [`CaptureErrorKind::InvalidInput`] if any optical parameter is non-finite,
/// zero, or negative.
// SAFETY-OF-CAST: Scaled 3:2 equivalent sensor dimensions fit within finite f32.
#[expect(
    clippy::cast_possible_truncation,
    reason = "positive CoC-scaled equivalent sensor dimensions fit within finite f32"
)]
pub fn calculate_depth_of_field_zone(
    focal_length_mm: f32,
    aperture_f_number: f32,
    focus_distance_m: f32,
    circle_of_confusion_mm: f32,
) -> Result<DepthOfFieldZone, CaptureError> {
    validate_optical_inputs(
        focal_length_mm,
        aperture_f_number,
        focus_distance_m,
        circle_of_confusion_mm,
    )?;
    let full_frame_diag =
        f64::from(FULL_FRAME_SENSOR_WIDTH_MM).hypot(f64::from(FULL_FRAME_SENSOR_HEIGHT_MM));
    let target_diag = f64::from(circle_of_confusion_mm) * f64::from(COC_DIAGONAL_DIVISOR);
    let scale = target_diag / full_frame_diag;
    let equiv_width_mm = (f64::from(FULL_FRAME_SENSOR_WIDTH_MM) * scale) as f32;
    let equiv_height_mm = (f64::from(FULL_FRAME_SENSOR_HEIGHT_MM) * scale) as f32;
    calculate_depth_of_field_zone_for_sensor(
        focus_distance_m,
        aperture_f_number,
        focal_length_mm,
        equiv_width_mm,
        equiv_height_mm,
    )
}

#[must_use]
// SAFETY-OF-CAST: Sensor diagonals divided by 1500 fit cleanly in positive f32.
#[expect(
    clippy::cast_possible_truncation,
    reason = "physical sensor CoC in millimetres fits cleanly in positive f32"
)]
fn resolve_physical_coc_mm(sensor_width_mm: f32, sensor_height_mm: f32) -> f32 {
    let diag_mm = if sensor_width_mm.is_finite()
        && sensor_width_mm > 0.0
        && sensor_height_mm.is_finite()
        && sensor_height_mm > 0.0
    {
        let w = f64::from(sensor_width_mm);
        let h = f64::from(sensor_height_mm);
        (w * w + h * h).sqrt()
    } else {
        f64::from(FULL_FRAME_SENSOR_DIAGONAL_MM)
    };
    (diag_mm / f64::from(COC_DIAGONAL_DIVISOR)) as f32
}

fn validate_optical_inputs(
    focal_length_mm: f32,
    aperture_f_number: f32,
    focus_distance_m: f32,
    circle_of_confusion_mm: f32,
) -> Result<(), CaptureError> {
    let positive_finite = |v: f32| v.is_finite() && v > 0.0;
    let valid_focus = !focus_distance_m.is_nan() && focus_distance_m > 0.0;
    if positive_finite(focal_length_mm)
        && positive_finite(aperture_f_number)
        && valid_focus
        && positive_finite(circle_of_confusion_mm)
    {
        return Ok(());
    }
    Err(CaptureError::new(
        CaptureErrorKind::InvalidInput,
        format!(
            "invalid optical parameters: focal={focal_length_mm}mm, f/{aperture_f_number}, focus={focus_distance_m}m, coc={circle_of_confusion_mm}mm"
        ),
    ))
}

#[cfg(test)]
mod tests;
