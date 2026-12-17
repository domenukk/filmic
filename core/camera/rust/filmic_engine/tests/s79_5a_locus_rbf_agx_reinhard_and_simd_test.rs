//! Sub-Track `S79.5a` verification suite:
//! 1. Out-of-locus guard GPU (`stage3_lens_warp`) ↔ CPU parity & `linear_raw_dng`/`raw`/`exposure_match`.
//! 2. Exposure-invariant, neutral-preserving `SpectralRbfCalibration` (scalar & `wide::f32x8` SIMD).
//! 3. Clean-room ITU-R BT.2020 `AgX` inset/outset matrix & GPU ↔ CPU `<= 1 LSB` parity.
//! 4. Extended luminance-preserving `Reinhard` (`L_w = 4.0`) across `film_grade_image` & `video_grade`.
//! 5. Unified `smart_exposure` path (`16×16`, `17×16`, `256×256`, `257×257` + GPU parity).
//! 6. Live production CPU SIMD wiring of `agx_tonemap_simd` and `eval_exhaustion_zone_curve_simd`.
//! 7. Overflow/FTZ/non-finite parity across `guard_out_of_locus_rec2020`, `reinhard_tonemap`,
//!    `compress_out_of_gamut_rec2020`, and fused GPU Bayer RAW (`raw-develop`).

mod s79_5a_test_support;

use dng_io::{
    BayerCfa, ColorReferencePatch, DEFAULT_RBF_RIDGE_LAMBDA, SpectralRbfCalibration,
    guard_out_of_locus_rec2020, guard_out_of_locus_rec2020_in_place_simd,
};
use filmic_engine::{
    FilmRecipe,
    capture::{
        exposure_match::solve_preview_tone_match,
        finishing::{
            AspectFrame, CaptureFinishing, FramingSpec, OutputResolution, PreviewExposureMatch,
        },
        transform::TiffOrientation,
    },
    color_science::{
        apply_hd_zone_curve_rgb, compress_out_of_gamut_rec2020,
        compress_out_of_gamut_rec2020_in_place_simd,
    },
    constants::{
        LUMA_B, LUMA_G, LUMA_R, REC2020_LUMA_B, REC2020_LUMA_G, REC2020_LUMA_R, RGB_CHANNELS,
    },
    cpu_reference::{
        cpu_grade_rgb_floats, cpu_grade_rgb_reference,
        cpu_grade_scene_rec2020_plane_owned_with_noise_reference,
        cpu_grade_scene_rec2020_plane_with_noise_reference,
        rec2020_science::{
            agx_tonemap_rec2020_block_simd, agx_tonemap_rec2020_cpu, reinhard_tonemap_rec2020_cpu,
        },
    },
    gpu_compute_pipeline::{FilmicComputePipeline, SceneLinearBayerInput},
    native_video_bridge::{NativeVideoGradeParams, grade_rgb_frame_in_place_cpu},
    pipeline::{
        dng_opcode::DngNoiseModel,
        grading::shared_compute_device,
        negative::{
            decode_dng_mosaic, transform_camera_rgb_to_linear_rec2020_in_place_simd,
            try_decode_linear_raw_dng_with_recipe,
        },
        raw::{demosaic_raw_f32_with_recipe, demosaic_scene_linear_cfa_f32_for_recipe},
    },
    recipe::{LensCorrectionMode, TonemapMode},
    tone_curves::{
        AGX_INSET_MATRIX, AGX_REC2020_INSET_MATRIX, AGX_REC2020_OUTSET_MATRIX,
        REINHARD_EXTENDED_WHITE_POINT, REINHARD_INV_WHITE_POINT_SQ,
        agx_tonemap_with_inset_block_simd, agx_tonemap_with_inset_rgb,
        apply_hd_zone_curve_block_simd, reinhard_tonemap_rgb, reinhard_tonemap_rgb_for_space,
        reinhard_tonemap_scalar, reinhard_tonemap_with_luma_rgb,
    },
};
use s79_5a_test_support::{
    AGGRESSIVE_CAM_TO_REC2020, COLORCHECKER_CHROMATIC_18, COLORCHECKER_NEUTRAL_6, DNG_WHITE_U16,
    GPU_CPU_MAX_LSB, IDENTITY_MAT3, STAGE3_GAIN, STAGE3_LOCUS_TOL, TEST_SEED,
    assert_rbf_beats_optimal_3x3, assert_rec2020_gpu_cpu_parity, assert_rgb_slice_rel_close,
    assert_stage3_matrix_gpu_parity, assert_video_gpu_cpu_parity,
    build_synthetic_bayer_blue_led_dng, build_synthetic_linear_raw_dng, clean_tonemap_recipe,
    dispatch_gamut_compress_wgsl_probe, dispatch_reinhard_wgsl_probe, mat3_mul_f32, max_u8_diff,
    synth_rgb8_pattern, synthetic_nonlinear_sensor_target,
};

const STAGE3_W: u32 = 16;
const STAGE3_H: u32 = 8;
const LINEAR_RAW_SIDE: u32 = 8;
const BAYER_LED_SIDE: u32 = 16;
const RBF_EXPOSURE_SCALES: [f32; 7] = [0.0625, 0.25, 0.5, 1.0, 2.0, 8.0, 32.0];
const RBF_SCALE_REL_TOL: f32 = 1.0e-5;
const RBF_NEUTRAL_TOL: f32 = 1.0e-5;
const RBF_SIMD_TOL: f32 = 1.0e-6;
const MAT3_TOL: f32 = 1.0e-5;
const ROW_SUM_TOL: f32 = 1.0e-6;
const AGX_NEUTRAL_TOL: f32 = 1.0e-5;
const AGX_SIMD_TOL: f32 = 1.0e-5;
const ZONE_SIMD_TOL: f32 = 2.0e-5;
const REINHARD_TOL: f32 = 1.0e-5;
const GAMUT_TOL: f32 = 1.0e-5;
const TPDF_UNIFORM_MAX_SPREAD_LSB: u8 = 2;
const GRADE_SIDE: u32 = 16;
const ROW_SEAM_W: u32 = 19;
const ROW_SEAM_H: u32 = 4;
const SIMD_BLOCK_WIDTH: usize = 8;
const SMART_DIMS: [(u32, u32); 4] = [(16, 16), (17, 16), (256, 256), (257, 257)];
const SMART_BYTES: [u8; 2] = [12, 230];

