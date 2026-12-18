//! Integration tests for Emulsion Cross-Processing, Sabattier Solarization, and `PushConstants` Bitpacking.

use filmic_engine::{
    color_science::{
        CrossProcessMode, SolarizationMode, apply_cross_process_cpu, apply_sabattier_rgb,
        apply_sabattier_scalar,
    },
    gpu_compute_kernels::{PushConstants, create_push_constants},
    recipe::FilmRecipe,
    recipe_diff::compute_recipe_diff,
};

const TOLERANCE: f32 = 1e-4;

#[test]
fn test_cross_process_mode_enum_and_cpu_transforms() {
    let modes = CrossProcessMode::all();
    assert_eq!(modes.len(), 6);

    for (idx, &mode) in modes.iter().enumerate() {
        let code = i32::try_from(idx).expect("fits in i32");
        assert_eq!(mode.code(), code);
        assert_eq!(CrossProcessMode::from_code(code), mode);
        assert_ne!(mode.label(), "");
        assert_ne!(mode.tag(), "");
    }

    assert_eq!(CrossProcessMode::from_code(-1), CrossProcessMode::None);
    assert_eq!(CrossProcessMode::from_code(99), CrossProcessMode::None);

    let neutral_gray = [0.18, 0.18, 0.18];

    // Mode::None must be an exact identity transform
    let result_none = apply_cross_process_cpu(neutral_gray, CrossProcessMode::None);
    for ch in 0..3 {
        assert!(
            (result_none[ch] - neutral_gray[ch]).abs() < TOLERANCE,
            "CrossProcessMode::None must be identity"
        );
    }

    // E6 in C41 (Reversal in Negative dev): high-contrast, green/yellow boost in highlights, green over red in shadows
    let bright_sample = [0.75, 0.75, 0.75];
    let e6_bright = apply_cross_process_cpu(bright_sample, CrossProcessMode::E6InC41);
    assert!(
        e6_bright[1] > e6_bright[2],
        "E6-in-C41 highlights must boost green over blue: {e6_bright:?}"
    );

    let shadow_sample = [0.08, 0.08, 0.08];
    let e6_shadow = apply_cross_process_cpu(shadow_sample, CrossProcessMode::E6InC41);
    assert!(
        e6_shadow[1] > e6_shadow[0],
        "E6-in-C41 shadows must push green over red: {e6_shadow:?}"
    );

    // C41 in E6 (Negative in Reversal dev): warm pastel tones, lowered contrast
    let c41_sample = apply_cross_process_cpu(neutral_gray, CrossProcessMode::C41InE6);
    assert!(
        c41_sample[0] >= c41_sample[2],
        "C41-in-E6 must maintain warm peach balance: {c41_sample:?}"
    );

    // Color Chrome: sub-surface Beer-Lambert dye density on high-saturation colors
    let saturated_red = [0.95, 0.15, 0.10];
    let chrome_red = apply_cross_process_cpu(saturated_red, CrossProcessMode::ColorChrome);
    assert!(
        chrome_red[0] < saturated_red[0],
        "Color Chrome must increase dye density (lower value) on saturated highlights: {chrome_red:?}"
    );

    // Color Chrome FX Blue: sky/water polarization depth on saturated blue
    let sky_blue = [0.15, 0.45, 0.90];
    let chrome_blue = apply_cross_process_cpu(sky_blue, CrossProcessMode::ColorChromeBlue);
    assert!(
        chrome_blue[2] < sky_blue[2],
        "Color Chrome FX Blue must deepen saturated blue highlights: {chrome_blue:?}"
    );

    // LumaSkinPro: skin uniformity tone mapping + brand-free canonical label/tag
    assert_eq!(
        CrossProcessMode::LumaSkinPro.label(),
        "Portrait Luma & Skin Uniformity"
    );
    assert_eq!(CrossProcessMode::LumaSkinPro.tag(), "LUMA-PRO");
    let skin_tone = [0.82, 0.60, 0.45];
    let luma_skin = apply_cross_process_cpu(skin_tone, CrossProcessMode::LumaSkinPro);
    assert!(
        luma_skin[0] > luma_skin[1] && luma_skin[1] > luma_skin[2],
        "LumaSkinPro must preserve canonical skin RGB ordering: {luma_skin:?}"
    );

    // LumaSkinPro C1 continuity: zero hard jumps across r==g and g==b boundaries (< 1.5 LSB).
    let rg_a = apply_cross_process_cpu([0.699, 0.700, 0.200], CrossProcessMode::LumaSkinPro);
    let rg_b = apply_cross_process_cpu([0.701, 0.700, 0.200], CrossProcessMode::LumaSkinPro);
    for ch in 0..3 {
        assert!(
            (rg_a[ch] - rg_b[ch]).abs() * 255.0 < 1.5,
            "LumaSkinPro r==g boundary jumped on ch {ch}: {rg_a:?} vs {rg_b:?}"
        );
    }
    let gb_a = apply_cross_process_cpu([0.750, 0.300, 0.301], CrossProcessMode::LumaSkinPro);
    let gb_b = apply_cross_process_cpu([0.750, 0.300, 0.299], CrossProcessMode::LumaSkinPro);
    for ch in 0..3 {
        assert!(
            (gb_a[ch] - gb_b[ch]).abs() * 255.0 < 1.5,
            "LumaSkinPro g==b boundary jumped on ch {ch}: {gb_a:?} vs {gb_b:?}"
        );
    }

    // LumaSkinPro preserves near-black/near-white gradation (no hard clip at 0.037 / 0.963).
    let b1 = apply_cross_process_cpu([0.02, 0.02, 0.02], CrossProcessMode::LumaSkinPro)[0];
    let b2 = apply_cross_process_cpu([0.03, 0.03, 0.03], CrossProcessMode::LumaSkinPro)[0];
    let w1 = apply_cross_process_cpu([0.97, 0.97, 0.97], CrossProcessMode::LumaSkinPro)[0];
    let w2 = apply_cross_process_cpu([0.99, 0.99, 0.99], CrossProcessMode::LumaSkinPro)[0];
    assert!(0.0 < b1 && b1 < b2 && w1 < w2 && w2 < 1.0);

    // LumaSkinPro must not pull vivid warm non-skin colors toward peach/salmon.
    let red_car = [0.85, 0.12, 0.08];
    let red_out = apply_cross_process_cpu(red_car, CrossProcessMode::LumaSkinPro);
    let orig_gr = red_car[1] / red_car[0];
    let out_gr = red_out[1] / red_out[0];
    assert!(
        (out_gr - orig_gr).abs() < 1e-3,
        "LumaSkinPro shifted vivid red green-to-red ratio from {orig_gr} to {out_gr}"
    );
}

