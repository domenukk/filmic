//! Behavioral, GPU-vs-CPU parity, quality (PSNR/SSIM/SNR/fringe), boundary, odd-dimension, and
//! error-handling integration tests for Track S79.3:
//! 1. Pre-demosaic Poisson-Gaussian à-trous mosaic wavelet denoiser (`Bayer 2×2` + `X-Trans 6×6`)
//! 2. Compact perceptual residual KPN joint neural demosaic+denoise (`FNNET v1` + `.fnnet` I/O)
//! 3. Live `6×6` X-Trans lateral CA (CPU + untiled/tiled GPU parity), Bayer ROI CA reuse, & 4-level defringe
//! 4. `2×2` Bayer + `6×6` X-Trans single-submission GPU + `wide::f32x8` SIMD burst alignment, tile flow & merge
//! 5. `wide::f32x8` SIMD vectorization parity across even & odd frames (X-Trans, MHC, hot-pixel)

mod s79_3_test_support;

use std::time::Instant;

use dng_io::{BayerCfa, CfaColor, DngNoiseModel, RawCfaLayout, XTransCfaPattern};
use filmic_engine::{
    EngineError,
    capture::develop::{
        OutputGeometry, decode_raw_preview_plane, develop_raw_or_fallback,
        try_decode_xtrans_dng_as_linear_raw,
    },
    constants::{AUTO_CA_TILE_HALO_PX, CHROMATIC_ABERRATION_MAX},
    gpu_compute_pipeline::FilmicComputePipeline,
    pipeline::raw::{
        BayerPrepareHlreconConfig, CaDefringeConfig, DemosaicMethod, DemosaicNeuralConfig,
        DemosaicRcdConfig, DemosaicXTransConfig, LateralCaPolynomial, LinearBurstFrame,
        MosaicDenoiseConfig, MosaicPhaseBounds, NeuralDemosaicWeights, NeuralWeightsError,
        RawDevelopStageOptions, apply_auto_ca_cfa_f32_simd, apply_auto_ca_cfa_roi_f32_simd,
        apply_xtrans_auto_ca_cfa_f32_simd, cpu_ca_defringe_rgb_f32, cpu_denoise_mosaic_f32,
        cpu_mhc_demosaic_bayer_f32_unbounded, cpu_neural_demosaic_f32,
        cpu_prepare_and_hlrecon_bayer, cpu_rcd_demosaic_bayer_f32, cpu_xtrans_demosaic_f32,
        demosaic_scene_linear_with_options, demosaic_xtrans_scene_linear_cpu,
        estimate_or_reuse_auto_ca_for_roi, estimate_xtrans_auto_ca_polynomial,
        merge_cfa_burst_gpu_or_cpu, merge_linear_cfa_burst, merge_linear_xtrans_cfa_burst,
        try_cpu_ca_defringe_rgb_f32, try_cpu_denoise_mosaic_f32,
    },
    presets::FilmStockId,
    recipe::{FilmRecipe, LensCorrectionMode},
    tiling::plan_tiles_from_binding_limit,
};
use raw_develop::{
    BurstAlignmentWarp, CfaLumaPyramid, FrameRadiometricExposure, PlanarHomography,
    RawDevelopError, RawDevelopGpuExtPipeline, align_linear_xtrans_cfa_pair,
    constants::MOSAIC_DENOISE_DEFAULT_DETAIL_SLOPE, refine_dense_tile_flow,
    resample_same_color_xtrans_cfa,
};
use s79_3_test_support::{
    BURST_NOISE_SIGMA, BURST_SHIFT_DX, BURST_SHIFT_DY, BURST_WB, DEFRINGE_AMOUNT,
    DEFRINGE_EDGE_THRESH, DEFRINGE_HALO_WIDTH, HIGH_ISO_NOISE_A, HIGH_ISO_NOISE_B, MAX_FLOW_MAE_PX,
    MAX_FNNET_BYTES, MAX_HALO_RESIDUAL_RATIO, MIN_EDGE_PRESERVE_FRAC, MIN_SNR_VAR_REDUCTION,
    MOSAIC_STRENGTH, ODD_H, ODD_W, PARITY_BURST_LIMIT, PARITY_DEFRINGE_LIMIT, PARITY_FLOW_LIMIT,
    PARITY_MOSAIC_LIMIT, PARITY_NEURAL_LIMIT, PARITY_XTRANS_CA_LIMIT, RNG_SEED_A, RNG_SEED_B,
    SMALL_H, SMALL_W, TEST_H, TEST_W, WIDE_H, WIDE_ODD_H, WIDE_ODD_W, WIDE_ODD_XT_H, WIDE_ODD_XT_W,
    WIDE_W, XTRANS_AUTO_CA_RGBA_BINDING_SCALE, XTRANS_AUTO_CA_TILED_BUDGET_BYTES,
    XTRANS_DNG_TEST_H, XTRANS_DNG_TEST_W, add_poisson_gaussian_noise,
    assert_xtrans_loupe_and_raw_to_rgb_no_double_ca, build_synthetic_xtrans_ca_pair,
    build_textured_scene_rgb, cfa_color_at, crop_plane, interior_psnr_and_ssim, max_rgb_diff,
    max_slice_diff, max_subcrop_rgb_diff, max_u8_slice_diff, naive_bilinear_demosaic,
    open_pipelines, render_shifted_burst_cfa, sample_cfa_from_rgb, srgb_interior_chroma_fringe,
    u16_f32, write_synthetic_xtrans_ca_dng,
};

fn assert_mosaic_snr_and_edge(
    clean: &[f32],
    noisy: &[f32],
    denoised: &[f32],
    wu: usize,
    label: &str,
) {
    let (mut var_before, mut var_after, mut cnt) = (0.0_f64, 0.0_f64, 0_u64);
    for y in 6..28 {
        for x in 6..36 {
            let i = y * wu + x;
            var_before += f64::from(noisy[i] - clean[i]).powi(2);
            var_after += f64::from(denoised[i] - clean[i]).powi(2);
            cnt += 1;
        }
    }
    assert!(cnt > 100);
    let ratio = var_before / var_after.max(1.0e-12);
    assert!(
        ratio >= MIN_SNR_VAR_REDUCTION,
        "{label}: mosaic denoiser variance reduction {ratio:.2}x < {MIN_SNR_VAR_REDUCTION}x"
    );
    let (mut lc, mut rc, mut ld, mut rd, mut ec) = (0.0_f32, 0.0, 0.0, 0.0, 0_usize);
    for y in 6..28 {
        let (il, ir) = (y * wu + (wu / 2 - 4), y * wu + (wu / 2 + 4));
        lc += clean[il];
        rc += clean[ir];
        ld += denoised[il];
        rd += denoised[ir];
        ec += 1;
    }
    let step_clean = (rc - lc) / u16_f32(ec);
    let step_den = (rd - ld) / u16_f32(ec);
    assert!(
        step_den >= step_clean * MIN_EDGE_PRESERVE_FRAC,
        "{label}: edge step smeared ({step_den:.4} < {MIN_EDGE_PRESERVE_FRAC} * {step_clean:.4})"
    );
}

