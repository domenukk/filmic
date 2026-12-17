//! Chemical Bleach Bypass (ENR / Silver Retention) Simulation.
//!
//! Models the optical and sensitometric characteristics of skipped/curtailed bleaching:
//! - Metallic silver retention overlay: `C_bb = mix(C, Overlay(C, L), beta)`
//! - Chrominance desaturation: `desat = 1.0 - 0.45 * beta`
//! - High-contrast highlight shoulder compression
//! - Metallic silver grain coupling (acutance and monochromatic shift)

use serde::{Deserialize, Serialize};

use crate::{
    constants::{LUMA_B, LUMA_G, LUMA_R},
    tone_curves::smoothstep_scalar,
};

/// Bleach bypass (silver retention) development mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum BleachBypassMode {
    /// Normal bleaching (100% silver removed, pure dye clouds).
    #[default]
    None = 0,
    /// Subtle silver retention (25% retained, gentle punch).
    Subtle25 = 1,
    /// Moderate silver retention (50% retained, classic ENR contrast).
    Moderate50 = 2,
    /// Full bleach bypass (100% silver retained, harsh metallic look).
    Full100 = 3,
}

pub const BLEACH_BYPASS_BETA_SUBTLE: f32 = 0.25;
pub const BLEACH_BYPASS_BETA_MODERATE: f32 = 0.50;
pub const BLEACH_BYPASS_BETA_FULL: f32 = 1.00;
pub const BLEACH_BYPASS_DESAT_FACTOR: f32 = 0.45;
pub const BLEACH_BYPASS_OVERLAY_PIVOT: f32 = 0.50;
pub const BLEACH_BYPASS_OVERLAY_SCALE: f32 = 2.0;
pub const BLEACH_BYPASS_HIGHLIGHT_ROLLOFF_START: f32 = 0.70;
pub const BLEACH_BYPASS_HIGHLIGHT_COMPRESS_SCALE: f32 = 0.15;
pub const BLEACH_BYPASS_GRAIN_BOOST_SCALE: f32 = 0.65;
pub const BLEACH_BYPASS_ROUGHNESS_BOOST_SCALE: f32 = 0.35;
pub const BLEACH_BYPASS_GRAIN_MONO_COUPLING: f32 = 0.75;
pub const BLEACH_BYPASS_EPSILON: f32 = 1e-4;

impl BleachBypassMode {
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[Self::None, Self::Subtle25, Self::Moderate50, Self::Full100]
    }

    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }

    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Subtle25,
            2 => Self::Moderate50,
            3 => Self::Full100,
            _ => Self::None,
        }
    }

    #[must_use]
    pub const fn default_beta(self) -> f32 {
        match self {
            Self::None => 0.0,
            Self::Subtle25 => BLEACH_BYPASS_BETA_SUBTLE,
            Self::Moderate50 => BLEACH_BYPASS_BETA_MODERATE,
            Self::Full100 => BLEACH_BYPASS_BETA_FULL,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "None (Standard Bleach)",
            Self::Subtle25 => "Subtle 25% (ENR Silver)",
            Self::Moderate50 => "Moderate 50% (Silver Matte)",
            Self::Full100 => "Full 100% Bleach Bypass",
        }
    }

    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::None => "NONE",
            Self::Subtle25 => "BB-25",
            Self::Moderate50 => "BB-50",
            Self::Full100 => "BB-100",
        }
    }
}

#[inline]
fn overlay_scalar(c: f32, l: f32) -> f32 {
    if l < BLEACH_BYPASS_OVERLAY_PIVOT {
        BLEACH_BYPASS_OVERLAY_SCALE * c * l
    } else {
        1.0 - BLEACH_BYPASS_OVERLAY_SCALE * (1.0 - c) * (1.0 - l)
    }
}

#[inline]
fn effective_beta(mode: BleachBypassMode, intensity: f32) -> Option<f32> {
    if mode == BleachBypassMode::None || intensity <= BLEACH_BYPASS_EPSILON {
        return None;
    }
    let beta = (mode.default_beta() * intensity).clamp(0.0, 1.0);
    (beta > BLEACH_BYPASS_EPSILON).then_some(beta)
}

/// Applies silver retention overlay, desaturation, and highlight compression to an RGB triple.
#[must_use]
pub fn apply_bleach_bypass_cpu(rgb: [f32; 3], mode: BleachBypassMode, intensity: f32) -> [f32; 3] {
    if !rgb[0].is_finite() || !rgb[1].is_finite() || !rgb[2].is_finite() || !intensity.is_finite() {
        return [0.0, 0.0, 0.0];
    }
    let clamped = rgb.map(|c| c.clamp(0.0, 1.0));
    let Some(beta) = effective_beta(mode, intensity) else {
        return clamped;
    };

    let luma = LUMA_R * clamped[0] + LUMA_G * clamped[1] + LUMA_B * clamped[2];
    let desat = 1.0 - BLEACH_BYPASS_DESAT_FACTOR * beta;
    clamped.map(|c| {
        let ov = overlay_scalar(c, luma);
        let mixed = c + (ov - c) * beta;
        let desaturated = luma + (mixed - luma) * desat;
        let roll = smoothstep_scalar(BLEACH_BYPASS_HIGHLIGHT_ROLLOFF_START, 1.0, desaturated);
        (desaturated * (1.0 - roll * BLEACH_BYPASS_HIGHLIGHT_COMPRESS_SCALE * beta)).clamp(0.0, 1.0)
    })
}

/// Returns metallic silver grain coupling modifiers: `(effective_amount, effective_roughness, effective_correlation)`.
#[must_use]
pub fn bleach_bypass_grain_modifiers(
    grain_amount: f32,
    grain_roughness: f32,
    grain_corr: f32,
    mode: BleachBypassMode,
    intensity: f32,
) -> (f32, f32, f32) {
    if !grain_amount.is_finite()
        || !grain_roughness.is_finite()
        || !grain_corr.is_finite()
        || !intensity.is_finite()
    {
        return (0.0, 0.0, 0.0);
    }
    let Some(beta) = effective_beta(mode, intensity) else {
        return (grain_amount, grain_roughness, grain_corr);
    };
    let clamped_corr = grain_corr.clamp(0.0, 1.0);
    (
        grain_amount * (1.0 + BLEACH_BYPASS_GRAIN_BOOST_SCALE * beta),
        grain_roughness * (1.0 + BLEACH_BYPASS_ROUGHNESS_BOOST_SCALE * beta),
        (clamped_corr + (1.0 - clamped_corr) * BLEACH_BYPASS_GRAIN_MONO_COUPLING * beta)
            .clamp(0.0, 1.0),
    )
}
