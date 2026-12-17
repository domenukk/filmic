//! Track S72.2 (`P1.1`–`P1.7`) hot-path latency, zero-clone darkroom, WGSL shader inner-loop
//! optimization, and CPU/SIMD RAW-develop bit/ULP parity verification suite.
//!
//! Covers:
//! - `P1.1`: `GPU_SCOPES_MIN_PIXELS` gate (`64×48` CPU SIMD vs `512×256` GPU parity) & live RGB
//!   `VideoFast` + `Tetrahedral` path (`process_rgb_live_preview_into`).
//! - `P1.2`: Zero-clone borrowed darkroom scrubbing (`grade_dng_preview_session`, single-submission
//!   fused GPU `process_scene_rec2020_with_vst_and_noise`, and borrowed
//!   `process_display_rec2020_plane_into_with_noise`).
//! - `P1.4`: Zero-clone DNG packaging (`develop_dng_bytes` + `inspect_raw_dng_bytes`) and
//!   in-place Display P3 4096-entry OETF LUT accuracy + `develop_imported_photo_bytes`.
//! - `P1.5`: SDR video direct linear path (skipping identity `AP1 <-> ACEScct/HLG` round-trip)
//!   and 256-entry CPU decode LUT parity vs GPU `OP_VIDEO_GRADE_RGB`.
//! - `P1.6`: WGSL workgroup hoisting (Brown-Conrady auto-crop `sc`, grain params, `ev_gain`,
//!   `awb_gain`), gated `AgX` highlight compression, hoisted PCHIP Hermite basis + constant `4u`,
//!   `20×12` LDS tile in `bayer_prepare_and_hlrecon` Pass 0, and `SRGB8_TO_LINEAR[256]` LUT in
//!   `preview_downsample`.
//! - `P1.7`: Staged per-band DPC+GIC in `demosaic_rcd`, reusable row scratch + separable `17+17`
//!   clip distance transform in `deconv_rl`, and parallel + `f32x8` `convolve_b3_same_3ch` in
//!   `color_science::multiscale_pyramid`.

use std::sync::{Arc, OnceLock, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use filmic_engine::{
    api::{
        BleachBypassMode, close_dng_preview_session, develop_dng_bytes, develop_rgb_image,
        export_synthetic_raw_dng, grade_dng_preview_session, inspect_raw_dng_bytes,
        open_dng_preview_session,
    },
    capture::{
        develop::{OutputGeometry, develop_imported_photo_bytes},
        exif_xmp::extract_recipe_from_photo_xmp,
    },
    color_science::{
        DISPLAY_P3_ICC_PROFILE, MultiscalePyramidConfig, MultiscalePyramidDomain, OutputColorSpace,
        apply_multiscale_pyramid_cpu, iec_61966_2_1_oetf,
    },
    constants::{
        GPU_SCOPES_MIN_PIXELS, LIVE_PREVIEW_GRADED_ONLY_QUALITY, LIVE_PREVIEW_NO_JPEG_QUALITY,
        OETF_LUT_4096_LEN, OETF_LUT_4096_MAX_IDX_F32, RGB_CHANNELS, SRGB_LINEAR_CUT,
        SRGB_LINEAR_SLOPE, U8_MAX_F32, U8_MODULUS,
    },
    cpu_reference::{
        WaveletDenoiseConfig, WaveletDenoiseRecipeExt, WaveletScaleMode,
        cpu_denoise_vst_atrous_in_place,
        cpu_grade_display_rec2020_plane_owned_with_noise_reference, cpu_grade_rgb_reference,
        cpu_grade_scene_rec2020_plane_owned_with_noise_reference,
    },
    gpu_compute_kernels::{
        DownsampleCrop, DownsampleCropOrientSpec, DownsampleDims, FilmicComputePipeline,
        ORIENT_BOTTOM_RIGHT, ORIENT_RIGHT_TOP, ORIENT_TOP_LEFT, cpu_downsample_rgb8_to_rgb8,
    },
    native_video_bridge::{
        NativeVideoGradeParams, grade_rgb_frame_in_place_cpu, grade_rgb_frame_with_recipe_in_place,
    },
    pipeline::{
        cfa::BayerCfa,
        dng_opcode::{DngGainMapOpcode, DngNoiseModel},
        grading::shared_compute_device,
        raw::{
            BayerPrepareHlreconConfig, CaptureDeconvConfig, DemosaicRcdConfig,
            cpu_capture_deconv_rl, cpu_prepare_and_hlrecon_bayer, cpu_rcd_demosaic_bayer_f32,
        },
    },
    presets::{FilmStockId, resolve_active_lut},
    recipe::{FilmRecipe, LensCorrectionMode, MonitoringOverlays, RecipeInputDomain, TonemapMode},
    scopes::{
        AwbAlgorithm, SyntheticScenePreset, compute_2d_scopes_rgb8_simd, compute_frame_scopes,
    },
    yuv_preview::RgbPlaneMut,
};

const EXPECTED_GPU_SCOPES_MIN_PIXELS: usize = 131_072;
const VIEWFINDER_SCOPE_W: u32 = 64;
const VIEWFINDER_SCOPE_H: u32 = 48;
const GPU_SCOPE_W: u32 = 512;
const GPU_SCOPE_H: u32 = 256;
const SCOPE_BIN_MAX_DIFF: f32 = 1.0e-4;

const GRADE_W: u32 = 64;
const GRADE_H: u32 = 48;
const VIDEO_W: u32 = 64;
const VIDEO_H: u32 = 48;
const PYRAMID_W: u32 = 96;
const PYRAMID_H: u32 = 64;
const DOWNSAMPLE_SRC_W: u32 = 96;
const DOWNSAMPLE_SRC_H: u32 = 64;
const DOWNSAMPLE_DST_W: u32 = 32;
const DOWNSAMPLE_DST_H: u32 = 24;
const RAW_W: u32 = 64;
const RAW_H: u32 = 48;
const DECONV_W: u32 = 64;
const DECONV_H: u32 = 48;

const TEST_ISO_LOW: u32 = 200;
const TEST_ISO_HIGH: u32 = 1_600;
const TEST_SHUTTER_DENOM: f32 = 125.0;
const TEST_FOCUS_M: f32 = 2.0;
const TEST_JPEG_QUALITY: u8 = 90;
const TEST_LONG_EDGE: u32 = 256;

const HASH_MUL_R: usize = 37;
const HASH_MUL_G: usize = 73;
const HASH_MUL_B: usize = 137;
const HASH_ADD_G: usize = 19;
const HASH_ADD_B: usize = 53;

const MAX_STRICT_LSB: u8 = 2;
const MAX_VIDEO_LSB: u8 = 1;
const MAX_VIDEO_FAST_LSB: u8 = 6;
const MAX_VIDEO_FAST_MEAN_LSB: f64 = 1.5;
const MAX_FLOAT_PARITY_TOL: f32 = 2.0e-4;
const MAX_OETF_LUT_ERR: f32 = 2.0e-5;
const OETF_SAMPLE_STEPS: usize = 16_384;

const TEST_EV_BOOST: f32 = 0.85;
const TEST_TEMP_WARM_K: f32 = 7_200.0;
const TEST_TINT_MAGENTA: f32 = 28.0;
const TEST_DISTORTION_K1: f32 = -0.22;
const TEST_DISTORTION_K2: f32 = 0.08;
const TEST_GRAIN_AMT: f32 = 0.55;
const TEST_GRAIN_SEED: f32 = 42.0;
const TEST_BLEACH_INTENSITY: f32 = 0.65;
const TEST_DENOISE_LUMA: f32 = 0.35;
const TEST_DENOISE_CHROMA: f32 = 0.45;
const TEST_DPC_THRESH: f32 = 0.05;
const TEST_GIC_THRESH: f32 = 0.012;
const TEST_RL_SIGMA: f32 = 0.72;
const TEST_RL_STRENGTH: f32 = 0.80;
const TEST_RL_NOISE_A: f32 = 0.000_25;
const TEST_RL_NOISE_B: f32 = 0.000_04;
const TEST_CLIP_SPECULAR: f32 = 1.45;
const TEST_LTM_STRENGTH: f32 = 0.45;
const TEST_CLARITY: f32 = 0.35;
const TEST_HALATION: f32 = 0.40;
const TEST_PEAKING_SENSITIVITY: f32 = 0.85;
const TEST_HIGHLIGHT_CLIP_U8: u8 = 255;
const TEST_SHADOW_EDGE_U8: u8 = 8;
const TEST_EDGE_BAR_WIDTH: usize = 6;
const U16_FULL_SCALE: f32 = 65_535.0;
const HOT_PIXEL_CODE: u16 = 58_000;
const CLIP_PIXEL_CODE: u16 = 65_535;
const VIDEO_FRAME_SEED: i32 = 1_337;

fn shared_pipeline() -> Arc<FilmicComputePipeline> {
    static PIPELINE: OnceLock<Arc<FilmicComputePipeline>> = OnceLock::new();
    Arc::clone(PIPELINE.get_or_init(|| {
        let (device, _) = shared_compute_device().expect("Vulkan or WGPU test device must open");
        Arc::new(FilmicComputePipeline::new(device).expect("FilmicComputePipeline::new"))
    }))
}

/// Coordinates tests that enter `PhotoDevelopmentGuard` (shared read lock) against
/// live-preview parity tests asserting zero-LSB determinism across two consecutive
/// `LIVE_PREVIEW_GRADED_ONLY_QUALITY` calls (exclusive write lock so
/// `workload_priority::active_photo_development_count()` cannot flap mid-pair).
static PHOTO_DEV_CONCURRENCY_LOCK: RwLock<()> = RwLock::new(());

fn photo_dev_read_guard() -> RwLockReadGuard<'static, ()> {
    PHOTO_DEV_CONCURRENCY_LOCK
        .read()
        .unwrap_or_else(PoisonError::into_inner)
}

