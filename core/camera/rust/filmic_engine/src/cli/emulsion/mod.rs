//! Physical chemical emulsion and darkroom parameter parsing and application.

pub mod s79_flags;

pub use s79_flags::{
    CliRawDevelopOverrides, apply_s79_cli_overrides, reject_raw_develop_overrides_if_active,
    resolve_cli_raw_develop_overrides, resolve_cli_raw_develop_overrides_with_base,
};

use crate::{
    cli::args::{
        EmulsionOverrideArgs, GlassFilterArg, MAX_CLI_CLARITY, MAX_CLI_CONTRAST, MAX_CLI_DEHAZE,
        MAX_CLI_EXPOSURE_EV, MAX_CLI_HDR_HEADROOM, MAX_CLI_HORIZON_DEG, MAX_CLI_KEYSTONE_TILT,
        MAX_CLI_SATURATION, MAX_CLI_SHADOW_LIFT, MAX_CLI_SHARPENING, MAX_CLI_TEMP_KELVIN,
        MAX_CLI_TINT, MAX_INTENSITY, MAX_SOLARIZATION_THRESHOLD, MAX_TONER_BALANCE, MAX_ZONE_GAMMA,
        MAX_ZONE_SHOULDER, MAX_ZONE_TOE, MIN_CLI_CLARITY, MIN_CLI_CONTRAST, MIN_CLI_DEHAZE,
        MIN_CLI_EXPOSURE_EV, MIN_CLI_HDR_HEADROOM, MIN_CLI_HORIZON_DEG, MIN_CLI_KEYSTONE_TILT,
        MIN_CLI_SATURATION, MIN_CLI_SHADOW_LIFT, MIN_CLI_SHARPENING, MIN_CLI_TEMP_KELVIN,
        MIN_CLI_TINT, MIN_INTENSITY, MIN_SOLARIZATION_THRESHOLD, MIN_TONER_BALANCE, MIN_ZONE_GAMMA,
        MIN_ZONE_SHOULDER, MIN_ZONE_TOE,
    },
    color_science::{
        OpticalMistProfile, SpectralGlassFilter, bleach_bypass::BleachBypassMode,
        cross_processing::CrossProcessMode, infrared::InfraredMode, solarization::SolarizationMode,
        toning::DarkroomToner,
    },
    constants::MAX_OPTICAL_MIST_STRENGTH,
    recipe::FilmRecipe,
};

pub const DEFAULT_OVERRIDE_INTENSITY: f32 = 1.0;
const DEFAULT_MIST_STRENGTH: f32 = 0.35;

fn normalize_mode_slug(val: &str) -> String {
    val.trim().to_lowercase().replace('_', "-")
}

fn apply_f32_override(
    target: &mut f32,
    value: Option<f32>,
    min: f32,
    max: f32,
    label: &str,
) -> Result<(), String> {
    if let Some(val) = value {
        if !(min..=max).contains(&val) {
            return Err(format!("{label} {val} out of range ({min}..={max})"));
        }
        *target = val;
    }
    Ok(())
}

/// Parses a string into a [`BleachBypassMode`].
///
/// # Errors
///
/// Returns an error message if the mode name is unrecognized.
pub fn parse_bleach_bypass_mode(val: &str) -> Result<BleachBypassMode, String> {
    match normalize_mode_slug(val).as_str() {
        "none" | "off" | "0" => Ok(BleachBypassMode::None),
        "subtle" | "subtle-25" | "25" | "1" => Ok(BleachBypassMode::Subtle25),
        "moderate" | "moderate-50" | "50" | "2" => Ok(BleachBypassMode::Moderate50),
        "full" | "full-100" | "100" | "3" => Ok(BleachBypassMode::Full100),
        other => Err(format!(
            "Invalid bleach bypass mode '{other}'. Valid: none, subtle, moderate, full"
        )),
    }
}

