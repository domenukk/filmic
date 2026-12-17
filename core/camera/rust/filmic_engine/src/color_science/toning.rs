//! Chemical Darkroom Toners and Emulsion Reaction Models.
//!
//! Provides mathematically authentic simulations of classical silver-halide darkroom
//! toning chemistries:
//! - **Selenium** (`Ag₂Se`): Deepens maximum reflection density ($D_{\max}$), gives deep
//!   shadows an inky, cool reddish-purple / eggplant black inflection, preserves crisp paper whites.
//! - **Sepia** (`Ag₂S`): Replaces metallic silver with silver sulfide across the entire emulsion.
//!   Yields rich chocolate/umber shadows, warm amber midtones, and creamy linen highlights.
//! - **Cyanotype** (`Fe₄[Fe(CN)₆]₃`): Prussian blue ferric ferrocyanide process with deep indigo
//!   shadows, luminous cyan midtones, and delicate highlight tinting.
//! - **Platinum / Palladium** (`Pt / Pd`): Noble metals absorbed directly into raw paper fibers,
//!   producing a velvety, continuous tonal scale with soft lifted shadows and warm taupe midtones.
//! - **Gold Chloride** (`AuCl₃`): Colloidal gold deposition producing striking cool blue-black
//!   shadows with warm peach-gold highlight preservation.

use serde::{Deserialize, Serialize};

use crate::{
    constants::{LUMA_B, LUMA_G, LUMA_R},
    tone_curves::smoothstep_scalar,
};

/// Chemical darkroom toning bath simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum DarkroomToner {
    /// Untoned standard silver-gelatin emulsion.
    #[default]
    None = 0,
    /// Selenium (Ag₂Se): Plum/eggplant shadow inflection with Dmax deepening.
    Selenium = 1,
    /// Sepia / Polysulfide (Ag₂S): Warm amber-brown silver sulfide conversion.
    Sepia = 2,
    /// Cyanotype (Prussian Blue): Ferric ferrocyanide deep cyan-blue scale.
    Cyanotype = 3,
    /// Platinum / Palladium (Pt/Pd): Velvety extended tonal scale and matte blacks.
    PlatinumPalladium = 4,
    /// Gold Chloride (AuCl₃): Cool slate-blue highlight preservation and protection.
    GoldChloride = 5,
}

/// Constants for chemical toning calculation.
pub const TONER_PIVOT_DEFAULT: f32 = 0.50;
pub const MIN_TONER_PIVOT: f32 = 0.10;
pub const MAX_TONER_PIVOT: f32 = 0.90;
pub const TONER_BLEND_HALF_WIDTH: f32 = 0.35;
pub const TONER_PIVOT_MODULATION_SCALE: f32 = 0.30;
pub const TONER_LUMA_EPSILON: f32 = 1e-5;

// Named Spectral Target Anchors: [Shadow, Midtone, Highlight] in Linear sRGB
pub const SELENIUM_SHADOW: [f32; 3] = [0.16, 0.09, 0.15];
pub const SELENIUM_MID: [f32; 3] = [0.48, 0.48, 0.51];
pub const SELENIUM_HIGH: [f32; 3] = [0.99, 0.99, 0.98];

pub const SEPIA_SHADOW: [f32; 3] = [0.22, 0.12, 0.05];
pub const SEPIA_MID: [f32; 3] = [0.58, 0.44, 0.28];
pub const SEPIA_HIGH: [f32; 3] = [0.96, 0.92, 0.82];

pub const CYANOTYPE_SHADOW: [f32; 3] = [0.03, 0.11, 0.27];
pub const CYANOTYPE_MID: [f32; 3] = [0.15, 0.44, 0.68];
pub const CYANOTYPE_HIGH: [f32; 3] = [0.88, 0.94, 0.98];

pub const PLAT_PALL_SHADOW: [f32; 3] = [0.14, 0.13, 0.12];
pub const PLAT_PALL_MID: [f32; 3] = [0.52, 0.50, 0.46];
pub const PLAT_PALL_HIGH: [f32; 3] = [0.96, 0.94, 0.89];

pub const GOLD_SHADOW: [f32; 3] = [0.10, 0.13, 0.23];
pub const GOLD_MID: [f32; 3] = [0.58, 0.50, 0.40];
pub const GOLD_HIGH: [f32; 3] = [0.98, 0.95, 0.86];

