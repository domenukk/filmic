//! Physical GPU hardware performance benchmark suite (`S19.1`).
//!
//! Benchmarks `FilmicComputePipeline` (Metal via `wgpu` on Apple Silicon / Vulkan on Android &
//! Linux) against the multi-threaded Rayon CPU reference pipeline across 1080p, 4K UHD, and
//! tiled 48 MP (`8000×6000`) RAW frames.

use std::{
    sync::{Arc, Mutex, OnceLock},
    time::Instant,
};

use filmic_engine::{
    FilmRecipe, FilmStockId,
    api::{LiveViewfinderFrameRequest, render_live_viewfinder_frame},
    color_science::toning::DarkroomToner,
    constants::{
        BOX_DIVIDER, BYTES_PER_U16, DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE, MILLIS_PER_SECOND,
        PERCENT_SCALE, RGB_CHANNELS, RGBA_F32_BYTES_PER_PIXEL, TILE_WORKGROUP_ALIGNMENT,
        TOTAL_PIPELINE_HALO_RADIUS, U8_MAX_F32, U8_MODULUS,
    },
    cpu_reference::cpu_grade_rgb_reference,
    gpu_compute_pipeline::FilmicComputePipeline,
    pipeline::raw::demosaic_rggb_u16_le,
    presets::{all_film_stock_presets, get_preset_lut_33},
    scopes::SyntheticScenePreset,
    tiling::{plan_tiles_from_binding_limit, requires_tiling},
};
use gpu_compute::ComputeDevice;

/// Serializes GPU hardware benchmarks when Cargo runs with `--test-threads > 1` so concurrent
/// tests never contend for the physical GPU queue or overlap large frame allocations in RSS.
static GPU_BENCH_LOCK: Mutex<()> = Mutex::new(());

const HD_WIDTH: u32 = 1920;
const HD_HEIGHT: u32 = 1080;
const UHD_WIDTH: u32 = 3840;
const UHD_HEIGHT: u32 = 2160;
const PREVIEW_WIDTH: u32 = 640;
const PREVIEW_HEIGHT: u32 = 360;

const RAW_48MP_WIDTH: u32 = 8000;
const RAW_48MP_HEIGHT: u32 = 6000;
const RAW_48MP_TOTAL_PIXELS: u64 = (RAW_48MP_WIDTH as u64) * (RAW_48MP_HEIGHT as u64);

const COMPACT_TILED_RAW_WIDTH: u32 = 2000;
const COMPACT_TILED_RAW_HEIGHT: u32 = 1500;
const BYTES_PER_KIB_U64: u64 = 1024;
const COMPACT_TILED_BINDING_KIB: u64 = 4096;
const COMPACT_TILED_BINDING_LIMIT_BYTES: u64 = COMPACT_TILED_BINDING_KIB * BYTES_PER_KIB_U64;
const MIN_EXPECTED_COMPACT_TILES: usize = 12;
const ENV_FULL_48MP_BENCH: &str = "FILMIC_BENCH_FULL_48MP";

const REUSE_BENCH_ITERATIONS: usize = 5;
const FRAME_PACING_ITERATIONS: usize = 60;
const P50_INDEX_60: usize = 29;
const P95_INDEX_60: usize = 56;
const P99_INDEX_60: usize = 59;
const SHADER_MATRIX_ITERATIONS: usize = 5;
const SPEEDUP_BENCH_ITERATIONS: usize = 3;

const BENCH_ISO: u32 = 400;
const TARGET_FPS_F32: f32 = 60.0;
const FRAME_STEP_SECONDS: f32 = 1.0 / TARGET_FPS_F32;
const BENCH_SHUTTER_DENOM_F32: f32 = 125.0;
const BENCH_SHUTTER_SPEED_S: f32 = 1.0 / BENCH_SHUTTER_DENOM_F32;
const BENCH_FOCUS_DISTANCE_M: f32 = 1.5;

const BENCH_DENOISE_LUMA: f32 = 0.35;
const BENCH_DENOISE_CHROMA: f32 = 0.25;
const BENCH_LOCAL_TONEMAP: f32 = 0.30;
const BENCH_HALATION_AMOUNT: f32 = 0.35;
const BENCH_ANAMORPHIC_STREAK: f32 = 0.25;
const BENCH_CLARITY: f32 = 0.25;
const BENCH_SHARPENING: f32 = 0.30;
const BENCH_GRAIN_AMOUNT: f32 = 0.28;
const BENCH_GRAIN_ROUGHNESS: f32 = 0.45;
const BENCH_GRAIN_TIME_SEC: f32 = 1.25;
const BENCH_TONER_INTENSITY: f32 = 0.35;
const BENCH_PARITY_CONTRAST: f32 = 1.08;
const BENCH_PARITY_SATURATION: f32 = 1.06;
const BENCH_PARITY_SHADOW_LIFT: f32 = 0.02;
const BENCH_PARITY_HIGHLIGHT_ROLLOFF: f32 = 0.05;
const BENCH_PARITY_VIGNETTE: f32 = 0.15;

