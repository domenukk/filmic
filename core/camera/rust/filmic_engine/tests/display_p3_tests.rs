//! ICC profile embedding tests.
//!
//! Despite the filename (`display_p3_tests`), the current pipeline embeds an
//! sRGB ICC profile. These tests validate that embedding. When Display P3
//! output support is added, corresponding tests should be added here.

use filmic_engine::pipeline::{RgbBuffer, encode_jpeg};

#[test]
fn test_srgb_icc_profile_embedding() {
    let buffer = RgbBuffer::try_new_rgb(2, 2).expect("2×2 buffer must allocate");
    let jpeg = encode_jpeg(&buffer, 90).expect("sRGB encoding failed");

    // Verify JPEG SOI marker
    assert!(
        jpeg.starts_with(&[0xFF, 0xD8]),
        "Must start with JPEG SOI marker"
    );

    // Find APP2 marker (0xFF, 0xE2) which contains ICC profile
    let app2_pos = jpeg
        .windows(2)
        .position(|w| w == [0xFF, 0xE2])
        .expect("JPEG must contain APP2 marker for ICC profile");

    // Verify ICC_PROFILE header follows APP2 marker + length
    let icc_header = b"ICC_PROFILE\0";
    assert_eq!(
        &jpeg[app2_pos + 4..app2_pos + 4 + icc_header.len()],
        icc_header,
        "APP2 segment must contain ICC_PROFILE header"
    );
}

#[test]
#[allow(clippy::cast_possible_truncation)] // `% 256` guarantees value fits in u8.
fn test_jpeg_quality_affects_output_size() {
    let mut buffer = RgbBuffer::try_new_rgb(8, 8).expect("8×8 buffer must allocate");
    // Fill with non-trivial pattern to make quality differences visible
    for (i, pixel) in buffer.pixels.iter_mut().enumerate() {
        *pixel = ((i * 37) % 256) as u8;
    }

    let low_quality = encode_jpeg(&buffer, 10).expect("Low quality encode failed");
    let high_quality = encode_jpeg(&buffer, 100).expect("High quality encode failed");

    // Higher quality should produce larger files
    assert!(
        high_quality.len() > low_quality.len(),
        "Quality 100 ({} bytes) should produce larger output than quality 10 ({} bytes)",
        high_quality.len(),
        low_quality.len(),
    );
}

/// Validates that the Display P3 ICC profile binary exists in the pipeline module.
/// This test documents that the profile is available for future color space support.
#[test]
fn test_display_p3_icc_profile_file_exists() {
    let p3_bytes = include_bytes!("../src/pipeline/display_p3_icc.icc");
    assert!(
        p3_bytes.len() > 100,
        "Display P3 ICC profile must be a valid binary ICC file (got {} bytes)",
        p3_bytes.len(),
    );
}
