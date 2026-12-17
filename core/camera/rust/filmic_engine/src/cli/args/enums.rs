//! Strongly-typed `clap::ValueEnum` CLI argument selectors for the Filmic CLI.

use clap::ValueEnum;
use raw_develop::{DemosaicMethod, HlreconMode};

use crate::{
    capture::{finishing::AspectFrame, photo_frame::PhotoFrameStyle},
    color_science::{
        DirCouplerMode, OpticalMistProfile, SpectralEmulsionMode, SpectralGlassFilter,
    },
    presets::FilmFormatGauge,
    recipe::{
        ChannelIsolationMode, DehazeMode, GamutWarningSpace, HalationResponseMode,
        LensCorrectionMode, MonoContrastFilter, TonemapMode,
    },
};

/// CLI automatic optical lens correction selector (`--lens-correction auto|off`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum LensCorrectionArg {
    /// Automatically correct RAW lateral chromatic aberration and DNG lens distortion/vignetting
    #[value(name = "auto")]
    Auto,
    /// Preserve raw native optical lens character without automatic geometric correction
    #[value(name = "off")]
    Off,
}

impl LensCorrectionArg {
    /// Converts the CLI enum into the engine [`LensCorrectionMode`].
    #[must_use]
    pub const fn to_lens_correction_mode(self) -> LensCorrectionMode {
        match self {
            Self::Auto => LensCorrectionMode::Auto,
            Self::Off => LensCorrectionMode::Off,
        }
    }
}

/// CLI scene-to-display tonemapping operator selector (`--tonemap agx|aces|reinhard|sigmoid`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum TonemapModeArg {
    /// Neutral chromaticity-preserving `AgX` view transform
    #[value(
        name = "agx",
        help = "Neutral chromaticity-preserving AgX view transform"
    )]
    Agx,
    /// High-contrast ACES filmic tone curve
    #[value(name = "aces")]
    Aces,
    /// Extended Reinhard luminance compression
    #[value(name = "reinhard")]
    Reinhard,
    /// Energy-conserving hue-preserving generalized log-logistic Sigmoid curve
    #[value(name = "sigmoid")]
    Sigmoid,
}

impl TonemapModeArg {
    /// Converts the CLI enum into the engine [`TonemapMode`].
    #[must_use]
    pub const fn to_tonemap_mode(self) -> TonemapMode {
        match self {
            Self::Agx => TonemapMode::AgX,
            Self::Aces => TonemapMode::Aces,
            Self::Reinhard => TonemapMode::Reinhard,
            Self::Sigmoid => TonemapMode::Sigmoid,
        }
    }
}

/// CLI panchromatic monochrome contrast filter selector (`--mono-filter none|yellow|orange|red|green`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonoContrastFilterArg {
    /// Unfiltered panchromatic spectral sensitivity
    #[value(name = "none", alias = "off")]
    None,
    /// No. 8 Yellow contrast filter
    #[value(name = "yellow", alias = "yellow8")]
    Yellow,
    /// No. 21 Orange contrast filter
    #[value(name = "orange", alias = "orange21")]
    Orange,
    /// No. 25 Red contrast filter
    #[value(name = "red", alias = "red25")]
    Red,
    /// No. 11 Yellow-Green contrast filter
    #[value(name = "green", alias = "green11")]
    Green,
}

impl MonoContrastFilterArg {
    /// Converts the CLI enum into the engine [`MonoContrastFilter`].
    #[must_use]
    pub const fn to_mono_contrast_filter(self) -> MonoContrastFilter {
        match self {
            Self::None => MonoContrastFilter::None,
            Self::Yellow => MonoContrastFilter::Yellow,
            Self::Orange => MonoContrastFilter::Orange,
            Self::Red => MonoContrastFilter::Red,
            Self::Green => MonoContrastFilter::Green,
        }
    }
}

/// CLI 41-band physical optical glass filter selector.
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlassFilterArg {
    /// Unfiltered clear optical path (3x3 identity)
    #[value(name = "none", alias = "off")]
    None,
    /// No. 8 Yellow contrast filter (495 nm long-pass)
    #[value(name = "yellow8", alias = "yellow-8")]
    Yellow8,
    /// No. 21 Orange contrast filter (548 nm long-pass)
    #[value(name = "orange21", alias = "orange-21")]
    Orange21,
    /// No. 25 Red contrast filter (582 nm long-pass)
    #[value(name = "red25", alias = "red-25")]
    Red25,
    /// No. 11 Green contrast filter (490-580 nm band-pass)
    #[value(name = "green11", alias = "green-11")]
    Green11,
    /// Yellow-Green foliage and portrait filter (485-625 nm wide band-pass)
    #[value(name = "yellow-green", alias = "foliage")]
    YellowGreen,
    /// Orthochromatic 580 nm red-blind short-pass filter
    #[value(name = "ortho580", alias = "ortho-580", alias = "orthochromatic")]
    Ortho580,
    /// Classic Orthochromatic 550 nm blue-green wet-plate short-pass filter
    #[value(name = "ortho550", alias = "ortho-550")]
    Ortho550,
    /// No. 47 Tricolor Blue filter (495 nm short-pass)
    #[value(name = "blue47", alias = "blue-47")]
    Blue47,
    /// Neodymium/Didymium 589 nm sodium-vapor notch filter
    #[value(name = "sodium-notch", alias = "didymium", alias = "sodium")]
    SodiumNotch,
}

