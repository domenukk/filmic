//! Track `S79.2` behavioral verification suite covering all 5 deliverables:
//! 1. `hlrecon_pyramid` 4-bypass closure (`GainMap`-aware thresholds, strip-tiled wide clusters,
//!    zero wasted round-trip on untiled wide Bayer, float/delta-black Bayer DNGs, X-Trans
//!    `< 42×42` local opposed + `1:1` loupe halo, Bayer `1:1` loupe `auto_ca` ROI reuse,
//!    `HlreconConfig`, `9`-octave pyramid, `wide::f32x8` SIMD).
//! 2. Empirical noise on Adobe DNGs without `0xC761`, X-Trans `MaskedAreas` MAD, persistent
//!    `.nprof` cache + ISO bracketing + `filmic noise-profile` CLI.
//! 3. Native `rawler 0.8.0` decoder bridge (Bayer, X-Trans, Monochrome, `LinearRaw`, real corpus,
//!    and corrupt `.CR3` diagnostics).
//! 4. DNG `TrimBounds` (`ID = 6`) & DNG 1.6 `WarpRectilinear2` (`ID = 14`) + optional skip rule.
//! 5. GPU `stage3_warp` multi-strip tiling (`strips >= 4`) across all 8 `TiffOrientation`s,
//!    profiled Bayer DNG GPU routing, and `profile_tables/eval.rs` SIMD↔scalar parity.

mod s79_2_test_support;

use std::{path::Path, process::Command};

use dng_io::{
    BayerCfa, CameraNoiseProfile, DngFixVignetteRadialOpcode, DngNoiseModel, DngStage3LensSpec,
    DngTrimBoundsOpcode, DngWarpFisheyeOpcode, DngWarpRectilinear2Opcode, DngWarpRectilinear2Plane,
    DngWarpRectilinearOpcode, XTransCfaPattern, apply_hue_sat_map_prophoto_slice,
    apply_profile_tables_camera_to_rec2020_slice, apply_profile_tables_rec2020_in_place,
    apply_warp_rectilinear_rgb_f32_simd, apply_warp_rectilinear2_rgb_f32_simd, decode_dng_mosaic,
    decode_dng_xtrans_mosaic, encode_dng_opcode_list_stream, lookup_camera_noise_profile_in_dir,
    lookup_camera_noise_profile_in_dir_with_diagnostics, nprof_filename,
    pack_dng_gain_maps_for_gpu, parse_dng_opcode_slice, save_camera_noise_profile_to_dir,
    solve_dng_color_calibration,
};
use filmic_engine::{
    api::render_dng_full_res_roi_crop_bmp,
    capture::{
        develop::{OutputGeometry, develop_raw_or_fallback, try_decode_xtrans_dng_as_linear_raw},
        error::CaptureErrorKind,
        image_ops::decode_upright_rgb_from_encoded_bytes,
        transform::{PixelRect, PixelSize, TiffOrientation, orient_region},
    },
    cli::run_from_args,
    constants::RGB_CHANNELS,
    gpu_compute_pipeline::Stage3WarpDispatchSpec,
    pipeline::{
        negative::{
            decode_and_normalize_mosaic, decode_dng_mosaic as engine_decode_dng_mosaic,
            decode_raw_image, transform_camera_rgb_to_linear_rec2020_in_place_simd,
        },
        raw::{BayerPrepareHlreconConfig, cpu_prepare_and_hlrecon_bayer},
    },
    presets::FilmStockId,
    recipe::{FilmRecipe, LensCorrectionMode},
};
use raw_develop::{
    HlreconConfig, HlreconMode, HlreconMosaicCfa, HlreconPyramidConfig, MAX_HLRECON_PYR_LEVELS,
    cpu_reconstruct_highlights_pyramid,
};
use s79_2_test_support::*;

#[test]
fn s79_2_d1_hlrecon_strip_planner_l0_budget_for_odd_dims() {
    let odd_cfg = HlreconPyramidConfig::bayer(4097, 2047, BayerCfa::Rggb, WIDE_WB);
    let budget_32m: u64 = 32 * 1024 * 1024;
    assert!(odd_cfg.cfa_binding_bytes().expect("odd cfa") <= budget_32m);
    assert!(odd_cfg.l0_binding_bytes().expect("odd l0") > budget_32m);
    let odd_strips = odd_cfg
        .plan_gpu_strips(budget_32m)
        .expect("4097x2047 must split cleanly under 32 MiB L0 budget");
    assert!(odd_strips.len() >= 2);
    for s in &odd_strips {
        let (sb_cfa, sb_l0) = s.binding_bytes(4097, odd_cfg.cfa, odd_cfg.hlrecon.mode);
        assert!(sb_cfa <= budget_32m && sb_l0 <= budget_32m);
    }
    let knife_cfg = HlreconPyramidConfig::bayer(4097, 12, BayerCfa::Rggb, WIDE_WB);
    let knife_budget: u64 = 196_680;
    assert!(knife_cfg.cfa_binding_bytes().expect("knife cfa") <= knife_budget);
    assert!(knife_cfg.l0_binding_bytes().expect("knife l0") > knife_budget);
    let knife_strips = knife_cfg
        .plan_gpu_strips(knife_budget)
        .expect("4097x12 must split when L0 exceeds CFA-fitting budget");
    assert!(knife_strips.len() >= 2);
    for s in &knife_strips {
        let (sb_cfa, sb_l0) = s.binding_bytes(4097, knife_cfg.cfa, knife_cfg.hlrecon.mode);
        assert!(sb_cfa <= knife_budget && sb_l0 <= knife_budget);
    }
    assert!(odd_cfg.plan_gpu_strips(1024).is_none());
}

