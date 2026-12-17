//! Canonical film stock color matrices, pro sensitometry, and [`FilmStockPreset`] definitions.

use super::{FilmStockCategory, FilmStockId, FilmStockPreset, StockSensitometry};
use crate::{color_science::toning::DarkroomToner, recipe::FilmRecipe};

const COLOR_MATRIX_3X3_NOSTALGIC_SUN: [[f32; 3]; 3] = [
    [1.065, -0.035, -0.030],
    [-0.015, 1.040, -0.025],
    [-0.030, -0.025, 1.055],
];

const COLOR_MATRIX_3X3_GOLDEN_200: [[f32; 3]; 3] = [
    [1.08, -0.04, -0.04],
    [-0.02, 1.04, -0.02],
    [-0.025, -0.035, 1.06],
];

const COLOR_MATRIX_3X3_VIVID_400: [[f32; 3]; 3] = [
    [1.085, -0.050, -0.035],
    [-0.055, 1.110, -0.055],
    [-0.025, -0.050, 1.075],
];

const COLOR_MATRIX_3X3_CHROME_64: [[f32; 3]; 3] = [
    [1.065, -0.035, -0.030],
    [0.005, 1.015, -0.020],
    [-0.015, -0.035, 1.050],
];

const COLOR_MATRIX_3X3_SUNDAY_MORNING: [[f32; 3]; 3] = [
    [1.03, -0.015, -0.015],
    [-0.01, 1.025, -0.015],
    [-0.015, -0.015, 1.03],
];

const COLOR_MATRIX_3X3_TUNGSTEN_800T: [[f32; 3]; 3] = [
    [1.00, 0.00, 0.00],
    [-0.02, 1.04, -0.02],
    [-0.045, -0.065, 1.11],
];

const COLOR_MATRIX_3X3_COMPACT_CCD: [[f32; 3]; 3] = [
    [1.070, -0.045, -0.025],
    [-0.020, 1.035, -0.015],
    [-0.015, -0.055, 1.070],
];

const COLOR_MATRIX_3X3_STREET_NEG: [[f32; 3]; 3] = [
    [1.055, -0.030, -0.025],
    [-0.020, 1.035, -0.015],
    [-0.025, -0.020, 1.045],
];

const fn mono_matrix_3x3(weights: [f32; 3]) -> [[f32; 3]; 3] {
    [weights, weights, weights]
}

const COLOR_MATRIX_3X3_IRON_AND_SILVER: [[f32; 3]; 3] = mono_matrix_3x3([0.52, 0.42, 0.06]);
const COLOR_MATRIX_3X3_CLASSIC_BW: [[f32; 3]; 3] = mono_matrix_3x3([0.299, 0.587, 0.114]);
const COLOR_MATRIX_3X3_FADED_NEWSPRINT: [[f32; 3]; 3] = mono_matrix_3x3([0.33, 0.59, 0.08]);

// Calibrated stock intrinsic default EV & rangefinder AWB shifts (S59.1 / S74.1)
const NOSTALGIC_SUN_DEFAULT_EV: f32 = 0.34;
const NOSTALGIC_SUN_AWB_SHIFT_K: f32 = 215.0;
const NOSTALGIC_SUN_AWB_SHIFT_TINT: f32 = 1.5;

const GOLDEN_200_DEFAULT_EV: f32 = 0.14;
const GOLDEN_200_AWB_SHIFT_K: f32 = 125.0;
const GOLDEN_200_AWB_SHIFT_TINT: f32 = 0.5;

const SUNDAY_MORNING_DEFAULT_EV: f32 = 0.42;
const SUNDAY_MORNING_AWB_SHIFT_K: f32 = 135.0;
const SUNDAY_MORNING_AWB_SHIFT_TINT: f32 = 1.5;

const CHROME_64_DEFAULT_EV: f32 = -0.14;
const CHROME_64_AWB_SHIFT_K: f32 = 75.0;
const CHROME_64_AWB_SHIFT_TINT: f32 = 0.5;

const VIVID_400_DEFAULT_EV: f32 = 0.12;
const VIVID_400_AWB_SHIFT_K: f32 = 20.0;
const VIVID_400_AWB_SHIFT_TINT: f32 = 0.0;

const TUNGSTEN_800T_DEFAULT_EV: f32 = -0.04;
const TUNGSTEN_800T_AWB_SHIFT_K: f32 = -450.0;
const TUNGSTEN_800T_AWB_SHIFT_TINT: f32 = -2.0;

const COMPACT_CCD_DEFAULT_EV: f32 = 0.24;
const COMPACT_CCD_AWB_SHIFT_K: f32 = -110.0;
const COMPACT_CCD_AWB_SHIFT_TINT: f32 = 0.0;
const COMPACT_CCD_SHOT_NOISE_AMOUNT: f32 = 0.055;
const COMPACT_CCD_SPECULAR_BLOOM_AMOUNT: f32 = 0.08;

const STREET_NEG_DEFAULT_EV: f32 = -0.06;
const STREET_NEG_AWB_SHIFT_K: f32 = -65.0;
const STREET_NEG_AWB_SHIFT_TINT: f32 = 0.5;

const IRON_AND_SILVER_DEFAULT_EV: f32 = -0.08;
const CLASSIC_BW_DEFAULT_EV: f32 = 0.14;
const FADED_NEWSPRINT_DEFAULT_EV: f32 = 0.12;

