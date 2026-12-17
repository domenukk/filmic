//! Wave S60.1 regression & parity tests for Eberhard negative-luma clamping, dynamic float
//! clamp hardening across all 10 Film Stocks on dark high-ISO DNGs, and zero-stall GPU warmup.

use std::sync::{Arc, Mutex};

use filmic_engine::{
    FilmRecipe, FilmStockId,
    api::develop_dng_bytes,
    capture::{
        exposure_limits::{
            AutoExposureLimits, MeteredExposureInput, SensorExposureCapabilities,
            solve_bounded_auto_exposure,
        },
        photo_frame::{PhotoFrameSpec, PhotoFrameStyle, render_photo_frame},
        transform::{PixelSize, TiffOrientation},
    },
    color_science::{
        CrossProcessMode, OutputColorSpace, apply_cross_process_cpu, gamut_map_linear_rec2020_yrg,
        zone_system::apply_hd_zone_curve_scalar,
    },
    constants::{
        BYTES_PER_U16, CAPTURE_WARMUP_CACHE_SYNC_STRIDE, RGB_CHANNELS, TONEMAP_MODE_ACES,
        TONEMAP_MODE_AGX, TONEMAP_MODE_REINHARD, TONEMAP_MODE_SIGMOID,
    },
    cpu_reference::cpu_grade_scene_rec2020_plane_owned_with_noise_reference,
    cpu_reference_spatial::{SpatialContext, apply_spatial_filters_with_context_cpu},
    gpu_compute_kernels::{FilmicComputePipeline, FilmicKernels},
    is_gpu_warmup_in_progress,
    pipeline::{
        RgbBuffer,
        cfa::BayerCfa,
        dng::{
            CaptureAcquisition, DngCompressionMode, RAW12_MAX_SAMPLE, SensorBlackLevels,
            SensorDngMetadata, SensorRawFormat, Srational, Urational, write_sensor_raw_dng,
        },
        dng_opcode::DngNoiseModel,
        grading::shared_compute_device,
    },
    presets::{preset_for_stock, resolve_recipe_active_lut},
    recipe::{RECIPE_INPUT_RAW, RECIPE_INPUT_RGB},
};

const PLANE_W: u32 = 32;
const PLANE_H: u32 = 24;
const DARK_Y_MIN: f32 = -5.0e-5;
const DARK_Y_MID: f32 = -3.8e-5;
const DARK_Y_MAX: f32 = -2.62e-5;
const BRIGHT_EDGE_LOW: f32 = 0.14;
const BRIGHT_EDGE_HIGH: f32 = 0.62;
const BRIGHT_ROW_START: u32 = 14;
const BRIGHT_COL_STEP: u32 = 16;
const NOISE_A: f32 = 1.2e-4;
const NOISE_B: f32 = 2.5e-6;
const HIGH_ISO_NORM: f32 = 0.72;
const HIGH_ISO_U32: u32 = 3_400;
const FULL_ACUTANCE: f32 = 1.0;
const ZERO_SHARPENING: f32 = 0.0;
const SUBTLE_LENS_SHADING: f32 = 0.02;
const MAX_EBERHARD_PARITY_LSB: u8 = 1;

const DNG_W: u32 = 64;
const DNG_H: u32 = 48;
const DNG_BLACK_LEVEL: u16 = 64;
const DNG_SUB_BLACK_MIN: i32 = 57;
const DNG_NOISE_SPAN: u32 = 10;
const DNG_BRIGHT_PATCH_X0: u32 = 40;
const DNG_BRIGHT_PATCH_Y0: u32 = 28;
const DNG_BRIGHT_SIGNAL_DN: u16 = 520;
const DNG_BRIGHT_MODULUS: u32 = 16;
const DARK_SHUTTER_NS: i64 = 66_666_667; // 1/15 s
const DARK_ISO: i32 = 3_400;
const LENS_F_NUMBER: f32 = 1.7;
const LENS_FOCAL_MM: f32 = 6.9;
const SENSOR_DIAG_MM: f32 = 9.5;
const JPEG_QUALITY: u8 = 90;
const HASH_PRIME_X: u32 = 73;
const HASH_PRIME_Y: u32 = 137;
const DNG_ILLUMINANT_D65: u16 = 21;
const CM1_00: f32 = 1.320;
const CM1_01: f32 = -0.540;
const CM1_02: f32 = -0.110;
const CM1_10: f32 = -0.310;
const CM1_11: f32 = 1.140;
const CM1_12: f32 = 0.190;
const CM1_20: f32 = -0.065;
const CM1_21: f32 = 0.210;
const CM1_22: f32 = 0.680;
const WB_R_NEUTRAL: f32 = 0.490;
const WB_G_NEUTRAL: f32 = 1.000;
const WB_B_NEUTRAL: f32 = 0.615;

