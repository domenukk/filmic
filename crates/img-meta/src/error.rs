//! Unified error definitions for image container inspection, EXIF parsing, and box rewriting.

use thiserror::Error;

/// Unified error returned by `img-meta` container and metadata operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ImgMetaError {
    /// Input container header or byte layout is truncated or malformed.
    #[error("malformed image or video container: {0}")]
    MalformedContainer(String),
    /// Requested metadata segment or payload exceeds container limits.
    #[error("metadata payload limit exceeded: {0}")]
    PayloadLimit(String),
    /// Container feature (such as JPEG XL header decoding or `BigTIFF`) is unsupported or disabled.
    #[error("unsupported container feature: {0}")]
    UnsupportedFeature(String),
    /// Filesystem or stream I/O failure during streaming container inspection or scrubbing.
    #[error("container I/O error: {0}")]
    Io(String),
}

impl From<ImgMetaError> for String {
    fn from(err: ImgMetaError) -> Self {
        err.to_string()
    }
}