const GRADIENT_PRIME_X: usize = 7;
const GRADIENT_PRIME_Y: usize = 13;
const GRADIENT_OFFSET_G: usize = 85;
const GRADIENT_OFFSET_B: usize = 170;
const BAYER_U16_BASE: u16 = 4096;
const BAYER_U16_STEP: u16 = 220;
const BAYER_U16_MODULUS: usize = 251;
const MAX_GPU_CPU_MEAN_ABS_DIFF: f32 = 3.5;

static SHARED_BENCH_DEVICE: OnceLock<(Arc<dyn ComputeDevice>, &'static str)> = OnceLock::new();

/// Initializes a shared hardware-backed [`ComputeDevice`] (Vulkan first, then `wgpu` Metal/DX12/Vulkan)
/// so all benchmarks in this binary share one Vulkan/Lavapipe device pool rather than spawning
/// multiple concurrent software device thread pools.
fn init_hardware_compute_device() -> (Arc<dyn ComputeDevice>, &'static str) {
    let (device, name) = SHARED_BENCH_DEVICE.get_or_init(|| {
        if let Some((shared_dev, shared_name)) =
            filmic_engine::pipeline::grading::shared_compute_device()
        {
            return (shared_dev, shared_name);
        }
        if let Ok(vk_ctx) = gpu_compute::vulkan::Context::new() {
            let device: Arc<dyn ComputeDevice> = Arc::new(vk_ctx);
            if FilmicComputePipeline::new(Arc::clone(&device)).is_ok() {
                return (device, "Vulkan ComputeDevice");
            }
        }
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "windows"))]
        {
            let wgpu_dev = gpu_compute::wgpu::WgpuDevice::new()
                .expect("Either Vulkan or wgpu ComputeDevice must be available on benchmark host");
            let device: Arc<dyn ComputeDevice> = Arc::new(wgpu_dev);
            (device, "wgpu ComputeDevice (Metal/Vulkan/DX12)")
        }
        #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "windows")))]
        panic!("Vulkan ComputeDevice must be available on benchmark host");
    });
    (Arc::clone(device), *name)
}

/// Generates a deterministic 8-bit RGB test frame (`width * height * 3` bytes).
fn synthesize_benchmark_rgb_frame(width: u32, height: u32) -> Vec<u8> {
    let width_usize = width as usize;
    let height_usize = height as usize;
    let mut out = vec![0_u8; width_usize * height_usize * RGB_CHANNELS];
    for y_coord in 0..height_usize {
        let row_offset = y_coord * width_usize * RGB_CHANNELS;
        for x_coord in 0..width_usize {
            let idx = row_offset + x_coord * RGB_CHANNELS;
            let red_val = (x_coord * GRADIENT_PRIME_X + y_coord * GRADIENT_PRIME_Y) % U8_MODULUS;
            let green_val =
                (x_coord * GRADIENT_PRIME_Y + y_coord * GRADIENT_PRIME_X + GRADIENT_OFFSET_G)
                    % U8_MODULUS;
            let blue_val = (x_coord + y_coord + GRADIENT_OFFSET_B) % U8_MODULUS;
            out[idx] = u8::try_from(red_val).unwrap_or(0);
            out[idx + 1] = u8::try_from(green_val).unwrap_or(0);
            out[idx + 2] = u8::try_from(blue_val).unwrap_or(0);
        }
    }
    out
}

/// Generates a deterministic 16-bit little-endian RGGB Bayer frame (`width * height * 2` bytes).
fn synthesize_benchmark_bayer_u16_le(width: u32, height: u32) -> Vec<u8> {
    let width_usize = width as usize;
    let height_usize = height as usize;
    let mut out = vec![0_u8; width_usize * height_usize * BYTES_PER_U16];
    for y_coord in 0..height_usize {
        let row_start = y_coord * width_usize;
        for x_coord in 0..width_usize {
            let px_idx = row_start + x_coord;
            let phase_bonus = ((x_coord & 1) + ((y_coord & 1) << 1)) * GRADIENT_PRIME_Y;
            let pattern_val =
                (x_coord * GRADIENT_PRIME_X + y_coord * GRADIENT_PRIME_Y + phase_bonus)
                    % BAYER_U16_MODULUS;
            let pattern_u16 = u16::try_from(pattern_val).unwrap_or(0);
            let sample = BAYER_U16_BASE.saturating_add(pattern_u16.saturating_mul(BAYER_U16_STEP));
            let le_bytes = sample.to_le_bytes();
            let byte_idx = px_idx * BYTES_PER_U16;
            out[byte_idx] = le_bytes[0];
            out[byte_idx + 1] = le_bytes[1];
        }
    }
    out
}

