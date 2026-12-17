//! WebP delivery encoding (`libwebp` SIMD on native, pure-Rust `image-webp` on `wasm32`) and
//! `VP8X` extended RIFF container wrapping delegated to [`img_codecs`].

pub use img_codecs::{
    WEBP_MAX_DIMENSION, WebpMetadata, encode_rgb8_webp_lossless, encode_rgb8_webp_slice,
    wrap_webp_extended_container,
};

use super::RgbBuffer;

/// Encodes `buffer` as WebP at `quality` (`1..=100`) and embeds `metadata`.
///
/// # Errors
///
/// Returns a description when dimensions or buffer length are invalid or the WebP encoder fails.
pub fn encode_webp_lossy(
    buffer: &RgbBuffer,
    quality: u8,
    metadata: WebpMetadata<'_>,
) -> Result<Vec<u8>, String> {
    encode_rgb8_webp_slice(
        &buffer.pixels,
        buffer.width,
        buffer.height,
        quality,
        metadata,
    )
    .map_err(|err| err.to_string())
}
