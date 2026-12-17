//! Deterministic Wave S62 (`S62.1` + `S62.7`) live-preview fast-path parity suite:
//! 1. Single-pass fused 3×3 Opponent `YCbCr` bilateral + Wiener WGSL (`PREVIEW = true`) vs
//!    1:1 CPU reference (`<= 2 LSB`) and full 5×5 patch NLM capture (`<= 1.5 LSB` on `ColorChecker`).
//! 2. WebGPU hardware trilinear 3D LUT (`SPEC_LUT_FILTER_MODE == 1`) vs tetrahedral 3D LUT
//!    across all 4 embedded `33^3` film stocks (`<= 0.5 LSB` mean).
//! 3. 2-octave packed-byte Irwin-Hall preview CMY grain unbiasedness & RMS parity with 3-octave
//!    capture CMY grain.

use std::sync::Arc;

use filmic_engine::{
    color_science::{LutColorSpace, LutInterpolationMode, evaluate_lut_in_space_cpu},
    cpu_reference::{
        cpu_grade_float_plane_reference,
        spatial_denoise::apply_opponent_ycbcr_3x3_preview_bilateral_and_wiener_pixel,
    },
    gpu_compute_kernels::{
        FilmSimUniforms, FilmicComputePipeline, RgbaPixel, create_push_constants,
    },
    pipeline::grading::shared_compute_device,
    presets::{FilmStockId, get_preset_lut_33},
    recipe::FilmRecipe,
    scopes::{SyntheticScenePreset, generate_synthetic_rgb_frame},
    shaders::render_specialized_film_grade_with_mode,
    web_preview::plan::{GradePipelineKey, expand_live_grade_shader},
};
use gpu_compute::TypedBuffer;

fn shared_test_pipeline() -> FilmicComputePipeline {
    let (device, _label) = shared_compute_device().expect("Vulkan/Lavapipe ComputeDevice required");
    FilmicComputePipeline::new(device).expect("FilmicComputePipeline::new")
}

fn usize_to_f32(v: usize) -> f32 {
    f32::from(u16::try_from(v).expect("bounded test coordinate/count fits u16"))
}

fn build_noisy_skin_and_edge_plane(w: usize, h: usize) -> (Vec<[f32; 3]>, Vec<RgbaPixel>) {
    const HASH_MULT_X: u32 = 374_761_393;
    const HASH_MULT_Y: u32 = 668_265_263;
    const HASH_MIX: u32 = 1_274_126_177;
    const HASH_MASK: u32 = 0xFF;
    const HASH_INV_HALF: f32 = 1.0 / 127.5;
    const CHROMA_NOISE_AMP: f32 = 0.075;
    const LUMA_NOISE_AMP: f32 = 0.035;
    const SKIN_BASE_RGB: [f32; 3] = [0.68, 0.50, 0.39];
    const TEAL_BASE_RGB: [f32; 3] = [0.24, 0.56, 0.62];
    const SPIKE_INTERVAL: usize = 11;
    const SPIKE_DELTA: f32 = 0.24;

    let mut plane = vec![[0.0_f32; 3]; w * h];
    let mut rgba = vec![[0.0_f32; 4]; w * h];
    for py in 0..h {
        let uy = u32::try_from(py).expect("bounded height");
        for px in 0..w {
            let ux = u32::try_from(px).expect("bounded width");
            let base = if px < w / 2 {
                SKIN_BASE_RGB
            } else {
                TEAL_BASE_RGB
            };
            let h0 = ux
                .wrapping_mul(HASH_MULT_X)
                .wrapping_add(uy.wrapping_mul(HASH_MULT_Y))
                .wrapping_mul(HASH_MIX);
            let n_r =
                f32::from(u8::try_from((h0 >> 16) & HASH_MASK).expect("u8")) * HASH_INV_HALF - 1.0;
            let n_g =
                f32::from(u8::try_from((h0 >> 8) & HASH_MASK).expect("u8")) * HASH_INV_HALF - 1.0;
            let n_b = f32::from(u8::try_from(h0 & HASH_MASK).expect("u8")) * HASH_INV_HALF - 1.0;
            let is_spike = (px % SPIKE_INTERVAL == 5) && (py % SPIKE_INTERVAL == 5);
            let spike_r = if is_spike { SPIKE_DELTA } else { 0.0 };
            let rgb = [
                (base[0] + n_r * CHROMA_NOISE_AMP + n_g * LUMA_NOISE_AMP + spike_r)
                    .clamp(0.02, 0.98),
                (base[1] + n_g * LUMA_NOISE_AMP).clamp(0.02, 0.98),
                (base[2] + n_b * CHROMA_NOISE_AMP + n_g * LUMA_NOISE_AMP - spike_r * 0.5)
                    .clamp(0.02, 0.98),
            ];
            let idx = py * w + px;
            plane[idx] = rgb;
            rgba[idx] = [rgb[0], rgb[1], rgb[2], 1.0];
        }
    }
    (plane, rgba)
}

