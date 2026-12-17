//! Gate R behavioral tests for Tasks 3–7:
//! - EXIF GPS `GPSTimeStamp` (`0x0007`) & `GPSDateStamp` (`0x001D`) + DNG `GPSInfoIFD` (`0x8825`)
//! - Darkroom cached `&[]` export metadata preservation, `is_plain_8bit_p3`, `SubSecTimeOriginal`,
//!   `filmic:UserCaption`, and `re_stamp_encoded_photo_metadata` true-exposure preservation
//! - `DigitalZoomRatio` (`0xA404`), ISO > 65535 `REI` (`0x8832`), extended standard EXIF tags,
//!   and `PixelXDimension` / `PixelYDimension`
//! - PNG `iTXt` XMP extraction + lossless PNG re-stamp + multi-box JXL XMP extraction
//! - `FilmRecipe::extract_film_sim()` `SSoT` reset + `"Filmic"` default author

use filmic_engine::{
    api::{
        capture::{
            PhotoMetadataRestampRequest, re_stamp_dng_metadata, re_stamp_encoded_photo_metadata,
        },
        develop_encoded_image_bytes_with_format,
        framing_and_limits::render_framed_photo,
    },
    capture::{
        develop::encode_finished_photo,
        exif_xmp::{
            CaptureTimestamp, DEFAULT_EXIF_IDENTITY, PhotoEmbedMetadata, PhotoExifMetadata,
            build_recipe_xmp_packet_with_metadata, extract_capture_timestamp_from_photo,
            extract_gps_from_photo_xmp, extract_recipe_from_photo_xmp,
            extract_user_caption_from_photo_xmp, parse_jpeg_exif_metadata,
        },
        gps::GpsCoordinates,
        header_inspect::inspect_photo_exif_bytes,
        photo_frame::{PhotoFrameSpec, PhotoFrameStyle},
    },
    color_science::{OutputColorSpace, photo_encoder::PhotoDeliveryFormat},
    optics::{AnamorphicDesqueeze, FramingAspectRatio, FramingMaskOpacity},
    pipeline::{
        RgbBuffer,
        dng::{DngExportOptions, export_dng_with_options},
    },
    presets::FilmStockId,
    preview_buffer::{ActiveEditCropGuard, decode_or_reuse_cached_photo},
    recipe::{FilmRecipe, FocusPeakingColor},
};

const TEST_W: u32 = 32;
const TEST_H: u32 = 24;
const TEST_QUALITY: u8 = 92;
const ZURICH_LAT: f64 = 47.376_912;
const ZURICH_LON: f64 = 8.541_734;
const ZURICH_ALT_M: f64 = 408.2;
// 2026-07-15 14:25:36 UTC
const ZURICH_GPS_UNIX_S: u64 = 1_784_125_536;
// 2026-07-15 16:25:36.789 +02:00
const CAPTURE_UNIX_MS: i64 = 1_784_125_536_789;
const CAPTURE_OFFSET_MIN: i16 = 120;

fn sample_rgb(width: u32, height: u32) -> RgbBuffer {
    let mut pixels = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            pixels.push(u8::try_from((x * 7 + 40) % 256).expect("r"));
            pixels.push(u8::try_from((y * 9 + 60) % 256).expect("g"));
            pixels.push(u8::try_from(((x + y) * 5 + 80) % 256).expect("b"));
        }
    }
    RgbBuffer {
        width,
        height,
        pixels,
    }
}