const COLOR_SPACE_P3_LABEL: &str = "Display P3";
const COLOR_SPACE_SRGB_LABEL: &str = "sRGB";
const EXTREME_LOCAL_TM: f32 = 0.85;
const EXTREME_HALATION: f32 = 0.65;
const EXTREME_GRAIN: f32 = 0.55;
const EXTREME_DENOISE_LUMA: f32 = 0.45;
const EXTREME_DENOISE_CHROMA: f32 = 0.55;
const ZONE_TEST_GAMMA: f32 = 1.4;
const ZONE_TEST_TOE: f32 = -0.8;
const ZONE_TEST_SHOULDER: f32 = -0.8;
const INVERTED_MIN_SHUTTER_S: f64 = 60.0;
const INVERTED_MAX_SHUTTER_S: f64 = 1.0 / 10_000.0;
const INVERTED_MIN_ISO: u32 = 204_800;
const INVERTED_MAX_ISO: u32 = 50;
const LIMIT_MIN_ISO: u32 = 400_000;
const LIMIT_MAX_ISO: u32 = 100;
const LIMIT_MIN_SHUTTER_S: f64 = 1.0 / 8_000.0;
const LIMIT_MAX_SHUTTER_S: f64 = 15.0;

const EXPECTED_TIER0_COUNT: usize = 2;
const EXPECTED_STOCK_COUNT: usize = 12;
const EXPECTED_ESSENTIAL_WARMUP_KERNELS: usize = 11;
const MIN_INCREMENTAL_SYNCS: usize = 3;
const MIN_CACHE_BYTES: u64 = 64;
const CONCURRENT_READ_ITERATIONS: usize = 32;

static SERIAL_VULKAN_CTX_LOCK: Mutex<()> = Mutex::new(());

fn build_negative_luma_and_edge_scene_plane() -> Vec<[f32; RGB_CHANNELS]> {
    let mut plane = Vec::with_capacity((PLANE_W * PLANE_H) as usize);
    for y in 0..PLANE_H {
        for x in 0..PLANE_W {
            if y < BRIGHT_ROW_START {
                // Dark sub-black read-noise neighborhood where all 5 cross lumas `(yc,ya,yb,yd,ye)`
                // lie strictly in `[-5.0e-5, -2.62e-5]`, reproducing `max = -2.4751906e-5 < 0.0`.
                let phase = (x + y) % 3;
                let v = match phase {
                    0 => DARK_Y_MIN,
                    1 => DARK_Y_MID,
                    _ => DARK_Y_MAX,
                };
                plane.push([v, v, v]);
            } else if x < BRIGHT_COL_STEP {
                plane.push([BRIGHT_EDGE_LOW, BRIGHT_EDGE_LOW, BRIGHT_EDGE_LOW]);
            } else {
                plane.push([BRIGHT_EDGE_HIGH, BRIGHT_EDGE_HIGH, BRIGHT_EDGE_HIGH]);
            }
        }
    }
    plane
}

