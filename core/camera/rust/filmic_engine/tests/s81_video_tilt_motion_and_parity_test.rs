//! End-to-end video tilt/keystone homography, pre-grain animated Ken Burns crop/pan, and
//! cross-platform parity tests (`S81`) spanning Android `develop_decoded_frame_into_planes`
//! (SDR `YUV420` + 10-bit `HLG10` `P010`), Android retriever fallback `video_scratch`,
//! iOS/macOS C-ABI `filmic_video_develop_{begin,bgra,p010,end}`, and CLI `filmic video develop`.

mod s81_video_test_support;

use std::fs;

use filmic_engine::{
    cli::run_from_args,
    constants::{RGB_CHANNELS, RGBA_CHANNELS},
    cpu_reference::cpu_grade_rgb_reference,
    native_video_bridge::{
        develop_session::{NegativeTransfer, P010FramePlanes, VideoDevelopSession},
        grade_rgb_with_recipe_in_place,
    },
    presets::{FilmStockId, preset_for_stock},
    recipe::{ColorBalanceThreeWay, FilmRecipe, LocalAdjustmentLayer, LocalMaskKind},
    video_pipeline::{
        KeyframeEasing, LogTransferKind, VideoFrameReframe, VideoGradeKeyframe,
        evaluate_video_timeline_for_frame, grade_video_frame_rgb_in_place, lerp_film_recipe,
        parse_video_timeline_from_json,
    },
};
use s81_video_test_support::{
    FRAME_END, FRAME_H, FRAME_MID, FRAME_START, FRAME_W, GROUND_REC2020, GROUND_RGB_U8,
    KEN_BURNS_FRAMES, LANDMARK_LUMA_THRESHOLD, MID_GREY_REC2020, MID_GREY_RGB_U8, SKY_REC2020,
    SKY_RGB_U8, ScratchDir, TOTAL_TIMELINE_FRAMES, WARM_GROUND_REC2020, WARM_GROUND_RGB_U8,
    WARM_SKY_REC2020, WARM_SKY_RGB_U8, bgra8_to_rgb8, build_checker_grid_rgb8,
    build_horizon_rec2020, build_horizon_rgb8, build_landmark_rec2020, build_landmark_rgb8,
    encode_timeline_recipe_json, mean_channel_spread, measure_horizon_tilt_dy,
    measure_interior_adjacent_grain_diff, measure_landmark_centroid_and_area,
    measure_vignette_center_to_corner_drop, min_corner_luma, neutral_video_recipe,
    rec2020_to_p010_bytes, rgb8_to_bgra8, row_luma_diff, run_c_abi_bgra_frames,
    run_c_abi_p010_frames, run_decoded_hlg10_p010_frame, run_decoded_sdr_frame,
};

const ROLL_NEG_DEG: f32 = -7.0;
const ROLL_ZERO_DEG: f32 = 0.0;
const ROLL_POS_DEG: f32 = 7.0;
const CLI_STATIC_HORIZON_DEG: &str = "6.0";
const CLI_STATIC_PITCH: &str = "0.30";
const CLI_STATIC_YAW: &str = "-0.28";
const KEYSTONE_PITCH_VAL: f32 = 0.34;
const KEYSTONE_YAW_VAL: f32 = -0.32;
const MIN_TILT_EDGE_DY_PX: f32 = 4.0;
const MAX_LEVEL_EDGE_DY_PX: f32 = 1.25;
const MAX_TILT_ASYMMETRY_PX: f32 = 2.5;
const MIN_SDR_CORNER_LUMA: f32 = 32.0;
const MIN_LOG_CORNER_LUMA: f32 = 28.0;
const MIN_KEYSTONE_WARP_LUMA_DIFF: f32 = 10.0;
const CHECKER_PERIOD_PX: usize = 12;
const PROBE_TOP_ROW: usize = 10;
const PROBE_BOT_ROW: usize = 84;
const MAX_GPU_CPU_MEAN_DIFF_LSB: f32 = 4.0;

const KB_ZOOM_START: f32 = 1.0;
const KB_ZOOM_END: f32 = 1.8;
const KB_PAN_X_END: f32 = 0.6;
const KB_PAN_Y_END: f32 = -0.5;
const MIN_KB_TOTAL_DX_PX: f32 = 25.0;
const MIN_KB_TOTAL_DY_PX: f32 = 14.0;
const MIN_KB_AREA_GROWTH_RATIO: f32 = 2.2;
const KB_LOG_LUMA_THRESHOLD: f32 = 115.0;

const PROOF_GRAIN_AMOUNT: f32 = 0.55;
const PROOF_VIGNETTE_AMOUNT: f32 = 0.55;
const PROOF_MAX_ZOOM: f32 = 2.0;
const PROOF_FRAME_INDEX: u64 = 7;
const MIN_GRAIN_HF_DIFF_LSB: f32 = 2.0;
const MIN_PREGRAIN_SHARPNESS_RATIO: f32 = 0.80;
const MAX_PREGRAIN_SHARPNESS_RATIO: f32 = 1.22;
const MIN_SHARPNESS_GAIN_OVER_POSTGRADE_2X: f32 = 1.55;
const MIN_VIGNETTE_DROP_LSB: f32 = 12.0;
const MAX_VIGNETTE_ZOOM_DRIFT_LSB: f32 = 3.5;

const LERP_EPSILON: f32 = 1.0e-4;
const LERP_QUARTER_T: f32 = 0.25;
const TRIM_MID_TOLERANCE_DEG: f32 = 0.05;
const STOCK_INTENSITY_LOW: f32 = 0.25;
const STOCK_INTENSITY_HIGH: f32 = 0.95;
const DIR_COUPLER_HIGH: f32 = 0.70;
const CAPTURE_SHARP_HIGH: f32 = 0.60;
const MOIRE_HIGH: f32 = 0.50;
const SOLAR_THRESH_LOW: f32 = 0.30;
const SOLAR_THRESH_HIGH: f32 = 0.80;
const SOLAR_INTENSITY_HIGH: f32 = 0.64;
const DISTORTION_LOW: f32 = -0.12;
const DISTORTION_HIGH: f32 = 0.16;
const WHEEL_TARGET_HUE_DEG: f32 = 210.0;
const WHEEL_TARGET_SAT: f32 = 0.60;
const WHEEL_SHADOW_LUMA_END: f32 = -0.18;
const WHEEL_MID_LUMA_END: f32 = 0.12;
const WHEEL_HIGH_LUMA_END: f32 = 0.20;
const TRIM_START_HALF_MS: u64 = 1_500;
const TRIM_SOURCE_MS: u64 = 3_000;
const TRIM_TOTAL_FRAMES: u64 = 51;

