//! Track S63.2 verification suite:
//! 1. C-ABI null, zero-dim, misaligned, overlapping, and `usize::MAX`/`u32::MAX` overflow rejection
//!    plus `catch_unwind` panic containment across foreign boundaries.
//! 2. Unbounded `> 1.0` specular highlight and `< 0.0` signed shadow preservation across untiled,
//!    tiled, and fused GPU scene-linear `RCD + LMMSE + VST` pipelines (legacy `[0, 1]`-clamping
//!    `bayer_denoise` removed from scene-linear path).
//! 3. Deterministic pooled `CommandStream` invalidation across repeated temporary and resized GPU
//!    storage/uniform buffer dispatches (preventing ABA stale-descriptor corruption).
//! 4. `VideoDevelopSession` and `PipelineScratchRetentionGuard` GPU scratch retention across
//!    oversized multi-frame sessions and deterministic single trim on session drop.
//! 5. `gainmap-iso` `> 65,535`-workgroup chunked GPU dispatch and `wasm32`-compatible async GPU
//!    readback parity against the CPU SIMD reference.

use std::{
    future::Future,
    pin::pin,
    ptr,
    sync::Mutex,
    task::{Context, Poll, Waker},
};

use filmic_engine::{
    FilmRecipe,
    color_science::MultiscalePyramidConfig,
    cpu_reference::wavelet_denoise::{
        WaveletDenoiseConfig, WaveletDenoiseRecipeExt, WaveletScaleMode,
    },
    gpu_compute_pipeline::{
        DownsampleCrop, DownsampleCropOrientSpec, DownsampleDims, FilmicComputePipeline,
        ORIENT_TOP_LEFT, SceneLinearBayerInput, active_scratch_retention_sessions,
    },
    native_video_bridge::{
        BENCHMARK_MODE_FIELD_COUNT, NativeVideoGradeParams,
        c_abi::{
            ffi_catch_unwind, filmic_bgra_to_rgb_and_publish, filmic_build_video_xmp_sidecar,
            filmic_crop_scale_bgra, filmic_encode_rgb_to_bmp, filmic_fill_synthetic_scene_rgb,
            filmic_fit_dimensions_within, filmic_focal_length_from_equivalent_mm,
            filmic_grade_rgb_with_recipe_json, filmic_parse_synthetic_mp4_header,
            filmic_plan_and_benchmark_video_modes, filmic_set_still_capture_active,
            filmic_set_video_recording_active, filmic_should_pause_video_development,
            filmic_unpack_rgba_to_rgb, filmic_wait_until_video_development_allowed,
        },
        develop_session::{
            NegativeTransfer, VideoDevelopSession, filmic_build_log_display_cube,
            filmic_video_develop_begin, filmic_video_develop_bgra, filmic_video_develop_end,
            filmic_video_develop_last_error, filmic_video_develop_p010,
        },
    },
    pipeline::{
        cfa::BayerCfa,
        dng_opcode::DngNoiseModel,
        grading::shared_compute_device,
        raw::{
            BayerPrepareHlreconConfig, CaptureDeconvConfig, CaptureDeconvRecipeExt,
            DemosaicRcdConfig, DemosaicRcdRecipeExt, LateralCaPolynomial,
        },
    },
    process_external_raw_bytes,
    yuv_preview::RgbPlaneMut,
};

/// Serializes tests asserting exact process-wide `active_scratch_retention_sessions()` transitions
/// under `--test-threads=2`.
static SESSION_RETENTION_LOCK: Mutex<()> = Mutex::new(());

const IDENTITY_3X3: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

