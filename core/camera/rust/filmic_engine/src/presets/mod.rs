//! Canonical Film Stock Preset Library, `.cube` 3D LUT Parser/Resampler, and Tone Curve Evaluator.
//!
//! Acts as the Single Source of Truth in Rust for all built-in film simulations,
//! `.cube` 3D LUT parsing/tetrahedral interpolation, and tone curve transfer functions.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, OnceLock},
};

use serde::{Deserialize, Serialize};

mod catalog;
mod stock_intensity;

pub use catalog::{preset_for_stock, sensitometry_for_stock};
pub use stock_intensity::{
    apply_intensity_to_active_lut, blend_arc_rgba_lut_toward_identity_cached,
    blend_recipe_stock_character_in_place, blend_rgba_lut_toward_identity_cached,
    is_sub_full_stock_intensity,
};

pub use crate::color_science::lut_3d::{
    CubeLut3D, CustomLutSummary, LUT_TEXEL_COMPONENTS, LutColorSpace, LutInterpolationMode,
    MAX_NATIVE_CUSTOM_LUT_DIM, SHADER_BUFFER_LUT_DIM, SHADER_IMAGE3D_LUT_DIM,
    infer_lut_dim_from_rgba_floats, parse_rgb_triple,
};
use crate::{
    constants::{
        FILM_GAUGE_FULL_FRAME_35_MM, FILM_GAUGE_HALF_FRAME_MM, FILM_GAUGE_LARGE_4X5_MM,
        FILM_GAUGE_MEDIUM_6X7_MM, FILM_GAUGE_MEDIUM_6X45_MM, FILM_GAUGE_SUPER8_MM,
        S_CURVE_NEUTRAL_MIDPOINT,
    },
    recipe::FilmRecipe,
    tone_curves::{
        apply_display_adjustments_scalar, apply_hdr_contrast_scalar, apply_s_curve_scalar,
    },
};

/// Lowest master-curve midpoint accepted by the preview sampler.
const CURVE_MIDPOINT_MIN: f32 = 0.05;
/// Highest master-curve midpoint accepted by the preview sampler.
const CURVE_MIDPOINT_MAX: f32 = 0.95;
const DEFAULT_CURVE_SAMPLE_POINTS: u32 = 64;
const MIN_CURVE_SAMPLE_POINTS: u32 = 8;
const MAX_CURVE_SAMPLE_POINTS: u32 = 512;
const CHANNEL_CURVE_HERMITE_STRENGTH: f32 = 0.90;

include!(concat!(env!("OUT_DIR"), "/embedded_luts.rs"));

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum EmbeddedLutAsset {
    Chrome64,
    ClassicBw,
    Golden200,
    MMonochrome,
}

impl EmbeddedLutAsset {
    const fn compressed_bytes(self) -> &'static [u8] {
        match self {
            Self::Chrome64 => EMBEDDED_LUT_CHROME_64_Z,
            Self::ClassicBw => EMBEDDED_LUT_CLASSIC_BW_Z,
            Self::Golden200 => EMBEDDED_LUT_GOLDEN_200_Z,
            Self::MMonochrome => EMBEDDED_LUT_M_MONOCHROME_Z,
        }
    }
}

fn decode_embedded_lut_rgba_floats(compressed: &[u8]) -> Result<Vec<f32>, String> {
    use std::io::Read as _;

    const RGB_CHANNELS: usize = 3;
    const HEADER_BYTES: usize = 8;
    const GRID_POINTS: usize =
        SHADER_BUFFER_LUT_DIM * SHADER_BUFFER_LUT_DIM * SHADER_BUFFER_LUT_DIM;
    const FLOAT_COUNT: usize = GRID_POINTS * RGB_CHANNELS;
    const EXPECTED_BYTES: usize = HEADER_BYTES + FLOAT_COUNT * 2;

    let mut payload = Vec::with_capacity(EXPECTED_BYTES);
    flate2::read::ZlibDecoder::new(compressed)
        .read_to_end(&mut payload)
        .map_err(|e| format!("Failed to decompress embedded 3D LUT: {e}"))?;
    if payload.len() != EXPECTED_BYTES {
        return Err(format!(
            "Embedded 3D LUT decoded length {} != expected {EXPECTED_BYTES}",
            payload.len()
        ));
    }
    let min_val = f32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]);
    let dequant_step = f32::from_le_bytes([payload[4], payload[5], payload[6], payload[7]]);
    if !min_val.is_finite() || !dequant_step.is_finite() || dequant_step <= 0.0 {
        return Err("Embedded 3D LUT header contains invalid range scale".to_string());
    }
    let (lo_plane, hi_plane) = payload[HEADER_BYTES..].split_at(FLOAT_COUNT);

    let mut rgba_floats = Vec::with_capacity(GRID_POINTS * LUT_TEXEL_COMPONENTS);
    let mut acc = [0_u16; RGB_CHANNELS];
    for idx in 0..GRID_POINTS {
        let base = idx * RGB_CHANNELS;
        for ch in 0..RGB_CHANNELS {
            let delta = u16::from_le_bytes([lo_plane[base + ch], hi_plane[base + ch]]);
            acc[ch] = acc[ch].wrapping_add(delta);
            rgba_floats.push(min_val + f32::from(acc[ch]) * dequant_step);
        }
        rgba_floats.push(1.0);
    }
    Ok(rgba_floats)
}

fn decode_embedded_lut_cube(asset: EmbeddedLutAsset) -> Result<CubeLut3D, String> {
    Ok(CubeLut3D {
        title: None,
        dimension: SHADER_BUFFER_LUT_DIM,
        domain_min: [0.0, 0.0, 0.0],
        domain_max: [1.0, 1.0, 1.0],
        color_space: LutColorSpace::PostDisplay,
        rgba_floats: decode_embedded_lut_rgba_floats(asset.compressed_bytes())?,
    })
}