fn rich_camera_exif() -> PhotoExifMetadata {
    PhotoExifMetadata {
        make: "Leica Camera AG".to_string(),
        model: "Q3 43".to_string(),
        exposure_time_num: 1,
        exposure_time_den: 250,
        iso_speed: 1600,
        focal_length_mm: 43.0,
        focal_length_35mm_equiv: 43,
        lens_model: "APO-Summicron 43mm f/2".to_string(),
        orientation: 1,
        gps: Some(
            GpsCoordinates::with_timestamp(
                ZURICH_LAT,
                ZURICH_LON,
                Some(ZURICH_ALT_M),
                Some(ZURICH_GPS_UNIX_S),
            )
            .expect("valid GPS"),
        ),
        f_number: Some((200, 100)),
        max_aperture_f_number: Some((200, 100)),
        date_time_original: Some("2026:07:15 16:25:36".to_string()),
        offset_time_original: Some("+02:00".to_string()),
        subsec_time_original: Some("789".to_string()),
        recommended_exposure_index: None,
        digital_zoom_ratio: None,
        exposure_bias_ev: Some((-2, 3)),
        white_balance: Some(1),
        lens_make: Some("Leica".to_string()),
        lens_specification: Some([(43, 1), (43, 1), (20, 10), (20, 10)]),
        flash: Some(16),
        metering_mode: Some(5),
        exposure_program: Some(3),
        exposure_mode: Some(1),
        pixel_x_dimension: Some(TEST_W),
        pixel_y_dimension: Some(TEST_H),
    }
}

#[test]
fn jpeg_exif_emits_gps_utc_timestamp_datestamp_high_iso_rei_and_extended_tags() {
    let mut exif = rich_camera_exif();
    exif.iso_speed = u16::MAX;
    exif.recommended_exposure_index = Some(102_400);
    exif.apply_digital_crop(2.0);
    assert!((exif.focal_length_mm - 43.0).abs() < 1.0e-4);
    assert_eq!(exif.focal_length_35mm_equiv, 86);
    assert_eq!(exif.digital_zoom_ratio, Some((2_000, 1_000)));
    // Compounding a second crop multiplies the ratio without touching physical focal length.
    exif.apply_digital_crop(1.5);
    assert!((exif.focal_length_mm - 43.0).abs() < 1.0e-4);
    assert_eq!(exif.focal_length_35mm_equiv, 129);
    assert_eq!(exif.digital_zoom_ratio, Some((3_000, 1_000)));

    let recipe = FilmRecipe::default();
    let img = sample_rgb(TEST_W, TEST_H);
    let embed = PhotoEmbedMetadata {
        exif: &exif,
        capture_time: None,
        recipe: &recipe,
        stock_id: Some(FilmStockId::Chrome64),
        user_caption: Some("Limmat twilight & rain"),
    };
    let jpeg =
        encode_finished_photo(&img, PhotoDeliveryFormat::Jpeg, TEST_QUALITY, &embed).expect("jpg");

    // Verify GPS UTC timestamp/datestamp & high-ISO REI via kamadak-exif.
    let kamadak = exif::Reader::new()
        .read_from_container(&mut std::io::Cursor::new(&jpeg))
        .expect("kamadak-exif parse");
    assert!(
        kamadak
            .get_field(exif::Tag::GPSTimeStamp, exif::In::PRIMARY)
            .is_some(),
        "GPSTimeStamp (0x0007) must be emitted"
    );
    let date_field = kamadak
        .get_field(exif::Tag::GPSDateStamp, exif::In::PRIMARY)
        .expect("GPSDateStamp (0x001D) must be emitted");
    assert!(
        date_field
            .display_value()
            .to_string()
            .contains("2026-07-15")
    );
    assert_eq!(
        kamadak
            .get_field(exif::Tag::SensitivityType, exif::In::PRIMARY)
            .and_then(|f| f.value.get_uint(0)),
        Some(2)
    );
    assert_eq!(
        kamadak
            .get_field(exif::Tag::RecommendedExposureIndex, exif::In::PRIMARY)
            .and_then(|f| f.value.get_uint(0)),
        Some(102_400)
    );

    // Round-trip through Filmic's parser + single-pass header inspector.
    let parsed = parse_jpeg_exif_metadata(&jpeg).expect("roundtrip parse");
    assert_eq!(parsed.iso_speed, u16::MAX);
    assert_eq!(parsed.recommended_exposure_index, Some(102_400));
    assert_eq!(parsed.subsec_time_original.as_deref(), Some("789"));
    assert_eq!(parsed.digital_zoom_ratio, Some((3_000, 1_000)));
    assert_eq!(parsed.exposure_bias_ev, Some((-2, 3)));
    assert_eq!(parsed.white_balance, Some(1));
    assert_eq!(parsed.lens_make.as_deref(), Some("Leica"));
    assert_eq!(
        parsed.lens_specification,
        Some([(43, 1), (43, 1), (20, 10), (20, 10)])
    );
    assert_eq!(parsed.flash, Some(16));
    assert_eq!(parsed.metering_mode, Some(5));
    assert_eq!(parsed.exposure_program, Some(3));
    assert_eq!(parsed.exposure_mode, Some(1));
    assert_eq!(parsed.pixel_x_dimension, Some(TEST_W));
    assert_eq!(parsed.pixel_y_dimension, Some(TEST_H));
    assert_eq!(
        extract_user_caption_from_photo_xmp(&jpeg).as_deref(),
        Some("Limmat twilight & rain")
    );

    let inspected = inspect_photo_exif_bytes(&jpeg);
    assert_eq!(inspected.iso, Some(102_400));
    assert_eq!(
        inspected.capture_timestamp,
        Some(CaptureTimestamp::new(CAPTURE_UNIX_MS, CAPTURE_OFFSET_MIN))
    );
    let gps = inspected.gps.expect("GPS present");
    assert!((gps.latitude_deg - ZURICH_LAT).abs() < 1.0e-5);
}

