// Unit tests for the `S7` & `S7b` video and 10-bit Log grading pipeline.

use super::*;
use crate::presets::FilmStockId;

#[test]
fn test_default_180_degree_shutter_denominator_matches_cinema_rule() {
    assert_eq!(default_180_degree_shutter_denominator(24), 48);
    assert_eq!(default_180_degree_shutter_denominator(30), 60);
    assert_eq!(default_180_degree_shutter_denominator(60), 120);
    assert_eq!(default_180_degree_shutter_denominator(0), 2);
}

#[test]
fn test_video_temporal_smoother_dampens_wb_and_ae_steps_and_advances_grain_seed() {
    let base = FilmRecipe {
        temperature: 5500.0,
        tint: 0.0,
        exposure_compensation: 0.0,
        grain_amount: 0.35,
        vignette_amount: 0.42,
        halation_amount: 0.28,
        time: 1.25,
        ..FilmRecipe::default()
    };

    let mut smoother = VideoTemporalSmoother::default();
    let frame_0 = smoother.smooth_frame_recipe(&base, [1.0, 1.0, 1.0], 0.0, 0);
    assert!((frame_0.exposure_compensation - 0.0).abs() < 1e-6);
    assert!((frame_0.vignette_amount - base.vignette_amount).abs() < 1e-6);
    assert!((frame_0.halation_amount - base.halation_amount).abs() < 1e-6);

    // Apply a sudden +1.0 EV step and warm WB step at frame 1.
    let frame_1 = smoother.smooth_frame_recipe(&base, [1.4, 1.0, 0.8], 1.0, 1);
    let frame_2 = smoother.smooth_frame_recipe(&base, [1.4, 1.0, 0.8], 1.0, 2);
    let frame_3 = smoother.smooth_frame_recipe(&base, [1.4, 1.0, 0.8], 1.0, 3);

    // EMA with alpha = 0.15 dampens the +1.0 EV step monotonically without jumping straight to 1.0.
    assert!(
        frame_1.exposure_compensation > 0.10 && frame_1.exposure_compensation < 0.20,
        "frame 1 EV should be ~0.15, got {}",
        frame_1.exposure_compensation
    );
    assert!(frame_2.exposure_compensation > frame_1.exposure_compensation);
    assert!(frame_3.exposure_compensation > frame_2.exposure_compensation);
    assert!(frame_3.exposure_compensation < 0.50);

    // Temperature shifts smoothly toward warmer Kelvin without jumping full span in 1 frame.
    assert!(frame_1.temperature > base.temperature);
    assert!(frame_2.temperature > frame_1.temperature);
    assert!(frame_3.temperature > frame_2.temperature);

    // Grain seed advances every frame while vignette and halation remain strictly locked.
    assert!((frame_0.time - frame_1.time).abs() > 1e-3);
    assert!((frame_1.time - frame_2.time).abs() > 1e-3);
    assert!((frame_2.time - frame_3.time).abs() > 1e-3);
    for frame in [&frame_1, &frame_2, &frame_3] {
        assert!((frame.vignette_amount - base.vignette_amount).abs() < 1e-6);
        assert!((frame.halation_amount - base.halation_amount).abs() < 1e-6);
    }
}

#[test]
fn test_grade_video_frame_rgb_advances_grain_pattern_per_frame() {
    let width = 16;
    let height = 16;
    let rgb = vec![128_u8; (width * height * 3) as usize];
    let recipe = FilmRecipe {
        grain_amount: 0.65,
        vignette_amount: 0.25,
        halation_amount: 0.15,
        ..FilmRecipe::default()
    };

    let graded_0 = grade_video_frame_rgb(
        &rgb,
        width,
        height,
        &recipe,
        Some(FilmStockId::ClassicBw),
        0,
    )
    .expect("frame 0 should grade");
    let graded_1 = grade_video_frame_rgb(
        &rgb,
        width,
        height,
        &recipe,
        Some(FilmStockId::ClassicBw),
        1,
    )
    .expect("frame 1 should grade");
    let graded_0_repeat = grade_video_frame_rgb(
        &rgb,
        width,
        height,
        &recipe,
        Some(FilmStockId::ClassicBw),
        0,
    )
    .expect("frame 0 repeat should grade deterministically");

    assert_eq!(graded_0, graded_0_repeat);
    assert_ne!(
        graded_0, graded_1,
        "consecutive video frames with active grain must have distinct per-frame grain patterns"
    );
}

