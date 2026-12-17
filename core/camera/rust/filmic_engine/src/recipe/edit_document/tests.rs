use super::*;
use crate::{
    color_science::{NegativeScanConfig, OpticalMistProfile},
    pipeline::dng_opcode::DngNoiseModel,
    presets::{FilmStockId, preset_for_stock},
    recipe::{LensCorrectionMode, TargetedColorSlice, sanitize_recipe},
    video_pipeline::KeyframeEasing,
};

fn assert_recipes_close(a: &FilmRecipe, b: &FilmRecipe, eps: f32) {
    assert_eq!(a.film_stock, b.film_stock, "film_stock");
    assert_eq!(a.smart_awb, b.smart_awb, "smart_awb");
    assert_eq!(a.negative_scan_inversion, b.negative_scan_inversion);
    assert_eq!(a.negative_scan_config, b.negative_scan_config);
    assert_eq!(a.lens_correction, b.lens_correction);
    assert_eq!(a.spectral_glass_filter, b.spectral_glass_filter);
    assert_eq!(a.mono_contrast_filter, b.mono_contrast_filter);
    assert_eq!(a.cross_process_mode, b.cross_process_mode);
    assert_eq!(a.bleach_bypass_mode, b.bleach_bypass_mode);
    assert_eq!(a.darkroom_toner, b.darkroom_toner);
    assert_eq!(a.solarization_mode, b.solarization_mode);
    assert_eq!(a.infrared_mode, b.infrared_mode);
    assert_eq!(a.film_format_gauge, b.film_format_gauge);
    assert_eq!(a.color_slices, b.color_slices);
    assert_eq!(a.spot_heals, b.spot_heals);
    assert_eq!(a.local_layers, b.local_layers);
    let pairs: [(&str, f32, f32); 18] = [
        ("temperature", a.temperature, b.temperature),
        ("tint", a.tint, b.tint),
        (
            "exposure_compensation",
            a.exposure_compensation,
            b.exposure_compensation,
        ),
        ("shadow_lift", a.shadow_lift, b.shadow_lift),
        (
            "highlight_rolloff",
            a.highlight_rolloff,
            b.highlight_rolloff,
        ),
        ("contrast", a.contrast, b.contrast),
        ("saturation", a.saturation, b.saturation),
        ("grain_amount", a.grain_amount, b.grain_amount),
        ("grain_roughness", a.grain_roughness, b.grain_roughness),
        ("halation_amount", a.halation_amount, b.halation_amount),
        (
            "optical_mist_strength",
            a.optical_mist_strength,
            b.optical_mist_strength,
        ),
        ("diffusion_amount", a.diffusion_amount, b.diffusion_amount),
        ("vignette_amount", a.vignette_amount, b.vignette_amount),
        ("clarity", a.clarity, b.clarity),
        ("dehaze_amount", a.dehaze_amount, b.dehaze_amount),
        ("denoise_luma", a.denoise_luma, b.denoise_luma),
        ("denoise_chroma", a.denoise_chroma, b.denoise_chroma),
        ("toner_intensity", a.toner_intensity, b.toner_intensity),
    ];
    for (label, va, vb) in pairs {
        assert!(
            (va - vb).abs() <= eps,
            "mismatch on {label}: {va} vs {vb} (eps {eps})"
        );
    }
}

#[test]
fn decompose_and_compile_roundtrip_is_lossless_across_all_12_stocks() {
    for &stock in FilmStockId::all() {
        let base = sanitize_recipe(preset_for_stock(stock).recipe);
        let doc = decompose_legacy_recipe(&base);
        let recompiled = compile_effective_recipe(&doc);
        assert_recipes_close(&base, &recompiled, 1e-5);
        assert!(
            doc.modifiers.is_empty(),
            "stock {stock:?} should decompose cleanly with 0 synthetic modifiers, got {:?}",
            doc.modifiers
        );
    }
}

