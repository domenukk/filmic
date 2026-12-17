//! Track S55.2 (`G-05` & `G-06`) comprehensive verification suite:
//! 1. 3-channel WB-adaptive Generalized Anscombe VST + unbiased Makitalo-Foi inverse (`|E[X_hat] - X| <= 2e-3`).
//! 2. 5-scale `Y0U0V0` $B_3$-spline À-Trous `>= 65%` `24 px`-wavelength chroma blotch RMS reduction,
//!    `2 px` fine luma preservation, and `<= 1.5e-4` Mesa Lavapipe GPU vs `wide::f32x8` SIMD parity.
//! 3. End-to-end `develop_dng_bytes` (`quality = 95` & `1`) + `develop_bayer_raw_bytes(..., quality = 1)`
//!    VST wavelet execution and non-double-denoising invariant.
//! 4. `F-6.1` Pre-optics `shared_pixels` domain fix (`log_mode = 2` + Brown-Conrady warp + lens shading +
//!    `denoise_luma = 0.6, denoise_chroma = 0.6` GPU vs CPU parity `<= 1 LSB`).
//! 5. `F-7.1` Zero-seam forced multi-tile ROI backprojection (`lens_distortion_amount = 0.35`,
//!    `anamorphic_desqueeze = 1.33x`, `CA = 0.5`, `halation = 0.6`, `clarity = 0.5`, GPU & CPU `<= 1 LSB`).

mod s55_vst_helpers;

use std::{
    f32::consts::TAU,
    sync::{Arc, Mutex},
};

use s55_vst_helpers::{
    assert_b3_dng_preview_and_post_gain_parity, build_calibrated_test_dng,
    build_noisy_chroma_blotch_rggb_le, decode_bmp_chroma_rms,
};

pub(crate) static DNG_PREVIEW_CACHE_LOCK: Mutex<()> = Mutex::new(());

use filmic_engine::{
    FilmRecipe, FilmStockId,
    api::{develop_bayer_raw_bytes, develop_dng_bytes, export_synthetic_raw_dng},
    capture::develop::{RawPreviewPlaneDomain, decode_raw_preview_plane},
    constants::{LUMA_B, LUMA_G, LUMA_R, RGB_CHANNELS, RGBA_F32_BYTES_PER_PIXEL},
    cpu_reference::{
        WaveletDenoiseConfig, WaveletDenoiseRecipeExt, WaveletScaleMode, cpu_denoise_vst_atrous,
        cpu_grade_rgb_reference, cpu_grade_scene_rec2020_plane_owned_with_noise_reference,
    },
    gpu_compute_pipeline::FilmicComputePipeline,
    optics::{AnamorphicDesqueeze, required_spatial_halo_px},
    pipeline::{dng::export_dng, dng_opcode::DngNoiseModel, grading::shared_compute_device},
    preview_buffer::decode_or_reuse_cached_dng_preview,
    scopes::{
        SyntheticScenePreset, generate_synthetic_bayer_16bit_le, generate_synthetic_rgb_frame,
    },
    tiling::{cpu_grade_rgb_tiled_with_limit_reference, plan_tiles_for_recipe},
};

const PRNG_MULT: u64 = 6_364_136_223_846_793_005;
const PRNG_INC: u64 = 1_442_695_040_888_963_407;

#[expect(
    clippy::cast_precision_loss,
    reason = "24-bit uniform u32 mantissa fits losslessly in f32"
)]
pub(crate) fn next_standard_normal(state: &mut u64) -> f32 {
    const INV_24BIT: f32 = 1.0 / 16_777_216.0;
    let mut sum = 0.0_f32;
    for _ in 0..12 {
        *state = state.wrapping_mul(PRNG_MULT).wrapping_add(PRNG_INC);
        let u24 = ((*state >> 40) as u32) & 0x00FF_FFFF;
        sum += (u24 as f32) * INV_24BIT;
    }
    sum - 6.0
}

