//! `FilmicComputePipeline` (3D-LUT and procedural buffer path behind `pipeline::gpu::gpu_processing`)
//! vs. CPU reference parity across all 12 calibrated film stocks.

use std::sync::{Arc, Mutex};

use filmic_engine::{
    constants::RGB_CHANNELS,
    cpu_reference::cpu_grade_rgb_reference,
    pipeline::gpu::gpu_processing,
    presets::{
        CubeLut3D, FilmStockId, SHADER_BUFFER_LUT_DIM, preset_for_stock, resolve_active_lut_33,
        set_active_custom_lut_33,
    },
};

static CUSTOM_LUT_TEST_MUTEX: Mutex<()> = Mutex::new(());

const SCENE_SIZE: u32 = 32;
const EXPECTED_FILM_STOCK_COUNT: usize = 12;
const BAND_HEIGHT: u32 = 8;
/// Rows trimmed from each band edge so blur and halation bleed between bands is ignored.
const BAND_EDGE_TRIM: u32 = 2;
const JPEG_QUALITY: u8 = 100;
/// White sky, yellow-green attic, terracotta roof, green wall.
const BAND_COLORS: [[u8; 3]; 4] = [
    [255, 255, 255],
    [219, 254, 90],
    [172, 115, 91],
    [52, 214, 101],
];
/// Twice the largest GPU/CPU band-mean gap measured on lavapipe (2.8 LSB); a broken LUT upload
/// is off by ~250 LSB.
const MAX_BAND_MEAN_DIFF_LSB: f64 = 6.0;
const MAX_STOCK_MEAN_ABS_DIFF_LSB: f64 = 2.0;

fn four_band_scene() -> Vec<u8> {
    (0..SCENE_SIZE)
        .flat_map(|y| {
            let color = BAND_COLORS[(y / BAND_HEIGHT) as usize];
            (0..SCENE_SIZE).flat_map(move |_| color)
        })
        .collect()
}

/// Per-channel mean over the interior rows of `band`.
fn band_interior_means(rgb: &[u8], band: u32) -> [f64; RGB_CHANNELS] {
    let rows = (band * BAND_HEIGHT + BAND_EDGE_TRIM)..((band + 1) * BAND_HEIGHT - BAND_EDGE_TRIM);
    let row_bytes = SCENE_SIZE as usize * RGB_CHANNELS;
    let mut sums = [0.0_f64; RGB_CHANNELS];
    let mut count = 0_u32;
    for row in rows {
        let start = row as usize * row_bytes;
        for px in rgb[start..start + row_bytes].as_chunks::<RGB_CHANNELS>().0 {
            for (sum, &value) in sums.iter_mut().zip(px) {
                *sum += f64::from(value);
            }
            count += 1;
        }
    }
    sums.map(|sum| sum / f64::from(count))
}

#[test]
fn gpu_pipeline_matches_cpu_reference_for_every_lut_stock() {
    let _lut_guard = CUSTOM_LUT_TEST_MUTEX
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    set_active_custom_lut_33(None).expect("clear custom LUT");
    if let Err(err) = gpu_compute::vulkan::Context::new() {
        eprintln!("skipping FilmicComputePipeline LUT parity: no Vulkan device ({err})");
        return;
    }
    let rgb = four_band_scene();
    let all_stocks = FilmStockId::all();
    assert_eq!(
        all_stocks.len(),
        EXPECTED_FILM_STOCK_COUNT,
        "expected all {EXPECTED_FILM_STOCK_COUNT} film stocks"
    );

    for &stock in all_stocks {
        let recipe = preset_for_stock(stock).recipe;
        let gpu_jpeg = gpu_processing(&rgb, &recipe, SCENE_SIZE, SCENE_SIZE, JPEG_QUALITY)
            .unwrap_or_else(|e| panic!("{stock:?}: GPU processing failed: {e}"));
        let gpu = image::load_from_memory(&gpu_jpeg)
            .expect("decode GPU JPEG")
            .to_rgb8()
            .into_raw();
        let cpu = cpu_grade_rgb_reference(
            &rgb,
            SCENE_SIZE,
            SCENE_SIZE,
            &recipe.for_rgb_input(),
            Some(stock),
        );
        for band in 0..(SCENE_SIZE / BAND_HEIGHT) {
            let gpu_means = band_interior_means(&gpu, band);
            let cpu_means = band_interior_means(&cpu, band);
            for (channel, (g, c)) in gpu_means.iter().zip(&cpu_means).enumerate() {
                assert!(
                    (g - c).abs() <= MAX_BAND_MEAN_DIFF_LSB,
                    "{stock:?} band {band} channel {channel}: GPU {gpu_means:.1?} vs CPU \
                     {cpu_means:.1?}"
                );
            }
        }
    }
}

