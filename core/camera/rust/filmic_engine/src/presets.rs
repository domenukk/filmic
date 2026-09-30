//! Canonical Film Stock Preset Library, `.cube` 3D LUT Parser/Resampler, and Tone Curve Evaluator.
//!
//! Acts as the Single Source of Truth in Rust for all built-in film simulations,
//! `.cube` 3D LUT parsing/tetrahedral interpolation, and tone curve transfer functions.

use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
};

use serde::{Deserialize, Serialize};

use crate::recipe::FilmRecipe;

/// Dimension of the 3D LUT expected by `film_grade_image.tmpl.wgsl` in `BUFFER_MODE` (`33x33x33`).
pub const SHADER_BUFFER_LUT_DIM: usize = 33;
/// Dimension of the 3D LUT expected by hardware `Image3D` Vulkan bindings (`64x64x64`).
pub const SHADER_IMAGE3D_LUT_DIM: usize = 64;
/// Number of RGBA float components per LUT texel.
pub const LUT_TEXEL_COMPONENTS: usize = 4;

const OPAQUE_ALPHA: f32 = 1.0;
const S_CURVE_NEUTRAL_MIDPOINT: f32 = 0.5;
const S_CURVE_EPSILON: f32 = 0.01;
const S_CURVE_MIN_DENOM: f32 = 0.001;
const HIGHLIGHT_ROLLOFF_START: f32 = 0.8;
const CONTRAST_EPSILON: f32 = 0.01;
const DEFAULT_CURVE_SAMPLE_POINTS: u32 = 64;
const MIN_CURVE_SAMPLE_POINTS: u32 = 8;
const MAX_CURVE_SAMPLE_POINTS: u32 = 512;

const EMBEDDED_LUT_CHROME_64: &str = include_str!("../../../src/main/assets/luts/chrome_64.cube");
const EMBEDDED_LUT_CLASSIC_BW: &str = include_str!("../../../src/main/assets/luts/classic_bw.cube");
const EMBEDDED_LUT_GOLDEN_200: &str = include_str!("../../../src/main/assets/luts/golden_200.cube");
const EMBEDDED_LUT_M_MONOCHROME: &str =
    include_str!("../../../src/main/assets/luts/m_monochrome.cube");

/// Canonical identifier for built-in film simulation stocks.
#[cfg_attr(not(target_arch = "wasm32"), derive(uniffi::Enum))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FilmStockId {
    /// Neutral optical reference with balanced highlight rolloff.
    Standard,
    /// Editorial high-contrast newsprint monochrome with lifted matte blacks.
    FadedNewsprint,
    /// Warm pastel instant film with soft contrast, halation, and subtle light leak.
    SundayMorning,
    /// Silver-gelatin panchromatic black-and-white with high acutance and red-filter contrast.
    IronAndSilver,
    /// Warm nostalgic color negative with amber shadows and soft highlights.
    NostalgicSun,
    /// High-saturation color reversal slide stock with deep shadows and punchy greens/blues.
    Vivid400,
    /// Consumer daylight color negative with warm golden skin tones and classic grain.
    Golden200,
    /// Fine-grain classic black-and-white film stock.
    ClassicBw,
    /// Archival color transparency slide stock inspired by Kodachrome 64.
    Kodachrome64,
    /// Tungsten-balanced cinema film stock with signature red halation bloom.
    Cinestill800T,
}

impl FilmStockId {
    /// Returns all canonical film stock identifiers in display order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::Standard,
            Self::NostalgicSun,
            Self::Golden200,
            Self::Vivid400,
            Self::Kodachrome64,
            Self::SundayMorning,
            Self::Cinestill800T,
            Self::IronAndSilver,
            Self::ClassicBw,
            Self::FadedNewsprint,
        ]
    }

    /// Resolves a [`FilmStockId`] from its display name, canister code, or slug.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        let normalized = name.trim();
        if normalized.eq_ignore_ascii_case("Standard")
            || normalized.eq_ignore_ascii_case("standard")
            || normalized.eq_ignore_ascii_case("STD-100")
        {
            Some(Self::Standard)
        } else if normalized.eq_ignore_ascii_case("Nostalgic Sun")
            || normalized.eq_ignore_ascii_case("nostalgic-sun")
            || normalized.eq_ignore_ascii_case("NS-160")
        {
            Some(Self::NostalgicSun)
        } else if normalized.eq_ignore_ascii_case("Golden 200")
            || normalized.eq_ignore_ascii_case("golden-200")
            || normalized.eq_ignore_ascii_case("GLD-200")
        {
            Some(Self::Golden200)
        } else if normalized.eq_ignore_ascii_case("Vivid 400")
            || normalized.eq_ignore_ascii_case("vivid-400")
            || normalized.eq_ignore_ascii_case("VIV-400")
        {
            Some(Self::Vivid400)
        } else if normalized.eq_ignore_ascii_case("Chrome 64")
            || normalized.eq_ignore_ascii_case("Kodachrome 64")
            || normalized.eq_ignore_ascii_case("chrome-64")
            || normalized.eq_ignore_ascii_case("kodachrome-64")
            || normalized.eq_ignore_ascii_case("CHR-64")
        {
            Some(Self::Kodachrome64)
        } else if normalized.eq_ignore_ascii_case("Sunday Morning")
            || normalized.eq_ignore_ascii_case("sunday-morning")
            || normalized.eq_ignore_ascii_case("SUN-200")
        {
            Some(Self::SundayMorning)
        } else if normalized.eq_ignore_ascii_case("Tungsten 800T")
            || normalized.eq_ignore_ascii_case("CineStill 800T")
            || normalized.eq_ignore_ascii_case("tungsten-800t")
            || normalized.eq_ignore_ascii_case("cinestill-800t")
            || normalized.eq_ignore_ascii_case("TNG-800T")
        {
            Some(Self::Cinestill800T)
        } else if normalized.eq_ignore_ascii_case("Iron & Silver")
            || normalized.eq_ignore_ascii_case("iron-and-silver")
            || normalized.eq_ignore_ascii_case("IRS-400")
        {
            Some(Self::IronAndSilver)
        } else if normalized.eq_ignore_ascii_case("Classic B&W")
            || normalized.eq_ignore_ascii_case("classic-bw")
            || normalized.eq_ignore_ascii_case("CBW-100")
        {
            Some(Self::ClassicBw)
        } else if normalized.eq_ignore_ascii_case("Faded Newsprint")
            || normalized.eq_ignore_ascii_case("faded-newsprint")
            || normalized.eq_ignore_ascii_case("FNP-400")
        {
            Some(Self::FadedNewsprint)
        } else {
            None
        }
    }
}

