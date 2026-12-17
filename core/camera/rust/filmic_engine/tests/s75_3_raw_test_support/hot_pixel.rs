//! Track S75.3 Part 2: noise-profiled top-2 trimmed order-statistic hot-pixel filter parity
//! across Bayer (`RGGB`, `BGGR`), `6×6` X-Trans, and strip-tiled GPU dispatches.

use super::super::*;

fn inject_bayer_star(samples: &mut [u16], width: usize, (cx, cy): (usize, usize), bg: f32) {
    let excess = STAR_PEAK_VAL - bg;
    for dy in -1_isize..=1 {
        for dx in -1_isize..=1 {
            let col = usize::try_from(isize::try_from(cx).unwrap() + dx).unwrap();
            let row = usize::try_from(isize::try_from(cy).unwrap() + dy).unwrap();
            let val = if dx == 0 && dy == 0 {
                STAR_PEAK_VAL
            } else if dx == 0 || dy == 0 {
                bg + STAR_CROSS_SPILL_FRAC * excess
            } else {
                bg + STAR_DIAG_SPILL_FRAC * excess
            };
            samples[row * width + col] = linear_to_raw_u16(val);
        }
    }
}

fn verify_bayer_hot_pixel_cfa(cfa: BayerCfa, pipe: &FilmicComputePipeline) {
    let noise_ab = (BASE_SENSOR_NOISE_A, BASE_SENSOR_NOISE_B);
    let mut samples = vec![0_u16; HOTPX_W * HOTPX_H];
    for row in 0..HOTPX_H {
        let bg = if row < HOTPX_H / 2 {
            DARK_BG_A
        } else {
            DARK_BG_B
        };
        for col in 0..HOTPX_W {
            samples[row * HOTPX_W + col] = linear_to_raw_u16(bg);
        }
    }
    let targets = [
        (ISO_HOT_POS_A.0, ISO_HOT_POS_A.1, DARK_BG_A, SHADOW_HOT_A),
        (ISO_HOT_POS_B.0, ISO_HOT_POS_B.1, DARK_BG_B, SHADOW_HOT_B),
        (
            PAIR_SHADOW_POS.0,
            PAIR_SHADOW_POS.1,
            DARK_BG_A,
            PAIRED_HOT_SHADOW,
        ),
        (
            PAIR_SHADOW_POS.0 + 2,
            PAIR_SHADOW_POS.1,
            DARK_BG_A,
            PAIRED_HOT_SHADOW,
        ),
        (PAIR_MID_POS.0, PAIR_MID_POS.1, DARK_BG_B, PAIRED_HOT_MID),
        (
            PAIR_MID_POS.0 + 2,
            PAIR_MID_POS.1,
            DARK_BG_B,
            PAIRED_HOT_MID,
        ),
    ];
    for &(hx, hy, _, peak) in &targets {
        samples[hy * HOTPX_W + hx] = linear_to_raw_u16(peak);
    }
    inject_bayer_star(&mut samples, HOTPX_W, BAYER_STAR_POS, DARK_BG_A);

    let cfg_on = BayerPrepareHlreconConfig {
        width: HOTPX_W,
        height: HOTPX_H,
        cfa,
        phase_black_levels: [RAW_BLACK_F32; PHASE_SLOTS],
        phase_white_levels: [RAW_WHITE_F32; PHASE_SLOTS],
        wb_gains_rgb: [1.0; RGB_CHANNELS],
        kappa_rgb: [1.0; RGB_CHANNELS],
        opcode_list_2: &[],
        hot_pixel_filter: true,
        highlight_recon: true,
    };
    let cfg_off = BayerPrepareHlreconConfig {
        hot_pixel_filter: false,
        ..cfg_on
    };
    let cpu_on = cpu_prepare_and_hlrecon_bayer_with_noise(&cfg_on, &samples, noise_ab);
    let cpu_off = cpu_prepare_and_hlrecon_bayer_with_noise(&cfg_off, &samples, noise_ab);

    for (hx, hy, bg, peak) in targets {
        let residual = (cpu_on[hy * HOTPX_W + hx] - bg).abs();
        assert!(
            residual <= MAX_HOT_RESIDUAL_FRAC * (peak - bg),
            "{cfa:?} hot pixel ({hx},{hy}) residual {residual}"
        );
    }
    let star_idx = BAYER_STAR_POS.1 * HOTPX_W + BAYER_STAR_POS.0;
    assert!((cpu_on[star_idx] - cpu_off[star_idx]).abs() <= STAR_EXACT_TOL);

    let gpu_on = gpu_prepare_and_hlrecon_bayer_with_noise(pipe, &cfg_on, &samples, noise_ab)
        .expect("GPU prepare_and_hlrecon_bayer_with_noise");
    let max_diff = cpu_on
        .iter()
        .zip(&gpu_on)
        .map(|(lhs, rhs)| (lhs - rhs).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_diff < GPU_CPU_BAYER_TOL,
        "{cfa:?} GPU vs CPU max_diff={max_diff}"
    );
}

