//! Track S74.2 Part B verification suite:
//! - Edge-preserving multi-scale pyramid log-luminance Tone Equalizer (`multiscale_pyramid.tmpl.wgsl`
//!   and `wide::f32x8` CPU): exact neutral identity, sharp 4-stop backlit step-edge anti-halo
//!   (`< 1.5%` overshoot on both sides, `>= +0.5 EV` dark lift), deep-shadow chroma safety roll-off,
//!   odd-dimension (`151×97`) & `3000×1107` mobile `32 MiB` tiling GPU↔CPU parity (`< 5e-4` linear
//!   / `<= 1 LSB` sRGB), and real backlit RAW recovery (`playraw_sunset_portrait_rw2.rw2`).
//! - Multi-scale guided chromaticity propagation in `prepare_hlrecon`
//!   (`bayer_prepare_and_hlrecon.tmpl.wgsl` and CPU): wide `24×24` clipped highlight interior
//!   (`6..10 px` deep) warm-golden & cool-blue sky recovery, spatial monotonicity, pinpoint
//!   catchlight neutrality protection, and `< 5e-4` GPU↔CPU parity across all 4 Bayer CFAs.

use std::{fs, path::PathBuf};

use filmic_engine::{
    FilmRecipe, FilmStockId,
    capture::develop::{RawPreviewPlaneDomain, decode_raw_preview_plane},
    color_science::{MultiscalePyramidConfig, apply_multiscale_pyramid_cpu},
    constants::{
        CFA_CHANNELS, DESKTOP_MAX_STORAGE_BUFFER_BINDING_SIZE, LUMA_B, LUMA_G, LUMA_R,
        REC2020_LUMA_B, REC2020_LUMA_G, REC2020_LUMA_R, RGB_CHANNELS,
    },
    cpu_reference::{
        WaveletScaleMode, cpu_grade_scene_rec2020_plane_owned_with_noise_reference,
        cpu_grade_scene_rec2020_plane_with_noise_reference,
    },
    gpu_compute_pipeline::FilmicComputePipeline,
    pipeline::{
        cfa::{BayerCfa, CfaColor},
        dng_opcode::DngNoiseModel,
        grading::shared_compute_device,
        raw::{
            BayerPrepareHlreconConfig, DemosaicRcdConfig, cpu_prepare_and_hlrecon_bayer,
            cpu_rcd_demosaic_bayer_f32,
        },
    },
    presets::preset_for_stock,
    recipe::RecipeInputDomain,
};

const ODD_W: u32 = 151;
const ODD_H: u32 = 97;
const STEP_SPLIT_X: usize = 75;
const STEP_SAMPLE_MARGIN: usize = 12;
const BACKLIT_DARK_RGB: [f32; RGB_CHANNELS] = [0.030, 0.028, 0.025];
const BACKLIT_SKY_RGB: [f32; RGB_CHANNELS] = [0.480, 0.448, 0.400];
const TONE_EQ_SHADOW_LIFT: f32 = 0.75;
const TONE_EQ_HIGHLIGHT_RECOVERY: f32 = 0.35;
const TONE_EQ_LTM_STRENGTH: f32 = 0.50;
const MIN_DARK_LIFT_EV: f32 = 0.50;
const MAX_STEP_HALO_PCT: f32 = 1.50;
const MAX_LINEAR_PARITY_DIFF: f32 = 5.0e-4;
const MAX_SRGB_PARITY_LSB: u8 = 1;

const CHROMA_W: u32 = 64;
const CHROMA_H: u32 = 64;
const DEEP_SHADOW_COLOR_RGB: [f32; RGB_CHANNELS] = [0.014, 0.006, 0.005];
const MID_SKIN_RGB: [f32; RGB_CHANNELS] = [0.24, 0.14, 0.09];
const CHROMA_TEST_SHADOW_LIFT: f32 = 0.85;
const MAX_DEEP_SHADOW_CHROMA_RETENTION: f32 = 0.96;
const MIN_SKIN_CHROMA_RETENTION: f32 = 0.99;

const THIN_SPOT_SIZE_PX: usize = 4;
const THIN_SPOT_X0: usize = 44;
const THIN_SPOT_Y0: usize = 46;
const MED_SPOT_SIZE_PX: usize = 6;
const MED_SPOT_X0: usize = 104;
const MED_SPOT_Y0: usize = 45;
const MED_SPOT_DARK_RGB: [f32; RGB_CHANNELS] = [0.120, 0.112, 0.100];
const GLINT_PX_X: usize = 99;
const GLINT_PX_Y: usize = 48;
const GLINT_SKY_RGB: [f32; RGB_CHANNELS] = [0.50, 0.50, 0.50];
const GLINT_SHADOW_RGB: [f32; RGB_CHANNELS] = [0.022, 0.022, 0.022];
const GLINT_SPECULAR_RGB: [f32; RGB_CHANNELS] = [1.414, 1.414, 1.414];
const MIN_THIN_SPOT_LIFT_EV: f32 = 1.00;
const MIN_MED_SPOT_LIFT_EV: f32 = 0.25;
const MAX_GLINT_FALSE_LIFT_RATIO: f32 = 1.05;
const MAX_THIN_SPOT_SKY_HALO_PCT: f32 = 1.50;
const PERCENT_SCALE_F32: f32 = 100.0;

const XPAN_W: u32 = 3_000;
const XPAN_H: u32 = 1_107;
const XPAN_ISO: u32 = 800;
const XPAN_SHADOW_LIFT: f32 = 0.65;
const XPAN_HIGHLIGHT_RECOVERY: f32 = 0.35;
const XPAN_LTM_STRENGTH: f32 = 0.45;
const XPAN_SPLIT_X: usize = 1_500;

const SUNSET_CORPUS_REL: &str = "../../../../captures/raw_corpus/playraw_sunset_portrait_rw2.rw2";
const SUNSET_PREVIEW_MAX_EDGE: u32 = 640;
const SUNSET_SHADOW_LIFT: f32 = 0.65;
const SUNSET_HIGHLIGHT_RECOVERY: f32 = 0.45;
const SUNSET_LTM_STRENGTH: f32 = 0.55;
const SUNSET_DEEP_SHADOW_DIVISOR: usize = 5;
const SUNSET_FG_ZONE_NUM: usize = 9;
const SUNSET_ZONE_DENOM: usize = 20;
const MIN_SUNSET_DEEP_SHADOW_LIFT_LSB: f64 = 6.0;
const MIN_SUNSET_FG_SHADOW_LIFT_LSB: f64 = 15.0;
const MAX_SUNSET_CLIP_INCREASE_PCT: f64 = 0.50;
const SUNSET_CLIP_THRESHOLD_U8: u8 = 253;
const PERCENT_SCALE: f64 = 100.0;

