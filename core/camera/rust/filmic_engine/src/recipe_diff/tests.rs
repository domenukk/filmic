use super::*;

#[test]
fn test_identical_recipes_yield_zero_diff() {
    assert_eq!(TOTAL_RECIPE_PARAMETERS, 151);
    let rec = FilmRecipe::default();
    let diff = compute_recipe_diff(&rec, &rec);
    assert_eq!(diff.differences.len(), 0);
    assert_eq!(diff.unchanged_count, TOTAL_RECIPE_PARAMETERS);
    assert_eq!(
        diff.differences.len() + diff.unchanged_count,
        TOTAL_RECIPE_PARAMETERS
    );
    let pretty = diff.to_pretty_string();
    assert!(pretty.contains("Recipes are identical"));
}

#[test]
fn test_single_mutation_exact_count() {
    let rec_a = FilmRecipe::default();
    let rec_b = FilmRecipe {
        grain_amount: 0.50,
        ..FilmRecipe::default()
    };
    let diff = compute_recipe_diff(&rec_a, &rec_b);
    assert_eq!(diff.differences.len(), 1);
    assert_eq!(diff.unchanged_count, TOTAL_RECIPE_PARAMETERS - 1);
    assert_eq!(
        diff.differences.len() + diff.unchanged_count,
        TOTAL_RECIPE_PARAMETERS
    );
}

#[test]
fn test_different_recipes_detect_deltas() {
    let rec_a = FilmRecipe {
        name: "Recipe Alpha".to_string(),
        contrast: 1.0,
        temperature: 5500.0,
        smart_exposure: true,
        ..FilmRecipe::default()
    };

    let rec_b = FilmRecipe {
        name: "Recipe Beta".to_string(),
        contrast: 1.2,
        temperature: 6000.0,
        smart_exposure: false,
        ..FilmRecipe::default()
    };

    let diff = compute_recipe_diff(&rec_a, &rec_b);
    assert_eq!(diff.recipe_a_name, "Recipe Alpha");
    assert_eq!(diff.recipe_b_name, "Recipe Beta");
    assert_ne!(diff.differences.len(), 0);

    let names: Vec<_> = diff
        .differences
        .iter()
        .map(|d| d.parameter_name.as_str())
        .collect();
    assert!(names.contains(&"Name"));
    assert!(names.contains(&"Contrast (×)"));
    assert!(names.contains(&"Temperature (K)"));
    assert!(names.contains(&"Smart Exposure"));

    let pretty = diff.to_pretty_string();
    assert!(pretty.contains("Recipe Diff: \"Recipe Alpha\"  →  \"Recipe Beta\""));
    assert!(pretty.contains("[Tone & Contrast]"));
}

#[test]
fn test_percentage_parameter_deltas_formatting() {
    let rec_a = FilmRecipe {
        grain_amount: 0.03,
        halation_amount: 0.12,
        vignette_amount: 0.08,
        ..FilmRecipe::default()
    };
    let rec_b = FilmRecipe {
        grain_amount: 0.05,
        halation_amount: 0.15,
        vignette_amount: 0.00,
        ..FilmRecipe::default()
    };

    let diff = compute_recipe_diff(&rec_a, &rec_b);
    let pretty = diff.to_pretty_string();

    assert!(pretty.contains("Grain Amount (%)                     3% →       5%  (Δ +2%)"));
    assert!(pretty.contains("Halation Amount (%)                 12% →      15%  (Δ +3%)"));
    assert!(pretty.contains("Vignette Amount (%)                  8% →       0%  (Δ -8%)"));
}

#[test]
fn test_sub_hundredth_float_delta_formats_with_three_decimals() {
    let rec_a = FilmRecipe {
        name: "Chrome 64".to_string(),
        curves_midpoint: 0.495,
        ..FilmRecipe::default()
    };
    let rec_b = FilmRecipe {
        name: "Tungsten 800T".to_string(),
        curves_midpoint: 0.500,
        ..FilmRecipe::default()
    };

    let diff = compute_recipe_diff(&rec_a, &rec_b);
    let pretty = diff.to_pretty_string();

    assert!(
        pretty.contains("Curves Midpoint                   0.495 →    0.500  (Δ +0.005)"),
        "expected 3-decimal formatting for sub-hundredth midpoint delta, got:\n{pretty}"
    );
}

