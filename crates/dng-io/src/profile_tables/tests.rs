//! Unit tests for DNG 1.4/1.7 `ProfileHueSatMap`, `ProfileLookTable`, `ProfileToneCurve`,
//! malformed-table fuzz safety, and `6×6` Fujifilm X-Trans CFA recognition & DNG round-trip.

use super::*;
use crate::{
    DngCompressionMode, DngProfileAndCfaSpec, DngSize, PostRawExposureMetadata, RawCfaLayout,
    SensorBlackLevels, SensorDngMetadata, SensorDngOpticalCalibration, Srational, Urational,
    XTransCfaPattern, decode_dng_xtrans_mosaic, extract_dng_profile_tables,
    extract_dng_tiff_metadata, solve_dng_color_calibration, write_mosaic_dng_with_profile_and_cfa,
};

const TOL_STRICT: f32 = 1.0e-5;
const TOL_HSV: f32 = 1.0e-4;
const SAMPLE_DNG_W: u32 = 12;
const SAMPLE_DNG_H: u32 = 12;
const RAW_WHITE_LEVEL: u32 = 4_095;
const RAW_BLACK_LEVEL: u16 = 64;
const MID_SIGNAL_U16: u16 = 2_048;
const HUE_DIVS_TEST: u32 = 6;
const SAT_DIVS_TEST: u32 = 3;
const VAL_DIVS_TEST: u32 = 2;
const LOOK_HUE_DIVS: u32 = 4;
const LOOK_SAT_DIVS: u32 = 2;
const LOOK_VAL_DIVS: u32 = 3;

fn build_synthetic_hue_sat_map(
    dims: DngHueSatMapDims,
    encoding: DngProfileTableEncoding,
    hue_shift_base: f32,
    sat_scale_hi: f32,
    val_scale_hi: f32,
) -> DngHueSatMap {
    let h_n = dims.hue_divisions as usize;
    let s_n = dims.sat_divisions as usize;
    let v_n = dims.val_divisions as usize;
    let mut floats = Vec::with_capacity(h_n * s_n * v_n * 3);
    for vi in 0..v_n {
        let vf = if v_n <= 1 {
            1.0
        } else {
            f32::from(u16::try_from(vi).unwrap()) / f32::from(u16::try_from(v_n - 1).unwrap())
        };
        for hi in 0..h_n {
            let hf = f32::from(u16::try_from(hi).unwrap()) / f32::from(u16::try_from(h_n).unwrap());
            for si in 0..s_n {
                if si == 0 {
                    floats.extend_from_slice(&[0.0, 1.0, 1.0]);
                } else {
                    let sf = f32::from(u16::try_from(si).unwrap())
                        / f32::from(u16::try_from(s_n - 1).unwrap());
                    let hue_shift = hue_shift_base * (1.0 + 0.5 * hf);
                    let sat_scale = 1.0 + (sat_scale_hi - 1.0) * sf;
                    let val_scale = 1.0 + (val_scale_hi - 1.0) * vf * sf;
                    floats.extend_from_slice(&[hue_shift, sat_scale, val_scale]);
                }
            }
        }
    }
    DngHueSatMap::from_flat_floats(dims, encoding, &floats).expect("valid synthetic HSV map")
}

fn build_roundtrip_profile_tables() -> DngProfileTables {
    let hs_dims = DngHueSatMapDims {
        hue_divisions: HUE_DIVS_TEST,
        sat_divisions: SAT_DIVS_TEST,
        val_divisions: VAL_DIVS_TEST,
    };
    let look_dims = DngHueSatMapDims {
        hue_divisions: LOOK_HUE_DIVS,
        sat_divisions: LOOK_SAT_DIVS,
        val_divisions: LOOK_VAL_DIVS,
    };
    let map1 =
        build_synthetic_hue_sat_map(hs_dims, DngProfileTableEncoding::Srgb, 12.0, 1.25, 1.05);
    let map2 =
        build_synthetic_hue_sat_map(hs_dims, DngProfileTableEncoding::Srgb, -8.0, 0.85, 0.95);
    let look =
        build_synthetic_hue_sat_map(look_dims, DngProfileTableEncoding::Linear, 4.0, 1.10, 1.08);
    let curve = DngProfileToneCurve::from_points(vec![
        [0.0, 0.0],
        [0.18, 0.14],
        [0.50, 0.55],
        [0.85, 0.91],
        [1.0, 1.0],
    ])
    .expect("valid tone curve");
    DngProfileTables {
        hue_sat_map_1: Some(map1),
        hue_sat_map_2: Some(map2),
        look_table: Some(look),
        tone_curve: Some(curve),
        warnings: Vec::new(),
    }
}

