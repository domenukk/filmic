//! Gate R end-to-end integration tests for the Rust Engine Metadata, Privacy, Performance &
//! Race-Hardening batch (items 1–7):
//! 1. Legacy `"Camera Zero"` author migration in `FilmRecipe::sanitize()`.
//! 2. MP4/MOV streaming location-only scrubbing (bytes + atomic in-place & distinct files).
//! 3. Photo GPS-only share scrubbing across JPEG (incl. Ultra HDR gain map), WebP, PNG, JXL, DNG.
//! 4. DNG `DateTimeOriginal` timestamp re-stamping via `re_stamp_dng_metadata_with_timestamp`.
//! 5. JPEG `ExtendedXMP` (> 64 KiB) split, MD5 GUID, reassembly, & stale `xmp/extension` strip.
//! 6. Custom `.cube` LUT identity (`title` + `blake3_hex`) computed once & round-tripped in XMP.
//! 7. Portrait `120×160` RGB parade bin coverage (zero vertical striping gaps).

use std::io::Cursor;

use filmic_engine::{
    api::capture::{
        PhotoMetadataRestampRequest, extract_photo_user_caption, parse_user_capture_timestamp,
        parse_user_gps_coordinates, re_stamp_dng_metadata, re_stamp_dng_metadata_with_timestamp,
        re_stamp_encoded_photo_metadata, read_capture_timestamp_from_photo_bytes,
        scrub_video_location_file_for_share, scrub_video_location_for_share,
        strip_photo_location_for_share,
    },
    capture::{
        exif_xmp::{
            CaptureTimestamp, DEFAULT_EXIF_IDENTITY, PhotoExifMetadata,
            extract_custom_lut_identity_from_photo_xmp, extract_gps_from_photo_xmp,
            extract_recipe_from_photo_xmp, extract_source_photo_exif, strip_xmp_location_metadata,
        },
        gps::GpsCoordinates,
        transform::PixelSize,
    },
    color_science::{
        filmic_hdr::jpeg_has_iso21496_gain_map,
        photo_encoder::{
            PhotoDeliveryFormat, PhotoEncodeRequest, PhotoMetadataPayloads, Rgb8Image,
            encode_rgb8_photo,
        },
    },
    constants::{
        LEGACY_RECIPE_AUTHOR, LIVE_PREVIEW_SCOPE_MAX_DIM, MID_GRAY_U8, PHOTO_QUALITY_BALANCED,
        RGB_CHANNELS, XMP_APP1_HEADER, XMP_EXT_APP1_HEADER,
    },
    pipeline::{
        RgbBuffer,
        dng::{DngExportOptions, export_dng_with_options},
        encode_jpeg,
        webp::{WebpMetadata, encode_webp_lossy},
    },
    presets::{ActiveCustomLut, CubeLut3D, FilmStockId, with_scoped_custom_lut},
    recipe::{
        FilmRecipe, LocalAdjustmentLayer, MAX_LOCAL_ADJUSTMENT_LAYERS, MAX_SPOT_HEAL_STROKES,
        SpotHealStroke, sanitize_recipe,
    },
    scopes::{
        RGB_PARADE_COLS, RGB_PARADE_LANE_COUNT, RGB_PARADE_PLANE_BINS, RGB_PARADE_ROWS,
        compute_frame_scopes_downscaled,
    },
};

const TEST_IMG_DIM: u32 = 16;
const PORTRAIT_W: u32 = 120;
const PORTRAIT_H: u32 = 160;
const TEST_LAT: f64 = 47.3769;
const TEST_LON: f64 = 8.5417;
const TEST_ALT_M: f64 = 408.0;

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

fn mp4_box(fourcc: [u8; 4], body: &[u8]) -> Vec<u8> {
    let len = u32::try_from(8 + body.len()).expect("box len");
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&fourcc);
    out.extend_from_slice(body);
    out
}

fn sample_rgb_image() -> RgbBuffer {
    let mut pixels = Vec::with_capacity((TEST_IMG_DIM as usize) * (TEST_IMG_DIM as usize) * 3);
    for y in 0..TEST_IMG_DIM {
        for x in 0..TEST_IMG_DIM {
            let r = u8::try_from(30 + x * 15).unwrap_or(u8::MAX);
            let g = u8::try_from(30 + y * 15).unwrap_or(u8::MAX);
            let b = u8::try_from(45 + ((x + y) * 7)).unwrap_or(u8::MAX);
            pixels.extend_from_slice(&[r, g, b]);
        }
    }
    RgbBuffer {
        width: TEST_IMG_DIM,
        height: TEST_IMG_DIM,
        pixels,
    }
}

