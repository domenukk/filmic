//! DNG 1.4–1.7 calibration, `WarpFisheye` odd polynomial, `Lanczos3` LUT, `RATIONAL` `BlackLevel`,
//! `CameraCalibration1/2`, `DefaultCrop`, 4-plane CFA `NoiseProfile`/`GainMap`, and multi-IFD tests.

use dng_io::{
    ANALOG_BALANCE_TAG, BLACK_LEVEL_TAG, BayerCfa, CAMERA_CALIBRATION_1_TAG,
    CAMERA_CALIBRATION_2_TAG, CIE_D50_WHITE_XYZ, DEFAULT_CROP_ORIGIN_TAG, DEFAULT_CROP_SIZE_TAG,
    DngCalibrationInput, DngCompressionMode, DngErrorKind, DngFixVignetteRadialOpcode,
    DngGainMapOpcode, DngOrientation, DngRect, DngSize, DngWarpFisheyeOpcode, ILLUMINANT_D65,
    ILLUMINANT_STD_A, SensorBlackLevels, SensorDngMetadata, SensorRawFormat, Srational, Urational,
    apply_extracted_gain_maps_to_samples, apply_warp_fisheye_rgb_f32, decode_dng_mosaic,
    embed_or_update_dng_xmp_in_place, encode_dng_opcode_list_stream,
    eval_warp_fisheye_source_coord, extract_dng_tiff_metadata, invert_mat3, mat3_mul, mat3_vec3,
    parse_dng_opcode_slice, parse_noise_profile_planes_for_cfa, sample_lanczos3_rgb_f32,
    solve_dng_color_calibration, write_mosaic_dng,
};

struct RawTag {
    tag: u16,
    ft: u16,
    count: u32,
    data: Vec<u8>,
}

impl RawTag {
    fn short(tag: u16, v: u16) -> Self {
        Self {
            tag,
            ft: 3,
            count: 1,
            data: v.to_le_bytes().to_vec(),
        }
    }
    fn shorts(tag: u16, vs: &[u16]) -> Self {
        Self {
            tag,
            ft: 3,
            count: u32::try_from(vs.len()).unwrap(),
            data: vs.iter().flat_map(|v| v.to_le_bytes()).collect(),
        }
    }
    fn long(tag: u16, v: u32) -> Self {
        Self {
            tag,
            ft: 4,
            count: 1,
            data: v.to_le_bytes().to_vec(),
        }
    }
    fn longs(tag: u16, vs: &[u32]) -> Self {
        Self {
            tag,
            ft: 4,
            count: u32::try_from(vs.len()).unwrap(),
            data: vs.iter().flat_map(|v| v.to_le_bytes()).collect(),
        }
    }
    fn bytes(tag: u16, ft: u16, b: &[u8]) -> Self {
        Self {
            tag,
            ft,
            count: u32::try_from(b.len()).unwrap(),
            data: b.to_vec(),
        }
    }
    fn srats(tag: u16, vs: &[(i32, i32)]) -> Self {
        let mut data = Vec::with_capacity(vs.len() * 8);
        for &(n, d) in vs {
            data.extend_from_slice(&n.to_le_bytes());
            data.extend_from_slice(&d.to_le_bytes());
        }
        Self {
            tag,
            ft: 10,
            count: u32::try_from(vs.len()).unwrap(),
            data,
        }
    }
    fn doubles(tag: u16, vs: &[f64]) -> Self {
        Self {
            tag,
            ft: 12,
            count: u32::try_from(vs.len()).unwrap(),
            data: vs.iter().flat_map(|v| v.to_le_bytes()).collect(),
        }
    }
}

fn append_le_ifd(buf: &mut Vec<u8>, mut tags: Vec<RawTag>, next_ifd: u32) -> usize {
    if !buf.len().is_multiple_of(2) {
        buf.push(0);
    }
    tags.sort_by_key(|t| t.tag);
    let ifd_off = buf.len();
    buf.extend_from_slice(&u16::try_from(tags.len()).unwrap().to_le_bytes());
    let mut ool_off = ifd_off + 2 + tags.len() * 12 + 4;
    for t in &tags {
        buf.extend_from_slice(&t.tag.to_le_bytes());
        buf.extend_from_slice(&t.ft.to_le_bytes());
        buf.extend_from_slice(&t.count.to_le_bytes());
        if t.data.len() <= 4 {
            let mut inl = [0_u8; 4];
            inl[..t.data.len()].copy_from_slice(&t.data);
            buf.extend_from_slice(&inl);
        } else {
            buf.extend_from_slice(&u32::try_from(ool_off).unwrap().to_le_bytes());
            ool_off += t.data.len() + (t.data.len() & 1);
        }
    }
    buf.extend_from_slice(&next_ifd.to_le_bytes());
    for t in tags.iter().filter(|t| t.data.len() > 4) {
        buf.extend_from_slice(&t.data);
        if !t.data.len().is_multiple_of(2) {
            buf.push(0);
        }
    }
    ifd_off
}