/// Resolves the active physical film gate width (`mm`) for `recipe` via [`StockSensitometry::resolve`]
/// (respecting explicit `recipe.film_format_gauge` overrides and the stock's native gate width).
#[must_use]
pub fn resolve_recipe_film_gauge_mm(recipe: &FilmRecipe) -> f32 {
    StockSensitometry::resolve(recipe, recipe.film_stock)
        .format_gauge
        .gauge_mm()
}

/// Physical film gate format gauge scaling Selwyn dye-cloud pitch (`36.0 / gauge_mm`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum FilmFormatGauge {
    /// Inherit the active film stock's native gate gauge (`code = 0`).
    #[default]
    StockDefault = 0,
    /// Super 8 motion-picture gate (`5.79 mm` long edge, `code = 1`).
    Super8 = 1,
    /// Half-frame 35mm (`18×24 mm`, `24.0 mm` long edge, `code = 2`).
    HalfFrame18x24 = 2,
    /// Standard full-frame 135 (`24×36 mm`, `36.0 mm` long edge, `code = 3`).
    FullFrame35mm = 3,
    /// Medium-format `6×4.5` (`41.5×56 mm`, `56.0 mm` long edge, `code = 4`).
    Medium6x45 = 4,
    /// Medium-format `6×7` (`56×70 mm`, `70.0 mm` long edge, `code = 5`).
    Medium6x7 = 5,
    /// Large-format `4×5` sheet film (`102×127 mm`, `127.0 mm` long edge, `code = 6`).
    Large4x5 = 6,
}

impl FilmFormatGauge {
    /// Returns all supported physical film format gauges ordered from smallest to largest gate
    /// (excluding [`Self::StockDefault`]).
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::Super8,
            Self::HalfFrame18x24,
            Self::FullFrame35mm,
            Self::Medium6x45,
            Self::Medium6x7,
            Self::Large4x5,
        ]
    }

    /// Returns all selector options including [`Self::StockDefault`] (`0..=6`).
    #[must_use]
    pub const fn all_with_default() -> &'static [Self] {
        &[
            Self::StockDefault,
            Self::Super8,
            Self::HalfFrame18x24,
            Self::FullFrame35mm,
            Self::Medium6x45,
            Self::Medium6x7,
            Self::Large4x5,
        ]
    }

    /// Integer code (`0 = StockDefault`, `1..=6 = Super8..Large4x5`).
    #[must_use]
    pub const fn code(self) -> u8 {
        self as u8
    }

    /// Reconstructs a [`FilmFormatGauge`] from its recipe integer code (`0..=6`).
    #[must_use]
    pub const fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Super8,
            2 => Self::HalfFrame18x24,
            3 => Self::FullFrame35mm,
            4 => Self::Medium6x45,
            5 => Self::Medium6x7,
            6 => Self::Large4x5,
            _ => Self::StockDefault,
        }
    }

    /// Returns `true` when this gauge delegates to the active stock's native gate format.
    #[must_use]
    pub const fn is_stock_default(self) -> bool {
        matches!(self, Self::StockDefault)
    }

    /// Physical gate long-edge dimension in millimeters (`mm`).
    #[must_use]
    pub const fn gauge_mm(self) -> f32 {
        match self {
            Self::Super8 => FILM_GAUGE_SUPER8_MM,
            Self::HalfFrame18x24 => FILM_GAUGE_HALF_FRAME_MM,
            Self::StockDefault | Self::FullFrame35mm => FILM_GAUGE_FULL_FRAME_35_MM,
            Self::Medium6x45 => FILM_GAUGE_MEDIUM_6X45_MM,
            Self::Medium6x7 => FILM_GAUGE_MEDIUM_6X7_MM,
            Self::Large4x5 => FILM_GAUGE_LARGE_4X5_MM,
        }
    }

    /// Relative physical grain pitch multiplier (`36.0 / gauge_mm`; `> 1.0` coarser, `< 1.0` finer).
    #[must_use]
    pub const fn grain_pitch_scale(self) -> f32 {
        FILM_GAUGE_FULL_FRAME_35_MM / self.gauge_mm()
    }

    /// Human-readable photographic gate format label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::StockDefault => "Stock Default",
            Self::Super8 => "Super 8",
            Self::HalfFrame18x24 => "Half Frame",
            Self::FullFrame35mm => "35mm",
            Self::Medium6x45 => "645 Medium",
            Self::Medium6x7 => "6×7 Medium",
            Self::Large4x5 => "4×5 Large",
        }
    }

    /// Resolves the closest canonical physical [`FilmFormatGauge`] from a millimeter gate width.
    #[must_use]
    pub fn from_gauge_mm(mm: f32) -> Self {
        if !mm.is_finite() || mm <= 0.0 {
            return Self::FullFrame35mm;
        }
        let mut best = Self::FullFrame35mm;
        let mut best_err = f32::INFINITY;
        for &candidate in Self::all() {
            let err = (candidate.gauge_mm() - mm).abs();
            if err < best_err {
                best_err = err;
                best = candidate;
            }
        }
        best
    }
}

/// Capture medium response family differentiating organic chemical film from early-digital CCD sensors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SensorEmulsionModel {
    /// Chemical silver-halide / chromogenic film emulsion with organic CMY dye clouds and soft `AgX` highlight rolloff.
    #[default]
    FilmEmulsion = 0,
    /// Mid-2000s pocket CCD sensor: punchier linear highlight knee, crisp specular brilliance, and fine high-frequency digital luma-chroma shot texture.
    CompactCcd2005 = 1,
}

