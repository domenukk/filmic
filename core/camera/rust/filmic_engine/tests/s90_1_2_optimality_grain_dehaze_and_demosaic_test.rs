//! Wave S90.1 + S90.2 behavioral, parity, and full-pipeline closure tests:
//! 1. `P0.1`: Vulkan preview Frame-0 gate, compile pause guard, and warm-cache zero-sleep warmup.
//! 2. `P0.2`: Film grain true factor correlation, `Chrome64` `1280×850` low chromatic grain,
//!    cross-resolution AA stability, inverted Bleach-Bypass polarity fix, and GPU↔CPU parity.
//! 3. `P0.3`: Full-pipeline `--demosaic` (`rcd` byte-exact unframed + framed + HDR gain-map,
//!    `mhc`/`neural`/`half-size` preserving `OpcodeList3` `TrimBounds`, `batch`, X-Trans rejection).
//! 4. `P1.1`–`P1.2` & `P1.5`: Fast `s=4`/`s=1` guided dehaze + push-constant/shared-mem Local
//!    Laplacian GPU↔CPU `<= 1 LSB` parity, delta-`u16` `.cube` LUT precision, and WGSL stripping.

use std::{
    fs,
    path::Path,
    sync::{Arc, Barrier, OnceLock},
    thread,
    time::{Duration, Instant},
};

use cube_lut::CubeLut3D;
use dng_io::{
    BayerCfa, DngCompressionMode, DngFixVignetteRadialOpcode, DngHueSatEntry, DngHueSatMap,
    DngHueSatMapDims, DngProfileAndCfaSpec, DngProfileTableEncoding, DngProfileTables, DngSize,
    DngTrimBoundsOpcode, DngWarpRectilinearOpcode, PostRawExposureMetadata, RawCfaLayout,
    SensorBlackLevels, SensorDngMetadata, SensorDngOpticalCalibration, Srational, Urational,
    XTransCfaPattern, encode_dng_opcode_list_stream, write_mosaic_dng_with_profile_and_cfa,
};
#[cfg(any(target_os = "linux", target_os = "android"))]
use filmic_engine::shaders::shader_bindings::embedded;
use filmic_engine::{
    cli::run_from_args,
    color_science::{
        bleach_bypass::{BleachBypassMode, bleach_bypass_grain_modifiers},
        jpeg_has_iso21496_gain_map,
    },
    constants::RGB_CHANNELS,
    cpu_reference::{cpu_grade_rgb_reference, cpu_grade_scene_rec2020_plane_with_noise_reference},
    gpu_compute_pipeline::FilmicComputePipeline,
    pipeline::grading::shared_compute_device,
    presets::{FilmStockId, get_preset_lut_33, preset_for_stock},
    recipe::{DehazeMode, FilmRecipe, LocalLaplacianConfig, RecipeInputDomain, TonemapMode},
    vulkan::pipeline::filmic_shader_bundle_blake3,
    workload_priority::{
        VulkanPreviewCompileGuard, VulkanPreviewSurfaceGuard, active_vulkan_preview_surface_count,
        is_vulkan_preview_compiling, is_vulkan_preview_first_frame_presented,
        note_live_preview_frame, note_vulkan_preview_frame_presented, wait_for_gpu_warmup_slot,
        wait_for_vulkan_preview_first_frame_or_timeout, wait_until_gpu_warmup_allowed,
    },
};

const CHROME64_W: u32 = 1280;
const CHROME64_H: u32 = 850;
const CHROME64_HIGH_GRAIN: f32 = 0.81;
const MID_GRAY_U8: u8 = 124;
const MAX_CHROME64_CHROMA_DIFF_STD_LSB: f64 = 8.0;
const MIN_CHROME64_LUMA_STD_LSB: f64 = 3.0;
const MAX_GPU_CPU_PARITY_LSB: u8 = 1;
const DNG_FULL_W: u32 = 128;
const DNG_FULL_H: u32 = 96;
const DNG_TRIM_MARGIN: u32 = 8;
const DNG_TRIM_W: u32 = DNG_FULL_W - 2 * DNG_TRIM_MARGIN;
const DNG_TRIM_H: u32 = DNG_FULL_H - 2 * DNG_TRIM_MARGIN;
const DNG_BLACK_U16: u16 = 64;
const DNG_WHITE_U32: u32 = 4095;
const ILLUM_D65: u16 = 21;
const MAX_LUT_DELTA_U16_ABS_ERR: f32 = 1.6e-5;
const MAX_WARM_CACHE_WARMUP_MS: u128 = 2_500;

