use super::*;
use crate::{constants::RGB_CHANNELS, video_pipeline::encode_linear_srgb_to_aces_cct_10bit};

const TEST_WIDTH: u32 = 4;
const TEST_HEIGHT: u32 = 4;
const TEST_FPS_24: u32 = 24;
const TEST_FPS_30: u32 = 30;
const TEST_FPS_60: u32 = 60;
const EXPECTED_DENOM_24: u32 = 48;
const EXPECTED_DENOM_30: u32 = 60;
const EXPECTED_DENOM_60: u32 = 120;
const TEST_SAMPLE_FRAMES: u32 = 2;
const INVALID_CODE_VALUE: u16 = 1024;
const VALID_MID_CODE_VALUE: u16 = 512;
const VALID_BIT_DEPTH_10: u8 = 10;
const INVALID_BIT_DEPTH_8: u8 = 8;
const MID_GRAY_U8: u8 = 128;
const TEST_GRAIN_AMOUNT: f32 = 0.45;
const WARM_WB_GAINS: [f32; 3] = [1.25, 1.0, 0.85];
const STEP_EV_DELTA: f32 = 0.5;

#[test]
fn test_hardware_log_source_mapping_and_conversion() {
    assert_eq!(
        HardwareLogSource::FilmicLogFromRaw
            .to_log_transfer_kind()
            .expect("raw to transfer"),
        LogTransferKind::AcesCctAp1
    );
    assert_eq!(
        HardwareLogSource::Hlg10
            .to_log_transfer_kind()
            .expect("hlg10 to transfer"),
        LogTransferKind::Hlg10Bt2020
    );
    assert_eq!(
        HardwareLogSource::AppleLog
            .to_log_transfer_kind()
            .expect("apple to transfer"),
        LogTransferKind::AppleLogBt2020
    );
    assert!(HardwareLogSource::None.to_log_transfer_kind().is_err());

    assert_eq!(
        HardwareLogSource::from(LogTransferKind::AcesCctAp1),
        HardwareLogSource::FilmicLogFromRaw
    );
    assert_eq!(
        HardwareLogSource::from(LogTransferKind::Hlg10Bt2020),
        HardwareLogSource::Hlg10
    );
    assert_eq!(
        HardwareLogSource::from(LogTransferKind::AppleLogBt2020),
        HardwareLogSource::AppleLog
    );
}

#[test]
fn test_develop_log_video_frame_success_and_validations() {
    let pixel_count = (TEST_WIDTH * TEST_HEIGHT) as usize;
    let mut linear = Vec::with_capacity(pixel_count * RGB_CHANNELS);
    for idx in 0..pixel_count {
        #[expect(
            clippy::cast_precision_loss,
            reason = "small test pixel index fits losslessly in f32"
        )]
        let t = (idx as f32 + 1.0) / (pixel_count as f32 + 2.0);
        linear.push(0.1 + 0.8 * t);
        linear.push(0.2 + 0.6 * (1.0 - t));
        linear.push(0.3 + 0.5 * t);
    }

    let log_frame = encode_linear_srgb_to_aces_cct_10bit(&linear);
    let recipe = FilmRecipe::default();

    let developed = develop_log_video_frame(
        log_frame.clone(),
        TEST_WIDTH,
        TEST_HEIGHT,
        recipe.clone(),
        HardwareLogSource::FilmicLogFromRaw,
    )
    .expect("log video frame should develop into graded rgb8");

    assert_eq!(developed.len(), pixel_count * RGB_CHANNELS);

    // Validation: None source fails
    let err_none = develop_log_video_frame(
        log_frame.clone(),
        TEST_WIDTH,
        TEST_HEIGHT,
        recipe.clone(),
        HardwareLogSource::None,
    );
    assert!(err_none.is_err());

    // Validation: zero width fails
    let err_zero = develop_log_video_frame(
        log_frame.clone(),
        0,
        TEST_HEIGHT,
        recipe.clone(),
        HardwareLogSource::FilmicLogFromRaw,
    );
    assert!(err_zero.is_err());

    // Validation: wrong buffer length fails
    let err_len = develop_log_video_frame(
        vec![VALID_MID_CODE_VALUE; 10],
        TEST_WIDTH,
        TEST_HEIGHT,
        recipe.clone(),
        HardwareLogSource::FilmicLogFromRaw,
    );
    assert!(err_len.is_err());

    // Validation: code value exceeding 1023 fails
    let mut overflow_frame = log_frame;
    overflow_frame[0] = INVALID_CODE_VALUE;
    let err_overflow = develop_log_video_frame(
        overflow_frame,
        TEST_WIDTH,
        TEST_HEIGHT,
        recipe,
        HardwareLogSource::FilmicLogFromRaw,
    );
    assert!(err_overflow.is_err());
}