#[test]
fn mosaic_wavelet_denoise_bayer_and_xtrans_gpu_cpu_parity_snr_and_noop() {
    let (filmic, ext) = open_pipelines();
    let layouts = [
        ("bayer_rggb", RawCfaLayout::Bayer(BayerCfa::Rggb)),
        ("bayer_bggr", RawCfaLayout::Bayer(BayerCfa::Bggr)),
        (
            "xtrans_default",
            RawCfaLayout::XTrans(XTransCfaPattern::FUJIFILM_DEFAULT),
        ),
        (
            "xtrans_shifted",
            RawCfaLayout::XTrans(XTransCfaPattern::FUJIFILM_DEFAULT.shifted(2, 5)),
        ),
    ];

    for (label, layout) in layouts {
        for &(w, h) in &[(TEST_W, TEST_H), (ODD_W, ODD_H)] {
            let (wu, hu) = (w as usize, h as usize);
            let scene = build_textured_scene_rgb(wu, hu);
            let clean = sample_cfa_from_rgb(&scene, wu, hu, layout);
            let noisy =
                add_poisson_gaussian_noise(&clean, HIGH_ISO_NOISE_A, HIGH_ISO_NOISE_B, RNG_SEED_A);

            for &noop_s in &[0.0_f32, -1.0, f32::NAN] {
                let noop_cfg = MosaicDenoiseConfig::from_noise_ab(
                    layout,
                    (HIGH_ISO_NOISE_A, HIGH_ISO_NOISE_B),
                    noop_s,
                );
                assert!(!noop_cfg.is_active());
                assert_eq!(cpu_denoise_mosaic_f32(&noisy, wu, hu, &noop_cfg), noisy);
                assert_eq!(
                    filmic
                        .denoise_mosaic_f32(&noisy, w, h, &noop_cfg)
                        .expect("GPU noop mosaic denoise"),
                    noisy
                );
            }

            let mut cfg = MosaicDenoiseConfig::from_noise_ab(
                layout,
                (HIGH_ISO_NOISE_A, HIGH_ISO_NOISE_B),
                MOSAIC_STRENGTH,
            );
            cfg.phase_bounds = Some(MosaicPhaseBounds {
                min: [0.0; 4],
                max: [1.2; 4],
            });
            let cpu_start = Instant::now();
            let cpu = cpu_denoise_mosaic_f32(&noisy, wu, hu, &cfg);
            let cpu_ms = cpu_start.elapsed().as_secs_f64() * 1e3;
            let gpu_start = Instant::now();
            let gpu_filmic = filmic
                .denoise_mosaic_f32(&noisy, w, h, &cfg)
                .expect("FilmicComputePipeline::denoise_mosaic_f32");
            let gpu_ms = gpu_start.elapsed().as_secs_f64() * 1e3;
            let gpu_ext = ext
                .denoise_mosaic_f32(&noisy, w, h, &cfg)
                .expect("RawDevelopGpuExtPipeline::denoise_mosaic_f32");

            assert!(cpu.iter().all(|v| v.is_finite() && (0.0..=1.2).contains(v)));
            assert!(max_slice_diff(&cpu, &gpu_filmic) < PARITY_MOSAIC_LIMIT);
            assert!(max_slice_diff(&cpu, &gpu_ext) < PARITY_MOSAIC_LIMIT);
            if w == TEST_W {
                eprintln!(
                    "[S79.3 timing] denoise_mosaic {label} {w}x{h}: cpu={cpu_ms:.2}ms gpu={gpu_ms:.2}ms"
                );
                assert_mosaic_snr_and_edge(&clean, &noisy, &cpu, wu, label);
            }
        }
    }
}

fn assert_fnnet_validation(builtin: &NeuralDemosaicWeights) {
    let encoded = builtin.to_bytes();
    assert!(encoded.len() < MAX_FNNET_BYTES);
    let decoded = NeuralDemosaicWeights::from_bytes(&encoded).expect("valid .fnnet round-trip");
    assert_eq!(&decoded, builtin);

    assert!(matches!(
        NeuralDemosaicWeights::from_bytes(&encoded[..encoded.len() - 4]),
        Err(NeuralWeightsError::InvalidLength { .. })
    ));
    let mut bad_magic = encoded.clone();
    bad_magic[0] = b'X';
    assert!(matches!(
        NeuralDemosaicWeights::from_bytes(&bad_magic),
        Err(NeuralWeightsError::InvalidMagic)
    ));
    let mut bad_ver = encoded.clone();
    bad_ver[8..12].copy_from_slice(&99_u32.to_le_bytes());
    assert!(matches!(
        NeuralDemosaicWeights::from_bytes(&bad_ver),
        Err(NeuralWeightsError::UnsupportedVersion(99))
    ));
    let mut bad_shape = encoded.clone();
    bad_shape[12..16].copy_from_slice(&16_u32.to_le_bytes());
    assert!(matches!(
        NeuralDemosaicWeights::from_bytes(&bad_shape),
        Err(NeuralWeightsError::InvalidShape { hidden: 16, .. })
    ));
    let mut corrupt_payload = encoded.clone();
    let last_idx = corrupt_payload.len() - 1;
    corrupt_payload[last_idx] ^= 0x55;
    assert!(matches!(
        NeuralDemosaicWeights::from_bytes(&corrupt_payload),
        Err(NeuralWeightsError::ChecksumMismatch { .. })
    ));
    let mut nan_weights = builtin.as_f32_slice().to_vec();
    nan_weights[17] = f32::NAN;
    assert!(matches!(
        NeuralDemosaicWeights::from_f32_slice(&nan_weights),
        Err(NeuralWeightsError::InvalidWeightValue { index: 17 })
    ));
}

