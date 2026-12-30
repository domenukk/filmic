use super::{
    develop_helpers::{recycle_live_preview_scratch, take_live_preview_scratch},
    *,
};
use crate::{
    constants::{LIVE_PREVIEW_MAX_RETAINED_SCRATCH_BYTES, RGB_CHANNELS},
    cpu_reference::{apply_preview_overlays_in_place, cpu_grade_rgb_reference},
    scopes::{DEFAULT_SCOPE_MAX_DIM, generate_synthetic_rgb_frame},
};

#[test]
fn test_filmic_engine_info_presets_and_recipe_roundtrip() {
    const EXPECTED_FILM_STOCK_COUNT: usize = 12;
    let info = filmic_engine_info();
    assert_eq!(info.compiled_kernel_count, COMPILED_KERNEL_COUNT);
    assert_eq!(info.film_stock_count as usize, EXPECTED_FILM_STOCK_COUNT);
    assert_eq!(info.embedded_lut_count, EMBEDDED_LUT_COUNT);
    assert_eq!(get_film_stock_presets().len(), EXPECTED_FILM_STOCK_COUNT);
    let street_preset = get_preset_by_id(FilmStockId::StreetNeg);
    assert_eq!(street_preset.code, FilmStockId::StreetNeg.short_code());
    assert_eq!(street_preset.name, FilmStockId::StreetNeg.display_name());

    let preset = get_preset_by_id(FilmStockId::Tungsten800T);
    let url = encode_recipe_deep_link(preset.recipe.clone()).expect("deep link encode");
    assert!(url.starts_with(RECIPE_DEEP_LINK_PREFIX));
    let decoded = decode_recipe_deep_link(url.clone()).expect("deep link decode");
    assert_eq!(decoded.name, preset.recipe.name);
    let via_deser = deserialize_recipe_from_json(url).expect("deser deep link");
    assert_eq!(via_deser.film_stock, preset.recipe.film_stock);

    let path = std::env::temp_dir().join("api_roundtrip_test.filmic");
    let path_str = path.to_str().expect("utf8 path");
    preset.recipe.save_to_file(path_str).expect("save .filmic");
    let from_file = deserialize_recipe_from_json(path_str.to_string()).expect("load .filmic");
    assert_eq!(from_file.name, preset.recipe.name);
    std::fs::remove_file(&path).expect("cleanup .filmic");
}

#[test]
fn test_render_and_develop_bayer_dng_roundtrip() {
    let preset = get_preset_by_id(FilmStockId::Chrome64);
    let frame = render_live_viewfinder_frame(LiveViewfinderFrameRequest {
        scene: SyntheticScenePreset::ColorCheckerStudio,
        width: 96,
        height: 64,
        recipe: preset.recipe.clone(),
        stock_id: Some(FilmStockId::Chrome64),
        iso: 200,
        shutter_speed_s: 1.0 / 125.0,
        focus_distance_m: 1.2,
        time_sec: 0.25,
        use_bayer_raw_pipeline: false,
    })
    .expect("render_live_viewfinder_frame should succeed");
    assert_eq!(frame.width, 96);
    assert_eq!(&frame.graded_bmp_bytes[0..2], b"BM");
    assert_eq!(frame.scopes.luma_histogram.len(), 256);

    let raw_16 = generate_synthetic_bayer_16bit_le(
        SyntheticScenePreset::GoldenHourPortrait,
        64,
        48,
        100,
        1.0 / 125.0,
        1.2,
        0.0,
    );
    let developed = develop_bayer_raw_bytes(
        raw_16,
        64,
        48,
        preset.recipe.clone(),
        Some(FilmStockId::Chrome64),
        92,
        true,
    )
    .expect("develop_bayer_raw_bytes should succeed");
    assert!(developed.jpeg_bytes.starts_with(&[0xFF, 0xD8]));
    let dng = developed.dng_bytes.expect("DNG bytes should be generated");
    let meta = inspect_raw_dng_bytes(dng.clone()).expect("DNG metadata inspection");
    assert_eq!(meta.make, "Filmic");
    let redeveloped = develop_dng_bytes(dng, preset.recipe, Some(FilmStockId::Chrome64), 92)
        .expect("develop_dng_bytes should succeed");
    assert_eq!(redeveloped.width, 64);
}

#[test]
fn test_cpu_grade_rgb_reference_and_preview_overlays() {
    const TEST_W: u32 = 16;
    const TEST_H: u32 = 16;
    let mut recipe = get_preset_by_id(FilmStockId::Chrome64).recipe;
    recipe.vignette_amount = 0.4;
    recipe.exposure_compensation = 0.5;
    let input = generate_synthetic_rgb_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        TEST_W,
        TEST_H,
        200,
        1.0 / 125.0,
        1.2,
        0.0,
    );
    let mut graded =
        cpu_grade_rgb_reference(&input, TEST_W, TEST_H, &recipe, Some(FilmStockId::Chrome64));
    assert_ne!(graded, input);
    for color_idx in 0..=3 {
        recipe.overlays.false_color_enabled = false;
        recipe.overlays.zebra_stripes_enabled = true;
        recipe.peaking_sensitivity = 0.95;
        recipe.peaking_color = FocusPeakingColor::from_code(color_idx);
        apply_preview_overlays_in_place(&mut graded, TEST_W, TEST_H, &recipe);
    }
    recipe.overlays.false_color_enabled = true;
    apply_preview_overlays_in_place(&mut graded, TEST_W, TEST_H, &recipe);
    let cleared = parse_custom_cube_lut(String::new()).expect("clear custom LUT");
    assert_eq!(cleared.dimension, 0);
}

