//! Strongly-typed extensions on [`super::FilmRecipe`] for stock intensity blending, 3-way
//! `OKab` color balance wheels, targeted `OKLCH` color editor slices, and
//! non-destructive pre-grade object/spot removal strokes.

use serde::{Deserialize, Serialize};

/// Default built-in stock and LUT blend intensity (`1.0` = `100%`).
pub const DEFAULT_STOCK_INTENSITY: f32 = 1.0;
/// Minimum stock blend intensity (`0.0` = neutral `Standard`).
pub const MIN_STOCK_INTENSITY: f32 = 0.0;
/// Maximum stock blend intensity (`1.0` = full stock character).
pub const MAX_STOCK_INTENSITY: f32 = 1.0;
/// Threshold below `1.0` treated as full unblended `100%` stock strength.
pub const STOCK_INTENSITY_IDENTITY_EPSILON: f32 = 5.0e-4;
/// Threshold at or below which stock strength collapses to neutral `Standard`.
pub const STOCK_INTENSITY_ZERO_EPSILON: f32 = 5.0e-4;

/// Maximum number of targeted `OKLCH` color slices carried on a single [`super::FilmRecipe`].
pub const MAX_TARGETED_COLOR_SLICES: usize = 6;
/// Default angular half-width (`degrees`) for a newly picked [`TargetedColorSlice`].
pub const DEFAULT_SLICE_SMOOTHNESS_DEG: f32 = 28.0;
/// Minimum angular half-width (`degrees`) for [`TargetedColorSlice::smoothness_deg`].
pub const MIN_SLICE_SMOOTHNESS_DEG: f32 = 6.0;
/// Maximum angular half-width (`degrees`) for [`TargetedColorSlice::smoothness_deg`].
pub const MAX_SLICE_SMOOTHNESS_DEG: f32 = 90.0;
/// Maximum magnitude (`degrees`) of [`TargetedColorSlice::hue_shift_deg`].
pub const MAX_SLICE_HUE_SHIFT_DEG: f32 = 60.0;
/// Default `OKLCH` chroma anchor when constructing a standalone [`TargetedColorSlice`].
pub const DEFAULT_SLICE_TARGET_CHROMA: f32 = 0.12;
/// Maximum clamped `OKLCH` chroma anchor for [`TargetedColorSlice::target_chroma`].
pub const MAX_SLICE_TARGET_CHROMA: f32 = 0.50;
/// Default `OKLCH` lightness anchor when constructing a standalone [`TargetedColorSlice`].
pub const DEFAULT_SLICE_TARGET_LIGHTNESS: f32 = 0.55;

/// Maximum absolute `OKLab` lightness lift/drop for 3-way color balance luma bars.
pub const MAX_THREE_WAY_LUMA_OFFSET: f32 = 0.35;

/// Maximum number of non-destructive spot/object removal strokes stored per [`super::FilmRecipe`].
pub const MAX_SPOT_HEAL_STROKES: usize = 48;
/// Minimum normalized capsule brush radius (fraction of `min(width, height)`).
pub const MIN_SPOT_HEAL_RADIUS: f32 = 0.002;
/// Maximum normalized capsule brush radius (fraction of `min(width, height)`).
pub const MAX_SPOT_HEAL_RADIUS: f32 = 0.25;
/// Default normalized capsule brush radius for newly painted spots.
pub const DEFAULT_SPOT_HEAL_RADIUS: f32 = 0.032;
/// Default smoothstep edge feather fraction (`[0.0, 1.0]`).
pub const DEFAULT_SPOT_HEAL_FEATHER: f32 = 0.35;
/// Default spot heal stroke opacity (`1.0` = full replacement).
pub const DEFAULT_SPOT_HEAL_OPACITY: f32 = 1.0;
/// Maximum normalized source patch displacement in either axis (`[-1.0, 1.0]`).
pub const MAX_SPOT_HEAL_SOURCE_OFFSET: f32 = 1.0;

const FULL_CIRCLE_DEG: f32 = 360.0;
const ACTIVITY_EPSILON: f32 = 1.0e-4;
const MIN_UNIT: f32 = 0.0;
const MAX_UNIT: f32 = 1.0;
const MIN_SIGNED_UNIT: f32 = -1.0;
const MAX_SIGNED_UNIT: f32 = 1.0;

