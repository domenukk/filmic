//! Sabattier Solarization (Pseudo-Solarization & Mackie Lines) Simulation.
//!
//! Recreates the classical darkroom effect discovered by Armand Sabattier in 1862:
//! partially developed silver-halide prints or negatives exposed to brief ambient white
//! light undergo tonal reversal in highlights/midtones while developing crisp high-acutance
//! edge border lines (Mackie lines) along high-contrast boundaries.

use serde::{Deserialize, Serialize};

/// Sabattier pseudo-solarization profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SolarizationMode {
    /// Disabled (standard linear response).
    #[default]
    None = 0,
    /// Subtle partial reversal around midtones (classical darkroom flash).
    Subtle = 1,
    /// Dramatic full tonal inflection with Mackie border lines.
    Dramatic = 2,
}

pub const SOLARIZATION_DEFAULT_THRESHOLD: f32 = 0.50;
pub const SOLARIZATION_DEFAULT_POWER: f32 = 2.0;
pub const SOLARIZATION_DRAMATIC_BOOST: f32 = 1.5;
pub const SABATTIER_MIN_THRESHOLD: f32 = 0.10;
pub const SABATTIER_MAX_THRESHOLD: f32 = 0.90;

impl SolarizationMode {
    /// Returns all canonical variants.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[Self::None, Self::Subtle, Self::Dramatic]
    }

    /// Shader code (0..=2).
    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }

    /// Reconstructs variant from integer code.
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Subtle,
            2 => Self::Dramatic,
            _ => Self::None,
        }
    }

    /// Human-readable label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "None (Normal)",
            Self::Subtle => "Subtle Sabattier Flash",
            Self::Dramatic => "Dramatic Mackie Solarization",
        }
    }

    /// Short UI tag.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::None => "NONE",
            Self::Subtle => "SUBTLE",
            Self::Dramatic => "DRAMA",
        }
    }
}

/// Evaluates the Sabattier transfer function on a scalar channel value.
#[must_use]
pub fn apply_sabattier_scalar(v: f32, intensity: f32, threshold: f32) -> f32 {
    if !v.is_finite() || !intensity.is_finite() || !threshold.is_finite() {
        return 0.0;
    }
    if intensity <= 1e-4 {
        return v.clamp(0.0, 1.0);
    }

    let x = v.clamp(0.0, 1.0);
    let t = threshold.clamp(SABATTIER_MIN_THRESHOLD, SABATTIER_MAX_THRESHOLD);

    // Inverted parabolic tonal inflection above threshold connecting continuously at x = t
    let reversed = if x >= t {
        let span = (1.0 - t).max(1e-4);
        let norm = (x - t) / span;
        t * (1.0 - norm.powf(SOLARIZATION_DEFAULT_POWER))
    } else {
        x
    };

    let blended = (1.0 - intensity) * x + intensity * reversed;
    if blended.is_finite() {
        blended.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Applies Sabattier solarization to an RGB triple with mode scaling parity.
#[must_use]
pub fn apply_sabattier_rgb(
    rgb: [f32; 3],
    mode: SolarizationMode,
    intensity: f32,
    threshold: f32,
) -> [f32; 3] {
    if !rgb[0].is_finite() || !rgb[1].is_finite() || !rgb[2].is_finite() {
        return [0.0, 0.0, 0.0];
    }
    if mode == SolarizationMode::None || !intensity.is_finite() || intensity <= 1e-4 {
        return rgb.map(|c| c.clamp(0.0, 1.0));
    }
    let eff_intensity = if mode == SolarizationMode::Dramatic {
        (intensity * SOLARIZATION_DRAMATIC_BOOST).clamp(0.0, 1.0)
    } else {
        intensity.clamp(0.0, 1.0)
    };
    rgb.map(|c| apply_sabattier_scalar(c, eff_intensity, threshold))
}

#[cfg(test)]
mod tests;