impl GlassFilterArg {
    /// Converts the CLI enum into the engine [`SpectralGlassFilter`].
    #[must_use]
    pub const fn to_spectral_glass_filter(self) -> SpectralGlassFilter {
        match self {
            Self::None => SpectralGlassFilter::None,
            Self::Yellow8 => SpectralGlassFilter::Wratten8Yellow,
            Self::Orange21 => SpectralGlassFilter::Wratten21Orange,
            Self::Red25 => SpectralGlassFilter::Wratten25Red,
            Self::Green11 => SpectralGlassFilter::Wratten11Green,
            Self::YellowGreen => SpectralGlassFilter::YellowGreenFoliage,
            Self::Ortho580 => SpectralGlassFilter::Orthochromatic580,
            Self::Ortho550 => SpectralGlassFilter::Orthochromatic550,
            Self::Blue47 => SpectralGlassFilter::Wratten47Blue,
            Self::SodiumNotch => SpectralGlassFilter::DidymiumSodiumNotch,
        }
    }

    /// Canonical CLI slug matching [`SpectralGlassFilter::slug`].
    #[must_use]
    pub const fn slug(self) -> &'static str {
        self.to_spectral_glass_filter().slug()
    }
}

/// CLI physical 9-exponential optical lens mist diffusion selector (`--mist-profile`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum MistProfileArg {
    /// Balanced fine core and medium pearlescent highlight bloom
    #[value(name = "classic-mist", alias = "classic")]
    ClassicMist,
    /// Subtle fine micro-mist softening skin contrast without wide veiling glare
    #[value(name = "soft-micro", alias = "soft")]
    SoftMicro,
    /// Warm amber-rimmed cinematic diffusion halo with cool-neutral core
    #[value(name = "warm-halo", alias = "warm")]
    WarmHalo,
    /// Broad atmospheric highlight veil for dreamy night and backlit scenes
    #[value(name = "atmospheric-bloom", alias = "atmospheric")]
    AtmosphericBloom,
}

impl MistProfileArg {
    /// Converts the CLI argument into [`OpticalMistProfile`].
    #[must_use]
    pub const fn to_optical_mist_profile(self) -> OpticalMistProfile {
        match self {
            Self::ClassicMist => OpticalMistProfile::ClassicMist,
            Self::SoftMicro => OpticalMistProfile::SoftMicro,
            Self::WarmHalo => OpticalMistProfile::WarmHalo,
            Self::AtmosphericBloom => OpticalMistProfile::AtmosphericBloom,
        }
    }
}

/// CLI DIR coupler operating topology selector (`--dir-coupler-mode`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirCouplerModeArg {
    /// Edge-only Mackie-line interlayer inhibition
    #[value(name = "edge-only", alias = "edge")]
    EdgeOnly,
    /// Full-density blurred interlayer inhibition with neutral-preserving inverse warp LUT
    #[value(
        name = "full-density",
        alias = "full",
        alias = "full-density-neutral-preserving"
    )]
    FullDensity,
    /// Asymmetric C-41 donor->receiver coupling with quadratic D^2 high-exposure richness
    #[value(name = "asymmetric-high-exp", alias = "asymmetric")]
    AsymmetricHighExp,
    /// Positive / slide reversal silver-complement interimage inhibition (`D_max - D`)
    #[value(
        name = "positive-slide",
        alias = "slide",
        help = "Positive / slide reversal silver-complement interimage inhibition (D_max - D)"
    )]
    PositiveSlide,
}

impl DirCouplerModeArg {
    /// Converts the CLI argument into [`DirCouplerMode`].
    #[must_use]
    pub const fn to_dir_coupler_mode(self) -> DirCouplerMode {
        match self {
            Self::EdgeOnly => DirCouplerMode::EdgeOnly,
            Self::FullDensity => DirCouplerMode::FullDensityNeutralPreserving,
            Self::AsymmetricHighExp => DirCouplerMode::AsymmetricHighExposure,
            Self::PositiveSlide => DirCouplerMode::PositiveSlideComplement,
        }
    }
}