#[test]
fn strip_to_zero_grain_and_halation_survive_stock_switch() {
    let grainy = FilmStockId::all()
        .iter()
        .map(|&s| preset_for_stock(s).recipe)
        .max_by(|a, b| a.grain_amount.total_cmp(&b.grain_amount))
        .expect("at least one built-in stock");
    let tungsten = preset_for_stock(FilmStockId::Tungsten800T).recipe;
    assert!(grainy.grain_amount > 0.0, "expected grainy stock > 0");
    assert!(tungsten.halation_amount > 0.0, "expected halation > 0");

    let mut doc = decompose_legacy_recipe(&grainy);
    doc.negative.smart_awb = false;
    doc.negative.temperature = 4350.0;
    doc.negative.negative_scan_inversion = true;
    doc.negative.negative_scan_config = Some(NegativeScanConfig::DEFAULT_C41_ORANGE_MASK);
    doc.negative.color_slices.push(TargetedColorSlice {
        target_hue_deg: 28.0,
        ..TargetedColorSlice::default()
    });
    let grain_strip =
        parse_inline_modifier_spec("grain:strip", ModifierId::new(0)).expect("grain:strip");
    doc = doc
        .upsert_modifier(&grain_strip, false)
        .expect("upsert grain:strip");
    let halation_strip =
        parse_inline_modifier_spec("halation:strip", ModifierId::new(0)).expect("halation:strip");
    doc = doc
        .upsert_modifier(&halation_strip, false)
        .expect("upsert halation:strip");
    let mist = parse_inline_modifier_spec("mist:warm-halo:0.32", ModifierId::new(0)).expect("mist");
    doc = doc.upsert_modifier(&mist, false).expect("upsert mist");

    let switched = doc.switch_stock_preserving_layers(&tungsten);
    let compiled = switched.compile();
    assert_eq!(compiled.film_stock, Some(FilmStockId::Tungsten800T));
    assert_eq!(compiled.grain_amount, 0.0);
    assert_eq!(compiled.halation_amount, 0.0);
    assert!((compiled.optical_mist_strength - 0.32).abs() <= 1e-5);
    assert_eq!(compiled.optical_mist_profile, OpticalMistProfile::WarmHalo);
    assert!((compiled.temperature - 4350.0).abs() <= 1e-5);
    assert!(compiled.negative_scan_inversion);
    assert_eq!(compiled.color_slices.len(), 1);
}

#[test]
fn film_roll_lock_allows_lens_attachments_and_blocks_lab_processes() {
    let doc = PhotoEditDocument::default();
    let lens_mist = parse_inline_modifier_spec("mist:0.25", ModifierId::new(0)).expect("mist");
    let lab_push = parse_inline_modifier_spec("push:+1.0", ModifierId::new(0)).expect("push");
    assert!(lens_mist.payload.allowed_while_roll_locked());
    assert!(!lab_push.payload.allowed_while_roll_locked());

    assert!(doc.upsert_modifier(&lens_mist, true).is_ok());
    assert_eq!(
        doc.upsert_modifier(&lab_push, true),
        Err(EditDocumentError::RollStockLocked {
            kind: ModifierKind::PushPull
        })
    );
    let border = parse_inline_modifier_spec("border:35mm", ModifierId::new(0)).expect("border");
    assert_eq!(
        border.payload.media_support(),
        ModifierMediaSupport::StillPhotoOnly
    );
}

