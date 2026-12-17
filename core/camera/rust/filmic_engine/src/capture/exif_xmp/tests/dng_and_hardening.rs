use std::{fs::File, io::BufWriter};

use super::*;

fn build_big_endian_minimal_dng_8x8() -> (Vec<u8>, usize, usize) {
    const W: u32 = 8;
    const H: u32 = 8;
    const PIXELS: usize = (W as usize) * (H as usize);
    const STRIP_BYTES: usize = PIXELS * 2;
    const ENTRY_COUNT: u16 = 13;

    let ifd0_offset = 8_u32;
    let ifd0_table_bytes = 2 + usize::from(ENTRY_COUNT) * IFD_ENTRY_BYTES + 4;
    let strip_offset = u32::try_from(8 + ifd0_table_bytes).expect("fits u32");

    let mut dng = Vec::new();
    dng.extend_from_slice(crate::constants::TIFF_BE_HEADER);
    dng.extend_from_slice(&ifd0_offset.to_be_bytes());
    dng.extend_from_slice(&ENTRY_COUNT.to_be_bytes());

    let push_be_entry = |buf: &mut Vec<u8>, tag: u16, ty: u16, count: u32, val_4: [u8; 4]| {
        buf.extend_from_slice(&tag.to_be_bytes());
        buf.extend_from_slice(&ty.to_be_bytes());
        buf.extend_from_slice(&count.to_be_bytes());
        buf.extend_from_slice(&val_4);
    };
    let be_short = |v: u16| -> [u8; 4] {
        let [hi, lo] = v.to_be_bytes();
        [hi, lo, 0, 0]
    };

    push_be_entry(&mut dng, 0x00FE, 4, 1, 0_u32.to_be_bytes());
    push_be_entry(&mut dng, 0x0100, 4, 1, W.to_be_bytes());
    push_be_entry(&mut dng, 0x0101, 4, 1, H.to_be_bytes());
    push_be_entry(&mut dng, 0x0102, 3, 1, be_short(16));
    push_be_entry(&mut dng, 0x0103, 3, 1, be_short(1));
    push_be_entry(&mut dng, 0x0106, 3, 1, be_short(32_803));
    push_be_entry(&mut dng, 0x0111, 4, 1, strip_offset.to_be_bytes());
    push_be_entry(&mut dng, 0x0115, 3, 1, be_short(1));
    push_be_entry(&mut dng, 0x0116, 4, 1, H.to_be_bytes());
    push_be_entry(
        &mut dng,
        0x0117,
        4,
        1,
        u32::try_from(STRIP_BYTES).unwrap().to_be_bytes(),
    );
    push_be_entry(&mut dng, 0x828D, 3, 2, [0, 2, 0, 2]);
    push_be_entry(&mut dng, 0x828E, 1, 4, [0, 1, 1, 2]);
    push_be_entry(&mut dng, 0xC612, 1, 4, [1, 4, 0, 0]);
    dng.extend_from_slice(&0_u32.to_be_bytes());

    let strip_start = dng.len();
    assert_eq!(strip_start, usize::try_from(strip_offset).unwrap());
    for idx in 0..PIXELS {
        let sample = u16::try_from((idx * 513) & 0xFFFF).unwrap();
        dng.extend_from_slice(&sample.to_be_bytes());
    }
    (dng, strip_start, STRIP_BYTES)
}

#[test]
fn dng_xmp_roundtrip_le_be_deflate_zero_pixel_move_and_clean_gallery_tags() {
    use crate::pipeline::dng_inspect::inspect_dng_bytes;

    let mut recipe = custom_test_recipe();
    recipe.name = "Kyoto Twilight & Rain <800T>".to_string();
    recipe.description =
        "Tungsten night study with \"neon\" reflections & wet asphalt.".to_string();

    let xmp_xml = build_recipe_xmp_packet(&recipe, Some(FilmStockId::Tungsten800T))
        .expect("build_recipe_xmp_packet");
    assert!(xmp_xml.contains("filmic:RecipeName=\"Kyoto Twilight &amp; Rain &lt;800T&gt;\""));
    assert!(xmp_xml.contains(
        "filmic:Explanation=\"Tungsten night study with &quot;neon&quot; reflections &amp; wet asphalt.\""
    ));
    assert!(
        !xmp_xml.contains("dc:description") && !xmp_xml.contains("ImageDescription"),
        "XMP packet must never emit dc:description or ImageDescription gallery captions"
    );

    let size = PixelSize {
        width: TEST_W,
        height: TEST_H,
    };
    let le_samples: Vec<u8> = (0u16..)
        .take(usize::try_from(size.pixel_count()).expect("fits"))
        .flat_map(|idx| idx.wrapping_mul(SAMPLE_STEP).to_le_bytes())
        .collect();
    let mut le_deflate_dng = Vec::new();
    export_dng_with_options(
        std::io::Cursor::new(&mut le_deflate_dng),
        &le_samples,
        size,
        &DngExportOptions {
            cfa: BayerCfa::Rggb,
            xmp_packet: Some(xmp_xml.as_bytes().to_vec()),
            ..DngExportOptions::default()
        },
    )
    .expect("export Deflate DNG with TAG_XMP");
    let mut kamadak_cursor = std::io::Cursor::new(&le_deflate_dng);
    let parsed_tiff = exif::Reader::new()
        .read_from_container(&mut kamadak_cursor)
        .expect("kamadak-exif must parse Deflate DNG with TAG_XMP");
    assert!(
        parsed_tiff
            .get_field(exif::Tag::ImageDescription, exif::In::PRIMARY)
            .is_none(),
        "DNG IFD0 must omit ImageDescription (0x010E)"
    );
    assert_eq!(
        extract_recipe_from_photo_xmp(&le_deflate_dng).expect("extract LE Deflate DNG XMP"),
        recipe
    );
    let report = inspect_dng_bytes(&le_deflate_dng).expect("inspect_dng_bytes on Deflate DNG");
    assert_eq!(
        report.embedded_recipe_name.as_deref(),
        Some(recipe.name.as_str())
    );
    assert!(report.ifd_tags.iter().any(|t| t.tag_hex == TAG_XMP));

    let (be_dng, strip_start, strip_len) = build_big_endian_minimal_dng_8x8();
    let original_pixels = be_dng[strip_start..strip_start + strip_len].to_vec();
    let be_updated_1 =
        embed_or_update_dng_xmp(&be_dng, xmp_xml.as_bytes()).expect("BE embed_or_update_dng_xmp");
    assert_eq!(
        &be_updated_1[strip_start..strip_start + strip_len],
        original_pixels.as_slice(),
        "zero-pixel-move updater must leave original pixel strip bytes at exact original offset"
    );
    assert_eq!(
        extract_recipe_from_photo_xmp(&be_updated_1).expect("extract BE DNG XMP"),
        recipe
    );
    let be_updated_2 = embed_or_update_dng_xmp(&be_updated_1, xmp_xml.as_bytes())
        .expect("idempotent re-embed on BE DNG");
    assert_eq!(
        be_updated_2, be_updated_1,
        "re-embedding identical XMP must replace trailing IFD0+XMP block without growing EOF"
    );

    let mut fallback_buf = Vec::new();
    fallback_buf.extend_from_slice(TIFF_LE_HEADER);
    fallback_buf.extend_from_slice(&8_u32.to_le_bytes());
    fallback_buf.extend_from_slice(&0_u16.to_le_bytes());
    fallback_buf.extend_from_slice(&0_u32.to_le_bytes());
    fallback_buf.resize(8192, 0xFF);
    fallback_buf.extend_from_slice(xmp_xml.as_bytes());
    fallback_buf.extend_from_slice(&vec![0xFE_u8; 131_072]);
    assert_eq!(
        extract_recipe_from_photo_xmp(&fallback_buf).expect("bounded fallback XMP scan"),
        recipe
    );
}

