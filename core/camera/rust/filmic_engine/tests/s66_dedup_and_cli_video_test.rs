//! Integration tests for Track S66.1a:
//! - `color_science::{gamut_map_yrg, working_space, photo_encoder}` parity onto `img-codecs`
//! - `optics::distortion` parity onto `lens-optics`
//! - `sensor_dng` `CameraCalibration1/2`, `AnalogBalance`, and `DefaultCrop` DNG tag round-trip
//! - `native_video_bridge` YUV / P010 / MP4 / BMP delegation parity (safe `wide` SIMD + `yuv-log` / `img-codecs` / `img-meta`)
//! - CLI `video develop` subcommand (hermetic raw BGRA & P010 multi-frame develop, `--json`, invalid input rejection, and live `ffmpeg` MP4 round-trip when installed)

use std::{fs, io::Cursor, process::Command};

use filmic_engine::{
    capture::transform::{PixelRect, PixelSize, TiffOrientation},
    cli::{
        CliVideoDevelopJsonReport, EmulsionOverrideArgs, VideoCodecArg, VideoDevelopArgs,
        VideoLogProfileArg, develop_video_clip, run_from_args,
    },
    color_science::{
        self, OutputColorSpace, PhotoDeliveryFormat, PhotoEncodeError, PhotoEncodeRequest,
        PhotoMetadataPayloads, PhotoQualityPreset, Rgb8Image, encode_preview_thumbnail_jpeg,
        encode_rgb8_photo, gamut_map_yrg,
    },
    native_video_bridge::{
        DecodedFrameFormat, DecodedSampleBits, DecodedTransfer, DecodedYuvMatrix, YuvEncodeRequest,
        YuvSampleFormat, build_mp4_colr_box_for_log_wire, build_solid_poster_bmp,
        build_structured_test_pattern_rgb, decoded_yuv420_to_rgb_into,
        develop_session::rgb10_to_ycbcr10_video, encode_rgb_to_bmp_bottom_up,
        encode_rgb_to_yuv_buffer, parse_synthetic_mp4_header_bytes,
    },
    optics::{self, apply_brown_conrady_uv, apply_brown_conrady_uv_auto_crop},
    pipeline::{
        cfa::BayerCfa,
        dng::{
            DngCompressionMode, SensorBlackLevels, SensorDngMetadata, SensorDngOpticalCalibration,
            SensorRawFormat,
            sensor_dng::{
                ANALOG_BALANCE_TAG, CAMERA_CALIBRATION_1_TAG, CAMERA_CALIBRATION_2_TAG,
                DEFAULT_CROP_ORIGIN_TAG, DEFAULT_CROP_SIZE_TAG, PostRawExposureMetadata,
                SensorColorCalibration, SensorPlaneInput, write_mosaic_dng_with_color_calibration,
                write_sensor_raw_dng_with_color_calibration,
            },
        },
    },
    yuv_preview::YuvPlane,
};
use tempfile::TempDir;

const PARITY_TOL: f32 = 1.0e-6;
const RATIONAL_TOL: f64 = 1.0e-3;
const P010_SHIFT: u32 = 6;
const VIDEO_W: u32 = 16;
const VIDEO_H: u32 = 12;
const VIDEO_FRAMES: u64 = 3;

const TEST_REC2020_SAMPLES: [[f32; 3]; 11] = [
    [0.0, 0.0, 0.0],
    [0.18, 0.18, 0.18],
    [1.0, 1.0, 1.0],
    [0.05, 0.82, 0.14],
    [0.85, 0.02, 0.02],
    [0.02, 0.02, 0.92],
    [0.78, 0.02, 0.78],
    [0.01, 0.75, 0.80],
    [1.4, 1.2, 1.1],
    [0.45, 0.32, 0.21],
    [0.22, 0.55, 0.68],
];

fn bits<const N: usize>(v: [f32; N]) -> [u32; N] {
    v.map(f32::to_bits)
}