#[test]
fn task1_sanitize_migrates_legacy_camera_zero_and_empty_author_preserving_custom() {
    for legacy in [
        LEGACY_RECIPE_AUTHOR,
        "camera zero",
        "  CAMERA ZERO  ",
        "",
        "   ",
    ] {
        let mut recipe = FilmRecipe {
            author: legacy.to_owned(),
            ..FilmRecipe::default()
        };
        recipe.sanitize();
        assert_eq!(
            recipe.author, DEFAULT_EXIF_IDENTITY,
            "legacy/empty author {legacy:?} must migrate to {DEFAULT_EXIF_IDENTITY}"
        );
    }

    let mut custom = FilmRecipe {
        author: "Vivian Maier".to_owned(),
        ..FilmRecipe::default()
    };
    custom.sanitize();
    assert_eq!(custom.author, "Vivian Maier");

    // Verify JSON deserialization of a legacy `.filmic` file migrates cleanly via `sanitize_recipe`.
    let legacy_json = FilmRecipe {
        author: LEGACY_RECIPE_AUTHOR.to_owned(),
        name: "Legacy Roll".to_owned(),
        ..FilmRecipe::default()
    }
    .to_compact_json()
    .expect("serialize legacy json");
    let loaded = sanitize_recipe(FilmRecipe::from_json(&legacy_json).expect("parse legacy json"));
    assert_eq!(loaded.author, DEFAULT_EXIF_IDENTITY);
    assert_eq!(loaded.name, "Legacy Roll");
}

#[test]
fn task2_frb_scrub_video_location_bytes_and_file_atomic_in_place_and_distinct() {
    let ftyp = mp4_box(*b"ftyp", b"qt  \x00\x00\x02\x00qt  ");
    let mut mvhd_body = vec![0_u8, 0, 0, 0];
    let ts_marker = 0xDE82_CAFE_u32;
    mvhd_body.extend_from_slice(&ts_marker.to_be_bytes());
    mvhd_body.extend_from_slice(&ts_marker.to_be_bytes());
    mvhd_body.extend_from_slice(&600_u32.to_be_bytes());
    mvhd_body.extend_from_slice(&1200_u32.to_be_bytes());
    let mvhd = mp4_box(*b"mvhd", &mvhd_body);

    let udta = mp4_box(
        *b"udta",
        &[
            mp4_box(*b"\xA9xyz", b"+47.3769+008.5417/"),
            mp4_box(*b"loci", b"\0\0\0\0ZURICH_LOCI"),
            mp4_box(*b"GPS ", b"GPS_RAW_TAG"),
            mp4_box(*b"\xA9nam", b"Sunset_Roll_01"),
            mp4_box(*b"\xA9cmt", b"KEEP_CAPTION_FILMIC"),
        ]
        .concat(),
    );
    let mut keys_body = vec![0_u8, 0, 0, 0, 0, 0, 0, 2];
    let k1 = b"com.apple.quicktime.location.ISO6709";
    let k2 = b"com.apple.quicktime.title";
    keys_body.extend_from_slice(&u32::try_from(8 + k1.len()).expect("len").to_be_bytes());
    keys_body.extend_from_slice(b"mdta");
    keys_body.extend_from_slice(k1);
    keys_body.extend_from_slice(&u32::try_from(8 + k2.len()).expect("len").to_be_bytes());
    keys_body.extend_from_slice(b"mdta");
    keys_body.extend_from_slice(k2);
    let keys = mp4_box(*b"keys", &keys_body);
    let item1 = mp4_box(
        1_u32.to_be_bytes(),
        &mp4_box(*b"data", b"\0\0\0\x01\0\0\0\0+47.3769+008.5417/"),
    );
    let item2 = mp4_box(
        2_u32.to_be_bytes(),
        &mp4_box(*b"data", b"\0\0\0\x01\0\0\0\0KEEP_QT_TITLE"),
    );
    let ilst = mp4_box(*b"ilst", &[item1, item2].concat());
    let hdlr = mp4_box(*b"hdlr", b"\0\0\0\0\0\0\0\0mdta\0\0\0\0\0\0\0\0\0\0\0\0\0");
    let meta = mp4_box(
        *b"meta",
        &[&[0_u8, 0, 0, 0][..], &hdlr, &keys, &ilst].concat(),
    );
    let colr = mp4_box(*b"colr", b"nclx\x00\x09\x00\x12\x00\x09\x80");
    let moov = mp4_box(*b"moov", &[mvhd, colr, udta, meta].concat());
    let mdat = mp4_box(*b"mdat", b"HEVC_VIDEO_PAYLOAD_KEEP");
    let raw = [ftyp, moov, mdat].concat();

    let clean =
        scrub_video_location_for_share(raw.clone()).expect("scrub_video_location_for_share");
    assert_eq!(clean.len(), raw.len());
    for forbidden in [b"47.3769".as_slice(), b"ZURICH_LOCI", b"GPS_RAW_TAG"] {
        assert!(!contains_bytes(&clean, forbidden));
    }
    for kept in [
        ts_marker.to_be_bytes().as_slice(),
        b"nclx\x00\x09\x00\x12\x00\x09\x80",
        b"Sunset_Roll_01",
        b"KEEP_CAPTION_FILMIC",
        b"KEEP_QT_TITLE",
        b"HEVC_VIDEO_PAYLOAD_KEEP",
    ] {
        assert!(contains_bytes(&clean, kept));
    }

    let tmp_dir = tempfile::tempdir().expect("tempdir");
    let src = tmp_dir.path().join("clip.mp4");
    let dst = tmp_dir.path().join("out.mp4");
    std::fs::write(&src, &raw).expect("write src");
    scrub_video_location_file_for_share(
        src.to_string_lossy().into_owned(),
        dst.to_string_lossy().into_owned(),
    )
    .expect("distinct output scrub");
    assert_eq!(std::fs::read(&dst).expect("read dst"), clean);
    assert_eq!(std::fs::read(&src).expect("read src"), raw);

    scrub_video_location_file_for_share(
        src.to_string_lossy().into_owned(),
        src.to_string_lossy().into_owned(),
    )
    .expect("in-place atomic scrub");
    assert_eq!(std::fs::read(&src).expect("read in-place"), clean);
}

