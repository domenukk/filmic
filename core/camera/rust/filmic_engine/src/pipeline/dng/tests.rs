use std::io::Cursor;

use tiff::tags::Tag;

use super::*;
use crate::capture::error::CaptureErrorKind;

/// Stored mosaic size of the round-trip tests.
const SIZE: PixelSize = PixelSize {
    width: 6,
    height: 4,
};
/// A framing crop inside [`SIZE`].
const CROP: PixelRect = PixelRect {
    x: 1,
    y: 1,
    width: 4,
    height: 2,
};
/// A crop that reaches past the right edge of [`SIZE`].
const CROP_OUTSIDE: PixelRect = PixelRect {
    x: 3,
    y: 0,
    width: 4,
    height: 2,
};
/// Sample step so neighbouring samples differ.
const SAMPLE_STEP: u16 = 1000;

fn mosaic_16bit_le(size: PixelSize) -> Vec<u8> {
    let modulus = usize::from(u16::MAX);
    (0..usize::try_from(size.pixel_count()).expect("fits"))
        .flat_map(|index| {
            let sample = u16::try_from(index % modulus)
                .unwrap_or(0)
                .wrapping_mul(SAMPLE_STEP);
            sample.to_le_bytes()
        })
        .collect()
}

fn write(options: &DngExportOptions) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    export_dng_with_options(&mut cursor, &mosaic_16bit_le(SIZE), SIZE, options).expect("export");
    cursor.into_inner()
}

fn tag(dng: &[u8], tag: Tag) -> Option<Vec<u32>> {
    test_support::ifd0_uints(dng, tag.to_u16())
}

fn cfa_pattern(pattern: [u8; 4]) -> Vec<u32> {
    pattern.into_iter().map(u32::from).collect()
}

#[test]
fn orientation_crop_and_cfa_tags_round_trip() {
    let options = DngExportOptions {
        cfa: BayerCfa::Bggr,
        orientation: TiffOrientation::RightTop,
        default_crop: Some(CROP),
        ..DngExportOptions::default()
    };
    let dng = write(&options);
    assert_eq!(
        tag(&dng, Tag::Orientation),
        Some(vec![u32::from(TiffOrientation::RightTop.tag_value())])
    );
    assert_eq!(
        tag(&dng, Tag::Unknown(DEFAULT_CROP_ORIGIN_TAG)),
        Some(vec![CROP.x, CROP.y])
    );
    assert_eq!(
        tag(&dng, Tag::Unknown(DEFAULT_CROP_SIZE_TAG)),
        Some(vec![CROP.width, CROP.height])
    );
    assert_eq!(
        tag(&dng, Tag::Unknown(CFA_PATTERN_TAG)),
        Some(cfa_pattern(BayerCfa::Bggr.dng_pattern()))
    );

    let raw = crate::pipeline::negative::decode_raw_image(&dng)
        .expect("decode_raw_image reads Deflate DNG");
    assert_eq!(
        (raw.width, raw.height),
        (
            usize::try_from(SIZE.width).expect("fits"),
            usize::try_from(SIZE.height).expect("fits")
        )
    );
    assert_eq!(raw.cfa.name, "BGGR");
    assert_eq!(raw.make, DNG_CAMERA_MAKE);
}

