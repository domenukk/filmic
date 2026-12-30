use super::*;
use crate::scopes::encode_rgb_to_bmp;

#[test]
fn native_preview_pool_reuses_buffers_after_double_buffer_warmup() {
    let _guard = NATIVE_PREVIEW_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let frame_a = vec![42u8; 4 * 4 * 3];
    let frame_b = vec![128u8; 4 * 4 * 3];
    let frame_c = vec![200u8; 4 * 4 * 3];

    update_native_preview_rgb(&frame_a, 4, 4);
    let read_a = latest_native_preview_rgb(4, 4).expect("frame_a should be present");
    assert_eq!(read_a.as_slice(), frame_a.as_slice());
    let ptr_a = read_a.as_ptr();
    drop(read_a);

    update_native_preview_rgb(&frame_b, 4, 4);
    let read_b = latest_native_preview_rgb(4, 4).expect("frame_b should be present");
    assert_eq!(read_b.as_slice(), frame_b.as_slice());
    drop(read_b);

    // Third update should reuse the first buffer's allocation in-place since read_a was dropped.
    update_native_preview_rgb(&frame_c, 4, 4);
    let read_c = latest_native_preview_rgb(4, 4).expect("frame_c should be present");
    assert_eq!(read_c.as_slice(), frame_c.as_slice());
    assert_eq!(read_c.as_ptr(), ptr_a);
}

#[test]
fn decoded_photo_cache_reuses_arc_for_matching_or_empty_bytes() {
    let _guard = CACHED_PHOTO_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let rgb = vec![64u8; 4 * 4 * 3];
    let bmp = encode_rgb_to_bmp(&rgb, 4, 4);

    let (w1, h1, p1) = decode_or_reuse_cached_rgb(&bmp).expect("initial decode should succeed");
    let (w2, h2, p2) = decode_or_reuse_cached_rgb(&bmp).expect("cached decode should succeed");
    let (w3, h3, p3) =
        decode_or_reuse_cached_rgb(&[]).expect("sentinel empty decode should succeed");

    assert_eq!((w1, h1), (4, 4));
    assert_eq!((w2, h2), (4, 4));
    assert_eq!((w3, h3), (4, 4));
    assert!(Arc::ptr_eq(&p1, &p2));
    assert!(Arc::ptr_eq(&p1, &p3));
}

#[test]
fn decoded_photo_cache_precomputes_and_reuses_preview_arc_for_large_images() {
    const LARGE_W: u32 = 1_600;
    const LARGE_H: u32 = 900;
    let _guard = CACHED_PHOTO_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut rgb = vec![0_u8; (LARGE_W * LARGE_H) as usize * RGB_CHANNELS];
    for (i, byte) in rgb.iter_mut().enumerate() {
        *byte = u8::try_from((i * 13) % 256).unwrap_or(0);
    }
    let bmp = encode_rgb_to_bmp(&rgb, LARGE_W, LARGE_H);

    let first = decode_or_reuse_cached_photo(&bmp).expect("initial large decode should succeed");
    let second = decode_or_reuse_cached_photo(&[]).expect("sentinel reuse should succeed");

    assert_eq!((first.width, first.height), (LARGE_W, LARGE_H));
    assert!(
        first.preview_width.max(first.preview_height) <= PREVIEW_LONG_EDGE_PX,
        "precomputed preview must fit within PREVIEW_LONG_EDGE_PX ({PREVIEW_LONG_EDGE_PX}), got {}x{}",
        first.preview_width,
        first.preview_height
    );
    assert_eq!(
        first.srgb_preview.len(),
        (first.preview_width * first.preview_height) as usize * RGB_CHANNELS
    );
    assert!(Arc::ptr_eq(&first.srgb_pixels, &second.srgb_pixels));
    assert!(Arc::ptr_eq(&first.srgb_preview, &second.srgb_preview));
}

