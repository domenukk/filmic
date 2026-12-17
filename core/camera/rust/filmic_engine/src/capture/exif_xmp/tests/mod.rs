use std::{fs::File, io::BufWriter};

use super::*;
use crate::{
    api::capture::{
        develop_capture_file, extract_recipe_from_photo_bytes, import_recipe_from_photo_path,
    },
    capture::{
        finishing::{AspectFrame, CaptureFinishing, FramingSpec, OutputResolution},
        gps::GpsCoordinates,
        transform::{PixelSize, TiffOrientation},
    },
    constants::RGB_CHANNELS,
    pipeline::{
        RgbBuffer,
        cfa::BayerCfa,
        dng::{DngExportOptions, export_dng_with_options},
        encode_jpeg,
    },
    presets::FilmStockId,
    recipe::{FilmRecipe, MonoContrastFilter},
};

mod delivery_metadata;
mod dng_and_hardening;

pub(super) const TEST_W: u32 = 32;
pub(super) const TEST_H: u32 = 24;
pub(super) const TEST_QUALITY: u8 = 92;
pub(super) const SAMPLE_STEP: u16 = 257;
const FOCAL_EPSILON: f32 = 1e-3;
pub(super) const SYNTH_TEST_W: u32 = 64;
pub(super) const SYNTH_TEST_H: u32 = 48;
const BYTES_PER_U16_SAMPLE: usize = 2;
pub(super) const UNCOMPRESSED_SYNTH_RAW_BYTES: usize =
    (SYNTH_TEST_W as usize) * (SYNTH_TEST_H as usize) * BYTES_PER_U16_SAMPLE;
pub(super) const SYNTH_TEST_ISO: u32 = 800;
pub(super) const SYNTH_TEST_SHUTTER_S: f32 = 1.0 / 125.0;
pub(super) const SYNTH_TEST_FOCUS_M: f32 = 1.2;

fn populate_exif_test_recipe_details(recipe: &mut FilmRecipe) {
    recipe.curves_toe_r = 0.12;
    recipe.curves_toe_g = 0.08;
    recipe.curves_toe_b = -0.05;
    recipe.curves_shoulder_r = -0.15;
    recipe.curves_shoulder_g = -0.10;
    recipe.curves_shoulder_b = 0.05;
    recipe.hsl_sat_reds = 0.25;
    recipe.hsl_sat_oranges = 0.15;
    recipe.hsl_sat_yellows = -0.10;
    recipe.hsl_sat_greens = -0.20;
    recipe.hsl_sat_cyans = 0.05;
    recipe.hsl_sat_blues = 0.30;
    recipe.hsl_sat_purples = -0.05;
    recipe.hsl_sat_magentas = 0.10;
    recipe.hsl_lum_reds = 0.10;
    recipe.hsl_lum_oranges = 0.05;
    recipe.hsl_lum_yellows = -0.05;
    recipe.hsl_lum_greens = -0.15;
    recipe.hsl_lum_cyans = 0.0;
    recipe.hsl_lum_blues = -0.20;
    recipe.hsl_lum_purples = 0.05;
    recipe.hsl_lum_magentas = 0.0;
    recipe.split_shadow_hue = 215.0;
    recipe.split_shadow_saturation = 0.25;
    recipe.split_highlight_hue = 42.0;
    recipe.split_highlight_saturation = 0.20;
    recipe.split_balance = 0.15;
    recipe.time = 0.0;
    recipe.log_mode = crate::recipe::SensorLogMode::LinearScene;
    recipe.tonemap_mode = crate::recipe::TonemapMode::Aces;
    recipe.black_level = 0.02;
    recipe.is_raw = crate::recipe::RecipeInputDomain::Raw;
    recipe.color_space = crate::color_science::OutputColorSpace::Srgb;
    recipe.dpc_threshold = 0.12;
    recipe.gic_threshold = 0.08;
    recipe.lens_shading_r = 0.05;
    recipe.lens_shading_g = 0.02;
    recipe.lens_shading_b = 0.06;
    recipe.local_tonemap_strength = 0.25;
    recipe.mono_contrast_filter = MonoContrastFilter::Red;
}

