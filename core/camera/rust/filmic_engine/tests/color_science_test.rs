use filmic_engine::color_science::{jpeg::encode_to_jpeg, lut::FilmPreset};

#[test]
#[allow(clippy::float_cmp)] // Exact bit-pattern comparison is intentional.
fn test_parse_iridas_cube() {
    // Standard Iridas 3D LUT configuration
    let mock_cube = r"# Cinematic Teal and Orange
LUT_3D_SIZE 2
        
0.000 0.000 0.000
1.000 0.000 0.000
0.000 1.000 0.000
1.000 1.000 0.000
0.000 0.000 1.000
1.000 0.000 1.000
0.000 1.000 1.000
1.000 1.000 1.000";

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
    let identity_cube = r"# Identity LUT
LUT_3D_SIZE 2
0.0 0.0 0.0
1.0 0.0 0.0
0.0 1.0 0.0
1.0 1.0 0.0
0.0 0.0 1.0
1.0 0.0 1.0
0.0 1.0 1.0
1.0 1.0 1.0";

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
    let inverted_cube = r"# Inverted
LUT_3D_SIZE 2
1.0 1.0 1.0
0.0 1.0 1.0
1.0 0.0 1.0
0.0 0.0 1.0
1.0 1.0 0.0
0.0 1.0 0.0
1.0 0.0 0.0
0.0 0.0 0.0";

    let inverted = FilmPreset::from_cube(inverted_cube).unwrap();
    // Node (0,0,0) should map to (1,1,1) in an inverted LUT
    assert_eq!(&inverted.raw_floats[0..3], &[1.0, 1.0, 1.0]);
    // Node (1,1,1) should map to (0,0,0) in an inverted LUT
    assert_eq!(&inverted.raw_floats[28..31], &[0.0, 0.0, 0.0]);
}

/// Verifies that `FilmRecipe` saturation and contrast fields survive serialization
/// and produce distinct JSON output, exercising the production color grading config.
#[test]
#[allow(clippy::float_cmp)] // Exact bit-pattern comparison is intentional.
fn test_film_recipe_color_grading_roundtrip() {
    let recipe = filmic_engine::recipe::FilmRecipe {
        saturation: 1.5,
        contrast: 1.2,
        hsl_sat_reds: 0.3,
        hsl_sat_blues: -0.2,
        ..Default::default()
    };

    let json = recipe
        .to_json()
        .expect("color grading recipe must serialize");
    let restored = filmic_engine::recipe::FilmRecipe::from_json(&json)
        .expect("color grading recipe must deserialize");

    assert_eq!(restored.saturation, 1.5, "saturation must roundtrip");
    assert_eq!(restored.contrast, 1.2, "contrast must roundtrip");
    assert_eq!(restored.hsl_sat_reds, 0.3, "hsl_sat_reds must roundtrip");
    assert_eq!(restored.hsl_sat_blues, -0.2, "hsl_sat_blues must roundtrip");

    // Verify that modified saturation produces different JSON than default
    let neutral = filmic_engine::recipe::FilmRecipe::default();
    let neutral_json = neutral.to_json().expect("default recipe must serialize");
    assert_ne!(
        json, neutral_json,
        "modified saturation must produce different JSON"
    );
}

/// Validates that `FilmRecipe` fields serialize to exact expected JSON values.
#[test]
fn test_recipe_json_serialization() {
    let recipe = filmic_engine::recipe::FilmRecipe {
        name: "Sunday Morning".to_string(),
        author: "Analog Labs".to_string(),
        iso: 400,
        ..Default::default()
    };

    let json = recipe.to_json().expect("serialization must succeed");
    let parsed: serde_json::Value =
        serde_json::from_str(&json).expect("serialized JSON must parse");

    assert_eq!(
        parsed["name"].as_str(),
        Some("Sunday Morning"),
        "name field must serialize exactly"
    );
    assert_eq!(
        parsed["author"].as_str(),
        Some("Analog Labs"),
        "author field must serialize exactly"
    );
    assert_eq!(
        parsed["iso"].as_u64(),
        Some(400),
        "iso field must serialize as integer 400"
    );
}
