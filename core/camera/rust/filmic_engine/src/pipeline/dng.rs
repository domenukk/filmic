//! DNG writer for Bayer negatives built on the `tiff` crate encoder.
//!
//! Writes the CFA layout, the capture `Orientation`, and optional `DefaultCropOrigin` /
//! `DefaultCropSize` so DNG readers show the same framing as the delivered JPEG while every
//! sensor pixel is kept.

use std::io::{Seek, Write};

use tiff::{
    encoder::{DirectoryEncoder, TiffEncoder, TiffKind, colortype},
    tags::Tag,
};

use super::cfa::BayerCfa;
use crate::capture::{
    error::{CaptureError, CaptureErrorKind},
    transform::{PixelRect, PixelSize, TiffOrientation},
};

/// `DNGVersion` tag.
const DNG_VERSION_TAG: u16 = 0xC612;
/// `CFARepeatPatternDim` tag.
const CFA_REPEAT_PATTERN_DIM_TAG: u16 = 0x828D;
/// `CFAPattern` tag.
const CFA_PATTERN_TAG: u16 = 0x828E;
/// `WhiteLevel` tag.
const WHITE_LEVEL_TAG: u16 = 0xC61D;
/// `DefaultCropOrigin` tag.
pub const DEFAULT_CROP_ORIGIN_TAG: u16 = 0xC61F;
/// `DefaultCropSize` tag.
pub const DEFAULT_CROP_SIZE_TAG: u16 = 0xC620;
/// `PhotometricInterpretation` value for colour filter array data.
const CFA_PHOTOMETRIC_INTERPRETATION: u16 = 32803;
/// DNG 1.4.
const DNG_VERSION_VALUE: &[u8] = &[1, 4, 0, 0];
/// A Bayer pattern repeats every 2 rows and 2 columns.
const CFA_REPEAT_PATTERN_DIM: &[u16] = &[2, 2];
/// White level of 16-bit samples.
const WHITE_LEVEL_16BIT: u32 = 65535;
/// White level of 8-bit samples.
const WHITE_LEVEL_8BIT: u32 = 255;
/// Camera make written into Filmic DNGs.
pub const DNG_CAMERA_MAKE: &str = "Filmic";
/// Camera model written into Filmic DNGs.
const DNG_CAMERA_MODEL: &str = "Filmic Digital Negative";
/// Bytes per 16-bit sample.
const BYTES_PER_U16: usize = 2;

/// Metadata written alongside the mosaic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DngExportOptions {
    /// Layout of the stored mosaic.
    pub cfa: BayerCfa,
    /// Transform from stored pixels to upright (`Orientation`, `0x0112`).
    pub orientation: TiffOrientation,
    /// Framing crop in stored pixel coordinates, or `None` to show the whole sensor.
    pub default_crop: Option<PixelRect>,
}

impl Default for DngExportOptions {
    fn default() -> Self {
        Self {
            cfa: BayerCfa::Rggb,
            orientation: TiffOrientation::TopLeft,
            default_crop: None,
        }
    }
}

fn encode_error(err: &dyn std::fmt::Display) -> CaptureError {
    CaptureError::new(
        CaptureErrorKind::Encode,
        format!("DNG encoding failed: {err}"),
    )
}

fn write_dng_tags<W: Write + Seek, K: TiffKind>(
    dir: &mut DirectoryEncoder<'_, W, K>,
    white_level: u32,
    options: &DngExportOptions,
) -> tiff::TiffResult<()> {
    dir.write_tag(Tag::Make, DNG_CAMERA_MAKE)?;
    dir.write_tag(Tag::Model, DNG_CAMERA_MODEL)?;
    dir.write_tag(Tag::Unknown(DNG_VERSION_TAG), DNG_VERSION_VALUE)?;
    dir.write_tag(
        Tag::Unknown(CFA_REPEAT_PATTERN_DIM_TAG),
        CFA_REPEAT_PATTERN_DIM,
    )?;
    dir.write_tag(
        Tag::Unknown(CFA_PATTERN_TAG),
        &options.cfa.dng_pattern()[..],
    )?;
    dir.write_tag(Tag::Unknown(WHITE_LEVEL_TAG), white_level)?;
    dir.write_tag(Tag::Orientation, options.orientation.tag_value())?;
    if let Some(crop) = options.default_crop {
        dir.write_tag(Tag::Unknown(DEFAULT_CROP_ORIGIN_TAG), &[crop.x, crop.y][..])?;
        dir.write_tag(
            Tag::Unknown(DEFAULT_CROP_SIZE_TAG),
            &[crop.width, crop.height][..],
        )?;
    }
    dir.write_tag(
        Tag::PhotometricInterpretation,
        CFA_PHOTOMETRIC_INTERPRETATION,
    )
}

