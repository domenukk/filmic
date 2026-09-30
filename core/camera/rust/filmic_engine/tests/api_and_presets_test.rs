//! Comprehensive integration tests for `api`, `presets`, and `scopes`.

use filmic_engine::{
    api::{
        calculate_frame_awb, compute_live_scopes, decode_recipe_deep_link,
        deserialize_recipe_from_json, develop_bayer_raw_bytes, develop_dng_bytes,
        develop_encoded_image_bytes, develop_rgb_image, encode_recipe_deep_link,
        evaluate_recipe_tone_curves, export_synthetic_raw_dng, filmic_engine_info,
        get_active_engine_recipe, get_default_recipe, get_film_stock_presets, get_preset_by_id,
        inspect_raw_dng_bytes, merge_and_develop_burst_raw, parse_custom_cube_lut,
        render_live_viewfinder_frame, sanitize_recipe, serialize_recipe_to_json,
        set_active_engine_recipe,
    },
    constants::{JPEG_SOI_MARKER, RGB_CHANNELS},
    cpu_reference::cpu_grade_rgb_reference,
    presets::{
        CubeLut3D, FilmStockId, LUT_TEXEL_COMPONENTS, SHADER_BUFFER_LUT_DIM,
        all_film_stock_presets, default_curve_sample_points, evaluate_channel_curve_scalar,
        evaluate_master_curve_scalar, get_preset_lut_33, preset_for_stock, sample_tone_curves,
    },
    recipe::FilmRecipe,
    scopes::{
        AwbAlgorithm, HISTOGRAM_BIN_COUNT, SyntheticScenePreset, WAVEFORM_COLUMN_COUNT,
        compute_awb_telemetry, compute_frame_scopes, encode_rgb_to_bmp,
        generate_synthetic_bayer_16bit_le, generate_synthetic_rgb_frame,
    },
};

const EXPECTED_PRESET_COUNT: usize = 10;
const EXPECTED_SCENE_COUNT: usize = 5;
const EXPECTED_COMPILED_KERNELS: u32 = 6;
const EXPECTED_EMBEDDED_LUTS: u32 = 7;
const TEST_WIDTH: u32 = 32;
const TEST_HEIGHT: u32 = 24;
const SMALL_WIDTH: u32 = 16;
const SMALL_HEIGHT: u32 = 16;
const STRIDE_WIDTH_1: u32 = 1;
const STRIDE_WIDTH_2: u32 = 2;
const STRIDE_WIDTH_3: u32 = 3;
const STRIDE_WIDTH_4: u32 = 4;
const STRIDE_HEIGHT: u32 = 3;
const BMP_MAGIC: [u8; 2] = *b"BM";
const TEST_QUALITY: u8 = 90;
const TEST_ISO: u32 = 400;
const TEST_SHUTTER_S: f32 = 0.008;
const TEST_FOCUS_M: f32 = 1.2;
const TEST_TIME_SEC: f32 = 0.25;
const TEST_PEAKING_SENSITIVITY: f32 = 0.85;
const PEAKING_COLOR_RED: i32 = 0;
const PEAKING_COLOR_GREEN: i32 = 1;
const PEAKING_COLOR_BLUE: i32 = 2;
const PEAKING_COLOR_AMBER: i32 = 3;
const LUT_SIZE_2: usize = 2;
const LUT_SIZE_3: usize = 3;
const EPSILON_F32: f32 = 1e-4;
const FULL_CLIP_RATIO_MIN: f32 = 0.99;
const MIN_BALANCED_LUMA_IRE: f32 = 25.0;
const MAX_BALANCED_SHADOW_CLIP: f32 = 0.25;
const MAX_U8: u8 = 255;
const MID_U8: u8 = 128;
const EXTREME_TEMP_K: f32 = 99_999.0;
const CLAMPED_MAX_TEMP_K: f32 = 12_000.0;
const EXTREME_TINT: f32 = -500.0;
const CLAMPED_MIN_TINT: f32 = -100.0;
const SHORT_MATRIX_LEN: usize = 2;
const FULL_MATRIX_LEN: usize = 16;
const CURVE_TOE_TEST: f32 = 0.25;
const CURVE_SHOULDER_TEST: f32 = 0.30;
const CURVE_MID_INPUT: f32 = 0.5;
const SPATIAL_CLARITY_TEST: f32 = 0.65;
const SPATIAL_HALATION_TEST: f32 = 0.70;
const SPATIAL_SHARPENING_TEST: f32 = 0.75;
const SUBTRACTIVE_SATURATION_TEST: f32 = 1.65;
const LIGHT_LEAK_INTENSITY_TEST: f32 = 0.55;
const MATRIX_ROW_SUM_TOLERANCE: f32 = 1e-3;
const NEUTRAL_WHITE_LUMA: f32 = 1.0;
const NEUTRAL_GRAY_LUMA: f32 = 0.5;
const BRIGHT_FRAME_U8: u8 = 230;
const GOLDEN_200_EXPECTED_HIGHLIGHT_HUE: f32 = 48.0;
const GOLDEN_200_EXPECTED_SHADOW_HUE: f32 = 38.0;

