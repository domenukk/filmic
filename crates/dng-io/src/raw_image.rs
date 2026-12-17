//! First-party decoded RAW image carrier types (`RawImage`, `RawImageData`, `RawCfa`,
//! `RawOrientation`) decoupled from `rawloader`, with optional `#[cfg(feature = "rawloader")]`
//! `From` adapters so native targets can omit `rawloader` entirely.

use std::fmt;

use crate::DngOrientation;

/// First-party periodic sensor color filter array descriptor (`2×2` Bayer, `6×6` X-Trans,
/// `2×8` / `12×12` multi-cell patterns, or empty `0×0` for monochrome / linear RGB).
#[derive(Clone, PartialEq, Eq)]
pub struct RawCfa {
    /// Pattern string (for example `"RGGB"` or 36-char Fujifilm X-Trans string).
    pub name: String,
    /// Horizontal repeat period of the CFA cell (`0` when absent/invalid).
    pub width: usize,
    /// Vertical repeat period of the CFA cell (`0` when absent/invalid).
    pub height: usize,
    /// Row-major channel codes (`0 = R, 1 = G, 2 = B, 3 = E/Y`) of length `width * height`.
    pattern: Vec<u8>,
}

impl RawCfa {
    /// Parses a CFA string (`""`, 4-char `2×2`, 16-char `2×8`, 36-char `6×6`, or 144-char `12×12`)
    /// using `R`/`G`/`B`/`E`/`M`/`Y` channel symbols. Unrecognized lengths or characters produce
    /// an invalid (`0×0`) descriptor without panicking.
    #[must_use]
    pub fn new(patname: &str) -> Self {
        let (width, height) = match patname.len() {
            0 => (0, 0),
            4 => (2, 2),
            16 => (2, 8),
            36 => (6, 6),
            144 => (12, 12),
            _ => {
                return Self {
                    name: patname.to_owned(),
                    width: 0,
                    height: 0,
                    pattern: Vec::new(),
                };
            }
        };
        if width == 0 {
            return Self {
                name: String::new(),
                width: 0,
                height: 0,
                pattern: Vec::new(),
            };
        }
        let mut pattern = Vec::with_capacity(patname.len());
        for byte in patname.bytes() {
            let code = match byte {
                b'R' => 0_u8,
                b'G' | b'M' => 1_u8,
                b'B' => 2_u8,
                b'E' | b'Y' => 3_u8,
                _ => {
                    return Self {
                        name: patname.to_owned(),
                        width: 0,
                        height: 0,
                        pattern: Vec::new(),
                    };
                }
            };
            pattern.push(code);
        }
        Self {
            name: patname.to_owned(),
            width,
            height,
            pattern,
        }
    }

    /// Returns the CFA color channel index (`0 = R, 1 = G, 2 = B, 3 = E`) at sensor coordinate
    /// `(row, col)`, returning `0` for empty/invalid descriptors.
    #[inline]
    #[must_use]
    pub fn color_at(&self, row: usize, col: usize) -> usize {
        if self.width == 0 || self.height == 0 {
            return 0;
        }
        let idx = (row % self.height) * self.width + (col % self.width);
        usize::from(self.pattern.get(idx).copied().unwrap_or(0))
    }

    /// Returns a shifted copy of this CFA pattern after cropping `(x, y)` pixels from the top-left.
    #[must_use]
    pub fn shift(&self, x: usize, y: usize) -> Self {
        if self.width == 0 || self.height == 0 {
            return self.clone();
        }
        let mut pattern = Vec::with_capacity(self.width * self.height);
        let mut name = String::with_capacity(self.width * self.height);
        for row in 0..self.height {
            for col in 0..self.width {
                let color = self.color_at(row.saturating_add(y), col.saturating_add(x));
                let (code, ch) = match color {
                    0 => (0_u8, 'R'),
                    1 => (1_u8, 'G'),
                    2 => (2_u8, 'B'),
                    _ => (3_u8, 'E'),
                };
                pattern.push(code);
                name.push(ch);
            }
        }
        Self {
            name,
            width: self.width,
            height: self.height,
            pattern,
        }
    }

    /// Returns `true` when this CFA descriptor has non-zero repeating cell dimensions.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        self.width != 0 && self.height != 0
    }
}