const HL_DUAL_W: usize = 112;
const HL_DUAL_H: usize = 72;
const HL_PATCH_SIZE: usize = 24;
const HL_WARM_X0: usize = 16;
const HL_COOL_X0: usize = 72;
const HL_PATCH_Y0: usize = 24;
const HL_GRAD_W: usize = 80;
const HL_GRAD_H: usize = 64;
const HL_GRAD_X0: usize = 28;
const HL_GRAD_Y0: usize = 20;
const HL_GRAD_MARGIN: f32 = 12.0;
const HL_GRAD_MIN_WARM_RB: f32 = 1.25;
const HL_GRAD_MAX_COOL_RB: f32 = 0.80;
const HL_WB_GAINS: [f32; RGB_CHANNELS] = [1.80, 1.00, 1.50];
const HL_BLACK_LEVEL: f32 = 64.0;
const HL_WHITE_LEVEL: f32 = 65_535.0;
const HL_WARM_SKY_RGB: [f32; RGB_CHANNELS] = [1.38, 0.85, 0.36];
const HL_COOL_SKY_RGB: [f32; RGB_CHANNELS] = [0.38, 0.85, 1.24];
const HL_CLIP_BOOST_2CH: f32 = 2.05;
const HL_CLIP_BOOST_GRAD: f32 = 1.80;
const HL_MIN_WARM_OVERCLIP_R: f32 = 2.15;
const HL_MIN_COOL_OVERCLIP_B: f32 = 1.95;
const HL_MIN_WARM_RB_RATIO: f32 = 1.35;
const HL_MIN_COOL_BR_RATIO: f32 = 1.35;
const HL_MAX_MAGENTA_DIP_FRAC: f32 = 0.92;
const HL_DEEP_OFFSETS: [usize; 3] = [6, 8, 10];
const HL_GRAD_SAMPLE_XS: [usize; 5] = [30, 34, 38, 42, 46];
const HL_CATCHLIGHT_W: usize = 48;
const HL_CATCHLIGHT_H: usize = 40;
const HL_CATCHLIGHT_IRIS_DN: u16 = 1_400;
const HL_CATCHLIGHT_CLIP_DN: u16 = 65_535;
const HL_CATCHLIGHT_WB: [f32; RGB_CHANNELS] = [2.15, 1.00, 1.72];
const HL_CATCHLIGHT_MAX_REL_CHROMA: f32 = 0.12;
const HL_CATCHLIGHT_MIN_LUMA: f32 = 0.70;
const LUMA_EPS: f32 = 1.0e-6;

fn rec2020_luma(rgb: [f32; RGB_CHANNELS]) -> f32 {
    REC2020_LUMA_R * rgb[0] + REC2020_LUMA_G * rgb[1] + REC2020_LUMA_B * rgb[2]
}

fn rel_chroma_spread(rgb: [f32; RGB_CHANNELS]) -> f32 {
    let hi = rgb[0].max(rgb[1]).max(rgb[2]);
    let lo = rgb[0].min(rgb[1]).min(rgb[2]);
    (hi - lo) / rec2020_luma(rgb).max(LUMA_EPS)
}

fn max_f32_plane_diff(a: &[[f32; RGB_CHANNELS]], b: &[[f32; RGB_CHANNELS]]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .flatten()
        .zip(b.iter().flatten())
        .map(|(&x, &y)| (x - y).abs())
        .fold(0.0_f32, f32::max)
}

fn max_u8_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b.iter())
        .map(|(&x, &y)| x.abs_diff(y))
        .max()
        .unwrap_or(0)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 65535.0] rounded f32 fits in u16"
)]
fn encode_bayer_u16(
    w: usize,
    h: usize,
    cfa: BayerCfa,
    wb: [f32; RGB_CHANNELS],
    scene_fn: impl Fn(usize, usize) -> [f32; RGB_CHANNELS],
) -> Vec<u16> {
    let span = HL_WHITE_LEVEL - HL_BLACK_LEVEL;
    let mut raw = vec![0_u16; w * h];
    for y in 0..h {
        let yu = u32::try_from(y).expect("row fits u32");
        for x in 0..w {
            let xu = u32::try_from(x).expect("col fits u32");
            let rgb = scene_fn(x, y);
            let ch = match cfa.color_at(yu, xu) {
                CfaColor::Red => rgb[0] / wb[0],
                CfaColor::Green => rgb[1] / wb[1],
                CfaColor::Blue => rgb[2] / wb[2],
            };
            let dn = (HL_BLACK_LEVEL + ch.clamp(0.0, 1.0) * span)
                .round()
                .clamp(0.0, HL_WHITE_LEVEL);
            raw[y * w + x] = dn as u16;
        }
    }
    raw
}

fn sample_quad_rgb(
    cfa_f32: &[f32],
    w: usize,
    cfa: BayerCfa,
    qx: usize,
    qy: usize,
) -> [f32; RGB_CHANNELS] {
    let bx = qx & !1;
    let by = qy & !1;
    let mut sums = [0.0_f32; RGB_CHANNELS];
    let mut cnts = [0.0_f32; RGB_CHANNELS];
    for dy in 0..2 {
        let y = by + dy;
        let yu = u32::try_from(y).expect("y fits u32");
        for dx in 0..2 {
            let x = bx + dx;
            let xu = u32::try_from(x).expect("x fits u32");
            let idx = match cfa.color_at(yu, xu) {
                CfaColor::Red => 0,
                CfaColor::Green => 1,
                CfaColor::Blue => 2,
            };
            sums[idx] += cfa_f32[y * w + x];
            cnts[idx] += 1.0;
        }
    }
    [
        sums[0] / cnts[0].max(1.0),
        sums[1] / cnts[1].max(1.0),
        sums[2] / cnts[2].max(1.0),
    ]
}