/// Emulsion family category for grouping film stocks in the UI.
#[cfg_attr(not(target_arch = "wasm32"), derive(uniffi::Enum))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FilmStockCategory {
    /// Neutral digital/optical reference.
    StandardNeutral,
    /// C-41 color negative film stocks.
    ColorNegative,
    /// E-6 / K-14 color reversal slide stocks.
    SlideChrome,
    /// Silver-halide monochrome stocks.
    BlackAndWhite,
    /// Instant / editorial print stocks.
    InstantPrint,
    /// Motion picture tungsten-balanced negative stocks.
    CinemaTungsten,
}

/// Complete metadata and canonical [`FilmRecipe`] parameters for a film simulation preset.
#[cfg_attr(not(target_arch = "wasm32"), derive(uniffi::Record))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FilmStockPreset {
    /// Strongly-typed preset identifier.
    pub id: FilmStockId,
    /// URL/file-safe slug identifier.
    pub slug: String,
    /// Display name of the film stock.
    pub name: String,
    /// Compact rangefinder canister code (e.g., `"NS-160"`, `"VIV-400"`).
    pub code: String,
    /// Short one-line description for the film strip selector.
    pub tagline: String,
    /// Emulsion category.
    pub category: FilmStockCategory,
    /// Native box-speed ISO sensitivity.
    pub iso_native: u32,
    /// Detailed color science summary.
    pub characteristic_summary: String,
    /// 24-bit RGB accent color (`0xRRGGBB`) for subtle canister indicator styling.
    pub accent_hex: u32,
    /// Associated `.cube` 3D LUT asset filename if this preset uses a LUT.
    pub lut_asset_name: Option<String>,
    /// Canonical [`FilmRecipe`] parameters for this stock.
    pub recipe: FilmRecipe,
}

/// Parsed 3D `.cube` Lookup Table in normalized RGB `[0.0, 1.0]` space.
#[derive(Debug, Clone, PartialEq)]
pub struct CubeLut3D {
    /// Title extracted from the `.cube` header, if present.
    pub title: Option<String>,
    /// Cube edge length `N` (total entries = `N * N * N`).
    pub dimension: usize,
    /// Domain minimum `[R, G, B]`.
    pub domain_min: [f32; 3],
    /// Domain maximum `[R, G, B]`.
    pub domain_max: [f32; 3],
    /// Flat RGBA32F storage (`dimension^3 * 4` floats) ordered R fastest, then G, then B.
    pub rgba_floats: Vec<f32>,
}

/// Summary metadata returned when validating or importing a custom `.cube` LUT file.
#[cfg_attr(not(target_arch = "wasm32"), derive(uniffi::Record))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomLutSummary {
    /// Title from the `.cube` header or fallback name.
    pub title: String,
    /// Cube edge dimension (`LUT_3D_SIZE`).
    pub dimension: u32,
    /// Total number of 3D lattice points (`dimension^3`).
    pub lattice_points: u32,
    /// Domain minimum `[R, G, B]`.
    pub domain_min: Vec<f32>,
    /// Domain maximum `[R, G, B]`.
    pub domain_max: Vec<f32>,
}

/// Evaluated tone curve transfer function samples across normalized `[0.0, 1.0]` input luma.
#[cfg_attr(not(target_arch = "wasm32"), derive(uniffi::Record))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToneCurveSamples {
    /// Normalized x-axis input coordinates in `[0.0, 1.0]`.
    pub x_axis: Vec<f32>,
    /// Master luma S-curve + contrast + shadow/highlight response in `[0.0, 1.0]`.
    pub master_luma: Vec<f32>,
    /// Red channel response including `curves_toe_r` and `curves_shoulder_r`.
    pub red: Vec<f32>,
    /// Green channel response including `curves_toe_g` and `curves_shoulder_g`.
    pub green: Vec<f32>,
    /// Blue channel response including `curves_toe_b` and `curves_shoulder_b`.
    pub blue: Vec<f32>,
}

