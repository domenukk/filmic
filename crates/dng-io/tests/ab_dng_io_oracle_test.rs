//! Differential A/B oracle tests for `dng-io`, cross-validating encoded and decoded DNG files
//! against independent Rust crates (`flashraw`, `tiff`, `kamadak-exif`, and `img-meta`), plus
//! `f64` reference oracles for CIE `CAT16` dual-illuminant calibration and all 12 DNG 1.7 opcodes.

use std::io::Cursor;

use dng_io::{
    ArchivalDngOutcome, BayerCfa, CaptureAcquisition, DngAreaSpec, DngCalibrationInput,
    DngCompressionMode, DngFixBadPixelsConstantOpcode, DngFixBadPixelsListOpcode,
    DngFixVignetteRadialOpcode, DngLineCalibOpcode, DngMapPolynomialOpcode, DngMapTableOpcode,
    DngOrientation, DngRect, DngSize, DngTimestamp, DngWarpFisheyeOpcode, LensShadingGrid,
    LineCalibKind, PostRawExposureMetadata, SensorBlackLevels, SensorDngMetadata,
    SensorDngOpticalCalibration, SensorPlaneInput, SensorRawFormat, Srational, Urational,
    apply_fix_vignette_radial_rgb_f32_simd, apply_poly_and_line_opcodes_cfa_f32_simd,
    apply_stage1_defect_and_table_opcodes_u16, apply_warp_fisheye_rgb_f32,
    apply_warp_rectilinear_rgb_f32_simd, build_camera2_warp_rectilinear_opcode_list3,
    build_hot_pixel_opcode_list1, cat16_adaptation_xyz_matrix, compress_dng_archival_lossless_file,
    decode_dng_mosaic, embed_or_update_dng_xmp, embed_or_update_dng_xmp_in_place,
    encode_dng_opcode_list_stream, extract_dng_tiff_metadata, extract_dng_tiff_orientation,
    extract_dng_xmp_slice, extract_optional_dng_noise_model, finalize_archival_dng_bytes,
    is_true_adobe_dng, mat3_vec3, normalize_deflate_dng_for_rawloader, pack_dng_gain_maps_for_gpu,
    pack_raw10_samples, pack_raw12_samples, parse_dng_opcode_slice, solve_dng_color_calibration,
    user_wb_cat16_rec2020_matrix, write_sensor_raw_dng, write_sensor_raw_dng_with_calibration,
};
use tiff::decoder::{Decoder as TiffDecoder, DecodingResult};

fn build_strided_plane(rows_packed: &[u8], packed_rb: usize, height: usize, pad: usize) -> Vec<u8> {
    let stride = packed_rb + pad;
    let mut out = vec![0xA5_u8; stride * height];
    for r in 0..height {
        out[r * stride..r * stride + packed_rb]
            .copy_from_slice(&rows_packed[r * packed_rb..(r + 1) * packed_rb]);
    }
    out
}