#[test]
fn dng_profile_tables_roundtrip_write_and_parse_end_to_end() {
    let tables = build_roundtrip_profile_tables();
    let pixel_count = (SAMPLE_DNG_W as usize) * (SAMPLE_DNG_H as usize);
    let raw_le: Vec<u8> = (0..pixel_count)
        .flat_map(|_| MID_SIGNAL_U16.to_le_bytes())
        .collect();
    let identity_cm = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0].map(Srational::from_f32);
    let meta = SensorDngMetadata {
        black_levels: SensorBlackLevels::Scalar(RAW_BLACK_LEVEL),
        camera_white_level: Some(RAW_WHITE_LEVEL),
        color_matrix_1: Some(identity_cm),
        color_matrix_2: Some(identity_cm),
        calibration_illuminant_1: Some(17),
        calibration_illuminant_2: Some(21),
        as_shot_neutral: Some([Urational(10_000, 10_000); 3]),
        compression: DngCompressionMode::FastCaptureStaging,
        ..SensorDngMetadata::default()
    };

    let mut dng_bytes = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut dng_bytes,
        &raw_le,
        DngSize {
            width: SAMPLE_DNG_W,
            height: SAMPLE_DNG_H,
        },
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
        DngProfileAndCfaSpec {
            cfa_layout: None,
            profile_tables: Some(&tables),
        },
    )
    .expect("write DNG with profile tables");

    let parsed_meta = extract_dng_tiff_metadata(&dng_bytes);
    let fast_tables = extract_dng_profile_tables(&dng_bytes);
    assert_eq!(parsed_meta.profile_tables, tables);
    assert_eq!(fast_tables, tables);
    assert_eq!(parsed_meta.profile_tables.warnings, Vec::new());
    assert_eq!(
        parsed_meta
            .profile_tables
            .hue_sat_map_1
            .as_ref()
            .unwrap()
            .encoding,
        DngProfileTableEncoding::Srgb
    );
    assert_eq!(
        parsed_meta
            .profile_tables
            .look_table
            .as_ref()
            .unwrap()
            .encoding,
        DngProfileTableEncoding::Linear
    );
}

