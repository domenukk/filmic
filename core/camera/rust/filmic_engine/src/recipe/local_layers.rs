//! Non-destructive local adjustment layers (`MagicSelect`, `SkyAuto`, `SkinAuto`,
//! `LinearGradient`, `RadialGradient`, and `LumaRange`) stored on [`super::FilmRecipe`].

use serde::{Deserialize, Serialize};

/// Maximum number of local adjustment layers stored per [`super::FilmRecipe`].
pub const MAX_LOCAL_ADJUSTMENT_LAYERS: usize = 6;
/// Maximum number of positive/negative tap seeds stored per [`LocalMaskKind::MagicSelect`] layer.
pub const MAX_MAGIC_MASK_SEEDS: usize = 12;
/// Maximum magnitude (`EV`) of [`LocalAdjustmentLayer::exposure_ev`].
pub const MAX_LOCAL_EXPOSURE_EV: f32 = 2.5;
/// Minimum local dehaze delta (`-0.5` adds atmospheric mist; `+1.0` cuts haze).
pub const MIN_LOCAL_DEHAZE: f32 = -0.5;
/// Maximum local dehaze delta.
pub const MAX_LOCAL_DEHAZE: f32 = 1.0;
/// Minimum normalized radius for [`LocalMaskKind::RadialGradient`].
pub const MIN_LOCAL_RADIAL_RADIUS: f32 = 0.02;
/// Maximum normalized radius for [`LocalMaskKind::RadialGradient`].
pub const MAX_LOCAL_RADIAL_RADIUS: f32 = 1.50;
/// Minimum mask feather (`[0.02, 1.0]`).
pub const MIN_LOCAL_FEATHER: f32 = 0.02;
/// Default mask feather (`0.35`).
pub const DEFAULT_LOCAL_FEATHER: f32 = 0.35;
/// Minimum edge/color selectivity (`[0.05, 1.0]`).
pub const MIN_LOCAL_SELECTIVITY: f32 = 0.05;
/// Default edge/color selectivity (`0.50`).
pub const DEFAULT_LOCAL_SELECTIVITY: f32 = 0.50;

const ACTIVITY_EPSILON: f32 = 1.0e-4;
const DEFAULT_LINEAR_START_Y: f32 = 0.12;
const DEFAULT_LINEAR_END_Y: f32 = 0.55;
const DEFAULT_CENTER_COORD: f32 = 0.50;
const DEFAULT_RADIAL_RADIUS: f32 = 0.32;

const fn default_true() -> bool {
    true
}

const fn default_unit_one() -> f32 {
    1.0
}

const fn default_feather() -> f32 {
    DEFAULT_LOCAL_FEATHER
}

const fn default_selectivity() -> f32 {
    DEFAULT_LOCAL_SELECTIVITY
}

const fn default_center() -> f32 {
    DEFAULT_CENTER_COORD
}

const fn default_lin_start_y() -> f32 {
    DEFAULT_LINEAR_START_Y
}

const fn default_lin_end_y() -> f32 {
    DEFAULT_LINEAR_END_Y
}

const fn default_radial_radius() -> f32 {
    DEFAULT_RADIAL_RADIUS
}

#[inline]
fn clamp_finite(value: &mut f32, min: f32, max: f32, fallback: f32) {
    if value.is_finite() {
        *value = crate::constants::clamp_ordered_f32(*value, min, max);
    } else {
        *value = fallback;
    }
}

/// Mask generation strategy for a [`LocalAdjustmentLayer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum LocalMaskKind {
    /// Tap-to-select edge-aware `OKLab` + Fast Guided Filter region from user seed taps.
    #[default]
    MagicSelect = 0,
    /// Automatic top-connected Sky & Clouds mask with horizon edge-stopping.
    SkyAuto = 1,
    /// Automatic Portrait / Skin-tone mask (`OKLCH` Monk Skin Tone locus + Guided Filter).
    SkinAuto = 2,
    /// Linear graduated ND transition from `(start_x, start_y)` to `(end_x, end_y)`.
    LinearGradient = 3,
    /// Elliptical spotlight / vignette centered at `(center_x, center_y)`.
    RadialGradient = 4,
    /// Smooth perceptual luminance range mask `[luma_min..=luma_max]`.
    LumaRange = 5,
}

