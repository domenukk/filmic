use filmic_engine::{
    constants::{
        BYTE_TO_U16_SCALE, BYTES_PER_U16, ICC_PROFILE_HEADER, JPEG_APP2_MARKER, JPEG_SOI_MARKER,
        LUMA_B, LUMA_G, LUMA_R, LUMA_SUM_TOLERANCE, MID_GRAY_U8, MIN_TIFF_HEADER_BYTES,
        RGB_CHANNELS, U8_MODULUS, U16_MODULUS,
    },
    pipeline::{RgbBuffer, encode_jpeg, export_dng},
};

const WIDTH: u32 = 32;
const HEIGHT: u32 = 32;
const LOW_QUALITY: u8 = 10;
const HIGH_QUALITY: u8 = 100;
const APP2_PAYLOAD_OFFSET: usize = 4;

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
    assert_eq!(
        &jpeg[..JPEG_SOI_MARKER.len()],
        &JPEG_SOI_MARKER,
        "JPEG must start with SOI marker"
    );

    // Verify APP2 ICC_PROFILE segment immediately after SOI
    assert_eq!(
        &jpeg[JPEG_SOI_MARKER.len()..APP2_PAYLOAD_OFFSET],
        &JPEG_APP2_MARKER,
        "APP2 marker must follow SOI for ICC embedding"
    );

    // Find the ICC_PROFILE header string inside the APP2 segment
    let app2_payload = &jpeg[APP2_PAYLOAD_OFFSET..];
    let found_icc = app2_payload
        .windows(ICC_PROFILE_HEADER.len())
        .any(|w| w == ICC_PROFILE_HEADER);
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
        *pixel = u8::try_from(i % U8_MODULUS).expect("modulo U8_MODULUS fits in u8");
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
    let raw_data = vec![MID_GRAY_U8; WIDTH as usize * HEIGHT as usize];
    let dng = export_dng(raw_data, WIDTH, HEIGHT).expect("DNG export");

    // TIFF/DNG files start with byte order marker (II = 0x4949 little-endian or MM = 0x4D4D big-endian)
    assert!(
        dng.len() > MIN_TIFF_HEADER_BYTES,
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
    let mut raw_data = Vec::with_capacity(pixel_count * BYTES_PER_U16);
    for i in 0..pixel_count {
        let val = u16::try_from(i % U16_MODULUS)
            .expect("modulo U16_MODULUS fits in u16")
            .wrapping_mul(BYTE_TO_U16_SCALE); // spread across range
        raw_data.extend_from_slice(&val.to_ne_bytes());
    }

    let dng = export_dng(raw_data, WIDTH, HEIGHT).expect("16-bit DNG export");

    let is_tiff = (dng[0] == b'I' && dng[1] == b'I') || (dng[0] == b'M' && dng[1] == b'M');
    assert!(
        is_tiff,
        "16-bit DNG must start with a valid TIFF byte-order marker"
    );

    // 16-bit DNG should be larger than the 8-bit version for the same dimensions
    let dng_8bit = export_dng(vec![MID_GRAY_U8; pixel_count], WIDTH, HEIGHT)
        .expect("8-bit DNG for comparison");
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
        (sum - 1.0).abs() < LUMA_SUM_TOLERANCE,
        "LUMA_R + LUMA_G + LUMA_B = {sum}, expected ≈ 1.0"
    );
}
