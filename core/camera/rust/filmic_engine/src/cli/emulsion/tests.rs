use super::*;

#[test]
fn test_parse_emulsion_modes() {
    assert_eq!(
        parse_bleach_bypass_mode("full").as_ref(),
        Ok(&BleachBypassMode::Full100)
    );
    assert_eq!(
        parse_infrared_mode("aerochrome").as_ref(),
        Ok(&InfraredMode::AerochromeEir)
    );
    assert_eq!(
        parse_cross_process_mode("e6-in-c41").as_ref(),
        Ok(&CrossProcessMode::E6InC41)
    );
    assert_eq!(
        parse_cross_process_mode("luma-skin-pro").as_ref(),
        Ok(&CrossProcessMode::LumaSkinPro)
    );
    assert_eq!(
        parse_cross_process_mode("c1-luma").as_ref(),
        Ok(&CrossProcessMode::LumaSkinPro)
    );
    let invalid_xp =
        parse_cross_process_mode("invalid-mode").expect_err("must reject invalid mode");
    assert!(invalid_xp.contains("luma-skin-pro"), "got: {invalid_xp}");
    assert!(!invalid_xp.contains("c1-luma"), "got: {invalid_xp}");
    assert_eq!(
        parse_solarization_mode("dramatic").as_ref(),
        Ok(&SolarizationMode::Dramatic)
    );
    assert_eq!(
        parse_darkroom_toner("selenium").as_ref(),
        Ok(&DarkroomToner::Selenium)
    );
}

#[test]
fn test_apply_emulsion_overrides_valid() {
    let mut recipe = FilmRecipe::default();
    let args = EmulsionOverrideArgs {
        bleach_bypass: Some("moderate".to_string()),
        bleach_intensity: Some(0.65),
        infrared: Some("wood-effect".to_string()),
        infrared_intensity: Some(0.85),
        cross_process: Some("c41-in-e6".to_string()),
        solarization: Some("subtle".to_string()),
        solarization_intensity: Some(0.40),
        solarization_threshold: Some(0.60),
        toner: Some("sepia".to_string()),
        toner_intensity: Some(0.75),
        toner_balance: Some(-0.35),
        zone_gamma: Some(1.25),
        zone_toe: Some(0.15),
        zone_shoulder: Some(0.20),
        ..EmulsionOverrideArgs::default()
    };

    let result = apply_emulsion_overrides(&mut recipe, &args);
    assert!(result.is_ok());
    assert_eq!(recipe.bleach_bypass_mode, BleachBypassMode::Moderate50);
    assert!((recipe.bleach_bypass_intensity - 0.65).abs() < 1e-5);
    assert_eq!(recipe.infrared_mode, InfraredMode::WoodEffectBw);
    assert!((recipe.infrared_intensity - 0.85).abs() < 1e-5);
    assert_eq!(recipe.cross_process_mode, CrossProcessMode::C41InE6);
    assert_eq!(recipe.solarization_mode, SolarizationMode::Subtle);
    assert!((recipe.solarization_intensity - 0.40).abs() < 1e-5);
    assert!((recipe.solarization_threshold - 0.60).abs() < 1e-5);
    assert_eq!(recipe.darkroom_toner, DarkroomToner::Sepia);
    assert!((recipe.toner_intensity - 0.75).abs() < 1e-5);
    assert!((recipe.toner_balance - (-0.35)).abs() < 1e-5);
    assert!((recipe.hd_gamma - 1.25).abs() < 1e-5);
    assert!((recipe.hd_toe - 0.15).abs() < 1e-5);
    assert!((recipe.hd_shoulder - 0.20).abs() < 1e-5);
}

#[test]
fn test_apply_emulsion_overrides_out_of_bounds() {
    let mut recipe = FilmRecipe::default();
    let args_bad_toner = EmulsionOverrideArgs {
        toner_intensity: Some(1.5),
        ..EmulsionOverrideArgs::default()
    };
    assert!(apply_emulsion_overrides(&mut recipe, &args_bad_toner).is_err());

    let args_bad_solar_thresh = EmulsionOverrideArgs {
        solarization_threshold: Some(-0.1),
        ..EmulsionOverrideArgs::default()
    };
    assert!(apply_emulsion_overrides(&mut recipe, &args_bad_solar_thresh).is_err());

    let args_bad_toe = EmulsionOverrideArgs {
        zone_toe: Some(-1.5),
        ..EmulsionOverrideArgs::default()
    };
    assert!(apply_emulsion_overrides(&mut recipe, &args_bad_toe).is_err());

    let args_bad_shoulder = EmulsionOverrideArgs {
        zone_shoulder: Some(1.5),
        ..EmulsionOverrideArgs::default()
    };
    assert!(apply_emulsion_overrides(&mut recipe, &args_bad_shoulder).is_err());
}