#[test]
fn test_sabattier_solarization_scalar_and_rgb() {
    let modes = SolarizationMode::all();
    assert_eq!(modes.len(), 3);

    for (idx, &mode) in modes.iter().enumerate() {
        let code = i32::try_from(idx).expect("fits in i32");
        assert_eq!(mode.code(), code);
        assert_eq!(SolarizationMode::from_code(code), mode);
        assert_ne!(mode.label(), "");
        assert_ne!(mode.tag(), "");
    }

    assert_eq!(SolarizationMode::from_code(-1), SolarizationMode::None);
    assert_eq!(SolarizationMode::from_code(99), SolarizationMode::None);

    // Intensity 0.0 must be an exact identity transform
    let test_lumas = [0.0, 0.1, 0.25, 0.5, 0.75, 1.0];
    for &luma in &test_lumas {
        let res = apply_sabattier_scalar(luma, 0.0, 0.5);
        assert!(
            (res - luma).abs() < TOLERANCE,
            "Intensity 0.0 must be identity"
        );
    }

    // Below threshold, scalar must equal input luma
    let below = apply_sabattier_scalar(0.3, 1.0, 0.5);
    assert!(
        (below - 0.3).abs() < TOLERANCE,
        "Luma below threshold must not invert"
    );

    // Above threshold, scalar inverts non-linearly (parabolic tone inversion)
    let above = apply_sabattier_scalar(0.98, 1.0, 0.5);
    assert!(
        above < 0.98,
        "Luma near 1.0 with intensity 1.0 must invert down toward threshold: {above}"
    );

    // RGB Sabattier preserves shadow values while inverting highlight channels
    let test_rgb = [0.2, 0.98, 0.99];
    let sol_rgb = apply_sabattier_rgb(test_rgb, SolarizationMode::Subtle, 0.50, 1.0);
    assert!(
        (sol_rgb[0] - test_rgb[0]).abs() < TOLERANCE,
        "Shadow channel below threshold must remain untouched"
    );
    assert!(
        sol_rgb[1] < test_rgb[1] && sol_rgb[2] < test_rgb[2],
        "Highlight channels above threshold must invert"
    );
}

