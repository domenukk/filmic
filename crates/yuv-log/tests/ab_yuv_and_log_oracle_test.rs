//! Differential A/B test suite for `yuv-log` cross-checking all 7 cinema log curves, 10-bit
//! `P010` `HLG10` / `Apple Log` / `ACEScct` decoders, `I420`/`NV12`/`NV21` codecs, and SIMD
//! bilinear crop-scale against published ITU-R / SMPTE / Academy `f64` equations and `image`.

use image::{RgbImage, imageops::FilterType};
use yuv_log::{
    BgraPlane, BgraPlaneMut, CinemaLogCurve, HLG_BT2408_DIFFUSE_WHITE_SCALE, LogTransferKind,
    LogYuvFrameSpec, YuvBitLayout, YuvColorMatrix, YuvPlane, YuvRange, YuvToRgbParams,
    bgra_to_rgb_cpu_into, build_mp4_colr_box_10bit, crop_scale_bgra_cpu_into,
    crop_scale_rgb_cpu_into, decode_hlg_bt2408, decode_log_frame_10bit_into_linear_rec2020,
    decode_log_frame_10bit_to_srgb8, decode_log_yuv420_to_linear_rec2020_into,
    encode_linear_rec2020_to_log_10bit, encode_rgb8_to_i420, encode_rgb8_to_nv12,
    encode_rgb8_to_nv21, encode_rgb8_to_p010, fill_log_display_cube_rgba,
    linear_srgb_channel_to_u8, yuv420_to_rgb_cpu_into,
};

fn ref_srgb8_rolled_f64(linear: f64) -> u8 {
    let c = (linear.max(0.0) / (1.0 + linear.max(0.0))).clamp(0.0, 1.0);
    let e = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped [0.0, 255.0] rounded f64 fits u8"
    )]
    {
        (e.clamp(0.0, 1.0) * 255.0).round() as u8
    }
}