fn shared_pipeline() -> &'static FilmicComputePipeline {
    static PIPELINE: OnceLock<FilmicComputePipeline> = OnceLock::new();
    PIPELINE.get_or_init(|| {
        let (device, _) = shared_compute_device().expect("Vulkan ComputeDevice must be available");
        FilmicComputePipeline::new(device).expect("init shared FilmicComputePipeline")
    })
}

fn channel_stats_and_rg_corr(graded: &[u8], base_code: u8) -> (f64, f64, f64) {
    let base = f64::from(base_code);
    let (pixels, _) = graded.as_chunks::<RGB_CHANNELS>();
    let n = f64::from(u32::try_from(pixels.len()).expect("pixel count fits u32"));
    let (mut red_sq_sum, mut green_sq_sum, mut cross_rg_sum, mut sum_diff, mut sum_diff2) =
        (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    for &[r, g, _b] in pixels {
        let dr = f64::from(r) - base;
        let dg = f64::from(g) - base;
        let diff = f64::from(r) - f64::from(g);
        red_sq_sum += dr * dr;
        green_sq_sum += dg * dg;
        cross_rg_sum += dr * dg;
        sum_diff += diff;
        sum_diff2 += diff * diff;
    }
    let mean_diff = sum_diff / n;
    let std_rg_diff = (sum_diff2 / n - mean_diff * mean_diff).max(0.0).sqrt();
    let std_g = (green_sq_sum / n).sqrt();
    let denom = (red_sq_sum * green_sq_sum).sqrt().max(1.0e-12);
    (std_rg_diff, std_g, cross_rg_sum / denom)
}

fn max_abs_byte_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len(), "RGB buffers must have equal byte lengths");
    a.iter()
        .zip(b.iter())
        .map(|(&x, &y)| x.abs_diff(y))
        .max()
        .unwrap_or(0)
}

#[test]
fn s90_p0_1_frame0_gate_compile_guard_and_warm_cache_zero_sleep_warmup() {
    assert_eq!(active_vulkan_preview_surface_count(), 0);
    assert!(!wait_for_vulkan_preview_first_frame_or_timeout(20, 200));

    let ready = Arc::new(Barrier::new(2));
    let surface_a = VulkanPreviewSurfaceGuard::enter();
    let surface_b = VulkanPreviewSurfaceGuard::enter();
    assert_eq!(active_vulkan_preview_surface_count(), 2);
    assert!(!is_vulkan_preview_first_frame_presented());

    let ready_waiter = Arc::clone(&ready);
    let waiter = thread::spawn(move || {
        ready_waiter.wait();
        let t0 = Instant::now();
        let ok = wait_for_vulkan_preview_first_frame_or_timeout(20, 4_000);
        (ok, t0.elapsed())
    });
    ready.wait();
    thread::sleep(Duration::from_millis(25));
    note_vulkan_preview_frame_presented();
    let (presented, elapsed) = waiter.join().expect("frame0 waiter thread");
    assert!(presented, "Frame-0 presentation must wake condvar waiter");
    assert!(
        elapsed < Duration::from_millis(500),
        "Frame-0 wakeup took {elapsed:?}"
    );
    drop(surface_b);
    assert!(
        is_vulkan_preview_first_frame_presented(),
        "remaining surface keeps Frame-0 latched"
    );
    drop(surface_a);
    assert_eq!(active_vulkan_preview_surface_count(), 0);
    assert!(
        !is_vulkan_preview_first_frame_presented(),
        "last surface drop resets Frame-0 flag"
    );

    let compile_guard = VulkanPreviewCompileGuard::enter();
    assert!(is_vulkan_preview_compiling());
    assert!(!wait_until_gpu_warmup_allowed(15));
    let slot_ready = Arc::new(Barrier::new(2));
    let slot_ready_bg = Arc::clone(&slot_ready);
    let bg = thread::spawn(move || {
        slot_ready_bg.wait();
        wait_for_gpu_warmup_slot()
    });
    slot_ready.wait();
    thread::sleep(Duration::from_millis(20));
    drop(compile_guard);
    assert!(!is_vulkan_preview_compiling());
    let paused_ms = bg.join().expect("warmup slot waiter");
    assert!(
        paused_ms >= 10,
        "warmup slot must block while preview compiles ({paused_ms} ms)"
    );

    assert_warm_cache_zero_sleep_warmup();
}

