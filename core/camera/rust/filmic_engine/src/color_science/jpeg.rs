use image::{ColorType, codecs::jpeg::JpegEncoder};

use crate::constants::{RGB_CHANNELS, RGBA_CHANNELS};

/// Encodes raw RGBA 8-bit pixels from the Vulkan buffer into a standardized JPEG binary blob.
/// Relies on pure-Rust compilation to maintain strict hermetic Android builds without depending on NASM/CMake.
///
/// # Errors
///
/// Returns an error if dimensions overflow, the pixel buffer length mismatches,
/// or JPEG encoding fails.
pub fn encode_to_jpeg(
    width: u32,
    height: u32,
    rgba_pixels: &[u8],
    quality: u8,
) -> Result<Vec<u8>, String> {
    let pixel_count = (width as usize)
        .checked_mul(height as usize)
        .ok_or("Buffer size overflow".to_string())?;
    let expected_len = pixel_count
        .checked_mul(RGBA_CHANNELS)
        .ok_or("Buffer size overflow".to_string())?;
    if rgba_pixels.len() != expected_len {
        return Err(
            "Pixel buffer length does not match specified dimensions for RGBA mapping.".to_string(),
        );
    }

    // JPEG strictly does not support Alpha channels (transparency).
    // The GPU mapped buffer is padded to RGBA for hardware alignment constraints.
    // We must manually strip out every 4th byte before triggering SIMD jpeg encoding!
    let cap = pixel_count
        .checked_mul(RGB_CHANNELS)
        .ok_or("Buffer size overflow".to_string())?;
    let mut converted_pixels = Vec::with_capacity(cap);
    for chunk in rgba_pixels.as_chunks::<RGBA_CHANNELS>().0 {
        converted_pixels.extend_from_slice(&chunk[..RGB_CHANNELS]);
    }

    let mut jpeg_data = Vec::new();

    let mut encoder = JpegEncoder::new_with_quality(&mut jpeg_data, quality);

    encoder
        .encode(&converted_pixels, width, height, ColorType::Rgb8.into())
        .map_err(|e| format!("Failed to compress Vulkan Image to JPEG: {e:?}"))?;

    Ok(jpeg_data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::{JPEG_SOI_MARKER, U8_MODULUS};

    /// Smallest valid test image dimensions.
    const TEST_WIDTH: u32 = 4;
    const TEST_HEIGHT: u32 = 4;
    const JPEG_QUALITY: u8 = 90;
    const TEST_GRADIENT_STRIDE: usize = 17;

    /// Creates a 4×4 RGBA test buffer with a simple gradient.
    fn make_test_rgba(width: u32, height: u32) -> Vec<u8> {
        let pixel_count = (width as usize) * (height as usize);
        let mut pixels = Vec::with_capacity(pixel_count * RGBA_CHANNELS);
        for i in 0..pixel_count {
            let v = u8::try_from((i * TEST_GRADIENT_STRIDE) % U8_MODULUS)
                .expect("modulo 256 fits in u8");
            pixels.extend_from_slice(&[v, v / 2, u8::MAX - v, u8::MAX]);
        }
        pixels
    }

    #[test]
    fn test_encode_to_jpeg_valid_output() {
        let rgba = make_test_rgba(TEST_WIDTH, TEST_HEIGHT);
        let jpeg = encode_to_jpeg(TEST_WIDTH, TEST_HEIGHT, &rgba, JPEG_QUALITY)
            .expect("encoding must succeed");
        assert!(
            jpeg.starts_with(&JPEG_SOI_MARKER),
            "JPEG output must start with SOI marker [0xFF, 0xD8]"
        );
    }

    #[test]
    fn test_encode_to_jpeg_correct_dimensions() {
        let rgba = make_test_rgba(TEST_WIDTH, TEST_HEIGHT);
        let jpeg = encode_to_jpeg(TEST_WIDTH, TEST_HEIGHT, &rgba, JPEG_QUALITY)
            .expect("encoding must succeed");

        // Decode the JPEG back using the `image` crate to verify dimensions
        let decoded = image::load_from_memory(&jpeg).expect("JPEG decoding must succeed");
        assert_eq!(
            decoded.width(),
            TEST_WIDTH,
            "decoded width must match encoded width"
        );
        assert_eq!(
            decoded.height(),
            TEST_HEIGHT,
            "decoded height must match encoded height"
        );
    }
}
