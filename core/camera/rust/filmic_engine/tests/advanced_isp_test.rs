#![allow(clippy::field_reassign_with_default)]
use filmic_engine::{process_external_raw_bytes, FilmRecipe};

#[test]
fn test_computational_awb_shift() {
    let width = 16u32;
    let height = 16u32;

    // Create a pure neutral gray buffer
    let mut raw_pixels = Vec::with_capacity((width * height * 4) as usize);
    for _ in 0..(width * height) {
        raw_pixels.push(128); // R
        raw_pixels.push(128); // G
        raw_pixels.push(128); // B
        raw_pixels.push(255); // Alpha
    }

    // Process with standard daylight balanced recipe (5500K)
    let mut daylight_recipe = FilmRecipe::default();
    daylight_recipe.smart_awb = false;
    daylight_recipe.temperature = 5500.0;
    let jpeg_daylight =
        process_external_raw_bytes(raw_pixels.clone(), daylight_recipe, width, height);

    // Process with warm tungsten recipe (3200K)
    // The algorithm will pull the image warmer because scene was assumed tungsten and we compensate
    let mut tungsten_recipe = FilmRecipe::default();
    tungsten_recipe.smart_awb = false;
    tungsten_recipe.temperature = 3200.0;
    let jpeg_tungsten =
        process_external_raw_bytes(raw_pixels.clone(), tungsten_recipe, width, height);

    // Process with cool shade recipe (8000K)
    let mut shade_recipe = FilmRecipe::default();
    shade_recipe.smart_awb = false;
    shade_recipe.temperature = 8000.0;
    let jpeg_shade = process_external_raw_bytes(raw_pixels.clone(), shade_recipe, width, height);

    // Assert that the byte stream differences show severe modification from White Balance corrections
    assert!(jpeg_daylight.len() > 100);
    assert!(jpeg_tungsten.len() > 100);
    assert_ne!(
        jpeg_daylight.len(),
        jpeg_tungsten.len(),
        "AWB algorithm failed to modify entropy across illuminants"
    );
    assert_ne!(
        jpeg_tungsten.len(),
        jpeg_shade.len(),
        "AWB failed to shift color temperatures accurately between Shade and Tungsten boundaries"
    );
}

#[test]
fn test_tonemapper_shadow_highlight_recovery() {
    let width = 16u32;
    let height = 16u32;

    // Create a severely underexposed buffer (values clamped in shadows)
    let mut dark_pixels = Vec::with_capacity((width * height * 4) as usize);
    for _ in 0..(width * height) {
        dark_pixels.push(15); // R
        dark_pixels.push(15); // G
        dark_pixels.push(15); // B
        dark_pixels.push(255); // Alpha
    }

    // Process flat
    let flat_recipe = FilmRecipe::default();
    let jpeg_flat = process_external_raw_bytes(dark_pixels.clone(), flat_recipe, width, height);

    // Process with +100 Shadow Lift simulation
    let mut lift_recipe = FilmRecipe::default();
    lift_recipe.shadow_lift = 2.0;
    let jpeg_lifted = process_external_raw_bytes(dark_pixels.clone(), lift_recipe, width, height);

    // Since the pixels were lifted heavily out of the noise floor,
    // the compression entropy has shifted, but length might match due to block artifacts.
    assert!(jpeg_flat.len() > 100);
    assert_ne!(
        jpeg_flat, jpeg_lifted,
        "Shadow tonemapper curve failed to inject recovery data"
    );
}
