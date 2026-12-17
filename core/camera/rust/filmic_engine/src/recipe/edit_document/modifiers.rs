//! Strongly-typed 3-layer non-destructive modifier types, document format headers, capability
//! derivations, saved filter stack documents, and error enums.
//!
//! All stage scopes, cardinalities, media-support rules, and Film Roll lock rules are derived via
//! exhaustive `const fn` matches on [`RecipeModifierPayload`] with zero wildcard arms.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{
    capture::photo_frame::PhotoFrameStyle,
    color_science::{
        OpticalMistProfile, SpectralGlassFilter, bleach_bypass::BleachBypassMode,
        cross_processing::CrossProcessMode, infrared::InfraredMode, solarization::SolarizationMode,
        toning::DarkroomToner,
    },
    constants::{
        MAX_HALATION_BOUNCES, MAX_OPTICAL_MIST_SCALE, MAX_OPTICAL_MIST_STRENGTH,
        MAX_OPTICAL_MIST_WARMTH, MIN_HALATION_BOUNCES, MIN_OPTICAL_MIST_SCALE,
        MIN_OPTICAL_MIST_WARMTH,
    },
    optics::{AnamorphicCoating, ApertureBladeCount},
    presets::FilmFormatGauge,
    recipe::{
        FILMIC_FILE_EXTENSION, HalationResponseMode, MonoContrastFilter, default_halation_bounces,
        default_optical_mist_scale,
    },
};

/// Wire string for legacy flat [`super::FilmRecipe`] documents (`"filmic-recipe-v1"`).
pub const FORMAT_RECIPE_V1_WIRE: &str = "filmic-recipe-v1";
/// Wire string for 3-layer [`super::PhotoEditDocument`] documents (`"filmic-edit-doc-v2"`).
pub const FORMAT_EDIT_DOC_V2_WIRE: &str = "filmic-edit-doc-v2";
/// Wire string for standalone reusable [`SavedFilterStackDocument`] files (`"filmic-filter-stack-v1"`).
pub const FORMAT_FILTER_STACK_V1_WIRE: &str = "filmic-filter-stack-v1";

/// Minimum modifier push/pull stop delta (`-2.0` stops).
pub const MIN_PUSH_PULL_STOPS: f32 = -2.0;
/// Maximum modifier push/pull stop delta (`+3.0` stops).
pub const MAX_PUSH_PULL_STOPS: f32 = 3.0;
/// Default optical mist strength when added to a modifier stack.
pub const DEFAULT_MODIFIER_MIST_STRENGTH: f32 = 0.28;
/// Default film grain strength when added as a modifier.
pub const DEFAULT_MODIFIER_GRAIN_STRENGTH: f32 = 0.22;
/// Default optical halation strength when added as a modifier.
pub const DEFAULT_MODIFIER_HALATION_STRENGTH: f32 = 0.24;
/// Default glass diffusion strength when added as a modifier.
pub const DEFAULT_MODIFIER_DIFFUSION_STRENGTH: f32 = 0.25;
/// Default light leak strength when added as a modifier.
pub const DEFAULT_MODIFIER_LIGHT_LEAK_STRENGTH: f32 = 0.30;
/// Default optical vignette strength when added as a modifier.
pub const DEFAULT_MODIFIER_VIGNETTE_STRENGTH: f32 = 0.22;
/// Default clarity delta when added as a modifier.
pub const DEFAULT_MODIFIER_CLARITY_STRENGTH: f32 = 0.20;
/// Default dehaze delta when added as a modifier.
pub const DEFAULT_MODIFIER_DEHAZE_STRENGTH: f32 = 0.20;
/// Default creative denoise luma strength.
pub const DEFAULT_MODIFIER_DENOISE_LUMA: f32 = 0.25;
/// Default creative denoise chroma strength.
pub const DEFAULT_MODIFIER_DENOISE_CHROMA: f32 = 0.45;
/// Default paper toner intensity.
pub const DEFAULT_MODIFIER_TONER_STRENGTH: f32 = 0.35;
/// Default bleach bypass intensity.
pub const DEFAULT_MODIFIER_BLEACH_STRENGTH: f32 = 0.45;
/// Default Sabattier solarization threshold.
pub const DEFAULT_MODIFIER_SOLARIZATION_THRESHOLD: f32 = 0.50;
/// Minimum Sabattier solarization threshold.
pub const MIN_MODIFIER_SOLARIZATION_THRESHOLD: f32 = 0.10;
/// Maximum Sabattier solarization threshold.
pub const MAX_MODIFIER_SOLARIZATION_THRESHOLD: f32 = 0.90;
/// Maximum allowed modifier strength scalar (`2.0` accommodates `OpticalMist` `[0.0, 2.0]`).
pub const MAX_MODIFIER_STRENGTH: f32 = MAX_OPTICAL_MIST_STRENGTH;