// Tetrahedral coordinates covering all 6 sub-tetrahedra inside a unit cube cell:
// T1: fx > fy > fz
const TETRA_1: [f32; 3] = [0.8, 0.5, 0.2];
// T2: fx > fz >= fy
const TETRA_2: [f32; 3] = [0.8, 0.2, 0.5];
// T3: fz >= fx > fy
const TETRA_3: [f32; 3] = [0.5, 0.2, 0.8];
// T4: fy >= fx > fz
const TETRA_4: [f32; 3] = [0.5, 0.8, 0.2];
// T5: fy >= fz > fx
const TETRA_5: [f32; 3] = [0.2, 0.8, 0.5];
// T6: fz > fy >= fx
const TETRA_6: [f32; 3] = [0.2, 0.5, 0.8];

const IDENTITY_2X2X2_CUBE: &str = r#"# Identity 2x2x2 LUT
TITLE "Identity2"
LUT_3D_SIZE 2
DOMAIN_MIN 0.0 0.0 0.0
DOMAIN_MAX 1.0 1.0 1.0
LUT_1D_SIZE 16
0.0 0.0 0.0
1.0 0.0 0.0
0.0 1.0 0.0
1.0 1.0 0.0
0.0 0.0 1.0
1.0 0.0 1.0
0.0 1.0 1.0
1.0 1.0 1.0
"#;

