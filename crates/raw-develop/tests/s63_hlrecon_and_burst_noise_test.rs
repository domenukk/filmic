//! `raw-develop` Track S63.1 tests: `AtomicI64` high-cell-count halo chroma reduction and
//! exact Poisson-Gaussian variance-weighted burst/HDR noise propagation + streaming parity.

use dng_io::{BayerCfa, CfaColor, DngNoiseModel};
use raw_develop::{
    BayerPrepareHlreconConfig, DemosaicRcdConfig, FrameRadiometricExposure, LinearBurstFrame,
    RawDevelopError, StreamingLinearBurstMerger, cpu_mhc_demosaic_bayer_u16_le,
    cpu_prepare_and_hlrecon_bayer, cpu_rcd_demosaic_bayer_f32, merge_linear_cfa_burst,
    plan_burst_exposure_schedule,
};

#[test]
fn prepare_hlrecon_atomic_i64_handles_over_65k_halo_samples_without_overflow() {
    // 640x512 = 327,680 pixels (160x128 = 20,480 4x4 mask cells). Clipped G cells spaced every
    // 4 cells surround >18,000 halo cells => >70,000 per-channel halo samples (> i16::MAX = 32,767
    // and stress-testing parallel AtomicI64 accumulation with zero wraparound).
    let (width, height) = (640_usize, 512_usize);
    let cfa = BayerCfa::Rggb;
    let wb = [2.2_f32, 1.0, 1.7];
    let mut samples = vec![0_u16; width * height];
    for y in 0..height {
        let cy = y / 4;
        for x in 0..width {
            let cx = x / 4;
            let is_clip_cell = (cy % 4 == 0) && (cx % 4 == 0);
            let color = cfa.color_at(u32::try_from(y).unwrap(), u32::try_from(x).unwrap());
            samples[y * width + x] = if is_clip_cell {
                65_535
            } else {
                // High unclipped neutral halo (0.85 post-WB across R, G, B -> > 0.25*tau and < 0.985*tau).
                let post_wb = 0.85_f32;
                let raw_norm = match color {
                    CfaColor::Red => post_wb / wb[0],
                    CfaColor::Green => post_wb / wb[1],
                    CfaColor::Blue => post_wb / wb[2],
                };
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "clamped [0.0, 65535.0] fits in u16"
                )]
                let code = (raw_norm * 65_535.0).round().clamp(0.0, 65_535.0) as u16;
                code
            };
        }
    }
    let cfg = BayerPrepareHlreconConfig {
        width,
        height,
        cfa,
        phase_black_levels: [0.0; 4],
        phase_white_levels: [65_535.0; 4],
        wb_gains_rgb: wb,
        kappa_rgb: [1.0; 3],
        opcode_list_2: &[],
        hot_pixel_filter: false,
        highlight_recon: true,
    };
    let out = cpu_prepare_and_hlrecon_bayer(&cfg, &samples);
    assert_eq!(out.len(), width * height);
    assert!(out.iter().all(|v| v.is_finite() && *v > 0.0 && *v <= 4.0));
    // Clipped Green photosite inside cell (8, 8) -> pixel (32, 33) must stay >= 1.0 (never wrap negative).
    assert!(out[32 * width + 33] >= 0.99);
    // Unclipped halo Red site at (36, 36) must stay exact 0.85 (no bogus negative/huge delta[ch]).
    assert!((out[36 * width + 36] - 0.85).abs() < 1.0e-3);
}

#[test]
fn burst_and_hdr_merge_compute_true_variance_weighted_noise_and_match_streaming_merger() {
    let (w, h) = (32_u32, 24_u32);
    let n_px = (w * h) as usize;
    let cfa = BayerCfa::Rggb;
    let base_noise =
        DngNoiseModel::from_rgb_profile([2.0e-4, 1.5e-4, 3.0e-4], [4.0e-6, 2.0e-6, 6.0e-6], 200);
    let base_exp = FrameRadiometricExposure {
        iso: 200.0,
        exposure_time_s: 1.0 / 60.0,
        f_number: 2.0,
        baseline_exposure_gain: 1.0,
    };

    // 1. Static 4-frame identical-exposure burst (w_i = 1 for all i): merged noise == base / 4.
    let static_cfa = vec![0.25_f32; n_px];
    let static_frames: Vec<LinearBurstFrame<'_>> = (0..4)
        .map(|_| LinearBurstFrame {
            cfa_f32: &static_cfa,
            wb_gains_rgb: [1.0; 3],
            noise_model: Some(base_noise),
            exposure: base_exp,
        })
        .collect();
    let merged_static = merge_linear_cfa_burst(&static_frames, w, h, cfa).expect("static merge");
    let nm_static = merged_static.merged_noise.expect("merged noise");
    for c in 0..3 {
        assert!((nm_static.noise_a_rgb[c] - base_noise.noise_a_rgb[c] * 0.25).abs() < 1.0e-7);
        assert!((nm_static.noise_b_rgb[c] - base_noise.noise_b_rgb[c] * 0.25).abs() < 1.0e-9);
    }

    // 2. Completely ghosted secondary frames (w_0 = 1, w_{1..3} ~ 0): merged noise stays ~ base (NOT base / 4!).
    let ghost_cfa = vec![0.95_f32; n_px];
    let ghost_frames = vec![
        LinearBurstFrame {
            cfa_f32: &static_cfa,
            wb_gains_rgb: [1.0; 3],
            noise_model: Some(base_noise),
            exposure: base_exp,
        },
        LinearBurstFrame {
            cfa_f32: &ghost_cfa,
            wb_gains_rgb: [1.0; 3],
            noise_model: Some(base_noise),
            exposure: base_exp,
        },
        LinearBurstFrame {
            cfa_f32: &ghost_cfa,
            wb_gains_rgb: [1.0; 3],
            noise_model: Some(base_noise),
            exposure: base_exp,
        },
        LinearBurstFrame {
            cfa_f32: &ghost_cfa,
            wb_gains_rgb: [1.0; 3],
            noise_model: Some(base_noise),
            exposure: base_exp,
        },
    ];
    let nm_ghost = merge_linear_cfa_burst(&ghost_frames, w, h, cfa)
        .expect("ghost merge")
        .merged_noise
        .expect("ghost noise");
    for c in 0..3 {
        assert!(
            (nm_ghost.noise_a_rgb[c] - base_noise.noise_a_rgb[c]).abs()
                < base_noise.noise_a_rgb[c] * 1.0e-3,
            "ghost-rejected frames must not artificially divide noise variance by N"
        );
    }

    verify_hdr_bracket_variance_and_streaming(w, h, cfa, base_noise, base_exp);
}

