//! Rust-owned photo delivery encoders (`S41.1`, `S45.2` parallel SIMD `fast_jpeg`, and
//! [`img_codecs`] WebP / JPEG XL / ICC SSOT delegation).
//!
//! - [`PhotoDeliveryFormat`] and [`PhotoQualityPreset`] stay locally defined for `flutter_rust_bridge`
//!   bindings while delegating all format metadata, presets, ICC profiles, WebP, and JPEG XL
//!   encoding directly to [`img_codecs`].
//! - JPEG uses [`super::fast_jpeg`] (`wide` SIMD `RGB -> YCbCr` + `8×8` AAN FDCT + per-image
//!   optimized Huffman tables + parallel `DRI` / `RST0..RST7` MCU-row bands) in interleaved
//!   baseline `SOF0`.
//! - [`encode_preview_thumbnail_jpeg`] produces compact metadata-free `4:4:4` UI preview JPEGs.

pub use img_codecs::{
    DISPLAY_P3_ICC_PROFILE, JPEG_FILE_EXTENSION, JPEG_MIME_TYPE, JXL_FILE_EXTENSION, JXL_MIME_TYPE,
    PhotoEncodeError, PhotoMetadataPayloads, Rgb8Image, SRGB_ICC_PROFILE, WEBP_FILE_EXTENSION,
    WEBP_MIME_TYPE, jpeg_sampling_for_quality,
};
use serde::{Deserialize, Serialize};

use super::{
    OutputColorSpace,
    fast_jpeg::{encode_fast_jpeg, encode_fast_jpeg_with_chroma},
    filmic_hdr::{
        FilmicIsoGainMap, build_filmic_display_gain_map, embed_iso21496_gain_map_in_jpeg,
    },
};
use crate::constants::{
    MAX_JPEG_QUALITY, MIN_JPEG_QUALITY, PHOTO_QUALITY_ARCHIVAL, PHOTO_QUALITY_BALANCED,
    PREVIEW_THUMBNAIL_JPEG_QUALITY,
};

/// Container format of a delivered photo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum PhotoDeliveryFormat {
    /// Baseline JPEG (`.jpg`, `image/jpeg`).
    #[default]
    Jpeg,
    /// Lossy WebP (`.webp`, `image/webp`).
    Webp,
    /// Hardware-SIMD JPEG XL (`.jxl`, `image/jxl`; perceptual XYB `VarDCT` or lossless Modular).
    Jxl,
}

impl PhotoDeliveryFormat {
    #[inline]
    #[must_use]
    const fn into_codec(self) -> img_codecs::PhotoDeliveryFormat {
        match self {
            Self::Jpeg => img_codecs::PhotoDeliveryFormat::Jpeg,
            Self::Webp => img_codecs::PhotoDeliveryFormat::Webp,
            Self::Jxl => img_codecs::PhotoDeliveryFormat::Jxl,
        }
    }

    #[inline]
    #[must_use]
    const fn from_codec(format: img_codecs::PhotoDeliveryFormat) -> Self {
        match format {
            img_codecs::PhotoDeliveryFormat::Jpeg => Self::Jpeg,
            img_codecs::PhotoDeliveryFormat::Webp => Self::Webp,
            img_codecs::PhotoDeliveryFormat::Jxl => Self::Jxl,
        }
    }

    /// File extension without the leading dot (`"jpg"` / `"webp"` / `"jxl"`).
    #[must_use]
    pub const fn file_extension(&self) -> &'static str {
        self.into_codec().file_extension()
    }

    /// MIME type (`"image/jpeg"` / `"image/webp"` / `"image/jxl"`).
    #[must_use]
    pub const fn mime_type(&self) -> &'static str {
        self.into_codec().mime_type()
    }

    /// Resolves a delivery format from a file extension (case-insensitive, no leading dot).
    #[must_use]
    pub fn from_file_extension(extension: &str) -> Option<Self> {
        img_codecs::PhotoDeliveryFormat::from_file_extension(extension).map(Self::from_codec)
    }

    /// Format implied by `path`'s extension; anything other than `.webp` or `.jxl` defaults to JPEG.
    #[must_use]
    pub fn from_path(path: &str) -> Self {
        Self::from_codec(img_codecs::PhotoDeliveryFormat::from_path(path))
    }
}