/// Canonical strongly-typed schema header embedded in `.filmic` JSON documents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum FilmicDocumentFormat {
    /// Legacy flat `FilmRecipe` document (`"filmic-recipe-v1"`).
    #[serde(rename = "filmic-recipe-v1")]
    RecipeV1,
    /// Layered 3-tier non-destructive edit document (`"filmic-edit-doc-v2"`).
    #[default]
    #[serde(rename = "filmic-edit-doc-v2")]
    EditDocV2,
    /// Standalone reusable Layer-3 filter stack (`"filmic-filter-stack-v1"`).
    #[serde(rename = "filmic-filter-stack-v1")]
    FilterStackV1,
}

impl FilmicDocumentFormat {
    /// Canonical JSON wire identifier for this format.
    #[must_use]
    pub const fn wire_str(self) -> &'static str {
        match self {
            Self::RecipeV1 => FORMAT_RECIPE_V1_WIRE,
            Self::EditDocV2 => FORMAT_EDIT_DOC_V2_WIRE,
            Self::FilterStackV1 => FORMAT_FILTER_STACK_V1_WIRE,
        }
    }
}

/// Monotonic strongly-typed identifier uniquely addressing a [`RecipeModifier`] inside a document.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct ModifierId {
    /// Non-zero monotonic sequence number within the owning document or filter stack.
    pub value: u64,
}

impl ModifierId {
    /// Constructs a [`ModifierId`] from a raw monotonic sequence number.
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self { value }
    }
}

/// How an active Layer-3 [`RecipeModifier`] combines with the underlying Layer-2 stock baseline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ModifierBlendMode {
    /// Adds a signed/scaled delta on top of the stock's baseline value (`+`).
    #[default]
    RelativeDelta,
    /// Replaces the stock's baseline value with the modifier's explicit value (`=`).
    Override,
    /// Explicitly strips the stock's baseline effect down to zero (`⊘`, e.g., remove stock grain).
    StripToZero,
}

impl ModifierBlendMode {
    /// Advances to the next valid blend mode for a UI cycle tap (`+` -> `=` -> `⊘` -> `+`).
    #[must_use]
    pub const fn next_cycled(self, supports_strip_to_zero: bool) -> Self {
        match self {
            Self::RelativeDelta => Self::Override,
            Self::Override if supports_strip_to_zero => Self::StripToZero,
            Self::Override | Self::StripToZero => Self::RelativeDelta,
        }
    }

    /// Single-character monochrome glyph rendered inside compact Filter Stack rows.
    #[must_use]
    pub const fn glyph(self) -> &'static str {
        match self {
            Self::RelativeDelta => "+",
            Self::Override => "=",
            Self::StripToZero => "⊘",
        }
    }
}

/// Physical stage scope of a Layer-3 modifier, governing Film Roll lock rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ModifierStageScope {
    /// Screw-on optical filter mounted in front of the lens (freely swappable mid-roll!).
    LensAttachment,
    /// Chemical lab development bath (locked roll-wide while shooting an active Film Roll).
    LabProcess,
    /// Emulsion texture, halation, or creative noise/micro-contrast shaping.
    TextureAndDetail,
    /// Post-grade framing, rebate, or creative `.cube` LUT finish overlay.
    FinishOverlay,
}

impl ModifierStageScope {
    /// Returns `true` when this stage can be changed mid-roll while `isStockLocked == true`.
    #[must_use]
    pub const fn allowed_while_roll_locked(self) -> bool {
        match self {
            Self::LensAttachment | Self::FinishOverlay => true,
            Self::LabProcess | Self::TextureAndDetail => false,
        }
    }
}

/// Whether at most one instance of a modifier kind may exist in a stack or multiple may stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ModifierCardinality {
    /// Upserting replaces/updates the existing modifier of the same [`ModifierKind`].
    Singular,
    /// Multiple instances may coexist in order (e.g. stacked `.cube` LUTs).
    MultiInstance,
}

/// Media types where a modifier is physically supported and visible in the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ModifierMediaSupport {
    /// Supported identically on still photos, live viewfinder, and video clips.
    PhotoAndVideo,
    /// Applies only to still photos (auto-hidden when grading video clips).
    StillPhotoOnly,
}

/// Discriminant enum mirroring every [`RecipeModifierPayload`] variant for catalog ordering,
/// deduplication, and vector icon mapping without string keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ModifierKind {
    FilmGrain,
    Halation,
    OpticalMist,
    GlassDiffusion,
    SpectralGlass,
    MonoContrastGlass,
    Infrared,
    LightLeak,
    Vignette,
    LensFlare,
    Clarity,
    Dehaze,
    Denoise,
    PushPull,
    CrossProcess,
    BleachBypass,
    PaperToner,
    Solarization,
    CustomCubeLut,
    PrintFrame,
}

