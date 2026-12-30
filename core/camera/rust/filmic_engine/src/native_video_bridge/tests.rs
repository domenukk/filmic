use super::{
    BMP_HEADER_SIZE, NativeVideoGradeParams, YuvEncodeRequest, YuvSampleFormat,
    build_structured_test_pattern_rgb, c_abi::export_srgb_recipe_cube_lut,
    encode_rgb_to_bmp_bottom_up, encode_rgb_to_yuv_buffer, grade_rgb_frame_in_place,
    unpack_argb_ints_to_rgb, unpack_rgba_bytes_to_rgb,
};
use crate::{
    color_science::working_space::srgb_u8_to_linear_lut,
    constants::RGB_CHANNELS,
    presets::FilmStockId,
    recipe::{FilmRecipe, sanitize_recipe},
};

fn encode_test_srgb8_to_log8(rgb: &mut [u8], is_hlg: bool) {
    let kind = if is_hlg {
        yuv_log::LogTransferKind::Hlg10Bt2020
    } else {
        yuv_log::LogTransferKind::AcesCctAp1
    };
    let lut = srgb_u8_to_linear_lut();
    let linear: Vec<[f32; RGB_CHANNELS]> = rgb
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .map(|&[r, g, b]| {
            [
                lut[usize::from(r)],
                lut[usize::from(g)],
                lut[usize::from(b)],
            ]
        })
        .collect();
    let codes10 = yuv_log::encode_linear_rec2020_to_log_10bit(&linear, kind);
    for (dst, &code10) in rgb.iter_mut().zip(&codes10) {
        *dst = u8::try_from((code10 >> 2).min(u16::from(u8::MAX))).unwrap_or(u8::MAX);
    }
}

fn build_test_synthetic_mp4_header(
    width: i32,
    height: i32,
    fps: i32,
    duration_ms: i32,
    orientation_degrees: i32,
    colr_box: Option<&[u8]>,
) -> Vec<u8> {
    const FTYP_SIZE: u32 = 20;
    const MOOV_BASE_SIZE: u32 = 28;
    const MDAT_SIZE: u32 = 16;
    const ISOM_MINOR: u32 = 0x0000_0200;
    let colr = colr_box.unwrap_or(&[]);
    let colr_len = u32::try_from(colr.len()).unwrap_or(0);
    let mut buf = Vec::with_capacity((FTYP_SIZE + MOOV_BASE_SIZE + colr_len + MDAT_SIZE) as usize);
    buf.extend_from_slice(&FTYP_SIZE.to_be_bytes());
    buf.extend_from_slice(b"ftyp");
    buf.extend_from_slice(b"isom");
    buf.extend_from_slice(&ISOM_MINOR.to_be_bytes());
    buf.extend_from_slice(b"isom");
    buf.extend_from_slice(&(MOOV_BASE_SIZE + colr_len).to_be_bytes());
    buf.extend_from_slice(b"moov");
    buf.extend_from_slice(&width.to_be_bytes());
    buf.extend_from_slice(&height.to_be_bytes());
    buf.extend_from_slice(&fps.to_be_bytes());
    buf.extend_from_slice(&duration_ms.to_be_bytes());
    buf.extend_from_slice(&orientation_degrees.to_be_bytes());
    buf.extend_from_slice(colr);
    buf.extend_from_slice(&MDAT_SIZE.to_be_bytes());
    buf.extend_from_slice(b"mdat");
    buf.extend_from_slice(&i64::from(duration_ms).to_be_bytes());
    buf
}

/// The recording scratch and the native preview pool are process-wide (one camera, one
/// recording). Tests that reset or fill them must not interleave with each other, or one
/// test's reset empties another's scratch mid-assertion.
static PROCESS_VIDEO_SCRATCH_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn lock_process_video_scratch_for_test() -> std::sync::MutexGuard<'static, ()> {
    PROCESS_VIDEO_SCRATCH_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[test]