/// CLI analytical & 41-band spectral emulsion cascade selector (`--spectral-emulsion`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpectralEmulsionModeArg {
    /// Standard parametric stock H&D curve + 3D LUT pipeline
    #[value(name = "standard")]
    Standard,
    /// Real-time analytical negative -> 3400 K enlarger CMY dichroic -> print paper cascade
    #[value(
        name = "print-cascade",
        alias = "analytical-print-cascade",
        alias = "cascade"
    )]
    PrintCascade,
    /// Full 41-band Beer-Lambert spectral cascade with cached 25^3 per-stage 3D LUTs
    #[value(name = "spectral-41band", alias = "41band")]
    Spectral41Band,
}

impl SpectralEmulsionModeArg {
    /// Converts the CLI argument into [`SpectralEmulsionMode`].
    #[must_use]
    pub const fn to_spectral_emulsion_mode(self) -> SpectralEmulsionMode {
        match self {
            Self::Standard => SpectralEmulsionMode::Standard,
            Self::PrintCascade => SpectralEmulsionMode::AnalyticalPrintCascade,
            Self::Spectral41Band => SpectralEmulsionMode::Spectral41BandCascade,
        }
    }
}

/// CLI color-negative emulsion profile selector (`--negative-profile`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum NegativeProfileArg {
    /// Balanced daylight color negative
    #[value(name = "balanced-color", alias = "balanced")]
    BalancedColor,
    /// Soft-shoulder wide-latitude portrait color negative
    #[value(name = "portrait-soft", alias = "portrait")]
    PortraitSoft,
    /// High-saturation daylight color negative with sharp interlayer separation
    #[value(name = "vivid-color", alias = "vivid")]
    VividColor,
    /// Tungsten-balanced wide-latitude cinema color negative
    #[value(name = "tungsten-cine", alias = "tungsten")]
    TungstenCine,
}

impl NegativeProfileArg {
    /// Converts the CLI argument into [`crate::color_science::NegativeEmulsionProfile`].
    #[must_use]
    pub const fn to_negative_profile(self) -> crate::color_science::NegativeEmulsionProfile {
        use crate::color_science::NegativeEmulsionProfile;
        match self {
            Self::BalancedColor => NegativeEmulsionProfile::BalancedColorNeg,
            Self::PortraitSoft => NegativeEmulsionProfile::PortraitSoftNeg,
            Self::VividColor => NegativeEmulsionProfile::VividColorNeg,
            Self::TungstenCine => NegativeEmulsionProfile::TungstenCineNeg,
        }
    }
}

/// CLI darkroom print-paper / direct-scan profile selector (`--print-paper`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrintPaperArg {
    /// Balanced commercial RA-4 color print paper
    #[value(name = "standard-ra4", alias = "standard")]
    StandardRa4,
    /// Soft-shoulder portrait RA-4 color print paper
    #[value(name = "portrait-soft", alias = "portrait")]
    PortraitSoft,
    /// Deep-black exhibition gloss display paper
    #[value(name = "display-gloss", alias = "gloss")]
    DisplayGloss,
    /// Warm ivory fiber-base darkroom print paper
    #[value(name = "warm-fiber", alias = "fiber")]
    WarmFiber,
    /// Direct positive negative scanner bypass (no print paper S-curve)
    #[value(name = "direct-scan", alias = "scan")]
    DirectScan,
}

impl PrintPaperArg {
    /// Converts the CLI argument into [`crate::color_science::PrintPaperProfile`].
    #[must_use]
    pub const fn to_print_paper_profile(self) -> crate::color_science::PrintPaperProfile {
        use crate::color_science::PrintPaperProfile;
        match self {
            Self::StandardRa4 => PrintPaperProfile::StandardPrint,
            Self::PortraitSoft => PrintPaperProfile::PortraitSoftPrint,
            Self::DisplayGloss => PrintPaperProfile::DisplayGlossPrint,
            Self::WarmFiber => PrintPaperProfile::WarmFiberPrint,
            Self::DirectScan => PrintPaperProfile::DirectNegativeScan,
        }
    }
}

/// CLI multi-bounce halation response selector (`--halation-mode`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum HalationModeArg {
    /// Legacy additive halation scatter
    #[value(name = "additive")]
    Additive,
    /// Energy-conserving multi-bounce halation with pre-halation micro-scatter
    #[value(name = "energy-conserving", alias = "conserving")]
    EnergyConserving,
}