#[test]
fn gpu_stage3_lens_warp_and_all_cpu_matrix_sites_enforce_out_of_locus_guard() {
    let src_cam: Vec<[f32; 3]> = (0..(STAGE3_W * STAGE3_H))
        .map(|i| match i % 4 {
            0 => [0.01_f32, 0.04, 1.40],
            1 => [0.42, 0.28, 0.21],
            2 => [1.10, 0.02, 1.05],
            _ => [0.50, 0.50, 0.50],
        })
        .collect();
    let mut cpu_unguarded = src_cam.clone();
    transform_camera_rgb_to_linear_rec2020_in_place_simd(
        &mut cpu_unguarded,
        &AGGRESSIVE_CAM_TO_REC2020,
        STAGE3_GAIN,
    );
    assert!(cpu_unguarded[0][0] < -0.50);
    let mut cpu_guarded = cpu_unguarded.clone();
    guard_out_of_locus_rec2020_in_place_simd(&mut cpu_guarded);
    assert_eq!(
        guard_out_of_locus_rec2020(cpu_unguarded[1]).map(f32::to_bits),
        cpu_unguarded[1].map(f32::to_bits)
    );
    assert!(cpu_guarded[0][0] > cpu_unguarded[0][0] * 0.45);
    assert_stage3_matrix_gpu_parity(
        &src_cam,
        (STAGE3_W, STAGE3_H),
        AGGRESSIVE_CAM_TO_REC2020,
        STAGE3_GAIN,
        &cpu_guarded,
        "stage3 guard",
    );
}

#[test]
fn linear_raw_pipeline_raw_and_exposure_match_guard_out_of_locus_leds() {
    let lr_samples = [200_u16, 400, 62_000].repeat((LINEAR_RAW_SIDE * LINEAR_RAW_SIDE) as usize);
    let lr_dng = build_synthetic_linear_raw_dng(LINEAR_RAW_SIDE, LINEAR_RAW_SIDE, &lr_samples);
    let clean_rec = FilmRecipe {
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        sharpening: 0.0,
        ..FilmRecipe::default()
    };
    let decoded = try_decode_linear_raw_dng_with_recipe(&lr_dng, &clean_rec)
        .expect("detect LinearRaw")
        .expect("decode LinearRaw");
    let inv_w = 1.0 / f32::from(DNG_WHITE_U16);
    let mut unguarded_lr = [[
        200.0 * inv_w * decoded.calibration.wb_gains[0],
        400.0 * inv_w * decoded.calibration.wb_gains[1],
        62_000.0 * inv_w * decoded.calibration.wb_gains[2],
    ]];
    transform_camera_rgb_to_linear_rec2020_in_place_simd(
        &mut unguarded_lr,
        &decoded.calibration.cam_to_rec2020_d65,
        decoded.calibration.baseline_exposure_gain,
    );
    assert!(unguarded_lr[0][0] < -0.35);
    let expected_guarded = guard_out_of_locus_rec2020(unguarded_lr[0]);
    for ch in 0..RGB_CHANNELS {
        assert!((decoded.plane_rec2020[0][ch] - expected_guarded[ch]).abs() <= STAGE3_LOCUS_TOL);
    }
    let vst_rec = FilmRecipe {
        denoise_luma: 0.45,
        denoise_chroma: 0.45,
        sharpening: 0.35,
        ..FilmRecipe::default()
    };
    let post_vst = decoded.into_plane_rec2020_for_recipe(&vst_rec);
    assert!(post_vst[0][0] > unguarded_lr[0][0] * 0.5 && post_vst[0][2] > post_vst[0][1]);

    let bayer_dng = build_synthetic_bayer_blue_led_dng(BAYER_LED_SIDE, BAYER_LED_SIDE);
    let (raw_plane, w_out, h_out) =
        demosaic_raw_f32_with_recipe(&bayer_dng, BAYER_LED_SIDE, BAYER_LED_SIDE, 0.0, 0.0, 0.0)
            .expect("demosaic_raw_f32_with_recipe");
    assert_eq!((w_out, h_out), (BAYER_LED_SIDE, BAYER_LED_SIDE));
    let led_px = raw_plane[(4 * BAYER_LED_SIDE + 4) as usize];
    assert!(
        led_px.iter().all(|v| v.is_finite() && *v >= 0.0)
            && led_px[2] > led_px[1]
            && led_px[2] > led_px[0]
    );

    let mosaic = decode_dng_mosaic(&bayer_dng).expect("decode Bayer mosaic");
    let finishing = CaptureFinishing {
        framing: FramingSpec {
            crop_factor: 1.0,
            aspect: AspectFrame::Native,
        },
        orientation: TiffOrientation::TopLeft,
        output: OutputResolution::Native,
        gps: None,
        preview_exposure_match: None,
    };
    let tone_match = solve_preview_tone_match(
        &mosaic,
        &FilmRecipe::default().for_raw_input(),
        None,
        finishing,
        PreviewExposureMatch {
            target_mean_luma_ire: 42.0,
            target_luma_std_ire: None,
            preview_recipe_offset_ev: 0.0,
        },
    )
    .expect("solve_preview_tone_match");
    assert!(tone_match.exposure_ev.is_finite() && tone_match.contrast_delta.is_finite());
}

