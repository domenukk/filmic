//! Track `S75.4B` verification suite (zero magic literals):
//! 1. `24`-row (`lcm(6, 8)`) strip-tiled & `64 KiB` 2D-tiled GPU X-Trans demosaicing parity +
//!    `6×6`-phase-aligned `1:1` loupe ROI CFA window cropping (`<= 1 LSB` vs full-res).
//! 2. `xtrans_cfa_from_rawloader` + `rawloader` `6×6` X-Trans decode (pre-crop optical-black
//!    empirical noise, modulo-6 crop phase, WB & `Rec.2020`) + CLI/batch/scopes routing with
//!    full `ProfileHueSatMap` evaluation across `6×6` X-Trans and `LinearRaw` DNGs.
//! 3. Scene-linear `Bayer Calibration` controls (`black_level`, `dpc_threshold`, `gic_threshold`):
//!    `0-ULP` default identity, strict monotonic response, cache invalidation, and GPU/CPU parity.

mod s75_4b_test_support;

use std::{fs, path::PathBuf};

use dng_io::{BayerCfa, DngNoiseModel, XTRANS_CFA_DIM, XTransCfaPattern, decode_dng_xtrans_mosaic};
use filmic_engine::{
    api::render_dng_full_res_roi_crop_bmp,
    capture::{
        develop::{
            OutputGeometry, demosaic_xtrans_scene_linear_gpu_or_cpu, develop_raw_or_fallback,
            enclosing_xtrans_6x6_crop_with_halo,
        },
        image_ops::decode_upright_rgb_from_encoded_bytes,
        transform::{PixelRect, PixelSize},
    },
    cli::{
        io::{InputImage, load_input},
        run_from_args,
        scopes_ops::compute_scopes_report,
    },
    constants::RGB_CHANNELS,
    gpu_compute_pipeline::{XTRANS_STRIP_ROW_ALIGN_PX, XTRANS_TILE_HALO_PX},
    pipeline::{
        RgbBuffer,
        cfa::xtrans_cfa_from_rawloader,
        dng_inspect::{CFA_PATTERN_XTRANS_6X6, DNG_XTRANS_REPEAT_DIM},
        negative::{
            decode_and_normalize_mosaic, decode_and_normalize_mosaic_with_recipe,
            decode_rawloader_xtrans_image, has_custom_raw_sensor_calibration,
        },
        raw::{
            BayerPrepareHlreconConfig, DemosaicRcdConfig, DemosaicRcdRecipeExt,
            DemosaicXTransConfig, DemosaicXTransRecipeExt, cpu_rcd_demosaic_bayer_f32,
            cpu_xtrans_demosaic_f32, demosaic_raw_f32_with_recipe, demosaic_raw_with_recipe,
            demosaic_xtrans_scene_linear_cpu,
            prepare_hlrecon::cpu_prepare_and_hlrecon_bayer_with_noise_and_dpc,
        },
    },
    presets::FilmStockId,
    preview_buffer::decode_or_reuse_cached_dng_preview,
    recipe::{FilmRecipe, LensCorrectionMode},
};
use raw_develop::constants::{
    DEFAULT_RAW_BLACK_PEDESTAL, DEFAULT_RAW_DPC_THRESHOLD, DEFAULT_RAW_GIC_THRESHOLD,
    GIC_DEFAULT_BLEND_FACTOR, gic_blend_for_threshold, resolve_dpc_hot_pixel_scale,
};
use s75_4b_test_support::*;

fn assert_xtrans_loupe_matches_full(dng: &[u8], recipe: &FilmRecipe, (nx, ny): (f32, f32)) {
    let full = develop_raw_or_fallback(
        dng,
        recipe,
        Some(FilmStockId::Standard),
        OutputGeometry::Stored,
    )
    .expect("full-res X-Trans develop");
    let roi = render_dng_full_res_roi_crop_bmp(
        dng.to_vec(),
        recipe.clone(),
        Some(FilmStockId::Standard),
        nx,
        ny,
        LOUPE_TILE_SIDE,
        LOUPE_TILE_SIDE,
    )
    .expect("1:1 loupe ROI X-Trans");
    let roi_rgb = decode_upright_rgb_from_encoded_bytes(&roi.bmp_bytes).expect("decode ROI BMP");
    let (fw, fh) = (full.graded.width as usize, full.graded.height as usize);
    let (rw, rh) = (roi.width as usize, roi.height as usize);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "bounded image pixel coordinates"
    )]
    let (x0, y0) = (
        ((nx * fw as f32).round() as usize)
            .saturating_sub(rw / 2)
            .min(fw - rw),
        ((ny * fh as f32).round() as usize)
            .saturating_sub(rh / 2)
            .min(fh - rh),
    );
    let mut max_diff = 0_u8;
    for ry in LOUPE_BORDER_SKIP..(rh - LOUPE_BORDER_SKIP) {
        for rx in LOUPE_BORDER_SKIP..(rw - LOUPE_BORDER_SKIP) {
            let r_off = (ry * rw + rx) * RGB_CHANNELS;
            let f_off = ((y0 + ry) * fw + (x0 + rx)) * RGB_CHANNELS;
            for ch in 0..RGB_CHANNELS {
                max_diff = max_diff
                    .max(roi_rgb.pixels[r_off + ch].abs_diff(full.graded.pixels[f_off + ch]));
            }
        }
    }
    assert!(
        max_diff <= MAX_LSB_PARITY,
        "X-Trans 1:1 loupe ROI ({nx},{ny}) vs full max_diff={max_diff}"
    );
}