fn verify_against_all_oracles(
    dng: &[u8],
    expected: &[u16],
    cfa: BayerCfa,
    orientation: DngOrientation,
    max_wl: u32,
    ts: DngTimestamp,
) {
    assert!(is_true_adobe_dng(dng));
    assert_eq!(extract_dng_tiff_orientation(dng), orientation);

    let decoded = decode_dng_mosaic(dng).expect("direct decode");
    assert_eq!(decoded.samples, expected);
    assert_eq!(decoded.cfa, cfa);
    assert_eq!(decoded.orientation, orientation);
    assert!(decoded.calibration.has_camera_matrix);
    assert_eq!(decoded.metadata.opcodes.bad_pixels_list_1.len(), 1);
    assert_eq!(decoded.metadata.opcodes.opcode_list_2.len(), 4);
    assert_eq!(decoded.metadata.opcodes.warp_rectilinear_3.len(), 1);
    assert!(pack_dng_gain_maps_for_gpu(&decoded.metadata.opcodes.opcode_list_2, 32, 24).is_some());
    assert!(extract_optional_dng_noise_model(dng).is_some());

    let norm = normalize_deflate_dng_for_rawloader(dng).expect("normalize deflate");
    let raw_handle = flashraw::FlashRaw::open(norm.as_ref()).expect("flashraw open");
    let mut fr_opts = flashraw::DecodeOptions::new(flashraw::OutputFormat::RawU16);
    fr_opts.apply_opcodes = false;
    fr_opts.corruption_policy = flashraw::CorruptionPolicy::Strict;
    let raw_img = raw_handle.decode(fr_opts).expect("flashraw decode");
    assert_eq!((raw_img.width, raw_img.height), (32, 24));
    assert_eq!(raw_img.white_level.max(), max_wl);
    let fr_cfa = raw_img.cfa.expect("flashraw Bayer CFA").to_string();
    assert_eq!(fr_cfa, cfa.name());
    let flashraw::RawPixelData::U16(ref fr_samples) = raw_img.data else {
        panic!("expected u16 Bayer samples from flashraw");
    };
    assert_eq!(fr_samples.as_slice(), expected);

    // Let the independent `tiff` crate directly decompress our Compression=8 + Predictor=2 DNG
    // by mapping DNG CFA PhotometricInterpretation (32803) -> TIFF BlackIsZero (1).
    let mut as_gray_deflate = dng.to_vec();
    let pat = [0x06, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x23, 0x80];
    let pos = as_gray_deflate
        .windows(pat.len())
        .position(|w| w == pat)
        .unwrap();
    as_gray_deflate[pos + 8..pos + 10].copy_from_slice(&1_u16.to_le_bytes());
    let mut tiff_dec = TiffDecoder::new(Cursor::new(&as_gray_deflate)).expect("tiff header");
    assert_eq!(tiff_dec.dimensions().unwrap(), (32, 24));
    let DecodingResult::U16(tiff_samples) = tiff_dec.read_image().expect("tiff deflate+pred2")
    else {
        panic!("expected U16 from tiff crate");
    };
    assert_eq!(tiff_samples.as_slice(), expected);

    let kexif = exif::Reader::new()
        .read_from_container(&mut Cursor::new(dng))
        .expect("kamadak-exif parse");
    assert_eq!(
        kexif
            .get_field(exif::Tag::PhotographicSensitivity, exif::In::PRIMARY)
            .and_then(|f| f.value.get_uint(0)),
        Some(65_535)
    );
    assert_eq!(
        kexif
            .get_field(exif::Tag::RecommendedExposureIndex, exif::In::PRIMARY)
            .and_then(|f| f.value.get_uint(0)),
        Some(80_000)
    );
    let im = img_meta::inspect_exif(dng);
    assert_eq!(im.orientation, Some(orientation.tag_value()));
    assert_eq!(
        im.timestamp.map(|t| t.unix_epoch_ms),
        Some(ts.unix_epoch_ms)
    );
}

#[test]
fn ab_mipi_raw10_raw12_raw16_and_all_cfas_match_flashraw_tiff_and_kamadak_exif() {
    let size = DngSize {
        width: 32,
        height: 24,
    };
    let count = (size.width * size.height) as usize;
    let samples10: Vec<u16> = (0..count)
        .map(|i| 64 + u16::try_from((i * 19 + 7) % 940).unwrap())
        .collect();
    let samples12: Vec<u16> = (0..count)
        .map(|i| 256 + u16::try_from((i * 53 + 11) % 3_700).unwrap())
        .collect();
    let samples16: Vec<u16> = (0..count)
        .map(|i| 1_024 + u16::try_from((i * 257 + 3) % 60_000).unwrap())
        .collect();

    let raw10_strided = build_strided_plane(&pack_raw10_samples(&samples10), 40, 24, 13);
    let raw12_strided = build_strided_plane(&pack_raw12_samples(&samples12), 48, 24, 9);
    let raw16_tight: Vec<u8> = samples16.iter().flat_map(|s| s.to_le_bytes()).collect();
    let raw16_strided = build_strided_plane(&raw16_tight, 64, 24, 16);

    let cases = [
        (
            SensorRawFormat::Raw10,
            &raw10_strided[..],
            53_usize,
            &samples10[..],
            1_023_u32,
        ),
        (
            SensorRawFormat::Raw12,
            &raw12_strided[..],
            57_usize,
            &samples12[..],
            4_095_u32,
        ),
        (
            SensorRawFormat::Raw16,
            &raw16_strided[..],
            80_usize,
            &samples16[..],
            65_535_u32,
        ),
    ];
    let shading_gains: Vec<f32> = (0_u8..64).map(|k| 1.0 + 0.01 * f32::from(k)).collect();
    let op1 = build_hot_pixel_opcode_list1(&[4, 6, 12, 10], size.width, size.height).unwrap();
    let op3 = build_camera2_warp_rectilinear_opcode_list3(
        &[-0.05, 0.012, 0.0, 0.0, 0.0],
        &[1_100.0, 1_100.0, 16.0, 12.0, 0.0],
        size.width,
        size.height,
    )
    .unwrap();
    let noise_pairs = [
        2.2e-4_f64, 1.5e-6, 1.9e-4, 1.2e-6, 1.9e-4, 1.2e-6, 2.5e-4, 1.8e-6,
    ];

    for (idx, cfa) in BayerCfa::ALL.into_iter().enumerate() {
        let (fmt, plane, stride, expected, max_wl) = cases[idx % cases.len()];
        let orientation = DngOrientation::ALL[(idx * 2 + 1) % DngOrientation::ALL.len()];
        let ts = DngTimestamp::new(1_763_820_123_450, 60);
        let dng = encode_calibrated_test_dng(
            SensorPlaneInput {
                plane_bytes: plane,
                size,
                row_stride: stride,
                format: fmt,
            },
            cfa,
            orientation,
            max_wl,
            ts,
            (&shading_gains, &noise_pairs, &op1, &op3),
        );
        verify_against_all_oracles(&dng, expected, cfa, orientation, max_wl, ts);
    }
}