fn assert_warm_cache_zero_sleep_warmup() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let cache_path = tmp.path().join("s90_vk_pipeline_cache.bin");
    let digest = filmic_shader_bundle_blake3();
    let Ok(cold_ctx) = gpu_compute::vulkan::Context::builder()
        .pipeline_cache_path(&cache_path)
        .shader_bundle_blake3(digest)
        .build()
    else {
        return;
    };
    let cold_pipe = FilmicComputePipeline::new(Arc::new(cold_ctx)).expect("cold pipeline");
    assert!(!cold_pipe.is_pipeline_cache_warm());
    let cold_t0 = Instant::now();
    let cold_count = cold_pipe.warmup_capture_pipelines();
    let cold_ms = cold_t0.elapsed().as_millis();
    assert!(cold_count > 0);
    drop(cold_pipe);

    let warm_ctx = gpu_compute::vulkan::Context::builder()
        .pipeline_cache_path(&cache_path)
        .shader_bundle_blake3(digest)
        .build()
        .expect("warm context");
    let warm_pipe = FilmicComputePipeline::new(Arc::new(warm_ctx)).expect("warm pipeline");
    assert!(
        warm_pipe.is_pipeline_cache_warm(),
        "seeded VkPipelineCache must report warm"
    );
    let is_software_adapter = matches!(
        warm_pipe.device().caps().kind_hint,
        gpu_compute::DeviceKindHint::Cpu
    );
    note_live_preview_frame();
    let mut observed = 0_usize;
    let mut sync_callbacks = 0_usize;
    let t0 = Instant::now();
    let warm_count = warm_pipe.warmup_capture_pipelines_observed(|done| {
        observed = done;
        sync_callbacks += 1;
    });
    let warm_ms = t0.elapsed().as_millis();
    assert_eq!(warm_count, cold_count);
    assert_eq!(observed, warm_count);
    assert_eq!(
        sync_callbacks, 1,
        "warm-cache warmup must skip incremental cache syncs"
    );
    // Software Vulkan ICDs (Lavapipe) do not persist LLVM JIT machine code inside
    // `VkPipelineCache`, so compare against the unpaced `cold_ms` baseline rather than an
    // absolute wall-clock threshold; a 4.8 s sleep regression still fails the +2.5 s slack.
    let budget_ms = if is_software_adapter {
        cold_ms.saturating_add(MAX_WARM_CACHE_WARMUP_MS)
    } else {
        MAX_WARM_CACHE_WARMUP_MS
    };
    assert!(
        warm_ms < budget_ms,
        "warm-cache warmup must skip 4.8s sleeps (took {warm_ms} ms, cold={cold_ms} ms, budget={budget_ms} ms)"
    );
}

fn assert_preset_grain_correlations() {
    let expected = [
        (FilmStockId::Chrome64, 0.93_f32),
        (FilmStockId::Vivid400, 0.90),
        (FilmStockId::Tungsten800T, 0.88),
        (FilmStockId::StreetNeg, 0.86),
        (FilmStockId::NostalgicSun, 0.86),
        (FilmStockId::SundayMorning, 0.83),
        (FilmStockId::Golden200, 0.82),
        (FilmStockId::ClassicBw, 1.0),
        (FilmStockId::IronAndSilver, 1.0),
        (FilmStockId::FadedNewsprint, 1.0),
    ];
    for (stock, want) in expected {
        let got = preset_for_stock(stock).recipe.grain_color_correlation;
        assert!(
            (got - want).abs() < 1.0e-5,
            "{stock:?} grain_color_correlation got {got}, expected {want}"
        );
    }
}