#[test]
fn s79_2_d1_gainmap_and_strip_tiled_bayer_pyramid_gpu_parity() {
    let tall_u16 = build_sunset_bayer_u16(WIDE_W, TALL_STRIP_H, BayerCfa::Rggb);
    let gm_slice = [radial_gain_map(WIDE_W, TALL_STRIP_H)];
    let packed_gm = pack_dng_gain_maps_for_gpu(&gm_slice, WIDE_W, TALL_STRIP_H).expect("pack gm");
    let tall_pyr = HlreconPyramidConfig::bayer(WIDE_W, TALL_STRIP_H, BayerCfa::Rggb, WIDE_WB);
    let tall_strips = tall_pyr
        .plan_gpu_strips(TALL_STRIP_BINDING_BUDGET)
        .expect("tall 192x360 strip plan");
    assert!(tall_strips.len() >= 2);
    assert!(tall_strips.iter().any(|s| s.pad0 > 0));
    assert!(tall_strips.iter().all(|s| s.pad1 - s.pad0 < TALL_STRIP_H));
    for s in &tall_strips {
        let (sb_cfa, sb_l0) = s.binding_bytes(WIDE_W, tall_pyr.cfa, tall_pyr.hlrecon.mode);
        assert!(sb_cfa <= TALL_STRIP_BINDING_BUDGET && sb_l0 <= TALL_STRIP_BINDING_BUDGET);
    }

    let cfg_gm = BayerPrepareHlreconConfig {
        width: WIDE_W,
        height: TALL_STRIP_H,
        cfa: BayerCfa::Rggb,
        phase_black_levels: [RAW_BLACK_F32; 4],
        phase_white_levels: [RAW_WHITE_U16.into(); 4],
        wb_gains_rgb: WIDE_WB,
        kappa_rgb: [1.0; 3],
        opcode_list_2: &gm_slice,
        hot_pixel_filter: false,
        highlight_recon: true,
    };
    let cpu_gm = cpu_prepare_and_hlrecon_bayer(&cfg_gm, &tall_u16);
    let bayer = HlreconMosaicCfa::Bayer(BayerCfa::Rggb);
    let warm = sample_block_rgb(bayer, &cpu_gm, (WIDE_W, 60, TALL_STRIP_H / 2));
    let cool = sample_block_rgb(bayer, &cpu_gm, (WIDE_W, 132, TALL_STRIP_H / 2));
    assert!(
        warm[0] / warm[2] > 1.35 && cool[0] / cool[2] < 0.90,
        "GainMap-aware Bayer pyramid failed chroma recovery: warm={warm:?}, cool={cool:?}"
    );
    if let Some(pipe) = open_test_pipeline() {
        let gpu_untiled = pipe
            .prepare_and_hlrecon_bayer(&cfg_gm, &tall_u16)
            .expect("GPU untiled GainMap prepare");
        assert!(max_abs_diff_f32(&cpu_gm, &gpu_untiled) <= GPU_CPU_PARITY_TOL);
        let prepared = cpu_prepare_and_hlrecon_bayer(
            &BayerPrepareHlreconConfig {
                highlight_recon: false,
                ..cfg_gm
            },
            &tall_u16,
        );
        let gpu_pyr_tiled = pipe
            .reconstruct_highlights_pyramid_with_gain_map_and_limit(
                &tall_pyr,
                &prepared,
                Some(&packed_gm),
                TALL_STRIP_BINDING_BUDGET,
            )
            .expect("GPU strip-tiled GainMap pyramid");
        let cpu_pyr_tiled =
            reconstruct_pyramid_cpu_strips(&tall_pyr, &prepared, Some(&packed_gm), &tall_strips);
        assert!(max_abs_diff_f32(&cpu_pyr_tiled, &gpu_pyr_tiled) <= GPU_CPU_PARITY_TOL);
        let gpu_tiled = pipe
            .prepare_and_hlrecon_bayer_with_limit(&cfg_gm, &tall_u16, TALL_STRIP_BINDING_BUDGET)
            .expect("GPU strip-tiled GainMap prepare");
        let warm_t = sample_block_rgb(bayer, &gpu_tiled, (WIDE_W, 60, TALL_STRIP_H / 2));
        let cool_t = sample_block_rgb(bayer, &gpu_tiled, (WIDE_W, 132, TALL_STRIP_H / 2));
        assert!(warm_t[0] / warm_t[2] > 1.30 && cool_t[0] / cool_t[2] < 0.92);
    }
}

#[test]
fn s79_2_d1_hlrecon_config_knobs_and_nine_octave_budget() {
    let big_cfg = HlreconPyramidConfig::bayer(4096, 3072, BayerCfa::Rggb, WIDE_WB);
    assert_eq!(MAX_HLRECON_PYR_LEVELS, 9);
    assert_eq!(big_cfg.level_dimensions().len(), 9);

    let raw_u16 = build_wide_sunset_bayer_u16(BayerCfa::Rggb);
    let gm_slice = [radial_gain_map(WIDE_W, WIDE_H)];
    let packed = pack_dng_gain_maps_for_gpu(&gm_slice, WIDE_W, WIDE_H).expect("pack GainMap");
    let cfg_prep = BayerPrepareHlreconConfig {
        width: WIDE_W,
        height: WIDE_H,
        cfa: BayerCfa::Rggb,
        phase_black_levels: [RAW_BLACK_F32; 4],
        phase_white_levels: [RAW_WHITE_U16.into(); 4],
        wb_gains_rgb: WIDE_WB,
        kappa_rgb: [1.0; 3],
        opcode_list_2: &gm_slice,
        hot_pixel_filter: false,
        highlight_recon: false,
    };
    let prepared = cpu_prepare_and_hlrecon_bayer(&cfg_prep, &raw_u16);
    let pyr_off = HlreconPyramidConfig::bayer(WIDE_W, WIDE_H, BayerCfa::Rggb, WIDE_WB)
        .with_hlrecon(HlreconConfig {
            mode: HlreconMode::Off,
            ..HlreconConfig::DEFAULT
        });
    let pyr_opp = HlreconPyramidConfig::bayer(WIDE_W, WIDE_H, BayerCfa::Rggb, WIDE_WB)
        .with_hlrecon(HlreconConfig {
            mode: HlreconMode::OpposedOnly,
            ..HlreconConfig::DEFAULT
        });
    let pyr_soft = HlreconPyramidConfig::bayer(WIDE_W, WIDE_H, BayerCfa::Rggb, WIDE_WB)
        .with_hlrecon(HlreconConfig {
            mode: HlreconMode::ForcePyramid,
            white_level_scale: 0.95,
            desat_strength: 1.0,
            softness: 0.9,
        });
    let out_off = pyr_off.reconstruct_pyramid_cpu_with_gain_map(&prepared, Some(&packed), 0);
    assert!(
        prepared
            .iter()
            .zip(&out_off)
            .all(|(a, b)| a.to_bits() == b.to_bits()),
        "HlreconMode::Off must be 0-ULP identity"
    );
    let out_opp = pyr_opp.reconstruct_pyramid_cpu_with_gain_map(&prepared, Some(&packed), 0);
    let out_soft = pyr_soft.reconstruct_pyramid_cpu_with_gain_map(&prepared, Some(&packed), 0);
    assert!(
        max_abs_diff_f32(&out_opp, &out_soft) > 1.0e-3,
        "HlreconConfig knobs must affect reconstructed highlight trajectory"
    );
    if let Some(pipe) = open_test_pipeline() {
        let gpu_soft = pipe
            .reconstruct_highlights_pyramid_with_gain_map_and_limit(
                &pyr_soft,
                &prepared,
                Some(&packed),
                TEST_DEFAULT_BINDING_LIMIT,
            )
            .expect("GPU custom HlreconConfig");
        assert!(
            max_abs_diff_f32(&out_soft, &gpu_soft) <= GPU_CPU_PARITY_TOL,
            "Custom HlreconConfig GPU vs CPU mismatch"
        );
    }
}

