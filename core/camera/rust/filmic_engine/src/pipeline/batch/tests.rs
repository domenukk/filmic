use super::*;
use crate::{
    constants::{MID_GRAY_U8, MID_GRAY_U16, RGB_CHANNELS},
    pipeline::{RgbBuffer, dng, encode_jpeg},
};

const TEST_IMAGE_DIM: u32 = 16;
const TEST_QUALITY: u8 = 85;

#[test]
fn test_batch_execution_on_multiple_formats() {
    let tmp = std::env::temp_dir();
    let pid = std::process::id();
    let in_dir = tmp.join(format!("filmic_batch_in_{pid}"));
    let out_dir = tmp.join(format!("filmic_batch_out_{pid}"));

    fs::create_dir_all(&in_dir).expect("Create in_dir");

    // Create 1 valid JPEG
    let rgb_buf = RgbBuffer {
        width: TEST_IMAGE_DIM,
        height: TEST_IMAGE_DIM,
        pixels: vec![MID_GRAY_U8; (TEST_IMAGE_DIM * TEST_IMAGE_DIM) as usize * RGB_CHANNELS],
    };
    let jpg_bytes = encode_jpeg(&rgb_buf, TEST_QUALITY).expect("Encode JPEG");
    let jpg_path = in_dir.join("test_sample_1.jpg");
    fs::write(&jpg_path, &jpg_bytes).expect("Write JPEG");

    // Create 1 valid DNG
    let bayer_u16 = vec![MID_GRAY_U16; (TEST_IMAGE_DIM * TEST_IMAGE_DIM) as usize];
    let bayer_bytes: &[u8] = bytemuck::cast_slice(&bayer_u16);
    let mut dng_cursor = std::io::Cursor::new(Vec::new());
    dng::export_dng(&mut dng_cursor, bayer_bytes, TEST_IMAGE_DIM, TEST_IMAGE_DIM)
        .expect("Export DNG");
    let dng_path = in_dir.join("test_sample_2.dng");
    fs::write(&dng_path, dng_cursor.into_inner()).expect("Write DNG");

    // Create 1 corrupted file
    let corrupt_path = in_dir.join("test_corrupt.raw");
    fs::write(&corrupt_path, b"corrupted random data").expect("Write corrupt");

    let config = BatchConfig {
        input_paths: vec![in_dir.clone()],
        output_dir: out_dir.clone(),
        recipe: FilmRecipe::default(),
        quality: TEST_QUALITY,
        overwrite: true,
        threads: Some(2),
    };

    let progress_cb = |_rep: &BatchItemReport, _curr, _tot| {};
    let summary =
        execute_batch(&config, Some(&progress_cb)).expect("Batch execution should complete");

    assert_eq!(summary.total_discovered, 3);
    assert_eq!(summary.succeeded, 2);
    assert_eq!(summary.failed, 1);
    assert_eq!(summary.skipped, 0);
    assert_eq!(summary.failures().count(), 1);
    let first_fail = summary.failures().next().expect("failure item exists");
    assert_eq!(first_fail.kind, BatchErrorKind::Decode);
    assert!(summary.total_megapixels > 0.0);
    assert!(summary.total_bytes_written > 0);

    let pretty = summary.to_pretty_string();
    assert!(pretty.contains("Total Discovered:   3"));
    assert!(pretty.contains("Succeeded:          2"));
    assert!(pretty.contains("Failed:             1"));

    // Cleanup
    if in_dir.exists() {
        fs::remove_dir_all(&in_dir).expect("Remove in_dir");
    }
    if out_dir.exists() {
        fs::remove_dir_all(&out_dir).expect("Remove out_dir");
    }
}