#[test]
fn color_science_gamut_map_and_working_space_match_img_codecs() {
    assert!(
        (gamut_map_yrg::YRG_CUSP_KNEE_START - img_codecs::YRG_CUSP_KNEE_START).abs()
            <= f32::EPSILON
    );
    assert_eq!(
        color_science::srgb_u8_to_linear_lut().as_slice(),
        img_codecs::srgb_u8_to_linear_lut().as_slice()
    );
    assert_eq!(
        OutputColorSpace::from_recipe_color_space("Display P3"),
        OutputColorSpace::DisplayP3
    );
    assert_eq!(
        OutputColorSpace::DisplayP3.canonical_label(),
        img_codecs::COLOR_SPACE_LABEL_DISPLAY_P3
    );
    assert_eq!(
        OutputColorSpace::Srgb.icc_profile_bytes(),
        img_codecs::SRGB_ICC_PROFILE
    );
    assert_eq!(
        OutputColorSpace::DisplayP3.icc_profile_bytes(),
        img_codecs::DISPLAY_P3_ICC_PROFILE
    );

    for sample in TEST_REC2020_SAMPLES {
        let lms = gamut_map_yrg::rec2020_to_lms_2006(sample);
        assert_eq!(bits(lms), bits(img_codecs::rec2020_to_lms_2006(sample)));
        assert_eq!(
            bits(gamut_map_yrg::lms_2006_to_rec2020(lms)),
            bits(img_codecs::lms_2006_to_rec2020(lms))
        );
        assert_eq!(
            bits(gamut_map_yrg::lms_2006_to_yrg(lms)),
            bits(img_codecs::lms_2006_to_yrg(lms))
        );
        let yrg = gamut_map_yrg::rec2020_to_yrg(sample);
        assert_eq!(
            bits(gamut_map_yrg::yrg_to_lms_2006(yrg)),
            bits(img_codecs::yrg_to_lms_2006(yrg))
        );
        assert_eq!(
            bits(gamut_map_yrg::yrg_to_rec2020(yrg)),
            bits(img_codecs::yrg_to_rec2020(yrg))
        );
        let ych = gamut_map_yrg::yrg_to_ych(yrg);
        assert_eq!(bits(ych), bits(img_codecs::yrg_to_ych(yrg)));
        assert_eq!(
            bits(gamut_map_yrg::ych_to_yrg(ych)),
            bits(img_codecs::ych_to_yrg(ych))
        );
        assert!(
            (color_science::iec_61966_2_1_oetf(sample[0])
                - img_codecs::iec_61966_2_1_oetf(sample[0]))
            .abs()
                <= PARITY_TOL
        );
        assert!(
            (color_science::iec_61966_2_1_eotf(sample[1])
                - img_codecs::iec_61966_2_1_eotf(sample[1]))
            .abs()
                <= PARITY_TOL
        );
    }
    assert_eq!(
        gamut_map_yrg::yrg_soft_knee_ray_scale(0.82).to_bits(),
        img_codecs::yrg_soft_knee_ray_scale(0.82).to_bits()
    );

    for space in [OutputColorSpace::Srgb, OutputColorSpace::DisplayP3] {
        let codec_space = space.into_codec();
        for sample in TEST_REC2020_SAMPLES {
            assert_eq!(
                bits(gamut_map_yrg::gamut_map_linear_rec2020_yrg(sample, space)),
                bits(img_codecs::gamut_map_linear_rec2020_yrg(
                    sample,
                    codec_space
                ))
            );
            assert_eq!(
                bits(gamut_map_yrg::gamut_map_and_encode_rec2020_yrg(
                    sample, space
                )),
                bits(img_codecs::gamut_map_and_encode_rec2020_yrg(
                    sample,
                    codec_space
                ))
            );
        }
        let mut engine_plane = TEST_REC2020_SAMPLES.to_vec();
        let mut codec_plane = TEST_REC2020_SAMPLES.to_vec();
        gamut_map_yrg::gamut_map_and_encode_rec2020_plane_in_place_simd(&mut engine_plane, space);
        img_codecs::gamut_map_and_encode_rec2020_plane_in_place_simd(&mut codec_plane, codec_space);
        assert_eq!(engine_plane, codec_plane);
        assert_eq!(
            gamut_map_yrg::gamut_map_rec2020_plane_to_rgb8_simd(&TEST_REC2020_SAMPLES, space),
            img_codecs::gamut_map_rec2020_plane_to_rgb8_simd(&TEST_REC2020_SAMPLES, codec_space)
        );
    }
}

