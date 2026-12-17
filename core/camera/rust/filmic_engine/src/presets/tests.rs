use super::*;
use crate::color_science::toning::DarkroomToner;

#[test]
fn test_all_film_stock_presets_and_embedded_luts_parse_cleanly() {
    const EXPECTED_CODES: [(FilmStockId, &str); 12] = [
        (FilmStockId::Standard, "ST-100"),
        (FilmStockId::NostalgicSun, "NS-160"),
        (FilmStockId::Golden200, "GD-200"),
        (FilmStockId::StreetNeg, "SN-160"),
        (FilmStockId::Vivid400, "VV-400"),
        (FilmStockId::Chrome64, "CH-64"),
        (FilmStockId::SundayMorning, "SM-800"),
        (FilmStockId::Tungsten800T, "TG-800T"),
        (FilmStockId::CompactCcd, "CD-200"),
        (FilmStockId::IronAndSilver, "IS-400"),
        (FilmStockId::ClassicBw, "BW-100"),
        (FilmStockId::FadedNewsprint, "FN-400"),
    ];
    const FORBIDDEN_TRADEMARKS: [&str; 5] = [
        "kodachrome",
        "cinestill",
        "polaroid",
        "aerochrome",
        "filmic pro",
    ];

    let presets = all_film_stock_presets();
    assert_eq!(presets.len(), EXPECTED_CODES.len());

    for ((expected_id, expected_code), preset) in EXPECTED_CODES.iter().zip(presets.iter()) {
        assert_eq!(preset.id, *expected_id);
        assert_eq!(preset.id.short_code(), *expected_code);
        assert_eq!(preset.code, *expected_code);
        assert_eq!(preset.slug, preset.id.id_str());
        assert_eq!(preset.name, preset.id.display_name());
        assert_eq!(preset.id.variant_name(), format!("{:?}", preset.id));
        assert_eq!(
            FilmStockId::from_name(preset.id.variant_name()),
            Some(preset.id)
        );
        assert_eq!(preset.recipe.iso, preset.iso_native);
        assert_ne!(preset.tagline, "");

        let combined_lower = format!(
            "{} {} {} {} {} {} {} {}",
            preset.slug,
            preset.name,
            preset.code,
            preset.tagline,
            preset.characteristic_summary,
            preset
                .recipe
                .film_stock
                .map_or("", FilmStockId::display_name),
            preset.explanation(),
            preset.recipe.description
        )
        .to_ascii_lowercase();
        for forbidden in FORBIDDEN_TRADEMARKS {
            assert!(
                !combined_lower.contains(forbidden),
                "preset {:?} leaked trademarked term '{forbidden}' in output metadata",
                preset.id
            );
        }

        if let Some(ref rel_lut) = preset.lut_asset_name {
            let lut_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(rel_lut);
            assert!(
                lut_path.is_file(),
                "Preset {:?} references missing LUT file {}",
                preset.id,
                lut_path.display()
            );
            let lut_33 = get_preset_lut_33(preset.id)
                .expect("Preset with lut_asset_name must produce valid 33x33x33 LUT");
            assert_eq!(
                lut_33.len(),
                SHADER_BUFFER_LUT_DIM
                    * SHADER_BUFFER_LUT_DIM
                    * SHADER_BUFFER_LUT_DIM
                    * LUT_TEXEL_COMPONENTS
            );
        } else {
            assert!(
                get_preset_lut_33(preset.id).is_none(),
                "Preset {:?} without lut_asset_name must not register an embedded LUT",
                preset.id
            );
        }
    }

    // Legacy codes and names must remain backward-compatible in input parsers.
    assert_eq!(FilmStockId::from_name("KR-64"), Some(FilmStockId::Chrome64));
    assert_eq!(
        FilmStockId::from_name("CS-800T"),
        Some(FilmStockId::Tungsten800T)
    );
}