#[test]
fn s74_2b_tone_eq_neutral_identity_zero_diff() {
    let neutral = FilmRecipe {
        is_raw: RecipeInputDomain::Raw,
        shadow_lift: 0.0,
        highlight_rolloff: 0.0,
        local_tonemap_strength: 0.0,
        clarity: 0.0,
        halation_amount: 0.0,
        ..FilmRecipe::default()
    };
    assert!(!MultiscalePyramidConfig::has_active_stages(&neutral));

    let (w, h) = (ODD_W as usize, ODD_H as usize);
    let plane: Vec<[f32; RGB_CHANNELS]> = (0..(w * h))
        .map(|i| {
            if (i % w) < STEP_SPLIT_X {
                BACKLIT_DARK_RGB
            } else {
                BACKLIT_SKY_RGB
            }
        })
        .collect();
    let cfg = MultiscalePyramidConfig::from_recipe(&neutral, (ODD_W, ODD_H), None, None, true);
    assert!(!cfg.is_active());
    let cpu_out = apply_multiscale_pyramid_cpu(&plane, ODD_W, ODD_H, &cfg);
    assert_eq!(cpu_out, plane, "neutral CPU Tone Equalizer must be 0-diff");

    if let Some((dev, _)) = shared_compute_device() {
        let pipe = FilmicComputePipeline::new(dev).expect("FilmicComputePipeline::new");
        let gpu_out = pipe
            .apply_multiscale_pyramid_f32(&plane, ODD_W, ODD_H, &cfg)
            .expect("GPU neutral pyramid");
        assert_eq!(gpu_out, plane, "neutral GPU Tone Equalizer must be 0-diff");
    }

    // Neutral film stocks (Standard, Golden200) must leave pyramid inactive.
    for stock in [FilmStockId::Standard, FilmStockId::Golden200] {
        let mut stock_rec = preset_for_stock(stock).recipe.for_raw_input();
        stock_rec.grain_amount = 0.0;
        assert!(
            !MultiscalePyramidConfig::has_active_stages(&stock_rec)
                || stock_rec.clarity.abs() > 0.0
                || stock_rec.halation_amount > 0.0
        );
    }
}

fn assert_step_edge_anti_halo(
    label: &str,
    plane: &[[f32; RGB_CHANNELS]],
    recipe: &FilmRecipe,
    pipe: Option<&FilmicComputePipeline>,
    backend: &str,
) {
    let (w, h) = (ODD_W as usize, ODD_H as usize);
    let cfg = MultiscalePyramidConfig::from_recipe(recipe, (ODD_W, ODD_H), None, None, true);
    assert!(cfg.is_active(), "{label}: Tone Equalizer must be active");

    let cpu_out = apply_multiscale_pyramid_cpu(plane, ODD_W, ODD_H, &cfg);
    let mid_row = &cpu_out[(h / 2) * w..(h / 2 + 1) * w];
    let dark_in_y = rec2020_luma(BACKLIT_DARK_RGB);
    let sky_in_y = rec2020_luma(BACKLIT_SKY_RGB);
    let dark_far = rec2020_luma(mid_row[STEP_SAMPLE_MARGIN]);
    let sky_far = rec2020_luma(mid_row[w - STEP_SAMPLE_MARGIN]);
    let dark_lift_ev = (dark_far / dark_in_y).log2();
    assert!(
        dark_lift_ev >= MIN_DARK_LIFT_EV,
        "{label}: expected dark shadow lift >= +{MIN_DARK_LIFT_EV:.2} EV, got {dark_lift_ev:+.3} EV"
    );
    assert!(
        sky_far <= sky_in_y + MAX_LINEAR_PARITY_DIFF,
        "{label}: bright sky must not blow upward: {sky_far:.5} vs {sky_in_y:.5}"
    );

    let dark_halo_pct = mid_row[..STEP_SPLIT_X]
        .iter()
        .map(|&px| ((rec2020_luma(px) - dark_far).abs() / dark_far) * PERCENT_SCALE_F32)
        .fold(0.0_f32, f32::max);
    let bright_halo_pct = mid_row[STEP_SPLIT_X..]
        .iter()
        .map(|&px| ((rec2020_luma(px) - sky_far).abs() / sky_far) * PERCENT_SCALE_F32)
        .fold(0.0_f32, f32::max);
    assert!(
        dark_halo_pct < MAX_STEP_HALO_PCT && bright_halo_pct < MAX_STEP_HALO_PCT,
        "{label}: 4-stop backlit edge halo exceeded {MAX_STEP_HALO_PCT:.2}%: dark_halo={dark_halo_pct:.3}%, bright_halo={bright_halo_pct:.3}%"
    );

    if let Some(pipeline) = pipe {
        let gpu_out = pipeline
            .apply_multiscale_pyramid_f32(plane, ODD_W, ODD_H, &cfg)
            .expect("GPU apply_multiscale_pyramid_f32");
        let f32_diff = max_f32_plane_diff(&cpu_out, &gpu_out);
        assert!(
            f32_diff < MAX_LINEAR_PARITY_DIFF,
            "{label} ({backend}): linear GPU vs CPU diff {f32_diff:.6} >= {MAX_LINEAR_PARITY_DIFF}"
        );

        let gpu_srgb = pipeline
            .process_scene_rec2020_plane_with_noise(plane, ODD_W, ODD_H, recipe, None, None)
            .expect("GPU process_scene_rec2020_plane_with_noise");
        let cpu_srgb = cpu_grade_scene_rec2020_plane_owned_with_noise_reference(
            plane.to_vec(),
            ODD_W,
            ODD_H,
            recipe,
            None,
            None,
        );
        let lsb_diff = max_u8_diff(&gpu_srgb, &cpu_srgb);
        assert!(
            lsb_diff <= MAX_SRGB_PARITY_LSB,
            "{label} ({backend}): sRGB GPU vs CPU diff {lsb_diff} > {MAX_SRGB_PARITY_LSB} LSB"
        );
    }
}