#[test]
fn test_video_pipeline_api_entrypoints_shutter_smoothing_grading_benchmark_and_colr() {
    assert_eq!(
        default_180_degree_shutter_for_fps(TEST_FPS_24),
        EXPECTED_DENOM_24
    );
    assert_eq!(
        default_180_degree_shutter_for_fps(TEST_FPS_30),
        EXPECTED_DENOM_30
    );
    assert_eq!(
        default_180_degree_shutter_for_fps(TEST_FPS_60),
        EXPECTED_DENOM_60
    );

    let seed_0 = next_video_grain_seed(0, 0);
    let seed_1 = next_video_grain_seed(0, 1);
    assert!((seed_0 - seed_1).abs() > f32::EPSILON);

    let mut smoother = VideoTemporalSmoother::default();
    let base_recipe = FilmRecipe {
        grain_amount: TEST_GRAIN_AMOUNT,
        ..FilmRecipe::default()
    };
    let smoothed_0 = prepare_smoothed_video_frame_recipe(
        &mut smoother,
        &base_recipe,
        NEUTRAL_WB_GAINS,
        NEUTRAL_EV_DELTA,
        0,
    );
    let smoothed_1 = prepare_smoothed_video_frame_recipe(
        &mut smoother,
        &base_recipe,
        WARM_WB_GAINS,
        STEP_EV_DELTA,
        1,
    );
    assert!(smoothed_1.exposure_compensation > smoothed_0.exposure_compensation);
    assert!(smoothed_1.temperature > smoothed_0.temperature);

    let pixel_count = (TEST_WIDTH * TEST_HEIGHT) as usize;
    let sdr_rgb = vec![MID_GRAY_U8; pixel_count * RGB_CHANNELS];
    let graded_0 = grade_sdr_video_frame(
        sdr_rgb.clone(),
        TEST_WIDTH,
        TEST_HEIGHT,
        base_recipe.clone(),
        Some(FilmStockId::ClassicBw),
        0,
    )
    .expect("frame 0 sdr grade");
    let graded_1 = grade_sdr_video_frame(
        sdr_rgb,
        TEST_WIDTH,
        TEST_HEIGHT,
        base_recipe.clone(),
        Some(FilmStockId::ClassicBw),
        1,
    )
    .expect("frame 1 sdr grade");
    assert_eq!(graded_0.len(), pixel_count * RGB_CHANNELS);
    assert_ne!(graded_0, graded_1);

    let bench = crate::video_pipeline::benchmark_video_grading_mode(
        VideoModeSpec {
            width: TEST_WIDTH,
            height: TEST_HEIGHT,
            fps: TEST_FPS_24,
        },
        &sanitize_recipe(base_recipe.clone()),
        TEST_SAMPLE_FRAMES,
    )
    .expect("engine benchmark should succeed");
    assert_eq!(bench.mode.width, TEST_WIDTH);
    assert_eq!(bench.mode.height, TEST_HEIGHT);
    assert_eq!(bench.mode.fps, TEST_FPS_24);
    assert!(bench.avg_frame_ms >= 0.0);

    let mut target = base_recipe.clone();
    target.exposure_compensation = 2.0;
    let linear_mid = lerp_film_recipe_with_easing(
        base_recipe.clone(),
        target.clone(),
        0.25,
        KeyframeEasing::Linear,
    );
    let ease_in_mid =
        lerp_film_recipe_with_easing(base_recipe, target, 0.25, KeyframeEasing::EaseIn);
    assert!((linear_mid.exposure_compensation - 0.5).abs() < 1.0e-5);
    assert!(ease_in_mid.exposure_compensation < linear_mid.exposure_compensation);
    assert!((evaluate_keyframe_easing(KeyframeEasing::Step, 0.5) - 0.0).abs() < 1.0e-6);
    assert!((evaluate_keyframe_easing(KeyframeEasing::Step, 1.0) - 1.0).abs() < 1.0e-6);
}