fn append_blocks(buf: &mut Vec<u8>, blocks: &[Vec<u8>]) -> (Vec<u32>, Vec<u32>) {
    let (mut offs, mut lens) = (
        Vec::with_capacity(blocks.len()),
        Vec::with_capacity(blocks.len()),
    );
    for b in blocks {
        if !buf.len().is_multiple_of(2) {
            buf.push(0);
        }
        offs.push(u32::try_from(buf.len()).unwrap());
        lens.push(u32::try_from(b.len()).unwrap());
        buf.extend_from_slice(b);
    }
    (offs, lens)
}

fn find_ifd0_entry(dng: &[u8], target_tag: u16) -> Option<(u16, u32, usize)> {
    let ifd0 = u32::from_le_bytes(dng[4..8].try_into().ok()?) as usize;
    let cnt = usize::from(u16::from_le_bytes(dng[ifd0..ifd0 + 2].try_into().ok()?));
    for i in 0..cnt {
        let ep = ifd0 + 2 + i * 12;
        let tag = u16::from_le_bytes(dng[ep..ep + 2].try_into().ok()?);
        if tag == target_tag {
            let ft = u16::from_le_bytes(dng[ep + 2..ep + 4].try_into().ok()?);
            let count = u32::from_le_bytes(dng[ep + 4..ep + 8].try_into().ok()?);
            let val_or_off = u32::from_le_bytes(dng[ep + 8..ep + 12].try_into().ok()?) as usize;
            return Some((ft, count, val_or_off));
        }
    }
    None
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "bounded test coordinates convert cleanly from f64 to f32"
)]
fn to_f32(v: f64) -> f32 {
    v as f32
}

#[test]
fn warp_fisheye_uses_exact_dng_1_7_odd_degree_polynomial() {
    let coeffs = [1.05_f64, -0.18, 0.07, -0.025];
    let center = (0.48_f64, 0.52_f64);
    let (w, h) = (80_usize, 60_usize);
    let (wf, hf) = (80.0_f64, 60.0_f64);
    let (cx, cy) = (center.0 * wf, center.1 * hf);
    let max_r = cx.max(wf - cx).hypot(cy.max(hf - cy));

    for &(px, py) in &[(72.5_f64, 54.5_f64), (8.5, 51.5), (61.5, 11.5), (cx, cy)] {
        let (sx, sy) = eval_warp_fisheye_source_coord((px, py), (w, h), center, &coeffs);
        let (dx, dy) = ((px - cx) / max_r, (py - cy) / max_r);
        let r = dx.hypot(dy);
        let (exp_x, exp_y) = if r == 0.0 {
            (cx, cy)
        } else {
            let th = r.atan();
            let f_odd = coeffs[0] * th
                + coeffs[1] * th.powi(3)
                + coeffs[2] * th.powi(5)
                + coeffs[3] * th.powi(7);
            let s = (f_odd / r) * max_r;
            (cx + dx * s, cy + dy * s)
        };
        assert!((sx - exp_x).abs() < 1.0e-11, "sx={sx} exp={exp_x}");
        assert!((sy - exp_y).abs() < 1.0e-11, "sy={sy} exp={exp_y}");

        if r > 0.4 {
            let th = r.atan();
            let f_buggy_even = coeffs[0] * th
                + coeffs[1] * th.powi(2)
                + coeffs[2] * th.powi(3)
                + coeffs[3] * th.powi(4);
            let buggy_x = cx + dx * (f_buggy_even / r) * max_r;
            assert!(
                (sx - buggy_x).abs() > 0.25,
                "odd polynomial must diverge substantially from wrong even powers"
            );
        }
    }

    // Verify 1-plane (52 param bytes) and 3-plane (116 param bytes) encode + parse + image warp.
    let op1 = DngWarpFisheyeOpcode::single_plane(coeffs, center);
    let enc1 = op1.encode_opcode_bytes(0);
    assert_eq!(enc1.len(), 16 + 52);
    let op3 = DngWarpFisheyeOpcode {
        plane_coeffs: vec![
            [1.02, -0.12, 0.04, -0.01],
            [1.00, -0.10, 0.03, -0.008],
            [0.98, -0.08, 0.02, -0.006],
        ],
        optical_center: center,
    };
    let enc3 = op3.encode_opcode_bytes(0);
    assert_eq!(enc3.len(), 16 + 116);
    let parsed = parse_dng_opcode_slice(&encode_dng_opcode_list_stream(&[enc1, enc3]));
    assert_eq!(parsed.warp_fisheye, vec![op1, op3.clone()]);

    // Linear gradient image: 3-plane fisheye produces distinct R/G/B samples matching odd polynomial.
    let mut grad: Vec<[f32; 3]> = (0..h)
        .flat_map(|r| {
            (0..w).map(move |c| {
                let fx = u16::try_from(c).map_or(0.0, f32::from) / 80.0;
                let fy = u16::try_from(r).map_or(0.0, f32::from) / 60.0;
                [fx, fy, f32::midpoint(fx, fy)]
            })
        })
        .collect();
    let orig = grad.clone();
    apply_warp_fisheye_rgb_f32(&mut grad, w, h, std::slice::from_ref(&op3));
    let (tx, ty) = (64_usize, 44_usize);
    let out_px = grad[ty * w + tx];
    for ch in 0..3 {
        let (xw, yw) =
            eval_warp_fisheye_source_coord((64.5, 44.5), (w, h), center, &op3.plane_coeffs[ch]);
        let oracle = sample_lanczos3_rgb_f32(&orig, (w, h), to_f32(xw - 0.5), to_f32(yw - 0.5));
        assert!((out_px[ch] - oracle[ch]).abs() < 1.0e-5);
    }
    assert!((out_px[0] - out_px[2]).abs() > 1.0e-3);
}

