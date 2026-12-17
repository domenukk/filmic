//! Typed error enum for [`crate`] Bayer RAW demosaicing, burst alignment, and development failures.

use thiserror::Error;

/// Error returned by [`crate`] RAW demosaicing, burst merging, and sensor pipeline routines.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RawDevelopError {
    /// Image or mosaic dimensions were zero or invalid.
    #[error("invalid RAW dimensions: {0}")]
    InvalidDimensions(String),
    /// Buffer length calculation overflowed `usize`.
    #[error("RAW buffer size overflow: {0}")]
    BufferOverflow(String),
    /// Input CFA or RGB buffer was shorter than required for the declared dimensions.
    #[error("RAW buffer too short: got {actual}, expected at least {expected}")]
    BufferTooShort {
        /// Actual supplied element/byte count.
        actual: usize,
        /// Minimum required element/byte count.
        expected: usize,
    },
    /// Multi-frame burst merge preconditions failed (e.g. empty burst or mismatched frames).
    #[error("RAW burst merge error: {0}")]
    BurstMerge(String),
}