/// Parses a string into an [`InfraredMode`].
///
/// # Errors
///
/// Returns an error message if the infrared mode name is unrecognized.
pub fn parse_infrared_mode(val: &str) -> Result<InfraredMode, String> {
    match normalize_mode_slug(val).as_str() {
        "none" | "off" | "0" => Ok(InfraredMode::None),
        "eir" | "ir-eir" | "false-color" | "aerochrome" | "aerochrome-eir" | "1" => {
            Ok(InfraredMode::AerochromeEir)
        }
        "wood-effect" | "wood" | "2" => Ok(InfraredMode::WoodEffectBw),
        "supercolor" | "supercolor-590" | "590" | "3" => Ok(InfraredMode::SuperColor590),
        other => Err(format!(
            "Invalid infrared mode '{other}'. Valid: none, eir, wood-effect, supercolor"
        )),
    }
}

/// Parses a string into a [`CrossProcessMode`].
///
/// # Errors
///
/// Returns an error message if the cross-process mode is unrecognized.
pub fn parse_cross_process_mode(val: &str) -> Result<CrossProcessMode, String> {
    match normalize_mode_slug(val).as_str() {
        "none" | "off" | "0" => Ok(CrossProcessMode::None),
        "e6-in-c41" | "e6-c41" | "1" => Ok(CrossProcessMode::E6InC41),
        "c41-in-e6" | "c41-e6" | "2" => Ok(CrossProcessMode::C41InE6),
        "color-chrome" | "chrome" | "3" => Ok(CrossProcessMode::ColorChrome),
        "color-chrome-blue" | "chrome-blue" | "fx-blue" | "4" => {
            Ok(CrossProcessMode::ColorChromeBlue)
        }
        "luma-skin-pro" | "c1-luma" | "luma" | "5" => Ok(CrossProcessMode::LumaSkinPro),
        other => Err(format!(
            "Invalid cross-process mode '{other}'. Valid: none, e6-in-c41, c41-in-e6, color-chrome, color-chrome-blue, luma-skin-pro"
        )),
    }
}

/// Parses a string into a [`SolarizationMode`].
///
/// # Errors
///
/// Returns an error message if the solarization mode is unrecognized.
pub fn parse_solarization_mode(val: &str) -> Result<SolarizationMode, String> {
    match normalize_mode_slug(val).as_str() {
        "none" | "off" | "0" => Ok(SolarizationMode::None),
        "subtle" | "1" => Ok(SolarizationMode::Subtle),
        "dramatic" | "2" => Ok(SolarizationMode::Dramatic),
        other => Err(format!(
            "Invalid solarization mode '{other}'. Valid: none, subtle, dramatic"
        )),
    }
}

/// Parses a string into a [`DarkroomToner`].
///
/// # Errors
///
/// Returns an error message if the toner name is unrecognized.
pub fn parse_darkroom_toner(val: &str) -> Result<DarkroomToner, String> {
    match normalize_mode_slug(val).as_str() {
        "none" | "off" | "0" => Ok(DarkroomToner::None),
        "selenium" | "1" => Ok(DarkroomToner::Selenium),
        "sepia" | "2" => Ok(DarkroomToner::Sepia),
        "cyanotype" | "3" => Ok(DarkroomToner::Cyanotype),
        "platinum-palladium" | "platinum" | "4" => Ok(DarkroomToner::PlatinumPalladium),
        "gold" | "gold-chloride" | "5" => Ok(DarkroomToner::GoldChloride),
        other => Err(format!(
            "Invalid toner '{other}'. Valid: none, selenium, sepia, cyanotype, platinum-palladium, gold"
        )),
    }
}

fn apply_bleach_bypass_override(
    recipe: &mut FilmRecipe,
    args: &EmulsionOverrideArgs,
) -> Result<(), String> {
    if let Some(mode_str) = &args.bleach_bypass {
        let mode = parse_bleach_bypass_mode(mode_str)?;
        recipe.bleach_bypass_mode = mode;
        if recipe.bleach_bypass_intensity.abs() <= f32::EPSILON && mode != BleachBypassMode::None {
            recipe.bleach_bypass_intensity = DEFAULT_OVERRIDE_INTENSITY;
        }
    }
    apply_f32_override(
        &mut recipe.bleach_bypass_intensity,
        args.bleach_intensity,
        MIN_INTENSITY,
        MAX_INTENSITY,
        "Bleach bypass intensity",
    )
}