const MAX_BW_CHROMA_SPREAD: f32 = 4.0;
const MIN_COLOR_CHROMA_SPREAD: f32 = 35.0;
const CLI_SHORT_FRAMES: u64 = 5;
const CLI_SHORT_MID: usize = 2;
const CLI_SHORT_END: usize = 4;
const GLASS_FILTER_MIN_CHROMA_SHIFT: f32 = 2.5;
const LOCAL_GRAD_START_Y: f32 = 0.10;
const LOCAL_GRAD_END_Y: f32 = 0.45;
const LOCAL_GRAD_EXPOSURE_EV: f32 = 1.6;
const MIN_LOCAL_LAYER_TOP_GAIN_LSB: f32 = 18.0;
const MAX_LOCAL_LAYER_BOTTOM_DRIFT_LSB: f32 = 2.0;
const P010_BYTES_PER_SAMPLE: usize = 2;
const D4_SENSOR_W: u32 = 64;
const D4_SENSOR_H: u32 = 36;
const D4_CROP_ZOOM: f32 = 1.5;
const D4_PAN_X: f32 = 0.4;
const D4_PAN_Y: f32 = -0.5;
const D4_ROLL_DEG: f32 = 8.0;
const D4_KEYSTONE_PITCH: f32 = 0.35;
const D4_KEYSTONE_YAW: f32 = -0.25;
const D4_MIN_UNTAGGED_DIFF_LSB: u8 = 40;
const D4_BASE_RGB: u8 = 32;
const D4_STRIPE_MOD: usize = 7;
const D4_PATCH_LIMIT: usize = 10;
const D4_LOG_MIN: f32 = 0.04;
const D4_LOG_SPAN: f32 = 0.72;
const D4_LOG_PATCH: f32 = 0.85;
const D4_BYTE_MASK: usize = 0x7F;
const D4_CASES: [(&str, &str, bool); 8] = [
    ("r0", "r0", false),
    ("r90", "r270", true),
    ("r180", "r180", false),
    ("r270", "r90", true),
    ("flip_r0", "flip_r0", false),
    ("flip_r90", "flip_r90", true),
    ("flip_r180", "flip_r180", false),
    ("flip_r270", "flip_r270", true),
];

fn make_roll_timeline_json(base: &FilmRecipe, total_frames: u64) -> String {
    let mut r_neg = base.clone();
    r_neg.horizon_roll_deg = ROLL_NEG_DEG;
    let mut r_zero = base.clone();
    r_zero.horizon_roll_deg = ROLL_ZERO_DEG;
    let mut r_pos = base.clone();
    r_pos.horizon_roll_deg = ROLL_POS_DEG;
    encode_timeline_recipe_json(
        base,
        vec![
            VideoGradeKeyframe {
                time_fraction: 0.0,
                stock_id: None,
                recipe: r_neg,
                crop_zoom: KB_ZOOM_START,
                pan_x: 0.0,
                pan_y: 0.0,
                easing: KeyframeEasing::Smoothstep,
            },
            VideoGradeKeyframe {
                time_fraction: 0.5,
                stock_id: None,
                recipe: r_zero,
                crop_zoom: KB_ZOOM_START,
                pan_x: 0.0,
                pan_y: 0.0,
                easing: KeyframeEasing::Smoothstep,
            },
            VideoGradeKeyframe {
                time_fraction: 1.0,
                stock_id: None,
                recipe: r_pos,
                crop_zoom: KB_ZOOM_START,
                pan_x: 0.0,
                pan_y: 0.0,
                easing: KeyframeEasing::Smoothstep,
            },
        ],
        total_frames,
        None,
    )
}

fn make_ken_burns_timeline_json(base: &FilmRecipe, total_frames: u64) -> String {
    encode_timeline_recipe_json(
        base,
        vec![
            VideoGradeKeyframe {
                time_fraction: 0.0,
                stock_id: None,
                recipe: base.clone(),
                crop_zoom: KB_ZOOM_START,
                pan_x: 0.0,
                pan_y: 0.0,
                easing: KeyframeEasing::Smoothstep,
            },
            VideoGradeKeyframe {
                time_fraction: 1.0,
                stock_id: None,
                recipe: base.clone(),
                crop_zoom: KB_ZOOM_END,
                pan_x: KB_PAN_X_END,
                pan_y: KB_PAN_Y_END,
                easing: KeyframeEasing::Smoothstep,
            },
        ],
        total_frames,
        None,
    )
}

fn assert_roll_triplet_and_inscribed_corners(label: &str, frames: &[Vec<u8>; 3], min_corner: f32) {
    let dy_start = measure_horizon_tilt_dy(&frames[0], FRAME_W, FRAME_H);
    let dy_mid = measure_horizon_tilt_dy(&frames[1], FRAME_W, FRAME_H);
    let dy_end = measure_horizon_tilt_dy(&frames[2], FRAME_W, FRAME_H);
    assert!(
        dy_start.abs() >= MIN_TILT_EDGE_DY_PX && dy_end.abs() >= MIN_TILT_EDGE_DY_PX,
        "{label}: expected strong opposite horizon tilt at -7/+7 deg, got start={dy_start:.2} mid={dy_mid:.2} end={dy_end:.2}"
    );
    assert!(
        dy_start * dy_end < 0.0 && (dy_start + dy_end).abs() <= MAX_TILT_ASYMMETRY_PX,
        "{label}: expected symmetric opposite roll signs, got start={dy_start:.2} end={dy_end:.2}"
    );
    assert!(
        dy_mid.abs() <= MAX_LEVEL_EDGE_DY_PX,
        "{label}: midpoint 0 deg keyframe must be level, got dy={dy_mid:.2}"
    );
    for (idx, frame) in frames.iter().enumerate() {
        let corner = min_corner_luma(frame, FRAME_W, FRAME_H);
        assert!(
            corner >= min_corner,
            "{label} frame[{idx}]: inscribed auto-crop must leave zero black corners, min corner luma={corner:.2} < {min_corner:.2}"
        );
    }
}

fn assert_monotonic_ken_burns_track(label: &str, frames: &[Vec<u8>], threshold: f32) {
    let samples: Vec<(f32, f32, usize)> = frames
        .iter()
        .map(|rgb| measure_landmark_centroid_and_area(rgb, FRAME_W, FRAME_H, threshold))
        .collect();
    for idx in 1..samples.len() {
        let (prev_x, prev_y, prev_area) = samples[idx - 1];
        let (curr_x, curr_y, curr_area) = samples[idx];
        assert!(
            curr_x < prev_x,
            "{label}: expected landmark x to move strictly left at step {idx}: {prev_x:.2} -> {curr_x:.2}"
        );
        assert!(
            curr_y > prev_y,
            "{label}: expected landmark y to move strictly down at step {idx}: {prev_y:.2} -> {curr_y:.2}"
        );
        assert!(
            curr_area >= prev_area,
            "{label}: expected landmark area to grow monotonically at step {idx}: {prev_area} -> {curr_area}"
        );
    }
    let (x0, y0, a0) = samples[0];
    let (x1, y1, a1) = samples[samples.len() - 1];
    assert!(
        (x0 - x1) >= MIN_KB_TOTAL_DX_PX && (y1 - y0) >= MIN_KB_TOTAL_DY_PX,
        "{label}: total Ken Burns displacement too small: dx={:.2}, dy={:.2}",
        x0 - x1,
        y1 - y0
    );
    #[expect(
        clippy::cast_precision_loss,
        reason = "small landmark pixel counts (< 2000) fit losslessly in f32"
    )]
    let area_ratio = (a1 as f32) / ((a0.max(1)) as f32);
    assert!(
        area_ratio >= MIN_KB_AREA_GROWTH_RATIO,
        "{label}: expected landmark area growth >= {MIN_KB_AREA_GROWTH_RATIO}x, got {area_ratio:.2}x ({a0} -> {a1})"
    );
}