#[test]
fn test_square_framing_mode_crops_developed_output_while_dng_retains_full_sensor() {
    use crate::optics::{FramingAspectRatio, FramingMaskOpacity};

    let mut square_recipe = get_preset_by_id(FilmStockId::Chrome64).recipe;
    square_recipe.framing_mask = FramingAspectRatio::Ratio1x1;
    square_recipe.framing_mask_mode = FramingMaskOpacity::Solid100;

    let raw_16 = generate_synthetic_bayer_16bit_le(
        SyntheticScenePreset::GoldenHourPortrait,
        64,
        48,
        100,
        1.0 / 125.0,
        1.2,
        0.0,
    );
    let developed = develop_bayer_raw_bytes(
        raw_16,
        64,
        48,
        square_recipe.clone(),
        Some(FilmStockId::Chrome64),
        92,
        true,
    )
    .expect("Square mode Bayer RAW development should succeed");

    // Developed output is center-cropped to 48x48 (1:1 square).
    assert_eq!(developed.width, 48);
    assert_eq!(developed.height, 48);

    // Stored DNG negative retains the full uncropped 64x48 sensor frame.
    let dng = developed.dng_bytes.expect("DNG bytes should be generated");
    let meta = inspect_raw_dng_bytes(dng.clone()).expect("DNG metadata inspection");
    assert_eq!(meta.width, 64);
    assert_eq!(meta.height, 48);

    // Re-developing the stored DNG in Open Gate restores the full 64x48 sensor frame.
    let mut open_gate_recipe = square_recipe;
    open_gate_recipe.framing_mask = FramingAspectRatio::OpenGate;
    let full_sensor = develop_dng_bytes(dng, open_gate_recipe, Some(FilmStockId::Chrome64), 92)
        .expect("Open Gate DNG redevelopment should succeed");
    assert_eq!(full_sensor.width, 64);
    assert_eq!(full_sensor.height, 48);
}

#[test]
fn test_zero_copy_preview_buffer_and_cached_decoded_photo_api_paths() {
    use crate::{
        api::capture::evaluate_af_subject_tracking,
        capture::af_tracking::{AfTrackingMode, AfTrackingRequest},
    };

    let _preview_guard = crate::preview_buffer::NATIVE_PREVIEW_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _cache_guard = crate::preview_buffer::CACHED_PHOTO_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let width = 32;
    let height = 24;
    let rgb = generate_synthetic_rgb_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        width,
        height,
        100,
        1.0 / 125.0,
        1.2,
        0.0,
    );
    crate::preview_buffer::update_native_preview_rgb(&rgb, width, height);

    let recipe = get_preset_by_id(FilmStockId::Chrome64).recipe;
    let live_res = develop_rgb_image(
        Vec::new(),
        width,
        height,
        recipe.clone(),
        Some(FilmStockId::Chrome64),
        LIVE_PREVIEW_GRADED_ONLY_QUALITY,
    )
    .expect("zero-copy develop_rgb_image should succeed");
    assert_eq!(live_res.width, width);
    assert_eq!(live_res.height, height);
    assert_eq!(live_res.ungraded_bmp_bytes.len(), 0);
    assert!(live_res.preview_bmp_bytes.starts_with(b"BM"));

    let rf = compute_rangefinder_patch(Vec::new(), width, height, 0.0, 0.0, 0.0);
    assert!(rf.current_sharpness >= 0.0);

    let af = evaluate_af_subject_tracking(
        Vec::new(),
        AfTrackingRequest {
            mode: AfTrackingMode::FaceAndObject,
            width,
            height,
            hardware_faces: Vec::new(),
            has_anchor_point: true,
            anchor_x_norm: 0.5,
            anchor_y_norm: 0.5,
            has_previous_track: false,
            prev_center_x_norm: 0.5,
            prev_center_y_norm: 0.5,
            prev_width_norm: 0.2,
            prev_height_norm: 0.2,
        },
    );
    assert!(af.confidence >= 0.0);

    crate::pipeline::grading::ensure_compute_pipeline_ready();
    let bmp = encode_rgb_to_bmp(&rgb, width, height);
    let initial = develop_encoded_image_bytes(
        bmp,
        recipe.clone(),
        Some(FilmStockId::Chrome64),
        LIVE_PREVIEW_GRADED_ONLY_QUALITY,
    )
    .expect("initial develop_encoded_image_bytes should succeed");
    let cached = develop_encoded_image_bytes(
        Vec::new(),
        recipe,
        Some(FilmStockId::Chrome64),
        LIVE_PREVIEW_GRADED_ONLY_QUALITY,
    )
    .expect("cached develop_encoded_image_bytes with empty bytes should succeed");
    assert_preview_bmps_match(&initial, &cached);
}

fn assert_preview_bmps_match(left: &DevelopedPhotoResult, right: &DevelopedPhotoResult) {
    const BMP_HEADER_BYTES: usize = 54;
    const CROSS_BACKEND_MAX_LSB_DIFF: u8 = 2;
    assert_eq!(left.preview_bmp_bytes.len(), right.preview_bmp_bytes.len());
    if left.execution_backend == right.execution_backend {
        assert_eq!(left.preview_bmp_bytes, right.preview_bmp_bytes);
        return;
    }
    assert_eq!(
        &left.preview_bmp_bytes[..BMP_HEADER_BYTES],
        &right.preview_bmp_bytes[..BMP_HEADER_BYTES],
        "BMP headers must match even when concurrent photo work switches live-preview backend ({} vs {})",
        left.execution_backend,
        right.execution_backend,
    );
    let max_diff = left.preview_bmp_bytes[BMP_HEADER_BYTES..]
        .iter()
        .zip(&right.preview_bmp_bytes[BMP_HEADER_BYTES..])
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0);
    assert!(
        max_diff <= CROSS_BACKEND_MAX_LSB_DIFF,
        "cross-backend live preview diverged by {max_diff} LSB ({} vs {})",
        left.execution_backend,
        right.execution_backend,
    );
}

