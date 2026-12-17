//! Wave S79 parameter diff helpers (linear pre-tonemap optical mist, 41-band spectral glass &
//! custom filters, 7-parameter negative-scan calibration, full-density DIR coupler & spectral
//! print cascade, multi-bounce halation, PCHIP color curves, gamut/channel overlays, dark-channel
//! dehaze, Beer-Lambert graduated ND, and Fast Local Laplacian).

use super::{
    FLOAT_DIFF_EPSILON, ParameterDelta, ParameterDifference,
    sections::{
        CAT_CHEMICAL_TONING, CAT_COLOR_SCIENCE, CAT_GRAIN_OPTICS, CAT_MONITORING, CAT_SENSITOMETRY,
        CAT_TONE_CONTRAST, CAT_TONE_CURVES,
    },
};
use crate::{
    color_science::{
        DirCouplerMode, NegativeScanConfig, OpticalMistProfile, SpectralCustomFilter,
        SpectralEmulsionMode, SpectralEnlargerConfig, SpectralFilterShape, SpectralGlassFilter,
    },
    constants::PERCENT_SCALE,
    recipe::{
        ChannelIsolationMode, ColorCurvesConfig, DehazeMode, FilmRecipe, GamutWarningSpace,
        GraduatedNdRecipe, HalationResponseMode, LocalContrastMode, LocalLaplacianConfig,
    },
};

const PARAM_OPTICAL_MIST_PROFILE: &str = "Optical Mist Profile";
const PARAM_OPTICAL_MIST_STRENGTH: &str = "Optical Mist Strength (%)";
const PARAM_OPTICAL_MIST_SCALE: &str = "Optical Mist Scale (×)";
const PARAM_OPTICAL_MIST_WARMTH: &str = "Optical Mist Warmth";
const PARAM_SPECTRAL_GLASS_FILTER: &str = "Spectral Glass Filter";
const PARAM_SPECTRAL_CUSTOM_FILTER: &str = "Spectral Custom Filter";
const PARAM_NEGATIVE_SCAN_CONFIG: &str = "Negative Scan Calibration";
const PARAM_DIR_COUPLER_MODE: &str = "DIR Coupler Mode";
const PARAM_SPECTRAL_EMULSION_MODE: &str = "Spectral Emulsion Mode";
const PARAM_SPECTRAL_ENLARGER_CONFIG: &str = "Spectral Enlarger Config";
const PARAM_HALATION_BOUNCES: &str = "Halation Bounces";
const PARAM_HALATION_RESPONSE_MODE: &str = "Halation Response Mode";
const PARAM_COLOR_CURVES: &str = "Color Curves";
const PARAM_GAMUT_WARNING_SPACE: &str = "Gamut Warning Space";
const PARAM_CHANNEL_ISOLATION: &str = "Channel Isolation";
const PARAM_DEHAZE_MODE: &str = "Dehaze Mode";
const PARAM_GRADUATED_ND: &str = "Graduated ND Filter";
const PARAM_LOCAL_CONTRAST_MODE: &str = "Local Contrast Mode";
const PARAM_LOCAL_LAPLACIAN_CONFIG: &str = "Local Laplacian Config";

const LABEL_OFF: &str = "Off";
const LABEL_DEFAULT: &str = "Default";

const fn optical_mist_profile_label(profile: OpticalMistProfile) -> &'static str {
    match profile {
        OpticalMistProfile::ClassicMist => "Classic Mist",
        OpticalMistProfile::SoftMicro => "Soft Micro",
        OpticalMistProfile::WarmHalo => "Warm Halo",
        OpticalMistProfile::AtmosphericBloom => "Atmospheric Bloom",
    }
}

const fn spectral_glass_filter_label(filter: SpectralGlassFilter) -> &'static str {
    match filter {
        SpectralGlassFilter::None => "None",
        SpectralGlassFilter::Wratten8Yellow => "Wratten #8 Yellow",
        SpectralGlassFilter::Wratten21Orange => "Wratten #21 Orange",
        SpectralGlassFilter::Wratten25Red => "Wratten #25 Red",
        SpectralGlassFilter::Wratten11Green => "Wratten #11 Green",
        SpectralGlassFilter::Orthochromatic580 => "Orthochromatic 580 nm",
        SpectralGlassFilter::Wratten47Blue => "Wratten #47 Blue",
        SpectralGlassFilter::DidymiumSodiumNotch => "Didymium Sodium Notch",
        SpectralGlassFilter::Orthochromatic550 => "Orthochromatic 550 nm",
        SpectralGlassFilter::YellowGreenFoliage => "Yellow-Green Foliage",
    }
}

const fn spectral_filter_shape_label(shape: SpectralFilterShape) -> &'static str {
    match shape {
        SpectralFilterShape::Bandpass => "Bandpass",
        SpectralFilterShape::Shortpass => "Shortpass",
        SpectralFilterShape::Longpass => "Longpass",
        SpectralFilterShape::Notch => "Notch",
    }
}