fn assert_deep_shadow_chroma_safety_and_skin_preservation() {
    let chroma_rec = FilmRecipe {
        is_raw: RecipeInputDomain::Raw,
        shadow_lift: CHROMA_TEST_SHADOW_LIFT,
        local_tonemap_strength: TONE_EQ_LTM_STRENGTH,
        ..FilmRecipe::default()
    };
    let chroma_cfg =
        MultiscalePyramidConfig::from_recipe(&chroma_rec, (CHROMA_W, CHROMA_H), None, None, true);
    let deep_plane = vec![DEEP_SHADOW_COLOR_RGB; (CHROMA_W * CHROMA_H) as usize];
    let deep_out = apply_multiscale_pyramid_cpu(&deep_plane, CHROMA_W, CHROMA_H, &chroma_cfg);
    let deep_ctr = deep_out[((CHROMA_H / 2) * CHROMA_W + (CHROMA_W / 2)) as usize];
    assert!(
        rel_chroma_spread(deep_ctr)
            < rel_chroma_spread(DEEP_SHADOW_COLOR_RGB) * MAX_DEEP_SHADOW_CHROMA_RETENTION,
        "deep lifted shadow must apply subtle chroma safety roll-off: before={:.4}, after={:.4}",
        rel_chroma_spread(DEEP_SHADOW_COLOR_RGB),
        rel_chroma_spread(deep_ctr)
    );
    let skin_plane = vec![MID_SKIN_RGB; (CHROMA_W * CHROMA_H) as usize];
    let skin_out = apply_multiscale_pyramid_cpu(&skin_plane, CHROMA_W, CHROMA_H, &chroma_cfg);
    let skin_ctr = skin_out[((CHROMA_H / 2) * CHROMA_W + (CHROMA_W / 2)) as usize];
    assert!(
        rel_chroma_spread(skin_ctr) >= rel_chroma_spread(MID_SKIN_RGB) * MIN_SKIN_CHROMA_RETENTION,
        "mid-tone skin chromaticity must stay intact: before={:.4}, after={:.4}",
        rel_chroma_spread(MID_SKIN_RGB),
        rel_chroma_spread(skin_ctr)
    );
}

fn assert_xpan_mobile_tiling_tone_eq_parity(pipeline: &FilmicComputePipeline, backend: &str) {
    const XPAN_FORCED_32MIB_TILE_BYTES: u64 = 32 * 1024 * 1024;
    let mut xpan_plane = vec![BACKLIT_DARK_RGB; (XPAN_W as usize) * (XPAN_H as usize)];
    for y in 0..(XPAN_H as usize) {
        let row = &mut xpan_plane[y * (XPAN_W as usize)..(y + 1) * (XPAN_W as usize)];
        for px in row.iter_mut().skip(XPAN_SPLIT_X) {
            *px = BACKLIT_SKY_RGB;
        }
    }
    let xpan_rec = FilmRecipe {
        is_raw: RecipeInputDomain::Raw,
        iso: XPAN_ISO,
        grain_amount: 0.0,
        shadow_lift: XPAN_SHADOW_LIFT,
        highlight_rolloff: XPAN_HIGHLIGHT_RECOVERY,
        local_tonemap_strength: XPAN_LTM_STRENGTH,
        ..FilmRecipe::default()
    };
    let nm = Some(DngNoiseModel::from_iso(XPAN_ISO));
    let untiled = pipeline
        .process_scene_rec2020_with_vst_and_noise_with_limit(
            &xpan_plane,
            (XPAN_W, XPAN_H),
            &xpan_rec,
            None,
            nm,
            (
                WaveletScaleMode::Full5Scale,
                DESKTOP_MAX_STORAGE_BUFFER_BINDING_SIZE,
            ),
        )
        .expect("untiled 3000x1107 Tone Equalizer");
    let tiled = pipeline
        .process_scene_rec2020_with_vst_and_noise_with_limit(
            &xpan_plane,
            (XPAN_W, XPAN_H),
            &xpan_rec,
            None,
            nm,
            (WaveletScaleMode::Full5Scale, XPAN_FORCED_32MIB_TILE_BYTES),
        )
        .expect("mobile-tiled 3000x1107 Tone Equalizer");
    let tile_diff = max_u8_diff(&untiled, &tiled);
    assert!(
        tile_diff <= MAX_SRGB_PARITY_LSB,
        "{backend} 3000x1107 mobile 32 MiB Tone Equalizer tiled vs untiled diff {tile_diff} > {MAX_SRGB_PARITY_LSB}"
    );
}

#[test]
fn s74_2b_tone_eq_backlit_4stop_step_anti_halo_chroma_safety_and_tiling_parity() {
    let (w, h) = (ODD_W as usize, ODD_H as usize);
    let step_plane: Vec<[f32; RGB_CHANNELS]> = (0..(w * h))
        .map(|i| {
            if (i % w) < STEP_SPLIT_X {
                BACKLIT_DARK_RGB
            } else {
                BACKLIT_SKY_RGB
            }
        })
        .collect();

    let gpu_ctx = shared_compute_device()
        .map(|(dev, name)| (FilmicComputePipeline::new(dev).expect("pipeline"), name));
    let pipe_ref = gpu_ctx.as_ref().map(|(p, _)| p);
    let backend = gpu_ctx.as_ref().map_or("CPU-only", |(_, n)| *n);

    let full_tone_eq_recipe = FilmRecipe {
        is_raw: RecipeInputDomain::Raw,
        smart_awb: false,
        smart_exposure: false,
        grain_amount: 0.0,
        shadow_lift: TONE_EQ_SHADOW_LIFT,
        highlight_rolloff: TONE_EQ_HIGHLIGHT_RECOVERY,
        local_tonemap_strength: TONE_EQ_LTM_STRENGTH,
        ..FilmRecipe::default()
    };
    assert_step_edge_anti_halo(
        "full_tone_eq_4stop",
        &step_plane,
        &full_tone_eq_recipe,
        pipe_ref,
        backend,
    );

    let shadows_only_recipe = FilmRecipe {
        is_raw: RecipeInputDomain::Raw,
        smart_awb: false,
        smart_exposure: false,
        grain_amount: 0.0,
        shadow_lift: TONE_EQ_SHADOW_LIFT,
        highlight_rolloff: 0.0,
        local_tonemap_strength: 0.0,
        ..FilmRecipe::default()
    };
    assert_step_edge_anti_halo(
        "shadows_only_4stop",
        &step_plane,
        &shadows_only_recipe,
        pipe_ref,
        backend,
    );

    assert_deep_shadow_chroma_safety_and_skin_preservation();
    if let Some(pipeline) = pipe_ref {
        assert_xpan_mobile_tiling_tone_eq_parity(pipeline, backend);
    }
}