fn apply_infrared_override(
    recipe: &mut FilmRecipe,
    args: &EmulsionOverrideArgs,
) -> Result<(), String> {
    if let Some(ir_str) = &args.infrared {
        let mode = parse_infrared_mode(ir_str)?;
        recipe.infrared_mode = mode;
        if recipe.infrared_intensity.abs() <= f32::EPSILON && mode != InfraredMode::None {
            recipe.infrared_intensity = DEFAULT_OVERRIDE_INTENSITY;
        }
    }
    apply_f32_override(
        &mut recipe.infrared_intensity,
        args.infrared_intensity,
        MIN_INTENSITY,
        MAX_INTENSITY,
        "Infrared intensity",
    )
}

fn apply_darkroom_toning_and_curve_override(
    recipe: &mut FilmRecipe,
    args: &EmulsionOverrideArgs,
) -> Result<(), String> {
    if let Some(xp_str) = &args.cross_process {
        let mode = parse_cross_process_mode(xp_str)?;
        recipe.cross_process_mode = mode;
    }
    if let Some(sol_str) = &args.solarization {
        let mode = parse_solarization_mode(sol_str)?;
        recipe.solarization_mode = mode;
        if recipe.solarization_intensity.abs() <= f32::EPSILON && mode != SolarizationMode::None {
            recipe.solarization_intensity = DEFAULT_OVERRIDE_INTENSITY;
        }
    }
    apply_f32_override(
        &mut recipe.solarization_intensity,
        args.solarization_intensity,
        MIN_INTENSITY,
        MAX_INTENSITY,
        "Solarization intensity",
    )?;
    apply_f32_override(
        &mut recipe.solarization_threshold,
        args.solarization_threshold,
        MIN_SOLARIZATION_THRESHOLD,
        MAX_SOLARIZATION_THRESHOLD,
        "Solarization threshold",
    )?;
    if let Some(toner_str) = &args.toner {
        let toner = parse_darkroom_toner(toner_str)?;
        recipe.darkroom_toner = toner;
        if recipe.toner_intensity.abs() <= f32::EPSILON && toner != DarkroomToner::None {
            recipe.toner_intensity = DEFAULT_OVERRIDE_INTENSITY;
        }
    }
    apply_f32_override(
        &mut recipe.toner_intensity,
        args.toner_intensity,
        MIN_INTENSITY,
        MAX_INTENSITY,
        "Toner intensity",
    )?;
    apply_f32_override(
        &mut recipe.toner_balance,
        args.toner_balance,
        MIN_TONER_BALANCE,
        MAX_TONER_BALANCE,
        "Toner balance",
    )?;
    apply_f32_override(
        &mut recipe.hd_gamma,
        args.zone_gamma,
        MIN_ZONE_GAMMA,
        MAX_ZONE_GAMMA,
        "Zone system gamma",
    )?;
    apply_f32_override(
        &mut recipe.hd_toe,
        args.zone_toe,
        MIN_ZONE_TOE,
        MAX_ZONE_TOE,
        "Zone system toe",
    )?;
    apply_f32_override(
        &mut recipe.hd_shoulder,
        args.zone_shoulder,
        MIN_ZONE_SHOULDER,
        MAX_ZONE_SHOULDER,
        "Zone system shoulder",
    )
}