#[test]
fn apply_clip_layer_change_preserves_keyframe_wb_ev_and_reframe() {
    let mut kf0_recipe = preset_for_stock(FilmStockId::Standard).recipe;
    kf0_recipe.smart_awb = false;
    kf0_recipe.temperature = 3400.0;
    kf0_recipe.exposure_compensation = 0.75;
    let mut kf1_recipe = preset_for_stock(FilmStockId::Standard).recipe;
    kf1_recipe.smart_awb = false;
    kf1_recipe.temperature = 6200.0;
    kf1_recipe.exposure_compensation = -0.35;

    let keyframes = vec![
        VideoGradeKeyframe {
            time_fraction: 0.0,
            stock_id: Some(FilmStockId::Standard),
            recipe: kf0_recipe,
            crop_zoom: 1.25,
            pan_x: -0.2,
            pan_y: 0.1,
            easing: KeyframeEasing::EaseOut,
        },
        VideoGradeKeyframe {
            time_fraction: 1.0,
            stock_id: Some(FilmStockId::Standard),
            recipe: kf1_recipe,
            crop_zoom: 1.6,
            pan_x: 0.3,
            pan_y: -0.15,
            easing: KeyframeEasing::Linear,
        },
    ];
    let chrome = preset_for_stock(FilmStockId::Chrome64).recipe;
    let mods = vec![
        parse_inline_modifier_spec("mist:0.25", ModifierId::new(0)).expect("mist"),
        parse_inline_modifier_spec("grain:strip", ModifierId::new(0)).expect("grain"),
    ];
    let updated = apply_clip_layer_change_to_keyframes(&keyframes, Some(&chrome), &mods);
    assert_eq!(updated.len(), 2);
    assert_eq!(updated[0].stock_id, Some(FilmStockId::Chrome64));
    assert!((updated[0].recipe.temperature - 3400.0).abs() <= 1e-4);
    assert!((updated[0].recipe.exposure_compensation - 0.75).abs() <= 1e-4);
    assert!((updated[0].crop_zoom - 1.25).abs() <= 1e-5);
    assert_eq!(updated[0].easing, KeyframeEasing::EaseOut);
    assert_eq!(updated[0].recipe.grain_amount, 0.0);
    assert!((updated[0].recipe.optical_mist_strength - 0.25).abs() <= 1e-5);
    assert!((updated[1].recipe.temperature - 6200.0).abs() <= 1e-4);
    assert!((updated[1].crop_zoom - 1.6).abs() <= 1e-5);
}

#[test]
fn selective_merge_never_leaks_negative_scan_inversion() {
    let mut source = decompose_legacy_recipe(&preset_for_stock(FilmStockId::Golden200).recipe);
    source.negative.negative_scan_inversion = true;
    source.negative.negative_scan_config = Some(NegativeScanConfig::DEFAULT_C41_ORANGE_MASK);
    source.negative.denoise_luma = 0.4;
    source.negative.lens_correction = LensCorrectionMode::Off;
    source.negative.color_slices.push(TargetedColorSlice {
        target_hue_deg: 120.0,
        isolate_range_preview: true,
        ..TargetedColorSlice::default()
    });
    let target = PhotoEditDocument::default();
    let merged = merge_documents_selective(&target, &source, RecipeCopyCategory::all());
    assert!(!merged.negative.negative_scan_inversion);
    assert!(merged.negative.negative_scan_config.is_none());
    assert!((merged.negative.denoise_luma - 0.4).abs() <= 1e-5);
    assert_eq!(merged.negative.lens_correction, LensCorrectionMode::Off);
    assert_eq!(merged.negative.color_slices.len(), 1);
    assert!(!merged.negative.color_slices[0].isolate_range_preview);
}