fn assert_embedded_luts_match_disk() {
    const MAX_EMBEDDED_LUT_QUANT_ERR: f32 = 1.0e-5;
    for (name, asset, rel_path) in [
        (
            "chrome_64.cube",
            EmbeddedLutAsset::Chrome64,
            "luts/chrome_64.cube",
        ),
        (
            "golden_200.cube",
            EmbeddedLutAsset::Golden200,
            "luts/golden_200.cube",
        ),
        (
            "classic_bw.cube",
            EmbeddedLutAsset::ClassicBw,
            "luts/classic_bw.cube",
        ),
        (
            "m_monochrome.cube",
            EmbeddedLutAsset::MMonochrome,
            "luts/m_monochrome.cube",
        ),
    ] {
        let lut =
            decode_embedded_lut_cube(asset).unwrap_or_else(|e| panic!("{name} should decode: {e}"));
        assert_eq!(lut.dimension, SHADER_BUFFER_LUT_DIM, "{name} dimension");
        assert!(
            !lut.is_identity(),
            "{name} should be a non-identity emulsion LUT"
        );
        let source_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(rel_path);
        let disk_text = std::fs::read_to_string(&source_path)
            .unwrap_or_else(|e| panic!("read {}: {e}", source_path.display()));
        let disk_lut =
            CubeLut3D::parse(&disk_text).unwrap_or_else(|e| panic!("{name} disk parse: {e}"));
        assert_eq!(
            lut.rgba_floats.len(),
            disk_lut.rgba_floats.len(),
            "{name} LUT entry count"
        );
        let max_err = lut
            .rgba_floats
            .iter()
            .zip(&disk_lut.rgba_floats)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max);
        assert!(
            max_err <= MAX_EMBEDDED_LUT_QUANT_ERR,
            "{name} delta-u16 embedded LUT max error {max_err} exceeds {MAX_EMBEDDED_LUT_QUANT_ERR}"
        );
        let sample = lut.sample_tetrahedral([0.25, 0.5, 0.75]);
        assert!(
            sample
                .iter()
                .all(|v| v.is_finite() && (0.0..=1.0).contains(v)),
            "{name} sample out of bounds: {sample:?}"
        );
    }
}

#[test]
fn test_cube_lut_tetrahedral_identity_and_custom_parse() {
    const IDENTITY_2X2_CUBE: &str =
        "LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n";
    const SHIFTED_DOMAIN_CUBE: &str = "LUT_3D_SIZE 2\nDOMAIN_MIN 0.1 0.0 0.0\nDOMAIN_MAX 1.0 1.0 1.0\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n";
    const CREATIVE_WARM_CUBE: &str = "LUT_3D_SIZE 2\n0.0 0.0 0.0\n1.0 0.05 0.0\n0.0 0.95 0.0\n1.0 1.0 0.0\n0.0 0.0 0.85\n1.0 0.0 0.85\n0.0 1.0 0.85\n1.0 1.0 0.95\n";

    let identity = CubeLut3D::parse(IDENTITY_2X2_CUBE).expect("2^3 identity LUT should parse");
    assert_eq!(identity.dimension, 2);
    assert!(identity.is_identity());
    let mid = identity.sample_tetrahedral([0.25, 0.5, 0.75]);
    assert!((mid[0] - 0.25).abs() < 1e-5);
    assert!((mid[1] - 0.50).abs() < 1e-5);
    assert!((mid[2] - 0.75).abs() < 1e-5);

    let shifted = CubeLut3D::parse(SHIFTED_DOMAIN_CUBE).expect("shifted domain LUT should parse");
    assert!(!shifted.is_identity());
    let creative = CubeLut3D::parse(CREATIVE_WARM_CUBE).expect("creative LUT should parse");
    assert!(!creative.is_identity());

    assert_embedded_luts_match_disk();

    // Verify embedded 33^3 non-identity LUT resolution and custom LUT override priority.
    set_active_custom_lut_33(None).expect("clear custom LUT");
    for stock in [
        FilmStockId::Golden200,
        FilmStockId::Chrome64,
        FilmStockId::IronAndSilver,
        FilmStockId::ClassicBw,
        FilmStockId::FadedNewsprint,
    ] {
        let cached = get_preset_lut_33(stock).expect("LUT stock must be cached");
        let active = resolve_active_lut_33(Some(stock))
            .expect("non-identity built-in LUT stock must resolve actively");
        assert!(Arc::ptr_eq(&cached, &active));
    }
    for stock in [
        FilmStockId::Standard,
        FilmStockId::NostalgicSun,
        FilmStockId::StreetNeg,
        FilmStockId::Vivid400,
        FilmStockId::SundayMorning,
        FilmStockId::Tungsten800T,
        FilmStockId::CompactCcd,
    ] {
        assert!(
            resolve_active_lut_33(Some(stock)).is_none(),
            "{stock:?} has no embedded LUT and must stay on the fast path"
        );
    }

    let custom_arc = Arc::new(creative.resample_rgba_floats(SHADER_BUFFER_LUT_DIM));
    set_active_custom_lut_33(Some(Arc::clone(&custom_arc))).expect("activate custom LUT");
    let resolved = resolve_active_lut_33(Some(FilmStockId::Chrome64))
        .expect("custom LUT must override built-in LUT");
    assert!(Arc::ptr_eq(&resolved, &custom_arc));
    set_active_custom_lut_33(None).expect("clear custom LUT after test");
}