#[must_use]
const fn color_matrix_3x3_to_vec16(rows: [[f32; 3]; 3]) -> [f32; 16] {
    [
        rows[0][0], rows[0][1], rows[0][2], 0.0, //
        rows[1][0], rows[1][1], rows[1][2], 0.0, //
        rows[2][0], rows[2][1], rows[2][2], 0.0, //
        0.0, 0.0, 0.0, 1.0, //
    ]
}

const fn stock_sens(
    agx_inset_strength: f32,
    (color_chrome_strength, color_chrome_blue): (f32, f32),
    (luma_detail_preserve, eberhard_acutance, dir_coupler_strength): (f32, f32, f32),
    halation_tint: [f32; 3],
) -> StockSensitometry {
    StockSensitometry {
        agx_inset_strength,
        color_chrome_strength,
        color_chrome_blue,
        luma_detail_preserve,
        eberhard_acutance,
        halation_tint,
        format_gauge: super::FilmFormatGauge::FullFrame35mm,
        dir_coupler_strength,
        sensor_model: super::SensorEmulsionModel::FilmEmulsion,
    }
}

/// Returns the calibrated physical [`StockSensitometry`] for `stock`.
#[must_use]
pub const fn sensitometry_for_stock(stock: FilmStockId) -> StockSensitometry {
    match stock {
        FilmStockId::Standard => {
            stock_sens(0.85, (0.00, 0.00), (0.86, 0.00, 0.00), [1.0, 0.28, 0.05])
        }
        FilmStockId::NostalgicSun => {
            stock_sens(0.76, (0.06, 0.05), (0.86, 0.08, 0.08), [1.0, 0.32, 0.06])
        }
        FilmStockId::Golden200 => {
            stock_sens(0.86, (0.08, 0.06), (0.86, 0.10, 0.08), [1.0, 0.30, 0.05])
        }
        FilmStockId::StreetNeg => {
            stock_sens(0.74, (0.15, 0.12), (0.90, 0.18, 0.13), [1.0, 0.28, 0.05])
        }
        FilmStockId::Vivid400 => {
            stock_sens(0.80, (0.18, 0.18), (0.88, 0.16, 0.10), [1.0, 0.24, 0.04])
        }
        FilmStockId::Chrome64 => {
            stock_sens(0.68, (0.20, 0.14), (0.92, 0.20, 0.13), [1.0, 0.20, 0.02])
        }
        FilmStockId::SundayMorning => StockSensitometry {
            format_gauge: super::FilmFormatGauge::Medium6x7,
            ..stock_sens(0.78, (0.04, 0.03), (0.80, 0.04, 0.00), [1.0, 0.38, 0.09])
        },
        FilmStockId::Tungsten800T => {
            stock_sens(0.70, (0.12, 0.14), (0.84, 0.12, 0.09), [1.0, 0.20, 0.02])
        }
        FilmStockId::CompactCcd => StockSensitometry {
            sensor_model: super::SensorEmulsionModel::CompactCcd2005,
            ..stock_sens(0.42, (0.03, 0.12), (0.95, 0.24, 0.00), [1.0, 0.24, 0.04])
        },
        FilmStockId::IronAndSilver => {
            stock_sens(0.75, (0.00, 0.00), (0.92, 0.24, 0.00), [1.0, 1.00, 1.00])
        }
        FilmStockId::ClassicBw => {
            stock_sens(0.78, (0.00, 0.00), (0.92, 0.14, 0.00), [1.0, 1.00, 1.00])
        }
        FilmStockId::FadedNewsprint => {
            stock_sens(0.84, (0.00, 0.00), (0.82, 0.10, 0.00), [1.0, 0.96, 0.88])
        }
    }
}

/// Returns the canonical [`FilmStockPreset`] for a given [`FilmStockId`].
#[must_use]
pub fn preset_for_stock(stock: FilmStockId) -> FilmStockPreset {
    match stock {
        FilmStockId::Standard
        | FilmStockId::NostalgicSun
        | FilmStockId::Golden200
        | FilmStockId::StreetNeg => preset_for_negative_color_stock(stock),
        FilmStockId::Vivid400 | FilmStockId::Chrome64 => preset_for_slide_chrome_stock(stock),
        FilmStockId::SundayMorning | FilmStockId::Tungsten800T => {
            preset_for_instant_and_cinema_stock(stock)
        }
        FilmStockId::CompactCcd => compact_ccd_preset(),
        FilmStockId::IronAndSilver | FilmStockId::ClassicBw | FilmStockId::FadedNewsprint => {
            preset_for_bw_stock(stock)
        }
    }
}