impl HalationModeArg {
    /// Converts the CLI argument into [`HalationResponseMode`].
    #[must_use]
    pub const fn to_halation_response_mode(self) -> HalationResponseMode {
        match self {
            Self::Additive => HalationResponseMode::Additive,
            Self::EnergyConserving => HalationResponseMode::EnergyConserving,
        }
    }
}

/// CLI physical film gate format gauge selector (`--film-gauge`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilmGaugeArg {
    /// Inherit the active film stock's native gate gauge
    #[value(name = "stock-default", alias = "default")]
    StockDefault,
    /// Super 8 motion-picture gate (5.79 mm long edge)
    #[value(name = "super8", alias = "super-8")]
    Super8,
    /// Half-frame 35mm (18x24 mm, 24.0 mm long edge)
    #[value(name = "half-frame", alias = "18x24", alias = "16mm")]
    HalfFrame,
    /// Standard full-frame 135 (24x36 mm, 36.0 mm long edge)
    #[value(name = "35mm", alias = "full-frame", alias = "135")]
    FullFrame35mm,
    /// Medium-format 6x4.5 (41.5x56 mm, 56.0 mm long edge)
    #[value(name = "645", alias = "6x45", alias = "medium-6x45")]
    Medium6x45,
    /// Medium-format 6x7 (56x70 mm, 70.0 mm long edge)
    #[value(name = "6x7", alias = "medium-6x7")]
    Medium6x7,
    /// Large-format 4x5 sheet film (102x127 mm, 127.0 mm long edge)
    #[value(name = "4x5", alias = "large-4x5")]
    Large4x5,
}

impl FilmGaugeArg {
    /// Converts the CLI argument into [`FilmFormatGauge`].
    #[must_use]
    pub const fn to_film_format_gauge(self) -> FilmFormatGauge {
        match self {
            Self::StockDefault => FilmFormatGauge::StockDefault,
            Self::Super8 => FilmFormatGauge::Super8,
            Self::HalfFrame => FilmFormatGauge::HalfFrame18x24,
            Self::FullFrame35mm => FilmFormatGauge::FullFrame35mm,
            Self::Medium6x45 => FilmFormatGauge::Medium6x45,
            Self::Medium6x7 => FilmFormatGauge::Medium6x7,
            Self::Large4x5 => FilmFormatGauge::Large4x5,
        }
    }
}

/// CLI `2x2` Bayer RAW/DNG scene-linear demosaicing algorithm selector (`--demosaic`).
///
/// Applies to `2x2` Bayer RAW/DNG negatives; `6x6` X-Trans negatives use directional X-Trans
/// demosaicing.
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum DemosaicMethodArg {
    /// Ratio Corrected Demosaicing (`2x2` Bayer RCD + High-ISO Dual Wiener LMMSE; `6x6` X-Trans uses directional X-Trans demosaicing)
    #[value(
        name = "rcd",
        help = "Ratio Corrected Demosaicing (2x2 Bayer RCD + High-ISO Dual Wiener LMMSE; 6x6 X-Trans uses directional X-Trans demosaicing)"
    )]
    Rcd,
    /// 5x5 Malvar-He-Cutler / Hamilton-Adams `2x2` Bayer demosaicing (`6x6` X-Trans uses directional X-Trans demosaicing)
    #[value(
        name = "mhc",
        help = "5x5 Malvar-He-Cutler / Hamilton-Adams 2x2 Bayer demosaicing (6x6 X-Trans uses directional X-Trans demosaicing)"
    )]
    Mhc,
    /// Compact clean-room perceptual residual KPN joint demosaic+denoise (`FNNET v1`, `2x2` Bayer; `6x6` X-Trans uses directional X-Trans demosaicing)
    #[value(
        name = "neural",
        alias = "neural-joint",
        help = "Compact clean-room perceptual residual KPN joint demosaic+denoise (FNNET v1, 2x2 Bayer; 6x6 X-Trans uses directional X-Trans demosaicing)"
    )]
    Neural,
    /// Fast `2x2` Bayer superpixel half-size demosaicing (`6x6` X-Trans uses directional X-Trans demosaicing)
    #[value(
        name = "half-size",
        alias = "half",
        alias = "bilinear",
        help = "Fast 2x2 Bayer superpixel half-size demosaicing (6x6 X-Trans uses directional X-Trans demosaicing)"
    )]
    HalfSize,
}

impl DemosaicMethodArg {
    /// Converts the CLI argument into [`DemosaicMethod`].
    #[must_use]
    pub const fn to_demosaic_method(self) -> DemosaicMethod {
        match self {
            Self::Rcd => DemosaicMethod::Rcd,
            Self::Mhc => DemosaicMethod::Mhc,
            Self::Neural => DemosaicMethod::NeuralJoint,
            Self::HalfSize => DemosaicMethod::HalfSize,
        }
    }
}