#[test]
fn photo_encoder_formats_and_icc_profiles_match_img_codecs() {
    assert_eq!(
        color_science::SRGB_ICC_PROFILE,
        img_codecs::SRGB_ICC_PROFILE
    );
    assert_eq!(
        color_science::DISPLAY_P3_ICC_PROFILE,
        img_codecs::DISPLAY_P3_ICC_PROFILE
    );
    let rgb = build_structured_test_pattern_rgb(32, 24);
    let img = Rgb8Image {
        pixels: &rgb,
        width: 32,
        height: 24,
    };
    let meta = PhotoMetadataPayloads {
        exif_tiff: None,
        xmp_packet: Some(b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>"),
        icc_profile: Some(color_science::DISPLAY_P3_ICC_PROFILE),
    };
    for format in [
        PhotoDeliveryFormat::Jpeg,
        PhotoDeliveryFormat::Webp,
        PhotoDeliveryFormat::Jxl,
    ] {
        let encoded = encode_rgb8_photo(
            img,
            &PhotoEncodeRequest {
                format,
                quality: PhotoQualityPreset::Archival.quality(),
                metadata: meta,
            },
        )
        .expect("encode photo");
        assert!(!encoded.is_empty(), "{format:?} output must be non-empty");
    }
    let thumb = encode_preview_thumbnail_jpeg(img).expect("thumbnail JPEG");
    assert_eq!(&thumb[..2], &[0xFF, 0xD8]);
    assert!(matches!(
        encode_rgb8_photo(
            img,
            &PhotoEncodeRequest {
                format: PhotoDeliveryFormat::Webp,
                quality: 0,
                metadata: PhotoMetadataPayloads::default(),
            }
        ),
        Err(PhotoEncodeError::InvalidQuality(0))
    ));
}

#[test]
fn optics_distortion_delegates_identically_to_lens_optics() {
    for (aspect, k1, k2) in [
        (4.0 / 3.0, -0.18, 0.04),
        (16.0 / 9.0, 0.22, -0.06),
        (1.0, 0.0, 0.0),
    ] {
        assert_eq!(
            optics::compute_brown_conrady_inscribed_scale(aspect, k1, k2).to_bits(),
            lens_optics::compute_brown_conrady_inscribed_scale(aspect, k1, k2).to_bits()
        );
        for uv in [[0.1_f32, 0.2], [0.5, 0.5], [0.92, 0.88]] {
            assert_eq!(
                apply_brown_conrady_uv(uv, aspect, k1, k2).map(f32::to_bits),
                lens_optics::apply_brown_conrady_uv_inscribed(uv, aspect, k1, k2, false)
                    .map(f32::to_bits)
            );
            assert_eq!(
                apply_brown_conrady_uv_auto_crop(uv, aspect, k1, k2, true).map(f32::to_bits),
                lens_optics::apply_brown_conrady_uv_inscribed(uv, aspect, k1, k2, true)
                    .map(f32::to_bits)
            );
        }
    }
}

fn read_dng_ifd0_field(dng_bytes: &[u8], tag_id: u16) -> exif::Field {
    let parsed = exif::Reader::new()
        .read_from_container(&mut Cursor::new(dng_bytes))
        .expect("parse DNG TIFF IFD0");
    parsed
        .get_field(exif::Tag(exif::Context::Tiff, tag_id), exif::In::PRIMARY)
        .unwrap_or_else(|| panic!("DNG tag 0x{tag_id:04X} missing"))
        .clone()
}

fn read_srational_tag_f64(dng_bytes: &[u8], tag_id: u16) -> Vec<f64> {
    match read_dng_ifd0_field(dng_bytes, tag_id).value {
        exif::Value::SRational(vals) => vals.into_iter().map(|r| r.to_f64()).collect(),
        other => panic!("expected SRATIONAL for tag 0x{tag_id:04X}, got {other:?}"),
    }
}

fn read_urational_tag_f64(dng_bytes: &[u8], tag_id: u16) -> Vec<f64> {
    match read_dng_ifd0_field(dng_bytes, tag_id).value {
        exif::Value::Rational(vals) => vals.into_iter().map(|r| r.to_f64()).collect(),
        other => panic!("expected RATIONAL for tag 0x{tag_id:04X}, got {other:?}"),
    }
}

fn read_u32_tag(dng_bytes: &[u8], tag_id: u16) -> Vec<u32> {
    match read_dng_ifd0_field(dng_bytes, tag_id).value {
        exif::Value::Long(vals) => vals,
        exif::Value::Short(vals) => vals.into_iter().map(u32::from).collect(),
        other => panic!("expected LONG/SHORT for tag 0x{tag_id:04X}, got {other:?}"),
    }
}

#[test]
fn sensor_dng_forwards_camera_calibration_analog_balance_and_default_crop() {
    let size = PixelSize {
        width: 32,
        height: 24,
    };
    let samples: Vec<u16> = (0..(size.width * size.height))
        .map(|i| u16::try_from(64 + (i * 7) % 900).unwrap_or(64))
        .collect();
    let raw_le: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();

    let cc1: [f32; 9] = [1.02, -0.01, 0.005, 0.0, 0.99, 0.01, -0.005, 0.02, 1.03];
    let cc2: [f32; 9] = [0.98, 0.015, 0.0, -0.01, 1.01, 0.0, 0.0, -0.015, 0.97];
    let analog_balance: [f32; 3] = [1.125, 1.0, 1.25];
    let default_crop: [u32; 4] = [4, 2, 24, 20];

    let color_calib = SensorColorCalibration {
        camera_calibration_1: Some(cc1),
        camera_calibration_2: Some(cc2),
        analog_balance: Some(analog_balance),
        default_crop: Some(default_crop),
    };
    let meta = SensorDngMetadata {
        make: "Reference",
        model: "SensorTest",
        unique_camera_model: "Reference SensorTest",
        cfa: BayerCfa::Rggb,
        orientation: TiffOrientation::TopLeft,
        black_levels: SensorBlackLevels::Scalar(64),
        camera_white_level: Some(1023),
        default_crop: Some(PixelRect {
            x: 0,
            y: 0,
            width: 32,
            height: 24,
        }),
        compression: DngCompressionMode::ArchivalLossless,
        ..SensorDngMetadata::default()
    };

    let mut mosaic_dng = Vec::new();
    write_mosaic_dng_with_color_calibration(
        &mut mosaic_dng,
        &raw_le,
        size,
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
        &color_calib,
    )
    .expect("write mosaic DNG with color calibration");

    let mut sensor_dng = Vec::new();
    let stride = (size.width as usize) * 2;
    write_sensor_raw_dng_with_color_calibration(
        &mut sensor_dng,
        SensorPlaneInput {
            plane_bytes: &raw_le,
            size,
            row_stride: stride,
            format: SensorRawFormat::Raw16,
        },
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
        &color_calib,
    )
    .expect("write sensor RAW16 DNG with color calibration");

    for (label, dng_bytes) in [("mosaic", &mosaic_dng), ("sensor_raw16", &sensor_dng)] {
        let got_cc1 = read_srational_tag_f64(dng_bytes, CAMERA_CALIBRATION_1_TAG);
        let got_cc2 = read_srational_tag_f64(dng_bytes, CAMERA_CALIBRATION_2_TAG);
        let got_ab = read_urational_tag_f64(dng_bytes, ANALOG_BALANCE_TAG);
        let got_origin = read_u32_tag(dng_bytes, DEFAULT_CROP_ORIGIN_TAG);
        let got_size = read_u32_tag(dng_bytes, DEFAULT_CROP_SIZE_TAG);

        assert_eq!(got_cc1.len(), 9, "{label} CC1 length");
        assert_eq!(got_cc2.len(), 9, "{label} CC2 length");
        assert_eq!(got_ab.len(), 3, "{label} AnalogBalance length");
        for (idx, (&got, &want)) in got_cc1.iter().zip(cc1.iter()).enumerate() {
            assert!(
                (got - f64::from(want)).abs() <= RATIONAL_TOL,
                "{label} CC1[{idx}]: got {got}, expected {want}"
            );
        }
        for (idx, (&got, &want)) in got_cc2.iter().zip(cc2.iter()).enumerate() {
            assert!(
                (got - f64::from(want)).abs() <= RATIONAL_TOL,
                "{label} CC2[{idx}]: got {got}, expected {want}"
            );
        }
        for (idx, (&got, &want)) in got_ab.iter().zip(analog_balance.iter()).enumerate() {
            assert!(
                (got - f64::from(want)).abs() <= RATIONAL_TOL,
                "{label} AnalogBalance[{idx}]: got {got}, expected {want}"
            );
        }
        assert_eq!(got_origin, vec![4, 2], "{label} DefaultCropOrigin");
        assert_eq!(got_size, vec![24, 20], "{label} DefaultCropSize");

        let decoded = dng_io::decode_dng_mosaic(dng_bytes).expect("decode DNG mosaic");
        assert_eq!(
            decoded.samples, samples,
            "{label} lossless sample round-trip"
        );
    }
}

fn build_test_synthetic_mp4(
    width: i32,
    height: i32,
    fps: i32,
    duration_ms: i32,
    orientation_degrees: i32,
    colr_box: Option<&[u8]>,
) -> Vec<u8> {
    const FTYP_SIZE: u32 = 20;
    const MOOV_BASE_SIZE: u32 = 28;
    const MDAT_SIZE: u32 = 16;
    const ISOM_MINOR: u32 = 0x0000_0200;
    let colr = colr_box.unwrap_or(&[]);
    let colr_len = u32::try_from(colr.len()).unwrap_or(0);
    let mut buf = Vec::with_capacity((FTYP_SIZE + MOOV_BASE_SIZE + colr_len + MDAT_SIZE) as usize);
    buf.extend_from_slice(&FTYP_SIZE.to_be_bytes());
    buf.extend_from_slice(b"ftyp");
    buf.extend_from_slice(b"isom");
    buf.extend_from_slice(&ISOM_MINOR.to_be_bytes());
    buf.extend_from_slice(b"isom");
    buf.extend_from_slice(&(MOOV_BASE_SIZE + colr_len).to_be_bytes());
    buf.extend_from_slice(b"moov");
    buf.extend_from_slice(&width.to_be_bytes());
    buf.extend_from_slice(&height.to_be_bytes());
    buf.extend_from_slice(&fps.to_be_bytes());
    buf.extend_from_slice(&duration_ms.to_be_bytes());
    buf.extend_from_slice(&orientation_degrees.to_be_bytes());
    buf.extend_from_slice(colr);
    buf.extend_from_slice(&MDAT_SIZE.to_be_bytes());
    buf.extend_from_slice(b"mdat");
    buf.extend_from_slice(&i64::from(duration_ms).to_be_bytes());
    buf
}

#[test]
fn native_video_bridge_yuv_p010_bmp_and_mp4_delegation_parity() {
    let rgb = build_structured_test_pattern_rgb(24, 16);
    let bmp = encode_rgb_to_bmp_bottom_up(&rgb, 24, 16);
    let (decoded_rgb, bw, bh) = img_codecs::decode_bmp_to_rgb8(&bmp).expect("decode BMP");
    assert_eq!((bw, bh), (24, 16));
    assert_eq!(decoded_rgb, rgb);

    let solid = build_solid_poster_bmp();
    let (solid_rgb, sw, sh) = img_codecs::decode_bmp_to_rgb8(&solid).expect("decode solid poster");
    assert_eq!((sw, sh), (8, 8));
    assert!(solid_rgb.iter().all(|&b| b == 32));

    let colr = build_mp4_colr_box_for_log_wire("hlg10");
    let mp4 = build_test_synthetic_mp4(1920, 1080, 24, 1500, 90, Some(&colr));
    assert_eq!(
        parse_synthetic_mp4_header_bytes(&mp4),
        Some([1920, 1080, 24, 1500, 90])
    );
    let boxes = img_meta::inspect_mp4_boxes(&mp4);
    let fourccs: Vec<[u8; 4]> = boxes.iter().map(|b| b.fourcc).collect();
    assert_eq!(fourccs, vec![*b"ftyp", *b"moov", *b"mdat"]);

    let mut nv12 = vec![0_u8; YuvSampleFormat::Sdr8.semi_planar_frame_bytes(24, 16)];
    let req = YuvEncodeRequest {
        rgb: &rgb,
        src_width: 24,
        src_height: 16,
        dst_width: 24,
        dst_height: 16,
        format: YuvSampleFormat::Sdr8,
    };
    assert_eq!(
        encode_rgb_to_yuv_buffer(&req, nv12.len(), &mut nv12),
        nv12.len()
    );
    let (y_slice, uv_slice) = nv12.split_at(24 * 16);
    let mut roundtrip_rgb = vec![0_u8; rgb.len()];
    assert!(decoded_yuv420_to_rgb_into(
        YuvPlane {
            data: y_slice,
            row_stride: 24,
            pixel_stride: 1,
        },
        YuvPlane {
            data: uv_slice,
            row_stride: 24,
            pixel_stride: 2,
        },
        YuvPlane {
            data: &uv_slice[1..],
            row_stride: 24,
            pixel_stride: 2,
        },
        &DecodedFrameFormat {
            width: 24,
            height: 16,
            bits: DecodedSampleBits::Eight,
            matrix: DecodedYuvMatrix::Bt709,
            full_range: false,
            transfer: DecodedTransfer::Sdr,
            rotation_degrees: 0,
        },
        &mut roundtrip_rgb,
    ));
    assert_eq!(roundtrip_rgb.len(), rgb.len());
}

fn build_synthetic_bgra_frames(width: u32, height: u32, frames: u64) -> Vec<u8> {
    let frame_count = usize::try_from(frames).expect("frame count fits usize");
    let mut out = Vec::with_capacity((width as usize) * (height as usize) * 4 * frame_count);
    for f in 0..frames {
        let shift = u8::try_from((f * 20) % 120).unwrap_or(0);
        for y in 0..height {
            for x in 0..width {
                let r = u8::try_from((40 + x * 10) % 255)
                    .unwrap_or(128)
                    .saturating_add(shift / 2);
                let g = u8::try_from((50 + y * 12) % 255).unwrap_or(128);
                let b = u8::try_from((80 + (x + y) * 5) % 255).unwrap_or(128);
                out.extend_from_slice(&[b, g, r, 0xFF]);
            }
        }
    }
    out
}

fn build_synthetic_p010_frames(width: u32, height: u32, frames: u64) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let cw = w.div_ceil(2);
    let ch = h.div_ceil(2);
    let frame_count = usize::try_from(frames).expect("frame count fits usize");
    let mut out = Vec::with_capacity((w * h * 2 + cw * ch * 4) * frame_count);
    for f in 0..frames {
        let f_off = u16::try_from(f * 32).unwrap_or(0);
        let mut y_plane = Vec::with_capacity(w * h * 2);
        let mut uv_plane = Vec::with_capacity(cw * ch * 4);
        for row in 0..h {
            for col in 0..w {
                let r10 = (220_u16 + u16::try_from((col * 28) % 500).unwrap_or(0) + f_off).min(950);
                let g10 = (260_u16 + u16::try_from((row * 30) % 450).unwrap_or(0)).min(950);
                let b10 = (180_u16 + u16::try_from(((row + col) * 18) % 400).unwrap_or(0)).min(950);
                let [luma10, blue_c10, red_c10] = rgb10_to_ycbcr10_video([r10, g10, b10]);
                y_plane.extend_from_slice(&(luma10 << P010_SHIFT).to_le_bytes());
                if row % 2 == 0 && col % 2 == 0 {
                    uv_plane.extend_from_slice(&(blue_c10 << P010_SHIFT).to_le_bytes());
                    uv_plane.extend_from_slice(&(red_c10 << P010_SHIFT).to_le_bytes());
                }
            }
        }
        out.extend_from_slice(&y_plane);
        out.extend_from_slice(&uv_plane);
    }
    out
}