#[test]
fn dng_xmp_stamps_capture_file_and_burst_dng_files() {
    use crate::api::capture::merge_and_develop_burst_dng_files;

    let mut recipe = custom_test_recipe();
    recipe.name = "Roll #7 Tungsten Capture".to_string();
    recipe.description = "Initial camera capture note.".to_string();

    let size = PixelSize {
        width: TEST_W,
        height: TEST_H,
    };
    let le_samples: Vec<u8> = (0u16..)
        .take(usize::try_from(size.pixel_count()).expect("fits"))
        .flat_map(|idx| idx.wrapping_mul(SAMPLE_STEP).to_le_bytes())
        .collect();

    let dir = tempfile::tempdir().expect("tempdir");
    let raw_dng_path = dir.path().join("negative.dng");
    export_dng_with_options(
        BufWriter::new(File::create(&raw_dng_path).expect("create negative.dng")),
        &le_samples,
        size,
        &DngExportOptions::default(),
    )
    .expect("write initial untagged negative.dng");
    let out_jpg_path = dir.path().join("out.jpg");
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
    develop_capture_file(
        raw_dng_path.to_str().unwrap().to_owned(),
        out_jpg_path.to_str().unwrap().to_owned(),
        recipe.clone(),
        Some(FilmStockId::Tungsten800T),
        finishing,
        TEST_QUALITY,
    )
    .expect("develop_capture_file initial");
    assert_eq!(
        import_recipe_from_photo_file(&raw_dng_path)
            .expect("negative.dng stamped on initial develop"),
        recipe
    );

    let mut edited_recipe = recipe;
    edited_recipe.name = "Re-developed Darkroom Pass".to_string();
    edited_recipe.description = "Pushed +1 stop in Film Lab.".to_string();
    develop_capture_file(
        raw_dng_path.to_str().unwrap().to_owned(),
        out_jpg_path.to_str().unwrap().to_owned(),
        edited_recipe.clone(),
        Some(FilmStockId::Tungsten800T),
        finishing,
        TEST_QUALITY,
    )
    .expect("develop_capture_file re-develop");
    assert_eq!(
        import_recipe_from_photo_file(&raw_dng_path).expect("negative.dng updated on re-develop"),
        edited_recipe
    );

    let merged_dng_path = dir.path().join("merged.dng");
    let merged_jpg_path = dir.path().join("merged.jpg");
    merge_and_develop_burst_dng_files(
        vec![
            raw_dng_path.to_str().unwrap().to_owned(),
            raw_dng_path.to_str().unwrap().to_owned(),
        ],
        merged_jpg_path.to_str().unwrap().to_owned(),
        Some(merged_dng_path.to_str().unwrap().to_owned()),
        edited_recipe.clone(),
        Some(FilmStockId::Tungsten800T),
        finishing,
        TEST_QUALITY,
    )
    .expect("merge_and_develop_burst_dng_files");
    assert_eq!(
        import_recipe_from_photo_file(&merged_dng_path).expect("merged.dng carries XMP"),
        edited_recipe
    );
}

