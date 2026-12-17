//! Track S55.1 (`G-09`) comprehensive optical, algorithmic & GPU/SIMD parity verification suite:
//! 1. Same-Color `±2` DPC Fix (`apply_dpc_5x5`, `demosaic.tmpl.wgsl`, `demosaic_rcd.tmpl.wgsl`).
//! 2. Ratio Corrected Demosaicing (`RCD`) vs `MHC`: diagonal zipper reduction, `10×` specular
//!    zero-ringing, and `<= 1e-4` Mesa Lavapipe GPU parity across all 4 `BayerCfa` phases.
//! 3. High-ISO Dual `RCD + Wiener LMMSE` + `3×3` Scharr detail mask (`ISO 6400` vs `ISO 100`).
//! 4. 4-Iteration Clip-Safe Multiplicative Richardson-Lucy (`RL`) Capture Deconvolution (`sigma = 0.75 px`).
//! 5. End-to-End Capture & Darkroom Wiring (`develop_dng_bytes_with_format`,
//!    `develop_capture_file_with_delivery`, `process_scene_linear_bayer_with_noise`, 16-bit DNG roundtrip).

use filmic_engine::{
    constants::{DNG_PHOTOMETRIC_CFA, LUMA_B, LUMA_G, LUMA_R, RGB_CHANNELS},
    gpu_compute_kernels::FilmicComputePipeline,
    pipeline::{
        cfa::{BayerCfa, CfaColor},
        dng_opcode::DngNoiseModel,
        grading::shared_compute_device,
        raw::{
            CaptureDeconvConfig, DemosaicRcdConfig, DemosaicRcdRecipeExt, apply_dpc_5x5,
            cpu_mhc_demosaic_bayer_f32_unbounded, cpu_rcd_demosaic_bayer_f32,
            demosaic_rggb_u16_le_f32_with_recipe,
        },
    },
    recipe::FilmRecipe,
};

mod s55_deconv_and_e2e;

const U16_FULL_SCALE: f32 = 65_535.0;
const FLOAT_PARITY_TOLERANCE: f32 = 1.0e-4;
const CHROMATICITY_TOLERANCE: f32 = 2.0e-5;
const MAX_FUSED_GRADE_MEAN_LSB: f32 = 1.25;
const ARCHIVAL_QUALITY: u8 = 98;
const RATIONAL_SCALE_DENOM: u32 = 10_000;
const ILLUM_STD_A_CODE: u16 = 17;
const ILLUM_D65_CODE: u16 = 21;

const DPC_TEST_W: usize = 48;
const DPC_TEST_H: usize = 48;
const DPC_THRESH: f32 = 0.15;
const STAR_PEAK_RED: f32 = 0.92;
const STAR_PEAK_BLUE: f32 = 0.90;
const DARK_BG_GREEN: f32 = 0.04;
const DARK_BG_OTHER: f32 = 0.02;
const FOLIAGE_GREEN: f32 = 0.86;
const FOLIAGE_OTHER: f32 = 0.03;
const HOT_IMPULSE_VAL: f32 = 0.95;

const SPECULAR_LOW: f32 = 0.05;
const SPECULAR_HIGH: f32 = 10.0;
const SPECULAR_RING_TOL: f32 = 1.0e-4;
const RCD_EVEN_W: u32 = 64;
const RCD_EVEN_H: u32 = 48;
const RCD_ODD_W: u32 = 53;
const RCD_ODD_H: u32 = 37;

const DUAL_ISO_LOW: u32 = 100;
const DUAL_ISO_HIGH: u32 = 6_400;
const DUAL_FRAME_W: usize = 96;
const DUAL_FRAME_H: usize = 64;
const DUAL_SPLIT_X: usize = 48;
const MID_GREY: f32 = 0.18;
const BAR_LOW: f32 = 0.10;
const BAR_HIGH: f32 = 0.82;
const MAX_BAR_MTF_LOSS_FRAC: f32 = 0.02;
const DUAL_FLAT_RMSE_RATIO_CAP: f32 = 0.82;

