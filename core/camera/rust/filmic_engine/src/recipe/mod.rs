use serde::{Deserialize, Serialize};

pub use crate::constants::COLOR_MATRIX_LEN;
use crate::{
    capture::exif_xmp::DEFAULT_EXIF_IDENTITY,
    color_science::{
        DirCouplerMode, NegativeScanConfig, OpticalMistProfile, SpectralCustomFilter,
        SpectralEmulsionMode, SpectralEnlargerConfig, SpectralGlassFilter,
        bleach_bypass::BleachBypassMode, cross_processing::CrossProcessMode,
        infrared::InfraredMode, solarization::SolarizationMode, toning::DarkroomToner,
        working_space::OutputColorSpace,
    },
    constants::{
        AWB_SHIFT_KELVIN_MAX, AWB_SHIFT_KELVIN_MIN, AWB_SHIFT_TINT_MAX, AWB_SHIFT_TINT_MIN,
        DEFAULT_EXPOSURE_EV_MAX, DEFAULT_EXPOSURE_EV_MIN, DEFAULT_HALATION_BOUNCES,
        DEFAULT_OPTICAL_MIST_SCALE, DEFAULT_TEMP_K, DEFAULT_TINT, MAX_TEMP_K, MAX_TINT, MIN_TEMP_K,
        MIN_TINT, MONO_FILTER_GREEN_WEIGHTS, MONO_FILTER_NONE_WEIGHTS, MONO_FILTER_ORANGE_WEIGHTS,
        MONO_FILTER_RED_WEIGHTS, MONO_FILTER_YELLOW_WEIGHTS,
    },
    optics::{
        AnamorphicCoating, AnamorphicDesqueeze, ApertureBladeCount, FramingAspectRatio,
        FramingMaskOpacity,
    },
    presets::{FilmFormatGauge, FilmStockId},
};

/// The 4×4 identity color matrix (row-major), used when no color correction is applied.
pub const IDENTITY_COLOR_MATRIX: [f32; COLOR_MATRIX_LEN] = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

/// [`FilmRecipe::is_raw`] value telling the grade kernels the input is a sensor-linear Bayer
/// negative (RAW/DNG, synthetic Bayer): the shader runs the lens corrections, local tone mapping,
/// and the scene-to-display tonemap before the shared display-referred grading chain.
pub const RECIPE_INPUT_RAW: i32 = 1;

/// [`FilmRecipe::is_raw`] value telling the grade kernels the input is already display-referred
/// 8-bit RGB (ISP camera frames, JPEG/PNG imports): only the shared grading chain runs.
pub const RECIPE_INPUT_RGB: i32 = 0;

/// Minimum physically valid shutter exposure time in nanoseconds (`1 µs`).
pub const MIN_EXPOSURE_TIME_NS: u64 = 1_000;
/// Maximum physically valid shutter exposure time in nanoseconds (`30 s`).
pub const MAX_EXPOSURE_TIME_NS: u64 = 30_000_000_000;
/// Default fallback shutter exposure time when `exposure_time_ns == 0` (`1/125 s` = `8,000,000 ns`).
pub const DEFAULT_ZERO_FALLBACK_EXPOSURE_TIME_NS: u64 = 8_000_000;
/// Minimum allowed finite value per element of the 4×4 `color_matrix`.
pub const COLOR_MATRIX_ELEMENT_MIN: f32 = -10.0;
/// Maximum allowed finite value per element of the 4×4 `color_matrix`.
pub const COLOR_MATRIX_ELEMENT_MAX: f32 = 10.0;
pub(crate) const COLOR_MATRIX_ZERO_EPSILON: f32 = 1e-6;

/// Colored optical contrast filter applied in linear light before monochrome conversion (`S9`).
///
/// Models classical Wratten glass filters (`#8 Yellow`, `#21 Orange`, `#25 Red`, `#11 Green`)
/// whose spectral RGB channel weights are normalized to sum to `1.0` so neutral gray tones
/// maintain identical luminance across all filters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum MonoContrastFilter {
    /// Unfiltered panchromatic Rec.709 spectral response (`[0.2126, 0.7152, 0.0722]`).
    #[default]
    None = 0,
    /// Wratten `#8` Yellow filter (41-band D65 Rec.709 `[0.2341899, 0.7263927, 0.0394174]`): gentle sky darkening and natural cloud separation.
    Yellow = 1,
    /// Wratten `#21` Orange filter (41-band D65 Rec.709 `[0.434059, 0.553116, 0.012825]`): smooths skin blemishes and deepens blue skies.
    Orange = 2,
    /// Wratten `#25` Red filter (41-band D65 Rec.709 `[0.6103858, 0.3761317, 0.0134825]`): turns blue skies nearly black and makes clouds pop.
    Red = 3,
    /// Wratten `#11` Green filter (41-band D65 Rec.709 `[0.0693607, 0.8698495, 0.0607898]`): lightens foliage and separates greens.
    Green = 4,
}