fn verify_hdr_bracket_variance_and_streaming(
    w: u32,
    h: u32,
    cfa: BayerCfa,
    base_noise: DngNoiseModel,
    base_exp: FrameRadiometricExposure,
) {
    let n_px = (w * h) as usize;
    // 3. 2-frame HDR bracket [-3 EV (g=8), 0 EV (g=1)] on dark shadow scene:
    // Read variance of -3 EV frame in ref space is g^2 * b = 64 * b, so inverse-variance fusion
    // gives b_merged = b / (1 + 1/64) = (64/65)*b ≈ 0.9846*b (never naive 0.5*b!).
    let short_exp = FrameRadiometricExposure {
        exposure_time_s: base_exp.exposure_time_s / 8.0,
        ..base_exp
    };
    let dark_ref = vec![0.001_f32; n_px];
    let dark_short = vec![0.001_f32 / 8.0; n_px];
    let hdr2 = vec![
        LinearBurstFrame {
            cfa_f32: &dark_short,
            wb_gains_rgb: [1.0; 3],
            noise_model: Some(base_noise),
            exposure: short_exp,
        },
        LinearBurstFrame {
            cfa_f32: &dark_ref,
            wb_gains_rgb: [1.0; 3],
            noise_model: Some(base_noise),
            exposure: base_exp,
        },
    ];
    let m_hdr2 = merge_linear_cfa_burst(&hdr2, w, h, cfa).expect("2-frame HDR");
    assert!(m_hdr2.is_hdr_bracket);
    let nm_hdr2 = m_hdr2.merged_noise.expect("2-frame HDR noise");
    assert!(
        nm_hdr2.noise_b_rgb[1] > base_noise.noise_b_rgb[1] * 0.90
            && nm_hdr2.noise_b_rgb[1] < base_noise.noise_b_rgb[1],
        "expected ~0.98*b_ref with g^2=64 weighting, got {} vs base {}",
        nm_hdr2.noise_b_rgb[1],
        base_noise.noise_b_rgb[1]
    );

    // 4. 3-frame HDR bracket [-2 EV (g=4), 0 EV (g=1), +2 EV (g=0.25)] + exact StreamingLinearBurstMerger parity.
    let under_exp = FrameRadiometricExposure {
        exposure_time_s: base_exp.exposure_time_s * 0.25,
        ..base_exp
    };
    let over_exp = FrameRadiometricExposure {
        exposure_time_s: base_exp.exposure_time_s * 4.0,
        ..base_exp
    };
    let scene_ref: Vec<f32> = (0..n_px)
        .map(|i| if i % 8 == 0 { 3.2 } else { 0.02 })
        .collect();
    let frame_under: Vec<f32> = scene_ref.iter().map(|&v| (v * 0.25).min(1.0)).collect();
    let frame_mid: Vec<f32> = scene_ref.iter().map(|&v| v.min(1.0)).collect();
    let frame_over: Vec<f32> = scene_ref.iter().map(|&v| (v * 4.0).min(1.0)).collect();
    let hdr3 = vec![
        LinearBurstFrame {
            cfa_f32: &frame_under,
            wb_gains_rgb: [1.0; 3],
            noise_model: Some(base_noise),
            exposure: under_exp,
        },
        LinearBurstFrame {
            cfa_f32: &frame_mid,
            wb_gains_rgb: [1.0; 3],
            noise_model: Some(base_noise),
            exposure: base_exp,
        },
        LinearBurstFrame {
            cfa_f32: &frame_over,
            wb_gains_rgb: [1.0; 3],
            noise_model: Some(base_noise),
            exposure: over_exp,
        },
    ];
    let batch = merge_linear_cfa_burst(&hdr3, w, h, cfa).expect("batch HDR3");
    let sched = plan_burst_exposure_schedule(&[under_exp, base_exp, over_exp]);
    let mut merger = StreamingLinearBurstMerger::new(
        w,
        h,
        cfa,
        sched,
        frame_mid.clone(),
        [1.0; 3],
        Some(base_noise),
    )
    .expect("init streamer");
    merger.push_frame(0, &hdr3[0]).expect("push -2 EV");
    merger.push_frame(2, &hdr3[2]).expect("push +2 EV");
    let fused_stream = merger.finish();
    assert_eq!(
        batch, fused_stream,
        "streaming merger must be bit-identical to batch merger"
    );
    assert!(
        (fused_stream.cfa_f32[0] - 3.2).abs() < 1.0e-3,
        "unclipped >1.0 HDR peak recovered"
    );
}

