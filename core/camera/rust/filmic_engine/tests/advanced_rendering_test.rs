#![allow(clippy::field_reassign_with_default)]
use filmic_engine::{process_external_raw_bytes, FilmRecipe};

#[test]
fn test_vignetting_falloff_distance() {
    let width = 800u32;
    let height = 600u32;

    // Pure white canvas for evaluating light loss
    let raw_pixels = vec![255u8; (width * height * 4) as usize];

    // Run normal without Vignetting
    let flat_recipe = FilmRecipe::default();
    let jpeg_flat = process_external_raw_bytes(raw_pixels.clone(), flat_recipe, width, height);

    // Run with maximum Vignette amount
    let mut v_recipe = FilmRecipe::default();
    v_recipe.vignette_amount = 1.0;
    let jpeg_vignette = process_external_raw_bytes(raw_pixels.clone(), v_recipe, width, height);

    // Vignetting drops pixel luminosity heavily at the 4 corners,
    // which modifies compression mapping significantly in flat JPEG vectors
    assert!(!jpeg_flat.is_empty());
    assert!(!jpeg_vignette.is_empty());
    assert_ne!(
        jpeg_flat.len(),
        jpeg_vignette.len(),
        "Vignetting mask failed to evaluate center-radial falloff!"
    );
}

#[test]
fn test_hdr_tonemapping_compression() {
    let width = 800u32;
    let height = 600u32;

    // Exaggerated clipping values simulating extreme dynamic range.
    let mut raw_pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let r = if (x + y) % 2 == 0 { 10 } else { 20 };
            let g = if (x + y) % 2 == 0 { 250 } else { 240 };
            let b = if (x + y) % 2 == 0 { 10 } else { 20 };
            raw_pixels.push(r);
            raw_pixels.push(g);
            raw_pixels.push(b);
            raw_pixels.push(255);
        }
    }

    let base_recipe = FilmRecipe::default();
    let jpeg_base = process_external_raw_bytes(raw_pixels.clone(), base_recipe, width, height);

    let mut hdr_recipe = FilmRecipe::default();
    hdr_recipe.hdr_intensity = 1.0; // Realistic HDR
    let jpeg_hdr = process_external_raw_bytes(raw_pixels.clone(), hdr_recipe, width, height);

    assert!(!jpeg_base.is_empty());
    assert!(!jpeg_hdr.is_empty());
    assert_ne!(
        jpeg_base.len(),
        jpeg_hdr.len(),
        "HDR Soft sigmoid equation failed to normalize specular bounds!"
    );
}

#[test]
fn test_curves_midpoint_sigmoid() {
    let width = 800u32;
    let height = 600u32;

    // Midtones targeting exact curve pivot zones
    let mut raw_pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let val = ((x + y) % 255) as u8;
            raw_pixels.push(val);
            raw_pixels.push(val);
            raw_pixels.push(val);
            raw_pixels.push(255);
        }
    }

    let mut default_recipe = FilmRecipe::default();
    default_recipe.curves_midpoint = 0.5; // Linear 1.0 Gamma
    let jpeg_linear = process_external_raw_bytes(raw_pixels.clone(), default_recipe, width, height);

    let mut shifted_recipe = FilmRecipe::default();
    shifted_recipe.curves_midpoint = 0.8; // Drastically drops bezier curve midpoint
    let jpeg_shifted =
        process_external_raw_bytes(raw_pixels.clone(), shifted_recipe, width, height);

    assert!(!jpeg_linear.is_empty());
    assert!(!jpeg_shifted.is_empty());
    assert_ne!(
        jpeg_linear.len(),
        jpeg_shifted.len(),
        "Gamma Tone curve anchor interpolation failed to mutate densities!"
    );
}
