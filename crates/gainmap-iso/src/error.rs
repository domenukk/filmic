//! Typed error enum for ISO/TS 21496-1 gain-map metadata, container, and reconstruction failures.

use thiserror::Error;

/// Error returned by [`crate`] metadata serialization, container muxing/parsing, and HDR
/// reconstruction routines.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum GainMapError {
    /// Binary ISO/TS 21496-1 metadata encoding or decoding failed.
    #[error("ISO 21496-1 metadata error: {0}")]
    InvalidMetadata(String),
    /// Ultra HDR JPEG or JPEG XL `jhgm` container structure was invalid, truncated, or overflowed.
    #[error("HDR gain-map container error: {0}")]
    Container(String),
    /// Secondary gain-map JPEG compression failed.
    #[error("gain-map JPEG encoding error: {0}")]
    Encoding(String),
    /// Input dimensions, channel count, or sample buffer lengths were invalid or mismatched.
    #[error("invalid gain-map image dimensions or buffer: {0}")]
    InvalidDimensions(String),
    /// GPU shader compilation, buffer allocation, dispatch, or readback failed.
    #[error("GPU gain-map synthesis error: {0}")]
    Gpu(String),
}
