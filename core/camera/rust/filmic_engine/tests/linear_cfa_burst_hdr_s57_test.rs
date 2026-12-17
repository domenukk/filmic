//! Non-vacuous quantitative verification suite for Track S57.1 (`G-07b`):
//! 1. 4-level CFA-free `2x2` luma pyramid + RANSAC 8-DOF homography + `16x16` subpixel tile flow
//!    (`dx = +9.4 px, dy = -6.2 px, rot = 1.8 deg` -> `PSNR >= 34 dB`, zero cross-color R/G/B leak).
//! 2. Calibrated Poisson-Gaussian Wiener ghost rejection (`noise_a = 4e-4, noise_b = 1e-5`,
//!    4-frame burst with `18 px` moving bright object -> `>= 2.2x` background variance drop &
//!    `MAE <= 0.025` ghost-free foreground).
//! 3. Radiometric `ISO * t / N^2` `-2 / 0 / +2 EV` exposure-bracket HDR merge (`> 2.5` linear
//!    sun highlight recovery + `>= 3x` shadow noise variance reduction through `merge_mosaics`
//!    and `merge_and_develop_burst_raw_with_format`).
//! 4. Quad-Bayer per-phase `[64.0, 68.0, 72.0, 66.0]` black-level parity & post-`GainMap` order.

use std::{io::Cursor, sync::Arc};

use filmic_engine::{
    alignment::{
        AlignmentModelKind, BurstAlignmentWarp, CfaLumaPyramid, align_linear_cfa_pyramids,
    },
    api::merge_and_develop_burst_raw_with_format,
    capture::transform::{PixelSize, TiffOrientation},
    color_science::photo_encoder::PhotoDeliveryFormat,
    pipeline::{
        cfa::{BayerCfa, CfaColor},
        dng::{
            CaptureAcquisition, DngCompressionMode, SensorBlackLevels, SensorDngMetadata,
            Srational, Urational, write_mosaic_dng,
        },
        dng_opcode::{
            DngCalibrationInput, DngGainMapOpcode, DngNoiseModel, solve_dng_color_calibration,
        },
        negative::{
            BurstMergeFrame, FrameRadiometricExposure, RawMosaic, SceneLinearRawPayload,
            decode_dng_mosaic, is_quad_bayer_mosaic_calibrated, merge_burst_mosaics_hdr,
            merge_mosaics, quantize_linear_cfa_f32_to_u16_simd,
            remosaic_quad_bayer_with_phase_blacks_f32, resample_same_color_cfa_subgrid,
        },
    },
    recipe::FilmRecipe,
};

const SCENE_W: u32 = 160;
const SCENE_H: u32 = 128;
const TEST_MARGIN: usize = 16;

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 65535.0] rounded f32 test samples fit losslessly in u16"
)]
fn round_clamped_u16(val: f32, max_dn: f32) -> u16 {
    val.round().clamp(0.0, max_dn) as u16
}

fn usize_f32(v: usize) -> f32 {
    f32::from(u16::try_from(v).unwrap())
}

fn u32_f32(v: u32) -> f32 {
    f32::from(u16::try_from(v).unwrap())
}

fn cfa_channel_index(cfa: BayerCfa, x: u32, y: u32) -> usize {
    match cfa.color_at(y, x) {
        CfaColor::Red => 0,
        CfaColor::Green => 1,
        CfaColor::Blue => 2,
    }
}

