//! Pixel geometry and the eight TIFF/EXIF orientations (`0x0112`) as a closed transform group.
//!
//! A [`TiffOrientation`] describes how the *stored* pixels must be transformed to appear upright.
//! Internally every orientation is "rotate clockwise by `k` quarter turns, then optionally mirror
//! left↔right", which makes composition, inversion, and rectangle mapping exact integer math.

use serde::{Deserialize, Serialize};

use super::error::{CaptureError, CaptureErrorKind};

/// Number of quarter turns in a full rotation.
const QUARTER_TURNS_PER_REVOLUTION: u8 = 4;

/// Width and height of an image in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PixelSize {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

impl PixelSize {
    /// Total pixel count.
    #[must_use]
    pub const fn pixel_count(self) -> u64 {
        self.width as u64 * self.height as u64
    }

    /// Returns `true` when either dimension is zero.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }
}

/// Axis-aligned pixel rectangle (`x`, `y` is the top-left corner).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PixelRect {
    /// Left edge in pixels.
    pub x: u32,
    /// Top edge in pixels.
    pub y: u32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

impl PixelRect {
    /// The rectangle covering a whole image of `size`.
    #[must_use]
    pub const fn full(size: PixelSize) -> Self {
        Self {
            x: 0,
            y: 0,
            width: size.width,
            height: size.height,
        }
    }

    /// Size of the rectangle.
    #[must_use]
    pub const fn size(self) -> PixelSize {
        PixelSize {
            width: self.width,
            height: self.height,
        }
    }

    /// Returns `true` when the rectangle is non-empty and lies inside an image of `bounds`.
    #[must_use]
    pub fn fits_within(self, bounds: PixelSize) -> bool {
        let right = u64::from(self.x) + u64::from(self.width);
        let bottom = u64::from(self.y) + u64::from(self.height);
        !self.size().is_empty()
            && right <= u64::from(bounds.width)
            && bottom <= u64::from(bounds.height)
    }
}

impl From<PixelSize> for dng_io::DngSize {
    fn from(s: PixelSize) -> Self {
        Self {
            width: s.width,
            height: s.height,
        }
    }
}

impl From<dng_io::DngSize> for PixelSize {
    fn from(s: dng_io::DngSize) -> Self {
        Self {
            width: s.width,
            height: s.height,
        }
    }
}

impl From<PixelRect> for dng_io::DngRect {
    fn from(r: PixelRect) -> Self {
        Self {
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
        }
    }
}

impl From<dng_io::DngRect> for PixelRect {
    fn from(r: dng_io::DngRect) -> Self {
        Self {
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
        }
    }
}

impl From<TiffOrientation> for dng_io::DngOrientation {
    fn from(o: TiffOrientation) -> Self {
        Self::from_tag_value(o.tag_value()).unwrap_or(Self::TopLeft)
    }
}

impl From<dng_io::DngOrientation> for TiffOrientation {
    fn from(o: dng_io::DngOrientation) -> Self {
        Self::from_tag_value(o.tag_value()).unwrap_or(Self::TopLeft)
    }
}

/// Whether an orientation mirrors the image after rotating it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mirror {
    None,
    Horizontal,
}

/// Rotation (clockwise quarter turns) followed by an optional horizontal mirror.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Dihedral {
    quarter_turns_cw: u8,
    mirror: Mirror,
}

/// TIFF/EXIF `Orientation` (`0x0112`) values 1–8: the transform from stored pixels to upright.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TiffOrientation {
    /// 1: stored pixels are upright.
    TopLeft,
    /// 2: mirror left↔right.
    TopRight,
    /// 3: rotate 180°.
    BottomRight,
    /// 4: mirror top↔bottom.
    BottomLeft,
    /// 5: transpose (rotate 90° clockwise, then mirror left↔right).
    LeftTop,
    /// 6: rotate 90° clockwise.
    RightTop,
    /// 7: transverse (rotate 270° clockwise, then mirror left↔right).
    RightBottom,
    /// 8: rotate 270° clockwise (90° counter-clockwise).
    LeftBottom,
}

impl TiffOrientation {
    /// All eight orientations in tag-value order.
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

    /// TIFF/EXIF tag value (1–8).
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