fn block_on_ready<F: Future>(fut: F) -> F::Output {
    let mut pinned = pin!(fut);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        match pinned.as_mut().poll(&mut cx) {
            Poll::Ready(out) => return out,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

fn open_pipeline() -> FilmicComputePipeline {
    let (dev, _label) = shared_compute_device().expect("Vulkan or WGPU test device must open");
    FilmicComputePipeline::new(dev).expect("FilmicComputePipeline::new")
}

/// Returns a pointer to `slot` shifted by 1 byte, guaranteed misaligned for `align_of::<T>() > 1`.
unsafe fn unaligned_mut_ptr<T>(slot: &mut [u64; 8]) -> *mut T {
    // SAFETY: Shifting by 1 byte stays strictly inside the 64-byte `slot` allocation.
    unsafe { slot.as_mut_ptr().cast::<T>().byte_add(1) }
}

/// Const-pointer counterpart to [`unaligned_mut_ptr`].
unsafe fn unaligned_const_ptr<T>(slot: &[u64; 8]) -> *const T {
    // SAFETY: Shifting by 1 byte stays strictly inside the 64-byte `slot` allocation.
    unsafe { slot.as_ptr().cast::<T>().byte_add(1) }
}

#[test]
fn ffi_catch_unwind_contains_all_panic_payloads_and_bad_raw_inputs() {
    let str_caught = ffi_catch_unwind("test_str_panic", false, || -> bool {
        panic!("intentional &str FFI boundary panic");
    });
    assert!(!str_caught);

    let string_caught = ffi_catch_unwind("test_string_panic", 0_usize, || -> usize {
        let code = 503_u32;
        panic!("intentional formatted FFI panic {code}");
    });
    assert_eq!(string_caught, 0);

    let opaque_caught = ffi_catch_unwind(
        "test_non_string_panic",
        ptr::null_mut::<u8>(),
        || -> *mut u8 {
            std::panic::resume_unwind(Box::new(0xDEAD_BEEF_u64));
        },
    );
    assert!(opaque_caught.is_null());
    assert_eq!(ffi_catch_unwind("test_ok", 0_u32, || 42_u32), 42);

    assert!(process_external_raw_bytes(Vec::new(), FilmRecipe::default(), 0, 0).is_err());
    assert!(
        process_external_raw_bytes(vec![0_u8; 16], FilmRecipe::default(), u32::MAX, u32::MAX)
            .is_err()
    );
}

#[test]
fn c_abi_pixel_and_grade_entrypoints_reject_null_zero_overflow_and_aliasing() {
    let mut rgb = vec![128_u8; 4 * 4 * 3];
    let mut out = vec![0_u8; 4096];

    // SAFETY: Intentionally passes null, zero-dim, overflow, and overlapping pointers to verify
    // each C ABI entrypoint rejects invalid inputs before forming Rust slices.
    unsafe {
        assert!(!filmic_unpack_rgba_to_rgb(
            ptr::null(),
            16,
            out.as_mut_ptr(),
            12
        ));
        assert!(!filmic_unpack_rgba_to_rgb(
            rgb.as_ptr(),
            16,
            ptr::null_mut(),
            12
        ));
        assert!(!filmic_unpack_rgba_to_rgb(
            rgb.as_ptr(),
            0,
            out.as_mut_ptr(),
            12
        ));
        assert!(!filmic_unpack_rgba_to_rgb(
            rgb.as_ptr(),
            usize::MAX,
            out.as_mut_ptr(),
            12
        ));
        assert!(!filmic_unpack_rgba_to_rgb(
            out.as_ptr(),
            16,
            out.as_mut_ptr(),
            12
        ));
        assert!(!filmic_unpack_rgba_to_rgb(
            out.as_ptr().add(4),
            16,
            out.as_mut_ptr(),
            12
        ));

        assert!(!filmic_fill_synthetic_scene_rgb(ptr::null_mut(), 48, 4, 4));
        assert!(!filmic_fill_synthetic_scene_rgb(rgb.as_mut_ptr(), 0, 4, 4));
        assert!(!filmic_fill_synthetic_scene_rgb(
            rgb.as_mut_ptr(),
            rgb.len(),
            u32::MAX,
            u32::MAX
        ));
        assert!(filmic_fill_synthetic_scene_rgb(
            rgb.as_mut_ptr(),
            rgb.len(),
            4,
            4
        ));
    }
}

#[test]
fn c_abi_grade_and_scale_entrypoints_reject_overflow_and_aliasing() {
    let mut rgb = vec![128_u8; 4 * 4 * 3];
    let mut out = vec![0_u8; 256];
    // SAFETY: Intentionally passes null, overflow, and aliasing pointers to test boundary checks.
    unsafe {
        assert!(!filmic_grade_rgb_with_recipe_json(
            rgb.as_mut_ptr(),
            rgb.len(),
            4,
            4,
            rgb.as_ptr(),
            8,
            false,
            0,
            false,
        ));
        assert!(filmic_grade_rgb_with_recipe_json(
            rgb.as_mut_ptr(),
            rgb.len(),
            4,
            4,
            ptr::null(),
            usize::MAX,
            false,
            0,
            false,
        ));

        assert!(!filmic_bgra_to_rgb_and_publish(
            ptr::null(),
            64,
            4,
            4,
            16,
            ptr::null_mut(),
            0,
            4,
            4,
            0,
            false,
            1.0,
        ));
        assert!(!filmic_crop_scale_bgra(
            out.as_ptr(),
            64,
            4,
            4,
            16,
            out.as_mut_ptr(),
            64,
            4,
            4,
            16,
            1.0,
        ));
    }
}

fn build_test_synthetic_mp4_header(
    width: i32,
    height: i32,
    fps: i32,
    duration_ms: i32,
    orientation_degrees: i32,
) -> Vec<u8> {
    const FTYP_SIZE: u32 = 20;
    const MOOV_SIZE: u32 = 28;
    const MDAT_SIZE: u32 = 16;
    const ISOM_MINOR: u32 = 0x0000_0200;
    let mut buf = Vec::with_capacity((FTYP_SIZE + MOOV_SIZE + MDAT_SIZE) as usize);
    buf.extend_from_slice(&FTYP_SIZE.to_be_bytes());
    buf.extend_from_slice(b"ftyp");
    buf.extend_from_slice(b"isom");
    buf.extend_from_slice(&ISOM_MINOR.to_be_bytes());
    buf.extend_from_slice(b"isom");
    buf.extend_from_slice(&MOOV_SIZE.to_be_bytes());
    buf.extend_from_slice(b"moov");
    buf.extend_from_slice(&width.to_be_bytes());
    buf.extend_from_slice(&height.to_be_bytes());
    buf.extend_from_slice(&fps.to_be_bytes());
    buf.extend_from_slice(&duration_ms.to_be_bytes());
    buf.extend_from_slice(&orientation_degrees.to_be_bytes());
    buf.extend_from_slice(&MDAT_SIZE.to_be_bytes());
    buf.extend_from_slice(b"mdat");
    buf.extend_from_slice(&i64::from(duration_ms).to_be_bytes());
    buf
}

#[test]
fn c_abi_container_benchmark_and_geometry_reject_overflow_and_misaligned_ptrs() {
    let rgb = vec![128_u8; 4 * 4 * 3];
    let mut out = vec![0_u8; 4096];
    let mut slot = [0_u64; 8];

    // SAFETY: Tests overflow `format_count`, null buffers, aliased outputs, and 1-byte misaligned
    // typed pointers across container, benchmark, and lens C-ABI entrypoints.
    unsafe {
        assert_eq!(
            filmic_encode_rgb_to_bmp(rgb.as_ptr(), rgb.len(), 4, 4, ptr::null_mut(), 64),
            0
        );
        assert_eq!(
            filmic_encode_rgb_to_bmp(
                rgb.as_ptr(),
                usize::MAX,
                u32::MAX,
                u32::MAX,
                out.as_mut_ptr(),
                out.len(),
            ),
            0
        );
        let bmp_len =
            filmic_encode_rgb_to_bmp(rgb.as_ptr(), rgb.len(), 4, 4, out.as_mut_ptr(), out.len());
        assert!(bmp_len > 54 && &out[..2] == b"BM");

        assert_eq!(
            filmic_build_video_xmp_sidecar(
                ptr::null(),
                usize::MAX,
                ptr::null(),
                usize::MAX,
                1920,
                1080,
                24,
                ptr::null_mut(),
                0,
            ),
            0
        );
        assert!(
            filmic_build_video_xmp_sidecar(
                b"{}".as_ptr(),
                usize::MAX,
                b"hlg10".as_ptr(),
                5,
                1920,
                1080,
                24,
                out.as_mut_ptr(),
                out.len(),
            ) > 0
        );
        let mp4 = build_test_synthetic_mp4_header(320, 240, 24, 1000, 90);
        assert_ne!(mp4.len(), 0);
        assert!(!filmic_parse_synthetic_mp4_header(
            mp4.as_ptr(),
            mp4.len(),
            unaligned_mut_ptr::<i32>(&mut slot),
        ));
        let mut header_fields = [0_i32; 5];
        assert!(filmic_parse_synthetic_mp4_header(
            mp4.as_ptr(),
            mp4.len(),
            header_fields.as_mut_ptr(),
        ));
        assert_eq!(header_fields, [320, 240, 24, 1000, 90]);
    }
}

#[test]
fn c_abi_benchmark_and_geometry_reject_overflow_and_misaligned_ptrs() {
    let mut slot = [0_u64; 8];
    // SAFETY: Tests overflow `format_count`, aliased out-pointers, and 1-byte misaligned pointers.
    unsafe {
        let formats = [1920_u32, 1080, 30];
        let mut bench_out = vec![0.0_f64; 8 * BENCHMARK_MODE_FIELD_COUNT];
        for bad_count in [usize::MAX, usize::MAX / 3] {
            assert_eq!(
                filmic_plan_and_benchmark_video_modes(
                    formats.as_ptr(),
                    bad_count,
                    true,
                    true,
                    true,
                    bench_out.as_mut_ptr(),
                    bench_out.len(),
                ),
                0
            );
        }
        assert_eq!(
            filmic_plan_and_benchmark_video_modes(
                unaligned_const_ptr::<u32>(&slot),
                1,
                false,
                false,
                true,
                bench_out.as_mut_ptr(),
                bench_out.len(),
            ),
            0
        );
        assert_eq!(
            filmic_plan_and_benchmark_video_modes(
                ptr::null(),
                0,
                false,
                false,
                true,
                unaligned_mut_ptr::<f64>(&mut slot),
                BENCHMARK_MODE_FIELD_COUNT,
            ),
            0
        );

        let (mut fit_w, mut fit_h) = (0_u32, 0_u32);
        assert!(!filmic_fit_dimensions_within(
            1920,
            1080,
            1280,
            720,
            0,
            ptr::null_mut(),
            &raw mut fit_h
        ));
        assert!(!filmic_fit_dimensions_within(
            1920,
            1080,
            1280,
            720,
            0,
            &raw mut fit_w,
            &raw mut fit_w
        ));
        assert!(!filmic_fit_dimensions_within(
            1920,
            1080,
            1280,
            720,
            0,
            unaligned_mut_ptr::<u32>(&mut slot),
            &raw mut fit_h,
        ));
        assert!(filmic_fit_dimensions_within(
            1920,
            1080,
            1280,
            720,
            0,
            &raw mut fit_w,
            &raw mut fit_h
        ));
        assert_eq!((fit_w, fit_h), (1280, 720));
    }

    assert!(filmic_focal_length_from_equivalent_mm(35.0, 36.0, 24.0) > 0.0);
    filmic_set_video_recording_active(false);
    filmic_set_still_capture_active(false);
    let _paused = filmic_should_pause_video_development();
    assert!(filmic_wait_until_video_development_allowed(0));
}

#[test]
fn video_develop_session_c_abi_rejects_corrupt_pointers_and_overflow_dims() {
    let _serial = SESSION_RETENTION_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut slot = [0_u64; 8];
    let mut err_buf = [0_u8; 128];
    let mut dst = [0_u8; 64];
    let src = [100_u8; 64];

    // SAFETY: Tests C ABI rejection of null, overflow, misaligned, and aliasing arguments.
    unsafe {
        assert!(filmic_video_develop_begin(ptr::null(), 0, ptr::null(), 0, 0, 0, 16).is_null());
        assert!(
            filmic_video_develop_begin(ptr::null(), 0, ptr::null(), 0, 0, u32::MAX, u32::MAX)
                .is_null()
        );
        assert!(filmic_video_develop_begin(ptr::null(), 0, ptr::null(), 0, 99, 8, 8).is_null());

        let session = filmic_video_develop_begin(ptr::null(), 0, ptr::null(), 0, 0, 4, 4);
        assert!(!session.is_null());
        assert!(!filmic_video_develop_bgra(
            session,
            dst.as_ptr(),
            64,
            16,
            dst.as_mut_ptr(),
            64,
            16,
            0,
        ));
        assert!(!filmic_video_develop_bgra(
            session,
            src.as_ptr(),
            usize::MAX,
            16,
            dst.as_mut_ptr(),
            64,
            16,
            0,
        ));
        assert!(!filmic_video_develop_bgra(
            session,
            src.as_ptr(),
            64,
            usize::MAX,
            dst.as_mut_ptr(),
            64,
            16,
            0,
        ));
        assert!(filmic_video_develop_last_error(session, err_buf.as_mut_ptr(), err_buf.len()) > 0);
        assert_eq!(
            filmic_video_develop_last_error(session, err_buf.as_mut_ptr(), usize::MAX),
            0
        );
        assert_eq!(
            filmic_video_develop_last_error(session, err_buf.as_mut_ptr(), 0),
            0
        );

        let bad_session = unaligned_mut_ptr::<VideoDevelopSession>(&mut slot);
        assert!(!filmic_video_develop_bgra(
            bad_session,
            src.as_ptr(),
            64,
            16,
            dst.as_mut_ptr(),
            64,
            16,
            0,
        ));
        assert!(!filmic_video_develop_p010(
            bad_session,
            src.as_ptr(),
            32,
            8,
            src.as_ptr(),
            16,
            8,
            dst.as_mut_ptr(),
            64,
            16,
            0,
        ));
        filmic_video_develop_end(ptr::null_mut());
        filmic_video_develop_end(bad_session);

        assert!(filmic_video_develop_bgra(
            session,
            src.as_ptr(),
            64,
            16,
            dst.as_mut_ptr(),
            64,
            16,
            0,
        ));
        filmic_video_develop_end(session);
    }

    // SAFETY: Tests null, misaligned, and overflow buffer rejection in `filmic_build_log_display_cube`.
    unsafe {
        assert_log_cube_pointer_rejection(&mut slot);
    }
}

unsafe fn assert_log_cube_pointer_rejection(slot: &mut [u64; 8]) {
    // SAFETY: Intentionally passes null, 1-byte misaligned, and `usize::MAX`-length pointers.
    unsafe {
        let bad_cube = unaligned_mut_ptr::<f32>(slot);
        assert!(!filmic_build_log_display_cube(
            1,
            17,
            ptr::null_mut(),
            17 * 17 * 17 * 4
        ));
        assert!(!filmic_build_log_display_cube(
            1,
            17,
            bad_cube,
            17 * 17 * 17 * 4
        ));
        assert!(!filmic_build_log_display_cube(
            1,
            17,
            slot.as_mut_ptr().cast(),
            usize::MAX
        ));
    }
}

fn build_superwhite_and_shadow_cfa(width: usize, height: usize) -> Vec<f32> {
    let mut cfa = vec![0.45_f32; width * height];
    for y in 0..height {
        for x in 0..width {
            if x < width / 2 && y < height / 2 {
                cfa[y * width + x] = 3.20;
            } else if x >= 56 && y >= 56 {
                cfa[y * width + x] = -0.025;
            }
        }
    }
    cfa
}

#[test]
fn gpu_scene_linear_preserves_super_white_highlights_and_signed_shadows_unclipped() {
    let pipeline = open_pipeline();
    let (w, h) = (96_u32, 96_u32);
    let cfa_superwhite = build_superwhite_and_shadow_cfa(w as usize, h as usize);
    let noise = DngNoiseModel::from_iso(400);
    let denoise_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Raw,
        denoise_luma: 0.85,
        denoise_chroma: 0.85,
        sharpening: 0.0,
        ..FilmRecipe::default()
    };

    let untiled = pipeline
        .demosaic_and_deconv_scene_linear_f32(
            &cfa_superwhite,
            (w, h),
            BayerCfa::Rggb,
            &denoise_recipe,
            Some(noise),
        )
        .expect("untiled scene-linear demosaic+VST");
    let hl_px = untiled[20 * (w as usize) + 20];
    assert!(
        hl_px[0] > 3.0 && hl_px[1] > 3.0 && hl_px[2] > 3.0,
        "untiled GPU scene-linear clipped >1.0 highlight: {hl_px:?}"
    );

    let tiled = pipeline
        .demosaic_and_deconv_scene_linear_f32_with_limit(
            &cfa_superwhite,
            (w, h, BayerCfa::Rggb),
            &denoise_recipe,
            Some(noise),
            None,
            32 * 1024,
        )
        .expect("tiled scene-linear demosaic+VST");
    let tiled_hl = tiled[20 * (w as usize) + 20];
    assert!(
        tiled_hl[0] > 3.0 && tiled_hl[1] > 3.0 && tiled_hl[2] > 3.0,
        "tiled GPU scene-linear clipped >1.0 highlight: {tiled_hl:?}"
    );

    let unclipped_rcd = pipeline
        .demosaic_and_deconv_scene_linear_f32(
            &cfa_superwhite,
            (w, h),
            BayerCfa::Rggb,
            &FilmRecipe {
                is_raw: filmic_engine::recipe::RecipeInputDomain::Raw,
                denoise_luma: 0.0,
                denoise_chroma: 0.0,
                sharpening: 0.0,
                ..FilmRecipe::default()
            },
            None,
        )
        .expect("scene-linear RCD without VST");
    let shadow_px = unclipped_rcd[76 * (w as usize) + 76];
    assert!(shadow_px[0] < -0.01 && shadow_px[1] < -0.01 && shadow_px[2] < -0.01);

    let recovery_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Raw,
        smart_exposure: false,
        exposure_compensation: -2.0,
        denoise_luma: 0.8,
        denoise_chroma: 0.8,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default()
    };
    let cfa_clamped: Vec<f32> = cfa_superwhite.iter().map(|&v| v.clamp(0.0, 1.0)).collect();
    let grade_cfa = |cfa_f32: &[f32]| {
        pipeline
            .process_scene_linear_bayer_with_noise(
                &SceneLinearBayerInput {
                    cfa_f32,
                    width: w,
                    height: h,
                    cfa: BayerCfa::Rggb,
                    cam_to_rec2020: &IDENTITY_3X3,
                    baseline_exposure_gain: 1.0,
                },
                &recovery_recipe,
                None,
                Some(noise),
            )
            .expect("fused scene-linear grade")
    };
    let px_off = (20 * (w as usize) + 20) * 3 + 1;
    let g_unclipped = i32::from(grade_cfa(&cfa_superwhite)[px_off]);
    let g_clamped = i32::from(grade_cfa(&cfa_clamped)[px_off]);
    assert!(
        g_unclipped >= g_clamped + 45,
        "{g_unclipped} vs {g_clamped}"
    );
}