fn assert_spatial_reference_negative_luma_clamp(plane: &[[f32; RGB_CHANNELS]]) {
    let spatial_recipe = FilmRecipe {
        sharpening: ZERO_SHARPENING,
        is_raw: filmic_engine::recipe::RecipeInputDomain::Raw,
        smart_exposure: false,
        smart_awb: false,
        ..FilmRecipe::default()
    };
    let mut spatial_ctx = SpatialContext::from_recipe(
        &spatial_recipe,
        PLANE_W as usize,
        PLANE_H as usize,
        Some(FilmStockId::IronAndSilver),
        Some((NOISE_A, NOISE_B)),
    );
    spatial_ctx.eberhard_acutance = FULL_ACUTANCE;
    let spatial_out = apply_spatial_filters_with_context_cpu(
        plane.to_vec(),
        PLANE_W as usize,
        PLANE_H as usize,
        &spatial_recipe,
        spatial_ctx,
    );
    assert_eq!(spatial_out.len(), plane.len());
    for px in &spatial_out {
        assert!(
            px[0].is_finite() && px[1].is_finite() && px[2].is_finite(),
            "spatial pregrade output must be finite on negative luma, got {px:?}"
        );
        assert!(
            px[0] >= 0.0 && px[1] >= 0.0 && px[2] >= 0.0,
            "Eberhard negative-luma clamp must clamp dark output >= 0.0, got {px:?}"
        );
    }
}

#[test]
fn eberhard_negative_luma_cpu_and_gpu_parity_and_spatial_reference() {
    let plane = build_negative_luma_and_edge_scene_plane();
    let dng_noise = DngNoiseModel {
        noise_a: NOISE_A,
        noise_b: NOISE_B,
        noise_a_rgb: [NOISE_A; RGB_CHANNELS],
        noise_b_rgb: [NOISE_B; RGB_CHANNELS],
        iso_norm: HIGH_ISO_NORM,
        iso: HIGH_ISO_U32,
    };

    assert_spatial_reference_negative_luma_clamp(&plane);

    // 2. Full scene-referred CPU (`pregrade_optics.rs`) vs GPU (`film_grade_image.tmpl.wgsl`) parity
    // across built-in stocks with active `eberhard_acutance > 0.0` (`IronAndSilver`, `Chrome64`, `Vivid400`).
    let gpu_pipeline =
        shared_compute_device().and_then(|(dev, _)| FilmicComputePipeline::new(dev).ok());

    for stock in [
        FilmStockId::IronAndSilver,
        FilmStockId::Chrome64,
        FilmStockId::Vivid400,
    ] {
        for (optics_and_unfiltered_negatives, active_noise) in
            [(true, None), (false, Some(dng_noise))]
        {
            let mut recipe = preset_for_stock(stock).recipe.for_raw_input();
            recipe.sharpening = ZERO_SHARPENING;
            recipe.grain_amount = 0.0;
            if optics_and_unfiltered_negatives {
                recipe.halation_amount = 0.0;
                recipe.denoise_luma = 0.0;
                recipe.denoise_chroma = 0.0;
                recipe.lens_shading_g = SUBTLE_LENS_SHADING;
            }
            recipe.smart_exposure = false;
            recipe.smart_awb = false;

            let cpu_rgb = cpu_grade_scene_rec2020_plane_owned_with_noise_reference(
                plane.clone(),
                PLANE_W,
                PLANE_H,
                &recipe,
                Some(stock),
                active_noise,
            );
            assert_eq!(
                cpu_rgb.len(),
                (PLANE_W as usize) * (PLANE_H as usize) * RGB_CHANNELS
            );

            if let Some(ref pipeline) = gpu_pipeline {
                let lut_arc = resolve_recipe_active_lut(&recipe, Some(stock)).map(|l| l.floats);
                let lut_slice = lut_arc.as_deref().map(Vec::as_slice);
                let gpu_rgb = pipeline
                    .process_scene_rec2020_plane_with_noise(
                        &plane,
                        PLANE_W,
                        PLANE_H,
                        &recipe,
                        lut_slice,
                        active_noise,
                    )
                    .expect(
                        "GPU scene-linear Rec.2020 grading must succeed on negative-luma plane",
                    );
                assert_eq!(gpu_rgb.len(), cpu_rgb.len());
                let max_diff = cpu_rgb
                    .iter()
                    .zip(gpu_rgb.iter())
                    .map(|(&a, &b)| a.abs_diff(b))
                    .max()
                    .unwrap_or(0);
                assert!(
                    max_diff <= MAX_EBERHARD_PARITY_LSB,
                    "stock {stock:?} (optics={optics_and_unfiltered_negatives}) CPU vs GPU Eberhard parity exceeded {MAX_EBERHARD_PARITY_LSB} LSB: got {max_diff}"
                );
            }
        }
    }
}