#[test]
fn test_push_constants_solarization_params_bitpacking() {
    let recipe = FilmRecipe {
        cross_process_mode: CrossProcessMode::C41InE6,
        solarization_mode: SolarizationMode::Subtle,
        solarization_intensity: 0.72,
        solarization_threshold: 0.45,
        spectral_dispersion_amount: 0.35,
        ..FilmRecipe::default()
    };

    let pc = create_push_constants(360, 480, &recipe, 0.0, false);

    assert_eq!(pc.cross_process_mode(), 2);
    assert_eq!(pc.solarization_mode(), 1);
    assert!((pc.solarization_intensity() - 0.72).abs() < 0.01);
    assert!((pc.solarization_threshold() - 0.45).abs() < 0.01);
    assert!((pc.spectral_dispersion_amount() - 0.35).abs() < 0.01);

    // Test clamped bounds
    let packed = PushConstants::pack_solarization_params(99, 99, 1.5, -0.5, 2.0);
    let pc_clamped = PushConstants {
        packed_solarization_params: packed,
        ..PushConstants::default()
    };
    assert_eq!(pc_clamped.cross_process_mode(), 15);
    assert_eq!(pc_clamped.solarization_mode(), 15);
    assert!((pc_clamped.solarization_intensity() - 1.0).abs() < 0.01);
    assert!((pc_clamped.solarization_threshold() - 0.0).abs() < 0.01);
    assert!((pc_clamped.spectral_dispersion_amount() - 1.0).abs() < 0.01);
}

#[test]
fn test_recipe_cross_processing_and_solarization_diffing() {
    let base = FilmRecipe::default();
    let mut modified = base.clone();
    modified.cross_process_mode = CrossProcessMode::E6InC41;
    modified.solarization_mode = SolarizationMode::Dramatic;
    modified.solarization_intensity = 0.85;
    modified.solarization_threshold = 0.40;

    let diff = compute_recipe_diff(&base, &modified);
    assert_eq!(diff.differences.len(), 4);

    let param_keys: Vec<&str> = diff
        .differences
        .iter()
        .map(|d| d.parameter_name.as_str())
        .collect();
    assert!(param_keys.contains(&"Cross Process Mode"));
    assert!(param_keys.contains(&"Solarization Mode"));
    assert!(param_keys.contains(&"Solarization Intensity (%)"));
    assert!(param_keys.contains(&"Solarization Threshold"));
}

#[test]
fn test_bidirectional_clarity_and_colorful_impulse_denoise() {
    use filmic_engine::cpu_reference::apply_spatial_clarity_halation_cas_cpu;

    // 5x5 gray patch (0.40) with a bright center pixel (0.70) for bidirectional clarity test
    let mut clarity_plane = vec![[0.40_f32, 0.40, 0.40]; 25];
    clarity_plane[12] = [0.70, 0.70, 0.70];

    let neutral_recipe = FilmRecipe {
        clarity: 0.0,
        ..FilmRecipe::default()
    };
    let pos_clarity_recipe = FilmRecipe {
        clarity: 0.65,
        ..FilmRecipe::default()
    };
    let neg_clarity_recipe = FilmRecipe {
        clarity: -0.65,
        ..FilmRecipe::default()
    };

    let neutral_out =
        apply_spatial_clarity_halation_cas_cpu(clarity_plane.clone(), 5, 5, &neutral_recipe);
    let pos_out =
        apply_spatial_clarity_halation_cas_cpu(clarity_plane.clone(), 5, 5, &pos_clarity_recipe);
    let neg_out = apply_spatial_clarity_halation_cas_cpu(clarity_plane, 5, 5, &neg_clarity_recipe);

    assert!((neutral_out[12][0] - 0.70).abs() < TOLERANCE);
    assert!(
        pos_out[12][0] > neutral_out[12][0],
        "Positive clarity must boost local contrast peak: {} vs {}",
        pos_out[12][0],
        neutral_out[12][0]
    );
    assert!(
        neg_out[12][0] < neutral_out[12][0],
        "Negative clarity must soften local contrast peak: {} vs {}",
        neg_out[12][0],
        neutral_out[12][0]
    );

    // 5x5 neutral gray patch (0.25) with an isolated colorful neon red-blue pixel spike at center (index 12)
    let mut noisy_plane = vec![[0.25_f32, 0.25, 0.25]; 25];
    noisy_plane[12] = [0.98, 0.02, 0.92];

    let denoise_recipe = FilmRecipe {
        denoise_chroma: 0.80,
        denoise_luma: 0.50,
        ..FilmRecipe::default()
    };
    let cleaned = apply_spatial_clarity_halation_cas_cpu(noisy_plane, 5, 5, &denoise_recipe);
    let cleaned_center = cleaned[12];
    let residual_chroma = (cleaned_center[0] - cleaned_center[1])
        .abs()
        .max((cleaned_center[2] - cleaned_center[1]).abs());
    assert!(
        residual_chroma < 0.01,
        "Chroma denoise must eliminate isolated colorful pixel noise: {cleaned_center:?}"
    );
    assert!(
        (cleaned_center[0] - 0.25).abs() < 0.02,
        "Impulse-clamped chroma+luma denoise must restore background luma: {cleaned_center:?}"
    );
}