#[test]
fn spectral_rbf_is_strictly_exposure_invariant_neutral_safe_and_simd_exact() {
    let all_cam: Vec<[f32; 3]> = COLORCHECKER_CHROMATIC_18
        .into_iter()
        .chain(COLORCHECKER_NEUTRAL_6.into_iter().map(|v| [v; 3]))
        .collect();
    let patches: Vec<ColorReferencePatch> = all_cam
        .iter()
        .copied()
        .map(|cam| ColorReferencePatch {
            camera_rgb: cam,
            target_rec2020: synthetic_nonlinear_sensor_target(cam),
        })
        .collect();
    let rbf = SpectralRbfCalibration::fit_with_base_matrix(
        IDENTITY_MAT3,
        &patches,
        DEFAULT_RBF_RIDGE_LAMBDA,
    )
    .expect("ColorChecker24 chromaticity RBF fit");
    assert_eq!(rbf.patch_count(), patches.len());
    assert_rbf_beats_optimal_3x3(&patches, &rbf);

    for rgb in [
        COLORCHECKER_CHROMATIC_18[1],
        COLORCHECKER_CHROMATIC_18[6],
        COLORCHECKER_CHROMATIC_18[12],
        COLORCHECKER_CHROMATIC_18[16],
        [0.33_f32, 0.21, 0.14],
    ] {
        let base_out = rbf.eval_rgb(rgb);
        let norm_x = (rgb[0] * rgb[0] + rgb[1] * rgb[1] + rgb[2] * rgb[2]).sqrt();
        for alpha in RBF_EXPOSURE_SCALES {
            let (f_ax, a_fx) = (
                rbf.eval_rgb(rgb.map(|v| v * alpha)),
                base_out.map(|v| v * alpha),
            );
            let bound = RBF_SCALE_REL_TOL * alpha * norm_x.max(1.0);
            for ch in 0..RGB_CHANNELS {
                assert!((f_ax[ch] - a_fx[ch]).abs() <= bound);
            }
        }
    }

    let rbf_no_gray = SpectralRbfCalibration::fit_with_base_matrix(
        IDENTITY_MAT3,
        &patches[..18],
        DEFAULT_RBF_RIDGE_LAMBDA,
    )
    .expect("chromatic-only RBF fit");
    for v in [0.02_f32, 0.18, 0.50, 1.0, 8.0] {
        assert!(
            rbf_no_gray
                .eval_rgb([v; 3])
                .iter()
                .all(|&c| (c - v).abs() <= RBF_NEUTRAL_TOL * v.max(1.0))
        );
    }
    assert_eq!(rbf.eval_rgb([0.0; 3]), [0.0; 3]);
    assert_eq!(rbf.eval_rgb([f32::NAN, 0.5, 0.5]), [0.0; 3]);
    assert_eq!(rbf.eval_rgb([f32::INFINITY, 0.5, 0.5]), [0.0; 3]);
    assert!(
        rbf.eval_rgb([1.0e-8; 3])
            .iter()
            .all(|v| v.is_finite() && v.abs() < 1.0e-6)
    );
    assert!(
        rbf.eval_rgb([-1.0, 0.500_01, 0.5])
            .iter()
            .all(|v| v.is_finite() && v.abs() < 10.0)
    );

    let mut simd_plane = all_cam;
    simd_plane.extend_from_slice(&[
        [0.0; 3],
        [1.0e-8; 3],
        [-1.0, 0.500_01, 0.5],
        [f32::NAN, 0.2, 0.3],
        [0.45, 0.25, 0.15],
    ]);
    let scalar_ref: Vec<[f32; 3]> = simd_plane
        .iter()
        .copied()
        .map(|p| rbf.eval_rgb(p))
        .collect();
    rbf.apply_in_place_simd(&mut simd_plane);
    for (got, exp) in simd_plane.iter().zip(scalar_ref.iter()) {
        for ch in 0..RGB_CHANNELS {
            assert!(got[ch].is_finite() && (got[ch] - exp[ch]).abs() <= RBF_SIMD_TOL);
        }
    }
}

#[test]
fn rec2020_agx_uses_true_bt2020_inset_outset_and_matches_gpu_within_1_lsb() {
    assert_ne!(AGX_REC2020_INSET_MATRIX, AGX_INSET_MATRIX);
    for row in &AGX_REC2020_INSET_MATRIX {
        assert!(
            (row.iter().sum::<f32>() - 1.0).abs() <= ROW_SUM_TOL && row.iter().all(|&v| v > 0.0)
        );
    }
    for row in &AGX_REC2020_OUTSET_MATRIX {
        assert!((row.iter().sum::<f32>() - 1.0).abs() <= ROW_SUM_TOL);
    }
    let prod = mat3_mul_f32(&AGX_REC2020_INSET_MATRIX, &AGX_REC2020_OUTSET_MATRIX);
    for (r, row) in prod.iter().enumerate() {
        for (c, &val) in row.iter().enumerate() {
            assert!((val - if r == c { 1.0 } else { 0.0 }).abs() <= MAT3_TOL);
        }
    }
    for v in [0.02_f32, 0.18, 0.5, 1.0, 4.0, 16.0] {
        let out = agx_tonemap_rec2020_cpu([v; 3], 0.85);
        assert!(out[0].max(out[1]).max(out[2]) - out[0].min(out[1]).min(out[2]) <= AGX_NEUTRAL_TOL);
    }
    let hi_r = agx_tonemap_rec2020_cpu([16.0, 0.0, 0.0], 0.85);
    let hi_g = agx_tonemap_rec2020_cpu([0.0, 16.0, 0.0], 0.85);
    let hi_b = agx_tonemap_rec2020_cpu([0.0, 0.0, 16.0], 0.85);
    assert!(hi_r[0] > hi_r[1] && hi_r[1] > hi_r[2] && hi_r[2] > 0.20);
    assert!(hi_g[1] > hi_g[0] && hi_g[0] > hi_g[2] && hi_g[2] > 0.15);
    assert!(hi_b[2] > hi_b[1] && hi_b[1] > hi_b[0] && hi_b[0] > 0.20);

    if let Some((dev, backend)) = shared_compute_device() {
        let pipe = FilmicComputePipeline::new(dev).expect("FilmicComputePipeline::new");
        let plane: Vec<[f32; 3]> = (0..(GRADE_SIDE * GRADE_SIDE))
            .map(|i| match i % 8 {
                0 => [16.0, 0.0, 0.0],
                1 => [0.0, 16.0, 0.0],
                2 => [0.0, 0.0, 16.0],
                3 => [-0.30, 0.08, 1.50],
                4 => [0.46, 0.28, 0.20],
                5 => [0.18, 0.18, 0.18],
                6 => [2.40, 0.70, 0.12],
                _ => [0.06, 0.35, 0.90],
            })
            .collect();
        let recipe = clean_tonemap_recipe(TonemapMode::AgX).for_raw_input();
        assert_rec2020_gpu_cpu_parity(
            &pipe,
            backend,
            &plane,
            (GRADE_SIDE, GRADE_SIDE),
            &recipe,
            "Rec.2020 AgX",
        );
    }
}