fn default_raw_bgra_args(
    input: std::path::PathBuf,
    output: std::path::PathBuf,
) -> VideoDevelopArgs {
    VideoDevelopArgs {
        input: Some(input),
        input_flag: None,
        output,
        preset: Some("golden-200".to_string()),
        recipe: None,
        lut: None,
        emulsion: EmulsionOverrideArgs {
            exposure: Some(0.35),
            grain: Some(0.15),
            ..EmulsionOverrideArgs::default()
        },
        log_profile: VideoLogProfileArg::Auto,
        codec: VideoCodecArg::H264,
        crf: 18,
        no_audio: true,
        raw_bgra: true,
        raw_p010: false,
        width: Some(VIDEO_W),
        height: Some(VIDEO_H),
        frames: None,
        trim_start_ms: None,
        trim_end_ms: None,
        speed: None,
    }
}

#[test]
fn cli_video_develop_hermetic_raw_bgra_and_p010() {
    let dir = TempDir::new().expect("tempdir");

    let bgra_in = dir.path().join("clip.bgra");
    let bgra_out = dir.path().join("graded_bgra.raw");
    let raw_bgra_bytes = build_synthetic_bgra_frames(VIDEO_W, VIDEO_H, VIDEO_FRAMES);
    fs::write(&bgra_in, &raw_bgra_bytes).expect("write raw bgra");

    let args = default_raw_bgra_args(bgra_in.clone(), bgra_out.clone());
    let report: CliVideoDevelopJsonReport =
        develop_video_clip(&args).expect("raw BGRA video develop");
    assert_eq!(report.width, VIDEO_W);
    assert_eq!(report.height, VIDEO_H);
    assert_eq!(report.frames_processed, VIDEO_FRAMES);
    assert_eq!(report.mode, "raw-bgra");
    assert_eq!(report.transfer, "sdr");
    let expected_out_bytes = u64::from(VIDEO_W) * u64::from(VIDEO_H) * 4 * VIDEO_FRAMES;
    assert_eq!(report.bytes_written, expected_out_bytes);
    let graded_bgra = fs::read(&bgra_out).expect("read graded bgra");
    assert_eq!(graded_bgra.len() as u64, expected_out_bytes);
    assert_ne!(
        graded_bgra, raw_bgra_bytes,
        "grading must alter BGRA pixels"
    );
    assert!(
        graded_bgra
            .as_chunks::<4>()
            .0
            .iter()
            .all(|px| px[3] == 0xFF),
        "output BGRA alpha must be opaque 0xFF"
    );

    let bgra_capped = dir.path().join("capped.bgra");
    run_from_args([
        "filmic",
        "video",
        "develop",
        bgra_in.to_str().expect("utf8 path"),
        "-o",
        bgra_capped.to_str().expect("utf8 path"),
        "--raw-bgra",
        "--width",
        "16",
        "--height",
        "12",
        "--frames",
        "2",
        "--preset",
        "golden-200",
        "--json",
    ])
    .expect("CLI video develop --raw-bgra --json");
    assert_eq!(
        fs::metadata(&bgra_capped).expect("stat capped").len(),
        u64::from(VIDEO_W) * u64::from(VIDEO_H) * 4 * 2
    );

    let p010_in = dir.path().join("clip.p010");
    let p010_out = dir.path().join("graded_p010.bgra");
    let raw_p010_bytes = build_synthetic_p010_frames(VIDEO_W, VIDEO_H, 2);
    fs::write(&p010_in, &raw_p010_bytes).expect("write raw p010");
    let p010_report = develop_video_clip(&VideoDevelopArgs {
        input: Some(p010_in),
        output: p010_out.clone(),
        preset: Some("chrome-64".to_string()),
        emulsion: EmulsionOverrideArgs::default(),
        log_profile: VideoLogProfileArg::Hlg10,
        raw_bgra: false,
        raw_p010: true,
        ..args
    })
    .expect("raw P010 HLG10 video develop");
    assert_eq!(p010_report.frames_processed, 2);
    assert_eq!(p010_report.mode, "raw-p010");
    assert_eq!(p010_report.transfer, "hlg10");
    let graded_p010 = fs::read(&p010_out).expect("read graded p010 bgra");
    assert_eq!(
        graded_p010.len(),
        (VIDEO_W as usize) * (VIDEO_H as usize) * 4 * 2
    );
    assert!(graded_p010.iter().any(|&b| b != 0 && b != 0xFF));
}