fn nostalgic_sun_preset() -> FilmStockPreset {
    FilmStockPreset {
        id: FilmStockId::NostalgicSun,
        slug: FilmStockId::NostalgicSun.id_str().to_string(),
        name: FilmStockId::NostalgicSun.display_name().to_string(),
        code: FilmStockId::NostalgicSun.short_code().to_string(),
        tagline: "Warm amber negative with lifted shadows & gold tones".to_string(),
        category: FilmStockCategory::ColorNegative,
        iso_native: 160,
        characteristic_summary:
            "Amber color matrix, warm shadow split-toning, soft highlight compression, organic grain."
                .to_string(),
        accent_hex: 0x00F5_9E0B,
        lut_asset_name: None,
        recipe: FilmRecipe {
            name: "Nostalgic Sun".to_string(),
            description: FilmStockId::NostalgicSun.explanation().to_string(),
            film_stock: Some(FilmStockId::NostalgicSun),
            iso: 160,
            default_exposure_ev: NOSTALGIC_SUN_DEFAULT_EV,
            exposure_compensation: NOSTALGIC_SUN_DEFAULT_EV,
            awb_shift_kelvin: NOSTALGIC_SUN_AWB_SHIFT_K,
            awb_shift_tint: NOSTALGIC_SUN_AWB_SHIFT_TINT,
            color_matrix: color_matrix_3x3_to_vec16(COLOR_MATRIX_3X3_NOSTALGIC_SUN).to_vec(),
            curves_midpoint: 0.494,
            curves_toe_r: 0.020,
            curves_toe_g: 0.028,
            curves_toe_b: 0.044,
            curves_shoulder_r: 0.018,
            curves_shoulder_g: 0.010,
            curves_shoulder_b: -0.026,
            hd_toe: 0.04,
            hd_shoulder: -0.06,
            vignette_amount: 0.06,
            denoise_chroma: 0.05,
            denoise_luma: 0.0,
            grain_amount: 0.075,
            grain_roughness: 0.26,
            grain_color_correlation: 0.86,
            light_leak_intensity: 0.0,
            halation_amount: 0.03,
            diffusion_amount: 0.02,
            defringe_amount: 0.12,
            moire_suppression: 0.0,
            saturation: 1.15,
            contrast: 0.96,
            clarity: 0.04,
            sharpening: 0.07,
            split_shadow_hue: 34.0,
            split_shadow_saturation: 0.07,
            split_highlight_hue: 42.0,
            split_highlight_saturation: 0.10,
            split_balance: 0.10,
            hsl_hue_yellow: 1.5,
            hsl_hue_green: 6.0,
            hsl_hue_blue: -3.0,
            hsl_sat_reds: 0.16,
            hsl_lum_reds: 0.10,
            hsl_sat_oranges: 0.15,
            hsl_lum_oranges: 0.14,
            hsl_sat_yellows: 0.26,
            hsl_lum_yellows: 0.14,
            hsl_sat_greens: -0.38,
            hsl_lum_greens: 0.22,
            hsl_sat_cyans: 0.38,
            hsl_lum_cyans: 0.16,
            hsl_sat_blues: -0.26,
            hsl_lum_blues: 0.16,
            hsl_sat_purples: 0.12,
            hsl_sat_magentas: 0.10,
            ..FilmRecipe::default()
        },
    }
}

fn golden_200_preset() -> FilmStockPreset {
    FilmStockPreset {
        id: FilmStockId::Golden200,
        slug: FilmStockId::Golden200.id_str().to_string(),
        name: FilmStockId::Golden200.display_name().to_string(),
        code: FilmStockId::Golden200.short_code().to_string(),
        tagline: "Sunny daylight negative with warm golden skin tones".to_string(),
        category: FilmStockCategory::ColorNegative,
        iso_native: 200,
        characteristic_summary:
            "Warm daylight balance, golden-amber skin tones, classic consumer 35mm grain structure."
                .to_string(),
        accent_hex: 0x00FB_BF24,
        lut_asset_name: Some("luts/golden_200.cube".to_string()),
        recipe: FilmRecipe {
            name: "Golden 200".to_string(),
            description: FilmStockId::Golden200.explanation().to_string(),
            film_stock: Some(FilmStockId::Golden200),
            iso: 200,
            default_exposure_ev: GOLDEN_200_DEFAULT_EV,
            exposure_compensation: GOLDEN_200_DEFAULT_EV,
            awb_shift_kelvin: GOLDEN_200_AWB_SHIFT_K,
            awb_shift_tint: GOLDEN_200_AWB_SHIFT_TINT,
            color_matrix: color_matrix_3x3_to_vec16(COLOR_MATRIX_3X3_GOLDEN_200).to_vec(),
            curves_midpoint: 0.496,
            curves_toe_r: 0.018,
            curves_toe_b: -0.018,
            curves_shoulder_r: 0.014,
            curves_shoulder_g: 0.002,
            curves_shoulder_b: -0.016,
            hd_toe: -0.02,
            hd_shoulder: -0.03,
            vignette_amount: 0.06,
            halation_amount: 0.02,
            defringe_amount: 0.12,
            moire_suppression: 0.0,
            denoise_chroma: 0.05,
            grain_amount: 0.14,
            grain_roughness: 0.42,
            grain_color_correlation: 0.82,
            saturation: 1.12,
            contrast: 1.05,
            clarity: 0.06,
            sharpening: 0.10,
            split_shadow_hue: 42.0,
            split_shadow_saturation: 0.115,
            split_highlight_hue: 44.0,
            split_highlight_saturation: 0.065,
            hsl_hue_yellow: -6.0,
            hsl_hue_green: -4.0,
            hsl_hue_blue: -3.5,
            hsl_sat_reds: 0.04,
            hsl_lum_reds: 0.04,
            hsl_sat_oranges: 0.03,
            hsl_lum_oranges: 0.06,
            hsl_sat_yellows: 0.22,
            hsl_lum_yellows: 0.10,
            hsl_sat_greens: 0.04,
            hsl_lum_greens: 0.04,
            hsl_sat_cyans: 0.04,
            hsl_lum_cyans: 0.05,
            hsl_sat_blues: -0.14,
            hsl_lum_blues: 0.06,
            ..FilmRecipe::default()
        },
    }
}