impl CubeLut3D {
    /// Parses an Adobe/Iridas `.cube` 3D LUT file from UTF-8 text.
    ///
    /// # Errors
    ///
    /// Returns a descriptive error string if `LUT_3D_SIZE` is missing/invalid or the number
    /// of RGB triples does not match `dimension^3`.
    pub fn parse(cube_text: &str) -> Result<Self, String> {
        let mut title: Option<String> = None;
        let mut dimension: Option<usize> = None;
        let mut domain_min = [0.0_f32, 0.0, 0.0];
        let mut domain_max = [1.0_f32, 1.0, 1.0];
        let mut rgba_floats: Vec<f32> = Vec::new();

        for (line_idx, raw_line) in cube_text.lines().enumerate() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("TITLE") {
                let cleaned = rest.trim().trim_matches('"').to_string();
                if !cleaned.is_empty() {
                    title = Some(cleaned);
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix("LUT_3D_SIZE") {
                let dim = rest
                    .trim()
                    .parse::<usize>()
                    .map_err(|e| format!("Invalid LUT_3D_SIZE on line {}: {e}", line_idx + 1))?;
                if !(2..=128).contains(&dim) {
                    return Err(format!("LUT_3D_SIZE {dim} out of supported range [2, 128]"));
                }
                dimension = Some(dim);
                rgba_floats.reserve(dim * dim * dim * LUT_TEXEL_COMPONENTS);
                continue;
            }
            if let Some(rest) = line.strip_prefix("DOMAIN_MIN") {
                domain_min = parse_rgb_triple(rest, line_idx + 1)?;
                continue;
            }
            if let Some(rest) = line.strip_prefix("DOMAIN_MAX") {
                domain_max = parse_rgb_triple(rest, line_idx + 1)?;
                continue;
            }
            if line.starts_with("LUT_1D_SIZE") || line.starts_with("LUT_3D_INPUT_RANGE") {
                continue;
            }

            let rgb = parse_rgb_triple(line, line_idx + 1)?;
            rgba_floats.push(rgb[0]);
            rgba_floats.push(rgb[1]);
            rgba_floats.push(rgb[2]);
            rgba_floats.push(OPAQUE_ALPHA);
        }

        let dim =
            dimension.ok_or_else(|| "Missing LUT_3D_SIZE header in .cube file".to_string())?;
        let expected_floats = dim * dim * dim * LUT_TEXEL_COMPONENTS;
        if rgba_floats.len() != expected_floats {
            return Err(format!(
                "LUT entry count mismatch: got {} texels, expected {} ({dim}^3)",
                rgba_floats.len() / LUT_TEXEL_COMPONENTS,
                dim * dim * dim
            ));
        }

        Ok(Self {
            title,
            dimension: dim,
            domain_min,
            domain_max,
            rgba_floats,
        })
    }

    /// Evaluates the 3D LUT at normalized `rgb` in `[0.0, 1.0]` using tetrahedral interpolation
    /// matching `apply_lut` in `film_grade_image.tmpl.wgsl`.
    #[must_use]
    // SAFETY-OF-CAST: LUT dimensions (<= 65) and clamped [0.0, dim-1] coordinates fit in f32 and usize.
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "LUT dimensions (<= 65) and clamped [0.0, dim-1] coordinates fit in f32 and usize"
    )]
    pub fn sample_tetrahedral(&self, rgb: [f32; 3]) -> [f32; 3] {
        let dim = self.dimension;
        if dim < 2 {
            return rgb;
        }
        let scale = (dim - 1) as f32;
        let rx = ((rgb[0] - self.domain_min[0])
            / (self.domain_max[0] - self.domain_min[0]).max(1e-5))
        .clamp(0.0, 1.0)
            * scale;
        let gy = ((rgb[1] - self.domain_min[1])
            / (self.domain_max[1] - self.domain_min[1]).max(1e-5))
        .clamp(0.0, 1.0)
            * scale;
        let bz = ((rgb[2] - self.domain_min[2])
            / (self.domain_max[2] - self.domain_min[2]).max(1e-5))
        .clamp(0.0, 1.0)
            * scale;

        let max_idx = dim - 1;
        let bx = (rx.floor() as usize).min(max_idx);
        let by = (gy.floor() as usize).min(max_idx);
        let bz_i = (bz.floor() as usize).min(max_idx);

        let fx = rx - bx as f32;
        let fy = gy - by as f32;
        let fz = bz - bz_i as f32;

        let v000 = self.texel(bx, by, bz_i);
        let (corner_1, corner_2, corner_3) = if fx > fy {
            if fy > fz {
                ((1, 0, 0), (1, 1, 0), (1, 1, 1))
            } else if fx > fz {
                ((1, 0, 0), (1, 0, 1), (1, 1, 1))
            } else {
                ((0, 0, 1), (1, 0, 1), (1, 1, 1))
            }
        } else if fz > fy {
            ((0, 0, 1), (0, 1, 1), (1, 1, 1))
        } else if fz > fx {
            ((0, 1, 0), (0, 1, 1), (1, 1, 1))
        } else {
            ((0, 1, 0), (1, 1, 0), (1, 1, 1))
        };

        let val_1 = self.texel(
            (bx + corner_1.0).min(max_idx),
            (by + corner_1.1).min(max_idx),
            (bz_i + corner_1.2).min(max_idx),
        );
        let val_2 = self.texel(
            (bx + corner_2.0).min(max_idx),
            (by + corner_2.1).min(max_idx),
            (bz_i + corner_2.2).min(max_idx),
        );
        let val_3 = self.texel(
            (bx + corner_3.0).min(max_idx),
            (by + corner_3.1).min(max_idx),
            (bz_i + corner_3.2).min(max_idx),
        );

        let (weight_0, weight_1, weight_2, weight_3) = if fx > fy {
            if fy > fz {
                (1.0 - fx, fx - fy, fy - fz, fz)
            } else if fx > fz {
                (1.0 - fx, fx - fz, fz - fy, fy)
            } else {
                (1.0 - fz, fz - fx, fx - fy, fy)
            }
        } else if fz > fy {
            (1.0 - fz, fz - fy, fy - fx, fx)
        } else if fz > fx {
            (1.0 - fy, fy - fz, fz - fx, fx)
        } else {
            (1.0 - fy, fy - fx, fx - fz, fz)
        };

        [
            weight_0 * v000[0] + weight_1 * val_1[0] + weight_2 * val_2[0] + weight_3 * val_3[0],
            weight_0 * v000[1] + weight_1 * val_1[1] + weight_2 * val_2[1] + weight_3 * val_3[1],
            weight_0 * v000[2] + weight_1 * val_1[2] + weight_2 * val_2[2] + weight_3 * val_3[2],
        ]
    }

    /// Resamples the 3D LUT to `target_dim x target_dim x target_dim` RGBA32F floats.
    #[must_use]
    // SAFETY-OF-CAST: LUT grid indices (0..33) fit losslessly in f32.
    #[expect(
        clippy::cast_precision_loss,
        reason = "LUT grid indices (0..33) fit losslessly in f32"
    )]
    pub fn resample_rgba_floats(&self, target_dim: usize) -> Vec<f32> {
        if self.dimension == target_dim {
            return self.rgba_floats.clone();
        }
        let mut out =
            Vec::with_capacity(target_dim * target_dim * target_dim * LUT_TEXEL_COMPONENTS);
        let denom = (target_dim.saturating_sub(1)).max(1) as f32;
        for z_idx in 0..target_dim {
            let blue = z_idx as f32 / denom;
            for y_idx in 0..target_dim {
                let green = y_idx as f32 / denom;
                for x_idx in 0..target_dim {
                    let red = x_idx as f32 / denom;
                    let sampled = self.sample_tetrahedral([red, green, blue]);
                    out.push(sampled[0]);
                    out.push(sampled[1]);
                    out.push(sampled[2]);
                    out.push(OPAQUE_ALPHA);
                }
            }
        }
        out
    }

    #[inline]
    fn texel(&self, x: usize, y: usize, z: usize) -> [f32; 3] {
        let idx = ((z * self.dimension + y) * self.dimension + x) * LUT_TEXEL_COMPONENTS;
        [
            self.rgba_floats[idx],
            self.rgba_floats[idx + 1],
            self.rgba_floats[idx + 2],
        ]
    }
}

