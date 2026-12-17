//! Strongly-typed mode enums and lossless legacy serde codecs for [`super::FilmRecipe`].
//!
//! Every mode field on [`super::FilmRecipe`] and [`super::SparseRecipeDelta`] deserializes
//! losslessly from:
//! - Legacy `.filmic` v1 / XMP / deep-link integer codes (`0`, `1`, `2`, ..., or blade counts
//!   `0, 5, 6, 7, 8, 9` for [`ApertureBladeCount`]),
//! - Legacy human/display string labels (e.g., `"sRGB"`, `"Display P3"`, `"display-p3"`), and
//! - Canonical Rust enum variant names (e.g., `"AgX"`, `"Reinhard"`, `"Six"`, `"DisplayP3"`).

use std::{fmt, marker::PhantomData};

use serde::{
    Deserialize, Deserializer, Serialize,
    de::{self, Visitor},
};

use crate::{
    color_science::{
        bleach_bypass::BleachBypassMode, cross_processing::CrossProcessMode,
        infrared::InfraredMode, solarization::SolarizationMode, toning::DarkroomToner,
        working_space::OutputColorSpace,
    },
    optics::{
        AnamorphicCoating, AnamorphicDesqueeze, ApertureBladeCount, FramingAspectRatio,
        FramingMaskOpacity,
    },
    presets::{FilmFormatGauge, FilmStockId, film_stock_id_from_str},
};

/// Pipeline input color/transfer domain (`0 = Rgb`, `1 = Raw`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum RecipeInputDomain {
    /// Display-referred 8-bit RGB input (live ISP frames, JPEG/PNG imports; `code = 0`).
    Rgb = 0,
    /// Sensor-linear Bayer RAW negative input (DNG/RAW; `code = 1`).
    #[default]
    Raw = 1,
}

impl RecipeInputDomain {
    /// Returns all canonical [`RecipeInputDomain`] variants in order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[Self::Rgb, Self::Raw]
    }

    /// Integer code (`0 = Rgb`, `1 = Raw`) packed into GPU push constants and shaders.
    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }

    /// Reconstructs a [`RecipeInputDomain`] from its integer code (`0 = Rgb`, non-zero = `Raw`).
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        if code <= 0 { Self::Rgb } else { Self::Raw }
    }

    /// Returns `true` when this recipe targets sensor-linear RAW input ([`Self::Raw`]).
    #[must_use]
    pub const fn is_raw(self) -> bool {
        matches!(self, Self::Raw)
    }

    /// Human-readable input pipeline label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Raw => "RAW (Sensor-Linear)",
            Self::Rgb => "RGB (Display-Referred)",
        }
    }
}

/// Focus peaking edge-highlight color (`0 = Red`, `1 = Green`, `2 = Blue`, `3 = Yellow`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum FocusPeakingColor {
    /// High-contrast red focus-peaking edge highlight (`code = 0`).
    #[default]
    Red = 0,
    /// High-contrast green focus-peaking edge highlight (`code = 1`).
    Green = 1,
    /// High-contrast blue focus-peaking edge highlight (`code = 2`).
    Blue = 2,
    /// High-contrast amber/yellow focus-peaking edge highlight (`code = 3`).
    Yellow = 3,
}

impl FocusPeakingColor {
    /// Returns all canonical [`FocusPeakingColor`] variants in selector order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[Self::Red, Self::Green, Self::Blue, Self::Yellow]
    }

    /// Integer code (`0..=3`) packed into GPU shader push constants and CPU peaking kernels.
    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }

    /// Reconstructs a [`FocusPeakingColor`] from its integer code (`0..=3`).
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Green,
            2 => Self::Blue,
            3 => Self::Yellow,
            _ => Self::Red,
        }
    }

    /// Human-readable focus peaking color label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Red => "Red",
            Self::Green => "Green",
            Self::Blue => "Blue",
            Self::Yellow => "Yellow",
        }
    }
}

/// Sensor log transfer curve encoding/decoding stage (`0 = LinearScene`, `1 = FilmicLog2`, `2 = AcesCct`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SensorLogMode {
    /// Standard linear-scene or display-referred pipeline without log encoding/decoding (`code = 0`).
    #[default]
    LinearScene = 0,
    /// Encode scene-linear sensor data into logarithmic grading space (`code = 1`).
    FilmicLog2 = 1,
    /// Decode incoming logarithmic footage (`ACEScct` / log) back to linear before grading (`code = 2`).
    AcesCct = 2,
}

