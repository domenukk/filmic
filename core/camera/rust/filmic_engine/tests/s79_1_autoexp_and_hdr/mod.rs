//! Temporal auto-exposure, HDR Display P3 metadata-strip, and thread-isolated video recipe tests
//! for `s79_1_privacy_video_grain_and_autoexp_test`.

use std::{fs, sync::PoisonError};

use filmic_engine::{
    api::video::{HardwareLogSource, develop_log_video_clip_frames_flat, grade_sdr_video_frame},
    capture::photo_frame::cli_framing::run_framed_single_develop_with_outcome,
    cli::{OutputBitDepthArg, execute_burst_develop},
    color_science::jpeg_has_iso21496_gain_map,
    native_video_bridge::{
        active_video_grade_recipe, build_structured_test_pattern_rgb,
        grade_rgb_frame_with_recipe_in_place, reset_native_video_recording_scratch,
        set_active_video_grade_recipe, sync_active_video_recipe_from_json,
    },
    presets::{FilmStockId, preset_for_stock},
    recipe::FilmRecipe,
    video_pipeline::{
        TemporalAutoExposureConfig, VideoTemporalAutoExposure,
        grade_video_frame_rgb_with_temporal_ae, prepare_smoothed_video_frame_recipe,
    },
};

use super::{
    AE_BRIGHT_SRGB, AE_DARK_SRGB, AE_MID_SRGB, AE_STEP_DT_S, FRAME_DT_30FPS, RGB_CHANNELS,
    VIDEO_BRIDGE_LOCK, VIDEO_H, VIDEO_W, assert_zero_privacy_leaks,
    build_synthetic_dng_with_secret_metadata, build_tagged_source_jpeg, encode_test_log8,
    framed_shared_options, read_bytes,
};

fn build_letterboxed_srgb_frame(luma_code: u8) -> Vec<u8> {
    let mut rgb = vec![0_u8; (VIDEO_W * VIDEO_H) as usize * RGB_CHANNELS];
    let top_bar = VIDEO_H / 4;
    for y in top_bar..(VIDEO_H - top_bar) {
        let row_start = (y * VIDEO_W) as usize * RGB_CHANNELS;
        rgb[row_start..row_start + (VIDEO_W as usize) * RGB_CHANNELS].fill(luma_code);
    }
    rgb
}

fn assert_temporal_ae_concurrent_workers(
    cfg: TemporalAutoExposureConfig,
    dark_frame: &[u8],
    base_recipe: &FilmRecipe,
) {
    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for worker_idx in 0_u64..2 {
            handles.push(scope.spawn(move || {
                let mut ae = VideoTemporalAutoExposure::new(cfg);
                let (graded_0, r0) = grade_video_frame_rgb_with_temporal_ae(
                    &mut ae,
                    dark_frame,
                    (VIDEO_W, VIDEO_H),
                    base_recipe,
                    Some(FilmStockId::NostalgicSun),
                    f32::NAN,
                    worker_idx * 10,
                )
                .expect("grade frame 0 with temporal AE");
                let (graded_1, r1) = grade_video_frame_rgb_with_temporal_ae(
                    &mut ae,
                    dark_frame,
                    (VIDEO_W, VIDEO_H),
                    base_recipe,
                    Some(FilmStockId::NostalgicSun),
                    FRAME_DT_30FPS,
                    worker_idx * 10 + 1,
                )
                .expect("grade frame 1 with temporal AE");
                assert_eq!(graded_0.len(), dark_frame.len());
                assert_eq!(graded_1.len(), dark_frame.len());
                assert_ne!(
                    graded_0, graded_1,
                    "grain must advance across temporal-AE frames"
                );
                assert!(r0.exposure_delta_ev.is_finite() && r1.exposure_delta_ev.is_finite());
                assert!(
                    r1.exposure_delta_ev > 0.5,
                    "dark scene must command positive EV lift"
                );
            }));
        }
        for handle in handles {
            handle.join().expect("temporal AE worker thread");
        }
    });
}