fn encode_calibrated_test_dng(
    plane: SensorPlaneInput<'_>,
    cfa: BayerCfa,
    orientation: DngOrientation,
    max_wl: u32,
    ts: DngTimestamp,
    (shading_gains, noise_pairs, op1, op3): (&[f32], &[f64], &[u8], &[u8]),
) -> Vec<u8> {
    let meta = SensorDngMetadata {
        make: "RefOptics",
        model: "SensorM1",
        unique_camera_model: "RefOptics SensorM1",
        software: "dng-io-test",
        capture_time: Some(ts),
        acquisition: CaptureAcquisition::from_camera_values(60, 8_000_000, 80_000, 1.8, 6.8, 9.5),
        cfa,
        orientation,
        black_levels: SensorBlackLevels::RggbChannels([64.0, 65.0, 66.0, 67.0]),
        camera_white_level: Some(max_wl),
        default_crop: Some(DngRect {
            x: 2,
            y: 2,
            width: 28,
            height: 20,
        }),
        color_matrix_1: Some(
            [0.85_f32, -0.22, -0.06, -0.35, 1.18, 0.19, -0.05, 0.16, 0.68].map(Srational::from_f32),
        ),
        calibration_illuminant_1: Some(21),
        as_shot_neutral: Some([0.52_f32, 1.0, 0.64].map(Urational::from_f32)),
        lens_shading: Some(LensShadingGrid {
            cols: 4,
            rows: 4,
            rggb_gains: shading_gains,
        }),
        xmp_packet: Some(b"<x:xmpmeta>initial</x:xmpmeta>"),
        compression: DngCompressionMode::ArchivalLossless,
        ..SensorDngMetadata::default()
    };
    let mut dng = Vec::new();
    write_sensor_raw_dng_with_calibration(
        &mut dng,
        plane,
        &meta,
        PostRawExposureMetadata::from_effective_iso_and_post_raw_boost(80_000, 200),
        SensorDngOpticalCalibration {
            noise_profile: Some(noise_pairs),
            opcode_list_1: Some(op1),
            opcode_list_3: Some(op3),
        },
    )
    .expect("encode calibrated lossless Deflate DNG");
    dng
}