pub(super) fn custom_test_recipe() -> FilmRecipe {
    let mut recipe = FilmRecipe {
        smart_awb: false,
        temperature: 6200.0,
        tint: -12.5,
        smart_exposure: false,
        shadow_lift: 0.2,
        highlight_rolloff: 0.35,
        saturation: 0.85,
        contrast: 1.25,
        clarity: 0.4,
        sharpening: 0.6,
        denoise_chroma: 0.25,
        denoise_luma: 0.3,
        face_priority_weight: 0.5,
        vignette_amount: 0.45,
        hdr_intensity: 0.15,
        curves_midpoint: 0.48,
        light_leak_intensity: 0.1,
        halation_amount: 0.35,
        grain_amount: 0.4,
        grain_roughness: 1.1,
        grain_color_correlation: 0.75,
        chromatic_aberration_amount: 0.03,
        lens_distortion_amount: -0.05,
        iso: 800,
        exposure_time_ns: 8_000_000, // 1/125 s
        exposure_compensation: 0.7,
        film_stock: Some(FilmStockId::IronAndSilver),
        color_matrix: vec![
            1.15, -0.10, -0.05, 0.0, //
            -0.05, 1.10, -0.05, 0.0, //
            0.0, -0.08, 1.08, 0.0, //
            0.0, 0.0, 0.0, 1.0,
        ],
        name: "Tri-X Street Red 25".to_string(),
        author: "Filmic Test Suite".to_string(),
        description: "High-contrast street monochrome with Wratten #25 red filter".to_string(),
        ..FilmRecipe::default()
    };
    populate_exif_test_recipe_details(&mut recipe);
    recipe
}

#[test]
fn test_embed_and_extract_jpeg_exif_and_recipe_xmp_roundtrip() {
    let buf = RgbBuffer {
        width: TEST_W,
        height: TEST_H,
        pixels: vec![128u8; (TEST_W * TEST_H) as usize * RGB_CHANNELS],
    };
    let raw_jpeg = encode_jpeg(&buf, TEST_QUALITY).expect("encode_jpeg should succeed");
    let exif = PhotoExifMetadata {
        make: "Rangefinder Camera AG".to_string(),
        model: "Filmic M11".to_string(),
        exposure_time_num: 1,
        exposure_time_den: 125,
        iso_speed: 800,
        focal_length_mm: 7.2,
        focal_length_35mm_equiv: 28,
        lens_model: "Prime 28mm f/1.4 ASPH".to_string(),
        orientation: DEFAULT_DEVELOPED_ORIENTATION,
        gps: None,
        ..PhotoExifMetadata::default()
    };
    let recipe = custom_test_recipe();

    let tagged_jpeg =
        embed_jpeg_exif_and_recipe_xmp(&raw_jpeg, &exif, &recipe, Some(FilmStockId::IronAndSilver))
            .expect("embed_jpeg_exif_and_recipe_xmp should succeed");

    let parsed_exif =
        parse_jpeg_exif_metadata(&tagged_jpeg).expect("parse_jpeg_exif_metadata should succeed");
    assert_eq!(parsed_exif.make, exif.make);
    assert_eq!(parsed_exif.model, exif.model);
    assert_eq!(parsed_exif.orientation, 1);
    assert_eq!(parsed_exif.exposure_time_num, 1);
    assert_eq!(parsed_exif.exposure_time_den, 125);
    assert_eq!(parsed_exif.iso_speed, 800);
    assert!((parsed_exif.focal_length_mm - exif.focal_length_mm).abs() <= FOCAL_EPSILON);
    assert_eq!(parsed_exif.focal_length_35mm_equiv, 28);
    assert_eq!(parsed_exif.lens_model, exif.lens_model);

    let mut cursor = std::io::Cursor::new(&tagged_jpeg);
    let kamadak = exif::Reader::new()
        .read_from_container(&mut cursor)
        .expect("kamadak-exif must parse our APP1 Exif segment");
    let orient_field = kamadak
        .get_field(exif::Tag::Orientation, exif::In::PRIMARY)
        .expect("Orientation tag must exist");
    assert_eq!(orient_field.value.get_uint(0), Some(1));
    let iso_field = kamadak
        .get_field(exif::Tag::PhotographicSensitivity, exif::In::PRIMARY)
        .expect("PhotographicSensitivity (ISO) tag must exist");
    assert_eq!(iso_field.value.get_uint(0), Some(800));
    let focal_35_field = kamadak
        .get_field(exif::Tag::FocalLengthIn35mmFilm, exif::In::PRIMARY)
        .expect("FocalLengthIn35mmFilm tag must exist");
    assert_eq!(focal_35_field.value.get_uint(0), Some(28));

    let restored = extract_recipe_from_photo_xmp(&tagged_jpeg)
        .expect("extract_recipe_from_photo_xmp should succeed");
    assert_eq!(restored, recipe);
    assert_eq!(restored.mono_contrast_filter, MonoContrastFilter::Red);

    let retagged = embed_jpeg_exif_and_recipe_xmp(
        &tagged_jpeg,
        &exif,
        &recipe,
        Some(FilmStockId::IronAndSilver),
    )
    .expect("re-embedding should succeed");
    assert_eq!(retagged.len(), tagged_jpeg.len());
}

