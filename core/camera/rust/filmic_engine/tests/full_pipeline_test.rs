#![allow(clippy::field_reassign_with_default)]
use filmic_engine::color_science::lut::FilmPreset;
use filmic_engine::{process_external_raw_bytes, FilmRecipe};

#[test]
fn test_full_pipeline_raw_to_jpeg() {
    // 1. Generate a mock Bayer/Raw pattern (A linear gradient image)
    let width = 64u32;
    let height = 64u32;
    let mut raw_pixels = Vec::with_capacity((width * height * 4) as usize);

    for y in 0..height {
        for x in 0..width {
            let intensity = ((x + y) * 2) as u8;
            raw_pixels.push(intensity); // R
            raw_pixels.push(intensity); // G
            raw_pixels.push(intensity); // B
            raw_pixels.push(255); // Alpha
        }
    }

    // 2. Clone the raw pixels to represent what the GPU will receive
    let gpu_buffer = raw_pixels.clone();

    // 3. Process it through our Engine (This simulates the dispatch layer)
    // Normally we'd use `AHardwareBuffer` lock, but here we test the identical memory logic.
    let jpeg_clean =
        process_external_raw_bytes(gpu_buffer.clone(), FilmRecipe::default(), width, height);

    // We verify the clean JPEG is generated successfully.
    assert!(jpeg_clean.len() > 100, "Clean JPEG was suspiciously small");

    // 4. Test LUT loading and interference
    let mock_cube = r#"# Heavy Red Shift Emulation
LUT_3D_SIZE 2
        
0.100 0.000 0.000
1.000 0.000 0.000
0.100 1.000 0.000
1.000 1.000 0.000
0.100 0.000 1.000
1.000 0.000 1.000
0.100 1.000 1.000
1.000 1.000 1.000"#;

    let preset = FilmPreset::from_cube(mock_cube).expect("Failed to parse LUT");

    // Simulate applying the Heavy Red Shift (In WGSL it samples the 3D texture)
    // We mock the WGSL side-effect computation over the memory map
    let mut processed_pixels = gpu_buffer.clone();

    // Mock WGSL grain application & LUT shift
    for chunk in processed_pixels.chunks_exact_mut(4) {
        let r = chunk[0] as f32 / 255.0;

        // LUT heavily shifts red floor
        let updated_r = (r + preset.raw_floats[0]).min(1.0);

        // Apply procedural grain noise + clarity shift
        chunk[0] = (updated_r * 255.0).clamp(0.0, 255.0) as u8;

        // Simulate ISO grain hitting the green channel slightly
        chunk[1] = chunk[1].saturating_add(5); // Slight bump in luminance/grain
    }

    let mut custom_recipe = FilmRecipe::default();
    custom_recipe.temperature = 6500.0;
    custom_recipe.shadow_lift = 0.4;
    custom_recipe.highlight_rolloff = 0.2;

    let jpeg_processed = process_external_raw_bytes(processed_pixels, custom_recipe, width, height);

    // Verify the processed JPEG has significant differences due to Grain and LUT structure
    assert!(
        jpeg_processed.len() > 100,
        "Processed JPEG was suspiciously small"
    );
    assert_ne!(
        jpeg_clean.len(),
        jpeg_processed.len(),
        "Grain/LUT failed to alter the entropy of the resulting compression stream"
    );
}
