//! Additional edge-case coverage tests for the `filmic_engine`.
//!
//! Covers boundary dimensions, pipeline parameter extremes, AWB on degenerate
//! inputs, and JPEG encoding of minimal buffers.

use filmic_engine::{
    pipeline::{RgbBuffer, encode_jpeg},
    recipe::FilmRecipe,
};

// ---------------------------------------------------------------------------
// T3 — Zero-size and boundary image dimensions
// ---------------------------------------------------------------------------

/// A 1×1 RGB buffer must allocate successfully and produce valid JPEG output.
#[test]
fn test_1x1_image_produces_valid_jpeg() {
    let buffer = RgbBuffer::try_new_rgb(1, 1).expect("1×1 buffer must allocate");
    assert_eq!(buffer.pixels.len(), 3, "1×1 RGB buffer is 3 bytes");

    let jpeg = encode_jpeg(&buffer, 95).expect("encoding 1×1 JPEG must succeed");
    // JPEG starts with SOI marker 0xFF 0xD8
    assert!(
        jpeg.starts_with(&[0xFF, 0xD8]),
        "1×1 JPEG must start with SOI marker"
    );
}

/// Extremely large dimensions must be rejected by the 1 GiB allocation guard
/// rather than causing an OOM panic.
#[test]
fn test_rgb_buffer_rejects_oversized_allocation() {
    // 20000×20000×3 = 1.2 GB → exceeds the 1 GiB MAX_BUFFER_BYTES guard
    let result = RgbBuffer::try_new_rgb(20_000, 20_000);
    let err_msg = result
        .expect_err("20000×20000 buffer must be rejected")
        .to_string();
    assert!(
        err_msg.contains("exceeds") || err_msg.contains("too large") || err_msg.contains("Buffer"),
        "error should mention buffer size limit, got: {err_msg}"
    );
}

// ---------------------------------------------------------------------------
// T4 — Pipeline parameter boundary values
// ---------------------------------------------------------------------------

/// A recipe with extreme exposure compensation values must still serialize
/// and deserialize without loss, proving the pipeline accepts boundary values.
#[test]
// Exact bit-pattern comparison is intentional.
#[allow(clippy::float_cmp)]
fn test_recipe_extreme_exposure_compensation_roundtrips() {
    let recipe = FilmRecipe {
        exposure_compensation: f32::MAX,
        ..Default::default()
    };

    let json = recipe.to_json().expect("serialization must succeed");
    let restored = FilmRecipe::from_json(&json).expect("deserialization must succeed");
    assert_eq!(
        restored.exposure_compensation,
        f32::MAX,
        "f32::MAX exposure_compensation must survive a JSON roundtrip"
    );
}

/// Negative `exposure_compensation` must survive a roundtrip — the pipeline uses
/// negative values for underexposure.
#[test]
// Exact bit-pattern comparison is intentional.
#[allow(clippy::float_cmp)]
fn test_recipe_negative_exposure_compensation_roundtrips() {
    let recipe = FilmRecipe {
        exposure_compensation: -100.0,
        ..Default::default()
    };

    let json = recipe
        .to_json()
        .expect("negative EV serialization must succeed");
    let restored = FilmRecipe::from_json(&json).expect("negative EV deserialization must succeed");
    assert_eq!(
        restored.exposure_compensation, -100.0,
        "Negative exposure_compensation must survive a JSON roundtrip"
    );
}

/// A recipe with all parameters at their maximum sane values must roundtrip.
#[test]
// Exact bit-pattern comparison is intentional.
#[allow(clippy::float_cmp)]
fn test_recipe_max_sane_parameters_roundtrip() {
    let recipe = FilmRecipe {
        grain_amount: 1.0,
        grain_roughness: 1.0,
        saturation: 2.0,
        contrast: 2.0,
        halation_amount: 1.0,
        vignette_amount: 1.0,
        hdr_intensity: 1.0,
        ..Default::default()
    };

    let json = recipe
        .to_json()
        .expect("max-params serialization must succeed");
    let restored = FilmRecipe::from_json(&json).expect("max-params deserialization must succeed");
    assert_eq!(restored.grain_amount, 1.0);
    assert_eq!(restored.halation_amount, 1.0);
    assert_eq!(restored.saturation, 2.0);
}

/// Zero temperature and zero grain parameters must roundtrip without issue.
#[test]
// Exact bit-pattern comparison is intentional.
#[allow(clippy::float_cmp)]
fn test_recipe_zero_parameters_roundtrip() {
    let recipe = FilmRecipe {
        temperature: 0.0,
        grain_amount: 0.0,
        grain_roughness: 0.0,
        halation_amount: 0.0,
        exposure_compensation: 0.0,
        ..Default::default()
    };

    let json = recipe
        .to_json()
        .expect("zero-params serialization must succeed");
    let restored = FilmRecipe::from_json(&json).expect("zero-params deserialization must succeed");

    assert_eq!(restored.temperature, 0.0);
    assert_eq!(restored.grain_amount, 0.0);
    assert_eq!(restored.halation_amount, 0.0);
}

// ---------------------------------------------------------------------------
// T5 — Error path tests
// ---------------------------------------------------------------------------

/// AWB on an empty buffer (zero pixels) must not panic.
/// `WeightedGrayWorld` returns unity gains when `total_weight` < 1.0.
#[test]
// Exact bit-pattern comparison is intentional.
#[allow(clippy::float_cmp)]
fn test_awb_weighted_gray_world_empty_buffer() {
    use filmic_engine::color_science::awb::{AwbMethod, calculate_awb_gains};

    let gains = calculate_awb_gains(&[], 0, AwbMethod::WeightedGrayWorld, None, 1.0);
    // With zero qualifying pixels, total_weight < 1.0 → early return of unity gains
    assert_eq!(gains.r, 1.0);
    assert_eq!(gains.g, 1.0);
    assert_eq!(gains.b, 1.0);
}

/// JPEG encoding with a zero-pixel buffer must return an error (not panic).
#[test]
fn test_encode_jpeg_zero_dimensions_returns_error() {
    let buffer = RgbBuffer {
        width: 0,
        height: 0,
        pixels: vec![],
    };
    let result = encode_jpeg(&buffer, 95);
    let err_msg = result.expect_err("JPEG encoding a 0×0 image must return an error");
    assert!(
        !err_msg.is_empty(),
        "error message for 0×0 JPEG encoding must be non-empty"
    );
}

/// JPEG encoding with mismatched pixel count vs dimensions panics in the image
/// crate's internal assertion. This test documents that behavior.
#[test]
#[should_panic(expected = "RgbBuffer pixel count does not match")]
fn test_encode_jpeg_mismatched_dimensions_panics() {
    let buffer = RgbBuffer {
        width: 100,
        height: 100,
        pixels: vec![0u8; 10], // Much too short for 100×100×3
    };
    // The image crate's encoder hits a debug assertion on buffer length mismatch.
    // The panic occurs before encode_jpeg returns, so the result is never produced.
    drop(encode_jpeg(&buffer, 95));
}