/// Serde default helper returning [`DEFAULT_STOCK_INTENSITY`] (`1.0`).
#[must_use]
pub const fn default_stock_intensity() -> f32 {
    DEFAULT_STOCK_INTENSITY
}

const fn default_slice_target_chroma() -> f32 {
    DEFAULT_SLICE_TARGET_CHROMA
}

const fn default_slice_target_lightness() -> f32 {
    DEFAULT_SLICE_TARGET_LIGHTNESS
}

const fn default_slice_smoothness_deg() -> f32 {
    DEFAULT_SLICE_SMOOTHNESS_DEG
}

const fn default_spot_heal_radius() -> f32 {
    DEFAULT_SPOT_HEAL_RADIUS
}

const fn default_spot_heal_feather() -> f32 {
    DEFAULT_SPOT_HEAL_FEATHER
}

const fn default_spot_heal_opacity() -> f32 {
    DEFAULT_SPOT_HEAL_OPACITY
}

#[inline]
fn clamp_finite(value: &mut f32, min: f32, max: f32, fallback: f32) {
    if value.is_finite() {
        *value = crate::constants::clamp_ordered_f32(*value, min, max);
    } else {
        *value = fallback;
    }
}

#[inline]
fn wrap_hue_deg(value: &mut f32) {
    if value.is_finite() {
        *value = value.rem_euclid(FULL_CIRCLE_DEG);
    } else {
        *value = 0.0;
    }
}

/// 3-way `OKab` Color Balance Wheel extension fields complementing [`super::FilmRecipe`]'s
/// canonical `split_shadow_{hue,saturation}` and `split_highlight_{hue,saturation}` fields
/// without duplicating any recipe keys.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct ColorBalanceThreeWay {
    /// Shadow `OKLab` lightness lift/drop (`[-0.35, +0.35]`).
    #[serde(default)]
    pub shadow_luma: f32,
    /// Midtone color wheel hue angle in degrees (`[0.0, 360.0)`).
    #[serde(default)]
    pub midtone_hue_deg: f32,
    /// Midtone color wheel saturation radius (`[0.0, 1.0]`).
    #[serde(default)]
    pub midtone_saturation: f32,
    /// Midtone `OKLab` lightness lift/drop (`[-0.35, +0.35]`).
    #[serde(default)]
    pub midtone_luma: f32,
    /// Highlight `OKLab` lightness lift/drop (`[-0.35, +0.35]`).
    #[serde(default)]
    pub highlight_luma: f32,
}

impl ColorBalanceThreeWay {
    /// Returns `true` when any midtone wheel or shadow/midtone/highlight luma bar is non-zero.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.shadow_luma.abs() > ACTIVITY_EPSILON
            || self.midtone_saturation > ACTIVITY_EPSILON
            || self.midtone_luma.abs() > ACTIVITY_EPSILON
            || self.highlight_luma.abs() > ACTIVITY_EPSILON
    }

    /// Clamps all fields to finite physical grading bounds.
    pub fn sanitize(&mut self) {
        clamp_finite(
            &mut self.shadow_luma,
            -MAX_THREE_WAY_LUMA_OFFSET,
            MAX_THREE_WAY_LUMA_OFFSET,
            0.0,
        );
        wrap_hue_deg(&mut self.midtone_hue_deg);
        clamp_finite(&mut self.midtone_saturation, MIN_UNIT, MAX_UNIT, 0.0);
        clamp_finite(
            &mut self.midtone_luma,
            -MAX_THREE_WAY_LUMA_OFFSET,
            MAX_THREE_WAY_LUMA_OFFSET,
            0.0,
        );
        clamp_finite(
            &mut self.highlight_luma,
            -MAX_THREE_WAY_LUMA_OFFSET,
            MAX_THREE_WAY_LUMA_OFFSET,
            0.0,
        );
    }

    /// Appends validation warnings for any non-finite or out-of-range field.
    pub fn validate(&self, warnings: &mut Vec<String>) {
        for (label, value, lo, hi) in [
            (
                "Shadow Balance Luma",
                self.shadow_luma,
                -MAX_THREE_WAY_LUMA_OFFSET,
                MAX_THREE_WAY_LUMA_OFFSET,
            ),
            (
                "Midtone Balance Saturation",
                self.midtone_saturation,
                MIN_UNIT,
                MAX_UNIT,
            ),
            (
                "Midtone Balance Luma",
                self.midtone_luma,
                -MAX_THREE_WAY_LUMA_OFFSET,
                MAX_THREE_WAY_LUMA_OFFSET,
            ),
            (
                "Highlight Balance Luma",
                self.highlight_luma,
                -MAX_THREE_WAY_LUMA_OFFSET,
                MAX_THREE_WAY_LUMA_OFFSET,
            ),
        ] {
            if !value.is_finite() || !(lo..=hi).contains(&value) {
                warnings.push(format!("{label} {value:.3} outside [{lo:.2}, {hi:.2}]"));
            }
        }
        if !self.midtone_hue_deg.is_finite() {
            warnings.push(format!(
                "Midtone Balance Hue {} must be finite",
                self.midtone_hue_deg
            ));
        }
    }
}