fn assert_all_demosaic_methods_distinct_and_clean_resolution(builtin: &NeuralDemosaicWeights) {
    let (wu, hu) = (SMALL_W as usize, SMALL_H as usize);
    let gt = build_textured_scene_rgb(wu, hu);
    let bayer = RawCfaLayout::Bayer(BayerCfa::Rggb);
    let clean = sample_cfa_from_rgb(&gt, wu, hu, bayer);
    let noisy = add_poisson_gaussian_noise(&clean, HIGH_ISO_NOISE_A, HIGH_ISO_NOISE_B, RNG_SEED_A);
    let recipe = FilmRecipe {
        iso: 1600,
        ..FilmRecipe::default().for_raw_input()
    };
    let dng_model = Some(DngNoiseModel::from_iso(1600));
    let run_method = |method: DemosaicMethod| {
        let opts = RawDevelopStageOptions {
            demosaic_method: method,
            mosaic_denoise_strength: 0.0,
            mosaic_denoise_detail_slope: MOSAIC_DENOISE_DEFAULT_DETAIL_SLOPE,
            ca_defringe: CaDefringeConfig::default(),
            neural_denoise_strength: 1.0,
            neural_weights: None,
            enable_xtrans_auto_ca: false,
        };
        demosaic_scene_linear_with_options(
            &noisy, SMALL_W, SMALL_H, bayer, &recipe, dng_model, &opts,
        )
        .expect("demosaic_scene_linear_with_options")
    };
    let out_rcd = run_method(DemosaicMethod::Rcd);
    let out_mhc = run_method(DemosaicMethod::Mhc);
    let out_neural = run_method(DemosaicMethod::NeuralJoint);
    let out_half = run_method(DemosaicMethod::HalfSize);

    assert_eq!((out_rcd.width, out_rcd.height), (SMALL_W, SMALL_H));
    assert_eq!(
        (out_half.width, out_half.height),
        (SMALL_W / 2, SMALL_H / 2)
    );
    assert!(max_rgb_diff(&out_rcd.rgb, &out_mhc.rgb) > 1.0e-3);
    assert!(max_rgb_diff(&out_rcd.rgb, &out_neural.rgb) > 1.0e-3);
    assert!(max_rgb_diff(&out_mhc.rgb, &out_neural.rgb) > 1.0e-3);

    let clean_cfg = DemosaicNeuralConfig::new(SMALL_W, SMALL_H, bayer);
    let neural_clean =
        cpu_neural_demosaic_f32(&clean, &clean_cfg, builtin).expect("clean neural demosaic");
    let rcd_clean = cpu_rcd_demosaic_bayer_f32(
        &clean,
        &DemosaicRcdConfig::new(SMALL_W, SMALL_H, BayerCfa::Rggb),
    )
    .expect("clean RCD demosaic");
    let (p_neural_clean, s_neural_clean) = interior_psnr_and_ssim(&gt, &neural_clean, wu, hu, 5);
    let (p_rcd_clean, _) = interior_psnr_and_ssim(&gt, &rcd_clean, wu, hu, 5);
    eprintln!(
        "[S79.3 clean resolution] NeuralJoint={p_neural_clean:.2}dB (SSIM {s_neural_clean:.4}) vs RCD={p_rcd_clean:.2}dB"
    );
    assert!(p_neural_clean > 30.0 && s_neural_clean > 0.96);
}

#[test]
fn neural_joint_demosaic_fnnet_validation_gpu_cpu_parity_and_noisy_psnr_ssim_gain() {
    let (filmic, ext) = open_pipelines();
    let builtin = NeuralDemosaicWeights::builtin_default();
    assert_fnnet_validation(&builtin);
    assert_all_demosaic_methods_distinct_and_clean_resolution(&builtin);

    for (label, layout) in [
        ("bayer", RawCfaLayout::Bayer(BayerCfa::Rggb)),
        (
            "xtrans",
            RawCfaLayout::XTrans(XTransCfaPattern::FUJIFILM_DEFAULT),
        ),
    ] {
        for &(w, h) in &[(SMALL_W, SMALL_H), (ODD_W, ODD_H)] {
            let (wu, hu) = (w as usize, h as usize);
            let gt = build_textured_scene_rgb(wu, hu);
            let clean = sample_cfa_from_rgb(&gt, wu, hu, layout);
            let noisy =
                add_poisson_gaussian_noise(&clean, HIGH_ISO_NOISE_A, HIGH_ISO_NOISE_B, RNG_SEED_B);
            let cfg = DemosaicNeuralConfig {
                width: w,
                height: h,
                cfa: layout,
                noise_a: HIGH_ISO_NOISE_A,
                noise_b: HIGH_ISO_NOISE_B,
                denoise_strength: 1.0,
            };
            let cpu_start = Instant::now();
            let cpu = cpu_neural_demosaic_f32(&noisy, &cfg, &builtin).expect("CPU neural demosaic");
            let cpu_ms = cpu_start.elapsed().as_secs_f64() * 1e3;
            let gpu_start = Instant::now();
            let gpu_f = filmic
                .demosaic_neural_f32(&noisy, &cfg, &builtin)
                .expect("FilmicComputePipeline::demosaic_neural_f32");
            let gpu_ms = gpu_start.elapsed().as_secs_f64() * 1e3;
            let gpu_e = ext
                .demosaic_neural_f32(&noisy, &cfg, &builtin)
                .expect("RawDevelopGpuExtPipeline::demosaic_neural_f32");
            assert!(cpu.iter().flatten().all(|v| v.is_finite()));
            assert!(max_rgb_diff(&cpu, &gpu_f) < PARITY_NEURAL_LIMIT);
            assert!(max_rgb_diff(&cpu, &gpu_e) < PARITY_NEURAL_LIMIT);

            if w == SMALL_W {
                eprintln!(
                    "[S79.3 timing] demosaic_neural {label} {w}x{h}: cpu={cpu_ms:.2}ms gpu={gpu_ms:.2}ms"
                );
                let bilinear = naive_bilinear_demosaic(&noisy, wu, hu, layout);
                let (p_neural, s_neural) = interior_psnr_and_ssim(&gt, &cpu, wu, hu, 5);
                let (p_bilin, s_bilin) = interior_psnr_and_ssim(&gt, &bilinear, wu, hu, 5);
                assert!(p_neural > p_bilin + 1.5 && s_neural > s_bilin);
                if let RawCfaLayout::Bayer(bayer) = layout {
                    let mhc =
                        cpu_mhc_demosaic_bayer_f32_unbounded(&noisy, w, h, bayer, 0.0, 0.0, 0.0)
                            .expect("MHC baseline");
                    let (p_mhc, s_mhc) = interior_psnr_and_ssim(&gt, &mhc, wu, hu, 5);
                    assert!(p_neural > p_mhc + 2.0 && s_neural > s_mhc);
                }
            }
        }
    }
}

fn assert_xtrans_auto_ca_gpu_cpu_and_bayer_roi(filmic: &FilmicComputePipeline) {
    let (w, h) = (144_usize, 108_usize);
    let (wu32, hu32) = (u32::try_from(w).unwrap(), u32::try_from(h).unwrap());
    let xt = XTransCfaPattern::FUJIFILM_DEFAULT;
    let (xt_ca_raw, xt_clean_raw) = build_synthetic_xtrans_ca_pair(w, h, xt);
    let est_poly = estimate_xtrans_auto_ca_polynomial(&xt_ca_raw, w, h, xt);
    assert!(est_poly.red_c1_c2[0] > 0.008 && est_poly.blue_c1_c2[0] < -0.008);
    let corrected = apply_xtrans_auto_ca_cfa_f32_simd(&xt_ca_raw, w, h, xt, est_poly);
    let gpu_corrected = filmic
        .apply_xtrans_auto_ca_f32(&xt_ca_raw, wu32, hu32, xt, est_poly)
        .expect("GPU X-Trans auto_ca");
    let ca_gpu_diff = max_slice_diff(&corrected, &gpu_corrected);
    assert!(
        ca_gpu_diff < PARITY_XTRANS_CA_LIMIT,
        "X-Trans auto_ca GPU vs CPU diff {ca_gpu_diff} >= {PARITY_XTRANS_CA_LIMIT}"
    );

    let (mut err_before, mut err_after) = (0.0_f64, 0.0_f64);
    for y in 12..(h - 12) {
        let yu = u32::try_from(y).unwrap();
        for x in 12..(w - 12) {
            let xu = u32::try_from(x).unwrap();
            let idx = y * w + x;
            if xt.color_at(yu, xu) == CfaColor::Green {
                assert_eq!(corrected[idx].to_bits(), xt_ca_raw[idx].to_bits());
                assert_eq!(gpu_corrected[idx].to_bits(), xt_ca_raw[idx].to_bits());
            } else {
                err_before += f64::from((xt_ca_raw[idx] - xt_clean_raw[idx]).abs());
                err_after += f64::from((corrected[idx] - xt_clean_raw[idx]).abs());
            }
        }
    }
    assert!(err_after < err_before * 0.45);

    assert_xtrans_live_demosaic_ca_parity(filmic, &xt_ca_raw, (w, h), (wu32, hu32), xt);
    assert_bayer_roi_ca_reuse(w, h, wu32, hu32);
}

