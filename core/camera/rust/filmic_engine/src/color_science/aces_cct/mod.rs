//! Academy S-2016-001 `ACEScct` transfer curves and matrices re-exported from [`cube_lut`], plus
//! the unified unquantized 32-bit `f32` point-wise `.cube` 3D LUT exporter across `sRGB`,
//! `Linear Rec.2020`, `ACEScct`, and cinema camera log spaces (`S7b`).

mod interchange;

pub use cube_lut::{
    ACESCC_CUT_LINEAR, ACESCC_CUT_LOG, ACESCC_MAX_LOG, ACESCC_MIN_LINEAR, ACESCC_MIN_LOG,
    ACESCC_TOE_INV_SCALE, ACESCC_TOE_SCALE, ACESCCT_A, ACESCCT_B, ACESCCT_CUT_LINEAR,
    ACESCCT_CUT_LOG, ACESCCT_MAX_LOG, ACESCCT_OFFSET, ACESCCT_SLOPE, ACESCCT_TOE_MAX,
    AP1_TO_SRGB_LINEAR_MATRIX, SRGB_LINEAR_TO_AP1_MATRIX, SRGB_LINEAR_TO_XYZ_D50_MATRIX,
    XYZ_D50_TO_AP1_MATRIX, aces_cc_decode, aces_cc_decode_rgb, aces_cc_encode, aces_cc_encode_rgb,
    aces_cct_decode, aces_cct_decode_rgb, aces_cct_encode, aces_cct_encode_rgb, ap1_to_srgb_linear,
    camera_to_ap1, scene_linear_to_display_srgb, srgb_linear_to_ap1,
};
use cube_lut::{LutColorSpace, format_cube_lut_with_header_comment, iec_61966_2_1_eotf};
pub use interchange::{
    DEFAULT_HALD_LEVEL, HaldClutGeometry, OcioLutTopology, OcioV2ConfigSpec,
    SplitNegativePrintLutPair, build_recipe_ocio_v2_config, decode_hald_clut_rgb16,
    evaluate_split_cascade_oracle_samples, export_recipe_3dl_lut, export_recipe_hald_clut_png16,
    export_split_negative_print_cube_luts, format_3dl_lut, format_ocio_v2_config,
    pack_hald_clut_rgb8, pack_hald_clut_rgb16, parse_3dl_lut,
};
use yuv_log::{CinemaColorGamut, CinemaLogCurve};

use crate::{
    color_science::{OpticalMistProfile, working_space::OutputColorSpace},
    constants::{CUBE_LUT_FLOAT_PRECISION, RGB_CHANNELS},
    cpu_reference::{cpu_grade_rgb_floats, cpu_grade_scene_rec2020_floats},
    presets::{
        CubeLut3D, FilmStockId, LUT_TEXEL_COMPONENTS, SHADER_BUFFER_LUT_DIM, preset_for_stock,
    },
    recipe::{
        DehazeMode, FilmRecipe, HighlightReconstructConfig, LensCorrectionMode, LocalContrastMode,
        sanitize_recipe,
    },
};

/// Fallback `.cube` title when the caller passes an empty title string.
pub const DEFAULT_CUBE_TITLE: &str = "Filmic ACEScct Look";
pub(super) const FILMIC_LUT_SPACE_KEY: &str = "FILMIC_LUT_SPACE";
const LUMIX_REALTIME_VLOG_DIRECTIVE: &str = "#LUMIXPHOTOSTYLE VLOG";
const MID_GRAY_LINEAR: f32 = 0.18;
/// Minimum allowed SDR highlight headroom expansion stops above 18% mid-gray.
pub const MIN_SDR_HEADROOM_STOPS: f32 = 0.0;
/// Maximum allowed SDR highlight headroom expansion stops above 18% mid-gray.
pub const MAX_SDR_HEADROOM_STOPS: f32 = 8.0;
const MIN_EXPORT_LUT_DIM: usize = 2;
const MAX_EXPORT_LUT_DIM: usize = 128;