fn assert_pregrain_and_vignette_preserved(label: &str, rgb_1x: &[u8], rgb_2x: &[u8]) {
    let grain_1x = measure_interior_adjacent_grain_diff(rgb_1x, FRAME_W, FRAME_H);
    let grain_2x = measure_interior_adjacent_grain_diff(rgb_2x, FRAME_W, FRAME_H);
    let postgrade_2x =
        s81_video_test_support::simulate_postgrade_2x_bilinear_rgb8(rgb_1x, FRAME_W, FRAME_H);
    let grain_postgrade_2x = measure_interior_adjacent_grain_diff(&postgrade_2x, FRAME_W, FRAME_H);
    assert!(
        grain_1x >= MIN_GRAIN_HF_DIFF_LSB,
        "{label}: baseline 1x grain high-frequency diff too small: {grain_1x:.3}"
    );
    let ratio = grain_2x / grain_1x;
    assert!(
        (MIN_PREGRAIN_SHARPNESS_RATIO..=MAX_PREGRAIN_SHARPNESS_RATIO).contains(&ratio),
        "{label}: 2x crop must preserve native 1:1 pre-grain sharpness (1x={grain_1x:.3}, 2x={grain_2x:.3}, ratio={ratio:.3})"
    );
    assert!(
        grain_2x >= grain_postgrade_2x * MIN_SHARPNESS_GAIN_OVER_POSTGRADE_2X,
        "{label}: pre-grain 2x ({grain_2x:.3}) must be drastically sharper than post-grade 2x magnified grain ({grain_postgrade_2x:.3})"
    );
    let vig_1x = measure_vignette_center_to_corner_drop(rgb_1x, FRAME_W, FRAME_H);
    let vig_2x = measure_vignette_center_to_corner_drop(rgb_2x, FRAME_W, FRAME_H);
    let vig_postgrade_2x = measure_vignette_center_to_corner_drop(&postgrade_2x, FRAME_W, FRAME_H);
    assert!(
        vig_1x >= MIN_VIGNETTE_DROP_LSB
            && (vig_2x - vig_1x).abs() <= MAX_VIGNETTE_ZOOM_DRIFT_LSB
            && vig_2x > vig_postgrade_2x * MIN_SHARPNESS_GAIN_OVER_POSTGRADE_2X,
        "{label}: 2x pre-grain crop must preserve full cos^4 corner vignette (1x={vig_1x:.2}, 2x={vig_2x:.2}, postgrade_2x={vig_postgrade_2x:.2})"
    );
}

#[test]
fn keyframes_interpolate_tilt_keystone_grading_and_pretrimmed_flags() {
    let mut a = neutral_video_recipe();
    a.horizon_roll_deg = ROLL_NEG_DEG;
    a.keystone_pitch = -KEYSTONE_PITCH_VAL;
    a.keystone_yaw = KEYSTONE_YAW_VAL;
    a.stock_intensity = STOCK_INTENSITY_LOW;
    a.solarization_threshold = SOLAR_THRESH_LOW;
    a.lens_distortion_amount = DISTORTION_LOW;
    let mut b = neutral_video_recipe();
    b.horizon_roll_deg = ROLL_POS_DEG;
    b.keystone_pitch = KEYSTONE_PITCH_VAL;
    b.keystone_yaw = -KEYSTONE_YAW_VAL;
    b.stock_intensity = STOCK_INTENSITY_HIGH;
    b.dir_coupler_strength = DIR_COUPLER_HIGH;
    b.capture_sharpening = CAPTURE_SHARP_HIGH;
    b.moire_suppression = MOIRE_HIGH;
    b.solarization_threshold = SOLAR_THRESH_HIGH;
    b.solarization_intensity = SOLAR_INTENSITY_HIGH;
    b.lens_distortion_amount = DISTORTION_HIGH;
    b.color_balance_three_way = ColorBalanceThreeWay {
        shadow_luma: WHEEL_SHADOW_LUMA_END,
        midtone_hue_deg: WHEEL_TARGET_HUE_DEG,
        midtone_saturation: WHEEL_TARGET_SAT,
        midtone_luma: WHEEL_MID_LUMA_END,
        highlight_luma: WHEEL_HIGH_LUMA_END,
    };

    let mid = lerp_film_recipe(&a, &b, 0.5);
    assert!(mid.horizon_roll_deg.abs() <= LERP_EPSILON);
    assert!(mid.keystone_pitch.abs() <= LERP_EPSILON);
    assert!(mid.keystone_yaw.abs() <= LERP_EPSILON);
    assert!(
        (mid.stock_intensity - f32::midpoint(STOCK_INTENSITY_LOW, STOCK_INTENSITY_HIGH)).abs()
            <= LERP_EPSILON
    );
    assert!((mid.dir_coupler_strength - DIR_COUPLER_HIGH * 0.5).abs() <= LERP_EPSILON);
    assert!((mid.capture_sharpening - CAPTURE_SHARP_HIGH * 0.5).abs() <= LERP_EPSILON);
    assert!((mid.moire_suppression - MOIRE_HIGH * 0.5).abs() <= LERP_EPSILON);
    assert!(
        (mid.solarization_threshold - f32::midpoint(SOLAR_THRESH_LOW, SOLAR_THRESH_HIGH)).abs()
            <= LERP_EPSILON
    );
    assert!((mid.solarization_intensity - SOLAR_INTENSITY_HIGH * 0.5).abs() <= LERP_EPSILON);
    assert!(
        (mid.lens_distortion_amount - f32::midpoint(DISTORTION_LOW, DISTORTION_HIGH)).abs()
            <= LERP_EPSILON
    );
    assert!(
        (mid.color_balance_three_way.midtone_hue_deg - WHEEL_TARGET_HUE_DEG).abs() <= LERP_EPSILON
    );
    assert!(
        (mid.color_balance_three_way.midtone_saturation - WHEEL_TARGET_SAT * 0.5).abs()
            <= LERP_EPSILON
    );
    assert!(
        (mid.color_balance_three_way.shadow_luma - WHEEL_SHADOW_LUMA_END * 0.5).abs()
            <= LERP_EPSILON
    );
    assert!(
        (mid.color_balance_three_way.midtone_luma - WHEEL_MID_LUMA_END * 0.5).abs() <= LERP_EPSILON
    );
    assert!(
        (mid.color_balance_three_way.highlight_luma - WHEEL_HIGH_LUMA_END * 0.5).abs()
            <= LERP_EPSILON
    );

    let q1 = lerp_film_recipe(&a, &b, LERP_QUARTER_T);
    assert!(q1.horizon_roll_deg > ROLL_NEG_DEG && q1.horizon_roll_deg < ROLL_ZERO_DEG);

    let base = neutral_video_recipe();
    let mut env =
        parse_video_timeline_from_json(&make_roll_timeline_json(&base, TRIM_TOTAL_FRAMES))
            .expect("parse roll timeline");
    assert!(!env.has_any_reframe() && env.has_any_keystone(&base));
    let kb_env =
        parse_video_timeline_from_json(&make_ken_burns_timeline_json(&base, TRIM_TOTAL_FRAMES))
            .expect("parse ken burns timeline");
    assert!(kb_env.has_any_reframe() && !kb_env.has_any_keystone(&base));

    env.video_trim_start_ms = Some(TRIM_START_HALF_MS);
    env.video_trim_end_ms = Some(TRIM_SOURCE_MS);
    env.video_source_duration_ms = Some(TRIM_SOURCE_MS);
    let (trimmed_f0, _) = evaluate_video_timeline_for_frame(&env, 0).expect("trimmed frame 0");
    assert!(trimmed_f0.horizon_roll_deg.abs() <= TRIM_MID_TOLERANCE_DEG);
    env.video_timeline_is_pretrimmed = true;
    let (pretrimmed_f0, _) =
        evaluate_video_timeline_for_frame(&env, 0).expect("pretrimmed frame 0");
    assert!((pretrimmed_f0.horizon_roll_deg - ROLL_NEG_DEG).abs() <= LERP_EPSILON);
}

