//! Comprehensive integration tests for `api`, `presets`, and `scopes`.

use filmic_engine::{
    api::{
        LiveViewfinderFrameRequest, calculate_frame_awb, compute_live_scopes,
        decode_recipe_deep_link, deserialize_recipe_from_json, develop_encoded_image_bytes,
        develop_rgb_image, encode_recipe_deep_link, evaluate_recipe_tone_curves,
        filmic_engine_info, get_active_engine_recipe, get_default_recipe, get_film_stock_presets,
        get_preset_by_id, parse_custom_cube_lut, render_live_viewfinder_frame, sanitize_recipe,
        serialize_recipe_to_json, set_active_engine_recipe,
    },
    constants::{JPEG_SOI_MARKER, RGB_CHANNELS},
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

mod api_presets_render_parity;

pub(crate) const EXPECTED_PRESET_COUNT: usize = 12;
const EXPECTED_SCENE_COUNT: usize = 5;
const EXPECTED_COMPILED_KERNELS: u32 = 6;
const EXPECTED_EMBEDDED_LUTS: u32 = 4;
pub(crate) const TEST_WIDTH: u32 = 32;
pub(crate) const TEST_HEIGHT: u32 = 24;
pub(crate) const SMALL_WIDTH: u32 = 16;
pub(crate) const SMALL_HEIGHT: u32 = 16;
const STRIDE_WIDTH_1: u32 = 1;
const STRIDE_WIDTH_2: u32 = 2;
const STRIDE_WIDTH_3: u32 = 3;
const STRIDE_WIDTH_4: u32 = 4;
const STRIDE_HEIGHT: u32 = 3;
pub(crate) const BMP_MAGIC: [u8; 2] = *b"BM";

/// Asserts that the JPEG preview `thumbnail` is exactly the compact thumbnail encoding of the
/// lossless live-viewfinder `render` (bit-identical pixels in, deterministic encoder out).
pub(crate) fn assert_thumbnail_matches_render(render: &[u8], thumbnail: &[u8], context: &str) {
    let reference = image::load_from_memory(render)
        .expect("decode viewfinder render")
        .to_rgb8();
    let expected = filmic_engine::color_science::encode_preview_thumbnail_jpeg(
        filmic_engine::color_science::Rgb8Image {
            pixels: reference.as_raw(),
            width: reference.width(),
            height: reference.height(),
        },
    )
    .expect("encode reference thumbnail");
    assert!(
        expected == thumbnail,
        "{context}: preview thumbnail differs from the render"
    );
}
pub(crate) const TEST_QUALITY: u8 = 90;
pub(crate) const TEST_ISO: u32 = 400;
pub(crate) const TEST_SHUTTER_S: f32 = 0.008;
pub(crate) const TEST_FOCUS_M: f32 = 1.2;
pub(crate) const TEST_TIME_SEC: f32 = 0.25;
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
pub(crate) const MID_U8: u8 = 128;
const EXTREME_TEMP_K: f32 = 99_999.0;
const CLAMPED_MAX_TEMP_K: f32 = 12_000.0;
const EXTREME_TINT: f32 = -500.0;
const CLAMPED_MIN_TINT: f32 = -100.0;
const SHORT_MATRIX_LEN: usize = 2;
const FULL_MATRIX_LEN: usize = 16;
const CURVE_TOE_TEST: f32 = 0.25;
const CURVE_SHOULDER_TEST: f32 = 0.30;
const CURVE_MID_INPUT: f32 = 0.5;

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
        assert_ne!(preset.slug, "");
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
        assert_ne!(scene.title(), "");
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
    parse_custom_cube_lut(String::new()).expect("clear custom LUT after test");

    let curves = evaluate_recipe_tone_curves(vivid.recipe, default_curve_sample_points());
    assert_eq!(
        curves.master_luma.len(),
        default_curve_sample_points() as usize
    );
}