#[test]
fn s75_4b_xtrans_strip_and_64k_tiled_gpu_parity_and_loupe_roi_window_crop() {
    assert_eq!(XTRANS_STRIP_ROW_ALIGN_PX, EXPECTED_STRIP_ROW_ALIGN);
    assert_eq!(XTRANS_TILE_HALO_PX, EXPECTED_XTRANS_HALO_PX);

    let xt5_crop = enclosing_xtrans_6x6_crop_with_halo(
        PixelRect {
            x: XT5_ROI_ORIGIN_X,
            y: XT5_ROI_ORIGIN_Y,
            width: XT5_ROI_SIDE,
            height: XT5_ROI_SIDE,
        },
        PixelSize {
            width: XT5_FULL_W,
            height: XT5_FULL_H,
        },
        XTRANS_TILE_HALO_PX,
    );
    let period = u32::try_from(XTRANS_CFA_DIM).expect("6");
    assert_eq!((xt5_crop.x % period, xt5_crop.y % period), (0, 0));
    assert_eq!((xt5_crop.width % period, xt5_crop.height % period), (0, 0));
    let area_ratio = f64::from(xt5_crop.width * xt5_crop.height)
        / (f64::from(XT5_FULL_W) * f64::from(XT5_FULL_H));
    assert!(area_ratio < MAX_ROI_OVER_FULL_RATIO);

    let cfa = XTransCfaPattern::FUJIFILM_DEFAULT;
    let cfa_f32 = build_xtrans_scene_cfa((TILED_W, TILED_H), cfa);
    let noise = Some(DngNoiseModel::from_iso(TEST_ISO_BASE));
    let base_rec = FilmRecipe {
        iso: TEST_ISO_BASE,
        grain_amount: 0.0,
        ..FilmRecipe::default().for_raw_input()
    };
    let cpu = demosaic_xtrans_scene_linear_cpu(&cfa_f32, TILED_W, TILED_H, cfa, &base_rec, noise)
        .expect("CPU X-Trans");
    let dispatched = demosaic_xtrans_scene_linear_gpu_or_cpu(
        &cfa_f32,
        (TILED_W, TILED_H),
        cfa,
        &base_rec,
        noise,
    )
    .expect("GPU-or-CPU X-Trans");
    assert!(max_rgb_f32_diff(&cpu, &dispatched) < GPU_VS_CPU_F32_TOL);

    if let Some(pipe) = test_gpu_pipeline() {
        let untiled = pipe
            .demosaic_xtrans_and_deconv_scene_linear_f32(
                &cfa_f32,
                (TILED_W, TILED_H),
                cfa,
                &base_rec,
                noise,
            )
            .expect("untiled GPU X-Trans");
        let strip_tiled = pipe
            .demosaic_xtrans_and_deconv_scene_linear_f32_with_limit(
                &cfa_f32,
                (TILED_W, TILED_H),
                cfa,
                &base_rec,
                noise,
                STRIP_BUDGET_BYTES,
            )
            .expect("24-row strip-tiled GPU X-Trans");
        let tiny_tiled = pipe
            .demosaic_xtrans_and_deconv_scene_linear_f32_with_limit(
                &cfa_f32,
                (TILED_W, TILED_H),
                cfa,
                &base_rec,
                noise,
                TINY_TILE_BUDGET_BYTES,
            )
            .expect("64 KiB 2D-tiled GPU X-Trans");
        assert!(max_rgb_f32_diff(&untiled, &strip_tiled) <= TILED_VS_UNTILED_TOL);
        assert!(max_rgb_f32_diff(&untiled, &tiny_tiled) <= TILED_VS_UNTILED_TOL);
        assert!(max_rgb_f32_diff(&cpu, &tiny_tiled) < GPU_VS_CPU_F32_TOL);
    }
}