fn apply_tone_and_wb_overrides(
    recipe: &mut FilmRecipe,
    args: &EmulsionOverrideArgs,
) -> Result<(), String> {
    apply_f32_override(
        &mut recipe.exposure_compensation,
        args.exposure,
        MIN_CLI_EXPOSURE_EV,
        MAX_CLI_EXPOSURE_EV,
        "Exposure compensation",
    )?;
    apply_f32_override(
        &mut recipe.contrast,
        args.contrast,
        MIN_CLI_CONTRAST,
        MAX_CLI_CONTRAST,
        "Contrast",
    )?;
    apply_f32_override(
        &mut recipe.highlight_rolloff,
        args.highlights,
        MIN_INTENSITY,
        MAX_INTENSITY,
        "Highlights",
    )?;
    apply_f32_override(
        &mut recipe.shadow_lift,
        args.shadows,
        MIN_CLI_SHADOW_LIFT,
        MAX_CLI_SHADOW_LIFT,
        "Shadows",
    )?;
    apply_f32_override(
        &mut recipe.saturation,
        args.saturation,
        MIN_CLI_SATURATION,
        MAX_CLI_SATURATION,
        "Saturation",
    )?;
    if args.auto_wb {
        recipe.smart_awb = true;
    }
    if let Some(temp) = args.temp {
        apply_f32_override(
            &mut recipe.temperature,
            Some(temp),
            MIN_CLI_TEMP_KELVIN,
            MAX_CLI_TEMP_KELVIN,
            "Temperature",
        )?;
        recipe.smart_awb = false;
    }
    if let Some(tint) = args.tint {
        apply_f32_override(
            &mut recipe.tint,
            Some(tint),
            MIN_CLI_TINT,
            MAX_CLI_TINT,
            "Tint",
        )?;
        recipe.smart_awb = false;
    }
    Ok(())
}

fn apply_detail_and_optics_overrides(
    recipe: &mut FilmRecipe,
    args: &EmulsionOverrideArgs,
) -> Result<(), String> {
    apply_f32_override(
        &mut recipe.clarity,
        args.clarity,
        MIN_CLI_CLARITY,
        MAX_CLI_CLARITY,
        "Clarity",
    )?;
    apply_f32_override(
        &mut recipe.sharpening,
        args.sharpening,
        MIN_CLI_SHARPENING,
        MAX_CLI_SHARPENING,
        "Sharpening",
    )?;
    apply_f32_override(
        &mut recipe.capture_sharpening,
        args.capture_detail,
        MIN_INTENSITY,
        MAX_INTENSITY,
        "Capture detail",
    )?;
    apply_f32_override(
        &mut recipe.denoise_luma,
        args.denoise_luma,
        MIN_INTENSITY,
        MAX_INTENSITY,
        "Denoise luma",
    )?;
    apply_f32_override(
        &mut recipe.denoise_chroma,
        args.denoise_chroma,
        MIN_INTENSITY,
        MAX_INTENSITY,
        "Denoise chroma",
    )?;
    apply_f32_override(
        &mut recipe.vignette_amount,
        args.vignette,
        MIN_INTENSITY,
        MAX_INTENSITY,
        "Vignette",
    )?;
    apply_f32_override(
        &mut recipe.dehaze_amount,
        args.dehaze,
        MIN_CLI_DEHAZE,
        MAX_CLI_DEHAZE,
        "Dehaze",
    )?;
    apply_f32_override(
        &mut recipe.diffusion_amount,
        args.diffusion,
        MIN_INTENSITY,
        MAX_INTENSITY,
        "Diffusion",
    )?;
    apply_f32_override(
        &mut recipe.local_tonemap_strength,
        args.local_tone,
        MIN_INTENSITY,
        MAX_INTENSITY,
        "Local tone",
    )?;
    if let Some(lens_fix) = args.lens_correction {
        recipe.lens_correction = lens_fix.to_lens_correction_mode();
    }
    if let Some(tonemap) = args.tonemap {
        recipe.tonemap_mode = tonemap.to_tonemap_mode();
    }
    if let Some(mono_filter) = args.mono_filter {
        recipe.mono_contrast_filter = mono_filter.to_mono_contrast_filter();
    }
    Ok(())
}