    /// Parses a TIFF/EXIF tag value (1–8).
    ///
    /// # Errors
    ///
    /// Returns [`CaptureErrorKind::InvalidInput`] for values outside 1–8.
    pub fn from_tag_value(value: u16) -> Result<Self, CaptureError> {
        Self::ALL
            .into_iter()
            .find(|orientation| orientation.tag_value() == value)
            .ok_or_else(|| {
                CaptureError::new(
                    CaptureErrorKind::InvalidInput,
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

    /// Clockwise quarter turns applied before the optional mirror.
    #[must_use]
    pub const fn quarter_turns_cw(self) -> u8 {
        self.dihedral().quarter_turns_cw
    }

    /// Returns `true` when the orientation mirrors left↔right after rotating.
    #[must_use]
    pub const fn is_mirrored(self) -> bool {
        matches!(self.dihedral().mirror, Mirror::Horizontal)
    }

    /// Returns `true` when width and height swap (odd number of quarter turns).
    #[must_use]
    pub const fn swaps_axes(self) -> bool {
        self.quarter_turns_cw() % 2 == 1
    }

    /// The transform equal to applying `self` first and then `then`.
    #[must_use]
    pub const fn then(self, then: Self) -> Self {
        let first = self.dihedral();
        let second = then.dihedral();
        // Mirror ∘ Rot(k) = Rot(-k) ∘ Mirror, so a mirrored first step reverses the second rotation.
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

    /// The transform that undoes `self`.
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

    /// Size of the upright image for stored pixels of `stored` size.
    #[must_use]
    pub const fn display_size(self, stored: PixelSize) -> PixelSize {
        if self.swaps_axes() {
            PixelSize {
                width: stored.height,
                height: stored.width,
            }
        } else {
            stored
        }
    }

    /// Maps a rectangle in stored-pixel coordinates to upright (display) coordinates.
    ///
    /// # Errors
    ///
    /// Returns [`CaptureErrorKind::InvalidInput`] if `rect` does not fit inside `stored`.
    pub fn stored_to_display_rect(
        self,
        rect: PixelRect,
        stored: PixelSize,
    ) -> Result<PixelRect, CaptureError> {
        if !rect.fits_within(stored) {
            return Err(CaptureError::new(
                CaptureErrorKind::InvalidInput,
                format!("rect {rect:?} does not fit inside {stored:?}"),
            ));
        }
        let d = self.dihedral();
        let mut mapped = rect;
        let mut bounds = stored;
        for _ in 0..d.quarter_turns_cw {
            // Rotating 90° clockwise maps (x, y) in W×H to (H - y, x) in H×W.
            mapped = PixelRect {
                x: bounds.height - (mapped.y + mapped.height),
                y: mapped.x,
                width: mapped.height,
                height: mapped.width,
            };
            bounds = PixelSize {
                width: bounds.height,
                height: bounds.width,
            };
        }
        if matches!(d.mirror, Mirror::Horizontal) {
            mapped.x = bounds.width - (mapped.x + mapped.width);
        }
        Ok(mapped)
    }

    /// Maps a rectangle in upright (display) coordinates back to stored-pixel coordinates.
    ///
    /// # Errors
    ///
    /// Returns [`CaptureErrorKind::InvalidInput`] if `rect` does not fit inside the display size.
    pub fn display_to_stored_rect(
        self,
        rect: PixelRect,
        stored: PixelSize,
    ) -> Result<PixelRect, CaptureError> {
        self.inverse()
            .stored_to_display_rect(rect, self.display_size(stored))
    }

    /// Stored-pixel coordinates `(x, y)` of the display pixel `(x, y)`.
    ///
    /// The caller guarantees `display_x < display width` and `display_y < display height`.
    #[must_use]
    pub const fn stored_pixel(
        self,
        display_x: u32,
        display_y: u32,
        stored: PixelSize,
    ) -> (u32, u32) {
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

/// Crops `region` out of an interleaved pixel buffer of `stored` size (with `channels` samples
/// per pixel) and applies `orientation` to it in a single pass, returning the upright buffer and
/// its size.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if `samples.len()` is not
/// `stored.width * stored.height * channels`, `channels` is zero, or `region` does not fit.
pub fn orient_region<T: Copy + Default + Send + Sync>(
    samples: &[T],
    channels: usize,
    stored: PixelSize,
    region: PixelRect,
    orientation: TiffOrientation,
) -> Result<(Vec<T>, PixelSize), CaptureError> {
    #[cfg(not(target_arch = "wasm32"))]
    use rayon::prelude::*;

    let buffer_len = |size: PixelSize| {
        usize::try_from(size.pixel_count())
            .map_err(|_| size)
            .and_then(|pixels| pixels.checked_mul(channels).ok_or(size))
            .and_then(|len| if len > 0 { Ok(len) } else { Err(size) })
            .map_err(|bad| {
                CaptureError::new(
                    CaptureErrorKind::InvalidInput,
                    format!("{bad:?} with {channels} channels has no valid buffer length"),
                )
            })
    };
    let expected = buffer_len(stored)?;
    if samples.len() != expected || !region.fits_within(stored) {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!(
                "buffer of {} samples (expected {expected} for {stored:?} x {channels}) cannot \
                 provide region {region:?}",
                samples.len()
            ),
        ));
    }
    let region_size = region.size();
    let display = orientation.display_size(region_size);
    let out_len = buffer_len(display)?;
    let stored_row = stored.width as usize * channels;
    let mut out = vec![T::default(); out_len];
    let fill_row = |(row, display_y): (&mut [T], u32)| {
        for (pixel, display_x) in row.chunks_exact_mut(channels).zip(0u32..) {
            let (x, y) = orientation.stored_pixel(display_x, display_y, region_size);
            let start = (region.y + y) as usize * stored_row + (region.x + x) as usize * channels;
            pixel.copy_from_slice(&samples[start..start + channels]);
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    out.par_chunks_exact_mut(display.width as usize * channels)
        .zip(0u32..display.height)
        .for_each(fill_row);
    #[cfg(target_arch = "wasm32")]
    out.chunks_exact_mut(display.width as usize * channels)
        .zip(0u32..display.height)
        .for_each(fill_row);
    Ok((out, display))
}

#[cfg(test)]
mod tests;
