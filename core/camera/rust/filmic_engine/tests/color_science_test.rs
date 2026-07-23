use filmic_engine::color_science::jpeg::encode_to_jpeg;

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
