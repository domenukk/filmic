//! Integration tests for Chemical Emulsion Bleach Bypass, Infrared & False-Color Emulsion, and `PushConstants` Bitpacking.

use core::mem::size_of;

use filmic_engine::{
    color_science::{
        BleachBypassMode, InfraredMode, apply_bleach_bypass_cpu, apply_infrared_emulsion_cpu,
        bleach_bypass_grain_modifiers,
    },
    gpu_compute_kernels::{PushConstants, create_push_constants},
    recipe::FilmRecipe,
    recipe_diff::compute_recipe_diff,
};

const TOLERANCE: f32 = 1e-4;
const EXPECTED_FULL_BB_MONO_CORR: f32 = 0.90;

#[test]
fn test_bleach_bypass_mode_enum_and_cpu_transforms() {
    let modes = BleachBypassMode::all();
    assert_eq!(modes.len(), 4);

    for (idx, &mode) in modes.iter().enumerate() {
        let code = i32::try_from(idx).expect("fits in i32");
        assert_eq!(mode.code(), code);
        assert_eq!(BleachBypassMode::from_code(code), mode);
        assert_ne!(mode.label(), "");
        assert_ne!(mode.tag(), "");
    }

    assert_eq!(BleachBypassMode::from_code(-1), BleachBypassMode::None);
    assert_eq!(BleachBypassMode::from_code(99), BleachBypassMode::None);

    let neutral_gray = [0.18, 0.18, 0.18];

    // BleachBypassMode::None must be an exact identity transform
    let result_none = apply_bleach_bypass_cpu(neutral_gray, BleachBypassMode::None, 1.0);
    for ch in 0..3 {
        assert!(
            (result_none[ch] - neutral_gray[ch]).abs() < TOLERANCE,
            "BleachBypassMode::None must be identity"
        );
    }

    // Zero intensity must be an exact identity transform regardless of mode
    let result_zero_intensity =
        apply_bleach_bypass_cpu(neutral_gray, BleachBypassMode::Full100, 0.0);
    for ch in 0..3 {
        assert!(
            (result_zero_intensity[ch] - neutral_gray[ch]).abs() < TOLERANCE,
            "Intensity 0.0 must be identity"
        );
    }

    // Saturated colorful sample (e.g. vivid red) under bleach bypass must exhibit chrominance desaturation
    let vivid_red = [0.90, 0.10, 0.10];
    let bb_subtle = apply_bleach_bypass_cpu(vivid_red, BleachBypassMode::Subtle25, 1.0);
    let bb_full = apply_bleach_bypass_cpu(vivid_red, BleachBypassMode::Full100, 1.0);

    // Full bleach bypass should desaturate more than subtle
    let red_subtle_diff = bb_subtle[0] - bb_subtle[1];
    let red_full_diff = bb_full[0] - bb_full[1];
    assert!(
        red_full_diff < red_subtle_diff,
        "Full bleach bypass must desaturate chromatic difference more: subtle={red_subtle_diff}, full={red_full_diff}"
    );

    // Silver retention grain coupling modifiers
    let (mod_amount, mod_rough, mod_corr) =
        bleach_bypass_grain_modifiers(0.20, 0.50, 0.60, BleachBypassMode::Full100, 1.0);
    assert!(
        mod_amount > 0.20,
        "Silver retention must increase grain amount: {mod_amount}"
    );
    assert!(
        mod_rough > 0.50,
        "Silver retention must increase grain roughness: {mod_rough}"
    );
    assert!(
        mod_corr > 0.60 && (mod_corr - EXPECTED_FULL_BB_MONO_CORR).abs() < TOLERANCE,
        "Silver retention must increase grain color correlation toward 1.0 (monochrome silver, expected {EXPECTED_FULL_BB_MONO_CORR}): {mod_corr}"
    );

    // BleachBypassMode::None must leave grain parameters unchanged
    let (none_amount, none_rough, none_corr) =
        bleach_bypass_grain_modifiers(0.20, 0.50, 0.60, BleachBypassMode::None, 1.0);
    assert!((none_amount - 0.20).abs() < TOLERANCE);
    assert!((none_rough - 0.50).abs() < TOLERANCE);
    assert!((none_corr - 0.60).abs() < TOLERANCE);
}