#[test]
fn keyframed_horizon_roll_and_keystone_parity_across_sdr_and_10bit_log() {
    let base = neutral_video_recipe();
    let roll_json = make_roll_timeline_json(&base, TOTAL_TIMELINE_FRAMES);
    let sdr_src = build_horizon_rgb8(FRAME_W, FRAME_H, SKY_RGB_U8, GROUND_RGB_U8);
    let log_src = build_horizon_rec2020(FRAME_W, FRAME_H, SKY_REC2020, GROUND_REC2020);
    let probe_frames = [FRAME_START, FRAME_MID, FRAME_END];

    let decoded_sdr = [
        run_decoded_sdr_frame(&sdr_src, FRAME_W, FRAME_H, &roll_json, None, FRAME_START),
        run_decoded_sdr_frame(&sdr_src, FRAME_W, FRAME_H, &roll_json, None, FRAME_MID),
        run_decoded_sdr_frame(&sdr_src, FRAME_W, FRAME_H, &roll_json, None, FRAME_END),
    ];
    assert_roll_triplet_and_inscribed_corners(
        "decoded_frame SDR YUV420",
        &decoded_sdr,
        MIN_SDR_CORNER_LUMA,
    );

    let decoded_hlg10 = [
        run_decoded_hlg10_p010_frame(&log_src, FRAME_W, FRAME_H, &roll_json, None, FRAME_START),
        run_decoded_hlg10_p010_frame(&log_src, FRAME_W, FRAME_H, &roll_json, None, FRAME_MID),
        run_decoded_hlg10_p010_frame(&log_src, FRAME_W, FRAME_H, &roll_json, None, FRAME_END),
    ];
    assert_roll_triplet_and_inscribed_corners(
        "decoded_frame HLG10 P010",
        &decoded_hlg10,
        MIN_LOG_CORNER_LUMA,
    );

    let cabi_bgra: [Vec<u8>; 3] =
        run_c_abi_bgra_frames(&sdr_src, FRAME_W, FRAME_H, &roll_json, &probe_frames)
            .try_into()
            .expect("3 BGRA frames");
    assert_roll_triplet_and_inscribed_corners("C-ABI SDR BGRA", &cabi_bgra, MIN_SDR_CORNER_LUMA);

    let cabi_p010: [Vec<u8>; 3] = run_c_abi_p010_frames(
        &log_src,
        FRAME_W,
        FRAME_H,
        &roll_json,
        NegativeTransfer::AppleLog,
        LogTransferKind::AppleLogBt2020,
        &probe_frames,
    )
    .try_into()
    .expect("3 P010 frames");
    assert_roll_triplet_and_inscribed_corners(
        "C-ABI AppleLog P010",
        &cabi_p010,
        MIN_LOG_CORNER_LUMA,
    );

    // Static keystone_pitch + keystone_yaw and GPU/CPU parity on grade_video_frame_rgb_in_place.
    let checker = build_checker_grid_rgb8(FRAME_W, FRAME_H, CHECKER_PERIOD_PX);
    let mut flat = checker.clone();
    grade_video_frame_rgb_in_place(&mut flat, FRAME_W, FRAME_H, &base, None, 0).expect("flat");
    let mut keystone_recipe = base.clone();
    keystone_recipe.keystone_pitch = KEYSTONE_PITCH_VAL;
    keystone_recipe.keystone_yaw = KEYSTONE_YAW_VAL;
    let mut warped = checker.clone();
    grade_video_frame_rgb_in_place(&mut warped, FRAME_W, FRAME_H, &keystone_recipe, None, 0)
        .expect("keystone video grade");
    let cpu_ref = cpu_grade_rgb_reference(
        &checker,
        FRAME_W,
        FRAME_H,
        &keystone_recipe.for_rgb_input(),
        None,
    );
    assert!(min_corner_luma(&warped, FRAME_W, FRAME_H) >= MIN_SDR_CORNER_LUMA);
    assert!(min_corner_luma(&cpu_ref, FRAME_W, FRAME_H) >= MIN_SDR_CORNER_LUMA);
    assert!(row_luma_diff(&flat, &warped, FRAME_W, PROBE_TOP_ROW) >= MIN_KEYSTONE_WARP_LUMA_DIFF);
    assert!(row_luma_diff(&flat, &warped, FRAME_W, PROBE_BOT_ROW) >= MIN_KEYSTONE_WARP_LUMA_DIFF);
    assert!(
        row_luma_diff(&warped, &cpu_ref, FRAME_W, (FRAME_H as usize) / 2)
            <= MAX_GPU_CPU_MEAN_DIFF_LSB
    );
}