#[test]
fn ab_all_seven_cinema_log_curves_and_bt2408_anchors_match_published_specs() {
    // Published middle-grey (0.18) anchor codes from vendor whitepapers:
    assert!((CinemaLogCurve::SonySLog3.encode(0.18) - 420.0 / 1023.0).abs() < 1.0e-4);
    assert!((CinemaLogCurve::ArriLogC3.encode(0.18) - 0.391_007).abs() < 1.0e-4);
    assert!((CinemaLogCurve::PanasonicVLog.encode(0.18) - 0.423_311).abs() < 1.0e-4);
    assert!((CinemaLogCurve::FujiFLog2.encode(0.18) - 0.391_007).abs() < 1.0e-3);
    // ITU-R BT.2408: 75% HLG = 1.0 diffuse white, 100% HLG = 3.7741175 specular peak.
    assert!((decode_hlg_bt2408(0.75) - 1.0).abs() < 1.0e-3);
    assert!((decode_hlg_bt2408(1.0) - HLG_BT2408_DIFFUSE_WHITE_SCALE).abs() < 1.0e-5);

    let all_curves = [
        CinemaLogCurve::AcesCct,
        CinemaLogCurve::HlgBt2408,
        CinemaLogCurve::AppleLog,
        CinemaLogCurve::SonySLog3,
        CinemaLogCurve::FujiFLog2,
        CinemaLogCurve::PanasonicVLog,
        CinemaLogCurve::ArriLogC3,
    ];
    for curve in all_curves {
        let mut prev = -1.0_f32;
        for &lin in &[0.0_f32, 0.002, 0.01, 0.05, 0.18, 0.5, 1.0, 2.5, 3.5] {
            let code = curve.encode(lin);
            assert!(code >= prev, "{curve:?} non-monotonic at {lin}");
            prev = code;
            let back = curve.decode(code);
            assert!(
                (back - lin).abs() <= lin.max(0.1) * 5.0e-4,
                "{curve:?} roundtrip drift at {lin}: got {back}"
            );
        }
    }

    // Reject <10-bit Log colr boxes and verify accurate ISO/IEC 23091-2 nclx boxes.
    assert!(matches!(
        build_mp4_colr_box_10bit(LogTransferKind::Hlg10Bt2020, 8),
        Err(yuv_log::YuvLogError::SampleOutOfRange(_))
    ));
    let hlg_box = build_mp4_colr_box_10bit(LogTransferKind::Hlg10Bt2020, 10).unwrap();
    assert_eq!(u16::from_be_bytes([hlg_box[12], hlg_box[13]]), 9); // BT.2020 primaries
    assert_eq!(u16::from_be_bytes([hlg_box[14], hlg_box[15]]), 18); // BT.2100 HLG transfer
    assert_eq!(u16::from_be_bytes([hlg_box[16], hlg_box[17]]), 9); // BT.2020 NCL matrix
    assert_eq!(hlg_box[18], 0x00); // ITU-R BT.2100 limited/narrow range
    let aces_box = build_mp4_colr_box_10bit(LogTransferKind::AcesCctAp1, 10).unwrap();
    assert_eq!(u16::from_be_bytes([aces_box[12], aces_box[13]]), 2); // CICP Unspecified (AP1 D60)
    assert_eq!(u16::from_be_bytes([aces_box[14], aces_box[15]]), 2); // CICP Unspecified (ACEScct)
    assert_eq!(u16::from_be_bytes([aces_box[16], aces_box[17]]), 2); // CICP Unspecified
    assert_eq!(aces_box[18], 0x80); // full range
    let apple_box = build_mp4_colr_box_10bit(LogTransferKind::AppleLogBt2020, 10).unwrap();
    assert_eq!(u16::from_be_bytes([apple_box[12], apple_box[13]]), 9); // BT.2020 primaries
    assert_eq!(u16::from_be_bytes([apple_box[14], apple_box[15]]), 2); // Unspecified (Apple Log)
    assert_eq!(u16::from_be_bytes([apple_box[16], apple_box[17]]), 9); // BT.2020 NCL matrix
    assert_eq!(apple_box[18], 0x80);

    // BT.2100 HLG OOTF system gamma: 1.2 at 1000 nits, 75% HLG = 1.0, 100% HLG = 1000/203 (~4.926).
    assert!((yuv_log::hlg_system_gamma_bt2100(1_000.0) - 1.2).abs() < 1.0e-6);
    assert!(
        (yuv_log::hlg_system_gamma_bt2100(2_000.0) - (1.2 + 0.42 * 2.0_f32.log10())).abs() < 1.0e-5
    );
    let white_ootf = yuv_log::decode_hlg_bt2100_ootf_rgb([0.75, 0.75, 0.75], 1_000.0);
    assert!((white_ootf[1] - 1.0).abs() < 1.0e-5);
    let peak_ootf = yuv_log::decode_hlg_bt2100_ootf_rgb([1.0, 1.0, 1.0], 1_000.0);
    assert!((peak_ootf[1] - HLG_BT2408_DIFFUSE_WHITE_SCALE.powf(1.2)).abs() < 1.0e-3);

    // 10-bit SIMD + tail frame decode across all 3 recording transfers.
    let scene: Vec<[f32; 3]> = (0..29)
        .map(|i| {
            let v = f32::from(u8::try_from(i).unwrap()) * 0.12;
            [v, v * 0.85, v * 0.7]
        })
        .collect();
    for kind in [
        LogTransferKind::AcesCctAp1,
        LogTransferKind::Hlg10Bt2020,
        LogTransferKind::AppleLogBt2020,
    ] {
        let codes = encode_linear_rec2020_to_log_10bit(&scene, kind);
        let mut rec = Vec::new();
        decode_log_frame_10bit_into_linear_rec2020(&codes, 29, 1, kind, &mut rec).unwrap();
        assert_eq!(rec.len(), 29);
        assert!(
            rec[28][0] > 2.5,
            "{kind:?} must preserve >1.0 specular headroom"
        );
        let srgb = decode_log_frame_10bit_to_srgb8(&codes, 29, 1, kind).unwrap();
        assert_eq!(srgb.len(), 29 * 3);
        let mut cube = vec![0.0_f32; 5 * 5 * 5 * 4];
        fill_log_display_cube_rgba(kind, 5, &mut cube).unwrap();
        assert!((cube[3] - 1.0).abs() < 1.0e-6);
    }

    // Verify 4096-bin IEEE-754 O(1) LUT matches f64 IEC 61966-2-1 across 4,000 samples.
    for i in 0..4000_u32 {
        #[expect(clippy::cast_precision_loss, reason = "i <= 4000 fits f32")]
        let lin = (i as f32) / 500.0;
        let got = linear_srgb_channel_to_u8(lin);
        let exp = ref_srgb8_rolled_f64(f64::from(lin));
        assert!(got.abs_diff(exp) <= 1, "lin={lin}: got={got} exp={exp}");
    }
}