impl ModifierKind {
    /// Ordered catalog list for the monochrome Filter Rack SVG rail.
    #[must_use]
    pub const fn catalog_order() -> &'static [Self] {
        &[
            Self::FilmGrain,
            Self::OpticalMist,
            Self::Halation,
            Self::PushPull,
            Self::PaperToner,
            Self::CrossProcess,
            Self::BleachBypass,
            Self::SpectralGlass,
            Self::MonoContrastGlass,
            Self::GlassDiffusion,
            Self::Infrared,
            Self::LightLeak,
            Self::Vignette,
            Self::LensFlare,
            Self::Clarity,
            Self::Dehaze,
            Self::Denoise,
            Self::Solarization,
            Self::PrintFrame,
            Self::CustomCubeLut,
        ]
    }

    /// Concise 1-word micro-label rendered under the monochrome SVG icon rail.
    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::FilmGrain => "Grain",
            Self::Halation => "Halation",
            Self::OpticalMist => "Mist",
            Self::GlassDiffusion => "Diffuse",
            Self::SpectralGlass => "Glass",
            Self::MonoContrastGlass => "B&W Glass",
            Self::Infrared => "IR",
            Self::LightLeak => "Leak",
            Self::Vignette => "Vignette",
            Self::LensFlare => "Flare",
            Self::Clarity => "Clarity",
            Self::Dehaze => "Dehaze",
            Self::Denoise => "Denoise",
            Self::PushPull => "Push/Pull",
            Self::CrossProcess => "X-Proc",
            Self::BleachBypass => "Bleach",
            Self::PaperToner => "Toner",
            Self::Solarization => "Solarize",
            Self::CustomCubeLut => "LUT",
            Self::PrintFrame => "Frame",
        }
    }

    /// Builds a sensible default [`RecipeModifierPayload`] when tapped on the catalog rail.
    #[must_use]
    pub fn default_payload(self) -> RecipeModifierPayload {
        match self {
            Self::FilmGrain => RecipeModifierPayload::FilmGrain {
                gauge: FilmFormatGauge::FullFrame35mm,
                roughness: 1.0,
                color_correlation: 1.0,
            },
            Self::Halation => RecipeModifierPayload::Halation {
                bounces: default_halation_bounces(),
                response_mode: HalationResponseMode::Additive,
            },
            Self::OpticalMist => RecipeModifierPayload::OpticalMist {
                profile: OpticalMistProfile::ClassicMist,
                scale: default_optical_mist_scale(),
                warmth: 0.0,
            },
            Self::GlassDiffusion => RecipeModifierPayload::GlassDiffusion,
            Self::SpectralGlass => RecipeModifierPayload::SpectralGlass {
                filter: SpectralGlassFilter::Wratten8Yellow,
            },
            Self::MonoContrastGlass => RecipeModifierPayload::MonoContrastGlass {
                filter: MonoContrastFilter::Yellow,
            },
            Self::Infrared => RecipeModifierPayload::Infrared {
                mode: InfraredMode::AerochromeEir,
            },
            Self::LightLeak => RecipeModifierPayload::LightLeak,
            Self::Vignette => RecipeModifierPayload::Vignette,
            Self::LensFlare => RecipeModifierPayload::LensFlare {
                anamorphic_streak: 0.35,
                streak_tint: AnamorphicCoating::CookeBlue,
                ghost_intensity: 0.25,
                spectral_dispersion: 0.15,
                aperture_blades: ApertureBladeCount::Six,
            },
            Self::Clarity => RecipeModifierPayload::Clarity,
            Self::Dehaze => RecipeModifierPayload::Dehaze,
            Self::Denoise => RecipeModifierPayload::Denoise {
                luma: DEFAULT_MODIFIER_DENOISE_LUMA,
                chroma: DEFAULT_MODIFIER_DENOISE_CHROMA,
            },
            Self::PushPull => RecipeModifierPayload::PushPull { stops: 1.0 },
            Self::CrossProcess => RecipeModifierPayload::CrossProcess {
                mode: CrossProcessMode::E6InC41,
            },
            Self::BleachBypass => RecipeModifierPayload::BleachBypass {
                mode: BleachBypassMode::Full100,
            },
            Self::PaperToner => RecipeModifierPayload::PaperToner {
                toner: DarkroomToner::Selenium,
                balance: 0.0,
            },
            Self::Solarization => RecipeModifierPayload::Solarization {
                mode: SolarizationMode::Subtle,
                threshold: DEFAULT_MODIFIER_SOLARIZATION_THRESHOLD,
            },
            Self::CustomCubeLut => RecipeModifierPayload::CustomCubeLut {
                title: "Custom LUT".to_string(),
                lut_path: None,
            },
            Self::PrintFrame => RecipeModifierPayload::PrintFrame {
                style: PhotoFrameStyle::FilmRebate35mm,
                show_film_simulation: true,
                show_exposure_metadata: true,
                show_caption_label: true,
                caption_label: String::new(),
            },
        }
    }
}