fn structured_test_pattern_and_in_place_grading_roundtrip() {
    let mut rgb = build_structured_test_pattern_rgb(32, 18);
    assert_eq!(rgb.len(), 32 * 18 * 3);
    let before = rgb.clone();
    encode_test_srgb8_to_log8(&mut rgb, false);
    assert_ne!(rgb, before);

    let params = NativeVideoGradeParams {
        exposure_ev: 0.25,
        contrast: 1.12,
        warmth: 0.1,
        tint: -0.05,
        saturation: 1.1,
        highlight_rolloff: 0.08,
        shadow_lift: 0.02,
        grain_amount: 0.15,
    };
    assert!(grade_rgb_frame_in_place(
        &mut rgb, 32, 18, false, &params, 7, true
    ));
    let bmp = encode_rgb_to_bmp_bottom_up(&rgb, 32, 18);
    assert_eq!(&bmp[0..2], b"BM");
    assert!(bmp.len() > BMP_HEADER_SIZE);
}

#[test]
fn unpack_argb_and_rgba_produce_expected_rgb() {
    let argb = [0xFF11_2233_u32.cast_signed(), 0x8044_5566_u32.cast_signed()];
    let mut rgb = [0_u8; 6];
    assert!(unpack_argb_ints_to_rgb(&argb, &mut rgb));
    assert_eq!(rgb, [0x11, 0x22, 0x33, 0x44, 0x55, 0x66]);

    let rgba = [10_u8, 20, 30, 255, 40, 50, 60, 128];
    let mut unpacked_rgba = [0_u8; 6];
    assert!(unpack_rgba_bytes_to_rgb(&rgba, &mut unpacked_rgba));
    assert_eq!(unpacked_rgba, [10, 20, 30, 40, 50, 60]);
}

#[test]
fn encode_rgb_to_yuv_buffer_sdr_and_p010() {
    let rgb = build_structured_test_pattern_rgb(8, 8);
    let request = |format| YuvEncodeRequest {
        rgb: &rgb,
        src_width: 8,
        src_height: 8,
        dst_width: 8,
        dst_height: 8,
        format,
    };
    let mut yuv8 = vec![0_u8; 8 * 8 * 3 / 2];
    let written8 = encode_rgb_to_yuv_buffer(&request(YuvSampleFormat::Sdr8), yuv8.len(), &mut yuv8);
    assert_eq!(written8, 96);
    assert!(yuv8.iter().any(|&b| b != 0));

    let mut p010 = vec![0_u8; 8 * 8 * 3];
    let written10 =
        encode_rgb_to_yuv_buffer(&request(YuvSampleFormat::Log10), p010.len(), &mut p010);
    assert_eq!(written10, 192);
    assert!(p010.iter().any(|&b| b != 0));
}