#[test]
fn test_benchmark_video_grading_mode_measures_real_frames() {
    let mode = VideoModeSpec {
        width: 32,
        height: 18,
        fps: 24,
    };
    let report = benchmark_video_grading_mode(mode, &FilmRecipe::default(), 3)
        .expect("benchmark should succeed on valid mode");
    assert_eq!(report.mode, mode);
    assert!(report.avg_frame_ms >= 0.0);
    assert!((report.frame_budget_ms - (1000.0 / 24.0)).abs() < 1e-3);
    assert_eq!(
        report.sustainable,
        report.avg_frame_ms <= report.frame_budget_ms && report.dropped_frames == 0
    );

    let invalid = benchmark_video_grading_mode(
        VideoModeSpec {
            width: 0,
            height: 720,
            fps: 30,
        },
        &FilmRecipe::default(),
        2,
    );
    assert!(invalid.is_err());
}

#[test]
fn test_build_mp4_colr_box_10bit_rejects_8bit_and_encodes_valid_nclx() {
    let rejected_8bit = build_mp4_colr_box_10bit(LogTransferKind::AcesCctAp1, 8);
    assert!(
        rejected_8bit.is_err(),
        "8-bit Log encoding must be rejected by S7b"
    );

    let aces_box = build_mp4_colr_box_10bit(LogTransferKind::AcesCctAp1, 10)
        .expect("10-bit ACEScct colr box should succeed");
    assert_eq!(&aces_box[0..4], &19_u32.to_be_bytes());
    assert_eq!(&aces_box[4..8], b"colr");
    assert_eq!(&aces_box[8..12], b"nclx");
    // ISO/IEC 23091-2: ACES AP1 D60 + ACEScct have no CICP code point, so encode Unspecified (2).
    assert_eq!(u16::from_be_bytes([aces_box[12], aces_box[13]]), 2);
    assert_eq!(u16::from_be_bytes([aces_box[14], aces_box[15]]), 2);
    assert_eq!(u16::from_be_bytes([aces_box[16], aces_box[17]]), 2);
    assert_eq!(aces_box[18], 0x80);

    let hlg_box = build_mp4_colr_box_10bit(LogTransferKind::Hlg10Bt2020, 10)
        .expect("10-bit HLG10 colr box should succeed");
    assert_eq!(u16::from_be_bytes([hlg_box[12], hlg_box[13]]), 9);
    assert_eq!(u16::from_be_bytes([hlg_box[14], hlg_box[15]]), 18);
    assert_eq!(u16::from_be_bytes([hlg_box[16], hlg_box[17]]), 9);
    assert_eq!(hlg_box[18], 0x00);

    let apple_box = build_mp4_colr_box_10bit(LogTransferKind::AppleLogBt2020, 10)
        .expect("10-bit AppleLog colr box should succeed");
    assert_eq!(u16::from_be_bytes([apple_box[12], apple_box[13]]), 9);
    assert_eq!(u16::from_be_bytes([apple_box[14], apple_box[15]]), 2);
    assert_eq!(u16::from_be_bytes([apple_box[16], apple_box[17]]), 9);
    assert_eq!(apple_box[18], 0x80);
}