fn assert_pyramid_gpu_cpu_parity(
    label: &str,
    plane: &[[f32; RGB_CHANNELS]],
    (w, h): (u32, u32),
    recipe: &FilmRecipe,
    cfg: &MultiscalePyramidConfig,
    cpu_out: &[[f32; RGB_CHANNELS]],
) {
    if let Some((dev, backend)) = shared_compute_device() {
        let pipe = FilmicComputePipeline::new(dev).expect("FilmicComputePipeline::new");
        let gpu_out = pipe
            .apply_multiscale_pyramid_f32(plane, w, h, cfg)
            .expect("GPU edge-stop pyramid");
        let f32_diff = max_f32_plane_diff(cpu_out, &gpu_out);
        assert!(
            f32_diff < MAX_LINEAR_PARITY_DIFF,
            "{label} ({backend}) linear GPU vs CPU diff {f32_diff:.6} >= {MAX_LINEAR_PARITY_DIFF}"
        );
        let gpu_srgb = pipe
            .process_scene_rec2020_plane_with_noise(plane, w, h, recipe, None, None)
            .expect("GPU edge-stop sRGB");
        let cpu_srgb = cpu_grade_scene_rec2020_plane_owned_with_noise_reference(
            plane.to_vec(),
            w,
            h,
            recipe,
            None,
            None,
        );
        let lsb_diff = max_u8_diff(&gpu_srgb, &cpu_srgb);
        assert!(
            lsb_diff <= MAX_SRGB_PARITY_LSB,
            "{label} ({backend}) sRGB GPU vs CPU diff {lsb_diff} > {MAX_SRGB_PARITY_LSB} LSB"
        );
    }
}

fn assert_backlit_shadow_pinpoint_glint_edge_stop(
    recipe: &FilmRecipe,
    cfg: &MultiscalePyramidConfig,
) {
    let (w, h) = (ODD_W as usize, ODD_H as usize);
    let glint_plane: Vec<[f32; RGB_CHANNELS]> = (0..h)
        .flat_map(|y| {
            (0..w).map(move |x| {
                if x < STEP_SPLIT_X {
                    GLINT_SKY_RGB
                } else if x == GLINT_PX_X && y == GLINT_PX_Y {
                    GLINT_SPECULAR_RGB
                } else {
                    GLINT_SHADOW_RGB
                }
            })
        })
        .collect();
    let glint_cpu = apply_multiscale_pyramid_cpu(&glint_plane, ODD_W, ODD_H, cfg);
    let glint_out_y = rec2020_luma(glint_cpu[GLINT_PX_Y * w + GLINT_PX_X]);
    let glint_in_y = rec2020_luma(GLINT_SPECULAR_RGB);
    assert!(
        glint_out_y <= glint_in_y * MAX_GLINT_FALSE_LIFT_RATIO,
        "pinpoint HDR glint in backlit shadow was falsely lifted (edge_stop_weight bleed): out={glint_out_y:.4} vs in={glint_in_y:.4}"
    );
    assert_pyramid_gpu_cpu_parity(
        "backlit_shadow_pinpoint_glint",
        &glint_plane,
        (ODD_W, ODD_H),
        recipe,
        cfg,
        &glint_cpu,
    );
}

#[test]
fn s74_2b_tone_eq_thin_bar_and_medium_contrast_edge_stop_anti_halo_and_gpu_parity() {
    let (w, h) = (ODD_W as usize, ODD_H as usize);
    let thin_cols = THIN_SPOT_X0..(THIN_SPOT_X0 + THIN_SPOT_SIZE_PX);
    let thin_rows = THIN_SPOT_Y0..(THIN_SPOT_Y0 + THIN_SPOT_SIZE_PX);
    let med_cols = MED_SPOT_X0..(MED_SPOT_X0 + MED_SPOT_SIZE_PX);
    let med_rows = MED_SPOT_Y0..(MED_SPOT_Y0 + MED_SPOT_SIZE_PX);
    let backlit_plane: Vec<[f32; RGB_CHANNELS]> = (0..h)
        .flat_map(|y| {
            let tc = thin_cols.clone();
            let tr = thin_rows.clone();
            let mc = med_cols.clone();
            let mr = med_rows.clone();
            (0..w).map(move |x| {
                if tc.contains(&x) && tr.contains(&y) {
                    BACKLIT_DARK_RGB
                } else if mc.contains(&x) && mr.contains(&y) {
                    MED_SPOT_DARK_RGB
                } else {
                    BACKLIT_SKY_RGB
                }
            })
        })
        .collect();
    let recipe = FilmRecipe {
        is_raw: RecipeInputDomain::Raw,
        smart_awb: false,
        smart_exposure: false,
        grain_amount: 0.0,
        shadow_lift: TONE_EQ_SHADOW_LIFT,
        highlight_rolloff: TONE_EQ_HIGHLIGHT_RECOVERY,
        local_tonemap_strength: TONE_EQ_LTM_STRENGTH,
        ..FilmRecipe::default()
    };
    let cfg = MultiscalePyramidConfig::from_recipe(&recipe, (ODD_W, ODD_H), None, None, true);
    let cpu_out = apply_multiscale_pyramid_cpu(&backlit_plane, ODD_W, ODD_H, &cfg);

    let thin_center = (
        THIN_SPOT_X0 + THIN_SPOT_SIZE_PX / 2,
        THIN_SPOT_Y0 + THIN_SPOT_SIZE_PX / 2,
    );
    let med_center = (
        MED_SPOT_X0 + MED_SPOT_SIZE_PX / 2,
        MED_SPOT_Y0 + MED_SPOT_SIZE_PX / 2,
    );
    let thin_lift_ev = (rec2020_luma(cpu_out[thin_center.1 * w + thin_center.0])
        / rec2020_luma(BACKLIT_DARK_RGB))
    .log2();
    let med_lift_ev = (rec2020_luma(cpu_out[med_center.1 * w + med_center.0])
        / rec2020_luma(MED_SPOT_DARK_RGB))
    .log2();
    assert!(
        thin_lift_ev >= MIN_THIN_SPOT_LIFT_EV,
        "4x4 backlit silhouette lift collapsed (edge_stop_weight bleed): {thin_lift_ev:+.3} EV < +{MIN_THIN_SPOT_LIFT_EV:.2} EV"
    );
    assert!(
        med_lift_ev >= MIN_MED_SPOT_LIFT_EV,
        "6x6 2-stop silhouette lift collapsed: {med_lift_ev:+.3} EV < +{MIN_MED_SPOT_LIFT_EV:.2} EV"
    );

    let sky_far = rec2020_luma(cpu_out[STEP_SAMPLE_MARGIN * w + STEP_SAMPLE_MARGIN]);
    for (sx, sy) in [
        (THIN_SPOT_X0 - 1, thin_center.1),
        (THIN_SPOT_X0 + THIN_SPOT_SIZE_PX, thin_center.1),
        (MED_SPOT_X0 - 1, med_center.1),
        (MED_SPOT_X0 + MED_SPOT_SIZE_PX, med_center.1),
    ] {
        let halo_pct =
            ((rec2020_luma(cpu_out[sy * w + sx]) - sky_far).abs() / sky_far) * PERCENT_SCALE_F32;
        assert!(
            halo_pct < MAX_THIN_SPOT_SKY_HALO_PCT,
            "sky halo adjacent to 2D silhouette at ({sx},{sy}) exceeded {MAX_THIN_SPOT_SKY_HALO_PCT:.2}%: {halo_pct:.3}%"
        );
    }
    assert_pyramid_gpu_cpu_parity(
        "backlit_2d_silhouettes",
        &backlit_plane,
        (ODD_W, ODD_H),
        &recipe,
        &cfg,
        &cpu_out,
    );

    // Second test: pinpoint HDR specular catchlight in the shadow transition zone beside a
    // backlit skyline (partial coarse EIGF `a` on the left, flat shadow on the right) where
    // `edge_stop_weight` actively rejects flat-shadow cross-edge bleed.
    assert_backlit_shadow_pinpoint_glint_edge_stop(&recipe, &cfg);
}