fn synthesize_dark_iso3400_dng_bytes() -> Vec<u8> {
    let mut raw_le = Vec::with_capacity((DNG_W as usize) * (DNG_H as usize) * BYTES_PER_U16);
    for y in 0..DNG_H {
        for x in 0..DNG_W {
            let sample: u16 = if x >= DNG_BRIGHT_PATCH_X0 && y >= DNG_BRIGHT_PATCH_Y0 {
                DNG_BRIGHT_SIGNAL_DN + u16::try_from((x + y) % DNG_BRIGHT_MODULUS).unwrap_or(0)
            } else {
                let hash = x
                    .wrapping_mul(HASH_PRIME_X)
                    .wrapping_add(y.wrapping_mul(HASH_PRIME_Y));
                let jitter = i32::try_from(hash % DNG_NOISE_SPAN).unwrap_or(0);
                u16::try_from((DNG_SUB_BLACK_MIN + jitter).max(0)).unwrap_or(DNG_BLACK_LEVEL)
            };
            raw_le.extend_from_slice(&sample.to_le_bytes());
        }
    }

    // Realistic off-diagonal XYZ -> Camera matrix so sub-black per-channel read noise produces
    // negative Linear Rec.2020 channels and negative cross-lumas after black subtraction.
    let color_matrix_1 = [
        Srational::from_f32(CM1_00),
        Srational::from_f32(CM1_01),
        Srational::from_f32(CM1_02),
        Srational::from_f32(CM1_10),
        Srational::from_f32(CM1_11),
        Srational::from_f32(CM1_12),
        Srational::from_f32(CM1_20),
        Srational::from_f32(CM1_21),
        Srational::from_f32(CM1_22),
    ];
    let metadata = SensorDngMetadata {
        acquisition: CaptureAcquisition::from_camera_values(
            0,
            DARK_SHUTTER_NS,
            DARK_ISO,
            LENS_F_NUMBER,
            LENS_FOCAL_MM,
            SENSOR_DIAG_MM,
        ),
        cfa: BayerCfa::Rggb,
        orientation: TiffOrientation::TopLeft,
        black_levels: SensorBlackLevels::Scalar(DNG_BLACK_LEVEL),
        camera_white_level: Some(RAW12_MAX_SAMPLE),
        color_matrix_1: Some(color_matrix_1),
        calibration_illuminant_1: Some(DNG_ILLUMINANT_D65),
        as_shot_neutral: Some([
            Urational::from_f32(WB_R_NEUTRAL),
            Urational::from_f32(WB_G_NEUTRAL),
            Urational::from_f32(WB_B_NEUTRAL),
        ]),
        compression: DngCompressionMode::FastCaptureStaging,
        ..SensorDngMetadata::default()
    };

    let mut dng_bytes = Vec::new();
    let row_stride = (DNG_W as usize) * BYTES_PER_U16;
    write_sensor_raw_dng(
        &mut dng_bytes,
        &raw_le,
        PixelSize {
            width: DNG_W,
            height: DNG_H,
        },
        row_stride,
        SensorRawFormat::Raw16,
        &metadata,
    )
    .expect("encode synthetic dark high-ISO DNG");
    dng_bytes
}