fn assert_xtrans_live_demosaic_ca_parity(
    filmic: &FilmicComputePipeline,
    xt_ca_raw: &[f32],
    (width, height): (usize, usize),
    (wu32, hu32): (u32, u32),
    xt: XTransCfaPattern,
) {
    let recipe_off = FilmRecipe {
        chromatic_aberration_amount: 0.0,
        lens_correction: LensCorrectionMode::Off,
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        ..FilmRecipe::default().for_raw_input()
    };
    let recipe_on = FilmRecipe {
        chromatic_aberration_amount: 0.25,
        ..recipe_off.clone()
    };
    let rgb_off = demosaic_xtrans_scene_linear_cpu(xt_ca_raw, wu32, hu32, xt, &recipe_off, None)
        .expect("live X-Trans demosaic CA off");
    let rgb_on = demosaic_xtrans_scene_linear_cpu(xt_ca_raw, wu32, hu32, xt, &recipe_on, None)
        .expect("live X-Trans demosaic CA on");
    let gpu_untiled = filmic
        .demosaic_xtrans_and_deconv_scene_linear_f32(xt_ca_raw, (wu32, hu32), xt, &recipe_on, None)
        .expect("untiled GPU X-Trans demosaic with auto_ca");
    let ca_tile_plan = plan_tiles_from_binding_limit(
        wu32,
        hu32,
        XTRANS_AUTO_CA_TILED_BUDGET_BYTES * XTRANS_AUTO_CA_RGBA_BINDING_SCALE,
        AUTO_CA_TILE_HALO_PX,
    );
    assert!(
        ca_tile_plan.tiles.len() >= 4,
        "X-Trans auto_ca tiled test budget must force >= 4 tiles, got {}",
        ca_tile_plan.tiles.len()
    );
    assert!(
        ca_tile_plan
            .tiles
            .iter()
            .any(|tile| (tile.padded_x % 6 != 0) || (tile.padded_y % 6 != 0)),
        "multi-tile X-Trans auto_ca plan must exercise non-zero mod-6 tile phase shift"
    );
    let gpu_tiled = filmic
        .demosaic_xtrans_and_deconv_scene_linear_f32_with_limit(
            xt_ca_raw,
            (wu32, hu32),
            xt,
            &recipe_on,
            None,
            XTRANS_AUTO_CA_TILED_BUDGET_BYTES,
        )
        .expect("tiled GPU X-Trans demosaic with auto_ca");
    let untiled_drift = max_rgb_diff(&rgb_on, &gpu_untiled);
    let tiled_drift = max_rgb_diff(&rgb_on, &gpu_tiled);
    assert!(
        untiled_drift < PARITY_XTRANS_CA_LIMIT,
        "untiled GPU X-Trans auto_ca+demosaic vs CPU drift {untiled_drift} >= {PARITY_XTRANS_CA_LIMIT}"
    );
    assert!(
        tiled_drift < PARITY_XTRANS_CA_LIMIT,
        "tiled GPU X-Trans auto_ca+demosaic vs CPU drift {tiled_drift} >= {PARITY_XTRANS_CA_LIMIT}"
    );

    let chroma_fringe = |rgb: &[[f32; 3]]| -> f64 {
        let mut sum = 0.0_f64;
        for row in 16..(height - 16) {
            for col in 16..(width - 16) {
                let px = rgb[row * width + col];
                sum += f64::from((px[0] - px[1]).abs() + (px[2] - px[1]).abs());
            }
        }
        sum
    };
    assert!(chroma_fringe(&rgb_on) < chroma_fringe(&rgb_off) * 0.55);
}

fn assert_bayer_roi_ca_reuse(w: usize, h: usize, wu32: u32, hu32: u32) {
    let bayer = BayerCfa::Rggb;
    let bayer_poly = LateralCaPolynomial {
        red_c1_c2: [0.015, 0.0],
        blue_c1_c2: [-0.012, 0.0],
    };
    let full_bayer = sample_cfa_from_rgb(
        &build_textured_scene_rgb(w, h),
        w,
        h,
        RawCfaLayout::Bayer(bayer),
    );
    let full_warped = apply_auto_ca_cfa_f32_simd(&full_bayer, w, h, bayer, bayer_poly);
    let (rx, ry, rw, rh) = (32_usize, 24_usize, 64_usize, 48_usize);
    let roi_in = crop_plane(&full_bayer, w, (rx, ry), (rw, rh));
    let (reused_poly, roi_uni) = estimate_or_reuse_auto_ca_for_roi(
        &roi_in,
        (u32::try_from(rw).unwrap(), u32::try_from(rh).unwrap()),
        (u32::try_from(rx).unwrap(), u32::try_from(ry).unwrap()),
        (wu32, hu32),
        bayer,
        0.20,
        Some(bayer_poly),
    )
    .expect("reused full-frame Bayer ROI CA");
    assert_eq!(reused_poly, bayer_poly);
    assert_eq!(
        roi_uni.tile_origin_and_full_dims[0],
        u32::try_from(rx).unwrap()
    );
    let roi_warped =
        apply_auto_ca_cfa_roi_f32_simd(&roi_in, (rw, rh), (rx, ry), (w, h), bayer, reused_poly);
    let mut interior_roi_diff = 0.0_f32;
    for y in 6..(rh - 6) {
        for x in 6..(rw - 6) {
            interior_roi_diff = interior_roi_diff
                .max((roi_warped[y * rw + x] - full_warped[(ry + y) * w + (rx + x)]).abs());
        }
    }
    assert!(interior_roi_diff < 1.0e-5);
}