fn srgb_luma_f64([red, green, blue]: [u8; RGB_CHANNELS]) -> f64 {
    f64::from(LUMA_R) * f64::from(red)
        + f64::from(LUMA_G) * f64::from(green)
        + f64::from(LUMA_B) * f64::from(blue)
}

fn mean_zone_luma(sorted_base: &[(f64, usize)], graded_px: &[[u8; RGB_CHANNELS]]) -> (f64, f64) {
    let mut base_sum = 0.0_f64;
    let mut eq_sum = 0.0_f64;
    for &(y_b, idx) in sorted_base {
        base_sum += y_b;
        eq_sum += srgb_luma_f64(graded_px[idx]);
    }
    let denom = f64::from(u32::try_from(sorted_base.len()).unwrap_or(1));
    (base_sum / denom, eq_sum / denom)
}

fn white_clip_pct(pixels: &[[u8; RGB_CHANNELS]]) -> f64 {
    let clipped = pixels
        .iter()
        .filter(|&&[red, green, blue]| {
            red >= SUNSET_CLIP_THRESHOLD_U8
                && green >= SUNSET_CLIP_THRESHOLD_U8
                && blue >= SUNSET_CLIP_THRESHOLD_U8
        })
        .count();
    PERCENT_SCALE * f64::from(u32::try_from(clipped).unwrap_or(0))
        / f64::from(u32::try_from(pixels.len()).unwrap_or(1))
}

#[test]
fn s74_2b_real_backlit_sunset_portrait_rw2_recovery_and_gpu_parity() {
    let raw_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(SUNSET_CORPUS_REL);
    if !raw_path.is_file() {
        return;
    }
    let raw_bytes = fs::read(&raw_path).expect("read playraw_sunset_portrait_rw2.rw2");
    let decoded =
        decode_raw_preview_plane(&raw_bytes, &FilmRecipe::default(), SUNSET_PREVIEW_MAX_EDGE)
            .expect("decode playraw_sunset_portrait_rw2.rw2");
    drop(raw_bytes);
    assert_eq!(decoded.domain, RawPreviewPlaneDomain::SceneLinearRec2020);
    let (img_w, img_h) = (decoded.size.width, decoded.size.height);

    let mut base_rec = preset_for_stock(FilmStockId::Standard)
        .recipe
        .for_raw_input();
    base_rec.film_stock = Some(FilmStockId::Standard);
    base_rec.grain_amount = 0.0;

    let mut eq_rec = base_rec.clone();
    eq_rec.shadow_lift = SUNSET_SHADOW_LIFT;
    eq_rec.highlight_rolloff = SUNSET_HIGHLIGHT_RECOVERY;
    eq_rec.local_tonemap_strength = SUNSET_LTM_STRENGTH;

    let base_cpu = cpu_grade_scene_rec2020_plane_with_noise_reference(
        &decoded.plane,
        img_w,
        img_h,
        &base_rec,
        Some(FilmStockId::Standard),
        decoded.dng_noise,
    );
    let cpu_graded = cpu_grade_scene_rec2020_plane_with_noise_reference(
        &decoded.plane,
        img_w,
        img_h,
        &eq_rec,
        Some(FilmStockId::Standard),
        decoded.dng_noise,
    );

    let (device, backend) = shared_compute_device().expect("host GPU required for sunset RAW test");
    let pipeline = FilmicComputePipeline::new(device).expect("FilmicComputePipeline::new");
    let gpu_graded = pipeline
        .process_scene_rec2020_plane_with_noise(
            &decoded.plane,
            img_w,
            img_h,
            &eq_rec,
            None,
            decoded.dng_noise,
        )
        .expect("GPU grade playraw_sunset_portrait_rw2.rw2");

    let gpu_cpu_max = max_u8_diff(&gpu_graded, &cpu_graded);
    assert!(
        gpu_cpu_max <= MAX_SRGB_PARITY_LSB,
        "{backend} playraw_sunset_portrait_rw2.rw2 Tone Equalizer GPU vs CPU max diff {gpu_cpu_max} > {MAX_SRGB_PARITY_LSB} LSB"
    );

    let n_px = (img_w as usize) * (img_h as usize);
    let mut base_lumas: Vec<(f64, usize)> = base_cpu
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .enumerate()
        .map(|(i, &px)| (srgb_luma_f64(px), i))
        .collect();
    base_lumas.sort_by(|a, b| a.0.total_cmp(&b.0));

    let shadow_n = (n_px / SUNSET_DEEP_SHADOW_DIVISOR).max(1);
    let fg_end = ((n_px * SUNSET_FG_ZONE_NUM) / SUNSET_ZONE_DENOM)
        .max(shadow_n + 1)
        .min(n_px);
    let sky_start = n_px.saturating_sub((n_px / SUNSET_ZONE_DENOM).max(1));
    let eq_px = gpu_graded.as_chunks::<RGB_CHANNELS>().0;
    let base_px = base_cpu.as_chunks::<RGB_CHANNELS>().0;

    let (shadow_base_mean, shadow_eq_mean) = mean_zone_luma(&base_lumas[..shadow_n], eq_px);
    let (fg_base_mean, fg_eq_mean) = mean_zone_luma(&base_lumas[shadow_n..fg_end], eq_px);
    let (sky_base_mean, sky_eq_mean) = mean_zone_luma(&base_lumas[sky_start..], eq_px);
    let shadow_lift_lsb = shadow_eq_mean - shadow_base_mean;
    let fg_lift_lsb = fg_eq_mean - fg_base_mean;
    let base_clip = white_clip_pct(base_px);
    let eq_clip = white_clip_pct(eq_px);

    eprintln!(
        "  playraw_sunset_portrait_rw2.rw2 [{backend}]: deep_shadows {shadow_base_mean:.2}->{shadow_eq_mean:.2} (+{shadow_lift_lsb:.2} LSB), fg_shadows {fg_base_mean:.2}->{fg_eq_mean:.2} (+{fg_lift_lsb:.2} LSB), sky {sky_base_mean:.2}->{sky_eq_mean:.2}, clip {base_clip:.3}%->{eq_clip:.3}%, GPU<->CPU max={gpu_cpu_max} LSB"
    );

    assert!(
        shadow_lift_lsb >= MIN_SUNSET_DEEP_SHADOW_LIFT_LSB,
        "backlit deep shadow lift {shadow_lift_lsb:.2} LSB < {MIN_SUNSET_DEEP_SHADOW_LIFT_LSB} (base={shadow_base_mean:.2}, eq={shadow_eq_mean:.2})"
    );
    assert!(
        fg_lift_lsb >= MIN_SUNSET_FG_SHADOW_LIFT_LSB,
        "backlit foreground shadow lift {fg_lift_lsb:.2} LSB < {MIN_SUNSET_FG_SHADOW_LIFT_LSB} (base={fg_base_mean:.2}, eq={fg_eq_mean:.2})"
    );
    assert!(
        sky_eq_mean <= sky_base_mean,
        "sunset sky must not blow upward under backlit Tone Equalizer: base={sky_base_mean:.2}, eq={sky_eq_mean:.2}"
    );
    assert!(
        eq_clip <= base_clip + MAX_SUNSET_CLIP_INCREASE_PCT,
        "sunset sky highlight clipping jumped: base={base_clip:.3}%, eq={eq_clip:.3}%"
    );
}