impl SensorEmulsionModel {
    /// Returns `true` when this medium uses the 2005 compact CCD tone knee and fine shot-noise model.
    #[must_use]
    pub const fn is_compact_ccd(self) -> bool {
        matches!(self, Self::CompactCcd2005)
    }
}

/// Per-emulsion physical color-science and spatial-acutance parameters uploaded in `FilmSimUniforms`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StockSensitometry {
    /// Troy Sobotka `AgX` inset/outset strength (`[0.0, 1.0]`).
    pub agx_inset_strength: f32,
    /// Spherical Beer-Lambert CMY coupler absorption strength.
    pub color_chrome_strength: f32,
    /// Polarizing blue-sky / water Beer-Lambert dye absorption strength.
    pub color_chrome_blue: f32,
    /// Local 3×3 Wiener micro-texture retention weight (`[0.0, 1.0]`).
    pub luma_detail_preserve: f32,
    /// Noise-cored, halo-clamped Eberhard developer edge acutance (`[0.0, 1.0]`).
    pub eberhard_acutance: f32,
    /// Anti-halation backing scatter RGB spectral weights (`R >= G >= B`).
    pub halation_tint: [f32; 3],
    /// Physical film gate format gauge scaling dye-cloud spatial frequency.
    pub format_gauge: FilmFormatGauge,
    /// Kodak DIR (Development Inhibitor Releasing) coupler interlayer edge-inhibition strength (`[0.0, 1.0]`).
    pub dir_coupler_strength: f32,
    /// Capture medium response family (`FilmEmulsion` vs `CompactCcd2005`).
    pub sensor_model: SensorEmulsionModel,
}

impl StockSensitometry {
    /// Neutral optical default used for custom recipes without an active built-in stock.
    pub const DEFAULT: Self = Self {
        agx_inset_strength: 0.85,
        color_chrome_strength: 0.0,
        color_chrome_blue: 0.0,
        luma_detail_preserve: 0.78,
        eberhard_acutance: 0.0,
        halation_tint: [1.0, 0.26, 0.04],
        format_gauge: FilmFormatGauge::FullFrame35mm,
        dir_coupler_strength: 0.0,
        sensor_model: SensorEmulsionModel::FilmEmulsion,
    };

    /// Resolves stock sensitometry from an explicit [`FilmStockId`] or `recipe.film_stock`,
    /// applying any explicit `recipe.film_format_gauge` and `recipe.dir_coupler_strength` overrides.
    #[must_use]
    pub fn resolve(recipe: &FilmRecipe, stock_id: Option<FilmStockId>) -> Self {
        let mut sens = match stock_id.or(recipe.film_stock) {
            Some(id) => sensitometry_for_stock(id),
            None => Self::DEFAULT,
        };
        if !recipe.film_format_gauge.is_stock_default() {
            sens.format_gauge = recipe.film_format_gauge;
        }
        if recipe.dir_coupler_strength.is_finite() && recipe.dir_coupler_strength > 0.0 {
            sens.dir_coupler_strength = (sens.dir_coupler_strength
                + recipe.dir_coupler_strength.clamp(0.0, 1.0))
            .clamp(0.0, 2.0);
        }
        sens
    }
}