impl SensorLogMode {
    /// Returns all canonical [`SensorLogMode`] variants in selector order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[Self::LinearScene, Self::FilmicLog2, Self::AcesCct]
    }

    /// Integer code (`0..=2`) packed into GPU shader push constants.
    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }

    /// Reconstructs a [`SensorLogMode`] from its integer code (`0..=2`).
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::FilmicLog2,
            2 => Self::AcesCct,
            _ => Self::LinearScene,
        }
    }

    /// Human-readable log transfer stage label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::LinearScene => "Off (Linear)",
            Self::FilmicLog2 => "Encode (Log)",
            Self::AcesCct => "Decode (Log to Linear)",
        }
    }
}

/// Scene-to-display tonemapping operator (`0 = AgX`, `1 = Aces`, `2 = Reinhard`, `3 = Sigmoid`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum TonemapMode {
    /// Neutral chromaticity-preserving `AgX` view transform (`code = 0`).
    #[default]
    AgX = 0,
    /// High-contrast `ACES` filmic fitted curve (`code = 1`).
    Aces = 1,
    /// Extended `Reinhard` smooth luminance compression (`code = 2`).
    Reinhard = 2,
    /// Energy-conserving hue-preserving generalized log-logistic `Sigmoid` curve (`code = 3`).
    Sigmoid = 3,
}

impl TonemapMode {
    /// Returns all canonical [`TonemapMode`] variants in selector order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[Self::AgX, Self::Aces, Self::Reinhard, Self::Sigmoid]
    }

    /// Integer code (`0..=3`) packed into GPU shader push constants and CPU tone curves.
    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }

    /// Reconstructs a [`TonemapMode`] from its integer code (`0..=3`).
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Aces,
            2 => Self::Reinhard,
            3 => Self::Sigmoid,
            _ => Self::AgX,
        }
    }

    /// Human-readable tonemapping operator label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::AgX => "AgX (Default)",
            Self::Aces => "ACES Filmic",
            Self::Reinhard => "Reinhard",
            Self::Sigmoid => "Sigmoid",
        }
    }
}

/// Lossless legacy integer / display-label / canonical-variant deserializer codec for
/// [`super::FilmRecipe`] mode enums.
pub trait RecipeModeCodec: Copy + Sized + 'static {
    /// Type name reported in deserialization errors.
    const TYPE_NAME: &'static str;

    /// Reconstructs this enum from a legacy JSON integer code.
    fn from_legacy_int(code: i64) -> Self;

    /// Optionally reconstructs this enum from a JSON boolean (`false`/`true`).
    #[must_use]
    fn from_legacy_bool(_value: bool) -> Option<Self> {
        None
    }

    /// Parses this enum from a canonical variant name, human label, or legacy string alias.
    fn from_legacy_str(text: &str) -> Option<Self>;
}

const fn saturating_i64_to_i32(value: i64) -> i32 {
    if value < i32::MIN as i64 {
        i32::MIN
    } else if value > i32::MAX as i64 {
        i32::MAX
    } else {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "value is explicitly clamped to [i32::MIN, i32::MAX]"
        )]
        {
            value as i32
        }
    }
}

const fn saturating_i64_to_u8(value: i64) -> u8 {
    if value <= 0 {
        0
    } else if value >= u8::MAX as i64 {
        u8::MAX
    } else {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "value is explicitly clamped to [0, u8::MAX]"
        )]
        {
            value as u8
        }
    }
}

/// Deserializes any [`RecipeModeCodec`] enum from a canonical variant string, legacy display
/// label, or legacy integer code.
///
/// # Errors
///
/// Returns a serde deserialization error if the value is neither an integer nor a recognized
/// variant/label string.
pub(crate) fn deserialize_recipe_mode<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: RecipeModeCodec,
{
    struct ModeVisitor<T>(PhantomData<T>);

    impl<T: RecipeModeCodec> Visitor<'_> for ModeVisitor<T> {
        type Value = T;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(
                formatter,
                "a {} variant name, label, or legacy integer code",
                T::TYPE_NAME
            )
        }

        fn visit_bool<E: de::Error>(self, value: bool) -> Result<Self::Value, E> {
            T::from_legacy_bool(value).ok_or_else(|| {
                de::Error::custom(format!("unexpected boolean {value} for {}", T::TYPE_NAME))
            })
        }

        fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
            Ok(T::from_legacy_int(value))
        }

        fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
            Ok(T::from_legacy_int(i64::try_from(value).unwrap_or(i64::MAX)))
        }

        fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
            T::from_legacy_str(value).ok_or_else(|| {
                de::Error::custom(format!(
                    "unknown {} variant or alias: {value:?}",
                    T::TYPE_NAME
                ))
            })
        }
    }

    deserializer.deserialize_any(ModeVisitor(PhantomData))
}