#[test]
fn test_live_preview_scratch_is_resized_and_oversized_buffers_are_not_retained() {
    const SMALL_LEN: usize = 12;
    let first = take_live_preview_scratch(SMALL_LEN);
    assert_eq!(first.len(), SMALL_LEN);
    recycle_live_preview_scratch(first);
    recycle_live_preview_scratch(Vec::with_capacity(
        LIVE_PREVIEW_MAX_RETAINED_SCRATCH_BYTES + 1,
    ));
    let next = take_live_preview_scratch(SMALL_LEN);
    assert_eq!(next.len(), SMALL_LEN);
    assert!(next.capacity() <= LIVE_PREVIEW_MAX_RETAINED_SCRATCH_BYTES);
    recycle_live_preview_scratch(next);
}

#[test]
fn test_live_preview_frames_with_changing_sizes_reuse_scratch_without_stale_pixels() {
    const LARGE_DIM: u32 = 12;
    const SMALL_DIM: u32 = 6;
    const RGB_HASH_MULTIPLIER: usize = 41;
    let frame = |dim: u32| -> Vec<u8> {
        (0..(dim * dim) as usize * RGB_CHANNELS)
            .map(|i| {
                u8::try_from((i * RGB_HASH_MULTIPLIER) % crate::constants::U8_MODULUS).unwrap_or(0)
            })
            .collect()
    };
    let mut recipe = get_preset_by_id(FilmStockId::Chrome64).recipe;
    recipe.grain_amount = 0.0;
    let develop = |dim: u32| {
        develop_rgb_image(
            frame(dim),
            dim,
            dim,
            recipe.clone(),
            Some(FilmStockId::Chrome64),
            LIVE_PREVIEW_GRADED_ONLY_QUALITY,
        )
        .expect("live preview develop")
    };
    crate::pipeline::grading::ensure_compute_pipeline_ready();
    let large_first = develop(LARGE_DIM);
    let small = develop(SMALL_DIM);
    let large_again = develop(LARGE_DIM);
    assert_eq!(small.width, SMALL_DIM);
    assert!(small.preview_bmp_bytes.len() < large_first.preview_bmp_bytes.len());
    assert_preview_bmps_match(&large_first, &large_again);
    assert_eq!(large_first.ungraded_bmp_bytes.len(), 0);
}

#[test]
fn test_developed_photo_preview_bmps_are_downscaled_to_preview_long_edge() {
    use crate::capture::finishing::PREVIEW_LONG_EDGE_PX;
    const OVERSIZED_EXTRA_PX: u32 = 120;
    const SHORT_EDGE_PX: u32 = 6;
    const JPEG_QUALITY: u8 = 80;
    let width = PREVIEW_LONG_EDGE_PX + OVERSIZED_EXTRA_PX;
    let rgb = vec![crate::constants::MID_GRAY_U8; (width * SHORT_EDGE_PX) as usize * RGB_CHANNELS];
    let result = develop_rgb_image(
        rgb,
        width,
        SHORT_EDGE_PX,
        FilmRecipe::default(),
        None,
        JPEG_QUALITY,
    )
    .expect("develop oversized RGB");
    assert_eq!((result.width, result.height), (width, SHORT_EDGE_PX));
    for bmp in [&result.preview_bmp_bytes, &result.ungraded_bmp_bytes] {
        let preview = image::load_from_memory(bmp).expect("decode preview BMP");
        assert_eq!(preview.width(), PREVIEW_LONG_EDGE_PX);
        assert!(preview.height() <= SHORT_EDGE_PX);
    }
}

#[test]
fn test_all_13_framing_aspect_codes_preserve_full_dng_and_crop_jpeg_without_matte_bars() {
    use crate::{
        api::framing_and_limits::set_active_edit_crop_factor,
        capture::{
            finishing::{AspectFrame, FramingSpec, display_crop_rect},
            transform::PixelSize,
        },
        optics::{FramingAspectRatio, FramingMaskOpacity},
    };

    const SENSOR_LONG: u32 = 64;
    const SENSOR_SHORT: u32 = 48;
    const JPEG_QUALITY: u8 = 90;
    const BRIGHT_BAYER_SAMPLE_LO: u8 = 0x00;
    const BRIGHT_BAYER_SAMPLE_HI: u8 = 0x90;

    assert!((set_active_edit_crop_factor(1.0) - 1.0).abs() < f32::EPSILON);
    for (w, h) in [(SENSOR_LONG, SENSOR_SHORT), (SENSOR_SHORT, SENSOR_LONG)] {
        let mut raw_16 = Vec::with_capacity((w * h * 2) as usize);
        for _ in 0..(w * h) {
            raw_16.push(BRIGHT_BAYER_SAMPLE_LO);
            raw_16.push(BRIGHT_BAYER_SAMPLE_HI);
        }
        for &mask in FramingAspectRatio::all() {
            let code = mask.code();
            let recipe = FilmRecipe {
                framing_mask: mask,
                framing_mask_mode: FramingMaskOpacity::Solid100,
                ..FilmRecipe::default()
            };
            let sanitized = sanitize_recipe(recipe.clone());
            assert_eq!(sanitized.framing_mask, mask, "mask {mask:?} was altered");
            assert!(
                sanitized.validate().is_ok(),
                "code {code} failed validation"
            );

            let developed = develop_bayer_raw_bytes(
                raw_16.clone(),
                w,
                h,
                recipe,
                None,
                JPEG_QUALITY,
                code == FramingAspectRatio::MAX_CODE,
            )
            .expect("develop_bayer_raw_bytes for framing aspect");
            let expected = display_crop_rect(
                PixelSize {
                    width: w,
                    height: h,
                },
                FramingSpec {
                    crop_factor: 1.0,
                    aspect: AspectFrame::from_framing_aspect_ratio(FramingAspectRatio::from_code(
                        code,
                    )),
                },
            )
            .expect("display_crop_rect");
            assert_eq!(
                (developed.width, developed.height),
                (expected.width, expected.height),
                "code {code} on {w}x{h}"
            );
            let decoded_jpeg =
                image::load_from_memory(&developed.jpeg_bytes).expect("decode cropped JPEG");
            assert_eq!(
                (decoded_jpeg.width(), decoded_jpeg.height()),
                (expected.width, expected.height)
            );
            let top_left_luma = decoded_jpeg.to_rgb8().get_pixel(0, 0).0;
            assert!(
                top_left_luma[0] > 20 || top_left_luma[1] > 20 || top_left_luma[2] > 20,
                "code {code} on {w}x{h} burned black Solid100 matte bars at corner: {top_left_luma:?}"
            );

            if let Some(dng_bytes) = developed.dng_bytes {
                let meta = inspect_raw_dng_bytes(dng_bytes).expect("inspect DNG");
                assert_eq!(
                    (meta.width, meta.height),
                    (w, h),
                    "DNG must preserve full uncropped sensor dimensions"
                );
            }
        }
    }
}