#[test]
fn test_presets_and_cube_lut_tetrahedral_resampling_and_errors() {
    let presets = all_film_stock_presets();
    assert_eq!(presets.len(), EXPECTED_PRESET_COUNT);
    assert_eq!(FilmStockId::all().len(), EXPECTED_PRESET_COUNT);

    for &stock_id in FilmStockId::all() {
        let preset = preset_for_stock(stock_id);
        assert_eq!(preset.id, stock_id);
        assert!(!preset.slug.is_empty());
        if preset.lut_asset_name.is_some() {
            let lut_data = get_preset_lut_33(stock_id).expect("Stock should have 33^3 LUT");
            assert_eq!(
                lut_data.len(),
                SHADER_BUFFER_LUT_DIM
                    * SHADER_BUFFER_LUT_DIM
                    * SHADER_BUFFER_LUT_DIM
                    * LUT_TEXEL_COMPONENTS
            );
        }
    }

    let lut = CubeLut3D::parse(IDENTITY_2X2X2_CUBE).expect("2x2x2 identity LUT should parse");
    assert_eq!(lut.title.as_deref(), Some("Identity2"));
    assert_eq!(lut.dimension, LUT_SIZE_2);

    // For an identity LUT on [0, 1]^3, all 6 tetrahedra must reconstruct [r, g, b] exactly!
    for &rgb in &[TETRA_1, TETRA_2, TETRA_3, TETRA_4, TETRA_5, TETRA_6] {
        let sampled = lut.sample_tetrahedral(rgb);
        assert!((sampled[0] - rgb[0]).abs() < EPSILON_F32);
        assert!((sampled[1] - rgb[1]).abs() < EPSILON_F32);
        assert!((sampled[2] - rgb[2]).abs() < EPSILON_F32);
    }

    // Resample to same dimension (fast clone) and to 3x3x3
    assert_eq!(
        lut.resample_rgba_floats(LUT_SIZE_2).len(),
        LUT_SIZE_2 * LUT_SIZE_2 * LUT_SIZE_2 * LUT_TEXEL_COMPONENTS
    );
    assert_eq!(
        lut.resample_rgba_floats(LUT_SIZE_3).len(),
        LUT_SIZE_3 * LUT_SIZE_3 * LUT_SIZE_3 * LUT_TEXEL_COMPONENTS
    );

    // Tone curve helpers
    let default_pts = default_curve_sample_points();
    let recipe = FilmRecipe {
        curves_toe_r: CURVE_TOE_TEST,
        curves_shoulder_r: CURVE_SHOULDER_TEST,
        ..FilmRecipe::default()
    };
    let curves = sample_tone_curves(&recipe, default_pts);
    assert_eq!(curves.x_axis.len(), default_pts as usize);
    let master_mid = evaluate_master_curve_scalar(CURVE_MID_INPUT, &recipe);
    let ch_mid = evaluate_channel_curve_scalar(master_mid, CURVE_TOE_TEST, CURVE_SHOULDER_TEST);
    assert!((0.0..=1.0).contains(&ch_mid));

    // Error paths in CubeLut3D::parse
    assert!(CubeLut3D::parse("LUT_3D_SIZE 1\n").is_err());
    assert!(CubeLut3D::parse("LUT_3D_SIZE 256\n").is_err());
    assert!(CubeLut3D::parse("LUT_3D_SIZE abc\n").is_err());
    assert!(CubeLut3D::parse("LUT_3D_SIZE 2\nDOMAIN_MIN 0.0 0.0\n").is_err());
    assert!(CubeLut3D::parse("0.0 0.0 0.0\n").is_err());
    assert!(CubeLut3D::parse("LUT_3D_SIZE 2\n0.0 0.0\n").is_err());
    assert!(CubeLut3D::parse("LUT_3D_SIZE 2\n0.0 xx 0.0\n").is_err());
    assert!(CubeLut3D::parse("LUT_3D_SIZE 2\n0.0 0.0 0.0\n").is_err());
}

