//! Infrared (NIR) & False-Color EIR Emulsion Simulation.
//!
//! Recreates spectral Near-Infrared imaging characteristics:
//! - **Infrared EIR**: Chlorophyll reflected NIR maps to vivid crimson/magenta,
//!   sky and water absorb NIR yielding deep sapphire blue, skin acquires translucent glow.
//! - **Wood Effect B&W**: Pure 720nm+ panchromatic NIR with snow-white foliage and pitch-black skies.
//! - **`SuperColor` 590**: 590nm Goldie false color with warm golden/amber foliage and electric cyan skies.

use serde::{Deserialize, Serialize};

/// Infrared false-color emulsion profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum InfraredMode {
    /// Disabled (standard visible trichromatic spectrum).
    #[default]
    None = 0,
    /// False-color Infrared EIR (vivid crimson foliage, sapphire sky).
    AerochromeEir = 1,
    /// 720nm+ Deep IR Wood Effect B&W (snow-white foliage, black sky).
    WoodEffectBw = 2,
    /// `SuperColor` 590nm Goldie (golden amber foliage, cyan sky).
    SuperColor590 = 3,
}

// Normalized NIR estimation coefficients (sum = 1.0 for neutral gray invariance)
pub const NIR_ESTIMATE_WEIGHT_R: f32 = 0.40;
pub const NIR_ESTIMATE_WEIGHT_G: f32 = 1.40;
pub const NIR_ESTIMATE_WEIGHT_B: f32 = -0.80;

// Aerochrome EIR Spectral Channel Weights
pub const AEROCHROME_R_NIR: f32 = 0.85;
pub const AEROCHROME_R_VIS: f32 = 0.15;
pub const AEROCHROME_G_R: f32 = 0.70;
pub const AEROCHROME_G_G: f32 = 0.30;
pub const AEROCHROME_B_G: f32 = 0.25;
pub const AEROCHROME_B_B: f32 = 0.35;

// Wood Effect Weights (sum = 1.0) and Gamma
pub const WOOD_WEIGHT_R: f32 = 0.35;
pub const WOOD_WEIGHT_G: f32 = 1.35;
pub const WOOD_WEIGHT_B: f32 = -0.70;
pub const WOOD_GAMMA_EXPONENT: f32 = 1.35;

// SuperColor 590 Weights
pub const SUPERCOLOR_R_NIR: f32 = 0.90;
pub const SUPERCOLOR_R_VIS: f32 = 0.25;
pub const SUPERCOLOR_R_B_ATTEN: f32 = 0.15;
pub const SUPERCOLOR_G_NIR: f32 = 0.60;
pub const SUPERCOLOR_G_VIS: f32 = 0.40;
pub const SUPERCOLOR_B_GAIN: f32 = 1.10;
pub const SUPERCOLOR_B_LEAK: f32 = 0.10;

pub const INFRARED_EPSILON: f32 = 1e-4;

impl InfraredMode {
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::None,
            Self::AerochromeEir,
            Self::WoodEffectBw,
            Self::SuperColor590,
        ]
    }

    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }

    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::AerochromeEir,
            2 => Self::WoodEffectBw,
            3 => Self::SuperColor590,
            _ => Self::None,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "None (Visible Spectrum)",
            Self::AerochromeEir => "Infrared EIR (Crimson / Sapphire)",
            Self::WoodEffectBw => "Wood Effect 720nm+ B&W (Snow-White / Black)",
            Self::SuperColor590 => "SuperColor 590nm (Golden Amber / Cyan)",
        }
    }

    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::None => "NONE",
            Self::AerochromeEir => "EIR",
            Self::WoodEffectBw => "WOOD",
            Self::SuperColor590 => "IR-590",
        }
    }
}

/// Estimates Near-Infrared (NIR) reflectance from visible RGB channels.
#[inline]
#[must_use]
pub fn estimate_nir_reflectance(r: f32, g: f32, b: f32) -> f32 {
    if !r.is_finite() || !g.is_finite() || !b.is_finite() {
        return 0.0;
    }
    (NIR_ESTIMATE_WEIGHT_R * r + NIR_ESTIMATE_WEIGHT_G * g + NIR_ESTIMATE_WEIGHT_B * b)
        .clamp(0.0, 1.0)
}

/// Applies infrared false-color spectral conversion to an RGB triple.
#[must_use]
pub fn apply_infrared_emulsion_cpu(rgb: [f32; 3], mode: InfraredMode, intensity: f32) -> [f32; 3] {
    if !rgb[0].is_finite() || !rgb[1].is_finite() || !rgb[2].is_finite() || !intensity.is_finite() {
        return [0.0, 0.0, 0.0];
    }
    let [r, g, b] = rgb.map(|c| c.clamp(0.0, 1.0));
    if mode == InfraredMode::None || intensity <= INFRARED_EPSILON {
        return [r, g, b];
    }

    let nir = estimate_nir_reflectance(r, g, b);

    let ir_rgb = match mode {
        InfraredMode::None => [r, g, b],
        InfraredMode::AerochromeEir => {
            let out_r = (AEROCHROME_R_NIR * nir + AEROCHROME_R_VIS * r).clamp(0.0, 1.0);
            let out_g = (AEROCHROME_G_R * r + AEROCHROME_G_G * g).clamp(0.0, 1.0);
            let out_b = (AEROCHROME_B_G * g + AEROCHROME_B_B * b).clamp(0.0, 1.0);
            [out_r, out_g, out_b]
        }
        InfraredMode::WoodEffectBw => {
            let l_wood =
                (WOOD_WEIGHT_R * r + WOOD_WEIGHT_G * g + WOOD_WEIGHT_B * b).clamp(0.0, 1.0);
            let val = l_wood.powf(WOOD_GAMMA_EXPONENT).clamp(0.0, 1.0);
            [val, val, val]
        }
        InfraredMode::SuperColor590 => {
            let out_r = (SUPERCOLOR_R_NIR * nir + SUPERCOLOR_R_VIS * r - SUPERCOLOR_R_B_ATTEN * b)
                .clamp(0.0, 1.0);
            let out_g = (SUPERCOLOR_G_NIR * nir + SUPERCOLOR_G_VIS * g).clamp(0.0, 1.0);
            let out_b = (SUPERCOLOR_B_GAIN * b - SUPERCOLOR_B_LEAK * g).clamp(0.0, 1.0);
            [out_r, out_g, out_b]
        }
    };

    let blend = intensity.clamp(0.0, 1.0);
    std::array::from_fn(|i| (rgb[i] + (ir_rgb[i] - rgb[i]) * blend).clamp(0.0, 1.0))
}