#[test]
fn test_wave_s79_all_19_new_fields_detected_exhaustively() {
    use crate::{
        color_science::{
            DirCouplerMode, NegativeScanConfig, OpticalMistProfile, SpectralCustomFilter,
            SpectralEmulsionMode, SpectralEnlargerConfig, SpectralGlassFilter,
        },
        recipe::{
            ChannelIsolationMode, ColorCurvesConfig, DehazeMode, GamutWarningSpace,
            GraduatedNdRecipe, HalationResponseMode, LocalContrastMode, LocalLaplacianConfig,
        },
    };

    const EXPECTED_S79_DIFFS: usize = 19;

    let base = FilmRecipe::default();
    let modified = FilmRecipe {
        optical_mist_profile: OpticalMistProfile::WarmHalo,
        optical_mist_strength: 0.45,
        optical_mist_scale: 1.5,
        optical_mist_warmth: 0.25,
        spectral_glass_filter: SpectralGlassFilter::DidymiumSodiumNotch,
        spectral_custom_filter: Some(SpectralCustomFilter::default()),
        negative_scan_config: Some(NegativeScanConfig::DEFAULT_C41_ORANGE_MASK),
        dir_coupler_mode: DirCouplerMode::FullDensityNeutralPreserving,
        spectral_emulsion_mode: SpectralEmulsionMode::AnalyticalPrintCascade,
        spectral_enlarger_config: Some(SpectralEnlargerConfig::default()),
        halation_bounces: 5,
        halation_energy_conserving: HalationResponseMode::EnergyConserving,
        color_curves: Some(ColorCurvesConfig {
            guided_oklab_chroma_smooth: 0.5,
            ..ColorCurvesConfig::default()
        }),
        gamut_warning_space: GamutWarningSpace::DisplayP3,
        channel_isolation_mode: ChannelIsolationMode::Luminance,
        dehaze_mode: DehazeMode::DarkChannelGuided,
        graduated_nd: Some(GraduatedNdRecipe {
            density_stops: 1.5,
            ..GraduatedNdRecipe::default()
        }),
        local_contrast_mode: LocalContrastMode::FastLocalLaplacian,
        local_laplacian_config: Some(LocalLaplacianConfig {
            detail_fine: 0.35,
            ..LocalLaplacianConfig::default()
        }),
        ..FilmRecipe::default()
    };

    let diff = compute_recipe_diff(&base, &modified);
    assert_eq!(diff.differences.len(), EXPECTED_S79_DIFFS);
    assert_eq!(
        diff.unchanged_count,
        TOTAL_RECIPE_PARAMETERS - EXPECTED_S79_DIFFS
    );
    assert_eq!(
        diff.differences.len() + diff.unchanged_count,
        TOTAL_RECIPE_PARAMETERS
    );

    let names: Vec<&str> = diff
        .differences
        .iter()
        .map(|d| d.parameter_name.as_str())
        .collect();
    for expected in [
        "Optical Mist Profile",
        "Optical Mist Strength (%)",
        "Optical Mist Scale (×)",
        "Optical Mist Warmth",
        "Spectral Glass Filter",
        "Spectral Custom Filter",
        "Negative Scan Calibration",
        "DIR Coupler Mode",
        "Spectral Emulsion Mode",
        "Spectral Enlarger Config",
        "Halation Bounces",
        "Halation Response Mode",
        "Color Curves",
        "Gamut Warning Space",
        "Channel Isolation",
        "Dehaze Mode",
        "Graduated ND Filter",
        "Local Contrast Mode",
        "Local Laplacian Config",
    ] {
        assert!(
            names.contains(&expected),
            "missing Wave S79 recipe_diff entry for {expected:?}; got {names:?}"
        );
    }
}
