use tiff::tags::Tag;

use super::*;
use crate::{
    api::{develop_dng_bytes, inspect_raw_dng_bytes, raw_metadata::sanitize_or_estimate_wb_coeffs},
    capture::{
        finishing::{AspectFrame, FramingSpec, OutputResolution},
        lens::PhysicalCamera,
        orientation::GravitySource,
        transform::PixelRect,
    },
    constants::{DEFAULT_DAYLIGHT_WB_COEFFS, RGB_CHANNELS},
    pipeline::{
        cfa::BayerCfa,
        dng::{DEFAULT_CROP_ORIGIN_TAG, DEFAULT_CROP_SIZE_TAG, test_support::ifd0_uints},
        negative::decode_raw_image,
    },
};

/// Stored size of the synthetic negatives.
const SENSOR: PixelSize = PixelSize {
    width: 64,
    height: 48,
};
/// A different sensor size for mismatch tests.
const OTHER_SENSOR: PixelSize = PixelSize {
    width: 48,
    height: 48,
};
/// Output JPEG quality of the tests.
const QUALITY: u8 = 90;
/// Invalid JPEG quality.
const INVALID_QUALITY: u8 = 0;
/// 1.5× lens crop.
const CROP_1_5X: f32 = 1.5;
/// Sample step of the synthetic gradient.
const SAMPLE_STEP: u16 = 331;
/// Main camera focal (35 mm equivalent about 24 mm).
const MAIN_FOCAL_MM: f32 = 6.9;
/// Main camera sensor width.
const MAIN_SENSOR_WIDTH_MM: f32 = 9.8;
/// Main camera sensor height.
const MAIN_SENSOR_HEIGHT_MM: f32 = 7.4;
/// Target focal for the routing wrapper test.
const TARGET_50MM: f32 = 50.0;
/// Camera id of the main module.
const MAIN_CAMERA_ID: &str = "0";
/// No digital crop.
const NO_CROP: f32 = 1.0;
/// Back camera sensor mount.
const BACK_SENSOR_DEG: u32 = 90;

fn finishing() -> CaptureFinishing {
    CaptureFinishing {
        framing: FramingSpec {
            crop_factor: CROP_1_5X,
            aspect: AspectFrame::Ratio3x2,
        },
        orientation: TiffOrientation::RightTop,
        output: OutputResolution::Native,
        gps: None,
        preview_exposure_match: None,
    }
}

fn write_dng(dir: &Path, name: &str, cfa: BayerCfa, size: PixelSize) -> String {
    let le: Vec<u8> = (0u16..)
        .take(usize::try_from(size.pixel_count()).expect("fits"))
        .flat_map(|index| index.wrapping_mul(SAMPLE_STEP).to_le_bytes())
        .collect();
    let path = dir.join(name);
    let file = File::create(&path).expect("create DNG");
    let options = DngExportOptions {
        cfa,
        ..DngExportOptions::default()
    };
    export_dng_with_options(BufWriter::new(file), &le, size, &options).expect("write DNG");
    path.to_str().expect("utf8 path").to_owned()
}

fn jpeg_size(bytes: &[u8]) -> PixelSize {
    let decoded = image::load_from_memory_with_format(bytes, ImageFormat::Jpeg).expect("JPEG");
    PixelSize {
        width: decoded.width(),
        height: decoded.height(),
    }
}

fn output_path(dir: &Path, name: &str) -> String {
    dir.join(name).to_str().expect("utf8 path").to_owned()
}

#[test]
fn dng_capture_develops_to_a_cropped_rotated_jpeg_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_dng(dir.path(), "frame.dng", BayerCfa::Bggr, SENSOR);
    let output = output_path(dir.path(), "frame.jpg");
    let result = develop_capture_file(
        input,
        output.clone(),
        FilmRecipe::default(),
        None,
        finishing(),
        QUALITY,
    )
    .expect("develop capture");
    assert_eq!(result.tier, CaptureTier::Raw);
    assert_eq!(result.output_jpeg_path, output);
    assert_eq!(result.output_dng_path, None);
    let expected = plan_finishing(SENSOR, finishing()).expect("plan");
    assert_eq!(result.plan, expected);
    // Portrait (rotated) 2:3 frame.
    assert!(expected.output_size.height > expected.output_size.width);
    assert_eq!(
        jpeg_size(&std::fs::read(&output).expect("read JPEG")),
        expected.output_size
    );
    assert_eq!(jpeg_size(&result.preview_jpeg_bytes), expected.preview_size);
    assert_eq!(
        jpeg_size(&result.ungraded_preview_jpeg_bytes),
        expected.preview_size
    );
    assert_eq!(
        (result.manifest.width, result.manifest.height),
        (expected.output_size.width, expected.output_size.height)
    );
    let metadata = result.manifest.raw_metadata.expect("raw metadata");
    assert_eq!(metadata.cfa_pattern, "BGGR");
}