impl Default for StockSensitometry {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Canonical identifier for built-in film simulation stocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum FilmStockId {
    /// Neutral optical reference with balanced highlight rolloff.
    #[default]
    Standard,
    /// Editorial high-contrast newsprint monochrome with lifted matte blacks.
    FadedNewsprint,
    /// Warm pastel instant print film with lifted shadows, soft contrast, and highlight diffusion.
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
    /// Archival K-14 color transparency slide stock with high micro-contrast and rich crimson reds.
    #[serde(alias = "Kodachrome64")]
    Chrome64,
    /// Tungsten-balanced 3200K cinema negative stock with remjet-free red halation bloom.
    #[serde(alias = "Cinestill800T")]
    Tungsten800T,
    /// Crisp mid-2000s pocket CCD digital simulation with clean highlights and lively blues.
    CompactCcd,
    /// Documentary street color negative with cool slate-teal shadows and crisp micro-contrast.
    StreetNeg,
}

impl FilmStockId {
    /// Returns all canonical film stock identifiers in display order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::Standard,
            Self::NostalgicSun,
            Self::Golden200,
            Self::StreetNeg,
            Self::Vivid400,
            Self::Chrome64,
            Self::SundayMorning,
            Self::Tungsten800T,
            Self::CompactCcd,
            Self::IronAndSilver,
            Self::ClassicBw,
            Self::FadedNewsprint,
        ]
    }

    /// Canonical URL/file-safe slug identifier for this stock.
    #[must_use]
    pub const fn id_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::NostalgicSun => "nostalgic-sun",
            Self::Golden200 => "golden-200",
            Self::StreetNeg => "street-neg",
            Self::Vivid400 => "vivid-400",
            Self::Chrome64 => "chrome-64",
            Self::SundayMorning => "sunday-morning",
            Self::Tungsten800T => "tungsten-800t",
            Self::CompactCcd => "compact-ccd",
            Self::IronAndSilver => "iron-and-silver",
            Self::ClassicBw => "classic-bw",
            Self::FadedNewsprint => "faded-newsprint",
        }
    }

    /// Compact rangefinder canister code for this stock.
    #[must_use]
    pub const fn short_code(self) -> &'static str {
        match self {
            Self::Standard => "ST-100",
            Self::NostalgicSun => "NS-160",
            Self::Golden200 => "GD-200",
            Self::StreetNeg => "SN-160",
            Self::Vivid400 => "VV-400",
            Self::Chrome64 => "CH-64",
            Self::SundayMorning => "SM-800",
            Self::Tungsten800T => "TG-800T",
            Self::CompactCcd => "CD-200",
            Self::IronAndSilver => "IS-400",
            Self::ClassicBw => "BW-100",
            Self::FadedNewsprint => "FN-400",
        }
    }

    /// Canonical human-readable display name for this stock.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::NostalgicSun => "Nostalgic Sun",
            Self::Golden200 => "Golden 200",
            Self::StreetNeg => "Street Neg",
            Self::Vivid400 => "Vivid 400",
            Self::Chrome64 => "Chrome 64",
            Self::SundayMorning => "Sunday Morning",
            Self::Tungsten800T => "Tungsten 800T",
            Self::CompactCcd => "Digicam '05",
            Self::IronAndSilver => "Iron & Silver",
            Self::ClassicBw => "Classic B&W",
            Self::FadedNewsprint => "Faded Newsprint",
        }
    }

    /// Exact Rust enum variant identifier (zero heap allocations).
    #[must_use]
    pub const fn variant_name(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::FadedNewsprint => "FadedNewsprint",
            Self::SundayMorning => "SundayMorning",
            Self::IronAndSilver => "IronAndSilver",
            Self::NostalgicSun => "NostalgicSun",
            Self::Vivid400 => "Vivid400",
            Self::Golden200 => "Golden200",
            Self::ClassicBw => "ClassicBw",
            Self::Chrome64 => "Chrome64",
            Self::Tungsten800T => "Tungsten800T",
            Self::CompactCcd => "CompactCcd",
            Self::StreetNeg => "StreetNeg",
        }
    }

    /// Concise, plain-English 1-sentence description of each built-in film stock's look.
    #[must_use]
    pub const fn explanation(self) -> &'static str {
        match self {
            Self::Standard => "Natural color and balanced contrast with no grain.",
            Self::NostalgicSun => "Warm highlights, soft contrast, and gentle sage greens.",
            Self::Golden200 => "Sunny golden warmth and classic grain for everyday daylight.",
            Self::StreetNeg => "Crisp contrast, cool shadows, and warm reds for street scenes.",
            Self::Vivid400 => "Rich saturation, deep blacks, and vibrant blues and greens.",
            Self::Chrome64 => "Deep slide-film reds, crisp detail, and rich shadow density.",
            Self::SundayMorning => "Soft lifted shadows, warm glow, and gentle pastel tones.",
            Self::Tungsten800T => "Cool teal shadows and warm red halation around night lights.",
            Self::CompactCcd => "Early-2000s pocket camera look with crisp blues and lively reds.",
            Self::IronAndSilver => "Bold black and white with dark skies and pronounced grain.",
            Self::ClassicBw => "Smooth fine-grain black and white with balanced neutral grays.",
            Self::FadedNewsprint => "Warm matte black and white with soft charcoal shadows.",
        }
    }

    /// Resolves a [`FilmStockId`] from its display name, canister code, slug, or enum variant name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        const ALIASES: &[(&str, FilmStockId)] = &[
            ("std", FilmStockId::Standard),
            ("STD-100", FilmStockId::Standard),
            ("nostalgic_sun", FilmStockId::NostalgicSun),
            ("gold-200", FilmStockId::Golden200),
            ("golden_200", FilmStockId::Golden200),
            ("GLD-200", FilmStockId::Golden200),
            ("vivid_400", FilmStockId::Vivid400),
            ("VIV-400", FilmStockId::Vivid400),
            ("Kodachrome64", FilmStockId::Chrome64),
            ("Kodachrome 64", FilmStockId::Chrome64),
            ("kodachrome-64", FilmStockId::Chrome64),
            ("kodachrome_64", FilmStockId::Chrome64),
            ("chrome_64", FilmStockId::Chrome64),
            ("KR-64", FilmStockId::Chrome64),
            ("CHR-64", FilmStockId::Chrome64),
            ("sunday_morning", FilmStockId::SundayMorning),
            ("SUN-200", FilmStockId::SundayMorning),
            ("Cinestill800T", FilmStockId::Tungsten800T),
            ("CineStill 800T", FilmStockId::Tungsten800T),
            ("cinestill-800t", FilmStockId::Tungsten800T),
            ("cinestill_800t", FilmStockId::Tungsten800T),
            ("tungsten_800t", FilmStockId::Tungsten800T),
            ("CS-800T", FilmStockId::Tungsten800T),
            ("TNG-800T", FilmStockId::Tungsten800T),
            ("iron_and_silver", FilmStockId::IronAndSilver),
            ("AG-400", FilmStockId::IronAndSilver),
            ("IRS-400", FilmStockId::IronAndSilver),
            ("classic_bw", FilmStockId::ClassicBw),
            ("CBW-100", FilmStockId::ClassicBw),
            ("faded_newsprint", FilmStockId::FadedNewsprint),
            ("FNP-400", FilmStockId::FadedNewsprint),
            ("compact_ccd", FilmStockId::CompactCcd),
            ("digicam-05", FilmStockId::CompactCcd),
            ("digicam_05", FilmStockId::CompactCcd),
            ("digicam05", FilmStockId::CompactCcd),
            ("digicam", FilmStockId::CompactCcd),
            ("CCD-200", FilmStockId::CompactCcd),
            ("street_neg", FilmStockId::StreetNeg),
            ("streetneg", FilmStockId::StreetNeg),
            ("SN-160", FilmStockId::StreetNeg),
            ("sn160", FilmStockId::StreetNeg),
        ];
        let normalized = name.trim();
        for &id in Self::all() {
            if normalized.eq_ignore_ascii_case(id.id_str())
                || normalized.eq_ignore_ascii_case(id.short_code())
                || normalized.eq_ignore_ascii_case(id.display_name())
                || normalized.eq_ignore_ascii_case(id.variant_name())
            {
                return Some(id);
            }
        }
        ALIASES
            .iter()
            .find(|&&(alias, _)| normalized.eq_ignore_ascii_case(alias))
            .map(|&(_, id)| id)
    }
}