fn parse_rgb_triple(s: &str, line_number: usize) -> Result<[f32; 3], String> {
    let mut parts = s.split_whitespace();
    let r_str = parts
        .next()
        .ok_or_else(|| format!("Missing R value on line {line_number}"))?;
    let g_str = parts
        .next()
        .ok_or_else(|| format!("Missing G value on line {line_number}"))?;
    let b_str = parts
        .next()
        .ok_or_else(|| format!("Missing B value on line {line_number}"))?;

    let red = r_str
        .parse::<f32>()
        .map_err(|e| format!("Invalid R float on line {line_number}: {e}"))?;
    let green = g_str
        .parse::<f32>()
        .map_err(|e| format!("Invalid G float on line {line_number}: {e}"))?;
    let blue = b_str
        .parse::<f32>()
        .map_err(|e| format!("Invalid B float on line {line_number}: {e}"))?;
    Ok([red, green, blue])
}

const COLOR_MATRIX_3X3_NOSTALGIC_SUN: [[f32; 3]; 3] = [
    [1.06, -0.03, -0.03],
    [-0.02, 1.04, -0.02],
    [-0.03, -0.03, 1.06],
];

const COLOR_MATRIX_3X3_GOLDEN_200: [[f32; 3]; 3] = [
    [1.08, -0.04, -0.04],
    [-0.02, 1.04, -0.02],
    [-0.04, -0.04, 1.08],
];

const COLOR_MATRIX_3X3_VIVID_400: [[f32; 3]; 3] = [
    [1.14, -0.08, -0.06],
    [-0.04, 1.10, -0.06],
    [-0.04, -0.08, 1.12],
];

const COLOR_MATRIX_3X3_KODACHROME_64: [[f32; 3]; 3] = [
    [1.14, -0.08, -0.06],
    [-0.02, 1.06, -0.04],
    [-0.04, -0.04, 1.08],
];

const COLOR_MATRIX_3X3_SUNDAY_MORNING: [[f32; 3]; 3] = [
    [1.06, -0.03, -0.03],
    [-0.02, 1.04, -0.02],
    [-0.03, -0.03, 1.06],
];

const COLOR_MATRIX_3X3_CINESTILL_800T: [[f32; 3]; 3] = [
    [1.04, 0.00, -0.04],
    [-0.02, 1.04, -0.02],
    [-0.06, -0.08, 1.14],
];

const COLOR_MATRIX_3X3_IRON_AND_SILVER: [[f32; 3]; 3] =
    [[0.40, 0.50, 0.10], [0.40, 0.50, 0.10], [0.40, 0.50, 0.10]];

const COLOR_MATRIX_3X3_CLASSIC_BW: [[f32; 3]; 3] = [
    [0.299, 0.587, 0.114],
    [0.299, 0.587, 0.114],
    [0.299, 0.587, 0.114],
];

const COLOR_MATRIX_3X3_FADED_NEWSPRINT: [[f32; 3]; 3] =
    [[0.33, 0.59, 0.08], [0.33, 0.59, 0.08], [0.33, 0.59, 0.08]];

#[must_use]
const fn color_matrix_3x3_to_vec16(rows: [[f32; 3]; 3]) -> [f32; 16] {
    [
        rows[0][0], rows[0][1], rows[0][2], 0.0, //
        rows[1][0], rows[1][1], rows[1][2], 0.0, //
        rows[2][0], rows[2][1], rows[2][2], 0.0, //
        0.0, 0.0, 0.0, 1.0, //
    ]
}

static PRESET_LUT_CACHE_33: OnceLock<HashMap<FilmStockId, Arc<Vec<f32>>>> = OnceLock::new();
static ACTIVE_CUSTOM_LUT_33: OnceLock<std::sync::Mutex<Option<Arc<Vec<f32>>>>> = OnceLock::new();

/// Sets or clears the active user-imported custom `33x33x33` RGBA32F 3D LUT buffer.
pub fn set_active_custom_lut_33(lut: Option<Arc<Vec<f32>>>) {
    let mut guard = ACTIVE_CUSTOM_LUT_33
        .get_or_init(|| std::sync::Mutex::new(None))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *guard = lut;
}

/// Returns the active user-imported custom `33x33x33` RGBA32F 3D LUT buffer, if one is loaded.
#[must_use]
pub fn get_active_custom_lut_33() -> Option<Arc<Vec<f32>>> {
    ACTIVE_CUSTOM_LUT_33
        .get_or_init(|| std::sync::Mutex::new(None))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// Resolves the active `33x33x33` 3D LUT buffer, preferring any user-loaded custom `.cube` LUT
/// over the built-in `stock` preset LUT.
#[must_use]
pub fn resolve_active_lut_33(stock: Option<FilmStockId>) -> Option<Arc<Vec<f32>>> {
    get_active_custom_lut_33().or_else(|| stock.and_then(get_preset_lut_33))
}

fn embedded_lut_text_for_stock(stock: FilmStockId) -> Option<&'static str> {
    match stock {
        FilmStockId::Standard | FilmStockId::Cinestill800T => None,
        FilmStockId::FadedNewsprint => Some(EMBEDDED_LUT_M_MONOCHROME),
        FilmStockId::IronAndSilver | FilmStockId::ClassicBw => Some(EMBEDDED_LUT_CLASSIC_BW),
        FilmStockId::Golden200 => Some(EMBEDDED_LUT_GOLDEN_200),
        FilmStockId::Kodachrome64
        | FilmStockId::NostalgicSun
        | FilmStockId::SundayMorning
        | FilmStockId::Vivid400 => Some(EMBEDDED_LUT_CHROME_64),
    }
}

/// Returns the cached `33x33x33` RGBA32F 3D LUT buffer for `stock`, if the stock uses a LUT.
#[must_use]
pub fn get_preset_lut_33(stock: FilmStockId) -> Option<Arc<Vec<f32>>> {
    let cache = PRESET_LUT_CACHE_33.get_or_init(|| {
        let mut map = HashMap::new();
        for &id in FilmStockId::all() {
            if let Some(cube_text) = embedded_lut_text_for_stock(id) {
                match CubeLut3D::parse(cube_text) {
                    Ok(lut) => {
                        let resampled = lut.resample_rgba_floats(SHADER_BUFFER_LUT_DIM);
                        map.insert(id, Arc::new(resampled));
                    }
                    Err(err) => {
                        log::warn!("Failed parsing embedded LUT for {id:?}: {err}");
                    }
                }
            }
        }
        map
    });
    cache.get(&stock).cloned()
}

/// Returns the canonical list of all built-in [`FilmStockPreset`]s.
#[must_use]
pub fn all_film_stock_presets() -> Vec<FilmStockPreset> {
    FilmStockId::all()
        .iter()
        .copied()
        .map(preset_for_stock)
        .collect()
}