fn verify_encoded_photo_location_strip(label: &str, bytes: Vec<u8>) {
    assert!(
        img_meta::inspect_exif(&bytes).gps.is_some(),
        "{label}: pre-scrub GPSInfoIFD must exist"
    );
    assert!(
        extract_gps_from_photo_xmp(&bytes).is_some(),
        "{label}: pre-scrub XMP GPS must exist"
    );
    let clean = strip_photo_location_for_share(bytes).expect("strip photo location");
    assert!(
        img_meta::inspect_exif(&clean).gps.is_none(),
        "{label}: GPSInfoIFD must be stripped"
    );
    assert!(
        extract_gps_from_photo_xmp(&clean).is_none(),
        "{label}: XMP GPS must be stripped"
    );
    assert!(
        !contains_bytes(&clean, b"47.3769"),
        "{label}: raw latitude leaked"
    );
    let exif = extract_source_photo_exif(&clean, &FilmRecipe::default());
    assert_eq!(exif.make, "Fujifilm", "{label}: Make");
    assert_eq!(exif.model, "X100VI", "{label}: Model");
    assert_eq!(exif.lens_model, "23mm f/2.0", "{label}: LensModel");
    assert_eq!(exif.iso_speed, 640, "{label}: ISO");
    assert_eq!(
        exif.date_time_original.as_deref(),
        Some("2025:07:19 14:30:45"),
        "{label}: DateTimeOriginal"
    );
    assert_eq!(
        extract_photo_user_caption(clean.clone()).as_deref(),
        Some("Afternoon Tram"),
        "{label}: UserCaption"
    );
    let parsed_recipe = extract_recipe_from_photo_xmp(&clean).expect("recipe survived");
    assert_eq!(parsed_recipe.name, "Zurich Street", "{label}: RecipeName");
    assert!((parsed_recipe.contrast - 1.18).abs() < 1e-4);

    if label == "uhdr_jpeg" {
        assert!(jpeg_has_iso21496_gain_map(&clean));
    }
    if matches!(label, "jpeg" | "uhdr_jpeg") {
        assert!(img_codecs::extract_jpeg_icc_profile(&clean).is_some());
        assert!(image::load_from_memory(&clean).is_ok());
    } else if label == "webp" {
        assert!(img_codecs::extract_webp_icc_profile(&clean).is_some());
        assert!(image::load_from_memory(&clean).is_ok());
    } else if label == "png" {
        assert!(img_codecs::extract_png_icc_profile(&clean).is_some());
        assert!(image::load_from_memory(&clean).is_ok());
    }
}