#[test]
fn test_video_pipeline_api_colr_box_and_xmp_sidecar() {
    for (src, expected_primaries, expected_trc, expected_matrix, expected_range) in [
        (HardwareLogSource::Hlg10, 9_u16, 18_u16, 9_u16, 0x00_u8),
        (
            HardwareLogSource::FilmicLogFromRaw,
            2_u16,
            2_u16,
            2_u16,
            0x80_u8,
        ),
        (HardwareLogSource::AppleLog, 9_u16, 2_u16, 9_u16, 0x80_u8),
    ] {
        let colr: Vec<u8> =
            build_10bit_mp4_colr_box(src, VALID_BIT_DEPTH_10).expect("10-bit colr box");
        assert_eq!(colr.len(), MP4_COLR_NCLX_BOX_LEN);
        assert_eq!(&colr[4..8], b"colr");
        assert_eq!(&colr[8..12], b"nclx");
        assert_eq!(u16::from_be_bytes([colr[12], colr[13]]), expected_primaries);
        assert_eq!(u16::from_be_bytes([colr[14], colr[15]]), expected_trc);
        assert_eq!(u16::from_be_bytes([colr[16], colr[17]]), expected_matrix);
        assert_eq!(colr[18], expected_range);
    }
    assert!(build_10bit_mp4_colr_box(HardwareLogSource::Hlg10, INVALID_BIT_DEPTH_8).is_err());
    assert!(build_10bit_mp4_colr_box(HardwareLogSource::None, VALID_BIT_DEPTH_10).is_err());

    let gps = crate::capture::gps::GpsCoordinates::new(47.3769, 8.5417, Some(408.0)).expect("gps");
    let xmp = build_video_recipe_xmp_sidecar_xml(
        r#"{"name":"A & <B> \"C\""}"#.to_string(),
        HardwareLogSource::Hlg10,
        3840,
        2160,
        24,
        10,
        Some(gps),
    )
    .expect("10-bit HLG XMP sidecar");
    assert!(xmp.contains(r#"filmic:LogSource="hlg10""#));
    assert!(xmp.contains(r#"filmic:BitDepth="10""#));
    assert!(xmp.contains(r#"filmic:Width="3840""#));
    assert!(xmp.contains(r#"filmic:Height="2160""#));
    assert!(xmp.contains(r#"filmic:Fps="24""#));
    assert!(xmp.contains(r#"filmic:GpsIso6709="+47.376900+008.541700+408.0/""#));
    assert!(xmp.contains(r"&amp; &lt;B&gt; \&quot;C\&quot;"));
    assert!(xmp.contains("&quot;name&quot;"));

    let sdr_xmp = build_video_recipe_xmp_sidecar_xml(
        "{}".to_string(),
        HardwareLogSource::None,
        1920,
        1080,
        30,
        8,
        None,
    )
    .expect("8-bit SDR XMP sidecar");
    assert!(sdr_xmp.contains(r#"filmic:LogSource="none""#));
    assert!(!sdr_xmp.contains("filmic:GpsIso6709"));

    // S7b violation: Log video requires >= 10-bit; any video requires >= 8-bit.
    assert!(
        build_video_recipe_xmp_sidecar_xml(
            "{}".to_string(),
            HardwareLogSource::AppleLog,
            1920,
            1080,
            24,
            8,
            None,
        )
        .is_err()
    );
    assert!(
        build_video_recipe_xmp_sidecar_xml(
            "{}".to_string(),
            HardwareLogSource::None,
            1920,
            1080,
            24,
            6,
            None,
        )
        .is_err()
    );

    let pixel_count = (TEST_WIDTH * TEST_HEIGHT) as usize;
    let base_recipe = FilmRecipe {
        grain_amount: TEST_GRAIN_AMOUNT,
        ..FilmRecipe::default()
    };
    let log_frame = vec![VALID_MID_CODE_VALUE; pixel_count * RGB_CHANNELS];
    let batch = develop_log_video_clip_frames(
        vec![log_frame.clone(), log_frame],
        TEST_WIDTH,
        TEST_HEIGHT,
        base_recipe,
        HardwareLogSource::AppleLog,
        Some(FilmStockId::Tungsten800T),
    )
    .expect("batch log clip frames should develop");
    assert_eq!(batch.len(), 2);
    assert_ne!(batch[0], batch[1]);
}

const FLAT_CLIP_FRAME_COUNT: u32 = 3;
const CUSTOM_EXPOSURE_EV: f32 = 1.6;
const CUSTOM_TEMPERATURE_K: f32 = 7600.0;

#[test]
fn test_develop_log_video_clip_frames_flat_preserves_custom_recipe_and_matches_batch() {
    let samples_per_frame = (TEST_WIDTH * TEST_HEIGHT) as usize * RGB_CHANNELS;
    let mut frames_vec = Vec::with_capacity(FLAT_CLIP_FRAME_COUNT as usize);
    let mut frames_flat = Vec::with_capacity(samples_per_frame * FLAT_CLIP_FRAME_COUNT as usize);
    for frame_idx in 0..FLAT_CLIP_FRAME_COUNT {
        let frame = build_synthetic_10bit_log_frame_samples(TEST_WIDTH, TEST_HEIGHT, frame_idx);
        frames_flat.extend_from_slice(&frame);
        frames_vec.push(frame);
    }

    let stock = FilmStockId::Golden200;
    let default_stock_recipe = crate::presets::preset_for_stock(stock).recipe;
    let custom_recipe = FilmRecipe {
        exposure_compensation: CUSTOM_EXPOSURE_EV,
        temperature: CUSTOM_TEMPERATURE_K,
        smart_awb: false,
        grain_amount: TEST_GRAIN_AMOUNT,
        ..default_stock_recipe.clone()
    };

    let flat_custom = develop_log_video_clip_frames_flat(
        frames_flat.clone(),
        FLAT_CLIP_FRAME_COUNT,
        TEST_WIDTH,
        TEST_HEIGHT,
        custom_recipe.clone(),
        HardwareLogSource::AppleLog,
        Some(stock),
    )
    .expect("flat custom log clip develop");

    let batch_custom: Vec<u8> = develop_log_video_clip_frames(
        frames_vec,
        TEST_WIDTH,
        TEST_HEIGHT,
        custom_recipe,
        HardwareLogSource::AppleLog,
        Some(stock),
    )
    .expect("batch custom log clip develop")
    .into_iter()
    .flatten()
    .collect();

    assert_eq!(
        flat_custom, batch_custom,
        "flat log clip develop must match develop_log_video_clip_frames bit-for-bit"
    );

    let flat_stock_default = develop_log_video_clip_frames_flat(
        frames_flat.clone(),
        FLAT_CLIP_FRAME_COUNT,
        TEST_WIDTH,
        TEST_HEIGHT,
        default_stock_recipe,
        HardwareLogSource::AppleLog,
        Some(stock),
    )
    .expect("flat default stock log clip develop");

    assert_ne!(
        flat_custom, flat_stock_default,
        "caller custom recipe tweaks must be preserved when stock_id is Some"
    );

    // Invalid inputs fail cleanly.
    assert!(
        develop_log_video_clip_frames_flat(
            frames_flat.clone(),
            0,
            TEST_WIDTH,
            TEST_HEIGHT,
            FilmRecipe::default(),
            HardwareLogSource::AppleLog,
            Some(stock),
        )
        .is_err()
    );
    assert!(
        develop_log_video_clip_frames_flat(
            frames_flat,
            FLAT_CLIP_FRAME_COUNT,
            TEST_WIDTH,
            TEST_HEIGHT,
            FilmRecipe::default(),
            HardwareLogSource::None,
            Some(stock),
        )
        .is_err()
    );
}
