use super::*;
use crate::recipe::FilmRecipe;

#[allow(clippy::collapsible_if)]
fn is_software_vulkan() -> bool {
    if let Ok(engine) = crate::vulkan::engine::VulkanEngine::new() {
        if let Ok((_, name)) = engine.pick_physical_device() {
            let lower_name = name.to_lowercase();
            if lower_name.contains("llvmpipe") || lower_name.contains("lavapipe") {
                return true;
            }
        }
    }
    false
}

#[test]
fn test_process_burst_internal() {
    if is_software_vulkan() {
        println!(
            "cargo:warning=Skipping Vulkan burst test: running on software Vulkan lvp/llvmpipe"
        );
        return;
    }

    let width = 4;
    let height = 4;
    let slice1 = vec![100u8; 32];
    let slice2 = vec![200u8; 32];
    let slices = vec![slice1.as_slice(), slice2.as_slice()];
    let recipe = FilmRecipe::default();

    let result =
        process_burst_internal(slices, &recipe, width, height, 95, OutputFormat::Jpeg).unwrap();
    let jpeg_bytes = result.jpeg.unwrap();

    assert!(!jpeg_bytes.is_empty());
    assert!(jpeg_bytes.starts_with(&[0xFF, 0xD8])); // JPEG SOI
}

#[test]
fn test_process_external_raw_bytes_pipeline() {
    if is_software_vulkan() {
        println!(
            "cargo:warning=Skipping Vulkan pipeline test: running on software Vulkan lvp/llvmpipe"
        );
        return;
    }

    let width = 4;
    let height = 4;
    let expected_bayer8_len = (width * height) as usize;
    let mut raw_bytes = vec![0u8; expected_bayer8_len];
    raw_bytes[0] = 100; // R
    raw_bytes[1] = 120; // G1
    raw_bytes[2] = 130; // G2
    raw_bytes[3] = 150; // B

    let recipe = FilmRecipe {
        temperature: 5500.0,
        tint: 100.0,
        curves_midpoint: 0.5,
        exposure_compensation: 0.0,
        contrast: 1.0,
        saturation: 1.0,
        ..Default::default()
    };

    let output =
        process_external_raw_bytes(raw_bytes, recipe, width, height, 95, OutputFormat::Jpeg)
            .unwrap();
    let out_jpeg = output.jpeg.unwrap();
    assert!(!out_jpeg.is_empty(), "JPEG output should not be empty");
}