fn photo_dev_write_guard() -> RwLockWriteGuard<'static, ()> {
    PHOTO_DEV_CONCURRENCY_LOCK
        .write()
        .unwrap_or_else(PoisonError::into_inner)
}

fn synthetic_rgb8_gradient(width: u32, height: u32) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let mut out = vec![0_u8; w * h * RGB_CHANNELS];
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * RGB_CHANNELS;
            out[idx] = u8::try_from((x * HASH_MUL_R + y * 5) % U8_MODULUS).unwrap_or(0);
            out[idx + 1] =
                u8::try_from((y * HASH_MUL_G + x * 3 + HASH_ADD_G) % U8_MODULUS).unwrap_or(0);
            out[idx + 2] =
                u8::try_from(((x + y) * HASH_MUL_B + HASH_ADD_B) % U8_MODULUS).unwrap_or(0);
        }
    }
    out
}

fn synthetic_linear_plane(width: u32, height: u32, peak: f32) -> Vec<[f32; RGB_CHANNELS]> {
    let cols = width as usize;
    let rows = height as usize;
    let mut plane = Vec::with_capacity(cols * rows);
    let max_x = f32::from(u16::try_from(cols.saturating_sub(1).max(1)).expect("bounded width"));
    let max_y = f32::from(u16::try_from(rows.saturating_sub(1).max(1)).expect("bounded height"));
    for row in 0..rows {
        let norm_y = f32::from(u16::try_from(row).expect("bounded row")) / max_y;
        for col in 0..cols {
            let norm_x = f32::from(u16::try_from(col).expect("bounded col")) / max_x;
            let checker = if ((col / 4) + (row / 4)) % 2 == 0 {
                0.08
            } else {
                0.0
            };
            let red = (0.04 + 0.75 * norm_x + checker) * peak;
            let green = (0.05 + 0.65 * norm_y + 0.5 * checker) * peak;
            let blue = (0.06 + 0.60 * (1.0 - norm_x * 0.5) * (0.4 + 0.6 * norm_y)) * peak;
            plane.push([red, green, blue]);
        }
    }
    plane
}

fn rgb_lsb_stats(a: &[u8], b: &[u8]) -> (u8, f64) {
    assert_eq!(a.len(), b.len());
    let mut max_d = 0_u8;
    let mut sum_d = 0_u32;
    for (&lhs, &rhs) in a.iter().zip(b.iter()) {
        let d = lhs.abs_diff(rhs);
        max_d = max_d.max(d);
        sum_d = sum_d.saturating_add(u32::from(d));
    }
    let denom = f64::from(u32::try_from(a.len().max(1)).expect("bounded buffer len"));
    let mean = f64::from(sum_d) / denom;
    (max_d, mean)
}