/// CLI RAW highlight reconstruction mode selector (`--hilite-mode`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum HlreconModeArg {
    /// Disable highlight reconstruction (exact passthrough)
    #[value(name = "off")]
    Off,
    /// Local cube-root opposed reconstruction only
    #[value(name = "opposed", alias = "opposed-only")]
    Opposed,
    /// Automatic local opposed for speculars + multi-octave pyramid for wide clipped regions
    #[value(name = "auto-pyramid", alias = "auto")]
    AutoPyramid,
    /// Always run multi-octave push-pull chrominance pyramid on clipped pixels
    #[value(name = "force-pyramid", alias = "force", alias = "pyramid")]
    ForcePyramid,
}

impl HlreconModeArg {
    /// Converts the CLI argument into [`HlreconMode`].
    #[must_use]
    pub const fn to_hlrecon_mode(self) -> HlreconMode {
        match self {
            Self::Off => HlreconMode::Off,
            Self::Opposed => HlreconMode::OpposedOnly,
            Self::AutoPyramid => HlreconMode::AutoPyramid,
            Self::ForcePyramid => HlreconMode::ForcePyramid,
        }
    }
}

/// CLI atmospheric dehaze algorithm selector (`--dehaze-mode`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum DehazeModeArg {
    /// Legacy single-scale local-contrast veiling-glare dehaze
    #[value(name = "local-contrast", alias = "local")]
    LocalContrast,
    /// Dark-channel patch-min + O(N) He-Sun-Tang guided-filter transmission dehaze
    #[value(name = "dark-channel-guided", alias = "dark-channel", alias = "guided")]
    DarkChannelGuided,
}

impl DehazeModeArg {
    /// Converts the CLI argument into [`DehazeMode`].
    #[must_use]
    pub const fn to_dehaze_mode(self) -> DehazeMode {
        match self {
            Self::LocalContrast => DehazeMode::LocalContrast,
            Self::DarkChannelGuided => DehazeMode::DarkChannelGuided,
        }
    }
}

/// CLI out-of-gamut checkerboard monitoring overlay selector (`--gamut-warning`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamutWarningArg {
    /// Gamut warning overlay disabled
    #[value(name = "off", alias = "none")]
    Off,
    /// Flag pixels outside linear ITU-R BT.709 / sRGB [0, 1]^3
    #[value(name = "rec709", alias = "srgb", alias = "rec-709")]
    Rec709,
    /// Flag pixels outside linear SMPTE EG 432-1 Display P3 [0, 1]^3
    #[value(name = "display-p3", alias = "p3")]
    DisplayP3,
    /// Flag pixels outside linear ITU-R BT.2020 [0, 1]^3
    #[value(name = "rec2020", alias = "rec-2020")]
    Rec2020,
    /// Flag imaginary pixels outside the physical CIE 1931 2-degree spectral locus
    #[value(name = "spectral-locus", alias = "locus")]
    SpectralLocus,
}

impl GamutWarningArg {
    /// Converts the CLI argument into [`GamutWarningSpace`].
    #[must_use]
    pub const fn to_gamut_warning_space(self) -> GamutWarningSpace {
        match self {
            Self::Off => GamutWarningSpace::Off,
            Self::Rec709 => GamutWarningSpace::Rec709,
            Self::DisplayP3 => GamutWarningSpace::DisplayP3,
            Self::Rec2020 => GamutWarningSpace::Rec2020,
            Self::SpectralLocus => GamutWarningSpace::SpectralLocus,
        }
    }
}

/// CLI monochrome RGB / luminance channel isolation overlay selector (`--channel-iso`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelIsoArg {
    /// Full-color view
    #[value(name = "off", alias = "none")]
    Off,
    /// Isolated red channel as monochrome
    #[value(name = "red", alias = "r")]
    Red,
    /// Isolated green channel as monochrome
    #[value(name = "green", alias = "g")]
    Green,
    /// Isolated blue channel as monochrome
    #[value(name = "blue", alias = "b")]
    Blue,
    /// Working-space monochrome luminance
    #[value(name = "luminance", alias = "luma", alias = "y")]
    Luminance,
}

impl ChannelIsoArg {
    /// Converts the CLI argument into [`ChannelIsolationMode`].
    #[must_use]
    pub const fn to_channel_isolation_mode(self) -> ChannelIsolationMode {
        match self {
            Self::Off => ChannelIsolationMode::Off,
            Self::Red => ChannelIsolationMode::Red,
            Self::Green => ChannelIsolationMode::Green,
            Self::Blue => ChannelIsolationMode::Blue,
            Self::Luminance => ChannelIsolationMode::Luminance,
        }
    }
}