#[expect(
    clippy::cast_precision_loss,
    reason = "benchmark iteration and pixel counts fit well within f32 mantissa"
)]
fn mean_ms(samples_ms: &[f32]) -> f32 {
    if samples_ms.is_empty() {
        return 0.0;
    }
    let sum: f32 = samples_ms.iter().copied().sum();
    sum / (samples_ms.len() as f32)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "byte count fits in f32 for mean absolute difference calculation"
)]
fn compute_mean_abs_diff(a: &[u8], b: &[u8]) -> f32 {
    assert_eq!(a.len(), b.len(), "buffers must have identical byte length");
    if a.is_empty() {
        return 0.0;
    }
    let total_diff: u64 = a
        .iter()
        .zip(b.iter())
        .map(|(&x, &y)| u64::from(x.abs_diff(y)))
        .sum();
    (total_diff as f32) / (a.len() as f32)
}

/// Benchmark 1: Persistent [`FilmicComputePipeline`] GPU resource reuse vs per-frame pipeline
/// reallocation across `1920×1080` and `3840×2160` frames on physical GPU hardware.
#[test]
fn bench_gpu_frame_reuse_vs_realloc() {
    let _guard = GPU_BENCH_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (device, backend_name) = init_hardware_compute_device();
    let persistent_pipeline = FilmicComputePipeline::new(Arc::clone(&device))
        .expect("persistent FilmicComputePipeline should initialize");
    let lut_33 = get_preset_lut_33(FilmStockId::Chrome64).expect("Chrome64 33^3 LUT must exist");
    let recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        contrast: BENCH_PARITY_CONTRAST,
        saturation: BENCH_PARITY_SATURATION,
        vignette_amount: BENCH_PARITY_VIGNETTE,
        ..FilmRecipe::default()
    };

    println!("\n{BOX_DIVIDER}");
    println!("BENCHMARK 1: GPU Frame Reuse vs. Reallocation ({backend_name})");
    println!("{BOX_DIVIDER}");

    for (label, width, height) in [
        ("1080p FHD", HD_WIDTH, HD_HEIGHT),
        ("4K UHD", UHD_WIDTH, UHD_HEIGHT),
    ] {
        let rgb_in = synthesize_benchmark_rgb_frame(width, height);
        let expected_len = (width as usize) * (height as usize) * RGB_CHANNELS;

        let warmup_out = persistent_pipeline
            .process_rgb(&rgb_in, width, height, &recipe, Some(&lut_33))
            .expect("warmup process_rgb should succeed");
        assert_eq!(warmup_out.len(), expected_len);
        assert!(warmup_out.iter().any(|&b| b > 0));

        let mut reuse_times_ms = Vec::with_capacity(REUSE_BENCH_ITERATIONS);
        for _ in 0..REUSE_BENCH_ITERATIONS {
            let t0 = Instant::now();
            let out = persistent_pipeline
                .process_rgb(&rgb_in, width, height, &recipe, Some(&lut_33))
                .expect("persistent reuse process_rgb should succeed");
            reuse_times_ms.push(t0.elapsed().as_secs_f32() * MILLIS_PER_SECOND);
            assert_eq!(out.len(), expected_len);
        }

        let mut realloc_times_ms = Vec::with_capacity(REUSE_BENCH_ITERATIONS);
        for _ in 0..REUSE_BENCH_ITERATIONS {
            let t0 = Instant::now();
            let fresh_pipeline = FilmicComputePipeline::new(Arc::clone(&device))
                .expect("per-frame FilmicComputePipeline allocation should succeed");
            let out = fresh_pipeline
                .process_rgb(&rgb_in, width, height, &recipe, Some(&lut_33))
                .expect("per-frame realloc process_rgb should succeed");
            realloc_times_ms.push(t0.elapsed().as_secs_f32() * MILLIS_PER_SECOND);
            assert_eq!(out.len(), expected_len);
        }

        let reuse_avg_ms = mean_ms(&reuse_times_ms);
        let realloc_avg_ms = mean_ms(&realloc_times_ms);
        let speedup = realloc_avg_ms / reuse_avg_ms.max(f32::EPSILON);
        println!(
            "  {label:<10} ({width}x{height}): persistent reuse = {reuse_avg_ms:>7.2} ms | per-frame realloc = {realloc_avg_ms:>7.2} ms | reuse speedup = {speedup:>5.2}x"
        );
        assert!(reuse_avg_ms > 0.0 && reuse_avg_ms.is_finite());
        assert!(realloc_avg_ms > 0.0 && realloc_avg_ms.is_finite());
    }
}

