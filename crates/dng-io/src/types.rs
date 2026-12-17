//! Core error, pixel geometry, TIFF orientation dihedral group, Bayer CFA, rational, and civil
//! timestamp types for DNG I/O.

use serde::{Deserialize, Serialize};
use thiserror::Error;

const BAYER_CELL: u32 = 2;
const QUARTER_TURNS_PER_REVOLUTION: u8 = 4;
const MAX_UTC_OFFSET_MINUTES: i16 = 18 * 60;
const MILLIS_PER_SECOND: i64 = 1_000;
const SECONDS_PER_MINUTE: i64 = 60;
const SECONDS_PER_HOUR: i64 = 3_600;
const SECONDS_PER_DAY: i64 = 86_400;

/// Coarse failure category returned by [`DngError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DngErrorKind {
    /// Invalid dimensions, buffer sizes, crop rectangles, or parameter values.
    InvalidInput,
    /// Valid container using an unsupported layout, compression, or unrelocatable tag.
    UnsupportedFormat,
    /// Non-2×2 or non-RGB color filter array pattern.
    UnsupportedCfa,
    /// Malformed TIFF/DNG header, IFD table, or corrupt compressed strip payload.
    Decode,
    /// Overflow, Deflate failure, or writer error during DNG serialization.
    Encode,
    /// Filesystem I/O failure during atomic archival replacement.
    Io,
}

/// Structured error returned by `dng-io` read, write, XMP, and archival routines.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{kind:?}: {detail}")]
pub struct DngError {
    /// Failure classification.
    pub kind: DngErrorKind,
    /// Human-readable diagnostic detail.
    pub detail: String,
}

impl DngError {
    /// Creates a new [`DngError`] with `kind` and `detail`.
    #[must_use]
    pub fn new(kind: DngErrorKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }
}

/// Width and height of a sensor plane or image in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct DngSize {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

impl DngSize {
    /// Total pixel count (`width * height`) without 32-bit overflow.
    #[must_use]
    pub const fn pixel_count(self) -> u64 {
        (self.width as u64) * (self.height as u64)
    }

    /// Returns `true` when either dimension is zero.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }
}

/// Axis-aligned rectangle in pixel coordinates (`x`, `y` is the inclusive top-left corner).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct DngRect {
    /// Left column in pixels.
    pub x: u32,
    /// Top row in pixels.
    pub y: u32,
    /// Rectangle width in pixels.
    pub width: u32,
    /// Rectangle height in pixels.
    pub height: u32,
}

impl DngRect {
    /// Rectangle covering an entire image of `size`.
    #[must_use]
    pub const fn full(size: DngSize) -> Self {
        Self {
            x: 0,
            y: 0,
            width: size.width,
            height: size.height,
        }
    }

    /// Pixel dimensions of this rectangle.
    #[must_use]
    pub const fn size(self) -> DngSize {
        DngSize {
            width: self.width,
            height: self.height,
        }
    }