#[test]
fn preview_shader_specialization_separates_preview_and_capture_paths() {
    let web_preview_wgsl = expand_live_grade_shader(GradePipelineKey {
        lut_enabled: true,
        tonemap_mode: 0,
    })
    .expect("WebGPU PREVIEW shader expansion");
    assert!(
        web_preview_wgsl.contains("NLM_PREVIEW_SEARCH_RADIUS")
            && web_preview_wgsl.contains("eval_bilateral_3x3_opponent_denoise("),
        "PREVIEW shader must use single-pass fused 3x3 bilateral fast path"
    );
    assert!(
        !web_preview_wgsl.contains("-NLM_SEARCH_RADIUS"),
        "PREVIEW shader must strip 5x5 patch NLM loop at template expansion"
    );
    assert!(
        web_preview_wgsl.contains("textureSampleLevel(lut_tex, lut_samp"),
        "WebGPU PREVIEW shader with LUT must use 1-cycle hardware trilinear LUT sampling"
    );
    assert!(
        web_preview_wgsl.contains("apply_film_grain_preview")
            && !web_preview_wgsl.contains("= apply_film_grain("),
        "PREVIEW shader must use 2-octave packed-byte Irwin-Hall grain fast path"
    );

    let capture_wgsl = render_specialized_film_grade_with_mode(
        false,
        0,
        1,
        0,
        0,
        true,
        wgsl_tmpl::TargetDialect::Vulkan,
    )
    .expect("Capture shader expansion");
    assert!(
        capture_wgsl.contains("-NLM_SEARCH_RADIUS")
            && capture_wgsl.contains("sample_tetrahedral_lut")
            && capture_wgsl.contains("= apply_film_grain("),
        "Capture shader must retain full 5x5 patch NLM, tetrahedral LUT, and 3-octave grain"
    );
    // The fused 3x3 bilateral helper is shared with capture on purpose (light chroma-only
    // denoise takes it instead of the 5x5 patch NLM), so only the LUT and grain fast paths
    // are preview-exclusive.
    assert!(
        !capture_wgsl.contains("textureSampleLevel(lut_tex, lut_samp")
            && !capture_wgsl.contains("= apply_film_grain_preview("),
        "Capture shader must not emit live-preview fast paths"
    );
}

fn rgb_u8_to_unit_floats(bytes: &[u8]) -> Vec<[f32; 3]> {
    const INV_U8_MAX: f32 = 1.0 / 255.0;
    bytes
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&px| {
            [
                f32::from(px[0]) * INV_U8_MAX,
                f32::from(px[1]) * INV_U8_MAX,
                f32::from(px[2]) * INV_U8_MAX,
            ]
        })
        .collect()
}

fn noisy_skin_region_chroma_variance(pixels: &[[f32; 3]], w: usize, h: usize) -> f32 {
    let mut diffs = Vec::new();
    for py in 2..(h - 2) {
        for px in 2..(w / 2 - 2) {
            let rgb = pixels[py * w + px];
            diffs.push(rgb[0] - rgb[2]);
        }
    }
    let n = usize_to_f32(diffs.len());
    let mean = diffs.iter().sum::<f32>() / n;
    diffs.iter().map(|&v| (v - mean) * (v - mean)).sum::<f32>() / n
}

