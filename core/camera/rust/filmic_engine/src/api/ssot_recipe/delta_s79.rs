//! Photographer-friendly edit history delta labels for all 19 Wave S79 grading, optical filter,
//! spectral emulsion, negative scan, spline/chroma curve, and monitoring parameters.
//!
//! NOTE: Never declare module-level `const` items inside `src/api/**`.

use super::delta::{
    edit_delta_epsilon, f32_changed, format_signed_ev_label, format_signed_percent, to_percent,
};
use crate::{
    color_science::{
        DirCouplerMode, NegativeScanConfig, OpticalMistProfile, SpectralCustomFilter,
        SpectralEmulsionMode, SpectralEnlargerConfig, SpectralFilterShape, SpectralGlassFilter,
    },
    recipe::{
        ChannelIsolationMode, ColorCurvesConfig, DehazeMode, FilmRecipe, GamutWarningSpace,
        GraduatedNdRecipe, HalationResponseMode, LocalContrastMode, LocalLaplacianConfig,
    },
};

const fn optical_mist_profile_label(profile: OpticalMistProfile) -> &'static str {
    match profile {
        OpticalMistProfile::SoftMicro => "Soft Micro",
        OpticalMistProfile::WarmHalo => "Warm Halo",
        OpticalMistProfile::ClassicMist => "Classic Mist",
        OpticalMistProfile::AtmosphericBloom => "Atmospheric Bloom",
    }
}

const fn dehaze_mode_label(mode: DehazeMode) -> &'static str {
    match mode {
        DehazeMode::LocalContrast => "Standard",
        DehazeMode::DarkChannelGuided => "Guided Dehaze",
    }
}

const fn halation_response_label(mode: HalationResponseMode) -> &'static str {
    match mode {
        HalationResponseMode::Additive => "Additive",
        HalationResponseMode::EnergyConserving => "Balanced",
    }
}

const fn local_contrast_mode_label(mode: LocalContrastMode) -> &'static str {
    match mode {
        LocalContrastMode::EdgeAwarePyramid => "Balanced",
        LocalContrastMode::FastLocalLaplacian => "Local Detail",
    }
}

const fn spectral_glass_label(filter: SpectralGlassFilter) -> &'static str {
    match filter {
        SpectralGlassFilter::None => "Off",
        SpectralGlassFilter::Wratten8Yellow => "Yellow",
        SpectralGlassFilter::Wratten21Orange => "Orange",
        SpectralGlassFilter::Wratten25Red => "Red",
        SpectralGlassFilter::Wratten11Green => "Green",
        SpectralGlassFilter::Orthochromatic580 => "Ortho 580",
        SpectralGlassFilter::Wratten47Blue => "Deep Blue",
        SpectralGlassFilter::DidymiumSodiumNotch => "Sodium 589",
        SpectralGlassFilter::Orthochromatic550 => "Ortho 550",
        SpectralGlassFilter::YellowGreenFoliage => "Yellow-Green",
    }
}

const fn custom_filter_shape_label(shape: SpectralFilterShape) -> &'static str {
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
        DirCouplerMode::FullDensityNeutralPreserving => "Full Density DIR",
        DirCouplerMode::AsymmetricHighExposure => "Asymmetric High-Exp DIR",
        DirCouplerMode::PositiveSlideComplement => "Positive Slide DIR",
    }
}

const fn spectral_emulsion_mode_label(mode: SpectralEmulsionMode) -> &'static str {
    match mode {
        SpectralEmulsionMode::Standard => "Standard",
        SpectralEmulsionMode::AnalyticalPrintCascade => "Print Enlarger",
        SpectralEmulsionMode::Spectral41BandCascade => "Spectral 41-Band Print",
    }
}

const fn gamut_warning_label(space: GamutWarningSpace) -> &'static str {
    match space {
        GamutWarningSpace::Off => "Off",
        GamutWarningSpace::Rec709 => "sRGB",
        GamutWarningSpace::DisplayP3 => "Display P3",
        GamutWarningSpace::Rec2020 => "Rec.2020",
        GamutWarningSpace::SpectralLocus => "Spectral",
    }
}

const fn channel_isolation_label(mode: ChannelIsolationMode) -> &'static str {
    match mode {
        ChannelIsolationMode::Off => "Off",
        ChannelIsolationMode::Red => "Red",
        ChannelIsolationMode::Green => "Green",
        ChannelIsolationMode::Blue => "Blue",
        ChannelIsolationMode::Luminance => "Luma",
    }
}

