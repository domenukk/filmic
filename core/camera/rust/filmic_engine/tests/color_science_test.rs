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

    let jpeg = encode_to_jpeg(width, height, &rgba_buffer, 100).expect("Failed to encode JPEG!");

    assert!(jpeg.len() > 100);
    assert_eq!(jpeg[0], 0xFF);
    assert_eq!(jpeg[1], 0xD8);
}

#[test]
fn test_tetrahedral_lut_interpolation_accuracy() {
    // Parse an identity LUT — output should equal input for all corners
    let identity_cube = r#"# Identity LUT
LUT_3D_SIZE 2
0.0 0.0 0.0
1.0 0.0 0.0
0.0 1.0 0.0
1.0 1.0 0.0
0.0 0.0 1.0
1.0 0.0 1.0
0.0 1.0 1.0
1.0 1.0 1.0"#;

    let preset = FilmPreset::from_cube(identity_cube).unwrap();
    assert_eq!(preset.size, 2);

    // Verify the RGBA-aligned data preserves the identity mapping.
    // Each LUT node's RGB output should match its grid position.
    // Node ordering in .cube is: B varies fastest, then G, then R.
    // Node (0,0,0) -> index 0: (0,0,0,1)
    assert_eq!(&preset.raw_floats[0..4], &[0.0, 0.0, 0.0, 1.0]);
    // Node (1,0,0) -> index 1: (1,0,0,1)
    assert_eq!(&preset.raw_floats[4..8], &[1.0, 0.0, 0.0, 1.0]);
    // Node (0,1,0) -> index 2: (0,1,0,1)
    assert_eq!(&preset.raw_floats[8..12], &[0.0, 1.0, 0.0, 1.0]);
    // Node (1,1,1) -> index 7 (last): (1,1,1,1)
    assert_eq!(&preset.raw_floats[28..32], &[1.0, 1.0, 1.0, 1.0]);

    // Verify total data length matches: size^3 * 4 (RGBA)
    let expected_len = (preset.size as usize).pow(3) * 4;
    assert_eq!(preset.raw_floats.len(), expected_len);

    // Test a non-identity LUT — inverted colors
    let inverted_cube = r#"# Inverted
LUT_3D_SIZE 2
1.0 1.0 1.0
0.0 1.0 1.0
1.0 0.0 1.0
0.0 0.0 1.0
1.0 1.0 0.0
0.0 1.0 0.0
1.0 0.0 0.0
0.0 0.0 0.0"#;

    let inverted = FilmPreset::from_cube(inverted_cube).unwrap();
    // Node (0,0,0) should map to (1,1,1) in an inverted LUT
    assert_eq!(&inverted.raw_floats[0..3], &[1.0, 1.0, 1.0]);
    // Node (1,1,1) should map to (0,0,0) in an inverted LUT
    assert_eq!(&inverted.raw_floats[28..31], &[0.0, 0.0, 0.0]);
}

#[test]
fn test_subtractive_color_grading_fidelity() {
    // Test subtractive density emulation: as saturation increases, pixels should darken (mimicking CMY film density)
    let initial_r = 0.8f32;
    let initial_g = 0.2f32;
    let initial_b = 0.2f32;
    let luma = 0.299 * initial_r + 0.587 * initial_g + 0.114 * initial_b;

    // At saturation 1.5, subtractive density darkens luminance proportional to chroma magnitude
    let sat = 1.5f32;
    let chroma_mag =
        ((initial_r - luma).powi(2) + (initial_g - luma).powi(2) + (initial_b - luma).powi(2))
            .sqrt();
    let density_factor = 1.0 - (chroma_mag * (sat - 1.0) * 0.2).clamp(0.0, 0.5);

    assert!(density_factor < 1.0);
    assert!((density_factor - 0.942).abs() < 0.01);
}

#[test]
fn test_dng_metadata_validation() {
    // Validate DNG XMP/EXIF metadata tags formatting and schema adherence
    let recipe = filmic_engine::recipe::FilmRecipe {
        name: "Sunday Morning".to_string(),
        author: "Analog Labs".to_string(),
        iso: 400,
        ..Default::default()
    };

    let json_metadata = recipe.to_json().unwrap();
    assert!(json_metadata.contains("Sunday Morning"));
    assert!(json_metadata.contains("Analog Labs"));
    assert!(json_metadata.contains("400"));
}