#[test]
fn dual_illuminant_interpolation_trilinear_hsv_neutral_black_and_hdr_preservation() {
    let dims = DngHueSatMapDims {
        hue_divisions: 6,
        sat_divisions: 2,
        val_divisions: 2,
    };
    let map1 = build_synthetic_hue_sat_map(dims, DngProfileTableEncoding::Linear, 20.0, 1.4, 1.0);
    let map2 = build_synthetic_hue_sat_map(dims, DngProfileTableEncoding::Linear, -10.0, 0.8, 1.0);

    let mid = DngHueSatMap::interpolate(&map1, &map2, 0.5).expect("interpolate maps");
    for ((a, b), m) in map1.entries.iter().zip(&map2.entries).zip(&mid.entries) {
        assert!(
            (m.hue_shift_deg - f32::midpoint(a.hue_shift_deg, b.hue_shift_deg)).abs() < TOL_STRICT
        );
        assert!((m.sat_scale - f32::midpoint(a.sat_scale, b.sat_scale)).abs() < TOL_STRICT);
        assert!((m.val_scale - f32::midpoint(a.val_scale, b.val_scale)).abs() < TOL_STRICT);
    }

    // Periodic hue wrap check: hue=355 deg interpolates between last bin (5) and bin (0).
    let wrap_sample = map1.sample_hsv(355.0, 1.0, 1.0);
    let v_stride = (dims.hue_divisions as usize) * (dims.sat_divisions as usize);
    let s_stride = dims.sat_divisions as usize;
    let bin5 = map1.entries[v_stride + 5 * s_stride + 1];
    let bin0 = map1.entries[v_stride + 1];
    let frac = (355.0_f32 / 60.0) - 5.0;
    let expected_hue = bin5.hue_shift_deg + (bin0.hue_shift_deg - bin5.hue_shift_deg) * frac;
    assert!(
        (wrap_sample.hue_shift_deg - expected_hue).abs() < TOL_HSV,
        "periodic hue wrap mismatch: got {}, expected {expected_hue}",
        wrap_sample.hue_shift_deg
    );

    // Pure black and neutral axis strictly preserved under both Linear and sRGB encodings.
    for enc in [
        DngProfileTableEncoding::Linear,
        DngProfileTableEncoding::Srgb,
    ] {
        let m = build_synthetic_hue_sat_map(dims, enc, 30.0, 1.5, 1.2);
        assert_eq!(m.apply_prophoto_rgb([0.0, 0.0, 0.0]), [0.0, 0.0, 0.0]);
        for grey in [0.05_f32, 0.18, 0.5, 0.9, 2.5] {
            let out = m.apply_prophoto_rgb([grey, grey, grey]);
            assert!((out[0] - out[1]).abs() < TOL_HSV);
            assert!((out[1] - out[2]).abs() < TOL_HSV);
            assert!((out[0] - grey).abs() < TOL_HSV);
        }
        // Colored ProPhoto pixel measurably rotates hue and scales saturation under both encodings.
        let col_in = [0.6_f32, 0.25, 0.15];
        let col_out = m.apply_prophoto_rgb(col_in);
        let hsv_in = prophoto_rgb_to_hsv(col_in);
        let hsv_out = prophoto_rgb_to_hsv(col_out);
        assert!(
            (hsv_out[0] - hsv_in[0]).abs() > 8.0,
            "{enc:?}: expected > 8 deg hue shift, got {} -> {}",
            hsv_in[0],
            hsv_out[0]
        );
        // HDR > 1.0 colored highlight preserves > 1.0 headroom cleanly without clipping.
        let hdr_in = [2.4_f32, 1.2, 0.6];
        let hdr_out = m.apply_prophoto_rgb(hdr_in);
        assert!(
            hdr_out[0] > 1.5,
            "HDR peak clipped unexpectedly: {hdr_out:?}"
        );
        assert!(hdr_out.iter().all(|v| v.is_finite()));
    }

    // Cooler-first illuminant weight alignment check.
    let cal_input = DngCalibrationInput {
        calib_illum_1: Some(crate::ILLUMINANT_D65),
        calib_illum_2: Some(crate::ILLUMINANT_STD_A),
        color_matrix_1: Some([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]),
        color_matrix_2: Some([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]),
        as_shot_white_xy: Some([0.3127, 0.3290]),
        ..DngCalibrationInput::default()
    };
    let cal = solve_dng_color_calibration(&cal_input);
    let w1 = DngProfileTables::hue_sat_map_weight_1(&cal, &cal_input);
    assert!(
        w1 > 0.95,
        "D65 shot with cooler-first illum1=D65 must weight map1 near 1.0, got {w1}"
    );
}

#[test]
fn pchip_profile_tone_curve_is_monotone_c1_continuous_and_extrapolates_hdr() {
    let curve = DngProfileToneCurve::from_points(vec![
        [0.0, 0.0],
        [0.10, 0.06],
        [0.25, 0.22],
        [0.50, 0.58],
        [0.75, 0.86],
        [1.0, 1.0],
    ])
    .expect("valid S-curve");

    for &[x, y] in curve.points() {
        assert!((curve.eval_scalar(x) - y).abs() < TOL_STRICT);
    }

    let mut prev = -1.0_f32;
    for step in 0..=400 {
        let x = f32::from(u16::try_from(step).unwrap()) * 0.005;
        let y = curve.eval_scalar(x);
        assert!(y.is_finite());
        assert!(
            y >= prev - TOL_STRICT,
            "PCHIP tone curve must be monotone non-decreasing at x={x}: {y} < {prev}"
        );
        prev = y;
    }

    // C^1 linear extrapolation above 1.0: slope matches top knot tangent.
    let top_slope = curve.tangents()[curve.tangents().len() - 1];
    assert!(top_slope > 0.0);
    let y_15 = curve.eval_scalar(1.5);
    let y_25 = curve.eval_scalar(2.5);
    assert!((y_15 - (1.0 + 0.5 * top_slope)).abs() < TOL_STRICT);
    assert!((y_25 - (1.0 + 1.5 * top_slope)).abs() < TOL_STRICT);

    // Hue-preserving RGB evaluation preserves exact HSV hue on saturated colors.
    let col_in = [0.6_f32, 0.3, 0.1];
    let col_out = curve.apply_rgb_hue_preserving(col_in);
    let h_in = prophoto_rgb_to_hsv(col_in)[0];
    let h_out = prophoto_rgb_to_hsv(col_out)[0];
    assert!(
        (h_in - h_out).abs() < 0.05,
        "hue drifted: {h_in} -> {h_out}"
    );
}