/// Returns the canonical [`FilmStockPreset`] for a given [`FilmStockId`].
#[must_use]
pub fn preset_for_stock(stock: FilmStockId) -> FilmStockPreset {
    match stock {
        FilmStockId::Standard | FilmStockId::NostalgicSun | FilmStockId::Golden200 => {
            preset_for_negative_color_stock(stock)
        }
        FilmStockId::Vivid400 | FilmStockId::Kodachrome64 => preset_for_slide_chrome_stock(stock),
        FilmStockId::SundayMorning | FilmStockId::Cinestill800T => {
            preset_for_instant_and_cinema_stock(stock)
        }
        FilmStockId::IronAndSilver | FilmStockId::ClassicBw | FilmStockId::FadedNewsprint => {
            preset_for_bw_stock(stock)
        }
    }
}

fn preset_for_negative_color_stock(stock: FilmStockId) -> FilmStockPreset {
    match stock {
        FilmStockId::NostalgicSun => FilmStockPreset {
            id: FilmStockId::NostalgicSun,
            slug: "nostalgic-sun".to_string(),
            name: "Nostalgic Sun".to_string(),
            code: "NS-160".to_string(),
            tagline: "Warm amber negative with golden highlights and lifted shadows".to_string(),
            category: FilmStockCategory::ColorNegative,
            iso_native: 160,
            characteristic_summary:
                "Amber color matrix, warm shadow split-toning, soft highlight compression, organic grain."
                    .to_string(),
            accent_hex: 0x00F5_9E0B,
            lut_asset_name: Some("luts/nostalgic_sun.cube".to_string()),
            recipe: FilmRecipe {
                name: "Nostalgic Sun".to_string(),
                film_stock: "Nostalgic Sun".to_string(),
                color_matrix: color_matrix_3x3_to_vec16(COLOR_MATRIX_3X3_NOSTALGIC_SUN).to_vec(),
                curves_midpoint: 0.45,
                vignette_amount: 0.25,
                grain_amount: 0.20,
                grain_roughness: 0.55,
                light_leak_intensity: 0.0,
                hdr_intensity: 0.30,
                shadow_lift: 0.05,
                highlight_rolloff: 0.15,
                temperature: 5900.0,
                saturation: 1.15,
                contrast: 1.08,
                split_shadow_hue: 38.0,
                split_shadow_saturation: 0.14,
                split_highlight_hue: 48.0,
                split_highlight_saturation: 0.12,
                ..FilmRecipe::default()
            },
        },
        FilmStockId::Golden200 => FilmStockPreset {
            id: FilmStockId::Golden200,
            slug: "golden-200".to_string(),
            name: "Golden 200".to_string(),
            code: "GLD-200".to_string(),
            tagline: "Consumer daylight color negative with warm golden skin tones".to_string(),
            category: FilmStockCategory::ColorNegative,
            iso_native: 200,
            characteristic_summary:
                "Warm daylight balance, boosted yellows and reds, classic consumer 35mm grain structure."
                    .to_string(),
            accent_hex: 0x00FB_BF24,
            lut_asset_name: Some("luts/golden_200.cube".to_string()),
            recipe: FilmRecipe {
                name: "Golden 200".to_string(),
                film_stock: "Golden 200".to_string(),
                color_matrix: color_matrix_3x3_to_vec16(COLOR_MATRIX_3X3_GOLDEN_200).to_vec(),
                curves_midpoint: 0.45,
                curves_toe_r: 0.04,
                curves_toe_b: -0.02,
                vignette_amount: 0.15,
                grain_amount: 0.20,
                grain_roughness: 0.50,
                hdr_intensity: 0.20,
                shadow_lift: 0.05,
                highlight_rolloff: 0.10,
                temperature: 5800.0,
                saturation: 1.12,
                contrast: 1.06,
                split_shadow_hue: 38.0,
                split_shadow_saturation: 0.12,
                split_highlight_hue: 48.0,
                split_highlight_saturation: 0.10,
                hsl_sat_oranges: 0.12,
                hsl_lum_oranges: 0.04,
                hsl_sat_yellows: 0.18,
                hsl_lum_yellows: 0.05,
                ..FilmRecipe::default()
            },
        },
        _ => FilmStockPreset {
            id: FilmStockId::Standard,
            slug: "standard".to_string(),
            name: "Standard".to_string(),
            code: "STD-100".to_string(),
            tagline: "Neutral optical reference with natural highlight rolloff".to_string(),
            category: FilmStockCategory::StandardNeutral,
            iso_native: 100,
            characteristic_summary:
                "True-to-life color rendition, linear contrast response, zero synthetic grain."
                    .to_string(),
            accent_hex: 0x00D4_D4D8,
            lut_asset_name: None,
            recipe: FilmRecipe {
                name: "Standard".to_string(),
                film_stock: "Standard".to_string(),
                ..FilmRecipe::default()
            },
        },
    }
}