fn assert_synthetic_raw_dng_stays_untagged_until_developed(recipe: &FilmRecipe) {
    use crate::{
        api::{develop_dng_bytes, export_synthetic_raw_dng, set_active_engine_recipe},
        scopes::SyntheticScenePreset,
    };

    let applied_custom = set_active_engine_recipe(recipe.clone());
    assert_eq!(applied_custom.name, recipe.name);
    let synth_dng = export_synthetic_raw_dng(
        SyntheticScenePreset::NeonNightStreet,
        SYNTH_TEST_W,
        SYNTH_TEST_H,
        SYNTH_TEST_ISO,
        SYNTH_TEST_SHUTTER_S,
        SYNTH_TEST_FOCUS_M,
    )
    .expect("export_synthetic_raw_dng");
    let restored_default = set_active_engine_recipe(FilmRecipe::default());
    assert_eq!(restored_default.name, FilmRecipe::default().name);
    assert!(
        synth_dng.len() < UNCOMPRESSED_SYNTH_RAW_BYTES,
        "pure synthetic sensor DNG (64x48) must stay strictly smaller than uncompressed 16-bit Bayer bytes"
    );
    assert!(
        extract_recipe_from_photo_xmp(&synth_dng).is_err(),
        "export_synthetic_raw_dng must emit a pure ungraded sensor Bayer DNG without recipe XMP"
    );

    let synth_dev = develop_dng_bytes(
        synth_dng.clone(),
        recipe.clone(),
        Some(FilmStockId::Tungsten800T),
        TEST_QUALITY,
    )
    .expect("develop_dng_bytes on synthetic sensor DNG");
    let synth_dev_extracted =
        extract_recipe_from_photo_xmp(synth_dev.dng_bytes.as_deref().expect("developed dng_bytes"))
            .expect("synthetic DNG stamped on develop_dng_bytes");
    assert_eq!(&synth_dev_extracted, recipe);
    assert_eq!(synth_dev_extracted.explanation(), recipe.explanation());

    let xmp_xml =
        build_recipe_xmp_packet(recipe, Some(FilmStockId::Tungsten800T)).expect("build XMP");
    let manually_tagged_synth =
        embed_or_update_dng_xmp(&synth_dng, xmp_xml.as_bytes()).expect("embed_or_update_dng_xmp");
    assert_eq!(
        &extract_recipe_from_photo_xmp(&manually_tagged_synth).expect("extract manual XMP"),
        recipe
    );
}

#[test]
fn dng_xmp_stamps_dng_bytes_bayer_raw_and_synthetic_dng() {
    use crate::api::{develop_bayer_raw_bytes, develop_dng_bytes};

    let mut recipe = custom_test_recipe();
    recipe.name = "Byte Buffer DNG XMP".to_string();
    recipe.description = "In-memory DNG & Bayer RAW XMP roundtrip.".to_string();

    let size = PixelSize {
        width: TEST_W,
        height: TEST_H,
    };
    let le_samples: Vec<u8> = (0u16..)
        .take(usize::try_from(size.pixel_count()).expect("fits"))
        .flat_map(|idx| idx.wrapping_mul(SAMPLE_STEP).to_le_bytes())
        .collect();
    let mut base_dng = Vec::new();
    export_dng_with_options(
        std::io::Cursor::new(&mut base_dng),
        &le_samples,
        size,
        &DngExportOptions::default(),
    )
    .expect("export base DNG");

    let dev_dng_res = develop_dng_bytes(
        base_dng,
        recipe.clone(),
        Some(FilmStockId::Tungsten800T),
        TEST_QUALITY,
    )
    .expect("develop_dng_bytes");
    let dev_dng_extracted =
        extract_recipe_from_photo_xmp(dev_dng_res.dng_bytes.as_deref().expect("dng_bytes"))
            .expect("developed DNG XMP");
    assert_eq!(dev_dng_extracted, recipe);
    assert_eq!(dev_dng_extracted.explanation(), recipe.explanation());

    let dev_bayer_res = develop_bayer_raw_bytes(
        le_samples,
        TEST_W,
        TEST_H,
        recipe.clone(),
        Some(FilmStockId::Tungsten800T),
        TEST_QUALITY,
        true,
    )
    .expect("develop_bayer_raw_bytes with include_dng=true");
    let dev_bayer_extracted =
        extract_recipe_from_photo_xmp(dev_bayer_res.dng_bytes.as_deref().expect("dng_bytes"))
            .expect("developed Bayer RAW DNG XMP");
    assert_eq!(dev_bayer_extracted, recipe);
    assert_eq!(dev_bayer_extracted.explanation(), recipe.explanation());

    assert_synthetic_raw_dng_stays_untagged_until_developed(&recipe);
}

#[test]
fn vendor_app1_xmp_before_filmic_xmp_and_single_pass_entity_unescaper_work() {
    let buf = RgbBuffer {
        width: TEST_W,
        height: TEST_H,
        pixels: vec![112_u8; (TEST_W * TEST_H) as usize * RGB_CHANNELS],
    };
    let raw_jpeg = encode_jpeg(&buf, TEST_QUALITY).expect("encode_jpeg");
    let coords = GpsCoordinates::new(35.6762, 139.6503, Some(40.0)).expect("coords");
    let mut recipe = custom_test_recipe();
    recipe.name = "A&B <\"'quote'\"> &amp;lt; \n\r end".to_string();
    recipe.description = "Line1\nLine2 &amp; <tag>.".to_string();
    let exif = PhotoExifMetadata {
        gps: Some(coords),
        ..PhotoExifMetadata::from_recipe_and_camera(&recipe, None, None)
    };
    let filmic_jpeg =
        embed_jpeg_exif_and_recipe_xmp(&raw_jpeg, &exif, &recipe, Some(FilmStockId::Chrome64))
            .expect("embed filmic EXIF+XMP");

    let vendor_xmp = b"<?xpacket begin=\"\"?><x:xmpmeta><rdf:RDF><rdf:Description hdrgm:Version=\"1.0\"/></rdf:RDF></x:xmpmeta><?xpacket end=\"w\"?>";
    let vendor_seg = wrap_jpeg_app1_segment(XMP_APP1_HEADER, vendor_xmp, "VendorXMP").expect("seg");
    let mut multi_app1_jpeg = Vec::with_capacity(filmic_jpeg.len() + vendor_seg.len());
    multi_app1_jpeg.extend_from_slice(&JPEG_SOI_MARKER);
    multi_app1_jpeg.extend_from_slice(&vendor_seg);
    multi_app1_jpeg.extend_from_slice(&filmic_jpeg[JPEG_SOI_MARKER.len()..]);

    let extracted = extract_recipe_from_photo_xmp(&multi_app1_jpeg)
        .expect("vendor APP1 XMP before Filmic APP1 XMP must not abort recipe extraction");
    assert_eq!(extracted.name, recipe.name);
    assert_eq!(extracted.description, recipe.description);

    let extracted_gps = extract_gps_from_photo_xmp(&multi_app1_jpeg)
        .expect("vendor APP1 XMP before Filmic APP1 XMP must not abort GPS extraction");
    assert!((extracted_gps.latitude_deg - coords.latitude_deg).abs() < 1e-4);
    assert!((extracted_gps.longitude_deg - coords.longitude_deg).abs() < 1e-4);

    let mut interior_fake = Vec::with_capacity(200_000);
    interior_fake.extend_from_slice(TIFF_LE_HEADER);
    interior_fake.extend_from_slice(&8_u32.to_le_bytes());
    interior_fake.extend_from_slice(&0_u16.to_le_bytes());
    interior_fake.extend_from_slice(&0_u32.to_le_bytes());
    interior_fake.resize(90_000, 0xAA);
    interior_fake.extend_from_slice(b"filmic:GpsIso6709=\"+35.6762+139.6503/\"");
    interior_fake.resize(190_000, 0xBB);
    assert!(extract_gps_from_photo_xmp(&interior_fake).is_none());
}

