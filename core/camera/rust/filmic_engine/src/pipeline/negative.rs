//! Shared RAW negative decode layer: rawloader decode → normalized Bayer mosaic → burst merge
//! → RGGB alignment. Every DNG/RAW development path goes through here.

use rawloader::{RawImage, RawImageData};

use super::{cfa::BayerCfa, raw::normalize_raw_image};
use crate::capture::{
    error::{CaptureError, CaptureErrorKind},
    transform::{PixelRect, PixelSize, TiffOrientation, orient_region},
};

/// Components per pixel of a Bayer mosaic.
const BAYER_COMPONENTS_PER_PIXEL: usize = 1;

/// Single-channel Bayer mosaic scaled from the sensor black/white levels to 0–65535.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawMosaic {
    /// Stored sensor size.
    pub size: PixelSize,
    /// Bayer layout of the stored samples.
    pub cfa: BayerCfa,
    /// Row-major samples.
    pub samples: Vec<u16>,
}

/// Mosaic transformed so its layout is RGGB, ready for the development kernels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlignedMosaic {
    /// Size of the stored negative before alignment.
    pub stored_size: PixelSize,
    /// Size after alignment (width/height swap for transposing alignments).
    pub aligned_size: PixelSize,
    /// Transform from stored pixels to aligned pixels; undo it with `alignment.inverse()`.
    pub alignment: TiffOrientation,
    /// Row-major 16-bit little-endian samples in RGGB layout.
    pub samples_le: Vec<u8>,
}

/// Decodes a DNG or camera RAW file with rawloader, catching any panics to prevent engine crashes.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Decode`] if rawloader rejects the bytes or panics.
pub fn decode_raw_image(bytes: &[u8]) -> Result<RawImage, CaptureError> {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut cursor = std::io::Cursor::new(bytes);
        rawloader::decode(&mut cursor)
    }));
    match result {
        Ok(Ok(image)) => Ok(image),
        Ok(Err(err)) => Err(CaptureError::new(
            CaptureErrorKind::Decode,
            format!("rawloader decode failed: {err}"),
        )),
        Err(payload) => {
            let msg = if let Some(s) = payload.downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = payload.downcast_ref::<String>() {
                s.clone()
            } else {
                "unknown panic".to_string()
            };
            Err(CaptureError::new(
                CaptureErrorKind::Decode,
                format!("rawloader decode panicked ({msg})"),
            ))
        }
    }
}

fn size_of_image(image: &RawImage) -> Result<PixelSize, CaptureError> {
    let to_u32 = |value: usize| {
        u32::try_from(value).map_err(|_| {
            CaptureError::new(
                CaptureErrorKind::Decode,
                format!("RAW dimension {value} overflows"),
            )
        })
    };
    Ok(PixelSize {
        width: to_u32(image.width)?,
        height: to_u32(image.height)?,
    })
}

/// Converts a decoded RAW image into a normalized [`RawMosaic`].
///
/// # Errors
///
/// Returns [`CaptureErrorKind::UnsupportedFormat`] for floating-point or multi-component data,
/// [`CaptureErrorKind::UnsupportedCfa`] for non-Bayer layouts, and
/// [`CaptureErrorKind::Decode`] for inconsistent sample counts.
pub fn normalized_mosaic(image: RawImage) -> Result<RawMosaic, CaptureError> {
    let size = size_of_image(&image)?;
    if image.cpp != BAYER_COMPONENTS_PER_PIXEL {
        return Err(CaptureError::new(
            CaptureErrorKind::UnsupportedFormat,
            format!(
                "RAW has {} components per pixel; only Bayer mosaics are supported",
                image.cpp
            ),
        ));
    }
    let cfa = BayerCfa::from_rawloader(&image.cfa)?;
    let RawImageData::Integer(mut samples) = image.data else {
        return Err(CaptureError::new(
            CaptureErrorKind::UnsupportedFormat,
            "floating-point RAW data is not supported",
        ));
    };
    let expected = usize::try_from(size.pixel_count()).map_err(|_| {
        CaptureError::new(
            CaptureErrorKind::Decode,
            format!("RAW {size:?} does not fit in memory"),
        )
    })?;
    if samples.len() != expected {
        return Err(CaptureError::new(
            CaptureErrorKind::Decode,
            format!("RAW has {} samples for {size:?}", samples.len()),
        ));
    }
    normalize_raw_image(
        image.width,
        image.height,
        &image.cfa,
        &image.blacklevels,
        &image.whitelevels,
        &mut samples,
    );
    Ok(RawMosaic { size, cfa, samples })
}

/// Averages burst frames sample by sample.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] for an empty burst,
/// [`CaptureErrorKind::DimensionMismatch`] or [`CaptureErrorKind::CfaMismatch`] when a frame
/// differs from the first one.
pub fn merge_mosaics(frames: Vec<RawMosaic>) -> Result<RawMosaic, CaptureError> {
    let mut frames = frames.into_iter();
    let Some(first) = frames.next() else {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            "burst has no frames",
        ));
    };
    let mut sums: Vec<u32> = first.samples.iter().map(|&s| u32::from(s)).collect();
    let mut count: u32 = 1;
    for (index, frame) in (1usize..).zip(frames) {
        if frame.size != first.size {
            return Err(CaptureError::new(
                CaptureErrorKind::DimensionMismatch,
                format!(
                    "frame {index} is {:?}, frame 0 is {:?}",
                    frame.size, first.size
                ),
            ));
        }
        if frame.cfa != first.cfa {
            return Err(CaptureError::new(
                CaptureErrorKind::CfaMismatch,
                format!(
                    "frame {index} is {:?}, frame 0 is {:?}",
                    frame.cfa, first.cfa
                ),
            ));
        }
        for (sum, &sample) in sums.iter_mut().zip(&frame.samples) {
            *sum += u32::from(sample);
        }
        count += 1;
    }
    let samples = sums
        .into_iter()
        .map(|sum| {
            u16::try_from(sum / count).map_err(|_| {
                CaptureError::new(
                    CaptureErrorKind::Develop,
                    format!("burst average {} exceeds 16 bits", sum / count),
                )
            })
        })
        .collect::<Result<Vec<u16>, CaptureError>>()?;
    Ok(RawMosaic {
        size: first.size,
        cfa: first.cfa,
        samples,
    })
}

impl RawMosaic {
    /// Row-major 16-bit little-endian bytes of the stored samples.
    #[must_use]
    pub fn to_le_bytes(&self) -> Vec<u8> {
        self.samples.iter().flat_map(|s| s.to_le_bytes()).collect()
    }

    /// Transforms the mosaic so its layout is RGGB (pixel-exact, never cropped).
    ///
    /// # Errors
    ///
    /// Returns [`CaptureErrorKind::UnsupportedCfa`] when no pixel-exact transform exists.
    pub fn align_to_rggb(&self) -> Result<AlignedMosaic, CaptureError> {
        let alignment = self.cfa.rggb_alignment(self.size)?;
        let (aligned, aligned_size) = orient_region(
            &self.samples,
            BAYER_COMPONENTS_PER_PIXEL,
            self.size,
            PixelRect::full(self.size),
            alignment,
        )?;
        Ok(AlignedMosaic {
            stored_size: self.size,
            aligned_size,
            alignment,
            samples_le: aligned.iter().flat_map(|s| s.to_le_bytes()).collect(),
        })
    }
}

#[cfg(test)]
#[path = "negative_tests.rs"]
mod tests;