fn smooth_step(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn smooth_box((x, y): (f32, f32), (x0, y0, x1, y1): (f32, f32, f32, f32), aa: f32) -> f32 {
    let sx = smooth_step(x0 - aa, x0 + aa, x) * (1.0 - smooth_step(x1 - aa, x1 + aa, x));
    let sy = smooth_step(y0 - aa, y0 + aa, y) * (1.0 - smooth_step(y1 - aa, y1 + aa, y));
    sx * sy
}

fn eval_chromatic_scene_rgb(x: f32, y: f32) -> [f32; 3] {
    // Physical 1-quad (`2.0 px`) Bayer OLPF Nyquist transition half-width.
    let aa = 2.0_f32;
    let mut rgb = [
        0.10 + 0.08 * (x / 160.0),
        0.12 + 0.08 * (y / 128.0),
        0.14 + 0.05 * ((x + y) / 288.0),
    ];
    let red_patch = smooth_box((x, y), (22.0, 20.0, 58.0, 54.0), aa);
    for (c, &t) in [0.84_f32, 0.22, 0.07].iter().enumerate() {
        rgb[c] += red_patch * (t - rgb[c]);
    }
    let blue_patch = smooth_box((x, y), (102.0, 20.0, 138.0, 54.0), aa);
    for (c, &t) in [0.06_f32, 0.24, 0.86].iter().enumerate() {
        rgb[c] += blue_patch * (t - rgb[c]);
    }
    for gy in 0..4_u16 {
        for gx in 0..5_u16 {
            if gy <= 1 && (gx <= 1 || gx >= 3) {
                continue;
            }
            let (bx0, by0) = (18.0 + f32::from(gx) * 26.0, 18.0 + f32::from(gy) * 24.0);
            let w = smooth_box((x, y), (bx0, by0, bx0 + 11.0, by0 + 10.0), aa);
            let peak = if ((gx + gy) & 1) == 0 {
                [0.78_f32, 0.76, 0.72]
            } else {
                [0.26_f32, 0.68, 0.32]
            };
            for c in 0..3 {
                rgb[c] += w * (peak[c] - rgb[c]);
            }
        }
    }
    let r = (x - 80.0).hypot(y - 78.0);
    let ring = smooth_step(11.0 - aa, 11.0 + aa, r) * (1.0 - smooth_step(19.0 - aa, 19.0 + aa, r));
    for slot in &mut rgb {
        *slot += ring * (0.88 - *slot);
    }
    rgb
}

fn sample_rigid_warped_cfa(
    width: u32,
    height: u32,
    cfa: BayerCfa,
    shift_col_cfa: f32,
    shift_row_cfa: f32,
    rot_deg: f32,
) -> Vec<f32> {
    let (w, h) = (width as usize, height as usize);
    let (cx, cy) = (0.5 * (u32_f32(width) - 1.0), 0.5 * (u32_f32(height) - 1.0));
    let (sin_t, cos_t) = rot_deg.to_radians().sin_cos();
    let mut out = vec![0.0_f32; w * h];
    for y in 0..height {
        for x in 0..width {
            let (ux, uy) = (
                u32_f32(x) - shift_col_cfa - cx,
                u32_f32(y) - shift_row_cfa - cy,
            );
            let sx = cos_t * ux + sin_t * uy + cx;
            let sy = -sin_t * ux + cos_t * uy + cy;
            out[(y as usize) * w + (x as usize)] =
                eval_chromatic_scene_rgb(sx, sy)[cfa_channel_index(cfa, x, y)];
        }
    }
    out
}

fn compute_interior_psnr(a: &[f32], b: &[f32], width: usize, height: usize, margin: usize) -> f64 {
    let mut sum_sq = 0.0_f64;
    let mut count = 0_u32;
    for y in margin..(height - margin) {
        for x in margin..(width - margin) {
            let diff = f64::from(a[y * width + x] - b[y * width + x]);
            sum_sq += diff * diff;
            count += 1;
        }
    }
    let mse = (sum_sq / f64::from(count.max(1))).max(1.0e-12);
    -10.0 * mse.log10()
}

fn compute_same_phase_gradient_energy(
    cfa: &[f32],
    width: usize,
    height: usize,
    margin: usize,
) -> f64 {
    let mut sum = 0.0_f64;
    let mut count = 0_u32;
    for y in margin..(height - margin) {
        for x in margin..(width - margin) {
            let gx = cfa[y * width + x + 2] - cfa[y * width + x - 2];
            let gy = cfa[(y + 2) * width + x] - cfa[(y - 2) * width + x];
            sum += f64::from(gx.hypot(gy));
            count += 1;
        }
    }
    sum / f64::from(count.max(1))
}

fn build_scene_linear_mosaic(
    cfa_f32: Vec<f32>,
    width: u32,
    height: u32,
    cfa: BayerCfa,
    noise: Option<DngNoiseModel>,
) -> RawMosaic {
    let calib = solve_dng_color_calibration(&DngCalibrationInput::default());
    let samples = quantize_linear_cfa_f32_to_u16_simd(&cfa_f32, 1.0);
    RawMosaic {
        size: PixelSize { width, height },
        cfa,
        samples,
        dng_noise: noise,
        scene_linear: Some(Arc::new(SceneLinearRawPayload {
            cfa_f32,
            calibration: calib,
            opcode_list_3: Vec::new(),
        })),
    }
}

#[test]
fn test_4_level_pyramid_homography_recovers_subpixel_rotation_and_translation_without_cross_color()
{
    let cfa = BayerCfa::Rggb;
    let ref_cfa = sample_rigid_warped_cfa(SCENE_W, SCENE_H, cfa, 0.0, 0.0, 0.0);
    let tgt_cfa = sample_rigid_warped_cfa(SCENE_W, SCENE_H, cfa, 9.4, -6.2, 1.8);

    let ref_pyr = CfaLumaPyramid::from_linear_cfa(&ref_cfa, SCENE_W, SCENE_H).unwrap();
    let tgt_pyr = CfaLumaPyramid::from_linear_cfa(&tgt_cfa, SCENE_W, SCENE_H).unwrap();
    assert_eq!(ref_pyr.levels.len(), 4);
    assert_eq!((ref_pyr.levels[3].width, ref_pyr.levels[3].height), (10, 8));

    let warp: BurstAlignmentWarp = align_linear_cfa_pyramids(&ref_pyr, &tgt_pyr);
    assert!(matches!(
        warp.homography.kind,
        AlignmentModelKind::Homography8Dof | AlignmentModelKind::Affine6Dof
    ));
    let (warped_col, warped_row) = warp.warp_cfa(79.5, 63.5);
    assert!(
        (warped_col - (79.5 + 9.4)).abs() < 0.65 && (warped_row - (63.5 - 6.2)).abs() < 0.65,
        "center displacement got ({}, {})",
        warped_col - 79.5,
        warped_row - 63.5
    );

    let resampled = resample_same_color_cfa_subgrid(&tgt_cfa, SCENE_W, SCENE_H, &warp);
    let (w, h) = (SCENE_W as usize, SCENE_H as usize);
    let aligned_psnr = compute_interior_psnr(&ref_cfa, &resampled.aligned, w, h, TEST_MARGIN);
    let unaligned_avg: Vec<f32> = ref_cfa
        .iter()
        .zip(&tgt_cfa)
        .map(|(&a, &b)| f32::midpoint(a, b))
        .collect();
    let unaligned_psnr = compute_interior_psnr(&ref_cfa, &unaligned_avg, w, h, TEST_MARGIN);
    assert!(
        aligned_psnr >= 34.0 && aligned_psnr > unaligned_psnr + 10.0,
        "aligned_psnr={aligned_psnr:.2} dB, unaligned_psnr={unaligned_psnr:.2} dB"
    );

    let noise = DngNoiseModel::from_rgb_profile([2.0e-4; 3], [5.0e-6; 3], 100);
    let merged = merge_burst_mosaics_hdr(&[
        BurstMergeFrame {
            mosaic: build_scene_linear_mosaic(ref_cfa.clone(), SCENE_W, SCENE_H, cfa, Some(noise)),
            exposure: FrameRadiometricExposure::default(),
        },
        BurstMergeFrame {
            mosaic: build_scene_linear_mosaic(tgt_cfa, SCENE_W, SCENE_H, cfa, Some(noise)),
            exposure: FrameRadiometricExposure::default(),
        },
    ])
    .unwrap();
    let merged_cfa = &merged.scene_linear.as_ref().unwrap().cfa_f32;
    let ref_grad = compute_same_phase_gradient_energy(&ref_cfa, w, h, TEST_MARGIN);
    let merged_grad = compute_same_phase_gradient_energy(merged_cfa, w, h, TEST_MARGIN);
    let unaligned_grad = compute_same_phase_gradient_energy(&unaligned_avg, w, h, TEST_MARGIN);
    assert!(
        merged_grad >= 0.90 * ref_grad && merged_grad > unaligned_grad * 1.15,
        "merged_grad={merged_grad:.4}, ref_grad={ref_grad:.4}, unaligned_grad={unaligned_grad:.4}"
    );

    for y in 28..46_u32 {
        for x in 30..50_u32 {
            let ch = cfa_channel_index(cfa, x, y);
            let expected = [0.84_f32, 0.22, 0.07][ch];
            let got = resampled.aligned[(y as usize) * w + (x as usize)];
            assert!(
                (got - expected).abs() < 0.01,
                "cross-color leak at ({x},{y}) ch={ch}: got {got:.4}, expected {expected:.4}"
            );
        }
    }
}

#[test]
fn test_dense_16x16_tile_flow_recovers_local_non_rigid_parallax() {
    let cfa = BayerCfa::Rggb;
    let ref_cfa = sample_rigid_warped_cfa(SCENE_W, SCENE_H, cfa, 0.0, 0.0, 0.0);
    let mut tgt_cfa = vec![0.0_f32; (SCENE_W * SCENE_H) as usize];
    for y in 0..SCENE_H {
        for x in 0..SCENE_W {
            let island = smooth_box((u32_f32(x), u32_f32(y)), (40.0, 28.0, 120.0, 100.0), 6.0);
            let local_dx = 4.2 * island;
            let rgb = eval_chromatic_scene_rgb(u32_f32(x) - local_dx, u32_f32(y));
            tgt_cfa[(y * SCENE_W + x) as usize] = rgb[cfa_channel_index(cfa, x, y)];
        }
    }
    let ref_pyr = CfaLumaPyramid::from_linear_cfa(&ref_cfa, SCENE_W, SCENE_H).unwrap();
    let tgt_pyr = CfaLumaPyramid::from_linear_cfa(&tgt_cfa, SCENE_W, SCENE_H).unwrap();
    let full_warp = align_linear_cfa_pyramids(&ref_pyr, &tgt_pyr);
    assert!(
        full_warp
            .tile_flow
            .residual_dx_cfa
            .iter()
            .any(|&d| d.abs() > 0.25)
    );
    let hom_only = BurstAlignmentWarp {
        homography: full_warp.homography,
        tile_flow: filmic_engine::alignment::TileFlowField::zero(SCENE_W, SCENE_H),
    };
    let (w, h) = (SCENE_W as usize, SCENE_H as usize);
    let psnr_full = compute_interior_psnr(
        &ref_cfa,
        &resample_same_color_cfa_subgrid(&tgt_cfa, SCENE_W, SCENE_H, &full_warp).aligned,
        w,
        h,
        TEST_MARGIN,
    );
    let psnr_hom = compute_interior_psnr(
        &ref_cfa,
        &resample_same_color_cfa_subgrid(&tgt_cfa, SCENE_W, SCENE_H, &hom_only).aligned,
        w,
        h,
        TEST_MARGIN,
    );
    assert!(
        psnr_full > psnr_hom + 1.5,
        "tile flow PSNR ({psnr_full:.2} dB) must beat homography-only ({psnr_hom:.2} dB)"
    );
}

fn sample_unit_gaussian(seed: &mut u64) -> f32 {
    let mut sum = 0.0_f32;
    for _ in 0..12 {
        *seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let top16 = u16::try_from(*seed >> 48).unwrap();
        sum += f32::from(top16) * (1.0 / 65_536.0);
    }
    sum - 6.0
}

#[test]
fn test_poisson_gaussian_wiener_ghost_rejection_reduces_static_noise_and_eliminates_18px_ghosts() {
    let (w, h) = (SCENE_W as usize, SCENE_H as usize);
    let cfa = BayerCfa::Rggb;
    let (noise_a, noise_b) = (4.0e-4_f32, 1.0e-5_f32);
    let noise_model = DngNoiseModel::from_rgb_profile([noise_a; 3], [noise_b; 3], 400);

    let build_clean_frame = |obj_x0: usize| -> Vec<f32> {
        let mut plane = vec![0.0_f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let mut val = if y < 48 {
                    0.22_f32
                } else if y >= 88 {
                    if (((x / 8) + (y / 8)) & 1) == 0 {
                        0.16
                    } else {
                        0.52
                    }
                } else {
                    0.20_f32
                };
                if (52..76).contains(&y) && (obj_x0..(obj_x0 + 24)).contains(&x) {
                    val = 0.84;
                }
                plane[y * w + x] = val;
            }
        }
        plane
    };

    let clean_ref = build_clean_frame(24);
    let mut seed = 0x1234_5678_9ABC_DEF0_u64;
    let mut noisy_mosaics = Vec::with_capacity(4);
    let mut raw_noisy_planes = Vec::with_capacity(4);
    for ox in [24_usize, 42, 60, 78] {
        let noisy: Vec<f32> = build_clean_frame(ox)
            .into_iter()
            .map(|v| v + (noise_a * v + noise_b).sqrt() * sample_unit_gaussian(&mut seed))
            .collect();
        raw_noisy_planes.push(noisy.clone());
        noisy_mosaics.push(build_scene_linear_mosaic(
            noisy,
            SCENE_W,
            SCENE_H,
            cfa,
            Some(noise_model),
        ));
    }

    let merged = merge_mosaics(noisy_mosaics).unwrap();
    let merged_cfa = &merged.scene_linear.as_ref().unwrap().cfa_f32;

    let (mut var_ref, mut var_merged, mut bg_n) = (0.0_f64, 0.0_f64, 0_u32);
    for y in 6..42_usize {
        for x in 12..148_usize {
            let idx = y * w + x;
            var_ref += f64::from(raw_noisy_planes[0][idx] - clean_ref[idx]).powi(2);
            var_merged += f64::from(merged_cfa[idx] - clean_ref[idx]).powi(2);
            bg_n += 1;
        }
    }
    let variance_reduction =
        (var_ref / f64::from(bg_n)) / (var_merged / f64::from(bg_n)).max(1.0e-12);
    assert!(
        variance_reduction >= 2.2,
        "4-frame static background variance drop must be >= 2.2x, got {variance_reduction:.2}x"
    );

    let (mut mae_merged, mut mae_naive, mut fg_n) = (0.0_f64, 0.0_f64, 0_u32);
    for y in 50..78_usize {
        for x in 20..106_usize {
            let idx = y * w + x;
            let naive = 0.25
                * (raw_noisy_planes[0][idx]
                    + raw_noisy_planes[1][idx]
                    + raw_noisy_planes[2][idx]
                    + raw_noisy_planes[3][idx]);
            mae_merged += f64::from((merged_cfa[idx] - clean_ref[idx]).abs());
            mae_naive += f64::from((naive - clean_ref[idx]).abs());
            fg_n += 1;
        }
    }
    mae_merged /= f64::from(fg_n);
    mae_naive /= f64::from(fg_n);
    assert!(
        mae_merged <= 0.025 && mae_naive > 0.10,
        "ghost MAE={mae_merged:.4} (<=0.025), naive ghost MAE={mae_naive:.4}"
    );
}