fn street_neg_preset() -> FilmStockPreset {
    FilmStockPreset {
        id: FilmStockId::StreetNeg,
        slug: FilmStockId::StreetNeg.id_str().to_string(),
        name: FilmStockId::StreetNeg.display_name().to_string(),
        code: FilmStockId::StreetNeg.short_code().to_string(),
        tagline: "Crisp street color negative with slate-teal shadows & terracotta reds"
            .to_string(),
        category: FilmStockCategory::ColorNegative,
        iso_native: 160,
        characteristic_summary:
            "Crisp street micro-contrast, cool slate-teal shadows, brick-terracotta reds, muted foliage greens, fine 35mm grain."
                .to_string(),
        accent_hex: 0x0014_B8A6,
        lut_asset_name: None,
        recipe: FilmRecipe {
            name: "Street Neg".to_string(),
            description: FilmStockId::StreetNeg.explanation().to_string(),
            film_stock: Some(FilmStockId::StreetNeg),
            iso: 160,
            default_exposure_ev: STREET_NEG_DEFAULT_EV,
            exposure_compensation: STREET_NEG_DEFAULT_EV,
            awb_shift_kelvin: STREET_NEG_AWB_SHIFT_K,
            awb_shift_tint: STREET_NEG_AWB_SHIFT_TINT,
            color_matrix: color_matrix_3x3_to_vec16(COLOR_MATRIX_3X3_STREET_NEG).to_vec(),
            curves_midpoint: 0.500,
            curves_toe_r: -0.012,
            curves_toe_g: 0.006,
            curves_toe_b: 0.006,
            curves_shoulder_r: 0.018,
            curves_shoulder_g: 0.0,
            curves_shoulder_b: -0.018,
            hd_toe: 0.0,
            hd_shoulder: -0.045,
            vignette_amount: 0.06,
            denoise_chroma: 0.05,
            denoise_luma: 0.0,
            grain_amount: 0.185,
            grain_roughness: 0.50,
            grain_color_correlation: 0.86,
            halation_amount: 0.04,
            diffusion_amount: 0.0,
            defringe_amount: 0.12,
            moire_suppression: 0.0,
            saturation: 1.10,
            contrast: 1.14,
            clarity: 0.14,
            sharpening: 0.14,
            split_shadow_hue: 198.0,
            split_shadow_saturation: 0.15,
            split_highlight_hue: 28.0,
            split_highlight_saturation: 0.075,
            split_balance: -0.15,
            hsl_hue_green: 18.0,
            hsl_hue_aqua: -12.0,
            hsl_hue_blue: -18.0,
            hsl_sat_reds: 0.18,
            hsl_lum_reds: 0.06,
            hsl_sat_oranges: 0.16,
            hsl_lum_oranges: 0.05,
            hsl_sat_yellows: -0.24,
            hsl_lum_yellows: -0.06,
            hsl_sat_greens: -0.32,
            hsl_lum_greens: -0.14,
            hsl_sat_cyans: 0.26,
            hsl_lum_cyans: -0.09,
            hsl_sat_blues: 0.20,
            hsl_lum_blues: -0.11,
            hsl_sat_purples: -0.205,
            hsl_lum_purples: -0.039,
            hsl_sat_magentas: -0.142,
            hsl_lum_magentas: -0.024,
            ..FilmRecipe::default()
        },
    }
}

fn preset_for_negative_color_stock(stock: FilmStockId) -> FilmStockPreset {
    match stock {
        FilmStockId::NostalgicSun => nostalgic_sun_preset(),
        FilmStockId::Golden200 => golden_200_preset(),
        FilmStockId::StreetNeg => street_neg_preset(),
        _ => standard_neutral_preset(),
    }
}

fn standard_neutral_preset() -> FilmStockPreset {
    FilmStockPreset {
        id: FilmStockId::Standard,
        slug: FilmStockId::Standard.id_str().to_string(),
        name: FilmStockId::Standard.display_name().to_string(),
        code: FilmStockId::Standard.short_code().to_string(),
        tagline: "True-to-life color with natural highlight rolloff".to_string(),
        category: FilmStockCategory::StandardNeutral,
        iso_native: 100,
        characteristic_summary:
            "True-to-life color rendition, linear contrast response, zero synthetic grain."
                .to_string(),
        accent_hex: 0x00D4_D4D8,
        lut_asset_name: None,
        recipe: FilmRecipe {
            name: "Standard".to_string(),
            description: FilmStockId::Standard.explanation().to_string(),
            film_stock: Some(FilmStockId::Standard),
            iso: 100,
            ..FilmRecipe::default()
        },
    }
}

fn preset_for_slide_chrome_stock(stock: FilmStockId) -> FilmStockPreset {
    match stock {
        FilmStockId::Vivid400 => preset_for_vivid_400(),
        _ => preset_for_chrome_64(),
    }
}