/// Strongly-typed tagged payload for a single Layer-3 non-destructive modifier.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RecipeModifierPayload {
    /// Emulsion silver-halide grain (supports `StripToZero` to cleanly disable stock grain).
    FilmGrain {
        gauge: FilmFormatGauge,
        roughness: f32,
        color_correlation: f32,
    },
    /// Multi-bounce anti-halation backing glow (supports `StripToZero`).
    Halation {
        bounces: u32,
        response_mode: HalationResponseMode,
    },
    /// Linear pre-tonemap 9-exponential optical glass mist diffusion.
    OpticalMist {
        profile: OpticalMistProfile,
        scale: f32,
        warmth: f32,
    },
    /// Soft post-tonemap glass diffusion veil.
    GlassDiffusion,
    /// 41-band spectral optical glass filter (Wratten / Orthochromatic / Didymium sodium notch).
    SpectralGlass { filter: SpectralGlassFilter },
    /// Panchromatic monochrome optical contrast Wratten glass filter.
    MonoContrastGlass { filter: MonoContrastFilter },
    /// False-color EIR / Wood-effect / 590 nm infrared emulsion filter.
    Infrared { mode: InfraredMode },
    /// Warm organic film-back light leak flare.
    LightLeak,
    /// Optical corner illumination falloff.
    Vignette,
    /// Anamorphic streak, iris ghosting, and spectral dispersion lens flare.
    LensFlare {
        anamorphic_streak: f32,
        streak_tint: AnamorphicCoating,
        ghost_intensity: f32,
        spectral_dispersion: f32,
        aperture_blades: ApertureBladeCount,
    },
    /// Signed midtone micro-contrast clarity (`strength` interpreted in `[-1.0, +1.0]`).
    Clarity,
    /// Signed atmospheric veiling-glare dehaze (`strength` interpreted in `[-1.0, +1.0]`).
    Dehaze,
    /// Creative noise reduction override (`luma` and `chroma` in `[0.0, 1.0]`).
    Denoise { luma: f32, chroma: f32 },
    /// Chemical lab push/pull development stop offset (`stops` in `[-2.0, +3.0]`).
    PushPull { stops: f32 },
    /// Cross-process / color chrome bath (`E6-in-C41`, `C41-in-E6`, `ColorChrome`, etc.).
    CrossProcess { mode: CrossProcessMode },
    /// Chemical silver-retention bleach bypass bath.
    BleachBypass { mode: BleachBypassMode },
    /// Darkroom print toning bath (`Selenium`, `Sepia`, `Cyanotype`, `Platinum`, `Gold`).
    PaperToner { toner: DarkroomToner, balance: f32 },
    /// Sabattier pseudo-solarization print flash.
    Solarization {
        mode: SolarizationMode,
        threshold: f32,
    },
    /// Custom `.cube` 3D LUT reference (multi-instance stackable).
    CustomCubeLut {
        title: String,
        lut_path: Option<String>,
    },
    /// Photographic border / 35mm sprocketed film rebate using canonical [`PhotoFrameStyle`].
    PrintFrame {
        style: PhotoFrameStyle,
        show_film_simulation: bool,
        show_exposure_metadata: bool,
        show_caption_label: bool,
        caption_label: String,
    },
}

impl RecipeModifierPayload {
    /// Returns the unit [`ModifierKind`] discriminant for this payload.
    #[must_use]
    pub const fn kind(&self) -> ModifierKind {
        match self {
            Self::FilmGrain { .. } => ModifierKind::FilmGrain,
            Self::Halation { .. } => ModifierKind::Halation,
            Self::OpticalMist { .. } => ModifierKind::OpticalMist,
            Self::GlassDiffusion => ModifierKind::GlassDiffusion,
            Self::SpectralGlass { .. } => ModifierKind::SpectralGlass,
            Self::MonoContrastGlass { .. } => ModifierKind::MonoContrastGlass,
            Self::Infrared { .. } => ModifierKind::Infrared,
            Self::LightLeak => ModifierKind::LightLeak,
            Self::Vignette => ModifierKind::Vignette,
            Self::LensFlare { .. } => ModifierKind::LensFlare,
            Self::Clarity => ModifierKind::Clarity,
            Self::Dehaze => ModifierKind::Dehaze,
            Self::Denoise { .. } => ModifierKind::Denoise,
            Self::PushPull { .. } => ModifierKind::PushPull,
            Self::CrossProcess { .. } => ModifierKind::CrossProcess,
            Self::BleachBypass { .. } => ModifierKind::BleachBypass,
            Self::PaperToner { .. } => ModifierKind::PaperToner,
            Self::Solarization { .. } => ModifierKind::Solarization,
            Self::CustomCubeLut { .. } => ModifierKind::CustomCubeLut,
            Self::PrintFrame { .. } => ModifierKind::PrintFrame,
        }
    }