fn assert_tiled_scene_linear_stages_keep_pool_empty(pipeline: &FilmicComputePipeline) {
    let tiny_limit = 8 * 1024_u64;
    let tiled_pregrade = pipeline
        .demosaic_and_deconv_scene_linear_f32_with_limit(
            &vec![0.45_f32; 64 * 64],
            (64, 64, BayerCfa::Rggb),
            &FilmRecipe::default(),
            None,
            None,
            tiny_limit,
        )
        .expect("tiled scene-linear pregrade");
    assert_eq!(pipeline.pooled_command_stream_count(), 0);
    assert!((tiled_pregrade[32 * 64 + 32][1] - 0.45).abs() < 1.0e-3);

    let ca_out = pipeline
        .auto_ca_cfa_f32_with_limit(
            &vec![0.6_f32; 64 * 64],
            (64, 64),
            BayerCfa::Rggb,
            LateralCaPolynomial {
                red_c1_c2: [1.0e-4, 0.0],
                blue_c1_c2: [-1.0e-4, 0.0],
            },
            2 * 1024,
        )
        .expect("tiled auto_ca");
    assert_eq!(pipeline.pooled_command_stream_count(), 0);
    assert!((ca_out[32 * 64 + 32] - 0.6).abs() < 1.0e-3);

    for target in [0.25_f32, 0.75_f32] {
        let cfg = DemosaicRcdConfig::from_recipe_and_noise(
            64,
            64,
            BayerCfa::Rggb,
            &FilmRecipe::default(),
            None,
        );
        let rcd = pipeline
            .demosaic_rcd_f32_with_limit(&vec![target; 64 * 64], &cfg, tiny_limit)
            .expect("tiled rcd");
        assert_eq!(pipeline.pooled_command_stream_count(), 0);
        assert!((rcd[32 * 64 + 32][1] - target).abs() < 1.0e-3);
    }

    let rl_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Raw,
        sharpening: 0.65,
        ..FilmRecipe::default()
    };
    let rl_cfg = CaptureDeconvConfig::from_recipe_and_noise(&rl_recipe, None, 1.0);
    let rl_out = pipeline
        .capture_deconv_rl_f32_with_limit(&vec![[0.4_f32; 3]; 64 * 64], 64, 64, &rl_cfg, tiny_limit)
        .expect("tiled capture_deconv_rl");
    assert_eq!(pipeline.pooled_command_stream_count(), 0);
    assert!((rl_out[32 * 64 + 32][0] - 0.4).abs() < 1.0e-2);
}