fn preset_for_vivid_400() -> FilmStockPreset {
    FilmStockPreset {
        id: FilmStockId::Vivid400,
        slug: FilmStockId::Vivid400.id_str().to_string(),
        name: FilmStockId::Vivid400.display_name().to_string(),
        code: FilmStockId::Vivid400.short_code().to_string(),
        tagline: "Vibrant slide chrome with deep blacks & lush greens".to_string(),
        category: FilmStockCategory::SlideChrome,
        iso_native: 400,
        characteristic_summary:
            "Steep S-curve contrast, vibrant blues and greens, protected skin tones, ultra-fine grain."
                .to_string(),
        accent_hex: 0x0010_B981,
        lut_asset_name: None,
        recipe: FilmRecipe {
            name: "Vivid 400".to_string(),
            description: FilmStockId::Vivid400.explanation().to_string(),
            film_stock: Some(FilmStockId::Vivid400),
            iso: 400,
            default_exposure_ev: VIVID_400_DEFAULT_EV,
            exposure_compensation: VIVID_400_DEFAULT_EV,
            awb_shift_kelvin: VIVID_400_AWB_SHIFT_K,
            awb_shift_tint: VIVID_400_AWB_SHIFT_TINT,
            color_matrix: color_matrix_3x3_to_vec16(COLOR_MATRIX_3X3_VIVID_400).to_vec(),
            curves_midpoint: 0.484,
            curves_toe_b: 0.03,
            curves_shoulder_r: -0.01,
            curves_shoulder_g: 0.03,
            curves_shoulder_b: 0.03,
            hd_toe: 0.05,
            hd_shoulder: 0.06,
            vignette_amount: 0.05,
            defringe_amount: 0.12,
            moire_suppression: 0.0,
            denoise_chroma: 0.04,
            grain_amount: 0.045,
            grain_roughness: 0.22,
            grain_color_correlation: 0.90,
            saturation: 1.12,
            contrast: 1.11,
            clarity: 0.12,
            sharpening: 0.14,
            split_shadow_hue: 232.0,
            split_shadow_saturation: 0.07,
            split_highlight_hue: 48.0,
            split_highlight_saturation: 0.03,
            split_balance: 0.08,
            hsl_hue_red: 1.0,
            hsl_hue_green: -4.0,
            hsl_hue_blue: 2.0,
            hsl_sat_reds: 0.02,
            hsl_lum_reds: 0.02,
            hsl_sat_oranges: -0.08,
            hsl_lum_oranges: 0.02,
            hsl_sat_yellows: 0.12,
            hsl_lum_yellows: 0.06,
            hsl_sat_greens: 0.15,
            hsl_lum_greens: -0.08,
            hsl_sat_cyans: 0.20,
            hsl_lum_cyans: -0.08,
            hsl_sat_blues: 0.08,
            hsl_lum_blues: -0.12,
            hsl_sat_purples: -0.06,
            hsl_sat_magentas: -0.02,
            ..FilmRecipe::default()
        },
    }
}

fn preset_for_chrome_64() -> FilmStockPreset {
    FilmStockPreset {
        id: FilmStockId::Chrome64,
        slug: FilmStockId::Chrome64.id_str().to_string(),
        name: FilmStockId::Chrome64.display_name().to_string(),
        code: FilmStockId::Chrome64.short_code().to_string(),
        tagline: "Archival slide with rich crimson reds & crisp detail".to_string(),
        category: FilmStockCategory::SlideChrome,
        iso_native: 64,
        characteristic_summary:
            "High micro-contrast clarity, deep archival reds and natural skin tones, tight highlight shoulder."
                .to_string(),
        accent_hex: 0x00EF_4444,
        lut_asset_name: Some("luts/chrome_64.cube".to_string()),
        recipe: FilmRecipe {
            name: "Chrome 64".to_string(),
            description: FilmStockId::Chrome64.explanation().to_string(),
            film_stock: Some(FilmStockId::Chrome64),
            iso: 64,
            default_exposure_ev: CHROME_64_DEFAULT_EV,
            exposure_compensation: CHROME_64_DEFAULT_EV,
            awb_shift_kelvin: CHROME_64_AWB_SHIFT_K,
            awb_shift_tint: CHROME_64_AWB_SHIFT_TINT,
            color_matrix: color_matrix_3x3_to_vec16(COLOR_MATRIX_3X3_CHROME_64).to_vec(),
            curves_midpoint: 0.496,
            curves_shoulder_r: 0.016,
            curves_shoulder_g: 0.0,
            curves_shoulder_b: -0.016,
            hd_toe: 0.03,
            hd_shoulder: 0.08,
            vignette_amount: 0.06,
            defringe_amount: 0.12,
            moire_suppression: 0.0,
            denoise_chroma: 0.04,
            grain_amount: 0.04,
            grain_roughness: 0.18,
            grain_color_correlation: 0.93,
            saturation: 1.02,
            contrast: 1.14,
            clarity: 0.14,
            sharpening: 0.16,
            split_shadow_hue: 215.0,
            split_shadow_saturation: 0.10,
            split_highlight_hue: 38.0,
            split_highlight_saturation: 0.09,
            split_balance: 0.10,
            hsl_hue_green: -7.0,
            hsl_hue_blue: 2.0,
            hsl_sat_reds: 0.20,
            hsl_lum_reds: -0.12,
            hsl_sat_oranges: -0.14,
            hsl_lum_oranges: 0.02,
            hsl_sat_yellows: 0.16,
            hsl_lum_yellows: -0.04,
            hsl_sat_greens: -0.42,
            hsl_lum_greens: 0.12,
            hsl_sat_cyans: -0.32,
            hsl_lum_cyans: 0.08,
            hsl_sat_blues: -0.32,
            hsl_lum_blues: -0.10,
            hsl_sat_purples: -0.14,
            hsl_sat_magentas: -0.06,
            ..FilmRecipe::default()
        },
    }
}