#[test]
fn test_develop_log_frame_10bit_to_graded_rgb8_matches_direct_linear_grade_and_preserves_input() {
    let width = 4_u32;
    let height = 4_u32;
    let pixel_count = (width * height) as usize;
    let mut linear_scene = Vec::with_capacity(pixel_count * 3);
    for idx in 0..pixel_count {
        #[expect(
            clippy::cast_precision_loss,
            reason = "small test pixel index fits losslessly in f32"
        )]
        let t = (idx as f32 + 1.0) / (pixel_count as f32 + 2.0);
        linear_scene.push(0.05 + 0.65 * t);
        linear_scene.push(0.10 + 0.50 * (1.0 - t));
        linear_scene.push(0.15 + 0.40 * t);
    }

    // Encode linear sRGB scene into 10-bit ACEScct AP1 code values.
    let log_rgb10 = encode_linear_srgb_to_aces_cct_10bit(&linear_scene);
    let original_log_snapshot = log_rgb10.clone();

    // Direct unbounded `SceneLinearRec2020` float plane of the same linear scene for RAW grading parity.
    let direct_rec2020: Vec<[f32; RGB_CHANNELS]> = linear_scene
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .map(|&px| crate::color_science::linear_srgb_to_rec2020(px))
        .collect();

    let recipe = FilmRecipe {
        contrast: 1.15,
        saturation: 1.10,
        shadow_lift: 0.05,
        highlight_rolloff: 0.15,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };

    let developed_from_log = develop_log_frame_10bit_to_graded_rgb8(
        &log_rgb10,
        width,
        height,
        LogTransferKind::AcesCctAp1,
        &recipe,
        Some(FilmStockId::NostalgicSun),
        0,
    )
    .expect("10-bit ACEScct log frame should develop");

    let prepared_raw_recipe = prepare_log_video_frame_recipe(&recipe, 0);
    let (direct_graded, _backend) =
        crate::pipeline::grading::grade_scene_rec2020_plane_owned_with_noise_or_fallback(
            direct_rec2020,
            width,
            height,
            &prepared_raw_recipe,
            None,
            Some(FilmStockId::NostalgicSun),
            None,
        );

    // Input 10-bit log slice must remain completely untouched.
    assert_eq!(log_rgb10, original_log_snapshot);
    assert_eq!(developed_from_log.len(), direct_graded.len());

    let max_diff = developed_from_log
        .iter()
        .zip(direct_graded.iter())
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap_or(0);
    assert!(
        max_diff <= 2,
        "10-bit ACEScct round-trip developed frame must match direct linear grading within 10-bit quantization tolerance (max_diff={max_diff})"
    );

    // Even when `recipe.log_mode == 1` (LOG_MODE_ENCODE, active when logRecordingEnabled is true),
    // developing a 10-bit Log frame into a positive SDR output must apply full film grading rather
    // than early-returning an ungraded log curve.
    let mut recipe_with_log_mode = recipe.clone();
    recipe_with_log_mode.log_mode = crate::recipe::SensorLogMode::FilmicLog2;
    let developed_with_log_mode = develop_log_frame_10bit_to_graded_rgb8(
        &log_rgb10,
        width,
        height,
        LogTransferKind::AcesCctAp1,
        &recipe_with_log_mode,
        Some(FilmStockId::NostalgicSun),
        0,
    )
    .expect("10-bit ACEScct log frame with log_mode=1 should develop");
    assert_eq!(developed_with_log_mode, developed_from_log);
}

#[test]
fn test_decode_apple_log_is_continuous_and_preserves_shadows() {
    // Zero / black level test: Apple Log encodes zero reflectance around p = 0.150479.
    // Below 0.150479, decode should evaluate smoothly to 0.0 without panic.
    let below_black = decode_apple_log_channel(0.10);
    assert!(below_black.abs() < f32::EPSILON);

    // At cut point (0.2085284), left and right branches must be continuous within epsilon.
    let left_of_cut = decode_apple_log_channel(0.2085);
    let right_of_cut = decode_apple_log_channel(0.2086);
    assert!((left_of_cut - right_of_cut).abs() < 1e-3);

    // Mid-gray and highlight values must be strictly monotonically increasing.
    let mid_gray = decode_apple_log_channel(0.488); // ~18% mid gray in Apple Log
    let high = decode_apple_log_channel(0.75);
    let specular = decode_apple_log_channel(1.0);
    assert!(left_of_cut > 0.0);
    assert!(mid_gray > left_of_cut);
    assert!(high > mid_gray);
    assert!(specular > high);
}

const TEST_IN_PLACE_WIDTH: u32 = 8;
const TEST_IN_PLACE_HEIGHT: u32 = 8;
const TEST_IN_PLACE_SEED: u64 = 42;
const TEST_INITIAL_SAMPLE_BYTE: u8 = 120;
const TEST_LOG_SAMPLE_VALID: u16 = 512;
const TEST_LOG_SAMPLE_OVERFLOW: u16 = 1024;