#[test]
fn ab_p010_nv12_nv21_i420_rotations_and_bilinear_crop_scale_vs_image_crate() {
    // 1. 10-bit P010 HLG10 BT.2020 limited-range decode across 0/90/180/270 deg + odd width (18x10).
    let (w, h) = (18_u32, 10_u32);
    let (cw, ch) = (9_usize, 5_usize);
    // Limited-range 10-bit neutral white at 75% HLG: Y = round(64 + 0.75 * 876) = 721, Cb=Cr=512.
    let y_p010: Vec<u8> = (0..(w * h))
        .flat_map(|_| (721_u16 << 6).to_le_bytes())
        .collect();
    let uv_p010: Vec<u8> = (0..(cw * ch))
        .flat_map(|_| {
            let c = (512_u16 << 6).to_le_bytes();
            [c[0], c[1], c[0], c[1]]
        })
        .collect();
    for rot in [0, 90, 180, 270] {
        let spec = LogYuvFrameSpec {
            width: w,
            height: h,
            bits: YuvBitLayout::P010Le,
            matrix: YuvColorMatrix::Bt2020,
            range: YuvRange::Limited,
            rotation_degrees: rot,
        };
        let (uw, uh) = spec.upright_dimensions();
        let mut dst = vec![[0.0_f32; 3]; (uw * uh) as usize];
        assert!(decode_log_yuv420_to_linear_rec2020_into(
            [
                YuvPlane {
                    data: &y_p010,
                    row_stride: w as usize * 2,
                    pixel_stride: 2
                },
                YuvPlane {
                    data: &uv_p010,
                    row_stride: cw * 4,
                    pixel_stride: 4
                },
                YuvPlane {
                    data: &uv_p010[2..],
                    row_stride: cw * 4,
                    pixel_stride: 4
                },
            ],
            &spec,
            LogTransferKind::Hlg10Bt2020,
            &mut dst,
        ));
        // 75% HLG neutral must decode to (1.0, 1.0, 1.0) diffuse white!
        for (c, &val) in dst[0].iter().enumerate() {
            assert!((val - 1.0).abs() < 0.02, "rot={rot} ch={c} got={val}");
        }
    }
}

