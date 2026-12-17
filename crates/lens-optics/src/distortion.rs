//! Inscribed-rectangle Brown-Conrady radial distortion auto-crop solver matching WGSL
//! `apply_brown_conrady_distortion_with_crop_scale` (`color_science.tmpl.wgsl`) 0-ULP identically.

use crate::error::LensOpticsError;

const ASPECT_RATIO_MIN: f32 = 1.0e-4;
const DISTORTION_EPSILON: f32 = 1.0e-6;

#[inline]
fn brown_conrady_exceeds_unit(s: f32, k1: f32, k2: f32, r2_x: f32, r2_c: f32) -> bool {
    let s2 = s * s;
    let r2_a = s2 * r2_x;
    let r2_b = s2 * 0.25;
    let r2_d = s2 * r2_c;
    let ma = (s * (1.0 + k1 * r2_a + k2 * r2_a * r2_a)).abs();
    let mb = (s * (1.0 + k1 * r2_b + k2 * r2_b * r2_b)).abs();
    let md = (s * (1.0 + k1 * r2_d + k2 * r2_d * r2_d)).abs();
    let mut max_m = ma.max(mb).max(md);
    if k2.abs() > DISTORTION_EPSILON {
        let r2_ext = -k1 / (2.0 * k2);
        let r2_min = r2_a.min(r2_b);
        if r2_ext > r2_min && r2_ext < r2_d {
            let m_ext = (s * (1.0 + k1 * r2_ext + k2 * r2_ext * r2_ext)).abs();
            max_m = max_m.max(m_ext);
        }
    }
    max_m > 1.0
}

fn solve_brown_conrady_inscribed_scale(asp: f32, k1: f32, k2: f32) -> f32 {
    if k1.abs() < DISTORTION_EPSILON && k2.abs() < DISTORTION_EPSILON {
        return 1.0;
    }
    let r2_x = 0.25 * asp * asp;
    let r2_c = r2_x + 0.25;
    if !brown_conrady_exceeds_unit(1.0, k1, k2, r2_x, r2_c) {
        return 1.0;
    }
    let mut lo = 0.55_f32;
    let mut hi = 1.0_f32;
    for _ in 0..8 {
        let mid = f32::midpoint(lo, hi);
        if brown_conrady_exceeds_unit(mid, k1, k2, r2_x, r2_c) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    (lo * 0.9995).clamp(0.55, 1.0)
}

/// Checked variant of [`compute_brown_conrady_inscribed_scale`] that validates finite parameters
/// and a strictly positive `aspect_ratio` before solving for the inscribed zoom-in scale.
///
/// # Errors
///
/// Returns [`LensOpticsError::InvalidParameter`] when `aspect_ratio` is non-finite or `<= 0.0`,
/// or when either distortion coefficient (`k1`, `k2`) is non-finite.
pub fn try_compute_brown_conrady_inscribed_scale(
    aspect_ratio: f32,
    k1: f32,
    k2: f32,
) -> Result<f32, LensOpticsError> {
    if !aspect_ratio.is_finite() || aspect_ratio <= 0.0 {
        return Err(LensOpticsError::InvalidParameter(format!(
            "aspect_ratio {aspect_ratio} must be finite and strictly positive"
        )));
    }
    if !k1.is_finite() || !k2.is_finite() {
        return Err(LensOpticsError::InvalidParameter(format!(
            "Brown-Conrady coefficients (k1={k1}, k2={k2}) must be finite"
        )));
    }
    Ok(solve_brown_conrady_inscribed_scale(
        aspect_ratio.max(ASPECT_RATIO_MIN),
        k1,
        k2,
    ))
}

/// Solves for the largest uniform zoom-in scale `s in [0.55, 1.0]` such that every warped point on
/// the display frame boundary maps strictly inside `[0.0, 1.0]^2` under Brown-Conrady `(k1, k2)` in
/// aspect-metric space (`x = (u - 0.5) * aspect`, `y = v - 0.5`, `r^2 = x^2 + y^2`), matching the
/// GPU WGSL kernel 0-ULP identically.
#[must_use]
pub fn compute_brown_conrady_inscribed_scale(aspect_ratio: f32, k1: f32, k2: f32) -> f32 {
    if !k1.is_finite() || !k2.is_finite() || !aspect_ratio.is_finite() {
        return 1.0;
    }
    solve_brown_conrady_inscribed_scale(aspect_ratio.max(ASPECT_RATIO_MIN), k1, k2)
}

/// Checked variant of [`apply_brown_conrady_uv_inscribed`] that rejects non-finite UV coordinates,
/// non-positive/non-finite aspect ratios, non-finite distortion coefficients, or overflowed warps.
///
/// # Errors
///
/// Returns [`LensOpticsError::InvalidParameter`] when any input is non-finite, `aspect_ratio <= 0.0`,
/// or the warped coordinate overflows to a non-finite value.
pub fn try_apply_brown_conrady_uv_inscribed(
    uv: [f32; 2],
    aspect_ratio: f32,
    k1: f32,
    k2: f32,
    auto_crop: bool,
) -> Result<[f32; 2], LensOpticsError> {
    if !uv[0].is_finite() || !uv[1].is_finite() {
        return Err(LensOpticsError::InvalidParameter(format!(
            "UV coordinates ({}, {}) must be finite",
            uv[0], uv[1]
        )));
    }
    let solved_scale = try_compute_brown_conrady_inscribed_scale(aspect_ratio, k1, k2)?;
    if k1.abs() < DISTORTION_EPSILON && k2.abs() < DISTORTION_EPSILON {
        return Ok(uv);
    }
    let scale = if auto_crop { solved_scale } else { 1.0 };
    let scaled_uv = [0.5 + (uv[0] - 0.5) * scale, 0.5 + (uv[1] - 0.5) * scale];
    let asp = aspect_ratio.max(ASPECT_RATIO_MIN);
    let x = (scaled_uv[0] - 0.5) * asp;
    let y = scaled_uv[1] - 0.5;
    let r2 = x * x + y * y;
    let d_rad = 1.0 + k1 * r2 + k2 * r2 * r2;
    let u_dist = 0.5 + (x * d_rad) / asp;
    let v_dist = 0.5 + y * d_rad;
    if !u_dist.is_finite() || !v_dist.is_finite() {
        return Err(LensOpticsError::InvalidParameter(format!(
            "Brown-Conrady warp produced non-finite coordinate ({u_dist}, {v_dist})"
        )));
    }
    Ok([u_dist, v_dist])
}

/// Applies Brown-Conrady radial distortion (`r^2 = ((u - 0.5) * aspect)^2 + (v - 0.5)^2`) with
/// optional inscribed-rectangle auto-crop scaling.
#[must_use]
pub fn apply_brown_conrady_uv_inscribed(
    uv: [f32; 2],
    aspect_ratio: f32,
    k1: f32,
    k2: f32,
    auto_crop: bool,
) -> [f32; 2] {
    if !uv[0].is_finite()
        || !uv[1].is_finite()
        || !aspect_ratio.is_finite()
        || !k1.is_finite()
        || !k2.is_finite()
    {
        return [0.5, 0.5];
    }
    match try_apply_brown_conrady_uv_inscribed(
        uv,
        aspect_ratio.max(ASPECT_RATIO_MIN),
        k1,
        k2,
        auto_crop,
    ) {
        Ok(warped) => warped,
        Err(_err) => uv,
    }
}