fn verify_dng_and_xmp_location_strip(
    recipe: FilmRecipe,
    gps: GpsCoordinates,
    ts: CaptureTimestamp,
) {
    let raw_cfa: Vec<u8> = (0_u16
        ..u16::try_from(TEST_IMG_DIM * TEST_IMG_DIM).expect("test image pixels fit u16"))
        .flat_map(|i| (128_u16 + (i * 11) % 3000).to_le_bytes())
        .collect();
    let mut base_dng = Vec::new();
    export_dng_with_options(
        Cursor::new(&mut base_dng),
        &raw_cfa,
        PixelSize {
            width: TEST_IMG_DIM,
            height: TEST_IMG_DIM,
        },
        &DngExportOptions {
            make: Some("Hasselblad".to_owned()),
            model: Some("X2D 100C".to_owned()),
            capture_time: Some(ts),
            gps: Some(gps),
            ..DngExportOptions::default()
        },
    )
    .expect("export dng");
    let stamped_dng = re_stamp_dng_metadata_with_timestamp(
        base_dng,
        recipe,
        Some(FilmStockId::Chrome64),
        Some(gps),
        Some("Studio Negative".to_owned()),
        Some(ts),
    )
    .expect("restamp dng");
    let clean_dng = strip_photo_location_for_share(stamped_dng).expect("strip dng location");
    assert!(img_meta::inspect_exif(&clean_dng).gps.is_none());
    assert!(extract_gps_from_photo_xmp(&clean_dng).is_none());
    assert!(!contains_bytes(&clean_dng, b"47.3769"));
    assert_eq!(
        img_meta::inspect_exif(&clean_dng).make.as_deref(),
        Some("Hasselblad")
    );
    assert_eq!(
        read_capture_timestamp_from_photo_bytes(&clean_dng),
        Some(ts)
    );
    assert_eq!(
        extract_recipe_from_photo_xmp(&clean_dng)
            .expect("dng recipe")
            .name,
        "Zurich Street"
    );
    assert_eq!(
        extract_photo_user_caption(clean_dng.clone()).as_deref(),
        Some("Studio Negative")
    );
    assert!(dng_io::decode_dng_mosaic(&clean_dng).is_ok());

    let dirty_xmp = concat!(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
        "<rdf:Description rdf:about=\"\" xmlns:exif=\"http://ns.adobe.com/exif/1.0/\" ",
        "xmlns:photoshop=\"http://ns.adobe.com/photoshop/1.0/\" ",
        "xmlns:filmic=\"https://filmic.camera/ns/1.0/\" ",
        "exif:GPSLatitude=\"47,22.614N\" exif:GPSLongitude=\"8,32.502E\" ",
        "photoshop:City=\"Zurich\" photoshop:State=\"ZH\" photoshop:Country=\"Switzerland\" ",
        "filmic:GpsIso6709=\"+47.3769+008.5417/\" filmic:RecipeName=\"KeepMe\">",
        "<exif:GPSAltitude>408/1</exif:GPSAltitude>",
        "<photoshop:City>Zurich</photoshop:City>",
        "</rdf:Description></rdf:RDF></x:xmpmeta>"
    );
    let cleaned_xmp = strip_xmp_location_metadata(dirty_xmp);
    for forbidden in [
        "exif:GPSLatitude",
        "exif:GPSLongitude",
        "exif:GPSAltitude",
        "photoshop:City",
        "photoshop:State",
        "photoshop:Country",
        "filmic:GpsIso6709",
        "Zurich",
        "Switzerland",
    ] {
        assert!(!cleaned_xmp.contains(forbidden), "leaked {forbidden}");
    }
    assert!(cleaned_xmp.contains("filmic:RecipeName=\"KeepMe\""));
    assert!(strip_photo_location_for_share(Vec::new()).is_err());
    assert!(strip_photo_location_for_share(b"II+\0\x08\0\0\0\0\0\0\0\0\0\0\0".to_vec()).is_err());
    assert!(strip_photo_location_for_share(b"NOT_AN_IMAGE".to_vec()).is_err());
}