impl MonoContrastFilter {
    /// Returns all canonical [`MonoContrastFilter`] variants in selector order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::None,
            Self::Yellow,
            Self::Orange,
            Self::Red,
            Self::Green,
        ]
    }

    /// Integer code (`0..=4`) passed in GPU shader push constants.
    #[must_use]
    pub const fn code(self) -> i32 {
        match self {
            Self::None => 0,
            Self::Yellow => 1,
            Self::Orange => 2,
            Self::Red => 3,
            Self::Green => 4,
        }
    }

    /// Reconstructs a [`MonoContrastFilter`] from its shader push-constant integer code (`0..=4`).
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Yellow,
            2 => Self::Orange,
            3 => Self::Red,
            4 => Self::Green,
            _ => Self::None,
        }
    }

    /// Human-readable Wratten filter label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Yellow => "Yellow (#8)",
            Self::Orange => "Orange (#21)",
            Self::Red => "Red (#25)",
            Self::Green => "Green (#11)",
        }
    }

    /// Normalized linear-light RGB channel weights (`w_r + w_g + w_b == 1.0`).
    #[must_use]
    pub const fn luma_weights(self) -> [f32; 3] {
        match self {
            Self::None => MONO_FILTER_NONE_WEIGHTS,
            Self::Yellow => MONO_FILTER_YELLOW_WEIGHTS,
            Self::Orange => MONO_FILTER_ORANGE_WEIGHTS,
            Self::Red => MONO_FILTER_RED_WEIGHTS,
            Self::Green => MONO_FILTER_GREEN_WEIGHTS,
        }
    }

    /// Alias for [`Self::luma_weights`] returning normalized linear-light RGB channel weights.
    #[must_use]
    pub const fn channel_weights(self) -> [f32; 3] {
        self.luma_weights()
    }
}

/// Automatic optical lens-correction policy preserved inside every [`FilmRecipe`] and Film Sim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum LensCorrectionMode {
    /// Automatically corrects RAW lateral CA, DNG optical distortion/vignetting, and inscribed borders.
    #[default]
    Auto = 0,
    /// Preserves raw native optical character (barrel/vignette/lateral CA) for vintage Film Sims.
    Off = 1,
}

impl LensCorrectionMode {
    /// Returns `true` when automatic optical lens correction is enabled ([`Self::Auto`]).
    #[must_use]
    pub const fn is_auto(self) -> bool {
        matches!(self, Self::Auto)
    }

    /// Human-readable mode label (`"Auto"` / `"Off"`).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Off => "Off",
        }
    }
}

/// Real-time viewfinder and scope overlay toggles attached to a [`FilmRecipe`].
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
pub struct MonitoringOverlays {
    #[serde(default)]
    pub zebra_stripes_enabled: bool,
    #[serde(default)]
    pub false_color_enabled: bool,
    #[serde(default)]
    pub waveform_enabled: bool,
}

impl MonitoringOverlays {
    /// Canonical disabled overlay state (`all false`).
    pub const NONE: Self = Self {
        zebra_stripes_enabled: false,
        false_color_enabled: false,
        waveform_enabled: false,
    };

    /// Returns `true` when at least one viewfinder monitoring overlay is active.
    #[must_use]
    pub const fn any_enabled(self) -> bool {
        self.zebra_stripes_enabled || self.false_color_enabled || self.waveform_enabled
    }
}