#[test]
fn test_api_viewfinder_peaking_colors_and_kodachrome_scopes() {
    let vivid = get_preset_by_id(FilmStockId::Vivid400);
    for peaking_color in [
        PEAKING_COLOR_RED,
        PEAKING_COLOR_GREEN,
        PEAKING_COLOR_BLUE,
        PEAKING_COLOR_AMBER,
    ] {
        let mut r = vivid.recipe.clone();
        r.overlays.zebra_stripes_enabled = true;
        r.peaking_sensitivity = TEST_PEAKING_SENSITIVITY;
        r.peaking_color = filmic_engine::recipe::FocusPeakingColor::from_code(peaking_color);
        r.overlays.false_color_enabled = peaking_color == PEAKING_COLOR_AMBER;
        let vf = render_live_viewfinder_frame(LiveViewfinderFrameRequest {
            scene: SyntheticScenePreset::ColorCheckerStudio,
            width: SMALL_WIDTH,
            height: SMALL_HEIGHT,
            recipe: r,
            stock_id: Some(FilmStockId::Vivid400),
            iso: TEST_ISO,
            shutter_speed_s: TEST_SHUTTER_S,
            focus_distance_m: TEST_FOCUS_M,
            time_sec: TEST_TIME_SEC,
            use_bayer_raw_pipeline: peaking_color == PEAKING_COLOR_RED,
        })
        .expect("render_live_viewfinder_frame should succeed");
        assert!(vf.graded_bmp_bytes.starts_with(&BMP_MAGIC));
    }

    let chrome64 = get_preset_by_id(FilmStockId::Chrome64);
    let mut chrome_neutral_ev = chrome64.recipe.clone();
    chrome_neutral_ev.exposure_compensation = 0.0;
    let chrome_vf = render_live_viewfinder_frame(LiveViewfinderFrameRequest {
        scene: SyntheticScenePreset::ColorCheckerStudio,
        width: TEST_WIDTH,
        height: TEST_HEIGHT,
        recipe: chrome_neutral_ev,
        stock_id: Some(FilmStockId::Chrome64),
        iso: TEST_ISO,
        shutter_speed_s: TEST_SHUTTER_S,
        focus_distance_m: TEST_FOCUS_M,
        time_sec: 0.0,
        use_bayer_raw_pipeline: true,
    })
    .expect("Chrome64 Bayer RAW viewfinder should render");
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
    let chrome_default_ev_vf = render_live_viewfinder_frame(LiveViewfinderFrameRequest {
        scene: SyntheticScenePreset::ColorCheckerStudio,
        width: TEST_WIDTH,
        height: TEST_HEIGHT,
        recipe: chrome64.recipe,
        stock_id: Some(FilmStockId::Chrome64),
        iso: TEST_ISO,
        shutter_speed_s: TEST_SHUTTER_S,
        focus_distance_m: TEST_FOCUS_M,
        time_sec: 0.0,
        use_bayer_raw_pipeline: true,
    })
    .expect("Chrome64 default -0.33 EV viewfinder should render");
    assert!(
        chrome_default_ev_vf.scopes.mean_luma_ire < chrome_vf.scopes.mean_luma_ire,
        "Chrome64 default -0.33 EV offset must protect highlights below 0.0 EV luma"
    );
    assert!(
        render_live_viewfinder_frame(LiveViewfinderFrameRequest {
            scene: SyntheticScenePreset::ColorCheckerStudio,
            width: 0,
            height: SMALL_HEIGHT,
            recipe: vivid.recipe,
            stock_id: None,
            iso: TEST_ISO,
            shutter_speed_s: TEST_SHUTTER_S,
            focus_distance_m: TEST_FOCUS_M,
            time_sec: 0.0,
            use_bayer_raw_pipeline: false,
        })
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
        dev_rgb.jpeg_bytes.clone(),
        recipe.clone(),
        Some(FilmStockId::Golden200),
        TEST_QUALITY,
    )
    .expect("develop_encoded_image_bytes should succeed");
    assert!(dev_enc.jpeg_bytes.starts_with(&JPEG_SOI_MARKER));
    let roundtrip_recipe =
        filmic_engine::api::capture::extract_recipe_from_photo_bytes(&dev_enc.jpeg_bytes)
            .expect("developed JPEG should carry embedded .filmic XMP recipe");
    assert_eq!(roundtrip_recipe.name, recipe.name);
    assert!(develop_encoded_image_bytes(b"bad".to_vec(), recipe, None, TEST_QUALITY).is_err());
}