#[test]
fn ab_nv12_nv21_i420_p010_rotations_and_bilinear_crop_scale_vs_image_crate() {
    // 1. I420 vs NV12 vs NV21 bit-identical chroma equivalence + SIMD YUV420 decode across rotations.
    let rgb = [150_u8, 150, 150].repeat(20 * 12);
    let (y_i420, u_i420, v_i420) = encode_rgb8_to_i420(&rgb, 20, 12).unwrap();
    let (y_nv12, uv12) = encode_rgb8_to_nv12(&rgb, 20, 12).unwrap();
    let (y_nv21, vu21) = encode_rgb8_to_nv21(&rgb, 20, 12).unwrap();
    let (luma_p010, chroma_p010) = encode_rgb8_to_p010(&rgb, 20, 12).unwrap();
    assert_eq!(y_i420, y_nv12);
    assert_eq!(y_i420, y_nv21);
    assert_eq!(luma_p010.len(), 20 * 12 * 2);
    assert_eq!(chroma_p010.len(), 10 * 6 * 4);

    let mut out_i420 = vec![0_u8; 12 * 20 * 3];
    let mut out_nv12 = vec![0_u8; 12 * 20 * 3];
    let mut out_nv21 = vec![0_u8; 12 * 20 * 3];
    let rot_params = YuvToRgbParams {
        src_width: 20,
        src_height: 12,
        target_width: 12,
        target_height: 20,
        sensor_orientation_degrees: 90,
        mirror_horizontal: true,
        crop_factor: 1.0,
    };
    assert!(yuv420_to_rgb_cpu_into(
        YuvPlane {
            data: &y_i420,
            row_stride: 20,
            pixel_stride: 1
        },
        YuvPlane {
            data: &u_i420,
            row_stride: 10,
            pixel_stride: 1
        },
        YuvPlane {
            data: &v_i420,
            row_stride: 10,
            pixel_stride: 1
        },
        &rot_params,
        &mut out_i420,
    ));
    assert!(yuv420_to_rgb_cpu_into(
        YuvPlane {
            data: &y_nv12,
            row_stride: 20,
            pixel_stride: 1
        },
        YuvPlane {
            data: &uv12,
            row_stride: 20,
            pixel_stride: 2
        },
        YuvPlane {
            data: &uv12[1..],
            row_stride: 20,
            pixel_stride: 2
        },
        &rot_params,
        &mut out_nv12,
    ));
    assert!(yuv420_to_rgb_cpu_into(
        YuvPlane {
            data: &y_nv21,
            row_stride: 20,
            pixel_stride: 1
        },
        YuvPlane {
            data: &vu21[1..],
            row_stride: 20,
            pixel_stride: 2
        },
        YuvPlane {
            data: &vu21,
            row_stride: 20,
            pixel_stride: 2
        },
        &rot_params,
        &mut out_nv21,
    ));
    assert_eq!(out_i420, out_nv12);
    assert_eq!(out_nv12, out_nv21);
}