fn describe_optics_and_local_detail(
    prev: &FilmRecipe,
    next: &FilmRecipe,
    eps: f32,
) -> Option<String> {
    if next.optical_mist_profile != prev.optical_mist_profile {
        return Some(format!(
            "Optical Mist · {}",
            optical_mist_profile_label(next.optical_mist_profile)
        ));
    }
    if f32_changed(prev.optical_mist_strength, next.optical_mist_strength, eps) {
        return Some(format!(
            "Optical Mist {}%",
            to_percent(next.optical_mist_strength)
        ));
    }
    if f32_changed(prev.optical_mist_scale, next.optical_mist_scale, eps) {
        return Some(format!("Mist Scale {:.2}×", next.optical_mist_scale));
    }
    if f32_changed(prev.optical_mist_warmth, next.optical_mist_warmth, eps) {
        return Some(format!(
            "Mist Warmth {}",
            format_signed_percent(next.optical_mist_warmth)
        ));
    }
    if next.dehaze_mode != prev.dehaze_mode {
        return Some(format!("Dehaze · {}", dehaze_mode_label(next.dehaze_mode)));
    }
    if next.halation_bounces != prev.halation_bounces {
        return Some(format!("Halation Bounces {}×", next.halation_bounces));
    }
    if f32_changed(
        prev.halation_highlight_boost,
        next.halation_highlight_boost,
        eps,
    ) {
        return Some(format!(
            "Halation Highlight Boost {}%",
            to_percent(next.halation_highlight_boost)
        ));
    }
    if next.halation_energy_conserving != prev.halation_energy_conserving {
        return Some(format!(
            "Halation · {}",
            halation_response_label(next.halation_energy_conserving)
        ));
    }
    if let Some(label) = describe_graduated_nd(prev.graduated_nd, next.graduated_nd, eps) {
        return Some(label);
    }
    if next.local_contrast_mode != prev.local_contrast_mode {
        return Some(format!(
            "Local Contrast · {}",
            local_contrast_mode_label(next.local_contrast_mode)
        ));
    }
    if let Some(label) = describe_local_laplacian(
        prev.local_laplacian_config,
        next.local_laplacian_config,
        eps,
    ) {
        return Some(label);
    }
    describe_highlight_reconstruct(prev.highlight_reconstruct, next.highlight_reconstruct, eps)
}

fn describe_highlight_reconstruct(
    prev: crate::recipe::HighlightReconstructConfig,
    next: crate::recipe::HighlightReconstructConfig,
    eps: f32,
) -> Option<String> {
    let p = prev.sanitized();
    let n = next.sanitized();
    if p.mode != n.mode {
        return Some(format!("Highlight Recon · {}", n.mode.label()));
    }
    if f32_changed(p.white_level_scale, n.white_level_scale, eps) {
        return Some(format!(
            "Highlight Clip {}%",
            to_percent(n.white_level_scale)
        ));
    }
    if f32_changed(p.desat_strength, n.desat_strength, eps) {
        return Some(format!("Highlight Desat {}%", to_percent(n.desat_strength)));
    }
    if f32_changed(p.softness, n.softness, eps) {
        return Some(format!("Highlight Softness {:.2}×", n.softness));
    }
    None
}

fn describe_graduated_nd(
    prev: Option<GraduatedNdRecipe>,
    next: Option<GraduatedNdRecipe>,
    eps: f32,
) -> Option<String> {
    if prev == next {
        return None;
    }
    let Some(n) = next else {
        return Some("Graduated ND Off".to_string());
    };
    if let Some(p) = prev {
        if f32_changed(p.density_stops, n.density_stops, eps) {
            return Some(format!("Graduated ND {:.1} EV", n.density_stops));
        }
        if f32_changed(p.angle_deg, n.angle_deg, eps) {
            return Some(format!("Graduated ND Angle {:.0}°", n.angle_deg));
        }
        if f32_changed(p.softness, n.softness, eps) {
            return Some(format!("Graduated ND Softness {}%", to_percent(n.softness)));
        }
        if f32_changed(p.anchor_x, n.anchor_x, eps) || f32_changed(p.anchor_y, n.anchor_y, eps) {
            return Some(format!("Graduated ND Horizon {}%", to_percent(n.anchor_y)));
        }
        return Some("Graduated ND Tint".to_string());
    }
    Some(format!("Graduated ND {:.1} EV", n.density_stops))
}