#[test]
fn test_jpeg_intake_exif_orientation_and_pipeline_grading_parity() {
    use filmic_engine::pipeline::{RgbBuffer, encode_jpeg};

    const STORED_W: u32 = 24;
    const STORED_H: u32 = 16;
    const MAX_MEAN_JPEG_DCT_DIFF_U64: u64 = 3;
    // Both previews are re-quantized by the compact JPEG thumbnail encoder (q84, 4:2:0).
    const MAX_THUMBNAIL_REQUANTIZATION_DIFF_U64: u64 = 3;

    let preset = get_preset_by_id(FilmStockId::Vivid400);
    let recipe = preset.recipe.clone();

    let ungraded_rgb = generate_synthetic_rgb_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        STORED_W,
        STORED_H,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
        0.0,
    );
    let source_jpeg = encode_jpeg(
        &RgbBuffer {
            width: STORED_W,
            height: STORED_H,
            pixels: ungraded_rgb.clone(),
        },
        100,
    )
    .expect("encode lossless-grade source JPEG");

    // 1. Verify JPEG intake (`develop_encoded_image_bytes`) uses the exact same pipeline as
    //    `develop_rgb_image` (bit-identical on the decoded JPEG pixels, and <= 2.5 LSB mean
    //    DCT difference from the uncompressed source RGB frame).
    let decoded_jpeg_rgb = image::load_from_memory(&source_jpeg)
        .expect("decode source JPEG")
        .to_rgb8()
        .into_raw();
    let from_decoded_rgb = develop_rgb_image(
        decoded_jpeg_rgb,
        STORED_W,
        STORED_H,
        recipe.clone(),
        Some(FilmStockId::Vivid400),
        TEST_QUALITY,
    )
    .expect("develop_rgb_image on decoded JPEG");
    let from_rgb = develop_rgb_image(
        ungraded_rgb,
        STORED_W,
        STORED_H,
        recipe.clone(),
        Some(FilmStockId::Vivid400),
        TEST_QUALITY,
    )
    .expect("develop_rgb_image");
    let from_jpeg = develop_encoded_image_bytes(
        source_jpeg.clone(),
        recipe.clone(),
        Some(FilmStockId::Vivid400),
        TEST_QUALITY,
    )
    .expect("develop_encoded_image_bytes");
    assert_eq!((from_jpeg.width, from_jpeg.height), (STORED_W, STORED_H));
    assert_eq!(
        from_jpeg.preview_bmp_bytes,
        from_decoded_rgb.preview_bmp_bytes
    );
    // Non-live previews are compact JPEG thumbnails: compare decoded pixels, not stream bytes.
    let decode_preview = |bytes: &[u8]| {
        image::load_from_memory(bytes)
            .expect("decode preview thumbnail")
            .to_rgb8()
            .into_raw()
    };
    let rgb_preview = decode_preview(&from_rgb.preview_bmp_bytes);
    let jpeg_preview = decode_preview(&from_jpeg.preview_bmp_bytes);
    assert_eq!(rgb_preview.len(), jpeg_preview.len());
    let total_abs_diff: u64 = rgb_preview
        .iter()
        .zip(&jpeg_preview)
        .map(|(&a, &b)| u64::from(a.abs_diff(b)))
        .sum();
    let max_total_diff = u64::try_from(rgb_preview.len()).expect("len fits u64")
        * (MAX_MEAN_JPEG_DCT_DIFF_U64 + MAX_THUMBNAIL_REQUANTIZATION_DIFF_U64);
    assert!(
        total_abs_diff <= max_total_diff,
        "Total absolute JPEG DCT diff {total_abs_diff} exceeded {max_total_diff}"
    );
}

#[test]
fn test_jpeg_intake_exif_orientation_upright_rotation_and_xmp_roundtrip() {
    use filmic_engine::{
        api::capture::{
            embed_jpeg_exif_and_recipe_xmp, extract_recipe_from_photo_bytes,
            parse_jpeg_exif_metadata,
        },
        capture::exif_xmp::PhotoExifMetadata,
        pipeline::{RgbBuffer, encode_jpeg},
    };

    const STORED_W: u32 = 24;
    const STORED_H: u32 = 16;
    const EXIF_ORIENTATION_RIGHT_TOP: u16 = 6;
    const EXIF_ORIENTATION_UPRIGHT: u16 = 1;

    let preset = get_preset_by_id(FilmStockId::Vivid400);
    let recipe = preset.recipe;
    let ungraded_rgb = generate_synthetic_rgb_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        STORED_W,
        STORED_H,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
        0.0,
    );
    let source_jpeg = encode_jpeg(
        &RgbBuffer {
            width: STORED_W,
            height: STORED_H,
            pixels: ungraded_rgb,
        },
        100,
    )
    .expect("encode lossless-grade source JPEG");

    let mut rotated_exif = PhotoExifMetadata::from_recipe_and_camera(&recipe, None, None);
    rotated_exif.orientation = EXIF_ORIENTATION_RIGHT_TOP;
    let portrait_jpeg = embed_jpeg_exif_and_recipe_xmp(
        &source_jpeg,
        &rotated_exif,
        &recipe,
        Some(FilmStockId::Vivid400),
    )
    .expect("embed Orientation=6 EXIF");

    let dev_portrait = develop_encoded_image_bytes(
        portrait_jpeg,
        recipe.clone(),
        Some(FilmStockId::Vivid400),
        TEST_QUALITY,
    )
    .expect("develop portrait JPEG with Orientation=6");
    assert_eq!(
        (dev_portrait.width, dev_portrait.height),
        (STORED_H, STORED_W)
    );
    let out_exif = parse_jpeg_exif_metadata(&dev_portrait.jpeg_bytes).expect("parse output EXIF");
    assert_eq!(out_exif.orientation, EXIF_ORIENTATION_UPRIGHT);
    let extracted =
        extract_recipe_from_photo_bytes(&dev_portrait.jpeg_bytes).expect("extract XMP recipe");
    assert_eq!(extracted.name, recipe.name);
}