/// Input color encoding evaluated across `[0.0, 1.0]^3` when exporting a 3D `.cube` look LUT.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LutInputSpace {
    /// Display-referred IEC 61966-2-1 `sRGB` / `Rec.709` (`[0.0, 1.0]`).
    Srgb,
    /// Scene-linear `ITU-R BT.2020 (D65)`.
    LinearRec2020,
    /// Academy S-2016-001 `ACEScct` log transfer in `ACES AP1` primaries (default).
    #[default]
    AcesCct,
    /// `Apple Log` transfer curve in `ITU-R BT.2020 (D65)` primaries.
    AppleLog,
    /// ITU-R BT.2100 / BT.2408 Hybrid Log-Gamma in `BT.2020 (D65)`.
    HlgBt2408,
    /// Sony `S-Log3` in `S-Gamut3.Cine (D65)`.
    SonySLog3,
    /// Fujifilm `F-Log2` in `F-Gamut / BT.2020 (D65)`.
    FujiFLog2,
    /// Panasonic `V-Log` in `V-Gamut (D65)`.
    PanasonicVLog,
    /// ARRI `LogC3 (EI 800)` in `ARRI Wide Gamut 3 (D65)`.
    ArriLogC3,
    /// ARRI `LogC4` in `ARRI Wide Gamut 4 (D65)`.
    ArriLogC4,
    /// RED `Log3G10 (IPP2)` in `REDWideGamutRGB (D65)`.
    RedLog3G10,
    /// Blackmagic `DaVinci Intermediate` in `DaVinci Wide Gamut (D65)`.
    DaVinciIntermediate,
    /// `FilmLight T-Log` in `E-Gamut (D65)`.
    FilmLightTLog,
}

impl LutInputSpace {
    /// Returns the underlying [`CinemaLogCurve`] when this space is a scene-referred log encoding.
    #[must_use]
    pub const fn cinema_log_curve(self) -> Option<CinemaLogCurve> {
        match self {
            Self::Srgb | Self::LinearRec2020 => None,
            Self::AcesCct => Some(CinemaLogCurve::AcesCct),
            Self::AppleLog => Some(CinemaLogCurve::AppleLog),
            Self::HlgBt2408 => Some(CinemaLogCurve::HlgBt2408),
            Self::SonySLog3 => Some(CinemaLogCurve::SonySLog3),
            Self::FujiFLog2 => Some(CinemaLogCurve::FujiFLog2),
            Self::PanasonicVLog => Some(CinemaLogCurve::PanasonicVLog),
            Self::ArriLogC3 => Some(CinemaLogCurve::ArriLogC3),
            Self::ArriLogC4 => Some(CinemaLogCurve::ArriLogC4),
            Self::RedLog3G10 => Some(CinemaLogCurve::RedLog3G10),
            Self::DaVinciIntermediate => Some(CinemaLogCurve::DaVinciIntermediate),
            Self::FilmLightTLog => Some(CinemaLogCurve::FilmLightTLog),
        }
    }

    /// Maps this input space to the nearest canonical [`LutColorSpace`] header metadata tag.
    #[must_use]
    pub const fn metadata_tag(self) -> LutColorSpace {
        match self {
            Self::Srgb => LutColorSpace::PostDisplay,
            Self::AcesCct => LutColorSpace::AcesCctAp1,
            Self::AppleLog => LutColorSpace::AppleLogBt2020,
            Self::LinearRec2020
            | Self::HlgBt2408
            | Self::SonySLog3
            | Self::FujiFLog2
            | Self::PanasonicVLog
            | Self::ArriLogC3
            | Self::ArriLogC4
            | Self::RedLog3G10
            | Self::DaVinciIntermediate
            | Self::FilmLightTLog => LutColorSpace::SceneLinearRec2020,
        }
    }