#[test]
fn xtrans_auto_ca_and_bayer_roi_reuse_plus_4level_wide_halo_defringe_gpu_cpu_parity() {
    let (filmic, ext) = open_pipelines();
    assert_xtrans_auto_ca_gpu_cpu_and_bayer_roi(&filmic);

    for &(dw, dh) in &[(TEST_W, TEST_H), (ODD_W, ODD_H)] {
        let (dwu, dhu) = (dw as usize, dh as usize);
        let mut rgb = vec![[0.08_f32, 0.08, 0.08]; dwu * dhu];
        let edge_x = dwu / 2;
        for y in 0..dhu {
            for x in 0..dwu {
                let px = &mut rgb[y * dwu + x];
                if x >= edge_x {
                    *px = [0.85, 0.85, 0.85];
                }
                if x < edge_x && edge_x - x <= DEFRINGE_HALO_WIDTH {
                    let falloff = 1.0 - u16_f32(edge_x - x - 1) / u16_f32(DEFRINGE_HALO_WIDTH);
                    px[0] += 0.34 * falloff;
                    px[2] += 0.38 * falloff;
                }
            }
        }
        let noop_cfg = CaDefringeConfig::new(0.0, DEFRINGE_EDGE_THRESH);
        assert_eq!(cpu_ca_defringe_rgb_f32(&rgb, dwu, dhu, &noop_cfg), rgb);

        let cfg = CaDefringeConfig::new(DEFRINGE_AMOUNT, DEFRINGE_EDGE_THRESH);
        let cpu_start = Instant::now();
        let cpu_df = cpu_ca_defringe_rgb_f32(&rgb, dwu, dhu, &cfg);
        let cpu_ms = cpu_start.elapsed().as_secs_f64() * 1e3;
        let gpu_start = Instant::now();
        let gpu_df = filmic
            .ca_defringe_rgb_f32(&rgb, dw, dh, &cfg)
            .expect("FilmicComputePipeline::ca_defringe_rgb_f32");
        let gpu_ms = gpu_start.elapsed().as_secs_f64() * 1e3;
        let ext_df = ext
            .ca_defringe_rgb_f32(&rgb, dw, dh, &cfg)
            .expect("RawDevelopGpuExtPipeline::ca_defringe_rgb_f32");
        assert!(max_rgb_diff(&cpu_df, &gpu_df) < PARITY_DEFRINGE_LIMIT);
        assert!(max_rgb_diff(&cpu_df, &ext_df) < PARITY_DEFRINGE_LIMIT);
        for (a, b) in rgb.iter().zip(&cpu_df) {
            assert_eq!(a[1].to_bits(), b[1].to_bits());
        }
        if dw == TEST_W {
            eprintln!("[S79.3 timing] ca_defringe {dw}x{dh}: cpu={cpu_ms:.2}ms gpu={gpu_ms:.2}ms");
            let halo_energy = |plane: &[[f32; 3]]| -> f64 {
                let mut sum = 0.0_f64;
                for y in 8..(dhu - 8) {
                    for x in (edge_x - DEFRINGE_HALO_WIDTH)..edge_x {
                        let p = plane[y * dwu + x];
                        sum += f64::from((p[0] - p[1]).abs() + (p[2] - p[1]).abs());
                    }
                }
                sum
            };
            assert!(halo_energy(&cpu_df) < halo_energy(&rgb) * MAX_HALO_RESIDUAL_RATIO);
        }
    }

    let uniform = vec![[0.82_f32, 0.14, 0.22]; (SMALL_W * SMALL_H) as usize];
    let uniform_out = cpu_ca_defringe_rgb_f32(
        &uniform,
        SMALL_W as usize,
        SMALL_H as usize,
        &CaDefringeConfig::new(1.0, DEFRINGE_EDGE_THRESH),
    );
    assert!(max_rgb_diff(&uniform, &uniform_out) < 1.0e-6);
}

fn assert_burst_noise_parity_and_reduction(
    cpu_noise: Option<DngNoiseModel>,
    gpu_noise: Option<DngNoiseModel>,
    base_noise: DngNoiseModel,
    require_reduction: bool,
    label: &str,
) {
    let cn = cpu_noise.expect("CPU burst merged_noise");
    let gn = gpu_noise.expect("GPU burst merged_noise");
    let rel_a = (gn.noise_a - cn.noise_a).abs() / cn.noise_a.max(1.0e-9);
    let rel_b = (gn.noise_b - cn.noise_b).abs() / cn.noise_b.max(1.0e-9);
    assert!(
        rel_a < 0.08 && rel_b < 0.08,
        "{label}: GPU vs CPU merged_noise mismatch: cpu=({:.3e},{:.3e}) gpu=({:.3e},{:.3e}) rel=({rel_a:.3},{rel_b:.3})",
        cn.noise_a,
        cn.noise_b,
        gn.noise_a,
        gn.noise_b
    );
    if require_reduction {
        assert!(
            gn.noise_a < base_noise.noise_a * 0.65 && gn.noise_b < base_noise.noise_b * 0.65,
            "{label}: merged_noise did not reduce variance: base=({:.3e},{:.3e}) merged=({:.3e},{:.3e})",
            base_noise.noise_a,
            base_noise.noise_b,
            gn.noise_a,
            gn.noise_b
        );
    }
}

fn verify_hdr_bracket_gpu_cpu_parity(
    filmic: &FilmicComputePipeline,
    clean_ref: &[f32],
    (w, h): (u32, u32),
    layout: RawCfaLayout,
    noise_model: DngNoiseModel,
    label: &str,
) {
    let wu = w as usize;
    let hdr_evs = [0.25_f32, 1.0_f32, 4.0_f32];
    let hdr_bufs: Vec<Vec<f32>> = hdr_evs
        .iter()
        .map(|&ev| {
            clean_ref
                .iter()
                .enumerate()
                .map(|(i, &v)| {
                    let ch = cfa_color_at(layout, i % wu, i / wu);
                    (v * ev).min(BURST_WB[ch])
                })
                .collect()
        })
        .collect();
    let hdr_frames: Vec<LinearBurstFrame<'_>> = hdr_bufs
        .iter()
        .zip(hdr_evs)
        .map(|(buf, ev)| LinearBurstFrame {
            cfa_f32: buf,
            wb_gains_rgb: BURST_WB,
            noise_model: Some(noise_model),
            exposure: FrameRadiometricExposure {
                exposure_time_s: 0.008 * ev,
                ..FrameRadiometricExposure::default()
            },
        })
        .collect();
    let cpu_hdr = match layout {
        RawCfaLayout::Bayer(b) => merge_linear_cfa_burst(&hdr_frames, w, h, b).expect("CPU HDR"),
        RawCfaLayout::XTrans(xt) => {
            merge_linear_xtrans_cfa_burst(&hdr_frames, w, h, xt).expect("CPU XT HDR")
        }
    };
    let gpu_hdr = filmic
        .merge_cfa_burst_gpu(&hdr_frames, w, h, layout)
        .expect("GPU HDR burst");
    assert!(cpu_hdr.is_hdr_bracket && gpu_hdr.is_hdr_bracket);
    assert_burst_noise_parity_and_reduction(
        cpu_hdr.merged_noise,
        gpu_hdr.merged_noise,
        noise_model,
        false,
        &format!("{label}_hdr"),
    );
    let hdr_diff = max_slice_diff(&cpu_hdr.cfa_f32, &gpu_hdr.cfa_f32);
    assert!(
        hdr_diff < PARITY_BURST_LIMIT,
        "{label} HDR burst GPU vs CPU diff {hdr_diff} >= {PARITY_BURST_LIMIT}"
    );
}