#[test]
fn s90_p0_2_grain_true_correlation_chrome64_low_chroma_and_bleach_bypass_mono() {
    const FACTOR_W: u32 = 256;
    const FACTOR_H: u32 = 256;
    const TARGET_RHO: f32 = 0.50;
    const MIN_FACTOR_CORR: f64 = 0.40;
    const MAX_FACTOR_CORR: f64 = 0.62;
    const BB_BASE_CORR: f32 = 0.55;
    const PARITY_W: u32 = 96;
    const PARITY_H: u32 = 72;

    assert_preset_grain_correlations();
    let pipeline = shared_pipeline();

    let chrome_lut = get_preset_lut_33(FilmStockId::Chrome64).expect("Chrome64 LUT");
    let mut chrome_recipe = preset_for_stock(FilmStockId::Chrome64)
        .recipe
        .for_rgb_input();
    chrome_recipe.grain_amount = CHROME64_HIGH_GRAIN;
    chrome_recipe.time = 1.37;
    let mid_gray = vec![MID_GRAY_U8; (CHROME64_W * CHROME64_H) as usize * RGB_CHANNELS];
    let graded = pipeline
        .process_rgb(
            &mid_gray,
            CHROME64_W,
            CHROME64_H,
            &chrome_recipe,
            Some(&chrome_lut),
        )
        .expect("grade Chrome64 1280x850");
    let (chroma_diff_std, luma_std, rg_corr) = channel_stats_and_rg_corr(&graded, MID_GRAY_U8);
    assert!(
        chroma_diff_std <= MAX_CHROME64_CHROMA_DIFF_STD_LSB,
        "Chrome64 grain=0.81 chromatic std(R-G)={chroma_diff_std:.2} LSB exceeds {MAX_CHROME64_CHROMA_DIFF_STD_LSB}"
    );
    assert!(
        luma_std >= MIN_CHROME64_LUMA_STD_LSB && rg_corr >= 0.85,
        "Chrome64 grain must preserve organic silver-halide luma std={luma_std:.2} & corr={rg_corr:.3}"
    );

    let neutral = FilmRecipe {
        is_raw: RecipeInputDomain::Rgb,
        tonemap_mode: TonemapMode::AgX,
        grain_amount: 0.55,
        grain_roughness: 0.5,
        grain_color_correlation: TARGET_RHO,
        time: 2.25,
        ..FilmRecipe::default()
    };
    let factor_src = vec![MID_GRAY_U8; (FACTOR_W * FACTOR_H) as usize * RGB_CHANNELS];
    let factor_cpu = cpu_grade_rgb_reference(&factor_src, FACTOR_W, FACTOR_H, &neutral, None);
    let (_, _, emp_corr) = channel_stats_and_rg_corr(&factor_cpu, MID_GRAY_U8);
    assert!(
        (MIN_FACTOR_CORR..=MAX_FACTOR_CORR).contains(&emp_corr),
        "factor correlation for rho={TARGET_RHO} must be ~{TARGET_RHO} (not rho^2=0.25), got {emp_corr:.3}"
    );

    let (eff_amt, eff_rough, eff_corr) =
        bleach_bypass_grain_modifiers(0.55, 0.5, BB_BASE_CORR, BleachBypassMode::Full100, 1.0);
    assert!(eff_amt > 0.55 && eff_rough > 0.5);
    assert!(
        eff_corr > 0.85,
        "bleach bypass must drive grain_color_correlation above 0.85 (base {BB_BASE_CORR}), got {eff_corr}"
    );

    let bb_off = FilmRecipe {
        grain_color_correlation: BB_BASE_CORR,
        bleach_bypass_mode: BleachBypassMode::None,
        bleach_bypass_intensity: 0.0,
        ..neutral
    };
    let shader_bb = bb_off
        .clone()
        .with_bleach_bypass(BleachBypassMode::Full100, 1.0);
    let parity_src = vec![MID_GRAY_U8; (PARITY_W * PARITY_H) as usize * RGB_CHANNELS];
    let gpu_off = pipeline
        .process_rgb(&parity_src, PARITY_W, PARITY_H, &bb_off, None)
        .expect("gpu bb off");
    let gpu_bb = pipeline
        .process_rgb(&parity_src, PARITY_W, PARITY_H, &shader_bb, None)
        .expect("gpu bb on");
    let cpu_bb = cpu_grade_rgb_reference(&parity_src, PARITY_W, PARITY_H, &shader_bb, None);
    let (_, _, corr_off) = channel_stats_and_rg_corr(&gpu_off, MID_GRAY_U8);
    let (_, _, corr_bb) = channel_stats_and_rg_corr(&gpu_bb, MID_GRAY_U8);
    assert!(
        corr_bb > corr_off + 0.20 && corr_bb > 0.82,
        "shader bleach bypass must increase R/G grain correlation toward 1.0 (off={corr_off:.3}, bb={corr_bb:.3})"
    );
    let diff = max_abs_byte_diff(&gpu_bb, &cpu_bb);
    assert!(
        diff <= MAX_GPU_CPU_PARITY_LSB,
        "GPU vs CPU grain+bleach-bypass max diff = {diff} LSB"
    );
}

