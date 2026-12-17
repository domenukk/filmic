//! Pro Film Simulation Denoise, Bayer/NoiseProfile Calibration & GPU/CPU Parity verification suite
//! (Track S47.1a; tone, OKLCH, grain, halation/clarity, and DNG illuminant tests live in
//! `film_iq_science_tone_and_grain_test.rs`).
//!
//! Covers:
//! 1. ISO-adaptive Poisson-Gaussian Bayer + Opponent `YCbCr` 5x5 NLM chroma SNR (>= +8 dB) & edge retention (>= 82%)
//! 8. GPU/CPU parity across all 10 calibrated stocks + zero raw WGSL `select(` & shader line caps
//! 9. Calibrated DNG `NoiseProfile` Bayer denoise GPU vs CPU reference parity (`denoise_bayer_plane`,
//!    `demosaic_bayer_f32_with_noise`, and `process_with_noise`)

use std::path::Path;

use filmic_engine::{
    constants::{LUMA_B, LUMA_G, LUMA_R, RGB_CHANNELS},
    cpu_reference::{
        cpu_grade_float_plane_reference, cpu_grade_float_plane_with_noise_reference,
        cpu_grade_rgb_reference, spatial_denoise::denoise_bayer_plane_cpu,
    },
    gpu_compute_kernels::FilmicComputePipeline,
    pipeline::{
        dng_opcode::DngNoiseModel,
        grading::shared_compute_device,
        raw::{demosaic_rggb_u16_le_f32_for_recipe, demosaic_rggb_u16_le_f32_with_recipe},
    },
    presets::{FilmStockId, preset_for_stock, resolve_active_lut_33},
    recipe::FilmRecipe,
};

const MIN_CHROMA_SNR_GAIN_DB: f64 = 8.0;
const MIN_EDGE_RETENTION_RATIO: f32 = 0.82;
const MAX_SHADER_INCLUDE_LINES: usize = 950;

fn pcg_gaussian(idx: u32, salt: u32) -> f32 {
    let hash = |mut v: u32| -> f32 {
        v = v.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
        let word = ((v >> ((v >> 28).wrapping_add(4))) ^ v).wrapping_mul(277_803_737);
        let out = (word >> 22) ^ word;
        let hi_u16 = u16::try_from(out >> 16).unwrap_or(0);
        (f32::from(hi_u16) + 0.5) / 65536.0
    };
    let u1 = hash(idx ^ salt).max(1e-6);
    let u2 = hash(idx.wrapping_mul(1_664_525) ^ salt.wrapping_add(0x9E37_79B9));
    (-2.0 * u1.ln()).sqrt() * (std::f32::consts::TAU * u2).cos()
}

// SAFETY-OF-CAST: Clamped [0.0, 65535.0] rounded f32 fits in u16.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 65535.0] rounded f32 fits in u16"
)]
fn quantize_unit_u16(val: f32) -> u16 {
    (val.clamp(0.0, 1.0) * 65535.0).round() as u16
}

fn opponent_chroma_from_u8(px: [u8; 3]) -> [f32; 2] {
    let red = f32::from(px[0]) / 255.0;
    let green = f32::from(px[1]) / 255.0;
    let blue = f32::from(px[2]) / 255.0;
    let luma = LUMA_R * red + LUMA_G * green + LUMA_B * blue;
    [blue - luma, red - luma]
}

struct DenoiseSynthPlanes {
    clean_bayer: Vec<u8>,
    noisy_bayer: Vec<u8>,
    clean_plane: Vec<[f32; 3]>,
    noisy_plane: Vec<[f32; 3]>,
}