#[test]
fn test_scopes_scenes_bmp_padding_and_awb() {
    let scenes = SyntheticScenePreset::all();
    assert_eq!(scenes.len(), EXPECTED_SCENE_COUNT);

    for &scene in scenes {
        assert!(!scene.title().is_empty());
        let rgb = generate_synthetic_rgb_frame(
            scene,
            TEST_WIDTH,
            TEST_HEIGHT,
            TEST_ISO,
            TEST_SHUTTER_S,
            TEST_FOCUS_M,
            TEST_TIME_SEC,
        );
        assert_eq!(
            rgb.len(),
            (TEST_WIDTH * TEST_HEIGHT) as usize * RGB_CHANNELS
        );
        let bayer = generate_synthetic_bayer_16bit_le(
            scene,
            SMALL_WIDTH,
            SMALL_HEIGHT,
            TEST_ISO,
            TEST_SHUTTER_S,
            TEST_FOCUS_M,
            TEST_TIME_SEC,
        );
        assert_eq!(
            bayer.len(),
            (SMALL_WIDTH * SMALL_HEIGHT) as usize * size_of::<u16>()
        );
    }

    // Verify BMP row-stride 4-byte alignment across widths 1, 2, 3, 4 and round-trip decode via `image`
    for width in [
        STRIDE_WIDTH_1,
        STRIDE_WIDTH_2,
        STRIDE_WIDTH_3,
        STRIDE_WIDTH_4,
    ] {
        let rgb = generate_synthetic_rgb_frame(
            SyntheticScenePreset::NeonNightStreet,
            width,
            STRIDE_HEIGHT,
            TEST_ISO,
            TEST_SHUTTER_S,
            TEST_FOCUS_M,
            0.0,
        );
        let bmp = encode_rgb_to_bmp(&rgb, width, STRIDE_HEIGHT);
        assert!(bmp.starts_with(&BMP_MAGIC));
        let decoded = image::load_from_memory(&bmp)
            .expect("BMP should decode via image crate")
            .to_rgb8();
        assert_eq!((decoded.width(), decoded.height()), (width, STRIDE_HEIGHT));
        assert_eq!(decoded.into_raw(), rgb);
    }

    // Scopes on all-black and all-white frames + error paths
    let black_rgb = vec![0u8; (SMALL_WIDTH * SMALL_HEIGHT) as usize * RGB_CHANNELS];
    let black_scopes = compute_frame_scopes(
        &black_rgb,
        SMALL_WIDTH,
        SMALL_HEIGHT,
        AwbAlgorithm::GrayWorld,
    )
    .expect("black scopes should succeed");
    assert_eq!(black_scopes.luma_histogram.len(), HISTOGRAM_BIN_COUNT);
    assert_eq!(black_scopes.waveform_columns.len(), SMALL_WIDTH as usize);
    assert!(black_scopes.shadow_clipping_ratio >= FULL_CLIP_RATIO_MIN);

    let white_rgb = vec![MAX_U8; (TEST_WIDTH * TEST_HEIGHT) as usize * RGB_CHANNELS];
    let white_scopes = compute_frame_scopes(
        &white_rgb,
        TEST_WIDTH,
        TEST_HEIGHT,
        AwbAlgorithm::WhitePatch,
    )
    .expect("white scopes should succeed");
    assert!(white_scopes.highlight_clipping_ratio >= FULL_CLIP_RATIO_MIN);

    assert!(compute_frame_scopes(&[], 0, SMALL_HEIGHT, AwbAlgorithm::GrayWorld).is_err());
    assert!(
        compute_frame_scopes(&[0u8], SMALL_WIDTH, SMALL_HEIGHT, AwbAlgorithm::GrayWorld).is_err()
    );

    for algo in [
        AwbAlgorithm::GrayWorld,
        AwbAlgorithm::WeightedGrayWorld,
        AwbAlgorithm::WhitePatch,
    ] {
        let awb = compute_awb_telemetry(&white_rgb, TEST_WIDTH, algo);
        assert!(awb.estimated_temperature_k > 0.0 && awb.estimated_tint.is_finite());
    }
}