#[test]
fn s90_p0_2_grain_cross_resolution_640p_vs_2048p_avoids_coarse_overpump() {
    const LOW_W: u32 = 640;
    const LOW_H: u32 = 426;
    const HIGH_W: u32 = 2048;
    const HIGH_H: u32 = 256;
    let pipeline = shared_pipeline();
    let recipe = FilmRecipe {
        is_raw: RecipeInputDomain::Rgb,
        tonemap_mode: TonemapMode::AgX,
        grain_amount: 0.45,
        grain_roughness: 0.5,
        grain_color_correlation: 0.90,
        time: 0.75,
        ..FilmRecipe::default()
    };
    let lo_src = vec![MID_GRAY_U8; (LOW_W * LOW_H) as usize * RGB_CHANNELS];
    let hi_src = vec![MID_GRAY_U8; (HIGH_W * HIGH_H) as usize * RGB_CHANNELS];
    let lo_out = pipeline
        .process_rgb(&lo_src, LOW_W, LOW_H, &recipe, None)
        .expect("640p grain");
    let hi_out = pipeline
        .process_rgb(&hi_src, HIGH_W, HIGH_H, &recipe, None)
        .expect("2048p grain");
    let (_, std_lo, _) = channel_stats_and_rg_corr(&lo_out, MID_GRAY_U8);
    let (_, std_hi, _) = channel_stats_and_rg_corr(&hi_out, MID_GRAY_U8);
    assert!(
        std_lo <= std_hi * 1.15 && std_lo >= std_hi * 0.45,
        "640p grain std={std_lo:.2} must stay consistent with 2048p std={std_hi:.2} without over-pumping"
    );
}

fn build_opcode3_trimmed_bayer_dng() -> Vec<u8> {
    let mut raw_le = Vec::with_capacity((DNG_FULL_W * DNG_FULL_H) as usize * 2);
    for y in 0..DNG_FULL_H {
        for x in 0..DNG_FULL_W {
            let grad = 700_u16 + u16::try_from((x * 14 + y * 9) % 1800).expect("grad fits u16");
            let sample = match (y & 1, x & 1) {
                (0, 0) => grad.saturating_add(220),
                (1, 1) => grad.saturating_sub(120),
                _ => grad,
            };
            raw_le.extend_from_slice(&sample.to_le_bytes());
        }
    }
    let vig = DngFixVignetteRadialOpcode {
        coeffs: [0.40, -0.08, 0.04, 0.0, 0.0],
        optical_center: (0.5, 0.5),
    };
    let warp = DngWarpRectilinearOpcode {
        plane_coeffs: vec![[1.0, -0.04, 0.01, 0.0, 0.0, 0.0]],
        optical_center: (0.5, 0.5),
    };
    let trim = DngTrimBoundsOpcode {
        top: DNG_TRIM_MARGIN as usize,
        left: DNG_TRIM_MARGIN as usize,
        bottom: (DNG_FULL_H - DNG_TRIM_MARGIN) as usize,
        right: (DNG_FULL_W - DNG_TRIM_MARGIN) as usize,
    };
    let op3_stream = encode_dng_opcode_list_stream(&[
        vig.encode_opcode_bytes(0),
        warp.encode_opcode_bytes(0),
        trim.encode_opcode_bytes(0),
    ]);
    let hsm = DngHueSatMap {
        dims: DngHueSatMapDims {
            hue_divisions: 2,
            sat_divisions: 2,
            val_divisions: 1,
        },
        entries: vec![
            DngHueSatEntry {
                hue_shift_deg: 3.0,
                sat_scale: 1.06,
                val_scale: 1.0,
            };
            4
        ],
        encoding: DngProfileTableEncoding::Linear,
    };
    let tables = DngProfileTables {
        hue_sat_map_1: Some(hsm),
        hue_sat_map_2: None,
        look_table: None,
        tone_curve: None,
        warnings: Vec::new(),
    };
    let id_cm = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0].map(Srational::from_f32);
    let meta = SensorDngMetadata {
        make: "FilmicLab",
        model: "RefCam",
        unique_camera_model: "FilmicLab RefCam",
        cfa: BayerCfa::Rggb,
        black_levels: SensorBlackLevels::Scalar(DNG_BLACK_U16),
        camera_white_level: Some(DNG_WHITE_U32),
        color_matrix_1: Some(id_cm),
        calibration_illuminant_1: Some(ILLUM_D65),
        as_shot_neutral: Some([Urational(1000, 1000); 3]),
        compression: DngCompressionMode::FastCaptureStaging,
        ..SensorDngMetadata::default()
    };
    let mut out = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut out,
        &raw_le,
        DngSize {
            width: DNG_FULL_W,
            height: DNG_FULL_H,
        },
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration {
            opcode_list_3: Some(&op3_stream),
            ..SensorDngOpticalCalibration::default()
        },
        DngProfileAndCfaSpec {
            cfa_layout: Some(RawCfaLayout::Bayer(BayerCfa::Rggb)),
            profile_tables: Some(&tables),
        },
    )
    .expect("write OpcodeList3 Bayer DNG");
    out
}