#[test]
fn task3_strip_photo_location_preserves_camera_exif_icc_gainmap_pixels_and_recipe_across_5_formats()
{
    let img = sample_rgb_image();
    let gps = GpsCoordinates::new(TEST_LAT, TEST_LON, Some(TEST_ALT_M)).expect("gps");
    let ts = parse_user_capture_timestamp("2025-07-19 14:30:45".to_owned(), 120).expect("ts");
    let recipe = FilmRecipe {
        name: "Zurich Street".to_owned(),
        contrast: 1.18,
        ..FilmRecipe::default()
    };
    let req = PhotoMetadataRestampRequest {
        make: "Fujifilm".to_owned(),
        model: "X100VI".to_owned(),
        lens_model: "23mm f/2.0".to_owned(),
        shutter_speed_s: 1.0 / 500.0,
        iso: 640,
        focal_length_mm: 23.0,
        focal_length_35mm_equiv: 35,
        aperture_f_number: Some(2.0),
        capture_timestamp: Some(ts),
        gps: Some(gps),
        user_caption: Some("Afternoon Tram".to_owned()),
        recipe: recipe.clone(),
        stock_id: Some(FilmStockId::Chrome64),
    };

    let base_jpeg = encode_jpeg(&img, PHOTO_QUALITY_BALANCED).expect("jpeg");
    let stamped_jpeg =
        re_stamp_encoded_photo_metadata(base_jpeg, req.clone()).expect("restamp jpeg");
    let gm = gainmap_iso::synthesize_display_gain_map_simd(
        &img.pixels,
        img.width,
        img.height,
        gainmap_iso::GainMapGamut::Srgb,
        gainmap_iso::ShoulderHeadroomConfig::with_headroom_stops(1.5),
    )
    .expect("gain map");
    let uhdr_jpeg =
        gainmap_iso::embed_iso21496_in_jpeg(&stamped_jpeg, &gm).expect("embed gain map");
    assert!(jpeg_has_iso21496_gain_map(&uhdr_jpeg));

    let base_webp = encode_webp_lossy(
        &img,
        PHOTO_QUALITY_BALANCED,
        WebpMetadata {
            icc_profile: Some(img_codecs::SRGB_ICC_PROFILE),
            exif_tiff: None,
            xmp: None,
        },
    )
    .expect("webp");
    let stamped_webp =
        re_stamp_encoded_photo_metadata(base_webp, req.clone()).expect("restamp webp");

    let base_png = img_codecs::encode_rgb8_png(
        Rgb8Image {
            pixels: &img.pixels,
            width: img.width,
            height: img.height,
        },
        img_codecs::OutputColorSpace::Srgb,
        &PhotoMetadataPayloads {
            exif_tiff: None,
            xmp_packet: None,
            icc_profile: Some(img_codecs::SRGB_ICC_PROFILE),
        },
    )
    .expect("png");
    let stamped_png = re_stamp_encoded_photo_metadata(base_png, req.clone()).expect("restamp png");

    let base_jxl = encode_rgb8_photo(
        Rgb8Image {
            pixels: &img.pixels,
            width: img.width,
            height: img.height,
        },
        &PhotoEncodeRequest {
            format: PhotoDeliveryFormat::Jxl,
            quality: PHOTO_QUALITY_BALANCED,
            metadata: PhotoMetadataPayloads {
                exif_tiff: None,
                xmp_packet: None,
                icc_profile: Some(img_codecs::SRGB_ICC_PROFILE),
            },
        },
    )
    .expect("jxl");
    let stamped_jxl = re_stamp_encoded_photo_metadata(base_jxl, req).expect("restamp jxl");

    for (label, bytes) in [
        ("jpeg", stamped_jpeg),
        ("uhdr_jpeg", uhdr_jpeg),
        ("webp", stamped_webp),
        ("png", stamped_png),
        ("jxl", stamped_jxl),
    ] {
        verify_encoded_photo_location_strip(label, bytes);
    }
    verify_dng_and_xmp_location_strip(recipe, gps, ts);
}

#[test]
fn task4_re_stamp_dng_metadata_with_timestamp_updates_datetime_and_preserves_cfa_pixels() {
    let raw_cfa: Vec<u8> = (0_u16
        ..u16::try_from(TEST_IMG_DIM * TEST_IMG_DIM).expect("test image pixels fit u16"))
        .flat_map(|i| (200_u16 + (i * 17) % 2048).to_le_bytes())
        .collect();
    let initial_ts =
        parse_user_capture_timestamp("2024-01-15 09:00:00".to_owned(), 0).expect("initial ts");
    let updated_ts =
        parse_user_capture_timestamp("2024-02-29 21:15:30".to_owned(), 480).expect("updated ts");
    let gps = parse_user_gps_coordinates("47°22'35\"N 8°32'53\"E 408m".to_owned()).expect("gps");

    let mut base_dng = Vec::new();
    export_dng_with_options(
        Cursor::new(&mut base_dng),
        &raw_cfa,
        PixelSize {
            width: TEST_IMG_DIM,
            height: TEST_IMG_DIM,
        },
        &DngExportOptions {
            capture_time: Some(initial_ts),
            ..DngExportOptions::default()
        },
    )
    .expect("export dng");
    let orig_decoded = dng_io::decode_dng_mosaic(&base_dng).expect("decode original");
    assert_eq!(
        read_capture_timestamp_from_photo_bytes(&base_dng),
        Some(initial_ts)
    );

    let recipe = FilmRecipe {
        name: "Leap Day Negative".to_owned(),
        ..FilmRecipe::default()
    };
    let stamped = re_stamp_dng_metadata_with_timestamp(
        base_dng,
        recipe.clone(),
        Some(FilmStockId::Tungsten800T),
        Some(gps),
        Some("Midnight Tokyo".to_owned()),
        Some(updated_ts),
    )
    .expect("restamp dng with timestamp");

    assert_eq!(
        read_capture_timestamp_from_photo_bytes(&stamped),
        Some(updated_ts)
    );
    assert_eq!(
        img_meta::inspect_exif(&stamped)
            .timestamp
            .map(|t| (t.unix_epoch_ms, t.utc_offset_minutes)),
        Some((updated_ts.unix_epoch_ms, updated_ts.utc_offset_minutes))
    );
    assert_eq!(updated_ts.exif_datetime(), "2024:02:29 21:15:30");
    assert_eq!(updated_ts.exif_offset(), "+08:00");
    assert!(img_meta::inspect_exif(&stamped).gps.is_some());
    assert_eq!(
        extract_photo_user_caption(stamped.clone()).as_deref(),
        Some("Midnight Tokyo")
    );
    assert_eq!(
        extract_recipe_from_photo_xmp(&stamped)
            .expect("recipe")
            .name,
        "Leap Day Negative"
    );
    let stamped_decoded = dng_io::decode_dng_mosaic(&stamped).expect("decode restamped");
    assert_eq!(stamped_decoded.samples, orig_decoded.samples);

    // Existing `re_stamp_dng_metadata` without timestamp must preserve `updated_ts`!
    let kept_ts = re_stamp_dng_metadata(
        stamped,
        recipe,
        Some(FilmStockId::Chrome64),
        None,
        Some("Updated Caption".to_owned()),
    )
    .expect("restamp without timestamp");
    assert_eq!(
        read_capture_timestamp_from_photo_bytes(&kept_ts),
        Some(updated_ts)
    );
    assert!(img_meta::inspect_exif(&kept_ts).gps.is_none());
}