/// Benchmark 2: Steady-state live viewfinder `render_live_viewfinder_frame` frame pacing across
/// 60 continuous frames (`p50`, `p95`, `p99` latencies in ms).
#[test]
#[expect(
    clippy::cast_precision_loss,
    reason = "frame index (0..60) fits losslessly in f32"
)]
fn bench_web_preview_frame_pacing() {
    let _guard = GPU_BENCH_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let base_recipe = FilmRecipe {
        contrast: BENCH_PARITY_CONTRAST,
        saturation: BENCH_PARITY_SATURATION,
        grain_amount: BENCH_GRAIN_AMOUNT,
        vignette_amount: BENCH_PARITY_VIGNETTE,
        ..FilmRecipe::default()
    };

    let warmup = render_live_viewfinder_frame(LiveViewfinderFrameRequest {
        scene: SyntheticScenePreset::ColorCheckerStudio,
        width: PREVIEW_WIDTH,
        height: PREVIEW_HEIGHT,
        recipe: base_recipe.clone(),
        stock_id: Some(FilmStockId::Golden200),
        iso: BENCH_ISO,
        shutter_speed_s: BENCH_SHUTTER_SPEED_S,
        focus_distance_m: BENCH_FOCUS_DISTANCE_M,
        time_sec: 0.0,
        use_bayer_raw_pipeline: false,
    })
    .expect("warmup render_live_viewfinder_frame should succeed");
    assert_eq!(warmup.width, PREVIEW_WIDTH);
    assert_eq!(warmup.height, PREVIEW_HEIGHT);

    let mut latencies_ms = Vec::with_capacity(FRAME_PACING_ITERATIONS);
    let mut backend_used = String::new();
    for frame_idx in 0..FRAME_PACING_ITERATIONS {
        let time_sec = (frame_idx as f32) * FRAME_STEP_SECONDS;
        let t0 = Instant::now();
        let frame = render_live_viewfinder_frame(LiveViewfinderFrameRequest {
            scene: SyntheticScenePreset::NeonNightStreet,
            width: PREVIEW_WIDTH,
            height: PREVIEW_HEIGHT,
            recipe: base_recipe.clone(),
            stock_id: Some(FilmStockId::Golden200),
            iso: BENCH_ISO,
            shutter_speed_s: BENCH_SHUTTER_SPEED_S,
            focus_distance_m: BENCH_FOCUS_DISTANCE_M,
            time_sec,
            use_bayer_raw_pipeline: false,
        })
        .expect("steady-state render_live_viewfinder_frame should succeed");
        let elapsed_ms = t0.elapsed().as_secs_f32() * MILLIS_PER_SECOND;
        latencies_ms.push(elapsed_ms);
        if backend_used.is_empty() {
            backend_used.clone_from(&frame.execution_backend);
        }
        assert_eq!(frame.width, PREVIEW_WIDTH);
        assert_eq!(frame.height, PREVIEW_HEIGHT);
        assert_ne!(frame.graded_bmp_bytes.len(), 0);
        assert_ne!(frame.ungraded_bmp_bytes.len(), 0);
        assert_eq!(frame.scopes.luma_histogram.len(), U8_MODULUS);
        assert_ne!(frame.scopes.waveform_columns.len(), 0);
    }

    latencies_ms.sort_by(f32::total_cmp);
    let p50_ms = latencies_ms[P50_INDEX_60];
    let p95_ms = latencies_ms[P95_INDEX_60];
    let p99_ms = latencies_ms[P99_INDEX_60];
    let avg_ms = mean_ms(&latencies_ms);
    let effective_fps = MILLIS_PER_SECOND / p50_ms.max(f32::EPSILON);

    println!("\n{BOX_DIVIDER}");
    println!(
        "BENCHMARK 2: Viewfinder Frame Pacing ({PREVIEW_WIDTH}x{PREVIEW_HEIGHT}, {FRAME_PACING_ITERATIONS} frames, {backend_used})"
    );
    println!("{BOX_DIVIDER}");
    println!(
        "  mean = {avg_ms:.2} ms | p50 = {p50_ms:.2} ms ({effective_fps:.1} fps) | p95 = {p95_ms:.2} ms | p99 = {p99_ms:.2} ms"
    );
    assert!(p50_ms > 0.0 && p50_ms <= p95_ms && p95_ms <= p99_ms);
}

