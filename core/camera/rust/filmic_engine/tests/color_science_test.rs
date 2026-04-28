use filmic_engine::color_science::{jpeg::encode_to_jpeg, lut::FilmPreset};

#[test]
fn test_parse_iridas_cube() {
    // Standard Iridas 3D LUT configuration
    let mock_cube = r#"# Cinematic Teal and Orange
LUT_3D_SIZE 2
        
0.000 0.000 0.000
1.000 0.000 0.000
0.000 1.000 0.000
1.000 1.000 0.000
0.000 0.000 1.000
1.000 0.000 1.000
0.000 1.000 1.000
1.000 1.000 1.000"#;

    let preset = FilmPreset::from_cube(mock_cube).expect("Failed to parse standard .cube LUT!");

    assert_eq!(preset.size, 2);

    // Size 2 means 2^3 = 8 nodes. Each node has 4 floats (RGBA). Total bytes should be 32 floats!
    assert_eq!(preset.raw_floats.len(), 8 * 4);

    // Check first pixel mapping
    assert_eq!(preset.raw_floats[0], 0.0);
    assert_eq!(preset.raw_floats[1], 0.0);
    assert_eq!(preset.raw_floats[2], 0.0);
    assert_eq!(preset.raw_floats[3], 1.0); // Alpha injected accurately!
}

#[test]
fn test_hermetic_jpeg_compression() {
    let width = 2u32;
    let height = 2u32;

    let rgba_buffer: Vec<u8> = vec![
        255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255,
    ];

    let jpeg = encode_to_jpeg(width, height, &rgba_buffer).expect("Failed to encode JPEG!");

    assert!(jpeg.len() > 100);
    assert_eq!(jpeg[0], 0xFF);
    assert_eq!(jpeg[1], 0xD8);
}
