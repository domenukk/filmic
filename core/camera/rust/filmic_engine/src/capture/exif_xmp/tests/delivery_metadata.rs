//! JPEG / WebP delivery metadata: local civil capture timestamps (`DateTimeOriginal`,
//! `OffsetTimeOriginal`, `SubSecTimeOriginal`), acquisition EXIF, GPS, and recipe XMP round-trips
//! through `kamadak-exif` and Filmic's own parsers.

use super::*;
use crate::{
    capture::develop::encode_finished_photo,
    color_science::photo_encoder::PhotoDeliveryFormat,
    constants::{PHOTO_QUALITY_ARCHIVAL, PHOTO_QUALITY_BALANCED},
};

/// `2023-11-14T22:13:20.123Z`.
const CAPTURE_UNIX_MS: i64 = 1_700_000_000_123;
/// Pacific Daylight Time (`UTC-07:00`).
const PDT_OFFSET_MINUTES: i16 = -420;
/// Expected local civil EXIF date of the capture in PDT.
const EXPECTED_LOCAL_DATETIME: &[u8] = b"2023:11:14 15:13:20";
/// Expected EXIF offset string in PDT.
const EXPECTED_OFFSET: &[u8] = b"-07:00";
/// Expected sub-second string.
const EXPECTED_SUBSEC: &[u8] = b"123";
/// Exposure denominator (1/250 s).
const EXPOSURE_DEN: u32 = 250;
/// ISO of the fixture.
const FIXTURE_ISO: u16 = 320;
/// Focal length of the fixture.
const FIXTURE_FOCAL_MM: f32 = 6.9;
/// 35 mm equivalent of the fixture.
const FIXTURE_FOCAL_35MM: u16 = 24;
/// Fixture latitude (Zurich).
const FIXTURE_LAT: f64 = 47.3769;
/// Fixture longitude (Zurich).
const FIXTURE_LON: f64 = 8.5417;
/// Coordinate tolerance in degrees.
const COORD_EPSILON: f64 = 1e-4;

fn fixture_exif() -> PhotoExifMetadata {
    PhotoExifMetadata {
        make: "Google".to_string(),
        model: "Pixel 9 Pro".to_string(),
        exposure_time_num: 1,
        exposure_time_den: EXPOSURE_DEN,
        iso_speed: FIXTURE_ISO,
        focal_length_mm: FIXTURE_FOCAL_MM,
        focal_length_35mm_equiv: FIXTURE_FOCAL_35MM,
        lens_model: "Main 24mm f/1.7".to_string(),
        orientation: DEFAULT_DEVELOPED_ORIENTATION,
        gps: Some(GpsCoordinates::new(FIXTURE_LAT, FIXTURE_LON, None).expect("coords")),
        f_number: Some((17, 10)),
        ..PhotoExifMetadata::default()
    }
}

fn encode_fixture(format: PhotoDeliveryFormat, quality: u8) -> (Vec<u8>, FilmRecipe) {
    let recipe = custom_test_recipe();
    let image = RgbBuffer {
        width: SYNTH_TEST_W,
        height: SYNTH_TEST_H,
        pixels: vec![112u8; (SYNTH_TEST_W * SYNTH_TEST_H) as usize * RGB_CHANNELS],
    };
    let exif = fixture_exif();
    let metadata = PhotoEmbedMetadata {
        exif: &exif,
        capture_time: Some(CaptureTimestamp::new(CAPTURE_UNIX_MS, PDT_OFFSET_MINUTES)),
        recipe: &recipe,
        stock_id: Some(FilmStockId::Vivid400),
        user_caption: None,
    };
    let encoded = encode_finished_photo(&image, format, quality, &metadata).expect("encode");
    (encoded, recipe)
}

fn ascii_field(parsed: &exif::Exif, tag: exif::Tag) -> Vec<u8> {
    match &parsed
        .get_field(tag, exif::In::PRIMARY)
        .unwrap_or_else(|| panic!("{tag} missing"))
        .value
    {
        exif::Value::Ascii(values) => values.first().expect("ascii value").clone(),
        other => panic!("{tag} is not ASCII: {other:?}"),
    }
}