#[test]
fn export_dng_uses_spec_compliant_deflate_and_even_cfa_rows_per_strip() {
    let dng = write(&DngExportOptions::default());
    // Compression tag (0x0103) must be 8 (Deflate, DNG 1.4+ standard lossless compression).
    assert_eq!(
        tag(&dng, Tag::Compression),
        Some(vec![crate::pipeline::dng_inspect::TIFF_COMPRESSION_DEFLATE])
    );
    // DNGBackwardVersion (0xC613) must be [1, 4, 0, 0] for Compression = 8.
    assert_eq!(
        tag(&dng, Tag::Unknown(DNG_BACKWARD_VERSION_TAG)),
        Some(vec![1, 4, 0, 0])
    );
    // RowsPerStrip (0x0116) must be an even integer multiple of CFARepeatPatternDim[0] (2).
    let rows_per_strip = tag(&dng, Tag::RowsPerStrip)
        .and_then(|v| v.first().copied())
        .expect("RowsPerStrip present");
    assert_eq!(rows_per_strip % CFA_VERTICAL_REPEAT_ROWS, 0);

    // Check optimal_cfa_rows_per_strip on a standard 12MP (4032x3024) 16-bit Bayer frame
    // where 1_000_000 / 8064 would previously have produced an odd 125 rows.
    let rps_12mp = optimal_cfa_rows_per_strip(4032, 3024, BYTES_PER_U16_U32);
    assert_eq!(rps_12mp % CFA_VERTICAL_REPEAT_ROWS, 0);
    assert_eq!(rps_12mp, 34);

    // Verify lossless round-trip on a multi-strip 16-bit Bayer frame.
    let big_size = PixelSize {
        width: 256,
        height: 600,
    };
    let uncompressed_bytes = mosaic_16bit_le(big_size);
    let mut cursor = Cursor::new(Vec::new());
    export_dng_with_options(
        &mut cursor,
        &uncompressed_bytes,
        big_size,
        &DngExportOptions::default(),
    )
    .expect("export multi-strip deflate dng");
    let compressed_dng = cursor.into_inner();
    assert!(
        compressed_dng.len() < uncompressed_bytes.len() / 2,
        "Deflate DNG ({} bytes) should be significantly smaller than raw uncompressed ({} bytes)",
        compressed_dng.len(),
        uncompressed_bytes.len()
    );
    let summary = crate::pipeline::dng_inspect::inspect_dng_bytes(&compressed_dng)
        .expect("inspect_dng_bytes reads Deflate DNG");
    assert_eq!(summary.width, big_size.width);
    assert_eq!(summary.height, big_size.height);
    assert!(
        summary.ifd_tags.iter().any(|t| {
            t.tag_hex == crate::pipeline::dng_inspect::TIFF_TAG_COMPRESSION
                && t.value_repr.contains("Deflate")
        }),
        "expected Deflate compression in DngMetadataReport::ifd_tags: {:?}",
        summary.ifd_tags
    );
    let decoded = crate::pipeline::negative::decode_raw_image(&compressed_dng)
        .expect("decode multi-strip Deflate DNG");
    let dng_io::RawImageData::Integer(samples) = decoded.data else {
        panic!("expected integer samples");
    };
    let roundtrip_bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    assert_eq!(roundtrip_bytes, uncompressed_bytes);
}

#[test]
fn default_export_is_upright_rggb_without_crop() {
    let dng = write(&DngExportOptions::default());
    assert_eq!(
        tag(&dng, Tag::Orientation),
        Some(vec![u32::from(TiffOrientation::TopLeft.tag_value())])
    );
    assert_eq!(tag(&dng, Tag::Unknown(DEFAULT_CROP_ORIGIN_TAG)), None);
    assert_eq!(tag(&dng, Tag::Unknown(DEFAULT_CROP_SIZE_TAG)), None);
    assert_eq!(
        tag(&dng, Tag::Unknown(CFA_PATTERN_TAG)),
        Some(cfa_pattern(BayerCfa::Rggb.dng_pattern()))
    );
    assert_eq!(
        tag(&dng, Tag::Unknown(BLACK_LEVEL_TAG)),
        Some(vec![u32::from(DEFAULT_BLACK_LEVEL)])
    );

    let custom_bl = write(&DngExportOptions {
        black_level: 64,
        ..DngExportOptions::default()
    });
    assert_eq!(
        tag(&custom_bl, Tag::Unknown(BLACK_LEVEL_TAG)),
        Some(vec![64])
    );
}

#[test]
fn invalid_crop_and_length_are_rejected() {
    let options = DngExportOptions {
        default_crop: Some(CROP_OUTSIDE),
        ..DngExportOptions::default()
    };
    let err = export_dng_with_options(
        Cursor::new(Vec::new()),
        &mosaic_16bit_le(SIZE),
        SIZE,
        &options,
    )
    .expect_err("crop outside");
    assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
    let short = &mosaic_16bit_le(SIZE)[1..];
    let err = export_dng_with_options(
        Cursor::new(Vec::new()),
        short,
        SIZE,
        &DngExportOptions::default(),
    )
    .expect_err("odd length");
    assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
}