fn build_xtrans_dng() -> Vec<u8> {
    const XT_W: u32 = 36;
    const XT_H: u32 = 36;
    let raw_le: Vec<u8> = (0..(XT_W * XT_H))
        .flat_map(|_| 1200_u16.to_le_bytes())
        .collect();
    let id_cm = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0].map(Srational::from_f32);
    let meta = SensorDngMetadata {
        make: "FilmicLab",
        model: "XTransRef",
        unique_camera_model: "FilmicLab XTransRef",
        black_levels: SensorBlackLevels::Scalar(DNG_BLACK_U16),
        camera_white_level: Some(DNG_WHITE_U32),
        color_matrix_1: Some(id_cm),
        calibration_illuminant_1: Some(ILLUM_D65),
        as_shot_neutral: Some([Urational(1000, 1000); 3]),
        compression: DngCompressionMode::FastCaptureStaging,
        ..SensorDngMetadata::default()
    };
    let mut out = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut out,
        &raw_le,
        DngSize {
            width: XT_W,
            height: XT_H,
        },
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
        DngProfileAndCfaSpec {
            cfa_layout: Some(RawCfaLayout::XTrans(XTransCfaPattern::FUJIFILM_DEFAULT)),
            profile_tables: None,
        },
    )
    .expect("write X-Trans DNG");
    out
}

fn run_cli(args: &[&str]) -> Result<(), String> {
    run_from_args(args.iter().copied())
}

fn decoded_dims(path: &Path) -> (u32, u32) {
    let img = image::open(path).expect("decode output image");
    (img.width(), img.height())
}

fn assert_rcd_cli_byte_exact(tmp: &Path, dng_s: &str) {
    let def_png = tmp.join("default.png");
    let rcd_png = tmp.join("rcd.png");
    run_cli(&[
        "filmic",
        "develop",
        dng_s,
        "-p",
        "chrome-64",
        "-o",
        def_png.to_str().expect("p"),
    ])
    .expect("default develop");
    run_cli(&[
        "filmic",
        "develop",
        dng_s,
        "-p",
        "chrome-64",
        "--demosaic",
        "rcd",
        "-o",
        rcd_png.to_str().expect("p"),
    ])
    .expect("rcd develop");
    assert_eq!(decoded_dims(&def_png), (DNG_TRIM_W, DNG_TRIM_H));
    assert_eq!(
        fs::read(&rcd_png).expect("read rcd"),
        fs::read(&def_png).expect("read def"),
        "unframed `--demosaic rcd` must be byte-identical to default full pipeline"
    );

    let def_framed = tmp.join("def_framed.png");
    let rcd_framed = tmp.join("rcd_framed.png");
    run_cli(&[
        "filmic",
        "develop",
        dng_s,
        "-p",
        "golden-200",
        "--frame-style",
        "gallery-white",
        "-o",
        def_framed.to_str().expect("p"),
    ])
    .expect("default framed");
    run_cli(&[
        "filmic",
        "develop",
        dng_s,
        "-p",
        "golden-200",
        "--frame-style",
        "gallery-white",
        "--demosaic",
        "rcd",
        "-o",
        rcd_framed.to_str().expect("p"),
    ])
    .expect("rcd framed");
    assert_eq!(
        fs::read(&rcd_framed).expect("read rcd framed"),
        fs::read(&def_framed).expect("read def framed"),
        "framed `--demosaic rcd` must be byte-identical to default full pipeline"
    );
}