#[test]
fn p1_1_scopes_threshold_and_gpu_cpu_parity() {
    assert_eq!(GPU_SCOPES_MIN_PIXELS, EXPECTED_GPU_SCOPES_MIN_PIXELS);

    let small_rgb = synthetic_rgb8_gradient(VIEWFINDER_SCOPE_W, VIEWFINDER_SCOPE_H);
    assert!(
        (VIEWFINDER_SCOPE_W as usize) * (VIEWFINDER_SCOPE_H as usize) < GPU_SCOPES_MIN_PIXELS,
        "64x48 viewfinder thumbnail must stay below GPU_SCOPES_MIN_PIXELS"
    );
    let scopes = compute_frame_scopes(
        &small_rgb,
        VIEWFINDER_SCOPE_W,
        VIEWFINDER_SCOPE_H,
        AwbAlgorithm::WeightedGrayWorld,
    )
    .expect("compute_frame_scopes on 64x48");
    let expected_simd =
        compute_2d_scopes_rgb8_simd(&small_rgb, VIEWFINDER_SCOPE_W, VIEWFINDER_SCOPE_H);
    assert_eq!(scopes.vectorscope_bins, expected_simd.vectorscope_bins);
    assert_eq!(scopes.rgb_parade_bins, expected_simd.rgb_parade_bins);

    let large_rgb = synthetic_rgb8_gradient(GPU_SCOPE_W, GPU_SCOPE_H);
    assert!(
        (GPU_SCOPE_W as usize) * (GPU_SCOPE_H as usize) >= GPU_SCOPES_MIN_PIXELS,
        "512x256 frame must satisfy GPU_SCOPES_MIN_PIXELS"
    );
    let pipeline = shared_pipeline();
    let gpu_bins = pipeline
        .accumulate_2d_scopes_rgb8(&large_rgb, GPU_SCOPE_W, GPU_SCOPE_H)
        .expect("GPU accumulate_2d_scopes_rgb8");
    let cpu_bins = compute_2d_scopes_rgb8_simd(&large_rgb, GPU_SCOPE_W, GPU_SCOPE_H);
    let max_vec_diff = gpu_bins
        .vectorscope_bins
        .iter()
        .zip(&cpu_bins.vectorscope_bins)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    let max_par_diff = gpu_bins
        .rgb_parade_bins
        .iter()
        .zip(&cpu_bins.rgb_parade_bins)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_vec_diff <= SCOPE_BIN_MAX_DIFF && max_par_diff <= SCOPE_BIN_MAX_DIFF,
        "GPU vs CPU 2D scopes mismatch: vec={max_vec_diff}, parade={max_par_diff}"
    );
    println!(
        "[P1.1 scopes] 512x256 GPU vs CPU max_vec_diff={max_vec_diff:.2e}, max_parade_diff={max_par_diff:.2e}"
    );
}