#[test]
fn test_api_endpoints_recipes_deep_links_and_viewfinder() {
    let info = filmic_engine_info();
    assert_eq!(info.compiled_kernel_count, EXPECTED_COMPILED_KERNELS);
    assert_eq!(info.film_stock_count as usize, EXPECTED_PRESET_COUNT);
    assert_eq!(info.embedded_lut_count, EXPECTED_EMBEDDED_LUTS);

    let presets = get_film_stock_presets();
    assert_eq!(presets.len(), EXPECTED_PRESET_COUNT);
    let vivid = get_preset_by_id(FilmStockId::Vivid400);
    assert_eq!(vivid.id, FilmStockId::Vivid400);

    let mut unsanitized = get_default_recipe();
    unsanitized.temperature = EXTREME_TEMP_K;
    unsanitized.tint = EXTREME_TINT;
    unsanitized.color_matrix = vec![1.0; SHORT_MATRIX_LEN];
    let sanitized = sanitize_recipe(unsanitized);
    assert!((sanitized.temperature - CLAMPED_MAX_TEMP_K).abs() < EPSILON_F32);
    assert!((sanitized.tint - CLAMPED_MIN_TINT).abs() < EPSILON_F32);
    assert_eq!(sanitized.color_matrix.len(), FULL_MATRIX_LEN);

    let active = set_active_engine_recipe(vivid.recipe.clone());
    assert_eq!(get_active_engine_recipe().name, active.name);

    let json = serialize_recipe_to_json(vivid.recipe.clone()).expect("serialize_recipe_to_json");
    let from_json = deserialize_recipe_from_json(json).expect("deserialize_recipe_from_json");
    assert_eq!(from_json.name, vivid.recipe.name);
    assert!(deserialize_recipe_from_json("{bad_json".to_string()).is_err());

    let deep_link = encode_recipe_deep_link(vivid.recipe.clone()).expect("encode_recipe_deep_link");
    let from_link = decode_recipe_deep_link(deep_link).expect("decode_recipe_deep_link");
    assert_eq!(from_link.name, vivid.recipe.name);
    assert!(decode_recipe_deep_link("https://invalid".to_string()).is_err());
    assert!(decode_recipe_deep_link("filmic://recipe?json=%ZZ".to_string()).is_err());

    let lut_summary =
        parse_custom_cube_lut(IDENTITY_2X2X2_CUBE.to_string()).expect("parse_custom_cube_lut");
    assert_eq!(lut_summary.dimension as usize, LUT_SIZE_2);
    assert!(parse_custom_cube_lut("LUT_3D_SIZE 1\n".to_string()).is_err());

    let curves = evaluate_recipe_tone_curves(vivid.recipe.clone(), default_curve_sample_points());
    assert_eq!(
        curves.master_luma.len(),
        default_curve_sample_points() as usize
    );

    for peaking_color in [
        PEAKING_COLOR_RED,
        PEAKING_COLOR_GREEN,
        PEAKING_COLOR_BLUE,
        PEAKING_COLOR_AMBER,
    ] {
        let mut r = vivid.recipe.clone();
        r.zebra_stripes_enabled = true;
        r.peaking_sensitivity = TEST_PEAKING_SENSITIVITY;
        r.peaking_color = peaking_color;
        r.false_color_enabled = peaking_color == PEAKING_COLOR_AMBER;
        let vf = render_live_viewfinder_frame(
            SyntheticScenePreset::ColorCheckerStudio,
            SMALL_WIDTH,
            SMALL_HEIGHT,
            r,
            Some(FilmStockId::Vivid400),
            TEST_ISO,
            TEST_SHUTTER_S,
            TEST_FOCUS_M,
            TEST_TIME_SEC,
            peaking_color == PEAKING_COLOR_RED,
        )
        .expect("render_live_viewfinder_frame should succeed");
        assert!(vf.graded_bmp_bytes.starts_with(&BMP_MAGIC));
    }

    let chrome64 = get_preset_by_id(FilmStockId::Kodachrome64);
    let chrome_vf = render_live_viewfinder_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        TEST_WIDTH,
        TEST_HEIGHT,
        chrome64.recipe.clone(),
        Some(FilmStockId::Kodachrome64),
        chrome64.recipe.iso,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
        0.0,
        true,
    )
    .expect("Kodachrome64 Bayer RAW viewfinder should render");
    assert!(
        chrome_vf.scopes.mean_luma_ire >= MIN_BALANCED_LUMA_IRE,
        "Expected balanced mean luma IRE >= {MIN_BALANCED_LUMA_IRE}, got {}",
        chrome_vf.scopes.mean_luma_ire
    );
    assert!(
        chrome_vf.scopes.shadow_clipping_ratio <= MAX_BALANCED_SHADOW_CLIP,
        "Expected shadow clipping ratio <= {MAX_BALANCED_SHADOW_CLIP}, got {}",
        chrome_vf.scopes.shadow_clipping_ratio
    );
    assert!(
        render_live_viewfinder_frame(
            SyntheticScenePreset::ColorCheckerStudio,
            0,
            SMALL_HEIGHT,
            vivid.recipe,
            None,
            TEST_ISO,
            TEST_SHUTTER_S,
            TEST_FOCUS_M,
            0.0,
            false,
        )
        .is_err()
    );
}