impl DarkroomToner {
    /// Returns all canonical chemical toner variants.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::None,
            Self::Selenium,
            Self::Sepia,
            Self::Cyanotype,
            Self::PlatinumPalladium,
            Self::GoldChloride,
        ]
    }

    /// Shader integer code (0..=5).
    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }

    /// Reconstructs toner variant from integer code.
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Selenium,
            2 => Self::Sepia,
            3 => Self::Cyanotype,
            4 => Self::PlatinumPalladium,
            5 => Self::GoldChloride,
            _ => Self::None,
        }
    }

    /// Human-readable chemical toner label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "None (Untoned)",
            Self::Selenium => "Selenium (Ag₂Se)",
            Self::Sepia => "Sepia Sulfide (Ag₂S)",
            Self::Cyanotype => "Cyanotype (Prussian Blue)",
            Self::PlatinumPalladium => "Platinum / Palladium (Pt/Pd)",
            Self::GoldChloride => "Gold Chloride (AuCl₃)",
        }
    }

    /// Short chemical tag badge for the toner.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::None => "NONE",
            Self::Selenium => "SE",
            Self::Sepia => "SEP",
            Self::Cyanotype => "CYAN",
            Self::PlatinumPalladium => "PT-PD",
            Self::GoldChloride => "AU",
        }
    }

    /// Returns the spectral target anchors `[shadow, midtone, highlight]` for this toner.
    #[must_use]
    pub const fn spectral_anchors(self) -> Option<([f32; 3], [f32; 3], [f32; 3])> {
        match self {
            Self::None => None,
            Self::Selenium => Some((SELENIUM_SHADOW, SELENIUM_MID, SELENIUM_HIGH)),
            Self::Sepia => Some((SEPIA_SHADOW, SEPIA_MID, SEPIA_HIGH)),
            Self::Cyanotype => Some((CYANOTYPE_SHADOW, CYANOTYPE_MID, CYANOTYPE_HIGH)),
            Self::PlatinumPalladium => Some((PLAT_PALL_SHADOW, PLAT_PALL_MID, PLAT_PALL_HIGH)),
            Self::GoldChloride => Some((GOLD_SHADOW, GOLD_MID, GOLD_HIGH)),
        }
    }
}

/// Computes Rec.709 relative luminance.
#[inline]
fn get_luma(rgb: [f32; 3]) -> f32 {
    LUMA_R * rgb[0] + LUMA_G * rgb[1] + LUMA_B * rgb[2]
}

/// Evaluates the 3-point density tint vector normalized to input luma.
#[inline]
fn evaluate_chemical_tint(
    luma: f32,
    s_rgb: [f32; 3],
    m_rgb: [f32; 3],
    h_rgb: [f32; 3],
    pivot: f32,
) -> [f32; 3] {
    let p = pivot.clamp(MIN_TONER_PIVOT, MAX_TONER_PIVOT);
    let w_s = 1.0 - smoothstep_scalar((p - TONER_BLEND_HALF_WIDTH).max(0.0), p, luma);
    let w_h = smoothstep_scalar(p, (p + TONER_BLEND_HALF_WIDTH).min(1.0), luma);
    let w_m = (1.0 - w_s - w_h).max(0.0);

    let base_tint = [0, 1, 2].map(|i| w_s * s_rgb[i] + w_m * m_rgb[i] + w_h * h_rgb[i]);
    let tint_luma = get_luma(base_tint).max(TONER_LUMA_EPSILON);
    let tint_norm = luma / tint_luma;

    base_tint.map(|ch| ch * tint_norm)
}

/// Applies chemical darkroom toning to a display-referred `[0.0, 1.0]` RGB pixel.
#[must_use]
pub fn apply_chemical_darkroom_toner_cpu(
    color: [f32; 3],
    toner: DarkroomToner,
    intensity: f32,
    balance: f32,
) -> [f32; 3] {
    if !color[0].is_finite()
        || !color[1].is_finite()
        || !color[2].is_finite()
        || !intensity.is_finite()
        || !balance.is_finite()
    {
        return [0.0, 0.0, 0.0];
    }
    let Some((s_rgb, m_rgb, h_rgb)) = (intensity > 0.0)
        .then(|| toner.spectral_anchors())
        .flatten()
    else {
        return color.map(|c| c.clamp(0.0, 1.0));
    };

    let luma = get_luma(color);
    let pivot = TONER_PIVOT_DEFAULT + balance * TONER_PIVOT_MODULATION_SCALE;
    let tinted_color = evaluate_chemical_tint(luma, s_rgb, m_rgb, h_rgb, pivot);
    let blend = intensity.clamp(0.0, 1.0);

    [0, 1, 2].map(|i| (color[i] + (tinted_color[i] - color[i]) * blend).clamp(0.0, 1.0))
}