#[test]
fn hardware_jpeg_capture_is_reported_as_its_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = RgbBuffer {
        width: SENSOR.width,
        height: SENSOR.height,
        pixels: vec![
            u8::MAX / 2;
            usize::try_from(SENSOR.pixel_count()).expect("fits") * RGB_CHANNELS
        ],
    };
    let input = output_path(dir.path(), "hardware.jpg");
    std::fs::write(
        &input,
        crate::pipeline::encode_jpeg(&source, QUALITY).expect("jpeg"),
    )
    .expect("write input");
    let output = output_path(dir.path(), "developed.jpg");
    let result = develop_capture_file(
        input,
        output,
        FilmRecipe::default(),
        None,
        finishing(),
        QUALITY,
    )
    .expect("develop hardware JPEG");
    assert_eq!(result.tier, CaptureTier::HardwareJpeg);
    assert_eq!(result.manifest.raw_metadata, None);
    assert_eq!(
        result.plan,
        plan_finishing(SENSOR, finishing()).expect("plan")
    );
}

#[test]
fn capture_errors_are_typed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_dng(dir.path(), "frame.dng", BayerCfa::Rggb, SENSOR);
    let output = output_path(dir.path(), "frame.jpg");
    let err = develop_capture_file(
        input.clone(),
        output.clone(),
        FilmRecipe::default(),
        None,
        finishing(),
        INVALID_QUALITY,
    )
    .expect_err("quality 0");
    assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
    let missing = output_path(dir.path(), "missing.dng");
    let err = develop_capture_file(
        missing,
        output,
        FilmRecipe::default(),
        None,
        finishing(),
        QUALITY,
    )
    .expect_err("missing file");
    assert_eq!(err.kind, CaptureErrorKind::Io);
    let unwritable = output_path(&dir.path().join("no_such_dir"), "frame.jpg");
    let err = develop_capture_file(
        input,
        unwritable,
        FilmRecipe::default(),
        None,
        finishing(),
        QUALITY,
    )
    .expect_err("missing output directory");
    assert_eq!(err.kind, CaptureErrorKind::Io);
}

#[test]
fn burst_files_merge_into_a_framed_dng_and_jpeg() {
    let dir = tempfile::tempdir().expect("tempdir");
    let inputs: Vec<String> = ["a.dng", "b.dng", "c.dng"]
        .into_iter()
        .map(|name| write_dng(dir.path(), name, BayerCfa::Grbg, SENSOR))
        .collect();
    let jpeg = output_path(dir.path(), "burst.jpg");
    let dng = output_path(dir.path(), "burst.dng");
    let result = merge_and_develop_burst_dng_files(
        inputs,
        jpeg.clone(),
        Some(dng.clone()),
        FilmRecipe::default(),
        None,
        finishing(),
        QUALITY,
    )
    .expect("burst develop");
    let plan = plan_finishing(SENSOR, finishing()).expect("plan");
    assert_eq!(result.output_dng_path.as_deref(), Some(dng.as_str()));
    assert_eq!(
        jpeg_size(&std::fs::read(&jpeg).expect("read JPEG")),
        plan.output_size
    );

    let dng_bytes = std::fs::read(&dng).expect("read DNG");
    let tag = |tag: Tag| ifd0_uints(&dng_bytes, tag.to_u16());
    assert_eq!(
        tag(Tag::Orientation),
        Some(vec![u32::from(TiffOrientation::RightTop.tag_value())])
    );
    let PixelRect {
        x,
        y,
        width,
        height,
    } = plan.sensor_crop;
    assert_eq!(tag(Tag::Unknown(DEFAULT_CROP_ORIGIN_TAG)), Some(vec![x, y]));
    assert_eq!(
        tag(Tag::Unknown(DEFAULT_CROP_SIZE_TAG)),
        Some(vec![width, height])
    );
    let merged = decode_raw_image(&dng_bytes).expect("merged DNG decodes");
    assert_eq!(merged.cfa.name, "GRBG");
    assert_eq!(
        (merged.width, merged.height),
        (
            usize::try_from(SENSOR.width).expect("fits"),
            usize::try_from(SENSOR.height).expect("fits")
        )
    );
}

#[test]
fn burst_files_reject_mismatched_frames() {
    let dir = tempfile::tempdir().expect("tempdir");
    let base = write_dng(dir.path(), "base.dng", BayerCfa::Rggb, SENSOR);
    let other_size = write_dng(dir.path(), "size.dng", BayerCfa::Rggb, OTHER_SENSOR);
    let other_cfa = write_dng(dir.path(), "cfa.dng", BayerCfa::Bggr, SENSOR);
    let jpeg = output_path(dir.path(), "burst.jpg");
    let cases = [
        (
            vec![base.clone(), other_size],
            CaptureErrorKind::DimensionMismatch,
        ),
        (vec![base, other_cfa], CaptureErrorKind::CfaMismatch),
        (Vec::new(), CaptureErrorKind::InvalidInput),
    ];
    for (paths, kind) in cases {
        let err = merge_and_develop_burst_dng_files(
            paths,
            jpeg.clone(),
            None,
            FilmRecipe::default(),
            None,
            finishing(),
            QUALITY,
        )
        .expect_err("mismatched burst");
        assert_eq!(err.kind, kind);
    }
}

