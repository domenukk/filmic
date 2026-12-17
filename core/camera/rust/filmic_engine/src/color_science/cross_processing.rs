//! Emulsion Cross-Processing (X-Pro) Chemical Reaction Simulation.
//!
//! Provides mathematically authentic simulations of laboratory cross-processing:
//! - **E-6 in C-41** (Chrome reversal film developed in C-41 negative bath):
//!   Dramatic dynamic contrast ($\gamma \approx 1.45$), crushed cyan-teal shadows,
//!   vivid fluorescent yellow-green highlights, and extreme color saturation.
//! - **C-41 in E-6** (Color negative film developed in E-6 slide bath):
//!   Soft, low-contrast pastel gradations ($\gamma \approx 0.80$), lifted milky shadows,
//!   subtle amber/peach cast, and ethereal highlight glow.

use serde::{Deserialize, Serialize};

use crate::{
    constants::{LUMA_B, LUMA_G, LUMA_R},
    tone_curves::smoothstep_scalar,
};

/// Chemical cross-processing, sub-surface Color Chrome dye density, and portrait luma/skin uniformity mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CrossProcessMode {
    /// Normal development according to standard chemical specifications.
    #[default]
    None = 0,
    /// E-6 slide film developed in C-41 negative chemistry (vivid cyan/green punch).
    E6InC41 = 1,
    /// C-41 negative film developed in E-6 reversal chemistry (pastel muted warmth).
    C41InE6 = 2,
    /// Color Chrome Effect: sub-surface Beer-Lambert dye density on high-saturation colors.
    ColorChrome = 3,
    /// Color Chrome FX Blue: sub-surface dye density plus short-wavelength sky/water polarization depth.
    ColorChromeBlue = 4,
    /// Luma-Preserving Contrast & Portrait Skin-Tone Uniformity.
    LumaSkinPro = 5,
}

// Named Constants for E-6 in C-41 cross-processing
pub const E6_C41_GAMMA_R: f32 = 1.35;
pub const E6_C41_GAMMA_G: f32 = 1.10;
pub const E6_C41_GAMMA_B: f32 = 1.60;
pub const E6_C41_GAIN_R: f32 = 1.15;
pub const E6_C41_GAIN_G: f32 = 1.25;
pub const E6_C41_GAIN_B: f32 = 0.85;
pub const E6_C41_SAT_BOOST: f32 = 1.30;

// Named Constants for C-41 in E-6 cross-processing
pub const C41_E6_GAMMA_R: f32 = 0.85;
pub const C41_E6_GAMMA_G: f32 = 0.95;
pub const C41_E6_GAMMA_B: f32 = 0.75;
pub const C41_E6_GAIN_R: f32 = 1.20;
pub const C41_E6_GAIN_G: f32 = 1.05;
pub const C41_E6_GAIN_B: f32 = 0.90;
pub const C41_E6_SAT_SCALE: f32 = 0.85;

// Named Constants for Color Chrome & FX Blue sub-surface Beer-Lambert dye absorption
pub const COLOR_CHROME_DENSITY_STRENGTH: f32 = 0.28;
pub const COLOR_CHROME_BASE_WEIGHT: f32 = 0.35;
pub const COLOR_CHROME_PEAK_WEIGHT: f32 = 0.65;
pub const COLOR_CHROME_MIN_DENSITY: f32 = 0.68;
pub const COLOR_CHROME_SAT_BOOST: f32 = 1.12;
pub const COLOR_CHROME_BLUE_G_RATIO: f32 = 0.65;
pub const COLOR_CHROME_BLUE_SPAN: f32 = 0.35;
pub const COLOR_CHROME_BLUE_DENSITY_STRENGTH: f32 = 0.26;
pub const COLOR_CHROME_BLUE_SAT_BOOST: f32 = 1.18;

