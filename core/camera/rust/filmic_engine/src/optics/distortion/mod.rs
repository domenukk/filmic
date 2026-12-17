//! Non-linear Brown-Conrady lens distortion, anamorphic desqueeze mapping, and framing mask geometry.

pub use lens_optics::compute_brown_conrady_inscribed_scale;

use super::types::{AnamorphicDesqueeze, FramingAspectRatio, FramingMaskOpacity};

/// Minimum aspect ratio divisor to prevent division by zero in coordinate normalization.
const MIN_ASPECT_RATIO_DIVISOR: f32 = 1e-4;

/// Half-extent coordinate offset (0.5) to center UV coordinates around optical center `(0.5, 0.5)`.
const UV_OPTICAL_CENTER: f32 = 0.5;

/// Computes the aspect-corrected half-diagonal-normalized squared radius
/// `r^2 = (((u - 0.5) * aspect)^2 + (v - 0.5)^2) / (0.25 * (aspect^2 + 1.0))`
/// (`0.0` at optical center `(0.5, 0.5)`, `1.0` at all 4 image corners across any aspect ratio).
#[inline]
#[must_use]
pub fn aspect_normalized_half_diag_r2(uv: [f32; 2], aspect_ratio: f32) -> f32 {
    if !uv[0].is_finite() || !uv[1].is_finite() || !aspect_ratio.is_finite() {
        return 0.0;
    }
    let asp = aspect_ratio.max(MIN_ASPECT_RATIO_DIVISOR);
    let dx = (uv[0] - UV_OPTICAL_CENTER) * asp;
    let dy = uv[1] - UV_OPTICAL_CENTER;
    (dx * dx + dy * dy) / (0.25 * (asp * asp + 1.0))
}

/// Computes the aspect-corrected half-diagonal-normalized radius `r` (`0.0` at center, `1.0` at corners).
#[inline]
#[must_use]
pub fn aspect_normalized_half_diag_radius(uv: [f32; 2], aspect_ratio: f32) -> f32 {
    aspect_normalized_half_diag_r2(uv, aspect_ratio).sqrt()
}

/// Aspect ratios at or above `2.0` (`2.35:1`, `2.39:1`, `65:24`, `2.76:1`) are scope formats that
/// remain horizontal bands even on portrait frames, matching the viewfinder and photo finishing.
const SCOPE_FORMAT_MIN_RATIO_F32: f32 = 2.0;

/// Applies the Brown-Conrady non-linear radial lens distortion model (`k1`, `k2`) with aspect-ratio
/// correction, delegated to [`lens_optics::apply_brown_conrady_uv_inscribed`].
#[inline]
#[must_use]
pub fn apply_brown_conrady_uv(uv: [f32; 2], aspect_ratio: f32, k1: f32, k2: f32) -> [f32; 2] {
    lens_optics::apply_brown_conrady_uv_inscribed(uv, aspect_ratio, k1, k2, false)
}

/// Evaluates [`apply_brown_conrady_uv`] with optional automatic inscribed-rectangle scaling
/// delegated to [`lens_optics::apply_brown_conrady_uv_inscribed`].
#[inline]
#[must_use]
pub fn apply_brown_conrady_uv_auto_crop(
    uv: [f32; 2],
    aspect_ratio: f32,
    k1: f32,
    k2: f32,
    auto_crop: bool,
) -> [f32; 2] {
    lens_optics::apply_brown_conrady_uv_inscribed(uv, aspect_ratio, k1, k2, auto_crop)
}

/// Applies horizontal anamorphic desqueeze coordinate scaling.
///
/// Expands horizontal coordinates around the optical center by factor `S_x >= 1.0`.
#[inline]
#[must_use]
pub fn apply_anamorphic_desqueeze_uv(uv: [f32; 2], desqueeze: AnamorphicDesqueeze) -> [f32; 2] {
    let factor = desqueeze.factor();
    if !factor.is_finite() || factor <= 0.0 || !uv[0].is_finite() || !uv[1].is_finite() {
        return uv;
    }
    let u_desqueezed = UV_OPTICAL_CENTER + (uv[0] - UV_OPTICAL_CENTER) / factor;
    [
        if u_desqueezed.is_finite() {
            u_desqueezed
        } else {
            uv[0]
        },
        uv[1],
    ]
}

/// Calculates the normalized bounding box `([x_min, x_max], [y_min, y_max])` in `[0.0, 1.0]` for a target framing aspect ratio.
#[must_use]
pub fn calculate_framing_bounds(
    image_aspect: f32,
    framing: FramingAspectRatio,
) -> ([f32; 2], [f32; 2]) {
    let raw_target = framing.target_aspect_f32();
    if framing == FramingAspectRatio::OpenGate || raw_target <= 0.0 {
        return ([0.0, 1.0], [0.0, 1.0]);
    }

    let current_aspect = image_aspect.max(MIN_ASPECT_RATIO_DIVISOR);
    let long_short = if raw_target < 1.0 {
        1.0 / raw_target
    } else {
        raw_target
    };
    let target_aspect = if current_aspect >= 1.0 || long_short >= SCOPE_FORMAT_MIN_RATIO_F32 {
        long_short
    } else {
        1.0 / long_short
    };

    if target_aspect > current_aspect {
        // Target is wider than sensor: Letterbox (top & bottom black bars)
        let visible_height = (current_aspect / target_aspect).clamp(0.0, 1.0);
        let half_h = visible_height * 0.5;
        let y_min = UV_OPTICAL_CENTER - half_h;
        let y_max = UV_OPTICAL_CENTER + half_h;
        ([0.0, 1.0], [y_min, y_max])
    } else if target_aspect < current_aspect {
        // Target is taller/narrower than sensor: Pillarbox (left & right black bars)
        let visible_width = (target_aspect / current_aspect).clamp(0.0, 1.0);
        let half_w = visible_width * 0.5;
        let x_min = UV_OPTICAL_CENTER - half_w;
        let x_max = UV_OPTICAL_CENTER + half_w;
        ([x_min, x_max], [0.0, 1.0])
    } else {
        ([0.0, 1.0], [0.0, 1.0])
    }
}

/// Evaluates the framing mask transmission multiplier `[0.0, 1.0]` at coordinate `uv`.
///
/// Returns `1.0` if `uv` falls within the active framing window, or `1.0 - alpha` if masked.
#[inline]
#[must_use]
pub fn evaluate_framing_mask_cpu(
    uv: [f32; 2],
    image_aspect: f32,
    framing: FramingAspectRatio,
    opacity: FramingMaskOpacity,
) -> f32 {
    if framing == FramingAspectRatio::OpenGate || opacity == FramingMaskOpacity::LinesOnly {
        return 1.0;
    }

    let (x_bounds, y_bounds) = calculate_framing_bounds(image_aspect, framing);

    if uv[0] >= x_bounds[0] && uv[0] <= x_bounds[1] && uv[1] >= y_bounds[0] && uv[1] <= y_bounds[1]
    {
        1.0
    } else {
        (1.0 - opacity.alpha()).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests;