#[test]
fn test_develop_capture_file_embeds_exif_and_xmp_recipe_automatically() {
    let dir = tempfile::tempdir().expect("tempdir");
    let size = PixelSize {
        width: TEST_W,
        height: TEST_H,
    };
    let le_samples: Vec<u8> = (0u16..)
        .take(usize::try_from(size.pixel_count()).expect("fits"))
        .flat_map(|idx| idx.wrapping_mul(SAMPLE_STEP).to_le_bytes())
        .collect();
    let dng_path = dir.path().join("capture.dng");
    let dng_file = File::create(&dng_path).expect("create DNG");
    export_dng_with_options(
        BufWriter::new(dng_file),
        &le_samples,
        size,
        &DngExportOptions {
            cfa: BayerCfa::Rggb,
            ..DngExportOptions::default()
        },
    )
    .expect("export DNG");

    let jpeg_path = dir.path().join("developed.jpg");
    let recipe = custom_test_recipe();
    let finishing = CaptureFinishing {
        framing: FramingSpec {
            crop_factor: 1.0,
            aspect: AspectFrame::Native,
        },
        orientation: TiffOrientation::RightTop,
        output: OutputResolution::Native,
        gps: None,
        preview_exposure_match: None,
    };

    let developed = develop_capture_file(
        dng_path.to_str().expect("utf8").to_owned(),
        jpeg_path.to_str().expect("utf8").to_owned(),
        recipe.clone(),
        Some(FilmStockId::IronAndSilver),
        finishing,
        TEST_QUALITY,
    )
    .expect("develop_capture_file should succeed");

    let jpeg_bytes = std::fs::read(&developed.output_jpeg_path).expect("read developed JPEG");
    let parsed_exif =
        parse_jpeg_exif_metadata(&jpeg_bytes).expect("developed JPEG must contain APP1 EXIF");
    assert_eq!(
        parsed_exif.orientation, 1,
        "developed JPEG pixels are already rotated upright (S4), so EXIF Orientation must be 1"
    );
    assert_eq!(parsed_exif.iso_speed, 800);
    assert_eq!(parsed_exif.exposure_time_num, 1);
    assert_eq!(parsed_exif.exposure_time_den, 125);
    assert_ne!(parsed_exif.make, "");
    assert_ne!(parsed_exif.model, "");

    let imported_from_file = import_recipe_from_photo_file(&jpeg_path)
        .expect("import_recipe_from_photo_file should recover embedded recipe");
    assert_eq!(imported_from_file, recipe);

    let imported_via_ffi = import_recipe_from_photo_path(jpeg_path.to_str().expect("utf8"))
        .expect("import_recipe_from_photo_path FFI wrapper should succeed");
    assert_eq!(imported_via_ffi, recipe);

    let imported_from_preview = extract_recipe_from_photo_bytes(&developed.preview_jpeg_bytes)
        .expect("preview JPEG should also carry XMP recipe");
    assert_eq!(imported_from_preview, recipe);
}