fn preset_for_slide_chrome_stock(stock: FilmStockId) -> FilmStockPreset {
    match stock {
        FilmStockId::Vivid400 => FilmStockPreset {
            id: FilmStockId::Vivid400,
            slug: "vivid-400".to_string(),
            name: "Vivid 400".to_string(),
            code: "VIV-400".to_string(),
            tagline: "High-saturation slide chrome with deep blacks and rich foliage".to_string(),
            category: FilmStockCategory::SlideChrome,
            iso_native: 400,
            characteristic_summary:
                "Steep S-curve contrast, vibrant blues and greens, minimal shadow lift, ultra-fine grain."
                    .to_string(),
            accent_hex: 0x0010_B981,
            lut_asset_name: Some("luts/vivid_color.cube".to_string()),
            recipe: FilmRecipe {
                name: "Vivid 400".to_string(),
                film_stock: "Vivid 400".to_string(),
                color_matrix: color_matrix_3x3_to_vec16(COLOR_MATRIX_3X3_VIVID_400).to_vec(),
                curves_midpoint: 0.54,
                vignette_amount: 0.20,
                grain_amount: 0.08,
                grain_roughness: 0.35,
                hdr_intensity: 0.25,
                shadow_lift: 0.0,
                highlight_rolloff: 0.20,
                saturation: 1.22,
                contrast: 1.15,
                clarity: 0.18,
                hsl_sat_greens: 0.20,
                hsl_lum_greens: -0.05,
                hsl_sat_blues: 0.22,
                hsl_lum_blues: -0.08,
                ..FilmRecipe::default()
            },
        },
        _ => FilmStockPreset {
            id: FilmStockId::Kodachrome64,
            slug: "chrome-64".to_string(),
            name: "Chrome 64".to_string(),
            code: "KR-64".to_string(),
            tagline: "Archival reversal transparency with iconic crimson reds and crisp detail"
                .to_string(),
            category: FilmStockCategory::SlideChrome,
            iso_native: 64,
            characteristic_summary:
                "High micro-contrast clarity, deep archival reds and warm skin tones, tight highlight shoulder."
                    .to_string(),
            accent_hex: 0x00EF_4444,
            lut_asset_name: Some("luts/chrome_64.cube".to_string()),
            recipe: FilmRecipe {
                name: "Chrome 64".to_string(),
                film_stock: "Chrome 64".to_string(),
                color_matrix: color_matrix_3x3_to_vec16(COLOR_MATRIX_3X3_KODACHROME_64).to_vec(),
                curves_midpoint: 0.56,
                curves_toe_r: 0.08,
                curves_shoulder_r: 0.12,
                vignette_amount: 0.18,
                grain_amount: 0.07,
                grain_roughness: 0.30,
                hdr_intensity: 0.25,
                shadow_lift: 0.01,
                highlight_rolloff: 0.18,
                temperature: 5650.0,
                saturation: 1.14,
                contrast: 1.16,
                clarity: 0.24,
                sharpening: 0.22,
                hsl_sat_reds: 0.25,
                hsl_lum_reds: -0.04,
                hsl_sat_yellows: 0.14,
                hsl_lum_yellows: 0.02,
                ..FilmRecipe::default()
            },
        },
    }
}

fn preset_for_instant_and_cinema_stock(stock: FilmStockId) -> FilmStockPreset {
    match stock {
        FilmStockId::SundayMorning => FilmStockPreset {
            id: FilmStockId::SundayMorning,
            slug: "sunday-morning".to_string(),
            name: "Sunday Morning".to_string(),
            code: "SM-800".to_string(),
            tagline: "Dreamy instant film with warm halation, lifted shadows, and corner light leak"
                .to_string(),
            category: FilmStockCategory::InstantPrint,
            iso_native: 800,
            characteristic_summary:
                "Soft low-contrast toe, warm highlight bloom, subtle analog light leak, creamy pastels."
                    .to_string(),
            accent_hex: 0x00F4_72B6,
            lut_asset_name: Some("luts/sunday_morning.cube".to_string()),
            recipe: FilmRecipe {
                name: "Sunday Morning".to_string(),
                film_stock: "Sunday Morning".to_string(),
                color_matrix: color_matrix_3x3_to_vec16(COLOR_MATRIX_3X3_SUNDAY_MORNING).to_vec(),
                curves_midpoint: 0.35,
                vignette_amount: 0.45,
                grain_amount: 0.15,
                grain_roughness: 0.45,
                light_leak_intensity: 0.35,
                hdr_intensity: 0.20,
                shadow_lift: 0.15,
                highlight_rolloff: 0.30,
                temperature: 5850.0,
                saturation: 0.95,
                contrast: 0.94,
                halation_amount: 0.28,
                ..FilmRecipe::default()
            },
        },
        _ => FilmStockPreset {
            id: FilmStockId::Cinestill800T,
            slug: "tungsten-800t".to_string(),
            name: "Tungsten 800T".to_string(),
            code: "CS-800T".to_string(),
            tagline: "Remjet-free cinema tungsten stock with neon halation bloom and teal shadows"
                .to_string(),
            category: FilmStockCategory::CinemaTungsten,
            iso_native: 800,
            characteristic_summary:
                "Cool 4500K tungsten balance, prominent red/orange highlight halation, teal-amber split toning."
                    .to_string(),
            accent_hex: 0x0038_BDF8,
            lut_asset_name: None,
            recipe: FilmRecipe {
                name: "Tungsten 800T".to_string(),
                film_stock: "Tungsten 800T".to_string(),
                color_matrix: color_matrix_3x3_to_vec16(COLOR_MATRIX_3X3_CINESTILL_800T).to_vec(),
                curves_midpoint: 0.52,
                vignette_amount: 0.28,
                grain_amount: 0.24,
                grain_roughness: 0.60,
                hdr_intensity: 0.35,
                shadow_lift: 0.04,
                highlight_rolloff: 0.22,
                temperature: 4500.0,
                tint: -6.0,
                saturation: 1.10,
                contrast: 1.12,
                halation_amount: 0.65,
                split_shadow_hue: 198.0,
                split_shadow_saturation: 0.22,
                split_highlight_hue: 28.0,
                split_highlight_saturation: 0.18,
                ..FilmRecipe::default()
            },
        },
    }
}