#[test]
fn sync_wrappers_delegate_to_the_capture_domain() {
    let portrait = GravityVector {
        x: 0.0,
        y: -1.0,
        z: 0.0,
        source: GravitySource::Gravity,
    };
    assert_eq!(
        crate::capture::orientation::resolve_capture_orientation(
            portrait,
            CaptureOrientation::Deg90
        ),
        CaptureOrientation::Deg0
    );
    assert_eq!(
        evaluate_horizon_level(portrait, HorizonLevelState::default()).orientation,
        CaptureOrientation::Deg0
    );
    assert_eq!(
        dng_tiff_orientation(BACK_SENSOR_DEG, LensFacing::Back, CaptureOrientation::Deg0),
        Ok(TiffOrientation::RightTop)
    );
    let main = PhysicalCamera {
        camera_id: MAIN_CAMERA_ID.to_owned(),
        focal_length_mm: MAIN_FOCAL_MM,
        sensor_width_mm: MAIN_SENSOR_WIDTH_MM,
        sensor_height_mm: MAIN_SENSOR_HEIGHT_MM,
        pixel_width: SENSOR.width,
        pixel_height: SENSOR.height,
    };
    let route = route_lens(TARGET_50MM, vec![main])
        .expect("valid")
        .expect("reachable");
    assert!(route.crop_factor > NO_CROP);
    assert_eq!(
        plan_capture_framing(SENSOR.width, SENSOR.height, finishing()),
        plan_finishing(SENSOR, finishing())
    );
}

#[test]
fn wb_coeffs_normalization_and_daylight_fallback() {
    const TEST_WB_R: f32 = 2.10;
    const TEST_WB_G: f32 = 1.05;
    const TEST_WB_B: f32 = 1.50;
    const WB_TEST_TOLERANCE: f32 = 1e-4;
    const EXPECTED_NORMALIZED_R: f32 = 2.00;

    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_dng(dir.path(), "frame.dng", BayerCfa::Bggr, SENSOR);
    let dng_data = std::fs::read(&input).expect("read");
    let mut raw = decode_raw_image(&dng_data).expect("decode");

    // Case 1: Valid calibrated WB multipliers -> normalized to G = 1.0.
    raw.wb_coeffs = [TEST_WB_R, TEST_WB_G, TEST_WB_B, TEST_WB_G];
    let coeffs = sanitize_or_estimate_wb_coeffs(&raw);
    assert!(
        (coeffs[1] - 1.00).abs() <= WB_TEST_TOLERANCE,
        "Green channel must be normalized to 1.0"
    );
    assert!((coeffs[0] - EXPECTED_NORMALIZED_R).abs() <= WB_TEST_TOLERANCE);
    assert!((coeffs[2] - (TEST_WB_B / TEST_WB_G)).abs() <= WB_TEST_TOLERANCE);
    assert!((coeffs[3] - 1.00).abs() <= WB_TEST_TOLERANCE);

    // Case 2: All 1.0s (uncalibrated) -> strictly enforces daylight fallback.
    raw.wb_coeffs = [1.0, 1.0, 1.0, 1.0];
    let coeffs = sanitize_or_estimate_wb_coeffs(&raw);
    assert_eq!(coeffs, DEFAULT_DAYLIGHT_WB_COEFFS.to_vec());

    // Case 3: Non-finite / non-positive -> strictly enforces daylight fallback.
    raw.wb_coeffs = [f32::NAN, 0.0, 0.0, 0.0];
    let coeffs = sanitize_or_estimate_wb_coeffs(&raw);
    assert_eq!(coeffs, DEFAULT_DAYLIGHT_WB_COEFFS.to_vec());
}

#[test]
fn inspect_and_develop_dng_handles_raw_and_tiff_fallback() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_dng(dir.path(), "frame.dng", BayerCfa::Rggb, SENSOR);
    let dng_data = std::fs::read(&input).expect("read");

    let info = inspect_raw_dng_bytes(dng_data.clone()).expect("inspect DNG");
    assert_eq!(info.width, SENSOR.width);
    assert_eq!(info.height, SENSOR.height);
    assert_eq!(info.cfa_pattern, "RGGB");

    let dev_res =
        develop_dng_bytes(dng_data, FilmRecipe::default(), None, QUALITY).expect("develop DNG");
    assert_ne!(dev_res.jpeg_bytes.len(), 0);

    // Fallback: an invalid buffer that rawloader fails on returns an error cleanly without crashing
    let err = inspect_raw_dng_bytes(b"garbage not raw".to_vec()).expect_err("should error");
    assert!(err.contains("TIFF"));

    // Fallback on valid TIFF image: rawloader fails to find Bayer CFA, fallback TIFF decoder succeeds
    let mut tiff_buf = Cursor::new(Vec::new());
    let dynamic_img = image::DynamicImage::ImageRgb8(image::RgbImage::new(16, 12));
    dynamic_img
        .write_to(&mut tiff_buf, ImageFormat::Tiff)
        .expect("encode TIFF");
    let tiff_bytes = tiff_buf.into_inner();
    let tiff_info = inspect_raw_dng_bytes(tiff_bytes.clone()).expect("inspect TIFF fallback");
    assert_eq!(tiff_info.width, 16);
    assert_eq!(tiff_info.height, 12);
    assert_eq!(tiff_info.cfa_pattern, "Linear / RGB");

    let dev_tiff = develop_dng_bytes(tiff_bytes, FilmRecipe::default(), None, QUALITY)
        .expect("develop TIFF fallback");
    assert_eq!(dev_tiff.width, 16);
    assert_eq!(dev_tiff.height, 12);
    assert_ne!(dev_tiff.jpeg_bytes.len(), 0);
}