fn luma_px(rgb: [f32; RGB_CHANNELS]) -> f32 {
    LUMA_R * rgb[0] + LUMA_G * rgb[1] + LUMA_B * rgb[2]
}

pub(crate) fn max_u8_abs_diff(a: &[u8], b: &[u8]) -> (u8, usize) {
    assert_eq!(a.len(), b.len());
    let mut worst = (0_u8, 0_usize);
    for (idx, (&va, &vb)) in a.iter().zip(b.iter()).enumerate() {
        let d = va.abs_diff(vb);
        if d > worst.0 {
            worst = (d, idx);
        }
    }
    worst
}

fn chroma_blotch_rms(plane: &[[f32; 3]], width: u32, height: u32, split_x: u32) -> f64 {
    let mut sum_sq = 0.0_f64;
    let mut n = 0_u32;
    for y in 16..(height - 16) {
        for x in 16..(split_x - 16) {
            let px = plane[(y * width + x) as usize];
            let y_l = luma_px(px);
            let dr = f64::from(px[0] - y_l);
            let db = f64::from(px[2] - y_l);
            sum_sq += dr * dr + db * db;
            n += 1;
        }
    }
    (sum_sq / f64::from(n.max(1))).sqrt()
}

fn assert_non_double_denoising_scene_rec2020(
    w: u32,
    h: u32,
    on_recipe: &FilmRecipe,
    off_recipe: &FilmRecipe,
) {
    let nm = DngNoiseModel::from_iso(6_400);
    let mut rng = 0x5523_9988_7766_5544_u64;
    let scene_plane: Vec<[f32; 3]> = (0..w * h)
        .map(|idx| {
            let edge = if (idx % w) >= w / 2 { 0.45 } else { 0.08 };
            std::array::from_fn(|_| (edge + 0.03 * next_standard_normal(&mut rng)).max(0.0))
        })
        .collect();
    let vst_cfg = WaveletDenoiseConfig::from_recipe_and_noise(
        &on_recipe.for_raw_input(),
        Some(nm),
        None,
        WaveletScaleMode::Full5Scale,
    );
    let pre_vst = cpu_denoise_vst_atrous(&scene_plane, w, h, &vst_cfg);
    let single_pass = cpu_grade_scene_rec2020_plane_owned_with_noise_reference(
        scene_plane,
        w,
        h,
        on_recipe,
        None,
        Some(nm),
    );
    let manual_no_nlm = cpu_grade_scene_rec2020_plane_owned_with_noise_reference(
        pre_vst,
        w,
        h,
        off_recipe,
        None,
        Some(nm),
    );
    assert_eq!(
        single_pass, manual_no_nlm,
        "Scene-linear VST grading must suppress downstream 5x5 NLM (zero double-denoising)"
    );
}