#[test]
fn cli_inline_modifier_specs_parse_and_fail_loudly() {
    let valid_specs = [
        "mist:0.25",
        "mist:warm-halo:0.35:1.2:0.3",
        "grain:strip",
        "grain:35mm:0.18",
        "halation:strip",
        "halation:0.28:4",
        "push:+1.0",
        "pull:1.0",
        "toner:selenium:0.35",
        "xproc:e6_c41",
        "bleach:0.4",
        "glass:yellow",
        "mono-glass:red",
        "ir:eir:0.75",
        "leak:0.22",
        "vignette:0.2",
        "flare:0.35:0.2",
        "clarity:+0.25",
        "dehaze:0.15",
        "denoise:0.3:0.5",
        "solarize:subtle:0.5:0.45",
        "border:35mm",
        "lut:custom_look.cube:0.8",
    ];
    for spec in valid_specs {
        let parsed = parse_inline_modifier_spec(spec, ModifierId::new(1))
            .unwrap_or_else(|e| panic!("expected '{spec}' to parse: {e}"));
        let formatted = format_inline_modifier_spec(&parsed);
        assert_ne!(formatted, "");
    }
    // Verify continuous bleach:<float> avoids mode-bucket jumps and named presets seed 1.0.
    let bleach_low = parse_inline_modifier_spec("bleach:0.33", ModifierId::new(2))
        .expect("bleach:0.33 should parse");
    let bleach_hi = parse_inline_modifier_spec("bleach:0.34", ModifierId::new(3))
        .expect("bleach:0.34 should parse");
    let bleach_named = parse_inline_modifier_spec("bleach:subtle", ModifierId::new(4))
        .expect("bleach:subtle should parse");
    assert_eq!(
        bleach_low.payload,
        RecipeModifierPayload::BleachBypass {
            mode: BleachBypassMode::Full100
        }
    );
    assert_eq!(
        bleach_hi.payload,
        RecipeModifierPayload::BleachBypass {
            mode: BleachBypassMode::Full100
        }
    );
    assert!((bleach_hi.strength - bleach_low.strength - 0.01).abs() < 1e-5);
    assert!((bleach_named.strength - 1.0).abs() < 1e-5);

    assert!(parse_inline_modifier_spec("", ModifierId::new(1)).is_err());
    assert!(parse_inline_modifier_spec("nonexistent:0.5", ModifierId::new(1)).is_err());
    assert!(parse_inline_modifier_spec("mist:9.9", ModifierId::new(1)).is_err());
    assert!(parse_inline_modifier_spec("border:neon-pink", ModifierId::new(1)).is_err());
}

#[test]
fn auto_solvers_produce_editable_layer1_values_and_clip_locked_video_median() {
    let doc = PhotoEditDocument::default();
    let dark = vec![28_u8; 32 * 32 * 3];
    let (dark_doc, dark_res) = auto_solve_tone_rgb8(&dark, 32, 32, &doc).expect("dark tone");
    assert!(dark_doc.negative.exposure_compensation > 0.5);
    assert_eq!(dark_res.sampled_frame_count, 1);

    let bright = vec![250_u8; 32 * 32 * 3];
    let (bright_doc, _) = auto_solve_tone_rgb8(&bright, 32, 32, &doc).expect("bright tone");
    assert!(bright_doc.negative.exposure_compensation < -0.5);

    // 4 normal mid-dark frames + 1 outlier flash frame -> median stays stable (no pumping!).
    let frames: Vec<(&[u8], u32, u32)> = vec![
        (&dark, 32, 32),
        (&dark, 32, 32),
        (&bright, 32, 32),
        (&dark, 32, 32),
        (&dark, 32, 32),
    ];
    let (vid_doc, vid_res) =
        auto_solve_video_rgb8(AutoSolveKind::Tone, &frames, 400, None, &doc).expect("video tone");
    assert_eq!(vid_res.sampled_frame_count, 5);
    assert!(
        (vid_doc.negative.exposure_compensation - dark_doc.negative.exposure_compensation).abs()
            <= 1e-4
    );

    let noisy = DngNoiseModel {
        noise_a: 0.004,
        noise_b: 0.0005,
        noise_a_rgb: [0.004; 3],
        noise_b_rgb: [0.0005; 3],
        iso_norm: 32.0,
        iso: 3200,
    };
    let (nr_doc, _) = auto_solve_denoise_for_sensor(3200, Some(noisy), &doc);
    assert!(nr_doc.negative.denoise_luma > 0.05);
    assert!(nr_doc.negative.denoise_chroma > nr_doc.negative.denoise_luma);
}

#[test]
fn edit_doc_and_filter_stack_json_roundtrip() {
    let mut doc = decompose_legacy_recipe(&preset_for_stock(FilmStockId::Golden200).recipe);
    let mist = parse_inline_modifier_spec("mist:0.25", ModifierId::new(0)).expect("mist");
    doc = doc.upsert_modifier(&mist, false).expect("mist");
    let json = doc.to_json().expect("serialize edit doc");
    assert!(json.contains(FORMAT_EDIT_DOC_V2_WIRE));
    let decoded = PhotoEditDocument::from_json_any(&json).expect("parse edit doc");
    assert_eq!(doc, decoded);

    let legacy_json = doc.compile().to_json().expect("legacy json");
    let from_legacy = PhotoEditDocument::from_json_any(&legacy_json).expect("from legacy");
    assert_recipes_close(&doc.compile(), &from_legacy.compile(), 1e-5);

    let stack = doc.extract_filter_stack("Night Mist", "Soft halation mist");
    let stack_json = stack.to_json().expect("stack json");
    assert!(stack_json.contains(FORMAT_FILTER_STACK_V1_WIRE));
    let decoded_stack = SavedFilterStackDocument::from_json(&stack_json).expect("decode stack");
    assert_eq!(stack, decoded_stack);
}