#[test]
fn test_infrared_mode_enum_and_spectral_transforms() {
    let modes = InfraredMode::all();
    assert_eq!(modes.len(), 4);

    for (idx, &mode) in modes.iter().enumerate() {
        let code = i32::try_from(idx).expect("fits in i32");
        assert_eq!(mode.code(), code);
        assert_eq!(InfraredMode::from_code(code), mode);
        assert_ne!(mode.label(), "");
        assert_ne!(mode.tag(), "");
    }

    assert_eq!(InfraredMode::from_code(-1), InfraredMode::None);
    assert_eq!(InfraredMode::from_code(99), InfraredMode::None);

    let neutral_gray = [0.18, 0.18, 0.18];

    // InfraredMode::None must be an exact identity transform
    let result_none = apply_infrared_emulsion_cpu(neutral_gray, InfraredMode::None, 1.0);
    for ch in 0..3 {
        assert!(
            (result_none[ch] - neutral_gray[ch]).abs() < TOLERANCE,
            "InfraredMode::None must be identity"
        );
    }

    // Zero intensity must be an exact identity transform regardless of mode
    let result_zero_intensity =
        apply_infrared_emulsion_cpu(neutral_gray, InfraredMode::AerochromeEir, 0.0);
    for ch in 0..3 {
        assert!(
            (result_zero_intensity[ch] - neutral_gray[ch]).abs() < TOLERANCE,
            "Intensity 0.0 must be identity"
        );
    }

    // Green foliage sample (high chlorophyll reflectance)
    let foliage_sample = [0.15, 0.75, 0.10];

    // Aerochrome EIR: Chlorophyll foliage turns vivid crimson / magenta (red channel dominant)
    let eir_foliage = apply_infrared_emulsion_cpu(foliage_sample, InfraredMode::AerochromeEir, 1.0);
    assert!(
        eir_foliage[0] > eir_foliage[1] && eir_foliage[0] > eir_foliage[2],
        "Aerochrome EIR foliage must turn crimson (red dominant): {eir_foliage:?}"
    );

    // Blue sky sample (absorbs NIR, reflects blue/violet)
    let sky_sample = [0.15, 0.35, 0.85];
    let eir_sky = apply_infrared_emulsion_cpu(sky_sample, InfraredMode::AerochromeEir, 1.0);
    assert!(
        eir_sky[2] > eir_sky[0],
        "Aerochrome EIR blue sky must stay deep sapphire: {eir_sky:?}"
    );

    // Wood Effect B&W: Foliage reflectance turns brilliant white (monochromatic high value)
    let wood_foliage = apply_infrared_emulsion_cpu(foliage_sample, InfraredMode::WoodEffectBw, 1.0);
    assert!(
        (wood_foliage[0] - wood_foliage[1]).abs() < TOLERANCE
            && (wood_foliage[1] - wood_foliage[2]).abs() < TOLERANCE,
        "Wood Effect B&W must be purely monochromatic: {wood_foliage:?}"
    );
    assert!(
        wood_foliage[0] > 0.45,
        "Wood effect foliage must reflect high NIR luminosity: {wood_foliage:?}"
    );

    // SuperColor 590nm: Gold IR produces warm amber foliage
    let super_foliage =
        apply_infrared_emulsion_cpu(foliage_sample, InfraredMode::SuperColor590, 1.0);
    assert!(
        super_foliage[0] > super_foliage[2],
        "SuperColor 590nm foliage must exhibit warm amber cast: {super_foliage:?}"
    );
}

#[test]
fn test_push_constants_emulsion_and_sensor_flare_bitpacking() {
    let recipe = FilmRecipe {
        bleach_bypass_mode: BleachBypassMode::Moderate50,
        bleach_bypass_intensity: 0.85,
        infrared_mode: InfraredMode::AerochromeEir,
        infrared_intensity: 0.75,
        dpc_threshold: 0.25,
        gic_threshold: 0.15,
        flare_anamorphic_streak: 0.65,
        flare_ghost_intensity: 0.40,
        ..FilmRecipe::default()
    };

    let pc = create_push_constants(360, 480, &recipe, 0.0, false);

    assert_eq!(pc.bleach_bypass_mode(), 2);
    assert!((pc.bleach_bypass_intensity() - 0.85).abs() < 0.02);
    assert_eq!(pc.infrared_mode(), 1);
    assert!((pc.infrared_intensity() - 0.75).abs() < 0.02);

    assert!((pc.dpc_threshold() - 0.25).abs() < 0.02);
    assert!((pc.gic_threshold() - 0.15).abs() < 0.02);
    assert!((pc.flare_anamorphic_streak() - 0.65).abs() < 0.02);
    assert!((pc.flare_ghost_intensity() - 0.40).abs() < 0.02);

    // Test clamped bounds and edge values
    let packed = PushConstants::pack_emulsion_params(99, 3.5, 99, -1.0);
    let pc_clamped = PushConstants {
        packed_emulsion_params: packed,
        ..PushConstants::default()
    };
    assert_eq!(pc_clamped.bleach_bypass_mode(), 15);
    assert!((pc_clamped.bleach_bypass_intensity() - 1.0).abs() < 0.02);
    assert_eq!(pc_clamped.infrared_mode(), 15);
    assert!((pc_clamped.infrared_intensity() - 0.0).abs() < 0.02);

    // Size of PushConstants struct must strictly remain 128 bytes (32 u32 words)
    assert_eq!(size_of::<PushConstants>(), 128);
}

#[test]
fn test_recipe_bleach_bypass_and_infrared_diffing() {
    let base = FilmRecipe::default();
    let mut modified = base.clone();
    modified.bleach_bypass_mode = BleachBypassMode::Full100;
    modified.bleach_bypass_intensity = 0.90;
    modified.infrared_mode = InfraredMode::WoodEffectBw;
    modified.infrared_intensity = 1.00;

    let diff = compute_recipe_diff(&base, &modified);
    assert_eq!(diff.differences.len(), 4);

    let param_keys: Vec<&str> = diff
        .differences
        .iter()
        .map(|d| d.parameter_name.as_str())
        .collect();
    assert!(param_keys.contains(&"Bleach Bypass Mode"));
    assert!(param_keys.contains(&"Bleach Bypass Intensity (%)"));
    assert!(param_keys.contains(&"Infrared Mode"));
    assert!(param_keys.contains(&"Infrared Intensity (%)"));

    // Parameter summary formatting contains bleach bypass and infrared sections
    let summary = modified.parameter_summary();
    assert!(summary.contains("Bleach Bypass:"));
    assert!(summary.contains("Infrared Emulsion:"));
}