fn verify_bayer_strip_tiled_high_iso_noise_ab_parity(pipe: &FilmicComputePipeline) {
    let high_nm = DngNoiseModel::from_iso(STRIP_TILED_HIGH_ISO);
    let high_noise_ab = (
        STRIP_TILED_NOISE_MULT * high_nm.noise_a,
        STRIP_TILED_NOISE_MULT * high_nm.noise_b,
    );
    let sigma = (high_noise_ab.0 * NOISE_FIELD_BG + high_noise_ab.1).sqrt();
    let mut rng = SplitMix64(SEED_STRIP_TILED_NOISE);
    let mut samples: Vec<u16> = (0..(NOISE_FIELD_DIM * NOISE_FIELD_DIM))
        .map(|_| {
            linear_to_raw_u16(
                (NOISE_FIELD_BG + sigma * rng.next_gaussian())
                    .clamp(NOISE_FIELD_CLAMP_LO, NOISE_FIELD_CLAMP_HI),
            )
        })
        .collect();
    samples[ISO_HOT_POS_A.1 * NOISE_FIELD_DIM + ISO_HOT_POS_A.0] =
        linear_to_raw_u16(NOISE_FIELD_CLAMP_HI);

    let cfg_on = BayerPrepareHlreconConfig {
        width: NOISE_FIELD_DIM,
        height: NOISE_FIELD_DIM,
        cfa: BayerCfa::Rggb,
        phase_black_levels: [RAW_BLACK_F32; PHASE_SLOTS],
        phase_white_levels: [RAW_WHITE_F32; PHASE_SLOTS],
        wb_gains_rgb: [1.0; RGB_CHANNELS],
        kappa_rgb: [1.0; RGB_CHANNELS],
        opcode_list_2: &[],
        hot_pixel_filter: true,
        highlight_recon: true,
    };
    let cpu_ref = cpu_prepare_and_hlrecon_bayer_with_noise(&cfg_on, &samples, high_noise_ab);
    let gpu_tiled = pipe
        .prepare_and_hlrecon_bayer_with_noise_and_limit(
            &cfg_on,
            &samples,
            Some(high_noise_ab),
            STRIP_TILED_SMALL_MAX_BINDING_BYTES,
        )
        .expect("strip-tiled GPU prepare_and_hlrecon_bayer_with_noise_and_limit");
    let max_diff = cpu_ref
        .iter()
        .zip(&gpu_tiled)
        .map(|(lhs, rhs)| (lhs - rhs).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_diff < GPU_CPU_BAYER_TOL,
        "strip-tiled high-ISO GPU vs CPU max_diff={max_diff}"
    );

    let gpu_dropped_noise = pipe
        .prepare_and_hlrecon_bayer_with_limit(
            &cfg_on,
            &samples,
            STRIP_TILED_SMALL_MAX_BINDING_BYTES,
        )
        .expect("strip-tiled GPU without noise_ab");
    let dropped_altered = gpu_tiled
        .iter()
        .zip(&gpu_dropped_noise)
        .filter(|(lhs, rhs)| (*lhs - *rhs).abs() > GPU_CPU_BAYER_TOL)
        .count();
    assert!(
        dropped_altered >= MIN_DROPPED_NOISE_AB_FALSE_POSITIVES,
        "dropping noise_ab in strip-tiled path must alter high-ISO grain (got {dropped_altered})"
    );
}