/// Complete set of user-adjustable parameters for the filmic image processing pipeline.
///
/// Each field maps 1:1 to a UI control and is serialized as flat JSON for `.filmic` documents.
#[flutter_rust_bridge::frb]
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct FilmRecipe {
    // Monitoring overlay booleans are grouped in `MonitoringOverlays` (`#[serde(flatten, default)]`)
    // so both structs stay within Clippy's strict boolean threshold while preserving 100% flat
    // `.filmic` v1 JSON serialization.
    pub smart_awb: bool,
    pub temperature: f32,
    pub tint: f32,

    pub smart_exposure: bool,
    pub shadow_lift: f32,
    pub highlight_rolloff: f32,
    pub saturation: f32,
    pub contrast: f32,

    pub clarity: f32,
    pub sharpening: f32,
    pub denoise_chroma: f32,
    pub denoise_luma: f32,
    pub face_priority_weight: f32,

    // Advanced Rendering Filters
    pub vignette_amount: f32,
    pub hdr_intensity: f32,
    pub curves_midpoint: f32,
    // Artistic Lens Defects
    pub light_leak_intensity: f32,
    pub halation_amount: f32,
    pub grain_amount: f32,
    pub grain_roughness: f32,
    pub grain_color_correlation: f32,
    pub chromatic_aberration_amount: f32,
    pub lens_distortion_amount: f32,

    pub iso: u32,
    pub exposure_time_ns: u64,
    pub exposure_compensation: f32,

    #[serde(
        default = "modes::default_recipe_film_stock",
        deserialize_with = "modes::deserialize_opt_film_stock"
    )]
    pub film_stock: Option<FilmStockId>,
    /// Row-major 4×4 color-correction matrix. An empty vector is treated as the
    /// [`IDENTITY_COLOR_MATRIX`]; see [`FilmRecipe::color_matrix_array`].
    pub color_matrix: Vec<f32>,

    // Metadata
    pub name: String,
    pub author: String,
    #[serde(default, alias = "explanation")]
    pub description: String,

    // Monitoring Aids
    pub peaking_sensitivity: f32,
    #[serde(default, deserialize_with = "modes::deserialize_recipe_mode")]
    pub peaking_color: FocusPeakingColor,
    #[serde(flatten, default)]
    pub overlays: MonitoringOverlays,

    // Per-channel tone curves
    pub curves_toe_r: f32,
    pub curves_toe_g: f32,
    pub curves_toe_b: f32,
    pub curves_shoulder_r: f32,
    pub curves_shoulder_g: f32,
    pub curves_shoulder_b: f32,

    // HSL selective color — saturation adjustments
    pub hsl_sat_reds: f32,
    pub hsl_sat_oranges: f32,
    pub hsl_sat_yellows: f32,
    pub hsl_sat_greens: f32,
    pub hsl_sat_cyans: f32,
    pub hsl_sat_blues: f32,
    pub hsl_sat_purples: f32,
    pub hsl_sat_magentas: f32,

    // HSL selective color — luminance adjustments
    pub hsl_lum_reds: f32,
    pub hsl_lum_oranges: f32,
    pub hsl_lum_yellows: f32,
    pub hsl_lum_greens: f32,
    pub hsl_lum_cyans: f32,
    pub hsl_lum_blues: f32,
    pub hsl_lum_purples: f32,
    pub hsl_lum_magentas: f32,

    // Split toning
    pub split_shadow_hue: f32,
    pub split_shadow_saturation: f32,
    pub split_highlight_hue: f32,
    pub split_highlight_saturation: f32,
    pub split_balance: f32,

    pub time: f32,
    #[serde(default, deserialize_with = "modes::deserialize_recipe_mode")]
    pub log_mode: SensorLogMode,
    #[serde(default, deserialize_with = "modes::deserialize_recipe_mode")]
    pub tonemap_mode: TonemapMode,
    pub black_level: f32,
    #[serde(default, deserialize_with = "modes::deserialize_recipe_mode")]
    pub is_raw: RecipeInputDomain,
    #[serde(default, deserialize_with = "modes::deserialize_recipe_mode")]
    pub color_space: OutputColorSpace,

    pub dpc_threshold: f32,
    pub gic_threshold: f32,
    pub lens_shading_r: f32,
    pub lens_shading_g: f32,
    pub lens_shading_b: f32,
    pub local_tonemap_strength: f32,
    #[serde(default)]
    pub mono_contrast_filter: MonoContrastFilter,

    // Lens Flare & Spectral Optics
    #[serde(default)]
    pub flare_anamorphic_streak: f32,
    #[serde(default, deserialize_with = "modes::deserialize_recipe_mode")]
    pub flare_streak_tint: AnamorphicCoating,
    #[serde(default)]
    pub flare_ghost_intensity: f32,
    #[serde(default)]
    pub spectral_dispersion_amount: f32,
    #[serde(default, deserialize_with = "modes::deserialize_recipe_mode")]
    pub aperture_blades: ApertureBladeCount,
    #[serde(default)]
    pub lens_distortion_k2: f32,
    #[serde(default, deserialize_with = "modes::deserialize_recipe_mode")]
    pub desqueeze_ratio: AnamorphicDesqueeze,
    #[serde(default, deserialize_with = "modes::deserialize_recipe_mode")]
    pub framing_mask: FramingAspectRatio,
    #[serde(default, deserialize_with = "modes::deserialize_recipe_mode")]
    pub framing_mask_mode: FramingMaskOpacity,

    // Chemical Darkroom Toning & Ansel Adams Zone Sensitometry
    #[serde(default, deserialize_with = "modes::deserialize_recipe_mode")]
    pub darkroom_toner: DarkroomToner,
    #[serde(default)]
    pub toner_intensity: f32,
    #[serde(default)]
    pub toner_balance: f32,
    #[serde(default)]
    pub hd_gamma: f32,
    #[serde(default)]
    pub hd_toe: f32,
    #[serde(default)]
    pub hd_shoulder: f32,

    // Emulsion Cross-Processing & Sabattier Solarization
    #[serde(default, deserialize_with = "modes::deserialize_recipe_mode")]
    pub cross_process_mode: CrossProcessMode,
    #[serde(default, deserialize_with = "modes::deserialize_recipe_mode")]
    pub solarization_mode: SolarizationMode,
    #[serde(default)]
    pub solarization_intensity: f32,
    #[serde(default)]
    pub solarization_threshold: f32,

    // Chemical Bleach Bypass (Silver Retention) & Infrared Emulsion
    #[serde(default, deserialize_with = "modes::deserialize_recipe_mode")]
    pub bleach_bypass_mode: BleachBypassMode,
    #[serde(default)]
    pub bleach_bypass_intensity: f32,
    #[serde(default, deserialize_with = "modes::deserialize_recipe_mode")]
    pub infrared_mode: InfraredMode,
    #[serde(default)]
    pub infrared_intensity: f32,

    // 8-band OKLCH hue shifts (degrees in [-30.0..+30.0])
    #[serde(default)]
    pub hsl_hue_red: f32,
    #[serde(default)]
    pub hsl_hue_orange: f32,
    #[serde(default)]
    pub hsl_hue_yellow: f32,
    #[serde(default)]
    pub hsl_hue_green: f32,
    #[serde(default)]
    pub hsl_hue_aqua: f32,
    #[serde(default)]
    pub hsl_hue_blue: f32,
    #[serde(default)]
    pub hsl_hue_purple: f32,
    #[serde(default)]
    pub hsl_hue_magenta: f32,

    // Physical emulsion gauge, RL capture sharpening, DIR coupler, Negadoctor & perspective keystone
    #[serde(default, deserialize_with = "modes::deserialize_recipe_mode")]
    pub film_format_gauge: FilmFormatGauge,
    #[serde(default)]
    pub capture_sharpening: f32,
    #[serde(default)]
    pub dir_coupler_strength: f32,
    #[serde(default)]
    pub negative_scan_inversion: bool,
    #[serde(default)]
    pub horizon_roll_deg: f32,
    #[serde(default)]
    pub keystone_pitch: f32,
    #[serde(default)]
    pub keystone_yaw: f32,

    // Film Sim intrinsic default EV bias & Auto White Balance shifts (S59)
    #[serde(default)]
    pub default_exposure_ev: f32,
    #[serde(default)]
    pub awb_shift_kelvin: f32,
    #[serde(default)]
    pub awb_shift_tint: f32,

    // Optical defringing, moire filter, glass diffusion, veiling-glare dehaze, auto lens
    // correction, and restrained shoulder-only Filmic highlight headroom (preserved in Film Sims).
    #[serde(default)]
    pub defringe_amount: f32,
    #[serde(default)]
    pub moire_suppression: f32,
    #[serde(default)]
    pub diffusion_amount: f32,
    #[serde(default)]
    pub dehaze_amount: f32,
    #[serde(default)]
    pub hdr_headroom: f32,
    #[serde(default, alias = "auto_lens_correction")]
    pub lens_correction: LensCorrectionMode,

    // Stock blend intensity (0.0 = Standard, 1.0 = full stock), 3-way OKab color balance wheels,
    // targeted OKLCH color slices, and non-destructive pre-grade spot/object removal strokes.
    #[serde(default = "grading_extensions::default_stock_intensity")]
    pub stock_intensity: f32,
    #[serde(default)]
    pub color_balance_three_way: ColorBalanceThreeWay,
    #[serde(default)]
    pub color_slices: Vec<TargetedColorSlice>,
    #[serde(default)]
    pub spot_heals: Vec<SpotHealStroke>,
    #[serde(default)]
    pub local_layers: Vec<LocalAdjustmentLayer>,

    // Linear pre-tonemap 9-exp optical mist, 41-band spectral glass & custom filters,
    // 7-parameter Negadoctor calibration, full-density DIR + dirlut, analytical spectral
    // emulsion/enlarger/paper cascade, and multi-bounce energy-conserving halation (S79.4).
    #[serde(default)]
    #[frb(default = "OpticalMistProfile.ClassicMist")]
    pub optical_mist_profile: OpticalMistProfile,
    #[serde(default)]
    #[frb(default = 0.0)]
    pub optical_mist_strength: f32,
    #[serde(default = "optics_and_emulsion::default_optical_mist_scale")]
    #[frb(default = 1.0)]
    pub optical_mist_scale: f32,
    #[serde(default)]
    #[frb(default = 0.0)]
    pub optical_mist_warmth: f32,
    #[serde(default)]
    #[frb(default = "SpectralGlassFilter.None")]
    pub spectral_glass_filter: SpectralGlassFilter,
    #[serde(default)]
    pub spectral_custom_filter: Option<SpectralCustomFilter>,
    #[serde(default)]
    pub negative_scan_config: Option<NegativeScanConfig>,
    #[serde(default)]
    #[frb(default = "DirCouplerMode.EdgeOnly")]
    pub dir_coupler_mode: DirCouplerMode,
    #[serde(default)]
    #[frb(default = "SpectralEmulsionMode.Standard")]
    pub spectral_emulsion_mode: SpectralEmulsionMode,
    #[serde(default)]
    pub spectral_enlarger_config: Option<SpectralEnlargerConfig>,
    #[serde(default = "optics_and_emulsion::default_halation_bounces")]
    #[frb(default = 3)]
    pub halation_bounces: u32,
    #[serde(
        default,
        deserialize_with = "optics_and_emulsion::deserialize_halation_energy_conserving"
    )]
    #[frb(default = "HalationResponseMode.Additive")]
    pub halation_energy_conserving: HalationResponseMode,
    /// Smooth `C¹` exponential pre-halation / mist highlight expansion for clipped/SDR frames (`[0.0, 1.0]`).
    #[serde(default)]
    #[frb(default = 0.0)]
    pub halation_highlight_boost: f32,

    // Freeform PCHIP tone curves, OKLab C/Y & C/C chroma curves, guided OKLab pre-smoothing,
    // and out-of-gamut checkerboard / RGB channel isolation monitoring overlays (S79.5b-1).
    #[serde(default)]
    pub color_curves: Option<ColorCurvesConfig>,
    #[serde(default)]
    #[frb(default = "GamutWarningSpace.Off")]
    pub gamut_warning_space: GamutWarningSpace,
    #[serde(default)]
    #[frb(default = "ChannelIsolationMode.Off")]
    pub channel_isolation_mode: ChannelIsolationMode,

    // Dark-channel guided dehaze, oriented Beer-Lambert graduated ND, and Fast Local Laplacian (S79.5b-2).
    #[serde(default)]
    #[frb(default = "DehazeMode.LocalContrast")]
    pub dehaze_mode: DehazeMode,
    #[serde(default)]
    pub graduated_nd: Option<GraduatedNdRecipe>,
    #[serde(default)]
    #[frb(default = "LocalContrastMode.EdgeAwarePyramid")]
    pub local_contrast_mode: LocalContrastMode,
    #[serde(default)]
    pub local_laplacian_config: Option<LocalLaplacianConfig>,
    #[serde(default)]
    pub highlight_reconstruct: HighlightReconstructConfig,
    /// Optical vignette radial midpoint (`[0.0, 1.0]`, default `0.50` = canonical `cos⁴(θ)`).
    #[serde(default = "optics_and_emulsion::default_vignette_midpoint")]
    #[frb(default = 0.5)]
    pub vignette_midpoint: f32,
    /// Optical vignette falloff feather (`[0.0, 1.0]`, default `0.50` = canonical `r²` slope).
    #[serde(default = "optics_and_emulsion::default_vignette_feather")]
    #[frb(default = 0.5)]
    pub vignette_feather: f32,
}