fn encode_test_dng(
    samples: &[u16],
    (size, cfa): (PixelSize, BayerCfa),
    (black_levels, white_level): (SensorBlackLevels, u32),
    (exposure_time_ns, iso): (u64, u16),
) -> Vec<u8> {
    let raw_bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let (z, o) = (Srational::from_f32(0.0), Srational::from_f32(1.0));
    let fm1 = [
        0.4361_f32, 0.3851, 0.1431, 0.2225, 0.7169, 0.0606, 0.0139, 0.0971, 0.7141,
    ]
    .map(Srational::from_f32);
    let metadata = SensorDngMetadata {
        make: "FilmicTest",
        model: "FilmicHdrBracket",
        unique_camera_model: "FilmicHdrBracket",
        acquisition: CaptureAcquisition {
            exposure_time_ns: Some(exposure_time_ns),
            iso: Some(iso),
            f_number: Some(2.0),
            ..CaptureAcquisition::default()
        },
        cfa,
        orientation: TiffOrientation::TopLeft,
        black_levels,
        camera_white_level: Some(white_level),
        color_matrix_1: Some([o, z, z, z, o, z, z, z, o]),
        forward_matrix_1: Some(fm1),
        calibration_illuminant_1: Some(21),
        as_shot_neutral: Some([Urational(10_000, 10_000); 3]),
        compression: DngCompressionMode::ArchivalLossless,
        ..SensorDngMetadata::default()
    };
    let mut cursor = Cursor::new(Vec::new());
    write_mosaic_dng(&mut cursor, &raw_bytes, size, &metadata).unwrap();
    cursor.into_inner()
}

