//! End-to-end pipeline tests for the RAW→JPEG CPU path.
//!
//! Tests exercise `process_external_raw_bytes` with synthetic Bayer data,
//! invalid dimensions, and undersized buffers. GPU-dependent tests are
//! skipped on software Vulkan (llvmpipe/lavapipe).

use filmic_engine::{
    constants::{JPEG_SOI_MARKER, U8_MODULUS},
    pipeline::{formats::OutputFormat, process_external_raw_bytes},
    recipe::FilmRecipe,
};

/// Returns `true` when running on a software Vulkan implementation
/// (llvmpipe / lavapipe), which lacks the GPU features needed for the
/// full processing pipeline.
fn is_software_vulkan() -> bool {
    match filmic_engine::vulkan::engine::VulkanEngine::new() {
        Ok(engine) => {
            let Ok((_, name)) = engine.pick_physical_device() else {
                return true;
            };
            let lower = name.to_lowercase();
            lower.contains("llvmpipe") || lower.contains("lavapipe")
        }
        Err(_) => true,
    }
}

/// Synthetic 8-bit Bayer → JPEG: the output must be a valid JPEG stream
/// starting with the SOI marker (0xFF 0xD8).
#[test]
fn test_synthetic_bayer_produces_valid_jpeg() {
    const WIDTH: u32 = 8;
    const HEIGHT: u32 = 8;
    const QUALITY: u8 = 95;

    if is_software_vulkan() {
        // NOTE: silently skips without GPU
        eprintln!("SKIPPED: software Vulkan not supported");
        return;
    }
    let bayer_len = (WIDTH * HEIGHT) as usize;

    // Gradient Bayer pattern
    let raw_bytes: Vec<u8> = (0..bayer_len)
        .map(|i| u8::try_from(i % U8_MODULUS).expect("modulo U8_MODULUS fits in u8"))
        .collect();
    let recipe = FilmRecipe::default();

    let output = process_external_raw_bytes(
        raw_bytes,
        recipe,
        WIDTH,
        HEIGHT,
        QUALITY,
        OutputFormat::Jpeg,
    )
    .expect("pipeline must produce output for valid 8-bit Bayer input");

    let jpeg = output.jpeg.expect("JPEG output must be present");
    assert!(
        jpeg.starts_with(&JPEG_SOI_MARKER),
        "output must start with JPEG SOI marker"
    );
    assert!(
        jpeg.len() > 2,
        "JPEG output must contain more than just SOI"
    );
}

/// Zero-dimension input must return an error, not crash or panic.
#[test]
fn test_zero_dimensions_returns_error() {
    let result =
        process_external_raw_bytes(vec![], FilmRecipe::default(), 0, 0, 95, OutputFormat::Jpeg);

    let err = result.expect_err("0×0 dimensions must produce an error");
    let msg = format!("{err}");
    assert!(
        msg.contains("non-zero") || msg.contains("Invalid") || msg.contains("dimensions"),
        "error message should mention invalid dimensions, got: {msg}"
    );
}

/// A buffer too small for the declared dimensions must be rejected gracefully.
#[test]
fn test_undersized_buffer_returns_error() {
    const WIDTH: u32 = 64;
    const HEIGHT: u32 = 64;

    if is_software_vulkan() {
        // NOTE: silently skips without GPU
        eprintln!("SKIPPED: software Vulkan not supported");
        return;
    }
    // Expected minimum: 64*64 = 4096 bytes for 8-bit Bayer
    let tiny_buffer = vec![0u8; 10];

    let result = process_external_raw_bytes(
        tiny_buffer,
        FilmRecipe::default(),
        WIDTH,
        HEIGHT,
        95,
        OutputFormat::Jpeg,
    );

    let err = result.expect_err("undersized buffer must produce an error");
    let msg = format!("{err}");
    assert!(
        msg.contains("too small") || msg.contains("buffer") || msg.contains("bytes"),
        "error should mention buffer size mismatch, got: {msg}"
    );
}

/// `JpegXl` format is explicitly unsupported and must return an error.
#[test]
fn test_jpegxl_format_returns_unsupported_error() {
    const WIDTH: u32 = 4;
    const HEIGHT: u32 = 4;

    if is_software_vulkan() {
        // NOTE: silently skips without GPU
        eprintln!("SKIPPED: software Vulkan not supported");
        return;
    }
    let bayer = vec![128u8; (WIDTH * HEIGHT) as usize];

    let result = process_external_raw_bytes(
        bayer,
        FilmRecipe::default(),
        WIDTH,
        HEIGHT,
        95,
        OutputFormat::JpegXl,
    );

    let err = result.expect_err("JpegXl must be rejected as unsupported");
    let msg = format!("{err}");
    assert!(
        msg.contains("not supported") || msg.contains("JPEG XL"),
        "error should mention JPEG XL not supported, got: {msg}"
    );
}

/// `JpegPlusRaw` format must include both JPEG and raw data in the output.
#[test]
fn test_jpeg_plus_raw_includes_raw_attachment() {
    const WIDTH: u32 = 8;
    const HEIGHT: u32 = 8;

    if is_software_vulkan() {
        // NOTE: silently skips without GPU
        eprintln!("SKIPPED: software Vulkan not supported");
        return;
    }
    let bayer_len = (WIDTH * HEIGHT) as usize;
    let raw_bytes: Vec<u8> = vec![100u8; bayer_len];

    let output = process_external_raw_bytes(
        raw_bytes,
        FilmRecipe::default(),
        WIDTH,
        HEIGHT,
        95,
        OutputFormat::JpegPlusRaw,
    )
    .expect("JpegPlusRaw pipeline must succeed");

    assert!(
        output.jpeg.is_some(),
        "JpegPlusRaw output must contain JPEG data"
    );
    let raw = output
        .raw
        .expect("JpegPlusRaw output must contain raw data");
    assert_eq!(
        raw.len(),
        bayer_len,
        "raw attachment must match original input size"
    );
}