#[test]
fn lanczos3_1025_entry_lut_matches_analytic_sinc_kernel_within_1e5() {
    let flat = vec![[0.42_f32, 0.73, 1.85]; 16 * 16];
    let exact_lanczos = |d: f64| -> f64 {
        let a = d.abs();
        if a < 1.0e-9 {
            1.0
        } else if a >= 3.0 {
            0.0
        } else {
            let px = std::f64::consts::PI * a;
            let px3 = px / 3.0;
            (px.sin() * px3.sin()) / (px * px3)
        }
    };
    let impulse: Vec<[f32; 3]> = (0..16 * 16)
        .map(|i| {
            if i == 8 * 16 + 8 {
                [1.0, 2.0, 0.5]
            } else {
                [0.0; 3]
            }
        })
        .collect();
    for step in 0..100_u32 {
        let frac = f64::from(step) * 0.009_7;
        let dc = sample_lanczos3_rgb_f32(&flat, (16, 16), to_f32(7.0 + frac), to_f32(7.0 + frac));
        assert!((dc[0] - 0.42).abs() < 1.0e-6 && (dc[2] - 1.85).abs() < 2.0e-6);

        let fx = 7.0 + frac;
        let taps: [f64; 6] = std::array::from_fn(|k| {
            let ku = u32::try_from(k).unwrap_or(0);
            exact_lanczos(fx - (5.0 + f64::from(ku)))
        });
        let sum: f64 = taps.iter().sum();
        let exp_w = to_f32(taps[3] / sum);
        let got = sample_lanczos3_rgb_f32(&impulse, (16, 16), to_f32(fx), 8.0);
        assert!(
            (got[0] - exp_w).abs() < 1.0e-5,
            "LUT error {} at frac={frac}",
            (got[0] - exp_w).abs()
        );
    }
}

fn assert_mat3_close(actual: &[[f32; 3]; 3], expected: &[[f32; 3]; 3], tol: f32, label: &str) {
    for (r, (actual_row, expected_row)) in actual.iter().zip(expected.iter()).enumerate() {
        for (c, (&got, &exp)) in actual_row.iter().zip(expected_row.iter()).enumerate() {
            assert!((got - exp).abs() < tol, "{label}[{r}][{c}] mismatch");
        }
    }
}