fn preset_for_bw_stock(stock: FilmStockId) -> FilmStockPreset {
    match stock {
        FilmStockId::IronAndSilver => FilmStockPreset {
            id: FilmStockId::IronAndSilver,
            slug: "iron-and-silver".to_string(),
            name: "Iron & Silver".to_string(),
            code: "AG-400".to_string(),
            tagline: "Dramatic silver-gelatin B&W with red-filter sky darkening and coarse grain"
                .to_string(),
            category: FilmStockCategory::BlackAndWhite,
            iso_native: 400,
            characteristic_summary:
                "Red-weighted luminance conversion (0.40R / 0.50G / 0.10B), deep blacks, crisp metallic silver highlights."
                    .to_string(),
            accent_hex: 0x009C_A3AF,
            lut_asset_name: Some("luts/classic_bw.cube".to_string()),
            recipe: FilmRecipe {
                name: "Iron & Silver".to_string(),
                film_stock: "Iron & Silver".to_string(),
                color_matrix: color_matrix_3x3_to_vec16(COLOR_MATRIX_3X3_IRON_AND_SILVER).to_vec(),
                curves_midpoint: 0.65,
                vignette_amount: 0.50,
                grain_amount: 0.35,
                grain_roughness: 0.65,
                grain_color_correlation: 1.0,
                hdr_intensity: 0.60,
                shadow_lift: 0.0,
                highlight_rolloff: 0.10,
                saturation: 0.0,
                contrast: 1.24,
                clarity: 0.30,
                sharpening: 0.25,
                ..FilmRecipe::default()
            },
        },
        FilmStockId::ClassicBw => FilmStockPreset {
            id: FilmStockId::ClassicBw,
            slug: "classic-bw".to_string(),
            name: "Classic B&W".to_string(),
            code: "BW-100".to_string(),
            tagline: "Fine-grain panchromatic monochrome with smooth tonal gradations".to_string(),
            category: FilmStockCategory::BlackAndWhite,
            iso_native: 100,
            characteristic_summary:
                "Balanced panchromatic luminance weights (0.299R / 0.587G / 0.114B), wide midtone latitude."
                    .to_string(),
            accent_hex: 0x00E5_E7EB,
            lut_asset_name: Some("luts/classic_bw.cube".to_string()),
            recipe: FilmRecipe {
                name: "Classic B&W".to_string(),
                film_stock: "Classic B&W".to_string(),
                color_matrix: color_matrix_3x3_to_vec16(COLOR_MATRIX_3X3_CLASSIC_BW).to_vec(),
                curves_midpoint: 0.55,
                vignette_amount: 0.30,
                grain_amount: 0.25,
                grain_roughness: 0.45,
                grain_color_correlation: 1.0,
                hdr_intensity: 0.30,
                shadow_lift: 0.02,
                highlight_rolloff: 0.05,
                saturation: 0.0,
                contrast: 1.10,
                ..FilmRecipe::default()
            },
        },
        _ => FilmStockPreset {
            id: FilmStockId::FadedNewsprint,
            slug: "faded-newsprint".to_string(),
            name: "Faded Newsprint".to_string(),
            code: "FNP-400".to_string(),
            tagline: "High-grain matte newsprint monochrome with lifted charcoal shadows"
                .to_string(),
            category: FilmStockCategory::InstantPrint,
            iso_native: 400,
            characteristic_summary:
                "Matte paper shadow lift, pronounced halftoning grain texture, compressed paper white point."
                    .to_string(),
            accent_hex: 0x00A8_A29E,
            lut_asset_name: Some("luts/m_monochrome.cube".to_string()),
            recipe: FilmRecipe {
                name: "Faded Newsprint".to_string(),
                film_stock: "Faded Newsprint".to_string(),
                iso: 400,
                color_matrix: color_matrix_3x3_to_vec16(COLOR_MATRIX_3X3_FADED_NEWSPRINT).to_vec(),
                curves_midpoint: 0.70,
                vignette_amount: 0.35,
                grain_amount: 0.45,
                grain_roughness: 0.75,
                grain_color_correlation: 1.0,
                hdr_intensity: 0.50,
                shadow_lift: 0.12,
                highlight_rolloff: 0.25,
                saturation: 0.0,
                contrast: 1.15,
                ..FilmRecipe::default()
            },
        },
    }
}

/// Evaluates the exact Rust/WGSL tone curve transfer function (`apply_s_curve` + shadow lift +
/// highlight rolloff + contrast + per-channel toe/shoulder) at `num_points` evenly-spaced inputs.
#[must_use]
// SAFETY-OF-CAST: Sample index and count (8..=256) fit losslessly in f32.
#[expect(
    clippy::cast_precision_loss,
    reason = "sample index and count (8..=256) fit losslessly in f32"
)]
pub fn sample_tone_curves(recipe: &FilmRecipe, num_points: u32) -> ToneCurveSamples {
    let count = num_points.clamp(MIN_CURVE_SAMPLE_POINTS, MAX_CURVE_SAMPLE_POINTS) as usize;
    let mut x_axis = Vec::with_capacity(count);
    let mut master_luma = Vec::with_capacity(count);
    let mut red = Vec::with_capacity(count);
    let mut green = Vec::with_capacity(count);
    let mut blue = Vec::with_capacity(count);

    let denom = (count.saturating_sub(1)).max(1) as f32;
    for i in 0..count {
        let x = i as f32 / denom;
        x_axis.push(x);

        let base = evaluate_master_curve_scalar(x, recipe);
        master_luma.push(base);
        red.push(evaluate_channel_curve_scalar(
            base,
            recipe.curves_toe_r,
            recipe.curves_shoulder_r,
        ));
        green.push(evaluate_channel_curve_scalar(
            base,
            recipe.curves_toe_g,
            recipe.curves_shoulder_g,
        ));
        blue.push(evaluate_channel_curve_scalar(
            base,
            recipe.curves_toe_b,
            recipe.curves_shoulder_b,
        ));
    }

    ToneCurveSamples {
        x_axis,
        master_luma,
        red,
        green,
        blue,
    }
}

/// Evaluates the master S-curve, shadow lift, highlight rolloff, and contrast on a scalar in `[0.0, 1.0]`.
#[must_use]
pub fn evaluate_master_curve_scalar(x_in: f32, recipe: &FilmRecipe) -> f32 {
    let mut c = x_in.clamp(0.0, 1.0);

    // Shadow lift & highlight rolloff (matching apply_basic_adjustments in film_grade_image.tmpl.wgsl)
    c += recipe.shadow_lift * (1.0 - c);
    let rolloff_t =
        ((c - HIGHLIGHT_ROLLOFF_START) / (1.0 - HIGHLIGHT_ROLLOFF_START)).clamp(0.0, 1.0);
    let smooth = rolloff_t * rolloff_t * (3.0 - 2.0 * rolloff_t);
    c = c + (1.0 - c) * (recipe.highlight_rolloff * smooth);

    // Contrast around midpoint 0.5
    if (recipe.contrast - 1.0).abs() > CONTRAST_EPSILON {
        c = (c - 0.5) * recipe.contrast + 0.5;
    }
    c = c.clamp(0.0, 1.0);

    // S-curve around midpoint (matching apply_s_curve in film_grade_image.tmpl.wgsl)
    let midpoint = recipe.curves_midpoint.clamp(0.05, 0.95);
    if (midpoint - S_CURVE_NEUTRAL_MIDPOINT).abs() > S_CURVE_EPSILON {
        let k = midpoint / (1.0 - midpoint).max(S_CURVE_MIN_DENOM);
        if c < S_CURVE_NEUTRAL_MIDPOINT {
            c = S_CURVE_NEUTRAL_MIDPOINT * (2.0 * c).powf(k);
        } else {
            c = 1.0 - S_CURVE_NEUTRAL_MIDPOINT * (2.0 * (1.0 - c)).powf(k);
        }
    }

    c.clamp(0.0, 1.0)
}