#[test]
fn test_grade_video_frame_rgb_in_place_matches_allocating_grade() {
    let width = TEST_IN_PLACE_WIDTH;
    let height = TEST_IN_PLACE_HEIGHT;
    let byte_count = (width * height * 3) as usize;
    let rgb = vec![TEST_INITIAL_SAMPLE_BYTE; byte_count];
    let recipe = FilmRecipe {
        contrast: 1.1,
        saturation: 1.05,
        grain_amount: 0.25,
        ..FilmRecipe::default()
    };

    let expected = grade_video_frame_rgb(
        &rgb,
        width,
        height,
        &recipe,
        Some(FilmStockId::Standard),
        TEST_IN_PLACE_SEED,
    )
    .expect("allocating grade should succeed");

    let mut in_place = rgb.clone();
    grade_video_frame_rgb_in_place(
        &mut in_place,
        width,
        height,
        &recipe,
        Some(FilmStockId::Standard),
        TEST_IN_PLACE_SEED,
    )
    .expect("in-place grade should succeed");

    assert_eq!(in_place, expected);

    // Error handling checks
    let mut bad_zero_w = rgb.clone();
    assert!(
        grade_video_frame_rgb_in_place(
            &mut bad_zero_w,
            0,
            height,
            &recipe,
            None,
            TEST_IN_PLACE_SEED
        )
        .is_err()
    );

    let mut bad_zero_h = rgb.clone();
    assert!(
        grade_video_frame_rgb_in_place(
            &mut bad_zero_h,
            width,
            0,
            &recipe,
            None,
            TEST_IN_PLACE_SEED
        )
        .is_err()
    );

    let mut bad_len = vec![TEST_INITIAL_SAMPLE_BYTE; byte_count - 1];
    assert!(
        grade_video_frame_rgb_in_place(
            &mut bad_len,
            width,
            height,
            &recipe,
            None,
            TEST_IN_PLACE_SEED
        )
        .is_err()
    );
}

#[test]
fn test_decode_log_frame_10bit_into_srgb8_validation_and_decoding() {
    let width = TEST_IN_PLACE_WIDTH;
    let height = TEST_IN_PLACE_HEIGHT;
    let pixel_count = (width * height) as usize;
    let sample_count = pixel_count * 3;
    let valid_log = vec![TEST_LOG_SAMPLE_VALID; sample_count];
    let mut out_srgb8 = Vec::new();

    // Zero dimensions error
    assert!(
        decode_log_frame_10bit_into_srgb8(
            &valid_log,
            0,
            height,
            LogTransferKind::AcesCctAp1,
            &mut out_srgb8
        )
        .is_err()
    );

    // Length mismatch error
    let short_log = vec![TEST_LOG_SAMPLE_VALID; sample_count - 1];
    assert!(
        decode_log_frame_10bit_into_srgb8(
            &short_log,
            width,
            height,
            LogTransferKind::AcesCctAp1,
            &mut out_srgb8
        )
        .is_err()
    );

    // Value > MAX_10BIT_CODE_VALUE (1023) error
    let mut overflow_log = valid_log.clone();
    overflow_log[0] = TEST_LOG_SAMPLE_OVERFLOW;
    assert!(
        decode_log_frame_10bit_into_srgb8(
            &overflow_log,
            width,
            height,
            LogTransferKind::AcesCctAp1,
            &mut out_srgb8
        )
        .is_err()
    );

    // Valid decoding across all three supported transfer curves
    for transfer in [
        LogTransferKind::AcesCctAp1,
        LogTransferKind::Hlg10Bt2020,
        LogTransferKind::AppleLogBt2020,
    ] {
        out_srgb8.clear();
        decode_log_frame_10bit_into_srgb8(&valid_log, width, height, transfer, &mut out_srgb8)
            .expect("valid log decode into srgb8 should succeed");
        assert_eq!(out_srgb8.len(), sample_count);
    }
}