/// Sample depth of a raw mosaic buffer, detected from its length.
enum SampleDepth {
    /// One byte per sample.
    Bits8,
    /// Two little-endian bytes per sample.
    Bits16,
}

fn sample_depth(raw_data: &[u8], size: PixelSize) -> Result<SampleDepth, CaptureError> {
    let pixels = usize::try_from(size.pixel_count()).map_err(|_| {
        CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("DNG size {size:?} overflows"),
        )
    })?;
    let bytes_16 = pixels.checked_mul(BYTES_PER_U16).ok_or_else(|| {
        CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("DNG size {size:?} overflows"),
        )
    })?;
    match raw_data.len() {
        len if len == bytes_16 && !size.is_empty() => Ok(SampleDepth::Bits16),
        len if len == pixels && !size.is_empty() => Ok(SampleDepth::Bits8),
        len => Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!(
                "raw data length {len} matches neither 8-bit ({pixels}) nor 16-bit ({bytes_16}) \
                 samples for {size:?}"
            ),
        )),
    }
}

/// Writes an 8-bit or 16-bit little-endian Bayer mosaic of `size` as a DNG.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] when the data length matches neither depth or
/// the default crop does not fit, and [`CaptureErrorKind::Encode`] when TIFF encoding fails.
pub fn export_dng_with_options<W: Write + Seek>(
    writer: W,
    raw_data: &[u8],
    size: PixelSize,
    options: &DngExportOptions,
) -> Result<(), CaptureError> {
    if let Some(crop) = options.default_crop
        && !crop.fits_within(size)
    {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("DNG default crop {crop:?} does not fit inside {size:?}"),
        ));
    }
    let depth = sample_depth(raw_data, size)?;
    let mut encoder = TiffEncoder::new(writer).map_err(|err| encode_error(&err))?;
    let written = match depth {
        SampleDepth::Bits16 => {
            let samples: Vec<u16> = raw_data
                .as_chunks::<BYTES_PER_U16>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect();
            encoder
                .new_image::<colortype::Gray16>(size.width, size.height)
                .and_then(|mut image| {
                    write_dng_tags(image.encoder(), WHITE_LEVEL_16BIT, options)?;
                    image.write_data(&samples)
                })
        }
        SampleDepth::Bits8 => encoder
            .new_image::<colortype::Gray8>(size.width, size.height)
            .and_then(|mut image| {
                write_dng_tags(image.encoder(), WHITE_LEVEL_8BIT, options)?;
                image.write_data(raw_data)
            }),
    };
    written.map_err(|err| encode_error(&err))
}

/// Writes an upright, uncropped RGGB mosaic as a DNG (see [`export_dng_with_options`]).
///
/// # Errors
///
/// Returns an error if the data length does not match `width × height` samples or encoding
/// fails.
pub fn export_dng<W: Write + Seek>(
    writer: W,
    raw_data: &[u8],
    width: u32,
    height: u32,
) -> Result<(), Box<dyn std::error::Error>> {
    export_dng_with_options(
        writer,
        raw_data,
        PixelSize { width, height },
        &DngExportOptions::default(),
    )?;
    Ok(())
}

#[cfg(test)]
#[path = "dng_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "dng_test_support.rs"]
pub(crate) mod test_support;