#[test]
fn restamp_encoded_photo_metadata_preserves_true_exposure_iso_subsec_and_extended_exif() {
    let exif = rich_camera_exif();
    let base_recipe = FilmRecipe {
        iso: 400,
        exposure_time_ns: 16_666_666,
        ..FilmRecipe::default()
    };
    let img = sample_rgb(TEST_W, TEST_H);
    let source_jpeg = encode_finished_photo(
        &img,
        PhotoDeliveryFormat::Jpeg,
        TEST_QUALITY,
        &PhotoEmbedMetadata {
            exif: &exif,
            capture_time: Some(CaptureTimestamp::new(CAPTURE_UNIX_MS, CAPTURE_OFFSET_MIN)),
            recipe: &base_recipe,
            stock_id: Some(FilmStockId::Standard),
            user_caption: Some("Initial caption"),
        },
    )
    .expect("encode source JPEG");

    // Cross-worker contract: shutter_speed_s <= 0.0 and iso == 0 must preserve existing true EXIF.
    let updated = re_stamp_encoded_photo_metadata(
        source_jpeg.clone(),
        PhotoMetadataRestampRequest {
            make: String::new(),
            model: String::new(),
            lens_model: String::new(),
            shutter_speed_s: 0.0,
            iso: 0,
            focal_length_mm: 0.0,
            focal_length_35mm_equiv: 0,
            aperture_f_number: None,
            capture_timestamp: None,
            gps: exif.gps,
            user_caption: Some("Edited caption only".to_string()),
            recipe: base_recipe.clone(),
            stock_id: Some(FilmStockId::Standard),
        },
    )
    .expect("caption-only restamp");

    let parsed = parse_jpeg_exif_metadata(&updated).expect("parse restamped");
    assert_eq!(
        (parsed.exposure_time_num, parsed.exposure_time_den),
        (1, 250)
    );
    assert_eq!(parsed.iso_speed, 1600);
    assert_eq!(parsed.subsec_time_original.as_deref(), Some("789"));
    assert_eq!(parsed.exposure_bias_ev, Some((-2, 3)));
    assert_eq!(parsed.lens_make.as_deref(), Some("Leica"));
    assert_eq!(parsed.flash, Some(16));
    assert_eq!(parsed.metering_mode, Some(5));
    assert_eq!(parsed.pixel_x_dimension, Some(TEST_W));
    assert_eq!(parsed.pixel_y_dimension, Some(TEST_H));
    assert_eq!(
        extract_user_caption_from_photo_xmp(&updated).as_deref(),
        Some("Edited caption only")
    );

    // Explicit positive shutter/ISO must still overwrite.
    let overwritten = re_stamp_encoded_photo_metadata(
        source_jpeg,
        PhotoMetadataRestampRequest {
            make: String::new(),
            model: String::new(),
            lens_model: String::new(),
            shutter_speed_s: 1.0 / 500.0,
            iso: 3200,
            focal_length_mm: 0.0,
            focal_length_35mm_equiv: 0,
            aperture_f_number: None,
            capture_timestamp: None,
            gps: None,
            user_caption: None,
            recipe: base_recipe,
            stock_id: Some(FilmStockId::Standard),
        },
    )
    .expect("explicit exposure overwrite");
    let parsed_over = parse_jpeg_exif_metadata(&overwritten).expect("parse overwritten");
    assert_eq!(
        (parsed_over.exposure_time_num, parsed_over.exposure_time_den),
        (1, 500)
    );
    assert_eq!(parsed_over.iso_speed, 3200);
}

