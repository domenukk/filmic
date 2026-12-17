use super::*;

/// Asserts two recipes are identical (including exact f32 bit patterns).
///
/// Exact equality is correct here because tests compare values that roundtrip
/// through JSON serialization without any floating-point arithmetic.
fn assert_recipes_equal(a: &FilmRecipe, b: &FilmRecipe) {
    assert_eq!(a, b, "recipes are not equal");
}

#[test]
fn test_recipe_default_json_roundtrip() {
    let original = FilmRecipe::default();
    let json = original.to_json().expect("serialization must succeed");
    let restored = FilmRecipe::from_json(&json).expect("deserialization must succeed");
    assert_recipes_equal(&original, &restored);
}

fn populate_custom_recipe_curves_and_hsl(recipe: &mut FilmRecipe) {
    recipe.curves_toe_r = 0.1;
    recipe.curves_toe_g = 0.15;
    recipe.curves_toe_b = 0.2;
    recipe.curves_shoulder_r = -0.1;
    recipe.curves_shoulder_g = -0.05;
    recipe.curves_shoulder_b = 0.0;
    recipe.hsl_sat_reds = 0.2;
    recipe.hsl_sat_oranges = 0.1;
    recipe.hsl_sat_yellows = -0.1;
    recipe.hsl_sat_greens = -0.2;
    recipe.hsl_sat_cyans = 0.0;
    recipe.hsl_sat_blues = 0.15;
    recipe.hsl_sat_purples = -0.05;
    recipe.hsl_sat_magentas = 0.1;
    recipe.hsl_lum_reds = 0.05;
    recipe.hsl_lum_oranges = 0.1;
    recipe.hsl_lum_yellows = 0.0;
    recipe.hsl_lum_greens = -0.1;
    recipe.hsl_lum_cyans = 0.05;
    recipe.hsl_lum_blues = -0.05;
    recipe.hsl_lum_purples = 0.0;
    recipe.hsl_lum_magentas = 0.05;
    recipe.split_shadow_hue = 220.0;
    recipe.split_shadow_saturation = 0.3;
    recipe.split_highlight_hue = 40.0;
    recipe.split_highlight_saturation = 0.2;
    recipe.split_balance = 0.6;
    recipe.time = 1.5;
    recipe.log_mode = SensorLogMode::FilmicLog2;
    recipe.tonemap_mode = TonemapMode::Reinhard;
    recipe.black_level = 0.05;
    recipe.is_raw = RecipeInputDomain::Rgb;
    recipe.color_space = OutputColorSpace::DisplayP3;
    recipe.dpc_threshold = 0.2;
    recipe.gic_threshold = 0.15;
    recipe.lens_shading_r = 0.1;
    recipe.lens_shading_g = 0.05;
    recipe.lens_shading_b = 0.12;
    recipe.local_tonemap_strength = 0.3;
    recipe.mono_contrast_filter = MonoContrastFilter::Red;
    recipe.flare_anamorphic_streak = 0.45;
    recipe.flare_streak_tint = AnamorphicCoating::VintageAmber;
    recipe.flare_ghost_intensity = 0.35;
    recipe.spectral_dispersion_amount = 0.25;
    recipe.aperture_blades = ApertureBladeCount::Six;
    recipe.lens_distortion_k2 = -0.02;
    recipe.desqueeze_ratio = AnamorphicDesqueeze::Desqueeze1_33x;
    recipe.framing_mask = FramingAspectRatio::Ratio2_35x1;
    recipe.framing_mask_mode = FramingMaskOpacity::Matte75;
    recipe.darkroom_toner = DarkroomToner::Selenium;
    recipe.toner_intensity = 0.8;
    recipe.toner_balance = -0.2;
    recipe.hd_gamma = 1.15;
    recipe.hd_toe = 0.1;
    recipe.hd_shoulder = -0.05;
    recipe.cross_process_mode = CrossProcessMode::E6InC41;
    recipe.solarization_mode = SolarizationMode::Dramatic;
    recipe.solarization_intensity = 0.75;
    recipe.solarization_threshold = 0.40;
    recipe.bleach_bypass_mode = BleachBypassMode::Moderate50;
    recipe.bleach_bypass_intensity = 0.50;
    recipe.infrared_mode = InfraredMode::AerochromeEir;
    recipe.infrared_intensity = 0.80;
    recipe.default_exposure_ev = 0.0;
    recipe.awb_shift_kelvin = 250.0;
    recipe.awb_shift_tint = -4.0;
}