macro_rules! default_recipe_literal {
    () => {
        FilmRecipe {
            smart_awb: true,
            temperature: 5500.0,
            tint: 0.0,
            smart_exposure: true,
            shadow_lift: 0.0,
            highlight_rolloff: 0.0,
            saturation: 1.0,
            contrast: 1.0,
            clarity: 0.0,
            sharpening: 0.0,
            denoise_chroma: 0.0,
            denoise_luma: 0.0,
            face_priority_weight: 1.0,
            vignette_amount: 0.0,
            hdr_intensity: 0.0,
            curves_midpoint: 0.5,
            light_leak_intensity: 0.0,
            halation_amount: 0.0,
            grain_amount: 0.0,
            grain_roughness: 1.0,
            grain_color_correlation: 1.0,
            chromatic_aberration_amount: 0.0,
            lens_distortion_amount: 0.0,
            iso: 400,
            exposure_time_ns: 16_666_666,
            exposure_compensation: 0.0,
            film_stock: Some(FilmStockId::Standard),
            color_matrix: IDENTITY_COLOR_MATRIX.to_vec(),
            name: "Default Pro".to_string(),
            author: DEFAULT_EXIF_IDENTITY.to_string(),
            description: String::new(),
            peaking_sensitivity: 0.0,
            peaking_color: FocusPeakingColor::Red,
            overlays: MonitoringOverlays::NONE,
            curves_toe_r: 0.0,
            curves_toe_g: 0.0,
            curves_toe_b: 0.0,
            curves_shoulder_r: 0.0,
            curves_shoulder_g: 0.0,
            curves_shoulder_b: 0.0,
            hsl_sat_reds: 0.0,
            hsl_sat_oranges: 0.0,
            hsl_sat_yellows: 0.0,
            hsl_sat_greens: 0.0,
            hsl_sat_cyans: 0.0,
            hsl_sat_blues: 0.0,
            hsl_sat_purples: 0.0,
            hsl_sat_magentas: 0.0,
            hsl_lum_reds: 0.0,
            hsl_lum_oranges: 0.0,
            hsl_lum_yellows: 0.0,
            hsl_lum_greens: 0.0,
            hsl_lum_cyans: 0.0,
            hsl_lum_blues: 0.0,
            hsl_lum_purples: 0.0,
            hsl_lum_magentas: 0.0,
            split_shadow_hue: 0.0,
            split_shadow_saturation: 0.0,
            split_highlight_hue: 0.0,
            split_highlight_saturation: 0.0,
            split_balance: 0.0,
            time: 0.0,
            log_mode: SensorLogMode::LinearScene,
            tonemap_mode: TonemapMode::AgX,
            black_level: 0.0,
            is_raw: RecipeInputDomain::Raw,
            color_space: OutputColorSpace::Srgb,
            dpc_threshold: 0.1,
            gic_threshold: 0.1,
            lens_shading_r: 0.0,
            lens_shading_g: 0.0,
            lens_shading_b: 0.0,
            local_tonemap_strength: 0.0,
            mono_contrast_filter: MonoContrastFilter::None,
            flare_anamorphic_streak: 0.0,
            flare_streak_tint: AnamorphicCoating::CookeBlue,
            flare_ghost_intensity: 0.0,
            spectral_dispersion_amount: 0.0,
            aperture_blades: ApertureBladeCount::Circular,
            lens_distortion_k2: 0.0,
            desqueeze_ratio: AnamorphicDesqueeze::Spherical1_0x,
            framing_mask: FramingAspectRatio::OpenGate,
            framing_mask_mode: FramingMaskOpacity::Solid100,
            darkroom_toner: DarkroomToner::None,
            toner_intensity: 0.0,
            toner_balance: 0.0,
            hd_gamma: 1.0,
            hd_toe: 0.0,
            hd_shoulder: 0.0,
            cross_process_mode: CrossProcessMode::None,
            solarization_mode: SolarizationMode::None,
            solarization_intensity: 0.0,
            solarization_threshold: 0.50,
            bleach_bypass_mode: BleachBypassMode::None,
            bleach_bypass_intensity: 0.0,
            infrared_mode: InfraredMode::None,
            infrared_intensity: 0.0,
            hsl_hue_red: 0.0,
            hsl_hue_orange: 0.0,
            hsl_hue_yellow: 0.0,
            hsl_hue_green: 0.0,
            hsl_hue_aqua: 0.0,
            hsl_hue_blue: 0.0,
            hsl_hue_purple: 0.0,
            hsl_hue_magenta: 0.0,
            film_format_gauge: FilmFormatGauge::StockDefault,
            capture_sharpening: 0.0,
            dir_coupler_strength: 0.0,
            negative_scan_inversion: false,
            horizon_roll_deg: 0.0,
            keystone_pitch: 0.0,
            keystone_yaw: 0.0,
            default_exposure_ev: 0.0,
            awb_shift_kelvin: 0.0,
            awb_shift_tint: 0.0,
            defringe_amount: 0.0,
            moire_suppression: 0.0,
            diffusion_amount: 0.0,
            dehaze_amount: 0.0,
            hdr_headroom: 0.0,
            lens_correction: LensCorrectionMode::Auto,
            stock_intensity: DEFAULT_STOCK_INTENSITY,
            color_balance_three_way: ColorBalanceThreeWay::default(),
            color_slices: Vec::new(),
            spot_heals: Vec::new(),
            local_layers: Vec::new(),
            optical_mist_profile: OpticalMistProfile::ClassicMist,
            optical_mist_strength: 0.0,
            optical_mist_scale: DEFAULT_OPTICAL_MIST_SCALE,
            optical_mist_warmth: 0.0,
            spectral_glass_filter: SpectralGlassFilter::None,
            spectral_custom_filter: None,
            negative_scan_config: None,
            dir_coupler_mode: DirCouplerMode::EdgeOnly,
            spectral_emulsion_mode: SpectralEmulsionMode::Standard,
            spectral_enlarger_config: None,
            halation_bounces: DEFAULT_HALATION_BOUNCES,
            halation_energy_conserving: HalationResponseMode::Additive,
            halation_highlight_boost: 0.0,
            color_curves: None,
            gamut_warning_space: GamutWarningSpace::Off,
            channel_isolation_mode: ChannelIsolationMode::Off,
            dehaze_mode: DehazeMode::LocalContrast,
            graduated_nd: None,
            local_contrast_mode: LocalContrastMode::EdgeAwarePyramid,
            local_laplacian_config: None,
            highlight_reconstruct: HighlightReconstructConfig::DEFAULT,
            vignette_midpoint: DEFAULT_VIGNETTE_MIDPOINT,
            vignette_feather: DEFAULT_VIGNETTE_FEATHER,
        }
    };
}