#[test]
fn cached_darkroom_empty_bytes_export_and_framed_photo_preserve_all_metadata_and_crop_zoom() {
    let exif = rich_camera_exif();
    let p3_recipe = FilmRecipe {
        color_space: OutputColorSpace::DisplayP3,
        ..FilmRecipe::default().for_rgb_input()
    };
    let img = sample_rgb(TEST_W, TEST_H);
    let source_p3_jpeg = encode_finished_photo(
        &img,
        PhotoDeliveryFormat::Jpeg,
        TEST_QUALITY,
        &PhotoEmbedMetadata {
            exif: &exif,
            capture_time: Some(CaptureTimestamp::new(CAPTURE_UNIX_MS, CAPTURE_OFFSET_MIN)),
            recipe: &p3_recipe,
            stock_id: Some(FilmStockId::Vivid400),
            user_caption: Some("Zurich lakeside"),
        },
    )
    .expect("encode P3 source JPEG");

    // Prime the photo cache and confirm plain 8-bit Display P3 + cached metadata detection.
    let cached = decode_or_reuse_cached_photo(&source_p3_jpeg).expect("prime cache");
    assert!(cached.is_plain_8bit_p3);
    assert!(cached.source_exif.is_some());
    assert_eq!(
        cached.capture_time,
        Some(CaptureTimestamp::new(CAPTURE_UNIX_MS, CAPTURE_OFFSET_MIN))
    );
    assert_eq!(cached.user_caption.as_deref(), Some("Zurich lakeside"));

    // Export using the empty-bytes (`&[]`) cached sentinel with 2.0x digital crop.
    let crop_guard = ActiveEditCropGuard::enter(2.0);
    let developed = develop_encoded_image_bytes_with_format(
        Vec::new(),
        p3_recipe.clone(),
        Some(FilmStockId::Chrome64),
        PhotoDeliveryFormat::Jpeg,
        TEST_QUALITY,
    )
    .expect("cached empty-bytes export");
    drop(crop_guard);

    let out_exif = parse_jpeg_exif_metadata(&developed.jpeg_bytes).expect("export EXIF");
    assert_eq!(out_exif.make, "Leica Camera AG");
    assert_eq!(out_exif.model, "Q3 43");
    assert_eq!(out_exif.iso_speed, 1600);
    assert!((out_exif.focal_length_mm - 43.0).abs() < 1.0e-4);
    assert_eq!(out_exif.focal_length_35mm_equiv, 86);
    assert_eq!(out_exif.digital_zoom_ratio, Some((2_000, 1_000)));
    assert_eq!(out_exif.pixel_x_dimension, Some(developed.width));
    assert_eq!(out_exif.pixel_y_dimension, Some(developed.height));
    assert_eq!(
        extract_capture_timestamp_from_photo(&developed.jpeg_bytes),
        Some(CaptureTimestamp::new(CAPTURE_UNIX_MS, CAPTURE_OFFSET_MIN))
    );
    assert_eq!(
        extract_user_caption_from_photo_xmp(&developed.jpeg_bytes).as_deref(),
        Some("Zurich lakeside")
    );

    // Framed photo export must also preserve user caption and stamp framed PixelX/YDimension.
    let framed = render_framed_photo(
        source_p3_jpeg,
        PhotoFrameSpec {
            style: PhotoFrameStyle::GalleryWhite,
            ..PhotoFrameSpec::default()
        },
        p3_recipe,
        Some(FilmStockId::Vivid400),
        PhotoDeliveryFormat::Jpeg,
        TEST_QUALITY,
    )
    .expect("framed photo");
    assert_eq!(
        extract_user_caption_from_photo_xmp(&framed).as_deref(),
        Some("Zurich lakeside")
    );
    let framed_exif = parse_jpeg_exif_metadata(&framed).expect("framed EXIF");
    assert!(framed_exif.pixel_x_dimension.expect("framed width") > TEST_W);
    assert!(framed_exif.pixel_y_dimension.expect("framed height") > TEST_H);
}