#[test]
fn test_sample_tone_curves_monotonic_and_bounded() {
    let recipe = preset_for_stock(FilmStockId::Chrome64).recipe;
    let samples = sample_tone_curves(&recipe, 64);
    assert_eq!(samples.x_axis.len(), 64);
    assert_eq!(samples.master_luma.len(), 64);
    assert_eq!(samples.red.len(), 64);
    for (&x, &y) in samples.x_axis.iter().zip(samples.master_luma.iter()) {
        assert!((0.0..=1.0).contains(&x));
        assert!((0.0..=1.0).contains(&y));
    }
    assert!(samples.master_luma[63] > samples.master_luma[0]);
}

#[test]
fn test_all_preset_color_matrices_preserve_neutral_gray_and_golden_warmth() {
    const MATRIX_ROW_SUM_TOLERANCE: f32 = 1e-3;
    for &stock in FilmStockId::all() {
        let preset = preset_for_stock(stock);
        let m = preset.recipe.color_matrix_array();
        let r_sum = m[0] + m[1] + m[2];
        let g_sum = m[4] + m[5] + m[6];
        let b_sum = m[8] + m[9] + m[10];
        assert!(
            (r_sum - 1.0).abs() <= MATRIX_ROW_SUM_TOLERANCE,
            "{stock:?} red row sum {r_sum} != 1.0"
        );
        assert!(
            (g_sum - 1.0).abs() <= MATRIX_ROW_SUM_TOLERANCE,
            "{stock:?} green row sum {g_sum} != 1.0"
        );
        assert!(
            (b_sum - 1.0).abs() <= MATRIX_ROW_SUM_TOLERANCE,
            "{stock:?} blue row sum {b_sum} != 1.0"
        );
    }

    // Golden 200 must strictly preserve neutral white (zero green cast)
    let golden = preset_for_stock(FilmStockId::Golden200);
    let m = golden.recipe.color_matrix_array();
    let neutral_white = 1.0_f32;
    let r_out = m[0] * neutral_white + m[1] * neutral_white + m[2] * neutral_white;
    let g_out = m[4] * neutral_white + m[5] * neutral_white + m[6] * neutral_white;
    let b_out = m[8] * neutral_white + m[9] * neutral_white + m[10] * neutral_white;
    assert!((r_out - 1.0).abs() <= MATRIX_ROW_SUM_TOLERANCE);
    assert!((g_out - 1.0).abs() <= MATRIX_ROW_SUM_TOLERANCE);
    assert!((b_out - 1.0).abs() <= MATRIX_ROW_SUM_TOLERANCE);
    assert!(
        (r_out - g_out).abs() <= MATRIX_ROW_SUM_TOLERANCE,
        "Matrix must have zero green cast on neutral white"
    );

    // Warmth is achieved authentically through warm split toning and toe lift
    assert!(golden.recipe.split_highlight_saturation > 0.0);
    assert!(golden.recipe.split_shadow_saturation > 0.0);
    assert!(golden.recipe.curves_toe_r > 0.0);
    assert!(golden.recipe.curves_toe_b < 0.0);
}

fn assert_preset_natural_bounds_and_layer_invariance(stock: FilmStockId, recipe: &FilmRecipe) {
    assert!(
        (0.90..=1.15).contains(&recipe.contrast),
        "{stock:?} contrast {} out of natural [0.90, 1.15] range",
        recipe.contrast
    );
    if recipe.saturation > 0.0 {
        assert!(
            (0.90..=1.18).contains(&recipe.saturation),
            "{stock:?} saturation {} out of natural [0.90, 1.18] range",
            recipe.saturation
        );
    }

    let neutral = FilmRecipe::default();
    let expected_sim = FilmRecipe {
        iso: neutral.iso,
        lens_correction: neutral.lens_correction,
        defringe_amount: neutral.defringe_amount,
        moire_suppression: neutral.moire_suppression,
        ..recipe.clone()
    };
    let extracted = recipe.extract_film_sim();
    assert_eq!(
        extracted, expected_sim,
        "{stock:?} should preserve all Layer 2/3 look fields while stripping Layer 1 sensor defaults"
    );
    let applied_to_neutral_raw = recipe.apply_film_sim_preserving_raw_develop(&neutral);
    let expected_applied = FilmRecipe {
        iso: neutral.iso,
        ..expected_sim
    };
    assert_eq!(
        applied_to_neutral_raw, expected_applied,
        "{stock:?} should preserve 100% of its Layer 2/3 look when applied in the RAW editor"
    );
}