#[test]
fn solve_from_forward_pair_incorporates_analog_balance_and_camera_calibration_1_2() {
    let fm1 = [
        [0.45_f32, 0.36, 0.154_22],
        [0.21, 0.72, 0.07],
        [0.02, 0.09, 0.715_21],
    ];
    let fm2 = [
        [0.42_f32, 0.40, 0.144_22],
        [0.24, 0.69, 0.07],
        [0.01, 0.11, 0.705_21],
    ];
    let cm1 = [
        [0.72_f32, -0.18, -0.06],
        [-0.45, 1.24, 0.24],
        [-0.09, 0.21, 0.68],
    ];
    let cm2 = [
        [0.64_f32, -0.12, -0.05],
        [-0.38, 1.18, 0.22],
        [-0.07, 0.17, 0.59],
    ];
    // Non-diagonal per-unit crosstalk CameraCalibration1/2 + non-unit AnalogBalance.
    let cc1 = [
        [1.06_f32, 0.08, -0.03],
        [0.05, 0.97, 0.02],
        [-0.02, 0.06, 1.04],
    ];
    let cc2 = [
        [0.95_f32, -0.06, 0.02],
        [-0.03, 1.03, -0.01],
        [0.03, -0.04, 0.96],
    ];
    let ab = [1.25_f32, 1.0, 1.40];
    let cn = [0.58_f32, 1.0, 0.68];

    let with_cc = solve_dng_color_calibration(&DngCalibrationInput {
        calib_illum_1: Some(ILLUMINANT_STD_A),
        calib_illum_2: Some(ILLUMINANT_D65),
        color_matrix_1: Some(cm1),
        color_matrix_2: Some(cm2),
        forward_matrix_1: Some(fm1),
        forward_matrix_2: Some(fm2),
        camera_calib_1: Some(cc1),
        camera_calib_2: Some(cc2),
        analog_balance: Some(ab),
        as_shot_neutral: Some(cn),
        ..DngCalibrationInput::default()
    });
    let without_cc = solve_dng_color_calibration(&DngCalibrationInput {
        calib_illum_1: Some(ILLUMINANT_STD_A),
        calib_illum_2: Some(ILLUMINANT_D65),
        color_matrix_1: Some(cm1),
        color_matrix_2: Some(cm2),
        forward_matrix_1: Some(fm1),
        forward_matrix_2: Some(fm2),
        as_shot_neutral: Some(cn),
        ..DngCalibrationInput::default()
    });

    // Exact DNG 1.7.1.0 §6 check: CameraToXYZ_D50 = FM(g) * D * (AB * CC(g))^-1.
    let g = with_cc.mired_weight_g;
    let fm_g = dng_io::blend_mat3(&fm1, &fm2, g);
    let cc_g = dng_io::blend_mat3(&cc1, &cc2, g);
    let ab_cc: [[f32; 3]; 3] = std::array::from_fn(|r| std::array::from_fn(|c| ab[r] * cc_g[r][c]));
    let inv_ab_cc = invert_mat3(&ab_cc).expect("invertible AB*CC");
    let ref_neutral = mat3_vec3(&inv_ab_cc, cn);
    let d_inv: [[f32; 3]; 3] =
        std::array::from_fn(|r| std::array::from_fn(|c| inv_ab_cc[r][c] / ref_neutral[r]));
    let expected_raw_d50 = mat3_mul(&fm_g, &d_inv);
    assert_mat3_close(
        &with_cc.raw_cam_to_xyz_d50,
        &expected_raw_d50,
        1.0e-5,
        "raw_cam_to_xyz_d50",
    );
    // Camera neutral maps exactly to D50 white point.
    let d50_from_neutral = mat3_vec3(&with_cc.raw_cam_to_xyz_d50, cn);
    for i in 0..3 {
        assert!((d50_from_neutral[i] - CIE_D50_WHITE_XYZ[i]).abs() < 1.0e-5);
    }
    // Saturated primary transforms through `cam_to_xyz_d50 * (wb_gains * p)` match exact DNG §6!
    let p_cam = [0.9_f32, 0.2, 0.1];
    let p_wb = std::array::from_fn(|i| p_cam[i] * with_cc.wb_gains[i]);
    let xyz_pipeline = mat3_vec3(&with_cc.cam_to_xyz_d50, p_wb);
    let xyz_spec = mat3_vec3(&expected_raw_d50, p_cam);
    for i in 0..3 {
        assert!(
            (xyz_pipeline[i] - xyz_spec[i]).abs() < 1.0e-5,
            "wb-factored XYZ mismatch on axis {i}: got={} spec={}",
            xyz_pipeline[i],
            xyz_spec[i]
        );
    }
    // Must differ noticeably from ignoring CC and AB!
    let diff: f32 = (0..3)
        .flat_map(|r| {
            (0..3).map(move |c| {
                (with_cc.cam_to_xyz_d50[r][c] - without_cc.cam_to_xyz_d50[r][c]).abs()
            })
        })
        .sum();
    assert!(
        diff > 0.025,
        "AB*CC must materially alter cam_to_xyz_d50 (diff={diff})"
    );
}

#[test]
fn writer_emits_exact_rational_black_level_camera_calibration_1_2_and_default_crop() {
    let size = DngSize {
        width: 16,
        height: 12,
    };
    let samples: Vec<u16> = (0_u16..192).map(|i| 100 + i * 17).collect();
    let raw_le: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let frac_blacks = [64.25_f32, 64.5, 64.125, 63.875];
    let cc1 = [1.04_f32, 0.02, -0.01, 0.01, 0.99, 0.0, 0.0, 0.03, 1.02];
    let cc2 = [0.97_f32, -0.01, 0.02, -0.02, 1.01, 0.01, 0.01, -0.02, 0.98];
    let ab = [1.15_f32, 1.0, 1.28];
    let crop = DngRect {
        x: 2,
        y: 2,
        width: 12,
        height: 8,
    };
    let meta = SensorDngMetadata {
        cfa: BayerCfa::Bggr,
        orientation: DngOrientation::LeftBottom,
        black_levels: SensorBlackLevels::CfaQuad(frac_blacks),
        camera_white_level: Some(16_383),
        color_matrix_1: Some([
            Srational(7_200, 10_000),
            Srational(-1_800, 10_000),
            Srational(-600, 10_000),
            Srational(-4_500, 10_000),
            Srational(12_400, 10_000),
            Srational(2_400, 10_000),
            Srational(-900, 10_000),
            Srational(2_100, 10_000),
            Srational(6_800, 10_000),
        ]),
        calibration_illuminant_1: Some(17),
        calibration_illuminant_2: Some(21),
        as_shot_neutral: Some([
            Urational(5_500, 10_000),
            Urational(10_000, 10_000),
            Urational(6_500, 10_000),
        ]),
        compression: DngCompressionMode::ArchivalLossless,
        ..SensorDngMetadata::default()
    }
    .with_camera_calibration_1(cc1)
    .with_camera_calibration_2(cc2)
    .with_analog_balance(ab)
    .with_default_crop(crop);

    let mut dng = Vec::new();
    write_mosaic_dng(&mut dng, &raw_le, size, &meta).expect("write DNG");

    // Tag-level verification: BlackLevel is TIFF RATIONAL (5), CC1/CC2 are SRATIONAL (10).
    let (bl_ft, bl_cnt, _) = find_ifd0_entry(&dng, BLACK_LEVEL_TAG).expect("BlackLevel tag");
    assert_eq!(
        (bl_ft, bl_cnt),
        (5, 4),
        "fractional BlackLevel must be RATIONAL[4]"
    );
    let (cc1_ft, cc1_cnt, _) = find_ifd0_entry(&dng, CAMERA_CALIBRATION_1_TAG).expect("CC1 tag");
    assert_eq!((cc1_ft, cc1_cnt), (10, 9));
    let (cc2_ft, cc2_cnt, _) = find_ifd0_entry(&dng, CAMERA_CALIBRATION_2_TAG).expect("CC2 tag");
    assert_eq!((cc2_ft, cc2_cnt), (10, 9));
    let (ab_ft, ab_cnt, _) = find_ifd0_entry(&dng, ANALOG_BALANCE_TAG).expect("AB tag");
    assert_eq!((ab_ft, ab_cnt), (5, 3));
    assert!(find_ifd0_entry(&dng, DEFAULT_CROP_ORIGIN_TAG).is_some());
    assert!(find_ifd0_entry(&dng, DEFAULT_CROP_SIZE_TAG).is_some());

    let decoded = decode_dng_mosaic(&dng).expect("round-trip decode");
    assert_eq!(decoded.samples, samples);
    assert_eq!(decoded.default_crop, Some(crop));
    assert_eq!(decoded.orientation, DngOrientation::LeftBottom);
    for (i, (&got, &expected)) in decoded
        .black_levels
        .iter()
        .zip(frac_blacks.iter())
        .enumerate()
    {
        assert!(
            (got - expected).abs() < 1.0e-4,
            "phase {i}: got={got} expected={expected}"
        );
    }
    let dec_cc1 = decoded
        .metadata
        .calibration_input
        .camera_calib_1
        .expect("decoded CC1");
    let dec_cc2 = decoded
        .metadata
        .calibration_input
        .camera_calib_2
        .expect("decoded CC2");
    let dec_ab = decoded
        .metadata
        .calibration_input
        .analog_balance
        .expect("decoded AB");
    for i in 0..9 {
        assert!((dec_cc1[i / 3][i % 3] - cc1[i]).abs() < 2.0e-4);
        assert!((dec_cc2[i / 3][i % 3] - cc2[i]).abs() < 2.0e-4);
    }
    for i in 0..3 {
        assert!((dec_ab[i] - ab[i]).abs() < 2.0e-4);
    }
}