#[test]
fn remap_rggb_black_levels_to_cfa_orders_all_four_bayer_layouts() {
    let rggb_bl = [60.0_f32, 64.0, 65.0, 68.0];
    assert_eq!(
        remap_rggb_black_levels_to_cfa(rggb_bl, BayerCfa::Rggb, 1023, 1.0),
        [60, 64, 65, 68]
    );
    assert_eq!(
        remap_rggb_black_levels_to_cfa(rggb_bl, BayerCfa::Bggr, 1023, 1.0),
        [68, 64, 65, 60]
    );
    assert_eq!(
        remap_rggb_black_levels_to_cfa(rggb_bl, BayerCfa::Grbg, 1023, 1.0),
        [64, 60, 68, 65]
    );
    assert_eq!(
        remap_rggb_black_levels_to_cfa(rggb_bl, BayerCfa::Gbrg, 1023, 1.0),
        [64, 68, 60, 65]
    );
}

#[test]
fn sensor_raw10_unpack_with_row_stride_and_remap_cfa_black_levels() {
    let size = PixelSize {
        width: 12,
        height: 4,
    };
    let expected_samples: Vec<u16> = (0..(12 * 4))
        .map(|i| u16::try_from((i * 21 + 7) & 0x3FF).unwrap())
        .collect();
    let packed_row = 15_usize; // (12 / 4) * 5
    let stride = packed_row + 16;
    let mut raw10_plane = vec![0xAA_u8; stride * 4];
    for row in 0..4_usize {
        for grp in 0..3_usize {
            let base_px = row * 12 + grp * 4;
            let [p0, p1, p2, p3] = [
                expected_samples[base_px],
                expected_samples[base_px + 1],
                expected_samples[base_px + 2],
                expected_samples[base_px + 3],
            ];
            let dst = row * stride + grp * 5;
            raw10_plane[dst] = u8::try_from(p0 >> 2).unwrap();
            raw10_plane[dst + 1] = u8::try_from(p1 >> 2).unwrap();
            raw10_plane[dst + 2] = u8::try_from(p2 >> 2).unwrap();
            raw10_plane[dst + 3] = u8::try_from(p3 >> 2).unwrap();
            raw10_plane[dst + 4] =
                u8::try_from((p0 & 3) | ((p1 & 3) << 2) | ((p2 & 3) << 4) | ((p3 & 3) << 6))
                    .unwrap();
        }
    }

    let rggb_gains = vec![
        1.25_f32, 1.05, 1.06, 1.35, // (0,0)
        1.10, 1.00, 1.00, 1.15, // (0,1)
        1.15, 1.02, 1.01, 1.20, // (1,0)
        1.30, 1.08, 1.07, 1.40, // (1,1)
    ];
    let cm1 = [Srational::from_f32(0.85); 9];
    let fm1 = [Srational::from_f32(0.45); 9];
    let neutral = [
        Urational::from_f32(0.52),
        Urational::from_f32(1.0),
        Urational::from_f32(0.64),
    ];

    for mode in [
        DngCompressionMode::FastCaptureStaging,
        DngCompressionMode::ArchivalLossless,
    ] {
        let meta = SensorDngMetadata {
            make: "Google",
            model: "Pixel 9 Pro",
            unique_camera_model: "Google Pixel 9 Pro",
            capture_time: Some(CaptureTimestamp::new(1_700_000_000_000, 0)),
            acquisition: CaptureAcquisition::default(),
            cfa: BayerCfa::Bggr,
            orientation: TiffOrientation::RightTop,
            black_levels: SensorBlackLevels::RggbChannels([3840.0, 4096.0, 4096.0, 4224.0]),
            camera_white_level: Some(65_535),
            default_crop: None,
            color_matrix_1: Some(cm1),
            color_matrix_2: Some(cm1),
            forward_matrix_1: Some(fm1),
            forward_matrix_2: Some(fm1),
            calibration_illuminant_1: Some(17),
            calibration_illuminant_2: Some(21),
            as_shot_neutral: Some(neutral),
            lens_shading: Some(LensShadingGrid {
                cols: 2,
                rows: 2,
                rggb_gains: &rggb_gains,
            }),
            xmp_packet: None,
            compression: mode,
        };
        let mut dng = Vec::new();
        write_sensor_raw_dng(
            &mut dng,
            &raw10_plane,
            size,
            stride,
            SensorRawFormat::Raw10,
            &meta,
        )
        .expect("write RAW10 DNG");

        assert_eq!(tag(&dng, Tag::Unknown(WHITE_LEVEL_TAG)), Some(vec![1023]));
        let bl = tag(&dng, Tag::Unknown(BLACK_LEVEL_TAG)).expect("BlackLevel present");
        assert_eq!(bl, vec![66, 64, 64, 60]);

        let (decoded, gain_maps) =
            crate::pipeline::negative::decode_raw_image_and_gain_maps(&dng).expect("decode RAW10");
        assert_eq!(
            gain_maps.len(),
            4,
            "4 Bayer GainMap opcodes must round-trip"
        );
        let dng_io::RawImageData::Integer(samples) = decoded.data else {
            panic!("expected integer samples");
        };
        assert_eq!(samples, expected_samples);
    }
}