#[test]
fn test_exif_xmp_error_paths() {
    let err = extract_recipe_from_photo_xmp(b"not a photo").expect_err("invalid format must fail");
    assert_eq!(err.kind, CaptureErrorKind::UnsupportedFormat);

    let buf = RgbBuffer {
        width: 8,
        height: 8,
        pixels: vec![64u8; 8 * 8 * RGB_CHANNELS],
    };
    let plain_jpeg = encode_jpeg(&buf, TEST_QUALITY).expect("encode plain JPEG");
    let no_xmp_err =
        extract_recipe_from_photo_xmp(&plain_jpeg).expect_err("JPEG without XMP must fail");
    assert_eq!(no_xmp_err.kind, CaptureErrorKind::Decode);
}

#[test]
fn gps_metadata_embeds_and_decodes_round_trip() {
    let buf = RgbBuffer {
        width: TEST_W,
        height: TEST_H,
        pixels: vec![160u8; (TEST_W * TEST_H) as usize * RGB_CHANNELS],
    };
    let raw_jpeg = encode_jpeg(&buf, TEST_QUALITY).expect("encode_jpeg should succeed");
    let coords = GpsCoordinates::with_timestamp(47.3769, 8.5417, Some(408.0), Some(1_700_000_000))
        .expect("valid coords");

    let exif = PhotoExifMetadata {
        make: "Rangefinder Camera AG".to_string(),
        model: "Filmic M11".to_string(),
        exposure_time_num: 1,
        exposure_time_den: 250,
        iso_speed: 400,
        focal_length_mm: 9.0,
        focal_length_35mm_equiv: 35,
        lens_model: "Prime 35mm f/1.4 ASPH".to_string(),
        orientation: DEFAULT_DEVELOPED_ORIENTATION,
        gps: Some(coords),
        ..PhotoExifMetadata::default()
    };
    let recipe = custom_test_recipe();

    let tagged_jpeg =
        embed_jpeg_exif_and_recipe_xmp(&raw_jpeg, &exif, &recipe, Some(FilmStockId::Chrome64))
            .expect("embed_jpeg_exif_and_recipe_xmp with GPS should succeed");

    let parsed_exif =
        parse_jpeg_exif_metadata(&tagged_jpeg).expect("parse_jpeg_exif_metadata should succeed");
    let parsed_gps = parsed_exif.gps.expect("GPS metadata must be parsed");
    assert!((parsed_gps.latitude_deg - coords.latitude_deg).abs() < 1e-4);
    assert!((parsed_gps.longitude_deg - coords.longitude_deg).abs() < 1e-4);
    assert_eq!(
        parsed_gps.altitude_m.map(f64::round),
        coords.altitude_m.map(f64::round)
    );

    let xmp_gps = extract_gps_from_photo_xmp(&tagged_jpeg).expect("XMP GPS must be parsed");
    assert!((xmp_gps.latitude_deg - coords.latitude_deg).abs() < 1e-4);
    assert!((xmp_gps.longitude_deg - coords.longitude_deg).abs() < 1e-4);
    assert_eq!(
        xmp_gps.altitude_m.map(f64::round),
        coords.altitude_m.map(f64::round)
    );
}