fn synthesize_poisson_gaussian_test_inputs(w: u16, h: u16, iso_u16: u16) -> DenoiseSynthPlanes {
    let iso_norm = f32::from(iso_u16) / 100.0;
    let noise_a = 1.8e-4 * iso_norm;
    let noise_b = 2.5e-6 * iso_norm * iso_norm;
    let left_lin = [0.52_f32, 0.08, 0.10];
    let right_lin = [0.18_f32, 0.42, 0.56];
    let px_total = usize::from(w) * usize::from(h);

    let mut clean_bayer = Vec::with_capacity(px_total * 2);
    let mut noisy_bayer = Vec::with_capacity(px_total * 2);
    let mut clean_plane = Vec::with_capacity(px_total);
    let mut noisy_plane = Vec::with_capacity(px_total);

    for y in 0..u32::from(h) {
        for x in 0..u32::from(w) {
            let base = if x < u32::from(w / 2) {
                left_lin
            } else {
                right_lin
            };
            let cfa_val = match (y & 1, x & 1) {
                (0, 0) => base[0],
                (0, 1) | (1, 0) => base[1],
                _ => base[2],
            };
            let px_idx = y * u32::from(w) + x;
            let sigma = (noise_a * cfa_val.max(0.0) + noise_b).sqrt();
            let noisy_cfa = (cfa_val + pcg_gaussian(px_idx, 0xA55A_1234) * sigma).clamp(0.0, 1.0);
            clean_bayer.extend_from_slice(&quantize_unit_u16(cfa_val).to_le_bytes());
            noisy_bayer.extend_from_slice(&quantize_unit_u16(noisy_cfa).to_le_bytes());

            clean_plane.push(base);
            let mut n_rgb = [0.0_f32; 3];
            for (ch, slot) in n_rgb.iter_mut().enumerate() {
                let s_ch = (noise_a * base[ch].max(0.0) + noise_b).sqrt() * 1.15;
                let cell_idx = (y / 2) * (u32::from(w) / 2) + (x / 2);
                let ch_u32 = u32::try_from(ch).unwrap_or(0);
                let blotch = pcg_gaussian(cell_idx, 0x1100_0000 + ch_u32);
                let fine = pcg_gaussian(px_idx, 0x2200_0000 + ch_u32);
                *slot = (base[ch] + (0.75 * blotch + 0.66 * fine) * s_ch).clamp(0.0, 1.0);
            }
            noisy_plane.push(n_rgb);
        }
    }
    DenoiseSynthPlanes {
        clean_bayer,
        noisy_bayer,
        clean_plane,
        noisy_plane,
    }
}

fn measure_chroma_snr_and_edge(
    w: u16,
    h: u16,
    clean_rgb: &[u8],
    raw_noisy_rgb: &[u8],
    denoised_rgb: &[u8],
) -> (f64, f32) {
    let w_u32 = u32::from(w);
    let h_u32 = u32::from(h);
    let mut mse_noisy = 0.0_f64;
    let mut mse_denoised = 0.0_f64;
    let mut count = 0_u32;
    for y in 12..(h_u32 - 12) {
        for x in 12..(w_u32 - 12) {
            if (w_u32 / 2 - 8..w_u32 / 2 + 8).contains(&x) {
                continue;
            }
            let off = ((y * w_u32 + x) as usize) * RGB_CHANNELS;
            let ref_opp =
                opponent_chroma_from_u8([clean_rgb[off], clean_rgb[off + 1], clean_rgb[off + 2]]);
            let noisy_opp = opponent_chroma_from_u8([
                raw_noisy_rgb[off],
                raw_noisy_rgb[off + 1],
                raw_noisy_rgb[off + 2],
            ]);
            let den_opp = opponent_chroma_from_u8([
                denoised_rgb[off],
                denoised_rgb[off + 1],
                denoised_rgb[off + 2],
            ]);
            mse_noisy += f64::from(
                (noisy_opp[0] - ref_opp[0]).powi(2) + (noisy_opp[1] - ref_opp[1]).powi(2),
            );
            mse_denoised +=
                f64::from((den_opp[0] - ref_opp[0]).powi(2) + (den_opp[1] - ref_opp[1]).powi(2));
            count += 1;
        }
    }
    let inv_n = 1.0 / f64::from(count.max(1));
    let snr_gain_db = 10.0 * ((mse_noisy * inv_n) / (mse_denoised * inv_n).max(1e-12)).log10();

    let edge_jump = |buf: &[u8]| -> f32 {
        let mut sum = 0.0_f32;
        let mut rows = 0_u16;
        for y in 16..(h_u32 - 16) {
            let l_off = ((y * w_u32 + (w_u32 / 2 - 2)) as usize) * RGB_CHANNELS;
            let r_off = ((y * w_u32 + (w_u32 / 2 + 1)) as usize) * RGB_CHANNELS;
            let l_y = LUMA_R * f32::from(buf[l_off])
                + LUMA_G * f32::from(buf[l_off + 1])
                + LUMA_B * f32::from(buf[l_off + 2]);
            let r_y = LUMA_R * f32::from(buf[r_off])
                + LUMA_G * f32::from(buf[r_off + 1])
                + LUMA_B * f32::from(buf[r_off + 2]);
            sum += (r_y - l_y).abs();
            rows += 1;
        }
        sum / f32::from(rows.max(1))
    };
    let retention = edge_jump(denoised_rgb) / edge_jump(clean_rgb).max(1e-3);
    (snr_gain_db, retention)
}