    /// Returns `true` when non-empty and completely contained inside `bounds`.
    #[must_use]
    pub fn fits_within(self, bounds: DngSize) -> bool {
        let right = u64::from(self.x) + u64::from(self.width);
        let bottom = u64::from(self.y) + u64::from(self.height);
        !self.size().is_empty()
            && right <= u64::from(bounds.width)
            && bottom <= u64::from(bounds.height)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mirror {
    None,
    Horizontal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Dihedral {
    quarter_turns_cw: u8,
    mirror: Mirror,
}

/// TIFF/EXIF `Orientation` (`0x0112`) values `1..=8`: exact transform from stored pixels to upright.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum DngOrientation {
    /// `1`: stored pixels are upright.
    #[default]
    TopLeft,
    /// `2`: mirror horizontally (left-to-right).
    TopRight,
    /// `3`: rotate 180 degrees.
    BottomRight,
    /// `4`: mirror vertically (top-to-bottom).
    BottomLeft,
    /// `5`: transpose (rotate 90° CW, then mirror horizontally).
    LeftTop,
    /// `6`: rotate 90° clockwise.
    RightTop,
    /// `7`: transverse (rotate 270° CW, then mirror horizontally).
    RightBottom,
    /// `8`: rotate 270° clockwise (90° counter-clockwise).
    LeftBottom,
}

impl DngOrientation {
    /// All eight orientations in ascending TIFF tag order (`1..=8`).
    pub const ALL: [Self; 8] = [
        Self::TopLeft,
        Self::TopRight,
        Self::BottomRight,
        Self::BottomLeft,
        Self::LeftTop,
        Self::RightTop,
        Self::RightBottom,
        Self::LeftBottom,
    ];

    /// TIFF/EXIF `Orientation` (`0x0112`) integer code (`1..=8`).
    #[must_use]
    pub const fn tag_value(self) -> u16 {
        match self {
            Self::TopLeft => 1,
            Self::TopRight => 2,
            Self::BottomRight => 3,
            Self::BottomLeft => 4,
            Self::LeftTop => 5,
            Self::RightTop => 6,
            Self::RightBottom => 7,
            Self::LeftBottom => 8,
        }
    }

    /// Parses a TIFF/EXIF `Orientation` tag value (`1..=8`).
    ///
    /// # Errors
    ///
    /// Returns [`DngErrorKind::InvalidInput`] for values outside `1..=8`.
    pub fn from_tag_value(value: u16) -> Result<Self, DngError> {
        Self::ALL
            .into_iter()
            .find(|o| o.tag_value() == value)
            .ok_or_else(|| {
                DngError::new(
                    DngErrorKind::InvalidInput,
                    format!("TIFF orientation tag value {value} is outside 1..=8"),
                )
            })
    }

    /// Pure clockwise rotation by `quarter_turns` (modulo 4) without mirroring.
    #[must_use]
    pub const fn from_clockwise_quarter_turns(quarter_turns: u8) -> Self {
        Self::from_dihedral(Dihedral {
            quarter_turns_cw: quarter_turns % QUARTER_TURNS_PER_REVOLUTION,
            mirror: Mirror::None,
        })
    }

    const fn dihedral(self) -> Dihedral {
        let (quarter_turns_cw, mirror) = match self {
            Self::TopLeft => (0, Mirror::None),
            Self::TopRight => (0, Mirror::Horizontal),
            Self::BottomRight => (2, Mirror::None),
            Self::BottomLeft => (2, Mirror::Horizontal),
            Self::LeftTop => (1, Mirror::Horizontal),
            Self::RightTop => (1, Mirror::None),
            Self::RightBottom => (3, Mirror::Horizontal),
            Self::LeftBottom => (3, Mirror::None),
        };
        Dihedral {
            quarter_turns_cw,
            mirror,
        }
    }

    const fn from_dihedral(d: Dihedral) -> Self {
        match (d.quarter_turns_cw % QUARTER_TURNS_PER_REVOLUTION, d.mirror) {
            (0, Mirror::None) => Self::TopLeft,
            (0, Mirror::Horizontal) => Self::TopRight,
            (2, Mirror::None) => Self::BottomRight,
            (2, Mirror::Horizontal) => Self::BottomLeft,
            (1, Mirror::Horizontal) => Self::LeftTop,
            (1, Mirror::None) => Self::RightTop,
            (3, Mirror::Horizontal) => Self::RightBottom,
            _ => Self::LeftBottom,
        }
    }

    /// Clockwise quarter turns applied before the optional horizontal mirror.
    #[must_use]
    pub const fn quarter_turns_cw(self) -> u8 {
        self.dihedral().quarter_turns_cw
    }

    /// Returns `true` when this orientation includes a horizontal mirror.
    #[must_use]
    pub const fn is_mirrored(self) -> bool {
        matches!(self.dihedral().mirror, Mirror::Horizontal)
    }

    /// Returns `true` when width and height swap (odd quarter turns).
    #[must_use]
    pub const fn swaps_axes(self) -> bool {
        !self.quarter_turns_cw().is_multiple_of(2)
    }

    /// Composes `self` followed by `then` in the dihedral group `D_4`.
    #[must_use]
    pub const fn then(self, then: Self) -> Self {
        let first = self.dihedral();
        let second = then.dihedral();
        let second_turns = match first.mirror {
            Mirror::None => second.quarter_turns_cw,
            Mirror::Horizontal => {
                (QUARTER_TURNS_PER_REVOLUTION - second.quarter_turns_cw)
                    % QUARTER_TURNS_PER_REVOLUTION
            }
        };
        let mirror = match (first.mirror, second.mirror) {
            (Mirror::None, Mirror::None) | (Mirror::Horizontal, Mirror::Horizontal) => Mirror::None,
            _ => Mirror::Horizontal,
        };
        Self::from_dihedral(Dihedral {
            quarter_turns_cw: first.quarter_turns_cw + second_turns,
            mirror,
        })
    }

    /// Group inverse `self^{-1}` satisfying `self.then(self.inverse()) == TopLeft`.
    #[must_use]
    pub const fn inverse(self) -> Self {
        let d = self.dihedral();
        match d.mirror {
            Mirror::Horizontal => self,
            Mirror::None => Self::from_clockwise_quarter_turns(
                (QUARTER_TURNS_PER_REVOLUTION - d.quarter_turns_cw) % QUARTER_TURNS_PER_REVOLUTION,
            ),
        }
    }

    /// Upright pixel dimensions for a stored image of `stored` size.
    #[must_use]
    pub const fn display_size(self, stored: DngSize) -> DngSize {
        if self.swaps_axes() {
            DngSize {
                width: stored.height,
                height: stored.width,
            }
        } else {
            stored
        }
    }

    /// Maps `rect` from stored-pixel coordinates into upright display coordinates.
    ///
    /// # Errors
    ///
    /// Returns [`DngErrorKind::InvalidInput`] if `rect` does not fit within `stored`.
    pub fn stored_to_display_rect(
        self,
        rect: DngRect,
        stored: DngSize,
    ) -> Result<DngRect, DngError> {
        if !rect.fits_within(stored) {
            return Err(DngError::new(
                DngErrorKind::InvalidInput,
                format!("rect {rect:?} does not fit inside {stored:?}"),
            ));
        }
        let d = self.dihedral();
        let mut mapped = rect;
        let mut bounds = stored;
        for _ in 0..d.quarter_turns_cw {
            mapped = DngRect {
                x: bounds.height - (mapped.y + mapped.height),
                y: mapped.x,
                width: mapped.height,
                height: mapped.width,
            };
            bounds = DngSize {
                width: bounds.height,
                height: bounds.width,
            };
        }
        if matches!(d.mirror, Mirror::Horizontal) {
            mapped.x = bounds.width - (mapped.x + mapped.width);
        }
        Ok(mapped)
    }

    /// Maps `rect` from upright display coordinates back to stored-pixel coordinates.
    ///
    /// # Errors
    ///
    /// Returns [`DngErrorKind::InvalidInput`] if `rect` does not fit within the display size.
    pub fn display_to_stored_rect(
        self,
        rect: DngRect,
        stored: DngSize,
    ) -> Result<DngRect, DngError> {
        self.inverse()
            .stored_to_display_rect(rect, self.display_size(stored))
    }

    /// Stored-pixel coordinates `(x, y)` corresponding to upright display pixel `(display_x, display_y)`.
    #[must_use]
    pub const fn stored_pixel(self, display_x: u32, display_y: u32, stored: DngSize) -> (u32, u32) {
        let last_x = stored.width - 1;
        let last_y = stored.height - 1;
        match self {
            Self::TopLeft => (display_x, display_y),
            Self::TopRight => (last_x - display_x, display_y),
            Self::BottomRight => (last_x - display_x, last_y - display_y),
            Self::BottomLeft => (display_x, last_y - display_y),
            Self::LeftTop => (display_y, display_x),
            Self::RightTop => (display_y, last_y - display_x),
            Self::RightBottom => (last_x - display_y, last_y - display_x),
            Self::LeftBottom => (last_x - display_y, display_x),
        }
    }
}

/// Crops `region` out of an interleaved pixel buffer of `stored` size and applies `orientation`.
///
/// # Errors
///
/// Returns [`DngErrorKind::InvalidInput`] if `samples.len()` mismatches, `channels == 0`, or
/// `region` lies outside `stored`.
pub fn orient_region<T: Copy + Default + Send + Sync>(
    samples: &[T],
    channels: usize,
    stored: DngSize,
    region: DngRect,
    orientation: DngOrientation,
) -> Result<(Vec<T>, DngSize), DngError> {
    let buffer_len = |size: DngSize| {
        usize::try_from(size.pixel_count())
            .ok()
            .and_then(|px| px.checked_mul(channels))
            .filter(|&len| len > 0)
            .ok_or_else(|| {
                DngError::new(
                    DngErrorKind::InvalidInput,
                    format!("{size:?} with {channels} channels has no valid buffer length"),
                )
            })
    };
    let expected = buffer_len(stored)?;
    if samples.len() != expected || !region.fits_within(stored) {
        return Err(DngError::new(
            DngErrorKind::InvalidInput,
            format!(
                "buffer of {} samples (expected {expected}) cannot provide region {region:?}",
                samples.len()
            ),
        ));
    }
    let region_size = region.size();
    let display = orientation.display_size(region_size);
    let out_len = buffer_len(display)?;
    let stored_row = (stored.width as usize) * channels;
    let out_row = (display.width as usize) * channels;
    let mut out = vec![T::default(); out_len];
    let fill_row = |(row, display_y): (&mut [T], u32)| {
        for (pixel, display_x) in row.chunks_exact_mut(channels).zip(0_u32..) {
            let (x, y) = orientation.stored_pixel(display_x, display_y, region_size);
            let start =
                ((region.y + y) as usize) * stored_row + ((region.x + x) as usize) * channels;
            pixel.copy_from_slice(&samples[start..start + channels]);
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    {
        use rayon::prelude::*;
        out.par_chunks_exact_mut(out_row)
            .zip(0_u32..display.height)
            .for_each(fill_row);
    }
    #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
    {
        out.chunks_exact_mut(out_row)
            .zip(0_u32..display.height)
            .for_each(fill_row);
    }
    Ok((out, display))
}

/// Filter color of a single Bayer CFA photosite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CfaColor {
    /// Red filter (`CFAPattern` code `0`).
    Red,
    /// Green filter (`CFAPattern` code `1`).
    Green,
    /// Blue filter (`CFAPattern` code `2`).
    Blue,
}

impl CfaColor {
    /// Adobe DNG `CFAPattern` (`0x828E`) byte value (`0 = Red, 1 = Green, 2 = Blue`).
    #[must_use]
    pub const fn dng_code(self) -> u8 {
        match self {
            Self::Red => 0,
            Self::Green => 1,
            Self::Blue => 2,
        }
    }

    /// Parses a DNG `CFAPattern` byte code (`0`, `1`, `2`).
    #[must_use]
    pub const fn from_code(code: usize) -> Option<Self> {
        match code {
            0 => Some(Self::Red),
            1 => Some(Self::Green),
            2 => Some(Self::Blue),
            _ => None,
        }
    }
}

/// The four standard 2×2 Bayer CFA mosaic arrangements, named by their top-left cell row-major.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum BayerCfa {
    /// `R G / G B`.
    #[default]
    Rggb,
    /// `B G / G R`.
    Bggr,
    /// `G R / B G`.
    Grbg,
    /// `G B / R G`.
    Gbrg,
}

impl BayerCfa {
    /// All four 2×2 Bayer layouts.
    pub const ALL: [Self; 4] = [Self::Rggb, Self::Bggr, Self::Grbg, Self::Gbrg];

    /// Top-left 2×2 cell as `[row0_col0, row0_col1, row1_col0, row1_col1]`.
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

    /// Canonical 4-character name (`"RGGB"`, `"BGGR"`, `"GRBG"`, `"GBRG"`).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Rggb => "RGGB",
            Self::Bggr => "BGGR",
            Self::Grbg => "GRBG",
            Self::Gbrg => "GBRG",
        }
    }