#[test]
fn cli_video_develop_rejects_invalid_inputs() {
    let dir = TempDir::new().expect("tempdir");
    let bgra_in = dir.path().join("clip.bgra");
    let bgra_out = dir.path().join("out.bgra");
    let raw_bgra_bytes = build_synthetic_bgra_frames(VIDEO_W, VIDEO_H, 1);
    fs::write(&bgra_in, &raw_bgra_bytes).expect("write raw bgra");
    let p010_in = dir.path().join("clip.p010");
    fs::write(&p010_in, build_synthetic_p010_frames(VIDEO_W, VIDEO_H, 1)).expect("write p010");
    let args = default_raw_bgra_args(bgra_in, bgra_out);

    let truncated = dir.path().join("truncated.bgra");
    fs::write(&truncated, &raw_bgra_bytes[..17]).expect("write truncated");
    assert!(
        develop_video_clip(&VideoDevelopArgs {
            input: Some(truncated),
            ..args.clone()
        })
        .is_err()
    );
    assert!(
        develop_video_clip(&VideoDevelopArgs {
            input: Some(dir.path().join("does_not_exist.mp4")),
            ..args.clone()
        })
        .is_err()
    );
    assert!(
        develop_video_clip(&VideoDevelopArgs {
            crf: 52,
            ..args.clone()
        })
        .is_err()
    );
    assert!(
        develop_video_clip(&VideoDevelopArgs {
            frames: Some(0),
            ..args.clone()
        })
        .is_err()
    );
    assert!(
        develop_video_clip(&VideoDevelopArgs {
            log_profile: VideoLogProfileArg::Hlg10,
            ..args.clone()
        })
        .is_err()
    );
    assert!(
        develop_video_clip(&VideoDevelopArgs {
            input: Some(p010_in),
            raw_bgra: false,
            raw_p010: true,
            log_profile: VideoLogProfileArg::Sdr,
            ..args
        })
        .is_err()
    );
}

