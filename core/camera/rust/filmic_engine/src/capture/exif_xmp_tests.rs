use std::{fs::File, io::BufWriter};

use super::*;
use crate::{
    api::capture::{
        develop_capture_file, extract_recipe_from_photo_bytes, import_recipe_from_photo_path,
    },
    capture::{
        finishing::{AspectFrame, CaptureFinishing, FramingSpec, OutputResolution},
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

const TEST_W: u32 = 32;
const TEST_H: u32 = 24;
const TEST_QUALITY: u8 = 92;
const SAMPLE_STEP: u16 = 257;
const FOCAL_EPSILON: f32 = 1e-3;

fn custom_test_recipe() -> FilmRecipe {
    FilmRecipe {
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
        film_stock: "Ilford HP5 Plus 400".to_string(),
        color_matrix: vec![
            1.15, -0.10, -0.05, 0.0, //
            -0.05, 1.10, -0.05, 0.0, //
            0.0, -0.08, 1.08, 0.0, //
            0.0, 0.0, 0.0, 1.0,
        ],
        name: "Tri-X Street Red 25".to_string(),
        author: "Filmic Test Suite".to_string(),
        description: "High-contrast street monochrome with Wratten #25 red filter".to_string(),
        peaking_sensitivity: 0.0,
        peaking_color: 1,
        zebra_stripes_enabled: false,
        false_color_enabled: false,
        waveform_enabled: false,
        curves_toe_r: 0.12,
        curves_toe_g: 0.08,
        curves_toe_b: -0.05,
        curves_shoulder_r: -0.15,
        curves_shoulder_g: -0.10,
        curves_shoulder_b: 0.05,
        hsl_sat_reds: 0.25,
        hsl_sat_oranges: 0.15,
        hsl_sat_yellows: -0.10,
        hsl_sat_greens: -0.20,
        hsl_sat_cyans: 0.05,
        hsl_sat_blues: 0.30,
        hsl_sat_purples: -0.05,
        hsl_sat_magentas: 0.10,
        hsl_lum_reds: 0.10,
        hsl_lum_oranges: 0.05,
        hsl_lum_yellows: -0.05,
        hsl_lum_greens: -0.15,
        hsl_lum_cyans: 0.0,
        hsl_lum_blues: -0.20,
        hsl_lum_purples: 0.05,
        hsl_lum_magentas: 0.0,
        split_shadow_hue: 215.0,
        split_shadow_saturation: 0.25,
        split_highlight_hue: 42.0,
        split_highlight_saturation: 0.20,
        split_balance: 0.15,
        time: 0.0,
        log_mode: 0,
        tonemap_mode: 1,
        black_level: 0.02,
        is_raw: 1,
        color_space: "sRGB".to_string(),
        dpc_threshold: 0.12,
        gic_threshold: 0.08,
        lens_shading_r: 0.05,
        lens_shading_g: 0.02,
        lens_shading_b: 0.06,
        local_tonemap_strength: 0.25,
        mono_contrast_filter: MonoContrastFilter::Red,
    }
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
        make: "Leica Camera AG".to_string(),
        model: "Filmic M11".to_string(),
        exposure_time_num: 1,
        exposure_time_den: 125,
        iso_speed: 800,
        focal_length_mm: 7.2,
        focal_length_35mm_equiv: 28,
        lens_model: "Summilux 28mm f/1.4 ASPH".to_string(),
        orientation: DEFAULT_DEVELOPED_ORIENTATION,
    };
    let recipe = custom_test_recipe();

    let tagged_jpeg =
        embed_jpeg_exif_and_recipe_xmp(&raw_jpeg, &exif, &recipe, Some(FilmStockId::IronAndSilver))
            .expect("embed_jpeg_exif_and_recipe_xmp should succeed");

    // 1. Verify our own EXIF parser reads back all fields identically.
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

    // 2. Verify standards compliance with external `kamadak-exif` reader.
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

    // 3. Verify XMP recipe round-trip.
    let restored = extract_recipe_from_photo_xmp(&tagged_jpeg)
        .expect("extract_recipe_from_photo_xmp should succeed");
    assert_eq!(restored, recipe);
    assert_eq!(restored.mono_contrast_filter, MonoContrastFilter::Red);

    // 4. Verify re-embedding replaces rather than duplicates APP1 segments.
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
    assert!(!parsed_exif.make.is_empty());
    assert!(!parsed_exif.model.is_empty());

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