fn build_wave_s79_roundtrip_recipe() -> FilmRecipe {
    use crate::{
        color_science::{
            DirCouplerMode, SpectralCustomFilter, SpectralEmulsionMode, SpectralEnlargerConfig,
            SpectralFilterShape, SpectralGlassFilter,
        },
        recipe::{
            ChannelIsolationMode, ColorCurvesConfig, DehazeMode, FreeformSplineCurve,
            GamutWarningSpace, GraduatedNdRecipe, HalationResponseMode, LocalContrastMode,
            LocalLaplacianConfig, SplineControlPoint,
        },
    };

    let custom_curves = ColorCurvesConfig {
        master_luma: Some(FreeformSplineCurve {
            points: vec![
                SplineControlPoint::new(0.0, 0.02),
                SplineControlPoint::new(0.5, 0.56),
                SplineControlPoint::new(1.0, 0.98),
            ],
        }),
        red: Some(FreeformSplineCurve {
            points: vec![
                SplineControlPoint::new(0.0, 0.0),
                SplineControlPoint::new(0.5, 0.54),
                SplineControlPoint::new(1.0, 1.0),
            ],
        }),
        green: None,
        blue: None,
        chroma_by_luma: Some([0.85, 0.92, 1.0, 1.08, 1.12, 1.05, 0.95, 0.80]),
        chroma_by_chroma: Some([1.0, 1.05, 1.10, 1.08, 1.0, 0.92, 0.85, 0.78]),
        guided_oklab_chroma_smooth: 0.35,
    };
    let mut source = sanitize_recipe(preset_for_stock(FilmStockId::Tungsten800T).recipe);
    source.optical_mist_profile = OpticalMistProfile::WarmHalo;
    source.optical_mist_strength = 0.42;
    source.optical_mist_scale = 1.35;
    source.optical_mist_warmth = 0.25;
    source.spectral_glass_filter = SpectralGlassFilter::DidymiumSodiumNotch;
    source.spectral_custom_filter = Some(SpectralCustomFilter {
        shape: SpectralFilterShape::Notch,
        lo_nm: 575.0,
        hi_nm: 603.0,
        lo_roll_nm: 6.0,
        hi_roll_nm: 7.0,
        floor: 0.08,
        strength: 0.75,
        compensate_exposure: true,
    });
    source.negative_scan_inversion = true;
    source.negative_scan_config = Some(NegativeScanConfig::DEFAULT_C41_ORANGE_MASK);
    source.dir_coupler_mode = DirCouplerMode::FullDensityNeutralPreserving;
    source.spectral_emulsion_mode = SpectralEmulsionMode::AnalyticalPrintCascade;
    source.spectral_enlarger_config = Some(SpectralEnlargerConfig {
        filter_c: 0.12,
        filter_m: 0.24,
        filter_y: 0.36,
        preflash_ev: -8.5,
        print_exposure_ev: 0.35,
        developer_exhaustion: 0.30,
        ..SpectralEnlargerConfig::default()
    });
    source.halation_amount = 0.38;
    source.halation_bounces = 4;
    source.halation_energy_conserving = HalationResponseMode::EnergyConserving;
    source.color_curves = Some(custom_curves);
    source.gamut_warning_space = GamutWarningSpace::DisplayP3;
    source.channel_isolation_mode = ChannelIsolationMode::Green;
    source.dehaze_amount = 0.30;
    source.dehaze_mode = DehazeMode::DarkChannelGuided;
    source.graduated_nd = Some(GraduatedNdRecipe {
        density_stops: 1.5,
        anchor_x: 0.48,
        anchor_y: 0.38,
        angle_deg: -6.0,
        softness: 0.22,
        tint_rgb: [0.15, 0.08, 0.0],
    });
    source.local_contrast_mode = LocalContrastMode::FastLocalLaplacian;
    source.local_laplacian_config = Some(LocalLaplacianConfig {
        detail_fine: 0.35,
        detail_medium: 0.55,
        detail_coarse: -0.15,
        edge_sigma: 0.28,
        shadow_lift: 0.20,
        highlight_pull: 0.25,
    });
    sanitize_recipe(source)
}