#[test]
fn cli_video_develop_live_ffmpeg_mp4_roundtrip_when_installed() {
    let has_ffmpeg = Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_ok_and(|out| out.status.success());
    let has_ffprobe = Command::new("ffprobe")
        .arg("-version")
        .output()
        .is_ok_and(|out| out.status.success());
    if !has_ffmpeg || !has_ffprobe {
        return;
    }

    let dir = TempDir::new().expect("tempdir");
    let src_mp4 = dir.path().join("input.mp4");
    let dst_mp4 = dir.path().join("developed.mp4");

    let generated = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=64x48:rate=24:duration=0.2",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(&src_mp4)
        .output()
        .expect("spawn ffmpeg testsrc2");
    assert!(
        generated.status.success(),
        "ffmpeg test clip generation failed: {}",
        String::from_utf8_lossy(&generated.stderr)
    );

    let report = develop_video_clip(&VideoDevelopArgs {
        input: Some(src_mp4),
        input_flag: None,
        output: dst_mp4.clone(),
        preset: Some("golden-200".to_string()),
        recipe: None,
        lut: None,
        emulsion: EmulsionOverrideArgs::default(),
        log_profile: VideoLogProfileArg::Auto,
        codec: VideoCodecArg::H264,
        crf: 20,
        no_audio: true,
        raw_bgra: false,
        raw_p010: false,
        width: None,
        height: None,
        frames: None,
        trim_start_ms: None,
        trim_end_ms: None,
        speed: None,
    })
    .expect("live ffmpeg MP4 develop");

    assert_eq!((report.width, report.height), (64, 48));
    assert!(report.frames_processed >= 4);
    assert_eq!(report.mode, "ffmpeg-mp4");
    assert_eq!(report.transfer, "sdr");
    assert!(report.bytes_written > 0);

    let out_bytes = fs::read(&dst_mp4).expect("read developed MP4");
    let boxes = img_meta::inspect_mp4_boxes(&out_bytes);
    assert!(boxes.iter().any(|b| b.fourcc == *b"ftyp"));
    assert!(boxes.iter().any(|b| b.fourcc == *b"moov"));
    assert!(boxes.iter().any(|b| b.fourcc == *b"mdat"));
}