#[test]
fn offline_redevelop_capture_file_honors_embedded_dng_orientation() {
    let dir = tempfile::tempdir().expect("tempdir");
    let le: Vec<u8> = (0u16..)
        .take(usize::try_from(SENSOR.pixel_count()).expect("fits"))
        .flat_map(|index| index.wrapping_mul(SAMPLE_STEP).to_le_bytes())
        .collect();
    let dng_path = dir.path().join("oriented_negative.dng");
    let file = File::create(&dng_path).expect("create DNG");
    let options = DngExportOptions {
        cfa: BayerCfa::Rggb,
        orientation: TiffOrientation::RightTop,
        ..DngExportOptions::default()
    };
    export_dng_with_options(BufWriter::new(file), &le, SENSOR, &options).expect("write DNG");
    let input = dng_path.to_str().expect("utf8 path").to_owned();
    let output = output_path(dir.path(), "redeveloped_offline.jpg");

    // Offline re-develop passes TopLeft so the DNG's embedded Orientation tag is authoritative.
    let offline_finishing = CaptureFinishing {
        orientation: TiffOrientation::TopLeft,
        ..finishing()
    };
    let result = develop_capture_file(
        input,
        output.clone(),
        FilmRecipe::default(),
        None,
        offline_finishing,
        QUALITY,
    )
    .expect("offline redevelop capture");

    let expected = plan_finishing(SENSOR, finishing()).expect("plan with RightTop");
    assert_eq!(result.plan.orientation, TiffOrientation::RightTop);
    assert_eq!(result.plan, expected);
    assert!(result.plan.output_size.height > result.plan.output_size.width);
    assert_eq!(
        jpeg_size(&std::fs::read(&output).expect("read JPEG")),
        expected.output_size
    );
}

/// Staged capture instant (`2023-11-14T22:13:20.500Z`).
const STAGED_CAPTURE_UNIX_MS: i64 = 1_700_000_000_500;
/// Central European Time (`UTC+01:00`).
const CET_OFFSET_MINUTES: i16 = 60;
/// Override capture instant (`2024-01-01T00:00:00Z`).
const OVERRIDE_CAPTURE_UNIX_MS: i64 = 1_704_067_200_000;
/// Australian Eastern Daylight Time (`UTC+11:00`).
const AEDT_OFFSET_MINUTES: i16 = 660;

fn write_staged_sensor_dng(dir: &Path, name: &str) -> String {
    const ARCHIVE_TEST_SENSOR: PixelSize = PixelSize {
        width: 96,
        height: 64,
    };
    let le: Vec<u8> = (0u16..)
        .take(usize::try_from(ARCHIVE_TEST_SENSOR.pixel_count()).expect("fits"))
        .flat_map(|index| index.wrapping_mul(SAMPLE_STEP).to_le_bytes())
        .collect();
    let metadata = crate::pipeline::dng::SensorDngMetadata {
        capture_time: Some(CaptureTimestamp::new(
            STAGED_CAPTURE_UNIX_MS,
            CET_OFFSET_MINUTES,
        )),
        compression: crate::pipeline::dng::DngCompressionMode::FastCaptureStaging,
        ..crate::pipeline::dng::SensorDngMetadata::default()
    };
    let path = dir.join(name);
    let file = File::create(&path).expect("create DNG");
    crate::pipeline::dng::write_mosaic_dng(
        BufWriter::new(file),
        &le,
        ARCHIVE_TEST_SENSOR,
        &metadata,
    )
    .expect("write staged DNG");
    path.to_str().expect("utf8 path").to_owned()
}