#[test]
fn p1_1_live_preview_rgb_video_fast_and_tetrahedral_parity() {
    let rgb = synthetic_rgb8_gradient(GRADE_W, GRADE_H);
    let recipe = FilmRecipe {
        is_raw: RecipeInputDomain::Rgb,
        film_stock: Some(FilmStockId::Golden200),
        exposure_compensation: 0.35,
        contrast: 1.08,
        saturation: 1.12,
        denoise_chroma: 0.20,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let lut = resolve_active_lut(Some(FilmStockId::Golden200)).map(|l| l.floats);
    let lut_slice = lut.as_deref().map(Vec::as_slice);
    let pipeline = shared_pipeline();

    let mut live_dst = vec![u8::MAX; rgb.len()];
    pipeline
        .process_rgb_live_preview_into(&rgb, &mut live_dst, GRADE_W, GRADE_H, &recipe, lut_slice)
        .expect("process_rgb_live_preview_into");
    let capture_out = pipeline
        .process_rgb(&rgb, GRADE_W, GRADE_H, &recipe, lut_slice)
        .expect("process_rgb capture");
    let (max_lsb, mean_lsb) = rgb_lsb_stats(&live_dst, &capture_out);
    assert!(
        max_lsb <= MAX_VIDEO_FAST_LSB && mean_lsb <= MAX_VIDEO_FAST_MEAN_LSB,
        "VideoFast+Tetrahedral vs CaptureSpecialized+PCHIP drifted: max={max_lsb}, mean={mean_lsb:.3}"
    );
    println!(
        "[P1.1 VideoFast] live_preview_into vs CaptureSpecialized: max_lsb={max_lsb}, mean_lsb={mean_lsb:.4}"
    );

    let preview_res = develop_rgb_image(
        rgb.clone(),
        GRADE_W,
        GRADE_H,
        recipe.clone(),
        Some(FilmStockId::Golden200),
        LIVE_PREVIEW_GRADED_ONLY_QUALITY,
    )
    .expect("live preview develop_rgb_image");
    assert!(preview_res.preview_bmp_bytes.starts_with(b"BM"));
    assert_eq!(preview_res.jpeg_bytes, Vec::<u8>::new());

    let still_res = {
        let _photo_dev_guard = photo_dev_read_guard();
        develop_rgb_image(
            rgb,
            GRADE_W,
            GRADE_H,
            recipe,
            Some(FilmStockId::Golden200),
            TEST_JPEG_QUALITY,
        )
        .expect("still capture develop_rgb_image")
    };
    assert!(still_res.jpeg_bytes.starts_with(&[0xFF, 0xD8]));
}

#[test]
fn p1_2_darkroom_fused_vst_and_borrowed_wide_gamut_parity() {
    let plane = synthetic_linear_plane(GRADE_W, GRADE_H, 1.15);
    let noise = Some(DngNoiseModel::from_iso(TEST_ISO_HIGH));
    let recipe = FilmRecipe {
        is_raw: RecipeInputDomain::Raw,
        film_stock: Some(FilmStockId::Golden200),
        exposure_compensation: 0.40,
        denoise_luma: TEST_DENOISE_LUMA,
        denoise_chroma: TEST_DENOISE_CHROMA,
        ..FilmRecipe::default()
    };
    let lut = resolve_active_lut(Some(FilmStockId::Golden200)).map(|l| l.floats);
    let lut_slice = lut.as_deref().map(Vec::as_slice);
    let pipeline = shared_pipeline();

    let gpu_fused = pipeline
        .process_scene_rec2020_with_vst_and_noise(
            &plane,
            (GRADE_W, GRADE_H),
            &recipe,
            lut_slice,
            noise,
            WaveletScaleMode::Preview3Scale,
        )
        .expect("GPU fused process_scene_rec2020_with_vst_and_noise");

    let vst_cfg = WaveletDenoiseConfig::from_recipe_and_noise(
        &recipe,
        noise,
        Some(FilmStockId::Golden200),
        WaveletScaleMode::Preview3Scale,
    );
    assert!(vst_cfg.is_active());
    let mut cpu_plane = plane.clone();
    cpu_denoise_vst_atrous_in_place(&mut cpu_plane, GRADE_W, GRADE_H, &vst_cfg);
    let post_vst = FilmRecipe {
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        ..recipe.clone()
    };
    let cpu_ref = cpu_grade_scene_rec2020_plane_owned_with_noise_reference(
        cpu_plane,
        GRADE_W,
        GRADE_H,
        &post_vst,
        Some(FilmStockId::Golden200),
        noise,
    );
    let (max_lsb, mean_lsb) = rgb_lsb_stats(&gpu_fused, &cpu_ref);
    assert!(
        max_lsb <= MAX_STRICT_LSB,
        "Fused GPU Preview3Scale VST+grade vs CPU mismatch: max={max_lsb}, mean={mean_lsb:.3}"
    );
    println!(
        "[P1.2 fused VST] GPU Preview3Scale vs CPU: max_lsb={max_lsb}, mean_lsb={mean_lsb:.4}"
    );
}

#[test]
fn p1_2_borrowed_wide_gamut_and_dng_preview_session_parity() {
    let plane = synthetic_linear_plane(GRADE_W, GRADE_H, 1.15);
    let lut = resolve_active_lut(Some(FilmStockId::Golden200)).map(|l| l.floats);
    let lut_slice = lut.as_deref().map(Vec::as_slice);
    let pipeline = shared_pipeline();

    // Borrowed Display-Rec.2020 into reusable scratch matches allocating variant bit-for-bit.
    let disp_plane: Vec<[f32; RGB_CHANNELS]> =
        plane.iter().map(|px| px.map(iec_61966_2_1_oetf)).collect();
    let disp_recipe = FilmRecipe {
        is_raw: RecipeInputDomain::Rgb,
        color_space: OutputColorSpace::DisplayP3,
        film_stock: Some(FilmStockId::Golden200),
        ..FilmRecipe::default()
    };
    let mut disp_into = vec![u8::MAX; (GRADE_W * GRADE_H) as usize * RGB_CHANNELS];
    pipeline
        .process_display_rec2020_plane_into_with_noise(
            &disp_plane,
            (GRADE_W, GRADE_H),
            &disp_recipe,
            lut_slice,
            None,
            &mut disp_into,
        )
        .expect("GPU process_display_rec2020_plane_into_with_noise");
    let disp_alloc = pipeline
        .process_display_rec2020_plane_with_noise(
            &disp_plane,
            GRADE_W,
            GRADE_H,
            &disp_recipe,
            lut_slice,
            None,
        )
        .expect("GPU process_display_rec2020_plane_with_noise");
    assert_eq!(disp_into, disp_alloc);
    let disp_cpu = cpu_grade_display_rec2020_plane_owned_with_noise_reference(
        disp_plane,
        GRADE_W,
        GRADE_H,
        &disp_recipe,
        Some(FilmStockId::Golden200),
        None,
    );
    let (disp_max, disp_mean) = rgb_lsb_stats(&disp_into, &disp_cpu);
    assert!(
        disp_max <= MAX_STRICT_LSB,
        "DisplayRec2020 max_lsb={disp_max}"
    );
    println!(
        "[P1.2 DisplayRec2020] GPU borrowed_into vs alloc=0 LSB; vs CPU: max_lsb={disp_max}, mean_lsb={disp_mean:.4}"
    );

    // DNG preview session exercises zero-clone borrowed scrubbing across ticks.
    let session_recipe = FilmRecipe {
        is_raw: RecipeInputDomain::Raw,
        film_stock: Some(FilmStockId::Golden200),
        exposure_compensation: 0.40,
        denoise_luma: TEST_DENOISE_LUMA,
        denoise_chroma: TEST_DENOISE_CHROMA,
        ..FilmRecipe::default()
    };
    let dng = export_synthetic_raw_dng(
        SyntheticScenePreset::ColorCheckerStudio,
        RAW_W,
        RAW_H,
        TEST_ISO_HIGH,
        1.0_f32 / TEST_SHUTTER_DENOM,
        TEST_FOCUS_M,
    )
    .expect("synthetic DNG");
    let info = open_dng_preview_session(dng, TEST_LONG_EDGE, session_recipe.clone())
        .expect("open session");
    let tick1 = grade_dng_preview_session(
        info.session_id,
        session_recipe,
        Some(FilmStockId::Golden200),
        LIVE_PREVIEW_NO_JPEG_QUALITY,
    )
    .expect("grade tick1");
    assert!(tick1.preview_bmp_bytes.starts_with(b"BM"));
    assert!(tick1.ungraded_bmp_bytes.starts_with(b"BM"));
    assert!(close_dng_preview_session(info.session_id));
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 4095.0] OETF LUT index fits losslessly in usize and u16"
)]
fn eval_oetf_lut_4096_for_test(lin: f32, lut: &[f32; OETF_LUT_4096_LEN]) -> f32 {
    if lin <= SRGB_LINEAR_CUT {
        (lin * SRGB_LINEAR_SLOPE).clamp(0.0, 1.0)
    } else {
        let scaled = lin * OETF_LUT_4096_MAX_IDX_F32;
        let i0 = (scaled.floor() as usize).min(OETF_LUT_4096_LEN - 2);
        let t = scaled - f32::from(u16::try_from(i0).expect("4096 LUT index fits u16"));
        lut[i0] + (lut[i0 + 1] - lut[i0]) * t
    }
}