#[test]
fn test_s55_2_wb_adaptive_vst_and_makitalo_foi_unbiased_inverse() {
    const PATCH_SIDE: u32 = 128;
    const DARK_SIGNAL_X: f32 = 0.005;
    const MAX_BIAS_TOL: f64 = 2.0e-3;
    const WB_GAINS: [f32; 3] = [2.1, 1.0, 1.6];

    let base_nm = DngNoiseModel::from_rgb_profile([2.2e-4, 2.0e-4, 2.5e-4], [6.0e-6; 3], 3_200);
    let wb_nm = base_nm.with_wb_gains(WB_GAINS);
    for (ch, &gain) in WB_GAINS.iter().enumerate() {
        let exp_a = base_nm.noise_a_rgb[ch] * gain;
        let exp_b = base_nm.noise_b_rgb[ch] * gain * gain;
        assert!(
            (wb_nm.noise_a_rgb[ch] - exp_a).abs() <= 1.0e-7
                && (wb_nm.noise_b_rgb[ch] - exp_b).abs() <= 1.0e-7,
            "channel {ch} WB scaling mismatch: got ({}, {}), expected ({exp_a}, {exp_b})",
            wb_nm.noise_a_rgb[ch],
            wb_nm.noise_b_rgb[ch]
        );
    }

    let count_u32 = PATCH_SIDE * PATCH_SIDE;
    let sigmas: [f32; 3] = std::array::from_fn(|c| {
        (wb_nm.noise_a_rgb[c] * DARK_SIGNAL_X + wb_nm.noise_b_rgb[c]).sqrt()
    });
    let mut rng = 0x5520_A1B2_C3D4_E5F6_u64;
    let noisy_dark: Vec<[f32; 3]> = (0..count_u32)
        .map(|_| {
            std::array::from_fn(|c| DARK_SIGNAL_X + sigmas[c] * next_standard_normal(&mut rng))
        })
        .collect();

    for (label, dl, dc) in [
        ("near_identity", 0.01_f32, 0.01_f32),
        ("active_shrink", 0.70, 0.85),
    ] {
        let recipe = FilmRecipe {
            iso: 3_200,
            denoise_luma: dl,
            denoise_chroma: dc,
            ..FilmRecipe::default()
        };
        let cfg = WaveletDenoiseConfig::from_recipe_and_noise(
            &recipe,
            Some(wb_nm),
            None,
            WaveletScaleMode::Full5Scale,
        );
        let denoised = cpu_denoise_vst_atrous(&noisy_dark, PATCH_SIDE, PATCH_SIDE, &cfg);
        let mut mean_rgb = [0.0_f64; 3];
        for px in &denoised {
            for c in 0..3 {
                mean_rgb[c] += f64::from(px[c]);
            }
        }
        for (c, sum) in mean_rgb.into_iter().enumerate() {
            let mean_c = sum / f64::from(count_u32);
            let bias = (mean_c - f64::from(DARK_SIGNAL_X)).abs();
            assert!(
                bias <= MAX_BIAS_TOL,
                "{label} channel {c} Makitalo-Foi inverse bias {bias:.6} > {MAX_BIAS_TOL} (mean={mean_c:.6}, target={DARK_SIGNAL_X})"
            );
        }
    }
}