/// Positive (include) or negative (subtract) seed tap for [`LocalMaskKind::MagicSelect`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MagicMaskSeed {
    /// Normalized horizontal coordinate in `[0.0, 1.0]`.
    #[serde(default = "default_center")]
    pub x: f32,
    /// Normalized vertical coordinate in `[0.0, 1.0]`.
    #[serde(default = "default_center")]
    pub y: f32,
    /// `true` to add matching regions; `false` to carve/exclude matching regions.
    #[serde(default = "default_true")]
    pub is_positive: bool,
}

impl Default for MagicMaskSeed {
    fn default() -> Self {
        Self {
            x: DEFAULT_CENTER_COORD,
            y: DEFAULT_CENTER_COORD,
            is_positive: true,
        }
    }
}

impl MagicMaskSeed {
    /// Clamps seed coordinates to `[0.0, 1.0]`.
    pub fn sanitize(&mut self) {
        clamp_finite(&mut self.x, 0.0, 1.0, DEFAULT_CENTER_COORD);
        clamp_finite(&mut self.y, 0.0, 1.0, DEFAULT_CENTER_COORD);
    }

    /// Appends validation warnings if coordinates are out of `[0.0, 1.0]`.
    pub fn validate(&self, layer_idx: usize, seed_idx: usize, warnings: &mut Vec<String>) {
        for (axis, val) in [("x", self.x), ("y", self.y)] {
            if !val.is_finite() || !(0.0..=1.0).contains(&val) {
                warnings.push(format!(
                    "Local layer {layer_idx} seed {seed_idx} {axis} {val:.3} outside [0.0, 1.0]"
                ));
            }
        }
    }
}

/// Non-destructive local grading layer evaluated in floating-point linear/perceptual space
/// prior to tonemapping and film grain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalAdjustmentLayer {
    /// Whether this layer participates in grading.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Mask generator kind.
    #[serde(default)]
    pub kind: LocalMaskKind,
    /// Overall layer blend opacity (`[0.0, 1.0]`).
    #[serde(default = "default_unit_one")]
    pub opacity: f32,
    /// Inverts the computed `[0.0, 1.0]` mask (`1.0 - w`) before applying adjustments.
    #[serde(default)]
    pub invert: bool,
    /// Preview-only flag rendering a translucent amber/rubylith mask overlay; cleared on export.
    #[serde(default)]
    pub show_mask_overlay: bool,
    /// Spatial / tonal transition softness (`[0.02, 1.0]`).
    #[serde(default = "default_feather")]
    pub feather: f32,
    /// Color & edge-stopping tightness (`[0.05, 1.0]`) for `MagicSelect`, `SkyAuto`, and `SkinAuto`.
    #[serde(default = "default_selectivity")]
    pub selectivity: f32,
    /// Linear gradient full-strength anchor X (`[0.0, 1.0]`).
    #[serde(default = "default_center")]
    pub start_x: f32,
    /// Linear gradient full-strength anchor Y (`[0.0, 1.0]`).
    #[serde(default = "default_lin_start_y")]
    pub start_y: f32,
    /// Linear gradient zero-strength anchor X (`[0.0, 1.0]`).
    #[serde(default = "default_center")]
    pub end_x: f32,
    /// Linear gradient zero-strength anchor Y (`[0.0, 1.0]`).
    #[serde(default = "default_lin_end_y")]
    pub end_y: f32,
    /// Radial gradient center X (`[0.0, 1.0]`).
    #[serde(default = "default_center")]
    pub center_x: f32,
    /// Radial gradient center Y (`[0.0, 1.0]`).
    #[serde(default = "default_center")]
    pub center_y: f32,
    /// Radial gradient horizontal semi-axis (`[0.02, 1.50]`).
    #[serde(default = "default_radial_radius")]
    pub radius_x: f32,
    /// Radial gradient vertical semi-axis (`[0.02, 1.50]`).
    #[serde(default = "default_radial_radius")]
    pub radius_y: f32,
    /// Lower luminance bound for [`LocalMaskKind::LumaRange`] (`[0.0, 1.0]`).
    #[serde(default)]
    pub luma_min: f32,
    /// Upper luminance bound for [`LocalMaskKind::LumaRange`] (`[0.0, 1.0]`).
    #[serde(default = "default_unit_one")]
    pub luma_max: f32,
    /// Positive and negative seed taps for [`LocalMaskKind::MagicSelect`].
    #[serde(default)]
    pub seeds: Vec<MagicMaskSeed>,
    /// Local linear exposure offset in stops (`[-2.5, +2.5] EV`).
    #[serde(default)]
    pub exposure_ev: f32,
    /// Local S-pivot contrast delta (`[-1.0, +1.0]`).
    #[serde(default)]
    pub contrast: f32,
    /// Local highlight recovery / boost (`[-1.0, +1.0]`).
    #[serde(default)]
    pub highlights: f32,
    /// Local shadow lift / deepen (`[-1.0, +1.0]`).
    #[serde(default)]
    pub shadows: f32,
    /// Local Kelvin warmth/coolness shift (`[-1.0, +1.0]`).
    #[serde(default)]
    pub temp_shift: f32,
    /// Local green/magenta tint shift (`[-1.0, +1.0]`).
    #[serde(default)]
    pub tint_shift: f32,
    /// Local `OKLab` chroma multiplier delta (`[-1.0, +1.0]`).
    #[serde(default)]
    pub saturation: f32,
    /// Local midtone micro-contrast delta (`[-1.0, +1.0]`).
    #[serde(default)]
    pub clarity: f32,
    /// Local atmospheric dehaze / mist delta (`[-0.5, +1.0]`).
    #[serde(default)]
    pub dehaze: f32,
}