fn assert_gpu_tile_flow_matches_cpu_and_shift(
    filmic: &FilmicComputePipeline,
    clean_ref: &[f32],
    clean_shifted: &[f32],
    (w, h): (u32, u32),
    layout: RawCfaLayout,
    label: &str,
) {
    let (ref_pyr, tgt_pyr) = match layout {
        RawCfaLayout::Bayer(_) => (
            CfaLumaPyramid::from_linear_cfa(clean_ref, w, h).expect("Bayer ref pyr"),
            CfaLumaPyramid::from_linear_cfa(clean_shifted, w, h).expect("Bayer tgt pyr"),
        ),
        RawCfaLayout::XTrans(xt) => (
            CfaLumaPyramid::from_linear_xtrans_cfa(clean_ref, w, h, xt).expect("XT ref pyr"),
            CfaLumaPyramid::from_linear_xtrans_cfa(clean_shifted, w, h, xt).expect("XT tgt pyr"),
        ),
    };
    let cpu_flow = refine_dense_tile_flow(&ref_pyr, &tgt_pyr, &PlanarHomography::IDENTITY);
    let gpu_flow = filmic
        .refine_burst_tile_flow_gpu(&ref_pyr, &tgt_pyr, &PlanarHomography::IDENTITY, layout)
        .expect("GPU tile-flow PASS_MODE=0");
    assert_eq!(cpu_flow.grid_cols, gpu_flow.grid_cols);
    assert_eq!(cpu_flow.grid_rows, gpu_flow.grid_rows);
    let horiz_diff = max_slice_diff(&cpu_flow.residual_dx_cfa, &gpu_flow.residual_dx_cfa);
    let vert_diff = max_slice_diff(&cpu_flow.residual_dy_cfa, &gpu_flow.residual_dy_cfa);
    assert!(
        horiz_diff < PARITY_FLOW_LIMIT && vert_diff < PARITY_FLOW_LIMIT,
        "{label} GPU tile flow vs CPU mismatch: dx={horiz_diff:.4} dy={vert_diff:.4}"
    );
    let mut err_sum = 0.0_f32;
    let mut active = 0_usize;
    for (&dx, &dy) in gpu_flow
        .residual_dx_cfa
        .iter()
        .zip(&gpu_flow.residual_dy_cfa)
    {
        if dx.abs() + dy.abs() > 0.01 {
            err_sum += (dx + BURST_SHIFT_DX).abs() + (dy + BURST_SHIFT_DY).abs();
            active += 1;
        }
    }
    assert!(
        active > 0,
        "{label}: GPU tile flow produced zero active tiles"
    );
    let mae = err_sum / (2.0 * u16_f32(active));
    assert!(
        mae < MAX_FLOW_MAE_PX,
        "{label}: GPU tile flow MAE {mae:.3} px >= {MAX_FLOW_MAE_PX} px (active={active})"
    );
}

fn verify_lowlight_burst_for_layout(
    filmic: &FilmicComputePipeline,
    ext: &RawDevelopGpuExtPipeline,
    (w, h): (u32, u32),
    layout: RawCfaLayout,
    noise_model: DngNoiseModel,
    label: &str,
) -> Vec<f32> {
    let (wu, hu) = (w as usize, h as usize);
    let clean_ref = render_shifted_burst_cfa((wu, hu), layout, (0.0, 0.0));
    let clean_shifted =
        render_shifted_burst_cfa((wu, hu), layout, (BURST_SHIFT_DX, BURST_SHIFT_DY));
    if let RawCfaLayout::XTrans(xt) = layout {
        let warp = align_linear_xtrans_cfa_pair(&clean_ref, &clean_shifted, w, h, xt, 1.0, false);
        let (wx, wy) = warp.warp_cfa(u16_f32(wu / 2), u16_f32(hu / 2));
        let err_x = ((wx - u16_f32(wu / 2)) + BURST_SHIFT_DX).abs();
        let err_y = ((wy - u16_f32(hu / 2)) + BURST_SHIFT_DY).abs();
        assert!(err_x < 0.25 && err_y < 0.25);
        let warped = resample_same_color_xtrans_cfa(&clean_shifted, w, h, xt, &warp);
        assert!(warped.aligned.iter().all(|v| v.is_finite()));
    }
    assert_gpu_tile_flow_matches_cpu_and_shift(
        filmic,
        &clean_ref,
        &clean_shifted,
        (w, h),
        layout,
        label,
    );
    assert!(BurstAlignmentWarp::identity(w, h).is_identity());

    let mut frame_bufs = Vec::with_capacity(4);
    for k in 0..4_u64 {
        let shift = if k == 0 {
            (0.0, 0.0)
        } else {
            (
                0.45 * f32::from(u8::try_from(k).unwrap()),
                -0.35 * f32::from(u8::try_from(k).unwrap()),
            )
        };
        let base = render_shifted_burst_cfa((wu, hu), layout, shift);
        frame_bufs.push(add_poisson_gaussian_noise(
            &base,
            noise_model.noise_a,
            noise_model.noise_b,
            RNG_SEED_A.wrapping_add(k * 997),
        ));
    }
    let burst_frames: Vec<LinearBurstFrame<'_>> = frame_bufs
        .iter()
        .map(|buf| LinearBurstFrame {
            cfa_f32: buf,
            wb_gains_rgb: BURST_WB,
            noise_model: Some(noise_model),
            exposure: FrameRadiometricExposure::default(),
        })
        .collect();

    let cpu_start = Instant::now();
    let cpu_merged = match layout {
        RawCfaLayout::Bayer(b) => {
            merge_linear_cfa_burst(&burst_frames, w, h, b).expect("CPU Bayer burst")
        }
        RawCfaLayout::XTrans(xt) => {
            merge_linear_xtrans_cfa_burst(&burst_frames, w, h, xt).expect("CPU X-Trans burst")
        }
    };
    let cpu_ms = cpu_start.elapsed().as_secs_f64() * 1e3;
    let gpu_start = Instant::now();
    let gpu_merged = filmic
        .merge_cfa_burst_gpu(&burst_frames, w, h, layout)
        .expect("FilmicComputePipeline::merge_cfa_burst_gpu");
    let gpu_ms = gpu_start.elapsed().as_secs_f64() * 1e3;
    let ext_merged = ext
        .merge_cfa_burst_gpu(&burst_frames, w, h, layout)
        .expect("RawDevelopGpuExtPipeline::merge_cfa_burst_gpu");
    let auto_merged =
        merge_cfa_burst_gpu_or_cpu(&burst_frames, w, h, layout).expect("auto burst merge");
    eprintln!(
        "[S79.3 timing] burst_merge {label} {w}x{h} (4f): cpu={cpu_ms:.2}ms gpu={gpu_ms:.2}ms"
    );

    assert!(max_slice_diff(&cpu_merged.cfa_f32, &gpu_merged.cfa_f32) < PARITY_BURST_LIMIT);
    assert!(max_slice_diff(&cpu_merged.cfa_f32, &ext_merged.cfa_f32) < PARITY_BURST_LIMIT);
    assert!(max_slice_diff(&cpu_merged.cfa_f32, &auto_merged.cfa_f32) < PARITY_BURST_LIMIT);
    assert_burst_noise_parity_and_reduction(
        cpu_merged.merged_noise,
        gpu_merged.merged_noise,
        noise_model,
        true,
        label,
    );

    let (mut mse_single, mut mse_merged) = (0.0_f64, 0.0_f64);
    for y in 12..(hu - 12) {
        for x in 12..(wu - 12) {
            let i = y * wu + x;
            mse_single += f64::from(frame_bufs[0][i] - clean_ref[i]).powi(2);
            mse_merged += f64::from(gpu_merged.cfa_f32[i] - clean_ref[i]).powi(2);
        }
    }
    assert!(mse_merged < mse_single * 0.50);
    clean_ref
}