const fn dir_coupler_mode_label(mode: DirCouplerMode) -> &'static str {
    match mode {
        DirCouplerMode::EdgeOnly => "Edge Only",
        DirCouplerMode::FullDensityNeutralPreserving => "Full Density",
        DirCouplerMode::AsymmetricHighExposure => "Asymmetric High-Exposure",
        DirCouplerMode::PositiveSlideComplement => "Positive Slide Complement",
    }
}

const fn spectral_emulsion_mode_label(mode: SpectralEmulsionMode) -> &'static str {
    match mode {
        SpectralEmulsionMode::Standard => "Standard",
        SpectralEmulsionMode::AnalyticalPrintCascade => "Analytical Print Cascade",
        SpectralEmulsionMode::Spectral41BandCascade => "Spectral 41-Band Cascade",
    }
}

const fn halation_response_mode_label(mode: HalationResponseMode) -> &'static str {
    match mode {
        HalationResponseMode::Additive => "Additive",
        HalationResponseMode::EnergyConserving => "Energy Conserving",
    }
}

fn format_spectral_custom_filter(cfg: Option<&SpectralCustomFilter>) -> String {
    match cfg {
        None => LABEL_OFF.to_string(),
        Some(f) => format!(
            "{} {:.0}–{:.0}nm ({:.0}%)",
            spectral_filter_shape_label(f.shape),
            f.lo_nm,
            f.hi_nm,
            f.strength * PERCENT_SCALE,
        ),
    }
}

fn format_negative_scan_config(cfg: Option<&NegativeScanConfig>) -> String {
    match cfg {
        None => LABEL_DEFAULT.to_string(),
        Some(c) => format!(
            "{} Dmin[{:.2},{:.2},{:.2}] γ={:.2} Exp={:.2}",
            if c.enabled { "On" } else { LABEL_OFF },
            c.dmin_rgb[0],
            c.dmin_rgb[1],
            c.dmin_rgb[2],
            c.paper_gamma,
            c.print_exposure,
        ),
    }
}

fn format_spectral_enlarger_config(cfg: Option<&SpectralEnlargerConfig>) -> String {
    match cfg {
        None => LABEL_DEFAULT.to_string(),
        Some(c) => format!(
            "{} -> {} CMY[{:.2},{:.2},{:.2}] Exp={:+.2}EV γ={:.2} Glare={:.1}% Exh={:.0}%",
            c.negative_profile.display_label(),
            c.print_paper.display_label(),
            c.filter_c,
            c.filter_m,
            c.filter_y,
            c.print_exposure_ev,
            c.paper_contrast,
            c.print_glare * PERCENT_SCALE,
            c.developer_exhaustion * PERCENT_SCALE,
        ),
    }
}

fn format_color_curves_config(cfg: Option<&ColorCurvesConfig>) -> String {
    match cfg {
        None => LABEL_OFF.to_string(),
        Some(c) => {
            let active_tone = usize::from(c.master_luma.is_some())
                + usize::from(c.red.is_some())
                + usize::from(c.green.is_some())
                + usize::from(c.blue.is_some());
            let active_chroma =
                usize::from(c.chroma_by_luma.is_some()) + usize::from(c.chroma_by_chroma.is_some());
            format!(
                "{active_tone} tone, {active_chroma} chroma, smooth={:.0}%",
                c.guided_oklab_chroma_smooth * PERCENT_SCALE,
            )
        }
    }
}

fn format_graduated_nd(cfg: Option<&GraduatedNdRecipe>) -> String {
    match cfg {
        None => LABEL_OFF.to_string(),
        Some(nd) => format!(
            "{:.2} EV @ {:.0}° (y={:.2}, soft={:.2})",
            nd.density_stops, nd.angle_deg, nd.anchor_y, nd.softness,
        ),
    }
}

fn format_local_laplacian_config(cfg: Option<&LocalLaplacianConfig>) -> String {
    match cfg {
        None => LABEL_DEFAULT.to_string(),
        Some(c) => format!(
            "F:{:+.2} M:{:+.2} C:{:+.2} σ:{:.2} Sh:{:+.2} Hi:{:+.2}",
            c.detail_fine,
            c.detail_medium,
            c.detail_coarse,
            c.edge_sigma,
            c.shadow_lift,
            c.highlight_pull,
        ),
    }
}

fn compare_optional_text<T: PartialEq>(
    old: Option<&T>,
    new: Option<&T>,
    name: &str,
    category: &str,
    fmt: impl Fn(Option<&T>) -> String,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    if old == new {
        *unchanged += 1;
    } else {
        diffs.push(ParameterDifference {
            parameter_name: name.to_string(),
            category: category.to_string(),
            delta: ParameterDelta::Text {
                old: fmt(old),
                new: fmt(new),
            },
        });
    }
}