fn assert_dual_24x24_hlrecon_for_cfa(
    pipeline: &FilmicComputePipeline,
    backend: &str,
    cfa: BayerCfa,
) {
    let dual_raw = encode_bayer_u16(HL_DUAL_W, HL_DUAL_H, cfa, HL_WB_GAINS, |x, y| {
        let base = if x < HL_DUAL_W / 2 {
            HL_WARM_SKY_RGB
        } else {
            HL_COOL_SKY_RGB
        };
        let in_warm = (HL_WARM_X0..HL_WARM_X0 + HL_PATCH_SIZE).contains(&x)
            && (HL_PATCH_Y0..HL_PATCH_Y0 + HL_PATCH_SIZE).contains(&y);
        let in_cool = (HL_COOL_X0..HL_COOL_X0 + HL_PATCH_SIZE).contains(&x)
            && (HL_PATCH_Y0..HL_PATCH_Y0 + HL_PATCH_SIZE).contains(&y);
        let boost = if in_warm || in_cool {
            HL_CLIP_BOOST_2CH
        } else {
            1.0
        };
        [base[0] * boost, base[1] * boost, base[2] * boost]
    });
    let dual_cfg = BayerPrepareHlreconConfig {
        width: HL_DUAL_W,
        height: HL_DUAL_H,
        cfa,
        phase_black_levels: [HL_BLACK_LEVEL; CFA_CHANNELS],
        phase_white_levels: [HL_WHITE_LEVEL; CFA_CHANNELS],
        wb_gains_rgb: HL_WB_GAINS,
        kappa_rgb: [1.0; RGB_CHANNELS],
        opcode_list_2: &[],
        hot_pixel_filter: true,
        highlight_recon: true,
    };
    let cpu_dual = cpu_prepare_and_hlrecon_bayer(&dual_cfg, &dual_raw);
    let gpu_dual = pipeline
        .prepare_and_hlrecon_bayer(&dual_cfg, &dual_raw)
        .expect("GPU prepare_and_hlrecon_bayer dual 24x24");
    let max_dual_diff = cpu_dual
        .iter()
        .zip(&gpu_dual)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_dual_diff < MAX_LINEAR_PARITY_DIFF,
        "{backend} ({cfa:?}) dual 24x24 hlrecon GPU vs CPU diff {max_dual_diff:.6} >= {MAX_LINEAR_PARITY_DIFF}"
    );

    let cy = HL_PATCH_Y0 + HL_PATCH_SIZE / 2;
    for depth in HL_DEEP_OFFSETS {
        let warm_px = sample_quad_rgb(&gpu_dual, HL_DUAL_W, cfa, HL_WARM_X0 + depth, cy);
        let warm_rb_ratio = warm_px[0] / warm_px[2].max(LUMA_EPS);
        assert!(
            warm_px[0] > HL_MIN_WARM_OVERCLIP_R
                && warm_px[0] > warm_px[1]
                && warm_px[1] > warm_px[2]
                && warm_rb_ratio >= HL_MIN_WARM_RB_RATIO,
            "{cfa:?} warm 24x24 interior (depth={depth}px) failed golden recovery: rgb={warm_px:?}, R/B={warm_rb_ratio:.3}"
        );
        let min_rb_warm = warm_px[0].min(warm_px[2]);
        assert!(
            warm_px[1] >= min_rb_warm * HL_MAX_MAGENTA_DIP_FRAC,
            "{cfa:?} warm 24x24 interior (depth={depth}px) turned magenta: rgb={warm_px:?}"
        );

        let cool_px = sample_quad_rgb(&gpu_dual, HL_DUAL_W, cfa, HL_COOL_X0 + depth, cy);
        let cool_br_ratio = cool_px[2] / cool_px[0].max(LUMA_EPS);
        assert!(
            cool_px[2] > HL_MIN_COOL_OVERCLIP_B
                && cool_px[2] > cool_px[1]
                && cool_px[1] > cool_px[0]
                && cool_br_ratio >= HL_MIN_COOL_BR_RATIO,
            "{cfa:?} cool 24x24 interior (depth={depth}px) failed cool-blue recovery: rgb={cool_px:?}, B/R={cool_br_ratio:.3}"
        );
        let min_rb_cool = cool_px[0].min(cool_px[2]);
        assert!(
            cool_px[1] >= min_rb_cool * HL_MAX_MAGENTA_DIP_FRAC,
            "{cfa:?} cool 24x24 interior (depth={depth}px) turned magenta: rgb={cool_px:?}"
        );
    }
}