#[test]
#[expect(
    clippy::cast_precision_loss,
    reason = "small test image coordinates fit losslessly in f32"
)]
fn test_s55_2_y0u0v0_5scale_chroma_blotch_reduction_luma_preservation_and_gpu_parity() {
    const W: u32 = 160;
    const H: u32 = 128;
    const SPLIT_X: u32 = 80;
    const BLOTCH_WAVELENGTH_PX: f32 = 24.0;
    const BLOTCH_AMP: f32 = 0.042;
    const BASE_GREY: f32 = 0.18;
    const GRATING_LOW: f32 = 0.12;
    const GRATING_HIGH: f32 = 0.78;
    const GPU_CPU_FLOAT_TOL: f32 = 1.5e-4;

    let nm = DngNoiseModel::from_iso(6_400).with_wb_gains([1.95, 1.0, 1.55]);
    let mut src_plane = Vec::with_capacity((W * H) as usize);
    for y in 0..H {
        for x in 0..W {
            if x < SPLIT_X {
                let phase_x = TAU * (x as f32) / BLOTCH_WAVELENGTH_PX;
                let phase_y = TAU * (y as f32) / BLOTCH_WAVELENGTH_PX;
                let blotch = BLOTCH_AMP * phase_x.sin() * phase_y.cos();
                src_plane.push([
                    BASE_GREY + blotch,
                    BASE_GREY - 0.5 * blotch,
                    BASE_GREY - 0.5 * blotch,
                ]);
            } else {
                let g = if (x % 2) == 0 {
                    GRATING_HIGH
                } else {
                    GRATING_LOW
                };
                src_plane.push([g, g, g]);
            }
        }
    }

    let recipe = FilmRecipe {
        iso: 6_400,
        denoise_luma: 0.25,
        denoise_chroma: 0.90,
        ..FilmRecipe::default()
    };
    let cfg = WaveletDenoiseConfig::from_recipe_and_noise(
        &recipe,
        Some(nm),
        None,
        WaveletScaleMode::Full5Scale,
    );
    let cpu_out = cpu_denoise_vst_atrous(&src_plane, W, H, &cfg);

    let rms_before = chroma_blotch_rms(&src_plane, W, H, SPLIT_X);
    let rms_after = chroma_blotch_rms(&cpu_out, W, H, SPLIT_X);
    let reduction = 1.0 - (rms_after / rms_before);
    assert!(
        reduction >= 0.65,
        "5-scale Y0U0V0 wavelet must reduce 24px chroma blotch RMS by >= 65%: before={rms_before:.5}, after={rms_after:.5}, reduction={:.1}%",
        reduction * 100.0
    );

    let grating_mod = |plane: &[[f32; 3]]| -> f32 {
        let y_mid = (H / 2) as usize;
        let mut diff_sum = 0.0_f32;
        let mut pairs = 0_u16;
        for x in (SPLIT_X + 16..W - 16).step_by(2) {
            let hi = luma_px(plane[y_mid * (W as usize) + (x as usize)]);
            let lo = luma_px(plane[y_mid * (W as usize) + (x as usize) + 1]);
            diff_sum += (hi - lo).abs();
            pairs += 1;
        }
        diff_sum / f32::from(pairs.max(1))
    };
    let mod_ratio = grating_mod(&cpu_out) / grating_mod(&src_plane);
    assert!(
        mod_ratio >= 0.85,
        "2px fine luma grating modulation must stay >= 85% preserved: ratio={mod_ratio:.4}"
    );

    if let Some((device, backend_label)) = shared_compute_device() {
        let pipeline =
            FilmicComputePipeline::new(device).expect("FilmicComputePipeline must initialize");
        let gpu_out = pipeline
            .denoise_vst_atrous_f32(&src_plane, W, H, &cfg)
            .expect("GPU denoise_vst_atrous_f32 must succeed");
        let mut max_diff = 0.0_f32;
        for (&gp, &cp) in gpu_out.iter().zip(cpu_out.iter()) {
            let d = (gp[0] - cp[0])
                .abs()
                .max((gp[1] - cp[1]).abs())
                .max((gp[2] - cp[2]).abs());
            max_diff = max_diff.max(d);
        }
        assert!(
            max_diff <= GPU_CPU_FLOAT_TOL,
            "GPU ({backend_label}) vs SIMD CPU VST wavelet max float diff {max_diff:.6} > {GPU_CPU_FLOAT_TOL}"
        );
    }
}