#[test]
fn s90_p0_3_cli_demosaic_full_pipeline_opcode3_parity_batch_and_xtrans_guard() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dng_path = tmp.path().join("op3_trim.dng");
    fs::write(&dng_path, build_opcode3_trimmed_bayer_dng()).expect("write dng");
    let dng_s = dng_path.to_str().expect("utf8 dng path");

    assert_rcd_cli_byte_exact(tmp.path(), dng_s);

    for (method, expected_dims) in [
        ("mhc", (DNG_TRIM_W, DNG_TRIM_H)),
        ("neural", (DNG_TRIM_W, DNG_TRIM_H)),
        ("half-size", (DNG_TRIM_W / 2, DNG_TRIM_H / 2)),
    ] {
        let out = tmp.path().join(format!("{method}.png"));
        run_cli(&[
            "filmic",
            "develop",
            dng_s,
            "-p",
            "chrome-64",
            "--demosaic",
            method,
            "-o",
            out.to_str().expect("p"),
        ])
        .unwrap_or_else(|e| panic!("--demosaic {method} failed: {e}"));
        assert_eq!(
            decoded_dims(&out),
            expected_dims,
            "--demosaic {method} must preserve OpcodeList3 TrimBounds geometry"
        );
    }

    let hdr_mhc = tmp.path().join("hdr_mhc_framed.jpg");
    run_cli(&[
        "filmic",
        "develop",
        dng_s,
        "-p",
        "chrome-64",
        "--demosaic",
        "mhc",
        "--frame-style",
        "gallery-white",
        "--hdr-headroom",
        "1.6",
        "-o",
        hdr_mhc.to_str().expect("p"),
    ])
    .expect("framed HDR mhc");
    assert!(
        jpeg_has_iso21496_gain_map(&fs::read(&hdr_mhc).expect("read hdr mhc")),
        "framed `--demosaic mhc --hdr-headroom` must emit ISO 21496-1 Ultra HDR gain map"
    );

    let batch_out = tmp.path().join("batch_half");
    run_cli(&[
        "filmic",
        "batch",
        dng_s,
        "-o",
        batch_out.to_str().expect("p"),
        "--format",
        "png",
        "--demosaic",
        "half-size",
        "-j",
        "2",
    ])
    .expect("filmic batch --demosaic half-size");
    assert_eq!(
        decoded_dims(&batch_out.join("op3_trim.png")),
        (DNG_TRIM_W / 2, DNG_TRIM_H / 2)
    );

    let xtrans_path = tmp.path().join("xtrans.dng");
    fs::write(&xtrans_path, build_xtrans_dng()).expect("write xtrans");
    let xtrans_out = tmp.path().join("xtrans_out.png");
    let xtrans_err = run_cli(&[
        "filmic",
        "develop",
        xtrans_path.to_str().expect("p"),
        "--demosaic",
        "mhc",
        "-o",
        xtrans_out.to_str().expect("p"),
    ])
    .expect_err("Bayer-only --demosaic mhc must reject X-Trans DNG loudly");
    assert!(
        xtrans_err.contains("X-Trans"),
        "unexpected error: {xtrans_err}"
    );
}

fn build_hazy_sky_and_ground_plane(width: u32, height: u32) -> Vec<[f32; RGB_CHANNELS]> {
    let sky_rows = height / 3;
    let mut plane = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            if y < sky_rows {
                plane.push([0.74, 0.78, 0.86]);
            } else {
                let checker = if ((x / 8) + (y / 8)) & 1 == 0 {
                    0.12_f32
                } else {
                    0.34_f32
                };
                plane.push([checker + 0.22, checker * 0.9 + 0.24, checker * 0.7 + 0.28]);
            }
        }
    }
    plane
}