#[cfg(test)]
fn build_shader_matrix_recipes() -> (FilmRecipe, FilmRecipe, FilmRecipe, FilmRecipe, FilmRecipe) {
    let presets = all_film_stock_presets();
    assert_ne!(presets.len(), 0);
    let minimal_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        halation_amount: 0.0,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let raw_denoise_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Raw,
        denoise_luma: BENCH_DENOISE_LUMA,
        denoise_chroma: BENCH_DENOISE_CHROMA,
        local_tonemap_strength: BENCH_LOCAL_TONEMAP,
        ..FilmRecipe::default()
    };
    let halation_streak_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        halation_amount: BENCH_HALATION_AMOUNT,
        flare_anamorphic_streak: BENCH_ANAMORPHIC_STREAK,
        clarity: BENCH_CLARITY,
        sharpening: BENCH_SHARPENING,
        ..FilmRecipe::default()
    };
    let grain_roughness_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        grain_amount: BENCH_GRAIN_AMOUNT,
        grain_roughness: BENCH_GRAIN_ROUGHNESS,
        time: BENCH_GRAIN_TIME_SEC,
        ..FilmRecipe::default()
    };
    let mut stock_lut_recipe = presets[0].recipe.for_rgb_input();
    stock_lut_recipe.darkroom_toner = DarkroomToner::Selenium;
    stock_lut_recipe.toner_intensity = BENCH_TONER_INTENSITY;
    stock_lut_recipe.halation_amount = BENCH_HALATION_AMOUNT;
    stock_lut_recipe.grain_amount = BENCH_GRAIN_AMOUNT;
    stock_lut_recipe.grain_roughness = BENCH_GRAIN_ROUGHNESS;
    stock_lut_recipe.time = BENCH_GRAIN_TIME_SEC;
    (
        minimal_recipe,
        raw_denoise_recipe,
        halation_streak_recipe,
        grain_roughness_recipe,
        stock_lut_recipe,
    )
}

/// 3. Benchmarks individual and combined WGSL compute shader stage costs on physical GPU hardware.
#[test]
fn bench_shader_feature_matrix() {
    let _guard = GPU_BENCH_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (device, backend_name) = init_hardware_compute_device();
    let pipeline =
        FilmicComputePipeline::new(device).expect("FilmicComputePipeline should initialize");

    let hd_rgb = synthesize_benchmark_rgb_frame(HD_WIDTH, HD_HEIGHT);
    let hd_bayer_16 = synthesize_benchmark_bayer_u16_le(HD_WIDTH, HD_HEIGHT);
    let expected_rgb_bytes = (HD_WIDTH as usize) * (HD_HEIGHT as usize) * RGB_CHANNELS;
    let lut_33 = get_preset_lut_33(FilmStockId::Chrome64).expect("Chrome64 33^3 LUT must exist");
    let (
        minimal_recipe,
        raw_denoise_recipe,
        halation_streak_recipe,
        grain_roughness_recipe,
        stock_lut_recipe,
    ) = build_shader_matrix_recipes();

    println!("\n{BOX_DIVIDER}");
    println!(
        "BENCHMARK 3: WGSL Compute Shader Feature Matrix ({HD_WIDTH}x{HD_HEIGHT}, {backend_name})"
    );
    println!("{BOX_DIVIDER}");

    let run_rgb_stage = |name: &str, recipe: &FilmRecipe, lut: Option<&[f32]>| -> (f32, Vec<u8>) {
        let warm = pipeline
            .process_rgb(&hd_rgb, HD_WIDTH, HD_HEIGHT, recipe, lut)
            .expect("warmup RGB shader stage should succeed");
        assert_eq!(warm.len(), expected_rgb_bytes);
        let mut samples = Vec::with_capacity(SHADER_MATRIX_ITERATIONS);
        for _ in 0..SHADER_MATRIX_ITERATIONS {
            let t0 = Instant::now();
            let out = pipeline
                .process_rgb(&hd_rgb, HD_WIDTH, HD_HEIGHT, recipe, lut)
                .expect("timed RGB shader stage should succeed");
            samples.push(t0.elapsed().as_secs_f32() * MILLIS_PER_SECOND);
            assert_eq!(out.len(), expected_rgb_bytes);
        }
        let avg = mean_ms(&samples);
        println!("  {name:<52} | {avg:>7.2} ms");
        (avg, warm)
    };

    let (ms_a, out_a) = run_rgb_stage(
        "Stage A: Neutral Baseline (passthrough + grade)",
        &minimal_recipe,
        None,
    );

    let warm_b = pipeline
        .process(&hd_bayer_16, HD_WIDTH, HD_HEIGHT, &raw_denoise_recipe, None)
        .expect("warmup Stage B Bayer demosaic+denoise should succeed");
    assert_eq!(warm_b.len(), expected_rgb_bytes);
    let mut samples_b = Vec::with_capacity(SHADER_MATRIX_ITERATIONS);
    for _ in 0..SHADER_MATRIX_ITERATIONS {
        let t0 = Instant::now();
        let out_b = pipeline
            .process(&hd_bayer_16, HD_WIDTH, HD_HEIGHT, &raw_denoise_recipe, None)
            .expect("timed Stage B Bayer demosaic+denoise should succeed");
        samples_b.push(t0.elapsed().as_secs_f32() * MILLIS_PER_SECOND);
        assert_eq!(out_b.len(), expected_rgb_bytes);
    }
    let ms_b = mean_ms(&samples_b);
    println!(
        "  {:<52} | {:>7.2} ms",
        "Stage B: Bayer 16-bit Demosaic + NLM Denoise", ms_b
    );

    let (ms_c, out_c) = run_rgb_stage(
        "Stage C: Halation + Anamorphic Blur (H+V Gaussian)",
        &halation_streak_recipe,
        None,
    );
    let (ms_d, out_d) = run_rgb_stage(
        "Stage D: Silver-Halide Grain + Clump Mix",
        &grain_roughness_recipe,
        None,
    );
    let (ms_e, out_e) = run_rgb_stage(
        "Stage E: Chemical Toning + 33^3 Tetrahedral 3D LUT",
        &stock_lut_recipe,
        Some(&lut_33),
    );

    assert!(ms_a > 0.0 && ms_b > 0.0 && ms_c > 0.0 && ms_d > 0.0 && ms_e > 0.0);
    assert_ne!(out_a, out_c);
    assert_ne!(out_a, out_d);
    assert_ne!(out_a, out_e);
}