/// Named photo quality presets shared by every frontend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum PhotoQualityPreset {
    /// Archival quality ([`PHOTO_QUALITY_ARCHIVAL`], JPEG 4:4:4).
    #[default]
    Archival,
    /// Balanced quality ([`PHOTO_QUALITY_BALANCED`], JPEG 4:2:0).
    Balanced,
}

impl PhotoQualityPreset {
    /// Encoder quality (`1..=100`) of the preset.
    #[must_use]
    pub const fn quality(self) -> u8 {
        match self {
            Self::Archival => PHOTO_QUALITY_ARCHIVAL,
            Self::Balanced => PHOTO_QUALITY_BALANCED,
        }
    }
}

/// Format, quality, and metadata of one photo encode.
#[derive(Debug, Clone, Copy)]
pub struct PhotoEncodeRequest<'a> {
    /// Container format.
    pub format: PhotoDeliveryFormat,
    /// Encoder quality (`1..=100`).
    pub quality: u8,
    /// Embedded metadata.
    pub metadata: PhotoMetadataPayloads<'a>,
}

fn validate_quality(quality: u8) -> Result<u8, PhotoEncodeError> {
    if (MIN_JPEG_QUALITY..=MAX_JPEG_QUALITY).contains(&quality) {
        Ok(quality)
    } else {
        Err(PhotoEncodeError::InvalidQuality(quality))
    }
}

/// Encodes `image` as an interleaved baseline `SOF0` JPEG (`4:4:4` at archival quality
/// `>= CHROMA_444_MIN_QUALITY`, `4:2:0` below it) with per-image optimized Huffman tables,
/// parallel `DRI` / `RST0..RST7` MCU-row bands, and `APP1` EXIF/XMP + `APP2` ICC segments
/// immediately after `SOI`.
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] for invalid quality, mismatched buffers, dimensions above
/// `65535`, or encoder failures.
pub fn encode_rgb8_jpeg(
    image: Rgb8Image<'_>,
    quality: u8,
    metadata: &PhotoMetadataPayloads<'_>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    encode_fast_jpeg(image, quality, metadata)
}

/// Encodes `image` as hardware-SIMD JPEG XL at `quality` (`100` = lossless Modular, `1..=99` =
/// XYB `VarDCT`) with `Exif`, `XMP`, and `ICC` boxes, delegated to [`img_codecs::encode_rgb8_jxl`].
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] for invalid quality, mismatched buffers, or encoder failures.
pub fn encode_rgb8_jxl(
    image: Rgb8Image<'_>,
    quality: u8,
    metadata: &PhotoMetadataPayloads<'_>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    img_codecs::encode_rgb8_jxl(image, quality, metadata)
}