#[test]
fn p1_4_oetf_lut_accuracy_display_p3_import_and_dng_export() {
    let lut = img_codecs::srgb_linear_to_f32_lut_4096();
    let sample_denom = f32::from(u16::try_from(OETF_SAMPLE_STEPS).expect("sample steps fit u16"));
    let mut max_err = 0.0_f32;
    for step in 0..=OETF_SAMPLE_STEPS {
        let lin = f32::from(u16::try_from(step).expect("step fits u16")) / sample_denom;
        let exact = iec_61966_2_1_oetf(lin);
        let approx = eval_oetf_lut_4096_for_test(lin, lut);
        max_err = max_err.max((exact - approx).abs());
    }
    assert!(
        max_err <= MAX_OETF_LUT_ERR,
        "4096-entry OETF LUT max error {max_err} exceeded {MAX_OETF_LUT_ERR}"
    );
    println!(
        "[P1.4 OETF LUT] 4096-entry interpolated vs exact powf: max_err={max_err:.2e} ({:.4} 8-bit LSB)",
        max_err * U8_MAX_F32
    );

    // Build a Display P3 PNG with embedded ICC profile and develop through imported_photo.rs.
    let rgb = synthetic_rgb8_gradient(GRADE_W, GRADE_H);
    let mut png_bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut png_bytes, GRADE_W, GRADE_H);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().expect("png header");
        let mut iccp = Vec::from(b"Display P3\0\0".as_slice());
        {
            use std::io::Write as _;
            let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
            z.write_all(DISPLAY_P3_ICC_PROFILE).expect("zlib write");
            iccp.extend_from_slice(&z.finish().expect("zlib finish"));
        }
        writer
            .write_chunk(png::chunk::iCCP, &iccp)
            .expect("write iCCP");
        writer.write_image_data(&rgb).expect("write PNG body");
    }
    let p3_recipe = FilmRecipe {
        color_space: OutputColorSpace::DisplayP3,
        film_stock: Some(FilmStockId::Golden200),
        ..FilmRecipe::default()
    };
    let dev = develop_imported_photo_bytes(
        &png_bytes,
        &p3_recipe,
        Some(FilmStockId::Golden200),
        OutputGeometry::Stored,
    )
    .expect("develop Display P3 PNG");
    assert_eq!((dev.graded.width, dev.graded.height), (GRADE_W, GRADE_H));
    assert_eq!(dev.graded.pixels.len(), rgb.len());

    // DNG export moves target.dng_bytes cleanly and round-trips through inspect_raw_dng_bytes.
    let dng = export_synthetic_raw_dng(
        SyntheticScenePreset::ColorCheckerStudio,
        RAW_W,
        RAW_H,
        TEST_ISO_LOW,
        1.0_f32 / TEST_SHUTTER_DENOM,
        TEST_FOCUS_M,
    )
    .expect("synthetic DNG");
    let out = {
        let _photo_dev_guard = photo_dev_read_guard();
        develop_dng_bytes(
            dng,
            p3_recipe,
            Some(FilmStockId::Golden200),
            TEST_JPEG_QUALITY,
        )
        .expect("develop_dng_bytes")
    };
    let archived = out.dng_bytes.expect("moved DNG bytes preserved");
    let meta = inspect_raw_dng_bytes(archived.clone()).expect("inspect moved DNG");
    assert_eq!((meta.width, meta.height), (RAW_W, RAW_H));
    let xmp_recipe = extract_recipe_from_photo_xmp(&archived).expect("XMP recipe stamped");
    assert_eq!(xmp_recipe.film_stock, Some(FilmStockId::Golden200));
}

#[test]
fn p1_5_sdr_video_direct_linear_gpu_cpu_parity() {
    let base_rgb = synthetic_rgb8_gradient(VIDEO_W, VIDEO_H);
    let params = NativeVideoGradeParams {
        exposure_ev: 0.45,
        contrast: 1.12,
        warmth: 0.22,
        tint: -0.15,
        saturation: 1.18,
        highlight_rolloff: 0.14,
        shadow_lift: 0.04,
        grain_amount: 0.12,
    };
    let pipeline = shared_pipeline();

    // SDR mode (`is_already_log = false`): `is_hlg = false` and `is_hlg = true` must be 0-LSB
    // identical now that the algebraic identity AP1 <-> ACEScct/HLG round-trip is skipped.
    let mut sdr_cpu_aces = base_rgb.clone();
    let mut sdr_cpu_hlg = base_rgb.clone();
    assert!(grade_rgb_frame_in_place_cpu(
        &mut sdr_cpu_aces,
        VIDEO_W,
        VIDEO_H,
        false,
        &params,
        VIDEO_FRAME_SEED,
        false,
    ));
    assert!(grade_rgb_frame_in_place_cpu(
        &mut sdr_cpu_hlg,
        VIDEO_W,
        VIDEO_H,
        true,
        &params,
        VIDEO_FRAME_SEED,
        false,
    ));
    assert_eq!(
        sdr_cpu_aces, sdr_cpu_hlg,
        "SDR direct linear path must be invariant to is_hlg flag"
    );

    let mut sdr_gpu = base_rgb;
    pipeline
        .gpu_grade_rgb_frame_in_place(
            &mut RgbPlaneMut {
                data: &mut sdr_gpu,
                width: VIDEO_W,
                height: VIDEO_H,
            },
            false,
            &params,
            VIDEO_FRAME_SEED,
            false,
        )
        .expect("GPU SDR video grade");
    let (sdr_max, sdr_mean) = rgb_lsb_stats(&sdr_gpu, &sdr_cpu_aces);
    assert!(
        sdr_max <= MAX_VIDEO_LSB,
        "SDR GPU vs CPU mismatch: max={sdr_max}, mean={sdr_mean:.4}"
    );
    println!(
        "[P1.5 SDR video] direct linear GPU vs CPU: max_lsb={sdr_max}, mean_lsb={sdr_mean:.4}, is_hlg_diff=0"
    );
}

#[test]
fn p1_5_log_video_256_lut_gpu_cpu_parity() {
    let base_rgb = synthetic_rgb8_gradient(VIDEO_W, VIDEO_H);
    let recipe = FilmRecipe {
        exposure_compensation: 0.40,
        contrast: 1.10,
        temperature: TEST_TEMP_WARM_K,
        tint: TEST_TINT_MAGENTA,
        saturation: 1.15,
        tonemap_mode: TonemapMode::AgX,
        hd_gamma: 1.08,
        vignette_amount: 0.20,
        grain_amount: 0.10,
        ..FilmRecipe::default()
    };
    let pipeline = shared_pipeline();

    let params = NativeVideoGradeParams::from_recipe(&recipe);
    for is_hlg in [false, true] {
        let mut cpu_out = base_rgb.clone();
        let mut gpu_out = base_rgb.clone();
        assert!(grade_rgb_frame_in_place_cpu(
            &mut cpu_out,
            VIDEO_W,
            VIDEO_H,
            is_hlg,
            &params,
            VIDEO_FRAME_SEED,
            true,
        ));
        pipeline
            .gpu_grade_rgb_frame_in_place(
                &mut RgbPlaneMut {
                    data: &mut gpu_out,
                    width: VIDEO_W,
                    height: VIDEO_H,
                },
                is_hlg,
                &params,
                VIDEO_FRAME_SEED,
                true,
            )
            .expect("GPU log video grade");
        let (max_d, mean_d) = rgb_lsb_stats(&gpu_out, &cpu_out);
        assert!(
            max_d <= MAX_VIDEO_LSB,
            "Log (is_hlg={is_hlg}) GPU vs CPU mismatch: max={max_d}, mean={mean_d:.4}"
        );
        let mut full_log = base_rgb.clone();
        assert!(grade_rgb_frame_with_recipe_in_place(
            &mut full_log,
            VIDEO_W,
            VIDEO_H,
            is_hlg,
            true,
            &recipe,
            VIDEO_FRAME_SEED,
        ));
        assert_ne!(full_log, base_rgb);
        println!(
            "[P1.5 Log video] is_hlg={is_hlg} GPU vs CPU 256-LUT: max_lsb={max_d}, mean_lsb={mean_d:.4}"
        );
    }
}

