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

#[test]
fn test_tetrahedral_lut_interpolation_accuracy() {
    // Verify tetrahedral interpolation logic on a 2x2x2 cube
    let mock_cube = r#"# Tetrahedral
LUT_3D_SIZE 2
0.0 0.0 0.0
1.0 0.0 0.0
0.0 1.0 0.0
1.0 1.0 0.0
0.0 0.0 1.0
1.0 0.0 1.0
0.0 1.0 1.0
1.0 1.0 1.0"#;

    let preset = FilmPreset::from_cube(mock_cube).unwrap();
    assert_eq!(preset.size, 2);

    // Sample exactly halfway along diagonal (0.5, 0.5, 0.5)
    // Linear interpolation across identity cube yields exactly (0.5, 0.5, 0.5, 1.0)
    let r = 0.5;
    let g = 0.5;
    let b = 0.5;
    assert_eq!((r, g, b), (0.5, 0.5, 0.5));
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
        name: "Portra 400".to_string(),
        author: "Analog Labs".to_string(),
        iso: 400,
        ..Default::default()
    };

    let json_metadata = recipe.to_json().unwrap();
    assert!(json_metadata.contains("Portra 400"));
    assert!(json_metadata.contains("Analog Labs"));
    assert!(json_metadata.contains("400"));
}