#[test]
fn s75_4b_xtrans_odd_phase_vst_deconv_and_loupe_roi_window_crop() {
    let cfa = XTransCfaPattern::FUJIFILM_DEFAULT;
    let cfa_f32 = build_xtrans_scene_cfa((TILED_W, TILED_H), cfa);
    let noise = Some(DngNoiseModel::from_iso(TEST_ISO_BASE));
    let base_rec = FilmRecipe {
        iso: TEST_ISO_BASE,
        grain_amount: 0.0,
        ..FilmRecipe::default().for_raw_input()
    };
    if let Some(pipe) = test_gpu_pipeline() {
        let shifted = cfa.shifted(ODD_PHASE_SHIFT_X, ODD_PHASE_SHIFT_Y);
        let odd_cfa = build_xtrans_scene_cfa((ODD_TILED_W, ODD_TILED_H), shifted);
        let odd_untiled = pipe
            .demosaic_xtrans_and_deconv_scene_linear_f32(
                &odd_cfa,
                (ODD_TILED_W, ODD_TILED_H),
                shifted,
                &base_rec,
                noise,
            )
            .expect("odd untiled GPU X-Trans");
        let odd_tiled = pipe
            .demosaic_xtrans_and_deconv_scene_linear_f32_with_limit(
                &odd_cfa,
                (ODD_TILED_W, ODD_TILED_H),
                shifted,
                &base_rec,
                noise,
                TINY_TILE_BUDGET_BYTES,
            )
            .expect("odd 64 KiB tiled GPU X-Trans");
        assert!(max_rgb_f32_diff(&odd_untiled, &odd_tiled) <= TILED_VS_UNTILED_TOL);

        let full_stage_rec = FilmRecipe {
            denoise_luma: TEST_DENOISE,
            denoise_chroma: TEST_DENOISE,
            capture_sharpening: TEST_CAPTURE_SHARP,
            ..base_rec.clone()
        };
        let cpu_full = demosaic_xtrans_scene_linear_cpu(
            &cfa_f32,
            TILED_W,
            TILED_H,
            cfa,
            &full_stage_rec,
            noise,
        )
        .expect("CPU X-Trans + VST + RL");
        let gpu_full_tiled = pipe
            .demosaic_xtrans_and_deconv_scene_linear_f32_with_limit(
                &cfa_f32,
                (TILED_W, TILED_H),
                cfa,
                &full_stage_rec,
                noise,
                STRIP_BUDGET_BYTES,
            )
            .expect("strip-tiled GPU X-Trans + VST + RL");
        assert!(max_rgb_f32_diff(&cpu_full, &gpu_full_tiled) < GPU_VS_CPU_VST_DECONV_TOL);
    }

    let tables = build_strong_hue_sat_tables();
    let loupe_dng = write_xtrans_dng((LOUPE_DNG_W, LOUPE_DNG_H), Some(&tables), true);
    let loupe_rec = FilmRecipe {
        film_stock: Some(FilmStockId::Standard),
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default()
    };
    assert_xtrans_loupe_matches_full(
        &loupe_dng,
        &loupe_rec,
        (LOUPE_NORM_CENTER, LOUPE_NORM_CENTER),
    );
    assert_xtrans_loupe_matches_full(
        &loupe_dng,
        &loupe_rec,
        (LOUPE_NORM_OFFSET_X, LOUPE_NORM_OFFSET_Y),
    );
}

#[test]
fn s75_4b_rawloader_raf_xtrans_and_cli_batch_scopes_profiled_routing() {
    assert!(xtrans_cfa_from_rawloader(&dng_io::RawCfa::new("RGGB")).is_none());
    assert!(xtrans_cfa_from_rawloader(&dng_io::RawCfa::new(INVALID_XTRANS_ALL_GREEN)).is_none());
    assert_ne!(CFA_PATTERN_XTRANS_6X6, "");
    let fuji_cfa = dng_io::RawCfa::new(FUJI_XTRANS_CFA_STR);
    let grid = xtrans_cfa_from_rawloader(&fuji_cfa).expect("parse 6x6 Fujifilm X-Trans CFA");
    assert_eq!(grid.len(), DNG_XTRANS_REPEAT_DIM[0] as usize);
    for (dy, grid_row) in grid.iter().enumerate() {
        for (dx, &expected_cell) in grid_row.iter().enumerate() {
            let shifted = xtrans_cfa_from_rawloader(&fuji_cfa.shift(dx, dy)).expect("shifted 6x6");
            assert_eq!(shifted[0][0], expected_cell);
        }
    }

    let nom = DngNoiseModel::from_iso(RAF_ISO);
    let lo_ab = (
        RAF_NOISE_MULT_LO * nom.noise_a,
        RAF_NOISE_MULT_LO * nom.noise_b,
    );
    let hi_ab = (
        RAF_NOISE_MULT_HI * nom.noise_a,
        RAF_NOISE_MULT_HI * nom.noise_b,
    );
    let (dec_lo, nm_lo) = decode_rawloader_xtrans_image(
        b"",
        build_synthetic_raf_rawimage(lo_ab, PRNG_SEED_LO),
        RAF_ISO,
    )
    .expect("decode low-noise X-Trans RawImage");
    let (dec_hi, nm_hi) = decode_rawloader_xtrans_image(
        b"",
        build_synthetic_raf_rawimage(hi_ab, PRNG_SEED_HI),
        RAF_ISO,
    )
    .expect("decode 4x-noise X-Trans RawImage");
    assert_eq!(
        (dec_hi.size.width as usize, dec_hi.size.height as usize),
        (RAF_ACTIVE_W, RAF_ACTIVE_H)
    );
    let flat_grid: Vec<u8> = grid.into_iter().flatten().collect();
    let expected_phase = XTransCfaPattern::from_dng_pattern(&flat_grid)
        .expect("pattern")
        .shifted(RAF_CROPS_MOD6[3], RAF_CROPS_MOD6[0]);
    assert_eq!(dec_hi.cfa, expected_phase);
    assert!(dec_hi.calibration.has_camera_matrix);
    assert!(
        nm_hi.noise_a / nm_lo.noise_a >= RAF_MIN_NOISE_RATIO,
        "shot ratio: hi={nm_hi:?} vs lo={nm_lo:?}"
    );
    assert!(
        nm_hi.noise_b / nm_lo.noise_b >= RAF_MIN_NOISE_RATIO,
        "read ratio: hi={nm_hi:?} vs lo={nm_lo:?}"
    );
    let b_rg = nm_hi.noise_b_rgb[0] / nm_hi.noise_b_rgb[1];
    let exp_b_rg = DAYLIGHT_WB[0] * DAYLIGHT_WB[0];
    assert!((b_rg - exp_b_rg).abs() <= RAF_WB_REL_TOL * exp_b_rg);
    assert_eq!(dec_lo.cfa_f32.len(), RAF_ACTIVE_W * RAF_ACTIVE_H);
}