    /// Physical stage scope governing Film Roll locking.
    #[must_use]
    pub const fn stage_scope(&self) -> ModifierStageScope {
        match self {
            Self::OpticalMist { .. }
            | Self::GlassDiffusion
            | Self::SpectralGlass { .. }
            | Self::MonoContrastGlass { .. }
            | Self::Infrared { .. }
            | Self::Vignette
            | Self::LensFlare { .. } => ModifierStageScope::LensAttachment,
            Self::PushPull { .. }
            | Self::CrossProcess { .. }
            | Self::BleachBypass { .. }
            | Self::PaperToner { .. }
            | Self::Solarization { .. } => ModifierStageScope::LabProcess,
            Self::FilmGrain { .. }
            | Self::Halation { .. }
            | Self::LightLeak
            | Self::Clarity
            | Self::Dehaze
            | Self::Denoise { .. } => ModifierStageScope::TextureAndDetail,
            Self::CustomCubeLut { .. } | Self::PrintFrame { .. } => {
                ModifierStageScope::FinishOverlay
            }
        }
    }

    /// Returns whether this modifier deduplicates per kind or supports stacking multiple items.
    #[must_use]
    pub const fn cardinality(&self) -> ModifierCardinality {
        match self {
            Self::CustomCubeLut { .. } => ModifierCardinality::MultiInstance,
            Self::FilmGrain { .. }
            | Self::Halation { .. }
            | Self::OpticalMist { .. }
            | Self::GlassDiffusion
            | Self::SpectralGlass { .. }
            | Self::MonoContrastGlass { .. }
            | Self::Infrared { .. }
            | Self::LightLeak
            | Self::Vignette
            | Self::LensFlare { .. }
            | Self::Clarity
            | Self::Dehaze
            | Self::Denoise { .. }
            | Self::PushPull { .. }
            | Self::CrossProcess { .. }
            | Self::BleachBypass { .. }
            | Self::PaperToner { .. }
            | Self::Solarization { .. }
            | Self::PrintFrame { .. } => ModifierCardinality::Singular,
        }
    }

    /// Returns `true` when [`ModifierBlendMode::StripToZero`] is meaningful for this modifier.
    #[must_use]
    pub const fn supports_strip_to_zero(&self) -> bool {
        match self {
            Self::FilmGrain { .. }
            | Self::Halation { .. }
            | Self::OpticalMist { .. }
            | Self::GlassDiffusion
            | Self::SpectralGlass { .. }
            | Self::MonoContrastGlass { .. }
            | Self::Infrared { .. }
            | Self::LightLeak
            | Self::Vignette
            | Self::LensFlare { .. }
            | Self::Clarity
            | Self::Dehaze
            | Self::Denoise { .. }
            | Self::CrossProcess { .. }
            | Self::BleachBypass { .. }
            | Self::PaperToner { .. }
            | Self::Solarization { .. }
            | Self::PrintFrame { .. } => true,
            Self::PushPull { .. } | Self::CustomCubeLut { .. } => false,
        }
    }

    /// Declares whether the modifier applies to both photos & video or strictly still photos.
    #[must_use]
    pub const fn media_support(&self) -> ModifierMediaSupport {
        match self {
            Self::PrintFrame { .. } => ModifierMediaSupport::StillPhotoOnly,
            Self::FilmGrain { .. }
            | Self::Halation { .. }
            | Self::OpticalMist { .. }
            | Self::GlassDiffusion
            | Self::SpectralGlass { .. }
            | Self::MonoContrastGlass { .. }
            | Self::Infrared { .. }
            | Self::LightLeak
            | Self::Vignette
            | Self::LensFlare { .. }
            | Self::Clarity
            | Self::Dehaze
            | Self::Denoise { .. }
            | Self::PushPull { .. }
            | Self::CrossProcess { .. }
            | Self::BleachBypass { .. }
            | Self::PaperToner { .. }
            | Self::Solarization { .. }
            | Self::CustomCubeLut { .. } => ModifierMediaSupport::PhotoAndVideo,
        }
    }