/// Targeted `OKLCH` color editor slice picked directly from a photo pixel.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TargetedColorSlice {
    /// Center `OKLCH` hue angle in degrees (`[0.0, 360.0)`).
    #[serde(default)]
    pub target_hue_deg: f32,
    /// Sampled `OKLCH` chroma anchor (`[0.0, 0.5]`).
    #[serde(default = "default_slice_target_chroma")]
    pub target_chroma: f32,
    /// Sampled `OKLCH` lightness anchor (`[0.0, 1.0]`).
    #[serde(default = "default_slice_target_lightness")]
    pub target_lightness: f32,
    /// Angular falloff smoothness half-width in degrees (`[6.0, 90.0]`).
    #[serde(default = "default_slice_smoothness_deg")]
    pub smoothness_deg: f32,
    /// Hue rotation applied to matching pixels in degrees (`[-60.0, +60.0]`).
    #[serde(default)]
    pub hue_shift_deg: f32,
    /// Relative chroma multiplier delta (`[-1.0, +1.0]`).
    #[serde(default)]
    pub saturation_delta: f32,
    /// Perceptual `OKLab` lightness shift (`[-1.0, +1.0]`).
    #[serde(default)]
    pub lightness_delta: f32,
    /// Hue & chroma uniformity pull toward `(target_hue_deg, target_chroma)` (`[0.0, 1.0]`).
    #[serde(default)]
    pub uniformity: f32,
    /// Preview-only flag desaturating out-of-range pixels ("Show Selected Range"); cleared on export.
    #[serde(default)]
    pub isolate_range_preview: bool,
}

impl Default for TargetedColorSlice {
    fn default() -> Self {
        Self {
            target_hue_deg: 0.0,
            target_chroma: DEFAULT_SLICE_TARGET_CHROMA,
            target_lightness: DEFAULT_SLICE_TARGET_LIGHTNESS,
            smoothness_deg: DEFAULT_SLICE_SMOOTHNESS_DEG,
            hue_shift_deg: 0.0,
            saturation_delta: 0.0,
            lightness_delta: 0.0,
            uniformity: 0.0,
            isolate_range_preview: false,
        }
    }
}