#[test]
fn test_edit_crop_factor_redevelops_and_uncrops_full_sensor_dng() {
    use crate::{api::framing_and_limits::set_active_edit_crop_factor, optics::FramingAspectRatio};

    const SENSOR_W: u32 = 64;
    const SENSOR_H: u32 = 48;
    const ZOOM_2X: f32 = 2.0;
    const RESET_1X: f32 = 1.0;
    const JPEG_QUALITY: u8 = 90;
    let _dng_guard = crate::preview_buffer::CACHED_DNG_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    let raw_16 = generate_synthetic_bayer_16bit_le(
        SyntheticScenePreset::GoldenHourPortrait,
        SENSOR_W,
        SENSOR_H,
        100,
        1.0 / 125.0,
        1.2,
        0.0,
    );
    let mut shot_recipe = get_preset_by_id(FilmStockId::Chrome64).recipe;
    shot_recipe.framing_mask = FramingAspectRatio::Ratio1x1;

    assert!((set_active_edit_crop_factor(ZOOM_2X) - ZOOM_2X).abs() < f32::EPSILON);
    let captured = develop_bayer_raw_bytes(
        raw_16,
        SENSOR_W,
        SENSOR_H,
        shot_recipe.clone(),
        Some(FilmStockId::Chrome64),
        JPEG_QUALITY,
        true,
    )
    .expect("capture 2x 1:1");
    assert_eq!((captured.width, captured.height), (24, 24));
    let dng = captured.dng_bytes.expect("DNG preserved");

    let live_preview = develop_dng_bytes(
        dng.clone(),
        shot_recipe.clone(),
        Some(FilmStockId::Chrome64),
        LIVE_PREVIEW_GRADED_ONLY_QUALITY,
    )
    .expect("live preview at 2x 1:1");
    assert_eq!((live_preview.width, live_preview.height), (24, 24));

    // User resets crop to 1.0x OpenGate in Film Lab: full 64x48 sensor is recovered!
    assert!((set_active_edit_crop_factor(RESET_1X) - RESET_1X).abs() < f32::EPSILON);
    let mut uncropped_recipe = shot_recipe;
    uncropped_recipe.framing_mask = FramingAspectRatio::OpenGate;
    let recovered = develop_dng_bytes(
        dng,
        uncropped_recipe,
        Some(FilmStockId::Chrome64),
        JPEG_QUALITY,
    )
    .expect("uncrop DNG to full sensor");
    assert_eq!((recovered.width, recovered.height), (SENSOR_W, SENSOR_H));
}

