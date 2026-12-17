//! Hardware-SIMD JPEG XL encoding delegated to [`img_codecs`].

pub use img_codecs::{JXL_MAX_DIMENSION, JxlMetadata, encode_rgb8_jxl_slice};

use crate::color_science::OutputColorSpace;

/// Encodes packed 16-bit RGB `samples` (`width * height * 3`) as high-bit-depth archival JPEG XL
/// (`sRGB` or `Display P3`).
///
/// # Errors
///
/// Returns a description if dimensions/sample count are invalid or JPEG XL encoding fails.
pub fn encode_rgb16_jxl_slice(
    samples: &[u16],
    width: u32,
    height: u32,
    quality: u8,
    space: OutputColorSpace,
    metadata: JxlMetadata<'_>,
) -> Result<Vec<u8>, String> {
    let codec_space = match space {
        OutputColorSpace::Srgb => img_codecs::OutputColorSpace::Srgb,
        OutputColorSpace::DisplayP3 => img_codecs::OutputColorSpace::DisplayP3,
    };
    img_codecs::encode_rgb16_jxl_slice(samples, width, height, quality, codec_space, metadata)
        .map_err(|err| err.to_string())
}