fn assert_pairwise_stock_distinctness(graded_frames: &[(FilmStockId, Vec<u8>)]) {
    const MIN_PAIRWISE_MEAN_DIFF_LSB: f32 = 1.5;
    // Vivid 400 (emerald greens, saturated blues) vs. Chrome 64 (olive greens, deep restrained
    // blues, crimson/ochre, cool shadows): separated by hue character rather than raw
    // saturation, which `naturalness_tests` bounds. Measured 10.29 LSB.
    const MIN_VIVID_KODACHROME_MEAN_DIFF_LSB: f32 = 8.0;

    for i in 0..graded_frames.len() {
        for j in (i + 1)..graded_frames.len() {
            let (s_a, ref buf_a) = graded_frames[i];
            let (s_b, ref buf_b) = graded_frames[j];
            let total_diff: f64 = buf_a
                .iter()
                .zip(buf_b.iter())
                .map(|(&a, &b)| f64::from(a.abs_diff(b)))
                .sum();
            let len_f64 = f64::from(u32::try_from(buf_a.len()).unwrap_or(1));
            let mean_diff = total_diff / len_f64;
            assert!(
                mean_diff >= f64::from(MIN_PAIRWISE_MEAN_DIFF_LSB),
                "Presets {s_a:?} and {s_b:?} are too similar: mean_diff = {mean_diff:.2} LSB (< {MIN_PAIRWISE_MEAN_DIFF_LSB})"
            );
            if (s_a == FilmStockId::Vivid400 && s_b == FilmStockId::Chrome64)
                || (s_a == FilmStockId::Chrome64 && s_b == FilmStockId::Vivid400)
            {
                assert!(
                    mean_diff >= f64::from(MIN_VIVID_KODACHROME_MEAN_DIFF_LSB),
                    "Vivid400 and Chrome64 must have unmistakably distinct color signatures: mean_diff = {mean_diff:.2} LSB"
                );
            }
        }
    }
}

#[test]
fn test_all_10_film_stocks_pairwise_distinct_natural_bounds_and_layer_invariance() {
    use crate::{
        cpu_reference::cpu_grade_rgb_reference,
        scopes::{
            AwbAlgorithm, SyntheticScenePreset, compute_frame_scopes, generate_synthetic_rgb_frame,
        },
    };

    const W: u32 = 48;
    const H: u32 = 32;
    const MIN_NATURAL_MEAN_IRE: f32 = 25.0;
    const MAX_NATURAL_MEAN_IRE: f32 = 65.0;
    const MAX_NATURAL_CLIP_RATIO: f32 = 0.25;

    let frame = generate_synthetic_rgb_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        W,
        H,
        400,
        1.0 / 125.0,
        1.2,
        0.0,
    );

    let stocks = FilmStockId::all();
    let mut graded_frames: Vec<(FilmStockId, Vec<u8>)> = Vec::with_capacity(stocks.len());

    for &stock in stocks {
        let preset = preset_for_stock(stock);
        let recipe = &preset.recipe;
        assert_preset_natural_bounds_and_layer_invariance(stock, recipe);

        let mut clean_recipe = recipe.for_rgb_input();
        clean_recipe.grain_amount = 0.0;
        let graded = cpu_grade_rgb_reference(&frame, W, H, &clean_recipe, Some(stock));

        let mut neutral_ev_recipe = clean_recipe;
        neutral_ev_recipe.exposure_compensation = 0.0;
        let neutral_ev_graded =
            cpu_grade_rgb_reference(&frame, W, H, &neutral_ev_recipe, Some(stock));
        let scopes =
            compute_frame_scopes(&neutral_ev_graded, W, H, AwbAlgorithm::WeightedGrayWorld)
                .expect("compute_frame_scopes should succeed");
        assert!(
            (MIN_NATURAL_MEAN_IRE..=MAX_NATURAL_MEAN_IRE).contains(&scopes.mean_luma_ire),
            "{stock:?} mean_luma_ire {} outside natural [{MIN_NATURAL_MEAN_IRE}, {MAX_NATURAL_MEAN_IRE}]",
            scopes.mean_luma_ire
        );
        assert!(
            scopes.shadow_clipping_ratio <= MAX_NATURAL_CLIP_RATIO,
            "{stock:?} shadow_clipping_ratio {} > {MAX_NATURAL_CLIP_RATIO}",
            scopes.shadow_clipping_ratio
        );
        assert!(
            scopes.highlight_clipping_ratio <= MAX_NATURAL_CLIP_RATIO,
            "{stock:?} highlight_clipping_ratio {} > {MAX_NATURAL_CLIP_RATIO}",
            scopes.highlight_clipping_ratio
        );

        graded_frames.push((stock, graded));
    }

    assert_pairwise_stock_distinctness(&graded_frames);
}