#[test]
fn jpeg_fill_bytes_standalone_markers_and_jfif_com_preceding_app1_strip_cleanly() {
    let buf = RgbBuffer {
        width: TEST_W,
        height: TEST_H,
        pixels: vec![120_u8; (TEST_W * TEST_H) as usize * RGB_CHANNELS],
    };
    let raw_jpeg = encode_jpeg(&buf, TEST_QUALITY).expect("encode_jpeg");

    // Build an initial JPEG with SOI + 0xFF fill + TEM (0xFF01) + APP0 JFIF + COM + old APP1 Exif + old APP1 XMP + APP2 ICC + scan.
    let mut old_recipe = custom_test_recipe();
    old_recipe.name = "Old Stale Recipe".to_string();
    let old_exif = PhotoExifMetadata {
        make: "OldMake".to_string(),
        model: "OldModel".to_string(),
        iso_speed: 100,
        ..PhotoExifMetadata::default()
    };
    let old_exif_seg = build_exif_app1_segment(&old_exif, None).expect("old exif");
    let old_xmp_seg =
        build_xmp_app1_segment(&old_recipe, Some(FilmStockId::Standard), None).expect("old xmp");

    let app0_jfif: &[u8] = &[
        0xFF, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x02, 0x00, 0x00, 0x01,
        0x00, 0x01, 0x00, 0x00,
    ];
    let com_marker: &[u8] = &[
        0xFF, 0xFE, 0x00, 0x09, b'K', b'E', b'E', b'P', b'_', b'M', b'E',
    ];
    let standalone_tem: &[u8] = &[0xFF, 0x01, 0xFF, 0xD0];

    let mut complex_jpeg = Vec::new();
    complex_jpeg.extend_from_slice(&JPEG_SOI_MARKER);
    complex_jpeg.extend_from_slice(standalone_tem);
    complex_jpeg.extend_from_slice(app0_jfif);
    complex_jpeg.extend_from_slice(&old_exif_seg);
    complex_jpeg.extend_from_slice(com_marker);
    complex_jpeg.extend_from_slice(&old_xmp_seg);
    complex_jpeg.extend_from_slice(&raw_jpeg[JPEG_SOI_MARKER.len()..]);

    // Verify extraction sees through standalone markers, 0xFF fill bytes, APP0, and COM.
    assert_eq!(
        parse_jpeg_exif_metadata(&complex_jpeg)
            .expect("parse old EXIF")
            .make,
        "OldMake"
    );
    assert_eq!(
        extract_recipe_from_photo_xmp(&complex_jpeg)
            .expect("extract old XMP")
            .name,
        "Old Stale Recipe"
    );

    // Re-embed new EXIF + XMP: old APP1 Exif and old APP1 XMP must be completely stripped,
    // while APP0 JFIF, COM ("KEEP_ME"), and APP2 ICC_PROFILE are preserved!
    let mut new_recipe = custom_test_recipe();
    new_recipe.name = "Fresh Updated Recipe".to_string();
    let new_exif = PhotoExifMetadata {
        make: "NewMake".to_string(),
        model: "NewModel".to_string(),
        iso_speed: 1600,
        ..PhotoExifMetadata::default()
    };
    let updated_jpeg = embed_jpeg_exif_and_recipe_xmp(
        &complex_jpeg,
        &new_exif,
        &new_recipe,
        Some(FilmStockId::Tungsten800T),
    )
    .expect("re-embed into JFIF+COM JPEG");

    let lossy = String::from_utf8_lossy(&updated_jpeg);
    assert!(
        !lossy.contains("Old Stale Recipe") && !lossy.contains("OldMake"),
        "stale APP1 Exif/XMP segments after APP0/COM must be stripped"
    );
    assert!(
        lossy.contains("JFIF") && lossy.contains("KEEP_ME") && lossy.contains("ICC_PROFILE"),
        "APP0 JFIF, COM, and APP2 ICC_PROFILE segments must be preserved"
    );
    assert_eq!(
        parse_jpeg_exif_metadata(&updated_jpeg)
            .expect("parse new EXIF")
            .make,
        "NewMake"
    );
    assert_eq!(
        extract_recipe_from_photo_xmp(&updated_jpeg)
            .expect("extract new XMP")
            .name,
        "Fresh Updated Recipe"
    );
}