/// Resolves a [`FilmStockId`] from its `id_str`, `short_code`, `display_name`, or enum `Debug` name
/// (case-insensitive).
#[must_use]
pub fn film_stock_id_from_str(name: &str) -> Option<FilmStockId> {
    FilmStockId::from_name(name)
}

/// Resolves a built-in film stock's `33x33x33` RGBA32F 3D LUT buffer by preset name, code, or slug.
#[must_use]
pub fn get_preset_lut_33_by_name(name: &str) -> Option<Vec<f32>> {
    film_stock_id_from_str(name)
        .and_then(get_preset_lut_33)
        .map(|arc| (*arc).clone())
}

/// Emulsion family category for grouping film stocks in the UI.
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
    /// Early-digital compact CCD color science simulations.
    CompactDigital,
}

impl FilmStockCategory {
    /// Canonical human-readable label for this category.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::StandardNeutral => "Standard Neutral",
            Self::ColorNegative => "Color Negative",
            Self::SlideChrome => "Slide / Chrome",
            Self::BlackAndWhite => "Black & White",
            Self::InstantPrint => "Instant Print",
            Self::CinemaTungsten => "Cinema Tungsten",
            Self::CompactDigital => "Compact Digital",
        }
    }
}

/// Complete metadata and canonical [`FilmRecipe`] parameters for a film simulation preset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FilmStockPreset {
    /// Strongly-typed preset identifier.
    pub id: FilmStockId,
    /// URL/file-safe slug identifier.
    pub slug: String,
    /// Display name of the film stock.
    pub name: String,
    /// Compact rangefinder canister code (e.g., `"NS-160"`, `"VV-400"`).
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

impl FilmStockPreset {
    /// Returns the concise explanation for this film simulation, falling back to
    /// [`Self::characteristic_summary`] when the recipe description is blank.
    #[must_use]
    pub fn explanation(&self) -> &str {
        if self.recipe.description.trim().is_empty() {
            &self.characteristic_summary
        } else {
            self.recipe.description.trim()
        }
    }
}

/// Evaluated tone curve transfer function samples across normalized `[0.0, 1.0]` input luma.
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

/// Active 3D LUT lattice (`RGBA32F` unit-domain floats, native cube edge `dimension` in `2..=65`,
/// declared [`LutColorSpace`] evaluation space, and optional `.cube` identity metadata).
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveCustomLut {
    /// Flat RGBA32F storage (`dimension^3 * 4` floats) ordered R fastest, then G, then B.
    pub floats: Arc<Vec<f32>>,
    /// Native cube edge length (`2..=65`, e.g. `17`, `33`, `64`, `65`).
    pub dimension: u32,
    /// Native evaluation color space (`# FILMIC_LUT_SPACE:` or [`LutColorSpace::PostDisplay`]).
    pub color_space: LutColorSpace,
    /// Optional human-readable `.cube` `TITLE` metadata (trimmed, non-empty).
    pub title: Option<String>,
    /// Lowercase hex BLAKE3 digest of the lattice computed once on load/install (never per frame).
    pub blake3_hex: String,
}

/// Computes a deterministic 64-char lowercase hex BLAKE3 digest over a 3D LUT lattice, its cube
/// dimension, and its [`LutColorSpace`] (canonicalizing `-0.0` to `+0.0`).
#[must_use]
pub fn compute_lut_blake3_hex(
    floats: &[f32],
    dimension: u32,
    color_space: LutColorSpace,
) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&dimension.to_le_bytes());
    let space_tag: u8 = match color_space {
        LutColorSpace::PostDisplay => 0,
        LutColorSpace::SceneLinearRec2020 => 1,
        LutColorSpace::AcesCctAp1 => 2,
        LutColorSpace::AppleLogBt2020 => 3,
    };
    hasher.update(&[space_tag]);
    for &sample in floats {
        let canonical = if sample == 0.0 { 0.0_f32 } else { sample };
        hasher.update(&canonical.to_le_bytes());
    }
    hasher.finalize().to_hex().to_string()
}

fn normalize_lut_title(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "LUT dimension bounds (2, 33, 65) fit losslessly in u32"
)]
const BUFFER_LUT_DIM_U32: u32 = SHADER_BUFFER_LUT_DIM as u32;
const MIN_CUSTOM_LUT_DIM_U32: u32 = 2;
#[expect(
    clippy::cast_possible_truncation,
    reason = "MAX_NATIVE_CUSTOM_LUT_DIM (65) fits losslessly in u32"
)]
const MAX_CUSTOM_LUT_DIM_U32: u32 = MAX_NATIVE_CUSTOM_LUT_DIM as u32;

impl ActiveCustomLut {
    /// Constructs an [`ActiveCustomLut`] from a parsed [`CubeLut3D`], preserving native `2..=65`
    /// lattice dimensions (`17^3`–`65^3`), [`CubeLut3D::color_space`], optional `TITLE`, and a
    /// precomputed BLAKE3 content digest.
    #[must_use]
    pub fn from_cube_lut(lut: &CubeLut3D) -> Self {
        let (floats, dimension) = lut.to_rgba_floats();
        let blake3_hex = compute_lut_blake3_hex(&floats, dimension, lut.color_space);
        Self {
            floats: Arc::new(floats),
            dimension,
            color_space: lut.color_space,
            title: normalize_lut_title(lut.title.as_deref()),
            blake3_hex,
        }
    }

