//! 2×2 Bayer and 6×6 Fujifilm X-Trans color filter array layouts re-exported from [`dng_io`],
//! plus [`dng_io::RawCfa`] and [`PixelSize`]/[`TiffOrientation`] bridges.

pub use dng_io::{BayerCfa, CfaColor, RawCfa, XTRANS_CFA_DIM, XTRANS_CFA_LEN, XTransCfaPattern};

use crate::capture::{
    error::{CaptureError, CaptureErrorKind},
    transform::{PixelSize, TiffOrientation},
};

/// Side length of a 2×2 Bayer CFA cell.
const BAYER_CELL: usize = 2;

/// Maximum valid DNG/RAW CFA color index (`0 = Red`, `1 = Green`, `2 = Blue`).
const MAX_RGB_CFA_CODE: u8 = 2;

/// Parses a `6×6` Fujifilm X-Trans CFA grid (`[[u8; 6]; 6]`, `0 = Red`, `1 = Green`, `2 = Blue`)
/// from a decoded [`RawCfa`], returning `None` for non-`6×6` or invalid patterns.
#[must_use]
pub fn xtrans_cfa_from_rawloader(cfa: &RawCfa) -> Option<[[u8; XTRANS_CFA_DIM]; XTRANS_CFA_DIM]> {
    if cfa.width != XTRANS_CFA_DIM || cfa.height != XTRANS_CFA_DIM {
        return None;
    }
    let mut flat = [0_u8; XTRANS_CFA_LEN];
    let mut grid = [[0_u8; XTRANS_CFA_DIM]; XTRANS_CFA_DIM];
    for row in 0..XTRANS_CFA_DIM {
        for col in 0..XTRANS_CFA_DIM {
            let code = u8::try_from(cfa.color_at(row, col)).unwrap_or(u8::MAX);
            if code > MAX_RGB_CFA_CODE {
                return None;
            }
            grid[row][col] = code;
            flat[row * XTRANS_CFA_DIM + col] = code;
        }
    }
    let _validated = XTransCfaPattern::from_dng_pattern(&flat)?;
    Some(grid)
}

/// Parses a validated [`XTransCfaPattern`] from a decoded [`RawCfa`], returning `None`
/// for non-`6×6` or invalid patterns.
#[must_use]
pub fn xtrans_pattern_from_rawloader(cfa: &RawCfa) -> Option<XTransCfaPattern> {
    let grid = xtrans_cfa_from_rawloader(cfa)?;
    let mut flat = [0_u8; XTRANS_CFA_LEN];
    for (row, cells) in grid.iter().enumerate() {
        flat[row * XTRANS_CFA_DIM..(row + 1) * XTRANS_CFA_DIM].copy_from_slice(cells);
    }
    XTransCfaPattern::from_dng_pattern(&flat)
}

/// Parses a `2×2` [`BayerCfa`] layout from a decoded [`RawCfa`].
///
/// # Errors
///
/// Returns [`CaptureErrorKind::UnsupportedCfa`] for non-`2×2` patterns (e.g. X-Trans) or cells
/// that are not one red, two green, and one blue sample.
pub fn bayer_cfa_from_rawloader(cfa: &RawCfa) -> Result<BayerCfa, CaptureError> {
    if cfa.width != BAYER_CELL || cfa.height != BAYER_CELL {
        return Err(CaptureError::new(
            CaptureErrorKind::UnsupportedCfa,
            format!(
                "CFA '{}' is {}x{}, expected a 2x2 Bayer cell",
                cfa.name, cfa.width, cfa.height
            ),
        ));
    }
    let pattern = [
        cfa.color_at(0, 0),
        cfa.color_at(0, 1),
        cfa.color_at(1, 0),
        cfa.color_at(1, 1),
    ];
    let mut cell = [CfaColor::Green; 4];
    for (slot, channel) in cell.iter_mut().zip(pattern) {
        *slot = CfaColor::from_code(channel).ok_or_else(|| {
            CaptureError::new(
                CaptureErrorKind::UnsupportedCfa,
                format!("CFA '{}' has non-RGB channel {channel}", cfa.name),
            )
        })?;
    }
    BayerCfa::ALL
        .into_iter()
        .find(|layout| layout.cell() == cell)
        .ok_or_else(|| {
            CaptureError::new(
                CaptureErrorKind::UnsupportedCfa,
                format!(
                    "CFA '{}' is not a Bayer RGGB/BGGR/GRBG/GBRG layout",
                    cfa.name
                ),
            )
        })
}

/// Finds the pixel-exact [`TiffOrientation`] transform that turns a mosaic of `cfa` and `size`
/// into `RGGB`.
///
/// # Errors
///
/// Returns [`CaptureError`] if `size` is smaller than `2×2` or has odd dimensions with no
/// pixel-exact alignment.
pub fn bayer_rggb_alignment(
    cfa: BayerCfa,
    size: PixelSize,
) -> Result<TiffOrientation, CaptureError> {
    cfa.rggb_alignment(size.into())
        .map(TiffOrientation::from)
        .map_err(CaptureError::from)
}

#[cfg(test)]
mod tests;