#[test]
fn extended_luminance_reinhard_preserves_hue_ratios_distinguishes_spaces_and_matches_gpu() {
    assert_eq!(reinhard_tonemap_scalar(0.0), 0.0);
    assert!(
        (reinhard_tonemap_scalar(1.0) - f32::midpoint(1.0, REINHARD_INV_WHITE_POINT_SQ)).abs()
            <= REINHARD_TOL
    );
    assert!((reinhard_tonemap_scalar(REINHARD_EXTENDED_WHITE_POINT) - 1.0).abs() <= REINHARD_TOL);
    assert!((reinhard_tonemap_scalar(16.0) - 1.0).abs() <= REINHARD_TOL);
    let mut prev = -1.0_f32;
    for step in 0..=160_u16 {
        let y = reinhard_tonemap_scalar(f32::from(step) * 0.025);
        assert!(y >= prev && (0.0..=1.0).contains(&y));
        prev = y;
    }

    for rgb in [[1.2_f32, 0.6, 0.2], [1.0, 0.2, 0.1], [0.2, 0.5, 1.0]] {
        let out = reinhard_tonemap_rgb(rgb);
        let legacy = rgb.map(|c| c / (1.0 + c));
        let (rg, gb) = (rgb[0] / rgb[1], rgb[1] / rgb[2]);
        assert!(
            (out[0] / out[1] - rg).abs() <= REINHARD_TOL
                && (out[1] / out[2] - gb).abs() <= REINHARD_TOL
        );
        assert!((legacy[0] / legacy[1] - rg).abs() / rg > 0.15);
    }

    let (pure_red, pure_blue) = ([1.2_f32, 0.0, 0.0], [0.0_f32, 0.0, 1.0]);
    let (r709, r2020) = (
        reinhard_tonemap_rgb_for_space(pure_red, false),
        reinhard_tonemap_rgb_for_space(pure_red, true),
    );
    let (b709, b2020) = (
        reinhard_tonemap_rgb_for_space(pure_blue, false),
        reinhard_tonemap_rgb_for_space(pure_blue, true),
    );
    assert!(REC2020_LUMA_R > LUMA_R && r2020[0] < r709[0] - 0.02);
    assert!(REC2020_LUMA_B < LUMA_B && b2020[2] > b709[2] + 0.005);
    assert_eq!(r2020, reinhard_tonemap_rec2020_cpu(pure_red));

    let Some((dev, backend)) = shared_compute_device() else {
        return;
    };
    let pipe = FilmicComputePipeline::new(dev).expect("FilmicComputePipeline::new");
    let rec2020_plane: Vec<[f32; 3]> = (0..(GRADE_SIDE * GRADE_SIDE))
        .map(|i| {
            let fx = f32::from(u16::try_from(i % GRADE_SIDE).expect("x")) / 15.0;
            let fy = f32::from(u16::try_from(i / GRADE_SIDE).expect("y")) / 15.0;
            [0.05 + 3.2 * fx, 0.08 + 1.8 * fy, 0.04 + 2.4 * (1.0 - fx)]
        })
        .collect();
    let raw_rec = clean_tonemap_recipe(TonemapMode::Reinhard).for_raw_input();
    assert_rec2020_gpu_cpu_parity(
        &pipe,
        backend,
        &rec2020_plane,
        (GRADE_SIDE, GRADE_SIDE),
        &raw_rec,
        "RAW Reinhard",
    );

    let rgb8 = synth_rgb8_pattern(GRADE_SIDE * GRADE_SIDE, (13, 29, 41), (20, 50, 90));
    let srgb_rec = raw_rec.for_rgb_input();
    let gpu_srgb = pipe
        .process_rgb(&rgb8, GRADE_SIDE, GRADE_SIDE, &srgb_rec, None)
        .expect("GPU RGB8 Reinhard");
    let cpu_srgb = cpu_grade_rgb_reference(&rgb8, GRADE_SIDE, GRADE_SIDE, &srgb_rec, None);
    assert!(max_u8_diff(&gpu_srgb, &cpu_srgb) <= GPU_CPU_MAX_LSB);

    let vid_base = synth_rgb8_pattern(ROW_SEAM_W * ROW_SEAM_H, (19, 37, 53), (30, 70, 110));
    for is_log in [false, true] {
        assert_video_gpu_cpu_parity(
            &pipe,
            backend,
            &vid_base,
            (ROW_SEAM_W, ROW_SEAM_H),
            is_log,
            &srgb_rec,
            "Reinhard video",
        );
    }
}