#[test]
fn malformed_and_oversized_profile_tables_are_rejected_without_panic() {
    // Oversized dims (> 65_536 entries)
    assert!(
        DngHueSatMapDims {
            hue_divisions: 128,
            sat_divisions: 64,
            val_divisions: 16,
        }
        .validated_entry_count()
        .is_none()
    );
    // Zero dimension
    assert!(
        DngHueSatMapDims {
            hue_divisions: 0,
            sat_divisions: 2,
            val_divisions: 1,
        }
        .validated_entry_count()
        .is_none()
    );
    // Truncated / NaN / negative scale payloads
    let small = DngHueSatMapDims {
        hue_divisions: 2,
        sat_divisions: 2,
        val_divisions: 1,
    };
    assert!(
        DngHueSatMap::from_flat_floats(small, DngProfileTableEncoding::Linear, &[0.0; 6]).is_none()
    );
    let mut nan_data = [0.0, 1.0, 1.0].repeat(4);
    nan_data[4] = f32::NAN;
    assert!(
        DngHueSatMap::from_flat_floats(small, DngProfileTableEncoding::Linear, &nan_data).is_none()
    );
    let mut neg_sat = [0.0, 1.0, 1.0].repeat(4);
    neg_sat[1] = -0.5;
    assert!(
        DngHueSatMap::from_flat_floats(small, DngProfileTableEncoding::Linear, &neg_sat).is_none()
    );

    // Malformed tone curves: odd length, unsorted knots, oversized > 4096, NaN
    assert!(DngProfileToneCurve::from_flat_floats(&[0.0, 0.0, 1.0]).is_none());
    assert!(DngProfileToneCurve::from_flat_floats(&[0.0, 0.0, 0.5, 0.5, 0.5, 0.6]).is_none());
    assert!(DngProfileToneCurve::from_flat_floats(&[0.0, 0.0, 1.0, f32::INFINITY]).is_none());
    let oversized: Vec<f32> = (0..(MAX_PROFILE_TONE_CURVE_POINTS + 2))
        .flat_map(|i| {
            let v = f32::from(u16::try_from(i).unwrap()) / 5_000.0;
            [v, v]
        })
        .collect();
    assert!(DngProfileToneCurve::from_flat_floats(&oversized).is_none());

    // Corrupt TIFF bytes with malformed profile tag counts never panic and emit warnings.
    let mut corrupt = Vec::new();
    corrupt.extend_from_slice(b"II*\0");
    corrupt.extend_from_slice(&8_u32.to_le_bytes());
    corrupt.extend_from_slice(&3_u16.to_le_bytes());
    // Tag 0xC6F9 (Dims) with bogus count = 1
    corrupt.extend_from_slice(&TAG_PROFILE_HUE_SAT_MAP_DIMS.to_le_bytes());
    corrupt.extend_from_slice(&4_u16.to_le_bytes());
    corrupt.extend_from_slice(&1_u32.to_le_bytes());
    corrupt.extend_from_slice(&99_u32.to_le_bytes());
    // Tag 0xC6FC (ToneCurve) pointing OOB
    corrupt.extend_from_slice(&TAG_PROFILE_TONE_CURVE.to_le_bytes());
    corrupt.extend_from_slice(&11_u16.to_le_bytes());
    corrupt.extend_from_slice(&6_u32.to_le_bytes());
    corrupt.extend_from_slice(&999_999_u32.to_le_bytes());
    // Tag 0xC7A3 (Encoding) invalid code 99
    corrupt.extend_from_slice(&TAG_PROFILE_HUE_SAT_MAP_ENCODING.to_le_bytes());
    corrupt.extend_from_slice(&4_u16.to_le_bytes());
    corrupt.extend_from_slice(&1_u32.to_le_bytes());
    corrupt.extend_from_slice(&99_u32.to_le_bytes());
    corrupt.extend_from_slice(&0_u32.to_le_bytes());

    let parsed = extract_dng_profile_tables(&corrupt);
    assert!(parsed.is_empty());
    assert!(
        parsed
            .warnings
            .contains(&DngProfileTableWarning::MalformedHueSatMapDims)
    );
    assert!(
        parsed
            .warnings
            .contains(&DngProfileTableWarning::MalformedProfileToneCurve)
    );
    assert!(
        parsed
            .warnings
            .contains(&DngProfileTableWarning::InvalidHueSatMapEncoding)
    );
}

