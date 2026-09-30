//! 2×2 Bayer color filter array layouts and alignment of any Bayer mosaic to RGGB.
//!
//! The GPU and CPU development kernels read the mosaic as RGGB. Instead of cropping a row or
//! column (which would shift framing), a non-RGGB mosaic is mirrored/rotated with one of the
//! eight [`TiffOrientation`] transforms so its top-left 2×2 cell becomes R G / G B. Callers
//! undo that transform on the developed RGB image (or fold it into the capture orientation),
//! so the output stays pixel-exact.

use serde::{Deserialize, Serialize};

use crate::capture::{
    error::{CaptureError, CaptureErrorKind},
    transform::{PixelSize, TiffOrientation},
};

/// Side length of a Bayer CFA cell.
const BAYER_CELL: u32 = 2;

/// Color of one CFA sample (rawloader channel order: 0 = red, 1 = green, 2 = blue).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CfaColor {
    /// Red filter.
    Red,
    /// Green filter.
    Green,
    /// Blue filter.
    Blue,
}

impl CfaColor {
    const fn from_rawloader_channel(channel: usize) -> Option<Self> {
        match channel {
            0 => Some(Self::Red),
            1 => Some(Self::Green),
            2 => Some(Self::Blue),
            _ => None,
        }
    }

    /// DNG `CFAPattern` (`0x828E`) color code.
    #[must_use]
    pub const fn dng_code(self) -> u8 {
        match self {
            Self::Red => 0,
            Self::Green => 1,
            Self::Blue => 2,
        }
    }
}

/// The four 2×2 Bayer layouts, named by their top-left cell read row by row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BayerCfa {
    /// R G / G B.
    Rggb,
    /// B G / G R.
    Bggr,
    /// G R / B G.
    Grbg,
    /// G B / R G.
    Gbrg,
}

impl BayerCfa {
    /// All layouts.
    pub const ALL: [Self; 4] = [Self::Rggb, Self::Bggr, Self::Grbg, Self::Gbrg];

    /// Top-left 2×2 cell as `[row0col0, row0col1, row1col0, row1col1]`.
    #[must_use]
    pub const fn cell(self) -> [CfaColor; 4] {
        use CfaColor::{Blue, Green, Red};
        match self {
            Self::Rggb => [Red, Green, Green, Blue],
            Self::Bggr => [Blue, Green, Green, Red],
            Self::Grbg => [Green, Red, Blue, Green],
            Self::Gbrg => [Green, Blue, Red, Green],
        }
    }

    /// Filter color at `(row, col)`.
    #[must_use]
    pub const fn color_at(self, row: u32, col: u32) -> CfaColor {
        let index = (row % BAYER_CELL) * BAYER_CELL + (col % BAYER_CELL);
        self.cell()[index as usize]
    }

    /// DNG `CFAPattern` bytes for this layout.
    #[must_use]
    pub const fn dng_pattern(self) -> [u8; 4] {
        let cell = self.cell();
        [
            cell[0].dng_code(),
            cell[1].dng_code(),
            cell[2].dng_code(),
            cell[3].dng_code(),
        ]
    }

    /// Reads the layout of a decoded rawloader CFA.
    ///
    /// # Errors
    ///
    /// Returns [`CaptureErrorKind::UnsupportedCfa`] for non-2×2 patterns (e.g. X-Trans) or
    /// cells that are not one red, two green, and one blue sample.
    pub fn from_rawloader(cfa: &rawloader::CFA) -> Result<Self, CaptureError> {
        if cfa.width != BAYER_CELL as usize || cfa.height != BAYER_CELL as usize {
            return Err(CaptureError::new(
                CaptureErrorKind::UnsupportedCfa,
                format!(
                    "CFA '{}' is {}x{}, expected a 2x2 Bayer cell",
                    cfa.name, cfa.width, cfa.height
                ),
            ));
        }
        let mut cell = [CfaColor::Green; 4];
        for (index, slot) in cell.iter_mut().enumerate() {
            let channel = cfa.color_at(index / BAYER_CELL as usize, index % BAYER_CELL as usize);
            *slot = CfaColor::from_rawloader_channel(channel).ok_or_else(|| {
                CaptureError::new(
                    CaptureErrorKind::UnsupportedCfa,
                    format!("CFA '{}' has non-RGB channel {channel}", cfa.name),
                )
            })?;
        }
        Self::ALL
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

    /// Finds the transform that turns a mosaic of this layout and `size` into RGGB.
    ///
    /// Prefers transforms that keep the axes (mirrors / 180°) and returns
    /// [`TiffOrientation::TopLeft`] for RGGB input.
    ///
    /// # Errors
    ///
    /// Returns [`CaptureErrorKind::UnsupportedCfa`] when no pixel-exact transform exists for
    /// this size (possible only for odd dimensions), or [`CaptureErrorKind::InvalidInput`]
    /// for images smaller than one Bayer cell.
    pub fn rggb_alignment(self, size: PixelSize) -> Result<TiffOrientation, CaptureError> {
        if size.width < BAYER_CELL || size.height < BAYER_CELL {
            return Err(CaptureError::new(
                CaptureErrorKind::InvalidInput,
                format!("mosaic {size:?} is smaller than one Bayer cell"),
            ));
        }
        let mut candidates = TiffOrientation::ALL;
        candidates.sort_by_key(|orientation| orientation.swaps_axes());
        for candidate in candidates {
            if self.transformed_cell(candidate, size) == Self::Rggb.cell() {
                return Ok(candidate);
            }
        }
        Err(CaptureError::new(
            CaptureErrorKind::UnsupportedCfa,
            format!("no pixel-exact transform aligns {self:?} {size:?} to RGGB"),
        ))
    }

    fn transformed_cell(self, orientation: TiffOrientation, size: PixelSize) -> [CfaColor; 4] {
        let mut cell = [CfaColor::Green; 4];
        for (index, slot) in (0u32..).zip(cell.iter_mut()) {
            let (x, y) = orientation.stored_pixel(index % BAYER_CELL, index / BAYER_CELL, size);
            *slot = self.color_at(y, x);
        }
        cell
    }
}

#[cfg(test)]
#[path = "cfa_tests.rs"]
mod tests;