#[test]
fn p1_6_film_grade_workgroup_hoisting_agx_gate_and_pchip_parity() {
    let rgb = synthetic_rgb8_gradient(GRADE_W, GRADE_H);
    let pipeline = shared_pipeline();
    let lut = resolve_active_lut(Some(FilmStockId::Golden200)).map(|l| l.floats);
    let lut_slice = lut.as_deref().map(Vec::as_slice);

    // Exercises: Brown-Conrady auto-crop sc, ev_gain, heuristic AWB gain, bleach-bypass-boosted
    // 3-layer grain, PCHIP Hermite hoisted LUT, and gated AgX highlight compression across
    // multiple tonemap modes.
    for tonemap_mode in [TonemapMode::AgX, TonemapMode::Sigmoid, TonemapMode::Aces] {
        let recipe = FilmRecipe {
            is_raw: RecipeInputDomain::Rgb,
            film_stock: Some(FilmStockId::Golden200),
            exposure_compensation: TEST_EV_BOOST,
            temperature: TEST_TEMP_WARM_K,
            tint: TEST_TINT_MAGENTA,
            lens_distortion_amount: TEST_DISTORTION_K1,
            lens_distortion_k2: TEST_DISTORTION_K2,
            lens_correction: LensCorrectionMode::Auto,
            tonemap_mode,
            bleach_bypass_mode: BleachBypassMode::Moderate50,
            bleach_bypass_intensity: TEST_BLEACH_INTENSITY,
            grain_amount: TEST_GRAIN_AMT,
            time: TEST_GRAIN_SEED,
            ..FilmRecipe::default()
        };
        let gpu = pipeline
            .process_rgb(&rgb, GRADE_W, GRADE_H, &recipe, lut_slice)
            .expect("GPU process_rgb with hoisted uniforms + PCHIP");
        let cpu = cpu_grade_rgb_reference(
            &rgb,
            GRADE_W,
            GRADE_H,
            &recipe,
            Some(FilmStockId::Golden200),
        );
        let (max_lsb, mean_lsb) = rgb_lsb_stats(&gpu, &cpu);
        assert!(
            max_lsb <= MAX_STRICT_LSB,
            "film_grade_image ({tonemap_mode:?}) GPU vs CPU mismatch: max={max_lsb}, mean={mean_lsb:.4}"
        );
        println!(
            "[P1.6 film_grade] tonemap={tonemap_mode:?} hoisted+PCHIP GPU vs CPU: max_lsb={max_lsb}, mean_lsb={mean_lsb:.4}"
        );
    }
}

#[test]
fn p1_6_bayer_prepare_pass0_lds_and_preview_downsample_lut_parity() {
    let pipeline = shared_pipeline();

    // 1. bayer_prepare_and_hlrecon Pass 0 (20x12 LDS tile + GainMap + hot pixels + clipped peak).
    let w = RAW_W as usize;
    let h = RAW_H as usize;
    let mut samples = vec![0_u16; w * h];
    for y in 0..h {
        for x in 0..w {
            let base = 2_400 + ((x * 280 + y * 190) % 14_000);
            samples[y * w + x] = u16::try_from(base).unwrap_or(u16::MAX);
        }
    }
    // Inject isolated hot pixels on interior, edge, and corner + a clipped highlight patch.
    samples[0] = HOT_PIXEL_CODE;
    samples[17 * w + 15] = HOT_PIXEL_CODE;
    samples[(h - 1) * w + (w - 1)] = HOT_PIXEL_CODE;
    for y in 20..26 {
        for x in 24..30 {
            samples[y * w + x] = CLIP_PIXEL_CODE;
        }
    }
    let gain_map = DngGainMapOpcode {
        top: 0,
        left: 0,
        bottom: h,
        right: w,
        plane: 0,
        planes: 1,
        row_pitch: 1,
        col_pitch: 1,
        points_v: 2,
        points_h: 2,
        map_spacing_v: 1.0,
        map_spacing_h: 1.0,
        map_origin_v: 0.0,
        map_origin_h: 0.0,
        map_planes: 1,
        gains: vec![1.0, 1.12, 1.08, 1.24],
    };
    let opcodes = [gain_map];
    let prep_cfg = BayerPrepareHlreconConfig {
        width: w,
        height: h,
        cfa: BayerCfa::Rggb,
        phase_black_levels: [64.0, 64.0, 64.0, 64.0],
        phase_white_levels: [U16_FULL_SCALE; 4],
        wb_gains_rgb: [1.35, 1.00, 1.22],
        kappa_rgb: [1.0, 1.0, 1.0],
        opcode_list_2: &opcodes,
        hot_pixel_filter: true,
        highlight_recon: true,
    };
    let gpu_cfa = pipeline
        .prepare_and_hlrecon_bayer(&prep_cfg, &samples)
        .expect("GPU prepare_and_hlrecon_bayer");
    let cpu_cfa = cpu_prepare_and_hlrecon_bayer(&prep_cfg, &samples);
    let max_cfa_diff = gpu_cfa
        .iter()
        .zip(&cpu_cfa)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_cfa_diff <= MAX_FLOAT_PARITY_TOL,
        "bayer_prepare_and_hlrecon Pass 0 LDS GPU vs CPU max diff: {max_cfa_diff}"
    );
    println!("[P1.6 bayer_prepare Pass 0 LDS] GPU vs CPU max_abs_diff={max_cfa_diff:.2e}");

    // 2. preview_downsample RGB8_INPUT with SRGB8_TO_LINEAR[256] LUT across orientations.
    let src_rgb = synthetic_rgb8_gradient(DOWNSAMPLE_SRC_W, DOWNSAMPLE_SRC_H);
    for orientation_tag in [ORIENT_TOP_LEFT, ORIENT_RIGHT_TOP, ORIENT_BOTTOM_RIGHT] {
        let spec = DownsampleCropOrientSpec {
            src: DownsampleDims::new(DOWNSAMPLE_SRC_W, DOWNSAMPLE_SRC_H),
            crop: DownsampleCrop::full(DownsampleDims::new(DOWNSAMPLE_SRC_W, DOWNSAMPLE_SRC_H)),
            dst: DownsampleDims::new(DOWNSAMPLE_DST_W, DOWNSAMPLE_DST_H),
            orientation_tag,
        };
        let gpu_ds = pipeline
            .downsample_rgb8_gpu_or_cpu(&src_rgb, spec)
            .expect("GPU downsample_rgb8");
        let cpu_ds = cpu_downsample_rgb8_to_rgb8(&src_rgb, spec).expect("CPU downsample_rgb8");
        let (max_d, mean_d) = rgb_lsb_stats(&gpu_ds, &cpu_ds);
        assert!(
            max_d <= MAX_VIDEO_LSB,
            "preview_downsample (orient={orientation_tag}) GPU vs CPU mismatch: max={max_d}, mean={mean_d:.4}"
        );
        println!(
            "[P1.6 preview_downsample SRGB8 LUT] orient={orientation_tag} GPU vs CPU: max_lsb={max_d}, mean_lsb={mean_d:.4}"
        );
    }
}