fn create_custom_test_recipe() -> FilmRecipe {
    let mut recipe = FilmRecipe {
        smart_awb: false,
        temperature: 6500.0,
        tint: -15.0,
        smart_exposure: false,
        shadow_lift: 0.25,
        highlight_rolloff: 0.3,
        saturation: 0.8,
        contrast: 1.2,
        clarity: 0.5,
        sharpening: 0.7,
        denoise_chroma: 0.3,
        denoise_luma: 0.4,
        face_priority_weight: 0.5,
        vignette_amount: 0.6,
        hdr_intensity: 0.2,
        curves_midpoint: 0.45,
        light_leak_intensity: 0.15,
        halation_amount: 0.1,
        grain_amount: 0.35,
        grain_roughness: 0.8,
        grain_color_correlation: 0.6,
        chromatic_aberration_amount: 0.02,
        lens_distortion_amount: 0.05,
        iso: 800,
        exposure_time_ns: 33_333_333,
        exposure_compensation: 1.5,
        film_stock: Some(FilmStockId::SundayMorning),
        color_matrix: vec![
            1.2, -0.1, 0.0, 0.0, -0.05, 1.1, -0.05, 0.0, 0.0, -0.1, 1.15, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
        name: "Warm Sunset".to_string(),
        author: "Test Author".to_string(),
        description: "A warm sunset look".to_string(),
        peaking_sensitivity: 0.5,
        peaking_color: FocusPeakingColor::Blue,
        overlays: MonitoringOverlays {
            zebra_stripes_enabled: true,
            false_color_enabled: true,
            waveform_enabled: true,
        },
        ..FilmRecipe::default()
    };
    populate_custom_recipe_curves_and_hsl(&mut recipe);
    recipe
}

#[test]
fn test_recipe_custom_json_roundtrip() {
    let original = create_custom_test_recipe();
    let json = original.to_json().expect("serialization must succeed");
    let restored = FilmRecipe::from_json(&json).expect("deserialization must succeed");
    assert_recipes_equal(&original, &restored);
    assert!(
        restored
            .parameter_summary()
            .contains("Mono Filter: Red (#25)")
    );
    assert!(restored.parameter_summary().contains("Flare Streak: 45%"));
    assert!(
        restored
            .parameter_summary()
            .contains("Bleach Bypass: Moderate 50% (Silver Matte) (50%)")
    );
    assert!(
        restored
            .parameter_summary()
            .contains("Infrared Emulsion: Infrared EIR (Crimson / Sapphire) (80%)")
    );
}

#[test]
fn test_mono_contrast_filter_variants_and_legacy_json_compatibility() {
    for (idx, &filter) in MonoContrastFilter::all().iter().enumerate() {
        let code = i32::try_from(idx).expect("index fits in i32");
        assert_eq!(filter.code(), code);
        assert_eq!(MonoContrastFilter::from_code(code), filter);
        assert_ne!(filter.label(), "");
        let weights = filter.luma_weights();
        assert!((weights[0] + weights[1] + weights[2] - 1.0).abs() <= 1e-4);
    }
    assert_eq!(MonoContrastFilter::from_code(-1), MonoContrastFilter::None);
    assert_eq!(MonoContrastFilter::from_code(99), MonoContrastFilter::None);

    // Verify legacy `.filmic` JSON without `mono_contrast_filter` deserializes to `None`.
    let mut val: serde_json::Value =
        serde_json::to_value(FilmRecipe::default()).expect("to_value must succeed");
    val.as_object_mut()
        .expect("recipe JSON is an object")
        .remove("mono_contrast_filter");
    let legacy_json = serde_json::to_string(&val).expect("to_string must succeed");
    let restored =
        FilmRecipe::from_json(&legacy_json).expect("legacy JSON without field must parse");
    assert_eq!(restored.mono_contrast_filter, MonoContrastFilter::None);
}

#[test]
fn test_recipe_file_roundtrip() {
    let original = FilmRecipe {
        name: "File Roundtrip Test".to_string(),
        temperature: 7200.0,
        grain_amount: 0.42,
        log_mode: SensorLogMode::AcesCct,
        mono_contrast_filter: MonoContrastFilter::Orange,
        ..Default::default()
    };

    assert_eq!(original.filmic_filename(), "file-roundtrip-test.filmic");
    assert_eq!(
        FilmRecipe::ensure_filmic_extension("my_look"),
        "my_look.filmic"
    );
    assert_eq!(
        FilmRecipe::ensure_filmic_extension("my_look.json"),
        "my_look.filmic"
    );
    assert_eq!(
        FilmRecipe::ensure_filmic_extension("my_look.filmic"),
        "my_look.filmic"
    );

    let dir = std::env::temp_dir();
    let path = dir.join("filmic_recipe_test.filmic");
    let path_str = path.to_str().expect("temp path must be valid UTF-8");

    original
        .save_to_file(path_str)
        .expect("save_to_file must succeed");
    let restored = FilmRecipe::load_from_file(path_str).expect("load_from_file must succeed");
    assert_recipes_equal(&original, &restored);

    // Clean up
    std::fs::remove_file(&path).expect("cleanup must succeed");
}

#[test]
fn test_recipe_from_invalid_json() {
    let garbage = "this is not valid json {{{";
    let result = FilmRecipe::from_json(garbage);
    assert!(result.is_err(), "from_json must fail on invalid input");
}

#[test]
fn test_extract_film_sim_and_apply_preserving_raw_develop() {
    let raw_edited = create_custom_test_recipe();
    let sim = raw_edited.extract_film_sim();
    let neutral = FilmRecipe::default();

    // Film Sim WB recipe and clamped default EV offset are preserved:
    assert_eq!(sim.smart_awb, raw_edited.smart_awb);
    assert!((sim.temperature - raw_edited.temperature).abs() < f32::EPSILON);
    assert!((sim.tint - raw_edited.tint).abs() < f32::EPSILON);
    assert!((sim.awb_shift_kelvin - raw_edited.awb_shift_kelvin).abs() < f32::EPSILON);
    assert!((sim.awb_shift_tint - raw_edited.awb_shift_tint).abs() < f32::EPSILON);
    assert!((sim.default_exposure_ev - raw_edited.exposure_compensation).abs() < f32::EPSILON);
    assert!((sim.exposure_compensation - raw_edited.exposure_compensation).abs() < f32::EPSILON);

    // Per-shot RAW / sensor / geometry / overlay parameters are reset to canonical neutral defaults:
    assert_eq!(sim.smart_exposure, neutral.smart_exposure);
    assert!((sim.shadow_lift - neutral.shadow_lift).abs() < f32::EPSILON);
    assert!((sim.highlight_rolloff - neutral.highlight_rolloff).abs() < f32::EPSILON);
    assert!((sim.black_level - neutral.black_level).abs() < f32::EPSILON);
    assert!((sim.local_tonemap_strength - neutral.local_tonemap_strength).abs() < f32::EPSILON);
    assert!(!sim.overlays.zebra_stripes_enabled);
    assert!(!sim.overlays.false_color_enabled);
    assert!(!sim.overlays.waveform_enabled);

    // Creative Layer 2/3 Film Sim look & noise reduction parameters are preserved:
    assert_eq!(sim.film_stock, raw_edited.film_stock);
    assert!((sim.contrast - raw_edited.contrast).abs() < f32::EPSILON);
    assert!((sim.saturation - raw_edited.saturation).abs() < f32::EPSILON);
    assert!((sim.grain_amount - raw_edited.grain_amount).abs() < f32::EPSILON);
    assert!((sim.denoise_luma - raw_edited.denoise_luma).abs() < f32::EPSILON);
    assert!((sim.denoise_chroma - raw_edited.denoise_chroma).abs() < f32::EPSILON);
    assert!((sim.halation_amount - raw_edited.halation_amount).abs() < f32::EPSILON);
    assert_eq!(sim.darkroom_toner, raw_edited.darkroom_toner);
    assert_eq!(sim.bleach_bypass_mode, raw_edited.bleach_bypass_mode);

    // Non-finite and out-of-range NR values sanitize cleanly into [0.0, 1.0]:
    let extreme_nr = FilmRecipe {
        denoise_luma: f32::NAN,
        denoise_chroma: 1.75,
        ..sim.clone()
    }
    .extract_film_sim();
    assert_eq!(extreme_nr.denoise_luma.to_bits(), 0.0_f32.to_bits());
    assert!((extreme_nr.denoise_chroma - 1.0).abs() < f32::EPSILON);

    // Applying a new Film Sim onto a RAW-developed photo adopts the Film Sim's NR while
    // preserving per-shot exposure/WB/recovery:
    let clean_sim = FilmRecipe {
        denoise_luma: 0.08,
        denoise_chroma: 0.24,
        ..sim.clone()
    };
    let applied = clean_sim.apply_film_sim_preserving_raw_develop(&raw_edited);
    assert!(
        (applied.exposure_compensation - raw_edited.exposure_compensation).abs() < f32::EPSILON
    );
    assert!((applied.temperature - raw_edited.temperature).abs() < f32::EPSILON);
    assert!((applied.shadow_lift - raw_edited.shadow_lift).abs() < f32::EPSILON);
    assert!((applied.highlight_rolloff - raw_edited.highlight_rolloff).abs() < f32::EPSILON);
    assert!((applied.denoise_luma - clean_sim.denoise_luma).abs() < f32::EPSILON);
    assert!((applied.denoise_chroma - clean_sim.denoise_chroma).abs() < f32::EPSILON);
    assert!((applied.contrast - sim.contrast).abs() < f32::EPSILON);
    assert!((applied.grain_amount - sim.grain_amount).abs() < f32::EPSILON);
    assert!((applied.default_exposure_ev - sim.default_exposure_ev).abs() < f32::EPSILON);
    assert!((applied.awb_shift_kelvin - sim.awb_shift_kelvin).abs() < f32::EPSILON);
    assert!((applied.awb_shift_tint - sim.awb_shift_tint).abs() < f32::EPSILON);

    // Explicitly disabling NR (0.0, 0.0) in a custom Film Sim clears NR on apply:
    let zero_nr_sim = FilmRecipe {
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        ..sim
    };
    let applied_zero_nr = zero_nr_sim.apply_film_sim_preserving_raw_develop(&raw_edited);
    assert_eq!(applied_zero_nr.denoise_luma.to_bits(), 0.0_f32.to_bits());
    assert_eq!(applied_zero_nr.denoise_chroma.to_bits(), 0.0_f32.to_bits());
}

#[test]
fn monitoring_overlays_roundtrip_flat_top_level_filmic_json() {
    let mut flat_doc = serde_json::to_value(FilmRecipe::default()).expect("default recipe JSON");
    let obj = flat_doc.as_object_mut().expect("recipe JSON object");
    assert!(
        !obj.contains_key("overlays"),
        "#[serde(flatten)] must never emit a nested `overlays` object"
    );
    obj.insert(
        "zebra_stripes_enabled".to_string(),
        serde_json::Value::Bool(true),
    );
    obj.insert(
        "false_color_enabled".to_string(),
        serde_json::Value::Bool(true),
    );
    obj.insert(
        "waveform_enabled".to_string(),
        serde_json::Value::Bool(true),
    );

    let flat_json = serde_json::to_string_pretty(&flat_doc).expect("serialize flat JSON");
    let decoded = FilmRecipe::from_json(&flat_json).expect("deserialize flat .filmic JSON");
    assert_eq!(
        decoded.overlays,
        MonitoringOverlays {
            zebra_stripes_enabled: true,
            false_color_enabled: true,
            waveform_enabled: true,
        }
    );
    assert!(decoded.overlays.any_enabled());

    let reserialized_str = decoded.to_json().expect("reserialize .filmic document");
    let reserialized_val: serde_json::Value =
        serde_json::from_str(&reserialized_str).expect("parse reserialized JSON");
    let reserialized_obj = reserialized_val
        .as_object()
        .expect("reserialized .filmic document must be a JSON object");
    assert!(!reserialized_obj.contains_key("overlays"));
    assert_eq!(
        reserialized_obj.get("zebra_stripes_enabled"),
        Some(&serde_json::Value::Bool(true))
    );
    assert_eq!(
        reserialized_obj.get("false_color_enabled"),
        Some(&serde_json::Value::Bool(true))
    );
    assert_eq!(
        reserialized_obj.get("waveform_enabled"),
        Some(&serde_json::Value::Bool(true))
    );

    // Omitting overlay keys from legacy `.filmic` JSON defaults cleanly to `MonitoringOverlays::NONE`.
    let mut legacy_obj = reserialized_obj.clone();
    legacy_obj.remove("zebra_stripes_enabled");
    legacy_obj.remove("false_color_enabled");
    legacy_obj.remove("waveform_enabled");
    let legacy_json =
        serde_json::to_string(&serde_json::Value::Object(legacy_obj)).expect("serialize legacy");
    let legacy_decoded = FilmRecipe::from_json(&legacy_json).expect("deserialize legacy JSON");
    assert_eq!(legacy_decoded.overlays, MonitoringOverlays::NONE);
    assert!(!legacy_decoded.overlays.any_enabled());
}

#[test]
fn test_recipe_explanation_serde_alias_and_summary_formatting() {
    let default_recipe = FilmRecipe::default();
    assert_eq!(default_recipe.explanation(), "");
    assert!(!default_recipe.parameter_summary().contains("Explanation:"));

    let mut custom = create_custom_test_recipe();
    custom.description = "  Warm golden-hour portrait recipe  ".to_string();
    assert_eq!(custom.explanation(), "Warm golden-hour portrait recipe");
    assert_eq!(
        custom.extract_film_sim().explanation(),
        "Warm golden-hour portrait recipe"
    );
    assert!(
        custom
            .parameter_summary()
            .contains("Explanation: Warm golden-hour portrait recipe\n")
    );

    let mut canonical = create_custom_test_recipe();
    canonical.description = "Sunset dye-cloud notes".to_string();
    let compact_json = serde_json::to_string(&canonical).expect("serialize recipe");
    assert!(compact_json.contains("\"description\":\"Sunset dye-cloud notes\""));
    let aliased_json = compact_json.replacen("\"description\":", "\"explanation\":", 1);
    let from_alias =
        FilmRecipe::from_json(&aliased_json).expect("deserialize explanation alias field");
    assert_recipes_equal(&canonical, &from_alias);
    assert_eq!(from_alias.explanation(), "Sunset dye-cloud notes");

    let omitted_desc_json =
        compact_json.replacen("\"description\":\"Sunset dye-cloud notes\",", "", 1);
    let from_omitted =
        FilmRecipe::from_json(&omitted_desc_json).expect("deserialize recipe without description");
    assert_eq!(from_omitted.description, "");
    assert_eq!(from_omitted.explanation(), "");
}

#[test]
fn ensure_filmic_extension_handles_bare_filmic_stem_and_sanitize_clamps_is_raw() {
    assert_eq!(
        FilmRecipe::ensure_filmic_extension("filmic"),
        "filmic.filmic"
    );
    assert_eq!(
        FilmRecipe::ensure_filmic_extension("FILMIC"),
        "FILMIC.filmic"
    );
    assert_eq!(
        FilmRecipe::ensure_filmic_extension("presets.v1/filmic"),
        "presets.v1/filmic.filmic"
    );
    assert_eq!(
        FilmRecipe::ensure_filmic_extension("my_look.JSON"),
        "my_look.filmic"
    );
    assert_eq!(
        FilmRecipe::ensure_filmic_extension("my_look.FILMIC"),
        "my_look.FILMIC"
    );
    assert_eq!(FilmRecipe::ensure_filmic_extension(""), "recipe.filmic");

    assert_eq!(RecipeInputDomain::from_code(-7), RecipeInputDomain::Rgb);
    assert_eq!(RecipeInputDomain::from_code(0), RecipeInputDomain::Rgb);
    assert_eq!(RecipeInputDomain::from_code(1), RecipeInputDomain::Raw);
    assert_eq!(RecipeInputDomain::from_code(99), RecipeInputDomain::Raw);
}

#[test]
fn test_legacy_filmic_v1_json_and_sparse_delta_roundtrip_all_17_strong_enums() {
    let mut legacy_val = serde_json::to_value(FilmRecipe::default()).expect("default recipe JSON");
    let obj = legacy_val
        .as_object_mut()
        .expect("recipe JSON is an object");
    obj.insert("film_stock".to_string(), serde_json::json!("Kodachrome64"));
    obj.insert("is_raw".to_string(), serde_json::json!(0));
    obj.insert("peaking_color".to_string(), serde_json::json!(3));
    obj.insert("log_mode".to_string(), serde_json::json!(1));
    obj.insert("tonemap_mode".to_string(), serde_json::json!(2));
    obj.insert("color_space".to_string(), serde_json::json!("Display P3"));
    obj.insert("flare_streak_tint".to_string(), serde_json::json!(2));
    obj.insert("aperture_blades".to_string(), serde_json::json!(6));
    obj.insert("desqueeze_ratio".to_string(), serde_json::json!(3));
    obj.insert("framing_mask".to_string(), serde_json::json!(4));
    obj.insert("framing_mask_mode".to_string(), serde_json::json!(2));
    obj.insert("darkroom_toner".to_string(), serde_json::json!(1));
    obj.insert("cross_process_mode".to_string(), serde_json::json!(3));
    obj.insert("solarization_mode".to_string(), serde_json::json!(2));
    obj.insert("bleach_bypass_mode".to_string(), serde_json::json!(2));
    obj.insert("infrared_mode".to_string(), serde_json::json!(3));
    obj.insert("film_format_gauge".to_string(), serde_json::json!(5));

    let legacy_json = serde_json::to_string(&legacy_val).expect("serialize legacy JSON");
    let decoded = FilmRecipe::from_json(&legacy_json).expect("legacy v1 JSON must deserialize");
    assert_eq!(decoded.film_stock, Some(FilmStockId::Chrome64));
    assert_eq!(decoded.is_raw, RecipeInputDomain::Rgb);
    assert_eq!(decoded.peaking_color, FocusPeakingColor::Yellow);
    assert_eq!(decoded.log_mode, SensorLogMode::FilmicLog2);
    assert_eq!(decoded.tonemap_mode, TonemapMode::Reinhard);
    assert_eq!(decoded.color_space, OutputColorSpace::DisplayP3);
    assert_eq!(decoded.flare_streak_tint, AnamorphicCoating::MagentaSciFi);
    assert_eq!(decoded.aperture_blades, ApertureBladeCount::Six);
    assert_eq!(decoded.desqueeze_ratio, AnamorphicDesqueeze::Desqueeze1_50x);
    assert_eq!(decoded.framing_mask, FramingAspectRatio::Ratio2_39x1);
    assert_eq!(decoded.framing_mask_mode, FramingMaskOpacity::Matte50);
    assert_eq!(decoded.darkroom_toner, DarkroomToner::Selenium);
    assert_eq!(decoded.cross_process_mode, CrossProcessMode::ColorChrome);
    assert_eq!(decoded.solarization_mode, SolarizationMode::Dramatic);
    assert_eq!(decoded.bleach_bypass_mode, BleachBypassMode::Moderate50);
    assert_eq!(decoded.infrared_mode, InfraredMode::SuperColor590);
    assert_eq!(decoded.film_format_gauge, FilmFormatGauge::Medium6x7);

    // Canonical round-trip serialize -> deserialize is lossless.
    let canonical_json = decoded.to_json().expect("serialize canonical recipe");
    let roundtripped =
        FilmRecipe::from_json(&canonical_json).expect("deserialize canonical recipe");
    assert_recipes_equal(&decoded, &roundtripped);

    // SparseRecipeDelta round-trip is lossless for all 17 strong enum fields.
    let sparse_json = to_sparse_link_json(&decoded).expect("serialize sparse delta");
    let sparse_decoded: SparseRecipeDelta =
        serde_json::from_str(&sparse_json).expect("deserialize sparse delta");
    assert_recipes_equal(&decoded, &sparse_decoded.into_recipe());

    // Legacy SparseRecipeDelta JSON with integer codes, booleans, and legacy stock alias.
    let legacy_sparse = r#"{
        "film_stock": "Cinestill800T",
        "is_raw": false,
        "tonemap_mode": 3,
        "log_mode": 2,
        "peaking_color": 2,
        "color_space": "display-p3",
        "aperture_blades": 7,
        "framing_mask": 8,
        "framing_mask_mode": 3,
        "desqueeze_ratio": 6,
        "flare_streak_tint": 1,
        "darkroom_toner": 4,
        "cross_process_mode": 5,
        "solarization_mode": 1,
        "bleach_bypass_mode": 3,
        "infrared_mode": 2,
        "film_format_gauge": 1
    }"#;
    let from_legacy_sparse: SparseRecipeDelta =
        serde_json::from_str(legacy_sparse).expect("deserialize legacy sparse delta");
    let restored = from_legacy_sparse.into_recipe();
    assert_eq!(restored.film_stock, Some(FilmStockId::Tungsten800T));
    assert_eq!(restored.is_raw, RecipeInputDomain::Rgb);
    assert_eq!(restored.tonemap_mode, TonemapMode::Sigmoid);
    assert_eq!(restored.log_mode, SensorLogMode::AcesCct);
    assert_eq!(restored.peaking_color, FocusPeakingColor::Blue);
    assert_eq!(restored.color_space, OutputColorSpace::DisplayP3);
    assert_eq!(restored.aperture_blades, ApertureBladeCount::Seven);
    assert_eq!(restored.framing_mask, FramingAspectRatio::Ratio1x1);
    assert_eq!(restored.framing_mask_mode, FramingMaskOpacity::LinesOnly);
    assert_eq!(
        restored.desqueeze_ratio,
        AnamorphicDesqueeze::Desqueeze2_00x
    );
    assert_eq!(restored.flare_streak_tint, AnamorphicCoating::VintageAmber);
    assert_eq!(restored.darkroom_toner, DarkroomToner::PlatinumPalladium);
    assert_eq!(restored.cross_process_mode, CrossProcessMode::LumaSkinPro);
    assert_eq!(restored.solarization_mode, SolarizationMode::Subtle);
    assert_eq!(restored.bleach_bypass_mode, BleachBypassMode::Full100);
    assert_eq!(restored.infrared_mode, InfraredMode::WoodEffectBw);
    assert_eq!(restored.film_format_gauge, FilmFormatGauge::Super8);
}