#[test]
fn default_exif_identity_is_filmic_never_filmic_pro() {
    let def = PhotoExifMetadata::default();
    assert_eq!(def.make, "Filmic");
    assert_eq!(def.model, "Filmic");

    let from_recipe = PhotoExifMetadata::from_recipe_and_camera(&FilmRecipe::default(), None, None);
    assert_eq!(from_recipe.make, "Filmic");
    assert_eq!(from_recipe.model, "Filmic");

    let buf = RgbBuffer {
        width: TEST_W,
        height: TEST_H,
        pixels: vec![128u8; (TEST_W * TEST_H) as usize * RGB_CHANNELS],
    };
    let raw_jpeg = encode_jpeg(&buf, TEST_QUALITY).expect("encode_jpeg");
    let tagged = embed_jpeg_exif_and_recipe_xmp(
        &raw_jpeg,
        &from_recipe,
        &FilmRecipe::default(),
        Some(FilmStockId::Chrome64),
    )
    .expect("embed");
    let mut cursor = std::io::Cursor::new(&tagged);
    let kamadak = exif::Reader::new()
        .read_from_container(&mut cursor)
        .expect("kamadak-exif");
    let software = kamadak
        .get_field(exif::Tag::Software, exif::In::PRIMARY)
        .expect("Software tag must be present");
    assert_eq!(software.display_value().to_string(), "\"Filmic\"");

    let as_lossy = String::from_utf8_lossy(&tagged).to_ascii_lowercase();
    assert!(
        !as_lossy.contains("filmic pro") && !as_lossy.contains("kodachrome"),
        "embedded EXIF/XMP must never emit 'Filmic Pro' or 'Kodachrome'"
    );
}

fn build_big_endian_test_exif_tiff() -> Vec<u8> {
    let mut tiff: Vec<u8> = Vec::new();
    tiff.extend_from_slice(crate::constants::TIFF_BE_HEADER);
    tiff.extend_from_slice(&8u32.to_be_bytes());

    let make_bytes = b"Canon\0";
    let model_bytes = b"EOS R5\0\0";
    let make_off = 62u32;
    let model_off = make_off + u32::try_from(make_bytes.len()).unwrap();
    let sub_ifd_off = model_off + u32::try_from(model_bytes.len()).unwrap();

    tiff.extend_from_slice(&4u16.to_be_bytes());
    for (tag, ty, cnt, val) in [
        (TAG_MAKE, 2u16, 6u32, make_off.to_be_bytes()),
        (TAG_MODEL, 2u16, 7u32, model_off.to_be_bytes()),
        (TAG_ORIENTATION, 3u16, 1u32, [0, 6, 0, 0]),
        (TAG_EXIF_IFD_POINTER, 4u16, 1u32, sub_ifd_off.to_be_bytes()),
    ] {
        tiff.extend_from_slice(&tag.to_be_bytes());
        tiff.extend_from_slice(&ty.to_be_bytes());
        tiff.extend_from_slice(&cnt.to_be_bytes());
        tiff.extend_from_slice(&val);
    }
    tiff.extend_from_slice(&0u32.to_be_bytes());
    tiff.extend_from_slice(make_bytes);
    tiff.extend_from_slice(model_bytes);

    let exp_rat_off = sub_ifd_off + 54;
    let focal_rat_off = exp_rat_off + 8;
    tiff.extend_from_slice(&4u16.to_be_bytes());
    for (tag, ty, cnt, val) in [
        (TAG_EXPOSURE_TIME, 5u16, 1u32, exp_rat_off.to_be_bytes()),
        (TAG_ISO_SPEED_RATINGS, 3u16, 1u32, [0x02, 0x80, 0, 0]),
        (TAG_FOCAL_LENGTH, 5u16, 1u32, focal_rat_off.to_be_bytes()),
        (TAG_FOCAL_LENGTH_35MM, 3u16, 1u32, [0, 50, 0, 0]),
    ] {
        tiff.extend_from_slice(&tag.to_be_bytes());
        tiff.extend_from_slice(&ty.to_be_bytes());
        tiff.extend_from_slice(&cnt.to_be_bytes());
        tiff.extend_from_slice(&val);
    }
    tiff.extend_from_slice(&0u32.to_be_bytes());
    for word in [1u32, 500u32, 50_000u32, 1_000u32] {
        tiff.extend_from_slice(&word.to_be_bytes());
    }
    tiff
}