impl fmt::Display for RawCfa {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

impl fmt::Debug for RawCfa {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RawCfa {{ {} }}", self.name)
    }
}

/// EXIF/TIFF orientation values (`0x0112`) for decoded RAW sensor frames.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum RawOrientation {
    /// Top-left (`1`), no transform needed.
    Normal,
    /// Top-right (`2`), mirrored horizontally.
    HorizontalFlip,
    /// Bottom-right (`3`), rotated 180 degrees.
    Rotate180,
    /// Bottom-left (`4`), mirrored vertically.
    VerticalFlip,
    /// Left-top (`5`), transposed across the main diagonal.
    Transpose,
    /// Right-top (`6`), rotated 90 degrees clockwise.
    Rotate90,
    /// Right-bottom (`7`), transposed across the anti-diagonal.
    Transverse,
    /// Left-bottom (`8`), rotated 270 degrees clockwise.
    Rotate270,
    /// Unspecified or invalid orientation tag.
    Unknown,
}

impl RawOrientation {
    /// Converts a TIFF `Orientation` (`0x0112`) tag code into [`RawOrientation`].
    #[must_use]
    pub const fn from_u16(orientation: u16) -> Self {
        match orientation {
            1 => Self::Normal,
            2 => Self::HorizontalFlip,
            3 => Self::Rotate180,
            4 => Self::VerticalFlip,
            5 => Self::Transpose,
            6 => Self::Rotate90,
            7 => Self::Transverse,
            8 => Self::Rotate270,
            _ => Self::Unknown,
        }
    }

    /// Converts this orientation back to its TIFF `Orientation` (`0x0112`) code (`0` for `Unknown`).
    #[must_use]
    pub const fn to_u16(self) -> u16 {
        match self {
            Self::Unknown => 0,
            Self::Normal => 1,
            Self::HorizontalFlip => 2,
            Self::Rotate180 => 3,
            Self::VerticalFlip => 4,
            Self::Transpose => 5,
            Self::Rotate90 => 6,
            Self::Transverse => 7,
            Self::Rotate270 => 8,
        }
    }

    /// Returns `(transpose, flip_horizontal, flip_vertical)` where flips precede transpose.
    #[must_use]
    pub const fn to_flips(self) -> (bool, bool, bool) {
        match self {
            Self::Normal | Self::Unknown => (false, false, false),
            Self::VerticalFlip => (false, false, true),
            Self::HorizontalFlip => (false, true, false),
            Self::Rotate180 => (false, true, true),
            Self::Transpose => (true, false, false),
            Self::Rotate90 => (true, false, true),
            Self::Rotate270 => (true, true, false),
            Self::Transverse => (true, true, true),
        }
    }

    /// Inverse of [`Self::to_flips`].
    #[must_use]
    pub const fn from_flips(flips: (bool, bool, bool)) -> Self {
        match flips {
            (false, false, false) => Self::Normal,
            (false, false, true) => Self::VerticalFlip,
            (false, true, false) => Self::HorizontalFlip,
            (false, true, true) => Self::Rotate180,
            (true, false, false) => Self::Transpose,
            (true, false, true) => Self::Rotate90,
            (true, true, false) => Self::Rotate270,
            (true, true, true) => Self::Transverse,
        }
    }
}

impl From<DngOrientation> for RawOrientation {
    fn from(orient: DngOrientation) -> Self {
        match orient {
            DngOrientation::TopLeft => Self::Normal,
            DngOrientation::TopRight => Self::HorizontalFlip,
            DngOrientation::BottomRight => Self::Rotate180,
            DngOrientation::BottomLeft => Self::VerticalFlip,
            DngOrientation::LeftTop => Self::Transpose,
            DngOrientation::RightTop => Self::Rotate90,
            DngOrientation::RightBottom => Self::Transverse,
            DngOrientation::LeftBottom => Self::Rotate270,
        }
    }
}

/// Decoded raw pixel sample buffer (`u16` integer mosaic/RGB or IEEE `f32` float samples).
#[derive(Debug, Clone)]
pub enum RawImageData {
    /// Standard 16-bit unsigned integer sensor samples (`width * height * cpp`).
    Integer(Vec<u16>),
    /// Floating-point sensor samples (e.g. DNG `SampleFormat = 3`).
    Float(Vec<f32>),
}