#[test]
fn s75_4b_cli_batch_and_scopes_profiled_xtrans_and_linear_raw_routing() {
    let scratch = ScratchDir::new("cli_batch_xtrans");
    let tables = build_strong_hue_sat_tables();
    let xt_plain = scratch.0.join("xt_plain.dng");
    let xt_prof = scratch.0.join("xt_prof.dng");
    let lr_plain = scratch.0.join("lr_plain.dng");
    let lr_prof = scratch.0.join("lr_prof.dng");
    fs::write(
        &xt_plain,
        write_xtrans_dng((CLI_DNG_W, CLI_DNG_H), None, false),
    )
    .expect("xt_plain");
    fs::write(
        &xt_prof,
        write_xtrans_dng((CLI_DNG_W, CLI_DNG_H), Some(&tables), false),
    )
    .expect("xt_prof");
    fs::write(&lr_plain, build_linear_raw_dng(false)).expect("lr_plain");
    fs::write(&lr_prof, build_linear_raw_dng(true)).expect("lr_prof");

    assert!(matches!(
        load_input(&xt_prof).expect("load xt"),
        InputImage::Dng {
            width: CLI_DNG_W,
            height: CLI_DNG_H,
            ..
        }
    ));
    assert!(matches!(
        load_input(&lr_prof).expect("load lr"),
        InputImage::Dng {
            width: CLI_DNG_W,
            height: CLI_DNG_H,
            ..
        }
    ));

    let dev_png = |src: &PathBuf, name: &str| -> Vec<u8> {
        let out = scratch.0.join(name);
        run_from_args([
            "filmic",
            "develop",
            src.to_str().expect("utf8"),
            "-o",
            out.to_str().expect("utf8"),
            "--grain",
            "0.0",
        ])
        .expect("CLI develop");
        image::open(&out).expect("open PNG").to_rgb8().into_raw()
    };
    assert!(
        max_u8_diff(&dev_png(&xt_plain, "xp.png"), &dev_png(&xt_prof, "xf.png"))
            >= MIN_PROFILE_CHROMA_DIFF_U8
    );
    assert!(
        max_u8_diff(&dev_png(&lr_plain, "lp.png"), &dev_png(&lr_prof, "lf.png"))
            >= MIN_PROFILE_CHROMA_DIFF_U8
    );

    let batch_dir = scratch.0.join("batch");
    let mut batch_args = vec![
        "filmic",
        "batch",
        xt_plain.to_str().expect("utf8"),
        xt_prof.to_str().expect("utf8"),
        lr_plain.to_str().expect("utf8"),
        lr_prof.to_str().expect("utf8"),
        "-o",
        batch_dir.to_str().expect("utf8"),
    ];
    batch_args.extend("--format png --grain 0.0 --overwrite -j 2".split_whitespace());
    run_from_args(batch_args).expect("CLI batch on X-Trans + LinearRaw");
    let read_b = |n: &str| {
        image::open(batch_dir.join(n))
            .expect("png")
            .to_rgb8()
            .into_raw()
    };
    assert!(
        max_u8_diff(&read_b("xt_plain.png"), &read_b("xt_prof.png")) >= MIN_PROFILE_CHROMA_DIFF_U8
    );
    assert!(
        max_u8_diff(&read_b("lr_plain.png"), &read_b("lr_prof.png")) >= MIN_PROFILE_CHROMA_DIFF_U8
    );

    let xt_scopes = compute_scopes_report(&xt_prof).expect("scopes on 6x6 X-Trans DNG");
    let lr_scopes = compute_scopes_report(&lr_prof).expect("scopes on LinearRaw DNG");
    assert_eq!((xt_scopes.width, xt_scopes.height), (CLI_DNG_W, CLI_DNG_H));
    assert_eq!((lr_scopes.width, lr_scopes.height), (CLI_DNG_W, CLI_DNG_H));
    assert!(xt_scopes.mean_luma_ire > 0.0 && lr_scopes.mean_luma_ire > 0.0);
}