fn preset_for_instant_and_cinema_stock(stock: FilmStockId) -> FilmStockPreset {
    match stock {
        FilmStockId::SundayMorning => sunday_morning_preset(),
        _ => tungsten_800t_preset(),
    }
}

fn sunday_morning_preset() -> FilmStockPreset {
    FilmStockPreset {
        id: FilmStockId::SundayMorning,
        slug: FilmStockId::SundayMorning.id_str().to_string(),
        name: FilmStockId::SundayMorning.display_name().to_string(),
        code: FilmStockId::SundayMorning.short_code().to_string(),
        tagline: "Airy pastel instant film with soft highlight bloom".to_string(),
        category: FilmStockCategory::InstantPrint,
        iso_native: 800,
        characteristic_summary:
            "Soft low-contrast toe, warm highlight bloom, gentle optical diffusion, creamy pastels."
                .to_string(),
        accent_hex: 0x00F4_72B6,
        lut_asset_name: None,
        recipe: FilmRecipe {
            name: "Sunday Morning".to_string(),
            description: FilmStockId::SundayMorning.explanation().to_string(),
            film_stock: Some(FilmStockId::SundayMorning),
            iso: 800,
            default_exposure_ev: SUNDAY_MORNING_DEFAULT_EV,
            exposure_compensation: SUNDAY_MORNING_DEFAULT_EV,
            awb_shift_kelvin: SUNDAY_MORNING_AWB_SHIFT_K,
            awb_shift_tint: SUNDAY_MORNING_AWB_SHIFT_TINT,
            color_matrix: color_matrix_3x3_to_vec16(COLOR_MATRIX_3X3_SUNDAY_MORNING).to_vec(),
            curves_midpoint: 0.494,
            curves_toe_r: 0.015,
            curves_toe_g: 0.016,
            curves_toe_b: 0.015,
            curves_shoulder_r: 0.014,
            curves_shoulder_g: 0.008,
            curves_shoulder_b: -0.014,
            hd_toe: 0.03,
            hd_shoulder: -0.05,
            vignette_amount: 0.06,
            denoise_chroma: 0.05,
            denoise_luma: 0.0,
            grain_amount: 0.085,
            grain_roughness: 0.25,
            grain_color_correlation: 0.83,
            light_leak_intensity: 0.0,
            saturation: 0.96,
            contrast: 0.92,
            clarity: -0.02,
            sharpening: 0.04,
            halation_amount: 0.08,
            diffusion_amount: 0.09,
            defringe_amount: 0.10,
            moire_suppression: 0.0,
            split_shadow_hue: 250.0,
            split_shadow_saturation: 0.06,
            split_highlight_hue: 36.0,
            split_highlight_saturation: 0.09,
            hsl_hue_green: 2.0,
            hsl_hue_aqua: -2.0,
            hsl_sat_reds: -0.02,
            hsl_lum_reds: 0.06,
            hsl_sat_oranges: 0.04,
            hsl_lum_oranges: 0.06,
            hsl_sat_yellows: 0.10,
            hsl_lum_yellows: 0.08,
            hsl_sat_greens: -0.04,
            hsl_lum_greens: 0.08,
            hsl_sat_blues: -0.14,
            hsl_lum_blues: 0.10,
            ..FilmRecipe::default()
        },
    }
}

fn tungsten_800t_preset() -> FilmStockPreset {
    FilmStockPreset {
        id: FilmStockId::Tungsten800T,
        slug: FilmStockId::Tungsten800T.id_str().to_string(),
        name: FilmStockId::Tungsten800T.display_name().to_string(),
        code: FilmStockId::Tungsten800T.short_code().to_string(),
        tagline: "Cinema tungsten with red halation & cool teal shadows".to_string(),
        category: FilmStockCategory::CinemaTungsten,
        iso_native: 800,
        characteristic_summary:
            "Cool tungsten shadow balance, red/orange highlight halation, teal-amber split toning."
                .to_string(),
        accent_hex: 0x0038_BDF8,
        lut_asset_name: None,
        recipe: FilmRecipe {
            name: "Tungsten 800T".to_string(),
            description: FilmStockId::Tungsten800T.explanation().to_string(),
            film_stock: Some(FilmStockId::Tungsten800T),
            iso: 800,
            default_exposure_ev: TUNGSTEN_800T_DEFAULT_EV,
            exposure_compensation: TUNGSTEN_800T_DEFAULT_EV,
            awb_shift_kelvin: TUNGSTEN_800T_AWB_SHIFT_K,
            awb_shift_tint: TUNGSTEN_800T_AWB_SHIFT_TINT,
            color_matrix: color_matrix_3x3_to_vec16(COLOR_MATRIX_3X3_TUNGSTEN_800T).to_vec(),
            curves_midpoint: 0.504,
            curves_toe_r: 0.04,
            curves_toe_g: 0.0,
            curves_toe_b: -0.04,
            curves_shoulder_r: -0.02,
            curves_shoulder_b: 0.04,
            hd_toe: 0.03,
            hd_shoulder: -0.02,
            vignette_amount: 0.06,
            denoise_chroma: 0.06,
            grain_amount: 0.089,
            grain_roughness: 0.44,
            grain_color_correlation: 0.88,
            saturation: 1.15,
            contrast: 1.07,
            clarity: 0.06,
            sharpening: 0.09,
            halation_amount: 0.26,
            diffusion_amount: 0.05,
            defringe_amount: 0.12,
            moire_suppression: 0.0,
            split_shadow_hue: 214.0,
            split_shadow_saturation: 0.12,
            split_highlight_hue: 216.0,
            split_highlight_saturation: 0.06,
            split_balance: -0.06,
            hsl_sat_reds: 0.08,
            hsl_lum_reds: 0.02,
            hsl_sat_oranges: 0.02,
            hsl_lum_oranges: 0.01,
            hsl_sat_yellows: -0.14,
            hsl_lum_yellows: -0.06,
            hsl_sat_greens: -0.04,
            hsl_lum_greens: 0.04,
            hsl_sat_cyans: 0.06,
            hsl_lum_cyans: 0.08,
            hsl_sat_blues: 0.08,
            hsl_lum_blues: 0.08,
            ..FilmRecipe::default()
        },
    }
}