fn build_dense_extended_xmp_recipe() -> FilmRecipe {
    let mut dense = FilmRecipe {
        name: "Dense 48-Heal Mask Recipe".to_owned(),
        description: "Dense local masks and healing notes ".repeat(2_200),
        ..FilmRecipe::default()
    };
    dense.spot_heals = (0..MAX_SPOT_HEAL_STROKES)
        .map(|i| {
            let fi = f32::from(u8::try_from(i).unwrap_or(0));
            let fy = f32::from(u8::try_from(i % 8).unwrap_or(0));
            SpotHealStroke {
                start_x: 0.05 + fi * 0.015,
                start_y: 0.1 + fy * 0.08,
                end_x: 0.08 + fi * 0.015,
                end_y: 0.12 + fy * 0.08,
                radius: 0.02,
                feather: 0.5,
                source_dx: 0.03,
                source_dy: -0.02,
                opacity: 0.9,
                ..SpotHealStroke::default()
            }
        })
        .collect();
    dense.local_layers = (0..MAX_LOCAL_ADJUSTMENT_LAYERS)
        .map(|i| {
            let fi = f32::from(u8::try_from(i).unwrap_or(0));
            LocalAdjustmentLayer {
                center_x: 0.1 + fi * 0.09,
                center_y: 0.5,
                exposure_ev: 0.25,
                ..LocalAdjustmentLayer::default()
            }
        })
        .collect();
    dense.sanitize();
    dense
}

fn verify_fast_jpeg_extended_xmp(
    img: &RgbBuffer,
    dense: &FilmRecipe,
    gps: GpsCoordinates,
    ts: CaptureTimestamp,
) {
    let exif_tiff = filmic_engine::capture::exif_xmp::build_exif_tiff_body(
        &PhotoExifMetadata::default(),
        Some(ts),
    )
    .expect("exif");
    let dense_xmp = filmic_engine::capture::exif_xmp::build_recipe_xmp_packet_with_metadata(
        dense,
        Some(FilmStockId::Chrome64),
        Some(&gps),
        Some("FastJpeg Extended"),
    )
    .expect("dense xmp");
    let fast_encoded = encode_rgb8_photo(
        Rgb8Image {
            pixels: &img.pixels,
            width: img.width,
            height: img.height,
        },
        &PhotoEncodeRequest {
            format: PhotoDeliveryFormat::Jpeg,
            quality: PHOTO_QUALITY_BALANCED,
            metadata: PhotoMetadataPayloads {
                exif_tiff: Some(&exif_tiff),
                xmp_packet: Some(dense_xmp.as_bytes()),
                icc_profile: Some(img_codecs::SRGB_ICC_PROFILE),
            },
        },
    )
    .expect("fast_jpeg encode with ExtendedXMP");
    assert!(contains_bytes(&fast_encoded, XMP_EXT_APP1_HEADER));
    assert!(image::load_from_memory(&fast_encoded).is_ok());
    assert_eq!(
        extract_recipe_from_photo_xmp(&fast_encoded)
            .expect("extract fast_jpeg dense recipe")
            .spot_heals
            .len(),
        MAX_SPOT_HEAL_STROKES
    );
}

