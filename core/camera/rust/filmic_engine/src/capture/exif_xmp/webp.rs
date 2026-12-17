//! Pure-Rust `WebP` RIFF container metadata access (`EXIF` and `XMP ` chunks) and zero-reencode
//! metadata replacement delegated to [`img_codecs`].

pub use img_codecs::{extract_webp_exif_tiff, extract_webp_xmp_packet, is_webp};

use crate::capture::error::{CaptureError, CaptureErrorKind};

/// Losslessly replaces (or inserts) `EXIF` and `XMP ` chunks in `webp_bytes` without re-encoding
/// image pixels, preserving any `ICCP`, `ALPH`, and animation chunks.
///
/// # Errors
///
/// Returns [`CaptureError`] if `webp_bytes` is not a valid `WebP` container or contains interior
/// NUL bytes in `xmp_packet`.
pub fn replace_webp_exif_and_xmp(
    webp_bytes: &[u8],
    tiff_exif: &[u8],
    xmp_packet: &[u8],
) -> Result<Vec<u8>, CaptureError> {
    img_codecs::replace_webp_exif_and_xmp(webp_bytes, tiff_exif, xmp_packet)
        .map_err(|err| CaptureError::new(CaptureErrorKind::Decode, err.to_string()))
}