const DECONV_W: usize = 96;
const DECONV_H: usize = 64;
const OLPF_TEST_SIGMA_PX: f32 = 0.75;
const EDGE_COL_SPLIT: usize = 24;
const SHADOW_Y_SPLIT: usize = 36;
const DISC_CENTER_X: f32 = 72.0;
const DISC_CENTER_Y: f32 = 24.0;
const DISC_RADIUS_PX: f32 = 6.0;
const DISC_SPECULAR_PEAK: f32 = 3.6;
const DISC_SKY_BG: f32 = 0.22;
const SHADOW_BASE_LINEAR: f32 = 0.025;
const MIN_MTF_SLOPE_GAIN: f32 = 1.18;

const E2E_DNG_W: u32 = 64;
const E2E_DNG_H: u32 = 48;
const ROUNDTRIP_W: u32 = 32;
const ROUNDTRIP_H: u32 = 24;

const PRNG_MULT: u64 = 6_364_136_223_846_793_005;
const PRNG_INC: u64 = 1_442_695_040_888_963_407;
const PRNG_SEED_DUAL: u64 = 0x5501_6400_CAFE_BEEF;
const PRNG_SEED_SHADOW: u64 = 0x5501_DEC0_1234_5678;

const STD_A_COLOR_MATRIX_BP: [[i32; 3]; 3] = [
    [13_020, -6_210, -1_180],
    [-3_520, 11_680, 2_080],
    [-490, 1_540, 6_180],
];
const D65_COLOR_MATRIX_BP: [[i32; 3]; 3] = [
    [11_240, -4_810, -920],
    [-3_110, 11_320, 2_010],
    [-380, 1_320, 5_490],
];
const IDENTITY_3X3: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 65535.0] rounded f32 fits in u16"
)]
fn quantize_unit_u16(val: f32) -> u16 {
    (val.clamp(0.0, 1.0) * U16_FULL_SCALE).round() as u16
}

#[expect(
    clippy::cast_precision_loss,
    reason = "24-bit uniform u32 mantissa fits exactly in f32"
)]
fn next_standard_normal(state: &mut u64) -> f32 {
    const INV_24BIT: f32 = 1.0 / 16_777_216.0;
    let mut sum = 0.0_f32;
    for _ in 0..12 {
        *state = state.wrapping_mul(PRNG_MULT).wrapping_add(PRNG_INC);
        let u24 = ((*state >> 40) as u32) & 0x00FF_FFFF;
        sum += (u24 as f32) * INV_24BIT;
    }
    sum - 6.0
}

fn sample_cfa(rgb: [f32; RGB_CHANNELS], cfa: BayerCfa, x: usize, y: usize) -> f32 {
    match cfa.color_at(u32::try_from(y).unwrap(), u32::try_from(x).unwrap()) {
        CfaColor::Red => rgb[0],
        CfaColor::Green => rgb[1],
        CfaColor::Blue => rgb[2],
    }
}

fn assert_plane_parity(
    a: &[[f32; RGB_CHANNELS]],
    b: &[[f32; RGB_CHANNELS]],
    w: usize,
    tol: f32,
    ctx: &str,
) {
    assert_eq!(a.len(), b.len());
    let mut best = (0.0_f32, 0_usize, 0_usize, [0.0; 3], [0.0; 3]);
    for (idx, (&pa, &pb)) in a.iter().zip(b.iter()).enumerate() {
        let d = (pa[0] - pb[0])
            .abs()
            .max((pa[1] - pb[1]).abs())
            .max((pa[2] - pb[2]).abs());
        if d > best.0 {
            best = (d, idx % w, idx / w, pa, pb);
        }
    }
    let (diff, px, py, gp, cp) = best;
    assert!(
        diff <= tol,
        "{ctx} diff={diff:.6} > {tol} at ({px},{py}): gpu={gp:?} cpu={cp:?}"
    );
}