#[test]
fn test_zone_toe_shoulder_negative_bounds() {
    let mut recipe = FilmRecipe::default();
    let args = EmulsionOverrideArgs {
        zone_toe: Some(-0.8),
        zone_shoulder: Some(-0.5),
        ..EmulsionOverrideArgs::default()
    };
    assert!(apply_emulsion_overrides(&mut recipe, &args).is_ok());
    assert!((recipe.hd_toe - (-0.8)).abs() < 1e-5);
    assert!((recipe.hd_shoulder - (-0.5)).abs() < 1e-5);
}

#[test]
fn test_raw_development_cli_overrides_and_bounds() {
    use crate::{
        cli::args::{LensCorrectionArg, TonemapModeArg},
        recipe::{LensCorrectionMode, TonemapMode},
    };

    let mut recipe = FilmRecipe {
        smart_awb: false,
        ..FilmRecipe::default()
    };
    let args = EmulsionOverrideArgs {
        highlights: Some(0.35),
        shadows: Some(-0.25),
        clarity: Some(0.42),
        sharpening: Some(0.60),
        capture_detail: Some(0.45),
        denoise_luma: Some(0.18),
        denoise_chroma: Some(0.32),
        vignette: Some(0.22),
        dehaze: Some(0.30),
        diffusion: Some(0.15),
        local_tone: Some(0.28),
        lens_correction: Some(LensCorrectionArg::Off),
        tonemap: Some(TonemapModeArg::Sigmoid),
        horizon: Some(-2.75),
        vertical_tilt: Some(0.18),
        horizontal_tilt: Some(-0.12),
        auto_wb: true,
        ..EmulsionOverrideArgs::default()
    };
    apply_emulsion_overrides(&mut recipe, &args).expect("RAW CLI overrides should apply");
    assert!(recipe.smart_awb);
    assert!((recipe.highlight_rolloff - 0.35).abs() < 1e-5);
    assert!((recipe.shadow_lift - (-0.25)).abs() < 1e-5);
    assert!((recipe.clarity - 0.42).abs() < 1e-5);
    assert!((recipe.sharpening - 0.60).abs() < 1e-5);
    assert!((recipe.capture_sharpening - 0.45).abs() < 1e-5);
    assert!((recipe.denoise_luma - 0.18).abs() < 1e-5);
    assert!((recipe.denoise_chroma - 0.32).abs() < 1e-5);
    assert!((recipe.vignette_amount - 0.22).abs() < 1e-5);
    assert!((recipe.dehaze_amount - 0.30).abs() < 1e-5);
    assert!((recipe.diffusion_amount - 0.15).abs() < 1e-5);
    assert!((recipe.local_tonemap_strength - 0.28).abs() < 1e-5);
    assert_eq!(recipe.lens_correction, LensCorrectionMode::Off);
    assert_eq!(recipe.tonemap_mode, TonemapMode::Sigmoid);
    assert!((recipe.horizon_roll_deg - (-2.75)).abs() < 1e-5);
    assert!((recipe.keystone_pitch - 0.18).abs() < 1e-5);
    assert!((recipe.keystone_yaw - (-0.12)).abs() < 1e-5);

    assert!(
        apply_emulsion_overrides(
            &mut recipe,
            &EmulsionOverrideArgs {
                shadows: Some(1.5),
                ..Default::default()
            }
        )
        .is_err()
    );
    assert!(
        apply_emulsion_overrides(
            &mut recipe,
            &EmulsionOverrideArgs {
                sharpening: Some(2.5),
                ..Default::default()
            }
        )
        .is_err()
    );
    assert!(
        apply_emulsion_overrides(
            &mut recipe,
            &EmulsionOverrideArgs {
                dehaze: Some(-1.5),
                ..Default::default()
            }
        )
        .is_err()
    );
}