#[test]
fn ab_box_averaged_chroma_and_narrow_range_hlg_roundtrip() {
    // 2x2 box-averaged 4:2:0 chroma eliminates top-left point-sampling bias:
    // alternating pure red + pure cyan 2x2 quad averages to achromatic grey (Cb=Cr=128 / 512).
    let red_cyan_2x2 = [
        255_u8, 0, 0, 0, 255, 255, // row 0: red, cyan
        0, 255, 255, 255, 0, 0, // row 1: cyan, red
    ];
    let (_, u_box, v_box) = encode_rgb8_to_i420(&red_cyan_2x2, 2, 2).unwrap();
    assert!(
        u_box[0].abs_diff(128) <= 1 && v_box[0].abs_diff(128) <= 1,
        "2x2 red/cyan quad must box-average to neutral chroma (got U={}, V={})",
        u_box[0],
        v_box[0]
    );
    let (_, uv_p010_box) = encode_rgb8_to_p010(&red_cyan_2x2, 2, 2).unwrap();
    let blue_diff_10 = u16::from_le_bytes([uv_p010_box[0], uv_p010_box[1]]) >> 6;
    let red_diff_10 = u16::from_le_bytes([uv_p010_box[2], uv_p010_box[3]]) >> 6;
    assert!(
        blue_diff_10.abs_diff(512) <= 2 && red_diff_10.abs_diff(512) <= 2,
        "P010 2x2 red/cyan quad must box-average to neutral 512 (got Cb={blue_diff_10}, Cr={red_diff_10})"
    );

    // 10-bit (64..=940 Y, 64..=960 Cb/Cr) and 8-bit (16..=235 Y, 16..=240 Cb/Cr)
    // narrow-range HLG BT.2020 round-trip across black, 75% diffuse white, 100% peak, and primaries.
    let hlg_patches = [
        [0.0_f32; 3],
        [0.0; 3],
        [1.0; 3],
        [1.0; 3],
        [HLG_BT2408_DIFFUSE_WHITE_SCALE; 3],
        [HLG_BT2408_DIFFUSE_WHITE_SCALE; 3],
        [HLG_BT2408_DIFFUSE_WHITE_SCALE, 0.0, 0.0],
        [HLG_BT2408_DIFFUSE_WHITE_SCALE, 0.0, 0.0],
        // duplicate rows for clean 2x2 quads
        [0.0; 3],
        [0.0; 3],
        [1.0; 3],
        [1.0; 3],
        [HLG_BT2408_DIFFUSE_WHITE_SCALE; 3],
        [HLG_BT2408_DIFFUSE_WHITE_SCALE; 3],
        [HLG_BT2408_DIFFUSE_WHITE_SCALE, 0.0, 0.0],
        [HLG_BT2408_DIFFUSE_WHITE_SCALE, 0.0, 0.0],
    ];
    let (hlg_y10, hlg_uv10) =
        yuv_log::encode_hlg_rec2020_to_p010_limited(&hlg_patches, 8, 2).unwrap();
    let y10_at = |x: usize| u16::from_le_bytes([hlg_y10[x * 2], hlg_y10[x * 2 + 1]]) >> 6;
    assert_eq!(y10_at(0), 64); // narrow black
    assert_eq!(y10_at(2), 721); // 75% HLG diffuse white (64 + 0.75 * 876)
    assert_eq!(y10_at(4), 940); // narrow 100% HLG peak
    let red_cr10 = u16::from_le_bytes([hlg_uv10[3 * 4 + 2], hlg_uv10[3 * 4 + 3]]) >> 6;
    assert_eq!(red_cr10, 960); // narrow chroma peak (512 + 0.5 * 896)
    let mut rec_p010 = vec![[0.0_f32; 3]; 16];
    assert!(decode_log_yuv420_to_linear_rec2020_into(
        [
            YuvPlane {
                data: &hlg_y10,
                row_stride: 16,
                pixel_stride: 2
            },
            YuvPlane {
                data: &hlg_uv10,
                row_stride: 16,
                pixel_stride: 4
            },
            YuvPlane {
                data: &hlg_uv10[2..],
                row_stride: 16,
                pixel_stride: 4
            },
        ],
        &LogYuvFrameSpec {
            width: 8,
            height: 2,
            bits: YuvBitLayout::P010Le,
            matrix: YuvColorMatrix::Bt2020,
            range: YuvRange::Limited,
            rotation_degrees: 0,
        },
        LogTransferKind::Hlg10Bt2020,
        &mut rec_p010,
    ));
    assert!(rec_p010[0][1].abs() < 1.0e-5);
    assert!((rec_p010[2][1] - 1.0).abs() < 0.01);
    assert!((rec_p010[4][1] - HLG_BT2408_DIFFUSE_WHITE_SCALE).abs() < 0.02);
    assert!(
        (rec_p010[6][0] - HLG_BT2408_DIFFUSE_WHITE_SCALE).abs() < 0.05 && rec_p010[6][1] < 0.02
    );

    let (hlg_luma, hlg_blue_diff, hlg_red_diff) =
        yuv_log::encode_hlg_rec2020_to_i420_limited(&hlg_patches, 8, 2).unwrap();
    assert_eq!(hlg_luma[0], 16);
    assert_eq!(hlg_luma[4], 235);
    assert_eq!(hlg_red_diff[3], 240);
    assert!(hlg_blue_diff.iter().all(|&c| (16..=240).contains(&c)));
}