fn convolve_rgb_gaussian_7x7(
    src: &[[f32; RGB_CHANNELS]],
    img_w: usize,
    img_h: usize,
    sigma: f32,
) -> Vec<[f32; RGB_CHANNELS]> {
    let kw = CaptureDeconvConfig::new(sigma, 1.0, 0.0, 0.0).psf_weights_4();
    let max_x = isize::try_from(img_w - 1).unwrap();
    let max_y = isize::try_from(img_h - 1).unwrap();
    let blur_1d = |plane: &[[f32; RGB_CHANNELS]], horiz_pass: bool| -> Vec<[f32; RGB_CHANNELS]> {
        (0..(img_w * img_h))
            .map(|idx| {
                let col_i = isize::try_from(idx % img_w).unwrap();
                let row_i = isize::try_from(idx / img_w).unwrap();
                let mut acc = [0.0_f32; RGB_CHANNELS];
                for step in -3_isize..=3 {
                    let wt = kw[step.unsigned_abs()];
                    let (sx, sy) = if horiz_pass {
                        (
                            (col_i + step).clamp(0, max_x).cast_unsigned(),
                            row_i.cast_unsigned(),
                        )
                    } else {
                        (
                            col_i.cast_unsigned(),
                            (row_i + step).clamp(0, max_y).cast_unsigned(),
                        )
                    };
                    let px = plane[sy * img_w + sx];
                    acc = [
                        acc[0] + wt * px[0],
                        acc[1] + wt * px[1],
                        acc[2] + wt * px[2],
                    ];
                }
                acc
            })
            .collect()
    };
    blur_1d(&blur_1d(src, true), false)
}

fn build_calibrated_test_dng(
    width: u32,
    height: u32,
    spp: u16,
    photometric: u32,
    samples_u16: &[u16],
) -> Vec<u8> {
    let strip: Vec<u8> = samples_u16.iter().flat_map(|s| s.to_le_bytes()).collect();
    let enc_m = |m: &[[i32; 3]; 3]| -> Vec<u8> {
        m.iter()
            .flatten()
            .flat_map(|&n| [n.to_le_bytes(), 10_000_i32.to_le_bytes()].concat())
            .collect()
    };
    let u32_e = |t: u16, v: u32| (t, 4_u16, 1_u32, v.to_le_bytes().to_vec());
    let u16_e = |t: u16, vs: &[u16]| {
        (
            t,
            3_u16,
            u32::try_from(vs.len()).unwrap(),
            vs.iter().flat_map(|v| v.to_le_bytes()).collect(),
        )
    };
    let asn: Vec<u8> = [10_000_u32; 3]
        .into_iter()
        .flat_map(|n| [n.to_le_bytes(), RATIONAL_SCALE_DENOM.to_le_bytes()].concat())
        .collect();
    let mut entries = vec![
        u32_e(0x00FE, 0),
        u32_e(0x0100, width),
        u32_e(0x0101, height),
        u16_e(0x0102, &vec![16_u16; usize::from(spp)]),
        u16_e(0x0103, &[1]),
        u16_e(0x0106, &[u16::try_from(photometric).unwrap()]),
        (0x010F, 2, 7, b"Filmic\0".to_vec()),
        (0x0110, 2, 10, b"FilmicS55\0".to_vec()),
        u32_e(0x0111, 0),
        u16_e(0x0115, &[spp]),
        u32_e(0x0116, height),
        u32_e(0x0117, u32::try_from(strip.len()).unwrap()),
        u16_e(0x011C, &[1]),
        u16_e(0x013D, &[1]),
        (0xC612, 1, 4, vec![1, 4, 0, 0]),
        (
            0xC61A,
            5,
            1,
            [0_u32.to_le_bytes(), 1_u32.to_le_bytes()].concat(),
        ),
        u32_e(0xC61D, 65_535),
        (0xC621, 10, 9, enc_m(&STD_A_COLOR_MATRIX_BP)),
        (0xC622, 10, 9, enc_m(&D65_COLOR_MATRIX_BP)),
        (0xC628, 5, 3, asn),
        u16_e(0xC65A, &[ILLUM_STD_A_CODE]),
        u16_e(0xC65B, &[ILLUM_D65_CODE]),
    ];
    if photometric == DNG_PHOTOMETRIC_CFA {
        entries.extend([u16_e(0x828D, &[2, 2]), (0x828E, 1, 4, vec![0, 1, 1, 2])]);
    }
    entries.sort_by_key(|e| e.0);

    let payload_base = 8 + 2 + entries.len() * 12 + 4;
    let mut payload = Vec::new();
    let mut raw_entries: Vec<(u16, u16, u32, [u8; 4])> = entries
        .into_iter()
        .map(|(tag, ty, count, data)| {
            if tag == 0x0111 {
                (tag, ty, count, [0; 4])
            } else if data.len() <= 4 {
                let mut inl = [0_u8; 4];
                inl[..data.len()].copy_from_slice(&data);
                (tag, ty, count, inl)
            } else {
                payload.resize(payload.len().next_multiple_of(4), 0);
                let off = u32::try_from(payload_base + payload.len()).unwrap();
                payload.extend_from_slice(&data);
                (tag, ty, count, off.to_le_bytes())
            }
        })
        .collect();
    payload.resize(payload.len().next_multiple_of(4), 0);
    let strip_off = u32::try_from(payload_base + payload.len()).unwrap();
    payload.extend_from_slice(&strip);
    for e in &mut raw_entries {
        if e.0 == 0x0111 {
            e.3 = strip_off.to_le_bytes();
        }
    }
    let mut dng = Vec::with_capacity(payload_base + payload.len());
    dng.extend_from_slice(b"II*\0");
    dng.extend_from_slice(&8_u32.to_le_bytes());
    dng.extend_from_slice(&u16::try_from(raw_entries.len()).unwrap().to_le_bytes());
    for (tag, ty, count, val) in raw_entries {
        dng.extend_from_slice(&tag.to_le_bytes());
        dng.extend_from_slice(&ty.to_le_bytes());
        dng.extend_from_slice(&count.to_le_bytes());
        dng.extend_from_slice(&val);
    }
    dng.extend_from_slice(&0_u32.to_le_bytes());
    dng.extend_from_slice(&payload);
    dng
}