fn push_isobmff_box(buf: &mut Vec<u8>, ty: [u8; 4], payload: &[u8]) {
    let len = u32::try_from(8 + payload.len()).expect("box len");
    buf.extend_from_slice(&len.to_be_bytes());
    buf.extend_from_slice(&ty);
    buf.extend_from_slice(payload);
}

fn verify_dng_gps_restamp_and_clear(gps: GpsCoordinates) {
    let raw_samples = vec![512_u16; 16 * 12];
    let raw_le: Vec<u8> = raw_samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut dng_buf = std::io::Cursor::new(Vec::new());
    export_dng_with_options(
        &mut dng_buf,
        &raw_le,
        filmic_engine::capture::transform::PixelSize {
            width: 16,
            height: 12,
        },
        &DngExportOptions::default(),
    )
    .expect("export base DNG");
    let base_dng = dng_buf.into_inner();
    assert!(inspect_photo_exif_bytes(&base_dng).gps.is_none());

    let stamped_dng = re_stamp_dng_metadata(
        base_dng,
        FilmRecipe::default(),
        Some(FilmStockId::Golden200),
        Some(gps),
        Some("DNG note".to_string()),
    )
    .expect("stamp DNG GPS + XMP");
    let dng_exif_gps = img_meta::inspect_exif(&stamped_dng)
        .gps
        .expect("DNG must carry 0x8825 GPSInfoIFD");
    assert!((dng_exif_gps.latitude_deg - ZURICH_LAT).abs() < 1.0e-5);
    assert_eq!(
        extract_user_caption_from_photo_xmp(&stamped_dng).as_deref(),
        Some("DNG note")
    );

    let cleared_dng = re_stamp_dng_metadata(
        stamped_dng,
        FilmRecipe::default(),
        Some(FilmStockId::Golden200),
        None,
        None,
    )
    .expect("clear DNG GPS");
    assert!(
        img_meta::inspect_exif(&cleared_dng).gps.is_none(),
        "re_stamp_dng_metadata(gps = None) must strip 0x8825 GPSInfoIFD"
    );
}

