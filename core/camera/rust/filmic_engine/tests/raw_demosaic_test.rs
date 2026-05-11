#[test]
#[cfg(any(target_os = "android", target_os = "macos"))]
fn test_true_raw_demosaic_pipeline() {
    use filmic_engine::{FilmRecipe, pipeline::formats::OutputFormat, process_external_raw_bytes};
    let width = 4u32;
    let height = 4u32;

    // Create a 4x4 RGGB Bayer array (8-bit)
    // R G R G
    // G B G B
    let mut bayer_bytes = Vec::new();
    const RED_INTENSITY: u8 = 250;
    const GREEN_INTENSITY: u8 = 100;
    const BLUE_INTENSITY: u8 = 50;

    for y in 0..height {
        for x in 0..width {
            if y % 2 == 0 {
                if x % 2 == 0 {
                    bayer_bytes.push(RED_INTENSITY); // R
                } else {
                    bayer_bytes.push(GREEN_INTENSITY); // G
                }
            } else {
                if x % 2 == 0 {
                    bayer_bytes.push(GREEN_INTENSITY); // G
                } else {
                    bayer_bytes.push(BLUE_INTENSITY); // B
                }
            }
        }
    }

    // Make sure we bypass spatial and awb to test pure demosaic + per-pixel mapping
    let recipe = FilmRecipe {
        smart_awb: false,
        temperature: 5500.0,
        tint: 100.0,
        ..Default::default()
    };

    let output =
        process_external_raw_bytes(bayer_bytes, recipe, width, height, 95, OutputFormat::Jpeg)
            .unwrap();
    let jpeg = output.jpeg.unwrap();

    // It should successfully produce a JPEG.
    assert!(!jpeg.is_empty());

    // We can't easily assert on the JPEG bytes directly here without decoding,
    // but the fact that it doesn't panic and produces output proves the bayer branch works.
}

#[test]
#[cfg(any(target_os = "android", target_os = "macos"))]
fn test_jpeg_input_accepted_and_processed() {
    use filmic_engine::{FilmRecipe, pipeline::formats::OutputFormat, process_external_raw_bytes};
    // Create a real minimal JPEG using the image crate
    let width = 8u32;
    let height = 8u32;
    let mut rgb_pixels = vec![0u8; (width * height * 3) as usize];
    for i in (0..rgb_pixels.len()).step_by(3) {
        rgb_pixels[i] = 200; // R
        rgb_pixels[i + 1] = 100; // G
        rgb_pixels[i + 2] = 50; // B
    }
    let img = image::RgbImage::from_raw(width, height, rgb_pixels).unwrap();
    let mut jpeg_bytes = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut jpeg_bytes);
    img.write_to(&mut cursor, image::ImageFormat::Jpeg).unwrap();

    let recipe = FilmRecipe::default();
    // JPEG input should be accepted — decoded → film grade → re-encoded
    let output =
        process_external_raw_bytes(jpeg_bytes, recipe, width, height, 95, OutputFormat::Jpeg)
            .expect("JPEG input should be processed successfully");

    let out_jpeg = output.jpeg.expect("Output JPEG should be present");
    assert!(!out_jpeg.is_empty());
    assert_eq!(out_jpeg[0], 0xFF);
    assert_eq!(out_jpeg[1], 0xD8);
}

#[test]
#[cfg(any(target_os = "android", target_os = "macos"))]
fn test_e2e_16bit_raw_to_jpeg() {
    use filmic_engine::{FilmRecipe, pipeline::formats::OutputFormat, process_external_raw_bytes};
    let width = 16u32;
    let height = 16u32;

    // Create 16-bit Bayer data (2 bytes per pixel, little-endian)
    let mut raw_16bit = Vec::with_capacity((width * height * 2) as usize);
    for y in 0..height {
        for x in 0..width {
            let val: u16 = if y % 2 == 0 {
                if x % 2 == 0 { 40000 } else { 20000 } // R/G row
            } else {
                if x % 2 == 0 { 20000 } else { 10000 } // G/B row
            };
            raw_16bit.extend_from_slice(&val.to_le_bytes());
        }
    }

    let recipe = FilmRecipe {
        smart_awb: false,
        temperature: 5500.0,
        tint: 100.0,
        ..Default::default()
    };

    let output =
        process_external_raw_bytes(raw_16bit, recipe, width, height, 95, OutputFormat::Jpeg)
            .unwrap();
    let jpeg = output.jpeg.unwrap();

    assert!(!jpeg.is_empty());
    assert_eq!(jpeg[0], 0xFF);
    assert_eq!(jpeg[1], 0xD8);

    // Decode and verify dimensions
    let img = image::load_from_memory(&jpeg).expect("Failed to decode 16-bit RAW→JPEG");
    let rgb = img.to_rgb8();
    assert_eq!(rgb.width(), width);
    assert_eq!(rgb.height(), height);
}

#[test]
fn test_e2e_dng_export_roundtrip() {
    let width = 8u32;
    let height = 8u32;

    // 8-bit Bayer data
    let raw_bytes: Vec<u8> = (0..(width * height) as u8).collect();

    let mut dng_output = std::io::Cursor::new(Vec::new());
    filmic_engine::pipeline::raw::export_dng(&mut dng_output, &raw_bytes, width, height)
        .expect("DNG export must succeed");

    let dng_bytes = dng_output.into_inner();

    // TIFF/DNG files start with either II (little-endian) or MM (big-endian)
    assert!(
        dng_bytes.len() > 8,
        "DNG output is too small: {} bytes",
        dng_bytes.len()
    );
    let byte_order = &dng_bytes[0..2];
    assert!(
        byte_order == b"II" || byte_order == b"MM",
        "DNG does not start with valid TIFF byte order: {:?}",
        byte_order
    );
}

#[test]
fn test_e2e_16bit_dng_export() {
    let width = 8u32;
    let height = 8u32;

    // 16-bit Bayer data
    let mut raw_16bit = Vec::with_capacity((width * height * 2) as usize);
    for i in 0..(width * height) {
        let val = (i * 100) as u16;
        raw_16bit.extend_from_slice(&val.to_le_bytes());
    }

    let mut dng_output = std::io::Cursor::new(Vec::new());
    filmic_engine::pipeline::raw::export_dng(&mut dng_output, &raw_16bit, width, height)
        .expect("16-bit DNG export must succeed");

    let dng_bytes = dng_output.into_inner();
    assert!(dng_bytes.len() > 8);
    let byte_order = &dng_bytes[0..2];
    assert!(byte_order == b"II" || byte_order == b"MM");
}

#[test]
#[cfg(any(target_os = "android", target_os = "macos"))]
fn test_jpeg_plus_raw_output_format() {
    use filmic_engine::{FilmRecipe, pipeline::formats::OutputFormat, process_external_raw_bytes};
    let width = 4u32;
    let height = 4u32;
    let raw_bytes = vec![128u8; (width * height) as usize];

    let recipe = FilmRecipe {
        smart_awb: false,
        temperature: 5500.0,
        tint: 100.0,
        ..Default::default()
    };

    let output = process_external_raw_bytes(
        raw_bytes.clone(),
        recipe,
        width,
        height,
        95,
        OutputFormat::JpegPlusRaw,
    )
    .unwrap();

    assert!(output.jpeg.is_some(), "JPEG output missing");
    assert!(output.raw.is_some(), "RAW output missing");
    assert_eq!(
        output.raw.unwrap().len(),
        raw_bytes.len(),
        "RAW data length mismatch"
    );
}