fn assert_bayer_u16_gpu_pipeline_distinct_across_stocks(
    pipeline: &filmic_engine::gpu_compute_pipeline::FilmicComputePipeline,
) {
    use filmic_engine::scopes::SyntheticScenePreset;

    let bayer_u16_le = filmic_engine::scopes::generate_synthetic_bayer_16bit_le(
        SyntheticScenePreset::ColorCheckerStudio,
        SCENE_SIZE,
        SCENE_SIZE,
        400,
        1.0 / 125.0,
        1.2,
        0.0,
    );
    let mut bayer_outputs: Vec<(FilmStockId, Vec<u8>)> =
        Vec::with_capacity(FilmStockId::all().len());
    for &stock in FilmStockId::all() {
        let mut raw_recipe = preset_for_stock(stock).recipe.for_raw_input();
        raw_recipe.grain_amount = 0.0;
        let lut_opt = resolve_active_lut_33(Some(stock));
        let lut_slice = lut_opt.as_deref().map(Vec::as_slice);
        let gpu_raw_out = pipeline
            .process(
                &bayer_u16_le,
                SCENE_SIZE,
                SCENE_SIZE,
                &raw_recipe,
                lut_slice,
            )
            .unwrap_or_else(|e| panic!("{stock:?}: FilmicComputePipeline::process failed: {e}"));
        assert_eq!(
            gpu_raw_out.len(),
            (SCENE_SIZE * SCENE_SIZE) as usize * RGB_CHANNELS
        );
        bayer_outputs.push((stock, gpu_raw_out));
    }

    for i in 0..bayer_outputs.len() {
        for j in (i + 1)..bayer_outputs.len() {
            let (s_a, ref buf_a) = bayer_outputs[i];
            let (s_b, ref buf_b) = bayer_outputs[j];
            assert_ne!(
                buf_a, buf_b,
                "GPU Bayer RAW output for {s_a:?} and {s_b:?} must be distinct"
            );
        }
    }
}

#[test]
fn filmic_compute_pipeline_matches_cpu_reference_across_all_10_calibrated_film_stocks() {
    use filmic_engine::{
        gpu_compute_pipeline::FilmicComputePipeline,
        scopes::{SyntheticScenePreset, generate_synthetic_rgb_frame},
    };

    let _lut_guard = CUSTOM_LUT_TEST_MUTEX
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    set_active_custom_lut_33(None).expect("clear custom LUT");

    let Ok(ctx) = gpu_compute::vulkan::Context::new() else {
        eprintln!(
            "skipping FilmicComputePipeline {EXPECTED_FILM_STOCK_COUNT}-stock parity: no Vulkan device"
        );
        return;
    };
    let device: Arc<dyn gpu_compute::ComputeDevice> = Arc::new(ctx);
    let pipeline =
        FilmicComputePipeline::new(device).expect("FilmicComputePipeline::new should succeed");

    let rgb = generate_synthetic_rgb_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        SCENE_SIZE,
        SCENE_SIZE,
        400,
        1.0 / 125.0,
        1.2,
        0.0,
    );

    for &stock in FilmStockId::all() {
        let mut recipe = preset_for_stock(stock).recipe.for_rgb_input();
        // Zero stochastic grain so we test exact deterministic GPU vs CPU color/tone/spatial parity.
        recipe.grain_amount = 0.0;

        let lut_opt = resolve_active_lut_33(Some(stock));
        let lut_slice = lut_opt.as_deref().map(Vec::as_slice);

        let gpu_out = pipeline
            .process_rgb(&rgb, SCENE_SIZE, SCENE_SIZE, &recipe, lut_slice)
            .unwrap_or_else(|e| {
                panic!("{stock:?}: FilmicComputePipeline::process_rgb failed: {e}")
            });
        let cpu_out = cpu_grade_rgb_reference(&rgb, SCENE_SIZE, SCENE_SIZE, &recipe, Some(stock));

        assert_eq!(gpu_out.len(), cpu_out.len());
        let total_abs_diff: u32 = gpu_out
            .iter()
            .zip(&cpu_out)
            .map(|(&g, &c)| u32::from(g.abs_diff(c)))
            .sum();
        let len_u32 = u32::try_from(gpu_out.len()).expect("small buffer len fits in u32");
        let mean_abs_diff = f64::from(total_abs_diff) / f64::from(len_u32);
        assert!(
            mean_abs_diff <= MAX_STOCK_MEAN_ABS_DIFF_LSB,
            "{stock:?}: GPU vs CPU mean_abs_diff = {mean_abs_diff:.3} LSB (> {MAX_STOCK_MEAN_ABS_DIFF_LSB})"
        );
    }

    assert_bayer_u16_gpu_pipeline_distinct_across_stocks(&pipeline);
}