#[test]
fn video_temporal_auto_exposure_asymmetric_iir_and_concurrent_safety() {
    let cfg = TemporalAutoExposureConfig {
        rate_up_hz: 4.0,
        rate_down_hz: 0.6,
        min_ev_delta: -2.5,
        max_ev_delta: 2.5,
        ..TemporalAutoExposureConfig::default()
    };
    let mid_frame = build_letterboxed_srgb_frame(AE_MID_SRGB);
    let bright_frame = build_letterboxed_srgb_frame(AE_BRIGHT_SRGB);
    let dark_frame = build_letterboxed_srgb_frame(AE_DARK_SRGB);
    let base_recipe = preset_for_stock(FilmStockId::NostalgicSun).recipe;

    let mut ae_up = VideoTemporalAutoExposure::new(cfg);
    let (r_init, read_init) = prepare_smoothed_video_frame_recipe(
        &mut ae_up,
        &mid_frame,
        VIDEO_W,
        VIDEO_H,
        &base_recipe,
        FRAME_DT_30FPS,
        0,
    )
    .expect("initial AE frame");
    assert_eq!(
        read_init.active_pixel_count,
        u64::from(VIDEO_W * (VIDEO_H / 2))
    );
    assert_eq!(
        read_init.rejected_black_count,
        u64::from(VIDEO_W * (VIDEO_H / 2))
    );
    assert!(r_init.denoise_luma.abs() <= f32::EPSILON);
    assert!(r_init.denoise_chroma.abs() <= f32::EPSILON);

    let (_, read_up) = prepare_smoothed_video_frame_recipe(
        &mut ae_up,
        &bright_frame,
        VIDEO_W,
        VIDEO_H,
        &base_recipe,
        AE_STEP_DT_S,
        1,
    )
    .expect("brightening step");
    let step_up = (read_up.smoothed_log2_luma - read_init.smoothed_log2_luma).abs();

    let mut ae_down = VideoTemporalAutoExposure::new(cfg);
    let (_, read_down_init) = prepare_smoothed_video_frame_recipe(
        &mut ae_down,
        &mid_frame,
        VIDEO_W,
        VIDEO_H,
        &base_recipe,
        FRAME_DT_30FPS,
        0,
    )
    .expect("initial down AE frame");
    let (_, read_down) = prepare_smoothed_video_frame_recipe(
        &mut ae_down,
        &dark_frame,
        VIDEO_W,
        VIDEO_H,
        &base_recipe,
        AE_STEP_DT_S,
        1,
    )
    .expect("darkening step");
    let step_down = (read_down.smoothed_log2_luma - read_down_init.smoothed_log2_luma).abs();
    assert!(
        step_up > step_down * 1.5,
        "brightening rate_up_hz must adapt faster than darkening rate_down_hz (up={step_up}, down={step_down})"
    );

    assert_temporal_ae_concurrent_workers(cfg, &dark_frame, &base_recipe);
}

fn assert_hdr_p3_stripped_output(
    bytes: &[u8],
    name: &str,
    expect_jpeg_gm: bool,
    expect_icc: bool,
    expect_jxl_gm: bool,
) {
    assert_zero_privacy_leaks(bytes, name);
    if expect_jpeg_gm {
        assert!(
            jpeg_has_iso21496_gain_map(bytes),
            "{name} must preserve ISO/TS 21496-1 APP2 gain map after --strip-metadata"
        );
        assert!(
            gainmap_iso::extract_jpeg_gain_map(bytes).is_some(),
            "{name} must remain a decodable Ultra HDR MPF + ISO 21496-1 container"
        );
    }
    if expect_icc {
        let icc = img_codecs::extract_container_icc_profile(bytes)
            .unwrap_or_else(|| panic!("{name} must preserve embedded ICC profile"));
        assert!(!icc.is_empty(), "{name} ICC profile must be non-empty");
        assert!(
            img_codecs::detect_embedded_display_p3_profile(&icc).is_some(),
            "{name} ICC profile must identify Display P3"
        );
    }
    if expect_jxl_gm {
        assert!(
            img_codecs::has_jxl_gain_map_box(bytes),
            "{name} must preserve ISO 21496-1 jhgm gain-map box after --strip-metadata"
        );
    }
}

#[test]
fn hdr_display_p3_strip_metadata_preserves_iso21496_gain_maps_and_icc_profiles() {
    const TEST_HDR_HEADROOM: f32 = 1.5;
    let tmp = tempfile::tempdir().expect("tempdir");
    let src_jpeg = tmp.path().join("hdr_src.jpg");
    fs::write(&src_jpeg, build_tagged_source_jpeg()).expect("write hdr_src.jpg");
    let dng_a = tmp.path().join("hdr_burst_0.dng");
    let dng_b = tmp.path().join("hdr_burst_1.dng");
    fs::write(&dng_a, build_synthetic_dng_with_secret_metadata(0)).expect("write hdr_burst_0.dng");
    fs::write(&dng_b, build_synthetic_dng_with_secret_metadata(9)).expect("write hdr_burst_1.dng");
    let hdr_p3_opts = |depth: OutputBitDepthArg| {
        let mut opts = framed_shared_options(depth, true);
        opts.emulsion.hdr_headroom = Some(TEST_HDR_HEADROOM);
        opts.emulsion.gamut = Some("display-p3".to_string());
        opts
    };

    for (name, depth, jpeg_gm, icc, jxl_gm) in [
        ("hdr_p3.jpg", OutputBitDepthArg::Bits8, true, true, false),
        ("hdr_p3_8.png", OutputBitDepthArg::Bits8, false, true, false),
        (
            "hdr_p3_16.png",
            OutputBitDepthArg::Bits16,
            false,
            true,
            false,
        ),
        (
            "hdr_p3_16.tif",
            OutputBitDepthArg::Bits16,
            false,
            true,
            false,
        ),
        ("hdr_p3.webp", OutputBitDepthArg::Bits8, false, true, false),
        ("hdr_p3_8.jxl", OutputBitDepthArg::Bits8, false, false, true),
        (
            "hdr_p3_16.jxl",
            OutputBitDepthArg::Bits16,
            false,
            false,
            true,
        ),
    ] {
        let out = tmp.path().join(name);
        run_framed_single_develop_with_outcome(&src_jpeg, &out, &hdr_p3_opts(depth))
            .expect("framed HDR P3 strip develop");
        assert_hdr_p3_stripped_output(&read_bytes(&out), name, jpeg_gm, icc, jxl_gm);
    }

    for (name, depth, jpeg_gm) in [
        ("burst_hdr_p3.jpg", OutputBitDepthArg::Bits8, true),
        ("burst_hdr_p3_8.png", OutputBitDepthArg::Bits8, false),
    ] {
        let out = tmp.path().join(name);
        execute_burst_develop(
            &[dng_a.clone(), dng_b.clone()],
            &out,
            None,
            &hdr_p3_opts(depth),
            false,
        )
        .expect("burst HDR P3 strip develop");
        assert_hdr_p3_stripped_output(&read_bytes(&out), name, jpeg_gm, true, false);
    }
}