/// CLI output bit-depth selector (`--bit-depth 8|16`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutputBitDepthArg {
    /// Standard 8-bit delivery (JPEG, WebP, JXL, PNG)
    #[default]
    #[value(name = "8")]
    Bits8,
    /// Archival 16-bit delivery (16-bit PNG, 16-bit TIFF, or 16-bit JPEG XL)
    #[value(name = "16")]
    Bits16,
}

/// CLI explicit output container format selector for `filmic develop` & `filmic batch` (`--format`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BatchOutputFormatArg {
    /// Baseline optimized JPEG (.jpg, 8-bit)
    #[default]
    #[value(name = "jpg", alias = "jpeg")]
    Jpg,
    /// Lossy/lossless WebP (.webp, 8-bit)
    #[value(name = "webp")]
    Webp,
    /// Hardware-SIMD JPEG XL (.jxl, 8-bit or 16-bit with --bit-depth 16)
    #[value(name = "jxl")]
    Jxl,
    /// 8-bit lossless PNG (.png)
    #[value(name = "png")]
    Png,
    /// Genuine 16-bit lossless PNG (.png)
    #[value(name = "png16")]
    Png16,
    /// Genuine 16-bit uncompressed/archival TIFF (.tif)
    #[value(name = "tiff16", alias = "tif16", alias = "tiff", alias = "tif")]
    Tiff16,
    /// Genuine 16-bit JPEG XL (.jxl)
    #[value(name = "jxl16")]
    Jxl16,
    /// Scene-linear `OpenEXR` 16-bit half-float PIZ (.exr)
    #[value(
        name = "exr",
        alias = "exr-f16",
        help = "Scene-linear OpenEXR 16-bit half-float PIZ (.exr)"
    )]
    Exr,
    /// Scene-linear `OpenEXR` 32-bit float PIZ (.exr)
    #[value(
        name = "exr-f32",
        alias = "exr32",
        help = "Scene-linear OpenEXR 32-bit float PIZ (.exr)"
    )]
    ExrF32,
    /// Little-endian 32-bit float Portable `FloatMap` (.pfm)
    #[value(
        name = "pfm",
        help = "Little-endian 32-bit float Portable FloatMap (.pfm)"
    )]
    Pfm,
    /// Radiance 32-bit RLE RGBE HDR (.hdr)
    #[value(name = "hdr", alias = "rgbe")]
    Hdr,
    /// Unbounded Linear Rec.2020 IEEE-754 32-bit float TIFF (.tif)
    #[value(name = "tiff-f32", alias = "tif-f32", alias = "tiff32")]
    TiffF32,
    /// IEEE-754 f16 half-float BT.2020 PQ ST-2084 HDR JPEG XL (.jxl)
    #[value(name = "jxl-f16", alias = "jxl-pq")]
    JxlF16,
    /// Lossless IEEE-754 f32 modular BT.2020 linear HDR JPEG XL (.jxl)
    #[value(name = "jxl-f32", alias = "jxl32")]
    JxlF32,
}

impl BatchOutputFormatArg {
    /// Canonical lowercase file extension without leading dot.
    #[must_use]
    pub const fn file_extension(self) -> &'static str {
        match self {
            Self::Jpg => "jpg",
            Self::Webp => "webp",
            Self::Jxl | Self::Jxl16 | Self::JxlF16 | Self::JxlF32 => "jxl",
            Self::Png | Self::Png16 => "png",
            Self::Tiff16 | Self::TiffF32 => "tif",
            Self::Exr | Self::ExrF32 => "exr",
            Self::Pfm => "pfm",
            Self::Hdr => "hdr",
        }
    }

    /// Returns `true` when this format emits floating-point HDR linear/PQ data.
    #[must_use]
    pub const fn is_hdr_float(self) -> bool {
        matches!(
            self,
            Self::Exr
                | Self::ExrF32
                | Self::Pfm
                | Self::Hdr
                | Self::TiffF32
                | Self::JxlF16
                | Self::JxlF32
        )
    }
}