#[test]
fn s75_4b_scene_linear_bayer_calibration_0ulp_default_monotonic_and_parity() {
    let def = FilmRecipe::default();
    assert_eq!(def.black_level, DEFAULT_RAW_BLACK_PEDESTAL);
    assert_eq!(def.dpc_threshold, DEFAULT_RAW_DPC_THRESHOLD);
    assert_eq!(def.gic_threshold, DEFAULT_RAW_GIC_THRESHOLD);
    assert!(!has_custom_raw_sensor_calibration(&def));
    assert_eq!(
        resolve_dpc_hot_pixel_scale(DEFAULT_RAW_DPC_THRESHOLD),
        (true, 1.0)
    );
    assert_eq!(
        gic_blend_for_threshold(DEFAULT_RAW_GIC_THRESHOLD).to_bits(),
        GIC_DEFAULT_BLEND_FACTOR.to_bits()
    );

    let (dng, _samples) = build_bayer_cal_dng();
    let m_base = decode_and_normalize_mosaic(&dng).expect("default mosaic");
    let m_rec = decode_and_normalize_mosaic_with_recipe(&dng, &def).expect("recipe default mosaic");
    assert_eq!(
        m_base.scene_linear, m_rec.scene_linear,
        "0-ULP default identity"
    );

    let mean_g = |r: &FilmRecipe| -> f32 {
        let p = decode_or_reuse_cached_dng_preview(&dng, r, false).expect("preview");
        #[expect(clippy::cast_precision_loss, reason = "small pixel count")]
        {
            p.plane.iter().map(|px| px[1]).sum::<f32>() / p.plane.len() as f32
        }
    };
    let y0 = mean_g(&def);
    let y1 = mean_g(&FilmRecipe {
        black_level: BL_STEP_MID,
        ..def.clone()
    });
    let y2 = mean_g(&FilmRecipe {
        black_level: BL_STEP_HIGH,
        ..def.clone()
    });
    assert!(
        y0 > y1 && y1 > y2,
        "black_level monotonic: {y0} > {y1} > {y2}"
    );
    let prev_dpc_off = decode_or_reuse_cached_dng_preview(
        &dng,
        &FilmRecipe {
            dpc_threshold: DPC_OFF,
            ..def.clone()
        },
        false,
    )
    .expect("preview dpc off");
    let prev_dpc_tight = decode_or_reuse_cached_dng_preview(
        &dng,
        &FilmRecipe {
            dpc_threshold: DPC_TIGHT,
            ..def.clone()
        },
        false,
    )
    .expect("preview dpc tight");
    assert_ne!(prev_dpc_off.plane, prev_dpc_tight.plane);
}

#[test]
fn s75_4b_bayer_dpc_threshold_monotonic_and_tiled_gpu_parity() {
    let (_dng, samples) = build_bayer_cal_dng();
    let gpu_pipe = test_gpu_pipeline();
    let wu = CAL_W as usize;
    let count_surviving = |dpc: f32| -> usize {
        let (hot_on, scale) = resolve_dpc_hot_pixel_scale(dpc);
        let cfg = BayerPrepareHlreconConfig {
            width: wu,
            height: CAL_H as usize,
            cfa: BayerCfa::Rggb,
            phase_black_levels: [RAW_BLACK_F32; PHASE_SLOTS],
            phase_white_levels: [f32::from(RAW_WHITE_U16); PHASE_SLOTS],
            wb_gains_rgb: [1.0; RGB_CHANNELS],
            kappa_rgb: [1.0; RGB_CHANNELS],
            opcode_list_2: &[],
            hot_pixel_filter: hot_on,
            highlight_recon: true,
        }
        .with_black_pedestal(if dpc == DPC_TIGHT { BL_STEP_MID } else { 0.0 });
        let ab = (
            DngNoiseModel::FALLBACK_A_ISO100,
            DngNoiseModel::FALLBACK_B_ISO100,
        );
        let cpu = cpu_prepare_and_hlrecon_bayer_with_noise_and_dpc(&cfg, &samples, ab, scale);
        if let Some(ref pipe) = gpu_pipe {
            let gpu = pipe
                .prepare_and_hlrecon_bayer_with_noise_dpc_and_limit(
                    &cfg,
                    &samples,
                    Some(ab),
                    scale,
                    TINY_TILE_BUDGET_BYTES,
                )
                .expect("GPU prepare with black_pedestal + dpc_scale");
            let err = cpu
                .iter()
                .zip(&gpu)
                .fold(0.0_f32, |a, (x, y)| a.max((x - y).abs()));
            assert!(err < GPU_VS_CPU_TIGHT_TOL, "prepare GPU/CPU err={err}");
        }
        let bg = cpu[GIC_PROBE_MARGIN * wu + GIC_PROBE_MARGIN];
        [WARM_SUBTLE_POS, HOT_MEDIUM_POS, HOT_EXTREME_POS]
            .into_iter()
            .filter(|&(x, y)| cpu[y * wu + x] > bg + DPC_CLAMP_TOL)
            .count()
    };
    assert_eq!(count_surviving(DPC_OFF), SURVIVING_ALL_THREE);
    assert_eq!(count_surviving(DPC_LOOSE), SURVIVING_TWO);
    assert_eq!(count_surviving(DEFAULT_RAW_DPC_THRESHOLD), 1);
    assert_eq!(count_surviving(DPC_TIGHT), 0);
}