#[test]
fn s55_1_same_color_dpc_preserves_saturated_red_blue_stars_and_suppresses_hot_dead_impulses() {
    let make_patch = |bg_other: f32, bg_green: f32, center: f32, diag2: f32| {
        let mut p = [bg_other; 25];
        for g_idx in [6, 7, 8, 11, 13, 16, 17, 18] {
            p[g_idx] = bg_green;
        }
        p[12] = center;
        p[24] = diag2;
        p
    };
    let star_p = make_patch(DARK_BG_OTHER, DARK_BG_GREEN, STAR_PEAK_RED, STAR_PEAK_RED);
    let hot_p = make_patch(FOLIAGE_OTHER, FOLIAGE_GREEN, STAR_PEAK_RED, FOLIAGE_OTHER);
    assert!((apply_dpc_5x5(&star_p, DPC_THRESH) - STAR_PEAK_RED).abs() < 1.0e-6);
    assert!((apply_dpc_5x5(&hot_p, DPC_THRESH) - FOLIAGE_OTHER).abs() < 1.0e-6);

    let mut cfa_f32: Vec<f32> = (0..(DPC_TEST_W * DPC_TEST_H))
        .map(|i| {
            let (x, y) = (i % DPC_TEST_W, i / DPC_TEST_W);
            let rgb = if x >= 24 {
                [FOLIAGE_OTHER, FOLIAGE_GREEN, FOLIAGE_OTHER]
            } else {
                [DARK_BG_OTHER, DARK_BG_GREEN, DARK_BG_OTHER]
            };
            sample_cfa(rgb, BayerCfa::Rggb, x, y)
        })
        .collect();
    for (x, y, val) in [
        (10, 10, STAR_PEAK_RED),
        (12, 12, STAR_PEAK_RED),
        (11, 29, STAR_PEAK_BLUE),
        (13, 29, STAR_PEAK_BLUE),
        (6, 6, HOT_IMPULSE_VAL),
        (32, 16, STAR_PEAK_RED),
        (33, 24, 0.0),
    ] {
        cfa_f32[y * DPC_TEST_W + x] = val;
    }
    let raw_le: Vec<u8> = cfa_f32
        .iter()
        .flat_map(|&v| quantize_unit_u16(v).to_le_bytes())
        .collect();
    let (w_u32, h_u32) = (
        u32::try_from(DPC_TEST_W).unwrap(),
        u32::try_from(DPC_TEST_H).unwrap(),
    );
    let recipe = FilmRecipe {
        iso: DUAL_ISO_LOW,
        black_level: 0.0,
        dpc_threshold: DPC_THRESH,
        gic_threshold: 0.0,
        ..FilmRecipe::default()
    };

    let cpu_mhc =
        demosaic_rggb_u16_le_f32_with_recipe(&raw_le, w_u32, h_u32, 0.0, recipe.dpc_threshold, 0.0)
            .unwrap();
    assert!(cpu_mhc[10 * DPC_TEST_W + 10][0] > 0.88 && cpu_mhc[29 * DPC_TEST_W + 11][2] > 0.86);
    assert!(
        cpu_mhc[6 * DPC_TEST_W + 6][0] < 0.06
            && cpu_mhc[16 * DPC_TEST_W + 32][0] < 0.08
            && cpu_mhc[24 * DPC_TEST_W + 33][1] > 0.80
    );

    let rcd_cfg =
        DemosaicRcdConfig::from_recipe_and_noise(w_u32, h_u32, BayerCfa::Rggb, &recipe, None);
    let cpu_rcd = cpu_rcd_demosaic_bayer_f32(&cfa_f32, &rcd_cfg).unwrap();
    assert!(cpu_rcd[10 * DPC_TEST_W + 10][0] > 0.88 && cpu_rcd[29 * DPC_TEST_W + 11][2] > 0.86);
    assert!(cpu_rcd[16 * DPC_TEST_W + 32][0] < 0.08 && cpu_rcd[24 * DPC_TEST_W + 33][1] > 0.80);

    let (device, backend) = shared_compute_device().expect("Vulkan / Lavapipe device");
    let pipeline = FilmicComputePipeline::new(device).unwrap();
    let gpu_mhc = pipeline
        .demosaic_bayer_f32_with_noise(&raw_le, w_u32, h_u32, &recipe, None)
        .unwrap();
    let gpu_rcd = pipeline
        .demosaic_rcd_f32_with_config(&cfa_f32, &rcd_cfg)
        .unwrap();
    assert_plane_parity(&gpu_mhc, &cpu_mhc, DPC_TEST_W, 2.0e-3, backend);
    assert_plane_parity(
        &gpu_rcd,
        &cpu_rcd,
        DPC_TEST_W,
        FLOAT_PARITY_TOLERANCE,
        backend,
    );
}