#[test]
fn task5_jpeg_extended_xmp_over_64kib_round_trips_dense_recipe_across_fast_jpeg_and_restamp() {
    let img = sample_rgb_image();
    let gps = GpsCoordinates::new(TEST_LAT, TEST_LON, Some(TEST_ALT_M)).expect("gps");
    let ts = CaptureTimestamp::new(1_760_000_000_000, 60);
    let dense = build_dense_extended_xmp_recipe();

    let xmp_len = filmic_engine::capture::exif_xmp::build_recipe_xmp_packet_with_metadata(
        &dense,
        Some(FilmStockId::Chrome64),
        Some(&gps),
        Some("Extended Caption"),
    )
    .expect("build dense xmp")
    .len();
    assert!(xmp_len > img_codecs::MAX_STANDARD_JPEG_XMP_BYTES);

    let base_jpeg = encode_jpeg(&img, PHOTO_QUALITY_BALANCED).expect("base jpeg");
    let restamped = re_stamp_encoded_photo_metadata(
        base_jpeg,
        PhotoMetadataRestampRequest {
            make: "Filmic".to_owned(),
            model: "Studio".to_owned(),
            lens_model: "35mm".to_owned(),
            shutter_speed_s: 1.0 / 125.0,
            iso: 400,
            focal_length_mm: 35.0,
            focal_length_35mm_equiv: 35,
            aperture_f_number: Some(2.0),
            capture_timestamp: Some(ts),
            gps: Some(gps),
            user_caption: Some("Extended Caption".to_owned()),
            recipe: dense.clone(),
            stock_id: Some(FilmStockId::Chrome64),
        },
    )
    .expect("restamp >64KiB ExtendedXMP jpeg");
    assert!(contains_bytes(&restamped, XMP_APP1_HEADER));
    assert!(contains_bytes(&restamped, XMP_EXT_APP1_HEADER));
    assert!(image::load_from_memory(&restamped).is_ok());

    let extracted = extract_recipe_from_photo_xmp(&restamped).expect("extract dense recipe");
    assert_eq!(extracted.name, dense.name);
    assert_eq!(extracted.spot_heals.len(), MAX_SPOT_HEAL_STROKES);
    assert_eq!(extracted.local_layers.len(), MAX_LOCAL_ADJUSTMENT_LAYERS);
    assert_eq!(
        extract_gps_from_photo_xmp(&restamped),
        Some(GpsCoordinates {
            timestamp_utc_unix_s: None,
            ..gps
        })
    );
    assert_eq!(
        extract_photo_user_caption(restamped.clone()).as_deref(),
        Some("Extended Caption")
    );

    let loc_stripped =
        strip_photo_location_for_share(restamped.clone()).expect("strip location on ExtendedXMP");
    assert!(extract_gps_from_photo_xmp(&loc_stripped).is_none());
    assert!(img_meta::inspect_exif(&loc_stripped).gps.is_none());
    assert_eq!(
        extract_recipe_from_photo_xmp(&loc_stripped)
            .expect("dense recipe survived location strip")
            .spot_heals
            .len(),
        MAX_SPOT_HEAL_STROKES
    );

    let shrunk = re_stamp_encoded_photo_metadata(
        restamped,
        PhotoMetadataRestampRequest {
            make: "Filmic".to_owned(),
            model: "Studio".to_owned(),
            lens_model: "35mm".to_owned(),
            shutter_speed_s: 1.0 / 125.0,
            iso: 400,
            focal_length_mm: 35.0,
            focal_length_35mm_equiv: 35,
            aperture_f_number: Some(2.0),
            capture_timestamp: Some(ts),
            gps: None,
            user_caption: None,
            recipe: FilmRecipe {
                name: "Compact Followup".to_owned(),
                ..FilmRecipe::default()
            },
            stock_id: Some(FilmStockId::Standard),
        },
    )
    .expect("shrink restamp");
    assert!(!contains_bytes(&shrunk, XMP_EXT_APP1_HEADER));
    assert_eq!(
        extract_recipe_from_photo_xmp(&shrunk)
            .expect("compact")
            .name,
        "Compact Followup"
    );

    verify_fast_jpeg_extended_xmp(&img, &dense, gps, ts);
}