#[test]
fn bayer_and_xtrans_gpu_and_simd_burst_alignment_tile_flow_and_hdr_merge_parity() {
    let (filmic, ext) = open_pipelines();
    let noise_model = DngNoiseModel {
        noise_a: 4.0e-4,
        noise_b: BURST_NOISE_SIGMA * BURST_NOISE_SIGMA,
        noise_a_rgb: [4.0e-4; 3],
        noise_b_rgb: [BURST_NOISE_SIGMA * BURST_NOISE_SIGMA; 3],
        ..DngNoiseModel::from_iso(1600)
    };
    for (label, layout) in [
        ("bayer", RawCfaLayout::Bayer(BayerCfa::Rggb)),
        (
            "xtrans",
            RawCfaLayout::XTrans(XTransCfaPattern::FUJIFILM_DEFAULT),
        ),
    ] {
        let clean_ref = verify_lowlight_burst_for_layout(
            &filmic,
            &ext,
            (TEST_W, TEST_H),
            layout,
            noise_model,
            label,
        );
        verify_hdr_bracket_gpu_cpu_parity(
            &filmic,
            &clean_ref,
            (TEST_W, TEST_H),
            layout,
            noise_model,
            label,
        );
    }
}

#[test]
fn simd_vectorized_xtrans_mhc_and_hot_pixel_parity_across_wide_and_odd_frames() {
    let xt = XTransCfaPattern::FUJIFILM_DEFAULT;
    for &(w, h) in &[(WIDE_W, WIDE_H), (WIDE_ODD_XT_W, WIDE_ODD_XT_H)] {
        let (wu, hu) = (w as usize, h as usize);
        let scene = build_textured_scene_rgb(wu, hu);
        let mut xt_raw = sample_cfa_from_rgb(&scene, wu, hu, RawCfaLayout::XTrans(xt));
        let (hot_x, hot_y) = (64_usize, 38_usize);
        let base_val = xt_raw[hot_y * wu + hot_x];
        xt_raw[hot_y * wu + hot_x] = base_val + 0.95;

        let rgb = cpu_xtrans_demosaic_f32(&xt_raw, &DemosaicXTransConfig::new(w, h, xt))
            .expect("SIMD X-Trans demosaic");
        assert_eq!(rgb.len(), wu * hu);
        assert!(rgb.iter().flatten().all(|v| v.is_finite()));
        let hot_ch = cfa_color_at(RawCfaLayout::XTrans(xt), hot_x, hot_y);
        assert!((rgb[hot_y * wu + hot_x][hot_ch] - base_val).abs() < 0.15);

        let sub_raw = crop_plane(&xt_raw, wu, (24, 18), (24, 24));
        let sub_rgb = cpu_xtrans_demosaic_f32(&sub_raw, &DemosaicXTransConfig::new(24, 24, xt))
            .expect("scalar X-Trans subcrop");
        assert!(max_subcrop_rgb_diff(&sub_rgb, &rgb, wu, (24, 18), (24, 24, 6)) < 1.0e-5);
    }

    for &(w, h) in &[(WIDE_W, WIDE_H), (WIDE_ODD_W, WIDE_ODD_H)] {
        let (wu, hu) = (w as usize, h as usize);
        let scene = build_textured_scene_rgb(wu, hu);
        for bayer in [
            BayerCfa::Rggb,
            BayerCfa::Bggr,
            BayerCfa::Grbg,
            BayerCfa::Gbrg,
        ] {
            let raw = sample_cfa_from_rgb(&scene, wu, hu, RawCfaLayout::Bayer(bayer));
            let mhc = cpu_mhc_demosaic_bayer_f32_unbounded(&raw, w, h, bayer, 0.0, 0.1, 0.1)
                .expect("SIMD MHC");
            let (psnr, _) = interior_psnr_and_ssim(&scene, &mhc, wu, hu, 4);
            assert!(psnr > 37.5);
            let sub_raw = crop_plane(&raw, wu, (20, 12), (16, 16));
            let sub_mhc =
                cpu_mhc_demosaic_bayer_f32_unbounded(&sub_raw, 16, 16, bayer, 0.0, 0.1, 0.1)
                    .expect("scalar MHC subcrop");
            assert!(max_subcrop_rgb_diff(&sub_mhc, &mhc, wu, (20, 12), (16, 16, 3)) < 1.0e-5);
        }
    }

    let (wu, hu) = (WIDE_ODD_W as usize, WIDE_ODD_H as usize);
    let mut raw_u16 = vec![512_u16; wu * hu];
    let (hx, hy) = (46_usize, 38_usize);
    raw_u16[hy * wu + hx] = 1020;
    let mk_prep = |width: usize, height: usize| BayerPrepareHlreconConfig {
        width,
        height,
        cfa: BayerCfa::Rggb,
        phase_black_levels: [64.0; 4],
        phase_white_levels: [1023.0; 4],
        wb_gains_rgb: [1.0; 3],
        kappa_rgb: [1.0; 3],
        opcode_list_2: &[],
        hot_pixel_filter: true,
        highlight_recon: false,
    };
    let prepared = cpu_prepare_and_hlrecon_bayer(&mk_prep(wu, hu), &raw_u16);
    let sub_u16 = crop_plane(&raw_u16, wu, (40, 32), (16, 16));
    let sub_prep = cpu_prepare_and_hlrecon_bayer(&mk_prep(16, 16), &sub_u16);
    let expected_mid = (512.0_f32 - 64.0) / (1023.0 - 64.0);
    assert!((prepared[hy * wu + hx] - expected_mid).abs() < 0.05);
    assert!((prepared[hy * wu + hx] - sub_prep[6 * 16 + 6]).abs() < 1.0e-5);
}