#[test]
fn s55_2a_rcd_eliminates_specular_ringing_and_reduces_diagonal_zipper_vs_mhc() {
    let (w, h) = (RCD_EVEN_W as usize, RCD_EVEN_H as usize);
    let diag_cfa: Vec<f32> = (0..h)
        .flat_map(|y| (0..w).map(move |x| if ((x + y) % 8) < 4 { 0.05 } else { 4.0 }))
        .collect();
    let mhc_diag = cpu_mhc_demosaic_bayer_f32_unbounded(
        &diag_cfa,
        RCD_EVEN_W,
        RCD_EVEN_H,
        BayerCfa::Rggb,
        0.0,
        0.0,
        0.0,
    )
    .unwrap();
    let rcd_diag_cfg = DemosaicRcdConfig {
        width: RCD_EVEN_W,
        height: RCD_EVEN_H,
        cfa: BayerCfa::Rggb,
        black_level: 0.0,
        dpc_threshold: 0.0,
        gic_threshold: 0.0,
        noise_a: 0.0,
        noise_b: 0.0,
        dual_lmmse: false,
    };
    let rcd_diag = cpu_rcd_demosaic_bayer_f32(&diag_cfa, &rcd_diag_cfg).unwrap();

    let chroma_zipper_rmse = |plane: &[[f32; RGB_CHANNELS]]| -> f32 {
        let mut sum_sq = 0.0_f32;
        let mut cnt = 0.0_f32;
        for y in 6..(h - 6) {
            for x in 6..(w - 6) {
                let p = plane[y * w + x];
                sum_sq += (p[0] - p[1]).powi(2) + (p[2] - p[1]).powi(2);
                cnt += 2.0;
            }
        }
        (sum_sq / cnt).sqrt()
    };
    let (z_rcd, z_mhc) = (chroma_zipper_rmse(&rcd_diag), chroma_zipper_rmse(&mhc_diag));
    assert!(
        z_rcd < z_mhc * 0.65,
        "RCD diag zipper {z_rcd:.5} vs MHC {z_mhc:.5}"
    );

    for mode in 0..3 {
        let spec_cfa: Vec<f32> = (0..h)
            .flat_map(|y| {
                (0..w).map(move |x| {
                    let bright = match mode {
                        0 => x >= w / 2,
                        1 => y >= h / 2,
                        _ => (x + y) >= usize::midpoint(w, h),
                    };
                    if bright { SPECULAR_HIGH } else { SPECULAR_LOW }
                })
            })
            .collect();
        let rcd_spec = cpu_rcd_demosaic_bayer_f32(&spec_cfa, &rcd_diag_cfg).unwrap();
        let full_min = rcd_spec
            .iter()
            .flatten()
            .copied()
            .fold(f32::INFINITY, f32::min);
        let full_max = rcd_spec
            .iter()
            .flatten()
            .copied()
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            full_min >= SPECULAR_LOW - SPECULAR_RING_TOL,
            "mode {mode} full_min={full_min}"
        );
        assert!(
            full_max <= SPECULAR_HIGH + SPECULAR_RING_TOL,
            "mode {mode} full_max={full_max}"
        );
    }
}