impl Default for LocalAdjustmentLayer {
    fn default() -> Self {
        Self {
            enabled: true,
            kind: LocalMaskKind::MagicSelect,
            opacity: 1.0,
            invert: false,
            show_mask_overlay: false,
            feather: DEFAULT_LOCAL_FEATHER,
            selectivity: DEFAULT_LOCAL_SELECTIVITY,
            start_x: DEFAULT_CENTER_COORD,
            start_y: DEFAULT_LINEAR_START_Y,
            end_x: DEFAULT_CENTER_COORD,
            end_y: DEFAULT_LINEAR_END_Y,
            center_x: DEFAULT_CENTER_COORD,
            center_y: DEFAULT_CENTER_COORD,
            radius_x: DEFAULT_RADIAL_RADIUS,
            radius_y: DEFAULT_RADIAL_RADIUS,
            luma_min: 0.0,
            luma_max: 1.0,
            seeds: Vec::new(),
            exposure_ev: 0.0,
            contrast: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            temp_shift: 0.0,
            tint_shift: 0.0,
            saturation: 0.0,
            clarity: 0.0,
            dehaze: 0.0,
        }
    }
}

impl LocalAdjustmentLayer {
    /// Returns `true` when this layer has a valid mask source (for `MagicSelect`, at least one
    /// positive seed) so mask evaluation produces non-trivial weights.
    #[must_use]
    pub fn has_valid_mask_region(&self) -> bool {
        match self.kind {
            LocalMaskKind::MagicSelect => self.seeds.iter().any(|s| s.is_positive),
            LocalMaskKind::SkyAuto
            | LocalMaskKind::SkinAuto
            | LocalMaskKind::LinearGradient
            | LocalMaskKind::RadialGradient
            | LocalMaskKind::LumaRange => true,
        }
    }

    /// Returns `true` when this layer is enabled and modifies pixel values.
    #[must_use]
    pub fn is_adjustment_active(&self) -> bool {
        if !self.enabled || self.opacity <= ACTIVITY_EPSILON || !self.has_valid_mask_region() {
            return false;
        }
        self.exposure_ev.abs() > ACTIVITY_EPSILON
            || self.contrast.abs() > ACTIVITY_EPSILON
            || self.highlights.abs() > ACTIVITY_EPSILON
            || self.shadows.abs() > ACTIVITY_EPSILON
            || self.temp_shift.abs() > ACTIVITY_EPSILON
            || self.tint_shift.abs() > ACTIVITY_EPSILON
            || self.saturation.abs() > ACTIVITY_EPSILON
            || self.clarity.abs() > ACTIVITY_EPSILON
            || self.dehaze.abs() > ACTIVITY_EPSILON
    }

    /// Returns `true` when this layer's mask visualization overlay should be drawn on preview.
    #[must_use]
    pub fn is_overlay_active(&self) -> bool {
        self.enabled && self.show_mask_overlay && self.has_valid_mask_region()
    }