#[test]
fn sensor_raw12_unpack_with_row_stride_roundtrip() {
    let size12 = PixelSize {
        width: 8,
        height: 4,
    };
    let expected12: Vec<u16> = (0..(8 * 4))
        .map(|i| u16::try_from((i * 113 + 19) & 0xFFF).unwrap())
        .collect();
    let packed12 = 12_usize; // (8 / 2) * 3
    let stride12 = packed12 + 8;
    let mut raw12_plane = vec![0x55_u8; stride12 * 4];
    for row in 0..4_usize {
        for grp in 0..4_usize {
            let base_px = row * 8 + grp * 2;
            let p0 = expected12[base_px];
            let p1 = expected12[base_px + 1];
            let dst = row * stride12 + grp * 3;
            raw12_plane[dst] = u8::try_from(p0 >> 4).unwrap();
            raw12_plane[dst + 1] = u8::try_from(p1 >> 4).unwrap();
            raw12_plane[dst + 2] = u8::try_from((p0 & 0x0F) | ((p1 & 0x0F) << 4)).unwrap();
        }
    }
    let mut dng12 = Vec::new();
    write_sensor_raw_dng(
        &mut dng12,
        &raw12_plane,
        size12,
        stride12,
        SensorRawFormat::Raw12,
        &SensorDngMetadata::default(),
    )
    .expect("write RAW12 DNG");
    assert_eq!(tag(&dng12, Tag::Unknown(WHITE_LEVEL_TAG)), Some(vec![4095]));
    let decoded12 = crate::pipeline::negative::decode_raw_image(&dng12).expect("decode RAW12");
    let dng_io::RawImageData::Integer(samples12) = decoded12.data else {
        panic!("expected integer samples");
    };
    assert_eq!(samples12, expected12);
}

/// `2023-11-14T22:13:20.042Z`.
const EXIF_CAPTURE_UNIX_MS: i64 = 1_700_000_000_042;
/// Japan Standard Time (`UTC+09:00`).
const JST_OFFSET_MINUTES: i16 = 540;
/// 1/60 s exposure in nanoseconds.
const EXIF_EXPOSURE_NS: u64 = 16_666_667;
/// Sensor sensitivity.
const EXIF_ISO: u16 = 1_250;
/// Lens aperture f-number.
const EXIF_F_NUMBER: f32 = 1.7;
/// Physical focal length.
const EXIF_FOCAL_MM: f32 = 6.9;
/// 35 mm equivalent focal length.
const EXIF_FOCAL_35MM: u16 = 24;
/// `EXIF_EXPOSURE_NS` in seconds.
const EXIF_EXPOSURE_SECONDS: f64 = 0.016_666_667;
/// Rational round-trip tolerance of the exposure time (seconds).
const EXIF_EXPOSURE_EPSILON: f64 = 1e-6;
/// Rational round-trip tolerance of the focal length (millimetres).
const EXIF_FOCAL_EPSILON: f64 = 1e-3;
/// Local civil capture time in JST.
const EXIF_EXPECTED_LOCAL: &[u8] = b"2023:11:15 07:13:20";