#[test]
fn xml_numeric_entities_attribute_boundaries_element_attrs_be_byte_tags_and_nul_xmp_work() {
    let buf = RgbBuffer {
        width: TEST_W,
        height: TEST_H,
        pixels: vec![128_u8; (TEST_W * TEST_H) as usize * RGB_CHANNELS],
    };
    let raw_jpeg = encode_jpeg(&buf, TEST_QUALITY).expect("encode_jpeg");

    // 1. General decimal & hex XML character references (&#39;, &#x26;, &#X1F3AC;, &#0; ignored),
    //    leading attribute boundary rejection (`not_filmic:RecipeJson`), opening-tag attributes on
    //    `<filmic:RecipeJson rdf:datatype="string">`, and trailing NUL + invalid UTF-8 comment in APP1 XMP.
    let mut expected_recipe = custom_test_recipe();
    expected_recipe.name = String::new();
    let compact_json = expected_recipe.to_compact_json().expect("compact json");
    let escaped_json = compact_json.replace('&', "&#x26;").replace('"', "&quot;");
    let mut custom_xmp_payload = Vec::new();
    custom_xmp_payload.extend_from_slice(&[b'<', b'!', b'-', b'-', 0xFF, b'-', b'-', b'>']);
    let xml_body = format!(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF>\
         <rdf:Description fake_filmic:FormatVersion=\"bad-v0\" \
         fake_filmic:RecipeJson=\"{{bad}}\" \
         filmic:FormatVersion=\"filmic-recipe-v1\" \
         filmic:RecipeName=\"Cinema &#38; &#x46;ilm &#X33;5mm&#0;\">\
         <filmic:RecipeJson rdf:parseType=\"Literal\">{escaped_json}</filmic:RecipeJson>\
         </rdf:Description></rdf:RDF></x:xmpmeta>"
    );
    custom_xmp_payload.extend_from_slice(xml_body.as_bytes());
    custom_xmp_payload.extend_from_slice(&[0_u8, 0_u8, 0_u8]);

    let app1_xmp =
        wrap_jpeg_app1_segment(XMP_APP1_HEADER, &custom_xmp_payload, "CustomXMP").expect("wrap");
    let mut xmp_jpeg = Vec::new();
    xmp_jpeg.extend_from_slice(&JPEG_SOI_MARKER);
    xmp_jpeg.extend_from_slice(&app1_xmp);
    xmp_jpeg.extend_from_slice(&raw_jpeg[JPEG_SOI_MARKER.len()..]);

    let parsed_recipe = extract_recipe_from_photo_xmp(&xmp_jpeg)
        .expect("must parse XMP with element attrs, numeric entities, and trailing NULs");
    assert_eq!(parsed_recipe.name, "Cinema & Film 35mm");

    // 2. Big-Endian TIFF EXIF with:
    //    - Orientation (0x0112) encoded as TIFF_TYPE_BYTE (1), count=1, value [6, 0, 0, 0] -> 6 (not 0x0600)
    //    - ISOSpeedRatings (0x8827) encoded as out-of-line TIFF_TYPE_LONG (4), count=2 -> first u32 = 1250
    //    - FocalLengthIn35mmFilm (0xA405) with out-of-bounds offset u32::MAX (wasm32 overflow check) -> 0
    let mut be_tiff = Vec::new();
    be_tiff.extend_from_slice(crate::constants::TIFF_BE_HEADER);
    be_tiff.extend_from_slice(&8_u32.to_be_bytes());
    let sub_ifd_off: u32 = 8 + 2 + 2 * 12 + 4; // 38
    be_tiff.extend_from_slice(&2_u16.to_be_bytes());
    // Entry 0: Orientation = 6 as TIFF_TYPE_BYTE (1)
    be_tiff.extend_from_slice(&TAG_ORIENTATION.to_be_bytes());
    be_tiff.extend_from_slice(&1_u16.to_be_bytes());
    be_tiff.extend_from_slice(&1_u32.to_be_bytes());
    be_tiff.extend_from_slice(&[6, 0, 0, 0]);
    // Entry 1: ExifIFDPointer
    be_tiff.extend_from_slice(&TAG_EXIF_IFD_POINTER.to_be_bytes());
    be_tiff.extend_from_slice(&4_u16.to_be_bytes());
    be_tiff.extend_from_slice(&1_u32.to_be_bytes());
    be_tiff.extend_from_slice(&sub_ifd_off.to_be_bytes());
    be_tiff.extend_from_slice(&0_u32.to_be_bytes());
    assert_eq!(be_tiff.len(), usize::try_from(sub_ifd_off).expect("fits"));

    let iso_long_array_off: u32 = sub_ifd_off + 2 + 2 * 12 + 4;
    be_tiff.extend_from_slice(&2_u16.to_be_bytes());
    // SubIFD Entry 0: ISOSpeedRatings as TIFF_TYPE_LONG (4), count=2 at iso_long_array_off
    be_tiff.extend_from_slice(&TAG_ISO_SPEED_RATINGS.to_be_bytes());
    be_tiff.extend_from_slice(&4_u16.to_be_bytes());
    be_tiff.extend_from_slice(&2_u32.to_be_bytes());
    be_tiff.extend_from_slice(&iso_long_array_off.to_be_bytes());
    // SubIFD Entry 1: FocalLengthIn35mmFilm as TIFF_TYPE_SHORT (3), count=3 at u32::MAX (overflow guard)
    be_tiff.extend_from_slice(&TAG_FOCAL_LENGTH_35MM.to_be_bytes());
    be_tiff.extend_from_slice(&3_u16.to_be_bytes());
    be_tiff.extend_from_slice(&3_u32.to_be_bytes());
    be_tiff.extend_from_slice(&u32::MAX.to_be_bytes());
    be_tiff.extend_from_slice(&0_u32.to_be_bytes());
    // Out-of-line LONG array [1250, 1600]
    be_tiff.extend_from_slice(&1250_u32.to_be_bytes());
    be_tiff.extend_from_slice(&1600_u32.to_be_bytes());

    let be_exif_seg = wrap_jpeg_app1_segment(EXIF_APP1_HEADER, &be_tiff, "BE-Edge").expect("wrap");
    let mut be_edge_jpeg = Vec::new();
    be_edge_jpeg.extend_from_slice(&JPEG_SOI_MARKER);
    be_edge_jpeg.extend_from_slice(&be_exif_seg);
    be_edge_jpeg.extend_from_slice(&raw_jpeg[JPEG_SOI_MARKER.len()..]);

    let parsed_meta =
        parse_jpeg_exif_metadata(&be_edge_jpeg).expect("BE edge EXIF must parse without panic");
    assert_eq!(parsed_meta.orientation, 6);
    assert_eq!(parsed_meta.iso_speed, 1250);
    assert_eq!(parsed_meta.focal_length_35mm_equiv, 0);
}