#[test]
fn test_film_stock_option_preserves_unset_custom_and_legacy_alias_semantics() {
    use crate::presets::{StockSensitometry, sensitometry_for_stock};

    for raw_stock in ["", "   ", "Custom Studio Look"] {
        let mut val = serde_json::to_value(FilmRecipe::default()).expect("default JSON");
        val.as_object_mut()
            .expect("JSON object")
            .insert("film_stock".to_string(), serde_json::json!(raw_stock));
        let json = serde_json::to_string(&val).expect("serialize custom film_stock JSON");
        let parsed = FilmRecipe::from_json(&json).expect("custom film_stock must deserialize");
        assert_eq!(
            parsed.film_stock, None,
            "film_stock {raw_stock:?} must deserialize to None, not Some(Standard)"
        );
        assert_eq!(
            StockSensitometry::resolve(&parsed, None),
            StockSensitometry::DEFAULT
        );
        assert_eq!(
            StockSensitometry::resolve(&parsed, Some(FilmStockId::Vivid400)),
            sensitometry_for_stock(FilmStockId::Vivid400)
        );
        // SparseRecipeDelta preserves film_stock = None losslessly across round-trips.
        let sparse = to_sparse_link_json(&parsed).expect("serialize custom sparse link");
        let delta: SparseRecipeDelta =
            serde_json::from_str(&sparse).expect("deserialize custom sparse link");
        assert_eq!(delta.film_stock, None);
        assert_recipes_equal(&parsed, &delta.into_recipe());
    }

    for (alias, expected) in [
        ("Kodachrome64", Some(FilmStockId::Chrome64)),
        ("kodachrome-64", Some(FilmStockId::Chrome64)),
        ("Cinestill800T", Some(FilmStockId::Tungsten800T)),
        ("cinestill-800t", Some(FilmStockId::Tungsten800T)),
    ] {
        let mut val = serde_json::to_value(FilmRecipe::default()).expect("default JSON");
        val.as_object_mut()
            .expect("JSON object")
            .insert("film_stock".to_string(), serde_json::json!(alias));
        let json = serde_json::to_string(&val).expect("serialize legacy alias JSON");
        let parsed = FilmRecipe::from_json(&json).expect("legacy alias must deserialize");
        assert_eq!(parsed.film_stock, expected);
    }
}