// Named Constants for Portrait Luma-Preserving Contrast & Skin Uniformity
// Endpoint-preserving C^inf S-curve: f(x) = x * (1 - k*(1-x)*(1-2x)), f'(0.5) = 1 + k/2 = 1.08.
pub const C1_LUMA_SCURVE_AMOUNT: f32 = 0.16;
pub const C1_SKIN_EDGE_RAMP: f32 = 0.08;
pub const C1_SKIN_CHROMA_MIN: f32 = 0.06;
pub const C1_SKIN_CHROMA_LO: f32 = 0.18;
pub const C1_SKIN_CHROMA_HI: f32 = 0.55;
pub const C1_SKIN_CHROMA_MAX: f32 = 0.72;
pub const C1_SKIN_LUMA_MIN: f32 = 0.08;
pub const C1_SKIN_LUMA_LO: f32 = 0.22;
pub const C1_SKIN_LUMA_HI: f32 = 0.78;
pub const C1_SKIN_LUMA_MAX: f32 = 0.95;
pub const C1_SKIN_GREEN_TARGET_RATIO: f32 = 0.72;
pub const C1_SKIN_BLUE_TARGET_RATIO: f32 = 0.54;
pub const C1_SKIN_UNIFORMITY_BLEND: f32 = 0.18;
pub const C1_HIGHLIGHT_DESAT_START: f32 = 0.75;
pub const C1_HIGHLIGHT_DESAT_STRENGTH: f32 = 0.14;

impl CrossProcessMode {
    /// Returns all canonical cross-processing variants.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::None,
            Self::E6InC41,
            Self::C41InE6,
            Self::ColorChrome,
            Self::ColorChromeBlue,
            Self::LumaSkinPro,
        ]
    }

    /// Shader integer code (0..=5).
    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }

    /// Reconstructs variant from integer code.
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::E6InC41,
            2 => Self::C41InE6,
            3 => Self::ColorChrome,
            4 => Self::ColorChromeBlue,
            5 => Self::LumaSkinPro,
            _ => Self::None,
        }
    }

    /// Human-readable cross-processing label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "Standard (Normal)",
            Self::E6InC41 => "E-6 in C-41 (Slide in Negative)",
            Self::C41InE6 => "C-41 in E-6 (Negative in Slide)",
            Self::ColorChrome => "Color Chrome (Sub-Surface Dye)",
            Self::ColorChromeBlue => "Color Chrome FX Blue (Sky Depth)",
            Self::LumaSkinPro => "Portrait Luma & Skin Uniformity",
        }
    }

    /// Short UI tag badge.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::None => "NORM",
            Self::E6InC41 => "E6→C41",
            Self::C41InE6 => "C41→E6",
            Self::ColorChrome => "CHROME",
            Self::ColorChromeBlue => "FX-BLU",
            Self::LumaSkinPro => "LUMA-PRO",
        }
    }
}

fn sanitize_rgb_out(rgb: [f32; 3]) -> [f32; 3] {
    rgb.map(|v| {
        if v.is_finite() {
            v.clamp(0.0, 1.0)
        } else {
            0.0
        }
    })
}

fn scale_rgb_saturation(rgb: [f32; 3], sat_scale: f32) -> [f32; 3] {
    let luma = LUMA_R * rgb[0] + LUMA_G * rgb[1] + LUMA_B * rgb[2];
    sanitize_rgb_out(rgb.map(|ch| luma + (ch - luma) * sat_scale))
}

fn apply_gamma_gain_sat_cpu(
    rgb_in: [f32; 3],
    gammas: [f32; 3],
    gains: [f32; 3],
    sat_scale: f32,
) -> [f32; 3] {
    let curved = [0, 1, 2].map(|i| (rgb_in[i].powf(gammas[i]) * gains[i]).clamp(0.0, 1.0));
    scale_rgb_saturation(curved, sat_scale)
}

fn apply_color_chrome_cpu(rgb: [f32; 3], include_fx_blue: bool) -> [f32; 3] {
    let [r, g, b] = rgb;
    let max_c = r.max(g).max(b);
    let min_c = r.min(g).min(b);
    let chroma = max_c - min_c;
    if chroma <= 1e-5 {
        return rgb;
    }
    let mut density = (1.0
        - COLOR_CHROME_DENSITY_STRENGTH
            * chroma
            * chroma
            * (COLOR_CHROME_BASE_WEIGHT + COLOR_CHROME_PEAK_WEIGHT * max_c))
        .clamp(COLOR_CHROME_MIN_DENSITY, 1.0);
    let mut sat_boost = COLOR_CHROME_SAT_BOOST;
    if include_fx_blue {
        let blue_excess =
            ((b - r.max(g * COLOR_CHROME_BLUE_G_RATIO)) / COLOR_CHROME_BLUE_SPAN).clamp(0.0, 1.0);
        if blue_excess > 0.0 {
            let blue_density = (1.0
                - COLOR_CHROME_BLUE_DENSITY_STRENGTH
                    * blue_excess
                    * chroma
                    * (COLOR_CHROME_BASE_WEIGHT + COLOR_CHROME_PEAK_WEIGHT * b))
                .clamp(COLOR_CHROME_MIN_DENSITY, 1.0);
            density *= blue_density;
            sat_boost += (COLOR_CHROME_BLUE_SAT_BOOST - COLOR_CHROME_SAT_BOOST) * blue_excess;
        }
    }
    scale_rgb_saturation(rgb.map(|ch| ch * density), sat_boost)
}