#[test]
fn webp_delivery_preserves_staged_timestamp_and_archives_the_negative() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_staged_sensor_dng(dir.path(), "staged.dng");
    let staged_len = std::fs::metadata(&input).expect("staged").len();
    let output = output_path(dir.path(), "developed.webp");
    let delivered = develop_capture_file_with_delivery(
        input.clone(),
        output.clone(),
        FilmRecipe::default(),
        Some(FilmStockId::Standard),
        finishing(),
        CaptureDeliveryOptions {
            format: PhotoDeliveryFormat::Webp,
            quality: PhotoQualityPreset::Balanced.quality(),
            capture_timestamp: None,
        },
    )
    .expect("develop WebP");
    let staged_time = CaptureTimestamp::new(STAGED_CAPTURE_UNIX_MS, CET_OFFSET_MINUTES);
    assert_eq!(delivered.delivery_format, PhotoDeliveryFormat::Webp);
    assert_eq!(delivered.capture_timestamp, Some(staged_time));

    let photo = std::fs::read(&output).expect("read WebP");
    assert!(crate::capture::exif_xmp::webp::is_webp(&photo));
    assert_eq!(
        read_capture_timestamp_from_photo_bytes(&photo),
        Some(staged_time)
    );
    let negative = std::fs::read(&input).expect("read archived DNG");
    assert_eq!(
        read_capture_timestamp_from_photo_bytes(&negative),
        Some(staged_time)
    );
    assert_eq!(
        format_fmc_capture_stem(staged_time, 0),
        "FMC_20231114_231320",
        "file stem, JPEG/WebP EXIF, and DNG EXIF share one capture instant"
    );
    assert_eq!(staged_time.exif_datetime(), "2023:11:14 23:13:20");
    assert_eq!(staged_time.exif_offset(), "+01:00");

    let archival = delivered.source_dng_archival.expect("source DNG archived");
    assert_eq!(archival.outcome, ArchivalDngOutcome::Compressed);
    assert_eq!(archival.original_bytes, staged_len);
    assert!(archival.archived_bytes < staged_len);
    assert_eq!(
        u64::try_from(negative.len()).expect("fits"),
        archival.archived_bytes
    );
    assert_eq!(
        extract_recipe_from_photo_bytes(&negative).expect("DNG recipe XMP"),
        sanitize_recipe(FilmRecipe::default())
    );
    assert!(
        delivered
            .developed
            .ungraded_preview_jpeg_bytes
            .starts_with(&crate::constants::JPEG_SOI_MARKER)
    );
    assert_eq!(
        photo_delivery_file_extension(PhotoDeliveryFormat::Webp),
        "webp"
    );
    assert_eq!(
        photo_delivery_mime_type(PhotoDeliveryFormat::Webp),
        "image/webp"
    );
}

#[test]
fn explicit_capture_timestamp_overrides_and_redevelop_keeps_archived_negative() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_staged_sensor_dng(dir.path(), "staged.dng");
    let override_time = CaptureTimestamp::new(OVERRIDE_CAPTURE_UNIX_MS, AEDT_OFFSET_MINUTES);
    let first = develop_capture_file_with_delivery(
        input.clone(),
        output_path(dir.path(), "first.jpg"),
        FilmRecipe::default(),
        None,
        finishing(),
        CaptureDeliveryOptions {
            capture_timestamp: Some(override_time),
            ..CaptureDeliveryOptions::jpeg(QUALITY)
        },
    )
    .expect("develop JPEG");
    assert_eq!(first.capture_timestamp, Some(override_time));
    let jpeg = std::fs::read(&first.developed.output_jpeg_path).expect("JPEG");
    assert_eq!(
        read_capture_timestamp_from_photo_bytes(&jpeg),
        Some(override_time)
    );
    let negative = std::fs::read(&input).expect("negative");
    assert_eq!(
        read_capture_timestamp_from_photo_bytes(&negative),
        Some(override_time),
        "the explicit timestamp is stamped into the archived DNG with zero drift"
    );

    let archived_len = std::fs::metadata(&input).expect("archived").len();
    let second = develop_capture_file_with_delivery(
        input.clone(),
        output_path(dir.path(), "second.jpg"),
        FilmRecipe::default(),
        None,
        finishing(),
        CaptureDeliveryOptions::jpeg(QUALITY),
    )
    .expect("re-develop archived DNG");
    assert_eq!(
        second.source_dng_archival.map(|report| report.outcome),
        Some(ArchivalDngOutcome::AlreadyCompressed)
    );
    assert_eq!(
        std::fs::metadata(&input).expect("negative").len(),
        archived_len
    );
    assert_eq!(
        compress_dng_archival_lossless(input)
            .expect("idempotent")
            .outcome,
        ArchivalDngOutcome::AlreadyCompressed
    );
}

#[test]
fn develop_capture_file_infers_webp_from_path_and_copies_dng_acquisition_exif() {
    const CAM_EXPOSURE_NS: u64 = 4_000_000; // 1/250 s
    const CAM_ISO: u16 = 640;
    const CAM_F_NUMBER: f32 = 1.7;
    const CAM_FOCAL_MM: f32 = 6.9;
    const CAM_SENSOR_DIAG_MM: f32 = 12.3;

    let dir = tempfile::tempdir().expect("tempdir");
    let le: Vec<u8> = (0u16..)
        .take(usize::try_from(SENSOR.pixel_count()).expect("fits"))
        .flat_map(|index| index.wrapping_mul(SAMPLE_STEP).to_le_bytes())
        .collect();
    let acq = crate::pipeline::dng::CaptureAcquisition::from_camera_values(
        i32::from(CET_OFFSET_MINUTES),
        i64::try_from(CAM_EXPOSURE_NS).expect("fits"),
        i32::from(CAM_ISO),
        CAM_F_NUMBER,
        CAM_FOCAL_MM,
        CAM_SENSOR_DIAG_MM,
    );
    let metadata = crate::pipeline::dng::SensorDngMetadata {
        make: "Google",
        model: "Pixel 9 Pro",
        unique_camera_model: "Google Pixel 9 Pro",
        capture_time: Some(CaptureTimestamp::new(
            STAGED_CAPTURE_UNIX_MS,
            CET_OFFSET_MINUTES,
        )),
        acquisition: acq,
        compression: crate::pipeline::dng::DngCompressionMode::FastCaptureStaging,
        ..crate::pipeline::dng::SensorDngMetadata::default()
    };
    let dng_path = dir.path().join("cam_shot.dng");
    crate::pipeline::dng::write_mosaic_dng(
        BufWriter::new(File::create(&dng_path).expect("create DNG")),
        &le,
        SENSOR,
        &metadata,
    )
    .expect("write camera DNG");

    let webp_out = output_path(dir.path(), "developed_auto.webp");
    let developed = develop_capture_file(
        dng_path.to_str().expect("utf8").to_owned(),
        webp_out.clone(),
        FilmRecipe::default(),
        Some(FilmStockId::Standard),
        finishing(),
        QUALITY,
    )
    .expect("develop_capture_file to .webp");

    let webp_bytes = std::fs::read(&developed.output_jpeg_path).expect("read WebP");
    assert!(
        crate::capture::exif_xmp::webp::is_webp(&webp_bytes),
        "develop_capture_file must auto-select WebP when output path ends with .webp"
    );
    let source_exif =
        crate::capture::exif_xmp::extract_source_photo_exif(&webp_bytes, &FilmRecipe::default());
    assert_eq!(source_exif.make, "Google");
    assert_eq!(source_exif.model, "Pixel 9 Pro");
    assert_eq!(source_exif.iso_speed, CAM_ISO);
    assert_eq!(source_exif.exposure_time_num, 1);
    assert_eq!(source_exif.exposure_time_den, 250);
    assert_eq!(source_exif.f_number, Some((170, 100)));
    assert_eq!(source_exif.lens_model, "Pixel 9 Pro 6.9mm f/1.70");
}