#[test]
fn sensor_dng_exif_sub_ifd_carries_local_time_offset_and_acquisition() {
    for mode in [
        DngCompressionMode::FastCaptureStaging,
        DngCompressionMode::ArchivalLossless,
    ] {
        let meta = SensorDngMetadata {
            model: "Pixel 9 Pro",
            capture_time: Some(CaptureTimestamp::new(
                EXIF_CAPTURE_UNIX_MS,
                JST_OFFSET_MINUTES,
            )),
            acquisition: CaptureAcquisition {
                utc_offset_minutes: Some(JST_OFFSET_MINUTES),
                exposure_time_ns: Some(EXIF_EXPOSURE_NS),
                iso: Some(EXIF_ISO),
                f_number: Some(EXIF_F_NUMBER),
                max_aperture_f_number: Some(EXIF_F_NUMBER),
                focal_length_mm: Some(EXIF_FOCAL_MM),
                focal_length_35mm: Some(EXIF_FOCAL_35MM),
            },
            compression: mode,
            ..SensorDngMetadata::default()
        };
        let mut dng = Vec::new();
        write_mosaic_dng(&mut dng, &mosaic_16bit_le(SIZE), SIZE, &meta).expect("write DNG");
        let parsed = exif::Reader::new()
            .read_raw(dng.clone())
            .expect("kamadak-exif");
        let ascii =
            |tag: exif::Tag| match &parsed.get_field(tag, exif::In::PRIMARY).expect("tag").value {
                exif::Value::Ascii(values) => values[0].clone(),
                other => panic!("{tag} not ASCII: {other:?}"),
            };
        for tag in [
            exif::Tag::DateTime,
            exif::Tag::DateTimeOriginal,
            exif::Tag::DateTimeDigitized,
        ] {
            assert_eq!(ascii(tag), EXIF_EXPECTED_LOCAL, "{mode:?} {tag}");
        }
        assert_eq!(ascii(exif::Tag::OffsetTimeOriginal), b"+09:00");
        assert_eq!(ascii(exif::Tag::SubSecTimeOriginal), b"042");
        assert_eq!(ascii(exif::Tag::LensModel), b"Pixel 9 Pro 6.9mm f/1.70");
        let uint = |tag: exif::Tag| {
            parsed
                .get_field(tag, exif::In::PRIMARY)
                .and_then(|f| f.value.get_uint(0))
        };
        assert_eq!(
            uint(exif::Tag::PhotographicSensitivity),
            Some(u32::from(EXIF_ISO))
        );
        assert_eq!(
            uint(exif::Tag::FocalLengthIn35mmFilm),
            Some(u32::from(EXIF_FOCAL_35MM))
        );
        let rational =
            |tag: exif::Tag| match &parsed.get_field(tag, exif::In::PRIMARY).expect("tag").value {
                exif::Value::Rational(values) => values[0].to_f64(),
                other => panic!("{tag} not RATIONAL: {other:?}"),
            };
        assert!(
            (rational(exif::Tag::ExposureTime) - EXIF_EXPOSURE_SECONDS).abs()
                < EXIF_EXPOSURE_EPSILON
        );
        assert!(
            (rational(exif::Tag::FNumber) - f64::from(EXIF_F_NUMBER)).abs() < EXIF_FOCAL_EPSILON
        );
        let expected_apex = 2.0 * f64::from(EXIF_F_NUMBER).log2();
        assert!(
            (rational(exif::Tag::ApertureValue) - expected_apex).abs() < EXIF_FOCAL_EPSILON,
            "Sensor DNG ExifIFD must write APEX ApertureValue (0x9202) = 2*log2(f)"
        );
        assert!(
            (rational(exif::Tag::MaxApertureValue) - expected_apex).abs() < EXIF_FOCAL_EPSILON,
            "Sensor DNG ExifIFD must write APEX MaxApertureValue (0x9205)"
        );
        assert!(
            (rational(exif::Tag::FocalLength) - f64::from(EXIF_FOCAL_MM)).abs()
                < EXIF_FOCAL_EPSILON
        );
        assert_eq!(
            crate::capture::exif_xmp::extract_capture_timestamp_from_photo(&dng),
            Some(CaptureTimestamp::new(
                EXIF_CAPTURE_UNIX_MS,
                JST_OFFSET_MINUTES
            ))
        );
        let decoded = crate::pipeline::negative::decode_raw_image(&dng).expect("decode");
        assert_eq!(decoded.width, SIZE.width as usize);
    }
}

const RAW_ANALOG_ISO_PIXEL9: i32 = 1_410;
const POST_RAW_BOOST_PIXEL9: i32 = 467;
const EXPECTED_BOOSTED_ISO_PIXEL9: u32 = 6_584;
const EXPECTED_BOOSTED_ISO_U16: u16 = 6_584;
const EXTREME_EFFECTIVE_ISO: i32 = 102_400;
const EXTREME_EFFECTIVE_ISO_U32: u32 = 102_400;
const EXPECTED_SENSITIVITY_TYPE_REI: u32 = 2;
const EXPECTED_BASELINE_EV_PIXEL9: f64 = 2.223_422_5;
const BASELINE_EV_ROUNDTRIP_TOLERANCE: f64 = 5e-4;
const LOW_LIGHT_TEST_DIM: u32 = 64;
const LOW_LIGHT_BLACK_LEVEL: u16 = 64;
const LOW_LIGHT_ANALOG_DELTA_A: u16 = 2_400;
const LOW_LIGHT_ANALOG_DELTA_B: u16 = 4_200;
const BOOST_NUMERATOR_U32: u32 = 467;
const BOOST_DENOMINATOR_U32: u32 = 100;
const MAX_PREVIEW_MATCH_DELTA_IRE: f32 = 1.5;
const MAX_SOLVED_RESIDUAL_EV: f32 = 0.15;

