//! Shared image delivery types, quality presets, ICC profile constants, and error types.

use serde::{Deserialize, Serialize};

/// Canonical label for IEC 61966-2-1 `sRGB`.
pub const COLOR_SPACE_LABEL_SRGB: &str = "sRGB";
/// Canonical label for SMPTE EG 432-1 / Apple `Display P3`.
pub const COLOR_SPACE_LABEL_DISPLAY_P3: &str = "Display P3";
/// Minimum supported quality setting (`1`).
pub const MIN_ENCODE_QUALITY: u8 = 1;
/// Maximum supported quality setting (`100`, lossless `VP8L` for WebP and lossless Modular for JPEG XL).
pub const MAX_ENCODE_QUALITY: u8 = 100;
/// Quality threshold (`95`) at and above which `4:4:4` JPEG chroma and sharp-YUV WebP engage.
pub const CHROMA_444_MIN_QUALITY: u8 = 95;
/// Archival photo quality preset (`95`).
pub const PHOTO_QUALITY_ARCHIVAL: u8 = 95;
/// Balanced photo quality preset (`85`).
pub const PHOTO_QUALITY_BALANCED: u8 = 85;
/// Compact UI preview thumbnail JPEG quality (`82`).
pub const PREVIEW_THUMBNAIL_JPEG_QUALITY: u8 = 82;

/// File extension (without dot) of JPEG files (`"jpg"`).
pub const JPEG_FILE_EXTENSION: &str = "jpg";
/// File extension (without dot) of WebP files (`"webp"`).
pub const WEBP_FILE_EXTENSION: &str = "webp";
/// File extension (without dot) of JPEG XL files (`"jxl"`).
pub const JXL_FILE_EXTENSION: &str = "jxl";
/// IANA MIME type of JPEG (`"image/jpeg"`).
pub const JPEG_MIME_TYPE: &str = "image/jpeg";
/// IANA MIME type of WebP (`"image/webp"`).
pub const WEBP_MIME_TYPE: &str = "image/webp";
/// IANA MIME type of JPEG XL (`"image/jxl"`).
pub const JXL_MIME_TYPE: &str = "image/jxl";

/// Embedded IEC 61966-2-1 `sRGB` ICC v4 profile (complete with `rTRC`/`gTRC`/`bTRC`).
pub const SRGB_ICC_PROFILE: &[u8] = include_bytes!("profiles/srgb_icc_v2.icc");
/// Embedded SMPTE EG 432-1 `Display P3` ICC v4 profile (complete with `rTRC`/`gTRC`/`bTRC`).
pub const DISPLAY_P3_ICC_PROFILE: &[u8] = include_bytes!("profiles/display_p3_icc.icc");

/// Owned packed 8-bit `RGB` image buffer (`width * height * 3` bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedRgb8 {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Row-major packed `R, G, B` bytes.
    pub pixels: Vec<u8>,
}

/// Borrowed packed 8-bit `RGB` image (`width * height * 3` bytes).
#[derive(Debug, Clone, Copy)]
pub struct Rgb8Image<'a> {
    /// Row-major packed `R, G, B` bytes with no padding.
    pub pixels: &'a [u8],
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

impl Rgb8Image<'_> {
    /// Verifies that dimensions are positive and `pixels.len() == width * height * 3`.
    ///
    /// # Errors
    ///
    /// Returns [`PhotoEncodeError::BufferMismatch`] when validation fails.
    pub fn validate(&self) -> Result<(), PhotoEncodeError> {
        let expected = usize::try_from(u64::from(self.width) * u64::from(self.height))
            .map_or(usize::MAX, |px| px.saturating_mul(3));
        if self.width == 0 || self.height == 0 || self.pixels.len() != expected {
            return Err(PhotoEncodeError::BufferMismatch {
                width: self.width,
                height: self.height,
                expected,
                actual: self.pixels.len(),
            });
        }
        Ok(())
    }
}

/// Target delivery color gamut (`sRGB` or `Display P3`, both `D65` with IEC 61966-2-1 OETF).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum OutputColorSpace {
    /// Standard IEC 61966-2-1 `sRGB` (`D65`, Rec.709 primaries).
    #[default]
    Srgb = 0,
    /// SMPTE EG 432-1 `Display P3` (`D65`, P3 primaries, IEC 61966-2-1 OETF).
    DisplayP3 = 1,
}