    /// Returns a concise human-readable label for banner comments and CLI summaries.
    #[must_use]
    pub const fn display_label(self) -> &'static str {
        match self {
            Self::Srgb => "sRGB / Rec.709",
            Self::LinearRec2020 => "Linear Rec.2020",
            Self::AcesCct => "ACEScct AP1",
            Self::AppleLog => "Apple Log BT.2020",
            Self::HlgBt2408 => "HLG BT.2408",
            Self::SonySLog3 => "Sony S-Log3 / S-Gamut3.Cine",
            Self::FujiFLog2 => "Fujifilm F-Log2 / F-Gamut",
            Self::PanasonicVLog => "Panasonic V-Log / V-Gamut",
            Self::ArriLogC3 => "ARRI LogC3 / AWG3",
            Self::ArriLogC4 => "ARRI LogC4 / AWG4",
            Self::RedLog3G10 => "RED Log3G10 / RWG",
            Self::DaVinciIntermediate => "DaVinci Intermediate / DWG",
            Self::FilmLightTLog => "FilmLight T-Log / E-Gamut",
        }
    }

    /// Decodes a normalized `[0.0, 1.0]^3` lattice coordinate into scene-linear `Rec.2020 (D65)`.
    ///
    /// For [`Self::Srgb`] with `sdr_headroom_stops == Some(stops)`, scales linearized white to
    /// `0.18 * 2^stops` so scene-referred film shoulders engage cleanly on SDR footage.
    #[must_use]
    pub fn decode_to_scene_rec2020(
        self,
        code: [f32; RGB_CHANNELS],
        sdr_headroom_stops: Option<f32>,
    ) -> [f32; RGB_CHANNELS] {
        let gain = sdr_headroom_stops
            .filter(|s| s.is_finite())
            .map_or(1.0_f32, |s| {
                MID_GRAY_LINEAR
                    * s.clamp(MIN_SDR_HEADROOM_STOPS, MAX_SDR_HEADROOM_STOPS)
                        .exp2()
            });
        match self.cinema_log_curve() {
            Some(curve) => {
                let lin_native = code.map(|c| curve.decode(c));
                curve.native_gamut().to_linear_rec2020(lin_native)
            }
            None => match self {
                Self::LinearRec2020 => code.map(|c| c * gain),
                Self::Srgb => {
                    let lin_srgb = code.map(iec_61966_2_1_eotf);
                    CinemaColorGamut::Srgb
                        .to_linear_rec2020(lin_srgb)
                        .map(|c| c * gain)
                }
                _ => code,
            },
        }
    }
}

/// Optional vendor-specific header profile written at the top of an exported `.cube` file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LutHeaderProfile {
    /// Standard Adobe / Iridas `.cube` header comments.
    #[default]
    Standard,
    /// Emits `#LUMIXPHOTOSTYLE VLOG` for Panasonic Lumix Real-Time LUT camera ingest.
    LumixRealTimeVLog,
}

/// Strongly-typed configuration for unified unquantized `f32` `.cube` 3D LUT export.
#[derive(Debug, Clone, PartialEq)]
pub struct LutExportConfig {
    /// Input encoding mapped from `[0.0, 1.0]^3`.
    pub input_space: LutInputSpace,
    /// Target display output gamut (`sRGB / Rec.709` or `Display P3`).
    pub output_space: OutputColorSpace,
    /// Cubic lattice edge dimension (`2..=128`, typically `17`, `33`, or `65`).
    pub dimension: usize,
    /// Human-readable LUT title emitted in `TITLE "..."`.
    pub title: String,
    /// Optional vendor header profile.
    pub header_profile: LutHeaderProfile,
    /// Optional exposure headroom in stops above 18% mid-gray when lifting SDR/linear inputs into
    /// the scene-linear film shoulder (e.g. `Some(4.0)` maps `1.0` white to `0.18 * 2^4 = 2.88`).
    pub sdr_headroom_stops: Option<f32>,
}

impl Default for LutExportConfig {
    fn default() -> Self {
        Self {
            input_space: LutInputSpace::AcesCct,
            output_space: OutputColorSpace::Srgb,
            dimension: SHADER_BUFFER_LUT_DIM,
            title: DEFAULT_CUBE_TITLE.to_string(),
            header_profile: LutHeaderProfile::Standard,
            sdr_headroom_stops: None,
        }
    }
}