#[cfg(test)]
fn verify_48mp_tile_plan() -> usize {
    assert!(requires_tiling(
        RAW_48MP_WIDTH,
        RAW_48MP_HEIGHT,
        DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE
    ));
    let plan_48mp = plan_tiles_from_binding_limit(
        RAW_48MP_WIDTH,
        RAW_48MP_HEIGHT,
        DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
        TOTAL_PIPELINE_HALO_RADIUS,
    );
    assert_eq!(plan_48mp.frame_width, RAW_48MP_WIDTH);
    assert_eq!(plan_48mp.frame_height, RAW_48MP_HEIGHT);
    assert_eq!(plan_48mp.max_tile_side % TILE_WORKGROUP_ALIGNMENT, 0);
    assert!(plan_48mp.tiles.len() > 1);

    let mut covered_pixels = 0_u64;
    for tile in &plan_48mp.tiles {
        assert_eq!(tile.interior_x % 2, 0);
        assert_eq!(tile.interior_y % 2, 0);
        assert_eq!(tile.padded_x % 2, 0);
        assert_eq!(tile.padded_y % 2, 0);
        assert!(tile.rgba_f32_buffer_bytes() <= DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE);
        covered_pixels += u64::from(tile.interior_w) * u64::from(tile.interior_h);
    }
    assert_eq!(covered_pixels, RAW_48MP_TOTAL_PIXELS);
    println!(
        "  48 MP Plan ({RAW_48MP_WIDTH}x{RAW_48MP_HEIGHT}): {} tiles, max_tile_side = {} px, halo = {} px",
        plan_48mp.tiles.len(),
        plan_48mp.max_tile_side,
        plan_48mp.halo_radius
    );
    plan_48mp.tiles.len()
}