impl OutputColorSpace {
    /// Parses a color-space label case-insensitively (`"Display P3"`, `"display-p3"`, `"p3"`, etc.).
    #[must_use]
    pub fn from_label(raw: &str) -> Self {
        let t = raw.trim();
        if t.eq_ignore_ascii_case("Display P3")
            || t.eq_ignore_ascii_case("display-p3")
            || t.eq_ignore_ascii_case("display_p3")
            || t.eq_ignore_ascii_case("displayp3")
            || t.eq_ignore_ascii_case("p3")
            || t.eq_ignore_ascii_case("dci-p3")
        {
            Self::DisplayP3
        } else {
            Self::Srgb
        }
    }

    /// Canonical label (`"sRGB"` or `"Display P3"`).
    #[must_use]
    pub const fn canonical_label(self) -> &'static str {
        match self {
            Self::Srgb => COLOR_SPACE_LABEL_SRGB,
            Self::DisplayP3 => COLOR_SPACE_LABEL_DISPLAY_P3,
        }
    }

    /// Returns the matching embedded ICC profile bytes.
    #[must_use]
    pub const fn icc_profile_bytes(self) -> &'static [u8] {
        match self {
            Self::Srgb => SRGB_ICC_PROFILE,
            Self::DisplayP3 => DISPLAY_P3_ICC_PROFILE,
        }
    }
}

/// Output image container format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum PhotoDeliveryFormat {
    /// Baseline JPEG (`.jpg`, `image/jpeg`).
    #[default]
    Jpeg,
    /// WebP in RIFF `VP8X` extended container (`.webp`, `image/webp`).
    Webp,
    /// ISO/IEC 18181 JPEG XL (`.jxl`, `image/jxl`).
    Jxl,
}

impl PhotoDeliveryFormat {
    /// Canonical lowercase extension without dot (`"jpg"`, `"webp"`, `"jxl"`).
    #[must_use]
    pub const fn file_extension(&self) -> &'static str {
        match self {
            Self::Jpeg => JPEG_FILE_EXTENSION,
            Self::Webp => WEBP_FILE_EXTENSION,
            Self::Jxl => JXL_FILE_EXTENSION,
        }
    }

    /// Canonical IANA MIME type (`"image/jpeg"`, `"image/webp"`, `"image/jxl"`).
    #[must_use]
    pub const fn mime_type(&self) -> &'static str {
        match self {
            Self::Jpeg => JPEG_MIME_TYPE,
            Self::Webp => WEBP_MIME_TYPE,
            Self::Jxl => JXL_MIME_TYPE,
        }
    }

    /// Resolves a format from a case-insensitive extension (without leading dot).
    #[must_use]
    pub fn from_file_extension(ext: &str) -> Option<Self> {
        if ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg") {
            Some(Self::Jpeg)
        } else if ext.eq_ignore_ascii_case("webp") {
            Some(Self::Webp)
        } else if ext.eq_ignore_ascii_case("jxl") {
            Some(Self::Jxl)
        } else {
            None
        }
    }

    /// Resolves the format implied by `path`'s extension, defaulting to [`Self::Jpeg`].
    #[must_use]
    pub fn from_path(path: &str) -> Self {
        std::path::Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .and_then(Self::from_file_extension)
            .unwrap_or(Self::Jpeg)
    }
}

/// Named quality presets (`Archival` = `95`, `Balanced` = `85`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum PhotoQualityPreset {
    /// Archival quality (`95`, `4:4:4` chroma).
    #[default]
    Archival,
    /// Balanced quality (`85`, `4:2:0` chroma).
    Balanced,
}

impl PhotoQualityPreset {
    /// Numeric encoder quality (`1..=100`).
    #[must_use]
    pub const fn quality(self) -> u8 {
        match self {
            Self::Archival => PHOTO_QUALITY_ARCHIVAL,
            Self::Balanced => PHOTO_QUALITY_BALANCED,
        }
    }
}