#[test]
fn jpeg_and_webp_carry_local_capture_time_offset_and_acquisition_exif() {
    for (format, quality) in [
        (PhotoDeliveryFormat::Jpeg, PHOTO_QUALITY_BALANCED),
        (PhotoDeliveryFormat::Jpeg, PHOTO_QUALITY_ARCHIVAL),
        (PhotoDeliveryFormat::Webp, PHOTO_QUALITY_BALANCED),
    ] {
        let (encoded, _) = encode_fixture(format, quality);
        let parsed = exif::Reader::new()
            .read_from_container(&mut std::io::Cursor::new(&encoded))
            .unwrap_or_else(|err| panic!("{format:?}: kamadak-exif failed: {err}"));
        for tag in [
            exif::Tag::DateTime,
            exif::Tag::DateTimeOriginal,
            exif::Tag::DateTimeDigitized,
        ] {
            assert_eq!(
                ascii_field(&parsed, tag),
                EXPECTED_LOCAL_DATETIME,
                "{format:?} {tag}"
            );
        }
        for tag in [
            exif::Tag::OffsetTime,
            exif::Tag::OffsetTimeOriginal,
            exif::Tag::OffsetTimeDigitized,
        ] {
            assert_eq!(
                ascii_field(&parsed, tag),
                EXPECTED_OFFSET,
                "{format:?} {tag}"
            );
        }
        assert_eq!(
            ascii_field(&parsed, exif::Tag::SubSecTimeOriginal),
            EXPECTED_SUBSEC
        );
        let uint = |tag| {
            parsed
                .get_field(tag, exif::In::PRIMARY)
                .and_then(|f| f.value.get_uint(0))
        };
        assert_eq!(
            uint(exif::Tag::PhotographicSensitivity),
            Some(u32::from(FIXTURE_ISO))
        );
        assert_eq!(
            uint(exif::Tag::FocalLengthIn35mmFilm),
            Some(u32::from(FIXTURE_FOCAL_35MM))
        );
        assert!(
            parsed
                .get_field(exif::Tag::ExposureTime, exif::In::PRIMARY)
                .is_some()
        );
        assert!(
            parsed
                .get_field(exif::Tag::FocalLength, exif::In::PRIMARY)
                .is_some()
        );
        let rat_f64 = |tag: exif::Tag| -> f64 {
            match &parsed
                .get_field(tag, exif::In::PRIMARY)
                .unwrap_or_else(|| panic!("{format:?} missing {tag}"))
                .value
            {
                exif::Value::Rational(v) => v[0].to_f64(),
                other => panic!("{tag} not RATIONAL: {other:?}"),
            }
        };
        let expected_f = 1.7_f64;
        let expected_apex = 2.0 * expected_f.log2();
        assert!((rat_f64(exif::Tag::FNumber) - expected_f).abs() < 1e-3);
        assert!(
            (rat_f64(exif::Tag::ApertureValue) - expected_apex).abs() < 1e-3,
            "{format:?} must carry APEX ApertureValue (0x9202)"
        );
        assert!(
            (rat_f64(exif::Tag::MaxApertureValue) - expected_apex).abs() < 1e-3,
            "{format:?} must carry APEX MaxApertureValue (0x9205)"
        );
        assert_eq!(
            ascii_field(&parsed, exif::Tag::LensModel),
            b"Main 24mm f/1.7"
        );
        assert!(
            parsed
                .get_field(exif::Tag::GPSLatitude, exif::In::PRIMARY)
                .is_some()
        );
        assert_eq!(
            extract_capture_timestamp_from_photo(&encoded),
            Some(CaptureTimestamp::new(CAPTURE_UNIX_MS, PDT_OFFSET_MINUTES)),
            "{format:?} timestamp round-trip"
        );
    }
}

#[test]
fn webp_round_trips_recipe_xmp_gps_and_source_exif() {
    let (webp, recipe) = encode_fixture(PhotoDeliveryFormat::Webp, PHOTO_QUALITY_BALANCED);
    assert!(webp::is_webp(&webp));
    assert_eq!(
        extract_recipe_from_photo_xmp(&webp).expect("WebP recipe"),
        recipe
    );
    let gps = extract_gps_from_photo_xmp(&webp).expect("WebP XMP GPS");
    assert!((gps.latitude_deg - FIXTURE_LAT).abs() < COORD_EPSILON);
    assert!((gps.longitude_deg - FIXTURE_LON).abs() < COORD_EPSILON);
    let source = extract_source_photo_exif(&webp, &FilmRecipe::default());
    assert_eq!(source.make, "Google");
    assert_eq!(source.iso_speed, FIXTURE_ISO);
    let decoded = image::load_from_memory(&webp).expect("decode WebP");
    assert_eq!(
        (decoded.width(), decoded.height()),
        (SYNTH_TEST_W, SYNTH_TEST_H)
    );
}