#[test]
fn test_all_presets_explanations_and_analog_chemistry_invariants() {
    const MAX_BUILTIN_EXPLANATION_CHARS: usize = 96;
    const COLOR_FILM_STOCKS: [FilmStockId; 8] = [
        FilmStockId::NostalgicSun,
        FilmStockId::Golden200,
        FilmStockId::StreetNeg,
        FilmStockId::Vivid400,
        FilmStockId::Chrome64,
        FilmStockId::SundayMorning,
        FilmStockId::Tungsten800T,
        FilmStockId::CompactCcd,
    ];
    const MONO_FILM_STOCKS: [FilmStockId; 3] = [
        FilmStockId::IronAndSilver,
        FilmStockId::ClassicBw,
        FilmStockId::FadedNewsprint,
    ];

    for &stock in FilmStockId::all() {
        let expected_explanation = stock.explanation();
        let char_count = expected_explanation.chars().count();
        assert_ne!(expected_explanation.trim(), "");
        assert!(expected_explanation.ends_with('.'));
        assert!(
            char_count <= MAX_BUILTIN_EXPLANATION_CHARS,
            "{stock:?} explanation length {char_count} exceeds {MAX_BUILTIN_EXPLANATION_CHARS}: '{expected_explanation}'"
        );
        assert!(
            !expected_explanation.contains("...") && !expected_explanation.contains('…'),
            "{stock:?} explanation must not contain ellipsis truncation: '{expected_explanation}'"
        );
        assert!(
            !expected_explanation.contains("ISO "),
            "{stock:?} explanation must omit redundant 'ISO NNN' prefix: '{expected_explanation}'"
        );

        let preset = preset_for_stock(stock);
        assert_eq!(preset.explanation(), expected_explanation);
        assert_eq!(preset.recipe.description, expected_explanation);
        assert_eq!(preset.recipe.explanation(), expected_explanation);
        assert_eq!(
            preset.recipe.extract_film_sim().description,
            expected_explanation
        );

        let mut blank_desc_preset = preset;
        blank_desc_preset.recipe.description = "   ".to_string();
        assert_eq!(
            blank_desc_preset.explanation(),
            blank_desc_preset.characteristic_summary
        );
    }

    for stock in COLOR_FILM_STOCKS {
        let corr = preset_for_stock(stock).recipe.grain_color_correlation;
        assert!(
            corr > 0.0 && corr < 1.0,
            "{stock:?} must model chromogenic dye-cloud grain_color_correlation in (0, 1), got {corr}"
        );
    }
    for stock in MONO_FILM_STOCKS {
        let preset = preset_for_stock(stock);
        assert_eq!(
            preset.category,
            FilmStockCategory::BlackAndWhite,
            "{stock:?} must use BlackAndWhite category"
        );
        let corr = preset.recipe.grain_color_correlation;
        assert!(
            (corr - 1.0).abs() <= f32::EPSILON,
            "{stock:?} monochrome grain_color_correlation must be 1.0, got {corr}"
        );
    }

    let iron = preset_for_stock(FilmStockId::IronAndSilver).recipe;
    assert_eq!(iron.darkroom_toner, DarkroomToner::Selenium);

    let newsprint = preset_for_stock(FilmStockId::FadedNewsprint).recipe;
    assert_eq!(newsprint.darkroom_toner, DarkroomToner::PlatinumPalladium);
    assert!(newsprint.split_shadow_saturation.abs() <= f32::EPSILON);
    assert!(newsprint.split_highlight_saturation.abs() <= f32::EPSILON);
    assert!((newsprint.contrast - 0.91).abs() <= f32::EPSILON);

    let tungsten = preset_for_stock(FilmStockId::Tungsten800T).recipe;
    assert!(tungsten.hd_shoulder < 0.0);

    let vivid = preset_for_stock(FilmStockId::Vivid400).recipe;
    assert!(vivid.hd_toe > 0.0);

    let golden = preset_for_stock(FilmStockId::Golden200).recipe;
    assert!(golden.halation_amount > 0.0);

    let classic_bw = preset_for_stock(FilmStockId::ClassicBw).recipe;
    assert!(classic_bw.sharpening > 0.0);
}