/// Opaque metadata payloads embedded into encoded photos across JPEG, WebP, and JPEG XL.
#[derive(Debug, Clone, Copy, Default)]
pub struct PhotoMetadataPayloads<'a> {
    /// Raw TIFF-structured EXIF body (`II*\0...` or `MM\0*...`, without JPEG `Exif\0\0` prefix).
    pub exif_tiff: Option<&'a [u8]>,
    /// UTF-8 Adobe XMP XML packet.
    pub xmp_packet: Option<&'a [u8]>,
    /// Raw ICC color profile bytes.
    pub icc_profile: Option<&'a [u8]>,
}

/// Container format, quality, and metadata for one photo encode operation.
#[derive(Debug, Clone, Copy)]
pub struct PhotoEncodeRequest<'a> {
    /// Output container format.
    pub format: PhotoDeliveryFormat,
    /// Encoder quality (`1..=100`).
    pub quality: u8,
    /// Optional EXIF, XMP, and ICC metadata payloads.
    pub metadata: PhotoMetadataPayloads<'a>,
}

/// Errors returned by image encoding, decoding, color management, and container re-stamping operations.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PhotoEncodeError {
    /// Quality outside `1..=100`.
    #[error("photo quality {0} is outside {MIN_ENCODE_QUALITY}..={MAX_ENCODE_QUALITY}")]
    InvalidQuality(u8),
    /// Buffer byte length does not equal `width * height * 3`.
    #[error("RGB buffer has {actual} bytes, expected {expected} for {width}x{height}")]
    BufferMismatch {
        /// Image width.
        width: u32,
        /// Image height.
        height: u32,
        /// Expected byte length.
        expected: usize,
        /// Actual byte length.
        actual: usize,
    },
    /// Dimensions exceed format maximum (`65535` for JPEG/JXL, `16383` for WebP).
    #[error("photo dimensions {width}x{height} exceed format limit")]
    DimensionsTooLarge {
        /// Image width.
        width: u32,
        /// Image height.
        height: u32,
    },
    /// JPEG encoding, decoding, or segment splicing failed.
    #[error("JPEG error: {0}")]
    Jpeg(String),
    /// WebP encoding or RIFF container splicing failed.
    #[error("WebP error: {0}")]
    Webp(String),
    /// JPEG XL encoding, decoding, or box splicing failed.
    #[error("JPEG XL error: {0}")]
    Jxl(String),
    /// Uncompressed 24-bit BMP decoding failed.
    #[error("BMP error: {0}")]
    Bmp(String),
    /// 16-bit PNG encoding or decoding failed.
    #[error("PNG error: {0}")]
    Png(String),
    /// 16-bit / 32-bit floating-point TIFF encoding or decoding failed.
    #[error("TIFF error: {0}")]
    Tiff(String),
    /// Portable `FloatMap` (`.pfm`) encoding or decoding failed.
    #[error("PFM error: {0}")]
    Pfm(String),
    /// Radiance RGBE (`.hdr`) encoding or decoding failed.
    #[error("Radiance HDR error: {0}")]
    Hdr(String),
    /// `OpenEXR` (`.exr`) encoding or decoding failed.
    #[error("OpenEXR error: {0}")]
    Exr(String),
    /// Embedded ICC profile parsing or color-management transform failed.
    #[error("ICC color-management error: {0}")]
    Icc(String),
    /// Requested format feature was not enabled at compile time.
    #[error("codec feature `{0}` is disabled")]
    FeatureDisabled(&'static str),
}

/// Alias for [`PhotoEncodeError`] across all encoding, decoding, container, and ICC routines.
pub type CodecError = PhotoEncodeError;

#[cfg(any(feature = "jpeg", feature = "webp", feature = "jxl"))]
pub(crate) fn validate_quality(quality: u8) -> Result<u8, PhotoEncodeError> {
    if (MIN_ENCODE_QUALITY..=MAX_ENCODE_QUALITY).contains(&quality) {
        Ok(quality)
    } else {
        Err(PhotoEncodeError::InvalidQuality(quality))
    }
}

#[cfg(any(feature = "jpeg", feature = "webp", feature = "jxl"))]
pub(crate) fn trim_trailing_nuls(mut bytes: &[u8]) -> &[u8] {
    while let Some((&0, prefix)) = bytes.split_last() {
        bytes = prefix;
    }
    bytes
}
