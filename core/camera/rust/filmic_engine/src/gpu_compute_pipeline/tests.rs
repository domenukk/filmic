use super::*;
use crate::constants::DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE;

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn test_filmic_compute_pipeline_bayer_denoise_lut_and_async() {
    const TEST_W: u32 = 16;
    const TEST_H: u32 = 16;

    let Some((pipeline, _backend)) = crate::pipeline::grading::try_get_compute_pipeline() else {
        return;
    };
    let debug_str = format!("{pipeline:?}");
    assert!(debug_str.contains("FilmicComputePipeline"));

    // Verify specialized kernel cache hit returns identical Arc pointer
    let k1 = pipeline
        .get_or_create_specialized_kernel(0, true, 0, 1)
        .expect("first specialized kernel compile should succeed");
    let k2 = pipeline
        .get_or_create_specialized_kernel(0, true, 0, 1)
        .expect("cached specialized kernel lookup should succeed");
    assert!(Arc::ptr_eq(&k1, &k2));

    // 16-bit Bayer input with luma/chroma denoiser + halation + 33^3 LUT
    let raw_16 = crate::scopes::generate_synthetic_bayer_16bit_le(
        crate::scopes::SyntheticScenePreset::ColorCheckerStudio,
        TEST_W,
        TEST_H,
        400,
        1.0 / 125.0,
        1.2,
        0.0,
    );
    let lut_33 = crate::presets::get_preset_lut_33(crate::presets::FilmStockId::Chrome64)
        .expect("Chrome64 should have 33^3 LUT");
    let recipe_denoised = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Raw,
        denoise_luma: 0.4,
        denoise_chroma: 0.5,
        halation_amount: 0.3,
        ..FilmRecipe::default()
    };
    let sync_out = pipeline
        .process(&raw_16, TEST_W, TEST_H, &recipe_denoised, Some(&lut_33))
        .expect("sync Bayer process with denoise + LUT should succeed");
    assert_eq!(sync_out.len(), (TEST_W * TEST_H * 3) as usize);

    let mut bayer_fut = std::pin::pin!(pipeline.process_async(
        &raw_16,
        TEST_W,
        TEST_H,
        &recipe_denoised,
        Some(&lut_33),
    ));
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    let std::task::Poll::Ready(Ok(async_bayer_out)) = bayer_fut.as_mut().poll(&mut cx) else {
        panic!("process_async should resolve synchronously on Vulkan device");
    };
    assert_eq!(async_bayer_out, sync_out);

    let rgb_in = vec![crate::constants::MID_GRAY_U8; (TEST_W * TEST_H * 3) as usize];
    let default_recipe = FilmRecipe::default();
    let mut rgb_fut = std::pin::pin!(pipeline.process_rgb_async(
        &rgb_in,
        TEST_W,
        TEST_H,
        &default_recipe,
        Some(&lut_33),
    ));
    let std::task::Poll::Ready(Ok(async_rgb_out)) = rgb_fut.as_mut().poll(&mut cx) else {
        panic!("process_rgb_async should resolve synchronously on Vulkan device");
    };
    assert_eq!(async_rgb_out.len(), (TEST_W * TEST_H * 3) as usize);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn test_process_rgb_into_matches_process_rgb_and_rejects_short_destination() {
    const TEST_W: u32 = 16;
    const TEST_H: u32 = 8;
    const RGB_HASH_MULTIPLIER: usize = 29;
    // Reuse the process-wide pipeline instead of creating another device per test.
    let Some((pipeline, _backend)) = crate::pipeline::grading::try_get_compute_pipeline() else {
        return;
    };
    let len = (TEST_W * TEST_H) as usize * RGB_CHANNELS;
    let rgb_in: Vec<u8> = (0..len)
        .map(|i| {
            u8::try_from((i * RGB_HASH_MULTIPLIER) % crate::constants::U8_MODULUS).unwrap_or(0)
        })
        .collect();
    let recipe = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Rgb,
        contrast: 1.1,
        saturation: 1.2,
        ..FilmRecipe::default()
    };
    let expected = pipeline
        .process_rgb(&rgb_in, TEST_W, TEST_H, &recipe, None)
        .expect("process_rgb");
    let mut dst = vec![u8::MAX; len];
    pipeline
        .process_rgb_into(&rgb_in, &mut dst, TEST_W, TEST_H, &recipe, None)
        .expect("process_rgb_into");
    assert_eq!(dst, expected);

    let mut short = vec![0_u8; len - 1];
    assert!(
        pipeline
            .process_rgb_into(&rgb_in, &mut short, TEST_W, TEST_H, &recipe, None)
            .is_err(),
        "undersized destination must be rejected instead of panicking"
    );
}