impl TargetedColorSlice {
    /// Returns `true` when this slice modifies pixels or isolates its selection range.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.isolate_range_preview
            || self.hue_shift_deg.abs() > ACTIVITY_EPSILON
            || self.saturation_delta.abs() > ACTIVITY_EPSILON
            || self.lightness_delta.abs() > ACTIVITY_EPSILON
            || self.uniformity > ACTIVITY_EPSILON
    }

    /// Clamps all fields to finite valid `OKLCH` ranges.
    pub fn sanitize(&mut self) {
        wrap_hue_deg(&mut self.target_hue_deg);
        clamp_finite(
            &mut self.target_chroma,
            MIN_UNIT,
            MAX_SLICE_TARGET_CHROMA,
            DEFAULT_SLICE_TARGET_CHROMA,
        );
        clamp_finite(
            &mut self.target_lightness,
            MIN_UNIT,
            MAX_UNIT,
            DEFAULT_SLICE_TARGET_LIGHTNESS,
        );
        clamp_finite(
            &mut self.smoothness_deg,
            MIN_SLICE_SMOOTHNESS_DEG,
            MAX_SLICE_SMOOTHNESS_DEG,
            DEFAULT_SLICE_SMOOTHNESS_DEG,
        );
        clamp_finite(
            &mut self.hue_shift_deg,
            -MAX_SLICE_HUE_SHIFT_DEG,
            MAX_SLICE_HUE_SHIFT_DEG,
            0.0,
        );
        clamp_finite(
            &mut self.saturation_delta,
            MIN_SIGNED_UNIT,
            MAX_SIGNED_UNIT,
            0.0,
        );
        clamp_finite(
            &mut self.lightness_delta,
            MIN_SIGNED_UNIT,
            MAX_SIGNED_UNIT,
            0.0,
        );
        clamp_finite(&mut self.uniformity, MIN_UNIT, MAX_UNIT, 0.0);
    }

    /// Appends validation warnings for any non-finite or out-of-range field.
    pub fn validate(&self, index: usize, warnings: &mut Vec<String>) {
        if !self.target_hue_deg.is_finite() {
            warnings.push(format!("Color slice {index} target_hue_deg must be finite"));
        }
        for (field, value, lo, hi) in [
            (
                "target_chroma",
                self.target_chroma,
                MIN_UNIT,
                MAX_SLICE_TARGET_CHROMA,
            ),
            (
                "target_lightness",
                self.target_lightness,
                MIN_UNIT,
                MAX_UNIT,
            ),
            (
                "smoothness_deg",
                self.smoothness_deg,
                MIN_SLICE_SMOOTHNESS_DEG,
                MAX_SLICE_SMOOTHNESS_DEG,
            ),
            (
                "hue_shift_deg",
                self.hue_shift_deg,
                -MAX_SLICE_HUE_SHIFT_DEG,
                MAX_SLICE_HUE_SHIFT_DEG,
            ),
            (
                "saturation_delta",
                self.saturation_delta,
                MIN_SIGNED_UNIT,
                MAX_SIGNED_UNIT,
            ),
            (
                "lightness_delta",
                self.lightness_delta,
                MIN_SIGNED_UNIT,
                MAX_SIGNED_UNIT,
            ),
            ("uniformity", self.uniformity, MIN_UNIT, MAX_UNIT),
        ] {
            if !value.is_finite() || !(lo..=hi).contains(&value) {
                warnings.push(format!(
                    "Color slice {index} {field} {value:.3} outside [{lo:.2}, {hi:.2}]"
                ));
            }
        }
    }
}

/// Blending algorithm for a non-destructive [`SpotHealStroke`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SpotHealMode {
    /// Seamless gradient-domain harmonic membrane (Laplacian/Poisson) lighting-matched heal.
    #[default]
    Heal = 0,
    /// Direct feathered smoothstep clone copy from the source offset.
    Clone = 1,
}

/// Non-destructive capsule spot/object removal stroke applied in linear space prior to film grain
/// and color grading so the underlying RAW negative is never modified.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpotHealStroke {
    /// Capsule start X coordinate normalized to `[0.0, 1.0]`.
    #[serde(default)]
    pub start_x: f32,
    /// Capsule start Y coordinate normalized to `[0.0, 1.0]`.
    #[serde(default)]
    pub start_y: f32,
    /// Capsule end X coordinate normalized to `[0.0, 1.0]`.
    #[serde(default)]
    pub end_x: f32,
    /// Capsule end Y coordinate normalized to `[0.0, 1.0]`.
    #[serde(default)]
    pub end_y: f32,
    /// Brush radius as a fraction of `min(width, height)` (`[0.002, 0.25]`).
    #[serde(default = "default_spot_heal_radius")]
    pub radius: f32,
    /// Soft edge feather fraction (`[0.0, 1.0]`).
    #[serde(default = "default_spot_heal_feather")]
    pub feather: f32,
    /// Normalized horizontal offset from target to source patch (`[-1.0, 1.0]`).
    #[serde(default)]
    pub source_dx: f32,
    /// Normalized vertical offset from target to source patch (`[-1.0, 1.0]`).
    #[serde(default)]
    pub source_dy: f32,
    /// Blend opacity (`[0.0, 1.0]`).
    #[serde(default = "default_spot_heal_opacity")]
    pub opacity: f32,
    /// Seamless Poisson [`SpotHealMode::Heal`] vs direct feathered [`SpotHealMode::Clone`].
    #[serde(default)]
    pub mode: SpotHealMode,
}