#[test]
fn dark_high_iso_3400_dng_develops_all_10_stocks_and_extreme_recipes_without_panic() {
    let dng_bytes = synthesize_dark_iso3400_dng_bytes();

    // 1. Develop across ALL 10 built-in Film Stocks.
    assert_eq!(FilmStockId::all().len(), EXPECTED_STOCK_COUNT);
    for &stock in FilmStockId::all() {
        let preset = preset_for_stock(stock);
        let out = develop_dng_bytes(dng_bytes.clone(), preset.recipe, Some(stock), JPEG_QUALITY)
            .unwrap_or_else(|err| panic!("develop_dng_bytes failed on stock {stock:?}: {err}"));
        assert_eq!(out.width, DNG_W);
        assert_eq!(out.height, DNG_H);
        assert!(
            !out.jpeg_bytes.is_empty(),
            "developed JPEG bytes must be non-empty"
        );
        assert!(out.scopes.mean_luma_ire.is_finite());
        assert!(out.scopes.dynamic_range_stops.is_finite());
    }

    // 2. Extreme stress recipes: clarity = 1.0, cross_process, Display P3, Sigmoid, AgX, ACES,
    // Reinhard, DIR coupler = 1.0, framing_mask, and post-develop photo frame border.
    let extreme_cases = [
        (
            FilmStockId::IronAndSilver,
            TONEMAP_MODE_AGX,
            COLOR_SPACE_P3_LABEL,
            CrossProcessMode::None as i32,
        ),
        (
            FilmStockId::Chrome64,
            TONEMAP_MODE_SIGMOID,
            COLOR_SPACE_P3_LABEL,
            CrossProcessMode::E6InC41 as i32,
        ),
        (
            FilmStockId::Vivid400,
            TONEMAP_MODE_ACES,
            COLOR_SPACE_SRGB_LABEL,
            CrossProcessMode::C41InE6 as i32,
        ),
        (
            FilmStockId::Tungsten800T,
            TONEMAP_MODE_REINHARD,
            COLOR_SPACE_P3_LABEL,
            CrossProcessMode::LumaSkinPro as i32,
        ),
    ];

    for (stock, tonemap_mode, color_space, cross_process_mode) in extreme_cases {
        let mut recipe = preset_for_stock(stock).recipe;
        recipe.clarity = 1.0;
        recipe.sharpening = ZERO_SHARPENING;
        recipe.dir_coupler_strength = 1.0;
        recipe.local_tonemap_strength = EXTREME_LOCAL_TM;
        recipe.halation_amount = EXTREME_HALATION;
        recipe.grain_amount = EXTREME_GRAIN;
        recipe.denoise_luma = EXTREME_DENOISE_LUMA;
        recipe.denoise_chroma = EXTREME_DENOISE_CHROMA;
        recipe.tonemap_mode = filmic_engine::recipe::TonemapMode::from_code(tonemap_mode);
        recipe.color_space = OutputColorSpace::from_recipe_color_space(color_space);
        recipe.cross_process_mode = CrossProcessMode::from_code(cross_process_mode);
        recipe.framing_mask = filmic_engine::optics::FramingAspectRatio::Ratio16x9;
        recipe.framing_mask_mode = filmic_engine::optics::FramingMaskOpacity::Matte75;

        let out = develop_dng_bytes(dng_bytes.clone(), recipe, Some(stock), JPEG_QUALITY)
            .unwrap_or_else(|err| panic!("extreme recipe failed on {stock:?}: {err}"));
        assert!(
            !out.jpeg_bytes.is_empty(),
            "developed JPEG bytes must be non-empty"
        );
        assert!(out.scopes.mean_luma_ire.is_finite());
    }

    // Exercise PhotoFrame border composition on developed dark RGB pixels as well.
    let rgb_sample = RgbBuffer {
        width: DNG_W,
        height: DNG_H,
        pixels: vec![0_u8; (DNG_W as usize) * (DNG_H as usize) * RGB_CHANNELS],
    };
    let framed = render_photo_frame(
        &rgb_sample,
        &PhotoFrameSpec {
            style: PhotoFrameStyle::GalleryWhite,
            film_simulation: FilmStockId::IronAndSilver.display_name().to_string(),
            stock_code: FilmStockId::IronAndSilver.short_code().to_string(),
            ..PhotoFrameSpec::default()
        },
    )
    .expect("render_photo_frame on dark capture");
    assert!(framed.width > DNG_W && framed.height > DNG_H);
}