#[test]
fn dng_restamp_writes_and_removes_gps_subifd_and_png_and_multibox_jxl_roundtrip_xmp() {
    let gps = GpsCoordinates::with_timestamp(
        ZURICH_LAT,
        ZURICH_LON,
        Some(ZURICH_ALT_M),
        Some(ZURICH_GPS_UNIX_S),
    )
    .expect("gps");
    verify_dng_gps_restamp_and_clear(gps);

    // 2. PNG iTXt XMP extraction + lossless PNG re-stamp via re_stamp_encoded_photo_metadata.
    let img = sample_rgb(16, 12);
    let recipe = FilmRecipe {
        name: "PNG Test Look".to_string(),
        saturation: 1.25,
        ..FilmRecipe::default()
    };
    let xmp = build_recipe_xmp_packet_with_metadata(
        &recipe,
        Some(FilmStockId::ClassicBw),
        Some(&gps),
        Some("PNG caption"),
    )
    .expect("build XMP");
    let png = img_codecs::encode_rgb8_png(
        img_codecs::Rgb8Image {
            pixels: &img.pixels,
            width: img.width,
            height: img.height,
        },
        img_codecs::OutputColorSpace::Srgb,
        &img_codecs::PhotoMetadataPayloads {
            exif_tiff: None,
            xmp_packet: Some(xmp.as_bytes()),
            icc_profile: Some(img_codecs::SRGB_ICC_PROFILE),
        },
    )
    .expect("encode PNG");
    assert_eq!(
        extract_recipe_from_photo_xmp(&png)
            .expect("PNG recipe")
            .name,
        "PNG Test Look"
    );
    assert!(extract_gps_from_photo_xmp(&png).is_some());
    assert_eq!(
        extract_user_caption_from_photo_xmp(&png).as_deref(),
        Some("PNG caption")
    );

    let restamped_png = re_stamp_encoded_photo_metadata(
        png,
        PhotoMetadataRestampRequest {
            make: "Filmic".to_string(),
            model: "PngBody".to_string(),
            lens_model: "35mm".to_string(),
            shutter_speed_s: 1.0 / 125.0,
            iso: 800,
            focal_length_mm: 35.0,
            focal_length_35mm_equiv: 35,
            aperture_f_number: Some(2.0),
            capture_timestamp: Some(CaptureTimestamp::new(CAPTURE_UNIX_MS, CAPTURE_OFFSET_MIN)),
            gps: Some(gps),
            user_caption: Some("PNG restamped caption".to_string()),
            recipe: recipe.clone(),
            stock_id: Some(FilmStockId::ClassicBw),
        },
    )
    .expect("PNG lossless restamp");
    assert_eq!(
        extract_user_caption_from_photo_xmp(&restamped_png).as_deref(),
        Some("PNG restamped caption")
    );
    assert_eq!(inspect_photo_exif_bytes(&restamped_png).iso, Some(800));

    // 3. Multi-box JXL container where Filmic XMP lives in the SECOND `xml ` box.
    let mut multi_jxl = Vec::new();
    multi_jxl.extend_from_slice(&img_codecs::JXL_CONTAINER_SIGNATURE);
    push_isobmff_box(&mut multi_jxl, *b"ftyp", b"jxl \0\0\0\0jxl ");
    push_isobmff_box(
        &mut multi_jxl,
        *b"xml ",
        b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF/></x:xmpmeta>",
    );
    push_isobmff_box(&mut multi_jxl, *b"xml ", xmp.as_bytes());
    assert_eq!(
        extract_recipe_from_photo_xmp(&multi_jxl)
            .expect("second JXL xml box recipe")
            .name,
        "PNG Test Look"
    );
    assert!(extract_gps_from_photo_xmp(&multi_jxl).is_some());
    assert_eq!(
        extract_user_caption_from_photo_xmp(&multi_jxl).as_deref(),
        Some("PNG caption")
    );
}

#[test]
fn extract_film_sim_resets_per_shot_hardware_and_framing_fields_and_default_author_is_filmic() {
    let defaults = FilmRecipe::default();
    assert_eq!(defaults.author, DEFAULT_EXIF_IDENTITY);

    let custom = FilmRecipe {
        iso: 6400,
        exposure_time_ns: 2_000_000,
        framing_mask: FramingAspectRatio::Ratio16x9,
        framing_mask_mode: FramingMaskOpacity::LinesOnly,
        desqueeze_ratio: AnamorphicDesqueeze::Desqueeze1_33x,
        peaking_color: FocusPeakingColor::Green,
        time: 42.5,
        saturation: 1.35,
        grain_amount: 0.4,
        ..defaults.clone()
    };
    let extracted = custom.extract_film_sim();
    assert_eq!(extracted.iso, defaults.iso);
    assert_eq!(extracted.exposure_time_ns, defaults.exposure_time_ns);
    assert_eq!(extracted.framing_mask, defaults.framing_mask);
    assert_eq!(extracted.framing_mask_mode, defaults.framing_mask_mode);
    assert_eq!(extracted.desqueeze_ratio, defaults.desqueeze_ratio);
    assert_eq!(extracted.peaking_color, defaults.peaking_color);
    assert!((extracted.time - defaults.time).abs() <= f32::EPSILON);
    // Creative look parameters remain intact.
    assert!((extracted.saturation - 1.35).abs() < 1.0e-5);
    assert!((extracted.grain_amount - 0.4).abs() < 1.0e-5);
}