    /// Returns `33x33x33` RGBA32F floats for fixed-`33^3` 3D texture bindings (`web_preview`),
    /// cloning `self.floats` in `O(1)` when `self.dimension == 33`.
    #[must_use]
    pub fn floats_33(&self) -> Arc<Vec<f32>> {
        if self.dimension == BUFFER_LUT_DIM_U32 {
            return Arc::clone(&self.floats);
        }
        let cube = CubeLut3D {
            title: None,
            dimension: self.dimension as usize,
            domain_min: [0.0, 0.0, 0.0],
            domain_max: [1.0, 1.0, 1.0],
            color_space: self.color_space,
            rgba_floats: (*self.floats).clone(),
        };
        Arc::new(cube.resample_rgba_floats(SHADER_BUFFER_LUT_DIM))
    }
}

struct PresetLutCache33 {
    buffers: HashMap<FilmStockId, Arc<Vec<f32>>>,
    non_identity_stocks: HashSet<FilmStockId>,
}

static PRESET_LUT_CACHE_33: OnceLock<PresetLutCache33> = OnceLock::new();
static ACTIVE_CUSTOM_LUT: OnceLock<std::sync::Mutex<Option<ActiveCustomLut>>> = OnceLock::new();
static SCOPED_CUSTOM_LUT_COUNT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
static SCOPED_CUSTOM_LUTS: OnceLock<
    std::sync::RwLock<HashMap<std::thread::ThreadId, ActiveCustomLut>>,
> = OnceLock::new();

fn scoped_custom_luts()
-> &'static std::sync::RwLock<HashMap<std::thread::ThreadId, ActiveCustomLut>> {
    SCOPED_CUSTOM_LUTS.get_or_init(|| std::sync::RwLock::new(HashMap::new()))
}

struct ScopedCustomLutGuard {
    thread_id: std::thread::ThreadId,
    previous: Option<ActiveCustomLut>,
}

impl Drop for ScopedCustomLutGuard {
    fn drop(&mut self) {
        let mut map = scoped_custom_luts()
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(prev) = self.previous.take() {
            map.insert(self.thread_id, prev);
        } else {
            map.remove(&self.thread_id);
        }
        SCOPED_CUSTOM_LUT_COUNT.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
    }
}

/// Runs `f` with a thread-scoped custom 3D LUT override without mutating the process-global
/// `ACTIVE_CUSTOM_LUT` singleton, making concurrent CLI / batch jobs race-free.
pub fn with_scoped_custom_lut<R>(lut: Option<&ActiveCustomLut>, f: impl FnOnce() -> R) -> R {
    let Some(custom) = lut else {
        return f();
    };
    let thread_id = std::thread::current().id();
    let mut normalized = custom.clone();
    normalized.title = normalize_lut_title(normalized.title.as_deref());
    if normalized.blake3_hex.trim().is_empty() {
        normalized.blake3_hex = compute_lut_blake3_hex(
            &normalized.floats,
            normalized.dimension,
            normalized.color_space,
        );
    }
    let previous = {
        let mut map = scoped_custom_luts()
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        SCOPED_CUSTOM_LUT_COUNT.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        map.insert(thread_id, normalized)
    };
    let _guard = ScopedCustomLutGuard {
        thread_id,
        previous,
    };
    f()
}

fn get_scoped_custom_lut() -> Option<ActiveCustomLut> {
    if SCOPED_CUSTOM_LUT_COUNT.load(std::sync::atomic::Ordering::Acquire) == 0 {
        return None;
    }
    let map = scoped_custom_luts()
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    map.get(&std::thread::current().id()).cloned()
}

fn lock_active_custom_lut() -> std::sync::MutexGuard<'static, Option<ActiveCustomLut>> {
    ACTIVE_CUSTOM_LUT
        .get_or_init(|| std::sync::Mutex::new(None))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn preset_lut_cache_33() -> &'static PresetLutCache33 {
    PRESET_LUT_CACHE_33.get_or_init(|| {
        let mut buffers = HashMap::new();
        let mut non_identity_stocks = HashSet::new();
        let mut decoded_assets: HashMap<EmbeddedLutAsset, (Arc<Vec<f32>>, bool)> = HashMap::new();
        let mut shared_identity: Option<Arc<Vec<f32>>> = None;
        for &id in FilmStockId::all() {
            if let Some(asset) = embedded_lut_asset_for_stock(id) {
                let resolved = if let Some(cached) = decoded_assets.get(&asset) {
                    Some((Arc::clone(&cached.0), cached.1))
                } else {
                    match decode_embedded_lut_cube(asset) {
                        Ok(lut) => {
                            let is_id = lut.is_identity();
                            let arc = if is_id {
                                Arc::clone(shared_identity.get_or_insert_with(|| {
                                    Arc::new(lut.resample_rgba_floats(SHADER_BUFFER_LUT_DIM))
                                }))
                            } else {
                                Arc::new(lut.resample_rgba_floats(SHADER_BUFFER_LUT_DIM))
                            };
                            decoded_assets.insert(asset, (Arc::clone(&arc), is_id));
                            Some((arc, is_id))
                        }
                        Err(err) => {
                            log::warn!("Failed decoding embedded LUT for {id:?}: {err}");
                            None
                        }
                    }
                };
                if let Some((arc, is_id)) = resolved {
                    if !is_id {
                        non_identity_stocks.insert(id);
                    }
                    buffers.insert(id, arc);
                }
            }
        }
        PresetLutCache33 {
            buffers,
            non_identity_stocks,
        }
    })
}

static ACTIVE_CUSTOM_LUT_GENERATION: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(1);

