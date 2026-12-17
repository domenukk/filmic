//! In-memory Deflate-compressed DNG (`Compression = 8` / `32946`, `Predictor = 1` / `2`) normalizer
//! and strip inflation helpers delegated to [`dng_io`].

#[cfg(any(target_arch = "wasm32", test))]
use std::borrow::Cow;

use flate2::Decompress;

use crate::capture::error::CaptureError;

/// Rewrites a Deflate-compressed primary/SubIFD CFA DNG into an equivalent uncompressed in-memory
/// DNG when `rawloader` cannot read `Compression = 8` directly, returning `Cow::Borrowed(bytes)`
/// unchanged for all non-Deflate DNGs and vendor RAW files.
///
/// # Errors
///
/// Returns [`CaptureError`] if a Deflate CFA IFD has corrupt or truncated strips.
#[cfg(any(target_arch = "wasm32", test))]
pub fn normalize_deflate_dng_for_rawloader(bytes: &[u8]) -> Result<Cow<'_, [u8]>, CaptureError> {
    dng_io::normalize_deflate_dng_for_rawloader(bytes).map_err(CaptureError::from)
}

pub(super) fn collect_compressed_strips<'a>(
    bytes: &'a [u8],
    offsets: &[u32],
    counts: &[u32],
) -> Result<Vec<&'a [u8]>, CaptureError> {
    dng_io::collect_strips(bytes, offsets, counts).map_err(CaptureError::from)
}

pub(super) fn inflate_strip(
    decomp: &mut Decompress,
    compressed: &[u8],
    dst: &mut Vec<u8>,
    budget: usize,
) -> Result<(), CaptureError> {
    dng_io::inflate_strip(decomp, compressed, dst, budget).map_err(CaptureError::from)
}

pub(super) fn inflate_strip_exact(
    decomp: &mut Decompress,
    compressed: &[u8],
    dst: &mut [u8],
) -> Result<(), CaptureError> {
    dng_io::inflate_strip_exact(decomp, compressed, dst).map_err(CaptureError::from)
}

#[cfg(test)]
mod tests;