fn assert_preview_bilateral_matches_cpu_and_suppresses_noise(
    gpu_preview_out: &[RgbaPixel],
    cpu_preview_graded: &[u8],
    cpu_undenoised_graded: &[u8],
    w: usize,
    h: usize,
) {
    const PREVIEW_PARITY_MAX_ABS: f32 = 0.008;
    const PREVIEW_PARITY_MEAN_ABS: f32 = 0.003;
    const CHROMA_VAR_SUPPRESSION_RATIO: f32 = 0.45;

    let cpu_preview_rgb = rgb_u8_to_unit_floats(cpu_preview_graded);
    let cpu_undenoised_rgb = rgb_u8_to_unit_floats(cpu_undenoised_graded);

    let mut max_abs = 0.0_f32;
    let mut sum_abs = 0.0_f32;
    for (g, c) in gpu_preview_out.iter().zip(&cpu_preview_rgb) {
        for ch in 0..3 {
            let d = (g[ch] - c[ch]).abs();
            max_abs = max_abs.max(d);
            sum_abs += d;
        }
    }
    let mean_abs = sum_abs / (usize_to_f32(w * h) * 3.0);
    assert!(
        max_abs <= PREVIEW_PARITY_MAX_ABS && mean_abs <= PREVIEW_PARITY_MEAN_ABS,
        "GPU PREVIEW 3x3 bilateral vs CPU: max_abs={max_abs:.5}, mean_abs={mean_abs:.5}"
    );

    let gpu_preview_rgb: Vec<[f32; 3]> =
        gpu_preview_out.iter().map(|p| [p[0], p[1], p[2]]).collect();
    let var_raw = noisy_skin_region_chroma_variance(&cpu_undenoised_rgb, w, h);
    let var_denoised = noisy_skin_region_chroma_variance(&gpu_preview_rgb, w, h);
    assert!(
        var_denoised < var_raw * CHROMA_VAR_SUPPRESSION_RATIO,
        "3x3 preview bilateral chroma suppression: raw={var_raw:.6}, denoised={var_denoised:.6}"
    );
}

fn dispatch_grade_buffer(
    pipeline: &FilmicComputePipeline,
    is_preview: bool,
    in_buf: &TypedBuffer<RgbaPixel>,
    out_buf: &TypedBuffer<RgbaPixel>,
    lut_buf: &TypedBuffer<RgbaPixel>,
    dims: (u32, u32),
    recipe: &FilmRecipe,
) -> Vec<RgbaPixel> {
    let dev = pipeline.device_arc();
    let ubo = FilmSimUniforms::from_recipe(recipe, dims, None);
    let ubo_buf = TypedBuffer::<FilmSimUniforms>::uniform_from(&dev, &[ubo]).expect("ubo");
    let pc = create_push_constants(dims.0, dims.1, recipe, recipe.time, false);
    let kernel = if is_preview {
        Arc::clone(
            pipeline
                .kernels()
                .film_grade_preview
                .kernel()
                .expect("film_grade_preview"),
        )
    } else {
        Arc::clone(
            pipeline
                .kernels()
                .film_grade_capture
                .kernel()
                .expect("film_grade_capture"),
        )
    };
    let mut stream = gpu_compute::CommandStream::recording(Arc::clone(&dev)).expect("stream");
    stream
        .dispatch_pushed(
            kernel.as_ref(),
            kernel.grid(dims.0, dims.1),
            &[in_buf, out_buf, lut_buf, in_buf, &ubo_buf],
            &pc,
        )
        .expect("dispatch film_grade");
    stream.submit_and_wait().expect("submit film_grade");
    out_buf.read().expect("read film_grade output")
}