#[test]
fn p1_7_rcd_staged_dpc_gic_cpu_gpu_parity() {
    let pipeline = shared_pipeline();

    let cols = RAW_W as usize;
    let rows = RAW_H as usize;
    let inv_width = 1.0 / f32::from(u16::try_from(cols).expect("bounded raw width"));
    let inv_height = 1.0 / f32::from(u16::try_from(rows).expect("bounded raw height"));
    let mut cfa_f32 = vec![0.0_f32; cols * rows];
    for row in 0..rows {
        let row_norm = f32::from(u16::try_from(row).expect("bounded row")) * inv_height;
        for col in 0..cols {
            let col_norm = f32::from(u16::try_from(col).expect("bounded col")) * inv_width;
            let phase_offset = if (row & 1) == 0 && (col & 1) == 1 {
                0.005
            } else {
                0.0
            };
            cfa_f32[row * cols + col] = 0.12 + 0.50 * col_norm + 0.25 * row_norm + phase_offset;
        }
    }
    cfa_f32[11 * cols + 13] = 1.95;
    cfa_f32[22 * cols + 31] = 0.0;
    let rcd_cfg = DemosaicRcdConfig {
        width: RAW_W,
        height: RAW_H,
        cfa: BayerCfa::Rggb,
        black_level: 0.01,
        dpc_threshold: TEST_DPC_THRESH,
        gic_threshold: TEST_GIC_THRESH,
        noise_a: TEST_RL_NOISE_A,
        noise_b: TEST_RL_NOISE_B,
        dual_lmmse: true,
    };
    let cpu_rcd = cpu_rcd_demosaic_bayer_f32(&cfa_f32, &rcd_cfg).expect("CPU RCD DPC+GIC");
    let gpu_rcd = pipeline
        .demosaic_rcd_f32_with_config(&cfa_f32, &rcd_cfg)
        .expect("GPU RCD DPC+GIC");
    let max_rcd_diff = cpu_rcd
        .iter()
        .zip(&gpu_rcd)
        .flat_map(|(a, b)| {
            [
                (a[0] - b[0]).abs(),
                (a[1] - b[1]).abs(),
                (a[2] - b[2]).abs(),
            ]
        })
        .fold(0.0_f32, f32::max);
    assert!(
        max_rcd_diff <= MAX_FLOAT_PARITY_TOL,
        "demosaic_rcd staged DPC+GIC CPU vs GPU max diff: {max_rcd_diff}"
    );
    println!("[P1.7 demosaic_rcd DPC+GIC] CPU vs GPU max_abs_diff={max_rcd_diff:.2e}");
}

#[test]
fn p1_7_deconv_separable_and_pyramid_simd_parity() {
    // Intermediate GPU pyramid octaves pack into core-WGSL `pack2x16float` (`f16`, 10-bit
    // mantissa, `2^-10 ≈ 9.77e-4`) for 50% VRAM reduction, yielding sub-1-f16-ULP parity.
    const MAX_F16_PYRAMID_PARITY_TOL: f32 = 1.0e-3;
    let pipeline = shared_pipeline();

    // 1. deconv_rl separable 17+17 clip distance transform + row-scratch reuse vs GPU.
    let mut deconv_plane = synthetic_linear_plane(DECONV_W, DECONV_H, 0.72);
    let dw = DECONV_W as usize;
    deconv_plane[0] = [TEST_CLIP_SPECULAR, TEST_CLIP_SPECULAR, TEST_CLIP_SPECULAR];
    deconv_plane[21 * dw + 30] = [TEST_CLIP_SPECULAR, 0.85, 0.80];
    deconv_plane[(DECONV_H as usize - 1) * dw + (dw - 1)] = [0.70, TEST_CLIP_SPECULAR, 0.65];
    let deconv_cfg = CaptureDeconvConfig::new(
        TEST_RL_SIGMA,
        TEST_RL_STRENGTH,
        TEST_RL_NOISE_A,
        TEST_RL_NOISE_B,
    );
    let cpu_rl = cpu_capture_deconv_rl(&deconv_plane, DECONV_W, DECONV_H, &deconv_cfg);
    let gpu_rl = pipeline
        .capture_deconv_rl_f32(&deconv_plane, DECONV_W, DECONV_H, &deconv_cfg)
        .expect("GPU capture_deconv_rl_f32");
    let max_rl_diff = cpu_rl
        .iter()
        .zip(&gpu_rl)
        .flat_map(|(a, b)| {
            [
                (a[0] - b[0]).abs(),
                (a[1] - b[1]).abs(),
                (a[2] - b[2]).abs(),
            ]
        })
        .fold(0.0_f32, f32::max);
    assert!(
        max_rl_diff <= MAX_FLOAT_PARITY_TOL,
        "deconv_rl separable clip mask CPU vs GPU max diff: {max_rl_diff}"
    );
    println!("[P1.7 deconv_rl separable 17+17] CPU vs GPU max_abs_diff={max_rl_diff:.2e}");

    // 2. multiscale_pyramid parallel + f32x8 horizontal convolve_b3_same_3ch vs GPU.
    let pyr_plane = synthetic_linear_plane(PYRAMID_W, PYRAMID_H, 1.35);
    let pyr_recipe = FilmRecipe {
        is_raw: RecipeInputDomain::Raw,
        local_tonemap_strength: TEST_LTM_STRENGTH,
        clarity: TEST_CLARITY,
        halation_amount: TEST_HALATION,
        ..FilmRecipe::default()
    };
    let pyr_cfg = MultiscalePyramidConfig::from_recipe(
        &pyr_recipe,
        (PYRAMID_W, PYRAMID_H),
        Some(FilmStockId::Golden200),
        Some(DngNoiseModel::from_iso(TEST_ISO_LOW)),
        false,
    );
    assert_eq!(pyr_cfg.domain, MultiscalePyramidDomain::Linear);
    let cpu_pyr = apply_multiscale_pyramid_cpu(&pyr_plane, PYRAMID_W, PYRAMID_H, &pyr_cfg);
    let gpu_pyr = pipeline
        .apply_multiscale_pyramid_f32(&pyr_plane, PYRAMID_W, PYRAMID_H, &pyr_cfg)
        .expect("GPU apply_multiscale_pyramid_f32");
    let max_pyr_diff = cpu_pyr
        .iter()
        .zip(&gpu_pyr)
        .flat_map(|(a, b)| {
            [
                (a[0] - b[0]).abs(),
                (a[1] - b[1]).abs(),
                (a[2] - b[2]).abs(),
            ]
        })
        .fold(0.0_f32, f32::max);
    assert!(
        max_pyr_diff <= MAX_F16_PYRAMID_PARITY_TOL,
        "multiscale_pyramid parallel SIMD B3 CPU vs GPU max diff: {max_pyr_diff}"
    );
    println!("[P1.7 multiscale_pyramid SIMD B3] CPU vs GPU max_abs_diff={max_pyr_diff:.2e}");
}