fn apply_perspective_overrides(
    recipe: &mut FilmRecipe,
    args: &EmulsionOverrideArgs,
) -> Result<(), String> {
    apply_f32_override(
        &mut recipe.horizon_roll_deg,
        args.horizon,
        MIN_CLI_HORIZON_DEG,
        MAX_CLI_HORIZON_DEG,
        "Horizon roll",
    )?;
    apply_f32_override(
        &mut recipe.keystone_pitch,
        args.vertical_tilt,
        MIN_CLI_KEYSTONE_TILT,
        MAX_CLI_KEYSTONE_TILT,
        "Vertical tilt",
    )?;
    apply_f32_override(
        &mut recipe.keystone_yaw,
        args.horizontal_tilt,
        MIN_CLI_KEYSTONE_TILT,
        MAX_CLI_KEYSTONE_TILT,
        "Horizontal tilt",
    )
}

fn apply_output_and_film_overrides(
    recipe: &mut FilmRecipe,
    args: &EmulsionOverrideArgs,
) -> Result<(), String> {
    apply_f32_override(
        &mut recipe.grain_amount,
        args.grain,
        MIN_INTENSITY,
        MAX_INTENSITY,
        "Grain",
    )?;
    apply_f32_override(
        &mut recipe.halation_amount,
        args.halation,
        MIN_INTENSITY,
        MAX_INTENSITY,
        "Halation",
    )?;
    apply_f32_override(
        &mut recipe.hdr_headroom,
        args.hdr_headroom,
        MIN_CLI_HDR_HEADROOM,
        MAX_CLI_HDR_HEADROOM,
        "HDR headroom",
    )?;
    if let Some(ref gamut_raw) = args.gamut {
        recipe.color_space = match normalize_mode_slug(gamut_raw).as_str() {
            "srgb" | "rec709" | "rec-709" => crate::color_science::OutputColorSpace::Srgb,
            "display-p3" | "p3" | "displayp3" => crate::color_science::OutputColorSpace::DisplayP3,
            other => {
                return Err(format!(
                    "Invalid --gamut '{other}'. Valid: srgb, display-p3"
                ));
            }
        };
    }
    Ok(())
}

/// Deferred CLI optical overrides whose exact matrices or PSF kernels depend on each input
/// file's working color space (`Linear Rec.2020` vs `Linear Rec.709`) or resolved film gauge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeferredCliOverrides {
    /// Working-space-dependent spectral glass filter to bake into the recipe's color matrix.
    pub glass_filter: Option<SpectralGlassFilter>,
    /// Pre-tonemap optical mist PSF profile and validated commercial stop grade in `(0.0, 2.0]`.
    pub optical_mist: Option<(OpticalMistProfile, f32)>,
}

fn validate_cli_optical_mist_strength(args: &EmulsionOverrideArgs) -> Result<(), String> {
    if let Some(s) = args.mist_strength
        && (!s.is_finite() || !(MIN_INTENSITY..=MAX_OPTICAL_MIST_STRENGTH).contains(&s))
    {
        return Err(format!(
            "Optical mist strength must be between {MIN_INTENSITY} and {MAX_OPTICAL_MIST_STRENGTH} (got {s})"
        ));
    }
    Ok(())
}

/// Resolves and validates the optional `--mist-profile` / `--mist-strength` optical mist pair.
///
/// # Errors
///
/// Returns an error if `--mist-strength` is outside `[0.0, 2.0]` or non-finite.
pub fn resolve_cli_optical_mist(
    args: &EmulsionOverrideArgs,
) -> Result<Option<(OpticalMistProfile, f32)>, String> {
    validate_cli_optical_mist_strength(args)?;
    let Some(profile_arg) = args.mist_profile else {
        if let Some(s) = args.mist_strength
            && s > 0.0
        {
            return Ok(Some((OpticalMistProfile::ClassicMist, s)));
        }
        return Ok(None);
    };
    let strength = args.mist_strength.unwrap_or(DEFAULT_MIST_STRENGTH);
    if strength <= 0.0 {
        return Ok(None);
    }
    Ok(Some((profile_arg.to_optical_mist_profile(), strength)))
}

