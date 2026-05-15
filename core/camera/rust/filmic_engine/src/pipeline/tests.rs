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