#[test]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "test sweeps integer indices into f32 and u16 test codes"
)]
fn test_linear_srgb_lut_and_simd_log_decode_exact_parity() {
    let ref_quantize = |linear: f32| -> u8 {
        let display = crate::color_science::aces_cct::scene_linear_to_display_srgb(linear);
        (display * LUMINANCE_MAX).round() as u8
    };

    for &special in &[
        f32::NAN,
        f32::NEG_INFINITY,
        f32::INFINITY,
        -100.0,
        -1e-6,
        -0.0,
        0.0,
        1e-7,
        0.18,
        1.0,
        10.0,
        250.0,
        f32::MAX,
    ] {
        assert_eq!(
            linear_srgb_channel_to_u8(special),
            ref_quantize(special),
            "mismatch at special={special}"
        );
    }

    let one_bits: u32 = 1.0_f32.to_bits();
    let mut prev_bits = 0_u32;
    for target in 1..=u8::MAX {
        let mut lo = prev_bits;
        let mut hi = one_bits;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let rolled = f32::from_bits(mid);
            let lin = rolled / (1.0 - rolled).max(1.0e-7);
            if ref_quantize(lin) >= target {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        prev_bits = lo;
        for delta in -64_i32..=64_i32 {
            let rolled_bits = lo.saturating_add_signed(delta).min(one_bits);
            let rolled = f32::from_bits(rolled_bits);
            if rolled < 0.999_9 {
                let linear = rolled / (1.0 - rolled);
                assert_eq!(
                    linear_srgb_channel_to_u8(linear),
                    ref_quantize(linear),
                    "linear threshold mismatch near target={target}, delta={delta}, linear={linear}"
                );
            }
        }
    }

    for step in 0..=20_000usize {
        let t = (step as f32) / 20_000.0;
        let linear = (t * t * t) * 300.0;
        assert_eq!(
            linear_srgb_channel_to_u8(linear),
            ref_quantize(linear),
            "sweep mismatch at step={step}, linear={linear}"
        );
    }

    for transfer in [
        LogTransferKind::AcesCctAp1,
        LogTransferKind::Hlg10Bt2020,
        LogTransferKind::AppleLogBt2020,
    ] {
        let log_lut = build_log_decode_lut(transfer);
        let cached_lut = log_decode_lut(transfer);
        // Bit-exact: the cached LUT must be the very same table, not just close.
        assert!(
            cached_lut.len() == log_lut.len()
                && cached_lut
                    .iter()
                    .zip(log_lut.iter())
                    .all(|(cached, built)| cached.to_bits() == built.to_bits()),
            "cached LUT entries must match build_log_decode_lut bit-for-bit"
        );
        assert!(std::ptr::eq(cached_lut, log_decode_lut(transfer)));
        for &(w, h) in &[(1u32, 1u32), (7, 1), (8, 1), (9, 1), (11, 3), (131, 33)] {
            let n = (w * h) as usize;
            let log_rgb10: Vec<u16> = (0..n * RGB_CHANNELS)
                .map(|i| ((i * 73 + 19) % (usize::from(MAX_10BIT_CODE_VALUE) + 1)) as u16)
                .collect();
            let mut actual = Vec::new();
            decode_log_frame_10bit_into_srgb8(&log_rgb10, w, h, transfer, &mut actual)
                .expect("decode should succeed");
            let expected: Vec<u8> = log_rgb10
                .as_chunks::<RGB_CHANNELS>()
                .0
                .iter()
                .flat_map(|&px| decode_log_rgb10_pixel_to_srgb8(px, transfer, &log_lut))
                .collect();
            assert_eq!(
                actual, expected,
                "frame decode mismatch for {w}x{h} {transfer:?}"
            );
        }
    }
}

#[test]
#[expect(
    clippy::cast_possible_truncation,
    reason = "modulo MAX_10BIT_CODE_VALUE + 1 fits in u16"
)]
fn test_decode_log_frame_10bit_into_linear_rec2020_simd_scalar_parity() {
    const LINEAR_REC2020_SIMD_EPS: f32 = 1e-6;
    for transfer in [
        LogTransferKind::AcesCctAp1,
        LogTransferKind::Hlg10Bt2020,
        LogTransferKind::AppleLogBt2020,
    ] {
        let log_lut = build_log_decode_lut(transfer);
        for &(w, h) in &[(1u32, 1u32), (7, 1), (8, 1), (9, 1), (11, 3), (131, 33)] {
            let n = (w * h) as usize;
            let log_rgb10: Vec<u16> = (0..n * RGB_CHANNELS)
                .map(|i| ((i * 73 + 19) % (usize::from(MAX_10BIT_CODE_VALUE) + 1)) as u16)
                .collect();
            let mut actual_rec2020 = Vec::new();
            decode_log_frame_10bit_into_linear_rec2020(
                &log_rgb10,
                w,
                h,
                transfer,
                &mut actual_rec2020,
            )
            .expect("linear rec2020 decode should succeed");
            let expected_rec2020: Vec<[f32; RGB_CHANNELS]> = log_rgb10
                .as_chunks::<RGB_CHANNELS>()
                .0
                .iter()
                .map(|&px| decode_log_rgb10_pixel_to_linear_rec2020(px, transfer, &log_lut))
                .collect();
            for (px_a, px_e) in actual_rec2020.iter().zip(expected_rec2020.iter()) {
                for ch in 0..RGB_CHANNELS {
                    assert!(
                        (px_a[ch] - px_e[ch]).abs() <= LINEAR_REC2020_SIMD_EPS,
                        "linear rec2020 SIMD/scalar mismatch for {w}x{h} {transfer:?}: {px_a:?} vs {px_e:?}"
                    );
                }
            }
        }
    }
}