fn verify_bayer_gaussian_false_positive_rate() {
    let nm = DngNoiseModel::from_iso(HOTPX_NOISE_FIELD_ISO);
    let sigma = (nm.noise_a * NOISE_FIELD_BG + nm.noise_b).sqrt();
    let mut rng = SplitMix64(SEED_NOISE_FIELD);
    let samples: Vec<u16> = (0..(NOISE_FIELD_DIM * NOISE_FIELD_DIM))
        .map(|_| {
            linear_to_raw_u16(
                (NOISE_FIELD_BG + sigma * rng.next_gaussian())
                    .clamp(NOISE_FIELD_CLAMP_LO, NOISE_FIELD_CLAMP_HI),
            )
        })
        .collect();
    let cfg_on = BayerPrepareHlreconConfig {
        width: NOISE_FIELD_DIM,
        height: NOISE_FIELD_DIM,
        cfa: BayerCfa::Rggb,
        phase_black_levels: [RAW_BLACK_F32; PHASE_SLOTS],
        phase_white_levels: [RAW_WHITE_F32; PHASE_SLOTS],
        wb_gains_rgb: [1.0; RGB_CHANNELS],
        kappa_rgb: [1.0; RGB_CHANNELS],
        opcode_list_2: &[],
        hot_pixel_filter: true,
        highlight_recon: false,
    };
    let cfg_off = BayerPrepareHlreconConfig {
        hot_pixel_filter: false,
        ..cfg_on
    };
    let noise_ab = (nm.noise_a, nm.noise_b);
    let out_on = cpu_prepare_and_hlrecon_bayer_with_noise(&cfg_on, &samples, noise_ab);
    let out_off = cpu_prepare_and_hlrecon_bayer_with_noise(&cfg_off, &samples, noise_ab);
    let altered = out_on
        .iter()
        .zip(&out_off)
        .filter(|(lhs, rhs)| (*lhs - *rhs).abs() > STAR_EXACT_TOL)
        .count();
    assert!(
        altered <= MAX_GAUSSIAN_FALSE_POSITIVES,
        "Gaussian FP count={altered}"
    );
}

fn find_xtrans_site(
    cfa: XTransCfaPattern,
    target: CfaColor,
    (x0, y0): (usize, usize),
) -> (usize, usize) {
    for dy in 0..XTRANS_PERIOD {
        for dx in 0..XTRANS_PERIOD {
            let (col, row) = (x0 + dx, y0 + dy);
            if cfa.color_at(u32::try_from(row).unwrap(), u32::try_from(col).unwrap()) == target {
                return (col, row);
            }
        }
    }
    unreachable!("every 6x6 X-Trans cell contains R, G, and B")
}