#[test]
fn s75_4b_xtrans_dpc_and_bayer_gic_monotonic_gpu_cpu_parity() {
    let def = FilmRecipe::default();
    let gpu_pipe = test_gpu_pipeline();
    let wu = CAL_W as usize;
    let xt_cfa = XTransCfaPattern::FUJIFILM_DEFAULT;
    let mut xt_buf = vec![CAL_BG_NORM; wu * CAL_H as usize];
    xt_buf[WARM_SUBTLE_POS.1 * wu + WARM_SUBTLE_POS.0] = WARM_SUBTLE_VAL;
    for dpc in [DPC_OFF, DPC_TIGHT, DEFAULT_RAW_DPC_THRESHOLD, DPC_LOOSE] {
        let rec = FilmRecipe {
            dpc_threshold: dpc,
            ..def.clone()
        };
        let xcfg = DemosaicXTransConfig::from_recipe_and_noise(CAL_W, CAL_H, xt_cfa, &rec, None);
        let cpu_xt = cpu_xtrans_demosaic_f32(&xt_buf, &xcfg).expect("CPU X-Trans dpc");
        if let Some(ref pipe) = gpu_pipe {
            let gpu_xt = pipe
                .demosaic_xtrans_and_deconv_scene_linear_f32(
                    &xt_buf,
                    (CAL_W, CAL_H),
                    xt_cfa,
                    &rec,
                    None,
                )
                .expect("GPU X-Trans dpc");
            assert!(max_rgb_f32_diff(&cpu_xt, &gpu_xt) < GPU_VS_CPU_F32_TOL);
        }
    }

    let mut gic_cfa = vec![GIC_RB_VAL; wu * CAL_H as usize];
    for y in 0..CAL_H as usize {
        for x in 0..wu {
            if (y & 1) == 0 && (x & 1) == 1 {
                gic_cfa[y * wu + x] = GIC_GR_VAL;
            } else if (y & 1) == 1 && (x & 1) == 0 {
                gic_cfa[y * wu + x] = GIC_GB_VAL;
            }
        }
    }
    let mut residuals = Vec::with_capacity(GIC_STEPS.len());
    for gic in GIC_STEPS {
        let rec = FilmRecipe {
            dpc_threshold: DPC_OFF,
            gic_threshold: gic,
            ..def.clone()
        };
        let rcfg =
            DemosaicRcdConfig::from_recipe_and_noise(CAL_W, CAL_H, BayerCfa::Rggb, &rec, None);
        let cpu_rcd = cpu_rcd_demosaic_bayer_f32(&gic_cfa, &rcfg).expect("CPU RCD GIC");
        if let Some(ref pipe) = gpu_pipe {
            let gpu_rcd = pipe
                .demosaic_and_deconv_scene_linear_f32(
                    &gic_cfa,
                    (CAL_W, CAL_H),
                    BayerCfa::Rggb,
                    &rec,
                    None,
                )
                .expect("GPU RCD GIC");
            assert!(max_rgb_f32_diff(&cpu_rcd, &gpu_rcd) < GPU_VS_CPU_TIGHT_TOL);
        }
        let green_red_out = cpu_rcd[GIC_PROBE_MARGIN * wu + (GIC_PROBE_MARGIN + 1)][1];
        let green_blue_out = cpu_rcd[(GIC_PROBE_MARGIN + 1) * wu + GIC_PROBE_MARGIN][1];
        residuals.push((green_red_out - green_blue_out).abs());
    }
    for pair in residuals.windows(2) {
        assert!(
            pair[0] > pair[1],
            "GIC residual must shrink monotonically: {residuals:?}"
        );
    }
    assert!(*residuals.last().expect("last") < GIC_FULL_EQUIL_TOL);
}

