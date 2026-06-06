#![allow(clippy::field_reassign_with_default)]
use filmic_engine::{pipeline::formats::OutputFormat, recipe::FilmRecipe};

const DEFAULT_QUALITY: u8 = 95;

#[test]
fn test_overflow_dimensions() {
    let recipe = FilmRecipe::default();

    let result = filmic_engine::process_external_raw_bytes(
        vec![0; 4],
        recipe.clone(),
        u32::MAX,
        u32::MAX,
        DEFAULT_QUALITY,
        OutputFormat::Jpeg,
    );
    {
        let err = result
            .as_ref()
            .expect_err("Overflow dimensions must return error, not crash/panic");
        log::debug!(
            "Expected error {}: {:?}",
            "Overflow dimensions must return error, not crash/panic",
            err
        );
    }

    let result2 = filmic_engine::process_external_raw_bytes(
        vec![0; 4],
        recipe.clone(),
        40000,
        40000,
        DEFAULT_QUALITY,
        OutputFormat::Jpeg,
    );
    {
        let err = result2
            .as_ref()
            .expect_err("Overflow dimensions must return error, not crash/panic");
        log::debug!(
            "Expected error {}: {:?}",
            "Overflow dimensions must return error, not crash/panic",
            err
        );
    }
}

#[test]
fn test_overflow_export_dng() {
    // This will hit the checked_mul panic in raw::export_dng
    let result = filmic_engine::pipeline::export_dng(vec![0; 4], u32::MAX, u32::MAX);
    {
        let err = result
            .as_ref()
            .expect_err("Must not panic, should return error");
        log::debug!(
            "Expected error {}: {:?}",
            "Must not panic, should return error",
            err
        );
    }
}