#[test]
fn four_plane_noise_profile_and_gain_map_respect_bggr_grbg_gbrg_cfa_orders() {
    let (sr, or) = (1.0e-4_f32, 1.0e-6_f32);
    let (sg1, og1) = (2.0e-4_f32, 2.0e-6_f32);
    let (sg2, og2) = (3.0e-4_f32, 3.0e-6_f32);
    let (sb, ob) = (4.0e-4_f32, 4.0e-6_f32);
    let cases = [
        (BayerCfa::Rggb, [sr, or, sg1, og1, sg2, og2, sb, ob]),
        (BayerCfa::Bggr, [sb, ob, sg1, og1, sg2, og2, sr, or]),
        (BayerCfa::Grbg, [sg1, og1, sr, or, sb, ob, sg2, og2]),
        (BayerCfa::Gbrg, [sg1, og1, sb, ob, sr, or, sg2, og2]),
    ];
    for (cfa, vals) in cases {
        let (_, (a_rgb, b_rgb)) = parse_noise_profile_planes_for_cfa(&vals, cfa).expect("noise");
        assert!((a_rgb[0] - sr).abs() < 1.0e-9, "{cfa:?} R shot");
        assert!((a_rgb[1] - 2.5e-4).abs() < 1.0e-9, "{cfa:?} G shot");
        assert!((a_rgb[2] - sb).abs() < 1.0e-9, "{cfa:?} B shot");
        assert!((b_rgb[0] - or).abs() < 1.0e-10, "{cfa:?} R read");
        assert!((b_rgb[1] - 2.5e-6).abs() < 1.0e-10, "{cfa:?} G read");
        assert!((b_rgb[2] - ob).abs() < 1.0e-10, "{cfa:?} B read");

        // Spatial 2x2 blacklevels + 4-plane GainMap on every CFA order.
        let blacks = [100_u16, 200, 300, 400];
        let whites = [10_000_u16, 12_000, 14_000, 16_000];
        let phase_gains = [1.5_f32, 2.0, 2.5, 3.0];
        let gm4 = DngGainMapOpcode {
            top: 0,
            left: 0,
            bottom: 4,
            right: 4,
            plane: 0,
            planes: 1,
            row_pitch: 1,
            col_pitch: 1,
            points_v: 1,
            points_h: 1,
            map_spacing_v: 1.0,
            map_spacing_h: 1.0,
            map_origin_v: 0.0,
            map_origin_h: 0.0,
            map_planes: 4,
            gains: phase_gains.to_vec(),
        };
        let mut s = vec![1_100_u16; 16];
        apply_extracted_gain_maps_to_samples(&[gm4], 4, 4, cfa, blacks, whites, &mut s);
        for r in 0..4 {
            for c in 0..4 {
                let p = ((r & 1) << 1) | (c & 1);
                let exp = f32::from(blacks[p]) + (1_100.0 - f32::from(blacks[p])) * phase_gains[p];
                assert!(
                    (f32::from(s[r * 4 + c]) - exp.round()).abs() < 0.5,
                    "{cfa:?} ({r},{c})"
                );
            }
        }
    }
}