#[test]
fn export_srgb_recipe_cube_lut_parses_cleanly() {
    let recipe = FilmRecipe {
        name: "Golden Test".to_string(),
        ..FilmRecipe::default()
    };
    let cube = export_srgb_recipe_cube_lut(&recipe, Some(FilmStockId::Golden200), 2);
    let parsed = crate::presets::CubeLut3D::parse(&cube).expect("valid 2x2x2 cube");
    assert_eq!(parsed.title.as_deref(), Some("Golden Test 2x2x2"));
    assert_eq!(parsed.dimension, 2);

    let base_5 = crate::presets::CubeLut3D::parse(&export_srgb_recipe_cube_lut(&recipe, None, 5))
        .expect("parse base 5x5x5 cube");
    let mut graded_recipe = recipe;
    graded_recipe.color_balance_three_way = crate::recipe::ColorBalanceThreeWay {
        midtone_hue_deg: 40.0,
        midtone_saturation: 0.45,
        midtone_luma: 0.08,
        shadow_luma: -0.06,
        highlight_luma: 0.05,
    };
    graded_recipe
        .color_slices
        .push(crate::recipe::TargetedColorSlice {
            target_hue_deg: 36.0,
            target_chroma: 0.10,
            target_lightness: 0.55,
            smoothness_deg: 65.0,
            hue_shift_deg: 20.0,
            saturation_delta: 0.30,
            lightness_delta: 0.08,
            uniformity: 0.20,
            isolate_range_preview: false,
        });
    let adv_5 =
        crate::presets::CubeLut3D::parse(&export_srgb_recipe_cube_lut(&graded_recipe, None, 5))
            .expect("parse advanced 5x5x5 cube");
    let max_diff = base_5
        .rgba_floats
        .iter()
        .zip(adv_5.rgba_floats.iter())
        .map(|(&a, &b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_diff > 0.02,
        "export_srgb_recipe_cube_lut must bake color_balance_three_way + color_slices (max_diff={max_diff:.6})"
    );
}

#[test]
fn shared_recipe_json_xmp_sidecar_and_mp4_header_roundtrip() {
    let json = r#"{"exposure_compensation":0.5,"contrast":1.2,"temperature":6150.0,"tint":25.0,"saturation":1.15,"highlight_rolloff":0.2,"shadow_lift":0.05,"grain_amount":0.18}"#;
    let params = NativeVideoGradeParams::from_recipe_json(json);
    assert!((params.exposure_ev - 0.5).abs() < 1e-4);
    assert!((params.contrast - 1.2).abs() < 1e-4);
    assert!((params.warmth - 0.1).abs() < 1e-4);
    assert!((params.tint - 0.25).abs() < 1e-4);
    assert!((params.grain_amount - 0.18).abs() < 1e-4);

    let xmp =
        crate::native_video_bridge::build_video_xmp_sidecar_xml(json, "hlg10", 1920, 1080, 24);
    assert!(crate::native_video_bridge::video_xmp_sidecar_matches_recipe(&xmp, json));
    assert!(
        !crate::native_video_bridge::video_xmp_sidecar_matches_recipe(
            &xmp,
            r#"{"exposure_compensation":-1.0}"#
        )
    );
    let tricky_json = "{\"name\":\"A&B <C> ]]> 'quote' \\n\\t\",\"contrast\":1.18}";
    let tricky_xmp = crate::native_video_bridge::build_video_xmp_sidecar_xml(
        tricky_json,
        "none",
        1920,
        1080,
        30,
    );
    assert_eq!(
        crate::native_video_bridge::extract_recipe_json_from_video_xmp(&tricky_xmp).as_deref(),
        Some(tricky_json)
    );

    let mut bench_out = [0.0_f64; 16 * crate::native_video_bridge::BENCHMARK_MODE_FIELD_COUNT];
    let count = crate::native_video_bridge::plan_and_benchmark_video_modes(
        &[(1920, 1080, 60), (2560, 1440, 30)],
        true,
        true,
        true,
        &mut bench_out,
    );
    assert!(
        count >= 8,
        "should include hardware 1440p tier alongside cinema tiers"
    );

    let colr = crate::native_video_bridge::build_mp4_colr_box_for_log_wire("hlg10");
    assert_eq!(&colr[4..12], b"colrnclx");
    let mp4 = build_test_synthetic_mp4_header(1920, 1080, 24, 2500, 90, Some(&colr));
    let parsed = crate::native_video_bridge::parse_synthetic_mp4_header_bytes(&mp4)
        .expect("synthetic header should parse");
    assert_eq!(parsed, [1920, 1080, 24, 2500, 90]);
}

#[test]
fn zero_clone_video_scratch_encodes_staged_yuv_and_poster_bmp() {
    let _scratch_guard = lock_process_video_scratch_for_test();
    crate::native_video_bridge::reset_native_video_recording_scratch();
    let y_data = vec![140_u8; 16 * 12];
    let u_data = vec![110_u8; 8 * 6];
    let v_data = vec![150_u8; 8 * 6];
    let plane = |data, row_stride| crate::yuv_preview::YuvPlane {
        data,
        row_stride,
        pixel_stride: 1,
    };
    let params = crate::yuv_preview::YuvToRgbParams {
        src_width: 16,
        src_height: 12,
        target_width: 16,
        target_height: 12,
        sensor_orientation_degrees: 0,
        mirror_horizontal: false,
        crop_factor: 1.0,
    };
    assert!(crate::native_video_bridge::stage_yuv_for_video(
        plane(&y_data, 16),
        plane(&u_data, 8),
        plane(&v_data, 8),
        &params,
    ));
    assert!(crate::native_video_bridge::materialize_staged_video_frame().is_some());
    let mut yuv = vec![0_u8; 16 * 12 * 3 / 2];
    let written = crate::native_video_bridge::encode_latest_graded_video_to_yuv_buffer(
        16,
        12,
        yuv.len(),
        YuvSampleFormat::Sdr8,
        &mut yuv,
    );
    assert_eq!(written, yuv.len());
    let poster_bmp = crate::native_video_bridge::encode_scratch_poster_bmp_bottom_up()
        .expect("poster bmp should exist");
    assert_eq!(&poster_bmp[0..2], b"BM");
}

#[test]
fn recipe_video_grading_matches_grade_video_frame_rgb_and_still_pipeline() {
    let _scratch_guard = lock_process_video_scratch_for_test();
    crate::native_video_bridge::reset_native_video_recording_scratch();
    let (w, h) = (16_u32, 12_u32);
    let src_rgb = build_structured_test_pattern_rgb(w, h);
    let mut graded_rgb = src_rgb.clone();

    let preset = crate::presets::preset_for_stock(FilmStockId::SundayMorning);
    let recipe_json = preset.recipe.to_json().expect("recipe JSON");
    let frame_index = 0_u64;

    assert!(crate::native_video_bridge::grade_rgb_with_recipe_in_place(
        &mut graded_rgb,
        w,
        h,
        &recipe_json,
        Some("SundayMorning"),
        frame_index,
    ));

    let expected_video_rgb = crate::video_pipeline::grade_video_frame_rgb(
        &src_rgb,
        w,
        h,
        &preset.recipe,
        Some(FilmStockId::SundayMorning),
        frame_index,
    )
    .expect("grade_video_frame_rgb should succeed");

    for (&actual, &expected) in graded_rgb.iter().zip(expected_video_rgb.iter()) {
        assert!(
            actual.abs_diff(expected) <= 1,
            "graded_rgb byte {actual} differed from grade_video_frame_rgb byte {expected} by > 1 LSB"
        );
    }

    let mut still_recipe = sanitize_recipe(preset.recipe.clone()).for_rgb_input();
    still_recipe.log_mode = crate::recipe::SensorLogMode::LinearScene;
    still_recipe.time = crate::video_pipeline::next_video_frame_grain_seed(0, frame_index);
    let lut = crate::presets::resolve_active_lut_33(Some(FilmStockId::SundayMorning));
    let (still_rgb, _backend) = crate::pipeline::grading::grade_rgb_or_fallback(
        &src_rgb,
        w,
        h,
        &still_recipe,
        lut.as_deref().map(Vec::as_slice),
        Some(FilmStockId::SundayMorning),
    );
    for (&actual, &still) in graded_rgb.iter().zip(still_rgb.iter()) {
        assert!(
            actual.abs_diff(still) <= 1,
            "graded_rgb byte {actual} differed from still grade_rgb_or_fallback byte {still} by > 1 LSB"
        );
    }
}

#[test]
fn stage_yuv_for_video_preserves_preview_pool_and_p010_uv_stride_does_not_overlap() {
    let _preview_guard = crate::preview_buffer::NATIVE_PREVIEW_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _scratch_guard = lock_process_video_scratch_for_test();
    crate::native_video_bridge::reset_native_video_recording_scratch();
    let preview_rgb = vec![42_u8; 8 * 6 * RGB_CHANNELS];
    crate::preview_buffer::update_native_preview_rgb(&preview_rgb, 8, 6);

    let y_data = vec![140_u8; 16 * 12];
    let u_data = vec![110_u8; 8 * 6];
    let v_data = vec![150_u8; 8 * 6];
    let plane = |data, row_stride| crate::yuv_preview::YuvPlane {
        data,
        row_stride,
        pixel_stride: 1,
    };
    let params = crate::yuv_preview::YuvToRgbParams {
        src_width: 16,
        src_height: 12,
        target_width: 16,
        target_height: 12,
        sensor_orientation_degrees: 0,
        mirror_horizontal: false,
        crop_factor: 1.0,
    };
    assert!(crate::native_video_bridge::stage_yuv_for_video(
        plane(&y_data, 16),
        plane(&u_data, 8),
        plane(&v_data, 8),
        &params,
    ));
    assert!(
        crate::preview_buffer::latest_native_preview_rgb(8, 6).is_some(),
        "stage_yuv_for_video must not overwrite 8x6 viewfinder preview buffer"
    );

    let mut y_p010 = vec![0_u8; 16 * 12 * 2];
    let mut uv_p010 = vec![0_u8; 8 * 6 * 4];
    let mut y_write = crate::native_video_bridge::YuvWritePlane {
        data: &mut y_p010,
        row_stride: 16 * 2,
        pixel_stride: 2,
    };
    let mut u_write = crate::native_video_bridge::YuvWritePlane {
        data: &mut uv_p010,
        row_stride: 8 * 4,
        pixel_stride: 2, // Reports 2 bytes per sample; encoder must enforce >= 4 bytes per UV pair
    };
    let (_, _, staged) = crate::native_video_bridge::latest_graded_video_scratch_rgb().unwrap();
    let request = YuvEncodeRequest {
        rgb: &staged,
        src_width: 16,
        src_height: 12,
        dst_width: 16,
        dst_height: 12,
        format: YuvSampleFormat::Log10,
    };
    assert!(crate::native_video_bridge::encode_rgb_to_yuv_planes(
        &request,
        &mut y_write,
        &mut u_write,
        None,
    ));
    assert_eq!(&uv_p010[0..2], &uv_p010[4..6]);
    assert_eq!(&uv_p010[2..4], &uv_p010[6..8]);
    assert_ne!(&uv_p010[0..2], &uv_p010[2..4]);
}

#[test]
fn concurrent_stage_yuv_and_encode_scratch_never_sees_empty_scratch() {
    // Frames carry sensor capture timestamps, as staged by the Android camera thread.
    const FRAME_INTERVAL_NANOS: i64 = 33_333_333;
    let _scratch_guard = lock_process_video_scratch_for_test();
    crate::native_video_bridge::reset_native_video_recording_scratch();
    let y_data = vec![148_u8; 16 * 12];
    let u_data = vec![118_u8; 8 * 6];
    let v_data = vec![142_u8; 8 * 6];
    let params = crate::yuv_preview::YuvToRgbParams {
        src_width: 16,
        src_height: 12,
        target_width: 16,
        target_height: 12,
        sensor_orientation_degrees: 0,
        mirror_horizontal: false,
        crop_factor: 1.0,
    };
    assert!(crate::native_video_bridge::stage_yuv_for_video_at(
        crate::yuv_preview::YuvPlane {
            data: &y_data,
            row_stride: 16,
            pixel_stride: 1,
        },
        crate::yuv_preview::YuvPlane {
            data: &u_data,
            row_stride: 8,
            pixel_stride: 1,
        },
        crate::yuv_preview::YuvPlane {
            data: &v_data,
            row_stride: 8,
            pixel_stride: 1,
        },
        &params,
        0,
    ));

    std::thread::scope(|s| {
        s.spawn(|| {
            for frame in 1..=120 {
                assert!(crate::native_video_bridge::stage_yuv_for_video_at(
                    crate::yuv_preview::YuvPlane {
                        data: &y_data,
                        row_stride: 16,
                        pixel_stride: 1,
                    },
                    crate::yuv_preview::YuvPlane {
                        data: &u_data,
                        row_stride: 8,
                        pixel_stride: 1,
                    },
                    crate::yuv_preview::YuvPlane {
                        data: &v_data,
                        row_stride: 8,
                        pixel_stride: 1,
                    },
                    &params,
                    frame * FRAME_INTERVAL_NANOS,
                ));
            }
        });
        s.spawn(|| {
            let mut p010 = vec![0_u8; 16 * 12 * 3];
            for _ in 0..120 {
                // Mirrors the Android encode worker: materialize (if a frame arrived), then encode.
                if let Some(pts_ns) = crate::native_video_bridge::materialize_staged_video_frame() {
                    assert!(pts_ns >= 0);
                }
                let written = crate::native_video_bridge::encode_latest_graded_video_to_yuv_buffer(
                    16,
                    12,
                    p010.len(),
                    YuvSampleFormat::Log10,
                    &mut p010,
                );
                assert_eq!(
                    written,
                    p010.len(),
                    "concurrent encode must never see empty video scratch or produce 0 bytes"
                );
                assert!(
                    p010.iter().any(|&b| b != 0),
                    "encoded P010 buffer must never be all-zero (solid green frame)"
                );
            }
        });
    });
}

/// Each encode must take the timestamp of the frame it actually encodes: materializing returns
/// the newest staged frame's capture time exactly once, and `None` until another frame arrives.
#[test]
fn materialize_pairs_each_staged_frame_with_its_own_capture_timestamp() {
    const SRC_W: u32 = 16;
    const SRC_H: u32 = 12;
    const FIRST_NANOS: i64 = 1_000_000_000;
    const SECOND_NANOS: i64 = 1_033_333_333;
    const THIRD_NANOS: i64 = 1_066_666_666;
    let _guard = lock_process_video_scratch_for_test();
    crate::native_video_bridge::reset_native_video_recording_scratch();
    let (w, h) = (SRC_W as usize, SRC_H as usize);
    let y_data = vec![120_u8; w * h];
    let c_data = vec![128_u8; (w / 2) * (h / 2)];
    let plane = |data, row_stride| crate::yuv_preview::YuvPlane {
        data,
        row_stride,
        pixel_stride: 1,
    };
    let params = crate::yuv_preview::YuvToRgbParams {
        src_width: SRC_W,
        src_height: SRC_H,
        target_width: SRC_W,
        target_height: SRC_H,
        sensor_orientation_degrees: 0,
        mirror_horizontal: false,
        crop_factor: 1.0,
    };
    let stage = |nanos| {
        crate::native_video_bridge::stage_yuv_for_video_at(
            plane(&y_data, w),
            plane(&c_data, w / 2),
            plane(&c_data, w / 2),
            &params,
            nanos,
        )
    };
    assert_eq!(
        crate::native_video_bridge::materialize_staged_video_frame(),
        None
    );
    assert!(stage(FIRST_NANOS));
    assert_eq!(
        crate::native_video_bridge::materialize_staged_video_frame(),
        Some(FIRST_NANOS)
    );
    assert_eq!(
        crate::native_video_bridge::materialize_staged_video_frame(),
        None,
        "an already-encoded frame must not be handed out again"
    );
    // Two frames staged before the worker runs: only the newest is encoded, with its own time.
    assert!(stage(SECOND_NANOS));
    assert!(stage(THIRD_NANOS));
    assert_eq!(
        crate::native_video_bridge::materialize_staged_video_frame(),
        Some(THIRD_NANOS)
    );
    crate::native_video_bridge::reset_native_video_recording_scratch();
}

#[test]
fn mp4_colr_box_tags_cpu_filmic_log_as_bt709_full_and_hw_hlg10_as_bt2020() {
    let cpu_log = crate::native_video_bridge::build_mp4_colr_box_for_log_wire("filmicLogFromRaw");
    assert_eq!(&cpu_log[4..12], b"colrnclx");
    // primaries=1 (BT.709), transfer=1 (BT.709), matrix=1 (BT.709), full-range=0x80
    assert_eq!(u16::from_be_bytes([cpu_log[12], cpu_log[13]]), 1);
    assert_eq!(u16::from_be_bytes([cpu_log[14], cpu_log[15]]), 1);
    assert_eq!(u16::from_be_bytes([cpu_log[16], cpu_log[17]]), 1);
    assert_eq!(cpu_log[18], 0x80);

    let hlg10 = crate::native_video_bridge::build_mp4_colr_box_for_log_wire("hlg10");
    assert_eq!(&hlg10[4..12], b"colrnclx");
    // primaries=9 (BT.2020), transfer=18 (HLG), matrix=9 (BT.2020), limited-range=0x00
    assert_eq!(u16::from_be_bytes([hlg10[12], hlg10[13]]), 9);
    assert_eq!(u16::from_be_bytes([hlg10[14], hlg10[15]]), 18);
    assert_eq!(u16::from_be_bytes([hlg10[16], hlg10[17]]), 9);
    assert_eq!(hlg10[18], 0x00);

    let apple_log = crate::native_video_bridge::build_mp4_colr_box_for_log_wire("appleLog");
    assert_eq!(u16::from_be_bytes([apple_log[12], apple_log[13]]), 9);
    assert_eq!(u16::from_be_bytes([apple_log[14], apple_log[15]]), 2);
    assert_eq!(u16::from_be_bytes([apple_log[16], apple_log[17]]), 9);
}

#[test]
fn c_abi_audio_stretch_session_matches_oneshot_and_rejects_bad_inputs() {
    use crate::native_video_bridge::c_abi::{
        filmic_audio_stretch_pcm16_free, filmic_audio_stretch_session_create,
        filmic_audio_stretch_session_destroy, filmic_audio_stretch_session_flush_pcm16,
        filmic_audio_stretch_session_push_pcm16, filmic_audio_stretch_session_set_speed,
    };

    assert_eq!(filmic_audio_stretch_session_create(48_000, 0, 0.5), 0);
    assert_eq!(filmic_audio_stretch_session_create(48_000, 2, 0.1), 0);
    assert!(!filmic_audio_stretch_session_set_speed(0, 0.5));
    // SAFETY: null pointers intentionally exercise boundary rejection.
    unsafe {
        assert!(!filmic_audio_stretch_session_push_pcm16(
            1,
            std::ptr::null(),
            4,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        ));
        assert!(!filmic_audio_stretch_session_flush_pcm16(
            1,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        ));
        filmic_audio_stretch_pcm16_free(std::ptr::null_mut(), 0);
    }

    let sr = 48_000_u32;
    let frames = 16_000_usize;
    let mut src = Vec::with_capacity(frames * 2);
    for f in 0..frames {
        #[expect(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            reason = "test fixture"
        )]
        {
            let t = (f as f32) / 48_000.0;
            src.push(((core::f32::consts::TAU * 440.0 * t).sin() * 16_000.0).round() as i16);
            src.push(((core::f32::consts::TAU * 440.0 * t + 0.6).sin() * 14_000.0).round() as i16);
        }
    }
    let oneshot =
        crate::video_pipeline::time_stretch_pcm16_interleaved(&src, sr, 2, 0.5).expect("oneshot");
    let handle = filmic_audio_stretch_session_create(sr, 2, 0.5);
    assert_ne!(handle, 0);
    let mut streamed = Vec::with_capacity(oneshot.len());
    for chunk in src.chunks(3_333 * 2) {
        let mut out_ptr = std::ptr::null_mut();
        let mut out_len = 0_usize;
        // SAFETY: valid slice and writable out params; returned buffer freed immediately below.
        unsafe {
            assert!(filmic_audio_stretch_session_push_pcm16(
                handle,
                chunk.as_ptr(),
                chunk.len(),
                &raw mut out_ptr,
                &raw mut out_len,
            ));
            if !out_ptr.is_null() && out_len > 0 {
                streamed.extend_from_slice(std::slice::from_raw_parts(out_ptr, out_len));
                filmic_audio_stretch_pcm16_free(out_ptr, out_len);
            }
        }
    }
    let mut tail_ptr = std::ptr::null_mut();
    let mut tail_len = 0_usize;
    // SAFETY: valid writable out params; returned buffer freed immediately below.
    unsafe {
        assert!(filmic_audio_stretch_session_flush_pcm16(
            handle,
            &raw mut tail_ptr,
            &raw mut tail_len,
        ));
        if !tail_ptr.is_null() && tail_len > 0 {
            streamed.extend_from_slice(std::slice::from_raw_parts(tail_ptr, tail_len));
            filmic_audio_stretch_pcm16_free(tail_ptr, tail_len);
        }
    }
    assert!(filmic_audio_stretch_session_set_speed(handle, 1.5));
    assert!(!filmic_audio_stretch_session_set_speed(handle, 9.0));
    filmic_audio_stretch_session_destroy(handle);
    assert_eq!(streamed.len(), oneshot.len());
    let max_diff = streamed
        .iter()
        .zip(oneshot.iter())
        .map(|(&a, &b)| (i32::from(a) - i32::from(b)).abs())
        .max()
        .unwrap_or(0);
    assert!(max_diff <= 1, "C-ABI stream diverged: max_diff={max_diff}");
}