fn assert_container_has_f168_and_apex(container_bytes: &[u8], fast_f_number: f32, label: &str) {
    let parsed = exif::Reader::new()
        .read_from_container(&mut Cursor::new(container_bytes))
        .unwrap_or_else(|_| {
            exif::Reader::new()
                .read_raw(container_bytes.to_vec())
                .unwrap_or_else(|e| panic!("{label}: EXIF parse failed: {e}"))
        });
    let rat = |tag: exif::Tag| -> f64 {
        match &parsed
            .get_field(tag, exif::In::PRIMARY)
            .unwrap_or_else(|| panic!("{label}: missing {tag}"))
            .value
        {
            exif::Value::Rational(v) => v[0].to_f64(),
            other => panic!("{label}: {tag} not RATIONAL: {other:?}"),
        }
    };
    let expected_apex = 2.0 * f64::from(fast_f_number).log2();
    assert!(
        (rat(exif::Tag::FNumber) - f64::from(fast_f_number)).abs() < 1e-2,
        "{label}: FNumber wiped or wrong"
    );
    assert!(
        (rat(exif::Tag::ApertureValue) - expected_apex).abs() < 5e-3,
        "{label}: ApertureValue (0x9202) missing or wrong"
    );
    assert!(
        (rat(exif::Tag::MaxApertureValue) - expected_apex).abs() < 5e-3,
        "{label}: MaxApertureValue (0x9205) missing or wrong"
    );
}

fn build_f168_sensor_dng_fixture(fast_f_number: f32, focal_mm: f32, diag_mm: f32) -> Vec<u8> {
    let le: Vec<u8> = (0u16..)
        .take(usize::try_from(SENSOR.pixel_count()).expect("fits"))
        .flat_map(|idx| idx.wrapping_mul(SAMPLE_STEP).to_le_bytes())
        .collect();
    let acq = crate::pipeline::dng::CaptureAcquisition::from_camera_values(
        60,
        8_000_000,
        200,
        fast_f_number,
        focal_mm,
        diag_mm,
    );
    let sensor_meta = crate::pipeline::dng::SensorDngMetadata {
        make: "Google",
        model: "Pixel 9 Pro",
        unique_camera_model: "Google Pixel 9 Pro",
        acquisition: acq,
        ..crate::pipeline::dng::SensorDngMetadata::default()
    };
    let mut dng_frame_bytes = Vec::new();
    crate::pipeline::dng::write_mosaic_dng(&mut dng_frame_bytes, &le, SENSOR, &sensor_meta)
        .expect("write sensor DNG");
    dng_frame_bytes
}