#[test]
fn post_raw_sensitivity_boost_writes_baseline_exposure_and_effective_iso_tags() {
    use super::sensor_dng::{
        PostRawExposureMetadata, TAG_BASELINE_EXPOSURE, TAG_RECOMMENDED_EXPOSURE_INDEX,
        TAG_SENSITIVITY_TYPE, write_mosaic_dng_with_post_raw_exposure,
    };

    assert_eq!(
        PostRawExposureMetadata::effective_iso_from_sensor_and_boost(
            RAW_ANALOG_ISO_PIXEL9,
            POST_RAW_BOOST_PIXEL9,
        ),
        Some(EXPECTED_BOOSTED_ISO_PIXEL9),
    );
    let post_raw = PostRawExposureMetadata::from_effective_iso_and_post_raw_boost(
        i32::try_from(EXPECTED_BOOSTED_ISO_PIXEL9).expect("fits i32"),
        POST_RAW_BOOST_PIXEL9,
    );

    for mode in [
        DngCompressionMode::FastCaptureStaging,
        DngCompressionMode::ArchivalLossless,
    ] {
        let acq = CaptureAcquisition::from_camera_values(
            i32::from(JST_OFFSET_MINUTES),
            i64::try_from(EXIF_EXPOSURE_NS).expect("fits i64"),
            i32::try_from(EXPECTED_BOOSTED_ISO_PIXEL9).expect("fits i32"),
            EXIF_F_NUMBER,
            EXIF_FOCAL_MM,
            0.0,
        );
        let meta = SensorDngMetadata {
            make: "Google",
            model: "Pixel 9 Pro",
            unique_camera_model: "Google Pixel 9 Pro",
            capture_time: Some(CaptureTimestamp::new(
                EXIF_CAPTURE_UNIX_MS,
                JST_OFFSET_MINUTES,
            )),
            acquisition: acq,
            compression: mode,
            ..SensorDngMetadata::default()
        };
        let mut dng = Vec::new();
        write_mosaic_dng_with_post_raw_exposure(
            &mut dng,
            &mosaic_16bit_le(SIZE),
            SIZE,
            &meta,
            post_raw,
        )
        .expect("write boosted DNG");

        let parsed = exif::Reader::new()
            .read_raw(dng.clone())
            .expect("kamadak-exif reads boosted DNG");
        let baseline_field = parsed
            .get_field(
                exif::Tag(exif::Context::Tiff, TAG_BASELINE_EXPOSURE),
                exif::In::PRIMARY,
            )
            .expect("IFD0 BaselineExposure (0xC62A) present");
        let exif::Value::SRational(ref srats) = baseline_field.value else {
            panic!(
                "BaselineExposure must be SRATIONAL: {:?}",
                baseline_field.value
            );
        };
        assert!(
            (srats[0].to_f64() - EXPECTED_BASELINE_EV_PIXEL9).abs()
                < BASELINE_EV_ROUNDTRIP_TOLERANCE,
        );
        let exif_uint = |raw_tag: u16| {
            parsed
                .get_field(exif::Tag(exif::Context::Exif, raw_tag), exif::In::PRIMARY)
                .and_then(|f| f.value.get_uint(0))
        };
        assert_eq!(
            parsed
                .get_field(exif::Tag::PhotographicSensitivity, exif::In::PRIMARY)
                .and_then(|f| f.value.get_uint(0)),
            Some(EXPECTED_BOOSTED_ISO_PIXEL9),
        );
        assert_eq!(
            exif_uint(TAG_SENSITIVITY_TYPE),
            Some(EXPECTED_SENSITIVITY_TYPE_REI)
        );
        assert_eq!(
            exif_uint(TAG_RECOMMENDED_EXPOSURE_INDEX),
            Some(EXPECTED_BOOSTED_ISO_PIXEL9)
        );

        let mut photo_exif = crate::capture::exif_xmp::PhotoExifMetadata::default();
        assert!(crate::capture::exif_xmp::overlay_tiff_capture_exif(
            &dng,
            &mut photo_exif
        ));
        assert_eq!(photo_exif.iso_speed, EXPECTED_BOOSTED_ISO_U16);
    }
}