fn apply_non_matrix_emulsion_overrides(
    recipe: &mut FilmRecipe,
    args: &EmulsionOverrideArgs,
) -> Result<(), String> {
    apply_bleach_bypass_override(recipe, args)?;
    apply_infrared_override(recipe, args)?;
    apply_darkroom_toning_and_curve_override(recipe, args)?;
    apply_tone_and_wb_overrides(recipe, args)?;
    apply_detail_and_optics_overrides(recipe, args)?;
    apply_perspective_overrides(recipe, args)?;
    apply_output_and_film_overrides(recipe, args)?;
    let raw_overrides = apply_s79_cli_overrides(recipe, args)?;
    if raw_overrides.is_active() {
        log::debug!("CLI RAW develop overrides active: {raw_overrides:?}");
    }
    if let Some(ref explanation) = args.explanation {
        recipe.description = explanation.trim().to_string();
    }
    let _compile_us = crate::cli::filter_stack_ops::apply_cli_modifiers_to_recipe(
        recipe,
        &args.filter_stacks,
        &args.filters,
    )?;
    Ok(())
}

/// Applies all working-space-independent CLI emulsion and grading override flags onto a target
/// [`FilmRecipe`], returning [`DeferredCliOverrides`] (`--glass-filter` and `--mist-profile` /
/// `--mist-strength`) so callers (`develop`, `batch`) can bake the exact `Linear Rec.2020`
/// (RAW / wide-gamut) or `Linear Rec.709` (SDR JPEG/PNG) optical filter matrix and apply the
/// gauge-scaled optical mist PSF after resolving each file's working color space.
///
/// # Errors
///
/// Returns an error message if any override mode is unrecognized or a numerical
/// parameter is out of its physical valid range.
pub fn apply_emulsion_overrides_deferred(
    recipe: &mut FilmRecipe,
    args: &EmulsionOverrideArgs,
) -> Result<DeferredCliOverrides, String> {
    let optical_mist = resolve_cli_optical_mist(args)?;
    apply_non_matrix_emulsion_overrides(recipe, args)?;
    Ok(DeferredCliOverrides {
        glass_filter: args
            .glass_filter
            .map(GlassFilterArg::to_spectral_glass_filter),
        optical_mist,
    })
}

/// Applies CLI emulsion and grading override flags onto a target [`FilmRecipe`].
///
/// # Errors
///
/// Returns an error message if any override mode is unrecognized or a numerical
/// parameter is out of its physical valid range.
pub fn apply_emulsion_overrides(
    recipe: &mut FilmRecipe,
    args: &EmulsionOverrideArgs,
) -> Result<(), String> {
    validate_cli_optical_mist_strength(args)?;
    apply_non_matrix_emulsion_overrides(recipe, args)?;
    if let Some(glass_filter) = args
        .glass_filter
        .map(GlassFilterArg::to_spectral_glass_filter)
    {
        if glass_filter == SpectralGlassFilter::DidymiumSodiumNotch {
            recipe.spectral_glass_filter = glass_filter;
        } else {
            recipe.spectral_glass_filter = SpectralGlassFilter::None;
            glass_filter.apply_to_recipe_matrix(recipe);
        }
    }
    Ok(())
}

#[cfg(test)]
mod deferred_tests {
    use super::*;
    use crate::cli::args::MistProfileArg;

    const TEST_MIST_STRENGTH: f32 = 0.42;
    const FULL_STOP_TWO_MIST_STRENGTH: f32 = MAX_OPTICAL_MIST_STRENGTH;
    const OUT_OF_RANGE_MIST_STRENGTH: f32 = 2.25;
    const NEGATIVE_MIST_STRENGTH: f32 = -0.1;
    const MIST_EPSILON: f32 = 1.0e-6;