#[test]
fn s75_4b_xtrans_loupe_warp_rectilinear_opcode_list2_parity() {
    let warped_dng = write_xtrans_dng_with_warp_rectilinear_op2((LOUPE_DNG_W, LOUPE_DNG_H));
    let decoded = decode_dng_xtrans_mosaic(&warped_dng)
        .expect("decode X-Trans DNG")
        .expect("must be X-Trans mosaic");
    let ops = &decoded.metadata.opcodes;
    assert_ne!(ops.warp_rectilinear_2, Vec::new());
    assert_eq!(ops.warp_rectilinear_3, Vec::new());
    assert_eq!(ops.warp_fisheye_3, Vec::new());
    assert_eq!(ops.vignette_radial_3, Vec::new());
    assert!(decoded.metadata.profile_gain_table_map.is_none());

    let auto_rec = FilmRecipe {
        film_stock: Some(FilmStockId::Standard),
        grain_amount: 0.0,
        vignette_amount: 0.0,
        lens_correction: LensCorrectionMode::Auto,
        ..FilmRecipe::default()
    };
    assert_xtrans_loupe_matches_full(
        &warped_dng,
        &auto_rec,
        (LOUPE_NORM_OFFSET_X, LOUPE_NORM_OFFSET_Y),
    );

    let unwarped_rec = FilmRecipe {
        lens_correction: LensCorrectionMode::Off,
        ..auto_rec.clone()
    };
    let warped_roi = render_dng_full_res_roi_crop_bmp(
        warped_dng.clone(),
        auto_rec,
        Some(FilmStockId::Standard),
        LOUPE_NORM_OFFSET_X,
        LOUPE_NORM_OFFSET_Y,
        LOUPE_TILE_SIDE,
        LOUPE_TILE_SIDE,
    )
    .expect("warped X-Trans 1:1 loupe ROI");
    let unwarped_roi = render_dng_full_res_roi_crop_bmp(
        warped_dng,
        unwarped_rec,
        Some(FilmStockId::Standard),
        LOUPE_NORM_OFFSET_X,
        LOUPE_NORM_OFFSET_Y,
        LOUPE_TILE_SIDE,
        LOUPE_TILE_SIDE,
    )
    .expect("unwarped X-Trans 1:1 loupe ROI");
    let warped_rgb =
        decode_upright_rgb_from_encoded_bytes(&warped_roi.bmp_bytes).expect("decode warped BMP");
    let unwarped_rgb = decode_upright_rgb_from_encoded_bytes(&unwarped_roi.bmp_bytes)
        .expect("decode unwarped BMP");
    let warp_delta = max_u8_diff(&warped_rgb.pixels, &unwarped_rgb.pixels);
    assert!(
        warp_delta >= MIN_WARP_DELTA_U8,
        "OpcodeList2 WarpRectilinear loupe ROI must visibly differ from unwarped: delta={warp_delta}"
    );
}

fn assert_demosaic_raw_f32_black_level_and_dpc(
    dng: &[u8],
    hot_extreme_idx: usize,
    hot_medium_idx: usize,
) {
    let (f32_def, w0, h0) = demosaic_raw_f32_with_recipe(
        dng,
        CAL_W,
        CAL_H,
        DEFAULT_RAW_BLACK_PEDESTAL,
        DEFAULT_RAW_DPC_THRESHOLD,
        DEFAULT_RAW_GIC_THRESHOLD,
    )
    .expect("f32 default recipe");
    assert_eq!((w0, h0), (CAL_W, CAL_H));

    let (f32_black_hi, _, _) = demosaic_raw_f32_with_recipe(
        dng,
        CAL_W,
        CAL_H,
        BL_STEP_HIGH,
        DEFAULT_RAW_DPC_THRESHOLD,
        DEFAULT_RAW_GIC_THRESHOLD,
    )
    .expect("f32 elevated black_level");
    let (f32_dpc_off, _, _) = demosaic_raw_f32_with_recipe(
        dng,
        CAL_W,
        CAL_H,
        DEFAULT_RAW_BLACK_PEDESTAL,
        DPC_OFF,
        DEFAULT_RAW_GIC_THRESHOLD,
    )
    .expect("f32 dpc off");
    let (f32_dpc_loose, _, _) = demosaic_raw_f32_with_recipe(
        dng,
        CAL_W,
        CAL_H,
        DEFAULT_RAW_BLACK_PEDESTAL,
        DPC_LOOSE,
        DEFAULT_RAW_GIC_THRESHOLD,
    )
    .expect("f32 dpc loose");

    #[expect(clippy::cast_precision_loss, reason = "small test image pixel count")]
    let mean_f32_g = |plane: &[[f32; RGB_CHANNELS]]| {
        plane.iter().map(|px| px[1]).sum::<f32>() / plane.len() as f32
    };
    let f32_mean_def = mean_f32_g(&f32_def);
    let f32_mean_black = mean_f32_g(&f32_black_hi);
    assert!(
        f32_mean_def > f32_mean_black + MIN_F32_BLACK_LEVEL_DELTA,
        "demosaic_raw_f32_with_recipe must drop luminance with black_level: {f32_mean_def} vs {f32_mean_black}"
    );
    assert!(
        f32_dpc_off[hot_extreme_idx][0] > f32_def[hot_extreme_idx][0] + MIN_F32_HOT_PIXEL_DELTA,
        "demosaic_raw_f32_with_recipe must suppress hot pixel at default dpc_threshold: off={} vs def={}",
        f32_dpc_off[hot_extreme_idx][0],
        f32_def[hot_extreme_idx][0]
    );
    assert!(
        f32_dpc_loose[hot_medium_idx][0] > f32_def[hot_medium_idx][0] + MIN_F32_WARM_PIXEL_DELTA,
        "demosaic_raw_f32_with_recipe must scale Pass-0 DPC between loose and default: loose={} vs def={}",
        f32_dpc_loose[hot_medium_idx][0],
        f32_def[hot_medium_idx][0]
    );
}