#[test]
fn image3d_with_data_uploads_one_shot_and_rejects_mismatched_slice() {
    let Ok(ctx) = gpu_compute::vulkan::Context::new() else {
        eprintln!("skipping Image3D::with_data test: no Vulkan device");
        return;
    };
    let valid_cube = vec![0.5_f32; 2 * 2 * 2 * 4];
    let img = gpu_compute::vulkan::Image3D::with_data(&ctx, 2, &valid_cube)
        .expect("Image3D::with_data should succeed for valid 2x2x2 RGBA32F slice");
    assert_eq!(img.size(), 2);

    let short_slice = vec![0.5_f32; 2 * 2 * 2 * 4 - 1];
    let err = gpu_compute::vulkan::Image3D::with_data(&ctx, 2, &short_slice)
        .expect_err("Image3D::with_data should reject mismatched slice length");
    assert!(
        matches!(
            err,
            gpu_compute::vulkan::Error::OutOfBounds {
                offset: 0,
                requested: 31,
                len: 32
            }
        ),
        "unexpected error variant: {err:?}"
    );
}

fn mean_rb_channel_spread(pixels: &[u8]) -> f64 {
    let chunks = pixels.as_chunks::<RGB_CHANNELS>().0;
    let sum: f64 = chunks
        .iter()
        .map(|px| f64::from(px[0].abs_diff(px[2])))
        .sum();
    sum / f64::from(u32::try_from(chunks.len()).expect("pixel count fits u32"))
}

fn assert_gpu_custom_lut_parity_and_bayer_tint(
    rgb: &[u8],
    rgb_recipe: &filmic_engine::recipe::FilmRecipe,
    raw_recipe: &filmic_engine::recipe::FilmRecipe,
    cpu_rgb: &[u8],
    cpu_raw: &[u8],
    lut_33: &[f32],
    min_spread_lsb: f64,
) {
    use filmic_engine::{
        gpu_compute_pipeline::FilmicComputePipeline,
        scopes::{SyntheticScenePreset, generate_synthetic_bayer_16bit_le},
    };

    let Ok(ctx) = gpu_compute::vulkan::Context::new() else {
        eprintln!("skipping GPU custom LUT parity assertions: no Vulkan device");
        return;
    };
    let device: Arc<dyn gpu_compute::ComputeDevice> = Arc::new(ctx);
    let pipeline = FilmicComputePipeline::new(device).expect("FilmicComputePipeline::new");

    for (label, recipe, cpu_ref) in [
        ("RGB (is_raw=0)", rgb_recipe, cpu_rgb),
        ("RAW (is_raw=1)", raw_recipe, cpu_raw),
    ] {
        let gpu_out = pipeline
            .process_rgb(rgb, SCENE_SIZE, SCENE_SIZE, recipe, Some(lut_33))
            .unwrap_or_else(|e| panic!("{label}: GPU process_rgb with custom LUT failed: {e}"));
        let total_diff: u32 = gpu_out
            .iter()
            .zip(cpu_ref)
            .map(|(&g, &c)| u32::from(g.abs_diff(c)))
            .sum();
        let mean_diff = f64::from(total_diff)
            / f64::from(u32::try_from(gpu_out.len()).expect("len fits in u32"));
        assert!(
            mean_diff <= MAX_STOCK_MEAN_ABS_DIFF_LSB,
            "{label}: custom LUT GPU vs CPU mean_abs_diff = {mean_diff:.3} LSB (> {MAX_STOCK_MEAN_ABS_DIFF_LSB})"
        );
    }

    let bayer_u16 = generate_synthetic_bayer_16bit_le(
        SyntheticScenePreset::ColorCheckerStudio,
        SCENE_SIZE,
        SCENE_SIZE,
        400,
        1.0 / 125.0,
        1.2,
        0.0,
    );
    let gpu_bayer_with_lut = pipeline
        .process(&bayer_u16, SCENE_SIZE, SCENE_SIZE, raw_recipe, Some(lut_33))
        .expect("GPU Bayer process with custom LUT");
    let bayer_spread = mean_rb_channel_spread(&gpu_bayer_with_lut);
    assert!(
        bayer_spread >= min_spread_lsb,
        "GPU 16-bit Bayer RAW path must apply custom LUT post-grade: spread = {bayer_spread:.2} LSB"
    );
}