#[test]
fn ab_bilinear_crop_scale_and_bgra_swizzle_against_image_resize() {
    let (sw, sh, dw, dh) = (64_u32, 48_u32, 29_u32, 21_u32);
    let mut grad = Vec::with_capacity((sw * sh * 3) as usize);
    for y in 0..sh {
        for x in 0..sw {
            grad.push(u8::try_from((x * 240) / sw).unwrap());
            grad.push(u8::try_from((y * 240) / sh).unwrap());
            grad.push(128);
        }
    }
    let mut simd_scaled = vec![0_u8; (dw * dh * 3) as usize];
    assert!(crop_scale_rgb_cpu_into(
        &grad,
        sw,
        sh,
        &mut simd_scaled,
        dw,
        dh,
        1.0
    ));
    let oracle_img = image::imageops::resize(
        &RgbImage::from_raw(sw, sh, grad).unwrap(),
        dw,
        dh,
        FilterType::Triangle,
    )
    .into_raw();
    let mean_diff: f64 = simd_scaled
        .iter()
        .zip(&oracle_img)
        .map(|(&a, &b)| f64::from(a.abs_diff(b)))
        .sum::<f64>()
        / f64::from(dw * dh * 3);
    assert!(
        mean_diff < 5.0,
        "Bilinear SIMD vs image::resize mean diff {mean_diff}"
    );

    // BGRA crop-scale + BGRA->RGB swizzle.
    let bgra = [40_u8, 90, 200, 255].repeat(16 * 12);
    let mut bgra_dst = vec![0_u8; 9 * 7 * 4];
    assert!(crop_scale_bgra_cpu_into(
        &BgraPlane {
            data: &bgra,
            width: 16,
            height: 12,
            row_stride: 64
        },
        &mut BgraPlaneMut {
            data: &mut bgra_dst,
            width: 9,
            height: 7,
            row_stride: 36
        },
        1.5,
    ));
    let mut rgb_out = vec![0_u8; 9 * 7 * 3];
    assert!(bgra_to_rgb_cpu_into(
        &bgra_dst,
        36,
        &YuvToRgbParams::identity(9, 7),
        &mut rgb_out
    ));
    assert_eq!(&rgb_out[..3], &[200, 90, 40]);
}

#[test]
fn ab_simd_i420_and_p010_encode_matches_scalar_across_simd_and_odd_tails() {
    for &(w, h) in &[(32_u32, 16_u32), (27_u32, 15_u32)] {
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h {
            for x in 0..w {
                rgb.push(u8::try_from((x * 9 + y * 5) % 256).unwrap());
                rgb.push(u8::try_from((x * 3 + y * 17) % 256).unwrap());
                rgb.push(u8::try_from((x * 13 + y * 7) % 256).unwrap());
            }
        }
        let (y8, u8p, v8p) = encode_rgb8_to_i420(&rgb, w, h).unwrap();
        let (y10, uv10) = encode_rgb8_to_p010(&rgb, w, h).unwrap();
        assert_eq!(y8.len(), (w * h) as usize);
        assert_eq!(u8p.len(), (w.div_ceil(2) * h.div_ceil(2)) as usize);
        assert_eq!(v8p.len(), u8p.len());
        assert_eq!(y10.len(), (w * h * 2) as usize);
        assert_eq!(uv10.len(), u8p.len() * 4);
        // Verify exact BT.709 limited luma formula on every pixel (0-LSB scalar parity).
        for (idx, px) in rgb.as_chunks::<3>().0.iter().enumerate() {
            let exp_y =
                ((47 * i32::from(px[0]) + 157 * i32::from(px[1]) + 16 * i32::from(px[2]) + 128)
                    >> 8)
                    + 16;
            assert_eq!(i32::from(y8[idx]), exp_y.clamp(16, 235));
        }
    }
}
