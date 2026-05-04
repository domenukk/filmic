#![allow(clippy::field_reassign_with_default)]
use filmic_engine::{process_external_raw_bytes, FilmRecipe};

#[test]
fn test_spatial_clarity_unsharp_mask() {
    let width = 32u32;
    let height = 32u32;

    // Create an image with an edge (left side black, right side white)
    let mut edge_pixels = Vec::with_capacity((width * height * 4) as usize);
    for _ in 0..height {
        for x in 0..width {
            let val = if x < width / 2 { 50 } else { 200 };
            edge_pixels.push(val); // R
            edge_pixels.push(val); // G
            edge_pixels.push(val); // B
            edge_pixels.push(255); // Alpha
        }
    }

    // Process flat
    let mut flat_recipe = FilmRecipe::default();
    flat_recipe.clarity = 0.0;
    let jpeg_flat = process_external_raw_bytes(edge_pixels.clone(), flat_recipe, width, height);

    // Process with Clarity (+1.0 Amount)
    let mut clarity_recipe = FilmRecipe::default();
    clarity_recipe.clarity = 1.0;
    let jpeg_clarity =
        process_external_raw_bytes(edge_pixels.clone(), clarity_recipe, width, height);

    // The edge amplification from the unsharp mask will severely increase high-frequency detail,
    // which usually increases JPEG entropy. Let's make sure it generated successfully and mutated the buffer.
    assert!(jpeg_flat.len() > 100);
    assert!(jpeg_clarity.len() > 100);
    assert_ne!(
        jpeg_flat.len(),
        jpeg_clarity.len(),
        "Clarity Unsharp Mask failed to mutate edge entropies"
    );
}

#[test]
fn test_spatial_chroma_denoising() {
    let width = 32u32;
    let height = 32u32;

    // Create an image with chroma noise (static luma, chaotic colors)
    let mut noise_pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let r_noise = if (x * y) % 2 == 0 { 150 } else { 100 };
            let g_noise = if (x * y) % 3 == 0 { 150 } else { 100 };

            noise_pixels.push(r_noise); // R
            noise_pixels.push(g_noise); // G
            noise_pixels.push(128); // B
            noise_pixels.push(255); // Alpha
        }
    }

    let mut noisy_recipe = FilmRecipe::default();
    noisy_recipe.denoise_chroma = 0.0;
    let jpeg_noisy = process_external_raw_bytes(noise_pixels.clone(), noisy_recipe, width, height);

    // Apply Chroma Denoising (which preserves luma but averages color spikes)
    let mut denoised_recipe = FilmRecipe::default();
    denoised_recipe.denoise_chroma = 1.0;
    let jpeg_denoised =
        process_external_raw_bytes(noise_pixels.clone(), denoised_recipe, width, height);

    assert!(jpeg_noisy.len() > 100);
    assert!(jpeg_denoised.len() > 100);
    // Suppressing high frequency chroma spikes compress better in JPEG 4:2:2 spaces!
    assert!(
        jpeg_denoised.len() != jpeg_noisy.len(),
        "Chroma denoising failed to alter stream entropy"
    );
}
