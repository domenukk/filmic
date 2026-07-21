use filmic_engine::pipeline::{LUMA_B, LUMA_G, LUMA_R, RgbBuffer, encode_jpeg, export_dng};

const WIDTH: u32 = 32;
const HEIGHT: u32 = 32;
const RGB_CHANNELS: usize = 3;

/// JPEG SOI (Start Of Image) marker.
const JPEG_SOI: [u8; 2] = [0xFF, 0xD8];

/// APP2 marker used for ICC profile embedding.
const JPEG_APP2: [u8; 2] = [0xFF, 0xE2];

/// ICC profile header signature inside APP2 segments.
const ICC_HEADER: &[u8] = b"ICC_PROFILE\0";

const LOW_QUALITY: u8 = 10;
const HIGH_QUALITY: u8 = 100;

#[test]
fn rgb_buffer_dimensions_and_pixel_count() {
    let buffer = RgbBuffer::try_new_rgb(WIDTH, HEIGHT).expect("buffer allocation");

    assert_eq!(buffer.width, WIDTH);
    assert_eq!(buffer.height, HEIGHT);

    let expected_len = WIDTH as usize * HEIGHT as usize * RGB_CHANNELS;
    assert_eq!(buffer.pixels.len(), expected_len);
    assert!(
        buffer.pixels.iter().all(|&b| b == 0),
        "fresh buffer should be zero-initialized"
    );
}

#[test]
fn encode_jpeg_produces_valid_soi_and_embedded_icc_profile() {
    let buffer = RgbBuffer::try_new_rgb(WIDTH, HEIGHT).expect("buffer allocation");
    let jpeg = encode_jpeg(&buffer, HIGH_QUALITY).expect("JPEG encoding");

    // Verify SOI marker
    assert_eq!(&jpeg[..2], &JPEG_SOI, "JPEG must start with SOI marker");

    // Verify APP2 ICC_PROFILE segment immediately after SOI
    assert_eq!(
        &jpeg[2..4],
        &JPEG_APP2,
        "APP2 marker must follow SOI for ICC embedding"
    );

    // Find the ICC_PROFILE header string inside the APP2 segment
    let app2_payload = &jpeg[4..];
    let found_icc = app2_payload
        .windows(ICC_HEADER.len())
        .any(|w| w == ICC_HEADER);
    assert!(
        found_icc,
        "embedded ICC_PROFILE header not found in APP2 segment"
    );
}

#[test]
fn different_quality_levels_produce_different_sizes() {
    let mut buffer = RgbBuffer::try_new_rgb(WIDTH, HEIGHT).expect("buffer allocation");
    // Fill with non-uniform data so compression actually varies with quality
    for (i, pixel) in buffer.pixels.iter_mut().enumerate() {
        #[allow(clippy::cast_possible_truncation)] // Masked to u8 range by % 256.
        {
            *pixel = (i % 256) as u8;
        }
    }

    let low_quality_jpeg = encode_jpeg(&buffer, LOW_QUALITY).expect("low quality encode");
    let high_quality_jpeg = encode_jpeg(&buffer, HIGH_QUALITY).expect("high quality encode");

    assert!(
        high_quality_jpeg.len() > low_quality_jpeg.len(),
        "high quality ({} B) should be larger than low quality ({} B)",
        high_quality_jpeg.len(),
        low_quality_jpeg.len()
    );
}

#[test]
fn export_dng_roundtrip_8bit() {
    let raw_data = vec![128u8; WIDTH as usize * HEIGHT as usize];
    let dng = export_dng(raw_data.clone(), WIDTH, HEIGHT).expect("DNG export");

    // TIFF/DNG files start with byte order marker (II = 0x4949 little-endian or MM = 0x4D4D big-endian)
    assert!(
        dng.len() > 8,
        "DNG output should contain at least a TIFF header"
    );
    let is_tiff = (dng[0] == b'I' && dng[1] == b'I') || (dng[0] == b'M' && dng[1] == b'M');
    assert!(
        is_tiff,
        "DNG must start with a valid TIFF byte-order marker"
    );
}

#[test]
fn export_dng_roundtrip_16bit() {
    let pixel_count = WIDTH as usize * HEIGHT as usize;
    // Build 16-bit raw data (2 bytes per pixel, native endian)
    let mut raw_data = Vec::with_capacity(pixel_count * 2);
    for i in 0..pixel_count {
        #[allow(clippy::cast_possible_truncation)] // Intentional truncation to u16.
        let val = (i as u16).wrapping_mul(257); // spread across range
        raw_data.extend_from_slice(&val.to_ne_bytes());
    }

    let dng = export_dng(raw_data, WIDTH, HEIGHT).expect("16-bit DNG export");

    let is_tiff = (dng[0] == b'I' && dng[1] == b'I') || (dng[0] == b'M' && dng[1] == b'M');
    assert!(
        is_tiff,
        "16-bit DNG must start with a valid TIFF byte-order marker"
    );

    // 16-bit DNG should be larger than the 8-bit version for the same dimensions
    let dng_8bit =
        export_dng(vec![128u8; pixel_count], WIDTH, HEIGHT).expect("8-bit DNG for comparison");
    assert!(
        dng.len() > dng_8bit.len(),
        "16-bit DNG ({} B) should be larger than 8-bit DNG ({} B)",
        dng.len(),
        dng_8bit.len()
    );
}

#[test]
fn luma_constants_sum_to_one() {
    let sum = LUMA_R + LUMA_G + LUMA_B;
    assert!(
        (sum - 1.0).abs() < 1e-4,
        "LUMA_R + LUMA_G + LUMA_B = {sum}, expected ≈ 1.0"
    );
}
