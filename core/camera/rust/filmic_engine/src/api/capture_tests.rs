use tiff::tags::Tag;

use super::*;
use crate::{
    api::{develop_dng_bytes, inspect_raw_dng_bytes, sanitize_or_estimate_wb_coeffs},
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
        encode(&source, JpegQuality::new(QUALITY).expect("q")).expect("jpeg"),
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
        resolve_capture_orientation(portrait, CaptureOrientation::Deg90),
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
    assert!(!dev_res.jpeg_bytes.is_empty());

    // Fallback: an invalid buffer that rawloader fails on returns an error cleanly without crashing
    let err = inspect_raw_dng_bytes(b"garbage not raw".to_vec()).expect_err("should error");
    assert!(err.contains("TIFF"));

    // Fallback on valid TIFF image: rawloader fails to find Bayer CFA, fallback TIFF decoder succeeds
    let mut tiff_buf = std::io::Cursor::new(Vec::new());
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
    assert!(!dev_tiff.jpeg_bytes.is_empty());
}