#[derive(serde::Deserialize)]
struct ProbeMediaOutput {
    streams: Vec<ProbeMediaStream>,
    format: ProbeMediaFormat,
}

#[derive(serde::Deserialize)]
struct ProbeMediaStream {
    codec_type: String,
    codec_name: Option<String>,
    channels: Option<u32>,
}

#[derive(serde::Deserialize)]
struct ProbeMediaFormat {
    duration: String,
}

fn probe_mp4_media(path: &std::path::Path) -> (f64, bool, Option<String>, Option<u32>) {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration:stream=codec_type,codec_name,channels",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .expect("run ffprobe");
    assert!(
        out.status.success(),
        "ffprobe failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let parsed: ProbeMediaOutput = serde_json::from_slice(&out.stdout).expect("parse ffprobe JSON");
    let duration_s: f64 = parsed.format.duration.trim().parse().expect("duration f64");
    let audio = parsed.streams.iter().find(|s| s.codec_type == "audio");
    (
        duration_s,
        audio.is_some(),
        audio.and_then(|s| s.codec_name.clone()),
        audio.and_then(|s| s.channels),
    )
}

fn mp4_develop_args(
    input: std::path::PathBuf,
    output: std::path::PathBuf,
    preset: Option<&str>,
    recipe: Option<std::path::PathBuf>,
) -> VideoDevelopArgs {
    VideoDevelopArgs {
        input: Some(input),
        input_flag: None,
        output,
        preset: preset.map(str::to_string),
        recipe,
        lut: None,
        emulsion: EmulsionOverrideArgs::default(),
        log_profile: VideoLogProfileArg::Auto,
        codec: VideoCodecArg::H264,
        crf: 24,
        no_audio: false,
        raw_bgra: false,
        raw_p010: false,
        width: None,
        height: None,
        frames: None,
        trim_start_ms: None,
        trim_end_ms: None,
        speed: None,
    }
}

fn generate_test_mp4_with_stereo_audio(dst: &std::path::Path) -> bool {
    let has_tools = ["ffmpeg", "ffprobe"].into_iter().all(|bin| {
        Command::new(bin)
            .arg("-version")
            .output()
            .is_ok_and(|o| o.status.success())
    });
    if !has_tools {
        return false;
    }
    let generated = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=64x48:rate=20:duration=2.0",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000:duration=2.0",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-ac",
            "2",
            "-b:a",
            "128k",
            "-shortest",
        ])
        .arg(dst)
        .output()
        .expect("generate test mp4 with audio");
    assert!(
        generated.status.success(),
        "ffmpeg audio clip generation failed: {}",
        String::from_utf8_lossy(&generated.stderr)
    );
    true
}