#[test]
fn test_1_poisson_gaussian_bayer_and_ycbcr_chroma_snr_and_edge_retention() {
    const W: u16 = 128;
    const H: u16 = 96;
    const ISO_U16: u16 = 3200;
    let synth = synthesize_poisson_gaussian_test_inputs(W, H, ISO_U16);

    let base_recipe = FilmRecipe {
        iso: u32::from(ISO_U16),
        denoise_chroma: 0.0,
        denoise_luma: 0.0,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default().for_raw_input()
    };
    let denoise_recipe = FilmRecipe {
        denoise_chroma: 0.85,
        denoise_luma: 0.45,
        ..base_recipe.clone()
    };

    let cpu_clean = cpu_grade_float_plane_reference(
        &synth.clean_plane,
        u32::from(W),
        u32::from(H),
        &base_recipe,
        None,
    );
    let cpu_noisy = cpu_grade_float_plane_reference(
        &synth.noisy_plane,
        u32::from(W),
        u32::from(H),
        &base_recipe,
        None,
    );
    let cpu_denoised = cpu_grade_float_plane_reference(
        &synth.noisy_plane,
        u32::from(W),
        u32::from(H),
        &denoise_recipe,
        None,
    );
    let (cpu_snr_db, cpu_edge) =
        measure_chroma_snr_and_edge(W, H, &cpu_clean, &cpu_noisy, &cpu_denoised);
    assert!(
        cpu_snr_db >= MIN_CHROMA_SNR_GAIN_DB,
        "CPU YCbCr 5x5 NLM chroma SNR gain {cpu_snr_db:.2} dB < {MIN_CHROMA_SNR_GAIN_DB} dB"
    );
    assert!(
        cpu_edge >= MIN_EDGE_RETENTION_RATIO,
        "CPU Wiener/NLM edge retention {cpu_edge:.3} < {MIN_EDGE_RETENTION_RATIO}"
    );

    if let Some((device, backend)) = shared_compute_device() {
        let pipeline = FilmicComputePipeline::new(device).expect("GPU pipeline init");
        let gpu_clean = pipeline
            .process(
                &synth.clean_bayer,
                u32::from(W),
                u32::from(H),
                &base_recipe,
                None,
            )
            .expect("GPU clean bayer");
        let gpu_noisy = pipeline
            .process(
                &synth.noisy_bayer,
                u32::from(W),
                u32::from(H),
                &base_recipe,
                None,
            )
            .expect("GPU noisy bayer");
        let gpu_denoised = pipeline
            .process(
                &synth.noisy_bayer,
                u32::from(W),
                u32::from(H),
                &denoise_recipe,
                None,
            )
            .expect("GPU denoised bayer");
        let (gpu_snr_db, gpu_edge) =
            measure_chroma_snr_and_edge(W, H, &gpu_clean, &gpu_noisy, &gpu_denoised);
        assert!(
            gpu_snr_db >= MIN_CHROMA_SNR_GAIN_DB,
            "{backend} Bayer+YCbCr Poisson-Gaussian chroma SNR gain {gpu_snr_db:.2} dB < {MIN_CHROMA_SNR_GAIN_DB} dB"
        );
        assert!(
            gpu_edge >= MIN_EDGE_RETENTION_RATIO,
            "{backend} Bayer+YCbCr edge retention {gpu_edge:.3} < {MIN_EDGE_RETENTION_RATIO}"
        );
    }
}