#[test]
fn batch_applies_dng_tiff_orientation_and_preserves_source_camera_exif_and_gps() {
    use crate::{
        capture::{
            exif_xmp::{
                DEFAULT_DEVELOPED_ORIENTATION, PhotoExifMetadata, embed_jpeg_exif_and_recipe_xmp,
                parse_jpeg_exif_metadata,
            },
            gps::GpsCoordinates,
            transform::{PixelSize, TiffOrientation},
        },
        pipeline::{
            cfa::BayerCfa,
            dng::{DngExportOptions, export_dng_with_options},
        },
        presets::FilmStockId,
    };

    const W: u32 = 32;
    const H: u32 = 24;
    const ISO_1600: u16 = 1600;
    const FOCAL_35MM: u16 = 35;

    let dir = tempfile::tempdir().expect("tempdir");
    let in_dir = dir.path().join("in");
    let out_dir = dir.path().join("out");
    fs::create_dir_all(&in_dir).expect("create in_dir");

    // 1. Source JPEG carrying camera Make, Model, ISO, 35mm focal length, and GPS coordinates.
    let raw_jpg = encode_jpeg(
        &RgbBuffer {
            width: W,
            height: H,
            pixels: vec![MID_GRAY_U8; (W * H) as usize * RGB_CHANNELS],
        },
        TEST_QUALITY,
    )
    .expect("encode base JPEG");
    let coords = GpsCoordinates::new(47.3769, 8.5417, Some(408.0)).expect("valid coords");
    let source_exif = PhotoExifMetadata {
        make: "Rangefinder AG".to_string(),
        model: "M11 Monochrom".to_string(),
        exposure_time_num: 1,
        exposure_time_den: 500,
        iso_speed: ISO_1600,
        focal_length_mm: 9.2,
        focal_length_35mm_equiv: FOCAL_35MM,
        lens_model: "35mm f/1.4".to_string(),
        orientation: DEFAULT_DEVELOPED_ORIENTATION,
        gps: Some(coords),
        ..PhotoExifMetadata::default()
    };
    let tagged_src_jpg = embed_jpeg_exif_and_recipe_xmp(
        &raw_jpg,
        &source_exif,
        &FilmRecipe::default(),
        Some(FilmStockId::Standard),
    )
    .expect("embed source EXIF");
    fs::write(in_dir.join("camera_shot.jpg"), &tagged_src_jpg).expect("write source JPEG");

    // 2. Rotated 32x24 BGGR DNG with Orientation = RightTop (6 -> 24x32 upright portrait).
    let bayer_u16 = vec![MID_GRAY_U16; (W * H) as usize];
    let bayer_bytes: &[u8] = bytemuck::cast_slice(&bayer_u16);
    let mut rot_dng = Vec::new();
    export_dng_with_options(
        std::io::Cursor::new(&mut rot_dng),
        bayer_bytes,
        PixelSize {
            width: W,
            height: H,
        },
        &DngExportOptions {
            cfa: BayerCfa::Bggr,
            orientation: TiffOrientation::RightTop,
            ..DngExportOptions::default()
        },
    )
    .expect("export rotated DNG");
    fs::write(in_dir.join("rotated_raw.dng"), &rot_dng).expect("write rotated DNG");

    let config = BatchConfig {
        input_paths: vec![in_dir],
        output_dir: out_dir.clone(),
        recipe: FilmRecipe::default(),
        quality: TEST_QUALITY,
        overwrite: true,
        threads: Some(2),
    };
    let summary = execute_batch(&config, Option::<&fn(&BatchItemReport, usize, usize)>::None)
        .expect("execute_batch");
    assert_eq!(summary.succeeded, 2);
    assert_eq!(summary.failed, 0);

    // Verify camera EXIF + GPS survived batch processing on camera_shot.jpg.
    let out_cam_bytes = fs::read(out_dir.join("camera_shot.jpg")).expect("read out camera_shot");
    let out_exif = parse_jpeg_exif_metadata(&out_cam_bytes).expect("parse batch EXIF");
    assert_eq!(out_exif.make, "Rangefinder AG");
    assert_eq!(out_exif.model, "M11 Monochrom");
    assert_eq!(out_exif.iso_speed, ISO_1600);
    assert_eq!(out_exif.focal_length_35mm_equiv, FOCAL_35MM);
    assert_eq!(out_exif.orientation, DEFAULT_DEVELOPED_ORIENTATION);
    let out_gps = out_exif.gps.expect("batch output must preserve GPS");
    assert!((out_gps.latitude_deg - coords.latitude_deg).abs() < 1e-4);
    assert!((out_gps.longitude_deg - coords.longitude_deg).abs() < 1e-4);

    // Verify rotated_raw.dng produced an upright 24x32 portrait JPEG.
    let out_rot_img = image::open(out_dir.join("rotated_raw.jpg")).expect("open rotated_raw.jpg");
    assert_eq!((out_rot_img.width(), out_rot_img.height()), (H, W));
}