#[test]
fn s79_2_d1_float32_bayer_dng_runs_hot_pixel_filter_and_hlrecon() {
    let hot_pos = (16, 16);
    let clip_center = (WIDE_W / 2, WIDE_H / 2);
    let dng = build_float32_bayer_dng_with_hotpx_and_wide_clip(hot_pos, clip_center);

    let mosaic = engine_decode_dng_mosaic(&dng).expect("decode float32 Bayer DNG");
    let sl = mosaic
        .scene_linear
        .as_ref()
        .expect("float32 DNG must build SceneLinearRawPayload");
    let hot_after = sl.cfa_f32[hot_pos.1 * WIDE_W + hot_pos.0];
    assert!(
        hot_after < 0.30,
        "isolated hot pixel on float32 Bayer DNG was bypassed: got {hot_after:.4} (raw 0.85*wb)"
    );
    let warm = sample_block_rgb(
        HlreconMosaicCfa::Bayer(BayerCfa::Rggb),
        &sl.cfa_f32,
        (WIDE_W, 60, clip_center.1),
    );
    assert!(
        warm[0] > 2.00 && warm[0] / warm[2] > 1.35,
        "float32 Bayer DNG bypassed highlight reconstruction: warm={warm:?}"
    );
}

#[test]
fn s79_2_d1_xtrans_small_clip_opposed_and_loupe_border_parity() {
    let small_xt_dng = build_xtrans_clipped_dng(96, 84, 9);
    let raw_xt = decode_dng_xtrans_mosaic(&small_xt_dng)
        .expect("decode small X-Trans")
        .expect("is X-Trans");
    let mut cfg_opp = HlreconPyramidConfig::xtrans(
        raw_xt.size.width as usize,
        raw_xt.size.height as usize,
        raw_xt.cfa,
        raw_xt.calibration.wb_gains,
    );
    cfg_opp.hlrecon.mode = HlreconMode::OpposedOnly;
    let opp_cpu = cpu_reconstruct_highlights_pyramid(&cfg_opp, &raw_xt.cfa_f32);
    assert!(
        max_abs_diff_f32(&raw_xt.cfa_f32, &opp_cpu) > 0.05,
        "X-Trans < 42x42 px clipped specular highlight must be reconstructed by OpposedOnly"
    );
    if let Some(pipe) = open_test_pipeline() {
        let gpu_local_opp = pipe
            .reconstruct_highlights_pyramid_f32(&cfg_opp, &raw_xt.cfa_f32)
            .expect("GPU X-Trans OpposedOnly");
        assert!(
            max_abs_diff_f32(&opp_cpu, &gpu_local_opp) <= GPU_CPU_PARITY_TOL,
            "X-Trans OpposedOnly GPU vs CPU mismatch"
        );
    }

    let wide_xt_dng = build_xtrans_clipped_dng(192, 168, 48);
    let recipe = FilmRecipe {
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        capture_sharpening: 0.0,
        chromatic_aberration_amount: 0.0,
        grain_amount: 0.0,
        lens_correction: LensCorrectionMode::Off,
        ..FilmRecipe::default()
    };
    let full = develop_raw_or_fallback(
        &wide_xt_dng,
        &recipe,
        Some(FilmStockId::Standard),
        OutputGeometry::Stored,
    )
    .expect("full-frame X-Trans develop");
    let roi = render_dng_full_res_roi_crop_bmp(
        wide_xt_dng,
        recipe,
        Some(FilmStockId::Standard),
        0.36,
        0.50,
        66,
        66,
    )
    .expect("1:1 loupe X-Trans ROI");
    let roi_rgb = decode_upright_rgb_from_encoded_bytes(&roi.bmp_bytes).expect("decode ROI BMP");
    let (fw, fh) = (full.graded.width as usize, full.graded.height as usize);
    let (rw, rh) = (roi.width as usize, roi.height as usize);
    let (x0, y0) = roi_origin_from_norm((fw, fh), (rw, rh), (0.36, 0.50));
    let mut max_lsb = 0_u8;
    for ry in 4..rh - 4 {
        for rx in 4..rw - 4 {
            let fi = ((y0 + ry) * fw + (x0 + rx)) * RGB_CHANNELS;
            let ri = (ry * rw + rx) * RGB_CHANNELS;
            for c in 0..RGB_CHANNELS {
                max_lsb = max_lsb.max(full.graded.pixels[fi + c].abs_diff(roi_rgb.pixels[ri + c]));
            }
        }
    }
    assert!(
        max_lsb <= 2,
        "X-Trans 1:1 loupe wide highlight border diverged from full-frame by {max_lsb} LSB"
    );
}

#[test]
fn s79_2_d1_bayer_loupe_subcrop_reuses_full_frame_auto_ca() {
    let ca_dng = build_bayer_ca_dng(256, 192);
    let ca_on = FilmRecipe {
        chromatic_aberration_amount: 0.20,
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        capture_sharpening: 0.0,
        grain_amount: 0.0,
        lens_correction: LensCorrectionMode::Auto,
        ..FilmRecipe::default()
    };
    let ca_off = FilmRecipe {
        chromatic_aberration_amount: 0.0,
        lens_correction: LensCorrectionMode::Off,
        ..ca_on.clone()
    };
    let roi_on = render_dng_full_res_roi_crop_bmp(
        ca_dng.clone(),
        ca_on.clone(),
        Some(FilmStockId::Standard),
        0.82,
        0.78,
        64,
        64,
    )
    .expect("Bayer loupe CA on");
    let roi_off = render_dng_full_res_roi_crop_bmp(
        ca_dng.clone(),
        ca_off,
        Some(FilmStockId::Standard),
        0.82,
        0.78,
        64,
        64,
    )
    .expect("Bayer loupe CA off");
    let full_ca = develop_raw_or_fallback(
        &ca_dng,
        &ca_on,
        Some(FilmStockId::Standard),
        OutputGeometry::Stored,
    )
    .expect("Bayer full CA");
    let rgb_on = decode_upright_rgb_from_encoded_bytes(&roi_on.bmp_bytes).expect("BMP on");
    let rgb_off = decode_upright_rgb_from_encoded_bytes(&roi_off.bmp_bytes).expect("BMP off");
    let diff_on_off: u64 = rgb_on
        .pixels
        .iter()
        .zip(&rgb_off.pixels)
        .map(|(&a, &b)| u64::from(a.abs_diff(b)))
        .sum();
    assert!(
        diff_on_off > 500,
        "Bayer 1:1 loupe sub-crop skipped auto_ca (diff vs ca=0 was only {diff_on_off})"
    );
    let (bfw, bfh) = (
        full_ca.graded.width as usize,
        full_ca.graded.height as usize,
    );
    let (brw, brh) = (roi_on.width as usize, roi_on.height as usize);
    let (bx0, by0) = roi_origin_from_norm((bfw, bfh), (brw, brh), (0.82, 0.78));
    let mut interior_diff_sum = 0_u64;
    let mut interior_cnt = 0_u64;
    for ry in 6..brh - 6 {
        for rx in 6..brw - 6 {
            let fi = ((by0 + ry) * bfw + (bx0 + rx)) * RGB_CHANNELS;
            let ri = (ry * brw + rx) * RGB_CHANNELS;
            for c in 0..RGB_CHANNELS {
                interior_diff_sum +=
                    u64::from(full_ca.graded.pixels[fi + c].abs_diff(rgb_on.pixels[ri + c]));
                interior_cnt += 1;
            }
        }
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "small interior test pixel sum fits in f64"
    )]
    let mean_lsb = (interior_diff_sum as f64) / (interior_cnt.max(1) as f64);
    assert!(
        mean_lsb <= 2.0,
        "Bayer 1:1 loupe auto_ca ROI diverged from full-frame: mean={mean_lsb:.3} LSB"
    );
}