#[test]
fn test_cropped_viewfinder_scopes_and_zero_copy_bgra_publish() {
    const W: u32 = 32;
    const H: u32 = 32;
    const BGRA_W: u32 = 19;
    const BGRA_H: u32 = 7;
    const BGRA_STRIDE: usize = 80; // padded row stride > 19 * 4
    let _preview_guard = crate::preview_buffer::NATIVE_PREVIEW_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    // Build a frame that is black outside the central 16x16 region and bright white in the center.
    let mut rgb = vec![0_u8; (W * H) as usize * RGB_CHANNELS];
    for y in 8..24_u32 {
        for x in 8..24_u32 {
            let idx = ((y * W + x) as usize) * RGB_CHANNELS;
            rgb[idx] = 240;
            rgb[idx + 1] = 240;
            rgb[idx + 2] = 240;
        }
    }
    let open_gate_recipe = FilmRecipe::default();
    let wide_crop_recipe = FilmRecipe {
        framing_mask: FramingAspectRatio::Ratio2_39x1,
        ..FilmRecipe::default()
    };

    let full_scopes = compute_viewfinder_scopes_for_recipe(
        &rgb,
        W,
        H,
        &open_gate_recipe,
        LIVE_PREVIEW_SCOPE_MAX_DIM,
    );
    let cropped_scopes =
        compute_viewfinder_scopes_for_recipe(&rgb, W, H, &wide_crop_recipe, DEFAULT_SCOPE_MAX_DIM);
    assert!(
        cropped_scopes.mean_luma_ire > full_scopes.mean_luma_ire + 10.0,
        "cropped scope ({}) must meter higher luma than black-bordered full sensor ({})",
        cropped_scopes.mean_luma_ire,
        full_scopes.mean_luma_ire
    );

    // Verify 8-pixel SIMD BGRA->RGB repack + zero-copy null-dst publish path.
    let mut bgra = vec![0_u8; BGRA_STRIDE * BGRA_H as usize];
    for row in 0..BGRA_H as usize {
        for col in 0..BGRA_W as usize {
            let off = row * BGRA_STRIDE + col * 4;
            bgra[off] = u8::try_from(col + 10).unwrap_or(0); // B
            bgra[off + 1] = u8::try_from(row + 40).unwrap_or(0); // G
            bgra[off + 2] = u8::try_from(col * 3 + 5).unwrap_or(0); // R
            bgra[off + 3] = 255;
        }
    }
    let mut out_rgb = vec![0_u8; (BGRA_W * BGRA_H) as usize * RGB_CHANNELS];
    // SAFETY: `bgra` and `out_rgb` are valid, non-overlapping buffers of the passed lengths.
    let ok_copy = unsafe {
        crate::native_video_bridge::filmic_bgra_to_rgb_and_publish(
            bgra.as_ptr(),
            bgra.len(),
            BGRA_W,
            BGRA_H,
            BGRA_STRIDE,
            out_rgb.as_mut_ptr(),
            out_rgb.len(),
            BGRA_W,
            BGRA_H,
            0,
            false,
            1.0,
        )
    };
    assert!(ok_copy);
    assert_eq!(&out_rgb[0..3], &[5, 40, 10]);
    // Check tail pixel (col = 18, row = 6) past the 16-pixel SIMD loop boundary:
    let last = ((BGRA_H - 1) * BGRA_W + (BGRA_W - 1)) as usize * RGB_CHANNELS;
    assert_eq!(&out_rgb[last..last + 3], &[18 * 3 + 5, 6 + 40, 18 + 10]);

    // SAFETY: `bgra` is valid for `bgra.len()` bytes; null `dst_rgb_ptr` selects zero-copy pool publish.
    let ok_zero_copy = unsafe {
        crate::native_video_bridge::filmic_bgra_to_rgb_and_publish(
            bgra.as_ptr(),
            bgra.len(),
            BGRA_W,
            BGRA_H,
            BGRA_STRIDE,
            std::ptr::null_mut(),
            0,
            BGRA_W,
            BGRA_H,
            0,
            false,
            1.0,
        )
    };
    assert!(ok_zero_copy);
}

#[test]
fn test_recipe_deep_link_multiline_share_and_explanation_query_override() {
    let preset = get_preset_by_id(FilmStockId::Chrome64);
    assert_eq!(preset.explanation(), FilmStockId::Chrome64.explanation());

    let base_url = encode_recipe_deep_link(preset.recipe.clone()).expect("encode deep link");
    let direct = decode_recipe_deep_link(base_url.clone()).expect("decode direct deep link");
    assert_eq!(direct.explanation(), preset.explanation());

    let multiline_share = format!(
        "{} — {}\n{base_url}\nShared via Filmic Studio",
        preset.name,
        preset.explanation()
    );
    let from_multiline_link =
        decode_recipe_deep_link(multiline_share.clone()).expect("decode multi-line share");
    assert_eq!(from_multiline_link.name, preset.recipe.name);
    assert_eq!(from_multiline_link.explanation(), preset.explanation());

    let from_multiline_deser = deserialize_recipe_from_json(multiline_share)
        .expect("deserialize_recipe_from_json multi-line share");
    assert_eq!(from_multiline_deser.name, preset.recipe.name);
    assert_eq!(from_multiline_deser.explanation(), preset.explanation());

    let override_url = format!("{base_url}&explanation=Warm+sunset+street+notes");
    let overridden =
        decode_recipe_deep_link(override_url.clone()).expect("decode explanation query override");
    assert_eq!(overridden.description, "Warm sunset street notes");
    assert_eq!(overridden.explanation(), "Warm sunset street notes");

    let overridden_via_deser =
        deserialize_recipe_from_json(format!("Shared recipe:\n{override_url}"))
            .expect("deserialize prefixed deep link with explanation override");
    assert_eq!(
        overridden_via_deser.explanation(),
        "Warm sunset street notes"
    );

    let desc_param_url = format!("{base_url}&description=Archival%20daylight%20study");
    let from_desc_param =
        decode_recipe_deep_link(desc_param_url).expect("decode description query override");
    assert_eq!(from_desc_param.explanation(), "Archival daylight study");

    let json_only_query = base_url
        .strip_prefix("filmic://recipe?")
        .expect("scheme prefix");
    let reordered_url = format!("filmic://recipe?explanation=Leading+note&{json_only_query}");
    let from_reordered =
        decode_recipe_deep_link(reordered_url).expect("decode reordered query parameters");
    assert_eq!(from_reordered.explanation(), "Leading note");

    assert!(decode_recipe_deep_link("filmic://recipe?explanation=No+json".to_string()).is_err());
    assert!(decode_recipe_deep_link(format!("{base_url}&explanation=Bad%2")).is_err());
}