#[test]
fn test_api_develop_rgb_and_encoded_image_bytes() {
    let recipe = get_default_recipe();
    let rgb = generate_synthetic_rgb_frame(
        SyntheticScenePreset::GoldenHourPortrait,
        SMALL_WIDTH,
        SMALL_HEIGHT,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
        0.0,
    );

    let awb = calculate_frame_awb(rgb.clone(), SMALL_WIDTH, AwbAlgorithm::WeightedGrayWorld);
    assert!(awb.estimated_temperature_k > 0.0);
    let scopes = compute_live_scopes(
        rgb.clone(),
        SMALL_WIDTH,
        SMALL_HEIGHT,
        AwbAlgorithm::WeightedGrayWorld,
    )
    .expect("compute_live_scopes should succeed");
    assert_eq!(
        scopes.waveform_columns.len(),
        WAVEFORM_COLUMN_COUNT.min(SMALL_WIDTH as usize)
    );

    let dev_rgb = develop_rgb_image(
        rgb,
        SMALL_WIDTH,
        SMALL_HEIGHT,
        recipe.clone(),
        Some(FilmStockId::Golden200),
        TEST_QUALITY,
    )
    .expect("develop_rgb_image should succeed");
    assert!(dev_rgb.jpeg_bytes.starts_with(&JPEG_SOI_MARKER));
    assert!(
        develop_rgb_image(vec![], 0, SMALL_HEIGHT, recipe.clone(), None, TEST_QUALITY).is_err()
    );
    assert!(
        develop_rgb_image(
            vec![0u8],
            SMALL_WIDTH,
            SMALL_HEIGHT,
            recipe.clone(),
            None,
            TEST_QUALITY
        )
        .is_err()
    );

    let dev_enc = develop_encoded_image_bytes(
        dev_rgb.jpeg_bytes,
        recipe.clone(),
        Some(FilmStockId::Golden200),
        TEST_QUALITY,
    )
    .expect("develop_encoded_image_bytes should succeed");
    assert!(dev_enc.jpeg_bytes.starts_with(&JPEG_SOI_MARKER));
    assert!(develop_encoded_image_bytes(b"bad".to_vec(), recipe, None, TEST_QUALITY).is_err());
}

#[test]
fn test_api_develop_dng_bayer_and_burst_raw() {
    let recipe = get_default_recipe();
    let dng = export_synthetic_raw_dng(
        SyntheticScenePreset::NeonNightStreet,
        SMALL_WIDTH,
        SMALL_HEIGHT,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
    )
    .expect("export_synthetic_raw_dng should succeed");
    let meta = inspect_raw_dng_bytes(dng.clone()).expect("inspect_raw_dng_bytes should succeed");
    assert_eq!((meta.width, meta.height), (SMALL_WIDTH, SMALL_HEIGHT));
    assert!(inspect_raw_dng_bytes(b"bad".to_vec()).is_err());

    let dev_dng = develop_dng_bytes(
        dng.clone(),
        recipe.clone(),
        Some(FilmStockId::Cinestill800T),
        TEST_QUALITY,
    )
    .expect("develop_dng_bytes should succeed");
    assert!(dev_dng.jpeg_bytes.starts_with(&JPEG_SOI_MARKER));
    assert!(develop_dng_bytes(b"bad".to_vec(), recipe.clone(), None, TEST_QUALITY).is_err());

    let bayer8 = vec![MID_U8; (SMALL_WIDTH * SMALL_HEIGHT) as usize];
    let dev_bayer = develop_bayer_raw_bytes(
        bayer8,
        SMALL_WIDTH,
        SMALL_HEIGHT,
        recipe.clone(),
        None,
        TEST_QUALITY,
        false,
    )
    .expect("develop_bayer_raw_bytes (8-bit, no DNG) should succeed");
    assert!(dev_bayer.dng_bytes.is_none());
    assert!(
        develop_bayer_raw_bytes(
            vec![],
            0,
            SMALL_HEIGHT,
            recipe.clone(),
            None,
            TEST_QUALITY,
            false
        )
        .is_err()
    );

    let burst_res = merge_and_develop_burst_raw(
        vec![dng.clone(), dng],
        SMALL_WIDTH,
        SMALL_HEIGHT,
        recipe.clone(),
        Some(FilmStockId::Cinestill800T),
        TEST_QUALITY,
    )
    .expect("merge_and_develop_burst_raw should succeed");
    assert!(burst_res.dng_bytes.is_some());
    assert!(
        merge_and_develop_burst_raw(
            vec![],
            SMALL_WIDTH,
            SMALL_HEIGHT,
            recipe,
            None,
            TEST_QUALITY
        )
        .is_err()
    );
}