#[test]
fn s79_2_d2_adobe_dng_empirical_and_xtrans_masked_areas() {
    let nominal = DngNoiseModel::from_iso(200);
    let high_a = nominal.noise_a * 3.5;
    let high_b = nominal.noise_b * 4.0;

    let bayer_dng = build_noisy_dng_with_masked_areas(
        "FilmicNoiseLab",
        "BayerObCam",
        200,
        false,
        (high_a, high_b),
        79_001,
    );
    let dec_bayer = decode_dng_mosaic(&bayer_dng).expect("dng-io Bayer MaskedAreas");
    let ob_var = dec_bayer
        .masked_read_var_rgb
        .expect("Bayer DNG MaskedAreas must measure read variance");
    assert!(
        (ob_var[1] - high_b).abs() / high_b < 0.35,
        "Bayer MaskedAreas MAD variance {:.3e} vs truth {:.3e}",
        ob_var[1],
        high_b
    );
    let mosaic = engine_decode_dng_mosaic(&bayer_dng).expect("engine decode Bayer DNG");
    let nm = mosaic.dng_noise.expect("empirical Bayer noise resolved");
    assert!(
        nm.noise_a > nominal.noise_a * 2.0 && nm.noise_b > nominal.noise_b * 2.0,
        "Adobe DNG without 0xC761 fell back to generic from_iso: got ({:.3e}, {:.3e})",
        nm.noise_a,
        nm.noise_b,
    );

    let xt_dng = build_noisy_dng_with_masked_areas(
        "FilmicNoiseLab",
        "XTransObCam",
        200,
        true,
        (high_a, high_b),
        79_002,
    );
    let dec_xt = decode_dng_xtrans_mosaic(&xt_dng)
        .expect("dng-io X-Trans")
        .expect("is X-Trans");
    let xt_ob = dec_xt
        .masked_read_var_rgb
        .expect("X-Trans DNG MaskedAreas must measure read variance");
    assert!(
        (xt_ob[1] - high_b).abs() / high_b < 0.35,
        "X-Trans MaskedAreas MAD variance {:.3e} vs truth {:.3e}",
        xt_ob[1],
        high_b
    );
    let lr_xt = try_decode_xtrans_dng_as_linear_raw(&xt_dng, &FilmRecipe::default())
        .expect("is X-Trans")
        .expect("decode X-Trans");
    let xt_nm = lr_xt.dng_noise.expect("X-Trans empirical noise");
    assert!(
        xt_nm.noise_b > nominal.noise_b * 2.0,
        "X-Trans DNG fell back to generic from_iso: got {:.3e} vs nominal {:.3e}",
        xt_nm.noise_b,
        nominal.noise_b
    );
}

#[test]
fn s79_2_d2_persistent_nprof_cache_and_cli() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let p400 = CameraNoiseProfile::new(
        "FilmicNprof",
        "CacheCam",
        400,
        [2.0e-5, 1.5e-5, 2.2e-5],
        [4.0e-8, 3.0e-8, 4.5e-8],
        true,
    )
    .expect("p400");
    let p1600 = CameraNoiseProfile::new(
        "FilmicNprof",
        "CacheCam",
        1600,
        [8.0e-5, 6.0e-5, 8.8e-5],
        [1.6e-7, 1.2e-7, 1.8e-7],
        true,
    )
    .expect("p1600");
    let parsed_rt = CameraNoiseProfile::parse_nprof(&p400.format_nprof()).expect("parse .nprof");
    assert_eq!(parsed_rt.iso, 400);
    assert!(CameraNoiseProfile::parse_nprof("garbage\n").is_err());

    let saved400 = save_camera_noise_profile_to_dir(&p400, tmp.path()).expect("save 400");
    assert!(saved400.exists());
    let _saved1600 = save_camera_noise_profile_to_dir(&p1600, tmp.path()).expect("save 1600");
    let interp800 = lookup_camera_noise_profile_in_dir(tmp.path(), "FilmicNprof", "CacheCam", 800)
        .expect("interpolated ISO 800");
    assert!(
        (interp800.noise_a_rgb[1] - 3.0e-5).abs() < 1.0e-6
            && (interp800.noise_b_rgb[1] - 6.0e-8).abs() < 2.0e-9,
        "expected geometric mean at ISO 800: got {interp800:?}"
    );

    let nominal = DngNoiseModel::from_iso(800);
    let bayer_dng = build_noisy_dng_with_masked_areas(
        "FilmicNoiseLab",
        "BayerObCam",
        800,
        false,
        (nominal.noise_a * 4.0, nominal.noise_b * 4.0),
        79_003,
    );
    let raw_path = tmp.path().join("sample_bayer.dng");
    std::fs::write(&raw_path, &bayer_dng).expect("write temp DNG");
    let cli_cache = tmp.path().join("cli_cache");
    run_from_args([
        "filmic",
        "--json",
        "noise-profile",
        raw_path.to_str().expect("path"),
        "--cache-dir",
        cli_cache.to_str().expect("cache"),
    ])
    .expect("filmic noise-profile CLI");
    let cli_loaded =
        lookup_camera_noise_profile_in_dir(&cli_cache, "FilmicNoiseLab", "BayerObCam", 800)
            .expect("CLI must persist .nprof into cache-dir");
    assert!(cli_loaded.optical_black_anchored);
}

