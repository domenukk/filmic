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
fn test_jpeg_quality_affects_output_size() {
    use filmic_engine::constants::U8_MODULUS;
    const TEST_DIM: u32 = 8;
    const GRADIENT_STRIDE: usize = 37;
    const LOW_QUALITY: u8 = 10;
    const HIGH_QUALITY: u8 = 100;

    let mut buffer = RgbBuffer::try_new_rgb(TEST_DIM, TEST_DIM).expect("8×8 buffer must allocate");
    // Fill with non-trivial pattern to make quality differences visible
    for (i, pixel) in buffer.pixels.iter_mut().enumerate() {
        *pixel =
            u8::try_from((i * GRADIENT_STRIDE) % U8_MODULUS).expect("modulo U8_MODULUS fits in u8");
    }

    let low_quality = encode_jpeg(&buffer, LOW_QUALITY).expect("Low quality encode failed");
    let high_quality = encode_jpeg(&buffer, HIGH_QUALITY).expect("High quality encode failed");

    // Higher quality should produce larger files
    assert!(
        high_quality.len() > low_quality.len(),
        "Quality 100 ({} bytes) should produce larger output than quality 10 ({} bytes)",
        high_quality.len(),
        low_quality.len(),
    );
}

/// Validates that the canonical Display P3 ICC profile binary is exported by `photo_encoder`
/// (single source of truth in `img-codecs`) and carries a valid ICC `acsp` header signature.
#[test]
fn test_display_p3_icc_profile_file_exists() {
    use filmic_engine::color_science::photo_encoder::DISPLAY_P3_ICC_PROFILE;

    const MIN_ICC_PROFILE_BYTES: usize = 100;
    const ICC_SIGNATURE_OFFSET: usize = 36;
    const ICC_SIGNATURE: &[u8; 4] = b"acsp";

    assert!(
        DISPLAY_P3_ICC_PROFILE.len() > MIN_ICC_PROFILE_BYTES,
        "Display P3 ICC profile must be a valid binary ICC file (got {} bytes)",
        DISPLAY_P3_ICC_PROFILE.len(),
    );
    assert_eq!(
        &DISPLAY_P3_ICC_PROFILE[ICC_SIGNATURE_OFFSET..ICC_SIGNATURE_OFFSET + ICC_SIGNATURE.len()],
        ICC_SIGNATURE,
        "Display P3 ICC profile must carry canonical 'acsp' ICC header signature",
    );
}