#[test]
fn typed_raw_develop_error_variants_reject_invalid_inputs() {
    let valid_frame = LinearBurstFrame {
        cfa_f32: &[0.25_f32; 16],
        wb_gains_rgb: [1.0; 3],
        noise_model: None,
        exposure: FrameRadiometricExposure::default(),
    };
    let short_frame = LinearBurstFrame {
        cfa_f32: &[0.25_f32; 4],
        wb_gains_rgb: [1.0; 3],
        noise_model: None,
        exposure: FrameRadiometricExposure::default(),
    };

    // InvalidDimensions: zero width or zero height across RCD, MHC, and burst merge.
    assert!(matches!(
        cpu_rcd_demosaic_bayer_f32(&[], &DemosaicRcdConfig::new(0, 4, BayerCfa::Rggb)),
        Err(RawDevelopError::InvalidDimensions(_))
    ));
    assert!(matches!(
        cpu_mhc_demosaic_bayer_u16_le(&[], 4, 0, BayerCfa::Rggb, 0.0, 0.0, 0.0),
        Err(RawDevelopError::InvalidDimensions(_))
    ));
    assert!(matches!(
        merge_linear_cfa_burst(std::slice::from_ref(&valid_frame), 0, 4, BayerCfa::Rggb),
        Err(RawDevelopError::InvalidDimensions(_))
    ));

    // BufferOverflow: 16-bit byte count (u32::MAX * u32::MAX * 2) overflows usize on 32- and 64-bit.
    assert!(matches!(
        cpu_mhc_demosaic_bayer_u16_le(&[], u32::MAX, u32::MAX, BayerCfa::Rggb, 0.0, 0.0, 0.0),
        Err(RawDevelopError::BufferOverflow(_))
    ));

    // BufferTooShort: input slice shorter than declared W*H (or W*H*2 for u16 LE).
    assert!(matches!(
        cpu_rcd_demosaic_bayer_f32(&[0.5_f32; 4], &DemosaicRcdConfig::new(4, 4, BayerCfa::Rggb)),
        Err(RawDevelopError::BufferTooShort {
            actual: 4,
            expected: 16
        })
    ));
    assert!(matches!(
        cpu_mhc_demosaic_bayer_u16_le(&[0_u8; 4], 4, 4, BayerCfa::Rggb, 0.0, 0.0, 0.0),
        Err(RawDevelopError::BufferTooShort {
            actual: 4,
            expected: 32
        })
    ));
    assert!(matches!(
        merge_linear_cfa_burst(std::slice::from_ref(&short_frame), 4, 4, BayerCfa::Rggb),
        Err(RawDevelopError::BufferTooShort {
            actual: 4,
            expected: 16
        })
    ));

    // BurstMerge: empty burst, empty schedule, and out-of-bounds streaming frame index.
    assert!(matches!(
        merge_linear_cfa_burst(&[], 4, 4, BayerCfa::Rggb),
        Err(RawDevelopError::BurstMerge(_))
    ));
    let empty_schedule = plan_burst_exposure_schedule(&[]);
    assert!(matches!(
        StreamingLinearBurstMerger::new(
            4,
            4,
            BayerCfa::Rggb,
            empty_schedule,
            vec![0.25_f32; 16],
            [1.0; 3],
            None,
        ),
        Err(RawDevelopError::BurstMerge(_))
    ));
    let exp = FrameRadiometricExposure::default();
    let sched = plan_burst_exposure_schedule(&[exp, exp]);
    let non_ref_index = usize::from(sched.reference_index == 0);
    let mut merger = StreamingLinearBurstMerger::new(
        4,
        4,
        BayerCfa::Rggb,
        sched,
        vec![0.25_f32; 16],
        [1.0; 3],
        None,
    )
    .expect("valid streamer init");
    assert!(matches!(
        merger.push_frame(99, &valid_frame),
        Err(RawDevelopError::BurstMerge(_))
    ));
    assert!(matches!(
        merger.push_frame(non_ref_index, &short_frame),
        Err(RawDevelopError::BufferTooShort {
            actual: 4,
            expected: 16
        })
    ));
}