#[test]
fn photos_without_capture_time_omit_date_tags() {
    let image = RgbBuffer {
        width: TEST_W,
        height: TEST_H,
        pixels: vec![90u8; (TEST_W * TEST_H) as usize * RGB_CHANNELS],
    };
    let exif = PhotoExifMetadata::default();
    let jpeg = crate::capture::develop::encode_finished_jpeg_with_metadata(
        &image,
        TEST_QUALITY,
        &exif,
        &FilmRecipe::default(),
        None,
    )
    .expect("encode");
    let parsed = exif::Reader::new()
        .read_from_container(&mut std::io::Cursor::new(&jpeg))
        .expect("kamadak");
    assert!(
        parsed
            .get_field(exif::Tag::DateTimeOriginal, exif::In::PRIMARY)
            .is_none()
    );
    assert!(extract_capture_timestamp_from_photo(&jpeg).is_none());
}

fn raw_jpeg_app1_xmp_slice(jpeg: &[u8]) -> &[u8] {
    let mut offset = JPEG_SOI_MARKER.len();
    while let Some((marker, payload, next_offset)) = next_jpeg_segment(jpeg, offset) {
        if [JPEG_MARKER_PREFIX, marker] == JPEG_APP1_MARKER
            && let Some(raw_xmp) = payload.strip_prefix(XMP_APP1_HEADER)
        {
            return raw_xmp;
        }
        offset = next_offset;
    }
    panic!("missing APP1 XMP segment in JPEG");
}

#[test]
fn xmp_packets_across_jpeg_webp_and_dng_are_kxmlparser_clean_and_pass_xmllint() {
    let coords = GpsCoordinates::new(FIXTURE_LAT, FIXTURE_LON, Some(408.0)).expect("coords");
    // Exercise both odd- and even-length XMP packets plus tabs/XML entities.
    for suffix in ["A", "AB"] {
        let mut recipe = custom_test_recipe();
        recipe.name = format!("Zurich\tTwilight & <Film> {suffix}");
        recipe.description = format!("KXmlParser \"check\" '{suffix}'\nLine 2");

        let xmp_str =
            build_recipe_xmp_packet_with_gps(&recipe, Some(FilmStockId::Vivid400), Some(&coords))
                .expect("build XMP");
        assert!(
            xmp_str.starts_with("<?xpacket begin=\"\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>"),
            "XMP must use ASCII begin=\"\" without embedded UTF-8 BOM"
        );
        assert!(
            !xmp_str.contains('\u{feff}'),
            "XMP must not embed U+FEFF inside processing instruction attributes"
        );
        assert!(
            xmp_str.contains("x:xmptk=\"Filmic 1.0\""),
            "XMP must carry x:xmptk toolkit attribute"
        );
        assert!(xmp_str.ends_with("<?xpacket end=\"w\"?>"));
        assert!(!xmp_str.as_bytes().contains(&0));

        let image = RgbBuffer {
            width: TEST_W,
            height: TEST_H,
            pixels: vec![120_u8; (TEST_W * TEST_H) as usize * RGB_CHANNELS],
        };
        let mut exif = fixture_exif();
        exif.gps = Some(coords);
        let embed = PhotoEmbedMetadata {
            exif: &exif,
            capture_time: Some(CaptureTimestamp::new(CAPTURE_UNIX_MS, PDT_OFFSET_MINUTES)),
            recipe: &recipe,
            stock_id: Some(FilmStockId::Vivid400),
            user_caption: None,
        };

        let jpeg = encode_finished_photo(&image, PhotoDeliveryFormat::Jpeg, TEST_QUALITY, &embed)
            .expect("JPEG");
        let raw_jpeg_xmp = raw_jpeg_app1_xmp_slice(&jpeg);
        assert_eq!(raw_jpeg_xmp, xmp_str.as_bytes());
        assert!(!raw_jpeg_xmp.contains(&0));
        assert_eq!(
            extract_recipe_from_photo_xmp(&jpeg).expect("JPEG recipe"),
            recipe
        );

        let webp_bytes = encode_finished_photo(
            &image,
            PhotoDeliveryFormat::Webp,
            PHOTO_QUALITY_BALANCED,
            &embed,
        )
        .expect("WebP");
        let raw_webp_xmp = webp::extract_webp_xmp_packet(&webp_bytes).expect("WebP XMP chunk");
        assert_eq!(raw_webp_xmp.as_slice(), xmp_str.as_bytes());
        assert!(!raw_webp_xmp.contains(&0));
        assert_eq!(
            extract_recipe_from_photo_xmp(&webp_bytes).expect("WebP recipe"),
            recipe
        );

        let size = PixelSize {
            width: TEST_W,
            height: TEST_H,
        };
        let le_samples = vec![0x40_u8; (TEST_W * TEST_H) as usize * 2];
        let mut base_dng = Vec::new();
        export_dng_with_options(
            std::io::Cursor::new(&mut base_dng),
            &le_samples,
            size,
            &DngExportOptions::default(),
        )
        .expect("export base DNG");
        let stamped_dng =
            embed_or_update_dng_xmp(&base_dng, xmp_str.as_bytes()).expect("stamp DNG XMP");
        assert_eq!(
            extract_tiff_ifd0_xmp_slice(&stamped_dng),
            Some(xmp_str.as_bytes())
        );
        assert_eq!(
            extract_recipe_from_photo_xmp(&stamped_dng).expect("DNG recipe"),
            recipe
        );
        let dng_gps = extract_gps_from_photo_xmp(&stamped_dng).expect("DNG GPS");
        assert!((dng_gps.latitude_deg - FIXTURE_LAT).abs() < COORD_EPSILON);
        assert!((dng_gps.longitude_deg - FIXTURE_LON).abs() < COORD_EPSILON);
    }
}

