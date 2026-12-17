//! Hardware-SIMD JPEG XL decoding delegated to [`img_codecs`].

use crate::{
    capture::{
        error::{CaptureError, CaptureErrorKind},
        image_ops::DisplayP3TransferCurve,
        transform::{PixelSize, TiffOrientation},
    },
    constants::RGB_CHANNELS,
    pipeline::RgbBuffer,
};

/// Extracts the effective orientation of a JPEG XL file (codestream header or `Exif` box).
#[must_use]
pub fn extract_jxl_orientation(jxl_bytes: &[u8]) -> TiffOrientation {
    if let Some(tiff) = super::container::extract_jxl_exif_tiff(jxl_bytes)
        && let Some(o) = crate::pipeline::dng_opcode::parse_raw_tiff_ifd0_orientation(&tiff)
        && o != TiffOrientation::TopLeft
    {
        return o;
    }
    TiffOrientation::from_tag_value(img_codecs::extract_jxl_tiff_orientation_code(jxl_bytes))
        .unwrap_or(TiffOrientation::TopLeft)
}

/// Decodes a JPEG XL file into stored-orientation 8-bit `RGB8` alongside any detected `Display P3`
/// transfer curve via [`img_codecs::decode_jxl_raw_rgb8`].
///
/// # Errors
///
/// Returns [`CaptureError`] on corrupt bitstreams or invalid dimensions.
pub fn decode_jxl_raw_rgb8(
    jxl_bytes: &[u8],
) -> Result<(RgbBuffer, Option<DisplayP3TransferCurve>), CaptureError> {
    let (decoded, p3_trc) = img_codecs::decode_jxl_raw_rgb8(jxl_bytes)
        .map_err(|err| CaptureError::new(CaptureErrorKind::Decode, err.to_string()))?;
    Ok((
        RgbBuffer {
            width: decoded.width,
            height: decoded.height,
            pixels: decoded.pixels,
        },
        p3_trc,
    ))
}

/// Decodes a JPEG XL image directly into stored-orientation wide-gamut `Linear Rec.2020 (D65)`
/// `f32` triples via [`img_codecs::decode_jxl_to_linear_rec2020`].
///
/// # Errors
///
/// Returns [`CaptureError`] on corrupt bitstreams or invalid dimensions.
pub fn decode_jxl_to_linear_rec2020_stored(
    jxl_bytes: &[u8],
) -> Result<(Vec<[f32; RGB_CHANNELS]>, PixelSize, bool), CaptureError> {
    let decoded = img_codecs::decode_jxl_to_linear_rec2020(jxl_bytes)
        .map_err(|err| CaptureError::new(CaptureErrorKind::Decode, err.to_string()))?;
    Ok((
        decoded.pixels,
        PixelSize {
            width: decoded.width,
            height: decoded.height,
        },
        decoded.is_wide_gamut,
    ))
}