fn apply_c1_luma_skin_uniformity_cpu(rgb: [f32; 3]) -> [f32; 3] {
    let [mut r, mut g, mut b] = rgb;
    let luma = (LUMA_R * r + LUMA_G * g + LUMA_B * b).clamp(0.0, 1.0);
    let scale = 1.0 - C1_LUMA_SCURVE_AMOUNT * (1.0 - luma) * (1.0 - 2.0 * luma);
    let curved_luma = (luma * scale).clamp(0.0, 1.0);
    r = (r * scale).clamp(0.0, 1.0);
    g = (g * scale).clamp(0.0, 1.0);
    b = (b * scale).clamp(0.0, 1.0);

    let rg_weight = smoothstep_scalar(0.0, C1_SKIN_EDGE_RAMP, r - g);
    let gb_weight = smoothstep_scalar(0.0, C1_SKIN_EDGE_RAMP, g - b);
    let rel_chroma = (r - b) / r.max(1.0e-4);
    let chroma_weight = smoothstep_scalar(C1_SKIN_CHROMA_MIN, C1_SKIN_CHROMA_LO, rel_chroma)
        * (1.0 - smoothstep_scalar(C1_SKIN_CHROMA_HI, C1_SKIN_CHROMA_MAX, rel_chroma));
    let luma_weight = smoothstep_scalar(C1_SKIN_LUMA_MIN, C1_SKIN_LUMA_LO, curved_luma)
        * (1.0 - smoothstep_scalar(C1_SKIN_LUMA_HI, C1_SKIN_LUMA_MAX, curved_luma));
    let skin_mask = rg_weight * gb_weight * chroma_weight * luma_weight;
    if skin_mask > 0.0 {
        let target_g = crate::constants::clamp_ordered_f32(r * C1_SKIN_GREEN_TARGET_RATIO, b, r);
        let target_b = crate::constants::clamp_ordered_f32(r * C1_SKIN_BLUE_TARGET_RATIO, 0.0, g);
        let blend = skin_mask * C1_SKIN_UNIFORMITY_BLEND;
        g += (target_g - g) * blend;
        b += (target_b - b) * blend;
    }
    if curved_luma > C1_HIGHLIGHT_DESAT_START {
        let t = ((curved_luma - C1_HIGHLIGHT_DESAT_START) / (1.0 - C1_HIGHLIGHT_DESAT_START))
            .clamp(0.0, 1.0);
        let desat = 1.0 - C1_HIGHLIGHT_DESAT_STRENGTH * t * t;
        r = curved_luma + (r - curved_luma) * desat;
        g = curved_luma + (g - curved_luma) * desat;
        b = curved_luma + (b - curved_luma) * desat;
    }
    sanitize_rgb_out([r, g, b])
}

/// Applies chemical cross-processing transfer function to an RGB triple in post-tonemap display-referred space.
#[must_use]
pub fn apply_cross_process_cpu(rgb: [f32; 3], mode: CrossProcessMode) -> [f32; 3] {
    let clean = sanitize_rgb_out(rgb);

    match mode {
        CrossProcessMode::None => clean,
        CrossProcessMode::E6InC41 => apply_gamma_gain_sat_cpu(
            clean,
            [E6_C41_GAMMA_R, E6_C41_GAMMA_G, E6_C41_GAMMA_B],
            [E6_C41_GAIN_R, E6_C41_GAIN_G, E6_C41_GAIN_B],
            E6_C41_SAT_BOOST,
        ),
        CrossProcessMode::C41InE6 => apply_gamma_gain_sat_cpu(
            clean,
            [C41_E6_GAMMA_R, C41_E6_GAMMA_G, C41_E6_GAMMA_B],
            [C41_E6_GAIN_R, C41_E6_GAIN_G, C41_E6_GAIN_B],
            C41_E6_SAT_SCALE,
        ),
        CrossProcessMode::ColorChrome => apply_color_chrome_cpu(clean, false),
        CrossProcessMode::ColorChromeBlue => apply_color_chrome_cpu(clean, true),
        CrossProcessMode::LumaSkinPro => apply_c1_luma_skin_uniformity_cpu(clean),
    }
}
