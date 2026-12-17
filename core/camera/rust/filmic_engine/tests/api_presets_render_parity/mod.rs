//! DNG/Bayer/burst RAW development, spatial CPU reference, color matrix neutrality, and
//! 10-stock preview-vs-final render parity integration tests.

use filmic_engine::{
    api::{
        LiveViewfinderFrameRequest, develop_bayer_raw_bytes, develop_dng_bytes, develop_rgb_image,
        export_synthetic_raw_dng, get_default_recipe, inspect_raw_dng_bytes,
        merge_and_develop_burst_raw, render_live_viewfinder_frame,
    },
    constants::{
        GRAIN_REFERENCE_LONG_EDGE, JPEG_SOI_MARKER, LIVE_PREVIEW_NO_JPEG_QUALITY, RGB_CHANNELS,
    },
    cpu_reference::cpu_grade_rgb_reference,
    optics::{FramingAspectRatio, FramingMaskOpacity},
    presets::{FilmStockId, all_film_stock_presets, preset_for_stock},
    recipe::FilmRecipe,
    scopes::{SyntheticScenePreset, generate_synthetic_rgb_frame},
};

use super::{
    BMP_MAGIC, EXPECTED_PRESET_COUNT, MID_U8, SMALL_HEIGHT, SMALL_WIDTH, TEST_FOCUS_M, TEST_HEIGHT,
    TEST_ISO, TEST_QUALITY, TEST_SHUTTER_S, TEST_TIME_SEC, TEST_WIDTH,
    assert_thumbnail_matches_render,
};

const SPATIAL_CLARITY_TEST: f32 = 0.65;
const SPATIAL_HALATION_TEST: f32 = 0.70;
const SPATIAL_SHARPENING_TEST: f32 = 0.75;
const SUBTRACTIVE_SATURATION_TEST: f32 = 1.65;
const LIGHT_LEAK_INTENSITY_TEST: f32 = 0.55;
const MATRIX_ROW_SUM_TOLERANCE: f32 = 1e-3;
const NEUTRAL_WHITE_LUMA: f32 = 1.0;
const NEUTRAL_GRAY_LUMA: f32 = 0.5;
const BRIGHT_FRAME_U8: u8 = 230;
const GOLDEN_200_EXPECTED_HIGHLIGHT_HUE: f32 = 44.0;
const GOLDEN_200_EXPECTED_SHADOW_HUE: f32 = 42.0;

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
        Some(FilmStockId::Tungsten800T),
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
        vec![dng.clone(), dng.clone()],
        SMALL_WIDTH,
        SMALL_HEIGHT,
        recipe.clone(),
        Some(FilmStockId::Tungsten800T),
        TEST_QUALITY,
    )
    .expect("merge_and_develop_burst_raw should succeed");
    assert!(burst_res.dng_bytes.is_some());

    // Multi-resolution composite (e.g. wide + telephoto DNGs with different dimensions):
    let dng_other_res = export_synthetic_raw_dng(
        SyntheticScenePreset::ColorCheckerStudio,
        SMALL_WIDTH + 16,
        SMALL_HEIGHT + 12,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
    )
    .expect("export_synthetic_raw_dng other resolution should succeed");
    let multi_res = merge_and_develop_burst_raw(
        vec![dng, dng_other_res, burst_res.preview_bmp_bytes],
        SMALL_WIDTH,
        SMALL_HEIGHT,
        recipe.clone(),
        Some(FilmStockId::Tungsten800T),
        TEST_QUALITY,
    )
    .expect("multi-resolution / mixed-format composite should succeed");
    assert_eq!(multi_res.width, SMALL_WIDTH);
    assert_eq!(multi_res.height, SMALL_HEIGHT);
    assert_ne!(multi_res.jpeg_bytes.len(), 0);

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