#[test]
fn preview_3x3_bilateral_denoise_matches_cpu_and_suppresses_noise() {
    const W: u32 = 64;
    const H: u32 = 48;
    const DENOISE_CHROMA: f32 = 0.55;
    const DENOISE_LUMA: f32 = 0.35;
    const LUT_33_ELEMS: usize = 33 * 33 * 33;

    let (w, h) = (W as usize, H as usize);
    let (src_plane, src_rgba) = build_noisy_skin_and_edge_plane(w, h);
    let denoise_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        denoise_chroma: DENOISE_CHROMA,
        denoise_luma: DENOISE_LUMA,
        grain_amount: 0.0,
        smart_awb: false,
        smart_exposure: false,
        ..FilmRecipe::default()
    };
    let ubo = FilmSimUniforms::from_recipe(&denoise_recipe, (W, H), None);
    let pc = create_push_constants(W, H, &denoise_recipe, denoise_recipe.time, false);
    let packed_recipe = FilmRecipe {
        denoise_chroma: pc.denoise_chroma(),
        denoise_luma: pc.denoise_luma(),
        ..denoise_recipe.clone()
    };

    let mut cpu_denoised_plane = vec![[0.0_f32; 3]; w * h];
    for py in 0..h {
        for px in 0..w {
            let idx = py * w + px;
            cpu_denoised_plane[idx] = apply_opponent_ycbcr_3x3_preview_bilateral_and_wiener_pixel(
                &src_plane,
                (w, h),
                (px, py),
                src_plane[idx],
                &packed_recipe,
                (ubo.noise_a, ubo.noise_b, ubo.luma_detail_preserve),
            );
        }
    }
    let no_denoise = FilmRecipe {
        denoise_chroma: 0.0,
        denoise_luma: 0.0,
        ..denoise_recipe.clone()
    };
    let cpu_preview_graded =
        cpu_grade_float_plane_reference(&cpu_denoised_plane, W, H, &no_denoise, None);
    let cpu_undenoised = cpu_grade_float_plane_reference(&src_plane, W, H, &no_denoise, None);

    let pipeline = shared_test_pipeline();
    let dev = pipeline.device_arc();
    let in_buf = TypedBuffer::<RgbaPixel>::storage_from(&dev, &src_rgba).expect("in_buf");
    let out_buf = TypedBuffer::<RgbaPixel>::storage(&dev, w * h).expect("out_buf");
    let lut_buf = TypedBuffer::<RgbaPixel>::storage_from(&dev, &vec![[0.0_f32; 4]; LUT_33_ELEMS])
        .expect("lut_buf");

    let gpu_preview_out = dispatch_grade_buffer(
        &pipeline,
        true,
        &in_buf,
        &out_buf,
        &lut_buf,
        (W, H),
        &denoise_recipe,
    );
    assert_preview_bilateral_matches_cpu_and_suppresses_noise(
        &gpu_preview_out,
        &cpu_preview_graded,
        &cpu_undenoised,
        w,
        h,
    );
}

#[test]
fn preview_3x3_bilateral_tracks_capture_5x5_nlm_on_colorchecker() {
    const W: u32 = 64;
    const H: u32 = 48;
    const CHROME64_DENOISE_CHROMA: f32 = 0.12;
    const CHROME64_DENOISE_LUMA: f32 = 0.03;
    const CAPTURE_TRACKING_MEAN_ABS: f32 = 0.006;
    const INV_U8_MAX: f32 = 1.0 / 255.0;
    const LUT_33_ELEMS: usize = 33 * 33 * 33;

    let (w, h) = (W as usize, H as usize);
    let pipeline = shared_test_pipeline();
    let dev = pipeline.device_arc();
    let out_buf = TypedBuffer::<RgbaPixel>::storage(&dev, w * h).expect("out_buf");
    let lut_buf = TypedBuffer::<RgbaPixel>::storage_from(&dev, &vec![[0.0_f32; 4]; LUT_33_ELEMS])
        .expect("lut_buf");
    let cc_u8 = generate_synthetic_rgb_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        W,
        H,
        200,
        1.0 / 125.0,
        1.5,
        0.0,
    );
    let cc_rgba: Vec<RgbaPixel> = cc_u8
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&c| {
            [
                f32::from(c[0]) * INV_U8_MAX,
                f32::from(c[1]) * INV_U8_MAX,
                f32::from(c[2]) * INV_U8_MAX,
                1.0,
            ]
        })
        .collect();
    let cc_in_buf = TypedBuffer::<RgbaPixel>::storage_from(&dev, &cc_rgba).expect("cc_in_buf");
    let cc_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        denoise_chroma: CHROME64_DENOISE_CHROMA,
        denoise_luma: CHROME64_DENOISE_LUMA,
        grain_amount: 0.0,
        smart_awb: false,
        smart_exposure: false,
        ..FilmRecipe::default()
    };
    let cc_prev = dispatch_grade_buffer(
        &pipeline,
        true,
        &cc_in_buf,
        &out_buf,
        &lut_buf,
        (W, H),
        &cc_recipe,
    );
    let cc_cap = dispatch_grade_buffer(
        &pipeline,
        false,
        &cc_in_buf,
        &out_buf,
        &lut_buf,
        (W, H),
        &cc_recipe,
    );
    let track_mean_abs: f32 = cc_prev
        .iter()
        .zip(&cc_cap)
        .map(|(p, c)| (p[0] - c[0]).abs() + (p[1] - c[1]).abs() + (p[2] - c[2]).abs())
        .sum::<f32>()
        / (usize_to_f32(w * h) * 3.0);
    assert!(
        track_mean_abs <= CAPTURE_TRACKING_MEAN_ABS,
        "Preview 3x3 bilateral must track Capture 5x5 NLM: mean_abs={track_mean_abs:.5}"
    );
}