#[test]
fn smart_exposure_has_zero_256px_discontinuity_and_matches_gpu_across_sizes() {
    let recipe = FilmRecipe {
        smart_exposure: true,
        smart_awb: true,
        face_priority_weight: 1.0,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default()
    };
    let pipe_opt = shared_compute_device()
        .map(|(dev, _)| FilmicComputePipeline::new(dev).expect("FilmicComputePipeline::new"));
    for byte_val in SMART_BYTES {
        let mut first_px = [0_u8; RGB_CHANNELS];
        for (idx, &(w, h)) in SMART_DIMS.iter().enumerate() {
            let frame = vec![byte_val; (w * h) as usize * RGB_CHANNELS];
            let cpu_out = cpu_grade_rgb_reference(&frame, w, h, &recipe, None);
            if idx == 0 {
                first_px.copy_from_slice(&cpu_out[..RGB_CHANNELS]);
            } else {
                for ch in 0..RGB_CHANNELS {
                    assert!(cpu_out[ch].abs_diff(first_px[ch]) <= GPU_CPU_MAX_LSB);
                }
            }
            if idx < 2
                && let Some(ref pipe) = pipe_opt
            {
                let gpu_out = pipe.process_rgb(&frame, w, h, &recipe, None).expect("GPU");
                assert!(max_u8_diff(&gpu_out, &cpu_out) <= GPU_CPU_MAX_LSB);
            }
        }
    }
}

#[test]
fn agx_and_exhaustion_zone_simd_blocks_match_scalar_within_tolerance() {
    let agx_blk: [[f32; 3]; SIMD_BLOCK_WIDTH] = [
        [0.0, 0.0, 0.0],
        [0.02, 0.05, 0.12],
        [0.18, 0.18, 0.18],
        [0.52, 0.28, 0.16],
        [1.40, 0.45, 0.08],
        [-0.25, 0.06, 1.80],
        [6.0, 0.30, 0.10],
        [16.0, 16.0, 16.0],
    ];
    let srgb_simd = agx_tonemap_with_inset_block_simd(&agx_blk, 0.85);
    let r2020_simd = agx_tonemap_rec2020_block_simd(&agx_blk, 0.85);
    for (lane, &px) in agx_blk.iter().enumerate() {
        let s_ref = agx_tonemap_with_inset_rgb(px, 0.85);
        let r_ref = agx_tonemap_rec2020_cpu(px, 0.85);
        for ch in 0..RGB_CHANNELS {
            assert!((srgb_simd[lane][ch] - s_ref[ch]).abs() <= AGX_SIMD_TOL);
            assert!((r2020_simd[lane][ch] - r_ref[ch]).abs() <= AGX_SIMD_TOL);
        }
    }

    let zone_blk: [[f32; 3]; SIMD_BLOCK_WIDTH] = [
        [0.0, 0.04, 0.12],
        [0.20, 0.35, 0.48],
        [0.50, 0.62, 0.78],
        [0.85, 0.94, 1.0],
        [0.08, 0.50, 0.92],
        [0.33, 0.67, 0.88],
        [f32::NAN, f32::INFINITY, f32::NEG_INFINITY],
        [0.15, 0.45, 0.75],
    ];
    for &(gamma, toe, shoulder, mid) in &[
        (1.65_f32, 0.25_f32, 0.60_f32, 0.48_f32),
        (0.78, -0.20, -0.15, 0.54),
    ] {
        let hd_simd = apply_hd_zone_curve_block_simd(&zone_blk, gamma, toe, shoulder, mid);
        for (lane, &px) in zone_blk.iter().enumerate() {
            let hd_ref = apply_hd_zone_curve_rgb(px, gamma, toe, shoulder, mid);
            for ch in 0..RGB_CHANNELS {
                assert!(
                    hd_simd[lane][ch].is_finite()
                        && (hd_simd[lane][ch] - hd_ref[ch]).abs() <= ZONE_SIMD_TOL
                );
            }
        }
    }
}

#[test]
fn live_production_cpu_simd_paths_have_zero_tail_seam_and_match_gpu() {
    let seam_rec = FilmRecipe {
        hd_gamma: 1.65,
        hd_toe: 0.22,
        hd_shoulder: 0.55,
        curves_midpoint: 0.48,
        ..clean_tonemap_recipe(TonemapMode::AgX)
    }
    .for_raw_input();
    let uniform = [0.65_f32, 0.34, 0.19];
    let graded_floats = cpu_grade_rgb_floats(&vec![uniform; ROW_SEAM_W as usize], &seam_rec, None);
    let last_px = graded_floats[ROW_SEAM_W as usize - 1];
    for px in &graded_floats {
        for ch in 0..RGB_CHANNELS {
            assert!((px[ch] - last_px[ch]).abs() <= ZONE_SIMD_TOL);
        }
    }
    let grid = vec![uniform; (ROW_SEAM_W * ROW_SEAM_H) as usize];
    let cpu_grid = cpu_grade_scene_rec2020_plane_with_noise_reference(
        &grid, ROW_SEAM_W, ROW_SEAM_H, &seam_rec, None, None,
    );
    let tail_off = (ROW_SEAM_W - 1) as usize * RGB_CHANNELS;
    let tail_px = &cpu_grid[tail_off..tail_off + RGB_CHANNELS];
    for x in 0..(ROW_SEAM_W as usize) {
        for ch in 0..RGB_CHANNELS {
            assert!(
                cpu_grid[x * RGB_CHANNELS + ch].abs_diff(tail_px[ch])
                    <= TPDF_UNIFORM_MAX_SPREAD_LSB
            );
        }
    }

    let vid_rec = seam_rec.clone().for_rgb_input();
    let vid_params = NativeVideoGradeParams::from_recipe(&vid_rec);
    let vid_uniform = [176_u8, 128, 86].repeat((ROW_SEAM_W * ROW_SEAM_H) as usize);
    let mut vid_cpu = vid_uniform.clone();
    assert!(grade_rgb_frame_in_place_cpu(
        &mut vid_cpu,
        ROW_SEAM_W,
        ROW_SEAM_H,
        false,
        &vid_params,
        TEST_SEED,
        false,
    ));
    let vid_tail = &vid_cpu[tail_off..tail_off + RGB_CHANNELS];
    for x in 0..(ROW_SEAM_W as usize) {
        assert_eq!(&vid_cpu[x * RGB_CHANNELS..(x + 1) * RGB_CHANNELS], vid_tail);
    }
    if let Some((dev, backend)) = shared_compute_device() {
        let pipe = FilmicComputePipeline::new(dev).expect("FilmicComputePipeline::new");
        let dims = (ROW_SEAM_W, ROW_SEAM_H);
        assert_rec2020_gpu_cpu_parity(&pipe, backend, &grid, dims, &seam_rec, "RAW SIMD");
        assert_video_gpu_cpu_parity(&pipe, backend, &vid_uniform, dims, false, &vid_rec, "video");
    }
}