    /// Convenience wrapper over [`Self::stage_scope`] for Film Roll lock checks.
    #[must_use]
    pub const fn allowed_while_roll_locked(&self) -> bool {
        self.stage_scope().allowed_while_roll_locked()
    }

    /// Default strength assigned when a modifier is added interactively.
    #[must_use]
    pub const fn default_strength(&self) -> f32 {
        match self {
            Self::FilmGrain { .. } => DEFAULT_MODIFIER_GRAIN_STRENGTH,
            Self::Halation { .. } => DEFAULT_MODIFIER_HALATION_STRENGTH,
            Self::OpticalMist { .. } => DEFAULT_MODIFIER_MIST_STRENGTH,
            Self::GlassDiffusion => DEFAULT_MODIFIER_DIFFUSION_STRENGTH,
            Self::LightLeak => DEFAULT_MODIFIER_LIGHT_LEAK_STRENGTH,
            Self::Vignette => DEFAULT_MODIFIER_VIGNETTE_STRENGTH,
            Self::Clarity => DEFAULT_MODIFIER_CLARITY_STRENGTH,
            Self::Dehaze => DEFAULT_MODIFIER_DEHAZE_STRENGTH,
            Self::PaperToner { .. } => DEFAULT_MODIFIER_TONER_STRENGTH,
            Self::BleachBypass { .. } => DEFAULT_MODIFIER_BLEACH_STRENGTH,
            Self::SpectralGlass { .. }
            | Self::MonoContrastGlass { .. }
            | Self::Infrared { .. }
            | Self::LensFlare { .. }
            | Self::Denoise { .. }
            | Self::PushPull { .. }
            | Self::CrossProcess { .. }
            | Self::Solarization { .. }
            | Self::CustomCubeLut { .. }
            | Self::PrintFrame { .. } => 1.0,
        }
    }

    /// Default blend mode assigned when a modifier is added interactively.
    #[must_use]
    pub const fn default_blend_mode(&self) -> ModifierBlendMode {
        match self {
            Self::FilmGrain { .. }
            | Self::Halation { .. }
            | Self::Clarity
            | Self::Dehaze
            | Self::Vignette
            | Self::PushPull { .. } => ModifierBlendMode::RelativeDelta,
            Self::OpticalMist { .. }
            | Self::GlassDiffusion
            | Self::SpectralGlass { .. }
            | Self::MonoContrastGlass { .. }
            | Self::Infrared { .. }
            | Self::LightLeak
            | Self::LensFlare { .. }
            | Self::Denoise { .. }
            | Self::CrossProcess { .. }
            | Self::BleachBypass { .. }
            | Self::PaperToner { .. }
            | Self::Solarization { .. }
            | Self::CustomCubeLut { .. }
            | Self::PrintFrame { .. } => ModifierBlendMode::Override,
        }
    }

    /// Returns a sanitized copy with all floating-point parameters clamped to physical ranges.
    #[must_use]
    pub fn sanitized(&self) -> Self {
        match self {
            Self::FilmGrain {
                gauge,
                roughness,
                color_correlation,
            } => Self::FilmGrain {
                gauge: *gauge,
                roughness: clamp_finite(*roughness, 0.0, 2.0, 1.0),
                color_correlation: clamp_finite(*color_correlation, 0.0, 1.0, 1.0),
            },
            Self::Halation {
                bounces,
                response_mode,
            } => Self::Halation {
                bounces: if *bounces == 0 {
                    default_halation_bounces()
                } else {
                    (*bounces).clamp(MIN_HALATION_BOUNCES, MAX_HALATION_BOUNCES)
                },
                response_mode: *response_mode,
            },
            Self::OpticalMist {
                profile,
                scale,
                warmth,
            } => Self::OpticalMist {
                profile: *profile,
                scale: clamp_finite(
                    *scale,
                    MIN_OPTICAL_MIST_SCALE,
                    MAX_OPTICAL_MIST_SCALE,
                    default_optical_mist_scale(),
                ),
                warmth: clamp_finite(
                    *warmth,
                    MIN_OPTICAL_MIST_WARMTH,
                    MAX_OPTICAL_MIST_WARMTH,
                    0.0,
                ),
            },
            Self::LensFlare {
                anamorphic_streak,
                streak_tint,
                ghost_intensity,
                spectral_dispersion,
                aperture_blades,
            } => Self::LensFlare {
                anamorphic_streak: clamp_finite(*anamorphic_streak, 0.0, 1.0, 0.0),
                streak_tint: *streak_tint,
                ghost_intensity: clamp_finite(*ghost_intensity, 0.0, 1.0, 0.0),
                spectral_dispersion: clamp_finite(*spectral_dispersion, 0.0, 1.0, 0.0),
                aperture_blades: *aperture_blades,
            },
            Self::Denoise { luma, chroma } => Self::Denoise {
                luma: clamp_finite(*luma, 0.0, 1.0, 0.0),
                chroma: clamp_finite(*chroma, 0.0, 1.0, 0.0),
            },
            Self::PushPull { stops } => Self::PushPull {
                stops: clamp_finite(*stops, MIN_PUSH_PULL_STOPS, MAX_PUSH_PULL_STOPS, 0.0),
            },
            Self::PaperToner { toner, balance } => Self::PaperToner {
                toner: *toner,
                balance: clamp_finite(*balance, -1.0, 1.0, 0.0),
            },
            Self::Solarization { mode, threshold } => Self::Solarization {
                mode: *mode,
                threshold: clamp_finite(
                    *threshold,
                    MIN_MODIFIER_SOLARIZATION_THRESHOLD,
                    MAX_MODIFIER_SOLARIZATION_THRESHOLD,
                    DEFAULT_MODIFIER_SOLARIZATION_THRESHOLD,
                ),
            },
            Self::GlassDiffusion
            | Self::SpectralGlass { .. }
            | Self::MonoContrastGlass { .. }
            | Self::Infrared { .. }
            | Self::LightLeak
            | Self::Vignette
            | Self::Clarity
            | Self::Dehaze
            | Self::CrossProcess { .. }
            | Self::BleachBypass { .. }
            | Self::CustomCubeLut { .. }
            | Self::PrintFrame { .. } => self.clone(),
        }
    }
}