#[test]
fn test_s55_2_end_to_end_develop_dng_and_bayer_raw_vst_non_double_denoise() {
    const W: u32 = 96;
    const H: u32 = 72;
    let _cache_guard = DNG_PREVIEW_CACHE_LOCK
        .lock()
        .expect("preview cache test lock");

    let dng_bytes = export_synthetic_raw_dng(
        SyntheticScenePreset::NeonNightStreet,
        W,
        H,
        6_400,
        0.01,
        1.5,
    )
    .expect("export_synthetic_raw_dng");
    let off_recipe = FilmRecipe {
        iso: 6_400,
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let on_recipe = FilmRecipe {
        denoise_luma: 0.70,
        denoise_chroma: 0.85,
        ..off_recipe.clone()
    };

    let dng_off_full =
        develop_dng_bytes(dng_bytes.clone(), off_recipe.clone(), None, 95).expect("dng off 95");
    let dng_on_full =
        develop_dng_bytes(dng_bytes.clone(), on_recipe.clone(), None, 95).expect("dng on 95");
    assert_ne!(
        dng_off_full.preview_bmp_bytes, dng_on_full.preview_bmp_bytes,
        "develop_dng_bytes (quality=95) must execute 5-scale VST wavelet denoise"
    );

    let dng_off_prev =
        develop_dng_bytes(dng_bytes.clone(), off_recipe.clone(), None, 1).expect("dng off q=1");
    let dng_on_prev = develop_dng_bytes(dng_bytes, on_recipe.clone(), None, 1).expect("dng on q=1");
    assert_ne!(
        dng_off_prev.preview_bmp_bytes, dng_on_prev.preview_bmp_bytes,
        "develop_dng_bytes (quality=1) must execute 3-scale preview VST wavelet denoise"
    );

    let raw_16 = generate_synthetic_bayer_16bit_le(
        SyntheticScenePreset::NeonNightStreet,
        W,
        H,
        6_400,
        0.01,
        1.5,
        0.0,
    );
    let raw_off = develop_bayer_raw_bytes(raw_16.clone(), W, H, off_recipe.clone(), None, 1, false)
        .expect("develop_bayer_raw_bytes off q=1");
    let raw_on = develop_bayer_raw_bytes(raw_16, W, H, on_recipe.clone(), None, 1, false)
        .expect("develop_bayer_raw_bytes on q=1");
    let bmp_off = image::load_from_memory(&raw_off.preview_bmp_bytes)
        .expect("decode off preview")
        .into_rgb8()
        .into_raw();
    let bmp_on = image::load_from_memory(&raw_on.preview_bmp_bytes)
        .expect("decode on preview")
        .into_rgb8()
        .into_raw();
    assert_ne!(
        bmp_off, bmp_on,
        "develop_bayer_raw_bytes(..., quality=1) must execute VST wavelet denoise"
    );

    assert_non_double_denoising_scene_rec2020(W, H, &on_recipe, &off_recipe);
}

#[test]
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0, 255] test frame synthesis"
)]
fn test_s55_2_f6_1_pregrade_optics_log_decode_warp_shading_nlm_gpu_cpu_parity() {
    const W: u32 = 128;
    const H: u32 = 96;
    const MAX_LSB_DIFF: u8 = 1;

    let mut rng = 0xF601_2026_1118_ABCD_u64;
    let mut log_rgb = Vec::with_capacity((W * H * 3) as usize);
    for y in 0..H {
        for x in 0..W {
            let u = (x as f32 + 0.5) / (W as f32);
            let v = (y as f32 + 0.5) / (H as f32);
            let bar = if ((x / 12) + (y / 12)) % 2 == 0 {
                0.52_f32
            } else {
                0.09_f32
            };
            let lin = [
                (bar * (0.6 + 0.7 * u) + 0.025 * next_standard_normal(&mut rng)).clamp(0.0, 0.95),
                (bar * (0.8 + 0.3 * v) + 0.020 * next_standard_normal(&mut rng)).clamp(0.0, 0.95),
                (bar * (1.1 - 0.5 * u) + 0.028 * next_standard_normal(&mut rng)).clamp(0.0, 0.95),
            ];
            for ch in lin {
                let encoded_log = (ch + 1.0).log2().clamp(0.0, 1.0);
                log_rgb.push((encoded_log * 255.0).round() as u8);
            }
        }
    }

    let recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        log_mode: filmic_engine::recipe::SensorLogMode::AcesCct,
        lens_distortion_amount: 0.28,
        lens_distortion_k2: -0.09,
        chromatic_aberration_amount: 0.35,
        lens_shading_r: 0.32,
        lens_shading_g: 0.14,
        lens_shading_b: 0.26,
        denoise_luma: 0.60,
        denoise_chroma: 0.60,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };

    let cpu_out = cpu_grade_rgb_reference(&log_rgb, W, H, &recipe, None);
    let Some((device, backend_label)) = shared_compute_device() else {
        return;
    };
    let pipeline =
        FilmicComputePipeline::new(device).expect("FilmicComputePipeline must initialize");
    let gpu_out = pipeline
        .process_rgb(&log_rgb, W, H, &recipe, None)
        .expect("GPU process_rgb must succeed");

    let (max_diff, idx) = max_u8_abs_diff(&gpu_out, &cpu_out);
    let px_idx = idx / 3;
    assert!(
        max_diff <= MAX_LSB_DIFF,
        "F-6.1 pregrade_optics (log_mode=2 + warp + shading + NLM) GPU ({backend_label}) vs CPU max diff {max_diff} > {MAX_LSB_DIFF} LSB at ({}, {})",
        px_idx % (W as usize),
        px_idx / (W as usize)
    );
}