/// Monotonic generation counter incremented whenever [`set_active_custom_lut`] updates the global
/// user-imported 3D LUT so live preview caches invalidate without locking on steady frames.
#[must_use]
pub fn active_custom_lut_generation() -> u64 {
    ACTIVE_CUSTOM_LUT_GENERATION.load(std::sync::atomic::Ordering::Acquire)
}

/// Sets or clears the active user-imported custom 3D LUT (`2..=65` lattice + [`LutColorSpace`]).
///
/// # Errors
///
/// Returns an error if `dimension` is outside `2..=65` or `floats.len() != dimension^3 * 4`.
pub fn set_active_custom_lut(mut lut: Option<ActiveCustomLut>) -> Result<(), String> {
    if let Some(custom) = &mut lut {
        if !(MIN_CUSTOM_LUT_DIM_U32..=MAX_CUSTOM_LUT_DIM_U32).contains(&custom.dimension) {
            return Err(format!(
                "Custom LUT dimension {} outside supported [2, 65] range",
                custom.dimension
            ));
        }
        let Some(inferred_dim) = infer_lut_dim_from_rgba_floats(&custom.floats) else {
            return Err(format!(
                "Custom LUT buffer length {} is not a valid RGBA32F cube",
                custom.floats.len()
            ));
        };
        if inferred_dim != custom.dimension {
            return Err(format!(
                "Custom LUT dimension mismatch: declared {}^3, buffer is {inferred_dim}^3",
                custom.dimension
            ));
        }
        custom.title = normalize_lut_title(custom.title.as_deref());
        if custom.blake3_hex.trim().is_empty() {
            custom.blake3_hex =
                compute_lut_blake3_hex(&custom.floats, custom.dimension, custom.color_space);
        }
    }
    *lock_active_custom_lut() = lut;
    ACTIVE_CUSTOM_LUT_GENERATION.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    Ok(())
}

/// Returns the active user-imported custom 3D LUT, if one is loaded.
#[must_use]
pub fn get_active_custom_lut() -> Option<ActiveCustomLut> {
    lock_active_custom_lut().clone()
}

/// Returns the active user-imported custom 3D LUT for the current thread (preferring any
/// thread-scoped override over the process-global slot), excluding built-in film stocks.
#[must_use]
pub fn get_effective_custom_lut() -> Option<ActiveCustomLut> {
    get_scoped_custom_lut().or_else(get_active_custom_lut)
}

/// Resolves the active 3D LUT (`17^3`–`65^3` thread-scoped or global custom `.cube` LUT, or `33^3`
/// built-in `stock` LUT).
#[must_use]
pub fn resolve_active_lut(stock: Option<FilmStockId>) -> Option<ActiveCustomLut> {
    get_effective_custom_lut().or_else(|| {
        let id = stock?;
        let cache = preset_lut_cache_33();
        let floats = cache
            .non_identity_stocks
            .contains(&id)
            .then(|| cache.buffers.get(&id).cloned())
            .flatten()?;
        Some(ActiveCustomLut {
            floats,
            dimension: BUFFER_LUT_DIM_U32,
            color_space: LutColorSpace::PostDisplay,
            title: None,
            blake3_hex: String::new(),
        })
    })
}