/// Benchmark 4: Verifies 48 MP (`8000×6000`) tile planning invariants and benchmarks multi-tile
/// `develop_raw_tiled` execution on physical GPU hardware while keeping peak RSS well below `< 1 GB`.
#[test]
fn bench_tiled_48mp_raw_develop() {
    let _guard = GPU_BENCH_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (device, backend_name) = init_hardware_compute_device();
    let pipeline =
        FilmicComputePipeline::new(device).expect("FilmicComputePipeline should initialize");

    println!("\n{BOX_DIVIDER}");
    println!("BENCHMARK 4: Tiled RAW Development ({backend_name})");
    println!("{BOX_DIVIDER}");
    let tile_count_48mp = verify_48mp_tile_plan();

    let lut_33 = get_preset_lut_33(FilmStockId::Chrome64).expect("Chrome64 33^3 LUT must exist");
    let raw_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Raw,
        denoise_luma: BENCH_DENOISE_LUMA,
        contrast: BENCH_PARITY_CONTRAST,
        halation_amount: BENCH_HALATION_AMOUNT,
        grain_amount: BENCH_GRAIN_AMOUNT,
        ..FilmRecipe::default()
    };

    let compact_plan = plan_tiles_from_binding_limit(
        COMPACT_TILED_RAW_WIDTH,
        COMPACT_TILED_RAW_HEIGHT,
        COMPACT_TILED_BINDING_LIMIT_BYTES,
        TOTAL_PIPELINE_HALO_RADIUS,
    );
    assert!(compact_plan.tiles.len() >= MIN_EXPECTED_COMPACT_TILES);
    let compact_bayer =
        synthesize_benchmark_bayer_u16_le(COMPACT_TILED_RAW_WIDTH, COMPACT_TILED_RAW_HEIGHT);
    let t0 = Instant::now();
    let compact_out = pipeline
        .develop_raw_tiled(
            &compact_bayer,
            COMPACT_TILED_RAW_WIDTH,
            COMPACT_TILED_RAW_HEIGHT,
            &raw_recipe,
            Some(&lut_33),
            COMPACT_TILED_BINDING_LIMIT_BYTES,
        )
        .expect("multi-tile develop_raw_tiled should succeed on physical GPU");
    let compact_ms = t0.elapsed().as_secs_f32() * MILLIS_PER_SECOND;
    assert_eq!(
        compact_out.len(),
        (COMPACT_TILED_RAW_WIDTH as usize) * (COMPACT_TILED_RAW_HEIGHT as usize) * RGB_CHANNELS
    );
    println!(
        "  Multi-Tile {COMPACT_TILED_RAW_WIDTH}x{COMPACT_TILED_RAW_HEIGHT} ({} tiles @ {COMPACT_TILED_BINDING_KIB} KiB limit): {compact_ms:.2} ms",
        compact_plan.tiles.len(),
    );
    drop(compact_out);
    drop(compact_bayer);

    if std::env::var(ENV_FULL_48MP_BENCH).is_ok() {
        let raw_48mp = synthesize_benchmark_bayer_u16_le(RAW_48MP_WIDTH, RAW_48MP_HEIGHT);
        let t_full = Instant::now();
        let out_48mp = pipeline
            .develop_raw_tiled(
                &raw_48mp,
                RAW_48MP_WIDTH,
                RAW_48MP_HEIGHT,
                &raw_recipe,
                Some(&lut_33),
                DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
            )
            .expect("full 48 MP develop_raw_tiled should succeed");
        let full_ms = t_full.elapsed().as_secs_f32() * MILLIS_PER_SECOND;
        assert_eq!(
            out_48mp.len(),
            (RAW_48MP_WIDTH as usize) * (RAW_48MP_HEIGHT as usize) * RGB_CHANNELS
        );
        println!(
            "  Full 48 MP {RAW_48MP_WIDTH}x{RAW_48MP_HEIGHT} ({tile_count_48mp} tiles): {full_ms:.2} ms"
        );
    }
}

fn bench_tiled_raw_speedup(
    pipeline: &FilmicComputePipeline,
    parity_recipe: &FilmRecipe,
    lut_33: &[f32],
) {
    let raw_in = synthesize_benchmark_bayer_u16_le(HD_WIDTH, HD_HEIGHT);
    let raw_recipe = parity_recipe.for_raw_input();
    let gpu_raw_start = Instant::now();
    let gpu_raw_out = pipeline
        .develop_raw_tiled(
            &raw_in,
            HD_WIDTH,
            HD_HEIGHT,
            &raw_recipe,
            Some(lut_33),
            COMPACT_TILED_BINDING_LIMIT_BYTES,
        )
        .expect("GPU develop_raw_tiled on 1080p RAW should succeed");
    let gpu_raw_ms = gpu_raw_start.elapsed().as_secs_f32() * MILLIS_PER_SECOND;

    let cpu_raw_start = Instant::now();
    let cpu_demosaiced =
        demosaic_rggb_u16_le(&raw_in, HD_WIDTH, HD_HEIGHT).expect("CPU demosaic should succeed");
    let cpu_raw_out = cpu_grade_rgb_reference(
        &cpu_demosaiced,
        HD_WIDTH,
        HD_HEIGHT,
        &raw_recipe,
        Some(FilmStockId::Chrome64),
    );
    let cpu_raw_ms = cpu_raw_start.elapsed().as_secs_f32() * MILLIS_PER_SECOND;
    let raw_speedup = cpu_raw_ms / gpu_raw_ms.max(f32::EPSILON);
    assert_eq!(gpu_raw_out.len(), cpu_raw_out.len());
    println!(
        "  1080p Tiled RAW ({HD_WIDTH}x{HD_HEIGHT}): GPU = {gpu_raw_ms:>7.2} ms | CPU Rayon = {cpu_raw_ms:>7.2} ms | speedup = {raw_speedup:>5.2}x"
    );
    const { assert!(RGBA_F32_BYTES_PER_PIXEL > 0) };
}