#[test]
fn test_s55_2_f7_1_zero_seam_roi_tiling_under_warp_desqueeze_ca_halation_clarity() {
    const W: u32 = 320;
    const H: u32 = 240;
    const FORCED_TILE_SIDE: u64 = 64;
    const FORCED_LIMIT: u64 = FORCED_TILE_SIDE * FORCED_TILE_SIDE * RGBA_F32_BYTES_PER_PIXEL;
    const MAX_SEAM_LSB: u8 = 1;

    let recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        lens_distortion_amount: 0.35,
        desqueeze_ratio: AnamorphicDesqueeze::Desqueeze1_33x,
        chromatic_aberration_amount: 0.50,
        halation_amount: 0.60,
        clarity: 0.50,
        contrast: 1.12,
        saturation: 1.08,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };

    let small_halo = required_spatial_halo_px(1_920, 1_080, &recipe);
    let ultra_mp_halo = required_spatial_halo_px(12_000, 9_000, &recipe);
    assert!(
        ultra_mp_halo > small_halo && ultra_mp_halo >= 60,
        "High-MP spatial_scale halo must scale above 1080p: 1080p={small_halo}px, 100MP={ultra_mp_halo}px"
    );

    let plan = plan_tiles_for_recipe(W, H, FORCED_LIMIT, &recipe);
    assert!(
        plan.tiles.len() >= 20,
        "Forced {W}x{H} tiling plan must partition into >= 20 off-center tiles, got {}",
        plan.tiles.len()
    );

    let mut frame = generate_synthetic_rgb_frame(
        SyntheticScenePreset::NeonNightStreet,
        W,
        H,
        400,
        1.0 / 60.0,
        1.2,
        0.0,
    );
    for y in 0..H {
        for x in 0..W {
            if (x % 16) < 2 || (y % 16) < 2 {
                let base = ((y * W + x) * 3) as usize;
                frame[base] = 240;
                frame[base + 1] = 195;
                frame[base + 2] = 65;
            }
        }
    }

    let cpu_untiled = cpu_grade_rgb_reference(&frame, W, H, &recipe, Some(FilmStockId::Golden200));
    let cpu_tiled = cpu_grade_rgb_tiled_with_limit_reference(
        &frame,
        W,
        H,
        &recipe,
        Some(FilmStockId::Golden200),
        FORCED_LIMIT,
    );
    let (cpu_seam_diff, cpu_idx) = max_u8_abs_diff(&cpu_untiled, &cpu_tiled);
    assert!(
        cpu_seam_diff <= MAX_SEAM_LSB,
        "F-7.1 CPU ROI tiled vs untiled max seam diff {cpu_seam_diff} > {MAX_SEAM_LSB} LSB at byte {cpu_idx}"
    );

    if let Some((device, backend_label)) = shared_compute_device() {
        let pipeline =
            FilmicComputePipeline::new(device).expect("FilmicComputePipeline must initialize");
        let lut = filmic_engine::presets::get_preset_lut_33(FilmStockId::Golden200);
        let lut_slice = lut.as_deref().map(Vec::as_slice);
        let mut gpu_recipe = recipe.clone();
        gpu_recipe.film_stock = Some(FilmStockId::Golden200);

        let gpu_untiled = pipeline
            .process_rgb(&frame, W, H, &gpu_recipe, lut_slice)
            .expect("GPU untiled process_rgb");
        let gpu_tiled = pipeline
            .grade_rgba_tiled(&frame, W, H, &gpu_recipe, lut_slice, FORCED_LIMIT)
            .expect("GPU ROI grade_rgba_tiled");

        let (gpu_seam_diff, gpu_idx) = max_u8_abs_diff(&gpu_untiled, &gpu_tiled);
        assert!(
            gpu_seam_diff <= MAX_SEAM_LSB,
            "F-7.1 GPU ({backend_label}) ROI tiled vs untiled max seam diff {gpu_seam_diff} > {MAX_SEAM_LSB} LSB at byte {gpu_idx}"
        );

        let total_bytes = f64::from(W * H * 3);
        let (cross_diff, cross_idx) = max_u8_abs_diff(&gpu_tiled, &cpu_tiled);
        let mean_cross_diff: f64 = gpu_tiled
            .iter()
            .zip(cpu_tiled.iter())
            .map(|(&a, &b)| f64::from(a.abs_diff(b)))
            .sum::<f64>()
            / total_bytes;
        assert!(
            cross_diff <= 2 || mean_cross_diff <= 0.25,
            "F-7.1 GPU ({backend_label}) tiled vs CPU tiled max diff {cross_diff} (mean {mean_cross_diff:.4}) at byte {cross_idx}"
        );
    }
}