fn assert_gradient_24x24_hlrecon_for_cfa(
    pipeline: &FilmicComputePipeline,
    backend: &str,
    cfa: BayerCfa,
) {
    let grad_span =
        f32::from(u16::try_from(HL_GRAD_W).expect("grad width fits u16")) - 2.0 * HL_GRAD_MARGIN;
    let grad_raw = encode_bayer_u16(HL_GRAD_W, HL_GRAD_H, cfa, HL_WB_GAINS, |x, y| {
        let xf = f32::from(u16::try_from(x).unwrap_or(0));
        let u = ((xf - HL_GRAD_MARGIN) / grad_span).clamp(0.0, 1.0);
        let base = [
            HL_WARM_SKY_RGB[0] * (1.0 - u) + HL_COOL_SKY_RGB[0] * u,
            HL_WARM_SKY_RGB[1] * (1.0 - u) + HL_COOL_SKY_RGB[1] * u,
            HL_WARM_SKY_RGB[2] * (1.0 - u) + HL_COOL_SKY_RGB[2] * u,
        ];
        let in_patch = (HL_GRAD_X0..HL_GRAD_X0 + HL_PATCH_SIZE).contains(&x)
            && (HL_GRAD_Y0..HL_GRAD_Y0 + HL_PATCH_SIZE).contains(&y);
        let boost = if in_patch { HL_CLIP_BOOST_GRAD } else { 1.0 };
        [base[0] * boost, base[1] * boost, base[2] * boost]
    });
    let grad_cfg = BayerPrepareHlreconConfig {
        width: HL_GRAD_W,
        height: HL_GRAD_H,
        cfa,
        phase_black_levels: [HL_BLACK_LEVEL; CFA_CHANNELS],
        phase_white_levels: [HL_WHITE_LEVEL; CFA_CHANNELS],
        wb_gains_rgb: HL_WB_GAINS,
        kappa_rgb: [1.0; RGB_CHANNELS],
        opcode_list_2: &[],
        hot_pixel_filter: true,
        highlight_recon: true,
    };
    let cpu_grad = cpu_prepare_and_hlrecon_bayer(&grad_cfg, &grad_raw);
    let gpu_grad = pipeline
        .prepare_and_hlrecon_bayer(&grad_cfg, &grad_raw)
        .expect("GPU prepare_and_hlrecon_bayer gradient 24x24");
    let max_grad_diff = cpu_grad
        .iter()
        .zip(&gpu_grad)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_grad_diff < MAX_LINEAR_PARITY_DIFF,
        "{backend} ({cfa:?}) gradient 24x24 GPU vs CPU diff {max_grad_diff:.6} >= {MAX_LINEAR_PARITY_DIFF}"
    );

    let gcy = HL_GRAD_Y0 + HL_PATCH_SIZE / 2;
    let ratios: Vec<f32> = HL_GRAD_SAMPLE_XS
        .iter()
        .map(|&qx| {
            let rgb = sample_quad_rgb(&gpu_grad, HL_GRAD_W, cfa, qx, gcy);
            rgb[0] / rgb[2].max(LUMA_EPS)
        })
        .collect();
    for pair in ratios.windows(2) {
        assert!(
            pair[0] > pair[1],
            "{cfa:?} 24x24 gradient interior R/B must decrease monotonically warm->cool: {ratios:?}"
        );
    }
    assert!(
        ratios[0] > HL_GRAD_MIN_WARM_RB && ratios[ratios.len() - 1] < HL_GRAD_MAX_COOL_RB,
        "{cfa:?} 24x24 gradient interior failed warm-to-cool span: {ratios:?}"
    );
}

fn assert_pinpoint_eye_catchlight_neutrality(pipeline: &FilmicComputePipeline) {
    let mut iris_raw = vec![HL_CATCHLIGHT_IRIS_DN; HL_CATCHLIGHT_W * HL_CATCHLIGHT_H];
    let (cx, cy) = (HL_CATCHLIGHT_W / 2, HL_CATCHLIGHT_H / 2);
    for dy in -1_isize..=1 {
        for dx in -1_isize..=1 {
            let y = cy.saturating_add_signed(dy);
            let x = cx.saturating_add_signed(dx);
            iris_raw[y * HL_CATCHLIGHT_W + x] = HL_CATCHLIGHT_CLIP_DN;
        }
    }
    let iris_cfg = BayerPrepareHlreconConfig {
        width: HL_CATCHLIGHT_W,
        height: HL_CATCHLIGHT_H,
        cfa: BayerCfa::Rggb,
        phase_black_levels: [HL_BLACK_LEVEL; CFA_CHANNELS],
        phase_white_levels: [HL_WHITE_LEVEL; CFA_CHANNELS],
        wb_gains_rgb: HL_CATCHLIGHT_WB,
        kappa_rgb: [1.0; RGB_CHANNELS],
        opcode_list_2: &[],
        hot_pixel_filter: true,
        highlight_recon: true,
    };
    let developed_cfa = pipeline
        .prepare_and_hlrecon_bayer(&iris_cfg, &iris_raw)
        .expect("GPU catchlight prepare_hlrecon");
    let catch_rgb = cpu_rcd_demosaic_bayer_f32(
        &developed_cfa,
        &DemosaicRcdConfig::new(
            u32::try_from(HL_CATCHLIGHT_W).expect("w u32"),
            u32::try_from(HL_CATCHLIGHT_H).expect("h u32"),
            BayerCfa::Rggb,
        ),
    )
    .expect("RCD catchlight");
    let center = catch_rgb[cy * HL_CATCHLIGHT_W + cx];
    let peak = center[0].max(center[1]).max(center[2]).max(LUMA_EPS);
    let rel_chroma = (peak - center[0].min(center[1]).min(center[2])) / peak;
    assert!(
        rec2020_luma(center) >= HL_CATCHLIGHT_MIN_LUMA
            && rel_chroma <= HL_CATCHLIGHT_MAX_REL_CHROMA,
        "pinpoint eye catchlight must remain bright neutral white: rgb={center:?}, rel_chroma={rel_chroma:.4}"
    );
}

#[test]
fn s74_2b_hlrecon_wide_24x24_warm_cool_sky_chromaticity_and_all_cfa_gpu_parity() {
    let (device, backend) = shared_compute_device().expect("Vulkan or WGPU compute device");
    let pipeline = FilmicComputePipeline::new(device).expect("FilmicComputePipeline::new");

    for cfa in BayerCfa::ALL {
        assert_dual_24x24_hlrecon_for_cfa(&pipeline, backend, cfa);
        assert_gradient_24x24_hlrecon_for_cfa(&pipeline, backend, cfa);
    }
    assert_pinpoint_eye_catchlight_neutrality(&pipeline);
}