fn build_hdr_sun_and_shadow_scene(w: usize, h: usize) -> Vec<f32> {
    let mut true_scene = vec![0.18_f32; w * h];
    for y in 0..h {
        for x in 0..w {
            true_scene[y * w + x] = if (20..60).contains(&x) && (24..64).contains(&y) {
                let dist =
                    ((usize_f32(x) - 40.0).hypot(usize_f32(y) - 44.0) / 20.0).clamp(0.0, 1.0);
                3.20 - 0.55 * dist
            } else if (68..104).contains(&x) && (24..104).contains(&y) {
                if (((x / 8) + (y / 8)) & 1) == 0 {
                    0.18
                } else {
                    0.32
                }
            } else if (112..148).contains(&x) && (24..104).contains(&y) {
                0.02
            } else {
                0.15
            };
        }
    }
    true_scene
}

fn assert_developed_hdr_sun_contrast(dng_minus2: Vec<u8>, dng_zero: Vec<u8>, dng_plus2: Vec<u8>) {
    let recipe = FilmRecipe {
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let develop_webp = |frames: Vec<Vec<u8>>| -> image::RgbImage {
        let dev = merge_and_develop_burst_raw_with_format(
            frames,
            SCENE_W,
            SCENE_H,
            recipe.clone(),
            None,
            PhotoDeliveryFormat::Webp,
            100,
        )
        .unwrap();
        image::load_from_memory(&dev.jpeg_bytes).unwrap().to_rgb8()
    };
    let hdr_img = develop_webp(vec![dng_minus2, dng_zero.clone(), dng_plus2]);
    let zero_img = develop_webp(vec![dng_zero]);
    let box_luma = |img: &image::RgbImage, x0: u32, x1: u32, y0: u32, y1: u32| -> f32 {
        let mut s = 0.0_f32;
        for y in y0..y1 {
            for x in x0..x1 {
                let p = img.get_pixel(x, y).0;
                s += (f32::from(p[0]) + f32::from(p[1]) + f32::from(p[2])) / 3.0;
            }
        }
        s / u32_f32((x1 - x0) * (y1 - y0))
    };
    let hdr_sun_contrast = box_luma(&hdr_img, 37, 43, 41, 47) - box_luma(&hdr_img, 24, 30, 28, 34);
    let zero_sun_contrast =
        box_luma(&zero_img, 37, 43, 41, 47) - box_luma(&zero_img, 24, 30, 28, 34);
    assert!(
        hdr_sun_contrast > zero_sun_contrast + 1.0,
        "developed HDR sun contrast ({hdr_sun_contrast:.2}) must exceed clipped 0 EV ({zero_sun_contrast:.2})"
    );
}

#[test]
fn test_radiometric_iso_t_n2_exposure_bracket_hdr_merge_recovers_highlights_and_shadows_e2e() {
    let size = PixelSize {
        width: SCENE_W,
        height: SCENE_H,
    };
    let (w, h) = (SCENE_W as usize, SCENE_H as usize);
    let cfa = BayerCfa::Rggb;
    let true_scene = build_hdr_sun_and_shadow_scene(w, h);

    let (noise_a, noise_b) = (1.8e-4_f32, 1.6e-4_f32);
    let mut seed = 0xCAFE_BABE_2026_5701_u64;
    let synth_dng = |ev_mult: f32, exposure_ns: u64, seed: &mut u64| -> Vec<u8> {
        let samples: Vec<u16> = true_scene
            .iter()
            .map(|&rad| {
                let raw_mean = rad * ev_mult;
                let sigma = (noise_a * raw_mean.min(1.0) + noise_b).sqrt();
                let noisy = (raw_mean + sigma * sample_unit_gaussian(seed)).clamp(0.0, 1.0);
                round_clamped_u16(noisy * 65_535.0, 65_535.0)
            })
            .collect();
        encode_test_dng(
            &samples,
            (size, cfa),
            (SensorBlackLevels::Scalar(0), 65_535),
            (exposure_ns, 100),
        )
    };

    let dng_minus2 = synth_dng(0.25, 2_000_000, &mut seed);
    let dng_zero = synth_dng(1.00, 8_000_000, &mut seed);
    let dng_plus2 = synth_dng(4.00, 32_000_000, &mut seed);

    let m_minus2 = decode_dng_mosaic(&dng_minus2).unwrap();
    let m_zero = decode_dng_mosaic(&dng_zero).unwrap();
    let m_plus2 = decode_dng_mosaic(&dng_plus2).unwrap();
    let hdr_merged = merge_mosaics(vec![m_minus2, m_zero.clone(), m_plus2]).unwrap();
    let hdr_cfa = &hdr_merged.scene_linear.as_ref().unwrap().cfa_f32;
    let zero_cfa = &m_zero.scene_linear.as_ref().unwrap().cfa_f32;

    let (mut core_s, mut core_n, mut rim_s, mut rim_n) = (0.0_f32, 0_u16, 0.0_f32, 0_u16);
    for y in 36..52_usize {
        for x in 32..48_usize {
            if (usize_f32(x) - 40.0).hypot(usize_f32(y) - 44.0) <= 4.0 {
                core_s += hdr_cfa[y * w + x];
                core_n += 1;
            }
        }
    }
    for y in 26..32_usize {
        for x in 36..44_usize {
            rim_s += hdr_cfa[y * w + x];
            rim_n += 1;
        }
    }
    let (sun_core, sun_rim) = (core_s / f32::from(core_n), rim_s / f32::from(rim_n));
    assert!(
        sun_core > 2.5 && (sun_core - 3.15).abs() < 0.20 && sun_core > sun_rim + 0.25,
        "sun_core={sun_core:.3} (>2.5), sun_rim={sun_rim:.3}"
    );

    let (mut sh_var_0ev, mut sh_var_hdr, mut sh_n) = (0.0_f64, 0.0_f64, 0_u32);
    for y in 28..100_usize {
        for x in 116..144_usize {
            sh_var_0ev += f64::from(zero_cfa[y * w + x] - 0.02).powi(2);
            sh_var_hdr += f64::from(hdr_cfa[y * w + x] - 0.02).powi(2);
            sh_n += 1;
        }
    }
    let shadow_reduction =
        (sh_var_0ev / f64::from(sh_n)) / (sh_var_hdr / f64::from(sh_n)).max(1.0e-12);
    assert!(
        shadow_reduction >= 3.0,
        "shadow variance reduction must be >= 3x, got {shadow_reduction:.2}x"
    );

    assert_developed_hdr_sun_contrast(dng_minus2, dng_zero, dng_plus2);
}

fn phase_spread_of_neutral_patch(plane: &[f32], w: usize) -> (f64, f32) {
    let mut means = [0.0_f64; 4];
    let mut counts = [0_u32; 4];
    let mut max_dev = 0.0_f32;
    for r in 20..44_usize {
        for c in 20..44_usize {
            let slot = ((r & 1) << 1) | (c & 1);
            let v = plane[r * w + c];
            means[slot] += f64::from(v);
            counts[slot] += 1;
            max_dev = max_dev.max((v - 0.25).abs());
        }
    }
    for s in 0..4 {
        means[s] /= f64::from(counts[s]);
    }
    let min_m = means.iter().copied().fold(f64::INFINITY, f64::min);
    let max_m = means.iter().copied().fold(0.0_f64, f64::max);
    (max_m - min_m, max_dev)
}

fn build_radial_quad_gain_map(w: usize, h: usize) -> DngGainMapOpcode {
    let gains = (0..25_u16)
        .map(|i| {
            let (gy, gx) = (f32::from(i / 5) - 2.0, f32::from(i % 5) - 2.0);
            1.0 + 0.0625 * (gx * gx + gy * gy)
        })
        .collect();
    DngGainMapOpcode {
        top: 0,
        left: 0,
        bottom: h,
        right: w,
        plane: 0,
        planes: 1,
        row_pitch: 1,
        col_pitch: 1,
        points_v: 5,
        points_h: 5,
        map_spacing_v: 0.25,
        map_spacing_h: 0.25,
        map_origin_v: 0.0,
        map_origin_h: 0.0,
        map_planes: 1,
        gains,
    }
}

#[test]
fn test_quad_bayer_per_phase_black_levels_and_post_gain_map_parity() {
    let (w, h) = (64_usize, 64_usize);
    let cfa = BayerCfa::Rggb;
    let phase_blacks = [64.0_f32, 68.0, 72.0, 66.0];
    let phase_whites = [4_095.0_f32; 4];
    let gm = build_radial_quad_gain_map(w, h);
    let cell = cfa.cell();
    let build_quad_samples = |with_gain_map: bool, white_f32: f32| -> Vec<u16> {
        let mut out = vec![0_u16; w * h];
        for r in 0..h {
            for c in 0..w {
                let slot = ((r & 1) << 1) | (c & 1);
                let true_lin = if (16..48).contains(&r) && (16..48).contains(&c) {
                    0.25_f32
                } else {
                    match cell[(((r / 2) & 1) << 1) | ((c / 2) & 1)] {
                        CfaColor::Red => 0.62,
                        CfaColor::Green => 0.34,
                        CfaColor::Blue => 0.14,
                    }
                };
                let gain = if with_gain_map {
                    gm.sample_gain_for_plane(r, c, h, w, 0)
                } else {
                    1.0
                };
                let span = white_f32 - phase_blacks[slot];
                out[r * w + c] =
                    round_clamped_u16(phase_blacks[slot] + (true_lin / gain) * span, white_f32);
            }
        }
        out
    };

    let quad_gm = build_quad_samples(true, 4_095.0);
    let gm_slice = std::slice::from_ref(&gm);
    assert!(is_quad_bayer_mosaic_calibrated(
        w,
        h,
        cfa,
        phase_blacks,
        phase_whites,
        gm_slice,
        &quad_gm
    ));
    let remosaiced = remosaic_quad_bayer_with_phase_blacks_f32(
        w,
        h,
        cfa,
        phase_blacks,
        phase_whites,
        gm_slice,
        &quad_gm,
    );
    let broken_scalar = remosaic_quad_bayer_with_phase_blacks_f32(
        w,
        h,
        cfa,
        [64.0; 4],
        phase_whites,
        gm_slice,
        &quad_gm,
    );
    let (spread_ok, max_dev_ok) = phase_spread_of_neutral_patch(&remosaiced, w);
    let (spread_broken, _) = phase_spread_of_neutral_patch(&broken_scalar, w);
    assert!(
        spread_ok < 1.0e-4 && max_dev_ok < 4.0e-4 && spread_broken > 1.0e-3,
        "spread_ok={spread_ok:.6}, max_dev_ok={max_dev_ok:.6}, spread_broken={spread_broken:.6}"
    );

    let quad_dng = encode_test_dng(
        &build_quad_samples(false, 16_383.0),
        (
            PixelSize {
                width: 64,
                height: 64,
            },
            cfa,
        ),
        (SensorBlackLevels::CfaQuad(phase_blacks), 16_383),
        (8_000_000, 100),
    );
    let decoded_quad = decode_dng_mosaic(&quad_dng).unwrap();
    let (dng_spread, dng_dev) =
        phase_spread_of_neutral_patch(&decoded_quad.scene_linear.as_ref().unwrap().cfa_f32, w);
    assert!(
        dng_spread < 5.0e-5 && dng_dev < 1.0e-4,
        "end-to-end Quad-Bayer DNG decode must yield zero checkerboard (spread={dng_spread:.6}, dev={dng_dev:.6})"
    );
}