#[test]
fn cli_video_develop_static_tilt_and_keystone_raw_bgra_and_p010() {
    let scratch = ScratchDir::new("cli_static_tilt");
    let (w_s, h_s) = (FRAME_W.to_string(), FRAME_H.to_string());
    let sdr_bgra = rgb8_to_bgra8(&build_horizon_rgb8(
        FRAME_W,
        FRAME_H,
        SKY_RGB_U8,
        GROUND_RGB_U8,
    ));
    let (in_bgra, out_bgra) = (scratch.0.join("in1.bgra"), scratch.0.join("out1.bgra"));
    fs::write(&in_bgra, &sdr_bgra).expect("write raw bgra");
    run_from_args([
        "filmic",
        "video",
        "develop",
        in_bgra.to_str().expect("utf8"),
        "-o",
        out_bgra.to_str().expect("utf8"),
        "--raw-bgra",
        "--width",
        &w_s,
        "--height",
        &h_s,
        "--horizon",
        CLI_STATIC_HORIZON_DEG,
        "--vertical-tilt",
        CLI_STATIC_PITCH,
        "--horizontal-tilt",
        CLI_STATIC_YAW,
    ])
    .expect("cli sdr static horizon+keystone");
    let graded_sdr = bgra8_to_rgb8(&fs::read(&out_bgra).expect("read out1.bgra"));
    assert!(measure_horizon_tilt_dy(&graded_sdr, FRAME_W, FRAME_H).abs() >= MIN_TILT_EDGE_DY_PX);
    assert!(min_corner_luma(&graded_sdr, FRAME_W, FRAME_H) >= MIN_SDR_CORNER_LUMA);

    let log_src = build_horizon_rec2020(FRAME_W, FRAME_H, SKY_REC2020, GROUND_REC2020);
    let (mut single_p010, uv_p010) =
        rec2020_to_p010_bytes(&log_src, FRAME_W, FRAME_H, LogTransferKind::AppleLogBt2020);
    single_p010.extend_from_slice(&uv_p010);
    let (in_p010, out_p010) = (scratch.0.join("in1.p010"), scratch.0.join("out_p010.bgra"));
    fs::write(&in_p010, &single_p010).expect("write raw p010");
    run_from_args([
        "filmic",
        "video",
        "develop",
        in_p010.to_str().expect("utf8"),
        "-o",
        out_p010.to_str().expect("utf8"),
        "--raw-p010",
        "--log-profile",
        "apple-log",
        "--width",
        &w_s,
        "--height",
        &h_s,
        "--horizon",
        CLI_STATIC_HORIZON_DEG,
        "--vertical-tilt",
        CLI_STATIC_PITCH,
        "--horizontal-tilt",
        CLI_STATIC_YAW,
    ])
    .expect("cli apple-log static horizon+keystone");
    let graded_log = bgra8_to_rgb8(&fs::read(&out_p010).expect("read out_p010"));
    assert!(measure_horizon_tilt_dy(&graded_log, FRAME_W, FRAME_H).abs() >= MIN_TILT_EDGE_DY_PX);
    assert!(min_corner_luma(&graded_log, FRAME_W, FRAME_H) >= MIN_LOG_CORNER_LUMA);
}

#[test]
fn cli_video_develop_keyframed_tilt_and_glass_filter_propagation() {
    let scratch = ScratchDir::new("cli_kf_tilt");
    let (w_s, h_s) = (FRAME_W.to_string(), FRAME_H.to_string());
    let log_src = build_horizon_rec2020(FRAME_W, FRAME_H, SKY_REC2020, GROUND_REC2020);
    let (mut single_p010, uv_p010) =
        rec2020_to_p010_bytes(&log_src, FRAME_W, FRAME_H, LogTransferKind::AppleLogBt2020);
    single_p010.extend_from_slice(&uv_p010);
    let kf_path = scratch.0.join("roll_kf.filmic");
    fs::write(
        &kf_path,
        make_roll_timeline_json(&neutral_video_recipe(), 0),
    )
    .expect("write kf");
    let (seq_in, seq_out, flt_out) = (
        scratch.0.join("seq.p010"),
        scratch.0.join("seq_out.bgra"),
        scratch.0.join("seq_flt.bgra"),
    );
    let seq_count = usize::try_from(CLI_SHORT_FRAMES).expect("usize");
    fs::write(&seq_in, single_p010.repeat(seq_count)).expect("write p010 seq");
    run_from_args([
        "filmic",
        "video",
        "develop",
        seq_in.to_str().expect("utf8"),
        "-o",
        seq_out.to_str().expect("utf8"),
        "--raw-p010",
        "--log-profile",
        "apple-log",
        "--width",
        &w_s,
        "--height",
        &h_s,
        "--recipe",
        kf_path.to_str().expect("utf8"),
    ])
    .expect("cli keyframed p010");
    run_from_args([
        "filmic",
        "video",
        "develop",
        seq_in.to_str().expect("utf8"),
        "-o",
        flt_out.to_str().expect("utf8"),
        "--raw-p010",
        "--log-profile",
        "apple-log",
        "--width",
        &w_s,
        "--height",
        &h_s,
        "--recipe",
        kf_path.to_str().expect("utf8"),
        "--glass-filter",
        "red25",
    ])
    .expect("cli keyframed p010 + red25");
    let frame_bytes = (FRAME_W as usize) * (FRAME_H as usize) * RGBA_CHANNELS;
    let seq_frames: Vec<Vec<u8>> = fs::read(&seq_out)
        .expect("read seq")
        .chunks_exact(frame_bytes)
        .map(bgra8_to_rgb8)
        .collect();
    let flt_frames: Vec<Vec<u8>> = fs::read(&flt_out)
        .expect("read flt")
        .chunks_exact(frame_bytes)
        .map(bgra8_to_rgb8)
        .collect();
    let triplet = [
        seq_frames[0].clone(),
        seq_frames[CLI_SHORT_MID].clone(),
        seq_frames[CLI_SHORT_END].clone(),
    ];
    assert_roll_triplet_and_inscribed_corners(
        "CLI AppleLog P010 kf",
        &triplet,
        MIN_LOG_CORNER_LUMA,
    );
    assert!(
        (mean_channel_spread(&flt_frames[CLI_SHORT_MID])
            - mean_channel_spread(&seq_frames[CLI_SHORT_MID]))
        .abs()
            >= GLASS_FILTER_MIN_CHROMA_SHIFT
    );
}