#[test]
fn ephemeral_temp_buffer_dispatches_never_poison_command_stream_pool() {
    let pipeline = open_pipeline();
    assert_eq!(pipeline.pooled_command_stream_count(), 0);
    let ds_spec = DownsampleCropOrientSpec {
        src: DownsampleDims::new(32, 32),
        crop: DownsampleCrop::full(DownsampleDims::new(32, 32)),
        dst: DownsampleDims::new(16, 16),
        orientation_tag: ORIENT_TOP_LEFT,
    };

    for target_byte in [32_u8, 128, 220, 64] {
        let val = f32::from(target_byte) / 255.0;
        let src = vec![[val, val * 0.5, 1.0 - val, 1.0]; 32 * 32];
        let rgb = pipeline.gpu_downsample_rgba_f32(&src, ds_spec).expect("ds");
        assert_eq!(pipeline.pooled_command_stream_count(), 0);
        assert!(rgb[0].abs_diff(target_byte) <= 1);
    }

    let small_cfa = vec![0.35_f32; 32 * 32];
    let graded = pipeline
        .process_scene_linear_bayer_with_noise(
            &SceneLinearBayerInput {
                cfa_f32: &small_cfa,
                width: 32,
                height: 32,
                cfa: BayerCfa::Rggb,
                cam_to_rec2020: &IDENTITY_3X3,
                baseline_exposure_gain: 1.0,
            },
            &FilmRecipe::default(),
            None,
            None,
        )
        .expect("small scene-linear bayer");
    assert!(!graded.is_empty() && pipeline.pooled_command_stream_count() == 0);

    let prep_cfg = BayerPrepareHlreconConfig {
        width: 64,
        height: 64,
        cfa: BayerCfa::Rggb,
        phase_black_levels: [0.0; 4],
        phase_white_levels: [4095.0; 4],
        wb_gains_rgb: [1.0; 3],
        kappa_rgb: [1.0; 3],
        opcode_list_2: &[],
        hot_pixel_filter: false,
        highlight_recon: true,
    };
    let strip_out = pipeline
        .prepare_and_hlrecon_bayer_with_limit(&prep_cfg, &vec![2048_u16; 64 * 64], 2 * 1024)
        .expect("strip-tiled prepare_hlrecon");
    assert_eq!(pipeline.pooled_command_stream_count(), 0);
    assert!(strip_out[32 * 64 + 32].is_finite() && strip_out[32 * 64 + 32] > 0.4);

    assert_tiled_scene_linear_stages_keep_pool_empty(&pipeline);

    let warm = pipeline
        .process_rgb(
            &vec![128_u8; 32 * 32 * 3],
            32,
            32,
            &FilmRecipe::default(),
            None,
        )
        .expect("warm pooled stream");
    assert!(!warm.is_empty() && pipeline.pooled_command_stream_count() == 1);
    let inv_warm = pipeline.stream_invalidation_count();
    let ds = pipeline
        .gpu_downsample_rgba_f32(&vec![[0.5, 0.5, 0.5, 1.0]; 32 * 32], ds_spec)
        .expect("ephemeral downsample alongside warm pool");
    assert_eq!(pipeline.pooled_command_stream_count(), 1);
    assert_eq!(pipeline.stream_invalidation_count(), inv_warm);
    assert!(ds[0].abs_diff(128) <= 1);
}

