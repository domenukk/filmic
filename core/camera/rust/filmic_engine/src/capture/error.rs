//! Typed error shared by the capture finishing domain and its FFI entry points.

use serde::{Deserialize, Serialize};

/// Failure category of a capture operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CaptureErrorKind {
    /// A caller-supplied argument is out of range (crop factor, quality, geometry, degrees).
    InvalidInput,
    /// Reading or writing a capture file failed.
    Io,
    /// The negative could not be decoded.
    Decode,
    /// The file format is not a supported RAW/DNG or encoded image.
    UnsupportedFormat,
    /// The sensor color filter array is not a 2×2 Bayer layout the pipeline can align to RGGB.
    UnsupportedCfa,
    /// Burst frames do not share the same dimensions.
    DimensionMismatch,
    /// Burst frames do not share the same color filter array layout.
    CfaMismatch,
    /// Grading or resizing the developed image failed.
    Develop,
    /// Encoding the output JPEG or DNG failed.
    Encode,
}

/// Typed capture error: a [`CaptureErrorKind`] plus a human-readable detail.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("capture {kind:?}: {detail}")]
pub struct CaptureError {
    /// Failure category.
    pub kind: CaptureErrorKind,
    /// Human-readable detail (offending value, path, or underlying error text).
    pub detail: String,
}

impl CaptureError {
    /// Creates a [`CaptureError`] and logs it at error level.
    #[must_use]
    pub fn new(kind: CaptureErrorKind, detail: impl Into<String>) -> Self {
        let detail = detail.into();
        log::error!("capture {kind:?}: {detail}");
        Self { kind, detail }
    }
}

impl From<dng_io::DngErrorKind> for CaptureErrorKind {
    fn from(kind: dng_io::DngErrorKind) -> Self {
        match kind {
            dng_io::DngErrorKind::InvalidInput => Self::InvalidInput,
            dng_io::DngErrorKind::UnsupportedFormat => Self::UnsupportedFormat,
            dng_io::DngErrorKind::UnsupportedCfa => Self::UnsupportedCfa,
            dng_io::DngErrorKind::Decode => Self::Decode,
            dng_io::DngErrorKind::Encode => Self::Encode,
            dng_io::DngErrorKind::Io => Self::Io,
        }
    }
}

impl From<dng_io::DngError> for CaptureError {
    fn from(err: dng_io::DngError) -> Self {
        Self::new(err.kind.into(), err.detail)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_and_debug_name_the_kind_and_detail() {
        const DETAIL: &str = "rawloader decode failed: unknown camera";
        let err = CaptureError::new(CaptureErrorKind::Decode, DETAIL);
        assert_eq!(err.to_string(), format!("capture Decode: {DETAIL}"));
        let debug = format!("{err:?}");
        assert!(
            debug.contains("Decode") && debug.contains(DETAIL),
            "{debug}"
        );
    }
}
