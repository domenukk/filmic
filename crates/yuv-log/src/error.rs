//! Unified error definitions for YUV/P010 plane codecs and 10-bit cinema log transforms.

use thiserror::Error;

/// Unified error returned by `yuv-log` plane validation, encoding, and decoding routines.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum YuvLogError {
    /// Image or plane dimensions are zero, odd where even is required, or overflow `usize`.
    #[error("invalid YUV/Log frame dimensions: {0}")]
    InvalidDimensions(String),
    /// Input or output plane byte buffer does not match expected stride and size.
    #[error("YUV/Log buffer size mismatch: {0}")]
    BufferMismatch(String),
    /// Sample code value exceeds valid bit-depth range (e.g. `> 1023` for 10-bit Log).
    #[error("YUV/Log sample out of range: {0}")]
    SampleOutOfRange(String),
}

impl From<YuvLogError> for String {
    fn from(err: YuvLogError) -> Self {
        err.to_string()
    }
}