#[test]
fn pooled_command_stream_epoch_rejects_mid_flight_invalidation_and_frame_transform_growth() {
    let pipeline = open_pipeline();

    // (a) Mid-checkout invalidation during 17th LUT upload eviction drops the checked-out stream
    // rather than re-pooling it with stale cached descriptors.
    let luts: Vec<Vec<f32>> = (0..17_u8)
        .map(|idx| {
            let bias = f32::from(idx) * 0.002;
            (0..8_u8)
                .flat_map(|c| {
                    [
                        (f32::from(c & 1) + bias).min(1.0),
                        f32::from((c >> 1) & 1),
                        f32::from((c >> 2) & 1),
                        1.0,
                    ]
                })
                .collect()
        })
        .collect();
    let rgb16 = vec![128_u8; 16 * 16 * 3];
    for lut in &luts[..16] {
        let out = pipeline
            .process_rgb(&rgb16, 16, 16, &FilmRecipe::default(), Some(lut))
            .expect("fill LUT cache");
        assert_eq!(out.len(), rgb16.len());
    }
    assert_eq!(pipeline.pooled_command_stream_count(), 1);
    let inv_before_evict = pipeline.stream_invalidation_count();
    let out17 = pipeline
        .process_rgb(&rgb16, 16, 16, &FilmRecipe::default(), Some(&luts[16]))
        .expect("17th LUT evicts cache mid-checkout");
    assert_eq!(out17.len(), rgb16.len());
    assert!(pipeline.stream_invalidation_count() > inv_before_evict);
    assert_eq!(
        pipeline.pooled_command_stream_count(),
        0,
        "stream checked out before mid-flight invalidation must be dropped on return"
    );
    let out18 = pipeline
        .process_rgb(&rgb16, 16, 16, &FilmRecipe::default(), Some(&luts[16]))
        .expect("steady-state LUT hit re-pools stream");
    assert_eq!(out18.len(), rgb16.len());
    assert_eq!(pipeline.pooled_command_stream_count(), 1);

    // (b) `gpu_frame_transform` scratch growth and oversize drop directly bump `stream_invalidations`.
    let params = NativeVideoGradeParams::default();
    let mut small_rgb = vec![120_u8; 32 * 32 * 3];
    pipeline
        .gpu_grade_rgb_frame_in_place(
            &mut RgbPlaneMut {
                data: &mut small_rgb,
                width: 32,
                height: 32,
            },
            false,
            &params,
            0,
            false,
        )
        .expect("warm small frame_transform scratch");
    let before_tf_grow = pipeline.stream_invalidation_count();
    let mut med_rgb = vec![140_u8; 128 * 128 * 3];
    pipeline
        .gpu_grade_rgb_frame_in_place(
            &mut RgbPlaneMut {
                data: &mut med_rgb,
                width: 128,
                height: 128,
            },
            false,
            &params,
            1,
            false,
        )
        .expect("grow frame_transform scratch");
    assert!(pipeline.stream_invalidation_count() > before_tf_grow);

    let mut oversized = vec![0_u8; 3844 * 2164 * 3];
    pipeline
        .gpu_fill_synthetic_scene_rgb(&mut oversized, 3844, 2164)
        .expect("oversized frame_transform dispatch emptying cache");
    let before_oversize_return = pipeline.stream_invalidation_count();
    pipeline
        .gpu_fill_synthetic_scene_rgb(&mut oversized, 3844, 2164)
        .expect("fresh oversized frame_transform invalidates on drop");
    assert_eq!(
        pipeline.stream_invalidation_count(),
        before_oversize_return + 1
    );
    assert_eq!(pipeline.pooled_command_stream_count(), 0);
    assert!(oversized.iter().any(|&v| v > 0));
    drop(oversized);
}