#[test]
fn post_raw_unity_boost_omits_baseline_exposure_and_preserves_32bit_rei() {
    use super::sensor_dng::{
        NEUTRAL_POST_RAW_SENSITIVITY_BOOST, PostRawExposureMetadata, TAG_BASELINE_EXPOSURE,
        TAG_RECOMMENDED_EXPOSURE_INDEX, write_mosaic_dng_with_post_raw_exposure,
    };

    let extreme_acq = CaptureAcquisition::from_camera_values(
        0,
        i64::try_from(EXIF_EXPOSURE_NS).expect("fits i64"),
        EXTREME_EFFECTIVE_ISO,
        EXIF_F_NUMBER,
        EXIF_FOCAL_MM,
        0.0,
    );
    let extreme_post_raw = PostRawExposureMetadata::from_effective_iso_and_post_raw_boost(
        EXTREME_EFFECTIVE_ISO,
        NEUTRAL_POST_RAW_SENSITIVITY_BOOST,
    );
    let extreme_meta = SensorDngMetadata {
        acquisition: extreme_acq,
        ..SensorDngMetadata::default()
    };
    let mut extreme_dng = Vec::new();
    write_mosaic_dng_with_post_raw_exposure(
        &mut extreme_dng,
        &mosaic_16bit_le(SIZE),
        SIZE,
        &extreme_meta,
        extreme_post_raw,
    )
    .expect("write extreme-ISO DNG");
    let parsed_extreme = exif::Reader::new()
        .read_raw(extreme_dng)
        .expect("kamadak-exif reads extreme-ISO DNG");
    assert!(
        parsed_extreme
            .get_field(
                exif::Tag(exif::Context::Tiff, TAG_BASELINE_EXPOSURE),
                exif::In::PRIMARY,
            )
            .is_none(),
        "unity post-RAW boost must omit BaselineExposure"
    );
    assert_eq!(
        parsed_extreme
            .get_field(exif::Tag::PhotographicSensitivity, exif::In::PRIMARY)
            .and_then(|f| f.value.get_uint(0)),
        Some(u32::from(u16::MAX)),
    );
    assert_eq!(
        parsed_extreme
            .get_field(
                exif::Tag(exif::Context::Exif, TAG_RECOMMENDED_EXPOSURE_INDEX),
                exif::In::PRIMARY,
            )
            .and_then(|f| f.value.get_uint(0)),
        Some(EXTREME_EFFECTIVE_ISO_U32),
    );
}

fn build_low_light_boosted_and_reference_dngs(test_size: PixelSize) -> (Vec<u8>, Vec<u8>) {
    use super::sensor_dng::{
        NEUTRAL_POST_RAW_SENSITIVITY_BOOST, PostRawExposureMetadata,
        write_mosaic_dng_with_post_raw_exposure,
    };

    let identity_cm = [
        Srational::from_f32(1.0),
        Srational::from_f32(0.0),
        Srational::from_f32(0.0),
        Srational::from_f32(0.0),
        Srational::from_f32(1.0),
        Srational::from_f32(0.0),
        Srational::from_f32(0.0),
        Srational::from_f32(0.0),
        Srational::from_f32(1.0),
    ];
    let unity_neutral = [Urational::from_f32(1.0); 3];
    let pixel_count = usize::try_from(test_size.pixel_count()).expect("fits usize");
    let mut analog_le = Vec::with_capacity(pixel_count * 2);
    let mut reference_boosted_le = Vec::with_capacity(pixel_count * 2);
    for idx in 0..pixel_count {
        let delta = if idx % 2 == 0 {
            LOW_LIGHT_ANALOG_DELTA_A
        } else {
            LOW_LIGHT_ANALOG_DELTA_B
        };
        let analog_sample = LOW_LIGHT_BLACK_LEVEL + delta;
        let boosted_delta =
            u16::try_from(u32::from(delta) * BOOST_NUMERATOR_U32 / BOOST_DENOMINATOR_U32)
                .expect("fits u16");
        analog_le.extend_from_slice(&analog_sample.to_le_bytes());
        reference_boosted_le
            .extend_from_slice(&(LOW_LIGHT_BLACK_LEVEL + boosted_delta).to_le_bytes());
    }
    let base_meta = SensorDngMetadata {
        black_levels: SensorBlackLevels::Scalar(LOW_LIGHT_BLACK_LEVEL),
        camera_white_level: Some(RAW16_MAX_SAMPLE),
        color_matrix_1: Some(identity_cm),
        as_shot_neutral: Some(unity_neutral),
        compression: DngCompressionMode::FastCaptureStaging,
        ..SensorDngMetadata::default()
    };
    let effective_iso_i32 = i32::try_from(EXPECTED_BOOSTED_ISO_PIXEL9).expect("fits i32");
    let mut boosted_dng = Vec::new();
    write_mosaic_dng_with_post_raw_exposure(
        &mut boosted_dng,
        &analog_le,
        test_size,
        &base_meta,
        PostRawExposureMetadata::from_effective_iso_and_post_raw_boost(
            effective_iso_i32,
            POST_RAW_BOOST_PIXEL9,
        ),
    )
    .expect("write post-RAW boosted DNG");
    let mut reference_dng = Vec::new();
    write_mosaic_dng_with_post_raw_exposure(
        &mut reference_dng,
        &reference_boosted_le,
        test_size,
        &base_meta,
        PostRawExposureMetadata::from_effective_iso_and_post_raw_boost(
            effective_iso_i32,
            NEUTRAL_POST_RAW_SENSITIVITY_BOOST,
        ),
    )
    .expect("write reference DNG");
    (boosted_dng, reference_dng)
}