#[test]
fn custom_non_identity_cube_lut_preserves_cpu_gpu_and_raw_rgb_stage_parity() {
    use filmic_engine::scopes::{SyntheticScenePreset, generate_synthetic_rgb_frame};

    const CREATIVE_SEPIA_TEAL_CUBE: &str = "\
TITLE \"Creative Sepia-Teal Look\"
LUT_3D_SIZE 2
DOMAIN_MIN 0.0 0.0 0.0
DOMAIN_MAX 1.0 1.0 1.0
0.02 0.05 0.12
0.95 0.18 0.10
0.08 0.88 0.14
1.00 0.92 0.22
0.04 0.12 0.72
0.92 0.24 0.68
0.12 0.90 0.78
1.00 0.90 0.62
";
    const MIN_CREATIVE_LUT_RB_SPREAD_LSB: f64 = 12.0;

    let _lut_guard = CUSTOM_LUT_TEST_MUTEX
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    let parsed = CubeLut3D::parse(CREATIVE_SEPIA_TEAL_CUBE).expect("parse creative .cube LUT");
    assert!(!parsed.is_identity(), "creative LUT must not be identity");
    let lut_33 = Arc::new(parsed.resample_rgba_floats(SHADER_BUFFER_LUT_DIM));

    let rgb = generate_synthetic_rgb_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        SCENE_SIZE,
        SCENE_SIZE,
        400,
        1.0 / 125.0,
        1.2,
        0.0,
    );

    let mut base_mono = preset_for_stock(FilmStockId::ClassicBw).recipe;
    base_mono.grain_amount = 0.0;
    let rgb_recipe = base_mono.for_rgb_input();
    let raw_recipe = base_mono.for_raw_input();

    set_active_custom_lut_33(Some(Arc::clone(&lut_33))).expect("activate custom LUT");
    let cpu_rgb = cpu_grade_rgb_reference(&rgb, SCENE_SIZE, SCENE_SIZE, &rgb_recipe, None);
    let cpu_raw = cpu_grade_rgb_reference(&rgb, SCENE_SIZE, SCENE_SIZE, &raw_recipe, None);
    set_active_custom_lut_33(None).expect("clear custom LUT");

    let cpu_rgb_spread = mean_rb_channel_spread(&cpu_rgb);
    let cpu_raw_spread = mean_rb_channel_spread(&cpu_raw);
    assert!(
        cpu_rgb_spread >= MIN_CREATIVE_LUT_RB_SPREAD_LSB,
        "CPU RGB path must preserve post-grade custom LUT color tint: spread = {cpu_rgb_spread:.2} LSB"
    );
    assert!(
        cpu_raw_spread >= MIN_CREATIVE_LUT_RB_SPREAD_LSB,
        "CPU RAW path must apply custom LUT post-grade (after saturation=0), got spread = {cpu_raw_spread:.2} LSB"
    );

    assert_gpu_custom_lut_parity_and_bayer_tint(
        &rgb,
        &rgb_recipe,
        &raw_recipe,
        &cpu_rgb,
        &cpu_raw,
        &lut_33,
        MIN_CREATIVE_LUT_RB_SPREAD_LSB,
    );
}

fn build_skin_gradient_frame(width: u32, height: u32) -> Vec<u8> {
    let mut frame = vec![0_u8; (width * height) as usize * RGB_CHANNELS];
    for y in 0..height {
        let vy = u8::try_from((y * 15) / height).expect("bounded skin vertical gradient");
        for x in 0..width {
            let rx = u8::try_from((x * 95) / width).expect("bounded skin red gradient");
            let gx = u8::try_from((x * 85) / width).expect("bounded skin green gradient");
            let bx = u8::try_from((x * 75) / width).expect("bounded skin blue gradient");
            let idx = (y * width + x) as usize * RGB_CHANNELS;
            frame[idx] = 140_u8.saturating_add(rx);
            frame[idx + 1] = 100_u8.saturating_add(gx).saturating_add(vy / 2);
            frame[idx + 2] = 80_u8.saturating_add(bx).saturating_add(vy);
        }
    }
    frame
}

