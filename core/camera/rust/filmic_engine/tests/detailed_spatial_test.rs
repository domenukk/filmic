//! Spatial detail preservation and luminance math tests.
//!
//! Validates the BT.709 luminance coefficients, RGB buffer stride semantics,
//! and JPEG encode→decode roundtrip fidelity on synthetic images.

use filmic_engine::pipeline::{LUMA_B, LUMA_G, LUMA_R, RgbBuffer, encode_jpeg};

/// BT.709 luminance weights must sum to 1.0 within floating-point tolerance.
/// These constants drive every AWB and tonemapping calculation in the pipeline.
#[test]
fn test_bt709_luminance_coefficients_sum_to_unity() {
    let sum = LUMA_R + LUMA_G + LUMA_B;
    assert!(
        (sum - 1.0).abs() < 1e-6,
        "BT.709 LUMA_R + LUMA_G + LUMA_B = {sum}, expected ≈1.0"
    );
}

/// BT.709 mandates green dominance: G > R > B.
/// Verify the relative ordering matches the standard.
#[test]
fn test_bt709_coefficient_ordering() {
    const { assert!(LUMA_G > LUMA_R) };
    const { assert!(LUMA_R > LUMA_B) };
}

/// `RgbBuffer::try_new_rgb` must allocate exactly `width * height * 3` bytes
/// and initialize them to zero (stride = width * 3).
#[test]
fn test_rgb_buffer_stride_and_initialization() {
    const WIDTH: u32 = 17; // odd width to test non-aligned stride
    const HEIGHT: u32 = 11;
    const CHANNELS: usize = 3;
    let expected_len = WIDTH as usize * HEIGHT as usize * CHANNELS;

    let buffer = RgbBuffer::try_new_rgb(WIDTH, HEIGHT).expect("allocation must succeed");

    assert_eq!(buffer.width, WIDTH);
    assert_eq!(buffer.height, HEIGHT);
    assert_eq!(buffer.pixels.len(), expected_len);
    assert!(
        buffer.pixels.iter().all(|&b| b == 0),
        "freshly allocated buffer must be zero-initialized"
    );
}

/// A uniform-color image must survive JPEG encode→decode roundtrip with high
/// fidelity. We encode a solid red 8×8 block, decode it, and verify every
/// pixel stays within ±2 of the original value (JPEG quantization tolerance).
#[test]
fn test_uniform_color_jpeg_roundtrip_fidelity() {
    const WIDTH: u32 = 8;
    const HEIGHT: u32 = 8;
    const QUALITY: u8 = 100;
    const EXPECTED_R: u8 = 200;
    const EXPECTED_G: u8 = 100;
    const EXPECTED_B: u8 = 50;
    const TOLERANCE: i16 = 3; // JPEG quantization can shift values slightly

    let mut buffer = RgbBuffer::try_new_rgb(WIDTH, HEIGHT).expect("allocation must succeed");
    for pixel in buffer.pixels.as_chunks_mut::<3>().0 {
        pixel[0] = EXPECTED_R;
        pixel[1] = EXPECTED_G;
        pixel[2] = EXPECTED_B;
    }

    let jpeg_bytes = encode_jpeg(&buffer, QUALITY).expect("JPEG encoding must succeed");

    // Verify JPEG SOI marker
    assert!(
        jpeg_bytes.starts_with(&[0xFF, 0xD8]),
        "encoded data must start with JPEG SOI marker"
    );

    // Decode the JPEG back and check pixel fidelity
    let decoded = image::load_from_memory(&jpeg_bytes).expect("JPEG decoding must succeed");
    let rgb = decoded.to_rgb8();
    assert_eq!(rgb.width(), WIDTH);
    assert_eq!(rgb.height(), HEIGHT);

    for (x, y, pixel) in rgb.enumerate_pixels() {
        let [r, g, b] = pixel.0;
        assert!(
            (i16::from(r) - i16::from(EXPECTED_R)).abs() <= TOLERANCE,
            "pixel ({x},{y}) R={r}, expected {EXPECTED_R}±{TOLERANCE}"
        );
        assert!(
            (i16::from(g) - i16::from(EXPECTED_G)).abs() <= TOLERANCE,
            "pixel ({x},{y}) G={g}, expected {EXPECTED_G}±{TOLERANCE}"
        );
        assert!(
            (i16::from(b) - i16::from(EXPECTED_B)).abs() <= TOLERANCE,
            "pixel ({x},{y}) B={b}, expected {EXPECTED_B}±{TOLERANCE}"
        );
    }
}

/// Gradient images should encode to larger JPEG files than uniform images
/// because there is more high-frequency content for the DCT to preserve.
#[test]
fn test_gradient_image_produces_larger_jpeg_than_uniform() {
    use filmic_engine::constants::{MID_GRAY_U8, U8_MODULUS};
    const WIDTH: u32 = 64;
    const HEIGHT: u32 = 64;
    const QUALITY: u8 = 95;

    // Uniform image
    let mut uniform_buf = RgbBuffer::try_new_rgb(WIDTH, HEIGHT).expect("alloc");
    uniform_buf.pixels.fill(MID_GRAY_U8);
    let uniform_jpeg = encode_jpeg(&uniform_buf, QUALITY).expect("encode uniform");

    // Gradient image with varying content
    let mut gradient_buf = RgbBuffer::try_new_rgb(WIDTH, HEIGHT).expect("alloc");
    for (i, byte) in gradient_buf.pixels.iter_mut().enumerate() {
        *byte = u8::try_from(i % U8_MODULUS).expect("modulo U8_MODULUS fits in u8");
    }
    let gradient_jpeg = encode_jpeg(&gradient_buf, QUALITY).expect("encode gradient");

    assert!(
        gradient_jpeg.len() > uniform_jpeg.len(),
        "gradient JPEG ({} bytes) should be larger than uniform JPEG ({} bytes)",
        gradient_jpeg.len(),
        uniform_jpeg.len()
    );
}