#[test]
fn wave_s79_grading_and_optics_fields_roundtrip_through_edit_document() {
    use crate::recipe::{ChannelIsolationMode, DehazeMode, GamutWarningSpace, LocalContrastMode};

    let expected = build_wave_s79_roundtrip_recipe();
    let doc = decompose_legacy_recipe(&expected);
    let compiled = compile_effective_recipe(&doc);
    assert_recipes_close(&expected, &compiled, 1e-5);
    assert_eq!(compiled.optical_mist_profile, expected.optical_mist_profile);
    assert!((compiled.optical_mist_scale - expected.optical_mist_scale).abs() <= 1e-5);
    assert!((compiled.optical_mist_warmth - expected.optical_mist_warmth).abs() <= 1e-5);
    assert_eq!(
        compiled.spectral_custom_filter,
        expected.spectral_custom_filter
    );
    assert_eq!(compiled.dir_coupler_mode, expected.dir_coupler_mode);
    assert_eq!(
        compiled.spectral_emulsion_mode,
        expected.spectral_emulsion_mode
    );
    assert_eq!(
        compiled.spectral_enlarger_config,
        expected.spectral_enlarger_config
    );
    assert_eq!(compiled.halation_bounces, expected.halation_bounces);
    assert_eq!(
        compiled.halation_energy_conserving,
        expected.halation_energy_conserving
    );
    assert_eq!(compiled.color_curves, expected.color_curves);
    assert_eq!(compiled.gamut_warning_space, GamutWarningSpace::DisplayP3);
    assert_eq!(compiled.channel_isolation_mode, ChannelIsolationMode::Green);
    assert_eq!(compiled.dehaze_mode, DehazeMode::DarkChannelGuided);
    assert_eq!(compiled.graduated_nd, expected.graduated_nd);
    assert_eq!(
        compiled.local_contrast_mode,
        LocalContrastMode::FastLocalLaplacian
    );
    assert_eq!(
        compiled.local_laplacian_config,
        expected.local_laplacian_config
    );

    // EditDocV2 JSON round-trip preserves all Wave S79 fields verbatim.
    let json = doc.to_json().expect("serialize S79 edit doc");
    let decoded = PhotoEditDocument::from_json_any(&json).expect("decode S79 edit doc");
    assert_eq!(decoded, doc);
    assert_eq!(decoded.compile().color_curves, expected.color_curves);
    assert_eq!(decoded.compile().graduated_nd, expected.graduated_nd);
    assert_eq!(
        decoded.compile().local_laplacian_config,
        expected.local_laplacian_config
    );

    // Stock switch preserves per-image GradND & transient overlays while adopting new stock look.
    let chrome = preset_for_stock(FilmStockId::Chrome64).recipe;
    let switched = doc.switch_stock_preserving_layers(&chrome);
    assert_eq!(switched.graduated_nd, expected.graduated_nd);
    assert_eq!(switched.gamut_warning_space, GamutWarningSpace::DisplayP3);
    assert_eq!(switched.channel_isolation_mode, ChannelIsolationMode::Green);
    assert_eq!(switched.dehaze_mode, chrome.dehaze_mode);

    // Selective merge copies curves/dehaze/llap under FilmStockAndColor, GradND under LocalMasks,
    // and never leaks transient gamut/channel overlays across photos.
    let target = PhotoEditDocument::default();
    let merged = merge_documents_selective(&target, &doc, RecipeCopyCategory::all());
    assert_eq!(merged.color_curves, expected.color_curves);
    assert_eq!(merged.dehaze_mode, DehazeMode::DarkChannelGuided);
    assert_eq!(merged.graduated_nd, expected.graduated_nd);
    assert_eq!(
        merged.local_contrast_mode,
        LocalContrastMode::FastLocalLaplacian
    );
    assert_eq!(
        merged.local_laplacian_config,
        expected.local_laplacian_config
    );
    assert_eq!(merged.gamut_warning_space, GamutWarningSpace::Off);
    assert_eq!(merged.channel_isolation_mode, ChannelIsolationMode::Off);

    // Preset extraction strips transient preview overlays & per-image horizon GradND while keeping
    // Wave S79 look fields, and `apply_film_sim_preserving_raw_develop` preserves `raw_state.graduated_nd`.
    let preset = doc.extract_film_recipe_preset(false);
    assert_eq!(preset.gamut_warning_space, GamutWarningSpace::Off);
    assert_eq!(preset.channel_isolation_mode, ChannelIsolationMode::Off);
    assert!(preset.graduated_nd.is_none());
    assert_eq!(preset.dehaze_mode, DehazeMode::DarkChannelGuided);
    assert_eq!(
        preset.local_contrast_mode,
        LocalContrastMode::FastLocalLaplacian
    );
    assert_eq!(
        preset.local_laplacian_config,
        expected.local_laplacian_config
    );
    assert!(preset.color_curves.is_some());

    let applied = chrome.apply_film_sim_preserving_raw_develop(&expected);
    assert_eq!(applied.graduated_nd, expected.graduated_nd);
}