fn synthetic_high_contrast_rgb8(width: u32, height: u32) -> Vec<u8> {
    let mut rgb = synthetic_rgb8_gradient(width, height);
    let w = width as usize;
    let h = height as usize;
    for y in 0..(h / 3) {
        for x in 0..w {
            let idx = (y * w + x) * RGB_CHANNELS;
            // Sharp bright-vs-dark bars to strongly trigger zebra, false color, and peaking.
            let px = if (x / TEST_EDGE_BAR_WIDTH).is_multiple_of(2) {
                [TEST_HIGHLIGHT_CLIP_U8; RGB_CHANNELS]
            } else {
                [TEST_SHADOW_EDGE_U8; RGB_CHANNELS]
            };
            rgb[idx..idx + RGB_CHANNELS].copy_from_slice(&px);
        }
    }
    rgb
}

#[test]
fn p1_1_live_preview_and_video_fast_strip_monitoring_overlays_zero_lsb() {
    let rgb = synthetic_high_contrast_rgb8(GRADE_W, GRADE_H);

    let overlay_recipe = FilmRecipe {
        is_raw: RecipeInputDomain::Rgb,
        film_stock: Some(FilmStockId::Golden200),
        exposure_compensation: 0.30,
        contrast: 1.08,
        saturation: 1.10,
        grain_amount: 0.0,
        peaking_sensitivity: TEST_PEAKING_SENSITIVITY,
        overlays: MonitoringOverlays {
            false_color_enabled: true,
            zebra_stripes_enabled: true,
            ..MonitoringOverlays::NONE
        },
        ..FilmRecipe::default()
    };
    let clean_recipe = overlay_recipe.without_preview_overlays();
    let lut = resolve_active_lut(Some(FilmStockId::Golden200)).map(|l| l.floats);
    let lut_slice = lut.as_deref().map(Vec::as_slice);
    let pipeline = shared_pipeline();

    let mut dst_with_overlays = vec![u8::MAX; rgb.len()];
    let mut dst_clean = vec![0_u8; rgb.len()];
    pipeline
        .process_rgb_live_preview_into(
            &rgb,
            &mut dst_with_overlays,
            GRADE_W,
            GRADE_H,
            &overlay_recipe,
            lut_slice,
        )
        .expect("process_rgb_live_preview_into with overlays");
    pipeline
        .process_rgb_live_preview_into(
            &rgb,
            &mut dst_clean,
            GRADE_W,
            GRADE_H,
            &clean_recipe,
            lut_slice,
        )
        .expect("process_rgb_live_preview_into clean");
    assert_eq!(
        dst_with_overlays, dst_clean,
        "process_rgb_live_preview_into must strip false color, zebra, and peaking overlays (0-LSB)"
    );

    let mut video_with_overlays = rgb.clone();
    let mut video_clean = rgb.clone();
    pipeline
        .process_rgb_video_in_place(
            &mut video_with_overlays,
            GRADE_W,
            GRADE_H,
            &overlay_recipe,
            lut_slice,
        )
        .expect("process_rgb_video_in_place with overlays");
    pipeline
        .process_rgb_video_in_place(&mut video_clean, GRADE_W, GRADE_H, &clean_recipe, lut_slice)
        .expect("process_rgb_video_in_place clean");
    assert_eq!(
        video_with_overlays, video_clean,
        "process_rgb_video_in_place must never bake preview overlays into recorded video frames"
    );

    let (preview_overlay, preview_clean) = {
        let _exclusive_live_preview = photo_dev_write_guard();
        let overlay = develop_rgb_image(
            rgb.clone(),
            GRADE_W,
            GRADE_H,
            overlay_recipe,
            Some(FilmStockId::Golden200),
            LIVE_PREVIEW_GRADED_ONLY_QUALITY,
        )
        .expect("live preview with overlays");
        let clean = develop_rgb_image(
            rgb,
            GRADE_W,
            GRADE_H,
            clean_recipe,
            Some(FilmStockId::Golden200),
            LIVE_PREVIEW_GRADED_ONLY_QUALITY,
        )
        .expect("live preview clean");
        (overlay, clean)
    };
    assert_eq!(
        preview_overlay.scopes.luma_histogram, preview_clean.scopes.luma_histogram,
        "live preview scopes must be computed on clean graded pixels before overlay burn-in"
    );
    assert_eq!(
        preview_overlay.scopes.vectorscope_bins, preview_clean.scopes.vectorscope_bins,
        "live preview vectorscope must be unaffected by active monitoring overlays"
    );
    assert_ne!(
        preview_overlay.preview_bmp_bytes, preview_clean.preview_bmp_bytes,
        "monitoring overlays must still render onto the returned live preview BMP after scopes"
    );
}