/// Deserializes `Option<T>` for sparse recipe deltas using [`deserialize_recipe_mode`] on `Some`.
///
/// # Errors
///
/// Returns a serde deserialization error if a non-null value is invalid for `T`.
pub(crate) fn deserialize_opt_recipe_mode<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: RecipeModeCodec,
{
    struct OptModeVisitor<T>(PhantomData<T>);

    impl<'de, T: RecipeModeCodec> Visitor<'de> for OptModeVisitor<T> {
        type Value = Option<T>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(
                formatter,
                "null or a {} variant name, label, or legacy integer code",
                T::TYPE_NAME
            )
        }

        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_some<D: Deserializer<'de>>(
            self,
            deserializer: D,
        ) -> Result<Self::Value, D::Error> {
            deserialize_recipe_mode(deserializer).map(Some)
        }
    }

    deserializer.deserialize_option(OptModeVisitor(PhantomData))
}

macro_rules! impl_recipe_mode_codec {
    (
        $ty:ty,
        from_int: $from_int:expr,
        label_fn: $label_fn:ident,
        variants: [ $( $variant:ident => [ $( $alias:expr ),* $(,)? ] ),* $(,)? ]
    ) => {
        impl RecipeModeCodec for $ty {
            const TYPE_NAME: &'static str = stringify!($ty);

            fn from_legacy_int(code: i64) -> Self {
                ($from_int)(code)
            }

            fn from_legacy_str(text: &str) -> Option<Self> {
                let trimmed = text.trim();
                $(
                    if trimmed.eq_ignore_ascii_case(stringify!($variant))
                        || trimmed.eq_ignore_ascii_case(<$ty>::$variant.$label_fn())
                        $( || trimmed.eq_ignore_ascii_case($alias) )*
                    {
                        return Some(<$ty>::$variant);
                    }
                )*
                None
            }
        }
    };
}

impl_recipe_mode_codec!(
    FocusPeakingColor,
    from_int: |c| FocusPeakingColor::from_code(saturating_i64_to_i32(c)),
    label_fn: label,
    variants: [
        Red => [],
        Green => [],
        Blue => [],
        Yellow => ["Amber"],
    ]
);

impl_recipe_mode_codec!(
    SensorLogMode,
    from_int: |c| SensorLogMode::from_code(saturating_i64_to_i32(c)),
    label_fn: label,
    variants: [
        LinearScene => ["Linear", "Off", "linear_scene", "linear-scene"],
        FilmicLog2 => ["Studio Log 2", "Encode", "Log", "filmic_log2", "filmic-log2"],
        AcesCct => ["ACEScct", "Decode", "aces_cct", "aces-cct"],
    ]
);

impl_recipe_mode_codec!(
    TonemapMode,
    from_int: |c| TonemapMode::from_code(saturating_i64_to_i32(c)),
    label_fn: label,
    variants: [
        AgX => ["agxDefault", "agx_default", "agx-default"],
        Aces => ["ACES", "acesFilmic", "aces_filmic", "aces-filmic"],
        Reinhard => ["reinhardExtended", "reinhard_extended", "reinhard-extended"],
        Sigmoid => [],
    ]
);

impl_recipe_mode_codec!(
    OutputColorSpace,
    from_int: |c| OutputColorSpace::from_code(saturating_i64_to_i32(c)),
    label_fn: canonical_label,
    variants: [
        Srgb => ["s_rgb", "s-rgb", "rec709", "rec.709", "rec-709"],
        DisplayP3 => ["display-p3", "display_p3", "p3", "dci-p3", "dci p3", "dcip3"],
    ]
);

impl_recipe_mode_codec!(
    AnamorphicCoating,
    from_int: |c| AnamorphicCoating::from_code(saturating_i64_to_i32(c)),
    label_fn: label,
    variants: [
        CookeBlue => ["cooke_blue", "cooke-blue"],
        VintageAmber => ["vintage_amber", "vintage-amber"],
        MagentaSciFi => ["magenta_sci_fi", "magenta-sci-fi"],
        NeutralWhite => ["neutral_white", "neutral-white"],
    ]
);

impl_recipe_mode_codec!(
    ApertureBladeCount,
    from_int: |c| ApertureBladeCount::from_blade_count(saturating_i64_to_i32(c)),
    label_fn: label,
    variants: [
        Circular => ["0", "circular (no spikes)"],
        Five => ["5", "5 blades"],
        Six => ["6", "6 blades"],
        Seven => ["7", "7 blades"],
        Eight => ["8", "8 blades"],
        Nine => ["9", "9 blades"],
    ]
);