#[test]
fn parser_recovers_f_number_from_apex_aperture_value_when_fnumber_tag_absent() {
    // Build a minimal LE TIFF EXIF body that contains ONLY `TAG_APERTURE_VALUE = 0x9202`
    // (APEX for f/1.68 = `2 * log2(1.68) = 1.49692...` -> `14969 / 10000`) and omits `TAG_F_NUMBER` (`0x829D`),
    // plus `TAG_MAX_APERTURE_VALUE = 0x9205` for f/1.40 (`2 * log2(1.4) = 0.97085...` -> `9709 / 10000`).
    let (av_num, av_den) = f_number_to_apex_rational(1.68).expect("apex 1.68");
    let (mav_num, mav_den) = f_number_to_apex_rational(1.40).expect("apex 1.40");

    let mut tiff = Vec::new();
    tiff.extend_from_slice(TIFF_LE_HEADER);
    tiff.extend_from_slice(&8_u32.to_le_bytes()); // IFD0 at 8
    // IFD0: 1 entry -> TAG_EXIF_IFD_POINTER (0x8769) pointing to offset 26 (`8 + 2 + 12 + 4 = 26`)
    tiff.extend_from_slice(&1_u16.to_le_bytes());
    tiff.extend_from_slice(&TAG_EXIF_IFD_POINTER.to_le_bytes());
    tiff.extend_from_slice(&TIFF_TYPE_LONG.to_le_bytes());
    tiff.extend_from_slice(&1_u32.to_le_bytes());
    tiff.extend_from_slice(&26_u32.to_le_bytes());
    tiff.extend_from_slice(&0_u32.to_le_bytes()); // next IFD = 0

    // Exif SubIFD at 26: 2 entries (`TAG_APERTURE_VALUE`, `TAG_MAX_APERTURE_VALUE`), data starts at `26 + 2 + 24 + 4 = 56`
    tiff.extend_from_slice(&2_u16.to_le_bytes());
    tiff.extend_from_slice(&TAG_APERTURE_VALUE.to_le_bytes());
    tiff.extend_from_slice(&TIFF_TYPE_RATIONAL.to_le_bytes());
    tiff.extend_from_slice(&1_u32.to_le_bytes());
    tiff.extend_from_slice(&56_u32.to_le_bytes());

    tiff.extend_from_slice(&TAG_MAX_APERTURE_VALUE.to_le_bytes());
    tiff.extend_from_slice(&TIFF_TYPE_RATIONAL.to_le_bytes());
    tiff.extend_from_slice(&1_u32.to_le_bytes());
    tiff.extend_from_slice(&64_u32.to_le_bytes());
    tiff.extend_from_slice(&0_u32.to_le_bytes());

    tiff.extend_from_slice(&av_num.to_le_bytes());
    tiff.extend_from_slice(&av_den.to_le_bytes());
    tiff.extend_from_slice(&mav_num.to_le_bytes());
    tiff.extend_from_slice(&mav_den.to_le_bytes());

    let parsed = parse_tiff_exif_metadata(&tiff).expect("parse APEX-only EXIF");
    assert_eq!(
        parsed.f_number,
        Some((168, 100)),
        "parser must recover f/1.68 (168/100) from ApertureValue (0x9202) when FNumber is absent"
    );
    assert_eq!(parsed.max_aperture_f_number, Some((140, 100)));
}
