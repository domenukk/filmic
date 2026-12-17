//! Typed error enum for [`crate`] metering and frame validation failures.

use thiserror::Error;

/// Error returned when validating inputs to [`crate::compute_frame_metering`],
/// [`crate::compute_frame_metering_with_2d`], or GPU metering routines.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CameraMeteringError {
    /// Image width or height was zero.
    #[error("Frame dimensions must be strictly positive (got {width}x{height})")]
    InvalidDimensions {
        /// Supplied frame width.
        width: u32,
        /// Supplied frame height.
        height: u32,
    },
    /// Computing `width * height * 3` overflowed `usize`.
    #[error("Frame byte length overflow for {width}x{height}")]
    LengthOverflow {
        /// Supplied frame width.
        width: u32,
        /// Supplied frame height.
        height: u32,
    },
    /// Supplied packed `RGB8` buffer was shorter than `width * height * 3`.
    #[error("RGB buffer too small: got {actual} bytes, expected at least {expected}")]
    BufferTooSmall {
        /// Actual buffer byte length.
        actual: usize,
        /// Required minimum byte length (`width * height * 3`).
        expected: usize,
    },
    /// GPU shader compilation, buffer allocation, dispatch, or readback failed.
    #[error("GPU metering error: {0}")]
    Gpu(String),
}