fn describe_local_laplacian(
    prev: Option<LocalLaplacianConfig>,
    next: Option<LocalLaplacianConfig>,
    eps: f32,
) -> Option<String> {
    if prev == next {
        return None;
    }
    let Some(n) = next else {
        return Some("Local Detail Reset".to_string());
    };
    let p = prev.unwrap_or_default();
    if f32_changed(p.detail_fine, n.detail_fine, eps) {
        return Some(format!(
            "Local Detail · Fine {}",
            format_signed_percent(n.detail_fine)
        ));
    }
    if f32_changed(p.detail_medium, n.detail_medium, eps) {
        return Some(format!(
            "Local Detail · Medium {}",
            format_signed_percent(n.detail_medium)
        ));
    }
    if f32_changed(p.detail_coarse, n.detail_coarse, eps) {
        return Some(format!(
            "Local Detail · Coarse {}",
            format_signed_percent(n.detail_coarse)
        ));
    }
    if f32_changed(p.edge_sigma, n.edge_sigma, eps) {
        return Some(format!("Local Detail · Edge {:.2}", n.edge_sigma));
    }
    if f32_changed(p.shadow_lift, n.shadow_lift, eps) {
        return Some(format!(
            "Local Detail · Shadows {}",
            format_signed_percent(n.shadow_lift)
        ));
    }
    if f32_changed(p.highlight_pull, n.highlight_pull, eps) {
        return Some(format!(
            "Local Detail · Highlights {}",
            format_signed_percent(n.highlight_pull)
        ));
    }
    Some("Local Detail".to_string())
}

fn describe_spectral_and_scan(prev: &FilmRecipe, next: &FilmRecipe, eps: f32) -> Option<String> {
    if next.spectral_glass_filter != prev.spectral_glass_filter {
        return Some(format!(
            "Glass Filter · {}",
            spectral_glass_label(next.spectral_glass_filter)
        ));
    }
    if let Some(label) =
        describe_custom_filter(prev.spectral_custom_filter, next.spectral_custom_filter)
    {
        return Some(label);
    }
    if next.dir_coupler_mode != prev.dir_coupler_mode {
        return Some(dir_coupler_mode_label(next.dir_coupler_mode).to_string());
    }
    if next.spectral_emulsion_mode != prev.spectral_emulsion_mode {
        return Some(format!(
            "Emulsion · {}",
            spectral_emulsion_mode_label(next.spectral_emulsion_mode)
        ));
    }
    if let Some(label) = describe_enlarger(
        prev.spectral_enlarger_config,
        next.spectral_enlarger_config,
        eps,
    ) {
        return Some(label);
    }
    describe_negative_scan(prev.negative_scan_config, next.negative_scan_config, eps)
}

fn describe_custom_filter(
    prev: Option<SpectralCustomFilter>,
    next: Option<SpectralCustomFilter>,
) -> Option<String> {
    if prev == next {
        return None;
    }
    match next {
        None => Some("Custom Filter Off".to_string()),
        Some(cfg) => Some(format!(
            "Custom Filter · {}",
            custom_filter_shape_label(cfg.shape)
        )),
    }
}

fn describe_enlarger(
    prev: Option<SpectralEnlargerConfig>,
    next: Option<SpectralEnlargerConfig>,
    eps: f32,
) -> Option<String> {
    if prev == next {
        return None;
    }
    let Some(n) = next else {
        return Some("Print Enlarger Reset".to_string());
    };
    let p = prev.unwrap_or_default();
    if f32_changed(p.filter_c, n.filter_c, eps) {
        return Some(format!("Print Enlarger · Cyan {:.2}", n.filter_c));
    }
    if f32_changed(p.filter_m, n.filter_m, eps) {
        return Some(format!("Print Enlarger · Magenta {:.2}", n.filter_m));
    }
    if f32_changed(p.filter_y, n.filter_y, eps) {
        return Some(format!("Print Enlarger · Yellow {:.2}", n.filter_y));
    }
    if f32_changed(p.print_exposure_ev, n.print_exposure_ev, eps) {
        return Some(format_signed_ev_label(
            "Print Enlarger",
            n.print_exposure_ev,
        ));
    }
    if f32_changed(p.preflash_ev, n.preflash_ev, eps) {
        return Some(format!("Print Enlarger · Preflash {:.1} EV", n.preflash_ev));
    }
    if f32_changed(p.developer_exhaustion, n.developer_exhaustion, eps) {
        return Some(format!(
            "Print Enlarger · Exhaustion {}%",
            to_percent(n.developer_exhaustion)
        ));
    }
    if p.negative_profile != n.negative_profile {
        return Some(format!("Negative · {}", n.negative_profile.display_label()));
    }
    if p.print_paper != n.print_paper {
        return Some(format!("Print Paper · {}", n.print_paper.display_label()));
    }
    if f32_changed(p.paper_contrast, n.paper_contrast, eps) {
        return Some(format!("Print Contrast {:.2}×", n.paper_contrast));
    }
    if f32_changed(p.print_glare, n.print_glare, eps) {
        return Some(format!("Print Glare {:.1}%", n.print_glare * 100.0));
    }
    Some("Print Enlarger".to_string())
}