    /// Filter color at sensor coordinate `(row, col)`.
    #[must_use]
    pub const fn color_at(self, row: u32, col: u32) -> CfaColor {
        let index = (row % BAYER_CELL) * BAYER_CELL + (col % BAYER_CELL);
        self.cell()[index as usize]
    }

    /// DNG `CFAPattern` (`0x828E`) 4-byte pattern for this layout.
    #[must_use]
    pub const fn dng_pattern(self) -> [u8; 4] {
        let c = self.cell();
        [
            c[0].dng_code(),
            c[1].dng_code(),
            c[2].dng_code(),
            c[3].dng_code(),
        ]
    }

    /// Parses a 4-byte DNG `CFAPattern` (`0x828E`) slice.
    #[must_use]
    pub const fn from_dng_pattern(bytes: &[u8]) -> Option<Self> {
        match bytes {
            [0, 1, 1, 2] => Some(Self::Rggb),
            [2, 1, 1, 0] => Some(Self::Bggr),
            [1, 0, 2, 1] => Some(Self::Grbg),
            [1, 2, 0, 1] => Some(Self::Gbrg),
            _ => None,
        }
    }

    /// Converts a decoded `rawloader::CFA` descriptor into [`BayerCfa`].
    ///
    /// # Errors
    ///
    /// Returns [`DngErrorKind::UnsupportedCfa`] for non-2×2 patterns (such as X-Trans) or non-RGB cells.
    #[cfg(feature = "rawloader")]
    pub fn from_rawloader(cfa: &rawloader::CFA) -> Result<Self, DngError> {
        if cfa.width != BAYER_CELL as usize || cfa.height != BAYER_CELL as usize {
            return Err(DngError::new(
                DngErrorKind::UnsupportedCfa,
                format!(
                    "CFA '{}' is {}x{}, expected a 2x2 Bayer cell",
                    cfa.name, cfa.width, cfa.height
                ),
            ));
        }
        let mut cell = [CfaColor::Green; 4];
        for (idx, slot) in cell.iter_mut().enumerate() {
            let ch = cfa.color_at(idx / BAYER_CELL as usize, idx % BAYER_CELL as usize);
            *slot = CfaColor::from_code(ch).ok_or_else(|| {
                DngError::new(
                    DngErrorKind::UnsupportedCfa,
                    format!("CFA '{}' has non-RGB channel {ch}", cfa.name),
                )
            })?;
        }
        Self::ALL
            .into_iter()
            .find(|layout| layout.cell() == cell)
            .ok_or_else(|| {
                DngError::new(
                    DngErrorKind::UnsupportedCfa,
                    format!("CFA '{}' is not an RGGB/BGGR/GRBG/GBRG layout", cfa.name),
                )
            })
    }