#[test]
fn test_develop_dng_bytes_live_preview_skips_photo_guard_crops_scopes_and_applies_overlays() {
    use crate::{
        capture::transform::PixelSize,
        optics::{FramingAspectRatio, FramingMaskOpacity},
        pipeline::dng::{DngExportOptions, export_dng_with_options},
        workload_priority::capture_background_photo_telemetry,
    };

    const W: u32 = 64;
    const H: u32 = 48;
    const BAND_TOP: u32 = 14;
    const BAND_BOTTOM: u32 = 34;
    const BRIGHT_U16: u16 = 58_000;
    let _dng_guard = crate::preview_buffer::CACHED_DNG_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    // Dark top/bottom bars, bright center horizontal strip (inside 2.39:1 framing guide).
    let mut raw_le = Vec::with_capacity((W * H * 2) as usize);
    for y in 0..H {
        let sample = if (BAND_TOP..BAND_BOTTOM).contains(&y) {
            BRIGHT_U16
        } else {
            0
        };
        for _ in 0..W {
            raw_le.extend_from_slice(&sample.to_le_bytes());
        }
    }
    let mut dng = Vec::new();
    export_dng_with_options(
        Cursor::new(&mut dng),
        &raw_le,
        PixelSize {
            width: W,
            height: H,
        },
        &DngExportOptions::default(),
    )
    .expect("export striped DNG");

    let open_gate_recipe = FilmRecipe::default();
    let (open_preview, live_telemetry) = capture_background_photo_telemetry(|| {
        develop_dng_bytes(
            dng.clone(),
            open_gate_recipe,
            None,
            LIVE_PREVIEW_GRADED_ONLY_QUALITY,
        )
        .expect("open gate live preview")
    });
    assert_eq!(
        live_telemetry.yield_checkpoint_hits, 0,
        "is_live_preview must return before PhotoDevelopmentGuard::enter()"
    );

    let lines_only_239 = FilmRecipe {
        framing_mask: FramingAspectRatio::Ratio2_39x1,
        framing_mask_mode: FramingMaskOpacity::LinesOnly,
        ..FilmRecipe::default()
    };
    let guided_preview = develop_dng_bytes(
        dng.clone(),
        lines_only_239.clone(),
        None,
        LIVE_PREVIEW_GRADED_ONLY_QUALITY,
    )
    .expect("2.39:1 LinesOnly live preview");
    assert_eq!((guided_preview.width, guided_preview.height), (W, H));
    assert!(
        guided_preview.scopes.mean_luma_ire > open_preview.scopes.mean_luma_ire + 10.0,
        "LinesOnly 2.39:1 scopes ({}) must meter higher luma than full sensor ({})",
        guided_preview.scopes.mean_luma_ire,
        open_preview.scopes.mean_luma_ire
    );

    let mut false_color_recipe = lines_only_239;
    false_color_recipe.overlays.false_color_enabled = true;
    let overlay_preview = develop_dng_bytes(
        dng,
        false_color_recipe,
        None,
        LIVE_PREVIEW_GRADED_ONLY_QUALITY,
    )
    .expect("false-color live preview");
    assert_ne!(
        overlay_preview.preview_bmp_bytes, guided_preview.preview_bmp_bytes,
        "apply_preview_overlays_if_enabled must render false-color overlay into preview_bmp_bytes"
    );
}

#[test]
fn test_edit_crop_factor_applies_to_develop_rgb_image_and_cross_thread_burst_merges() {
    use crate::api::framing_and_limits::set_active_edit_crop_factor;

    struct EditCropResetGuard;
    impl Drop for EditCropResetGuard {
        fn drop(&mut self) {
            let restored = set_active_edit_crop_factor(1.0);
            debug_assert!((restored - 1.0).abs() <= f32::EPSILON);
        }
    }

    const W: u32 = 64;
    const H: u32 = 48;
    const CROP_2X: f32 = 2.0;
    const QUALITY: u8 = 90;

    let _reset = EditCropResetGuard;
    let applied = set_active_edit_crop_factor(CROP_2X);
    assert!((applied - CROP_2X).abs() <= f32::EPSILON);

    let recipe = FilmRecipe::default();
    let rgb = generate_synthetic_rgb_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        W,
        H,
        100,
        1.0 / 125.0,
        1.2,
        0.0,
    );
    let rgb_dev = develop_rgb_image(rgb.clone(), W, H, recipe.clone(), None, QUALITY)
        .expect("develop_rgb_image with 2x edit_crop");
    assert_eq!((rgb_dev.width, rgb_dev.height), (W / 2, H / 2));

    // 1. Homogeneous DNG burst across background photo pool preserves caller-thread edit_crop.
    let dng = export_synthetic_raw_dng(
        SyntheticScenePreset::GoldenHourPortrait,
        W,
        H,
        100,
        1.0 / 125.0,
        1.2,
    )
    .expect("export synthetic DNG");
    let dng_burst =
        merge_and_develop_burst_raw(vec![dng.clone(), dng], W, H, recipe.clone(), None, QUALITY)
            .expect("DNG burst merge with 2x edit_crop");
    assert_eq!((dng_burst.width, dng_burst.height), (W / 2, H / 2));
    let archived_meta =
        inspect_raw_dng_bytes(dng_burst.dng_bytes.expect("archived burst DNG")).expect("inspect");
    assert_eq!((archived_meta.width, archived_meta.height), (W, H));

    // 2. Heterogeneous encoded BMP burst across background photo pool preserves caller-thread edit_crop.
    let bmp_a = encode_rgb_to_bmp(&rgb, W, H);
    let bmp_b = encode_rgb_to_bmp(&rgb, W, H);
    let hetero_burst =
        merge_and_develop_burst_raw(vec![bmp_a, bmp_b], W, H, recipe.clone(), None, QUALITY)
            .expect("heterogeneous BMP burst merge with 2x edit_crop");
    assert_eq!((hetero_burst.width, hetero_burst.height), (W / 2, H / 2));

    // 3. Raw 16-bit Bayer slice burst across background photo pool preserves caller-thread edit_crop.
    let raw_16 = generate_synthetic_bayer_16bit_le(
        SyntheticScenePreset::GoldenHourPortrait,
        W,
        H,
        100,
        1.0 / 125.0,
        1.2,
        0.0,
    );
    let raw_slice_burst =
        merge_and_develop_burst_raw(vec![raw_16.clone(), raw_16], W, H, recipe, None, QUALITY)
            .expect("raw Bayer slice burst merge with 2x edit_crop");
    assert_eq!(
        (raw_slice_burst.width, raw_slice_burst.height),
        (W / 2, H / 2)
    );
}