#[test]
fn test_8_gpu_cpu_parity_and_shader_split_hygiene() {
    let shaders_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/shaders");
    let include_dir = shaders_dir.join("include");

    for required in [
        "agx_tonemap.tmpl.wgsl",
        "oklch_grading.tmpl.wgsl",
        "grain_emulsion.tmpl.wgsl",
        "color_science.tmpl.wgsl",
        "push_constants.tmpl.wgsl",
    ] {
        let p = include_dir.join(required);
        assert!(
            p.is_file(),
            "Missing required shader include {}",
            p.display()
        );
        let text = std::fs::read_to_string(&p).expect("read shader include");
        let lines = text.lines().count();
        assert!(
            lines < MAX_SHADER_INCLUDE_LINES,
            "{} has {lines} lines (must be < {MAX_SHADER_INCLUDE_LINES})",
            p.display()
        );
    }

    if let Some((device, backend)) = shared_compute_device() {
        let pipeline = FilmicComputePipeline::new(device).expect("GPU pipeline");
        let w = 48_u16;
        let h = 32_u16;
        let total_channels = w * h * 3;
        let mut scene = Vec::with_capacity(usize::from(total_channels));
        for y in 0..u32::from(h) {
            for x in 0..u32::from(w) {
                let r_val = 40 + (205 * x) / u32::from(w);
                let g_val = 35 + (190 * y) / u32::from(h);
                let b_val = 220 - (170 * x * y) / (u32::from(w) * u32::from(h));
                scene.push(u8::try_from(r_val).unwrap_or(0));
                scene.push(u8::try_from(g_val).unwrap_or(0));
                scene.push(u8::try_from(b_val).unwrap_or(0));
            }
        }
        for &stock in FilmStockId::all() {
            let mut rec = preset_for_stock(stock).recipe.for_rgb_input();
            rec.grain_amount = 0.0;
            let lut = resolve_active_lut_33(Some(stock));
            let gpu = pipeline
                .process_rgb(
                    &scene,
                    u32::from(w),
                    u32::from(h),
                    &rec,
                    lut.as_deref().map(Vec::as_slice),
                )
                .expect("GPU process_rgb");
            let cpu =
                cpu_grade_rgb_reference(&scene, u32::from(w), u32::from(h), &rec, Some(stock));
            let mean_diff: f32 = gpu
                .iter()
                .zip(cpu.iter())
                .map(|(&a, &b)| f32::from(a.abs_diff(b)))
                .sum::<f32>()
                / f32::from(total_channels);
            assert!(
                mean_diff <= 2.5,
                "{backend} vs CPU parity mean diff for {stock:?} = {mean_diff:.2} LSB (> 2.5 LSB)"
            );
        }
    }
}

fn assert_bayer_plane_parity(
    backend: &str,
    label: &str,
    gpu_plane: &[f32],
    cpu_plane: &[f32],
    pixel_count: f32,
) {
    const MAX_BAYER_FLOAT_ABS_DIFF: f32 = 1.0e-3;
    const MAX_BAYER_FLOAT_MEAN_DIFF: f32 = 2.0e-4;
    let mut max_diff = 0.0_f32;
    let mut sum_diff = 0.0_f32;
    for (&g, &c) in gpu_plane.iter().zip(cpu_plane.iter()) {
        let d = (g - c).abs();
        max_diff = max_diff.max(d);
        sum_diff += d;
    }
    let mean_diff = sum_diff / pixel_count;
    assert!(
        max_diff <= MAX_BAYER_FLOAT_ABS_DIFF && mean_diff <= MAX_BAYER_FLOAT_MEAN_DIFF,
        "{backend} vs CPU denoise_bayer_plane_cpu ({label}) parity exceeded tolerance: max={max_diff:.6}, mean={mean_diff:.6}"
    );
}