    /// Finds the exact non-cropping [`DngOrientation`] transform that aligns a mosaic of `size` to `RGGB`.
    ///
    /// # Errors
    ///
    /// Returns [`DngErrorKind::InvalidInput`] if smaller than `2×2`, or [`DngErrorKind::UnsupportedCfa`]
    /// if odd dimensions admit no pixel-exact alignment.
    pub fn rggb_alignment(self, size: DngSize) -> Result<DngOrientation, DngError> {
        if size.width < BAYER_CELL || size.height < BAYER_CELL {
            return Err(DngError::new(
                DngErrorKind::InvalidInput,
                format!("mosaic {size:?} is smaller than one Bayer cell"),
            ));
        }
        let mut candidates = DngOrientation::ALL;
        candidates.sort_by_key(|o| o.swaps_axes());
        for candidate in candidates {
            let mut cell = [CfaColor::Green; 4];
            for (idx, slot) in (0_u32..).zip(cell.iter_mut()) {
                let (x, y) = candidate.stored_pixel(idx % BAYER_CELL, idx / BAYER_CELL, size);
                *slot = self.color_at(y, x);
            }
            if cell == Self::Rggb.cell() {
                return Ok(candidate);
            }
        }
        Err(DngError::new(
            DngErrorKind::UnsupportedCfa,
            format!("no pixel-exact transform aligns {self:?} {size:?} to RGGB"),
        ))
    }
}

