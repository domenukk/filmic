//! Additional edge-case coverage tests for the `filmic_engine`.
//!
//! Covers boundary dimensions, pipeline parameter extremes, AWB on degenerate
//! inputs, and JPEG encoding of minimal buffers.

use filmic_engine::{
    constants::{JPEG_SOI_MARKER, RGB_CHANNELS},
    pipeline::{RgbBuffer, encode_jpeg},
    recipe::FilmRecipe,
};

const MIN_DIM: u32 = 1;
const OVERSIZED_DIM: u32 = 20_000;
const TEST_QUALITY: u8 = 95;
const NEGATIVE_EXPOSURE_EV: f32 = -100.0;
const MAX_UNIT_PARAM: f32 = 1.0;
const MAX_DOUBLE_PARAM: f32 = 2.0;
const MISMATCH_DIM: u32 = 100;
const MISMATCH_SHORT_LEN: usize = 10;

// ---------------------------------------------------------------------------
// T3 — Zero-size and boundary image dimensions
// ---------------------------------------------------------------------------

/// A 1×1 RGB buffer must allocate successfully and produce valid JPEG output.
#[test]
fn test_1x1_image_produces_valid_jpeg() {
    let buffer = RgbBuffer::try_new_rgb(MIN_DIM, MIN_DIM).expect("1×1 buffer must allocate");
    assert_eq!(
        buffer.pixels.len(),
        RGB_CHANNELS,
        "1×1 RGB buffer is 3 bytes"
    );

    let jpeg = encode_jpeg(&buffer, TEST_QUALITY).expect("encoding 1×1 JPEG must succeed");
    assert!(
        jpeg.starts_with(&JPEG_SOI_MARKER),
        "1×1 JPEG must start with SOI marker"
    );
}

/// Extremely large dimensions must be rejected by the 1 GiB allocation guard
/// rather than causing an OOM panic.
#[test]
fn test_rgb_buffer_rejects_oversized_allocation() {
    let result = RgbBuffer::try_new_rgb(OVERSIZED_DIM, OVERSIZED_DIM);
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
fn test_recipe_extreme_exposure_compensation_roundtrips() {
    let recipe = FilmRecipe {
        exposure_compensation: f32::MAX,
        ..Default::default()
    };

    let json = recipe.to_json().expect("serialization must succeed");
    let restored = FilmRecipe::from_json(&json).expect("deserialization must succeed");
    assert_eq!(
        restored.exposure_compensation.to_bits(),
        f32::MAX.to_bits(),
        "f32::MAX exposure_compensation must survive a JSON roundtrip"
    );
}

/// Negative `exposure_compensation` must survive a roundtrip — the pipeline uses
/// negative values for underexposure.
#[test]
fn test_recipe_negative_exposure_compensation_roundtrips() {
    let recipe = FilmRecipe {
        exposure_compensation: NEGATIVE_EXPOSURE_EV,
        ..Default::default()
    };

    let json = recipe
        .to_json()
        .expect("negative EV serialization must succeed");
    let restored = FilmRecipe::from_json(&json).expect("negative EV deserialization must succeed");
    assert_eq!(
        restored.exposure_compensation.to_bits(),
        NEGATIVE_EXPOSURE_EV.to_bits(),
        "Negative exposure_compensation must survive a JSON roundtrip"
    );
}

/// A recipe with all parameters at their maximum sane values must roundtrip.
#[test]
fn test_recipe_max_sane_parameters_roundtrip() {
    let recipe = FilmRecipe {
        grain_amount: MAX_UNIT_PARAM,
        grain_roughness: MAX_UNIT_PARAM,
        saturation: MAX_DOUBLE_PARAM,
        contrast: MAX_DOUBLE_PARAM,
        halation_amount: MAX_UNIT_PARAM,
        vignette_amount: MAX_UNIT_PARAM,
        hdr_intensity: MAX_UNIT_PARAM,
        ..Default::default()
    };

    let json = recipe
        .to_json()
        .expect("max-params serialization must succeed");
    let restored = FilmRecipe::from_json(&json).expect("max-params deserialization must succeed");
    assert_eq!(restored.grain_amount.to_bits(), MAX_UNIT_PARAM.to_bits());
    assert_eq!(restored.halation_amount.to_bits(), MAX_UNIT_PARAM.to_bits());
    assert_eq!(restored.saturation.to_bits(), MAX_DOUBLE_PARAM.to_bits());
}

/// Zero temperature and zero grain parameters must roundtrip without issue.
#[test]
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

    assert_eq!(restored.temperature.to_bits(), 0.0_f32.to_bits());
    assert_eq!(restored.grain_amount.to_bits(), 0.0_f32.to_bits());
    assert_eq!(restored.halation_amount.to_bits(), 0.0_f32.to_bits());
}

// ---------------------------------------------------------------------------
// T5 — Error path tests
// ---------------------------------------------------------------------------

/// AWB on an empty buffer (zero pixels) must not panic.
/// `WeightedGrayWorld` returns unity gains when `total_weight` < 1.0.
#[test]
fn test_awb_weighted_gray_world_empty_buffer() {
    use filmic_engine::color_science::awb::{AwbMethod, calculate_awb_gains};

    let gains = calculate_awb_gains(&[], 0, AwbMethod::WeightedGrayWorld, None, MAX_UNIT_PARAM);
    assert_eq!(gains.r.to_bits(), MAX_UNIT_PARAM.to_bits());
    assert_eq!(gains.g.to_bits(), MAX_UNIT_PARAM.to_bits());
    assert_eq!(gains.b.to_bits(), MAX_UNIT_PARAM.to_bits());
}

/// JPEG encoding with a zero-pixel buffer must return an error (not panic).
#[test]
fn test_encode_jpeg_zero_dimensions_returns_error() {
    let buffer = RgbBuffer {
        width: 0,
        height: 0,
        pixels: vec![],
    };
    let result = encode_jpeg(&buffer, TEST_QUALITY);
    let err_msg = result.expect_err("JPEG encoding a 0×0 image must return an error");
    assert!(
        !err_msg.is_empty(),
        "error message for 0×0 JPEG encoding must be non-empty"
    );
}

/// JPEG encoding with a pixel count that does not match the dimensions returns an error
/// (library code never panics on bad input).
#[test]
fn test_encode_jpeg_mismatched_dimensions_returns_error() {
    let buffer = RgbBuffer {
        width: MISMATCH_DIM,
        height: MISMATCH_DIM,
        pixels: vec![0u8; MISMATCH_SHORT_LEN],
    };
    let err = encode_jpeg(&buffer, TEST_QUALITY).expect_err("mismatched buffer must fail");
    assert!(
        err.contains("RgbBuffer pixel count does not match"),
        "{err}"
    );
}