impl_recipe_mode_codec!(
    AnamorphicDesqueeze,
    from_int: |c| AnamorphicDesqueeze::from_code(saturating_i64_to_i32(c)),
    label_fn: label,
    variants: [
        Spherical1_0x => ["1.0×", "1.0x", "spherical"],
        Desqueeze1_25x => ["1.25×", "1.25x"],
        Desqueeze1_33x => ["1.33×", "1.33x"],
        Desqueeze1_50x => ["1.50×", "1.50x", "1.5x"],
        Desqueeze1_60x => ["1.60×", "1.60x", "1.6x"],
        Desqueeze1_80x => ["1.80×", "1.80x", "1.8x"],
        Desqueeze2_00x => ["2.00×", "2.00x", "2.0x"],
    ]
);

impl_recipe_mode_codec!(
    FramingAspectRatio,
    from_int: |c| FramingAspectRatio::from_code(saturating_i64_to_i32(c)),
    label_fn: label,
    variants: [
        OpenGate => ["GATE", "open_gate", "open-gate"],
        Ratio16x9 => ["16:9"],
        Ratio1_85x1 => ["1.85", "1.85:1"],
        Ratio2_35x1 => ["2.35", "2.35:1"],
        Ratio2_39x1 => ["2.39", "2.39:1"],
        Ratio2_76x1 => ["2.76", "2.76:1"],
        Ratio1_66x1 => ["1.66", "1.66:1"],
        Ratio1_375x1 => ["1.375", "1.375:1"],
        Ratio1x1 => ["1:1"],
        Ratio4x5 => ["4:5"],
        Ratio65x24 => ["65:24"],
        Ratio3x2 => ["3:2"],
        Ratio4x3 => ["4:3"],
    ]
);

impl_recipe_mode_codec!(
    FramingMaskOpacity,
    from_int: |c| FramingMaskOpacity::from_code(saturating_i64_to_i32(c)),
    label_fn: label,
    variants: [
        Solid100 => ["solid_100", "solid-100"],
        Matte75 => ["matte_75", "matte-75"],
        Matte50 => ["matte_50", "matte-50"],
        LinesOnly => ["lines_only", "lines-only"],
    ]
);

impl_recipe_mode_codec!(
    DarkroomToner,
    from_int: |c| DarkroomToner::from_code(saturating_i64_to_i32(c)),
    label_fn: label,
    variants: [
        None => ["None (Neutral Silver)", "none"],
        Selenium => ["Selenium (Ag₂Se)"],
        Sepia => ["Sepia Sulfide (Ag₂S)"],
        Cyanotype => ["Cyanotype Prussian Blue"],
        PlatinumPalladium => ["Platinum / Palladium (Pt/Pd)", "platinum_palladium", "platinum-palladium"],
        GoldChloride => ["Gold Chloride (AuCl₃)", "gold_chloride", "gold-chloride"],
    ]
);

impl_recipe_mode_codec!(
    CrossProcessMode,
    from_int: |c| CrossProcessMode::from_code(saturating_i64_to_i32(c)),
    label_fn: label,
    variants: [
        None => ["Standard Processing"],
        E6InC41 => ["E-6 in C-41 (Slide in Color Neg)", "e6_in_c41", "e6-in-c41"],
        C41InE6 => ["C-41 in E-6 (Color Neg in Slide)", "c41_in_e6", "c41-in-e6"],
        ColorChrome => ["Color Chrome (Sub-Surface Dye)", "color_chrome", "color-chrome"],
        ColorChromeBlue => ["Color Chrome FX Blue (Sky Depth)", "color_chrome_blue", "color-chrome-blue"],
        LumaSkinPro => ["Capture One Luma & Skin Uniformity", "luma_skin_pro", "luma-skin-pro"],
    ]
);

impl_recipe_mode_codec!(
    SolarizationMode,
    from_int: |c| SolarizationMode::from_code(saturating_i64_to_i32(c)),
    label_fn: label,
    variants: [
        None => ["Disabled"],
        Subtle => ["Subtle Sabattier"],
        Dramatic => ["Dramatic Sabattier"],
    ]
);

impl_recipe_mode_codec!(
    BleachBypassMode,
    from_int: |c| BleachBypassMode::from_code(saturating_i64_to_i32(c)),
    label_fn: label,
    variants: [
        None => ["None (Standard Bleach)"],
        Subtle25 => ["Subtle 25% (ENR Silver)", "subtle_25", "subtle-25"],
        Moderate50 => ["Moderate 50% (Silver Matte)", "moderate_50", "moderate-50"],
        Full100 => ["Full 100% Bleach Bypass", "full_100", "full-100"],
    ]
);