const RESTAMP_TS_A_MS: i64 = 1_700_000_000_250;
const RESTAMP_TS_B_MS: i64 = 1_709_251_200_750;
const RESTAMP_OFFSET_TOKYO_MIN: i16 = 540;
const RESTAMP_OFFSET_ZURICH_MIN: i16 = 60;
const SINGAPORE_LAT: f64 = 1.3521;
const SINGAPORE_LON: f64 = 103.8198;
const ZURICH_LAT: f64 = 47.3769;
const ZURICH_LON: f64 = 8.5417;
const ZURICH_ALT_M: f64 = 408.0;
const SYDNEY_LAT: f64 = -33.8688;
const SYDNEY_LON: f64 = 151.2093;
const SYDNEY_ALT_M: f64 = 42.0;
const GPS_TOLERANCE_DEG: f64 = 1e-4;
const DMS_EXACT_LAT: f64 = 47.0 + 22.0 / 60.0 + 35.0 / 3_600.0;
const DMS_EXACT_LON: f64 = 8.0 + 32.0 / 60.0 + 53.0 / 3_600.0;
const DMS_EXACT_EPSILON: f64 = 1e-12;
const SAMPLE_ICC_BYTES: &[u8] = b"FAKE_SRGB_ICC_PROFILE_PAYLOAD";

fn gradient_rgb_fixture() -> RgbBuffer {
    let mut pixels = Vec::with_capacity((TEST_W * TEST_H) as usize * RGB_CHANNELS);
    for idx in 0..(TEST_W * TEST_H) {
        let r = u8::try_from((idx * 7) % 256).expect("fits u8");
        let g = u8::try_from((idx * 13) % 256).expect("fits u8");
        let b = u8::try_from((idx * 29) % 256).expect("fits u8");
        pixels.extend_from_slice(&[r, g, b]);
    }
    RgbBuffer {
        width: TEST_W,
        height: TEST_H,
        pixels,
    }
}

fn assert_no_gallery_caption_pollution(bytes: &[u8]) {
    let lossy = String::from_utf8_lossy(bytes);
    assert!(
        !lossy.contains("dc:description") && !lossy.contains("ImageDescription"),
        "container must never emit dc:description or ImageDescription"
    );
    if let Ok(parsed) = exif::Reader::new().read_from_container(&mut std::io::Cursor::new(bytes)) {
        assert!(
            parsed
                .get_field(exif::Tag::ImageDescription, exif::In::PRIMARY)
                .is_none(),
            "IFD0 must omit ImageDescription (0x010E)"
        );
    }
}

fn assert_lossless_three_pass_restamp(base: &[u8], recipe: &FilmRecipe) {
    let gps_a = GpsCoordinates::new(SINGAPORE_LAT, SINGAPORE_LON, None).expect("gps_a");
    let gps_b = GpsCoordinates::new(ZURICH_LAT, ZURICH_LON, Some(ZURICH_ALT_M)).expect("gps_b");
    let ts_a = CaptureTimestamp::new(RESTAMP_TS_A_MS, RESTAMP_OFFSET_TOKYO_MIN);
    let ts_b = CaptureTimestamp::new(RESTAMP_TS_B_MS, RESTAMP_OFFSET_ZURICH_MIN);
    let caption_a = "Shinjuku & <Alley> \"800T\" 'Night'";
    let caption_b = "Bahnhofstrasse <Rain> & 'Tram'";

    let before_rgb = image::load_from_memory(base)
        .expect("decode base")
        .to_rgb8();
    let exif_a = PhotoExifMetadata {
        gps: Some(gps_a),
        ..PhotoExifMetadata::from_recipe_and_camera(recipe, Some("Filmic"), Some("M11"))
    };
    let pass_1 = re_stamp_encoded_photo_bytes(
        base,
        &exif_a,
        Some(ts_a),
        recipe,
        Some(FilmStockId::Tungsten800T),
        Some(caption_a),
    )
    .expect("pass 1 restamp");
    assert_no_gallery_caption_pollution(&pass_1);
    assert_eq!(
        image::load_from_memory(&pass_1)
            .expect("decode p1")
            .to_rgb8(),
        before_rgb
    );
    assert_eq!(extract_capture_timestamp_from_photo(&pass_1), Some(ts_a));
    assert_eq!(
        extract_user_caption_from_photo_xmp(&pass_1).as_deref(),
        Some(caption_a)
    );
    let got_gps_a = extract_source_photo_exif(&pass_1, recipe)
        .gps
        .expect("gps a");
    assert!((got_gps_a.latitude_deg - SINGAPORE_LAT).abs() < GPS_TOLERANCE_DEG);

    let exif_b = PhotoExifMetadata {
        gps: Some(gps_b),
        ..exif_a.clone()
    };
    let pass_2 = re_stamp_encoded_photo_bytes(
        &pass_1,
        &exif_b,
        Some(ts_b),
        recipe,
        Some(FilmStockId::Chrome64),
        Some(caption_b),
    )
    .expect("pass 2 update");
    assert_eq!(
        image::load_from_memory(&pass_2)
            .expect("decode p2")
            .to_rgb8(),
        before_rgb
    );
    assert_eq!(extract_capture_timestamp_from_photo(&pass_2), Some(ts_b));
    assert_eq!(
        extract_user_caption_from_photo_xmp(&pass_2).as_deref(),
        Some(caption_b)
    );
    let got_gps_b = extract_gps_from_photo_xmp(&pass_2).expect("xmp gps b");
    assert!((got_gps_b.latitude_deg - ZURICH_LAT).abs() < GPS_TOLERANCE_DEG);

    let exif_cleared = PhotoExifMetadata {
        gps: None,
        ..exif_a
    };
    let pass_3 = re_stamp_encoded_photo_bytes(
        &pass_2,
        &exif_cleared,
        None,
        recipe,
        Some(FilmStockId::Standard),
        Some("   "),
    )
    .expect("pass 3 clear gps/time/caption");
    assert_eq!(
        image::load_from_memory(&pass_3)
            .expect("decode p3")
            .to_rgb8(),
        before_rgb
    );
    assert!(extract_capture_timestamp_from_photo(&pass_3).is_none());
    assert!(extract_user_caption_from_photo_xmp(&pass_3).is_none());
    assert!(extract_gps_from_photo_xmp(&pass_3).is_none());
    assert!(extract_source_photo_exif(&pass_3, recipe).gps.is_none());
}