/// Benchmark 5: Measures end-to-end wall-clock speedup of the GPU compute pipeline over the multi-threaded
/// Rayon CPU reference pipeline across `1080p`, `4K UHD`, and tiled RAW frames, verifying parity.
#[test]
fn bench_cpu_rayon_vs_gpu_speedup() {
    let _guard = GPU_BENCH_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (device, backend_name) = init_hardware_compute_device();
    let pipeline =
        FilmicComputePipeline::new(device).expect("FilmicComputePipeline should initialize");
    let lut_33 = get_preset_lut_33(FilmStockId::Chrome64).expect("Chrome64 33^3 LUT must exist");

    let parity_recipe = FilmRecipe {
        film_stock: Some(FilmStockId::Chrome64),
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        smart_awb: false,
        smart_exposure: false,
        contrast: BENCH_PARITY_CONTRAST,
        saturation: BENCH_PARITY_SATURATION,
        shadow_lift: BENCH_PARITY_SHADOW_LIFT,
        highlight_rolloff: BENCH_PARITY_HIGHLIGHT_ROLLOFF,
        vignette_amount: BENCH_PARITY_VIGNETTE,
        darkroom_toner: DarkroomToner::Selenium,
        toner_intensity: BENCH_TONER_INTENSITY,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };

    println!("\n{BOX_DIVIDER}");
    println!("BENCHMARK 5: GPU vs. Multi-Threaded Rayon CPU Reference ({backend_name})");
    println!("{BOX_DIVIDER}");

    for (label, width, height) in [
        ("1080p FHD RGB", HD_WIDTH, HD_HEIGHT),
        ("4K UHD RGB", UHD_WIDTH, UHD_HEIGHT),
    ] {
        let rgb_in = synthesize_benchmark_rgb_frame(width, height);
        let warm_gpu = pipeline
            .process_rgb(&rgb_in, width, height, &parity_recipe, Some(&lut_33))
            .expect("GPU warmup should succeed");

        let mut gpu_times_ms = Vec::with_capacity(SPEEDUP_BENCH_ITERATIONS);
        for _ in 0..SPEEDUP_BENCH_ITERATIONS {
            let t0 = Instant::now();
            let out = pipeline
                .process_rgb(&rgb_in, width, height, &parity_recipe, Some(&lut_33))
                .expect("GPU timed process_rgb should succeed");
            gpu_times_ms.push(t0.elapsed().as_secs_f32() * MILLIS_PER_SECOND);
            assert_eq!(out.len(), warm_gpu.len());
        }

        let mut cpu_times_ms = Vec::with_capacity(SPEEDUP_BENCH_ITERATIONS);
        let mut last_cpu_out = Vec::new();
        for _ in 0..SPEEDUP_BENCH_ITERATIONS {
            let t0 = Instant::now();
            last_cpu_out = cpu_grade_rgb_reference(
                &rgb_in,
                width,
                height,
                &parity_recipe,
                Some(FilmStockId::Chrome64),
            );
            cpu_times_ms.push(t0.elapsed().as_secs_f32() * MILLIS_PER_SECOND);
        }

        let gpu_ms = mean_ms(&gpu_times_ms);
        let cpu_ms = mean_ms(&cpu_times_ms);
        let speedup = cpu_ms / gpu_ms.max(f32::EPSILON);
        let mae = compute_mean_abs_diff(&warm_gpu, &last_cpu_out);
        let mae_pct = (mae / U8_MAX_F32) * PERCENT_SCALE;

        println!(
            "  {label:<15} ({width}x{height}): GPU = {gpu_ms:>7.2} ms | CPU Rayon = {cpu_ms:>7.2} ms | speedup = {speedup:>5.2}x | MAE = {mae:.2} LSB ({mae_pct:.2}%)"
        );
        assert!(
            mae <= MAX_GPU_CPU_MEAN_ABS_DIFF,
            "{label} GPU vs CPU MAE {mae:.3} exceeds {MAX_GPU_CPU_MEAN_ABS_DIFF} LSB"
        );
    }

    bench_tiled_raw_speedup(&pipeline, &parity_recipe, &lut_33);
}