fn sample_lut33_trilinear(lut_rgba: &[f32], rgb: [f32; 3]) -> [f32; 3] {
    const DIM: usize = 33;
    const MAX_CELL: u8 = 31;
    const SCALE: f32 = 32.0;

    let sc = rgb.map(|v| v.clamp(0.0, 1.0) * SCALE);
    let cell_index = |val: f32| -> usize {
        for idx in (0..=MAX_CELL).rev() {
            if val >= f32::from(idx) {
                return usize::from(idx);
            }
        }
        0
    };
    let b0 = sc.map(cell_index);
    let f = [
        sc[0] - usize_to_f32(b0[0]),
        sc[1] - usize_to_f32(b0[1]),
        sc[2] - usize_to_f32(b0[2]),
    ];
    let load = |rx: usize, gy: usize, bz: usize| -> [f32; 3] {
        let base = ((bz * DIM + gy) * DIM + rx) * 4;
        [lut_rgba[base], lut_rgba[base + 1], lut_rgba[base + 2]]
    };
    let lerp3 = |a: [f32; 3], b: [f32; 3], t: f32| -> [f32; 3] {
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
        ]
    };
    let c00 = lerp3(
        load(b0[0], b0[1], b0[2]),
        load(b0[0] + 1, b0[1], b0[2]),
        f[0],
    );
    let c10 = lerp3(
        load(b0[0], b0[1] + 1, b0[2]),
        load(b0[0] + 1, b0[1] + 1, b0[2]),
        f[0],
    );
    let c01 = lerp3(
        load(b0[0], b0[1], b0[2] + 1),
        load(b0[0] + 1, b0[1], b0[2] + 1),
        f[0],
    );
    let c11 = lerp3(
        load(b0[0], b0[1] + 1, b0[2] + 1),
        load(b0[0] + 1, b0[1] + 1, b0[2] + 1),
        f[0],
    );
    lerp3(lerp3(c00, c10, f[1]), lerp3(c01, c11, f[1]), f[2])
}

#[test]
fn preview_trilinear_lut_matches_tetrahedral_across_embedded_stocks() {
    const LUT_DIM: usize = 33;
    const LUT_TRILINEAR_MEAN_MAX: f32 = 0.002;
    const LUT_TRILINEAR_PEAK_MAX: f32 = 0.012;
    const SWEEP_STEPS: usize = 12;
    const MIN_EMBEDDED_LUT_STOCKS: usize = 5;

    let mut verified_luts = 0_usize;
    for &stock in FilmStockId::all() {
        let Some(floats) = get_preset_lut_33(stock) else {
            continue;
        };
        verified_luts += 1;
        let mut sum_err = 0.0_f32;
        let mut max_err = 0.0_f32;
        let mut count = 0_usize;
        for ri in 0..SWEEP_STEPS {
            for gi in 0..SWEEP_STEPS {
                for bi in 0..SWEEP_STEPS {
                    let rgb = [
                        (usize_to_f32(ri) + 0.37) / usize_to_f32(SWEEP_STEPS),
                        (usize_to_f32(gi) + 0.61) / usize_to_f32(SWEEP_STEPS),
                        (usize_to_f32(bi) + 0.19) / usize_to_f32(SWEEP_STEPS),
                    ];
                    let tri = sample_lut33_trilinear(&floats, rgb);
                    let tet = evaluate_lut_in_space_cpu(
                        rgb,
                        false,
                        &floats,
                        LUT_DIM,
                        LutColorSpace::PostDisplay,
                        LutInterpolationMode::Tetrahedral,
                    );
                    for ch in 0..3 {
                        let d = (tri[ch] - tet[ch]).abs();
                        sum_err += d;
                        max_err = max_err.max(d);
                        count += 1;
                    }
                }
            }
        }
        let mean_err = sum_err / usize_to_f32(count);
        assert!(
            mean_err <= LUT_TRILINEAR_MEAN_MAX && max_err <= LUT_TRILINEAR_PEAK_MAX,
            "{stock:?} trilinear vs tetrahedral LUT: mean={mean_err:.5}, max={max_err:.5}"
        );
    }
    assert!(verified_luts >= MIN_EMBEDDED_LUT_STOCKS);
}