#[test]
fn cli_video_develop_honors_trim_speed_and_preserves_audio_via_atempo() {
    let dir = TempDir::new().expect("tempdir");
    let src_mp4 = dir.path().join("src_audio_2s.mp4");
    if !generate_test_mp4_with_stereo_audio(&src_mp4) {
        return;
    }

    let recipe_path = dir.path().join("trim_slow.filmic");
    let mut recipe_json =
        filmic_engine::presets::preset_for_stock(filmic_engine::presets::FilmStockId::Vivid400)
            .recipe
            .to_json()
            .expect("serialize recipe");
    recipe_json.pop();
    recipe_json.push_str(
        ",\"video_trim_start_ms\":500,\"video_trim_end_ms\":1500,\"video_playback_speed\":0.5}",
    );
    fs::write(&recipe_path, &recipe_json).expect("write trim_slow.filmic");

    let out_trim_slow = dir.path().join("out_trim_slow.mp4");
    let report_slow = develop_video_clip(&mp4_develop_args(
        src_mp4.clone(),
        out_trim_slow.clone(),
        None,
        Some(recipe_path),
    ))
    .expect("develop trimmed 0.5x clip with audio");
    assert!((19..=21).contains(&report_slow.frames_processed));
    let (dur_slow, has_audio_slow, codec_slow, ch_slow) = probe_mp4_media(&out_trim_slow);
    assert!((dur_slow - 2.0).abs() <= 0.25, "got {dur_slow:.3}s");
    assert!(
        has_audio_slow,
        "expected stereo AAC audio preserved at 0.5x"
    );
    assert_eq!(codec_slow.as_deref(), Some("aac"));
    assert_eq!(ch_slow, Some(2));

    let out_quarter = dir.path().join("out_quarter_speed.mp4");
    develop_video_clip(&VideoDevelopArgs {
        trim_start_ms: Some(0),
        trim_end_ms: Some(500),
        speed: Some(0.25),
        ..mp4_develop_args(src_mp4.clone(), out_quarter.clone(), Some("standard"), None)
    })
    .expect("develop 0.25x chained atempo clip");
    let (dur_q, has_audio_q, _, _) = probe_mp4_media(&out_quarter);
    assert!((dur_q - 2.0).abs() <= 0.30, "got {dur_q:.3}s");
    assert!(has_audio_q, "expected audio preserved at 0.25x");
}

#[test]
fn cli_video_develop_high_speed_and_frame_cap_preserve_retimed_audio() {
    let dir = TempDir::new().expect("tempdir");
    let src_mp4 = dir.path().join("src_audio_2s.mp4");
    if !generate_test_mp4_with_stereo_audio(&src_mp4) {
        return;
    }

    let out_quad = dir.path().join("out_4x_speed.mp4");
    let report_quad = develop_video_clip(&VideoDevelopArgs {
        speed: Some(4.0),
        ..mp4_develop_args(src_mp4.clone(), out_quad.clone(), Some("standard"), None)
    })
    .expect("develop 4.0x tonband retimed clip");
    assert_eq!(
        report_quad.frames_processed, 40,
        "4.0x tonband audio must not truncate video frames early"
    );
    let (dur_4x, has_audio_4x, _, _) = probe_mp4_media(&out_quad);
    assert!(
        (dur_4x - 0.5).abs() <= 0.15,
        "expected tight ~0.500s 4.0x duration without trailing silence pad, got {dur_4x:.3}s"
    );
    assert!(has_audio_4x, "expected audio preserved at 4.0x");

    let out_capped = dir.path().join("out_frames_capped_2x.mp4");
    let report_capped = develop_video_clip(&VideoDevelopArgs {
        frames: Some(10),
        speed: Some(2.0),
        ..mp4_develop_args(src_mp4.clone(), out_capped.clone(), Some("standard"), None)
    })
    .expect("develop --frames 10 --speed 2.0 tonband retimed clip");
    assert_eq!(report_capped.frames_processed, 10);
    let (dur_capped, has_audio_capped, _, _) = probe_mp4_media(&out_capped);
    assert!(
        (dur_capped - 0.25).abs() <= 0.15,
        "expected --frames 10 at 20fps / 2.0x to cap retimed audio near 0.250s, got {dur_capped:.3}s"
    );
    assert!(
        has_audio_capped,
        "expected audio preserved with --frames cap"
    );

    assert!(
        develop_video_clip(&VideoDevelopArgs {
            speed: Some(0.1),
            ..mp4_develop_args(
                src_mp4.clone(),
                dir.path().join("bad_speed.mp4"),
                Some("standard"),
                None,
            )
        })
        .is_err()
    );
    assert!(
        develop_video_clip(&VideoDevelopArgs {
            trim_start_ms: Some(5_000),
            ..mp4_develop_args(
                src_mp4,
                dir.path().join("past_eof.mp4"),
                Some("standard"),
                None,
            )
        })
        .is_err()
    );
}