#[test]
fn test_package_developed_photo_with_delivery_honors_webp_and_downscales_previews() {
    use crate::capture::finishing::PREVIEW_LONG_EDGE_PX;
    const EXTRA_WIDTH_PX: u32 = 160;
    const TEST_HEIGHT_PX: u32 = 16;
    const WEBP_QUALITY: u8 = 88;
    const ISO_SETTING: u32 = 100;
    const SHUTTER_S: f32 = 1.0 / 125.0;
    const FOCUS_M: f32 = 1.5;

    let width = PREVIEW_LONG_EDGE_PX + EXTRA_WIDTH_PX;
    let raw_16 = generate_synthetic_bayer_16bit_le(
        SyntheticScenePreset::ColorCheckerStudio,
        width,
        TEST_HEIGHT_PX,
        ISO_SETTING,
        SHUTTER_S,
        FOCUS_M,
        0.0,
    );
    let result = develop_bayer_raw_bytes_with_format(BayerRawDevelopInput {
        raw_bytes: raw_16,
        width,
        height: TEST_HEIGHT_PX,
        recipe: FilmRecipe::default(),
        stock_id: Some(FilmStockId::Standard),
        format: PhotoDeliveryFormat::Webp,
        quality: WEBP_QUALITY,
        include_dng: false,
    })
    .expect("develop Bayer RAW to WebP");
    assert_eq!((result.width, result.height), (width, TEST_HEIGHT_PX));
    assert!(
        crate::capture::exif_xmp::webp::is_webp(&result.jpeg_bytes),
        "PhotoDeliveryFormat::Webp must encode RIFF WEBP, never hardcoded JPEG"
    );
    for thumb in [&result.preview_bmp_bytes, &result.ungraded_bmp_bytes] {
        let decoded = image::load_from_memory(thumb).expect("decode thumbnail");
        assert_eq!(decoded.width(), PREVIEW_LONG_EDGE_PX);
        assert!(decoded.height() <= TEST_HEIGHT_PX);
    }
}

fn assert_preserved_redeveloped_exif(
    developed_bytes: &[u8],
    case: &str,
    expected_f_number: (u32, u32),
    expected_exposure: (u32, u32),
    expected_iso: u16,
    expected_focal_mm: f32,
) {
    const EXPECTED_FOCAL_35MM: u16 = 43;
    const EXPECTED_LAT: f64 = 47.3769;
    const EXPECTED_LON: f64 = 8.5417;
    const EXPECTED_ALT_M: f64 = 408.5;
    const FOCAL_TOL_MM: f32 = 0.05;
    const COORD_TOL_DEG: f64 = 1e-4;
    const ALT_TOL_M: f64 = 0.1;

    let parsed = crate::capture::exif_xmp::extract_source_photo_exif(
        developed_bytes,
        &FilmRecipe::default(),
    );
    assert_eq!(parsed.make, "Leica Camera AG", "{case}: Make");
    assert_eq!(parsed.model, "LEICA Q3 43", "{case}: Model");
    assert_eq!(parsed.f_number, Some(expected_f_number), "{case}: FNumber");
    assert_eq!(
        (parsed.exposure_time_num, parsed.exposure_time_den),
        expected_exposure,
        "{case}: ExposureTime"
    );
    assert_eq!(parsed.iso_speed, expected_iso, "{case}: ISOSpeedRatings");
    assert!(
        (parsed.focal_length_mm - expected_focal_mm).abs() < FOCAL_TOL_MM,
        "{case}: FocalLength got {}",
        parsed.focal_length_mm
    );
    assert_eq!(
        parsed.focal_length_35mm_equiv, EXPECTED_FOCAL_35MM,
        "{case}: FocalLengthIn35mmFilm"
    );
    assert_eq!(
        parsed.date_time_original.as_deref(),
        Some("2026:11:17 14:35:22"),
        "{case}: DateTimeOriginal"
    );
    assert_eq!(
        parsed.offset_time_original.as_deref(),
        Some("+01:00"),
        "{case}: OffsetTimeOriginal"
    );
    let got_gps = parsed.gps.expect("preserved GPS coordinates");
    assert!(
        (got_gps.latitude_deg - EXPECTED_LAT).abs() < COORD_TOL_DEG,
        "{case}: GPS latitude got {}",
        got_gps.latitude_deg
    );
    assert!(
        (got_gps.longitude_deg - EXPECTED_LON).abs() < COORD_TOL_DEG,
        "{case}: GPS longitude got {}",
        got_gps.longitude_deg
    );
    let got_alt = got_gps.altitude_m.expect("preserved GPS altitude");
    assert!(
        (got_alt - EXPECTED_ALT_M).abs() < ALT_TOL_M,
        "{case}: GPS altitude got {got_alt}"
    );
}