#[test]
fn preview_two_octave_grain_matches_capture_rms_and_zero_bias() {
    // Evaluate at preview resolution where fine/mid grain octaves stay inside the Nyquist AA band
    // rather than clamping solely against the tiny-thumbnail coarse-octave ceiling.
    const W: u32 = 512;
    const H: u32 = 384;
    const LUT_33_ELEMS: usize = 33 * 33 * 33;
    const GRAIN_AMOUNT: f32 = 0.35;
    const MID_GRAY: f32 = 0.42;
    const MIN_GRAIN_RMS: f32 = 0.012;
    const MAX_GRAIN_BIAS: f32 = 0.008;
    const MAX_RMS_REL_GAP: f32 = 0.30;

    let n_px = (W * H) as usize;
    let pipeline = shared_test_pipeline();
    let dev = pipeline.device_arc();
    let flat_in = TypedBuffer::<RgbaPixel>::storage_from(
        &dev,
        &vec![[MID_GRAY, MID_GRAY, MID_GRAY, 1.0]; n_px],
    )
    .expect("flat_in");
    let out_buf = TypedBuffer::<RgbaPixel>::storage(&dev, n_px).expect("out_buf");
    let lut_buf = TypedBuffer::<RgbaPixel>::storage_from(&dev, &vec![[0.0_f32; 4]; LUT_33_ELEMS])
        .expect("lut_buf");

    let base_r = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        grain_amount: 0.0,
        smart_awb: false,
        smart_exposure: false,
        ..FilmRecipe::default()
    };
    let grain_r = FilmRecipe {
        grain_amount: GRAIN_AMOUNT,
        grain_roughness: 0.5,
        grain_color_correlation: 0.5,
        time: 0.25,
        ..base_r.clone()
    };
    let clean = dispatch_grade_buffer(
        &pipeline,
        true,
        &flat_in,
        &out_buf,
        &lut_buf,
        (W, H),
        &base_r,
    );
    let prev_g = dispatch_grade_buffer(
        &pipeline,
        true,
        &flat_in,
        &out_buf,
        &lut_buf,
        (W, H),
        &grain_r,
    );
    let cap_g = dispatch_grade_buffer(
        &pipeline,
        false,
        &flat_in,
        &out_buf,
        &lut_buf,
        (W, H),
        &grain_r,
    );

    let stats_vs_clean = |out: &[RgbaPixel]| -> (f32, f32) {
        let count_u32 = u32::try_from(out.len()).expect("test pixel count fits u32");
        let n = f64::from(count_u32) * 3.0;
        let (sum_d, sum_sq) = out
            .iter()
            .zip(&clean)
            .fold((0.0_f64, 0.0_f64), |acc, (p, c)| {
                let d0 = f64::from(p[0] - c[0]);
                let d1 = f64::from(p[1] - c[1]);
                let d2 = f64::from(p[2] - c[2]);
                (acc.0 + d0 + d1 + d2, acc.1 + d0 * d0 + d1 * d1 + d2 * d2)
            });
        #[expect(
            clippy::cast_possible_truncation,
            reason = "normalized grain mean/RMS statistics in [-1, 1] narrow cleanly to f32"
        )]
        ((sum_d / n) as f32, (sum_sq / n).sqrt() as f32)
    };
    let (prev_bias, prev_rms) = stats_vs_clean(&prev_g);
    let (_cap_bias, cap_rms) = stats_vs_clean(&cap_g);
    let rel_gap = (prev_rms - cap_rms).abs() / cap_rms.max(1e-5);
    assert!(
        prev_rms >= MIN_GRAIN_RMS
            && prev_bias.abs() <= MAX_GRAIN_BIAS
            && rel_gap <= MAX_RMS_REL_GAP,
        "preview 2-octave grain vs capture: prev_rms={prev_rms:.4}, cap_rms={cap_rms:.4}, bias={prev_bias:.5}, rel_gap={rel_gap:.3}"
    );
}