/// Edge length of a Fujifilm X-Trans CFA periodic cell (`6` photosites).
pub const XTRANS_CFA_DIM: usize = 6;
/// Total photosite count of a Fujifilm X-Trans `6×6` CFA periodic cell (`36`).
pub const XTRANS_CFA_LEN: usize = XTRANS_CFA_DIM * XTRANS_CFA_DIM;
const XTRANS_CFA_DIM_U32: u32 = 6;
const XTRANS_PACK_SLOTS_PER_WORD: usize = 16;

/// Validated `6×6` Fujifilm X-Trans color filter array pattern (`0 = Red, 1 = Green, 2 = Blue`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct XTransCfaPattern([[u8; XTRANS_CFA_DIM]; XTRANS_CFA_DIM]);

impl Default for XTransCfaPattern {
    fn default() -> Self {
        Self::FUJIFILM_DEFAULT
    }
}

impl XTransCfaPattern {
    /// Canonical Fujifilm X-Trans `6×6` CFA matrix:
    /// `[[G,B,G,G,R,G], [R,G,R,B,G,B], [G,B,G,G,R,G], [G,R,G,G,B,G], [B,G,B,R,G,R], [G,R,G,G,B,G]]`.
    pub const FUJIFILM_DEFAULT: Self = Self([
        [1, 2, 1, 1, 0, 1],
        [0, 1, 0, 2, 1, 2],
        [1, 2, 1, 1, 0, 1],
        [1, 0, 1, 1, 2, 1],
        [2, 1, 2, 0, 1, 0],
        [1, 0, 1, 1, 2, 1],
    ]);

    /// Parses and validates a 36-byte row-major DNG `CFAPattern` (`0x828E`) for a `6×6` X-Trans sensor.
    ///
    /// Rejects any slice whose length is not `36`, contains a channel code outside `0..=2`, or lacks
    /// any of Red (`0`), Green (`1`), or Blue (`2`).
    #[must_use]
    pub fn from_dng_pattern(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != XTRANS_CFA_LEN {
            return None;
        }
        let mut has_channel = [false; 3];
        let mut grid = [[0_u8; XTRANS_CFA_DIM]; XTRANS_CFA_DIM];
        for (idx, &code) in bytes.iter().enumerate() {
            if usize::from(code) >= has_channel.len() {
                return None;
            }
            has_channel[usize::from(code)] = true;
            grid[idx / XTRANS_CFA_DIM][idx % XTRANS_CFA_DIM] = code;
        }
        has_channel
            .iter()
            .all(|&present| present)
            .then_some(Self(grid))
    }

    /// Returns the row-major 36-byte DNG `CFAPattern` (`0x828E`) representation.
    #[must_use]
    pub const fn dng_pattern(self) -> [u8; XTRANS_CFA_LEN] {
        let mut out = [0_u8; XTRANS_CFA_LEN];
        let mut r = 0;
        while r < XTRANS_CFA_DIM {
            let mut c = 0;
            while c < XTRANS_CFA_DIM {
                out[r * XTRANS_CFA_DIM + c] = self.0[r][c];
                c += 1;
            }
            r += 1;
        }
        out
    }

    /// Filter color at sensor coordinate `(row, col)` modulo `6×6`.
    #[must_use]
    pub const fn color_at(self, row: u32, col: u32) -> CfaColor {
        let code = self.0[(row % XTRANS_CFA_DIM_U32) as usize][(col % XTRANS_CFA_DIM_U32) as usize];
        match code {
            0 => CfaColor::Red,
            2 => CfaColor::Blue,
            _ => CfaColor::Green,
        }
    }

