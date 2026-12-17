use super::*;
use crate::{
    color_science::{
        bleach_bypass::BleachBypassMode, cross_processing::CrossProcessMode,
        infrared::InfraredMode, solarization::SolarizationMode, toning::DarkroomToner,
    },
    optics::{
        AnamorphicCoating, AnamorphicDesqueeze, ApertureBladeCount, FramingAspectRatio,
        FramingMaskOpacity,
    },
    presets::FilmFormatGauge,
};

#[test]
fn test_format_exposure_time_variants() {
    assert_eq!(format_exposure_time(0), "0s");
    assert_eq!(format_exposure_time(500), "500ns");
    assert_eq!(format_exposure_time(12_300), "12.3µs");
    assert_eq!(format_exposure_time(15_625), "1/64000s");
    assert_eq!(format_exposure_time(31_250), "1/32000s");
    assert_eq!(format_exposure_time(62_500), "1/16000s");
    assert_eq!(format_exposure_time(125_000), "1/8000s");
    assert_eq!(format_exposure_time(16_666_666), "1/60s");
    assert_eq!(format_exposure_time(8_000_000), "1/125s");
    assert_eq!(format_exposure_time(8_333_333), "1/120s");
    assert_eq!(format_exposure_time(500_000_000), "1/2s");
    assert_eq!(format_exposure_time(970_000_000), "1s");
    assert_eq!(format_exposure_time(1_000_000_000), "1s");
    assert_eq!(format_exposure_time(1_200_000_000), "1.2s");
    assert_eq!(format_exposure_time(2_000_000_000), "2s");
}

#[test]
fn test_parameter_summary_renders_human_readable_labels() {
    let recipe = FilmRecipe {
        name: "Gold Tone Scope".to_string(),
        tonemap_mode: TonemapMode::Aces,
        log_mode: SensorLogMode::FilmicLog2,
        flare_streak_tint: AnamorphicCoating::CookeBlue,
        aperture_blades: ApertureBladeCount::Six,
        desqueeze_ratio: AnamorphicDesqueeze::Desqueeze1_33x,
        framing_mask: FramingAspectRatio::Ratio2_39x1,
        framing_mask_mode: FramingMaskOpacity::Solid100,
        darkroom_toner: DarkroomToner::Selenium,
        cross_process_mode: CrossProcessMode::E6InC41,
        solarization_mode: SolarizationMode::Dramatic,
        bleach_bypass_mode: BleachBypassMode::Moderate50,
        infrared_mode: InfraredMode::AerochromeEir,
        ..FilmRecipe::default()
    };

    let summary = recipe.parameter_summary();
    assert!(summary.contains("Tonemap Mode: ACES Filmic"));
    assert!(summary.contains("Log Mode: Encode (Log)"));
    assert!(summary.contains("Cooke Cyan"));
    assert!(summary.contains("6 Blades (6 Rays)"));
    assert!(summary.contains("1.33× Squeeze"));
    assert!(summary.contains("2.39:1 (CinemaScope)"));
    assert!(summary.contains("100% Solid Matte"));
    assert!(summary.contains("Selenium (Ag₂Se)"));
    assert!(summary.contains("E-6 in C-41 (Slide in Negative)"));
    assert!(summary.contains("Dramatic Mackie Solarization"));
    assert!(summary.contains("Moderate 50% (Silver Matte)"));
    assert!(summary.contains("Infrared EIR (Crimson / Sapphire)"));
    assert!(summary.contains("Monitoring Aids & Input Pipeline"));
    assert!(summary.contains("Focus Peaking:"));

    // Verify no raw ugly integer modes leak
    assert!(!summary.contains("Mode: 0"));
    assert!(!summary.contains("Mode 0"));
}

#[test]
fn test_parameter_summary_formats_sub_hundredth_midpoint_pivot() {
    let recipe = FilmRecipe {
        curves_midpoint: 0.495,
        tonemap_mode: TonemapMode::Sigmoid,
        film_format_gauge: FilmFormatGauge::Medium6x7,
        capture_sharpening: 0.35,
        dir_coupler_strength: 0.40,
        negative_scan_inversion: true,
        horizon_roll_deg: -2.5,
        keystone_pitch: 0.15,
        keystone_yaw: -0.10,
        hsl_hue_red: 6.0,
        ..FilmRecipe::default()
    };
    let summary = recipe.parameter_summary();
    assert!(
        summary.contains("Midpoint Pivot: 0.495"),
        "expected Midpoint Pivot: 0.495 in summary, got:\n{summary}"
    );
    assert!(summary.contains("Tonemap Mode: Sigmoid"));
    assert!(summary.contains("Format: 6×7 Medium"));
    assert!(summary.contains("Capture Sharpening: 35%"));
    assert!(summary.contains("DIR Coupler: 40% | Negative Scan: On"));
    assert!(summary.contains("Horizon Roll: -2.5° | Keystone: [Pitch: +0.15, Yaw: -0.10]"));
    assert!(summary.contains("Hue Shift:  [R:+6.0°"));
}