fn assert_demosaic_raw_u8_black_level_and_dpc(
    dng: &[u8],
    hot_extreme_idx: usize,
    hot_medium_idx: usize,
) {
    let run_u8 = |bl: f32, dpc: f32| -> Vec<u8> {
        let mut buf = RgbBuffer {
            width: 0,
            height: 0,
            pixels: Vec::new(),
        };
        demosaic_raw_with_recipe(
            dng,
            CAL_W,
            CAL_H,
            bl,
            dpc,
            DEFAULT_RAW_GIC_THRESHOLD,
            &mut buf,
        )
        .expect("u8 demosaic_raw_with_recipe");
        assert_eq!((buf.width, buf.height), (CAL_W, CAL_H));
        buf.pixels
    };
    let u8_def = run_u8(DEFAULT_RAW_BLACK_PEDESTAL, DEFAULT_RAW_DPC_THRESHOLD);
    let u8_black_hi = run_u8(BL_STEP_HIGH, DEFAULT_RAW_DPC_THRESHOLD);
    let u8_dpc_off = run_u8(DEFAULT_RAW_BLACK_PEDESTAL, DPC_OFF);
    let u8_dpc_loose = run_u8(DEFAULT_RAW_BLACK_PEDESTAL, DPC_LOOSE);

    #[expect(clippy::cast_precision_loss, reason = "small test image pixel count")]
    let mean_u8_g = |px: &[u8]| -> f32 {
        let sum: u64 = px
            .as_chunks::<RGB_CHANNELS>()
            .0
            .iter()
            .map(|c| u64::from(c[1]))
            .sum();
        sum as f32 / (px.len() / RGB_CHANNELS) as f32
    };
    let u8_mean_def = mean_u8_g(&u8_def);
    let u8_mean_black = mean_u8_g(&u8_black_hi);
    assert!(
        u8_mean_def > u8_mean_black + MIN_U8_BLACK_LEVEL_MEAN_DELTA,
        "demosaic_raw_with_recipe must drop luminance with black_level: {u8_mean_def} vs {u8_mean_black}"
    );
    assert!(max_u8_diff(&u8_def, &u8_black_hi) >= MIN_U8_CALIBRATION_DELTA);
    let hot_r = hot_extreme_idx * RGB_CHANNELS;
    let medium_r = hot_medium_idx * RGB_CHANNELS;
    assert!(
        u8_dpc_off[hot_r] > u8_def[hot_r].saturating_add(MIN_U8_CALIBRATION_DELTA),
        "demosaic_raw_with_recipe must suppress hot pixel: off={} vs def={}",
        u8_dpc_off[hot_r],
        u8_def[hot_r]
    );
    assert!(
        u8_dpc_loose[medium_r] > u8_def[medium_r].saturating_add(MIN_U8_WARM_PIXEL_DELTA),
        "demosaic_raw_with_recipe must scale Pass-0 DPC between loose and default: loose={} vs def={}",
        u8_dpc_loose[medium_r],
        u8_def[medium_r]
    );
}

#[test]
fn s75_4b_demosaic_raw_with_recipe_honors_black_level_and_dpc_on_scene_linear_dng() {
    let (dng, _samples) = build_bayer_cal_dng();
    let wu = CAL_W as usize;
    let hot_extreme_idx = HOT_EXTREME_POS.1 * wu + HOT_EXTREME_POS.0;
    let hot_medium_idx = HOT_MEDIUM_POS.1 * wu + HOT_MEDIUM_POS.0;
    assert_demosaic_raw_f32_black_level_and_dpc(&dng, hot_extreme_idx, hot_medium_idx);
    assert_demosaic_raw_u8_black_level_and_dpc(&dng, hot_extreme_idx, hot_medium_idx);
}