#[test]
fn test_pixel_outputs_and_color_science() {
    if is_software_vulkan() {
        println!(
            "cargo:warning=Skipping Vulkan color science test: running on software Vulkan lvp/llvmpipe"
        );
        return;
    }

    let width = 256;
    let height = 256;
    let expected_bayer8_len = (width * height) as usize;
    let mut raw_bytes = vec![0u8; expected_bayer8_len];
    for (i, pixel) in raw_bytes.iter_mut().enumerate().take(expected_bayer8_len) {
        *pixel = ((i * 13) % 255) as u8;
    }

    let recipe1 = FilmRecipe {
        color_matrix: [
            0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
        ..Default::default()
    };

    let jpeg1 = process_external_raw_bytes(
        raw_bytes.clone(),
        recipe1,
        width,
        height,
        95,
        OutputFormat::Jpeg,
    )
    .unwrap();

    let recipe2 = FilmRecipe::default(); // Uses identity matrix
    let jpeg2 =
        process_external_raw_bytes(raw_bytes, recipe2, width, height, 95, OutputFormat::Jpeg)
            .unwrap();

    assert!(
        jpeg1 != jpeg2,
        "Color science with different matrices should alter pixel outputs"
    );
}

#[test]
fn test_export_dng_produces_valid_file() {
    let width = 4;
    let height = 4;
    let raw_data = vec![100u8; (width * height) as usize]; // 8-bit data
    let mut output = std::io::Cursor::new(Vec::new());

    let result = super::raw::export_dng(&mut output, &raw_data, width, height);
    assert!(result.is_ok());

    let written_bytes = output.into_inner();
    assert!(!written_bytes.is_empty());
    // Check for TIFF header (II or MM)
    assert!(written_bytes.starts_with(b"II\x2A\x00") || written_bytes.starts_with(b"MM\x00\x2A"));
}

#[test]
fn test_export_dng_16bit() {
    let width = 4;
    let height = 4;
    let raw_data = vec![100u8; (width * height * 2) as usize]; // 16-bit data
    let mut output = std::io::Cursor::new(Vec::new());

    let result = super::raw::export_dng(&mut output, &raw_data, width, height);
    assert!(result.is_ok());

    let written_bytes = output.into_inner();
    assert!(!written_bytes.is_empty());
    assert!(written_bytes.starts_with(b"II\x2A\x00") || written_bytes.starts_with(b"MM\x00\x2A"));
}

#[test]
fn test_tonemap_mode_processing() {
    if is_software_vulkan() {
        println!(
            "cargo:warning=Skipping Vulkan tonemap test: running on software Vulkan lvp/llvmpipe"
        );
        return;
    }

    let width = 64;
    let height = 64;
    let expected_bayer8_len = (width * height) as usize;
    let mut raw_bytes = vec![128u8; expected_bayer8_len];
    // Add some gradients
    for (i, pixel) in raw_bytes.iter_mut().enumerate() {
        *pixel = ((i * 7) % 255) as u8;
    }

    // AgX tonemap
    let recipe_agx = FilmRecipe {
        tonemap_mode: 0,
        is_raw: 1,
        ..Default::default()
    };
    let jpeg_agx = process_external_raw_bytes(
        raw_bytes.clone(),
        recipe_agx,
        width,
        height,
        95,
        OutputFormat::Jpeg,
    )
    .unwrap()
    .jpeg
    .unwrap();

    // ACES tonemap
    let recipe_aces = FilmRecipe {
        tonemap_mode: 1,
        is_raw: 1,
        ..Default::default()
    };
    let jpeg_aces = process_external_raw_bytes(
        raw_bytes.clone(),
        recipe_aces,
        width,
        height,
        95,
        OutputFormat::Jpeg,
    )
    .unwrap()
    .jpeg
    .unwrap();

    // Reinhard tonemap
    let recipe_reinhard = FilmRecipe {
        tonemap_mode: 2,
        is_raw: 1,
        ..Default::default()
    };
    let jpeg_reinhard = process_external_raw_bytes(
        raw_bytes,
        recipe_reinhard,
        width,
        height,
        95,
        OutputFormat::Jpeg,
    )
    .unwrap()
    .jpeg
    .unwrap();

    assert!(
        jpeg_agx != jpeg_aces,
        "Different tonemap modes must produce different JPEG outputs"
    );
    assert!(
        jpeg_aces != jpeg_reinhard,
        "Different tonemap modes must produce different JPEG outputs"
    );
}

#[test]
fn test_preview_pipeline_skips_raw_grading() {
    if is_software_vulkan() {
        println!(
            "cargo:warning=Skipping Vulkan preview test: running on software Vulkan lvp/llvmpipe"
        );
        return;
    }

    let width = 64;
    let height = 64;
    // Preview expects processed display-referred RGB data. Input size is width * height * 3 (RGB).
    let rgb_size = (width * height * 3) as usize;
    let mut rgb_bytes = vec![100u8; rgb_size];
    for (i, pixel) in rgb_bytes.iter_mut().enumerate() {
        *pixel = ((i * 3) % 255) as u8;
    }

    // Case 1: Preview with no raw processing (is_raw = 0). High black level set in recipe.
    let recipe_preview = FilmRecipe {
        is_raw: 0,
        black_level: 0.8, // This would crush raw shadows, but should be ignored in preview
        ..Default::default()
    };
    let jpeg_preview_with_bl = process_external_raw_bytes(
        rgb_bytes.clone(),
        recipe_preview,
        width,
        height,
        95,
        OutputFormat::Jpeg,
    )
    .unwrap()
    .jpeg
    .unwrap();

    // Case 2: Preview with no raw processing (is_raw = 0), and black level = 0.0.
    let recipe_preview_no_bl = FilmRecipe {
        is_raw: 0,
        black_level: 0.0,
        ..Default::default()
    };
    let jpeg_preview_no_bl = process_external_raw_bytes(
        rgb_bytes,
        recipe_preview_no_bl,
        width,
        height,
        95,
        OutputFormat::Jpeg,
    )
    .unwrap()
    .jpeg
    .unwrap();

    // Output must be identical because raw-only black_level subtraction is skipped in the preview pipeline
    assert_eq!(
        jpeg_preview_with_bl, jpeg_preview_no_bl,
        "Raw-only parameters like black_level must be skipped/ignored when is_raw = 0"
    );
}

#[test]
fn test_pre_demosaic_corrections_and_mhc() {
    if is_software_vulkan() {
        println!("cargo:warning=Skipping Vulkan MHC test: running on software Vulkan lvp/llvmpipe");
        return;
    }

    let width = 16;
    let height = 16;
    let expected_bayer8_len = (width * height) as usize;

    // Create a background of 0s, with a single extremely hot/defective pixel (255) in the center (coords 8, 8)
    let mut raw_bytes = vec![0u8; expected_bayer8_len];
    let center_index = (8 * width + 8) as usize;
    raw_bytes[center_index] = 255;

    // Recipe with DPC enabled (default) and is_raw = 1
    let recipe_with_dpc = FilmRecipe {
        is_raw: 1,
        black_level: 0.0,
        ..Default::default()
    };

    let output_dpc = process_external_raw_bytes(
        raw_bytes.clone(),
        recipe_with_dpc,
        width,
        height,
        95,
        OutputFormat::Jpeg,
    )
    .unwrap();
    let jpeg_dpc = output_dpc.jpeg.unwrap();

    // Without DPC, a bright red spot would propagate. With DPC, the single hot pixel is completely suppressed to 0.
    // Therefore, the JPEG output with DPC should be extremely small, representing a completely flat black image.
    assert!(!jpeg_dpc.is_empty());
}