    #[test]
    fn deferred_overrides_returns_glass_and_mist_in_single_pass() {
        let mut recipe = FilmRecipe::default();
        let args = EmulsionOverrideArgs {
            glass_filter: Some(GlassFilterArg::Ortho580),
            mist_profile: Some(MistProfileArg::WarmHalo),
            mist_strength: Some(TEST_MIST_STRENGTH),
            ..EmulsionOverrideArgs::default()
        };
        let DeferredCliOverrides {
            glass_filter,
            optical_mist,
        } = apply_emulsion_overrides_deferred(&mut recipe, &args)
            .expect("valid deferred overrides");
        assert_eq!(glass_filter, Some(SpectralGlassFilter::Orthochromatic580));
        let (profile, strength) = optical_mist.expect("optical mist should resolve");
        assert_eq!(profile, OpticalMistProfile::WarmHalo);
        assert!((strength - TEST_MIST_STRENGTH).abs() < MIST_EPSILON);
    }

    #[test]
    fn optical_mist_defaults_and_rejects_invalid_strengths() {
        let default_strength = EmulsionOverrideArgs {
            mist_profile: Some(MistProfileArg::SoftMicro),
            ..EmulsionOverrideArgs::default()
        };
        let (profile, strength) = resolve_cli_optical_mist(&default_strength)
            .expect("default mist strength")
            .expect("profile should resolve with default strength");
        assert_eq!(profile, OpticalMistProfile::SoftMicro);
        assert!((strength - DEFAULT_MIST_STRENGTH).abs() < MIST_EPSILON);

        let strength_only = EmulsionOverrideArgs {
            mist_strength: Some(TEST_MIST_STRENGTH),
            ..EmulsionOverrideArgs::default()
        };
        let (profile_only, s_only) = resolve_cli_optical_mist(&strength_only)
            .expect("strength-only mist")
            .expect("strength-only defaults to ClassicMist");
        assert_eq!(profile_only, OpticalMistProfile::ClassicMist);
        assert!((s_only - TEST_MIST_STRENGTH).abs() < MIST_EPSILON);

        let full_two = EmulsionOverrideArgs {
            mist_profile: Some(MistProfileArg::AtmosphericBloom),
            mist_strength: Some(FULL_STOP_TWO_MIST_STRENGTH),
            ..EmulsionOverrideArgs::default()
        };
        let (profile_two, s_two) = resolve_cli_optical_mist(&full_two)
            .expect("commercial grade 2 mist strength must be accepted")
            .expect("grade 2 mist should resolve");
        assert_eq!(profile_two, OpticalMistProfile::AtmosphericBloom);
        assert!((s_two - FULL_STOP_TWO_MIST_STRENGTH).abs() < MIST_EPSILON);

        let mut sodium_recipe = FilmRecipe::default();
        let sodium_args = EmulsionOverrideArgs {
            glass_filter: Some(GlassFilterArg::SodiumNotch),
            ..EmulsionOverrideArgs::default()
        };
        apply_emulsion_overrides(&mut sodium_recipe, &sodium_args)
            .expect("sodium-notch CLI override");
        assert_eq!(
            sodium_recipe.spectral_glass_filter,
            SpectralGlassFilter::DidymiumSodiumNotch
        );

        let zero_strength = EmulsionOverrideArgs {
            mist_profile: Some(MistProfileArg::AtmosphericBloom),
            mist_strength: Some(0.0),
            ..EmulsionOverrideArgs::default()
        };
        assert_eq!(
            resolve_cli_optical_mist(&zero_strength).expect("zero strength"),
            None
        );

        for invalid in [
            OUT_OF_RANGE_MIST_STRENGTH,
            NEGATIVE_MIST_STRENGTH,
            f32::NAN,
            f32::INFINITY,
        ] {
            let mut recipe = FilmRecipe::default();
            let bad = EmulsionOverrideArgs {
                mist_strength: Some(invalid),
                ..EmulsionOverrideArgs::default()
            };
            assert!(apply_emulsion_overrides(&mut recipe, &bad).is_err());
            assert!(apply_emulsion_overrides_deferred(&mut recipe, &bad).is_err());
        }
    }
}

#[cfg(test)]
mod tests;