#[test]
fn guard_out_of_locus_gpu_stage3_matches_cpu_on_overflow_and_non_finite_edges() {
    const LOCUS_EDGE_COUNT: usize = SIMD_BLOCK_WIDTH + 2;
    let edges: [[f32; 3]; LOCUS_EDGE_COUNT] = [
        [-1.0e38, 1.0e-5, 1.0e-5],
        [1.0e38, -1.0e38, 1.0e38],
        [1.0e38, 1.0e38, -1.0e38],
        [f32::MAX, -f32::MAX, f32::MAX],
        [f32::NEG_INFINITY, 1.0, 1.0],
        [f32::INFINITY, 1.0, 1.0],
        [f32::NAN, 1.0, 1.0],
        [-0.80, -0.15, 2.0],
        [-1.0e38, 5.0, 5.0],
        [-3.4e38, 10.0, 10.0],
    ];
    let scalar_ref: Vec<[f32; 3]> = edges.into_iter().map(guard_out_of_locus_rec2020).collect();
    let mut simd_ref = edges.to_vec();
    guard_out_of_locus_rec2020_in_place_simd(&mut simd_ref);
    assert_rgb_slice_rel_close(&simd_ref, &scalar_ref, STAGE3_LOCUS_TOL, "locus SIMD");
    assert!(scalar_ref[0][0] > -1.0e-5 && scalar_ref[0][0] < 0.0);
    assert_eq!([scalar_ref[4], scalar_ref[5], scalar_ref[6]], [[0.0; 3]; 3]);
    assert!(
        scalar_ref[8][0] < 0.0 && scalar_ref[9][0] < 0.0,
        "extreme-negative + normal-scene edges must retain negative sign without FTZ collapse"
    );
    let w = u32::try_from(edges.len()).expect("w");
    assert_stage3_matrix_gpu_parity(
        &edges,
        (w, 1),
        IDENTITY_MAT3,
        1.0,
        &scalar_ref,
        "stage3 edge",
    );
}

#[test]
fn reinhard_gpu_matches_cpu_on_inf_nan_and_huge_finite_inputs() {
    const RGB_CASES: [[f32; 3]; 8] = [
        [f32::INFINITY, 0.5, 0.5],
        [f32::INFINITY; 3],
        [f32::INFINITY, f32::NAN, f32::NEG_INFINITY],
        [f32::NAN, 0.5, 0.5],
        [f32::NEG_INFINITY, 0.5, 0.5],
        [1.0e38, 1.0e37, 1.0e36],
        [1.0e20; 3],
        [REINHARD_EXTENDED_WHITE_POINT; 3],
    ];
    const SCALAR_CASES: [(f32, Option<f32>); 8] = [
        (f32::INFINITY, Some(1.0)),
        (1.0e20, Some(1.0)),
        (f32::NAN, Some(0.0)),
        (f32::NEG_INFINITY, Some(0.0)),
        (-2.0, Some(0.0)),
        (f32::MAX, Some(1.0)),
        (REINHARD_EXTENDED_WHITE_POINT, Some(1.0)),
        (0.18, None),
    ];
    for (inp, want_opt) in SCALAR_CASES {
        if let Some(want) = want_opt {
            assert_eq!(reinhard_tonemap_scalar(inp), want, "scalar({inp})");
        }
    }
    let (w709, w2020) = (
        [LUMA_R, LUMA_G, LUMA_B],
        [REC2020_LUMA_R, REC2020_LUMA_G, REC2020_LUMA_B],
    );
    for w in [w709, w2020] {
        for &(idx, exp) in &[
            (0, [1.0, 0.0, 0.0]),
            (1, [1.0; 3]),
            (2, [1.0, 0.0, 0.0]),
            (6, [1.0; 3]),
        ] {
            assert_eq!(reinhard_tonemap_with_luma_rgb(RGB_CASES[idx], w), exp);
        }
        assert_eq!(
            reinhard_tonemap_with_luma_rgb(RGB_CASES[3], w),
            reinhard_tonemap_with_luma_rgb([0.0, 0.5, 0.5], w)
        );
        let h = reinhard_tonemap_with_luma_rgb(RGB_CASES[5], w);
        assert!((h[0] - 1.0).abs() <= REINHARD_TOL && h[1] > 0.20 && h[2] > 0.02);
    }

    let Some((dev, backend)) = shared_compute_device() else {
        return;
    };
    let cases: [[f32; 4]; 8] = std::array::from_fn(|i| {
        [
            RGB_CASES[i][0],
            RGB_CASES[i][1],
            RGB_CASES[i][2],
            SCALAR_CASES[i].0,
        ]
    });
    let gpu_probe = dispatch_reinhard_wgsl_probe(&dev, &cases);
    let gpu_rgb: Vec<[f32; 3]> = gpu_probe.iter().map(|p| [p[0], p[1], p[2]]).collect();
    let cpu_rgb: Vec<[f32; 3]> = RGB_CASES
        .map(|p| reinhard_tonemap_with_luma_rgb(p, w2020))
        .to_vec();
    assert_rgb_slice_rel_close(
        &gpu_rgb,
        &cpu_rgb,
        REINHARD_TOL,
        &format!("{backend} WGSL reinhard"),
    );
    for (idx, (&got, (inp, _))) in gpu_probe.iter().zip(SCALAR_CASES).enumerate() {
        let want_sc = reinhard_tonemap_scalar(inp);
        assert!(
            got[3].is_finite() && (got[3] - want_sc).abs() <= REINHARD_TOL,
            "{backend} WGSL scalar[{idx}] got={} want={want_sc}",
            got[3]
        );
    }
    let pipe = FilmicComputePipeline::new(dev).expect("FilmicComputePipeline::new");
    let plane = [
        RGB_CASES[5],
        RGB_CASES[6],
        [f32::MAX; 3],
        RGB_CASES[7],
        [0.18; 3],
        RGB_CASES[1],
        RGB_CASES[4],
        [f32::NAN; 3],
    ]
    .repeat(2);
    let raw_rec = clean_tonemap_recipe(TonemapMode::Reinhard).for_raw_input();
    assert_rec2020_gpu_cpu_parity(
        &pipe,
        backend,
        &plane,
        (8, 2),
        &raw_rec,
        "Reinhard extremes",
    );
}