/// Resolves the active 3D LUT for `recipe` and optional `stock_id`, blending toward the identity
/// lattice in `f32` when `recipe.stock_intensity < 1.0`.
#[must_use]
pub fn resolve_recipe_active_lut(
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Option<ActiveCustomLut> {
    let lut = resolve_active_lut(stock_id.or(recipe.film_stock))?;
    apply_intensity_to_active_lut(lut, recipe.stock_intensity)
}

/// Sets or clears the active user-imported custom `33x33x33` [`LutColorSpace::PostDisplay`] LUT buffer.
///
/// # Errors
///
/// Returns an error if the custom LUT buffer length is not `33 * 33 * 33 * 4` floats.
pub fn set_active_custom_lut_33(lut: Option<Arc<Vec<f32>>>) -> Result<(), String> {
    const EXPECTED_LEN: usize = SHADER_BUFFER_LUT_DIM
        * SHADER_BUFFER_LUT_DIM
        * SHADER_BUFFER_LUT_DIM
        * LUT_TEXEL_COMPONENTS;
    let wrapped = match lut {
        Some(floats) => {
            let actual_len = floats.len();
            if actual_len != EXPECTED_LEN {
                return Err(format!(
                    "Custom LUT buffer size {actual_len} != {EXPECTED_LEN}"
                ));
            }
            Some(ActiveCustomLut {
                floats,
                dimension: BUFFER_LUT_DIM_U32,
                color_space: LutColorSpace::PostDisplay,
                title: None,
                blake3_hex: String::new(),
            })
        }
        None => None,
    };
    set_active_custom_lut(wrapped)
}

/// Resolves the active `33x33x33` 3D LUT buffer (resampling non-`33^3` custom LUTs to `33^3`).
#[must_use]
pub fn resolve_active_lut_33(stock: Option<FilmStockId>) -> Option<Arc<Vec<f32>>> {
    resolve_active_lut(stock).map(|lut| lut.floats_33())
}

fn embedded_lut_asset_for_stock(stock: FilmStockId) -> Option<EmbeddedLutAsset> {
    match stock {
        FilmStockId::Standard
        | FilmStockId::NostalgicSun
        | FilmStockId::StreetNeg
        | FilmStockId::Vivid400
        | FilmStockId::SundayMorning
        | FilmStockId::Tungsten800T
        | FilmStockId::CompactCcd => None,
        FilmStockId::Golden200 => Some(EmbeddedLutAsset::Golden200),
        FilmStockId::Chrome64 => Some(EmbeddedLutAsset::Chrome64),
        FilmStockId::IronAndSilver | FilmStockId::ClassicBw => Some(EmbeddedLutAsset::ClassicBw),
        FilmStockId::FadedNewsprint => Some(EmbeddedLutAsset::MMonochrome),
    }
}

/// Returns the cached `33x33x33` RGBA32F 3D LUT buffer for `stock`, if the stock uses a LUT.
#[must_use]
pub fn get_preset_lut_33(stock: FilmStockId) -> Option<Arc<Vec<f32>>> {
    preset_lut_cache_33().buffers.get(&stock).cloned()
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

/// Evaluates the exact Rust/WGSL tone curve transfer function at `num_points` evenly-spaced inputs.
#[must_use]
// SAFETY-OF-CAST: Sample index and count (8..=512) fit losslessly in f32.
#[expect(
    clippy::cast_precision_loss,
    reason = "sample index and count (8..=512) fit losslessly in f32"
)]
pub fn sample_tone_curves(recipe: &FilmRecipe, num_points: u32) -> ToneCurveSamples {
    let count = num_points.clamp(MIN_CURVE_SAMPLE_POINTS, MAX_CURVE_SAMPLE_POINTS) as usize;
    let mut x_axis = Vec::with_capacity(count);
    let mut master_luma = Vec::with_capacity(count);
    let mut red = Vec::with_capacity(count);
    let mut green = Vec::with_capacity(count);
    let mut blue = Vec::with_capacity(count);

    let ev = if recipe.exposure_compensation.is_finite() {
        recipe.exposure_compensation
    } else {
        0.0
    };
    let ev_gain = if ev.abs() > 1.0e-4 { ev.exp2() } else { 1.0 };
    let denom = (count.saturating_sub(1)).max(1) as f32;
    for i in 0..count {
        let x = i as f32 / denom;
        x_axis.push(x);

        // Smooth C^inf Naka-Rushton / filmic exposure response (exact identity at 0 EV,
        // anchored at 0 -> 0 and rolling smoothly into 1 -> 1 for non-zero EV).
        let x_exposed = if (ev_gain - 1.0).abs() > 1.0e-4 {
            ((ev_gain * x) / (1.0 + (ev_gain - 1.0) * x)).clamp(0.0, 1.0)
        } else {
            x
        };
        let base_raw = evaluate_master_curve_scalar(x_exposed, recipe);
        let eval_ch = |toe: f32, shoulder: f32| {
            crate::color_science::zone_system::apply_hd_zone_curve_scalar(
                evaluate_channel_curve_scalar(base_raw, toe, shoulder),
                recipe.hd_gamma,
                recipe.hd_toe,
                recipe.hd_shoulder,
                recipe.curves_midpoint,
            )
        };
        master_luma.push(eval_ch(0.0, 0.0));
        red.push(eval_ch(recipe.curves_toe_r, recipe.curves_shoulder_r));
        green.push(eval_ch(recipe.curves_toe_g, recipe.curves_shoulder_g));
        blue.push(eval_ch(recipe.curves_toe_b, recipe.curves_shoulder_b));
    }

    ToneCurveSamples {
        x_axis,
        master_luma,
        red,
        green,
        blue,
    }
}

/// Evaluates the display-referred master curve (shadow lift, highlight rolloff, contrast, then
/// the S-curve) on a scalar in `[0.0, 1.0]`; see [`crate::tone_curves`].
#[must_use]
pub fn evaluate_master_curve_scalar(x_in: f32, recipe: &FilmRecipe) -> f32 {
    let adjusted = apply_display_adjustments_scalar(x_in.clamp(0.0, 1.0), recipe).clamp(0.0, 1.0);
    let punched = apply_hdr_contrast_scalar(adjusted, recipe).clamp(0.0, 1.0);
    let midpoint = recipe
        .curves_midpoint
        .clamp(CURVE_MIDPOINT_MIN, CURVE_MIDPOINT_MAX);
    apply_s_curve_scalar(punched, midpoint).clamp(0.0, 1.0)
}

/// Evaluates `C^1`-continuous per-channel toe and shoulder adjustments matching
/// `apply_channel_curve` in `color_science.tmpl.wgsl` (`f(0)=0, f(0.5)=0.5, f(1)=1, f'(0.5^-)=f'(0.5^+)=1`).
#[must_use]
pub fn evaluate_channel_curve_scalar(val: f32, toe: f32, shoulder: f32) -> f32 {
    let v = val.clamp(0.0, 1.0);
    if toe == 0.0 && shoulder == 0.0 {
        return v;
    }
    if v < S_CURVE_NEUTRAL_MIDPOINT {
        let u = v * 2.0;
        let one_m_u = 1.0 - u;
        let k_toe = toe.clamp(-1.0, 1.0) * CHANNEL_CURVE_HERMITE_STRENGTH;
        (S_CURVE_NEUTRAL_MIDPOINT * (u - k_toe * u * one_m_u * one_m_u))
            .clamp(0.0, S_CURVE_NEUTRAL_MIDPOINT)
    } else {
        let u = (v - S_CURVE_NEUTRAL_MIDPOINT) * 2.0;
        let k_sh = shoulder.clamp(-1.0, 1.0) * CHANNEL_CURVE_HERMITE_STRENGTH;
        (S_CURVE_NEUTRAL_MIDPOINT + S_CURVE_NEUTRAL_MIDPOINT * (u + k_sh * u * u * (1.0 - u)))
            .clamp(S_CURVE_NEUTRAL_MIDPOINT, 1.0)
    }
}

/// Default number of sample points for tone curve UI visualization.
#[must_use]
pub const fn default_curve_sample_points() -> u32 {
    DEFAULT_CURVE_SAMPLE_POINTS
}

#[cfg(test)]
mod distinctness_tests;
#[cfg(test)]
mod naturalness_tests;
#[cfg(test)]
mod tests;
