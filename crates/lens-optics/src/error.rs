//! Unified error definitions for optical distortion and finishing kernels.

use thiserror::Error;

/// Unified error returned by `lens-optics` parameter and geometry validation routines.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LensOpticsError {
    /// Image or row dimensions are invalid or mismatched.
    #[error("invalid optical buffer dimensions: {0}")]
    InvalidDimensions(String),
    /// Optical coefficient or aspect parameter is non-finite or out of physical bounds.
    #[error("invalid optical parameter: {0}")]
    InvalidParameter(String),
}