#[test]
fn test_ensure_positive_dimensions_validation() {
    const VALID_W: u32 = 1920;
    const VALID_H: u32 = 1080;
    const ZERO_DIM: u32 = 0;
    const POSITIVE_DIM: u32 = 100;

    assert!(FilmicComputePipeline::ensure_positive_dimensions(ZERO_DIM, POSITIVE_DIM).is_err());
    assert!(FilmicComputePipeline::ensure_positive_dimensions(POSITIVE_DIM, ZERO_DIM).is_err());
    assert!(FilmicComputePipeline::ensure_positive_dimensions(ZERO_DIM, ZERO_DIM).is_err());
    assert!(FilmicComputePipeline::ensure_positive_dimensions(VALID_W, VALID_H).is_ok());
}

#[test]
fn test_ensure_non_tiled_for_async_validation() {
    const VALID_PREVIEW_W: u32 = 1920;
    const VALID_PREVIEW_H: u32 = 1080;
    const ZERO_DIM: u32 = 0;
    const POSITIVE_DIM: u32 = 100;
    const FRAME_48MP_W: u32 = 8000;
    const FRAME_48MP_H: u32 = 6000;

    // Zero dimensions must fail
    assert!(
        FilmicComputePipeline::ensure_non_tiled_for_limit(
            ZERO_DIM,
            POSITIVE_DIM,
            DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
        )
        .is_err()
    );
    assert!(
        FilmicComputePipeline::ensure_non_tiled_for_limit(
            POSITIVE_DIM,
            ZERO_DIM,
            DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
        )
        .is_err()
    );

    // Standard preview dimensions within max binding size must pass
    assert!(
        FilmicComputePipeline::ensure_non_tiled_for_limit(
            VALID_PREVIEW_W,
            VALID_PREVIEW_H,
            DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
        )
        .is_ok()
    );

    // Massive 48MP dimensions requiring tiling must return typed DeviceError::Backend
    let err = FilmicComputePipeline::ensure_non_tiled_for_limit(
        FRAME_48MP_W,
        FRAME_48MP_H,
        DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
    )
    .expect_err("48MP dimensions must be rejected for non-tiled async path");
    let err_msg = format!("{err}");
    assert!(err_msg.contains("require tiled storage buffer processing"));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn test_multi_slot_scratch_pool_retains_concurrent_preview_and_video_sizes() {
    const PREVIEW_PIXELS: usize = 32 * 24;
    const VIDEO_PIXELS: usize = 64 * 48;
    let Some((pipeline, _backend)) = crate::pipeline::grading::try_get_compute_pipeline() else {
        return;
    };
    let uniforms = FilmSimUniforms::from_matrix(FilmRecipe::default().color_matrix_array(), 1.0);

    // Simulate overlapping live viewfinder + background video clip development:
    let preview_scratch = pipeline
        .acquire_or_grow_scratch(PREVIEW_PIXELS, HalationBlurPass::Disabled, uniforms)
        .expect("acquire preview scratch");
    let video_scratch = pipeline
        .acquire_or_grow_scratch(VIDEO_PIXELS, HalationBlurPass::Disabled, uniforms)
        .expect("acquire video scratch while preview scratch is in flight");
    pipeline.return_scratch_buffers(preview_scratch);
    pipeline.return_scratch_buffers(video_scratch);

    let slot_capacities: Vec<usize> = pipeline
        .rgb_scratch_buffers
        .lock()
        .expect("scratch lock")
        .iter()
        .map(|s| s.capacity)
        .collect();
    assert_eq!(slot_capacities.len(), scratch::MAX_RETAINED_SCRATCH_SLOTS);
    assert!(slot_capacities.iter().any(|&c| c >= VIDEO_PIXELS));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn test_gpu_rgb8_codec_unpack_and_pack_bit_exact_across_tails_and_extremes() {
    const TEST_COUNTS: [usize; 7] = [1, 2, 3, 4, 5, 13, 1027];
    const PRIME_STRIDE: usize = 53;
    const PRIME_OFFSET: usize = 19;
    const BYTE_MODULUS: usize = 256;
    const NEG_EXTREME: f32 = -2.5;
    const POS_EXTREME: f32 = 3.75;
    let Some((pipeline, _backend)) = crate::pipeline::grading::try_get_compute_pipeline() else {
        return;
    };
    let uniforms = FilmSimUniforms::default();

    for &pixel_count in &TEST_COUNTS {
        let rgb_in: Vec<u8> = (0..(pixel_count * RGB_CHANNELS))
            .map(|i| u8::try_from((i * PRIME_STRIDE + PRIME_OFFSET) % BYTE_MODULUS).unwrap_or(0))
            .collect();
        let scratch = pipeline
            .acquire_or_create_rgb_scratch(
                &rgb_in,
                pixel_count,
                pixel_count,
                HalationBlurPass::Disabled,
                uniforms,
            )
            .expect("upload packed RGB8 scratch");

        let mut stream = pipeline
            .acquire_recording_stream()
            .expect("acquire recording stream");
        pipeline
            .record_rgb8_unpack(&mut stream, pixel_count, &scratch)
            .expect("record rgb8 unpack");
        pipeline
            .submit_and_return_stream(stream)
            .expect("submit rgb8 unpack");

        let unpacked = scratch
            .intermediate_buf
            .read()
            .expect("read unpacked intermediate_buf");
        let (rgb_pixels, _) = rgb_in.as_chunks::<RGB_CHANNELS>();
        for (idx, &src_px) in rgb_pixels.iter().enumerate() {
            let expected = crate::gpu_conversions::rgb8_to_rgba_f32(src_px);
            assert_eq!(
                unpacked[idx].map(f32::to_bits),
                expected.map(f32::to_bits),
                "GPU rgb8_unpack mismatch at count={pixel_count} idx={idx}"
            );
        }

        // Write extreme & non-finite floats into output_buf, pack on GPU, and verify exact match.
        let mut custom_rgba = unpacked[..pixel_count].to_vec();
        custom_rgba[0] = [NEG_EXTREME, POS_EXTREME, f32::NAN, OPAQUE_ALPHA];
        if pixel_count > 1 {
            custom_rgba[pixel_count - 1] = [f32::NEG_INFINITY, f32::INFINITY, 0.5, 0.0];
        }
        scratch
            .output_buf
            .write(&custom_rgba)
            .expect("write custom output_buf");

        let mut pack_stream = pipeline
            .acquire_recording_stream()
            .expect("acquire pack stream");
        let (pack_pc, pack_grid) =
            crate::gpu_compute_kernels::Rgb8CodecPushConstants::pack(pixel_count);
        pack_stream
            .dispatch_pushed(
                pipeline.kernels.rgb8_codec.as_ref(),
                pack_grid,
                &[&scratch.packed_rgb8_buf, &scratch.output_buf],
                &pack_pc,
            )
            .expect("record rgb8 pack");
        pipeline
            .submit_and_return_stream(pack_stream)
            .expect("submit rgb8 pack");

        let packed_out = pipeline
            .readback_and_return_scratch(scratch, pixel_count)
            .expect("readback packed RGB8");
        let expected_srgb = rgba_f32_to_srgb8(&custom_rgba);
        assert_eq!(
            packed_out, expected_srgb,
            "GPU rgb8_pack mismatch at count={pixel_count}"
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn test_preview_downsample_rgb8_gpu_cpu_bit_exact_across_all_orientations_and_crops() {
    const SRC_W: u32 = 127;
    const SRC_H: u32 = 83;
    const CROP_X: u32 = 11;
    const CROP_Y: u32 = 7;
    const CROP_W: u32 = 96;
    const CROP_H: u32 = 64;
    const DST_LONG: u32 = 29;
    const DST_SHORT: u32 = 19;
    const HASH_MUL_R: usize = 37;
    const HASH_MUL_G: usize = 73;
    const HASH_MUL_B: usize = 137;
    const HASH_OFFSET: usize = 17;
    const BYTE_MOD: usize = 256;
    const ALL_ORIENT_TAGS: [u32; 8] = [
        ORIENT_TOP_LEFT,
        ORIENT_TOP_RIGHT,
        ORIENT_BOTTOM_RIGHT,
        ORIENT_BOTTOM_LEFT,
        ORIENT_LEFT_TOP,
        ORIENT_RIGHT_TOP,
        ORIENT_RIGHT_BOTTOM,
        ORIENT_LEFT_BOTTOM,
    ];

    let Some((pipeline, _backend)) = crate::pipeline::grading::try_get_compute_pipeline() else {
        return;
    };
    let src_pixels = (SRC_W * SRC_H) as usize;
    let mut src_rgb = Vec::with_capacity(src_pixels * RGB_CHANNELS);
    for idx in 0..src_pixels {
        src_rgb.push(u8::try_from((idx * HASH_MUL_R + HASH_OFFSET) % BYTE_MOD).unwrap_or(0));
        src_rgb.push(u8::try_from((idx * HASH_MUL_G) % BYTE_MOD).unwrap_or(0));
        src_rgb.push(u8::try_from((idx * HASH_MUL_B + 1) % BYTE_MOD).unwrap_or(0));
    }

    for &orientation_tag in &ALL_ORIENT_TAGS {
        let crop = DownsampleCrop {
            x: CROP_X,
            y: CROP_Y,
            width: CROP_W,
            height: CROP_H,
        };
        let swaps = (ORIENT_LEFT_TOP..=ORIENT_LEFT_BOTTOM).contains(&orientation_tag);
        let dst = if swaps {
            DownsampleDims::new(DST_SHORT, DST_LONG)
        } else {
            DownsampleDims::new(DST_LONG, DST_SHORT)
        };
        let spec = DownsampleCropOrientSpec {
            src: DownsampleDims::new(SRC_W, SRC_H),
            crop,
            dst,
            orientation_tag,
        };
        let gpu_out = pipeline
            .gpu_downsample_rgb8(&src_rgb, spec)
            .expect("GPU rgb8 downsample");
        let cpu_out = cpu_downsample_rgb8_to_rgb8(&src_rgb, spec).expect("CPU rgb8 downsample");
        assert_eq!(gpu_out.len(), cpu_out.len());
        for (idx, (&g_val, &c_val)) in gpu_out.iter().zip(&cpu_out).enumerate() {
            assert!(
                g_val.abs_diff(c_val) <= 1,
                "RGB8 linear box downsample parity exceeded 1 LSB for orientation_tag={orientation_tag} byte={idx}: gpu={g_val}, cpu={c_val}"
            );
        }

        let full_dst = spec.upright_dims();
        let identity_spec = DownsampleCropOrientSpec {
            dst: full_dst,
            ..spec
        };
        let gpu_rot = pipeline
            .gpu_downsample_rgb8(&src_rgb, identity_spec)
            .expect("GPU 1:1 crop+orient");
        let cpu_rot =
            cpu_downsample_rgb8_to_rgb8(&src_rgb, identity_spec).expect("CPU 1:1 crop+orient");
        assert_eq!(
            gpu_rot, cpu_rot,
            "1:1 crop+orient must be bit-exact for orientation_tag={orientation_tag}"
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn test_preview_downsample_rgba_f32_gpu_cpu_parity_across_orientations_and_extremes() {
    const SRC_W: u32 = 37;
    const SRC_H: u32 = 23;
    const CROP_X: u32 = 3;
    const CROP_Y: u32 = 2;
    const CROP_W: u32 = 30;
    const CROP_H: u32 = 18;
    const DST_A: u32 = 11;
    const DST_B: u32 = 7;
    const NEG_EXTREME: f32 = -1.75;
    const POS_EXTREME: f32 = 3.25;
    const STEP_DENOM: f32 = 255.0;
    const STEP_MOD: usize = 256;
    const MUL_R: usize = 41;
    const MUL_G: usize = 83;
    const MUL_B: usize = 131;
    const MAX_LSB_TOLERANCE: u8 = 1;

    let Some((pipeline, _backend)) = crate::pipeline::grading::try_get_compute_pipeline() else {
        return;
    };
    let src_pixels = (SRC_W * SRC_H) as usize;
    let mut src_rgba: Vec<RgbaPixel> = (0..src_pixels)
        .map(|i| {
            let r = f32::from(u8::try_from((i * MUL_R) % STEP_MOD).unwrap_or(0)) / STEP_DENOM;
            let g = f32::from(u8::try_from((i * MUL_G) % STEP_MOD).unwrap_or(0)) / STEP_DENOM;
            let b = f32::from(u8::try_from((i * MUL_B) % STEP_MOD).unwrap_or(0)) / STEP_DENOM;
            [r, g, b, OPAQUE_ALPHA]
        })
        .collect();
    src_rgba[0] = [NEG_EXTREME, POS_EXTREME, f32::NAN, OPAQUE_ALPHA];
    src_rgba[src_pixels - 1] = [f32::NEG_INFINITY, f32::INFINITY, 0.5, 0.0];

    for orientation_tag in ORIENT_TOP_LEFT..=ORIENT_LEFT_BOTTOM {
        let swaps = (ORIENT_LEFT_TOP..=ORIENT_LEFT_BOTTOM).contains(&orientation_tag);
        let dst = if swaps {
            DownsampleDims::new(DST_B, DST_A)
        } else {
            DownsampleDims::new(DST_A, DST_B)
        };
        let spec = DownsampleCropOrientSpec {
            src: DownsampleDims::new(SRC_W, SRC_H),
            crop: DownsampleCrop {
                x: CROP_X,
                y: CROP_Y,
                width: CROP_W,
                height: CROP_H,
            },
            dst,
            orientation_tag,
        };
        let gpu_out = pipeline
            .gpu_downsample_rgba_f32(&src_rgba, spec)
            .expect("GPU rgba_f32 downsample");
        let cpu_out =
            cpu_downsample_rgba_f32_to_rgb8(&src_rgba, spec).expect("CPU rgba_f32 downsample");
        assert_eq!(gpu_out.len(), cpu_out.len());
        for (idx, (&g_val, &c_val)) in gpu_out.iter().zip(&cpu_out).enumerate() {
            assert!(
                g_val.abs_diff(c_val) <= MAX_LSB_TOLERANCE,
                "RGBA32F downsample parity exceeded 1 LSB at orient={orientation_tag} byte={idx}: gpu={g_val}, cpu={c_val}"
            );
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn test_process_bayer_finished_single_submission_and_omit_ungraded_preview() {
    const SENSOR_W: u32 = 96;
    const SENSOR_H: u32 = 64;
    const CROP_X: u32 = 8;
    const CROP_Y: u32 = 4;
    const CROP_W: u32 = 80;
    const CROP_H: u32 = 56;
    const PREVIEW_W: u32 = 28;
    const PREVIEW_H: u32 = 40;
    const ISO_SETTING: u32 = 200;
    const SHUTTER_S: f32 = 1.0 / 125.0;
    const FOCUS_M: f32 = 1.5;

    let Some((pipeline, _backend)) = crate::pipeline::grading::try_get_compute_pipeline() else {
        return;
    };
    let raw_16 = crate::scopes::generate_synthetic_bayer_16bit_le(
        crate::scopes::SyntheticScenePreset::ColorCheckerStudio,
        SENSOR_W,
        SENSOR_H,
        ISO_SETTING,
        SHUTTER_S,
        FOCUS_M,
        0.0,
    );
    let recipe = FilmRecipe::default().for_rgb_input();
    let out_dims = DownsampleDims::new(CROP_H, CROP_W);
    let prev_dims = DownsampleDims::new(PREVIEW_W, PREVIEW_H);
    let crop = DownsampleCrop {
        x: CROP_X,
        y: CROP_Y,
        width: CROP_W,
        height: CROP_H,
    };

    let with_ungraded = pipeline
        .process_bayer_finished(
            &raw_16,
            SENSOR_W,
            SENSOR_H,
            &recipe,
            None,
            FusedBayerFinishSpec {
                crop,
                orientation_tag: ORIENT_RIGHT_TOP,
                output_size: out_dims,
                ungraded_size: Some(prev_dims),
            },
        )
        .expect("process_bayer_finished with ungraded preview");
    let expected_out_len = (CROP_H * CROP_W) as usize * RGB_CHANNELS;
    let expected_prev_len = (PREVIEW_W * PREVIEW_H) as usize * RGB_CHANNELS;
    assert_eq!(with_ungraded.output_rgb.len(), expected_out_len);
    assert_eq!(
        with_ungraded.ungraded_rgb.as_ref().map(Vec::len),
        Some(expected_prev_len)
    );

    let without_ungraded = pipeline
        .process_bayer_finished(
            &raw_16,
            SENSOR_W,
            SENSOR_H,
            &recipe,
            None,
            FusedBayerFinishSpec {
                crop,
                orientation_tag: ORIENT_RIGHT_TOP,
                output_size: out_dims,
                ungraded_size: None,
            },
        )
        .expect("process_bayer_finished omitting ungraded preview");
    assert_eq!(without_ungraded.output_rgb, with_ungraded.output_rgb);
    assert!(without_ungraded.ungraded_rgb.is_none());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn test_persistent_vk_pipeline_cache_flush_and_background_capture_warmup() {
    const EXPECTED_ESSENTIAL_WARMED_KERNELS: usize = 11;
    const MIN_SERIALIZED_CACHE_BYTES: u64 = 112;

    let _temp_dev_guard = crate::gpu_compute_kernels::tests::TEST_TEMP_DEVICE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let temp_dir = tempfile::tempdir().expect("tempdir");
    let cache_path = temp_dir.path().join("vk_pipeline_cache.bin");
    let bundle_hash = crate::vulkan::pipeline::filmic_shader_bundle_blake3();

    let Ok(cold_ctx) = gpu_compute::vulkan::Context::builder()
        .pipeline_cache_path(&cache_path)
        .shader_bundle_blake3(bundle_hash)
        .build()
    else {
        return;
    };
    assert!(!cold_ctx.is_pipeline_cache_warm());

    let primary_preview = crate::pipeline::grading::active_live_preview_pipeline_key();
    let is_raw_agx = primary_preview.log_mode == 0
        && primary_preview.tonemap_mode == 0
        && primary_preview.is_raw == 1;
    let expected_warmed = EXPECTED_ESSENTIAL_WARMED_KERNELS - usize::from(is_raw_agx);
    let pipeline = FilmicComputePipeline::new(Arc::new(cold_ctx)).expect("init pipeline");
    let warmed = pipeline.warmup_capture_pipelines();
    assert_eq!(warmed, expected_warmed);
    let k = &pipeline.kernels;
    assert!(k.bayer_prepare_hlrecon_p0_gm.is_initialized());
    assert!(k.bayer_prepare_hlrecon_p1_gm.is_initialized());
    assert!(k.bayer_prepare_hlrecon_p2_gm.is_initialized());
    assert!(k.bayer_prepare_hlrecon_p0.is_initialized());
    assert!(k.bayer_prepare_hlrecon_p1.is_initialized());
    assert!(k.bayer_prepare_hlrecon_p2.is_initialized());
    assert!(k.demosaic_rcd.is_initialized());
    assert!(k.blur_buffer.is_initialized());
    assert!(k.luma_histogram.is_initialized());
    assert!(!k.auto_ca.is_initialized());
    assert!(!k.demosaic.is_initialized());
    assert!(!k.bayer_denoise.is_initialized());
    assert!(!k.film_grade_capture.is_initialized());
    assert!(!k.film_grade_preview.is_initialized());
    assert!(pipeline.is_specialized_kernel_ready(
        primary_preview.log_mode,
        primary_preview.lut_enabled,
        primary_preview.tonemap_mode,
        primary_preview.is_raw
    ));
    assert!(pipeline.is_specialized_kernel_ready(0, primary_preview.lut_enabled, 0, 1));
    assert!(!k.preview_downsample.is_initialized());
    assert!(!k.preview_downsample_rgb8.is_initialized());
    // Deferred lazy kernel marks cache dirty and flushes atomically on batched flush.
    assert!(k.auto_ca.kernel().is_ok());
    assert!(k.auto_ca.is_initialized());
    assert!(pipeline.is_pipeline_cache_dirty());
    assert!(pipeline.flush_pipeline_cache_if_dirty());
    assert!(
        cache_path.is_file(),
        "vk_pipeline_cache.bin must be flushed atomically while FilmicComputePipeline is still live"
    );
    assert!(
        std::fs::metadata(&cache_path)
            .expect("cache metadata")
            .len()
            >= MIN_SERIALIZED_CACHE_BYTES
    );

    let warm_ctx = gpu_compute::vulkan::Context::builder()
        .pipeline_cache_path(&cache_path)
        .shader_bundle_blake3(bundle_hash)
        .build()
        .expect("reopen warm Vulkan Context");
    assert!(
        warm_ctx.is_pipeline_cache_warm(),
        "second Context opening the flushed vk_pipeline_cache.bin must report warm cache hit"
    );
    drop(warm_ctx);
    drop(pipeline);

    let bg_handle = crate::pipeline::grading::spawn_warm_gpu_capture_pipelines()
        .expect("spawn background warmup thread");
    let bg_res = bg_handle
        .join()
        .expect("background warmup thread must not panic");
    let sync_res = crate::pipeline::grading::warm_gpu_capture_pipelines();
    if crate::pipeline::grading::has_hardware_gpu_adapter() {
        assert!(
            bg_res.expect("background warmup must succeed") >= EXPECTED_ESSENTIAL_WARMED_KERNELS
        );
        assert!(sync_res.expect("sync warmup must succeed") >= EXPECTED_ESSENTIAL_WARMED_KERNELS);
    } else {
        assert!(bg_res.is_err());
        assert!(sync_res.is_err());
    }
}

/// Halo-padded scene-linear tiles (denoise + RCD + 5-scale VST + capture deconvolution) must
/// reproduce the whole-frame GPU pass, so large phone negatives stay on the GPU without seams.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn scene_linear_tiled_demosaic_matches_whole_frame_dispatch() {
    const FRAME_W: u32 = 640;
    const FRAME_H: u32 = 480;
    const TILE_SIDE_PX: u64 = 384;
    const MAX_TILE_DIFF: f32 = 1.0e-4;

    let Some((pipeline, backend)) = crate::pipeline::grading::try_get_compute_pipeline() else {
        return;
    };
    let raw_16 = crate::scopes::generate_synthetic_bayer_16bit_le(
        crate::scopes::SyntheticScenePreset::ColorCheckerStudio,
        FRAME_W,
        FRAME_H,
        1600,
        1.0 / 60.0,
        1.2,
        0.0,
    );
    let cfa_f32: Vec<f32> = raw_16
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&le| f32::from(u16::from_le_bytes(le)) / f32::from(u16::MAX))
        .collect();
    let recipe = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Raw,
        iso: 1600,
        denoise_luma: 0.4,
        denoise_chroma: 0.5,
        capture_sharpening: 0.6,
        ..FilmRecipe::default()
    };
    let tile_limit = TILE_SIDE_PX * TILE_SIDE_PX * crate::constants::RGBA_F32_BYTES_PER_PIXEL;
    let plan = plan_tiles_from_binding_limit(
        FRAME_W,
        FRAME_H,
        tile_limit,
        u32::try_from(crate::constants::SCENE_LINEAR_PREGRADE_TILE_HALO_PX).unwrap_or(128),
    );
    assert!(plan.tiles.len() > 1, "test limit must force multiple tiles");

    let ca_poly = crate::pipeline::raw::estimate_scaled_auto_ca_polynomial(
        &cfa_f32,
        FRAME_W,
        FRAME_H,
        crate::pipeline::cfa::BayerCfa::Rggb,
        recipe.effective_raw_auto_ca_amount(),
    );
    let whole = pipeline
        .demosaic_and_deconv_scene_linear_f32_with_ca_poly(
            &cfa_f32,
            (FRAME_W, FRAME_H),
            crate::pipeline::cfa::BayerCfa::Rggb,
            &recipe,
            None,
            ca_poly,
        )
        .expect("whole-frame scene-linear demosaic");
    let tiled = pipeline
        .demosaic_and_deconv_scene_linear_f32_with_limit(
            &cfa_f32,
            (FRAME_W, FRAME_H, crate::pipeline::cfa::BayerCfa::Rggb),
            &recipe,
            None,
            ca_poly,
            tile_limit,
        )
        .expect("tiled scene-linear demosaic");
    assert_eq!(whole.len(), tiled.len());
    let max_diff = whole
        .iter()
        .zip(&tiled)
        .flat_map(|(w, t)| w.iter().zip(t).map(|(a, b)| (a - b).abs()))
        .fold(0.0_f32, f32::max);
    assert!(
        max_diff <= MAX_TILE_DIFF,
        "{backend} tiled vs whole-frame scene-linear max diff {max_diff:e} > {MAX_TILE_DIFF:e} \
         across {} tiles",
        plan.tiles.len()
    );
}