#[test]
fn test_spatial_grading_subtractive_dye_and_light_leak_cpu_reference() {
    let rgb = generate_synthetic_rgb_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        SMALL_WIDTH,
        SMALL_HEIGHT,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
        TEST_TIME_SEC,
    );
    let base_recipe = get_default_recipe();
    let base_dev = develop_rgb_image(
        rgb.clone(),
        SMALL_WIDTH,
        SMALL_HEIGHT,
        base_recipe.clone(),
        None,
        TEST_QUALITY,
    )
    .expect("baseline develop_rgb_image should succeed");
    let base_cpu = cpu_grade_rgb_reference(&rgb, SMALL_WIDTH, SMALL_HEIGHT, &base_recipe, None);

    let mut clarity_recipe = base_recipe.clone();
    clarity_recipe.clarity = SPATIAL_CLARITY_TEST;
    let clarity_dev = develop_rgb_image(
        rgb.clone(),
        SMALL_WIDTH,
        SMALL_HEIGHT,
        clarity_recipe.clone(),
        None,
        TEST_QUALITY,
    )
    .expect("clarity develop_rgb_image should succeed");
    assert_ne!(clarity_dev.jpeg_bytes, base_dev.jpeg_bytes);
    assert_ne!(
        cpu_grade_rgb_reference(&rgb, SMALL_WIDTH, SMALL_HEIGHT, &clarity_recipe, None),
        base_cpu
    );

    let mut halation_recipe = base_recipe.clone();
    halation_recipe.halation_amount = SPATIAL_HALATION_TEST;
    let halation_dev = develop_rgb_image(
        rgb.clone(),
        SMALL_WIDTH,
        SMALL_HEIGHT,
        halation_recipe.clone(),
        None,
        TEST_QUALITY,
    )
    .expect("halation develop_rgb_image should succeed");
    assert_ne!(halation_dev.jpeg_bytes, base_dev.jpeg_bytes);
    assert_ne!(
        cpu_grade_rgb_reference(&rgb, SMALL_WIDTH, SMALL_HEIGHT, &halation_recipe, None),
        base_cpu
    );

    let mut sharp_recipe = base_recipe.clone();
    sharp_recipe.sharpening = SPATIAL_SHARPENING_TEST;
    let sharp_dev = develop_rgb_image(
        rgb.clone(),
        SMALL_WIDTH,
        SMALL_HEIGHT,
        sharp_recipe.clone(),
        None,
        TEST_QUALITY,
    )
    .expect("sharpening develop_rgb_image should succeed");
    assert_ne!(sharp_dev.jpeg_bytes, base_dev.jpeg_bytes);
    assert_ne!(
        cpu_grade_rgb_reference(&rgb, SMALL_WIDTH, SMALL_HEIGHT, &sharp_recipe, None),
        base_cpu
    );

    let mut subtractive_recipe = base_recipe.clone();
    subtractive_recipe.saturation = SUBTRACTIVE_SATURATION_TEST;
    let subtractive_dev = develop_rgb_image(
        rgb.clone(),
        SMALL_WIDTH,
        SMALL_HEIGHT,
        subtractive_recipe.clone(),
        None,
        TEST_QUALITY,
    )
    .expect("subtractive saturation develop_rgb_image should succeed");
    assert_ne!(subtractive_dev.jpeg_bytes, base_dev.jpeg_bytes);
    assert_ne!(
        cpu_grade_rgb_reference(&rgb, SMALL_WIDTH, SMALL_HEIGHT, &subtractive_recipe, None),
        base_cpu
    );

    let mut leak_recipe = base_recipe;
    leak_recipe.light_leak_intensity = LIGHT_LEAK_INTENSITY_TEST;
    let leak_dev = develop_rgb_image(
        rgb.clone(),
        SMALL_WIDTH,
        SMALL_HEIGHT,
        leak_recipe.clone(),
        None,
        TEST_QUALITY,
    )
    .expect("light leak develop_rgb_image should succeed");
    assert_ne!(leak_dev.jpeg_bytes, base_dev.jpeg_bytes);
    assert_ne!(
        cpu_grade_rgb_reference(&rgb, SMALL_WIDTH, SMALL_HEIGHT, &leak_recipe, None),
        base_cpu
    );
}