/// Returns a sanitized copy of `recipe` with every spatially-varying effect, geometric warp, local
/// mask, spot-heal stroke, and preview overlay stripped so 3D LUT evaluation is strictly
/// point-wise and invariant across lattice coordinates.
#[must_use]
pub fn strip_recipe_spatial_effects_for_lut(recipe: FilmRecipe) -> FilmRecipe {
    let mut r = sanitize_recipe(recipe)
        .without_preview_overlays()
        .without_range_isolation_preview();
    r.grain_amount = 0.0;
    r.grain_roughness = 0.0;
    r.grain_color_correlation = 0.0;
    r.vignette_amount = 0.0;
    r.light_leak_intensity = 0.0;
    r.clarity = 0.0;
    r.halation_amount = 0.0;
    r.halation_highlight_boost = 0.0;
    r.sharpening = 0.0;
    r.capture_sharpening = 0.0;
    r.spectral_dispersion_amount = 0.0;
    r.flare_anamorphic_streak = 0.0;
    r.flare_ghost_intensity = 0.0;
    r.flare_streak_tint = crate::optics::AnamorphicCoating::CookeBlue;
    r.aperture_blades = crate::optics::ApertureBladeCount::Circular;
    r.lens_shading_r = 0.0;
    r.lens_shading_g = 0.0;
    r.lens_shading_b = 0.0;
    r.lens_distortion_amount = 0.0;
    r.lens_distortion_k2 = 0.0;
    r.lens_correction = LensCorrectionMode::Off;
    r.desqueeze_ratio = crate::optics::AnamorphicDesqueeze::Spherical1_0x;
    r.framing_mask = crate::optics::FramingAspectRatio::OpenGate;
    r.framing_mask_mode = crate::optics::FramingMaskOpacity::Solid100;
    r.chromatic_aberration_amount = 0.0;
    r.defringe_amount = 0.0;
    r.moire_suppression = 0.0;
    r.dpc_threshold = 0.0;
    r.gic_threshold = 0.0;
    r.denoise_luma = 0.0;
    r.denoise_chroma = 0.0;
    r.local_tonemap_strength = 0.0;
    r.local_contrast_mode = LocalContrastMode::default();
    r.local_laplacian_config = None;
    r.diffusion_amount = 0.0;
    r.optical_mist_profile = OpticalMistProfile::default();
    r.optical_mist_strength = 0.0;
    r.dehaze_amount = 0.0;
    r.dehaze_mode = DehazeMode::default();
    r.dir_coupler_strength = 0.0;
    r.horizon_roll_deg = 0.0;
    r.keystone_pitch = 0.0;
    r.keystone_yaw = 0.0;
    r.spot_heals.clear();
    r.local_layers.clear();
    r.graduated_nd = None;
    r.highlight_reconstruct = HighlightReconstructConfig::default();
    r.peaking_color = crate::recipe::FocusPeakingColor::Red;
    r
}

/// Grades a slice of normalized `[0.0, 1.0]^3` coordinates through `recipe` in `config.input_space`
/// using the exact unquantized 32-bit `f32` point-wise oracle used by [`export_recipe_cube_lut`].
#[must_use]
pub fn evaluate_recipe_lut_samples(
    coords: &[[f32; RGB_CHANNELS]],
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    config: &LutExportConfig,
) -> Vec<[f32; RGB_CHANNELS]> {
    let base_recipe = match stock_id {
        Some(stock) if *recipe == FilmRecipe::default() => preset_for_stock(stock).recipe,
        _ => recipe.clone(),
    };
    let mut lut_recipe = strip_recipe_spatial_effects_for_lut(base_recipe);
    lut_recipe.color_space = config.output_space;

    let use_display_srgb =
        config.input_space == LutInputSpace::Srgb && config.sdr_headroom_stops.is_none();
    let mut graded = if use_display_srgb {
        lut_recipe = lut_recipe.for_rgb_input();
        cpu_grade_rgb_floats(coords, &lut_recipe, stock_id)
    } else {
        let scene_inputs: Vec<[f32; RGB_CHANNELS]> = coords
            .iter()
            .map(|&code| {
                config
                    .input_space
                    .decode_to_scene_rec2020(code, config.sdr_headroom_stops)
            })
            .collect();
        cpu_grade_scene_rec2020_floats(&scene_inputs, &lut_recipe, stock_id)
    };
    for px in &mut graded {
        for ch in px.iter_mut() {
            *ch = if ch.is_finite() {
                ch.clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
    }
    graded
}

/// Builds the canonical Adobe/Iridas red-fastest unit lattice (`dim^3` points in `[0.0, 1.0]^3`).
#[expect(
    clippy::cast_precision_loss,
    reason = "LUT dimension <= 128 fits losslessly in f32"
)]
pub(super) fn build_unit_cube_lattice(dim: usize) -> Vec<[f32; RGB_CHANNELS]> {
    let denom = (dim - 1) as f32;
    let mut coords = Vec::with_capacity(dim * dim * dim);
    for b_idx in 0..dim {
        let b = (b_idx as f32) / denom;
        for g_idx in 0..dim {
            let g = (g_idx as f32) / denom;
            for r_idx in 0..dim {
                coords.push([(r_idx as f32) / denom, g, b]);
            }
        }
    }
    coords
}