#[test]
fn lossless_jpeg_and_webp_restamp_preserves_pixels_updates_timestamp_gps_and_caption() {
    use crate::pipeline::webp::{WebpMetadata, encode_webp_lossy};

    let buf = gradient_rgb_fixture();
    let base_jpeg = encode_jpeg(&buf, TEST_QUALITY).expect("encode_jpeg");
    let base_webp = encode_webp_lossy(
        &buf,
        TEST_QUALITY,
        WebpMetadata {
            icc_profile: Some(SAMPLE_ICC_BYTES),
            exif_tiff: None,
            xmp: None,
        },
    )
    .expect("encode_webp_lossy");
    let recipe = custom_test_recipe();
    assert_lossless_three_pass_restamp(&base_jpeg, &recipe);
    assert_lossless_three_pass_restamp(&base_webp, &recipe);
    assert!(
        base_webp
            .windows(SAMPLE_ICC_BYTES.len())
            .any(|w| w == SAMPLE_ICC_BYTES)
    );
}

#[test]
fn simple_vp8l_webp_and_unsupported_containers_restamp_cleanly() {
    let buf = gradient_rgb_fixture();
    let mut simple_vp8l = Vec::new();
    image::codecs::webp::WebPEncoder::new_lossless(&mut simple_vp8l)
        .encode(
            &buf.pixels,
            buf.width,
            buf.height,
            image::ExtendedColorType::Rgb8,
        )
        .expect("encode simple VP8L without VP8X");
    assert!(!simple_vp8l.windows(4).any(|w| w == b"VP8X"));

    let recipe = custom_test_recipe();
    let gps = GpsCoordinates::new(SYDNEY_LAT, SYDNEY_LON, Some(SYDNEY_ALT_M)).expect("sydney");
    let ts = CaptureTimestamp::new(RESTAMP_TS_A_MS, RESTAMP_OFFSET_ZURICH_MIN);
    let exif = PhotoExifMetadata {
        gps: Some(gps),
        ..PhotoExifMetadata::from_recipe_and_camera(&recipe, None, None)
    };
    let restamped = re_stamp_encoded_photo_bytes(
        &simple_vp8l,
        &exif,
        Some(ts),
        &recipe,
        Some(FilmStockId::Vivid400),
        Some("Opera House & Harbour <42m>"),
    )
    .expect("restamp simple VP8L into VP8X");
    let decoded = image::load_from_memory_with_format(&restamped, image::ImageFormat::WebP)
        .expect("decode upgraded VP8L")
        .to_rgb8();
    assert_eq!(decoded.into_raw(), buf.pixels);
    assert_eq!(
        extract_user_caption_from_photo_xmp(&restamped).as_deref(),
        Some("Opera House & Harbour <42m>")
    );
    assert_eq!(extract_capture_timestamp_from_photo(&restamped), Some(ts));

    let bad_err =
        re_stamp_encoded_photo_bytes(b"GIF89a\x01\x00\x01\x00", &exif, None, &recipe, None, None)
            .expect_err("GIF must fail with UnsupportedFormat");
    assert_eq!(bad_err.kind, CaptureErrorKind::UnsupportedFormat);
    let truncated_png_err =
        re_stamp_encoded_photo_bytes(b"\x89PNG\r\n\x1a\n", &exif, None, &recipe, None, None)
            .expect_err("truncated PNG without IHDR must fail");
    assert_eq!(truncated_png_err.kind, CaptureErrorKind::Encode);
}

#[test]
fn dng_restamp_le_be_deflate_updates_and_clears_caption_and_gps_with_zero_pixel_move() {
    let recipe = custom_test_recipe();
    let gps_init = GpsCoordinates::new(ZURICH_LAT, ZURICH_LON, Some(ZURICH_ALT_M)).expect("gps");
    let init_xmp = build_recipe_xmp_packet_with_metadata(
        &recipe,
        Some(FilmStockId::Tungsten800T),
        Some(&gps_init),
        Some("Initial Factory Caption & <Tag>"),
    )
    .expect("init xmp");
    assert_eq!(
        build_recipe_xmp_packet_with_gps(&recipe, Some(FilmStockId::Tungsten800T), Some(&gps_init))
            .expect("with_gps"),
        build_recipe_xmp_packet_with_metadata(
            &recipe,
            Some(FilmStockId::Tungsten800T),
            Some(&gps_init),
            None,
        )
        .expect("with_metadata None"),
    );

    let size = PixelSize {
        width: TEST_W,
        height: TEST_H,
    };
    let le_samples: Vec<u8> = (0u16..)
        .take(usize::try_from(size.pixel_count()).expect("fits"))
        .flat_map(|idx| idx.wrapping_mul(SAMPLE_STEP).to_le_bytes())
        .collect();
    let mut le_deflate_dng = Vec::new();
    export_dng_with_options(
        std::io::Cursor::new(&mut le_deflate_dng),
        &le_samples,
        size,
        &DngExportOptions {
            cfa: BayerCfa::Rggb,
            xmp_packet: Some(init_xmp.into_bytes()),
            ..DngExportOptions::default()
        },
    )
    .expect("export Deflate DNG");
    let le_prefix_snapshot = le_deflate_dng[8..].to_vec();

    let le_updated = re_stamp_dng_xmp_bytes(
        le_deflate_dng,
        &recipe,
        Some(FilmStockId::Chrome64),
        None,
        None,
    )
    .expect("clear caption and gps on LE Deflate DNG");
    assert_eq!(
        &le_updated[8..8 + le_prefix_snapshot.len()],
        le_prefix_snapshot.as_slice()
    );
    assert!(extract_user_caption_from_photo_xmp(&le_updated).is_none());
    assert!(extract_gps_from_photo_xmp(&le_updated).is_none());
    assert_no_gallery_caption_pollution(&le_updated);

    let (be_dng, strip_start, strip_len) = build_big_endian_minimal_dng_8x8();
    let orig_strip = be_dng[strip_start..strip_start + strip_len].to_vec();
    let be_stamped = re_stamp_dng_xmp_bytes(
        be_dng,
        &recipe,
        Some(FilmStockId::Tungsten800T),
        Some(&gps_init),
        Some("BE Frame \"#7\" & 'Notes' <RAW>"),
    )
    .expect("BE DNG restamp");
    assert_eq!(
        &be_stamped[strip_start..strip_start + strip_len],
        orig_strip.as_slice()
    );
    assert_eq!(
        extract_user_caption_from_photo_xmp(&be_stamped).as_deref(),
        Some("BE Frame \"#7\" & 'Notes' <RAW>")
    );
    assert!(extract_gps_from_photo_xmp(&be_stamped).is_some());
    assert_no_gallery_caption_pollution(&be_stamped);
    let be_idempotent = re_stamp_dng_xmp_bytes(
        be_stamped.clone(),
        &recipe,
        Some(FilmStockId::Tungsten800T),
        Some(&gps_init),
        Some("BE Frame \"#7\" & 'Notes' <RAW>"),
    )
    .expect("BE idempotent");
    assert_eq!(be_idempotent, be_stamped);
}

