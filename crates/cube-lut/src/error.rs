//! Typed error definitions for `.cube` 1D/3D LUT parsing, validation, and serialization.

use thiserror::Error;

/// Unified error returned by `.cube` LUT parsing, validation, and serialization routines.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CubeLutError {
    /// Input `.cube` header or lattice syntax is malformed.
    #[error("invalid .cube syntax: {0}")]
    InvalidSyntax(String),
    /// Declared 1D/3D lattice dimensions or entry counts do not match the data payload.
    #[error("invalid .cube lattice dimension or point count: {0}")]
    InvalidDimension(String),
    /// Declared `DOMAIN_MIN` / `DOMAIN_MAX` or `LUT_1D_INPUT_RANGE` bounds are invalid.
    #[error("invalid .cube domain range: {0}")]
    InvalidDomain(String),
    /// Formatting or serialization failed.
    #[error("failed to serialize .cube LUT: {0}")]
    Format(String),
}

impl From<CubeLutError> for String {
    fn from(err: CubeLutError) -> Self {
        err.to_string()
    }
}