    /// Shifts this `6×6` periodic pattern after cropping an `ActiveArea` starting at `(left, top)`.
    #[must_use]
    pub const fn shifted(self, left: usize, top: usize) -> Self {
        let dx = left % XTRANS_CFA_DIM;
        let dy = top % XTRANS_CFA_DIM;
        if dx == 0 && dy == 0 {
            return self;
        }
        let mut grid = [[0_u8; XTRANS_CFA_DIM]; XTRANS_CFA_DIM];
        let mut r = 0;
        while r < XTRANS_CFA_DIM {
            let mut c = 0;
            while c < XTRANS_CFA_DIM {
                grid[r][c] = self.0[(r + dy) % XTRANS_CFA_DIM][(c + dx) % XTRANS_CFA_DIM];
                c += 1;
            }
            r += 1;
        }
        Self(grid)
    }

    /// Packs all 36 2-bit channel codes (`0 = R, 1 = G, 2 = B`) into three `u32` words
    /// (`word = idx / 16`, `shift = (idx % 16) * 2`) for zero-overhead WGSL shader uniforms.
    #[must_use]
    pub const fn pack_u32_words(self) -> [u32; 3] {
        let mut words = [0_u32; 3];
        let mut idx = 0;
        while idx < XTRANS_CFA_LEN {
            let code = self.0[idx / XTRANS_CFA_DIM][idx % XTRANS_CFA_DIM] as u32;
            let w = idx / XTRANS_PACK_SLOTS_PER_WORD;
            let shift = (idx % XTRANS_PACK_SLOTS_PER_WORD) * 2;
            words[w] |= (code & 3) << shift;
            idx += 1;
        }
        words
    }

    /// Converts a decoded `6×6` `rawloader::CFA` descriptor into [`XTransCfaPattern`].
    ///
    /// # Errors
    ///
    /// Returns [`DngErrorKind::UnsupportedCfa`] if `cfa` is not a valid `6×6` RGB pattern.
    #[cfg(feature = "rawloader")]
    pub fn from_rawloader(cfa: &rawloader::CFA) -> Result<Self, DngError> {
        if cfa.width != XTRANS_CFA_DIM || cfa.height != XTRANS_CFA_DIM {
            return Err(DngError::new(
                DngErrorKind::UnsupportedCfa,
                format!(
                    "CFA '{}' is {}x{}, expected a 6x6 X-Trans cell",
                    cfa.name, cfa.width, cfa.height
                ),
            ));
        }
        let mut bytes = [0_u8; XTRANS_CFA_LEN];
        for r in 0..XTRANS_CFA_DIM {
            for c in 0..XTRANS_CFA_DIM {
                let color = CfaColor::from_code(cfa.color_at(r, c)).ok_or_else(|| {
                    DngError::new(
                        DngErrorKind::UnsupportedCfa,
                        format!("CFA '{}' has non-RGB channel at ({r}, {c})", cfa.name),
                    )
                })?;
                bytes[r * XTRANS_CFA_DIM + c] = color.dng_code();
            }
        }
        Self::from_dng_pattern(&bytes).ok_or_else(|| {
            DngError::new(
                DngErrorKind::UnsupportedCfa,
                format!(
                    "CFA '{}' does not contain all R, G, and B channels",
                    cfa.name
                ),
            )
        })
    }
}

/// Strongly-typed sensor CFA layout supporting both standard `2×2` Bayer and `6×6` Fujifilm X-Trans.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RawCfaLayout {
    /// Standard `2×2` Bayer mosaic (`RGGB`, `BGGR`, `GRBG`, `GBRG`).
    Bayer(BayerCfa),
    /// Fujifilm `6×6` X-Trans mosaic.
    XTrans(XTransCfaPattern),
}

impl Default for RawCfaLayout {
    fn default() -> Self {
        Self::Bayer(BayerCfa::Rggb)
    }
}

impl RawCfaLayout {
    /// Parses a DNG `CFARepeatPatternDim` (`0x828D`) + `CFAPattern` (`0x828E`) pair into either
    /// `2×2` [`RawCfaLayout::Bayer`] or `6×6` [`RawCfaLayout::XTrans`].
    #[must_use]
    pub fn from_dng_pattern(repeat_dim: Option<[u32; 2]>, bytes: &[u8]) -> Option<Self> {
        match (repeat_dim, bytes.len()) {
            (None | Some([2, 2]), 4) => BayerCfa::from_dng_pattern(bytes).map(Self::Bayer),
            (None | Some([6, 6]), XTRANS_CFA_LEN) => {
                XTransCfaPattern::from_dng_pattern(bytes).map(Self::XTrans)
            }
            _ => None,
        }
    }