#[test]
fn pooled_command_stream_invalidation_covers_scratch_buffer_growth() {
    let pipeline = open_pipeline();

    let s1 = pipeline
        .accumulate_2d_scope_counts_rgb8(&vec![180_u8; 32 * 32 * 3], 32, 32)
        .expect("small scopes");
    assert_eq!(s1.vectorscope_counts.iter().sum::<u32>(), 32 * 32);
    let before_scope_grow = pipeline.stream_invalidation_count();
    let s2 = pipeline
        .accumulate_2d_scope_counts_rgb8(&vec![90_u8; 96 * 64 * 3], 96, 64)
        .expect("grown scopes");
    assert!(pipeline.stream_invalidation_count() > before_scope_grow);
    assert_eq!(s2.vectorscope_counts.iter().sum::<u32>(), 96 * 64);

    let vst_cfg = WaveletDenoiseConfig::from_recipe_and_noise(
        &FilmRecipe {
            is_raw: filmic_engine::recipe::RecipeInputDomain::Raw,
            denoise_luma: 0.6,
            denoise_chroma: 0.6,
            ..FilmRecipe::default()
        },
        None,
        None,
        WaveletScaleMode::Full5Scale,
    );
    let _v1 = pipeline
        .denoise_vst_atrous_f32(&vec![[0.3_f32; 3]; 32 * 32], 32, 32, &vst_cfg)
        .expect("small vst");
    let before_vst_grow = pipeline.stream_invalidation_count();
    let v2 = pipeline
        .denoise_vst_atrous_f32(&vec![[0.7_f32; 3]; 80 * 64], 80, 64, &vst_cfg)
        .expect("grown vst");
    assert!(pipeline.stream_invalidation_count() > before_vst_grow);
    assert!((v2[0][0] - 0.7).abs() < 0.05);

    let pyr_cfg = MultiscalePyramidConfig::from_resolved_parts(
        &FilmRecipe {
            clarity: 0.5,
            halation_amount: 0.4,
            ..FilmRecipe::default()
        },
        [1.0, 0.35, 0.15],
        (0.0, 0.0),
        true,
        1.0,
    );
    let _p1 = pipeline
        .apply_multiscale_pyramid_f32(&vec![[0.25_f32; 3]; 32 * 32], 32, 32, &pyr_cfg)
        .expect("small pyramid");
    let before_pyr_grow = pipeline.stream_invalidation_count();
    let p2 = pipeline
        .apply_multiscale_pyramid_f32(&vec![[0.5_f32; 3]; 80 * 64], 80, 64, &pyr_cfg)
        .expect("grown pyramid");
    assert!(pipeline.stream_invalidation_count() > before_pyr_grow);
    assert!(p2[0][0].is_finite() && p2[0][0] > 0.2);
}