#[test]
fn s79_2_d2_nprof_env_autoload_subprocess() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let nominal = DngNoiseModel::from_iso(800);
    let bayer_dng = build_noisy_dng_with_masked_areas(
        "FilmicNoiseLab",
        "BayerObCam",
        800,
        false,
        (nominal.noise_a * 4.0, nominal.noise_b * 4.0),
        79_003,
    );
    let raw_path = tmp.path().join("sample_bayer.dng");
    std::fs::write(&raw_path, &bayer_dng).expect("write temp DNG");
    let env_cache = tmp.path().join("env_autoload_cache");
    let cli_bin = env!("CARGO_BIN_EXE_filmic");
    let np_out = Command::new(cli_bin)
        .env("FILMIC_NPROF_DIR", &env_cache)
        .args(["--json", "noise-profile", raw_path.to_str().expect("path")])
        .output()
        .expect("spawn filmic noise-profile");
    assert!(
        np_out.status.success(),
        "FILMIC_NPROF_DIR noise-profile failed: {}",
        String::from_utf8_lossy(&np_out.stderr)
    );
    assert!(
        lookup_camera_noise_profile_in_dir(&env_cache, "FilmicNoiseLab", "BayerObCam", 800)
            .is_some(),
        "child process must write .nprof into FILMIC_NPROF_DIR"
    );

    let low_dir = tmp.path().join("low_sentinel");
    let high_dir = tmp.path().join("high_sentinel");
    let low_prof = CameraNoiseProfile::new(
        "FilmicNoiseLab",
        "BayerObCam",
        800,
        [1.0e-8; 3],
        [1.0e-10; 3],
        true,
    )
    .expect("low sentinel");
    let high_prof = CameraNoiseProfile::new(
        "FilmicNoiseLab",
        "BayerObCam",
        800,
        [3.5e-2; 3],
        [1.5e-2; 3],
        true,
    )
    .expect("high sentinel");
    let _p1 = save_camera_noise_profile_to_dir(&low_prof, &low_dir).expect("save low");
    let _p2 = save_camera_noise_profile_to_dir(&high_prof, &high_dir).expect("save high");
    let low_png = tmp.path().join("low.png");
    let high_png = tmp.path().join("high.png");
    run_filmic_develop_child(cli_bin, &raw_path, &low_png, &low_dir);
    run_filmic_develop_child(cli_bin, &raw_path, &high_png, &high_dir);
    let low_dec = decode_upright_rgb_from_encoded_bytes(&std::fs::read(&low_png).expect("low"))
        .expect("decode low png");
    let high_dec = decode_upright_rgb_from_encoded_bytes(&std::fs::read(&high_png).expect("high"))
        .expect("decode high png");
    assert_eq!(
        (low_dec.width, low_dec.height),
        (high_dec.width, high_dec.height)
    );
    let low_e = mean_adjacent_diff_u8(
        &low_dec.pixels,
        low_dec.width as usize,
        low_dec.height as usize,
    );
    let high_e = mean_adjacent_diff_u8(
        &high_dec.pixels,
        high_dec.width as usize,
        high_dec.height as usize,
    );
    assert!(
        high_e < low_e * 0.92,
        "FILMIC_NPROF_DIR high-noise profile must drive stronger denoising: high={high_e:.3}, low={low_e:.3}"
    );
}