/// Encodes `image` with an explicit pre-synthesized ISO/TS 21496-1 highlight-headroom gain map
/// (e.g. a pre-tonemap scene-linear gain map or a framed canvas gain map with `0.0 EV` borders).
///
/// # Errors
///
/// See [`encode_rgb8_photo`].
pub fn encode_rgb8_photo_with_gain_map(
    image: Rgb8Image<'_>,
    request: &PhotoEncodeRequest<'_>,
    gain_map: Option<&FilmicIsoGainMap>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    if let Some(gm) = gain_map
        && matches!(
            request.format,
            PhotoDeliveryFormat::Jpeg | PhotoDeliveryFormat::Jxl
        )
    {
        return match request.format {
            PhotoDeliveryFormat::Jpeg => {
                let base = encode_fast_jpeg(image, request.quality, &request.metadata)?;
                embed_iso21496_gain_map_in_jpeg(&base, gm)
                    .map_err(|err| PhotoEncodeError::Jpeg(err.to_string()))
            }
            PhotoDeliveryFormat::Jxl => {
                let quality = validate_quality(request.quality)?;
                image.validate()?;
                img_codecs::encode_rgb8_jxl_slice(
                    image.pixels,
                    image.width,
                    image.height,
                    quality,
                    img_codecs::JxlMetadata {
                        icc_profile: request.metadata.icc_profile,
                        exif_tiff: request.metadata.exif_tiff,
                        xmp: request.metadata.xmp_packet,
                        gain_map: Some(gm),
                    },
                )
            }
            PhotoDeliveryFormat::Webp => {
                encode_rgb8_webp(image, request.quality, &request.metadata)
            }
        };
    }
    encode_rgb8_photo(image, request)
}

/// Encodes `image` with an optional restrained, shoulder-only Filmic ISO 21496-1 highlight-headroom
/// gain map (`hdr_headroom_stops in [0.0, 2.0]`; `0.0` produces 100% untouched pure SDR output).
///
/// # Errors
///
/// See [`encode_rgb8_photo`].
pub fn encode_rgb8_photo_with_headroom(
    image: Rgb8Image<'_>,
    request: &PhotoEncodeRequest<'_>,
    color_space: OutputColorSpace,
    hdr_headroom_stops: f32,
) -> Result<Vec<u8>, PhotoEncodeError> {
    let gm = if matches!(
        request.format,
        PhotoDeliveryFormat::Jpeg | PhotoDeliveryFormat::Jxl
    ) {
        build_filmic_display_gain_map(
            image.pixels,
            image.width,
            image.height,
            color_space,
            hdr_headroom_stops,
        )
    } else {
        None
    };
    encode_rgb8_photo_with_gain_map(image, request, gm.as_ref())
}

/// Encodes `image` as WebP at `quality` with EXIF, XMP, and ICC chunks, delegated to
/// [`img_codecs::encode_rgb8_webp`].
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] for invalid quality, mismatched buffers, or encoder failures.
pub fn encode_rgb8_webp(
    image: Rgb8Image<'_>,
    quality: u8,
    metadata: &PhotoMetadataPayloads<'_>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    img_codecs::encode_rgb8_webp(image, quality, metadata)
}

/// Encodes `image` in the requested delivery format.
///
/// # Errors
///
/// See [`encode_rgb8_jpeg`], [`encode_rgb8_webp`], and [`encode_rgb8_jxl`].
pub fn encode_rgb8_photo(
    image: Rgb8Image<'_>,
    request: &PhotoEncodeRequest<'_>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    match request.format {
        PhotoDeliveryFormat::Jpeg => encode_rgb8_jpeg(image, request.quality, &request.metadata),
        PhotoDeliveryFormat::Webp => encode_rgb8_webp(image, request.quality, &request.metadata),
        PhotoDeliveryFormat::Jxl => encode_rgb8_jxl(image, request.quality, &request.metadata),
    }
}

/// Encodes a compact metadata-free UI preview JPEG at [`PREVIEW_THUMBNAIL_JPEG_QUALITY`]
/// (optimized Huffman, full-resolution `4:4:4` chroma so `4×` zoomed previews never exhibit
/// blocky `16×16` chroma quantization artifacts on dark neutral grays).
///
/// # Errors
///
/// See [`encode_rgb8_jpeg`].
pub fn encode_preview_thumbnail_jpeg(image: Rgb8Image<'_>) -> Result<Vec<u8>, PhotoEncodeError> {
    encode_fast_jpeg_with_chroma(
        image,
        PREVIEW_THUMBNAIL_JPEG_QUALITY,
        true,
        &PhotoMetadataPayloads::default(),
    )
}

#[cfg(test)]
mod tests;