fn mean_channel_byte(buf: &[u8]) -> f64 {
    let denom = f64::from(u32::try_from(buf.len().max(1)).expect("buffer length fits u32"));
    buf.iter().map(|&b| f64::from(b)).sum::<f64>() / denom
}

#[test]
fn production_video_apis_wire_temporal_ae_when_smart_exposure_enabled() {
    const DARK_LOG_CODE_10BIT: u16 = 220;
    let _guard = VIDEO_BRIDGE_LOCK
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    reset_native_video_recording_scratch();

    let dark_sdr = build_letterboxed_srgb_frame(AE_DARK_SRGB);
    let mut fixed = preset_for_stock(FilmStockId::NostalgicSun).recipe;
    fixed.grain_amount = 0.0;
    fixed.smart_exposure = false;
    let mut auto = fixed.clone();
    auto.smart_exposure = true;

    let fixed_out = grade_sdr_video_frame(
        dark_sdr.clone(),
        VIDEO_W,
        VIDEO_H,
        fixed.clone(),
        Some(FilmStockId::NostalgicSun),
        0,
    )
    .expect("fixed SDR video frame");
    let auto_out = grade_sdr_video_frame(
        dark_sdr,
        VIDEO_W,
        VIDEO_H,
        auto.clone(),
        Some(FilmStockId::NostalgicSun),
        0,
    )
    .expect("temporal AE SDR video frame");
    assert!(
        mean_channel_byte(&auto_out) > mean_channel_byte(&fixed_out) + 12.0,
        "smart_exposure=true must lift dark SDR video via VideoTemporalAutoExposure"
    );

    let dark_log = vec![DARK_LOG_CODE_10BIT; (VIDEO_W * VIDEO_H) as usize * RGB_CHANNELS * 2];
    let log_fixed = develop_log_video_clip_frames_flat(
        dark_log.clone(),
        2,
        VIDEO_W,
        VIDEO_H,
        fixed,
        HardwareLogSource::FilmicLogFromRaw,
        Some(FilmStockId::NostalgicSun),
    )
    .expect("fixed flat 10-bit log clip");
    let log_auto = develop_log_video_clip_frames_flat(
        dark_log,
        2,
        VIDEO_W,
        VIDEO_H,
        auto,
        HardwareLogSource::FilmicLogFromRaw,
        Some(FilmStockId::NostalgicSun),
    )
    .expect("temporal AE flat 10-bit log clip");
    assert!(
        mean_channel_byte(&log_auto) > mean_channel_byte(&log_fixed) + 8.0,
        "smart_exposure=true must lift dark 10-bit Log clip via VideoTemporalAutoExposure"
    );
}

#[test]
fn offline_video_recipe_sync_is_thread_isolated_and_reuses_simd_log_scratch() {
    let _guard = VIDEO_BRIDGE_LOCK
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    reset_native_video_recording_scratch();
    set_active_video_grade_recipe(None);
    let worker_recipe = preset_for_stock(FilmStockId::Golden200).recipe;
    let worker_json = worker_recipe.to_json().expect("serialize worker recipe");
    let parent_before = active_video_grade_recipe();
    std::thread::scope(|s| {
        s.spawn(|| {
            assert!(sync_active_video_recipe_from_json(&worker_json));
            assert_eq!(
                active_video_grade_recipe().and_then(|r| r.film_stock),
                Some(FilmStockId::Golden200)
            );
            assert!(!sync_active_video_recipe_from_json(""));
            assert_eq!(active_video_grade_recipe(), parent_before);
        })
        .join()
        .expect("worker thread");
    });
    assert_eq!(active_video_grade_recipe(), parent_before);

    let mut log_f0 = build_structured_test_pattern_rgb(VIDEO_W, VIDEO_H);
    encode_test_log8(&mut log_f0, false);
    let mut log_f1 = log_f0.clone();
    assert!(grade_rgb_frame_with_recipe_in_place(
        &mut log_f0,
        VIDEO_W,
        VIDEO_H,
        false,
        true,
        &worker_recipe,
        1
    ));
    assert!(grade_rgb_frame_with_recipe_in_place(
        &mut log_f1,
        VIDEO_W,
        VIDEO_H,
        false,
        true,
        &worker_recipe,
        2
    ));
    assert_ne!(log_f0, log_f1);
}