fn append_poison_preview_ifd(
    buf: &mut Vec<u8>,
    prev_off: u32,
    prev_cnt: u32,
    poison_op3: &[u8],
) -> usize {
    append_le_ifd(
        buf,
        vec![
            RawTag::long(0x00FE, 1),
            RawTag::long(0x0100, 4),
            RawTag::long(0x0101, 4),
            RawTag::shorts(0x0102, &[8, 8, 8]),
            RawTag::short(0x0103, 1),
            RawTag::short(0x0106, 2),
            RawTag::long(0x0111, prev_off),
            RawTag::short(0x0115, 3),
            RawTag::long(0x0117, prev_cnt),
            RawTag::short(0xC61A, 9_999),
            RawTag::long(0xC61D, 255),
            RawTag::srats(0xC621, &[(99_999, 10_000); 9]),
            RawTag::bytes(0xC74E, 7, poison_op3),
            RawTag::doubles(0xC761, &[0.2, 0.04]),
        ],
        0,
    )
}

#[test]
fn multi_ifd_preview_and_subifd0_raw_ignores_preview_poison_and_never_duplicates_opcodes() {
    let (w, h) = (12_u32, 8_u32);
    let raw_samples: Vec<u16> = (0_u16..96).map(|i| 256 + i * 33).collect();
    let raw_bytes: Vec<u8> = raw_samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let thumb_bytes = vec![42_u8; 4 * 4 * 3];

    let real_vig = DngFixVignetteRadialOpcode {
        coeffs: [0.22, 0.0, 0.0, 0.0, 0.0],
        optical_center: (0.5, 0.5),
    };
    let real_op3 = encode_dng_opcode_list_stream(&[real_vig.encode_opcode_bytes(0)]);
    let poison_op3 = encode_dng_opcode_list_stream(&[DngFixVignetteRadialOpcode {
        coeffs: [3.5, 0.0, 0.0, 0.0, 0.0],
        optical_center: (0.1, 0.9),
    }
    .encode_opcode_bytes(0)]);

    let mut dng = vec![b'I', b'I', 0x2A, 0x00, 0, 0, 0, 0];
    let (thumb_o, thumb_c) = append_blocks(&mut dng, std::slice::from_ref(&thumb_bytes));
    let (raw_o, raw_c) = append_blocks(&mut dng, &[raw_bytes]);
    let (prev_o, prev_c) = append_blocks(&mut dng, &[thumb_bytes]);

    // SubIFDs[0]: primary full-resolution BGGR raw image (NewSubFileType = 0).
    let raw_ifd = append_le_ifd(
        &mut dng,
        vec![
            RawTag::long(0x00FE, 0),
            RawTag::long(0x0100, w),
            RawTag::long(0x0101, h),
            RawTag::short(0x0102, 16),
            RawTag::short(0x0103, 1),
            RawTag::short(0x0106, 32_803),
            RawTag::long(0x0111, raw_o[0]),
            RawTag::short(0x0115, 1),
            RawTag::long(0x0116, h),
            RawTag::long(0x0117, raw_c[0]),
            RawTag::shorts(0x828D, &[2, 2]),
            RawTag::bytes(0x828E, 1, &[2, 1, 1, 0]), // BGGR
            RawTag::shorts(0xC619, &[2, 2]),
            RawTag::shorts(0xC61A, &[64, 65, 66, 67]),
            RawTag::long(0xC61D, 16_383),
            RawTag::bytes(0xC74E, 7, &real_op3),
            RawTag::doubles(
                0xC761,
                &[
                    4.0e-4, 4.0e-6, 2.0e-4, 2.0e-6, 2.0e-4, 2.0e-6, 1.0e-4, 1.0e-6,
                ],
            ),
        ],
        0,
    );
    let preview_sub = append_poison_preview_ifd(&mut dng, prev_o[0], prev_c[0], &poison_op3);
    let preview_ifd1 = append_poison_preview_ifd(&mut dng, prev_o[0], prev_c[0], &poison_op3);

    let cm1_rats = [
        (7_000, 10_000),
        (-1_500, 10_000),
        (-500, 10_000),
        (-4_000, 10_000),
        (12_000, 10_000),
        (2_000, 10_000),
        (-800, 10_000),
        (2_000, 10_000),
        (6_500, 10_000),
    ];
    let ifd0 = append_le_ifd(
        &mut dng,
        vec![
            RawTag::long(0x00FE, 1),
            RawTag::long(0x0100, 4),
            RawTag::long(0x0101, 4),
            RawTag::shorts(0x0102, &[8, 8, 8]),
            RawTag::short(0x0103, 1),
            RawTag::short(0x0106, 2),
            RawTag::long(0x0111, thumb_o[0]),
            RawTag::short(0x0112, 6),
            RawTag::short(0x0115, 3),
            RawTag::long(0x0117, thumb_c[0]),
            RawTag::longs(
                0x014A,
                &[
                    u32::try_from(raw_ifd).unwrap(),
                    u32::try_from(preview_sub).unwrap(),
                ],
            ),
            RawTag::bytes(0xC612, 1, &[1, 6, 0, 0]),
            RawTag::short(0xC61A, 12),
            RawTag::srats(0xC621, &cm1_rats),
            RawTag::bytes(0xC74E, 7, &poison_op3),
        ],
        u32::try_from(preview_ifd1).unwrap(),
    );
    dng[4..8].copy_from_slice(&u32::try_from(ifd0).unwrap().to_le_bytes());

    let meta = extract_dng_tiff_metadata(&dng);
    assert_eq!(meta.photometric, Some(32_803));
    assert_eq!(meta.samples_per_pixel, Some(1));
    assert_eq!(meta.black_levels_f32, Some([64.0, 65.0, 66.0, 67.0]));
    assert_eq!(meta.white_levels_f32, Some([16_383.0; 4]));
    assert_eq!(meta.opcodes.vignette_radial_3, vec![real_vig]);
    let (a_rgb, _) = meta.noise_profile_rgb.expect("BGGR noise mapped");
    assert!((a_rgb[0] - 1.0e-4).abs() < 1.0e-9 && (a_rgb[2] - 4.0e-4).abs() < 1.0e-9);

    let dec = decode_dng_mosaic(&dng).expect("decode SubIFDs[0]");
    assert_eq!(dec.samples, raw_samples);
    assert_eq!(dec.cfa, BayerCfa::Bggr);
    assert_eq!(dec.orientation, DngOrientation::RightTop);
    assert!(dec.calibration.has_camera_matrix);
}