impl Default for SpotHealStroke {
    fn default() -> Self {
        Self {
            start_x: 0.5,
            start_y: 0.5,
            end_x: 0.5,
            end_y: 0.5,
            radius: DEFAULT_SPOT_HEAL_RADIUS,
            feather: DEFAULT_SPOT_HEAL_FEATHER,
            source_dx: 0.08,
            source_dy: 0.0,
            opacity: DEFAULT_SPOT_HEAL_OPACITY,
            mode: SpotHealMode::Heal,
        }
    }
}

impl SpotHealStroke {
    /// Returns `true` when this stroke has non-zero opacity, radius, and source offset.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.opacity > ACTIVITY_EPSILON
            && self.radius >= MIN_SPOT_HEAL_RADIUS
            && self.source_dx.hypot(self.source_dy) > ACTIVITY_EPSILON
    }

    /// Clamps all coordinates and brush parameters to valid normalized ranges.
    pub fn sanitize(&mut self) {
        clamp_finite(&mut self.start_x, MIN_UNIT, MAX_UNIT, 0.5);
        clamp_finite(&mut self.start_y, MIN_UNIT, MAX_UNIT, 0.5);
        clamp_finite(&mut self.end_x, MIN_UNIT, MAX_UNIT, self.start_x);
        clamp_finite(&mut self.end_y, MIN_UNIT, MAX_UNIT, self.start_y);
        clamp_finite(
            &mut self.radius,
            MIN_SPOT_HEAL_RADIUS,
            MAX_SPOT_HEAL_RADIUS,
            DEFAULT_SPOT_HEAL_RADIUS,
        );
        clamp_finite(
            &mut self.feather,
            MIN_UNIT,
            MAX_UNIT,
            DEFAULT_SPOT_HEAL_FEATHER,
        );
        clamp_finite(
            &mut self.source_dx,
            -MAX_SPOT_HEAL_SOURCE_OFFSET,
            MAX_SPOT_HEAL_SOURCE_OFFSET,
            0.0,
        );
        clamp_finite(
            &mut self.source_dy,
            -MAX_SPOT_HEAL_SOURCE_OFFSET,
            MAX_SPOT_HEAL_SOURCE_OFFSET,
            0.0,
        );
        clamp_finite(
            &mut self.opacity,
            MIN_UNIT,
            MAX_UNIT,
            DEFAULT_SPOT_HEAL_OPACITY,
        );
    }

    /// Appends validation warnings for any non-finite or out-of-range stroke parameter.
    pub fn validate(&self, index: usize, warnings: &mut Vec<String>) {
        for (field, value, lo, hi) in [
            ("start_x", self.start_x, MIN_UNIT, MAX_UNIT),
            ("start_y", self.start_y, MIN_UNIT, MAX_UNIT),
            ("end_x", self.end_x, MIN_UNIT, MAX_UNIT),
            ("end_y", self.end_y, MIN_UNIT, MAX_UNIT),
            (
                "radius",
                self.radius,
                MIN_SPOT_HEAL_RADIUS,
                MAX_SPOT_HEAL_RADIUS,
            ),
            ("feather", self.feather, MIN_UNIT, MAX_UNIT),
            (
                "source_dx",
                self.source_dx,
                -MAX_SPOT_HEAL_SOURCE_OFFSET,
                MAX_SPOT_HEAL_SOURCE_OFFSET,
            ),
            (
                "source_dy",
                self.source_dy,
                -MAX_SPOT_HEAL_SOURCE_OFFSET,
                MAX_SPOT_HEAL_SOURCE_OFFSET,
            ),
            ("opacity", self.opacity, MIN_UNIT, MAX_UNIT),
        ] {
            if !value.is_finite() || !(lo..=hi).contains(&value) {
                warnings.push(format!(
                    "Spot heal {index} {field} {value:.4} outside [{lo:.3}, {hi:.3}]"
                ));
            }
        }
    }
}