#[test]
fn test_all_preset_color_matrices_neutral_preservation_and_golden_warmth() {
    let presets = all_film_stock_presets();
    assert_eq!(presets.len(), EXPECTED_PRESET_COUNT);

    for preset in &presets {
        let mat = preset.recipe.color_matrix_array();
        for row in 0..RGB_CHANNELS {
            let row_offset = row * 4;
            let sum = mat[row_offset] + mat[row_offset + 1] + mat[row_offset + 2];
            assert!(
                (sum - 1.0).abs() < MATRIX_ROW_SUM_TOLERANCE,
                "Preset {:?} row {} sum is {} (expected 1.0 ± {})",
                preset.id,
                row,
                sum,
                MATRIX_ROW_SUM_TOLERANCE
            );
        }

        // Test that neutral white and neutral gray maintain equal R, G, B after 3x3 matrix transform.
        for &luma in &[NEUTRAL_GRAY_LUMA, NEUTRAL_WHITE_LUMA] {
            let r_out = mat[0] * luma + mat[1] * luma + mat[2] * luma;
            let g_out = mat[4] * luma + mat[5] * luma + mat[6] * luma;
            let b_out = mat[8] * luma + mat[9] * luma + mat[10] * luma;

            assert!(
                (r_out - luma).abs() < MATRIX_ROW_SUM_TOLERANCE,
                "Preset {:?} neutral luma {} R output was {} (not neutral)",
                preset.id,
                luma,
                r_out
            );
            assert!(
                (g_out - luma).abs() < MATRIX_ROW_SUM_TOLERANCE,
                "Preset {:?} neutral luma {} G output was {} (not neutral)",
                preset.id,
                luma,
                g_out
            );
            assert!(
                (b_out - luma).abs() < MATRIX_ROW_SUM_TOLERANCE,
                "Preset {:?} neutral luma {} B output was {} (not neutral)",
                preset.id,
                luma,
                b_out
            );
        }
    }

    // Inspect Golden 200 specifically.
    let golden = preset_for_stock(FilmStockId::Golden200);
    assert!(
        (golden.recipe.split_highlight_hue - GOLDEN_200_EXPECTED_HIGHLIGHT_HUE).abs()
            < MATRIX_ROW_SUM_TOLERANCE
    );
    assert!(
        (golden.recipe.split_shadow_hue - GOLDEN_200_EXPECTED_SHADOW_HUE).abs()
            < MATRIX_ROW_SUM_TOLERANCE
    );

    // Run CPU reference grading on bright warm highlights with Golden 200
    // and verify golden warmth (R > B).
    let bright_frame =
        vec![BRIGHT_FRAME_U8; SMALL_WIDTH as usize * SMALL_HEIGHT as usize * RGB_CHANNELS];
    let graded = cpu_grade_rgb_reference(
        &bright_frame,
        SMALL_WIDTH,
        SMALL_HEIGHT,
        &golden.recipe,
        None,
    );
    let sample_r = graded[0];
    let sample_b = graded[2];
    assert!(
        sample_r > sample_b,
        "Golden 200 must exhibit warm highlights (R > B), got R={sample_r}, B={sample_b}"
    );
}