#[test]
fn invalid_dimensions_short_buffers_and_gpu_errors_propagate_loudly() {
    let layout = RawCfaLayout::Bayer(BayerCfa::Rggb);
    let mosaic_cfg = MosaicDenoiseConfig::from_noise_ab(layout, (1e-3, 1e-4), 1.0);
    assert!(matches!(
        try_cpu_denoise_mosaic_f32(&[0.5; 16], 0, 4, &mosaic_cfg),
        Err(RawDevelopError::InvalidDimensions(_))
    ));
    assert!(matches!(
        try_cpu_denoise_mosaic_f32(&[0.5; 4], 4, 4, &mosaic_cfg),
        Err(RawDevelopError::BufferTooShort {
            actual: 4,
            expected: 16
        })
    ));

    let df_cfg = CaDefringeConfig::new(0.8, DEFRINGE_EDGE_THRESH);
    assert!(matches!(
        try_cpu_ca_defringe_rgb_f32(&[[0.5; 3]; 16], 4, 0, &df_cfg),
        Err(RawDevelopError::InvalidDimensions(_))
    ));
    assert!(matches!(
        try_cpu_ca_defringe_rgb_f32(&[[0.5; 3]; 5], 4, 4, &df_cfg),
        Err(RawDevelopError::BufferTooShort {
            actual: 5,
            expected: 16
        })
    ));

    let builtin = NeuralDemosaicWeights::builtin_default();
    assert!(matches!(
        cpu_neural_demosaic_f32(
            &[0.5; 16],
            &DemosaicNeuralConfig::new(0, 4, layout),
            &builtin
        ),
        Err(RawDevelopError::InvalidDimensions(_))
    ));
    assert!(matches!(
        cpu_neural_demosaic_f32(
            &[0.5; 3],
            &DemosaicNeuralConfig::new(4, 4, layout),
            &builtin
        ),
        Err(RawDevelopError::BufferTooShort {
            actual: 3,
            expected: 16
        })
    ));

    let recipe = FilmRecipe::default().for_raw_input();
    let opts = RawDevelopStageOptions::default();
    assert!(
        demosaic_scene_linear_with_options(&[0.5; 16], 0, 4, layout, &recipe, None, &opts).is_err()
    );
    assert!(
        demosaic_scene_linear_with_options(&[0.5; 3], 4, 4, layout, &recipe, None, &opts).is_err()
    );

    let xt = XTransCfaPattern::FUJIFILM_DEFAULT;
    assert!(matches!(
        merge_linear_xtrans_cfa_burst(&[], 16, 16, xt),
        Err(RawDevelopError::BurstMerge(_))
    ));
    let short_frame = [LinearBurstFrame {
        cfa_f32: &[0.2_f32; 8],
        wb_gains_rgb: BURST_WB,
        noise_model: None,
        exposure: FrameRadiometricExposure::default(),
    }];
    assert!(matches!(
        merge_linear_xtrans_cfa_burst(&short_frame, 0, 16, xt),
        Err(RawDevelopError::InvalidDimensions(_))
    ));
    assert!(matches!(
        merge_linear_xtrans_cfa_burst(&short_frame, 16, 16, xt),
        Err(RawDevelopError::BufferTooShort {
            actual: 8,
            expected: 256
        })
    ));
    assert!(matches!(
        merge_cfa_burst_gpu_or_cpu(&short_frame, 16, 16, RawCfaLayout::XTrans(xt)),
        Err(EngineError::ProcessingError)
    ));
}

#[test]
fn xtrans_dng_end_to_end_develop_sets_pre_ca_applied_and_prevents_double_ca() {
    let (width, height) = (XTRANS_DNG_TEST_W as usize, XTRANS_DNG_TEST_H as usize);
    let xt = XTransCfaPattern::FUJIFILM_DEFAULT;
    let (xt_ca_raw, _) = build_synthetic_xtrans_ca_pair(width, height, xt);
    let dng = write_synthetic_xtrans_ca_dng(&xt_ca_raw, XTRANS_DNG_TEST_W, XTRANS_DNG_TEST_H, xt);
    let base = FilmRecipe {
        film_stock: Some(FilmStockId::Standard),
        grain_amount: 0.0,
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        sharpening: 0.0,
        capture_sharpening: 0.0,
        lens_distortion_k2: 0.0,
        ..FilmRecipe::default().for_raw_input()
    };
    let recipe_off = FilmRecipe {
        chromatic_aberration_amount: 0.0,
        lens_correction: LensCorrectionMode::Off,
        ..base.clone()
    };
    let recipe_slider = FilmRecipe {
        chromatic_aberration_amount: CHROMATIC_ABERRATION_MAX,
        lens_correction: LensCorrectionMode::Off,
        ..base.clone()
    };
    let recipe_auto = FilmRecipe {
        chromatic_aberration_amount: 0.0,
        lens_correction: LensCorrectionMode::Auto,
        ..base
    };
    assert!(
        (recipe_slider.effective_raw_auto_ca_amount() - CHROMATIC_ABERRATION_MAX).abs() <= 1.0e-6
    );
    assert!(
        (recipe_auto.effective_raw_auto_ca_amount() - CHROMATIC_ABERRATION_MAX).abs() <= 1.0e-6
    );

    let decoded_off = try_decode_xtrans_dng_as_linear_raw(&dng, &recipe_off)
        .expect("X-Trans DNG recognized")
        .expect("decode X-Trans DNG with CA off");
    let decoded_slider = try_decode_xtrans_dng_as_linear_raw(&dng, &recipe_slider)
        .expect("X-Trans DNG recognized")
        .expect("decode X-Trans DNG with CA=0.20");
    assert!(!decoded_off.pre_ca_applied);
    assert!(
        decoded_slider.pre_ca_applied,
        "X-Trans DNG decode at chromatic_aberration_amount=0.20 must set pre_ca_applied=true"
    );

    let preview_off =
        decode_raw_preview_plane(&dng, &recipe_off, XTRANS_DNG_TEST_W).expect("preview CA off");
    let preview_slider =
        decode_raw_preview_plane(&dng, &recipe_slider, XTRANS_DNG_TEST_W).expect("preview CA=0.20");
    assert!(!preview_off.pre_ca_applied);
    assert!(
        preview_slider.pre_ca_applied,
        "X-Trans preview decode at chromatic_aberration_amount=0.20 must propagate pre_ca_applied=true"
    );

    let developed_off = develop_raw_or_fallback(
        &dng,
        &recipe_off,
        Some(FilmStockId::Standard),
        OutputGeometry::Stored,
    )
    .expect("develop X-Trans DNG CA off");
    let developed_slider = develop_raw_or_fallback(
        &dng,
        &recipe_slider,
        Some(FilmStockId::Standard),
        OutputGeometry::Stored,
    )
    .expect("develop X-Trans DNG CA=0.20");
    let developed_auto = develop_raw_or_fallback(
        &dng,
        &recipe_auto,
        Some(FilmStockId::Standard),
        OutputGeometry::Stored,
    )
    .expect("develop X-Trans DNG LensCorrectionMode::Auto");

    let fringe_off = srgb_interior_chroma_fringe(&developed_off.graded.pixels, width, height, 16);
    let fringe_slider =
        srgb_interior_chroma_fringe(&developed_slider.graded.pixels, width, height, 16);
    assert!(
        fringe_slider < fringe_off * 0.60,
        "end-to-end X-Trans DNG CA=0.20 should cut sRGB chroma fringe ({fringe_slider:.1} vs {fringe_off:.1})"
    );
    let double_ca_diff = max_u8_slice_diff(
        &developed_slider.graded.pixels,
        &developed_auto.graded.pixels,
    );
    assert_eq!(
        double_ca_diff, 0,
        "chromatic_aberration_amount=0.20 must not double-apply post-grade CA after pre-demosaic X-Trans auto_ca (max sRGB diff {double_ca_diff})"
    );
    assert_xtrans_loupe_and_raw_to_rgb_no_double_ca(
        &dng,
        &recipe_off,
        &recipe_slider,
        &recipe_auto,
    );
}