impl_recipe_mode_codec!(
    InfraredMode,
    from_int: |c| InfraredMode::from_code(saturating_i64_to_i32(c)),
    label_fn: label,
    variants: [
        None => ["None"],
        AerochromeEir => ["aerochrome_eir", "aerochrome-eir"],
        WoodEffectBw => ["wood_effect_bw", "wood-effect-bw"],
        SuperColor590 => ["super_color_590", "super-color-590"],
    ]
);

impl_recipe_mode_codec!(
    FilmFormatGauge,
    from_int: |c| FilmFormatGauge::from_code(saturating_i64_to_u8(c)),
    label_fn: label,
    variants: [
        StockDefault => ["stock_default", "stock-default"],
        Super8 => ["super_8", "super-8"],
        HalfFrame18x24 => ["half_frame", "half-frame"],
        FullFrame35mm => ["full_frame_35mm", "full-frame-35mm"],
        Medium6x45 => ["6x45", "medium_6x45", "medium-6x45"],
        Medium6x7 => ["6x7 Medium", "6x7", "medium_6x7", "medium-6x7"],
        Large4x5 => ["4x5 Large", "4x5", "large_4x5", "large-4x5"],
    ]
);

impl RecipeModeCodec for RecipeInputDomain {
    const TYPE_NAME: &'static str = "RecipeInputDomain";

    fn from_legacy_int(code: i64) -> Self {
        Self::from_code(saturating_i64_to_i32(code))
    }

    fn from_legacy_bool(value: bool) -> Option<Self> {
        Some(if value { Self::Raw } else { Self::Rgb })
    }

    fn from_legacy_str(text: &str) -> Option<Self> {
        let trimmed = text.trim();
        if trimmed.eq_ignore_ascii_case("raw")
            || trimmed.eq_ignore_ascii_case(Self::Raw.label())
            || trimmed == "1"
            || trimmed.eq_ignore_ascii_case("true")
        {
            Some(Self::Raw)
        } else if trimmed.eq_ignore_ascii_case("rgb")
            || trimmed.eq_ignore_ascii_case(Self::Rgb.label())
            || trimmed == "0"
            || trimmed.eq_ignore_ascii_case("false")
        {
            Some(Self::Rgb)
        } else {
            None
        }
    }
}

impl RecipeModeCodec for FilmStockId {
    const TYPE_NAME: &'static str = "FilmStockId";

    fn from_legacy_int(code: i64) -> Self {
        usize::try_from(code)
            .ok()
            .and_then(|idx| Self::all().get(idx).copied())
            .unwrap_or_default()
    }

    fn from_legacy_str(text: &str) -> Option<Self> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }
        film_stock_id_from_str(trimmed)
    }
}

/// Canonical default value for [`super::FilmRecipe::film_stock`] when omitted from JSON.
#[must_use]
pub const fn default_recipe_film_stock() -> Option<FilmStockId> {
    Some(FilmStockId::Standard)
}

/// Deserializes `Option<FilmStockId>` for [`super::FilmRecipe::film_stock`] and
/// [`super::SparseRecipeDelta::film_stock`], preserving unset (`null`, `""`) and custom stock
/// strings as `None` while resolving all canonical variant names and legacy aliases to `Some(id)`.
///
/// # Errors
///
/// Returns a serde deserialization error if the JSON value is neither null, a string, nor an
/// integer stock index.
pub(crate) fn deserialize_opt_film_stock<'de, D>(
    deserializer: D,
) -> Result<Option<FilmStockId>, D::Error>
where
    D: Deserializer<'de>,
{
    struct OptFilmStockVisitor;

    impl Visitor<'_> for OptFilmStockVisitor {
        type Value = Option<FilmStockId>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("null, a FilmStockId variant/alias string, or a stock index")
        }

        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
            Ok(usize::try_from(value)
                .ok()
                .and_then(|idx| FilmStockId::all().get(idx).copied()))
        }

        fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
            Ok(usize::try_from(value)
                .ok()
                .and_then(|idx| FilmStockId::all().get(idx).copied()))
        }

        fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                return Ok(None);
            }
            if let Some(id) = film_stock_id_from_str(trimmed) {
                Ok(Some(id))
            } else {
                log::debug!(
                    "Unrecognized custom film_stock {trimmed:?}; preserving film_stock = None"
                );
                Ok(None)
            }
        }
    }

    deserializer.deserialize_any(OptFilmStockVisitor)
}