#[test]
fn test_s55_2_b2_live_preview_empty_sentinel_cache_reuse_and_single_pass_denoise() {
    const W: u32 = 96;
    const H: u32 = 72;
    let _cache_guard = DNG_PREVIEW_CACHE_LOCK.lock().expect("preview cache lock");
    let raw_16 = build_noisy_chroma_blotch_rggb_le(W, H, 1.0);
    let mut uncal_cur = std::io::Cursor::new(Vec::new());
    export_dng(&mut uncal_cur, &raw_16, W, H).expect("uncalibrated DNG");
    let uncal_dng = uncal_cur.into_inner();
    let cal_dng = build_calibrated_test_dng(&raw_16, (W, H), 6_400, None);
    let off_rec = FilmRecipe {
        iso: 6_400,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let on_rec = FilmRecipe {
        denoise_luma: 0.45,
        denoise_chroma: 0.85,
        ..off_rec.clone()
    };

    let dec_off = decode_raw_preview_plane(&uncal_dng, &off_rec, 1_280).expect("off plane");
    let dec_on = decode_raw_preview_plane(&uncal_dng, &on_rec, 1_280).expect("on plane");
    assert_eq!(dec_off.domain, RawPreviewPlaneDomain::DisplaySrgb);
    assert_eq!(dec_off.plane, dec_on.plane, "B2: no baked bayer_denoise");

    let cases = [
        (
            "calibrated",
            RawPreviewPlaneDomain::SceneLinearRec2020,
            cal_dng,
        ),
        (
            "uncalibrated",
            RawPreviewPlaneDomain::DisplaySrgb,
            uncal_dng,
        ),
    ];
    for (label, expected_domain, dng) in cases {
        let prev_off = develop_dng_bytes(dng.clone(), off_rec.clone(), None, 1).expect("seed off");
        let cached_a = decode_or_reuse_cached_dng_preview(&[], &off_rec, false).expect("cache a");
        let cached_b = decode_or_reuse_cached_dng_preview(&[], &on_rec, false).expect("cache b");
        assert_eq!(cached_a.domain, expected_domain, "{label} domain");
        assert!(
            Arc::ptr_eq(&cached_a.plane, &cached_b.plane),
            "B2 ({label}) cache reuse"
        );

        let prev_on = develop_dng_bytes(Vec::new(), on_rec.clone(), None, 1).expect("sentinel on");
        let rms_off = decode_bmp_chroma_rms(&prev_off.preview_bmp_bytes, W, H);
        let rms_on = decode_bmp_chroma_rms(&prev_on.preview_bmp_bytes, W, H);
        assert!(
            rms_on < rms_off * 0.80,
            "B2 ({label}): off={rms_off:.5}, on={rms_on:.5}"
        );

        let _seed_on = develop_dng_bytes(dng, on_rec.clone(), None, 1).expect("seed on");
        let back_off = develop_dng_bytes(Vec::new(), off_rec.clone(), None, 1).expect("back off");
        assert_eq!(
            back_off.preview_bmp_bytes, prev_off.preview_bmp_bytes,
            "B2 ({label}) roundtrip"
        );
    }
}

#[test]
fn test_s55_2_b3_baseline_exposure_gain_and_area_downscale_noise_variance_propagation() {
    const GAIN_2EV: f32 = 4.0;
    const DOWNSCALE_N: f32 = 16.0;
    const W: u32 = 96;
    const H: u32 = 72;
    let base =
        DngNoiseModel::from_rgb_profile([2.4e-4, 2.0e-4, 2.8e-4], [5.0e-6, 4.0e-6, 6.0e-6], 3_200);
    let gained = base.with_linear_gain(GAIN_2EV);
    let down = gained.with_area_downscale((4_000, 3_000), (1_000, 750));
    assert_eq!(
        down,
        gained.with_area_downscale((4_000, 3_000), (750, 1_000))
    );
    assert_eq!(
        gained.with_area_downscale((800, 600), (1_600, 1_200)),
        gained
    );
    for c in 0..3 {
        assert!((gained.noise_a_rgb[c] - base.noise_a_rgb[c] * GAIN_2EV).abs() <= 1.0e-7);
        assert!(
            (gained.noise_b_rgb[c] - base.noise_b_rgb[c] * GAIN_2EV * GAIN_2EV).abs() <= 1.0e-8
        );
        assert!((down.noise_a_rgb[c] - gained.noise_a_rgb[c] / DOWNSCALE_N).abs() <= 1.0e-8);
        assert!((down.noise_b_rgb[c] - gained.noise_b_rgb[c] / DOWNSCALE_N).abs() <= 1.0e-9);
    }

    let mut rng = 0xB300_2026_1119_7788_u64;
    let plane_pre: Vec<[f32; 3]> = (0..W * H)
        .map(|idx| {
            let mu = if (idx % W) >= W / 2 {
                0.16_f32
            } else {
                0.04_f32
            };
            std::array::from_fn(|c| {
                mu + (base.noise_a_rgb[c] * mu + base.noise_b_rgb[c]).sqrt()
                    * next_standard_normal(&mut rng)
            })
        })
        .collect();
    let plane_post: Vec<[f32; 3]> = plane_pre
        .iter()
        .map(|px| px.map(|v| v * GAIN_2EV))
        .collect();
    let recipe = FilmRecipe {
        iso: 3_200,
        denoise_luma: 0.65,
        denoise_chroma: 0.90,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let pre_vst = cpu_denoise_vst_atrous(
        &plane_pre,
        W,
        H,
        &WaveletDenoiseConfig::from_recipe_and_noise(
            &recipe,
            Some(base),
            None,
            WaveletScaleMode::Full5Scale,
        ),
    );
    let post_vst = cpu_denoise_vst_atrous(
        &plane_post,
        W,
        H,
        &WaveletDenoiseConfig::from_recipe_and_noise(
            &recipe,
            Some(gained),
            None,
            WaveletScaleMode::Full5Scale,
        ),
    );
    let max_diff = pre_vst
        .iter()
        .zip(post_vst.iter())
        .flat_map(|(a, b)| (0..3).map(move |c| (a[c] * GAIN_2EV - b[c]).abs()))
        .fold(0.0_f32, f32::max);
    assert!(
        max_diff <= 2.0e-4,
        "B3: +2 EV post-gain VST must match 4x pre-gain VST: {max_diff}"
    );
    assert_b3_dng_preview_and_post_gain_parity(&recipe);
}