#[test]
fn xtrans_6x6_cfa_dng_write_and_decode_roundtrip_and_validation() {
    let xtrans = XTransCfaPattern::FUJIFILM_DEFAULT;
    assert_eq!(
        XTransCfaPattern::from_dng_pattern(&xtrans.dng_pattern()),
        Some(xtrans)
    );
    // Reject invalid channel code 3 or missing blue channel
    let mut bad_code = xtrans.dng_pattern();
    bad_code[0] = 3;
    assert!(XTransCfaPattern::from_dng_pattern(&bad_code).is_none());
    assert!(XTransCfaPattern::from_dng_pattern(&[1_u8; 36]).is_none());

    // Shift preserves modulo-6 color coordinates
    let shifted = xtrans.shifted(2, 3);
    for r in 0..6_u32 {
        for c in 0..6_u32 {
            assert_eq!(shifted.color_at(r, c), xtrans.color_at(r + 3, c + 2));
        }
    }

    let pixel_count = (SAMPLE_DNG_W as usize) * (SAMPLE_DNG_H as usize);
    let samples: Vec<u16> = (0..pixel_count)
        .map(|i| {
            let y = u32::try_from(i / (SAMPLE_DNG_W as usize)).unwrap();
            let x = u32::try_from(i % (SAMPLE_DNG_W as usize)).unwrap();
            match xtrans.color_at(y, x) {
                crate::CfaColor::Red => 2_400,
                crate::CfaColor::Green => 2_000,
                crate::CfaColor::Blue => 1_600,
            }
        })
        .collect();
    let raw_le: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let meta = SensorDngMetadata {
        make: "FUJIFILM",
        model: "X-T5",
        unique_camera_model: "FUJIFILM X-T5",
        black_levels: SensorBlackLevels::Scalar(RAW_BLACK_LEVEL),
        camera_white_level: Some(RAW_WHITE_LEVEL),
        as_shot_neutral: Some([Urational(10_000, 10_000); 3]),
        compression: DngCompressionMode::ArchivalLossless,
        ..SensorDngMetadata::default()
    };
    let mut dng_bytes = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut dng_bytes,
        &raw_le,
        DngSize {
            width: SAMPLE_DNG_W,
            height: SAMPLE_DNG_H,
        },
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
        DngProfileAndCfaSpec {
            cfa_layout: Some(RawCfaLayout::XTrans(xtrans)),
            profile_tables: None,
        },
    )
    .expect("write X-Trans DNG");

    let tiff_meta = extract_dng_tiff_metadata(&dng_bytes);
    assert_eq!(tiff_meta.cfa, None);
    assert_eq!(tiff_meta.cfa_layout, Some(RawCfaLayout::XTrans(xtrans)));

    let decoded = decode_dng_xtrans_mosaic(&dng_bytes)
        .expect("decode X-Trans DNG")
        .expect("recognized as X-Trans");
    assert_eq!(decoded.cfa, xtrans);
    assert_eq!(decoded.samples, samples);
    assert_eq!(decoded.cfa_f32.len(), pixel_count);

    #[cfg(feature = "rawloader")]
    {
        let rl_xtrans = rawloader::CFA::new("GBGGRGRGRBGBGBGGRGGRGGBGBGBRGRGRGGBG");
        let mapped = RawCfaLayout::from_rawloader(&rl_xtrans).expect("map rawloader 6x6 X-Trans");
        assert_eq!(mapped, RawCfaLayout::XTrans(xtrans));
    }
}