    /// Converts a `rawloader::CFA` descriptor into [`RawCfaLayout`] (`2×2` Bayer or `6×6` X-Trans).
    ///
    /// # Errors
    ///
    /// Returns [`DngErrorKind::UnsupportedCfa`] for unsupported CFA dimensions or non-RGB channels.
    #[cfg(feature = "rawloader")]
    pub fn from_rawloader(cfa: &rawloader::CFA) -> Result<Self, DngError> {
        if cfa.width == BAYER_CELL as usize && cfa.height == BAYER_CELL as usize {
            BayerCfa::from_rawloader(cfa).map(Self::Bayer)
        } else if cfa.width == XTRANS_CFA_DIM && cfa.height == XTRANS_CFA_DIM {
            XTransCfaPattern::from_rawloader(cfa).map(Self::XTrans)
        } else {
            Err(DngError::new(
                DngErrorKind::UnsupportedCfa,
                format!(
                    "CFA '{}' has unsupported dimensions {}x{} (expected 2x2 Bayer or 6x6 X-Trans)",
                    cfa.name, cfa.width, cfa.height
                ),
            ))
        }
    }

    /// Filter color at sensor coordinate `(row, col)`.
    #[must_use]
    pub const fn color_at(self, row: u32, col: u32) -> CfaColor {
        match self {
            Self::Bayer(b) => b.color_at(row, col),
            Self::XTrans(x) => x.color_at(row, col),
        }
    }

    /// Returns `true` when this layout is a `6×6` Fujifilm X-Trans CFA.
    #[must_use]
    pub const fn is_xtrans(self) -> bool {
        matches!(self, Self::XTrans(_))
    }

    /// Extracts the `2×2` [`BayerCfa`] when `self` is [`RawCfaLayout::Bayer`].
    #[must_use]
    pub const fn as_bayer(self) -> Option<BayerCfa> {
        match self {
            Self::Bayer(b) => Some(b),
            Self::XTrans(_) => None,
        }
    }

    /// Extracts the `6×6` [`XTransCfaPattern`] when `self` is [`RawCfaLayout::XTrans`].
    #[must_use]
    pub const fn as_xtrans(self) -> Option<XTransCfaPattern> {
        match self {
            Self::Bayer(_) => None,
            Self::XTrans(x) => Some(x),
        }
    }

    /// Returns the TIFF `CFARepeatPatternDim` (`0x828D`) `[rows, cols]` pair.
    #[must_use]
    pub const fn repeat_dim(self) -> [u16; 2] {
        match self {
            Self::Bayer(_) => [2, 2],
            Self::XTrans(_) => [6, 6],
        }
    }
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "finite f64 clamped to [-f32::MAX, f32::MAX] converts via hardware round-to-nearest-even"
)]
pub(crate) fn f64_to_f32(val: f64) -> f32 {
    if !val.is_finite() {
        return 0.0;
    }
    val.clamp(f64::from(f32::MIN), f64::from(f32::MAX)) as f32
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "finite non-negative rounded f64 is clamped to [0.0, u32::MAX]"
)]
pub(crate) fn round_non_negative_f64_to_u32(val: f64) -> u32 {
    if !val.is_finite() || val <= 0.0 {
        return 0;
    }
    val.round().clamp(0.0, f64::from(u32::MAX)) as u32
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "finite non-negative floored f64 is clamped to [0.0, u32::MAX]"
)]
pub(crate) fn floor_non_negative_f64_to_u32(val: f64) -> u32 {
    if !val.is_finite() || val <= 0.0 {
        return 0;
    }
    val.floor().clamp(0.0, f64::from(u32::MAX)) as u32
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "finite non-negative floored f32 is clamped to [0.0, 16_777_216.0] which fits in u32"
)]
pub(crate) fn floor_non_negative_f32_to_u32(val: f32) -> u32 {
    const MAX_EXACT_F32_U32: f32 = 16_777_216.0;
    if !val.is_finite() || val <= 0.0 {
        return 0;
    }
    val.floor().min(MAX_EXACT_F32_U32) as u32
}

#[inline]
#[expect(
    clippy::cast_precision_loss,
    reason = "pixel coordinates and tile indices fit within f32 range"
)]
pub(crate) const fn usize_to_f32(val: usize) -> f32 {
    val as f32
}

/// Signed TIFF `SRATIONAL` `(numerator, denominator)` used for DNG `3×3` matrices and `BaselineExposure`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Srational(pub i32, pub i32);

impl Srational {
    const DENOM_SCALE: f64 = 10_000.0;

    /// Quantizes `value` (clamped to `[-32.0, 32.0]`) to a `10_000`-denominator `SRATIONAL`.
    #[must_use]
    pub fn from_f32(value: f32) -> Self {
        if !value.is_finite() {
            return Self(0, 10_000);
        }
        let clamped = f64::from(value.clamp(-32.0, 32.0));
        let mag = i32::try_from(round_non_negative_f64_to_u32(
            clamped.abs() * Self::DENOM_SCALE,
        ))
        .unwrap_or(320_000);
        Self(if clamped < 0.0 { -mag } else { mag }, 10_000)
    }
}