impl Default for FilmRecipe {
    fn default() -> Self {
        default_recipe_literal!()
    }
}

pub mod color_curves;
pub mod edit_document;
pub mod grading_extensions;
mod io;
pub mod local_layers;
pub mod modes;
pub mod optics_and_emulsion;
pub mod sparse_link;

pub use color_curves::{
    CHROMA_BY_CHROMA_MAX_C, CHROMA_CURVE_KNOT_COUNT, CHROMA_CURVE_MAX_MULTIPLIER,
    CHROMA_CURVE_MIN_MULTIPLIER, CHROMA_CURVE_NEUTRAL_MULTIPLIER, COLOR_CURVE_IDENTITY_EPSILON,
    ChannelIsolationMode, ChromaByChromaCurve, ChromaByLumaCurve, ColorCurvesConfig,
    FreeformSplineCurve, GUIDED_OKLAB_SMOOTH_QUANT_STEPS, GUIDED_OKLAB_SMOOTH_QUANT_STEPS_F32,
    GamutWarningSpace, MAX_GUIDED_OKLAB_SMOOTH, MAX_SPLINE_CONTROL_POINTS, MIN_GUIDED_OKLAB_SMOOTH,
    SPLINE_KNOT_DEDUP_EPSILON, SplineControlPoint, chroma_knots_are_identity,
    dequantize_guided_oklab_smooth, quantize_guided_oklab_smooth_u32, sanitize_chroma_knots,
};
pub use edit_document::{
    AutoSolveKind, AutoSolveResult, CliFilterSpecError, EditDocumentError, FORMAT_EDIT_DOC_V2_WIRE,
    FORMAT_FILTER_STACK_V1_WIRE, FORMAT_RECIPE_V1_WIRE, FilmSimLook, FilmicDocumentFormat,
    ModifierBlendMode, ModifierCardinality, ModifierId, ModifierKind, ModifierMediaSupport,
    ModifierStageScope, NegativeDevelopState, PhotoEditDocument, PushPullStopOffsets,
    RecipeCopyCategory, RecipeModifier, RecipeModifierPayload, SavedFilterStackDocument,
    apply_clip_layer_change_to_keyframes, auto_solve_denoise_for_sensor, auto_solve_dust_rgb8,
    auto_solve_level_rgb8, auto_solve_negative_dmin_rgb8, auto_solve_rgb8, auto_solve_tone_rgb8,
    auto_solve_video_rgb8, auto_solve_wb_rgb8, compile_effective_recipe, decompose_legacy_recipe,
    evaluate_push_pull_stop_offsets, format_inline_modifier_spec, merge_documents_selective,
    parse_inline_modifier_spec,
};
pub use grading_extensions::{
    ColorBalanceThreeWay, DEFAULT_SLICE_SMOOTHNESS_DEG, DEFAULT_SLICE_TARGET_CHROMA,
    DEFAULT_SLICE_TARGET_LIGHTNESS, DEFAULT_SPOT_HEAL_FEATHER, DEFAULT_SPOT_HEAL_OPACITY,
    DEFAULT_SPOT_HEAL_RADIUS, DEFAULT_STOCK_INTENSITY, MAX_SLICE_HUE_SHIFT_DEG,
    MAX_SLICE_SMOOTHNESS_DEG, MAX_SLICE_TARGET_CHROMA, MAX_SPOT_HEAL_RADIUS,
    MAX_SPOT_HEAL_SOURCE_OFFSET, MAX_SPOT_HEAL_STROKES, MAX_STOCK_INTENSITY,
    MAX_TARGETED_COLOR_SLICES, MAX_THREE_WAY_LUMA_OFFSET, MIN_SLICE_SMOOTHNESS_DEG,
    MIN_SPOT_HEAL_RADIUS, MIN_STOCK_INTENSITY, STOCK_INTENSITY_IDENTITY_EPSILON,
    STOCK_INTENSITY_ZERO_EPSILON, SpotHealMode, SpotHealStroke, TargetedColorSlice,
    default_stock_intensity,
};
pub use io::{FILMIC_FILE_EXTENSION, FILMIC_FORMAT_VERSION, FilmicRecipeDocument};
pub use local_layers::{
    DEFAULT_LOCAL_FEATHER, DEFAULT_LOCAL_SELECTIVITY, LocalAdjustmentLayer, LocalMaskKind,
    MAX_LOCAL_ADJUSTMENT_LAYERS, MAX_LOCAL_DEHAZE, MAX_LOCAL_EXPOSURE_EV, MAX_LOCAL_RADIAL_RADIUS,
    MAX_MAGIC_MASK_SEEDS, MIN_LOCAL_DEHAZE, MIN_LOCAL_FEATHER, MIN_LOCAL_RADIAL_RADIUS,
    MIN_LOCAL_SELECTIVITY, MagicMaskSeed,
};
pub use modes::{
    FocusPeakingColor, RecipeInputDomain, RecipeModeCodec, SensorLogMode, TonemapMode,
};
pub use optics_and_emulsion::{
    DEFAULT_VIGNETTE_FEATHER, DEFAULT_VIGNETTE_MIDPOINT, DehazeMode, GRAD_ND_ACTIVE_EPS,
    GraduatedNdRecipe, HLRECON_DEFAULT_UNIT, HLRECON_MAX_DESAT_STRENGTH, HLRECON_MAX_SOFTNESS,
    HLRECON_MAX_WHITE_LEVEL_SCALE, HLRECON_MIN_DESAT_STRENGTH, HLRECON_MIN_SOFTNESS,
    HLRECON_MIN_WHITE_LEVEL_SCALE, HalationResponseMode, HighlightReconstructConfig,
    HighlightReconstructMode, LLAP_ACTIVE_EPS, LLAP_DEFAULT_EDGE_SIGMA, LLAP_MAX_DETAIL,
    LLAP_MAX_EDGE_SIGMA, LLAP_MAX_TONE_SHIFT, LLAP_MIN_DETAIL, LLAP_MIN_EDGE_SIGMA,
    LLAP_MIN_TONE_SHIFT, LocalContrastMode, LocalLaplacianConfig, MAX_GRAD_ND_ANGLE_DEG,
    MIN_GRAD_ND_ANGLE_DEG, default_grad_nd_anchor_x, default_grad_nd_anchor_y,
    default_grad_nd_softness, default_halation_bounces, default_hlrecon_unit,
    default_llap_edge_sigma, default_optical_mist_scale, default_vignette_feather,
    default_vignette_midpoint,
};
pub use sparse_link::{
    SparseRecipeDelta, build_web_share_url, extract_recipe_link_query, percent_encode_rfc3986,
    to_sparse_link_json,
};

mod projections;

/// Clamps all numeric fields of a [`FilmRecipe`] to valid physical pipeline ranges
/// and ensures the color matrix has exactly 16 elements.
#[must_use]
pub fn sanitize_recipe(mut recipe: FilmRecipe) -> FilmRecipe {
    recipe.sanitize();
    recipe.sanitize_optics_and_emulsion();
    recipe.sanitize_color_curves();
    recipe
}

mod active_state;
pub use active_state::{
    active_recipe_generation, get_active_recipe, set_film_recipe, try_get_registered_active_recipe,
};

#[cfg(test)]
mod tests;