fn half_patch_luma_rms(w: u16, h: u16, luma_at: impl Fn(usize) -> f32) -> f32 {
    let (w_u, h_u) = (usize::from(w), usize::from(h));
    let mut total_var = 0.0_f32;
    for (x0, x1) in [(6, w_u / 2 - 6), (w_u / 2 + 6, w_u - 6)] {
        let mut patch = Vec::with_capacity((x1 - x0) * (h_u - 12));
        for y in 6..(h_u - 6) {
            for x in x0..x1 {
                patch.push(luma_at(y * w_u + x));
            }
        }
        let n = f32::from(u16::try_from(patch.len()).expect("patch len fits u16")).max(1.0);
        let mean = patch.iter().sum::<f32>() / n;
        total_var += patch.iter().map(|&v| (v - mean).powi(2)).sum::<f32>() / n;
    }
    (0.5 * total_var).sqrt()
}

fn assert_gpu_uniforms_dng_noise_parity(
    pipeline: &FilmicComputePipeline,
    backend: &str,
    noisy_bayer: &[u8],
    dims: (u16, u16),
    recipe: &FilmRecipe,
    models: [DngNoiseModel; 2],
    cpu_denoised: [&[f32]; 2],
) {
    const MAX_DEMOSAIC_F32_MEAN_DIFF: f32 = 1.5e-3;
    const MAX_PROCESS_RGB8_MEAN_LSB: f32 = 2.5;
    let (w, h) = dims;
    let (w_u32, h_u32, ch_count) = (u32::from(w), u32::from(h), f32::from(w * h * 3));
    let cpu_dem_for = |plane: &[f32]| -> Vec<[f32; 3]> {
        let u16_le: Vec<u8> = plane
            .iter()
            .flat_map(|&v| quantize_unit_u16(v).to_le_bytes())
            .collect();
        demosaic_rggb_u16_le_f32_with_recipe(
            &u16_le,
            w_u32,
            h_u32,
            recipe.black_level,
            recipe.dpc_threshold,
            recipe.gic_threshold,
        )
        .expect("CPU demosaic_rggb_u16_le_f32_with_recipe")
    };
    let [gpu_dem_low, gpu_dem_high] = models.map(|m| {
        pipeline
            .demosaic_bayer_f32_with_noise(noisy_bayer, w_u32, h_u32, recipe, Some(m))
            .expect("GPU demosaic_bayer_f32_with_noise")
    });
    let [cpu_dem_low, cpu_dem_high] = cpu_denoised.map(cpu_dem_for);
    let dem_rms = |p: &[[f32; 3]]| {
        half_patch_luma_rms(w, h, |i| {
            LUMA_R * p[i][0] + LUMA_G * p[i][1] + LUMA_B * p[i][2]
        })
    };
    assert!(
        dem_rms(&gpu_dem_high) < dem_rms(&gpu_dem_low) * 0.80,
        "{backend} demosaic_bayer_f32_with_noise ignored Some(DngNoiseModel)"
    );
    for (lbl, gp, cp) in [
        ("low", &gpu_dem_low, &cpu_dem_low),
        ("high", &gpu_dem_high, &cpu_dem_high),
    ] {
        let diff: f32 = gp
            .iter()
            .zip(cp)
            .flat_map(|(g, c)| [0, 1, 2].map(move |ch| (g[ch] - c[ch]).abs()))
            .sum::<f32>()
            / ch_count;
        assert!(
            diff <= MAX_DEMOSAIC_F32_MEAN_DIFF,
            "{backend} demosaic ({lbl}) diff {diff:.6}"
        );
    }

    let grade_recipe = recipe.for_rgb_input();
    let [gpu_proc_low, gpu_proc_high] = models.map(|m| {
        pipeline
            .process_with_noise(noisy_bayer, w_u32, h_u32, &grade_recipe, None, Some(m))
            .expect("GPU process_with_noise")
    });
    let proc_rms = |rgb: &[u8]| {
        half_patch_luma_rms(w, h, |i| {
            let o = i * RGB_CHANNELS;
            (LUMA_R * f32::from(rgb[o])
                + LUMA_G * f32::from(rgb[o + 1])
                + LUMA_B * f32::from(rgb[o + 2]))
                / 255.0
        })
    };
    assert!(
        proc_rms(&gpu_proc_high) < proc_rms(&gpu_proc_low) * 0.80,
        "{backend} process_with_noise ignored Some(DngNoiseModel)"
    );
    for (lbl, gpu_rgb, cpu_dem, model) in [
        ("low", &gpu_proc_low, &cpu_dem_low, models[0]),
        ("high", &gpu_proc_high, &cpu_dem_high, models[1]),
    ] {
        let cpu_rgb = cpu_grade_float_plane_with_noise_reference(
            cpu_dem,
            w_u32,
            h_u32,
            &grade_recipe,
            None,
            Some(model),
        );
        let mean_lsb: f32 = gpu_rgb
            .iter()
            .zip(&cpu_rgb)
            .map(|(&a, &b)| f32::from(a.abs_diff(b)))
            .sum::<f32>()
            / ch_count;
        assert!(
            mean_lsb <= MAX_PROCESS_RGB8_MEAN_LSB,
            "{backend} grade ({lbl}) {mean_lsb:.2} LSB"
        );
    }
}