#[test]
fn hardware_jpeg_and_file_burst_preserve_f_number_and_apex_aperture() {
    use crate::capture::exif_xmp::{PhotoExifMetadata, embed_jpeg_exif_and_recipe_xmp};

    const FAST_F_NUMBER: f32 = 1.68;
    const EXPECTED_F_RAT: (u32, u32) = (168, 100);
    const FOCAL_MM: f32 = 6.9;
    const DIAG_MM: f32 = 12.22;

    let dir = tempfile::tempdir().expect("tempdir");

    let hw_rgb = RgbBuffer {
        width: SENSOR.width,
        height: SENSOR.height,
        pixels: vec![128_u8; usize::try_from(SENSOR.pixel_count()).expect("fits") * RGB_CHANNELS],
    };
    let bare_jpeg = crate::pipeline::encode_jpeg(&hw_rgb, QUALITY).expect("encode jpeg");
    let hw_exif = PhotoExifMetadata {
        make: "Apple".to_string(),
        model: "iPhone 16 Pro".to_string(),
        f_number: Some(EXPECTED_F_RAT),
        focal_length_mm: FOCAL_MM,
        focal_length_35mm_equiv: 24,
        lens_model: "Main Camera 24mm f/1.68".to_string(),
        ..PhotoExifMetadata::default()
    };
    let tagged_hw_jpeg =
        embed_jpeg_exif_and_recipe_xmp(&bare_jpeg, &hw_exif, &FilmRecipe::default(), None)
            .expect("tag hw jpeg");
    let hw_in_path = output_path(dir.path(), "hw_in.jpg");
    let hw_out_path = output_path(dir.path(), "hw_out.jpg");
    std::fs::write(&hw_in_path, &tagged_hw_jpeg).expect("write hw_in");
    let hw_dev = develop_capture_file(
        hw_in_path,
        hw_out_path.clone(),
        FilmRecipe::default(),
        None,
        finishing(),
        QUALITY,
    )
    .expect("develop HardwareJpeg");
    assert_eq!(hw_dev.tier, CaptureTier::HardwareJpeg);
    assert_container_has_f168_and_apex(
        &std::fs::read(&hw_out_path).expect("read hw_out"),
        FAST_F_NUMBER,
        "HardwareJpeg output JPEG",
    );

    let dng_frame_bytes = build_f168_sensor_dng_fixture(FAST_F_NUMBER, FOCAL_MM, DIAG_MM);
    let burst_a = output_path(dir.path(), "burst_a.dng");
    let burst_b = output_path(dir.path(), "burst_b.dng");
    std::fs::write(&burst_a, &dng_frame_bytes).expect("write burst_a");
    std::fs::write(&burst_b, &dng_frame_bytes).expect("write burst_b");
    let burst_jpg = output_path(dir.path(), "burst_merged.jpg");
    let burst_dng = output_path(dir.path(), "burst_merged.dng");
    merge_and_develop_burst_dng_files(
        vec![burst_a, burst_b],
        burst_jpg.clone(),
        Some(burst_dng.clone()),
        FilmRecipe::default(),
        None,
        finishing(),
        QUALITY,
    )
    .expect("merge burst DNG files");
    assert_container_has_f168_and_apex(
        &std::fs::read(&burst_jpg).expect("read burst_jpg"),
        FAST_F_NUMBER,
        "Burst developed JPEG",
    );
    assert_container_has_f168_and_apex(
        &std::fs::read(&burst_dng).expect("read burst_dng"),
        FAST_F_NUMBER,
        "Burst merged DNG",
    );
}

#[test]
fn in_memory_burst_and_composite_preserve_f_number_and_apex_aperture() {
    use crate::api::merge_and_develop_burst_raw;

    const FAST_F_NUMBER: f32 = 1.68;
    const FOCAL_MM: f32 = 6.9;
    const DIAG_MM: f32 = 12.22;

    let dng_frame_bytes = build_f168_sensor_dng_fixture(FAST_F_NUMBER, FOCAL_MM, DIAG_MM);
    let in_mem_burst = merge_and_develop_burst_raw(
        vec![dng_frame_bytes.clone(), dng_frame_bytes.clone()],
        SENSOR.width,
        SENSOR.height,
        FilmRecipe::default(),
        None,
        QUALITY,
    )
    .expect("in-memory burst");
    assert_container_has_f168_and_apex(
        &in_mem_burst.jpeg_bytes,
        FAST_F_NUMBER,
        "merge_and_develop_burst_raw JPEG",
    );
    assert_container_has_f168_and_apex(
        in_mem_burst.dng_bytes.as_deref().expect("burst dng_bytes"),
        FAST_F_NUMBER,
        "merge_and_develop_burst_raw DNG",
    );

    let composite = composite_and_develop_frames(CompositeFramesRequest {
        frames: vec![dng_frame_bytes.clone(), dng_frame_bytes],
        blend_mode: MultiExposureBlendMode::Average,
        auto_ev: false,
        recipe: FilmRecipe::default(),
        stock_id: None,
        format: PhotoDeliveryFormat::Webp,
        quality: QUALITY,
    })
    .expect("composite_and_develop_frames");
    assert_container_has_f168_and_apex(
        &composite.jpeg_bytes,
        FAST_F_NUMBER,
        "composite_and_develop_frames WebP",
    );
    assert_container_has_f168_and_apex(
        composite.dng_bytes.as_deref().expect("composite dng_bytes"),
        FAST_F_NUMBER,
        "composite_and_develop_frames merged DNG",
    );
}

fn jpeg_mean_luma_ire(bytes: &[u8]) -> f32 {
    use crate::scopes::{AwbAlgorithm, compute_frame_scopes};

    let rgb = image::load_from_memory_with_format(bytes, ImageFormat::Jpeg)
        .expect("decode JPEG")
        .to_rgb8();
    compute_frame_scopes(
        rgb.as_raw(),
        rgb.width(),
        rgb.height(),
        AwbAlgorithm::WeightedGrayWorld,
    )
    .expect("scopes")
    .mean_luma_ire
}