#[test]
fn black_level_delta_h_v_normalizes_by_white_minus_total_black_per_dng_spec_section_5() {
    // DNG 1.7.1.0 §5: norm = (raw - (BlackLevel + DeltaV + DeltaH)) / (WhiteLevel - (BlackLevel + DeltaV + DeltaH)).
    // Use large deltas so (WhiteLevel - total_black) differs sharply from (WhiteLevel - base_black).
    let (w, h) = (4_usize, 4_usize);
    let base_black = 100_u16;
    let white_level = 1_100_u32;
    let delta_h = [0_i32, 100, 200, 300];
    let delta_v = [0_i32, 50, 150, 250];
    let mut raw_samples = Vec::with_capacity(w * h);
    for &row_d in &delta_v {
        for (x, &col_d) in delta_h.iter().enumerate() {
            let tb = i32::from(base_black) + col_d + row_d;
            let s = if x == 0 {
                u16::try_from(tb).unwrap()
            } else if x == 3 {
                u16::try_from(white_level).unwrap()
            } else {
                u16::try_from(tb + (i32::try_from(white_level).unwrap() - tb) / 2).unwrap()
            };
            raw_samples.push(s);
        }
    }
    let raw_bytes: Vec<u8> = raw_samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut dng = vec![b'I', b'I', 0x2A, 0x00, 0, 0, 0, 0];
    let (so, sc) = append_blocks(&mut dng, &[raw_bytes]);
    let horiz_srats: Vec<(i32, i32)> = delta_h.iter().map(|&d| (d, 1)).collect();
    let vert_srats: Vec<(i32, i32)> = delta_v.iter().map(|&d| (d, 1)).collect();
    let ifd0 = append_le_ifd(
        &mut dng,
        vec![
            RawTag::long(0x00FE, 0),
            RawTag::long(0x0100, u32::try_from(w).unwrap()),
            RawTag::long(0x0101, u32::try_from(h).unwrap()),
            RawTag::short(0x0102, 16),
            RawTag::short(0x0103, 1),
            RawTag::short(0x0106, 32_803),
            RawTag::long(0x0111, so[0]),
            RawTag::short(0x0115, 1),
            RawTag::long(0x0116, u32::try_from(h).unwrap()),
            RawTag::long(0x0117, sc[0]),
            RawTag::shorts(0x828D, &[2, 2]),
            RawTag::bytes(0x828E, 1, &[0, 1, 1, 2]),
            RawTag::bytes(0xC612, 1, &[1, 4, 0, 0]),
            RawTag::short(0xC61A, base_black),
            RawTag::srats(0xC61B, &horiz_srats),
            RawTag::srats(0xC61C, &vert_srats),
            RawTag::long(0xC61D, white_level),
        ],
        0,
    );
    dng[4..8].copy_from_slice(&u32::try_from(ifd0).unwrap().to_le_bytes());

    let dec = decode_dng_mosaic(&dng).expect("decode DNG with BlackLevelDeltaH/V");
    let norm = dec.float_samples.expect("normalized float_samples");
    for y in 0..h {
        for x in 0..w {
            let tb =
                f32::from(u16::try_from(i32::from(base_black) + delta_h[x] + delta_v[y]).unwrap());
            let wl = f32::from(u16::try_from(white_level).unwrap());
            let exp = (f32::from(raw_samples[y * w + x]) - tb) / (wl - tb).max(1.0);
            let got = norm[y * w + x];
            assert!((got - exp).abs() < 1.0e-6, "({x},{y}): got={got} exp={exp}");
            if x == 0 {
                assert!(got.abs() < 1.0e-6, "black pixel must map to 0.0, got {got}");
            } else if x == 3 {
                assert!(
                    (got - 1.0).abs() < 1.0e-6,
                    "white-level pixel must map to exact 1.0 per DNG §5, got {got}"
                );
            }
        }
    }
}