fn assert_wgpu_rgb_matches_cpu(label: &str, gpu: &[u8], cpu: &[u8], max_outlier_lsb: Option<u8>) {
    assert_eq!(gpu.len(), cpu.len(), "{label}: buffer length mismatch");
    let mut max_diff = 0_u8;
    let mut outliers = 0_usize;
    let mut sum_diff = 0_u32;
    for (&g, &c) in gpu.iter().zip(cpu) {
        let d = g.abs_diff(c);
        max_diff = max_diff.max(d);
        if max_outlier_lsb.is_some_and(|limit| d > limit) {
            outliers += 1;
        }
        sum_diff = sum_diff.saturating_add(u32::from(d));
    }
    let len_u32 = u32::try_from(gpu.len()).expect("small parity buffer fits u32");
    let mean_diff = f64::from(sum_diff) / f64::from(len_u32);
    assert!(
        mean_diff <= MAX_STOCK_MEAN_ABS_DIFF_LSB && outliers == 0,
        "wgpu {label}: mean_abs_diff={mean_diff:.3} LSB max={max_diff} outliers={outliers}"
    );
}

#[test]
fn wgpu_compute_pipeline_matches_cpu_reference_across_all_stocks_and_skin_gradient() {
    use filmic_engine::{
        gpu_compute_pipeline::FilmicComputePipeline,
        scopes::{SyntheticScenePreset, generate_synthetic_rgb_frame},
    };

    const SKIN_W: u32 = 96;
    const SKIN_H: u32 = 128;
    const SKIN_TEST_TIME_SEC: f32 = 1.25;
    const MAX_SKIN_OUTLIER_LSB: u8 = 16;

    let _lut_guard = CUSTOM_LUT_TEST_MUTEX
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    set_active_custom_lut_33(None).expect("clear custom LUT");

    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "windows"))]
    let device: Arc<dyn gpu_compute::ComputeDevice> = {
        let Ok(wgpu_dev) = gpu_compute::wgpu::WgpuDevice::new() else {
            eprintln!("skipping wgpu parity: no WgpuDevice");
            return;
        };
        Arc::new(wgpu_dev)
    };
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "windows")))]
    let Some((device, _)) = filmic_engine::pipeline::grading::shared_compute_device() else {
        eprintln!("skipping GPU LUT parity: no shared ComputeDevice");
        return;
    };
    let pipeline = FilmicComputePipeline::new(device).expect("FilmicComputePipeline::new");

    let rgb = generate_synthetic_rgb_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        SCENE_SIZE,
        SCENE_SIZE,
        400,
        1.0 / 125.0,
        1.2,
        0.0,
    );
    for &stock in FilmStockId::all() {
        let mut recipe = preset_for_stock(stock).recipe.for_rgb_input();
        recipe.grain_amount = 0.0;
        let lut_opt = resolve_active_lut_33(Some(stock));
        let gpu_out = pipeline
            .process_rgb(
                &rgb,
                SCENE_SIZE,
                SCENE_SIZE,
                &recipe,
                lut_opt.as_deref().map(Vec::as_slice),
            )
            .unwrap_or_else(|e| panic!("wgpu {stock:?} failed: {e}"));
        let cpu_out = cpu_grade_rgb_reference(&rgb, SCENE_SIZE, SCENE_SIZE, &recipe, Some(stock));
        assert_wgpu_rgb_matches_cpu(&format!("{stock:?}"), &gpu_out, &cpu_out, None);
    }

    let skin_frame = build_skin_gradient_frame(SKIN_W, SKIN_H);
    let mut dst_gpu = vec![0_u8; skin_frame.len()];
    for stock in [
        FilmStockId::Standard,
        FilmStockId::NostalgicSun,
        FilmStockId::Golden200,
        FilmStockId::Vivid400,
        FilmStockId::SundayMorning,
    ] {
        let mut recipe = preset_for_stock(stock)
            .recipe
            .for_live_preview()
            .for_rgb_input();
        recipe.time = SKIN_TEST_TIME_SEC;
        let lut_opt = resolve_active_lut_33(Some(stock));
        pipeline
            .process_rgb_into(
                &skin_frame,
                &mut dst_gpu,
                SKIN_W,
                SKIN_H,
                &recipe,
                lut_opt.as_deref().map(Vec::as_slice),
            )
            .expect("process_rgb_into skin gradient must succeed");
        let cpu_out = cpu_grade_rgb_reference(&skin_frame, SKIN_W, SKIN_H, &recipe, Some(stock));
        assert_wgpu_rgb_matches_cpu(
            &format!("{stock:?} skin"),
            &dst_gpu,
            &cpu_out,
            Some(MAX_SKIN_OUTLIER_LSB),
        );
    }
}