fn assert_modified_recipe_changes_developed_and_cpu_reference(
    rgb: &[u8],
    base_jpeg_bytes: &[u8],
    base_cpu: &[u8],
    recipe: &FilmRecipe,
    label: &str,
) {
    let dev = develop_rgb_image(
        rgb.to_vec(),
        SMALL_WIDTH,
        SMALL_HEIGHT,
        recipe.clone(),
        None,
        TEST_QUALITY,
    )
    .unwrap_or_else(|e| panic!("{label} develop_rgb_image should succeed: {e}"));
    assert_ne!(dev.jpeg_bytes, base_jpeg_bytes);
    assert_ne!(
        cpu_grade_rgb_reference(rgb, SMALL_WIDTH, SMALL_HEIGHT, recipe, None),
        base_cpu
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
    assert_modified_recipe_changes_developed_and_cpu_reference(
        &rgb,
        &base_dev.jpeg_bytes,
        &base_cpu,
        &clarity_recipe,
        "clarity",
    );

    let mut halation_recipe = base_recipe.clone();
    halation_recipe.halation_amount = SPATIAL_HALATION_TEST;
    assert_modified_recipe_changes_developed_and_cpu_reference(
        &rgb,
        &base_dev.jpeg_bytes,
        &base_cpu,
        &halation_recipe,
        "halation",
    );

    let mut sharp_recipe = base_recipe.clone();
    sharp_recipe.sharpening = SPATIAL_SHARPENING_TEST;
    assert_modified_recipe_changes_developed_and_cpu_reference(
        &rgb,
        &base_dev.jpeg_bytes,
        &base_cpu,
        &sharp_recipe,
        "sharpening",
    );

    let mut subtractive_recipe = base_recipe.clone();
    subtractive_recipe.saturation = SUBTRACTIVE_SATURATION_TEST;
    assert_modified_recipe_changes_developed_and_cpu_reference(
        &rgb,
        &base_dev.jpeg_bytes,
        &base_cpu,
        &subtractive_recipe,
        "subtractive saturation",
    );

    let mut leak_recipe = base_recipe;
    leak_recipe.light_leak_intensity = LIGHT_LEAK_INTENSITY_TEST;
    assert_modified_recipe_changes_developed_and_cpu_reference(
        &rgb,
        &base_dev.jpeg_bytes,
        &base_cpu,
        &leak_recipe,
        "light leak",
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

fn assert_stock_rgb_and_dng_parity(
    stock_id: FilmStockId,
    scene: SyntheticScenePreset,
    ungraded_rgb: &[u8],
    synth_dng: &[u8],
    seed: f32,
) {
    let mut recipe = preset_for_stock(stock_id).recipe;
    recipe.time = seed;
    let vf_rgb = render_live_viewfinder_frame(LiveViewfinderFrameRequest {
        scene,
        width: TEST_WIDTH,
        height: TEST_HEIGHT,
        recipe: recipe.clone(),
        stock_id: Some(stock_id),
        iso: TEST_ISO,
        shutter_speed_s: TEST_SHUTTER_S,
        focus_distance_m: TEST_FOCUS_M,
        time_sec: seed,
        use_bayer_raw_pipeline: false,
    })
    .expect("render_live_viewfinder_frame rgb");
    let dev_rgb = develop_rgb_image(
        ungraded_rgb.to_vec(),
        TEST_WIDTH,
        TEST_HEIGHT,
        recipe.clone(),
        Some(stock_id),
        TEST_QUALITY,
    )
    .expect("develop_rgb_image for stock");
    assert_thumbnail_matches_render(
        &vf_rgb.graded_bmp_bytes,
        &dev_rgb.preview_bmp_bytes,
        &format!("RGB preview vs final render mismatch for {stock_id:?}"),
    );

    recipe.time = 0.0;
    let vf_raw = render_live_viewfinder_frame(LiveViewfinderFrameRequest {
        scene,
        width: TEST_WIDTH,
        height: TEST_HEIGHT,
        recipe: recipe.clone(),
        stock_id: Some(stock_id),
        iso: TEST_ISO,
        shutter_speed_s: TEST_SHUTTER_S,
        focus_distance_m: TEST_FOCUS_M,
        time_sec: 0.0,
        use_bayer_raw_pipeline: true,
    })
    .expect("render_live_viewfinder_frame raw");
    let dev_dng = develop_dng_bytes(synth_dng.to_vec(), recipe, Some(stock_id), TEST_QUALITY)
        .expect("develop_dng_bytes for stock");
    assert_thumbnail_matches_render(
        &vf_raw.graded_bmp_bytes,
        &dev_dng.preview_bmp_bytes,
        &format!("DNG preview vs final render mismatch for {stock_id:?}"),
    );
}

#[test]
fn test_all_10_film_stocks_preview_vs_final_render_and_grain_scale_parity() {
    const DETERMINISTIC_SEED: f32 = 0.375;
    const HI_RES_LONG_EDGE_W: u32 = 1440;
    const HI_RES_STRIP_H: u32 = 8;
    const EXPECTED_FRAMING_VARIANTS: usize = 13;
    const GRAIN_TEST_AMOUNT: f32 = 0.45;
    const GRAIN_TEST_ROUGHNESS: f32 = 0.55;

    assert_eq!(GRAIN_REFERENCE_LONG_EDGE.to_bits(), 1080.0_f32.to_bits());
    assert_eq!(FramingAspectRatio::all().len(), EXPECTED_FRAMING_VARIANTS);

    let scene = SyntheticScenePreset::ColorCheckerStudio;
    let ungraded_rgb = generate_synthetic_rgb_frame(
        scene,
        TEST_WIDTH,
        TEST_HEIGHT,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
        DETERMINISTIC_SEED,
    );
    let synth_dng = export_synthetic_raw_dng(
        scene,
        TEST_WIDTH,
        TEST_HEIGHT,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
    )
    .expect("export_synthetic_raw_dng for 10-stock parity");

    for &stock_id in FilmStockId::all() {
        assert_stock_rgb_and_dng_parity(
            stock_id,
            scene,
            &ungraded_rgb,
            &synth_dng,
            DETERMINISTIC_SEED,
        );
    }

    let bright_rgb = vec![BRIGHT_FRAME_U8; (SMALL_WIDTH * SMALL_HEIGHT) as usize * RGB_CHANNELS];
    let agx_recipe = get_default_recipe();
    let aces_out = cpu_grade_rgb_reference(
        &bright_rgb,
        SMALL_WIDTH,
        SMALL_HEIGHT,
        &FilmRecipe {
            tonemap_mode: filmic_engine::recipe::TonemapMode::Aces,
            ..agx_recipe.clone()
        },
        None,
    );
    let reinhard_out = cpu_grade_rgb_reference(
        &bright_rgb,
        SMALL_WIDTH,
        SMALL_HEIGHT,
        &FilmRecipe {
            tonemap_mode: filmic_engine::recipe::TonemapMode::Reinhard,
            ..agx_recipe.clone()
        },
        None,
    );
    assert_ne!(aces_out, reinhard_out);

    let hi_res_input = vec![MID_U8; (HI_RES_LONG_EDGE_W * HI_RES_STRIP_H) as usize * RGB_CHANNELS];
    let hi_res_graded = cpu_grade_rgb_reference(
        &hi_res_input,
        HI_RES_LONG_EDGE_W,
        HI_RES_STRIP_H,
        &FilmRecipe {
            grain_amount: GRAIN_TEST_AMOUNT,
            grain_roughness: GRAIN_TEST_ROUGHNESS,
            time: DETERMINISTIC_SEED,
            ..agx_recipe.clone()
        },
        None,
    );
    assert_ne!(hi_res_graded, hi_res_input);

    let wf_recipe = FilmRecipe {
        overlays: filmic_engine::MonitoringOverlays {
            waveform_enabled: true,
            ..filmic_engine::MonitoringOverlays::NONE
        },
        framing_mask: FramingAspectRatio::Ratio65x24,
        framing_mask_mode: FramingMaskOpacity::Solid100,
        ..agx_recipe
    };
    let wf_live_rgb = develop_rgb_image(
        ungraded_rgb,
        TEST_WIDTH,
        TEST_HEIGHT,
        wf_recipe,
        None,
        LIVE_PREVIEW_NO_JPEG_QUALITY,
    )
    .expect("waveform-only live develop_rgb_image");
    assert!(wf_live_rgb.preview_bmp_bytes.starts_with(&BMP_MAGIC));
}