#[test]
fn keyframed_ken_burns_crop_and_pan_tracks_landmark_across_all_surfaces() {
    let base = neutral_video_recipe();
    let kb_json = make_ken_burns_timeline_json(&base, TOTAL_TIMELINE_FRAMES);
    let sdr_src = build_landmark_rgb8(FRAME_W, FRAME_H);
    let log_src = build_landmark_rec2020(FRAME_W, FRAME_H);

    let decoded_sdr: Vec<Vec<u8>> = KEN_BURNS_FRAMES
        .iter()
        .map(|&f| run_decoded_sdr_frame(&sdr_src, FRAME_W, FRAME_H, &kb_json, None, f))
        .collect();
    assert_monotonic_ken_burns_track("decoded_frame SDR", &decoded_sdr, LANDMARK_LUMA_THRESHOLD);

    let decoded_hlg10: Vec<Vec<u8>> = KEN_BURNS_FRAMES
        .iter()
        .map(|&f| run_decoded_hlg10_p010_frame(&log_src, FRAME_W, FRAME_H, &kb_json, None, f))
        .collect();
    assert_monotonic_ken_burns_track("decoded_frame HLG10", &decoded_hlg10, KB_LOG_LUMA_THRESHOLD);

    let cabi_bgra = run_c_abi_bgra_frames(&sdr_src, FRAME_W, FRAME_H, &kb_json, &KEN_BURNS_FRAMES);
    assert_monotonic_ken_burns_track("C-ABI BGRA", &cabi_bgra, LANDMARK_LUMA_THRESHOLD);

    let cabi_p010 = run_c_abi_p010_frames(
        &log_src,
        FRAME_W,
        FRAME_H,
        &kb_json,
        NegativeTransfer::AppleLog,
        LogTransferKind::AppleLogBt2020,
        &KEN_BURNS_FRAMES,
    );
    assert_monotonic_ken_burns_track("C-ABI AppleLog P010", &cabi_p010, KB_LOG_LUMA_THRESHOLD);

    let rgb_frames: Vec<Vec<u8>> = KEN_BURNS_FRAMES
        .iter()
        .map(|&f| {
            let mut buf = sdr_src.clone();
            assert!(grade_rgb_with_recipe_in_place(
                &mut buf, FRAME_W, FRAME_H, &kb_json, None, f
            ));
            buf
        })
        .collect();
    assert_monotonic_ken_burns_track("grade_rgb_in_place", &rgb_frames, LANDMARK_LUMA_THRESHOLD);

    let scratch = ScratchDir::new("cli_kb");
    let kf_path = scratch.0.join("kb.filmic");
    fs::write(
        &kf_path,
        make_ken_burns_timeline_json(&base, CLI_SHORT_FRAMES),
    )
    .expect("write kb");
    let (in_bgra, out_bgra) = (scratch.0.join("in.bgra"), scratch.0.join("out.bgra"));
    let frame_bgra = rgb8_to_bgra8(&sdr_src);
    let count = usize::try_from(CLI_SHORT_FRAMES).expect("usize");
    fs::write(&in_bgra, frame_bgra.repeat(count)).expect("write in.bgra");
    let (w_s, h_s) = (FRAME_W.to_string(), FRAME_H.to_string());
    run_from_args([
        "filmic",
        "video",
        "develop",
        in_bgra.to_str().expect("utf8"),
        "-o",
        out_bgra.to_str().expect("utf8"),
        "--raw-bgra",
        "--width",
        &w_s,
        "--height",
        &h_s,
        "--recipe",
        kf_path.to_str().expect("utf8"),
    ])
    .expect("cli ken burns");
    let cli_frames: Vec<Vec<u8>> = fs::read(&out_bgra)
        .expect("read out.bgra")
        .chunks_exact(frame_bgra.len())
        .map(bgra8_to_rgb8)
        .collect();
    assert_monotonic_ken_burns_track("CLI raw-bgra KB", &cli_frames, LANDMARK_LUMA_THRESHOLD);
}

fn make_pregrain_proof_recipe_pair() -> (String, String) {
    let mut recipe = neutral_video_recipe();
    recipe.grain_amount = PROOF_GRAIN_AMOUNT;
    recipe.vignette_amount = PROOF_VIGNETTE_AMOUNT;
    let json_1x = recipe.to_json().expect("serialize 1x recipe");
    let json_2x = encode_timeline_recipe_json(
        &recipe,
        Vec::new(),
        TOTAL_TIMELINE_FRAMES,
        Some(VideoFrameReframe {
            crop_zoom: PROOF_MAX_ZOOM,
            pan_x: KB_PAN_X_END,
            pan_y: KB_PAN_Y_END,
        }),
    );
    (json_1x, json_2x)
}

#[test]
fn pre_grain_reframe_preserves_native_grain_and_vignette_sdr_and_10bit_log() {
    let (json_1x, json_2x) = make_pregrain_proof_recipe_pair();
    let pixel_count = (FRAME_W as usize) * (FRAME_H as usize);
    let flat_sdr: Vec<u8> = MID_GREY_RGB_U8.repeat(pixel_count);
    let flat_log: Vec<[f32; RGB_CHANNELS]> = vec![MID_GREY_REC2020; pixel_count];

    let dec_sdr_1x = run_decoded_sdr_frame(
        &flat_sdr,
        FRAME_W,
        FRAME_H,
        &json_1x,
        None,
        PROOF_FRAME_INDEX,
    );
    let dec_sdr_2x = run_decoded_sdr_frame(
        &flat_sdr,
        FRAME_W,
        FRAME_H,
        &json_2x,
        None,
        PROOF_FRAME_INDEX,
    );
    assert_pregrain_and_vignette_preserved("decoded_frame SDR", &dec_sdr_1x, &dec_sdr_2x);

    let dec_log_1x = run_decoded_hlg10_p010_frame(
        &flat_log,
        FRAME_W,
        FRAME_H,
        &json_1x,
        None,
        PROOF_FRAME_INDEX,
    );
    let dec_log_2x = run_decoded_hlg10_p010_frame(
        &flat_log,
        FRAME_W,
        FRAME_H,
        &json_2x,
        None,
        PROOF_FRAME_INDEX,
    );
    assert_pregrain_and_vignette_preserved("decoded_frame HLG10 P010", &dec_log_1x, &dec_log_2x);

    let cabi_sdr_1x =
        &run_c_abi_bgra_frames(&flat_sdr, FRAME_W, FRAME_H, &json_1x, &[PROOF_FRAME_INDEX])[0];
    let cabi_sdr_2x =
        &run_c_abi_bgra_frames(&flat_sdr, FRAME_W, FRAME_H, &json_2x, &[PROOF_FRAME_INDEX])[0];
    assert_pregrain_and_vignette_preserved("C-ABI SDR BGRA", cabi_sdr_1x, cabi_sdr_2x);

    let cabi_log_1x = &run_c_abi_p010_frames(
        &flat_log,
        FRAME_W,
        FRAME_H,
        &json_1x,
        NegativeTransfer::AppleLog,
        LogTransferKind::AppleLogBt2020,
        &[PROOF_FRAME_INDEX],
    )[0];
    let cabi_log_2x = &run_c_abi_p010_frames(
        &flat_log,
        FRAME_W,
        FRAME_H,
        &json_2x,
        NegativeTransfer::AppleLog,
        LogTransferKind::AppleLogBt2020,
        &[PROOF_FRAME_INDEX],
    )[0];
    assert_pregrain_and_vignette_preserved("C-ABI AppleLog P010", cabi_log_1x, cabi_log_2x);

    let mut rgb_1x = flat_sdr.clone();
    assert!(grade_rgb_with_recipe_in_place(
        &mut rgb_1x,
        FRAME_W,
        FRAME_H,
        &json_1x,
        None,
        PROOF_FRAME_INDEX
    ));
    let mut rgb_2x = flat_sdr;
    assert!(grade_rgb_with_recipe_in_place(
        &mut rgb_2x,
        FRAME_W,
        FRAME_H,
        &json_2x,
        None,
        PROOF_FRAME_INDEX
    ));
    assert_pregrain_and_vignette_preserved("video_scratch RGB", &rgb_1x, &rgb_2x);
}