fn verify_xtrans_hot_pixel_and_gpu_parity(pipe: &FilmicComputePipeline) {
    let cfa = XTransCfaPattern::FUJIFILM_DEFAULT;
    let nm = DngNoiseModel::from_rgb_profile(
        [BASE_SENSOR_NOISE_A; RGB_CHANNELS],
        [BASE_SENSOR_NOISE_B; RGB_CHANNELS],
        HOTPX_ISO_NOMINAL,
    );
    let mut clean_cfa = vec![DARK_BG_A; HOTPX_W * HOTPX_H];
    let excess = STAR_PEAK_VAL - DARK_BG_A;
    for dy in -1_isize..=1 {
        for dx in -1_isize..=1 {
            let col = usize::try_from(isize::try_from(XTRANS_STAR_POS.0).unwrap() + dx).unwrap();
            let row = usize::try_from(isize::try_from(XTRANS_STAR_POS.1).unwrap() + dy).unwrap();
            clean_cfa[row * HOTPX_W + col] = if dx == 0 && dy == 0 {
                STAR_PEAK_VAL
            } else if dx == 0 || dy == 0 {
                DARK_BG_A + STAR_CROSS_SPILL_FRAC * excess
            } else {
                DARK_BG_A + STAR_DIAG_SPILL_FRAC * excess
            };
        }
    }

    let mut hot_cfa = clean_cfa.clone();
    let g_site = find_xtrans_site(cfa, CfaColor::Green, XTRANS_G_SEARCH);
    let r_site = find_xtrans_site(cfa, CfaColor::Red, XTRANS_R_SEARCH);
    let b_site = find_xtrans_site(cfa, CfaColor::Blue, XTRANS_B_SEARCH);
    let r_pair_a = find_xtrans_site(cfa, CfaColor::Red, XTRANS_PAIR_SEARCH);
    let r_pair_b = find_xtrans_site(cfa, CfaColor::Red, (r_pair_a.0 + 1, r_pair_a.1));
    let hot_sites = [
        (g_site.0, g_site.1, SHADOW_HOT_A),
        (r_site.0, r_site.1, SHADOW_HOT_A),
        (b_site.0, b_site.1, SHADOW_HOT_A),
        (r_pair_a.0, r_pair_a.1, PAIRED_HOT_SHADOW),
        (r_pair_b.0, r_pair_b.1, PAIRED_HOT_SHADOW),
    ];
    for &(hx, hy, peak) in &hot_sites {
        hot_cfa[hy * HOTPX_W + hx] = peak;
    }

    let cfg = DemosaicXTransConfig::from_sensor_and_noise(
        u32::try_from(HOTPX_W).unwrap(),
        u32::try_from(HOTPX_H).unwrap(),
        cfa,
        nm.iso,
        Some(nm),
    );
    let cpu_clean = cpu_xtrans_demosaic_f32(&clean_cfa, &cfg).expect("clean X-Trans demosaic");
    let cpu_hot = cpu_xtrans_demosaic_f32(&hot_cfa, &cfg).expect("hot X-Trans demosaic");

    for (hx, hy, peak) in hot_sites {
        let px = cpu_hot[hy * HOTPX_W + hx];
        let max_ch = px[0].max(px[1]).max(px[2]);
        assert!((max_ch - DARK_BG_A).abs() <= MAX_HOT_RESIDUAL_FRAC * (peak - DARK_BG_A));
    }
    let star_idx = XTRANS_STAR_POS.1 * HOTPX_W + XTRANS_STAR_POS.0;
    assert!(cpu_hot[star_idx][1] >= MIN_XTRANS_STAR_RETENTION * cpu_clean[star_idx][1]);

    let recipe = FilmRecipe {
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        capture_sharpening: 0.0,
        iso: HOTPX_ISO_NOMINAL,
        ..FilmRecipe::default()
    };
    let gpu_hot = pipe
        .demosaic_xtrans_and_deconv_scene_linear_f32(
            &hot_cfa,
            (cfg.width, cfg.height),
            cfa,
            &recipe,
            Some(nm),
        )
        .expect("GPU X-Trans demosaic");
    let max_diff = cpu_hot
        .iter()
        .flatten()
        .zip(gpu_hot.iter().flatten())
        .map(|(lhs, rhs)| (lhs - rhs).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_diff < GPU_CPU_XTRANS_TOL,
        "X-Trans GPU vs CPU max_diff={max_diff}"
    );
}

#[test]
fn s75_3_hot_pixel_shadow_paired_star_guard_and_gpu_cpu_parity_bayer_and_xtrans() {
    let (device, _backend) = shared_compute_device()
        .expect("host Vulkan/Lavapipe ComputeDevice required for GPU==CPU parity test");
    let pipe = FilmicComputePipeline::new(device).expect("FilmicComputePipeline::new");
    verify_bayer_hot_pixel_cfa(BayerCfa::Rggb, &pipe);
    verify_bayer_hot_pixel_cfa(BayerCfa::Bggr, &pipe);
    verify_bayer_strip_tiled_high_iso_noise_ab_parity(&pipe);
    verify_bayer_gaussian_false_positive_rate();
    verify_xtrans_hot_pixel_and_gpu_parity(&pipe);
}