/// Ordered, individually toggleable Layer-3 filter entry in a [`super::PhotoEditDocument`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecipeModifier {
    /// Monotonic identifier unique within the owning document.
    pub id: ModifierId,
    /// Whether this modifier contributes during compilation.
    pub enabled: bool,
    /// Scalar intensity (`[-1.0, +1.0]` for signed clarity/dehaze, `[0.0, 2.0]` for optical mist,
    /// `[0.0, 1.0]` otherwise).
    pub strength: f32,
    /// Blend mode against the underlying Layer-2 base stock.
    pub blend_mode: ModifierBlendMode,
    /// Strongly-typed modifier payload.
    pub payload: RecipeModifierPayload,
}

impl RecipeModifier {
    /// Constructs an enabled modifier with default blend mode and strength for `payload`.
    #[must_use]
    pub fn from_payload(id: ModifierId, payload: &RecipeModifierPayload) -> Self {
        let strength = payload.default_strength();
        let blend_mode = payload.default_blend_mode();
        Self {
            id,
            enabled: true,
            strength,
            blend_mode,
            payload: payload.sanitized(),
        }
    }

    /// Returns a copy with strength, blend mode, and payload clamped to legal bounds.
    #[must_use]
    pub fn sanitized(&self) -> Self {
        let payload = self.payload.sanitized();
        let blend_mode = if self.blend_mode == ModifierBlendMode::StripToZero
            && !payload.supports_strip_to_zero()
        {
            ModifierBlendMode::Override
        } else {
            self.blend_mode
        };
        let strength = match payload {
            RecipeModifierPayload::Clarity | RecipeModifierPayload::Dehaze => {
                clamp_finite(self.strength, -1.0, 1.0, 0.0)
            }
            RecipeModifierPayload::OpticalMist { .. } => {
                clamp_finite(self.strength, 0.0, MAX_MODIFIER_STRENGTH, 0.0)
            }
            RecipeModifierPayload::FilmGrain { .. }
            | RecipeModifierPayload::Halation { .. }
            | RecipeModifierPayload::Vignette => {
                if blend_mode == ModifierBlendMode::RelativeDelta {
                    clamp_finite(self.strength, -1.0, 1.0, 0.0)
                } else {
                    clamp_finite(self.strength, 0.0, 1.0, 0.0)
                }
            }
            RecipeModifierPayload::GlassDiffusion
            | RecipeModifierPayload::SpectralGlass { .. }
            | RecipeModifierPayload::MonoContrastGlass { .. }
            | RecipeModifierPayload::Infrared { .. }
            | RecipeModifierPayload::LightLeak
            | RecipeModifierPayload::LensFlare { .. }
            | RecipeModifierPayload::Denoise { .. }
            | RecipeModifierPayload::PushPull { .. }
            | RecipeModifierPayload::CrossProcess { .. }
            | RecipeModifierPayload::BleachBypass { .. }
            | RecipeModifierPayload::PaperToner { .. }
            | RecipeModifierPayload::Solarization { .. }
            | RecipeModifierPayload::CustomCubeLut { .. }
            | RecipeModifierPayload::PrintFrame { .. } => {
                clamp_finite(self.strength, 0.0, 1.0, 1.0)
            }
        };
        Self {
            id: self.id,
            enabled: self.enabled,
            strength,
            blend_mode,
            payload,
        }
    }
}