#[test]
fn combined_stock_crossfade_animated_reframe_and_animated_horizon_roll() {
    let mut start_bw = preset_for_stock(FilmStockId::ClassicBw).recipe;
    start_bw.smart_awb = false;
    start_bw.smart_exposure = false;
    start_bw.grain_amount = 0.0;
    start_bw.vignette_amount = 0.0;
    start_bw.horizon_roll_deg = ROLL_NEG_DEG;

    let mut end_gold = preset_for_stock(FilmStockId::Golden200).recipe;
    end_gold.smart_awb = false;
    end_gold.smart_exposure = false;
    end_gold.grain_amount = 0.0;
    end_gold.vignette_amount = 0.0;
    end_gold.horizon_roll_deg = ROLL_POS_DEG;

    let combined_json = encode_timeline_recipe_json(
        &start_bw,
        vec![
            VideoGradeKeyframe {
                time_fraction: 0.0,
                stock_id: Some(FilmStockId::ClassicBw),
                recipe: start_bw.clone(),
                crop_zoom: KB_ZOOM_START,
                pan_x: 0.0,
                pan_y: 0.0,
                easing: KeyframeEasing::Smoothstep,
            },
            VideoGradeKeyframe {
                time_fraction: 1.0,
                stock_id: Some(FilmStockId::Golden200),
                recipe: end_gold,
                crop_zoom: KB_ZOOM_END,
                pan_x: 0.0,
                pan_y: 0.0,
                easing: KeyframeEasing::Smoothstep,
            },
        ],
        TOTAL_TIMELINE_FRAMES,
        None,
    );

    let probe = [FRAME_START, FRAME_MID, FRAME_END];
    let warm_sdr = build_horizon_rgb8(FRAME_W, FRAME_H, WARM_SKY_RGB_U8, WARM_GROUND_RGB_U8);
    let warm_log = build_horizon_rec2020(FRAME_W, FRAME_H, WARM_SKY_REC2020, WARM_GROUND_REC2020);

    let cabi_sdr: [Vec<u8>; 3] =
        run_c_abi_bgra_frames(&warm_sdr, FRAME_W, FRAME_H, &combined_json, &probe)
            .try_into()
            .expect("3 combined SDR frames");
    let cabi_log: [Vec<u8>; 3] = run_c_abi_p010_frames(
        &warm_log,
        FRAME_W,
        FRAME_H,
        &combined_json,
        NegativeTransfer::AppleLog,
        LogTransferKind::AppleLogBt2020,
        &probe,
    )
    .try_into()
    .expect("3 combined P010 frames");
    let dec_sdr = [
        run_decoded_sdr_frame(
            &warm_sdr,
            FRAME_W,
            FRAME_H,
            &combined_json,
            None,
            FRAME_START,
        ),
        run_decoded_sdr_frame(&warm_sdr, FRAME_W, FRAME_H, &combined_json, None, FRAME_MID),
        run_decoded_sdr_frame(&warm_sdr, FRAME_W, FRAME_H, &combined_json, None, FRAME_END),
    ];

    for (label, frames, min_corner) in [
        (
            "C-ABI SDR ClassicBw->Golden200",
            &cabi_sdr,
            MIN_SDR_CORNER_LUMA,
        ),
        (
            "C-ABI AppleLog ClassicBw->Golden200",
            &cabi_log,
            MIN_LOG_CORNER_LUMA,
        ),
        (
            "decoded_frame SDR ClassicBw->Golden200",
            &dec_sdr,
            MIN_SDR_CORNER_LUMA,
        ),
    ] {
        assert_roll_triplet_and_inscribed_corners(label, frames, min_corner);
        let (c0, cm, c1) = (
            mean_channel_spread(&frames[0]),
            mean_channel_spread(&frames[1]),
            mean_channel_spread(&frames[2]),
        );
        assert!(
            c0 <= MAX_BW_CHROMA_SPREAD && c0 < cm && cm < c1 && c1 >= MIN_COLOR_CHROMA_SPREAD,
            "{label}: expected smooth B&W -> warm color crossfade, got {c0:.2} -> {cm:.2} -> {c1:.2}"
        );
    }
}

#[test]
fn p010_develop_session_routes_active_local_adjustment_layers_through_rec2020_plane() {
    let pixel_count = (FRAME_W as usize) * (FRAME_H as usize);
    let flat_log = vec![MID_GREY_REC2020; pixel_count];
    let (y_plane, uv_plane) =
        rec2020_to_p010_bytes(&flat_log, FRAME_W, FRAME_H, LogTransferKind::AppleLogBt2020);
    let y_stride = (FRAME_W as usize) * P010_BYTES_PER_SAMPLE;
    let uv_stride = y_stride;
    let dst_stride = (FRAME_W as usize) * RGBA_CHANNELS;
    let dst_len = dst_stride * (FRAME_H as usize);

    let base = neutral_video_recipe();
    let base_json = base.to_json().expect("serialize base recipe");
    let mut base_session = VideoDevelopSession::from_recipe_json(
        &base_json,
        None,
        NegativeTransfer::AppleLog,
        FRAME_W,
        FRAME_H,
    )
    .expect("base P010 session");
    let mut base_bgra = vec![0_u8; dst_len];
    let planes = P010FramePlanes {
        y: &y_plane,
        y_stride,
        uv: &uv_plane,
        uv_stride,
    };
    base_session
        .develop_p010(&planes, &mut base_bgra, dst_stride, 0)
        .expect("develop base P010 frame");
    let base_rgb = bgra8_to_rgb8(&base_bgra);

    let masked = linear_grad_recipe();
    assert!(masked.has_active_local_adjustments());
    let masked_json = masked.to_json().expect("serialize local-layer recipe");
    let mut masked_session = VideoDevelopSession::from_recipe_json(
        &masked_json,
        None,
        NegativeTransfer::AppleLog,
        FRAME_W,
        FRAME_H,
    )
    .expect("masked P010 session");
    let mut masked_bgra = vec![0_u8; dst_len];
    masked_session
        .develop_p010(&planes, &mut masked_bgra, dst_stride, 0)
        .expect("develop local-layer P010 frame");
    let masked_rgb = bgra8_to_rgb8(&masked_bgra);

    let top_diff = row_luma_diff(&base_rgb, &masked_rgb, FRAME_W, PROBE_TOP_ROW);
    let bot_diff = row_luma_diff(&base_rgb, &masked_rgb, FRAME_W, PROBE_BOT_ROW);
    assert!(
        top_diff >= MIN_LOCAL_LAYER_TOP_GAIN_LSB && bot_diff <= MAX_LOCAL_LAYER_BOTTOM_DRIFT_LSB,
        "expected P010 local gradient layer to lift top row (>={MIN_LOCAL_LAYER_TOP_GAIN_LSB}) while leaving bottom unmasked (<={MAX_LOCAL_LAYER_BOTTOM_DRIFT_LSB}), got top_diff={top_diff:.2}, bot_diff={bot_diff:.2}"
    );

    // Keyframed transition from unmasked frame 0 to local-layer-masked end frame.
    let kf_json = encode_timeline_recipe_json(
        &base,
        vec![
            VideoGradeKeyframe {
                time_fraction: 0.0,
                stock_id: None,
                recipe: base.clone(),
                crop_zoom: KB_ZOOM_START,
                pan_x: 0.0,
                pan_y: 0.0,
                easing: KeyframeEasing::Smoothstep,
            },
            VideoGradeKeyframe {
                time_fraction: 1.0,
                stock_id: None,
                recipe: masked,
                crop_zoom: KB_ZOOM_START,
                pan_x: 0.0,
                pan_y: 0.0,
                easing: KeyframeEasing::Smoothstep,
            },
        ],
        TOTAL_TIMELINE_FRAMES,
        None,
    );
    let kf_frames = run_c_abi_p010_frames(
        &flat_log,
        FRAME_W,
        FRAME_H,
        &kf_json,
        NegativeTransfer::AppleLog,
        LogTransferKind::AppleLogBt2020,
        &[FRAME_START, FRAME_END],
    );
    let kf_top_diff = row_luma_diff(&kf_frames[0], &kf_frames[1], FRAME_W, PROBE_TOP_ROW);
    let kf_bot_diff = row_luma_diff(&kf_frames[0], &kf_frames[1], FRAME_W, PROBE_BOT_ROW);
    assert!(
        kf_top_diff >= MIN_LOCAL_LAYER_TOP_GAIN_LSB
            && kf_bot_diff <= MAX_LOCAL_LAYER_BOTTOM_DRIFT_LSB,
        "keyframed P010 local layer mismatch: top_diff={kf_top_diff:.2}, bot_diff={kf_bot_diff:.2}"
    );
}