/// CLI photo border style selector (`--frame-style`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FrameStyleArg {
    /// Full-bleed borderless output
    #[default]
    #[value(name = "none", alias = "off")]
    None,
    /// Warm museum-rag white gallery border with film simulation and EXIF plate
    #[value(name = "gallery-white", alias = "gallery", alias = "white")]
    GalleryWhite,
    /// Deep darkroom obsidian matte border with silver-halide and brass typography
    #[value(
        name = "obsidian-matte",
        alias = "obsidian",
        alias = "dark",
        alias = "matte"
    )]
    ObsidianMatte,
    /// Classic asymmetric instant-film print with wide bottom caption chin
    #[value(name = "instant-caption", alias = "instant", alias = "polaroid")]
    InstantCaption,
    /// Solid-black 35mm sprocketed film rebate with amber-gold latent edge markings
    #[value(
        name = "film-rebate-35mm",
        alias = "film-rebate",
        alias = "rebate",
        alias = "35mm",
        alias = "rebate-35mm"
    )]
    FilmRebate35mm,
}

impl FrameStyleArg {
    /// Converts the CLI enum into the engine [`PhotoFrameStyle`].
    #[must_use]
    pub const fn to_photo_frame_style(self) -> PhotoFrameStyle {
        match self {
            Self::None => PhotoFrameStyle::None,
            Self::GalleryWhite => PhotoFrameStyle::GalleryWhite,
            Self::ObsidianMatte => PhotoFrameStyle::ObsidianMatte,
            Self::InstantCaption => PhotoFrameStyle::InstantCaption,
            Self::FilmRebate35mm => PhotoFrameStyle::FilmRebate35mm,
        }
    }

    /// Parses a hyphenated or short frame-style slug case-insensitively.
    ///
    /// # Errors
    ///
    /// Returns a descriptive error string when `raw` does not match any supported frame style.
    pub fn parse_slug(raw: &str) -> Result<Self, String> {
        Self::from_str(raw.trim(), true).map_err(|_| {
            format!(
                "Unknown frame style '{raw}'. Expected: none, gallery-white, obsidian-matte, instant-caption, or film-rebate-35mm"
            )
        })
    }
}

/// CLI inner photo crop aspect ratio selector (`--frame-aspect`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FrameAspectArg {
    /// Preserve the developed image's original aspect ratio
    #[default]
    #[value(name = "original", alias = "native", alias = "open-gate")]
    Original,
    /// Centered 1:1 square crop
    #[value(name = "1:1", alias = "1x1", alias = "square")]
    Ratio1x1,
    /// Centered 4:5 large-format portrait print crop
    #[value(name = "4:5", alias = "4x5")]
    Ratio4x5,
    /// Centered 3:2 35mm full-frame crop
    #[value(name = "3:2", alias = "3x2")]
    Ratio3x2,
    /// Centered 16:9 widescreen crop
    #[value(name = "16:9", alias = "16x9")]
    Ratio16x9,
}

impl FrameAspectArg {
    /// Maps the CLI aspect ratio to the finishing [`AspectFrame`].
    #[must_use]
    pub const fn to_aspect_frame(self) -> AspectFrame {
        match self {
            Self::Original => AspectFrame::Native,
            Self::Ratio1x1 => AspectFrame::Ratio1x1,
            Self::Ratio4x5 => AspectFrame::Ratio4x5,
            Self::Ratio3x2 => AspectFrame::Ratio3x2,
            Self::Ratio16x9 => AspectFrame::Ratio16x9,
        }
    }
}

/// CLI 3D `.cube` LUT input encoding selector (`--input-space`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum LutInputSpaceArg {
    /// Display-referred IEC 61966-2-1 sRGB / Rec.709
    #[value(name = "srgb")]
    Srgb,
    /// Scene-linear ITU-R BT.2020 (D65)
    #[value(name = "linear-rec2020")]
    LinearRec2020,
    /// Academy S-2016-001 `ACEScct` (AP1)
    #[value(name = "aces-cct")]
    AcesCct,
    /// Apple Log (BT.2020)
    #[value(name = "apple-log")]
    AppleLog,
    /// ITU-R BT.2100 / BT.2408 HLG (BT.2020)
    #[value(name = "hlg")]
    HlgBt2408,
    /// Sony S-Log3 (S-Gamut3.Cine)
    #[value(name = "s-log3")]
    SonySLog3,
    /// Fujifilm F-Log2 (F-Gamut / BT.2020)
    #[value(name = "f-log2")]
    FujiFLog2,
    /// Panasonic V-Log (V-Gamut)
    #[value(name = "v-log")]
    PanasonicVLog,
    /// ARRI `LogC3` EI 800 (ARRI Wide Gamut 3)
    #[value(name = "arri-logc3")]
    ArriLogC3,
    /// ARRI `LogC4` (ARRI Wide Gamut 4)
    #[value(name = "arri-logc4")]
    ArriLogC4,
    /// RED `Log3G10` IPP2 (`REDWideGamutRGB`)
    #[value(name = "red-log3g10")]
    RedLog3G10,
    /// Blackmagic `DaVinci` Intermediate (`DaVinci` Wide Gamut)
    #[value(name = "davinci-intermediate")]
    DaVinciIntermediate,
    /// `FilmLight` T-Log (E-Gamut)
    #[value(name = "filmlight-tlog")]
    FilmLightTLog,
}