/// Standalone reusable Layer-3 filter stack file (`"filmic-filter-stack-v1"`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedFilterStackDocument {
    /// Canonical schema header ([`FilmicDocumentFormat::FilterStackV1`]).
    pub format: FilmicDocumentFormat,
    /// Canonical `.filmic` extension string.
    pub file_extension: String,
    /// User-facing name for this saved filter stack.
    pub name: String,
    /// Optional concise note describing when to apply this stack.
    #[serde(default)]
    pub description: String,
    /// Ordered Layer-3 modifiers stored inside this stack.
    pub modifiers: Vec<RecipeModifier>,
}

impl SavedFilterStackDocument {
    /// Creates a new sanitized [`SavedFilterStackDocument`].
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        description: impl Into<String>,
        modifiers: Vec<RecipeModifier>,
    ) -> Self {
        let clean = modifiers
            .into_iter()
            .enumerate()
            .map(|(idx, m)| {
                let mut s = m.sanitized();
                if s.id.value == 0 {
                    s.id = ModifierId::new((idx as u64) + 1);
                }
                s
            })
            .collect();
        Self {
            format: FilmicDocumentFormat::FilterStackV1,
            file_extension: FILMIC_FILE_EXTENSION.to_string(),
            name: name.into(),
            description: description.into(),
            modifiers: clean,
        }
    }

    /// Serializes this filter stack to pretty JSON.
    ///
    /// # Errors
    ///
    /// Returns [`EditDocumentError::Json`] if serialization fails.
    pub fn to_json(&self) -> Result<String, EditDocumentError> {
        serde_json::to_string_pretty(self).map_err(|e| EditDocumentError::Json(e.to_string()))
    }

    /// Deserializes and validates a [`SavedFilterStackDocument`] from JSON.
    ///
    /// # Errors
    ///
    /// Returns [`EditDocumentError`] if JSON parsing fails or the schema header is not
    /// [`FilmicDocumentFormat::FilterStackV1`].
    pub fn from_json(raw: &str) -> Result<Self, EditDocumentError> {
        let mut parsed: Self =
            serde_json::from_str(raw).map_err(|e| EditDocumentError::Json(e.to_string()))?;
        if parsed.format != FilmicDocumentFormat::FilterStackV1 {
            return Err(EditDocumentError::UnsupportedFormat {
                expected: FORMAT_FILTER_STACK_V1_WIRE,
                found: parsed.format.wire_str().to_string(),
            });
        }
        parsed.modifiers = parsed
            .modifiers
            .into_iter()
            .map(|m| m.sanitized())
            .collect();
        Ok(parsed)
    }
}

/// Strongly-typed error enum returned by 3-layer document parsing, mutation, and auto-solvers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditDocumentError {
    /// Malformed or incompatible JSON payload.
    Json(String),
    /// Document `format` header did not match the expected schema.
    UnsupportedFormat {
        expected: &'static str,
        found: String,
    },
    /// Referenced [`ModifierId`] does not exist in `modifiers`.
    ModifierNotFound(ModifierId),
    /// Attempted to mutate a locked Film Roll lab process while `is_stock_locked == true`.
    RollStockLocked { kind: ModifierKind },
    /// Auto-solver received an empty pixel slice or zero frames.
    EmptyImage,
    /// Auto-solver received mismatched dimensions vs RGB byte length.
    InvalidDimensions {
        width: u32,
        height: u32,
        actual_bytes: usize,
    },
    /// Underlying geometry/dust solver rejected the frame.
    AutoSolverFailed(String),
}

impl fmt::Display for EditDocumentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(msg) => write!(f, "invalid .filmic document JSON: {msg}"),
            Self::UnsupportedFormat { expected, found } => {
                write!(
                    f,
                    "unsupported .filmic format '{found}' (expected '{expected}')"
                )
            }
            Self::ModifierNotFound(id) => write!(f, "modifier id {} not found", id.value),
            Self::RollStockLocked { kind } => write!(
                f,
                "modifier '{}' is locked until the loaded film roll is rewound/developed",
                kind.short_label()
            ),
            Self::EmptyImage => write!(f, "auto-solver requires at least one non-empty frame"),
            Self::InvalidDimensions {
                width,
                height,
                actual_bytes,
            } => write!(
                f,
                "invalid RGB8 buffer dimensions {width}x{height} (got {actual_bytes} bytes)"
            ),
            Self::AutoSolverFailed(msg) => write!(f, "auto-solver failed: {msg}"),
        }
    }
}

impl std::error::Error for EditDocumentError {}

#[inline]
pub(super) fn clamp_finite(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}