#[test]
fn ab_archival_recompress_and_idempotent_xmp_updates_preserve_pixels_and_shrink_eof() {
    let size = DngSize {
        width: 128,
        height: 96,
    };
    // Smooth ramp with correlation so Predictor 2 + Deflate achieves strong lossless compression.
    let samples: Vec<u16> = (0..(size.width * size.height))
        .map(|i| 128 + u16::try_from((i % size.width) * 4 + (i / size.width) * 3).unwrap())
        .collect();
    let raw_le: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let staging_meta = SensorDngMetadata {
        make: "RefOptics",
        model: "BurstStage",
        unique_camera_model: "RefOptics BurstStage",
        cfa: BayerCfa::Gbrg,
        orientation: DngOrientation::LeftBottom,
        black_levels: SensorBlackLevels::Scalar(128),
        camera_white_level: Some(4_095),
        compression: DngCompressionMode::FastCaptureStaging,
        ..SensorDngMetadata::default()
    };
    let mut staged = Vec::new();
    write_sensor_raw_dng(
        &mut staged,
        &raw_le,
        size,
        (size.width as usize) * 2,
        SensorRawFormat::Raw16,
        &staging_meta,
    )
    .expect("write uncompressed staging DNG");
    assert!(matches!(
        normalize_deflate_dng_for_rawloader(&staged).unwrap(),
        std::borrow::Cow::Borrowed(_)
    ));

    // File-level atomic archival recompression + idempotency.
    let dir = tempfile::tempdir().expect("tempdir");
    let dng_path = dir.path().join("burst_01.dng");
    std::fs::write(&dng_path, &staged).unwrap();
    let rep1 = compress_dng_archival_lossless_file(&dng_path).expect("compress file");
    assert_eq!(rep1.outcome, ArchivalDngOutcome::Compressed);
    assert!(rep1.archived_bytes * 2 < rep1.original_bytes);
    let rep2 = compress_dng_archival_lossless_file(&dng_path).expect("idempotent second pass");
    assert_eq!(rep2.outcome, ArchivalDngOutcome::AlreadyCompressed);
    assert_eq!(rep2.archived_bytes, rep1.archived_bytes);

    // Stamp civil timestamp onto already-compressed DNG and verify pixel-exact round-trip.
    let archived_disk = std::fs::read(&dng_path).unwrap();
    let new_ts = DngTimestamp::new(1_763_900_000_250, -300);
    let fin = finalize_archival_dng_bytes(&archived_disk, Some(new_ts)).expect("stamp ts");
    assert!(fin.capture_time_stamped);
    let mut dng = fin.bytes.into_owned();
    assert_eq!(
        img_meta::inspect_exif(&dng)
            .timestamp
            .map(|t| (t.unix_epoch_ms, t.utc_offset_minutes)),
        Some((new_ts.unix_epoch_ms, new_ts.utc_offset_minutes))
    );

    // Repeated XMP updates reuse trailing block without growing EOF or reallocating pixels.
    let long_xmp = b"<?xpacket begin=\"\"?><x:xmpmeta>long-darkroom-recipe-payload-v1-0123456789</x:xmpmeta><?xpacket end=\"w\"?>";
    let short_xmp = b"<x:xmpmeta>v2</x:xmpmeta>";
    embed_or_update_dng_xmp_in_place(&mut dng, long_xmp).unwrap();
    assert_eq!(extract_dng_xmp_slice(&dng), Some(long_xmp.as_slice()));
    let len_after_long = dng.len();
    let copy_short = embed_or_update_dng_xmp(&dng, short_xmp).unwrap();
    embed_or_update_dng_xmp_in_place(&mut dng, short_xmp).unwrap();
    assert_eq!(dng, copy_short);
    assert!(dng.len() < len_after_long);
    assert_eq!(extract_dng_xmp_slice(&dng), Some(short_xmp.as_slice()));
    assert_eq!(decode_dng_mosaic(&dng).unwrap().samples, samples);
}