#[test]
fn video_develop_session_retains_oversized_gpu_scratch_mid_session_and_trims_on_drop() {
    let _serial = SESSION_RETENTION_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let pipeline = open_pipeline();
    let (w, h) = if pipeline.max_retained_scratch_pixels() <= 640 * 480 {
        (800_u32, 600_u32)
    } else {
        (2112_u32, 2048_u32)
    };
    let pixel_count = (w * h) as usize;
    assert!(pixel_count > pipeline.max_retained_scratch_pixels());
    let plane = vec![[0.18_f32; 3]; pixel_count];
    let mut dst_rgb = vec![0_u8; pixel_count * 3];
    let log_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Raw,
        denoise_luma: 0.5,
        denoise_chroma: 0.5,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };

    assert_eq!(active_scratch_retention_sessions(), 0);
    pipeline
        .process_scene_rec2020_plane_into_with_noise(
            &plane,
            (w, h),
            &log_recipe,
            None,
            None,
            &mut dst_rgb,
        )
        .expect("baseline frame");
    assert_eq!(pipeline.retained_rgb_scratch_max_capacity(), 0);
    assert_eq!(pipeline.retained_vst_scratch_capacity(), 0);

    {
        let guard = pipeline.retain_scratch();
        pipeline
            .process_scene_rec2020_plane_into_with_noise(
                &plane,
                (w, h),
                &log_recipe,
                None,
                None,
                &mut dst_rgb,
            )
            .expect("retained frame 0");
        let warm_invalidations = pipeline.stream_invalidation_count();
        for _frame in 1..3 {
            pipeline
                .process_scene_rec2020_plane_into_with_noise(
                    &plane,
                    (w, h),
                    &log_recipe,
                    None,
                    None,
                    &mut dst_rgb,
                )
                .expect("retained steady-state frame");
            assert_eq!(pipeline.retained_rgb_scratch_max_capacity(), pixel_count);
            assert_eq!(pipeline.retained_vst_scratch_capacity(), pixel_count);
            assert_eq!(pipeline.stream_invalidation_count(), warm_invalidations);
        }
        drop(guard);
    }
    assert_eq!(pipeline.retained_rgb_scratch_max_capacity(), 0);
    assert_eq!(pipeline.retained_vst_scratch_capacity(), 0);

    let rust_session =
        VideoDevelopSession::new("{}", None, NegativeTransfer::Hlg10, 16, 16).expect("session 1");
    assert!(rust_session.retains_gpu_scratch());
    assert_eq!(active_scratch_retention_sessions(), 1);
    // SAFETY: Valid null optional strings; freed once via `filmic_video_develop_end` below.
    let c_session =
        unsafe { filmic_video_develop_begin(ptr::null(), 0, ptr::null(), 0, 1, 16, 16) };
    assert!(!c_session.is_null() && active_scratch_retention_sessions() == 2);

    pipeline
        .process_scene_rec2020_plane_into_with_noise(
            &plane,
            (w, h),
            &log_recipe,
            None,
            None,
            &mut dst_rgb,
        )
        .expect("frame while session active");
    assert_eq!(pipeline.retained_rgb_scratch_max_capacity(), pixel_count);
    drop(rust_session);
    assert!(active_scratch_retention_sessions() == 1 && pipeline.is_scratch_retention_active());
    // SAFETY: `c_session` was returned by `filmic_video_develop_begin` and not yet freed.
    unsafe { filmic_video_develop_end(c_session) };
    assert_eq!(active_scratch_retention_sessions(), 0);
    assert!(!pipeline.is_scratch_retention_active());
    pipeline.trim_scratch_buffers();
    assert_eq!(pipeline.retained_rgb_scratch_max_capacity(), 0);
}