#[test]
fn auto_solve_negative_dmin_samples_full_top_twelfth_strip_not_h_over_144() {
    // 144 rows -> strip_h = 144 / 12 = 12 rows. Populate row 0 (the former h/144 sub-strip)
    // with dim contamination (40, 25, 15) and rows 1..12 with true C-41 orange film base
    // (220, 145, 95). Trimmed median over all 12 rows MUST match rows 1..12, proving no
    // double `/ 12` division occurs.
    let width = 24_u32;
    let height = 144_u32;
    let mut rgb = vec![120_u8; (width * height * 3) as usize];
    for x in 0..(width as usize) {
        let i = x * 3;
        rgb[i] = 40;
        rgb[i + 1] = 25;
        rgb[i + 2] = 15;
    }
    for y in 1..12_usize {
        for x in 0..(width as usize) {
            let i = (y * (width as usize) + x) * 3;
            rgb[i] = 220;
            rgb[i + 1] = 145;
            rgb[i + 2] = 95;
        }
    }
    let doc = PhotoEditDocument::default();
    let (solved, result) =
        auto_solve_negative_dmin_rgb8(&rgb, width, height, &doc).expect("solve negative dmin");
    assert!(solved.negative.negative_scan_inversion);
    let cfg = solved
        .negative
        .negative_scan_config
        .expect("calibrated negative_scan_config");
    assert!(cfg.enabled);
    // sRGB 220 -> ~0.7157 linear, sRGB 145 -> ~0.2831 linear, sRGB 95 -> ~0.1144 linear
    // (whereas row 0 sRGB 40 would have yielded ~0.0212 if double-divided by 12!).
    assert!(
        (cfg.dmin_rgb[0] - 0.7157).abs() < 0.02,
        "expected full h/12 strip dmin_r ~0.716, got {}",
        cfg.dmin_rgb[0]
    );
    assert!(
        (cfg.dmin_rgb[1] - 0.2831).abs() < 0.02,
        "expected full h/12 strip dmin_g ~0.283, got {}",
        cfg.dmin_rgb[1]
    );
    assert!(
        (cfg.dmin_rgb[2] - 0.1144).abs() < 0.02,
        "expected full h/12 strip dmin_b ~0.114, got {}",
        cfg.dmin_rgb[2]
    );
    assert_eq!(result.negative_scan_config, Some(cfg));
}