fn describe_negative_scan(
    prev: Option<NegativeScanConfig>,
    next: Option<NegativeScanConfig>,
    eps: f32,
) -> Option<String> {
    if prev == next {
        return None;
    }
    let Some(n) = next else {
        return Some("Negative Scan Off".to_string());
    };
    let Some(p) = prev else {
        return Some(if n.enabled {
            "Negative Scan On".to_string()
        } else {
            "Negative Scan Off".to_string()
        });
    };
    if p.enabled != n.enabled {
        return Some(if n.enabled {
            "Negative Scan On".to_string()
        } else {
            "Negative Scan Off".to_string()
        });
    }
    if p.dmin_rgb
        .iter()
        .zip(n.dmin_rgb.iter())
        .any(|(&a, &b)| f32_changed(a, b, eps))
    {
        return Some("Negative Scan · Film Base".to_string());
    }
    if f32_changed(p.density_offset, n.density_offset, eps) {
        return Some(format!("Negative Scan · Offset {:.2}", n.density_offset));
    }
    if f32_changed(p.d_max, n.d_max, eps) {
        return Some(format!("Negative Scan · Max Density {:.2}", n.d_max));
    }
    if f32_changed(p.paper_gamma, n.paper_gamma, eps) {
        return Some(format!("Negative Scan · Gamma {:.2}", n.paper_gamma));
    }
    if f32_changed(p.print_exposure, n.print_exposure, eps) {
        return Some(format_signed_ev_label("Negative Scan", n.print_exposure));
    }
    if f32_changed(p.paper_toe, n.paper_toe, eps)
        || f32_changed(p.paper_shoulder, n.paper_shoulder, eps)
    {
        return Some("Negative Scan · Paper Tone".to_string());
    }
    Some("Negative Scan".to_string())
}

fn describe_curves_and_monitoring(
    prev: &FilmRecipe,
    next: &FilmRecipe,
    eps: f32,
) -> Option<String> {
    if let Some(label) =
        describe_color_curves(prev.color_curves.as_ref(), next.color_curves.as_ref(), eps)
    {
        return Some(label);
    }
    if next.gamut_warning_space != prev.gamut_warning_space {
        return Some(format!(
            "Gamut Check · {}",
            gamut_warning_label(next.gamut_warning_space)
        ));
    }
    if next.channel_isolation_mode != prev.channel_isolation_mode {
        return Some(format!(
            "Channel View · {}",
            channel_isolation_label(next.channel_isolation_mode)
        ));
    }
    None
}

fn describe_color_curves(
    prev: Option<&ColorCurvesConfig>,
    next: Option<&ColorCurvesConfig>,
    eps: f32,
) -> Option<String> {
    if prev == next {
        return None;
    }
    let Some(n) = next else {
        return Some("Tone Curve Reset".to_string());
    };
    let default_cfg = ColorCurvesConfig::default();
    let p = prev.unwrap_or(&default_cfg);
    if n.master_luma != p.master_luma {
        return Some("Tone Curve · Master".to_string());
    }
    if n.red != p.red {
        return Some("Tone Curve · Red".to_string());
    }
    if n.green != p.green {
        return Some("Tone Curve · Green".to_string());
    }
    if n.blue != p.blue {
        return Some("Tone Curve · Blue".to_string());
    }
    if n.chroma_by_luma != p.chroma_by_luma {
        return Some("Chroma by Luma".to_string());
    }
    if n.chroma_by_chroma != p.chroma_by_chroma {
        return Some("Chroma by Sat".to_string());
    }
    if f32_changed(
        p.guided_oklab_chroma_smooth,
        n.guided_oklab_chroma_smooth,
        eps,
    ) {
        return Some(format!(
            "Chroma Smooth {}%",
            to_percent(n.guided_oklab_chroma_smooth)
        ));
    }
    Some("Tone Curve".to_string())
}

pub(super) fn describe_s79_grading_delta(prev: &FilmRecipe, next: &FilmRecipe) -> Option<String> {
    let eps = edit_delta_epsilon();
    describe_optics_and_local_detail(prev, next, eps)
        .or_else(|| describe_spectral_and_scan(prev, next, eps))
        .or_else(|| describe_curves_and_monitoring(prev, next, eps))
}