fn compact_ccd_preset() -> FilmStockPreset {
    FilmStockPreset {
        id: FilmStockId::CompactCcd,
        slug: FilmStockId::CompactCcd.id_str().to_string(),
        name: FilmStockId::CompactCcd.display_name().to_string(),
        code: FilmStockId::CompactCcd.short_code().to_string(),
        tagline: "Crisp 2000s pocket CCD with snappy contrast & clean blues".to_string(),
        category: FilmStockCategory::CompactDigital,
        iso_native: 200,
        characteristic_summary:
            "Punchy early-digital CCD primary matrix, pearly neutral highlights, luminous skies, crisp micro-acutance, minimal luminance texture."
                .to_string(),
        accent_hex: 0x0060_A5FA,
        lut_asset_name: None,
        recipe: FilmRecipe {
            name: "Digicam '05".to_string(),
            description: FilmStockId::CompactCcd.explanation().to_string(),
            film_stock: Some(FilmStockId::CompactCcd),
            iso: 200,
            default_exposure_ev: COMPACT_CCD_DEFAULT_EV,
            exposure_compensation: COMPACT_CCD_DEFAULT_EV,
            awb_shift_kelvin: COMPACT_CCD_AWB_SHIFT_K,
            awb_shift_tint: COMPACT_CCD_AWB_SHIFT_TINT,
            color_matrix: color_matrix_3x3_to_vec16(COLOR_MATRIX_3X3_COMPACT_CCD).to_vec(),
            curves_midpoint: 0.498,
            curves_toe_r: 0.0,
            curves_toe_g: 0.0,
            curves_toe_b: 0.0,
            curves_shoulder_r: 0.0,
            curves_shoulder_g: 0.0,
            curves_shoulder_b: 0.0,
            hd_toe: 0.04,
            hd_shoulder: 0.05,
            vignette_amount: 0.04,
            denoise_chroma: 0.06,
            denoise_luma: 0.0,
            grain_amount: COMPACT_CCD_SHOT_NOISE_AMOUNT,
            grain_roughness: 0.12,
            grain_color_correlation: 0.72,
            halation_amount: 0.0,
            diffusion_amount: COMPACT_CCD_SPECULAR_BLOOM_AMOUNT,
            defringe_amount: 0.14,
            moire_suppression: 0.0,
            saturation: 1.05,
            contrast: 1.13,
            clarity: 0.20,
            sharpening: 0.26,
            split_shadow_hue: 212.0,
            split_shadow_saturation: 0.055,
            split_highlight_hue: 0.0,
            split_highlight_saturation: 0.0,
            split_balance: 0.0,
            hsl_hue_red: -2.0,
            hsl_hue_green: 2.0,
            hsl_hue_aqua: -4.0,
            hsl_hue_blue: -8.0,
            hsl_sat_reds: 0.16,
            hsl_lum_reds: 0.05,
            hsl_sat_oranges: -0.04,
            hsl_lum_oranges: 0.04,
            hsl_sat_yellows: 0.12,
            hsl_lum_yellows: 0.06,
            hsl_sat_greens: -0.06,
            hsl_lum_greens: 0.04,
            hsl_sat_cyans: 0.26,
            hsl_lum_cyans: 0.12,
            hsl_sat_blues: 0.22,
            hsl_lum_blues: 0.10,
            hsl_sat_purples: 0.04,
            hsl_sat_magentas: 0.04,
            ..FilmRecipe::default()
        },
    }
}

fn preset_for_bw_stock(stock: FilmStockId) -> FilmStockPreset {
    match stock {
        FilmStockId::IronAndSilver => iron_and_silver_preset(),
        FilmStockId::ClassicBw => classic_bw_preset(),
        _ => faded_newsprint_preset(),
    }
}