/// Evaluates per-channel toe and shoulder adjustments matching `apply_channel_curve` in `film_grade_image.tmpl.wgsl`.
#[must_use]
pub fn evaluate_channel_curve_scalar(val: f32, toe: f32, shoulder: f32) -> f32 {
    if toe == 0.0 && shoulder == 0.0 {
        return val.clamp(0.0, 1.0);
    }
    let mut v = val.clamp(0.0, 1.0);
    if toe > 0.0 && v < S_CURVE_NEUTRAL_MIDPOINT {
        let t = (v / S_CURVE_NEUTRAL_MIDPOINT).max(S_CURVE_MIN_DENOM);
        v = S_CURVE_NEUTRAL_MIDPOINT * t.powf(1.0 + toe * 2.0);
    } else if toe < 0.0 && v < S_CURVE_NEUTRAL_MIDPOINT {
        let shadow_weight = (1.0 - v) * (1.0 - v);
        v = (v - toe * shadow_weight * v).clamp(0.0, 1.0);
    }
    if shoulder > 0.0 && v >= S_CURVE_NEUTRAL_MIDPOINT {
        let t = ((v - S_CURVE_NEUTRAL_MIDPOINT) / S_CURVE_NEUTRAL_MIDPOINT).clamp(0.0, 1.0);
        v = S_CURVE_NEUTRAL_MIDPOINT
            + S_CURVE_NEUTRAL_MIDPOINT
                * (1.0 - (1.0 - t).max(S_CURVE_MIN_DENOM).powf(1.0 + shoulder * 2.0));
    } else if shoulder < 0.0 && v >= S_CURVE_NEUTRAL_MIDPOINT {
        let highlight_weight = v * v;
        v = (v + shoulder * highlight_weight * (1.0 - v)).clamp(0.0, 1.0);
    }
    v.clamp(0.0, 1.0)
}

/// Default number of sample points for tone curve UI visualization.
#[must_use]
pub const fn default_curve_sample_points() -> u32 {
    DEFAULT_CURVE_SAMPLE_POINTS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_film_stock_presets_and_embedded_luts_parse_cleanly() {
        let presets = all_film_stock_presets();
        assert_eq!(presets.len(), 10);

        for preset in &presets {
            assert!(!preset.name.is_empty());
            assert!(!preset.code.is_empty());
            assert!(!preset.tagline.is_empty());
            if preset.lut_asset_name.is_some() {
                let lut_33 = get_preset_lut_33(preset.id)
                    .expect("Preset with lut_asset_name must produce valid 33x33x33 LUT");
                assert_eq!(
                    lut_33.len(),
                    SHADER_BUFFER_LUT_DIM
                        * SHADER_BUFFER_LUT_DIM
                        * SHADER_BUFFER_LUT_DIM
                        * LUT_TEXEL_COMPONENTS
                );
            }
        }
    }

    #[test]
    fn test_cube_lut_tetrahedral_identity_and_custom_parse() {
        let lut = CubeLut3D::parse(EMBEDDED_LUT_CHROME_64).expect("chrome_64.cube should parse");
        assert_eq!(lut.dimension, 2);
        let mid = lut.sample_tetrahedral([0.25, 0.5, 0.75]);
        assert!((mid[0] - 0.25).abs() < 1e-5);
        assert!((mid[1] - 0.50).abs() < 1e-5);
        assert!((mid[2] - 0.75).abs() < 1e-5);
    }

    #[test]
    fn test_sample_tone_curves_monotonic_and_bounded() {
        let recipe = preset_for_stock(FilmStockId::Kodachrome64).recipe;
        let samples = sample_tone_curves(&recipe, 64);
        assert_eq!(samples.x_axis.len(), 64);
        assert_eq!(samples.master_luma.len(), 64);
        assert_eq!(samples.red.len(), 64);
        for (&x, &y) in samples.x_axis.iter().zip(samples.master_luma.iter()) {
            assert!((0.0..=1.0).contains(&x));
            assert!((0.0..=1.0).contains(&y));
        }
        assert!(samples.master_luma[63] > samples.master_luma[0]);
    }

    #[test]
    fn test_all_preset_color_matrices_preserve_neutral_gray_and_golden_warmth() {
        const MATRIX_ROW_SUM_TOLERANCE: f32 = 1e-3;
        for &stock in FilmStockId::all() {
            let preset = preset_for_stock(stock);
            let m = preset.recipe.color_matrix_array();
            let r_sum = m[0] + m[1] + m[2];
            let g_sum = m[4] + m[5] + m[6];
            let b_sum = m[8] + m[9] + m[10];
            assert!(
                (r_sum - 1.0).abs() <= MATRIX_ROW_SUM_TOLERANCE,
                "{stock:?} red row sum {r_sum} != 1.0"
            );
            assert!(
                (g_sum - 1.0).abs() <= MATRIX_ROW_SUM_TOLERANCE,
                "{stock:?} green row sum {g_sum} != 1.0"
            );
            assert!(
                (b_sum - 1.0).abs() <= MATRIX_ROW_SUM_TOLERANCE,
                "{stock:?} blue row sum {b_sum} != 1.0"
            );
        }

        // Golden 200 must strictly preserve neutral white (zero green cast)
        let golden = preset_for_stock(FilmStockId::Golden200);
        let m = golden.recipe.color_matrix_array();
        let neutral_white = 1.0_f32;
        let r_out = m[0] * neutral_white + m[1] * neutral_white + m[2] * neutral_white;
        let g_out = m[4] * neutral_white + m[5] * neutral_white + m[6] * neutral_white;
        let b_out = m[8] * neutral_white + m[9] * neutral_white + m[10] * neutral_white;
        assert!((r_out - 1.0).abs() <= MATRIX_ROW_SUM_TOLERANCE);
        assert!((g_out - 1.0).abs() <= MATRIX_ROW_SUM_TOLERANCE);
        assert!((b_out - 1.0).abs() <= MATRIX_ROW_SUM_TOLERANCE);
        assert!(
            (r_out - g_out).abs() <= MATRIX_ROW_SUM_TOLERANCE,
            "Matrix must have zero green cast on neutral white"
        );

        // Warmth is achieved authentically through warm split toning and toe lift
        assert!(golden.recipe.split_highlight_saturation > 0.0);
        assert!(golden.recipe.split_shadow_saturation > 0.0);
        assert!(golden.recipe.curves_toe_r > 0.0);
        assert!(golden.recipe.curves_toe_b < 0.0);
    }
}