#[test]
fn decoded_dng_float_plane_cache_reuses_arc_across_color_edits_and_invalidates_on_sensor_cal() {
    let _guard = CACHED_DNG_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dng = crate::api::export_synthetic_raw_dng(
        crate::scopes::SyntheticScenePreset::ColorCheckerStudio,
        16,
        12,
        100,
        1.0 / 125.0,
        2.0,
    )
    .expect("synthetic DNG export should succeed");
    let recipe_a = FilmRecipe::default();
    let mut recipe_b = recipe_a.clone();
    recipe_b.exposure_compensation = 1.25;
    recipe_b.saturation = 1.35;

    let (w1, h1, plane1) = decode_or_reuse_cached_dng_float_plane(&dng, &recipe_a)
        .expect("initial DNG float decode should succeed");
    let (w2, h2, plane2) = decode_or_reuse_cached_dng_float_plane(&dng, &recipe_b)
        .expect("color-only recipe change should reuse cached float plane");
    assert_eq!((w1, h1), (16, 12));
    assert_eq!((w2, h2), (16, 12));
    assert!(Arc::ptr_eq(&plane1, &plane2));

    let mut recipe_sensor_change = recipe_a;
    recipe_sensor_change.black_level = 0.05;
    let (_w3, _h3, plane3) = decode_or_reuse_cached_dng_float_plane(&dng, &recipe_sensor_change)
        .expect("sensor black_level change should re-decode float plane");
    assert!(!Arc::ptr_eq(&plane1, &plane3));

    // Empty-bytes sentinel with unchanged pre-demosaic sliders reuses the cached plane.
    let (_w4, _h4, plane4) = decode_or_reuse_cached_dng_float_plane(&[], &recipe_sensor_change)
        .expect("empty dng_bytes with matching pre-demosaic key should reuse cached float plane");
    assert!(Arc::ptr_eq(&plane3, &plane4));

    // Empty-bytes sentinel with modified pre-demosaic slider (e.g., denoise_luma or dpc_threshold)
    // must re-decode from cached raw_dng_bytes rather than returning a stale plane!
    let mut recipe_empty_sentinel_scrub = recipe_sensor_change.clone();
    recipe_empty_sentinel_scrub.dpc_threshold = 0.25;
    let (_w5, _h5, plane5, thumbnail5) = decode_or_reuse_cached_dng_float_plane_with_thumbnail(
        &[],
        &recipe_empty_sentinel_scrub,
        true,
    )
    .expect("empty dng_bytes with changed dpc_threshold should re-decode from cached raw bytes");
    assert!(!Arc::ptr_eq(&plane4, &plane5));
    assert!(
        thumbnail5.starts_with(&crate::constants::JPEG_SOI_MARKER),
        "cached ungraded preview must be a compact JPEG thumbnail, not a BMP"
    );

    let (_w5b, _h5b, plane5b, skipped_thumbnail) =
        decode_or_reuse_cached_dng_float_plane_with_thumbnail(
            &[],
            &recipe_empty_sentinel_scrub,
            false,
        )
        .expect("include_ungraded_thumbnail=false cache hit should skip the thumbnail clone");
    assert!(Arc::ptr_eq(&plane5, &plane5b));
    assert_eq!(skipped_thumbnail.len(), 0);

    let mut recipe_denoise_scrub = recipe_empty_sentinel_scrub;
    recipe_denoise_scrub.denoise_luma = 0.40;
    recipe_denoise_scrub.denoise_chroma = 0.75;
    let (_w6, _h6, plane6) = decode_or_reuse_cached_dng_float_plane(&[], &recipe_denoise_scrub)
        .expect("empty dng_bytes with changed denoise sliders must reuse cached pre-denoise plane");
    assert!(Arc::ptr_eq(&plane5, &plane6));
}

#[test]
fn active_edit_crop_guard_restores_previous_crop_on_drop() {
    const BASELINE_CROP: f32 = 1.0;
    const OUTER_CROP: f32 = 2.0;
    const INNER_CROP: f32 = 3.5;

    assert!((active_edit_crop_factor() - BASELINE_CROP).abs() <= f32::EPSILON);
    {
        let outer = ActiveEditCropGuard::enter(OUTER_CROP);
        assert!((outer.applied() - OUTER_CROP).abs() <= f32::EPSILON);
        assert!((active_edit_crop_factor() - OUTER_CROP).abs() <= f32::EPSILON);
        {
            let inner = ActiveEditCropGuard::enter(INNER_CROP);
            assert!((inner.applied() - INNER_CROP).abs() <= f32::EPSILON);
            assert!((active_edit_crop_factor() - INNER_CROP).abs() <= f32::EPSILON);
        }
        assert!((active_edit_crop_factor() - OUTER_CROP).abs() <= f32::EPSILON);
    }
    assert!((active_edit_crop_factor() - BASELINE_CROP).abs() <= f32::EPSILON);
}

#[test]
fn native_preview_stale_dimension_fallback_returns_latest_frame_without_zero_byte_error() {
    const OLD_W: u32 = 8;
    const OLD_H: u32 = 6;
    const NEW_W: u32 = 6;
    const NEW_H: u32 = 4;
    const FILL_BYTE: u8 = 112;
    let _guard = NATIVE_PREVIEW_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    let frame = vec![FILL_BYTE; (NEW_W * NEW_H) as usize * RGB_CHANNELS];
    update_native_preview_rgb(&frame, NEW_W, NEW_H);

    // Exact lookup for the stale prior resolution misses, while the any-dimension fallback
    // returns the actual latest buffer & its true dimensions.
    assert!(latest_native_preview_rgb(OLD_W, OLD_H).is_none());
    let (latest_w, latest_h, latest_arc) =
        latest_native_preview_rgb_any().expect("latest preview frame should be present");
    assert_eq!((latest_w, latest_h), (NEW_W, NEW_H));
    assert_eq!(latest_arc.as_slice(), frame.as_slice());

    // `develop_rgb_image` with empty sentinel bytes and stale `(OLD_W, OLD_H)` must grade the
    // latest native buffer at `(NEW_W, NEW_H)` cleanly instead of failing with size 0.
    let result = crate::api::develop_rgb_image(
        Vec::new(),
        OLD_W,
        OLD_H,
        FilmRecipe::default(),
        None,
        crate::constants::LIVE_PREVIEW_GRADED_ONLY_QUALITY,
    )
    .expect("stale-dimension empty-sentinel preview should fall back cleanly");
    assert_eq!((result.width, result.height), (NEW_W, NEW_H));
    assert_ne!(result.preview_bmp_bytes.len(), 0);
}
