//! Edge-case tests for the `filmic_engine` processing pipeline.
//!
//! These verify that degenerate or adversarial inputs are rejected gracefully
//! with `Err` rather than causing panics or undefined behaviour.

use filmic_engine::{pipeline::formats::OutputFormat, recipe::FilmRecipe};

const NORMAL_WIDTH: u32 = 1920;
const NORMAL_HEIGHT: u32 = 1080;
const DEFAULT_QUALITY: u8 = 95;

#[test]
fn test_zero_size_image_does_not_panic() {
    let recipe = FilmRecipe::default();
    let result = filmic_engine::pipeline::process_external_raw_bytes(
        vec![],
        recipe,
        0,
        0,
        DEFAULT_QUALITY,
        OutputFormat::Jpeg,
    );
    {
        let err = result
            .as_ref()
            .expect_err("Zero-size image must return an error");
        log::debug!(
            "Expected error {}: {:?}",
            "Zero-size image must return an error",
            err
        );
    }
}

#[test]
fn test_zero_width_returns_error() {
    let recipe = FilmRecipe::default();
    let result = filmic_engine::pipeline::process_external_raw_bytes(
        vec![128; NORMAL_HEIGHT as usize],
        recipe,
        0,
        NORMAL_HEIGHT,
        DEFAULT_QUALITY,
        OutputFormat::Jpeg,
    );
    {
        let err = result
            .as_ref()
            .expect_err("Zero width must return an error");
        log::debug!(
            "Expected error {}: {:?}",
            "Zero width must return an error",
            err
        );
    }
}

#[test]
fn test_zero_height_returns_error() {
    let recipe = FilmRecipe::default();
    let result = filmic_engine::pipeline::process_external_raw_bytes(
        vec![128; NORMAL_WIDTH as usize],
        recipe,
        NORMAL_WIDTH,
        0,
        DEFAULT_QUALITY,
        OutputFormat::Jpeg,
    );
    {
        let err = result
            .as_ref()
            .expect_err("Zero height must return an error");
        log::debug!(
            "Expected error {}: {:?}",
            "Zero height must return an error",
            err
        );
    }
}

#[test]
fn test_corrupt_raw_input_returns_error() {
    let recipe = FilmRecipe::default();
    let garbage = vec![0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x01, 0x02, 0x03];
    let result = filmic_engine::pipeline::process_external_raw_bytes(
        garbage,
        recipe,
        NORMAL_WIDTH,
        NORMAL_HEIGHT,
        DEFAULT_QUALITY,
        OutputFormat::Jpeg,
    );
    {
        let err = result
            .as_ref()
            .expect_err("Corrupt/truncated RAW input must return an error, not panic");
        log::debug!(
            "Expected error {}: {:?}",
            "Corrupt/truncated RAW input must return an error, not panic",
            err
        );
    }
}

#[test]
fn test_truncated_raw_input_returns_error() {
    let recipe = FilmRecipe::default();
    // Provide exactly one pixel's worth of data for a much larger image.
    let truncated = vec![0u8; 4];
    let result = filmic_engine::pipeline::process_external_raw_bytes(
        truncated,
        recipe,
        NORMAL_WIDTH,
        NORMAL_HEIGHT,
        DEFAULT_QUALITY,
        OutputFormat::Jpeg,
    );
    {
        let err = result
            .as_ref()
            .expect_err("Truncated RAW input must return an error");
        log::debug!(
            "Expected error {}: {:?}",
            "Truncated RAW input must return an error",
            err
        );
    }
}