#[test]
fn s90_p1_fast_guided_dehaze_llap_parity_and_delta_u16_lut_roundtrip() {
    let pipeline = shared_pipeline();

    let dehaze_recipe = FilmRecipe {
        is_raw: RecipeInputDomain::Raw,
        dehaze_amount: 0.65,
        dehaze_mode: DehazeMode::DarkChannelGuided,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    for (w, h, label) in [(192_u32, 144_u32, "fast-s4"), (48_u32, 40_u32, "micro-s1")] {
        let plane = build_hazy_sky_and_ground_plane(w, h);
        let gpu = pipeline
            .process_scene_rec2020_plane_with_noise(&plane, w, h, &dehaze_recipe, None, None)
            .expect("gpu guided dehaze");
        let cpu = cpu_grade_scene_rec2020_plane_with_noise_reference(
            &plane,
            w,
            h,
            &dehaze_recipe,
            None,
            None,
        );
        let diff = max_abs_byte_diff(&gpu, &cpu);
        assert!(
            diff <= MAX_GPU_CPU_PARITY_LSB,
            "guided dehaze ({label} {w}x{h}) GPU vs CPU max diff = {diff} LSB"
        );
    }

    let llap_recipe = FilmRecipe {
        is_raw: RecipeInputDomain::Raw,
        grain_amount: 0.0,
        local_laplacian_config: Some(LocalLaplacianConfig {
            detail_fine: 0.45,
            detail_medium: 0.35,
            detail_coarse: 0.20,
            edge_sigma: 0.18,
            shadow_lift: 0.25,
            highlight_pull: 0.20,
        }),
        ..FilmRecipe::default()
    };
    let (llap_w, llap_h) = (163_u32, 121_u32);
    let llap_plane = build_hazy_sky_and_ground_plane(llap_w, llap_h);
    let gpu_llap = pipeline
        .process_scene_rec2020_plane_with_noise(
            &llap_plane,
            llap_w,
            llap_h,
            &llap_recipe,
            None,
            None,
        )
        .expect("gpu local laplacian");
    let cpu_llap = cpu_grade_scene_rec2020_plane_with_noise_reference(
        &llap_plane,
        llap_w,
        llap_h,
        &llap_recipe,
        None,
        None,
    );
    let llap_diff = max_abs_byte_diff(&gpu_llap, &cpu_llap);
    assert!(
        llap_diff <= MAX_GPU_CPU_PARITY_LSB,
        "push-constant/shared-mem Local Laplacian GPU vs CPU max diff = {llap_diff} LSB"
    );

    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (stock, rel_cube) in [
        (FilmStockId::Chrome64, "luts/chrome_64.cube"),
        (FilmStockId::Golden200, "luts/golden_200.cube"),
        (FilmStockId::ClassicBw, "luts/classic_bw.cube"),
        (FilmStockId::FadedNewsprint, "luts/m_monochrome.cube"),
    ] {
        let embedded_lut = get_preset_lut_33(stock).expect("embedded 33^3 LUT");
        let raw_text = fs::read_to_string(manifest_dir.join(rel_cube)).expect("read .cube file");
        let ref_lut = CubeLut3D::parse(&raw_text).expect("parse .cube file");
        assert_eq!(embedded_lut.len(), ref_lut.rgba_floats.len());
        let max_err = embedded_lut
            .iter()
            .zip(&ref_lut.rgba_floats)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max);
        assert!(
            max_err <= MAX_LUT_DELTA_U16_ABS_ERR,
            "{rel_cube} delta-u16 max error {max_err} exceeds {MAX_LUT_DELTA_U16_ABS_ERR}"
        );
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    assert!(
        embedded::guided_dehaze::PRECOMPILED_POINTS[0]
            .vulkan_source
            .is_empty()
            && !embedded::viewfinder_blit::PRECOMPILED_POINTS[0]
                .webgpu_source
                .is_empty(),
        "native Vulkan builds strip duplicate WGSL .rodata while keeping viewfinder_blit"
    );
}