#[test]
fn s79_2_d2_nprof_corrupt_mid_bracket_and_edge_cases() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let prof_lo = CameraNoiseProfile::new(
        "FilmicNprof",
        "BracketCam",
        100,
        [1.0e-5, 0.8e-5, 1.2e-5],
        [2.0e-8, 1.5e-8, 2.5e-8],
        true,
    )
    .expect("prof_lo");
    let prof_hi = CameraNoiseProfile::new(
        "FilmicNprof",
        "BracketCam",
        1600,
        [1.6e-4, 1.28e-4, 1.92e-4],
        [3.2e-7, 2.4e-7, 4.0e-7],
        true,
    )
    .expect("prof_hi");
    let _s1 = save_camera_noise_profile_to_dir(&prof_lo, tmp.path()).expect("save 100");
    let _s2 = save_camera_noise_profile_to_dir(&prof_hi, tmp.path()).expect("save 1600");
    let corrupt_name = nprof_filename("FilmicNprof", "BracketCam", 400).expect("iso400 name");
    std::fs::write(tmp.path().join(&corrupt_name), "corrupt_truncated_body\n")
        .expect("write corrupt iso400");
    let outcome = lookup_camera_noise_profile_in_dir_with_diagnostics(
        tmp.path(),
        "FilmicNprof",
        "BracketCam",
        800,
    );
    assert_eq!(outcome.skipped_corrupt.len(), 1);
    let interp = outcome
        .profile
        .expect("corrupt iso400 must be skipped so valid 100..1600 bracket succeeds");
    assert_eq!(interp.iso, 800);
    assert!(
        interp.noise_a_rgb[1] > prof_lo.noise_a_rgb[1]
            && interp.noise_a_rgb[1] < prof_hi.noise_a_rgb[1]
    );

    assert!(CameraNoiseProfile::new("A", "B", 0, [1e-5; 3], [1e-7; 3], true).is_err());
    assert!(nprof_filename("A", "B", 0).is_none());
    assert!(
        lookup_camera_noise_profile_in_dir(tmp.path(), "FilmicNprof", "BracketCam", 0).is_none()
    );
    let single_dir = tmp.path().join("single_only");
    let _s3 = save_camera_noise_profile_to_dir(&prof_lo, &single_dir).expect("save single");
    assert!(
        lookup_camera_noise_profile_in_dir(&single_dir, "FilmicNprof", "BracketCam", 800).is_none()
    );
    assert!(
        CameraNoiseProfile::parse_nprof(
            "filmic_nprof_v1\nmaker=A\nmodel=B\niso=400\nnoise_a_rgb=NaN,1e-5,1e-5\nnoise_b_rgb=1e-7,1e-7,1e-7\noptical_black_anchored=true\n"
        )
        .is_err()
    );
    let safe_name = nprof_filename("../etc", "../../passwd", 400).expect("sanitized name");
    assert!(!safe_name.contains('/') && !safe_name.contains('\\') && !safe_name.contains(".."));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn s79_2_d3_rawler_bridge_bayer_xtrans_mono_and_linear() {
    use filmic_engine::pipeline::negative::rawler_decode::{
        RawlerPhotometricKind, convert_rawler_image,
    };
    use rawler::{
        CFA as RawlerCfa,
        cfa::PlaneColor,
        rawimage::{BlackLevel, CFAConfig, RawPhotometricInterpretation, WhiteLevel},
    };

    let b_dec = convert_rawler_image(make_synth_rawler_image(
        (16, 12, 1),
        RawPhotometricInterpretation::Cfa(CFAConfig::new(
            &RawlerCfa::new("RGGB"),
            &PlaneColor::default(),
        )),
        BlackLevel::new(&[512_u16, 514, 513, 515], 2, 2, 1),
        WhiteLevel::new(vec![16_383, 16_380, 16_381, 16_382]),
    ))
    .expect("convert Bayer");
    assert_eq!(b_dec.photometric, RawlerPhotometricKind::Cfa);
    assert_eq!(b_dec.image.crops, [2, 2, 2, 2]);
    assert_eq!(b_dec.phase_blacks_f32, [512.0, 514.0, 513.0, 515.0]);
    assert!(b_dec.dual_illuminant_matrices.is_some());

    let xt_dec = convert_rawler_image(make_synth_rawler_image(
        (24, 24, 1),
        RawPhotometricInterpretation::Cfa(CFAConfig::new(
            &RawlerCfa::new("GBGGRGRGRBGBGBGGRGGRGGBGBGBRGRGRGGBG"),
            &PlaneColor::default(),
        )),
        BlackLevel::new(&[1024_u16], 1, 1, 1),
        WhiteLevel::new(vec![16_383]),
    ))
    .expect("convert X-Trans");
    assert_eq!((xt_dec.image.cfa.width, xt_dec.image.cfa.height), (6, 6));

    let mono_dec = convert_rawler_image(make_synth_rawler_image(
        (12, 10, 1),
        RawPhotometricInterpretation::BlackIsZero,
        BlackLevel::new(&[64_u16], 1, 1, 1),
        WhiteLevel::new(vec![16_383]),
    ))
    .expect("convert Mono");
    assert_eq!(mono_dec.photometric, RawlerPhotometricKind::Monochrome);

    let lr_dec = convert_rawler_image(make_synth_rawler_image(
        (12, 10, 3),
        RawPhotometricInterpretation::LinearRaw,
        BlackLevel::new(&[128_u16, 128, 128], 1, 1, 3),
        WhiteLevel::new(vec![16_383, 16_383, 16_383]),
    ))
    .expect("convert LinearRaw");
    assert_eq!(lr_dec.photometric, RawlerPhotometricKind::LinearRaw);
    assert_eq!(lr_dec.image.cpp, 3);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn s79_2_d3_rawler_corrupt_cr3_and_real_vendor_raw_corpus() {
    use filmic_engine::pipeline::negative::rawler_decode::decode_with_rawler;

    let mut fake_cr3 = vec![0_u8; 88];
    fake_cr3[0..4].copy_from_slice(&24_u32.to_be_bytes());
    fake_cr3[4..12].copy_from_slice(b"ftypcrx ");
    let cr3_err = decode_raw_image(&fake_cr3).expect_err("truncated CR3 must fail cleanly");
    assert_eq!(cr3_err.kind, CaptureErrorKind::UnsupportedFormat);
    assert!(cr3_err.detail.contains("CR3") && cr3_err.detail.contains("ftypcrx "));

    let corpus_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../captures/raw_corpus");
    if corpus_dir.is_dir() {
        for name in [
            "canon_eos_6d.cr2",
            "olympus_em10.orf",
            "sony_a7s.arw",
            "playraw_birthday_lowlight.nef",
            "playraw_sunset_portrait_rw2.rw2",
        ] {
            let p = corpus_dir.join(name);
            if p.is_file() {
                let bytes = std::fs::read(&p).expect("read corpus RAW");
                let r_dec = decode_with_rawler(&bytes).expect("rawler decode real vendor RAW");
                assert!(r_dec.image.width > 100 && r_dec.image.height > 100);
                let mos = decode_and_normalize_mosaic(&bytes).expect("full mosaic decode");
                assert!(mos.scene_linear.is_some());
            }
        }
    }
}

#[test]
fn s79_2_d4_trim_bounds_and_warp_rectilinear2_equivalence() {
    let trim = DngTrimBoundsOpcode {
        top: 5,
        left: 3,
        bottom: 31,
        right: 43,
    };
    let parsed_tb = parse_dng_opcode_slice(&encode_dng_opcode_list_stream(&[
        trim.encode_opcode_bytes(0)
    ]));
    assert_eq!(parsed_tb.trim_bounds, vec![trim]);

    let dec_b = decode_dng_mosaic(&build_dng_with_trim_and_warp2(trim, None, false))
        .expect("decode TrimBounds Bayer");
    assert_eq!((dec_b.size.width, dec_b.size.height), (40, 26));
    assert_eq!(dec_b.cfa, BayerCfa::Bggr);

    let dec_xt = decode_dng_xtrans_mosaic(&build_dng_with_trim_and_warp2(trim, None, true))
        .expect("decode TrimBounds X-Trans")
        .expect("is X-Trans");
    assert_eq!((dec_xt.size.width, dec_xt.size.height), (40, 26));
    assert_eq!(dec_xt.cfa, XTransCfaPattern::FUJIFILM_DEFAULT.shifted(3, 5));

    // DNG 1.3 WarpRectilinear uses even powers (r^0, r^2, r^4, r^6), which correspond to
    // indices [0, 2, 4, 6] in DNG 1.6 WarpRectilinear2's full 15-term r^p (p=0..14) basis.
    let mut r_eq = [0.0_f64; 15];
    r_eq[0] = 1.0;
    r_eq[2] = -0.05;
    r_eq[4] = 0.018;
    r_eq[6] = -0.004;
    let t_eq = [0.002, -0.001];
    let warp1 = DngWarpRectilinearOpcode {
        plane_coeffs: vec![[r_eq[0], r_eq[2], r_eq[4], r_eq[6], t_eq[0], t_eq[1]]],
        optical_center: (0.48, 0.52),
    };
    let warp2_eq = DngWarpRectilinear2Opcode {
        planes: vec![sample_warp2_plane(r_eq, t_eq)],
        optical_center: (0.48, 0.52),
        reciprocal_radial: false,
    };
    let w2_entry = warp2_eq.encode_opcode_bytes(0);
    assert_eq!(w2_entry.len(), 16 + 176);
    assert_eq!(
        parse_dng_opcode_slice(&encode_dng_opcode_list_stream(&[w2_entry]))
            .warp_rectilinear2
            .len(),
        1
    );

    let (w, h) = (48_usize, 36_usize);
    let src: Vec<[f32; 3]> = (0..w * h)
        .map(|i| {
            let u = usize_to_f32(i % w) / usize_to_f32(w);
            let v = usize_to_f32(i / w) / usize_to_f32(h);
            [0.2 + 0.6 * u, 0.15 + 0.7 * v, 0.3 + 0.5 * (u * v)]
        })
        .collect();
    let mut out1 = src.clone();
    let mut out2 = src.clone();
    apply_warp_rectilinear_rgb_f32_simd(std::slice::from_ref(&warp1), w, h, &mut out1);
    apply_warp_rectilinear2_rgb_f32_simd(std::slice::from_ref(&warp2_eq), w, h, &mut out2);
    assert!(
        max_abs_diff_rgb(&out1, &out2) < 1.0e-5,
        "WarpRectilinear2 must match WarpRectilinear (ID=1) on identical 4-term polynomial"
    );

    let skip_stream = encode_dng_opcode_list_stream(&[
        warp2_eq.encode_opcode_bytes(1),
        warp1.encode_opcode_bytes(0),
    ]);
    let parsed_skip = parse_dng_opcode_slice(&skip_stream);
    assert_eq!(parsed_skip.warp_rectilinear2.len(), 1);
    assert_eq!(parsed_skip.warp_rectilinear, Vec::new());

    let stage3_trim = DngTrimBoundsOpcode {
        top: 4,
        left: 6,
        bottom: 32,
        right: 42,
    };
    let trimmed_bayer = develop_raw_or_fallback(
        &build_dng_with_stage3_trim(stage3_trim, false),
        &FilmRecipe {
            grain_amount: 0.0,
            ..FilmRecipe::default()
        },
        Some(FilmStockId::Standard),
        OutputGeometry::Stored,
    )
    .expect("Stage-3 TrimBounds Bayer develop");
    assert_eq!(
        (trimmed_bayer.graded.width, trimmed_bayer.graded.height),
        (36, 28)
    );
    let trimmed_xt = try_decode_xtrans_dng_as_linear_raw(
        &build_dng_with_stage3_trim(stage3_trim, true),
        &FilmRecipe::default(),
    )
    .expect("is X-Trans")
    .expect("Stage-3 TrimBounds X-Trans decode");
    assert_eq!((trimmed_xt.size.width, trimmed_xt.size.height), (36, 28));
}

#[test]
fn s79_2_d4_trim_bounds_stage3_all_downstream_paths() {
    verify_stage3_trim_bounds_downstream_paths();
}

#[test]
fn s79_2_d4_warp_rectilinear2_reciprocal_3plane_and_gpu_deferral() {
    let (w, h) = (48_usize, 36_usize);
    let src: Vec<[f32; 3]> = (0..w * h)
        .map(|i| {
            let u = usize_to_f32(i % w) / usize_to_f32(w);
            let v = usize_to_f32(i / w) / usize_to_f32(h);
            [0.2 + 0.6 * u, 0.15 + 0.7 * v, 0.3 + 0.5 * (u * v)]
        })
        .collect();
    let mut r_recip = [0.0_f64; 15];
    r_recip[0] = 1.0;
    r_recip[1] = 0.04;
    r_recip[5] = -0.008;
    r_recip[14] = 0.002;
    let warp2_3p = DngWarpRectilinear2Opcode {
        planes: vec![
            sample_warp2_plane(r_recip, [0.001, -0.001]),
            sample_warp2_plane(r_recip, [0.0, 0.0]),
            sample_warp2_plane(r_recip, [-0.001, 0.001]),
        ],
        optical_center: (0.5, 0.5),
        reciprocal_radial: true,
    };
    assert_eq!(warp2_3p.encode_opcode_bytes(0).len(), 16 + 480);
    let mut out_recip = src.clone();
    apply_warp_rectilinear2_rgb_f32_simd(std::slice::from_ref(&warp2_3p), w, h, &mut out_recip);
    assert!(out_recip.iter().flatten().all(|v| v.is_finite()));
    assert!(max_abs_diff_rgb(&src, &out_recip) > 1.0e-3);

    let inverted_2p = DngWarpRectilinear2Opcode {
        planes: vec![
            DngWarpRectilinear2Plane {
                radial: r_recip,
                tangential: [0.001, -0.001],
                valid_radius: [1.5, 0.2],
            },
            DngWarpRectilinear2Plane {
                radial: r_recip,
                tangential: [0.0, 0.0],
                valid_radius: [1.5, 0.2],
            },
        ],
        optical_center: (0.5, 0.5),
        reciprocal_radial: false,
    };
    let mut out_2p = src.clone();
    apply_warp_rectilinear2_rgb_f32_simd(std::slice::from_ref(&inverted_2p), w, h, &mut out_2p);
    assert!(out_2p.iter().flatten().all(|v| v.is_finite()));

    if let Some(pipe) = open_test_pipeline() {
        let lens_w2 =
            DngStage3LensSpec::from_slices(&[], &[], &[]).with_warp_rectilinear2(&[warp2_3p]);
        assert!(lens_w2.has_warp_rectilinear2());
        let src_sz = PixelSize {
            width: u32::try_from(w).expect("w"),
            height: u32::try_from(h).expect("h"),
        };
        let gpu_res = pipe
            .apply_stage3_lens_warp_f32(
                &src,
                &Stage3WarpDispatchSpec {
                    lens_spec: lens_w2,
                    apply_lens_warp: true,
                    src_size: src_sz,
                    crop: PixelRect::full(src_sz),
                    orientation: TiffOrientation::TopLeft,
                    color_matrix: None,
                },
            )
            .expect("GPU check must not error");
        assert!(gpu_res.is_none());
    }
}

#[test]
fn s79_2_d5_profile_tables_simd_parity_and_profiled_bayer_gpu_routing() {
    let (hsm, look, tables, calib_in) = build_test_profile_tables();
    let base_pixels = build_test_profile_pixels(4_125);
    let mut simd_hsm = base_pixels.clone();
    let scalar_hsm: Vec<[f32; 3]> = base_pixels
        .iter()
        .map(|&p| hsm.apply_prophoto_rgb(p))
        .collect();
    apply_hue_sat_map_prophoto_slice(&hsm, &mut simd_hsm);
    assert!(max_abs_diff_rgb(&simd_hsm, &scalar_hsm) < SIMD_SCALAR_TOL);

    let mut simd_look = base_pixels.clone();
    let scalar_look: Vec<[f32; 3]> = base_pixels
        .iter()
        .map(|&p| look.apply_prophoto_rgb(p))
        .collect();
    apply_hue_sat_map_prophoto_slice(&look, &mut simd_look);
    assert!(max_abs_diff_rgb(&simd_look, &scalar_look) < SIMD_SCALAR_TOL);

    let calib = solve_dng_color_calibration(&calib_in);
    let mut cam_in = base_pixels.clone();
    apply_profile_tables_camera_to_rec2020_slice(&tables, &calib, &calib_in, &mut cam_in);
    assert!(cam_in.iter().flatten().all(|v| v.is_finite()));
    let mut rec_in = base_pixels;
    apply_profile_tables_rec2020_in_place(&tables, &calib, &calib_in, &mut rec_in);
    assert!(rec_in.iter().flatten().all(|v| v.is_finite()));

    let prof_dng = build_profiled_stage3_bayer_dng_with_options(64, 48, true);
    let unprof_dng = build_profiled_stage3_bayer_dng_with_options(64, 48, false);
    let auto_recipe = FilmRecipe {
        lens_correction: LensCorrectionMode::Auto,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let off_recipe = FilmRecipe {
        lens_correction: LensCorrectionMode::Off,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let dev_prof_auto = develop_raw_or_fallback(
        &prof_dng,
        &auto_recipe,
        Some(FilmStockId::Standard),
        OutputGeometry::Stored,
    )
    .expect("profiled Bayer Auto");
    let dev_prof_off = develop_raw_or_fallback(
        &prof_dng,
        &off_recipe,
        Some(FilmStockId::Standard),
        OutputGeometry::Stored,
    )
    .expect("profiled Bayer Off");
    let dev_unprof_auto = develop_raw_or_fallback(
        &unprof_dng,
        &auto_recipe,
        Some(FilmStockId::Standard),
        OutputGeometry::Stored,
    )
    .expect("unprofiled Bayer Auto");
    assert_eq!(
        (dev_prof_auto.graded.width, dev_prof_auto.graded.height),
        (64, 48)
    );
    let lens_delta = mean_abs_diff_u8(&dev_prof_auto.graded.pixels, &dev_prof_off.graded.pixels);
    let prof_delta = mean_abs_diff_u8(&dev_prof_auto.graded.pixels, &dev_unprof_auto.graded.pixels);
    assert!(
        lens_delta > 1.5,
        "Stage-3 lens warp/vignette must visibly change profiled Bayer pixels: delta={lens_delta:.3}"
    );
    assert!(
        prof_delta > 1.5,
        "ProfileHueSatMap + ProfileLookTable must visibly change profiled Bayer pixels: delta={prof_delta:.3}"
    );
}

#[test]
fn s79_2_d5_stage3_gpu_multi_strip_tiling_all_8_orientations() {
    let src_size = PixelSize {
        width: 96,
        height: 72,
    };
    let crop = PixelRect {
        x: 6,
        y: 4,
        width: 82,
        height: 62,
    };
    let src_rgb = make_stage3_test_scene(src_size);
    let (lens_spec, color_matrix) = build_stage3_test_lens_and_matrix();
    let strip_budget_bytes: u64 = 40 * 1024;
    let probe_spec = Stage3WarpDispatchSpec {
        lens_spec,
        apply_lens_warp: true,
        src_size,
        crop,
        orientation: TiffOrientation::TopLeft,
        color_matrix: Some(color_matrix),
    };
    let planned_cnt = probe_spec
        .planned_strip_count(strip_budget_bytes)
        .expect("must plan multi-strip Stage-3 schedule");
    assert!(
        planned_cnt >= 4,
        "expected >= 4 Stage-3 strips under {strip_budget_bytes} B budget, got {planned_cnt}"
    );

    let Some(pipe) = open_test_pipeline() else {
        return;
    };
    let mut cpu_base = src_rgb.clone();
    lens_spec.apply_to_rgb_f32(
        src_size.width as usize,
        src_size.height as usize,
        &mut cpu_base,
    );
    transform_camera_rgb_to_linear_rec2020_in_place_simd(
        &mut cpu_base,
        &color_matrix.cam_to_rec2020_d65,
        color_matrix.baseline_exposure_gain,
    );
    dng_io::guard_out_of_locus_rec2020_in_place_simd(&mut cpu_base);
    for orient in [
        TiffOrientation::TopLeft,
        TiffOrientation::TopRight,
        TiffOrientation::BottomRight,
        TiffOrientation::BottomLeft,
        TiffOrientation::LeftTop,
        TiffOrientation::RightTop,
        TiffOrientation::RightBottom,
        TiffOrientation::LeftBottom,
    ] {
        let (cpu_out, cpu_sz) =
            orient_region(&cpu_base, 1, src_size, crop, orient).expect("cpu orient");
        let (gpu_out, gpu_sz) = pipe
            .apply_stage3_lens_warp_f32_with_limit(
                &src_rgb,
                &Stage3WarpDispatchSpec {
                    lens_spec,
                    apply_lens_warp: true,
                    src_size,
                    crop,
                    orientation: orient,
                    color_matrix: Some(color_matrix),
                },
                strip_budget_bytes,
            )
            .expect("strip-tiled Stage-3 GPU")
            .expect("must execute strip-tiled on GPU");
        assert_eq!(gpu_sz, cpu_sz, "{orient:?}: size mismatch");
        let diff = max_abs_diff_rgb(&gpu_out, &cpu_out);
        assert!(
            diff <= GPU_CPU_PARITY_TOL,
            "{orient:?}: multi-strip Stage-3 GPU vs CPU diff={diff:.6}"
        );
    }
}

#[test]
fn s79_2_d5_stage3_gpu_multi_strip_tiling_fisheye() {
    let src_size = PixelSize {
        width: 96,
        height: 72,
    };
    let crop = PixelRect {
        x: 6,
        y: 4,
        width: 82,
        height: 62,
    };
    let src_rgb = make_stage3_test_scene(src_size);
    let vig = DngFixVignetteRadialOpcode {
        coeffs: [0.30, -0.09, 0.05, 0.0, 0.0],
        optical_center: (0.49, 0.51),
    };
    let fish = DngWarpFisheyeOpcode {
        plane_coeffs: vec![[1.0, 0.08, -0.02, 0.005]],
        optical_center: (0.5, 0.5),
    };
    let fish_spec = DngStage3LensSpec::from_slices(&[vig], &[], &[fish]);
    let strip_budget_bytes: u64 = 40 * 1024;
    let Some(pipe) = open_test_pipeline() else {
        return;
    };
    let mut cpu_fish = src_rgb.clone();
    fish_spec.apply_to_rgb_f32(
        src_size.width as usize,
        src_size.height as usize,
        &mut cpu_fish,
    );
    let (cpu_fish_o, _) = orient_region(&cpu_fish, 1, src_size, crop, TiffOrientation::RightTop)
        .expect("fish orient");
    let (gpu_fish_o, _) = pipe
        .apply_stage3_lens_warp_f32_with_limit(
            &src_rgb,
            &Stage3WarpDispatchSpec {
                lens_spec: fish_spec,
                apply_lens_warp: true,
                src_size,
                crop,
                orientation: TiffOrientation::RightTop,
                color_matrix: None,
            },
            strip_budget_bytes,
        )
        .expect("strip-tiled fisheye GPU")
        .expect("must execute strip-tiled fisheye on GPU");
    assert!(
        max_abs_diff_rgb(&gpu_fish_o, &cpu_fish_o) <= GPU_CPU_PARITY_TOL,
        "strip-tiled fisheye Stage-3 GPU vs CPU mismatch"
    );
}
