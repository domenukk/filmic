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

    let buffer = crate::pipeline::RgbBuffer {
        width,
        height,
        pixels: converted_pixels,
    };

    crate::pipeline::encode_jpeg(&buffer, quality)
        .map_err(|e| format!("Failed to compress Vulkan Image to JPEG: {e}"))
}

#[cfg(test)]
mod tests;
