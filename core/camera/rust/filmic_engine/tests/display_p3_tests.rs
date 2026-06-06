use filmic_engine::pipeline::{RgbBuffer, encode_jpeg};

#[test]
fn test_srgb_icc_profile_embedding() {
    let buffer = RgbBuffer::try_new_rgb(2, 2).unwrap();
    let jpeg = encode_jpeg(&buffer, 90).expect("sRGB encoding failed");

    // Verify JPEG SOI marker
    assert!(
        jpeg.starts_with(&[0xFF, 0xD8]),
        "Must start with JPEG SOI marker"
    );

    // Find APP2 marker (0xFF, 0xE2) which contains ICC profile
    let app2_pos = jpeg.windows(2).position(|w| w == [0xFF, 0xE2]);
    assert!(
        app2_pos.is_some(),
        "JPEG must contain APP2 marker for ICC profile"
    );

    let idx = app2_pos.unwrap();
    // Verify ICC_PROFILE header follows APP2 marker + length
    let icc_header = b"ICC_PROFILE\0";
    assert_eq!(
        &jpeg[idx + 4..idx + 4 + icc_header.len()],
        icc_header,
        "APP2 segment must contain ICC_PROFILE header"
    );
}

#[test]
fn test_jpeg_quality_affects_output_size() {
    let mut buffer = RgbBuffer::try_new_rgb(8, 8).unwrap();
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
        low_quality.len()
    );
}