fn assert_mixed_inf_rgb_parity(got: &[[f32; 3]], want: &[[f32; 3]], backend: &str) {
    for (idx, (&g_px, &w_px)) in got.iter().zip(want).enumerate() {
        for ch in 0..RGB_CHANNELS {
            if w_px[ch].is_infinite() {
                assert!(
                    g_px[ch].is_infinite()
                        && g_px[ch].is_sign_positive() == w_px[ch].is_sign_positive(),
                    "{backend} inf[{idx}][{ch}] got={} want={}",
                    g_px[ch],
                    w_px[ch]
                );
            } else {
                let bound = GAMUT_TOL * (1.0 + w_px[ch].abs());
                assert!(
                    g_px[ch].is_finite() && (g_px[ch] - w_px[ch]).abs() <= bound,
                    "{backend} mixed[{idx}][{ch}] got={} want={}",
                    g_px[ch],
                    w_px[ch]
                );
            }
        }
    }
}

#[test]
fn compress_out_of_gamut_gpu_scalar_and_simd_match_on_extreme_and_non_finite_edges() {
    const IN_GAMUT: [f32; 3] = [0.42, 0.28, 0.21];
    // Block 0 exercises the vectorized all-finite `wide::f32x8` fast path; block 1 mixes non-finite.
    const CASES: [[f32; 3]; 16] = [
        [f32::MAX, -f32::MAX, 0.0],
        [0.5, -f32::MAX, 0.0],
        [1.0e-5, -1.0e38, 0.0],
        [f32::MAX, 1.0e37, 1.0e36],
        IN_GAMUT,
        [-1.0, -2.0, -3.0],
        [0.0; 3],
        [0.5, 0.0, 0.0],
        [f32::INFINITY; 3],
        [f32::INFINITY, 0.5, 0.5],
        [f32::NEG_INFINITY, 0.5, 0.5],
        [f32::NAN, 0.5, 0.5],
        [f32::INFINITY, f32::NAN, f32::NEG_INFINITY],
        [f32::NAN; 3],
        [f32::NEG_INFINITY; 3],
        [0.80, -0.40, 0.20],
    ];
    let scalar: Vec<[f32; 3]> = CASES
        .into_iter()
        .map(compress_out_of_gamut_rec2020)
        .collect();
    let mut simd = CASES.to_vec();
    compress_out_of_gamut_rec2020_in_place_simd(&mut simd);

    assert_eq!(scalar[4].map(f32::to_bits), IN_GAMUT.map(f32::to_bits));
    assert_eq!(simd[4].map(f32::to_bits), IN_GAMUT.map(f32::to_bits));
    assert!(scalar[0][0].is_finite() && scalar[0][1] > 1.0e36 && scalar[0][2] > 1.0e37);
    assert_rgb_slice_rel_close(
        &[scalar[1]],
        &[[0.5, 0.0, 0.046_249_986]],
        GAMUT_TOL,
        "half",
    );
    assert_rgb_slice_rel_close(
        &[scalar[2]],
        &[[1.0e-5, 0.0, 9.249_997e-7]],
        1.0e-8,
        "micro",
    );
    assert!(scalar[3][0].is_finite() && scalar[3][1] > 3.0e37 && scalar[3][2] > 3.0e37);
    assert_rgb_slice_rel_close(&[scalar[10]], &[[0.0, 0.5, 0.5]], GAMUT_TOL, "neg_inf");
    assert_rgb_slice_rel_close(
        &[scalar[11]],
        &[[0.046_249_986, 0.5, 0.5]],
        GAMUT_TOL,
        "nan",
    );
    assert!(
        scalar[8]
            .iter()
            .all(|v| v.is_infinite() && v.is_sign_positive())
    );
    assert!(scalar[9][0].is_infinite() && scalar[9][0].is_sign_positive());
    assert_eq!([scalar[9][1], scalar[9][2]], [0.0, 0.0]);
    assert_rgb_slice_rel_close(&simd[..8], &scalar[..8], GAMUT_TOL, "gamut finite SIMD");
    for (idx, (&sm, &sc)) in simd[8..].iter().zip(&scalar[8..]).enumerate() {
        assert_eq!(
            sm.map(f32::to_bits),
            sc.map(f32::to_bits),
            "non-finite[{idx}]"
        );
    }

    let Some((dev, backend)) = shared_compute_device() else {
        return;
    };
    let wgsl = dispatch_gamut_compress_wgsl_probe(&dev, &CASES);
    assert_eq!(wgsl[4].map(f32::to_bits), IN_GAMUT.map(f32::to_bits));
    assert_rgb_slice_rel_close(
        &wgsl[..8],
        &scalar[..8],
        GAMUT_TOL,
        &format!("{backend} finite"),
    );
    assert_mixed_inf_rgb_parity(&wgsl[8..], &scalar[8..], backend);
}