fn iron_and_silver_preset() -> FilmStockPreset {
    FilmStockPreset {
        id: FilmStockId::IronAndSilver,
        slug: FilmStockId::IronAndSilver.id_str().to_string(),
        name: FilmStockId::IronAndSilver.display_name().to_string(),
        code: FilmStockId::IronAndSilver.short_code().to_string(),
        tagline: "High-contrast silver B&W with red-filter sky depth".to_string(),
        category: FilmStockCategory::BlackAndWhite,
        iso_native: 400,
        characteristic_summary:
            "Red-weighted luminance conversion (0.52R / 0.42G / 0.06B), deep selenium blacks, crisp silver highlights."
                .to_string(),
        accent_hex: 0x009C_A3AF,
        lut_asset_name: Some("luts/classic_bw.cube".to_string()),
        recipe: FilmRecipe {
            name: "Iron & Silver".to_string(),
            description: FilmStockId::IronAndSilver.explanation().to_string(),
            film_stock: Some(FilmStockId::IronAndSilver),
            iso: 400,
            default_exposure_ev: IRON_AND_SILVER_DEFAULT_EV,
            exposure_compensation: IRON_AND_SILVER_DEFAULT_EV,
            color_matrix: color_matrix_3x3_to_vec16(COLOR_MATRIX_3X3_IRON_AND_SILVER).to_vec(),
            curves_midpoint: 0.505,
            hd_toe: 0.09,
            hd_shoulder: 0.11,
            vignette_amount: 0.08,
            defringe_amount: 0.10,
            moire_suppression: 0.0,
            denoise_chroma: 0.04,
            grain_amount: 0.22,
            grain_roughness: 0.56,
            grain_color_correlation: 1.0,
            saturation: 0.0,
            contrast: 1.15,
            clarity: 0.20,
            sharpening: 0.15,
            darkroom_toner: DarkroomToner::Selenium,
            toner_intensity: 0.24,
            toner_balance: -0.30,
            ..FilmRecipe::default()
        },
    }
}

fn classic_bw_preset() -> FilmStockPreset {
    FilmStockPreset {
        id: FilmStockId::ClassicBw,
        slug: FilmStockId::ClassicBw.id_str().to_string(),
        name: FilmStockId::ClassicBw.display_name().to_string(),
        code: FilmStockId::ClassicBw.short_code().to_string(),
        tagline: "Fine-grain panchromatic B&W with smooth midtones".to_string(),
        category: FilmStockCategory::BlackAndWhite,
        iso_native: 100,
        characteristic_summary:
            "Balanced panchromatic luminance weights (0.299R / 0.587G / 0.114B), wide midtone latitude."
                .to_string(),
        accent_hex: 0x00E5_E7EB,
        lut_asset_name: Some("luts/classic_bw.cube".to_string()),
        recipe: FilmRecipe {
            name: "Classic B&W".to_string(),
            description: FilmStockId::ClassicBw.explanation().to_string(),
            film_stock: Some(FilmStockId::ClassicBw),
            iso: 100,
            default_exposure_ev: CLASSIC_BW_DEFAULT_EV,
            exposure_compensation: CLASSIC_BW_DEFAULT_EV,
            color_matrix: color_matrix_3x3_to_vec16(COLOR_MATRIX_3X3_CLASSIC_BW).to_vec(),
            curves_midpoint: 0.505,
            hd_toe: 0.03,
            hd_shoulder: 0.0,
            vignette_amount: 0.05,
            defringe_amount: 0.10,
            moire_suppression: 0.0,
            denoise_chroma: 0.04,
            denoise_luma: 0.0,
            grain_amount: 0.04,
            grain_roughness: 0.18,
            grain_color_correlation: 1.0,
            saturation: 0.0,
            contrast: 1.07,
            clarity: 0.07,
            sharpening: 0.10,
            ..FilmRecipe::default()
        },
    }
}

fn faded_newsprint_preset() -> FilmStockPreset {
    FilmStockPreset {
        id: FilmStockId::FadedNewsprint,
        slug: FilmStockId::FadedNewsprint.id_str().to_string(),
        name: FilmStockId::FadedNewsprint.display_name().to_string(),
        code: FilmStockId::FadedNewsprint.short_code().to_string(),
        tagline: "Matte newsprint B&W with lifted charcoal shadows".to_string(),
        category: FilmStockCategory::BlackAndWhite,
        iso_native: 400,
        characteristic_summary:
            "Matte paper shadow lift, warm platinum-palladium paper tone, compressed paper white point."
                .to_string(),
        accent_hex: 0x00A8_A29E,
        lut_asset_name: Some("luts/m_monochrome.cube".to_string()),
        recipe: FilmRecipe {
            name: "Faded Newsprint".to_string(),
            description: FilmStockId::FadedNewsprint.explanation().to_string(),
            film_stock: Some(FilmStockId::FadedNewsprint),
            iso: 400,
            default_exposure_ev: FADED_NEWSPRINT_DEFAULT_EV,
            exposure_compensation: FADED_NEWSPRINT_DEFAULT_EV,
            color_matrix: color_matrix_3x3_to_vec16(COLOR_MATRIX_3X3_FADED_NEWSPRINT).to_vec(),
            curves_midpoint: 0.49,
            curves_toe_r: -0.03,
            curves_toe_g: -0.03,
            curves_toe_b: -0.02,
            hd_toe: -0.14,
            hd_shoulder: -0.06,
            vignette_amount: 0.08,
            diffusion_amount: 0.03,
            defringe_amount: 0.10,
            moire_suppression: 0.0,
            denoise_chroma: 0.04,
            grain_amount: 0.16,
            grain_roughness: 0.46,
            grain_color_correlation: 1.0,
            saturation: 0.0,
            contrast: 0.91,
            sharpening: 0.07,
            darkroom_toner: DarkroomToner::PlatinumPalladium,
            toner_intensity: 0.44,
            toner_balance: 0.20,
            ..FilmRecipe::default()
        },
    }
}