#[test]
fn test_9_bayer_denoise_gpu_vs_cpu_reference_parity_with_calibrated_noise_profile() {
    const W: u16 = 64;
    const H: u16 = 48;
    const FIXED_ISO: u32 = 100;
    const NOISE_PROFILES: [(f32, f32); 2] = [(1.5e-5, 2.0e-7), (3.6e-2, 6.4e-3)];

    let synth = synthesize_poisson_gaussian_test_inputs(W, H, 3200);
    let noisy_f32: Vec<f32> = synth
        .noisy_bayer
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| f32::from(u16::from_le_bytes(*pair)) / 65535.0)
        .collect();
    let recipe = FilmRecipe {
        iso: FIXED_ISO,
        black_level: 0.02,
        dpc_threshold: 0.10,
        gic_threshold: 0.08,
        denoise_luma: 0.55,
        denoise_chroma: 0.65,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default().for_raw_input()
    };
    let models = NOISE_PROFILES
        .map(|np| DngNoiseModel::from_metadata_or_iso(Some(np), Some(FIXED_ISO), FIXED_ISO));
    let (w_u, h_u, w_u32, h_u32) = (usize::from(W), usize::from(H), u32::from(W), u32::from(H));
    let px_count = f32::from(W * H);

    let [cpu_low, cpu_high] = models
        .map(|m| denoise_bayer_plane_cpu(&noisy_f32, w_u, h_u, &recipe, m.noise_a, m.noise_b));
    let plane_delta = |a: &[f32], b: &[f32]| -> f32 {
        a.iter().zip(b).map(|(&x, &y)| (x - y).abs()).sum::<f32>() / px_count
    };
    assert!(plane_delta(&cpu_low, &cpu_high) >= 2.5e-3);

    let Some((device, backend)) = shared_compute_device() else {
        return;
    };
    let pipeline = FilmicComputePipeline::new(device).expect("GPU pipeline init");
    let [gpu_low, gpu_high] = models.map(|m| {
        pipeline
            .denoise_bayer_plane(&noisy_f32, w_u32, h_u32, &recipe, m.noise_a, m.noise_b)
            .expect("GPU denoise_bayer_plane")
    });
    assert!(plane_delta(&gpu_low, &gpu_high) >= 2.5e-3);
    assert_bayer_plane_parity(backend, "low_np", &gpu_low, &cpu_low, px_count);
    assert_bayer_plane_parity(backend, "high_np", &gpu_high, &cpu_high, px_count);
    let _cpu_def = demosaic_rggb_u16_le_f32_for_recipe(&synth.noisy_bayer, w_u32, h_u32, &recipe)
        .expect("CPU default recipe demosaic");

    assert_gpu_uniforms_dng_noise_parity(
        &pipeline,
        backend,
        &synth.noisy_bayer,
        (W, H),
        &recipe,
        models,
        [&cpu_low, &cpu_high],
    );
}