pub(super) fn diff_wave_s79_extensions(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    diff_mist_halation_and_filters(a, b, diffs, unchanged);
    diff_emulsion_curves_and_local_ops(a, b, diffs, unchanged);
}

fn diff_mist_halation_and_filters(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    compare_enum!(
        a,
        b,
        optical_mist_profile,
        PARAM_OPTICAL_MIST_PROFILE,
        CAT_GRAIN_OPTICS,
        optical_mist_profile_label,
        diffs,
        unchanged
    );
    compare_percent!(
        a,
        b,
        optical_mist_strength,
        PARAM_OPTICAL_MIST_STRENGTH,
        CAT_GRAIN_OPTICS,
        diffs,
        unchanged
    );
    compare_f32_group!(
        a,
        b,
        CAT_GRAIN_OPTICS,
        diffs,
        unchanged,
        (optical_mist_scale, PARAM_OPTICAL_MIST_SCALE),
        (optical_mist_warmth, PARAM_OPTICAL_MIST_WARMTH),
        (halation_highlight_boost, "Halation Highlight Boost"),
    );
    compare_u32!(
        a,
        b,
        halation_bounces,
        PARAM_HALATION_BOUNCES,
        CAT_GRAIN_OPTICS,
        diffs,
        unchanged
    );
    compare_enum!(
        a,
        b,
        halation_energy_conserving,
        PARAM_HALATION_RESPONSE_MODE,
        CAT_GRAIN_OPTICS,
        halation_response_mode_label,
        diffs,
        unchanged
    );
    compare_enum!(
        a,
        b,
        dehaze_mode,
        PARAM_DEHAZE_MODE,
        CAT_GRAIN_OPTICS,
        DehazeMode::label,
        diffs,
        unchanged
    );
    compare_optional_text(
        a.graduated_nd.as_ref(),
        b.graduated_nd.as_ref(),
        PARAM_GRADUATED_ND,
        CAT_GRAIN_OPTICS,
        format_graduated_nd,
        diffs,
        unchanged,
    );
    compare_enum!(
        a,
        b,
        spectral_glass_filter,
        PARAM_SPECTRAL_GLASS_FILTER,
        CAT_COLOR_SCIENCE,
        spectral_glass_filter_label,
        diffs,
        unchanged
    );
    compare_optional_text(
        a.spectral_custom_filter.as_ref(),
        b.spectral_custom_filter.as_ref(),
        PARAM_SPECTRAL_CUSTOM_FILTER,
        CAT_COLOR_SCIENCE,
        format_spectral_custom_filter,
        diffs,
        unchanged,
    );
}

fn diff_emulsion_curves_and_local_ops(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    compare_enum!(
        a,
        b,
        dir_coupler_mode,
        PARAM_DIR_COUPLER_MODE,
        CAT_CHEMICAL_TONING,
        dir_coupler_mode_label,
        diffs,
        unchanged
    );
    compare_optional_text(
        a.negative_scan_config.as_ref(),
        b.negative_scan_config.as_ref(),
        PARAM_NEGATIVE_SCAN_CONFIG,
        CAT_CHEMICAL_TONING,
        format_negative_scan_config,
        diffs,
        unchanged,
    );
    compare_enum!(
        a,
        b,
        spectral_emulsion_mode,
        PARAM_SPECTRAL_EMULSION_MODE,
        CAT_SENSITOMETRY,
        spectral_emulsion_mode_label,
        diffs,
        unchanged
    );
    compare_optional_text(
        a.spectral_enlarger_config.as_ref(),
        b.spectral_enlarger_config.as_ref(),
        PARAM_SPECTRAL_ENLARGER_CONFIG,
        CAT_SENSITOMETRY,
        format_spectral_enlarger_config,
        diffs,
        unchanged,
    );
    compare_optional_text(
        a.color_curves.as_ref(),
        b.color_curves.as_ref(),
        PARAM_COLOR_CURVES,
        CAT_TONE_CURVES,
        format_color_curves_config,
        diffs,
        unchanged,
    );
    compare_enum!(
        a,
        b,
        gamut_warning_space,
        PARAM_GAMUT_WARNING_SPACE,
        CAT_MONITORING,
        GamutWarningSpace::label,
        diffs,
        unchanged
    );
    compare_enum!(
        a,
        b,
        channel_isolation_mode,
        PARAM_CHANNEL_ISOLATION,
        CAT_MONITORING,
        ChannelIsolationMode::label,
        diffs,
        unchanged
    );
    compare_enum!(
        a,
        b,
        local_contrast_mode,
        PARAM_LOCAL_CONTRAST_MODE,
        CAT_TONE_CONTRAST,
        LocalContrastMode::label,
        diffs,
        unchanged
    );
    compare_optional_text(
        a.local_laplacian_config.as_ref(),
        b.local_laplacian_config.as_ref(),
        PARAM_LOCAL_LAPLACIAN_CONFIG,
        CAT_TONE_CONTRAST,
        format_local_laplacian_config,
        diffs,
        unchanged,
    );
}