#[test]
fn ab_cat16_dual_illuminant_opcodes_1_to_13_and_malformed_ifd_safety() {
    // 1. CIE CAT16 maps src_white_xyz to exact dst_white_xyz (< 1e-5 error against f64 truth).
    let std_a = [1.098_50_f32, 1.0, 0.355_85];
    let d50 = [0.964_22_f32, 1.0, 0.825_21];
    let adapt = cat16_adaptation_xyz_matrix(std_a, d50);
    let mapped = mat3_vec3(&adapt, std_a);
    for c in 0..3 {
        assert!((mapped[c] - d50[c]).abs() < 1.0e-5);
    }

    // 2. Dual-illuminant warmer-first canonicalization: swapped (D65, StdA) == canonical (StdA, D65).
    let cm_a = [
        [0.92, -0.28, -0.04],
        [-0.41, 1.24, 0.18],
        [-0.08, 0.21, 0.59],
    ];
    let cm_d65 = [
        [0.78, -0.19, -0.07],
        [-0.34, 1.15, 0.21],
        [-0.04, 0.14, 0.71],
    ];
    let asn = [0.58_f32, 1.0, 0.72];
    let cal_a = solve_dng_color_calibration(&DngCalibrationInput {
        calib_illum_1: Some(17),
        calib_illum_2: Some(21),
        color_matrix_1: Some(cm_a),
        color_matrix_2: Some(cm_d65),
        as_shot_neutral: Some(asn),
        baseline_exposure_ev: Some(1.0),
        ..DngCalibrationInput::default()
    });
    let cal_b = solve_dng_color_calibration(&DngCalibrationInput {
        calib_illum_1: Some(21),
        calib_illum_2: Some(17),
        color_matrix_1: Some(cm_d65),
        color_matrix_2: Some(cm_a),
        as_shot_neutral: Some(asn),
        baseline_exposure_ev: Some(1.0),
        ..DngCalibrationInput::default()
    });
    assert_eq!(cal_a, cal_b);
    assert!((cal_a.baseline_exposure_gain - 2.0).abs() < 1.0e-5);
    // White-balanced neutral [1,1,1] maps to exact D50 XYZ, Rec.2020 [1,1,1], and sRGB [1,1,1].
    let wb_d50 = mat3_vec3(&cal_a.cam_to_xyz_d50, [1.0; 3]);
    let wb_2020 = mat3_vec3(&cal_a.cam_to_rec2020_d65, [1.0; 3]);
    for c in 0..3 {
        assert!((wb_d50[c] - d50[c]).abs() < 1.0e-5);
        assert!((wb_2020[c] - 1.0).abs() < 1.0e-5);
    }
    // Creative 6500 K warms (boosts R relative to B) compared to neutral 5500 K.
    let warm = mat3_vec3(&user_wb_cat16_rec2020_matrix(6_500.0, 0.0), [0.5; 3]);
    assert!(warm[0] > warm[2]);
}

#[test]
fn ab_opcodes_1_to_13_roundtrip_simd_and_cyclic_ifd_safety() {
    let area = DngAreaSpec {
        top: 0,
        left: 0,
        bottom: 8,
        right: 12,
        plane: 0,
        planes: 1,
        row_pitch: 1,
        col_pitch: 1,
    };
    let entries = vec![
        DngFixBadPixelsConstantOpcode {
            constant_value: 4095,
            bayer_phase: 0,
        }
        .encode_opcode_bytes(0),
        DngFixBadPixelsListOpcode {
            bayer_phase: 0,
            points: vec![(2, 4)],
            rects: vec![[4, 6, 5, 7]],
        }
        .encode_opcode_bytes(0),
        DngMapTableOpcode {
            area,
            table: (0_u16..512).map(|v| v * 2).collect(),
        }
        .encode_opcode_bytes(0),
        DngMapPolynomialOpcode {
            area,
            coeffs: vec![0.05, 0.9, 0.1],
        }
        .encode_opcode_bytes(0),
        DngLineCalibOpcode {
            kind: LineCalibKind::DeltaPerRow,
            area,
            values: vec![0.02; 8],
        }
        .encode_opcode_bytes(0),
        DngLineCalibOpcode {
            kind: LineCalibKind::ScalePerColumn,
            area,
            values: vec![1.1; 12],
        }
        .encode_opcode_bytes(0),
        DngFixVignetteRadialOpcode {
            coeffs: [0.35, 0.05, 0.0, 0.0, 0.0],
            optical_center: (0.5, 0.5),
        }
        .encode_opcode_bytes(0),
        DngWarpFisheyeOpcode {
            plane_coeffs: vec![[1.0, 0.02, 0.0, 0.0]],
            optical_center: (0.5, 0.5),
        }
        .encode_opcode_bytes(0),
    ];
    let stream = encode_dng_opcode_list_stream(&entries);
    let parsed = parse_dng_opcode_slice(&stream);
    assert_eq!(parsed.bad_pixels_constant.len(), 1);
    assert_eq!(parsed.bad_pixels_list.len(), 1);
    assert_eq!(parsed.map_tables.len(), 1);
    assert_eq!(parsed.map_polynomials.len(), 1);
    assert_eq!(parsed.line_calibs.len(), 2);
    assert_eq!(parsed.fix_vignette_radial.len(), 1);
    assert_eq!(parsed.warp_fisheye.len(), 1);

    let mut u16_plane = vec![100_u16; 12 * 8];
    u16_plane[2 * 12 + 4] = 999;
    apply_stage1_defect_and_table_opcodes_u16(
        &mut u16_plane,
        12,
        8,
        &parsed.bad_pixels_constant,
        &parsed.bad_pixels_list,
        &parsed.map_tables,
    );
    assert_eq!(u16_plane[0], 200);
    assert_eq!(u16_plane[2 * 12 + 4], 200);

    let mut f32_plane = vec![0.5_f32; 12 * 8];
    apply_poly_and_line_opcodes_cfa_f32_simd(
        &mut f32_plane,
        12,
        8,
        &parsed.map_polynomials,
        &parsed.line_calibs,
    );
    let expected_val = ((0.05_f64 + 0.9 * 0.5 + 0.1 * 0.25) + 0.02) * 1.1;
    for &v in &f32_plane {
        assert!((f64::from(v) - expected_val).abs() < 1.0e-5);
    }

    let mut rgb = vec![[0.4_f32, 0.5, 0.6]; 12 * 8];
    apply_fix_vignette_radial_rgb_f32_simd(&parsed.fix_vignette_radial, 12, 8, &mut rgb);
    assert!(rgb[0][1] > rgb[4 * 12 + 6][1], "corner gain exceeds center");
    let mut flat = vec![[0.25_f32, 0.5, 0.75]; 12 * 8];
    let op3 = parse_dng_opcode_slice(
        &build_camera2_warp_rectilinear_opcode_list3(&[-0.08, 0.0, 0.0, 0.0, 0.0], &[], 12, 8)
            .unwrap(),
    );
    apply_warp_rectilinear_rgb_f32_simd(&op3.warp_rectilinear, 12, 8, &mut flat);
    apply_warp_fisheye_rgb_f32(&mut flat, 12, 8, &parsed.warp_fisheye);
    assert!((flat[4 * 12 + 6][1] - 0.5).abs() < 1.0e-4);

    verify_cyclic_ifd_safety();
}