#[test]
fn s55_2b_rcd_gpu_wgsl_matches_cpu_simd_across_all_4_bayer_cfas_and_odd_sizes() {
    let (device, backend) = shared_compute_device().expect("Vulkan / Lavapipe device");
    let pipeline = FilmicComputePipeline::new(device).unwrap();
    for (tw, th) in [(RCD_EVEN_W, RCD_EVEN_H), (RCD_ODD_W, RCD_ODD_H)] {
        let (uw, uh) = (tw as usize, th as usize);
        for cfa in BayerCfa::ALL {
            let mut cfa_plane = vec![0.0_f32; uw * uh];
            for y in 0..uh {
                for x in 0..uw {
                    let rgb = if (14..22).contains(&x) && (10..18).contains(&y) {
                        [4.2, 3.8, 2.9]
                    } else if x + y < 18 {
                        [-0.012, 0.008, -0.006]
                    } else {
                        let fx = f32::from(u16::try_from(x).unwrap())
                            / f32::from(u16::try_from(uw).unwrap());
                        let fy = f32::from(u16::try_from(y).unwrap())
                            / f32::from(u16::try_from(uh).unwrap());
                        [0.15 + 0.65 * fx, 0.20 + 0.50 * fy, 0.75 - 0.45 * fx]
                    };
                    cfa_plane[y * uw + x] = sample_cfa(rgb, cfa, x, y);
                }
            }
            let cfg = DemosaicRcdConfig {
                width: tw,
                height: th,
                cfa,
                black_level: 0.005,
                dpc_threshold: 0.12,
                gic_threshold: 0.05,
                noise_a: 1.8e-4,
                noise_b: 2.5e-6,
                dual_lmmse: false,
            };
            let cpu_out = cpu_rcd_demosaic_bayer_f32(&cfa_plane, &cfg).unwrap();
            let gpu_out = pipeline
                .demosaic_rcd_f32_with_config(&cfa_plane, &cfg)
                .unwrap();
            assert_plane_parity(&gpu_out, &cpu_out, uw, FLOAT_PARITY_TOLERANCE, backend);
        }
    }
}

fn eval_dual_flat_and_bar_metrics(plane: &[[f32; RGB_CHANNELS]]) -> (f32, f32, f32) {
    let (mut l_sq, mut c_sq, mut cnt) = (0.0_f32, 0.0_f32, 0.0_f32);
    for y in 6..(DUAL_FRAME_H - 6) {
        for x in 6..(DUAL_SPLIT_X - 6) {
            let p = plane[y * DUAL_FRAME_W + x];
            let y_v = LUMA_R * p[0] + LUMA_G * p[1] + LUMA_B * p[2];
            l_sq += (y_v - MID_GREY).powi(2);
            c_sq += (p[0] - p[1]).powi(2) + (p[2] - p[1]).powi(2);
            cnt += 1.0;
        }
    }
    let (mut hi, mut lo, mut hn, mut ln) = (0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);
    for y in 6..(DUAL_FRAME_H - 6) {
        for x in (DUAL_SPLIT_X + 6)..(DUAL_FRAME_W - 6) {
            let p = plane[y * DUAL_FRAME_W + x];
            let y_v = LUMA_R * p[0] + LUMA_G * p[1] + LUMA_B * p[2];
            if ((x - DUAL_SPLIT_X) / 2).is_multiple_of(2) {
                hi += y_v;
                hn += 1.0;
            } else {
                lo += y_v;
                ln += 1.0;
            }
        }
    }
    (
        (l_sq / cnt).sqrt(),
        (c_sq / (2.0 * cnt)).sqrt(),
        (hi / hn) - (lo / ln),
    )
}