fn build_synthetic_error_dng(
    compression: u16,
    cfa_dim: &[u16],
    cfa_pat: &[u8],
    strip_payload: Option<&[u8]>,
) -> Vec<u8> {
    let mut dng = vec![b'I', b'I', 0x2A, 0x00, 0, 0, 0, 0];
    let (strip_off, strip_cnt) = match strip_payload {
        Some(bytes) => {
            let (offsets, counts) = append_blocks(&mut dng, &[bytes.to_vec()]);
            (offsets[0], counts[0])
        }
        None => (4_096, 32), // deliberately points past EOF
    };
    let ifd0 = append_le_ifd(
        &mut dng,
        vec![
            RawTag::long(0x00FE, 0),
            RawTag::long(0x0100, 4),
            RawTag::long(0x0101, 4),
            RawTag::short(0x0102, 16),
            RawTag::short(0x0103, compression),
            RawTag::short(0x0106, 32_803),
            RawTag::long(0x0111, strip_off),
            RawTag::short(0x0115, 1),
            RawTag::long(0x0116, 4),
            RawTag::long(0x0117, strip_cnt),
            RawTag::shorts(0x828D, cfa_dim),
            RawTag::bytes(0x828E, 1, cfa_pat),
        ],
        0,
    );
    dng[4..8].copy_from_slice(&u32::try_from(ifd0).unwrap().to_le_bytes());
    dng
}

#[test]
fn typed_dng_error_kinds_cover_invalid_header_compression_cfa_truncation_and_dimensions() {
    // 1. UnsupportedFormat: non-TIFF header, unknown Android RAW format, and unsupported compression.
    let bad_hdr = decode_dng_mosaic(b"NOT_A_TIFF_BUFFER").expect_err("non-TIFF must fail");
    assert!(matches!(bad_hdr.kind, DngErrorKind::UnsupportedFormat));

    let bad_fmt = SensorRawFormat::from_android_image_format(999).expect_err("unknown format");
    assert!(matches!(bad_fmt.kind, DngErrorKind::UnsupportedFormat));

    let unsupported_comp = build_synthetic_error_dng(9_999, &[2, 2], &[0, 1, 1, 2], Some(&[0; 32]));
    let comp_err = decode_dng_mosaic(&unsupported_comp).expect_err("unsupported compression");
    assert!(matches!(comp_err.kind, DngErrorKind::UnsupportedFormat));

    // 2. UnsupportedCfa: valid TIFF/DNG with non-2x2 CFA repeat dimensions (3x3).
    let bad_cfa =
        build_synthetic_error_dng(1, &[3, 3], &[0, 1, 2, 1, 0, 1, 2, 1, 0], Some(&[0_u8; 32]));
    let cfa_err = decode_dng_mosaic(&bad_cfa).expect_err("non-2x2 CFA must fail");
    assert!(matches!(cfa_err.kind, DngErrorKind::UnsupportedCfa));

    // 3. Decode: truncated strip payload and corrupt Deflate strip stream.
    let trunc_strip = build_synthetic_error_dng(1, &[2, 2], &[0, 1, 1, 2], None);
    let trunc_err = decode_dng_mosaic(&trunc_strip).expect_err("truncated strip must fail");
    assert!(matches!(trunc_err.kind, DngErrorKind::Decode));

    let bad_deflate = build_synthetic_error_dng(8, &[2, 2], &[0, 1, 1, 2], Some(b"NOT_ZLIB"));
    let deflate_err = decode_dng_mosaic(&bad_deflate).expect_err("corrupt zlib must fail");
    assert!(matches!(deflate_err.kind, DngErrorKind::Decode));

    // 4. InvalidInput: zero dimensions, mismatched raw byte length, and empty XMP update.
    let meta = SensorDngMetadata::default();
    let mut out = Vec::new();
    let zero_dim_err = write_mosaic_dng(
        &mut out,
        &[],
        DngSize {
            width: 0,
            height: 4,
        },
        &meta,
    )
    .expect_err("zero dimensions must fail");
    assert!(matches!(zero_dim_err.kind, DngErrorKind::InvalidInput));

    let short_raw_err = write_mosaic_dng(
        &mut out,
        &[0_u8; 4],
        DngSize {
            width: 4,
            height: 4,
        },
        &meta,
    )
    .expect_err("short RAW buffer must fail");
    assert!(matches!(short_raw_err.kind, DngErrorKind::InvalidInput));

    let mut empty_dng = Vec::new();
    let xmp_err = embed_or_update_dng_xmp_in_place(&mut empty_dng, &[])
        .expect_err("empty XMP payload must fail");
    assert!(matches!(xmp_err.kind, DngErrorKind::InvalidInput));
}