fn d4_map<T: Copy + Default>(wire: &str, src: &[T], sw: usize, sh: usize, swap: bool) -> Vec<T> {
    let dw = if swap { sh } else { sw };
    let mut dst = vec![T::default(); sw * sh];
    for (ys, row) in src.chunks_exact(sw).enumerate() {
        for (xs, &px) in row.iter().enumerate() {
            let (xd, yd) = match wire {
                "r0" => (xs, ys),
                "r90" => (sh - 1 - ys, xs),
                "r180" => (sw - 1 - xs, sh - 1 - ys),
                "r270" => (ys, sw - 1 - xs),
                "flip_r0" => (sw - 1 - xs, ys),
                "flip_r90" => (sh - 1 - ys, sw - 1 - xs),
                "flip_r180" => (xs, sh - 1 - ys),
                "flip_r270" => (ys, xs),
                other => panic!("unexpected D4 wire: {other}"),
            };
            dst[yd * dw + xd] = px;
        }
    }
    dst
}

fn d4_rgb8(wire: &str, src: &[u8], sw: usize, sh: usize, swap: bool) -> Vec<u8> {
    let px = src.as_chunks::<RGB_CHANNELS>().0;
    d4_map(wire, px, sw, sh, swap)
        .into_iter()
        .flatten()
        .collect()
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "small 64x36 test coordinates and masked offsets fit losslessly in u8 and f32"
)]
fn build_d4_pair(dw: u32, dh: u32) -> (Vec<u8>, Vec<[f32; 3]>) {
    let (w, h) = (dw as usize, dh as usize);
    let mut rgb = Vec::with_capacity(w * h * RGB_CHANNELS);
    let mut log = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let mark = (x < D4_PATCH_LIMIT && y < D4_PATCH_LIMIT / 2)
                || ((x + 2 * y).is_multiple_of(D4_STRIPE_MOD) && x > w / 2);
            let px = if mark {
                WARM_SKY_RGB_U8
            } else {
                [
                    D4_BASE_RGB + ((x * 2) & D4_BYTE_MASK) as u8,
                    D4_BASE_RGB + ((y * 2) & D4_BYTE_MASK) as u8,
                    D4_BASE_RGB + ((x + y * 2) & D4_BYTE_MASK) as u8,
                ]
            };
            let norm = (x as f32) * 0.5 / (w as f32) + (y as f32) * 0.5 / (h as f32);
            let y_val = if mark {
                D4_LOG_PATCH
            } else {
                D4_LOG_MIN + norm * D4_LOG_SPAN
            };
            rgb.extend_from_slice(&px);
            log.push([y_val, y_val, y_val]);
        }
    }
    (rgb, log)
}

fn linear_grad_recipe() -> FilmRecipe {
    let mut recipe = neutral_video_recipe();
    recipe.local_layers.push(LocalAdjustmentLayer {
        kind: LocalMaskKind::LinearGradient,
        start_x: 0.5,
        start_y: LOCAL_GRAD_START_Y,
        end_x: 0.5,
        end_y: LOCAL_GRAD_END_Y,
        exposure_ev: LOCAL_GRAD_EXPOSURE_EV,
        ..LocalAdjustmentLayer::default()
    });
    recipe
}

#[test]
fn non_square_d4_track_transforms_match_upright_grading_bit_exact_bgra_and_p010() {
    let mut recipe = neutral_video_recipe();
    recipe.horizon_roll_deg = D4_ROLL_DEG;
    recipe.keystone_pitch = D4_KEYSTONE_PITCH;
    recipe.keystone_yaw = D4_KEYSTONE_YAW;
    let rf = VideoFrameReframe {
        crop_zoom: D4_CROP_ZOOM,
        pan_x: D4_PAN_X,
        pan_y: D4_PAN_Y,
    };
    let up_json = encode_timeline_recipe_json(&recipe, Vec::new(), 1, Some(rf));
    let local_json = linear_grad_recipe().to_json().expect("local json");
    let tag = |j: &str, w: &str| {
        let head = j.trim_end_matches('}');
        format!("{head},\"video_track_transform\":\"{w}\"}}")
    };
    let (w0, h0) = (D4_SENSOR_W, D4_SENSOR_H);
    let (sw, sh) = (w0 as usize, h0 as usize);
    let sdr = |p: &[u8], w, h, j: &str| run_c_abi_bgra_frames(p, w, h, j, &[0]).remove(0);
    let log = |p: &[[f32; 3]], w, h, j: &str| {
        run_c_abi_p010_frames(
            p,
            w,
            h,
            j,
            NegativeTransfer::AppleLog,
            LogTransferKind::AppleLogBt2020,
            &[0],
        )
        .remove(0)
    };
    for (wire, inv, swap) in D4_CASES {
        let (dw, dh) = if swap { (h0, w0) } else { (w0, h0) };
        let (up_rgb, up_log) = build_d4_pair(dw, dh);
        let sens_rgb = d4_rgb8(inv, &up_rgb, dw as usize, dh as usize, swap);
        let sens_log = d4_map(inv, &up_log, dw as usize, dh as usize, swap);
        let fwd = |buf: &[u8]| d4_rgb8(wire, buf, sw, sh, swap);
        let tagged = tag(&up_json, wire);
        let want_sdr = sdr(&up_rgb, dw, dh, &up_json);
        assert_eq!(
            fwd(&sdr(&sens_rgb, w0, h0, &tagged)),
            want_sdr,
            "BGRA {wire}"
        );
        let want_log = log(&up_log, dw, dh, &up_json);
        assert_eq!(
            fwd(&log(&sens_log, w0, h0, &tagged)),
            want_log,
            "P010 {wire}"
        );
        if wire == "r90" {
            let bad = fwd(&sdr(&sens_rgb, w0, h0, &up_json));
            assert!(
                bad.iter()
                    .zip(&want_sdr)
                    .any(|(a, b)| a.abs_diff(*b) >= D4_MIN_UNTAGGED_DIFF_LSB)
            );
            let lt = tag(&local_json, wire);
            assert_eq!(
                fwd(&sdr(&sens_rgb, w0, h0, &lt)),
                sdr(&up_rgb, dw, dh, &local_json)
            );
            assert_eq!(
                fwd(&log(&sens_log, w0, h0, &lt)),
                log(&up_log, dw, dh, &local_json)
            );
        }
    }
}
