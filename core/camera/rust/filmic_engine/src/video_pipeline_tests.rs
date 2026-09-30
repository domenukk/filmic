//! Unit tests for the `S7` & `S7b` video and 10-bit Log grading pipeline.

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
    assert_eq!(u16::from_be_bytes([aces_box[12], aces_box[13]]), 9);
    assert_eq!(u16::from_be_bytes([aces_box[14], aces_box[15]]), 16);
    assert_eq!(u16::from_be_bytes([aces_box[16], aces_box[17]]), 9);
    assert_eq!(aces_box[18], 0);

    let hlg_box = build_mp4_colr_box_10bit(LogTransferKind::Hlg10Bt2020, 10)
        .expect("10-bit HLG10 colr box should succeed");
    assert_eq!(u16::from_be_bytes([hlg_box[14], hlg_box[15]]), 18);

    let apple_box = build_mp4_colr_box_10bit(LogTransferKind::AppleLogBt2020, 10)
        .expect("10-bit AppleLog colr box should succeed");
    assert_eq!(u16::from_be_bytes([apple_box[14], apple_box[15]]), 2);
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

    // Direct 8-bit sRGB encoding of the same linear scene for direct grading comparison.
    let direct_srgb8: Vec<u8> = linear_scene
        .iter()
        .copied()
        .map(linear_srgb_channel_to_u8)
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

    let direct_graded = grade_video_frame_rgb(
        &direct_srgb8,
        width,
        height,
        &recipe,
        Some(FilmStockId::NostalgicSun),
        0,
    )
    .expect("direct scene frame should grade");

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
}