#[test]
fn gainmap_iso_and_camera_metering_async_and_high_pixel_dispatch_match_cpu() {
    let (dev, _label) = shared_compute_device().expect("Vulkan or WGPU device");
    let synth = gainmap_iso::GainMapGpuSynthesizer::new(dev.clone()).expect("compile gainmap");

    // 4096 x 4098 = 16,785,408 px -> 4,196,352 words -> 65,568 workgroups (> 65,535 limit).
    let (big_w, big_h) = (4096_u32, 4098_u32);
    let mut big_rgb = vec![0_u8; (big_w as usize) * (big_h as usize) * 3];
    let tail_row = 4097_usize;
    let tail_base = tail_row * (big_w as usize) * 3;
    for x in 0..(big_w as usize) {
        let v = u8::try_from(180 + (x % 76)).unwrap();
        let off = tail_base + x * 3;
        big_rgb[off..off + 3].copy_from_slice(&[v, v, v]);
    }
    let cfg = gainmap_iso::ShoulderHeadroomConfig {
        downsample_factor: 1,
        ..gainmap_iso::ShoulderHeadroomConfig::with_headroom_stops(1.5)
    };
    let gpu_gm = block_on_ready(synth.synthesize_async(
        &big_rgb,
        big_w,
        big_h,
        gainmap_iso::GainMapGamut::Srgb,
        cfg,
    ))
    .expect("async chunked >16.7 MP gain map")
    .expect("active gain map");
    let cpu_gm = gainmap_iso::synthesize_display_gain_map_simd(
        &big_rgb,
        big_w,
        big_h,
        gainmap_iso::GainMapGamut::Srgb,
        cfg,
    )
    .expect("cpu gain map");
    assert_eq!(gpu_gm.gray8.len(), cpu_gm.gray8.len());
    assert_eq!(gpu_gm.gray8[0], 0);
    let tail_px_start = tail_row * (big_w as usize);
    let max_tail_diff = gpu_gm.gray8[tail_px_start..]
        .iter()
        .zip(&cpu_gm.gray8[tail_px_start..])
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0);
    assert!(max_tail_diff <= 1, "tail row diff {max_tail_diff} > 1 LSB");
    assert!(gpu_gm.gray8[gpu_gm.gray8.len() - 1] > 200);
    drop((big_rgb, gpu_gm, cpu_gm));

    let acc = camera_metering::MeteringGpuAccumulator::new(dev).expect("compile metering");
    let scope_rgb = vec![200_u8; 64 * 48 * 3];
    let counts =
        block_on_ready(acc.accumulate_counts_async(&scope_rgb, 64, 48)).expect("async scopes");
    assert_eq!(counts.vectorscope_counts.iter().sum::<u32>(), 64 * 48);
}