/// Exports a standards-compliant 3D `.cube` LUT using the unified unquantized 32-bit `f32`
/// point-wise grading pipeline.
///
/// # Errors
///
/// Returns an error if `config.dimension` is outside `2..=128`, `sdr_headroom_stops` is non-finite
/// or out of `[0.0, 8.0]`, formatting fails, or the serialized `.cube` fails round-trip parsing.
pub fn export_recipe_cube_lut(
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    config: &LutExportConfig,
) -> Result<String, String> {
    let dim = config.dimension;
    if !(MIN_EXPORT_LUT_DIM..=MAX_EXPORT_LUT_DIM).contains(&dim) {
        return Err(format!(
            "LUT dimension {dim} out of supported range [{MIN_EXPORT_LUT_DIM}, {MAX_EXPORT_LUT_DIM}]"
        ));
    }
    if let Some(stops) = config.sdr_headroom_stops
        && (!stops.is_finite()
            || !(MIN_SDR_HEADROOM_STOPS..=MAX_SDR_HEADROOM_STOPS).contains(&stops))
    {
        return Err(format!(
            "SDR headroom stops {stops} out of supported range [{MIN_SDR_HEADROOM_STOPS}, {MAX_SDR_HEADROOM_STOPS}]"
        ));
    }
    let total_points = dim * dim * dim;
    let coords = build_unit_cube_lattice(dim);
    let graded_floats = evaluate_recipe_lut_samples(&coords, recipe, stock_id, config);
    if graded_floats.len() != total_points {
        return Err(format!(
            "unexpected graded LUT buffer length {}, expected {total_points}",
            graded_floats.len()
        ));
    }

    let cleaned_title: String = config
        .title
        .trim()
        .chars()
        .filter(|&c| c != '"' && c != '\n' && c != '\r')
        .collect();
    let header_title = if cleaned_title.is_empty() {
        DEFAULT_CUBE_TITLE
    } else {
        cleaned_title.as_str()
    };
    let out_label = match config.output_space {
        OutputColorSpace::Srgb => "Rec.709 / sRGB",
        OutputColorSpace::DisplayP3 => "Display P3",
    };
    let banner = format!(
        "Generated by Filmic Engine ({} -> {out_label})",
        config.input_space.display_label()
    );

    let mut cube = format_cube_lut_with_header_comment(
        &graded_floats,
        dim,
        header_title,
        config.input_space.metadata_tag(),
        FILMIC_LUT_SPACE_KEY,
        Some(&banner),
        CUBE_LUT_FLOAT_PRECISION,
    )
    .map_err(|e| e.to_string())?;

    if config.header_profile == LutHeaderProfile::LumixRealTimeVLog {
        cube.insert_str(0, &format!("{LUMIX_REALTIME_VLOG_DIRECTIVE}\n"));
    }

    let parsed = CubeLut3D::parse(&cube).map_err(|e| e.to_string())?;
    if parsed.dimension != dim || parsed.rgba_floats.len() != total_points * LUT_TEXEL_COMPONENTS {
        return Err(format!(
            "exported .cube validation mismatch: dim={}",
            parsed.dimension
        ));
    }
    Ok(cube)
}

/// Exports a standard 33³ Adobe/Iridas `.cube` 3D LUT mapping true scene-referred `ACEScct` AP1
/// `[0.0, 1.0]` inputs (decoded directly to `Linear Rec.2020 (D65)` without pre-Reinhard crushing
/// or sRGB gamut clipping) to graded Rec.709 / sRGB `[0.0, 1.0]` outputs (`S7b`).
///
/// # Errors
///
/// Returns a descriptive error string if the generated `.cube` text fails round-trip validation
/// through [`CubeLut3D::parse`].
pub fn export_aces_cct_look_cube_lut(
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    title: &str,
) -> Result<String, String> {
    let config = LutExportConfig {
        input_space: LutInputSpace::AcesCct,
        output_space: OutputColorSpace::Srgb,
        dimension: SHADER_BUFFER_LUT_DIM,
        title: title.to_string(),
        header_profile: LutHeaderProfile::Standard,
        sdr_headroom_stops: None,
    };
    export_recipe_cube_lut(recipe, stock_id, &config)
}

/// Exports a standard 33³ Adobe/Iridas `.cube` 3D LUT mapping `ACEScct` AP1 `[0.0, 1.0]` inputs
/// to graded Rec.709 / sRGB `[0.0, 1.0]` outputs (`S7b`).
///
/// # Errors
///
/// Returns a descriptive error string if the generated `.cube` text fails round-trip validation
/// through [`CubeLut3D::parse`].
pub fn export_look_cube_lut(
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    title: &str,
) -> Result<String, String> {
    export_aces_cct_look_cube_lut(recipe, stock_id, title)
}

#[cfg(test)]
mod tests;
