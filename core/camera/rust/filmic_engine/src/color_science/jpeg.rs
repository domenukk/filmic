use image::{ColorType, codecs::jpeg::JpegEncoder};

/// Encodes raw RGBA 8-bit pixels from the Vulkan buffer into a standardized JPEG binary blob.
/// Relies on pure-Rust compilation to maintain strict hermetic Android builds without depending on NASM/CMake.
pub fn encode_to_jpeg(width: u32, height: u32, rgba_pixels: &[u8]) -> Result<Vec<u8>, String> {
    // Validate bounds
    let pixel_count = (width as usize)
        .checked_mul(height as usize)
        .ok_or("Buffer size overflow".to_string())?;
    let expected_len = pixel_count
        .checked_mul(4)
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
        .checked_mul(3)
        .ok_or("Buffer size overflow".to_string())?;
    let mut rgb_pixels = Vec::with_capacity(cap);
    for chunk in rgba_pixels.chunks_exact(4) {
        rgb_pixels.push(chunk[0]);
        rgb_pixels.push(chunk[1]);
        rgb_pixels.push(chunk[2]);
    }

    let mut jpeg_data = Vec::new();

    // Configure maximal 100% Quality JPEG encoding to preserve Film Halation and exact Grain structures
    let mut encoder = JpegEncoder::new_with_quality(&mut jpeg_data, 100);

    encoder
        .encode(&rgb_pixels, width, height, ColorType::Rgb8.into())
        .map_err(|e| format!("Failed to compress Vulkan Image to JPEG: {e:?}"))?;

    Ok(jpeg_data)
}