    /// Clamps all coordinates, mask controls, and local grading deltas to valid bounds.
    pub fn sanitize(&mut self) {
        clamp_finite(&mut self.opacity, 0.0, 1.0, 1.0);
        clamp_finite(
            &mut self.feather,
            MIN_LOCAL_FEATHER,
            1.0,
            DEFAULT_LOCAL_FEATHER,
        );
        clamp_finite(
            &mut self.selectivity,
            MIN_LOCAL_SELECTIVITY,
            1.0,
            DEFAULT_LOCAL_SELECTIVITY,
        );
        for coord in [
            &mut self.start_x,
            &mut self.start_y,
            &mut self.end_x,
            &mut self.end_y,
            &mut self.center_x,
            &mut self.center_y,
            &mut self.luma_min,
            &mut self.luma_max,
        ] {
            clamp_finite(coord, 0.0, 1.0, DEFAULT_CENTER_COORD);
        }
        if self.luma_min > self.luma_max {
            core::mem::swap(&mut self.luma_min, &mut self.luma_max);
        }
        clamp_finite(
            &mut self.radius_x,
            MIN_LOCAL_RADIAL_RADIUS,
            MAX_LOCAL_RADIAL_RADIUS,
            DEFAULT_RADIAL_RADIUS,
        );
        clamp_finite(
            &mut self.radius_y,
            MIN_LOCAL_RADIAL_RADIUS,
            MAX_LOCAL_RADIAL_RADIUS,
            DEFAULT_RADIAL_RADIUS,
        );
        self.seeds.truncate(MAX_MAGIC_MASK_SEEDS);
        for seed in &mut self.seeds {
            seed.sanitize();
        }
        clamp_finite(
            &mut self.exposure_ev,
            -MAX_LOCAL_EXPOSURE_EV,
            MAX_LOCAL_EXPOSURE_EV,
            0.0,
        );
        for signed in [
            &mut self.contrast,
            &mut self.highlights,
            &mut self.shadows,
            &mut self.temp_shift,
            &mut self.tint_shift,
            &mut self.saturation,
            &mut self.clarity,
        ] {
            clamp_finite(signed, -1.0, 1.0, 0.0);
        }
        clamp_finite(&mut self.dehaze, MIN_LOCAL_DEHAZE, MAX_LOCAL_DEHAZE, 0.0);
    }

    /// Appends validation warnings for any non-finite or out-of-range field.
    pub fn validate(&self, index: usize, warnings: &mut Vec<String>) {
        for (field, val, lo, hi) in [
            ("opacity", self.opacity, 0.0, 1.0),
            ("feather", self.feather, MIN_LOCAL_FEATHER, 1.0),
            ("selectivity", self.selectivity, MIN_LOCAL_SELECTIVITY, 1.0),
            ("start_x", self.start_x, 0.0, 1.0),
            ("start_y", self.start_y, 0.0, 1.0),
            ("end_x", self.end_x, 0.0, 1.0),
            ("end_y", self.end_y, 0.0, 1.0),
            ("center_x", self.center_x, 0.0, 1.0),
            ("center_y", self.center_y, 0.0, 1.0),
            (
                "radius_x",
                self.radius_x,
                MIN_LOCAL_RADIAL_RADIUS,
                MAX_LOCAL_RADIAL_RADIUS,
            ),
            (
                "radius_y",
                self.radius_y,
                MIN_LOCAL_RADIAL_RADIUS,
                MAX_LOCAL_RADIAL_RADIUS,
            ),
            ("luma_min", self.luma_min, 0.0, 1.0),
            ("luma_max", self.luma_max, 0.0, 1.0),
            (
                "exposure_ev",
                self.exposure_ev,
                -MAX_LOCAL_EXPOSURE_EV,
                MAX_LOCAL_EXPOSURE_EV,
            ),
            ("contrast", self.contrast, -1.0, 1.0),
            ("highlights", self.highlights, -1.0, 1.0),
            ("shadows", self.shadows, -1.0, 1.0),
            ("temp_shift", self.temp_shift, -1.0, 1.0),
            ("tint_shift", self.tint_shift, -1.0, 1.0),
            ("saturation", self.saturation, -1.0, 1.0),
            ("clarity", self.clarity, -1.0, 1.0),
            ("dehaze", self.dehaze, MIN_LOCAL_DEHAZE, MAX_LOCAL_DEHAZE),
        ] {
            if !val.is_finite() || !(lo..=hi).contains(&val) {
                warnings.push(format!(
                    "Local layer {index} {field} {val:.3} outside [{lo:.2}, {hi:.2}]"
                ));
            }
        }
        if self.seeds.len() > MAX_MAGIC_MASK_SEEDS {
            warnings.push(format!(
                "Local layer {index} seed count {} exceeds {MAX_MAGIC_MASK_SEEDS}",
                self.seeds.len()
            ));
        }
        for (s_idx, seed) in self.seeds.iter().enumerate() {
            seed.validate(index, s_idx, warnings);
        }
    }
}
