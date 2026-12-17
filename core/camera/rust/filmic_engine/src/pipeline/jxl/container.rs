//! Zero-reencode JPEG XL container utilities delegated to [`img_codecs`].

pub use img_codecs::{
    JXL_CODESTREAM_MAGIC, JXL_CONTAINER_SIGNATURE, extract_jxl_exif_tiff, extract_jxl_xmp_packet,
    extract_jxl_xmp_packets, has_jxl_gain_map_box, is_jxl, is_jxl_container,
};

use crate::capture::error::{CaptureError, CaptureErrorKind};

/// Losslessly replaces (or inserts) `Exif` and `xml ` XMP boxes inside a JPEG XL file via
/// [`img_codecs::replace_jxl_exif_and_xmp`].
///
/// # Errors
///
/// Returns [`CaptureError`] if `jxl_bytes` is invalid/truncated or `xmp_bytes` is invalid UTF-8.
pub fn replace_jxl_exif_and_xmp(
    jxl_bytes: &[u8],
    tiff_exif: &[u8],
    xmp_bytes: &[u8],
) -> Result<Vec<u8>, CaptureError> {
    img_codecs::replace_jxl_exif_and_xmp(jxl_bytes, tiff_exif, xmp_bytes)
        .map_err(|err| CaptureError::new(CaptureErrorKind::Decode, err.to_string()))
}