/// Unsigned TIFF `RATIONAL` `(numerator, denominator)` used for DNG `AsShotNeutral` and Exif optics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Urational(pub u32, pub u32);

impl Urational {
    const DENOM_SCALE: f64 = 10_000.0;

    /// Quantizes a positive `value` (clamped to `[1e-4, 16.0]`) to a `10_000`-denominator `RATIONAL`.
    #[must_use]
    pub fn from_f32(value: f32) -> Self {
        if !value.is_finite() || value <= 0.0 {
            return Self(10_000, 10_000);
        }
        let scaled =
            round_non_negative_f64_to_u32(f64::from(value.clamp(1.0e-4, 16.0)) * Self::DENOM_SCALE);
        Self(scaled.max(1), 10_000)
    }
}

/// Capture timestamp (Unix epoch milliseconds + local UTC offset in minutes) for DNG Exif tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DngTimestamp {
    /// Milliseconds since `1970-01-01T00:00:00Z`.
    pub unix_epoch_ms: i64,
    /// Local civil UTC offset in minutes (clamped to `±1080`).
    pub utc_offset_minutes: i16,
}

impl DngTimestamp {
    /// Constructs a [`DngTimestamp`] clamping `utc_offset_minutes` to `[-1080, +1080]`.
    #[must_use]
    pub fn new(unix_epoch_ms: i64, utc_offset_minutes: i16) -> Self {
        Self {
            unix_epoch_ms,
            utc_offset_minutes: utc_offset_minutes
                .clamp(-MAX_UTC_OFFSET_MINUTES, MAX_UTC_OFFSET_MINUTES),
        }
    }

    /// Formats local civil time as EXIF `"YYYY:MM:DD HH:MM:SS"`.
    #[must_use]
    pub fn exif_datetime(self) -> String {
        let utc_secs = self.unix_epoch_ms.div_euclid(MILLIS_PER_SECOND);
        let local_secs =
            utc_secs.saturating_add(i64::from(self.utc_offset_minutes) * SECONDS_PER_MINUTE);
        let days = local_secs.div_euclid(SECONDS_PER_DAY);
        let sod = local_secs.rem_euclid(SECONDS_PER_DAY);
        let (year, month, day) = civil_from_days(days);
        let hour = sod / SECONDS_PER_HOUR;
        let minute = (sod % SECONDS_PER_HOUR) / SECONDS_PER_MINUTE;
        let second = sod % SECONDS_PER_MINUTE;
        format!("{year:04}:{month:02}:{day:02} {hour:02}:{minute:02}:{second:02}")
    }

    /// Formats the UTC offset as EXIF 2.31 `OffsetTimeOriginal` (`"+HH:MM"` or `"-HH:MM"`).
    #[must_use]
    pub fn exif_offset(self) -> String {
        let sign = if self.utc_offset_minutes < 0 {
            '-'
        } else {
            '+'
        };
        let abs = self.utc_offset_minutes.unsigned_abs();
        format!("{sign}{:02}:{:02}", abs / 60, abs % 60)
    }

    /// Formats sub-second milliseconds as EXIF 3-digit `SubSecTimeOriginal` (`"000".."999"`).
    #[must_use]
    pub fn exif_subsec(self) -> String {
        format!("{:03}", self.unix_epoch_ms.rem_euclid(MILLIS_PER_SECOND))
    }
}

/// Howard Hinnant days-to-civil algorithm (`0` -> `1970-01-01`).
const fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + (m <= 2) as i64, m, d)
}

/// Converts a UNIX UTC timestamp in seconds into `(year, month, day, hour, minute, second)`.
#[must_use]
pub(crate) fn utc_ymdhms_from_unix_secs(unix_secs: u64) -> Option<(i64, i64, i64, u32, u32, u32)> {
    const MAX_EXIF_YEAR: i64 = 9_999;
    let secs_i64 = i64::try_from(unix_secs).ok()?;
    let days = secs_i64.div_euclid(SECONDS_PER_DAY);
    let sod = secs_i64.rem_euclid(SECONDS_PER_DAY);
    let (year, month, day) = civil_from_days(days);
    if !(0..=MAX_EXIF_YEAR).contains(&year) {
        return None;
    }
    let hour = u32::try_from(sod / SECONDS_PER_HOUR).ok()?;
    let minute = u32::try_from((sod % SECONDS_PER_HOUR) / SECONDS_PER_MINUTE).ok()?;
    let second = u32::try_from(sod % SECONDS_PER_MINUTE).ok()?;
    Some((year, month, day, hour, minute, second))
}