#[test]
fn compress_out_of_gamut_and_reinhard_e2e_gpu_matches_cpu_with_non_black_extremes() {
    let Some((dev, backend)) = shared_compute_device() else {
        return;
    };
    let pipe = FilmicComputePipeline::new(dev).expect("FilmicComputePipeline::new");
    let e2e_plane = [
        [f32::MAX, -f32::MAX, 0.0],
        [0.5, -f32::MAX, 0.0],
        [1.0e-5, -1.0e38, 0.0],
        [f32::MAX, 1.0e37, 1.0e36],
        [0.42, 0.28, 0.21],
        [0.5; 3],
        [1.0e20; 3],
        [0.18; 3],
    ]
    .repeat(2);
    let raw_rec = clean_tonemap_recipe(TonemapMode::Reinhard).for_raw_input();
    let (gpu_u8, cpu_u8) = assert_rec2020_gpu_cpu_parity(
        &pipe,
        backend,
        &e2e_plane,
        (8, 2),
        &raw_rec,
        "gamut+reinhard e2e extremes",
    );
    assert!(
        gpu_u8[0] > 200 && cpu_u8[0] > 200,
        "MAX/-MAX pixel must stay bright red"
    );
    assert!(
        gpu_u8[3] > 100 && cpu_u8[3] > 100,
        "0.5/-MAX pixel must stay bright red"
    );
    assert!(
        gpu_u8[9] > 200 && cpu_u8[9] > 200,
        "MAX/1e37/1e36 pixel must stay bright red"
    );
}

#[test]
fn fused_gpu_bayer_raw_deconv_and_vst_guard_narrowband_blue_led_parity() {
    const SIDE: u32 = 32;
    const LED_RGB: [f32; 3] = [0.01, 0.04, 1.85];
    const NEUTRAL_RGB: [f32; 3] = [0.42, 0.36, 0.28];
    const BAYER_PARITY_MAX_LSB: u8 = 2;

    let Some((dev, backend)) = shared_compute_device() else {
        return;
    };
    let pipe = FilmicComputePipeline::new(dev).expect("FilmicComputePipeline::new");
    let cfa_f32: Vec<f32> = (0..(SIDE * SIDE))
        .map(|i| {
            let (x, y) = (i % SIDE, i / SIDE);
            let src = if x < SIDE / 2 { LED_RGB } else { NEUTRAL_RGB };
            match (y & 1, x & 1) {
                (0, 0) => src[0],
                (1, 1) => src[2],
                _ => src[1],
            }
        })
        .collect();
    let input = SceneLinearBayerInput {
        cfa_f32: &cfa_f32,
        width: SIDE,
        height: SIDE,
        cfa: BayerCfa::Rggb,
        cam_to_rec2020: &AGGRESSIVE_CAM_TO_REC2020,
        baseline_exposure_gain: STAGE3_GAIN,
    };
    let configs = [
        ("passthrough_deconv_p2", 0.0_f32, 0.0_f32, 0.0_f32, None),
        (
            "active_vst_and_rl_deconv",
            0.4,
            0.5,
            0.6,
            Some(DngNoiseModel::from_iso(1_600)),
        ),
    ];
    for (label, dn_luma, dn_chroma, sharp, noise) in configs {
        let recipe = FilmRecipe {
            denoise_luma: dn_luma,
            denoise_chroma: dn_chroma,
            sharpening: sharp,
            lens_correction: LensCorrectionMode::Off,
            chromatic_aberration_amount: 0.0,
            ..clean_tonemap_recipe(TonemapMode::AgX)
        }
        .for_raw_input();
        let gpu_rgb8 = pipe
            .process_scene_linear_bayer_with_noise(&input, &recipe, None, noise)
            .expect("GPU fused Bayer");
        let mut cpu_cam = demosaic_scene_linear_cfa_f32_for_recipe(
            &cfa_f32,
            SIDE,
            SIDE,
            BayerCfa::Rggb,
            &recipe,
            noise,
        )
        .expect("CPU demosaic");
        transform_camera_rgb_to_linear_rec2020_in_place_simd(
            &mut cpu_cam,
            &AGGRESSIVE_CAM_TO_REC2020,
            STAGE3_GAIN,
        );
        let unguarded_r = cpu_cam[(8 * SIDE + 4) as usize][0];
        assert!(unguarded_r < -0.70, "{label} pre-guard R={unguarded_r}");
        guard_out_of_locus_rec2020_in_place_simd(&mut cpu_cam);
        assert!(cpu_cam[(8 * SIDE + 4) as usize][0] > unguarded_r * 0.45);
        let mut grade_rec = recipe.clone();
        if dn_luma > 0.0 || dn_chroma > 0.0 {
            (grade_rec.denoise_luma, grade_rec.denoise_chroma) = (0.0, 0.0);
        }
        let gained_noise = noise.map(|nm| nm.with_linear_gain(STAGE3_GAIN));
        let cpu_rgb8 = cpu_grade_scene_rec2020_plane_owned_with_noise_reference(
            cpu_cam,
            SIDE,
            SIDE,
            &grade_rec,
            None,
            gained_noise,
        );
        let diff = max_u8_diff(&gpu_rgb8, &cpu_rgb8);
        assert!(
            diff <= BAYER_PARITY_MAX_LSB,
            "{backend} {label} diff={diff}"
        );
    }
}