#[test]
fn s55_3_high_iso_dual_rcd_lmmse_reduces_flat_noise_while_preserving_bar_mtf_and_gpu_parity() {
    let (w_u32, h_u32) = (
        u32::try_from(DUAL_FRAME_W).unwrap(),
        u32::try_from(DUAL_FRAME_H).unwrap(),
    );
    let cfg_for_iso = |iso: u32| {
        let rec = FilmRecipe {
            iso,
            dpc_threshold: 0.0,
            gic_threshold: 0.0,
            ..FilmRecipe::default()
        };
        DemosaicRcdConfig::from_recipe_and_noise(
            w_u32,
            h_u32,
            BayerCfa::Rggb,
            &rec,
            Some(DngNoiseModel::from_iso(iso)),
        )
    };
    let (cfg_100, cfg_6400_dual) = (cfg_for_iso(DUAL_ISO_LOW), cfg_for_iso(DUAL_ISO_HIGH));
    assert!(!cfg_100.dual_lmmse && cfg_6400_dual.dual_lmmse);
    let noise_6400 = DngNoiseModel::from_iso(DUAL_ISO_HIGH);
    let cfg_6400_rcd = DemosaicRcdConfig {
        dual_lmmse: false,
        ..cfg_6400_dual
    };
    let mut prng = PRNG_SEED_DUAL;
    let mut noisy_cfa = vec![0.0_f32; DUAL_FRAME_W * DUAL_FRAME_H];
    for y in 0..DUAL_FRAME_H {
        for x in 0..DUAL_FRAME_W {
            let clean = if x < DUAL_SPLIT_X {
                MID_GREY
            } else if ((x - DUAL_SPLIT_X) / 2).is_multiple_of(2) {
                BAR_HIGH
            } else {
                BAR_LOW
            };
            let sigma = (noise_6400.noise_a * clean + noise_6400.noise_b).sqrt() * 0.35;
            noisy_cfa[y * DUAL_FRAME_W + x] = clean + sigma * next_standard_normal(&mut prng);
        }
    }

    let out_rcd = cpu_rcd_demosaic_bayer_f32(&noisy_cfa, &cfg_6400_rcd).unwrap();
    let out_dual = cpu_rcd_demosaic_bayer_f32(&noisy_cfa, &cfg_6400_dual).unwrap();
    let (l_rcd, c_rcd, mtf_rcd) = eval_dual_flat_and_bar_metrics(&out_rcd);
    let (l_dual, c_dual, mtf_dual) = eval_dual_flat_and_bar_metrics(&out_dual);
    assert!(
        l_dual < l_rcd * DUAL_FLAT_RMSE_RATIO_CAP,
        "luma RMSE {l_dual:.5} vs {l_rcd:.5}"
    );
    assert!(
        c_dual < c_rcd * DUAL_FLAT_RMSE_RATIO_CAP,
        "chroma RMSE {c_dual:.5} vs {c_rcd:.5}"
    );
    assert!(((mtf_dual - mtf_rcd).abs() / mtf_rcd) < MAX_BAR_MTF_LOSS_FRAC);

    let (device, backend) = shared_compute_device().expect("Vulkan / Lavapipe device");
    let pipeline = FilmicComputePipeline::new(device).unwrap();
    for cfa in BayerCfa::ALL {
        let cfg = DemosaicRcdConfig {
            cfa,
            ..cfg_6400_dual
        };
        let cpu_c = cpu_rcd_demosaic_bayer_f32(&noisy_cfa, &cfg).unwrap();
        let gpu_c = pipeline
            .demosaic_rcd_f32_with_config(&noisy_cfa, &cfg)
            .unwrap();
        assert_plane_parity(
            &gpu_c,
            &cpu_c,
            DUAL_FRAME_W,
            FLOAT_PARITY_TOLERANCE,
            backend,
        );
    }
}