/// Decoded camera RAW image carrier with sensor geometry, calibration levels, and pixel data.
#[derive(Debug, Clone)]
pub struct RawImage {
    /// Raw camera make string as recorded in the file.
    pub make: String,
    /// Raw camera model string as recorded in the file.
    pub model: String,
    /// Normalized short camera make string.
    pub clean_make: String,
    /// Normalized short camera model string.
    pub clean_model: String,
    /// Stored image width in pixels (including optional masked border margins).
    pub width: usize,
    /// Stored image height in pixels (including optional masked border margins).
    pub height: usize,
    /// Components per pixel (`1` for CFA/monochrome mosaics, `3` for linear RGB).
    pub cpp: usize,
    /// As-shot white-balance multipliers in `[R, G, B, E]` order (`NaN` when unavailable).
    pub wb_coeffs: [f32; 4],
    /// Per-channel white saturation levels in `[R, G, B, E]` order.
    pub whitelevels: [u16; 4],
    /// Per-channel black pedestal levels in `[R, G, B, E]` order.
    pub blacklevels: [u16; 4],
    /// `XYZ -> Camera` calibration matrix (`4×3`, row `3` optionally carries precomputed markers).
    pub xyz_to_cam: [[f32; 3]; 4],
    /// Repeating sensor color filter array layout.
    pub cfa: RawCfa,
    /// Active-area border crop margins in `[top, right, bottom, left]` order.
    pub crops: [usize; 4],
    /// Optically masked black-border rectangles as `(top, right, bottom, left)` tuples.
    pub blackareas: Vec<(u64, u64, u64, u64)>,
    /// Embedded sensor orientation tag.
    pub orientation: RawOrientation,
    /// Decoded pixel buffer (`width * height * cpp` elements).
    pub data: RawImageData,
}

impl RawImage {
    /// Returns the CFA layout shifted by the active-area `(left, top)` crop origin.
    #[must_use]
    pub fn cropped_cfa(&self) -> RawCfa {
        self.cfa.shift(self.crops[3], self.crops[0])
    }

    /// Returns `true` when this image is single-channel monochrome without a CFA.
    #[must_use]
    pub const fn is_monochrome(&self) -> bool {
        self.cpp == 1 && !self.cfa.is_valid()
    }
}

#[cfg(feature = "rawloader")]
impl From<rawloader::CFA> for RawCfa {
    fn from(cfa: rawloader::CFA) -> Self {
        Self::new(&cfa.name)
    }
}

#[cfg(feature = "rawloader")]
impl From<rawloader::Orientation> for RawOrientation {
    fn from(orient: rawloader::Orientation) -> Self {
        match orient {
            rawloader::Orientation::Normal => Self::Normal,
            rawloader::Orientation::HorizontalFlip => Self::HorizontalFlip,
            rawloader::Orientation::Rotate180 => Self::Rotate180,
            rawloader::Orientation::VerticalFlip => Self::VerticalFlip,
            rawloader::Orientation::Transpose => Self::Transpose,
            rawloader::Orientation::Rotate90 => Self::Rotate90,
            rawloader::Orientation::Transverse => Self::Transverse,
            rawloader::Orientation::Rotate270 => Self::Rotate270,
            rawloader::Orientation::Unknown => Self::Unknown,
        }
    }
}

#[cfg(feature = "rawloader")]
impl From<rawloader::RawImageData> for RawImageData {
    fn from(data: rawloader::RawImageData) -> Self {
        match data {
            rawloader::RawImageData::Integer(v) => Self::Integer(v),
            rawloader::RawImageData::Float(v) => Self::Float(v),
        }
    }
}

#[cfg(feature = "rawloader")]
impl From<rawloader::RawImage> for RawImage {
    fn from(img: rawloader::RawImage) -> Self {
        Self {
            make: img.make,
            model: img.model,
            clean_make: img.clean_make,
            clean_model: img.clean_model,
            width: img.width,
            height: img.height,
            cpp: img.cpp,
            wb_coeffs: img.wb_coeffs,
            whitelevels: img.whitelevels,
            blacklevels: img.blacklevels,
            xyz_to_cam: img.xyz_to_cam,
            cfa: RawCfa::from(img.cfa),
            crops: img.crops,
            blackareas: img.blackareas,
            orientation: RawOrientation::from(img.orientation),
            data: RawImageData::from(img.data),
        }
    }
}