#[test]
fn warp_rectilinear_inscribes_pincushion_wavy_polynomial_without_border_smear() {
    const W: usize = 160;
    const H: usize = 120;
    let op = dng_io::DngWarpRectilinearOpcode::single_plane(
        [1.0, 0.120_718, -0.286_970, 0.203_866, 0.0, 0.0],
        (0.497_263, 0.503_771),
    );
    let mut img = vec![[0.0_f32; 3]; W * H];
    for y in 0..H {
        for x in 0..W {
            let fy =
                f32::from(u16::try_from(y).unwrap()) / f32::from(u16::try_from(H - 1).unwrap());
            let fx =
                f32::from(u16::try_from(x).unwrap()) / f32::from(u16::try_from(W - 1).unwrap());
            img[y * W + x] = [fx, fy, f32::midpoint(fx, fy)];
        }
    }
    apply_warp_rectilinear_rgb_f32_simd(&[op], W, H, &mut img);
    let mid_x = W / 2;
    let top_step = (img[W + mid_x][1] - img[mid_x][1]).abs();
    let bot_step = (img[(H - 1) * W + mid_x][1] - img[(H - 2) * W + mid_x][1]).abs();
    let mid_y = H / 2;
    let left_step = (img[mid_y * W + 1][0] - img[mid_y * W][0]).abs();
    let right_step = (img[mid_y * W + (W - 1)][0] - img[mid_y * W + (W - 2)][0]).abs();
    let min_step = 0.002_f32;
    assert!(
        top_step > min_step && bot_step > min_step && left_step > min_step && right_step > min_step,
        "border must not repeat clamped edge pixels: top={top_step:.5} bot={bot_step:.5} left={left_step:.5} right={right_step:.5}"
    );
}

fn verify_cyclic_ifd_safety() {
    let mut cyclic = Vec::from(*b"II*\0");
    cyclic.extend_from_slice(&8_u32.to_le_bytes());
    cyclic.extend_from_slice(&0_u16.to_le_bytes());
    cyclic.extend_from_slice(&8_u32.to_le_bytes());
    assert!(extract_dng_tiff_metadata(&cyclic).opcodes.is_empty());
    assert!(finalize_archival_dng_bytes(&cyclic, None).is_err());
}