#[test]
fn post_raw_baseline_exposure_matches_preview_without_double_brightening_in_exposure_match() {
    use crate::{
        capture::{
            develop::{OutputGeometry, develop_mosaic},
            exposure_match::solve_preview_exposure_match,
            finishing::{
                AspectFrame, CaptureFinishing, FramingSpec, OutputResolution, PreviewExposureMatch,
                plan_finishing,
            },
        },
        recipe::FilmRecipe,
        scopes::{AwbAlgorithm, compute_frame_scopes},
    };

    let test_size = PixelSize {
        width: LOW_LIGHT_TEST_DIM,
        height: LOW_LIGHT_TEST_DIM,
    };
    let (boosted_dng, reference_dng) = build_low_light_boosted_and_reference_dngs(test_size);
    let boosted_mosaic = crate::pipeline::negative::decode_and_normalize_mosaic(&boosted_dng)
        .expect("decode boosted mosaic");
    let reference_mosaic = crate::pipeline::negative::decode_and_normalize_mosaic(&reference_dng)
        .expect("decode reference mosaic");

    let recipe = FilmRecipe::default();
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
    let plan = plan_finishing(test_size, finishing).expect("plan finishing");
    let dev_boosted = develop_mosaic(
        &boosted_mosaic,
        &recipe,
        None,
        OutputGeometry::Finished(plan),
    )
    .expect("develop boosted");
    let dev_ref = develop_mosaic(
        &reference_mosaic,
        &recipe,
        None,
        OutputGeometry::Finished(plan),
    )
    .expect("develop reference");

    let boosted_scopes = compute_frame_scopes(
        &dev_boosted.graded.pixels,
        dev_boosted.graded.width,
        dev_boosted.graded.height,
        AwbAlgorithm::WeightedGrayWorld,
    )
    .expect("boosted scopes");
    let ref_scopes = compute_frame_scopes(
        &dev_ref.graded.pixels,
        dev_ref.graded.width,
        dev_ref.graded.height,
        AwbAlgorithm::WeightedGrayWorld,
    )
    .expect("ref scopes");

    assert!(
        (boosted_scopes.mean_luma_ire - ref_scopes.mean_luma_ire).abs()
            <= MAX_PREVIEW_MATCH_DELTA_IRE,
        "BaselineExposure mosaic ({:.2} IRE) must match reference ({:.2} IRE)",
        boosted_scopes.mean_luma_ire,
        ref_scopes.mean_luma_ire,
    );

    let solved_ev = solve_preview_exposure_match(
        &boosted_mosaic,
        &recipe,
        None,
        finishing,
        PreviewExposureMatch {
            target_mean_luma_ire: ref_scopes.mean_luma_ire,
            preview_recipe_offset_ev: 0.0,
            target_luma_std_ire: None,
        },
    )
    .expect("solve exposure match");
    assert!(
        solved_ev.abs() <= MAX_SOLVED_RESIDUAL_EV,
        "solve_preview_exposure_match must not double-brighten BaselineExposure DNG (got {solved_ev:+.3} EV)",
    );
}
