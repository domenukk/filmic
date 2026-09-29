use filmic_engine::{color_science::jpeg::encode_to_jpeg, constants::JPEG_SOI_MARKER};

const TEST_DIM: u32 = 2;
const JPEG_MAX_QUALITY: u8 = 100;
const MIN_EXPECTED_JPEG_BYTES: usize = 100;
const MAX_U8: u8 = 255;
const TEST_SATURATION: f32 = 1.5;
const TEST_CONTRAST: f32 = 1.2;
const TEST_HSL_SAT_REDS: f32 = 0.3;
const TEST_HSL_SAT_BLUES: f32 = -0.2;
const TEST_ISO: u32 = 400;

#[test]
fn test_hermetic_jpeg_compression() {
    let rgba_buffer: Vec<u8> = vec![
        MAX_U8, 0, 0, MAX_U8, MAX_U8, 0, 0, MAX_U8, MAX_U8, 0, 0, MAX_U8, MAX_U8, 0, 0, MAX_U8,
    ];

    let jpeg = encode_to_jpeg(TEST_DIM, TEST_DIM, &rgba_buffer, JPEG_MAX_QUALITY)
        .expect("Failed to encode JPEG!");

    assert!(jpeg.len() > MIN_EXPECTED_JPEG_BYTES);
    assert!(jpeg.starts_with(&JPEG_SOI_MARKER));
}

/// Verifies that `FilmRecipe` saturation and contrast fields survive serialization
/// and produce distinct JSON output, exercising the production color grading config.
#[test]
fn test_film_recipe_color_grading_roundtrip() {
    let recipe = filmic_engine::recipe::FilmRecipe {
        saturation: TEST_SATURATION,
        contrast: TEST_CONTRAST,
        hsl_sat_reds: TEST_HSL_SAT_REDS,
        hsl_sat_blues: TEST_HSL_SAT_BLUES,
        ..Default::default()
    };

    let json = recipe
        .to_json()
        .expect("color grading recipe must serialize");
    let restored = filmic_engine::recipe::FilmRecipe::from_json(&json)
        .expect("color grading recipe must deserialize");

    assert_eq!(
        restored.saturation.to_bits(),
        TEST_SATURATION.to_bits(),
        "saturation must roundtrip"
    );
    assert_eq!(
        restored.contrast.to_bits(),
        TEST_CONTRAST.to_bits(),
        "contrast must roundtrip"
    );
    assert_eq!(
        restored.hsl_sat_reds.to_bits(),
        TEST_HSL_SAT_REDS.to_bits(),
        "hsl_sat_reds must roundtrip"
    );
    assert_eq!(
        restored.hsl_sat_blues.to_bits(),
        TEST_HSL_SAT_BLUES.to_bits(),
        "hsl_sat_blues must roundtrip"
    );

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
        iso: TEST_ISO,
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
        Some(u64::from(TEST_ISO)),
        "iso field must serialize as integer 400"
    );
}
