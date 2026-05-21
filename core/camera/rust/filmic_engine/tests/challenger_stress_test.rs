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
    assert!(
        result.is_err(),
        "Overflow dimensions must return error, not crash/panic"
    );

    let result2 = filmic_engine::process_external_raw_bytes(
        vec![0; 4],
        recipe.clone(),
        40000,
        40000,
        DEFAULT_QUALITY,
        OutputFormat::Jpeg,
    );
    assert!(
        result2.is_err(),
        "Overflow dimensions must return error, not crash/panic"
    );
}

#[test]
fn test_extreme_bounds_vulkan() {
    let mut recipe = FilmRecipe::default();
    recipe.lens_shading_r = f32::MAX;
    recipe.lens_shading_g = f32::MAX;
    recipe.lens_shading_b = f32::MAX;
    recipe.dpc_threshold = f32::MAX;
    recipe.gic_threshold = f32::MAX;
    recipe.local_tonemap_strength = f32::MAX;

    let raw_data = vec![0u8; 32 * 32 * 2];
    let result = filmic_engine::process_external_raw_bytes(
        raw_data,
        recipe,
        32,
        32,
        DEFAULT_QUALITY,
        OutputFormat::Jpeg,
    );
    let res = result.unwrap_or_else(|e| panic!("Failed: {:?}", e));
    assert!(!res.jpeg.as_ref().unwrap().is_empty());
}

#[test]
fn test_nan_bounds_vulkan() {
    let mut recipe = FilmRecipe::default();
    recipe.lens_shading_r = f32::NAN;
    recipe.lens_shading_g = f32::NAN;
    recipe.lens_shading_b = f32::NAN;
    recipe.dpc_threshold = f32::NAN;
    recipe.gic_threshold = f32::NAN;
    recipe.local_tonemap_strength = f32::NAN;

    let raw_data = vec![0u8; 32 * 32 * 2];
    let result = filmic_engine::process_external_raw_bytes(
        raw_data,
        recipe,
        32,
        32,
        DEFAULT_QUALITY,
        OutputFormat::Jpeg,
    );
    let res = result.unwrap_or_else(|e| panic!("Failed: {:?}", e));
    assert!(!res.jpeg.as_ref().unwrap().is_empty());
}

#[test]
fn test_inf_bounds_vulkan() {
    let mut recipe = FilmRecipe::default();
    recipe.lens_shading_r = f32::INFINITY;
    recipe.lens_shading_g = f32::NEG_INFINITY;
    recipe.lens_shading_b = f32::INFINITY;
    recipe.dpc_threshold = f32::INFINITY;
    recipe.gic_threshold = f32::NEG_INFINITY;
    recipe.local_tonemap_strength = f32::INFINITY;

    let raw_data = vec![0u8; 32 * 32 * 2];
    let result = filmic_engine::process_external_raw_bytes(
        raw_data,
        recipe,
        32,
        32,
        DEFAULT_QUALITY,
        OutputFormat::Jpeg,
    );
    let res = result.unwrap_or_else(|e| panic!("Failed: {:?}", e));
    assert!(!res.jpeg.as_ref().unwrap().is_empty());
}

#[test]
fn test_overflow_export_dng() {
    // This will hit the checked_mul panic in raw::export_dng
    let result = filmic_engine::pipeline::export_dng(vec![0; 4], u32::MAX, u32::MAX);
    assert!(result.is_err(), "Must not panic, should return error");
}