fn assert_embedded_exposure_ev(bytes: &[u8], expected_ev: f32, label: &str) {
    const XMP_EV_TOL: f32 = 1.0e-3;
    let extracted = extract_recipe_from_photo_xmp(bytes)
        .unwrap_or_else(|err| panic!("extract XMP recipe from {label}: {err}"));
    assert!(
        (extracted.exposure_compensation - expected_ev).abs() <= XMP_EV_TOL,
        "{label} XMP exposure_compensation={:.4} vs expected {expected_ev:.4}",
        extracted.exposure_compensation
    );
}

#[test]
fn linear_raw_capture_file_applies_and_persists_preview_exposure_match() {
    use crate::{
        api::loupe_roi::tests::build_synthetic_linear_raw_dng,
        capture::finishing::PreviewExposureMatch,
    };

    const LR_WIDTH: u32 = 96;
    const LR_HEIGHT: u32 = 72;
    const OFFSET_BELOW_UNMATCHED_IRE: f32 = 11.0;
    const MAX_DELIVERED_ERR_IRE: f32 = 1.5;
    const MAX_REDEVELOP_DIFF_IRE: f32 = 1.5;
    const EV_DELTA_EPS: f32 = 1.0e-3;

    let dng_bytes = build_synthetic_linear_raw_dng(LR_WIDTH, LR_HEIGHT);
    let dir = tempfile::tempdir().expect("tempdir");
    let raw_unmatched = dir.path().join("proraw_unmatched.dng");
    let raw_matched = dir.path().join("proraw_matched.dng");
    std::fs::write(&raw_unmatched, &dng_bytes).expect("write unmatched DNG");
    std::fs::write(&raw_matched, &dng_bytes).expect("write matched DNG");

    let base_fin = CaptureFinishing {
        framing: FramingSpec {
            crop_factor: NO_CROP,
            aspect: AspectFrame::Native,
        },
        orientation: TiffOrientation::TopLeft,
        output: OutputResolution::Native,
        gps: None,
        preview_exposure_match: None,
    };
    let out_unmatched = output_path(dir.path(), "unmatched.jpg");
    let unmatched = develop_capture_file_with_delivery(
        raw_unmatched.to_str().expect("utf8").to_owned(),
        out_unmatched.clone(),
        FilmRecipe::default(),
        None,
        base_fin,
        CaptureDeliveryOptions::jpeg(QUALITY),
    )
    .expect("unmatched linear raw develop");
    assert!(
        unmatched.developed.exposure_match_ev.abs() <= EV_DELTA_EPS,
        "unmatched LinearRaw must report 0.0 EV, got {}",
        unmatched.developed.exposure_match_ev
    );
    let unmatched_ire = jpeg_mean_luma_ire(&std::fs::read(&out_unmatched).expect("read JPEG"));

    // Target 11 IRE darker than straight LinearRaw develop (mirrors iPhone 48 MP ProRAW offset).
    let target_ire = (unmatched_ire - OFFSET_BELOW_UNMATCHED_IRE).max(12.0);
    let matched_fin = CaptureFinishing {
        preview_exposure_match: Some(PreviewExposureMatch {
            target_mean_luma_ire: target_ire,
            preview_recipe_offset_ev: 0.0,
            target_luma_std_ire: None,
        }),
        ..base_fin
    };
    let out_matched = output_path(dir.path(), "matched.jpg");
    let matched = develop_capture_file_with_delivery(
        raw_matched.to_str().expect("utf8").to_owned(),
        out_matched.clone(),
        FilmRecipe::default(),
        None,
        matched_fin,
        CaptureDeliveryOptions::jpeg(QUALITY),
    )
    .expect("matched linear raw develop");

    let match_ev = matched.developed.exposure_match_ev;
    assert!(
        match_ev < -0.20,
        "LinearRaw preview match must return negative EV (was hardcoded 0.0), got {match_ev:.3}"
    );
    let matched_jpeg_bytes = std::fs::read(&out_matched).expect("read JPEG");
    let matched_dng_bytes = std::fs::read(&raw_matched).expect("read staged matched DNG");
    assert_embedded_exposure_ev(&matched_jpeg_bytes, match_ev, "delivered LinearRaw JPEG");
    assert_embedded_exposure_ev(&matched_dng_bytes, match_ev, "staged LinearRaw DNG");
    let matched_ire = jpeg_mean_luma_ire(&matched_jpeg_bytes);
    assert!(
        (matched_ire - target_ire).abs() <= MAX_DELIVERED_ERR_IRE,
        "delivered JPEG {matched_ire:.2} IRE vs target {target_ire:.2} IRE (unmatched {unmatched_ire:.2}, ev={match_ev:.3})"
    );

    let redevelop_recipe =
        extract_recipe_from_photo_xmp(&matched_dng_bytes).expect("read back staged DNG recipe");
    let redeveloped = develop_dng_bytes(matched_dng_bytes, redevelop_recipe, None, QUALITY)
        .expect("redevelop staged LinearRaw DNG");
    let redev_ire = jpeg_mean_luma_ire(&redeveloped.jpeg_bytes);
    assert!(
        (redev_ire - matched_ire).abs() <= MAX_REDEVELOP_DIFF_IRE,
        "Darkroom re-develop {redev_ire:.2} IRE drifted from delivered {matched_ire:.2} IRE"
    );
}