#[test]
fn test_develop_encoded_image_bytes_with_format_preserves_source_exif_across_jpeg_and_webp() {
    use crate::capture::{
        develop::encode_finished_photo,
        exif_xmp::{PhotoEmbedMetadata, PhotoExifMetadata},
        gps::GpsCoordinates,
    };

    const SRC_W: u32 = 32;
    const SRC_H: u32 = 24;
    const OUT_QUALITY: u8 = 92;
    const SRC_ISO: u16 = 640;
    const SRC_EXP_NUM: u32 = 1;
    const SRC_EXP_DEN: u32 = 500;
    const SRC_SHUTTER_S: f32 = 1.0 / 500.0;
    const SRC_F_NUMBER_NUM: u32 = 200;
    const SRC_F_NUMBER_DEN: u32 = 100;
    const SRC_FOCAL_MM: f32 = 43.0;
    const SRC_FOCAL_35MM: u16 = 43;
    const SRC_LAT: f64 = 47.3769;
    const SRC_LON: f64 = 8.5417;
    const SRC_ALT_M: f64 = 408.5;
    let _cache_guard = crate::preview_buffer::CACHED_PHOTO_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    let src_rgb = RgbBuffer {
        width: SRC_W,
        height: SRC_H,
        pixels: generate_synthetic_rgb_frame(
            SyntheticScenePreset::ColorCheckerStudio,
            SRC_W,
            SRC_H,
            u32::from(SRC_ISO),
            SRC_SHUTTER_S,
            1.2,
            0.0,
        ),
    };
    let expected_gps = GpsCoordinates::new(SRC_LAT, SRC_LON, Some(SRC_ALT_M)).expect("valid gps");
    let source_exif = PhotoExifMetadata {
        make: "Leica Camera AG".to_string(),
        model: "LEICA Q3 43".to_string(),
        exposure_time_num: SRC_EXP_NUM,
        exposure_time_den: SRC_EXP_DEN,
        iso_speed: SRC_ISO,
        focal_length_mm: SRC_FOCAL_MM,
        focal_length_35mm_equiv: SRC_FOCAL_35MM,
        lens_model: "APO-Summicron 43mm f/2 ASPH.".to_string(),
        f_number: Some((SRC_F_NUMBER_NUM, SRC_F_NUMBER_DEN)),
        max_aperture_f_number: Some((SRC_F_NUMBER_NUM, SRC_F_NUMBER_DEN)),
        date_time_original: Some("2026:11:17 14:35:22".to_string()),
        offset_time_original: Some("+01:00".to_string()),
        gps: Some(expected_gps),
        ..PhotoExifMetadata::default()
    };
    let initial_recipe = FilmRecipe::default();
    let embed = PhotoEmbedMetadata {
        exif: &source_exif,
        capture_time: None,
        recipe: &initial_recipe,
        stock_id: Some(FilmStockId::Standard),
        user_caption: None,
    };
    let input_jpeg =
        encode_finished_photo(&src_rgb, PhotoDeliveryFormat::Jpeg, OUT_QUALITY, &embed)
            .expect("encode fixture JPEG with EXIF");
    let input_webp =
        encode_finished_photo(&src_rgb, PhotoDeliveryFormat::Webp, OUT_QUALITY, &embed)
            .expect("encode fixture WebP with EXIF");

    let redevelop_recipe = get_preset_by_id(FilmStockId::Chrome64).recipe;
    for (input_label, input_bytes) in [("jpeg", &input_jpeg), ("webp", &input_webp)] {
        for out_format in [PhotoDeliveryFormat::Jpeg, PhotoDeliveryFormat::Webp] {
            let developed = develop_encoded_image_bytes_with_format(
                input_bytes.clone(),
                redevelop_recipe.clone(),
                Some(FilmStockId::Chrome64),
                out_format,
                OUT_QUALITY,
            )
            .expect("develop_encoded_image_bytes_with_format should succeed");
            let case = format!("{input_label}->{out_format:?}");
            assert_preserved_redeveloped_exif(
                &developed.jpeg_bytes,
                &case,
                (SRC_F_NUMBER_NUM, SRC_F_NUMBER_DEN),
                (SRC_EXP_NUM, SRC_EXP_DEN),
                SRC_ISO,
                SRC_FOCAL_MM,
            );
        }
    }
}

#[test]
fn test_texture_scope_quality_grades_compact_bmp_on_cpu_without_gpu_contention() {
    use crate::{
        constants::{LIVE_PREVIEW_TEXTURE_SCOPE_QUALITY, LIVE_PREVIEW_TEXTURE_THUMB_MAX_DIM},
        pipeline::grading::CPU_REFERENCE_BACKEND,
    };

    const SRC_W: u32 = 360;
    const SRC_H: u32 = 480;
    let rgb = generate_synthetic_rgb_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        SRC_W,
        SRC_H,
        200,
        1.0 / 125.0,
        1.5,
        0.0,
    );
    let _photo_guard = crate::workload_priority::PhotoDevelopmentGuard::enter();
    let out = develop_rgb_image(
        rgb,
        SRC_W,
        SRC_H,
        get_preset_by_id(FilmStockId::Chrome64).recipe,
        Some(FilmStockId::Chrome64),
        LIVE_PREVIEW_TEXTURE_SCOPE_QUALITY,
    )
    .expect("texture scope quality live preview should succeed");

    assert_eq!((out.width, out.height), (SRC_W, SRC_H));
    assert_eq!(out.execution_backend, CPU_REFERENCE_BACKEND);
    assert_eq!(out.jpeg_bytes.len(), 0);
    assert_eq!(out.ungraded_bmp_bytes.len(), 0);
    assert_ne!(out.preview_bmp_bytes.len(), 0);
    assert!(out.scopes.mean_luma_ire > 0.0);
    assert!(out.scopes.focus_sharpness_score >= 0.0);

    let (_decoded, bmp_w, bmp_h) =
        img_codecs::decode_bmp_to_rgb8(&out.preview_bmp_bytes).expect("valid compact BMP");
    assert!(bmp_w <= LIVE_PREVIEW_TEXTURE_THUMB_MAX_DIM);
    assert!(bmp_h <= LIVE_PREVIEW_TEXTURE_THUMB_MAX_DIM);
    assert_eq!(bmp_w * SRC_H, bmp_h * SRC_W);
}