impl LutInputSpaceArg {
    /// Converts the CLI argument into [`crate::color_science::aces_cct::LutInputSpace`].
    #[must_use]
    pub const fn to_lut_input_space(self) -> crate::color_science::aces_cct::LutInputSpace {
        use crate::color_science::aces_cct::LutInputSpace;
        match self {
            Self::Srgb => LutInputSpace::Srgb,
            Self::LinearRec2020 => LutInputSpace::LinearRec2020,
            Self::AcesCct => LutInputSpace::AcesCct,
            Self::AppleLog => LutInputSpace::AppleLog,
            Self::HlgBt2408 => LutInputSpace::HlgBt2408,
            Self::SonySLog3 => LutInputSpace::SonySLog3,
            Self::FujiFLog2 => LutInputSpace::FujiFLog2,
            Self::PanasonicVLog => LutInputSpace::PanasonicVLog,
            Self::ArriLogC3 => LutInputSpace::ArriLogC3,
            Self::ArriLogC4 => LutInputSpace::ArriLogC4,
            Self::RedLog3G10 => LutInputSpace::RedLog3G10,
            Self::DaVinciIntermediate => LutInputSpace::DaVinciIntermediate,
            Self::FilmLightTLog => LutInputSpace::FilmLightTLog,
        }
    }
}

/// CLI 3D `.cube` LUT target display output gamut (`--output-space`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LutOutputSpaceArg {
    /// IEC 61966-2-1 sRGB / Rec.709 (default)
    #[default]
    #[value(name = "srgb")]
    Srgb,
    /// Wide-gamut Display P3 (D65)
    #[value(name = "display-p3")]
    DisplayP3,
}

impl LutOutputSpaceArg {
    /// Converts the CLI argument into [`crate::color_science::working_space::OutputColorSpace`].
    #[must_use]
    pub const fn to_output_color_space(
        self,
    ) -> crate::color_science::working_space::OutputColorSpace {
        use crate::color_science::working_space::OutputColorSpace;
        match self {
            Self::Srgb => OutputColorSpace::Srgb,
            Self::DisplayP3 => OutputColorSpace::DisplayP3,
        }
    }
}

/// CLI 3D `.cube` LUT vendor header profile (`--header-profile`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LutHeaderProfileArg {
    /// Standard Adobe / Iridas .cube header comments
    #[default]
    #[value(name = "standard")]
    Standard,
    /// Panasonic Lumix Real-Time LUT header (`#LUMIXPHOTOSTYLE VLOG`)
    #[value(name = "lumix-vlog")]
    LumixVLog,
}

impl LutHeaderProfileArg {
    /// Converts the CLI argument into [`crate::color_science::aces_cct::LutHeaderProfile`].
    #[must_use]
    pub const fn to_lut_header_profile(self) -> crate::color_science::aces_cct::LutHeaderProfile {
        use crate::color_science::aces_cct::LutHeaderProfile;
        match self {
            Self::Standard => LutHeaderProfile::Standard,
            Self::LumixVLog => LutHeaderProfile::LumixRealTimeVLog,
        }
    }
}

/// CLI 3D LUT delivery file format (`--format` on `filmic lut export`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LutFormatArg {
    /// Adobe / Iridas `.cube` 32-bit float LUT (default)
    #[default]
    #[value(name = "cube")]
    Cube,
    /// Autodesk Lustre / Flame 12-bit `.3dl` LUT
    #[value(name = "3dl")]
    Autodesk3dl,
    /// Lossless 16-bit RGB PNG Hald-CLUT image (with embedded ICC profile)
    #[value(name = "hald", alias = "hald-png")]
    HaldPng,
    /// Standalone `OpenColorIO` v2 bundle directory (`config.ocio` + `luts/*.cube`)
    #[value(name = "ocio2", alias = "ocio")]
    OcioV2,
}

/// CLI LUT pipeline slicing topology (`--topology` on `filmic lut export`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LutTopologyArg {
    /// Single end-to-end 3D look LUT (default)
    #[default]
    #[value(name = "single")]
    Single,
    /// Split 2-LUT Negative + Print cascade with `-0.20 D` negative fog headroom for grain insert
    #[value(name = "split-neg-print", alias = "split")]
    SplitNegPrint,
}