#[test]
fn task6_custom_cube_lut_identity_emitted_and_extracted_in_xmp_and_omitted_for_builtin_stocks() {
    let cube_text = concat!(
        "TITLE \"Warm Print 2383\"\n",
        "LUT_3D_SIZE 2\n",
        "0.02 0.01 0.00\n",
        "0.95 0.02 0.01\n",
        "0.01 0.96 0.02\n",
        "0.98 0.97 0.03\n",
        "0.02 0.03 0.94\n",
        "0.97 0.04 0.96\n",
        "0.03 0.98 0.95\n",
        "0.99 0.99 0.98\n"
    );
    let parsed_cube = CubeLut3D::parse(cube_text).expect("parse cube");
    let active_lut = ActiveCustomLut::from_cube_lut(&parsed_cube);
    assert_eq!(active_lut.title.as_deref(), Some("Warm Print 2383"));
    assert_eq!(active_lut.blake3_hex.len(), 64);
    assert!(
        active_lut
            .blake3_hex
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    );

    let img = sample_rgb_image();
    let base_jpeg = encode_jpeg(&img, PHOTO_QUALITY_BALANCED).expect("jpeg");
    let base_webp =
        encode_webp_lossy(&img, PHOTO_QUALITY_BALANCED, WebpMetadata::default()).expect("webp");
    let req = PhotoMetadataRestampRequest {
        make: "Filmic".to_owned(),
        model: "Studio".to_owned(),
        lens_model: "35mm".to_owned(),
        shutter_speed_s: 1.0 / 125.0,
        iso: 200,
        focal_length_mm: 35.0,
        focal_length_35mm_equiv: 35,
        aperture_f_number: Some(2.0),
        capture_timestamp: None,
        gps: None,
        user_caption: None,
        recipe: FilmRecipe::default(),
        stock_id: Some(FilmStockId::Chrome64),
    };

    // With scoped custom LUT active -> both title and BLAKE3 round-trip across JPEG & WebP!
    with_scoped_custom_lut(Some(&active_lut), || {
        for raw in [base_jpeg.clone(), base_webp.clone()] {
            let stamped =
                re_stamp_encoded_photo_metadata(raw, req.clone()).expect("restamp with lut");
            let id = extract_custom_lut_identity_from_photo_xmp(&stamped)
                .expect("custom lut identity in xmp");
            assert_eq!(id.title.as_deref(), Some("Warm Print 2383"));
            assert_eq!(id.blake3_hex, active_lut.blake3_hex);
        }
    });

    // Title-less custom LUT -> title is None, BLAKE3 still present.
    let untitled_cube =
        CubeLut3D::parse("LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n")
            .expect("untitled cube");
    let untitled_lut = ActiveCustomLut::from_cube_lut(&untitled_cube);
    assert!(untitled_lut.title.is_none());
    assert_eq!(untitled_lut.blake3_hex.len(), 64);
    with_scoped_custom_lut(Some(&untitled_lut), || {
        let stamped = re_stamp_encoded_photo_metadata(base_jpeg.clone(), req.clone())
            .expect("restamp untitled");
        let id =
            extract_custom_lut_identity_from_photo_xmp(&stamped).expect("untitled lut identity");
        assert!(id.title.is_none());
        assert_eq!(id.blake3_hex, untitled_lut.blake3_hex);
    });

    // Without any active custom LUT (only built-in stock) -> no CustomLut attributes in XMP.
    let builtin_only =
        re_stamp_encoded_photo_metadata(base_jpeg, req).expect("restamp builtin stock");
    assert!(extract_custom_lut_identity_from_photo_xmp(&builtin_only).is_none());
}

#[test]
fn task7_portrait_120x160_live_scope_parade_has_zero_vertical_striping_gaps() {
    let mut rgb = Vec::with_capacity((PORTRAIT_W as usize) * (PORTRAIT_H as usize) * RGB_CHANNELS);
    for y in 0..PORTRAIT_H {
        for x in 0..PORTRAIT_W {
            let r = u8::try_from(32 + (x * 190) / PORTRAIT_W).unwrap_or(MID_GRAY_U8);
            let g = u8::try_from(48 + (y * 170) / PORTRAIT_H).unwrap_or(MID_GRAY_U8);
            let b = u8::try_from(64 + ((x + y) * 150) / (PORTRAIT_W + PORTRAIT_H))
                .unwrap_or(MID_GRAY_U8);
            rgb.extend_from_slice(&[r, g, b]);
        }
    }
    let scopes =
        compute_frame_scopes_downscaled(&rgb, PORTRAIT_W, PORTRAIT_H, LIVE_PREVIEW_SCOPE_MAX_DIM);
    assert_eq!(
        scopes.rgb_parade_bins.len(),
        RGB_PARADE_LANE_COUNT * RGB_PARADE_PLANE_BINS
    );
    for lane in 0..RGB_PARADE_LANE_COUNT {
        for col in 0..RGB_PARADE_COLS {
            let start = lane * RGB_PARADE_PLANE_BINS + col * RGB_PARADE_ROWS;
            let energy: f32 = scopes.rgb_parade_bins[start..start + RGB_PARADE_ROWS]
                .iter()
                .copied()
                .sum();
            assert!(
                energy > 0.0,
                "portrait 120x160 live scope RGB parade lane {lane} col {col} has vertical gap!"
            );
        }
    }
}