#[test]
fn ssot_gps_coordinate_and_civil_timestamp_parsers_handle_all_formats_and_reject_invalid() {
    let dec = parse_gps_coordinate_input("1.3521, 103.8198").expect("decimal comma");
    assert!((dec.latitude_deg - SINGAPORE_LAT).abs() < GPS_TOLERANCE_DEG);
    assert!((dec.longitude_deg - SINGAPORE_LON).abs() < GPS_TOLERANCE_DEG);
    assert!(dec.altitude_m.is_none());

    let space = parse_gps_coordinate_input("47.3769 8.5417").expect("decimal space");
    assert!((space.latitude_deg - ZURICH_LAT).abs() < GPS_TOLERANCE_DEG);

    let with_alt = parse_gps_coordinate_input("-33.8688, 151.2093, 42m").expect("decimal alt");
    assert!((with_alt.latitude_deg - SYDNEY_LAT).abs() < GPS_TOLERANCE_DEG);
    assert_eq!(with_alt.altitude_m, Some(SYDNEY_ALT_M));

    let hemi = parse_gps_coordinate_input("47.3769° N, 8.5417° E").expect("hemisphere deg");
    assert!((hemi.latitude_deg - ZURICH_LAT).abs() < GPS_TOLERANCE_DEG);
    assert!((hemi.longitude_deg - ZURICH_LON).abs() < GPS_TOLERANCE_DEG);

    let iso_alt = parse_gps_coordinate_input("+47.3769+008.5417+408.0/").expect("iso6709 alt");
    assert_eq!(iso_alt.altitude_m, Some(ZURICH_ALT_M));
    let iso_2d = parse_gps_coordinate_input("+01.3521+103.8198/").expect("iso6709 2d");
    assert!((iso_2d.latitude_deg - SINGAPORE_LAT).abs() < GPS_TOLERANCE_DEG);

    let dms = parse_gps_coordinate_input("47°22'35\"N 8°32'53\"E 408m").expect("DMS");
    assert!((dms.latitude_deg - DMS_EXACT_LAT).abs() < DMS_EXACT_EPSILON);
    assert!((dms.longitude_deg - DMS_EXACT_LON).abs() < DMS_EXACT_EPSILON);
    assert_eq!(dms.altitude_m, Some(ZURICH_ALT_M));

    for invalid_gps in [
        "",
        "47.3769",
        "90.001, 8.5417",
        "-91.0, 8.5417",
        "47.3769, 180.5",
        "47°60'00\"N 8°00'00\"E",
        "-47° N, 8° E",
        "47° N, 8° S",
        "47 22 35",
        "NaN, 8.5417",
    ] {
        assert!(
            parse_gps_coordinate_input(invalid_gps).is_none(),
            "must reject '{invalid_gps}'"
        );
    }

    let leap = parse_civil_capture_timestamp_input("2024-02-29 23:45:12", RESTAMP_OFFSET_TOKYO_MIN)
        .expect("2024 leap day");
    assert_eq!(leap.exif_datetime(), "2024:02:29 23:45:12");
    assert_eq!(leap.exif_offset(), "+09:00");
    let roundtrip = parse_civil_capture_timestamp_input(
        &format!("{} {}", leap.exif_datetime(), leap.exif_offset()),
        0,
    )
    .expect("EXIF roundtrip");
    assert_eq!(roundtrip, leap);

    let short_hm =
        parse_civil_capture_timestamp_input("2026-11-17 09:30", RESTAMP_OFFSET_ZURICH_MIN)
            .expect("YYYY-MM-DD HH:MM");
    assert_eq!(short_hm.exif_datetime(), "2026:11:17 09:30:00");
    let iso_z =
        parse_civil_capture_timestamp_input("2000-02-29T12:00:00Z", RESTAMP_OFFSET_TOKYO_MIN)
            .expect("century leap UTC Z");
    assert_eq!(
        (iso_z.exif_datetime().as_str(), iso_z.exif_offset().as_str()),
        ("2000:02:29 12:00:00", "+00:00")
    );
    let iso_off =
        parse_civil_capture_timestamp_input("2026-05-10T18:20:05+08:00", 0).expect("ISO +08:00");
    assert_eq!(iso_off.exif_offset(), "+08:00");

    for invalid_ts in [
        "",
        "2023-02-29 12:00:00",
        "1900-02-29 12:00:00",
        "2026-04-31 12:00:00",
        "2026-13-01 12:00:00",
        "2026-05:10 12:00:00",
        "2026-05-10 24:00:00",
        "2026-05-10 12:60:00",
        "2026-05-10 12:00:60",
        "2026-05-10T12:00:00+15:00",
    ] {
        assert!(
            parse_civil_capture_timestamp_input(invalid_ts, 0).is_none(),
            "must reject '{invalid_ts}'"
        );
    }
}