#[test]
fn framed_cli_develop_emits_true_jxl_and_webp_with_embedded_xmp_recipe() {
    use filmic_engine::{
        capture::{
            exif_xmp::{extract_recipe_from_photo_xmp, webp::is_webp},
            photo_frame::{
                PhotoFrameStyle,
                cli_framing::{
                    FrameAspectArg, FrameCliArgs, FrameRenderContext, FrameStyleArg,
                    develop_and_frame_single_file, resolve_active_preset_identity,
                },
            },
        },
        cli::resolve_recipe,
        pipeline::jxl::is_jxl,
    };

    const SRC_W: u32 = 48;
    const SRC_H: u32 = 36;
    const TEST_QUALITY: u8 = 90;
    const EXPECTED_EXPOSURE_EV: f32 = 0.65;
    const XMP_EV_TOLERANCE: f32 = 0.01;
    const PRESET_SLUG: &str = "chrome-64";

    let tmp_dir = tempfile::tempdir().expect("tempdir");
    let src_path = tmp_dir.path().join("src_scene.png");
    let src_rgb = generate_synthetic_rgb_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        SRC_W,
        SRC_H,
        100,
        1.0 / 125.0,
        1.2,
        0.0,
    );
    let src_img = image::RgbImage::from_raw(SRC_W, SRC_H, src_rgb).expect("src rgb image");
    src_img.save(&src_path).expect("write src png");

    let mut recipe = resolve_recipe(Some(PRESET_SLUG), None).expect("resolve preset recipe");
    recipe.exposure_compensation = EXPECTED_EXPOSURE_EV;
    let identity = resolve_active_preset_identity(Some(PRESET_SLUG), None, &recipe);
    let ctx = FrameRenderContext {
        recipe: &recipe,
        identity: &identity,
        style: PhotoFrameStyle::GalleryWhite,
        caption_opt: Some("Frame Test"),
        framing: FrameCliArgs {
            frame_style: FrameStyleArg::GalleryWhite,
            frame_aspect: FrameAspectArg::Original,
            hide_frame_sim: false,
            hide_frame_exif: false,
        },
        quality: TEST_QUALITY,
        bit_depth: filmic_engine::cli::OutputBitDepthArg::Bits8,
    };

    let jxl_path = tmp_dir.path().join("framed_out.jxl");
    let (jxl_bytes, jxl_w, jxl_h) =
        develop_and_frame_single_file(&src_path, &jxl_path, &ctx).expect("framed jxl develop");
    assert!(jxl_w > SRC_W && jxl_h > SRC_H, "border must expand canvas");
    assert!(is_jxl(&jxl_bytes), "framed .jxl must encode native JXL");
    let jxl_recipe = extract_recipe_from_photo_xmp(&jxl_bytes).expect("extract XMP from .jxl");
    assert_eq!(jxl_recipe.film_stock, recipe.film_stock);
    assert!(
        (jxl_recipe.exposure_compensation - EXPECTED_EXPOSURE_EV).abs() <= XMP_EV_TOLERANCE,
        "framed .jxl XMP EV mismatch: got {}",
        jxl_recipe.exposure_compensation
    );

    let webp_path = tmp_dir.path().join("framed_out.webp");
    let (webp_bytes, webp_w, webp_h) =
        develop_and_frame_single_file(&src_path, &webp_path, &ctx).expect("framed webp develop");
    assert_eq!((webp_w, webp_h), (jxl_w, jxl_h));
    assert!(is_webp(&webp_bytes), "framed .webp must encode native WebP");
    let webp_recipe = extract_recipe_from_photo_xmp(&webp_bytes).expect("extract XMP from .webp");
    assert_eq!(webp_recipe.film_stock, recipe.film_stock);
    assert!(
        (webp_recipe.exposure_compensation - EXPECTED_EXPOSURE_EV).abs() <= XMP_EV_TOLERANCE,
        "framed .webp XMP EV mismatch: got {}",
        webp_recipe.exposure_compensation
    );
}