#[test]
fn hardened_dynamic_float_clamps_handle_inverted_and_non_finite_inputs() {
    let res = solve_bounded_auto_exposure(
        MeteredExposureInput {
            shutter_s: f64::NAN,
            iso: 0,
            focal_length_mm: f32::NAN,
        },
        SensorExposureCapabilities {
            min_shutter_s: INVERTED_MIN_SHUTTER_S,
            max_shutter_s: INVERTED_MAX_SHUTTER_S,
            min_iso: INVERTED_MIN_ISO,
            max_iso: INVERTED_MAX_ISO,
        },
        AutoExposureLimits {
            min_iso: LIMIT_MIN_ISO,
            max_iso: LIMIT_MAX_ISO,
            min_shutter_speed_s: LIMIT_MIN_SHUTTER_S,
            max_shutter_speed_s: LIMIT_MAX_SHUTTER_S,
            reciprocal_focal_min_shutter: true,
        },
    );
    assert!(res.shutter_speed_s.is_finite() && res.shutter_speed_s > 0.0);
    assert!(res.residual_ev_offset.is_finite());

    for mode in [
        CrossProcessMode::C41InE6,
        CrossProcessMode::E6InC41,
        CrossProcessMode::LumaSkinPro,
    ] {
        let out = apply_cross_process_cpu([-0.5, -0.25, f32::NAN], mode);
        assert!(out.iter().all(|v| v.is_finite()));
    }

    let gm_out = gamut_map_linear_rec2020_yrg([-1.0, f32::NAN, 2.0], OutputColorSpace::DisplayP3);
    assert!(gm_out.iter().all(|v| v.is_finite()));

    let z_out = apply_hd_zone_curve_scalar(
        -0.5,
        ZONE_TEST_GAMMA,
        ZONE_TEST_TOE,
        ZONE_TEST_SHOULDER,
        0.5,
    );
    assert!(z_out.is_finite());
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn tier0_lean_lock_free_specialized_cache_and_incremental_warmup_flushes() {
    assert_eq!(FilmicKernels::TIER0_SHADER_COUNT, EXPECTED_TIER0_COUNT);
    assert!(!is_gpu_warmup_in_progress());

    let _guard = SERIAL_VULKAN_CTX_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let temp_dir = tempfile::tempdir().expect("tempdir");
    let cache_path = temp_dir.path().join("vk_pipeline_cache.bin");
    let bundle_hash = filmic_engine::vulkan::pipeline::filmic_shader_bundle_blake3();

    let Ok(cold_ctx) = gpu_compute::vulkan::Context::builder()
        .pipeline_cache_path(&cache_path)
        .shader_bundle_blake3(bundle_hash)
        .build()
    else {
        return;
    };

    let pipeline = Arc::new(FilmicComputePipeline::new(Arc::new(cold_ctx)).expect("init pipeline"));
    assert_eq!(pipeline.tier0_compiled_shader_count(), EXPECTED_TIER0_COUNT);
    assert_eq!(pipeline.tier1_initialized_shader_count(), 0);
    assert!(!pipeline.kernels().film_grade_preview.is_initialized());
    assert!(!pipeline.kernels().film_grade_capture.is_initialized());

    // Record every incremental `sync_pipeline_cache()` checkpoint during cold warmup.
    let mut sync_checkpoints: Vec<(usize, u64)> = Vec::new();
    let warmed = pipeline.warmup_capture_pipelines_observed(|warmed_so_far| {
        let len = std::fs::metadata(&cache_path).map_or(0, |m| m.len());
        sync_checkpoints.push((warmed_so_far, len));
    });

    assert_eq!(warmed, EXPECTED_ESSENTIAL_WARMUP_KERNELS);
    assert!(
        sync_checkpoints.len() >= MIN_INCREMENTAL_SYNCS,
        "expected >= {MIN_INCREMENTAL_SYNCS} incremental sync_pipeline_cache checkpoints (stride={CAPTURE_WARMUP_CACHE_SYNC_STRIDE}), got {}: {sync_checkpoints:?}",
        sync_checkpoints.len()
    );
    assert_eq!(
        sync_checkpoints[0].0, 1,
        "very first sync_pipeline_cache checkpoint must persist immediately after compiling the initial live-preview PipelineKey"
    );
    assert!(
        sync_checkpoints[0].1 >= MIN_CACHE_BYTES,
        "vk_pipeline_cache.bin must already exist on disk at checkpoint #1 ({} bytes)",
        sync_checkpoints[0].1
    );
    for pair in sync_checkpoints.windows(2) {
        assert!(
            pair[1].0 >= pair[0].0,
            "warmed pipeline count must be non-decreasing across checkpoints: {sync_checkpoints:?}"
        );
    }
    assert_eq!(sync_checkpoints.last().map(|c| c.0), Some(warmed));

    // Dead unspecialized shaders remain completely uncompiled even after full capture warmup.
    assert!(!pipeline.kernels().film_grade_preview.is_initialized());
    assert!(!pipeline.kernels().film_grade_capture.is_initialized());

    // Essential Tier-1 preview (`is_raw = 0`) + matching RAW (`is_raw = 1`) + 9 hot-path capture kernels are warm.
    assert!(pipeline.is_specialized_kernel_ready(0, false, TONEMAP_MODE_AGX, RECIPE_INPUT_RGB));
    assert!(pipeline.is_specialized_kernel_ready(0, false, TONEMAP_MODE_AGX, RECIPE_INPUT_RAW));
    assert!(
        pipeline
            .kernels()
            .bayer_prepare_hlrecon_p0_gm
            .is_initialized()
    );
    assert!(
        pipeline
            .kernels()
            .bayer_prepare_hlrecon_p1_gm
            .is_initialized()
    );
    assert!(
        pipeline
            .kernels()
            .bayer_prepare_hlrecon_p2_gm
            .is_initialized()
    );
    assert!(pipeline.kernels().bayer_prepare_hlrecon_p0.is_initialized());
    assert!(pipeline.kernels().bayer_prepare_hlrecon_p1.is_initialized());
    assert!(pipeline.kernels().bayer_prepare_hlrecon_p2.is_initialized());
    assert!(pipeline.kernels().demosaic_rcd.is_initialized());
    assert!(pipeline.kernels().blur_buffer.is_initialized());
    assert!(pipeline.kernels().luma_histogram.is_initialized());
    assert!(!pipeline.kernels().preview_downsample.is_initialized());
    assert!(!pipeline.kernels().preview_downsample_rgb8.is_initialized());
    assert!(!pipeline.kernels().auto_ca.is_initialized());

    // Verify concurrent `.get_or_create_specialized_kernel` reads on an already-warm live-preview
    // key succeed without blocking while another thread compiles an uncached cold variant (`log_mode = 1`).
    let bg_pipeline = Arc::clone(&pipeline);
    let bg_compile = std::thread::spawn(move || {
        bg_pipeline
            .get_or_create_specialized_kernel(1, true, TONEMAP_MODE_REINHARD, RECIPE_INPUT_RAW)
            .expect("cold background specialized compile must succeed")
    });
    for _ in 0..CONCURRENT_READ_ITERATIONS {
        let preview_kernel = pipeline
            .get_or_create_specialized_kernel(0, false, TONEMAP_MODE_AGX, RECIPE_INPUT_RGB)
            .expect("cached preview specialized kernel lookup must succeed");
        assert_eq!(preview_kernel.id().0, "film_grade_specialized_buf");
    }
    let cold_compiled = bg_compile
        .join()
        .expect("background compile thread must not panic");
    assert_eq!(cold_compiled.id().0, "film_grade_specialized_buf");
}