#[test]
fn big_endian_motorola_tiff_app1_exif_parses_cleanly() {
    let buf = RgbBuffer {
        width: TEST_W,
        height: TEST_H,
        pixels: vec![96u8; (TEST_W * TEST_H) as usize * RGB_CHANNELS],
    };
    let raw_jpeg = encode_jpeg(&buf, TEST_QUALITY).expect("encode_jpeg");
    let tiff = build_big_endian_test_exif_tiff();
    let app1_seg = wrap_jpeg_app1_segment(EXIF_APP1_HEADER, &tiff, "BE-EXIF").unwrap();
    let mut be_jpeg = Vec::new();
    be_jpeg.extend_from_slice(&JPEG_SOI_MARKER);
    be_jpeg.extend_from_slice(&app1_seg);
    be_jpeg.extend_from_slice(&raw_jpeg[2..]);

    let parsed = parse_jpeg_exif_metadata(&be_jpeg).expect("Big-Endian APP1 EXIF must parse");
    assert_eq!(parsed.make, "Canon");
    assert_eq!(parsed.model, "EOS R5");
    assert_eq!(parsed.orientation, 6);
    assert_eq!(parsed.exposure_time_num, 1);
    assert_eq!(parsed.exposure_time_den, 500);
    assert_eq!(parsed.iso_speed, 640);
    assert!((parsed.focal_length_mm - 50.0).abs() <= FOCAL_EPSILON);
    assert_eq!(parsed.focal_length_35mm_equiv, 50);
}

#[test]
fn encoder_native_metadata_segments_round_trip_exif_xmp_and_icc() {
    let buf = RgbBuffer {
        width: TEST_W,
        height: TEST_H,
        pixels: vec![144u8; (TEST_W * TEST_H) as usize * RGB_CHANNELS],
    };
    let recipe = custom_test_recipe();
    let exif = PhotoExifMetadata::from_recipe_and_camera(&recipe, None, None);

    let tagged = crate::capture::develop::encode_finished_jpeg_with_metadata(
        &buf,
        TEST_QUALITY,
        &exif,
        &recipe,
        Some(FilmStockId::Chrome64),
    )
    .expect("encode_finished_jpeg_with_metadata");

    assert!(tagged.starts_with(&JPEG_SOI_MARKER));
    let mut expected_tagged_exif = exif.clone();
    expected_tagged_exif.set_pixel_dimensions(TEST_W, TEST_H);
    assert_eq!(
        parse_jpeg_exif_metadata(&tagged).expect("EXIF"),
        expected_tagged_exif
    );
    assert_eq!(
        extract_recipe_from_photo_xmp(&tagged).expect("XMP recipe"),
        recipe
    );
    assert!(
        tagged
            .windows(crate::constants::ICC_PROFILE_HEADER.len())
            .any(|w| w == crate::constants::ICC_PROFILE_HEADER),
        "APP2 sRGB ICC profile must be embedded"
    );
    let retagged =
        embed_jpeg_exif_and_recipe_xmp(&tagged, &exif, &recipe, Some(FilmStockId::Chrome64))
            .expect("retag");
    assert_eq!(parse_jpeg_exif_metadata(&retagged).expect("EXIF"), exif);
    assert_eq!(
        extract_recipe_from_photo_xmp(&retagged).expect("XMP"),
        recipe
    );
}
