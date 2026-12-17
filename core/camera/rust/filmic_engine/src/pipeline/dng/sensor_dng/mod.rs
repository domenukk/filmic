//! Unified strongly-typed DNG 1.4 encoder for sensor RAW streams (`RAW10`, `RAW12`, `RAW16`) and
//! Bayer mosaics, delegated to [`dng_io`].

use std::io::Write;

pub use dng_io::{
    ANALOG_BALANCE_TAG, ANDROID_IMAGE_FORMAT_RAW_SENSOR, ANDROID_IMAGE_FORMAT_RAW10,
    ANDROID_IMAGE_FORMAT_RAW12, BASELINE_EXPOSURE_EPSILON_EV, CAMERA_CALIBRATION_1_TAG,
    CAMERA_CALIBRATION_2_TAG, CaptureAcquisition, DEFAULT_CROP_ORIGIN_TAG, DEFAULT_CROP_SIZE_TAG,
    DngCompressionMode, LensShadingGrid, NEUTRAL_POST_RAW_SENSITIVITY_BOOST,
    PostRawExposureMetadata, RAW10_MAX_SAMPLE, RAW12_MAX_SAMPLE, RAW16_MAX_SAMPLE,
    SensorBlackLevels, SensorDngOpticalCalibration, SensorRawFormat, Srational,
    TAG_BASELINE_EXPOSURE, TAG_NOISE_PROFILE, TAG_OPCODE_LIST_1, TAG_OPCODE_LIST_3,
    TAG_RECOMMENDED_EXPOSURE_INDEX, TAG_SENSITIVITY_TYPE, Urational,
    remap_rggb_black_levels_to_cfa, resolve_native_white_and_black_scale,
};

use super::{DEFAULT_BLACK_LEVEL, DNG_CAMERA_MAKE, DNG_CAMERA_MODEL};
use crate::{
    capture::{
        error::CaptureError,
        exif_xmp::{CaptureTimestamp, PhotoExifMetadata},
        transform::{PixelRect, PixelSize, TiffOrientation},
    },
    pipeline::cfa::BayerCfa,
};

/// Raw sensor plane buffer descriptor using [`PixelSize`].
#[derive(Debug, Clone, Copy)]
pub struct SensorPlaneInput<'a> {
    /// Raw strided plane bytes.
    pub plane_bytes: &'a [u8],
    /// Sensor pixel dimensions.
    pub size: PixelSize,
    /// Byte stride between consecutive rows (`>= format.packed_row_bytes(size.width)`).
    pub row_stride: usize,
    /// Pixel bit-packing format (`RAW10`, `RAW12`, or `RAW16`).
    pub format: SensorRawFormat,
}

impl<'a> SensorPlaneInput<'a> {
    fn into_dng_io(self) -> dng_io::SensorPlaneInput<'a> {
        dng_io::SensorPlaneInput {
            plane_bytes: self.plane_bytes,
            size: self.size.into(),
            row_stride: self.row_stride,
            format: self.format,
        }
    }
}

/// Converts parsed [`PhotoExifMetadata`] back into [`CaptureAcquisition`] for merged burst/HDR DNGs.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "positive aperture rationals fit cleanly in f32"
)]
pub fn acquisition_from_photo_exif(exif: &PhotoExifMetadata) -> CaptureAcquisition {
    const NANOS_PER_SEC_U128: u128 = 1_000_000_000;
    let exposure_time_ns = if exif.exposure_time_num > 0 && exif.exposure_time_den > 0 {
        let ns = (u128::from(exif.exposure_time_num) * NANOS_PER_SEC_U128)
            / u128::from(exif.exposure_time_den);
        u64::try_from(ns).ok().filter(|&v| v > 0)
    } else {
        None
    };
    let rat_to_f32 = |(n, d): (u32, u32)| -> Option<f32> {
        (n > 0 && d > 0).then(|| (f64::from(n) / f64::from(d)) as f32)
    };
    let f_number = exif.f_number.and_then(rat_to_f32);
    let max_aperture_f_number = exif.max_aperture_f_number.and_then(rat_to_f32).or(f_number);
    CaptureAcquisition {
        utc_offset_minutes: None,
        exposure_time_ns,
        iso: (exif.iso_speed > 0).then_some(exif.iso_speed),
        f_number,
        max_aperture_f_number,
        focal_length_mm: (exif.focal_length_mm.is_finite() && exif.focal_length_mm > 0.0)
            .then_some(exif.focal_length_mm),
        focal_length_35mm: (exif.focal_length_35mm_equiv > 0)
            .then_some(exif.focal_length_35mm_equiv),
    }
}

/// Complete strongly-typed DNG 1.4 metadata and calibration payload.
#[derive(Debug, Clone)]
pub struct SensorDngMetadata<'a> {
    /// Camera manufacturer (`Make`, `0x010F`).
    pub make: &'a str,
    /// Camera model (`Model`, `0x0110`).
    pub model: &'a str,
    /// Non-localized camera identifier (`UniqueCameraModel`, `0xC614`).
    pub unique_camera_model: &'a str,
    /// Capture instant + UTC offset (`DateTime` / `DateTimeOriginal` / `OffsetTime*`).
    pub capture_time: Option<CaptureTimestamp>,
    /// Per-shot exposure, aperture, sensitivity, focal length, and UTC offset.
    pub acquisition: CaptureAcquisition,
    /// Sensor Bayer CFA arrangement (`CFAPattern`, `0x828E`).
    pub cfa: BayerCfa,
    /// Display orientation of the stored mosaic (`Orientation`, `0x0112`).
    pub orientation: TiffOrientation,
    /// Sensor black levels (`BlackLevel`, `0xC61A`).
    pub black_levels: SensorBlackLevels,
    /// Optional explicit sensor white level (`0xC61D`).
    pub camera_white_level: Option<u32>,
    /// Optional framing crop in stored sensor coordinates (`DefaultCropOrigin` / `DefaultCropSize`).
    pub default_crop: Option<PixelRect>,
    /// Optional `ColorMatrix1` (`0xC621`).
    pub color_matrix_1: Option<[Srational; 9]>,
    /// Optional `ColorMatrix2` (`0xC622`).
    pub color_matrix_2: Option<[Srational; 9]>,
    /// Optional `ForwardMatrix1` (`0xC714`).
    pub forward_matrix_1: Option<[Srational; 9]>,
    /// Optional `ForwardMatrix2` (`0xC715`).
    pub forward_matrix_2: Option<[Srational; 9]>,
    /// Optional `CalibrationIlluminant1` (`0xC65A`).
    pub calibration_illuminant_1: Option<u16>,
    /// Optional `CalibrationIlluminant2` (`0xC65B`).
    pub calibration_illuminant_2: Option<u16>,
    /// Optional `AsShotNeutral` (`0xC628`).
    pub as_shot_neutral: Option<[Urational; 3]>,
    /// Optional 4-plane RGGB lens-shading grid serialized into `OpcodeList2` (`0xC741`).
    pub lens_shading: Option<LensShadingGrid<'a>>,
    /// Optional UTF-8 Adobe XMP XML packet (`TAG_XMP`, `0x02BC`).
    pub xmp_packet: Option<&'a [u8]>,
    /// Strip compression strategy.
    pub compression: DngCompressionMode,
}

impl Default for SensorDngMetadata<'static> {
    fn default() -> Self {
        Self {
            make: DNG_CAMERA_MAKE,
            model: DNG_CAMERA_MODEL,
            unique_camera_model: DNG_CAMERA_MODEL,
            capture_time: None,
            acquisition: CaptureAcquisition::default(),
            cfa: BayerCfa::Rggb,
            orientation: TiffOrientation::TopLeft,
            black_levels: SensorBlackLevels::Scalar(DEFAULT_BLACK_LEVEL),
            camera_white_level: None,
            default_crop: None,
            color_matrix_1: None,
            color_matrix_2: None,
            forward_matrix_1: None,
            forward_matrix_2: None,
            calibration_illuminant_1: None,
            calibration_illuminant_2: None,
            as_shot_neutral: None,
            lens_shading: None,
            xmp_packet: None,
            compression: DngCompressionMode::ArchivalLossless,
        }
    }
}

/// Optional per-camera DNG 1.4 color calibration matrices (`CameraCalibration1/2`,
/// `AnalogBalance`) and active crop (`[x, y, width, height]`) forwarded into [`dng_io`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SensorColorCalibration {
    /// Optional row-major `3×3` `CameraCalibration1` (`0xC623`, emitted as `SRATIONAL`).
    pub camera_calibration_1: Option<[f32; 9]>,
    /// Optional row-major `3×3` `CameraCalibration2` (`0xC624`, emitted as `SRATIONAL`).
    pub camera_calibration_2: Option<[f32; 9]>,
    /// Optional 3-element `AnalogBalance` diagonal (`0xC627`, emitted as `RATIONAL`).
    pub analog_balance: Option<[f32; 3]>,
    /// Optional active framing crop `[x, y, width, height]` (`DefaultCropOrigin` `0xC61F` /
    /// `DefaultCropSize` `0xC620`), overriding [`SensorDngMetadata::default_crop`] when `Some`.
    pub default_crop: Option<[u32; 4]>,
}

impl SensorColorCalibration {
    /// Resolves `[x, y, width, height]` into a validated non-empty [`PixelRect`].
    #[must_use]
    pub const fn default_crop_rect(self) -> Option<PixelRect> {
        match self.default_crop {
            Some([x, y, width, height]) if width > 0 && height > 0 => Some(PixelRect {
                x,
                y,
                width,
                height,
            }),
            _ => None,
        }
    }
}

impl<'a> SensorDngMetadata<'a> {
    fn as_dng_io(&self) -> dng_io::SensorDngMetadata<'a> {
        self.as_dng_io_with_color_calibration(&SensorColorCalibration::default())
    }

    fn as_dng_io_with_color_calibration(
        &self,
        color_calib: &SensorColorCalibration,
    ) -> dng_io::SensorDngMetadata<'a> {
        let effective_crop = color_calib.default_crop_rect().or(self.default_crop);
        dng_io::SensorDngMetadata {
            make: self.make,
            model: self.model,
            unique_camera_model: self.unique_camera_model,
            software: DNG_CAMERA_MAKE,
            capture_time: self.capture_time.map(Into::into),
            acquisition: self.acquisition,
            cfa: self.cfa,
            orientation: self.orientation.into(),
            black_levels: self.black_levels,
            camera_white_level: self.camera_white_level,
            default_crop: effective_crop.map(Into::into),
            color_matrix_1: self.color_matrix_1,
            color_matrix_2: self.color_matrix_2,
            camera_calibration_1: color_calib.camera_calibration_1,
            camera_calibration_2: color_calib.camera_calibration_2,
            analog_balance: color_calib.analog_balance,
            forward_matrix_1: self.forward_matrix_1,
            forward_matrix_2: self.forward_matrix_2,
            calibration_illuminant_1: self.calibration_illuminant_1,
            calibration_illuminant_2: self.calibration_illuminant_2,
            as_shot_neutral: self.as_shot_neutral,
            lens_shading: self.lens_shading,
            xmp_packet: self.xmp_packet,
            gps: None,
            compression: self.compression,
        }
    }
}

/// Serializes a 4-plane RGGB [`LensShadingGrid`] into an Adobe DNG 1.4 `OpcodeList2` `GainMap`.
#[must_use]
pub fn build_gain_map_opcode_list2(
    grid: &LensShadingGrid<'_>,
    size: PixelSize,
    cfa: BayerCfa,
) -> Option<Vec<u8>> {
    dng_io::build_gain_map_opcode_list2(grid, size.into(), cfa)
}

/// Unpacks a strided `RAW10`, `RAW12`, or `RAW16` plane into tightly packed 16-bit LE samples.
///
/// # Errors
///
/// Returns [`CaptureError`] on invalid dimensions, alignment, row stride, or buffer length.
pub fn unpack_sensor_raw_to_le_bytes(
    plane_bytes: &[u8],
    size: PixelSize,
    row_stride: usize,
    format: SensorRawFormat,
    scale_to_16bit: bool,
) -> Result<Vec<u8>, CaptureError> {
    let mut out =
        dng_io::unpack_sensor_raw_to_le_bytes(plane_bytes, size.into(), row_stride, format)
            .map_err(CaptureError::from)?;
    let max_s = format.native_max_sample();
    if scale_to_16bit && max_s < RAW16_MAX_SAMPLE {
        for pair in out.as_chunks_mut::<2>().0 {
            let v = u32::from(u16::from_le_bytes(*pair)).min(max_s);
            let scaled = (v * RAW16_MAX_SAMPLE + max_s / 2) / max_s;
            *pair = u16::try_from(scaled).unwrap_or(u16::MAX).to_le_bytes();
        }
    }
    Ok(out)
}

/// Writes an 8-bit or 16-bit LE Bayer mosaic as a DNG 1.4 container.
///
/// # Errors
///
/// Returns [`CaptureError`] on invalid dimensions, crop bounds, or writer errors.
pub fn write_mosaic_dng<W: Write>(
    writer: W,
    raw_data: &[u8],
    size: PixelSize,
    metadata: &SensorDngMetadata<'_>,
) -> Result<(), CaptureError> {
    dng_io::write_mosaic_dng(writer, raw_data, size.into(), &metadata.as_dng_io())
        .map_err(CaptureError::from)
}

/// Writes an 8-bit or 16-bit LE Bayer mosaic with [`PostRawExposureMetadata`].
///
/// # Errors
///
/// See [`write_mosaic_dng`].
pub fn write_mosaic_dng_with_post_raw_exposure<W: Write>(
    writer: W,
    raw_data: &[u8],
    size: PixelSize,
    metadata: &SensorDngMetadata<'_>,
    post_raw: PostRawExposureMetadata,
) -> Result<(), CaptureError> {
    dng_io::write_mosaic_dng_with_post_raw_exposure(
        writer,
        raw_data,
        size.into(),
        &metadata.as_dng_io(),
        post_raw,
    )
    .map_err(CaptureError::from)
}

/// Writes an 8-bit or 16-bit LE Bayer mosaic with post-RAW exposure and optical calibration tags.
///
/// # Errors
///
/// See [`write_mosaic_dng`].
pub fn write_mosaic_dng_with_calibration<W: Write>(
    writer: W,
    raw_data: &[u8],
    size: PixelSize,
    metadata: &SensorDngMetadata<'_>,
    post_raw: PostRawExposureMetadata,
    optical: SensorDngOpticalCalibration<'_>,
) -> Result<(), CaptureError> {
    dng_io::write_mosaic_dng_with_calibration(
        writer,
        raw_data,
        size.into(),
        &metadata.as_dng_io(),
        post_raw,
        optical,
    )
    .map_err(CaptureError::from)
}

/// Writes a strided `RAW10`, `RAW12`, or `RAW16` sensor plane as a DNG 1.4 file.
///
/// # Errors
///
/// Returns [`CaptureError`] on invalid plane dimensions/stride/format or writer errors.
pub fn write_sensor_raw_dng<W: Write>(
    writer: W,
    plane_bytes: &[u8],
    size: PixelSize,
    row_stride: usize,
    format: SensorRawFormat,
    metadata: &SensorDngMetadata<'_>,
) -> Result<(), CaptureError> {
    dng_io::write_sensor_raw_dng(
        writer,
        plane_bytes,
        size.into(),
        row_stride,
        format,
        &metadata.as_dng_io(),
    )
    .map_err(CaptureError::from)
}

/// Writes a strided sensor plane as a DNG 1.4 file with [`PostRawExposureMetadata`].
///
/// # Errors
///
/// See [`write_sensor_raw_dng`].
pub fn write_sensor_raw_dng_with_post_raw_exposure<W: Write>(
    writer: W,
    plane: SensorPlaneInput<'_>,
    metadata: &SensorDngMetadata<'_>,
    post_raw: PostRawExposureMetadata,
) -> Result<(), CaptureError> {
    dng_io::write_sensor_raw_dng_with_post_raw_exposure(
        writer,
        plane.plane_bytes,
        plane.size.into(),
        plane.row_stride,
        plane.format,
        &metadata.as_dng_io(),
        post_raw,
    )
    .map_err(CaptureError::from)
}

/// Writes an 8-bit or 16-bit LE Bayer mosaic with post-RAW exposure, optical calibration, and
/// `CameraCalibration1/2`, `AnalogBalance`, and `DefaultCrop` forwarding into [`dng_io`].
///
/// # Errors
///
/// See [`write_mosaic_dng`].
pub fn write_mosaic_dng_with_color_calibration<W: Write>(
    writer: W,
    raw_data: &[u8],
    size: PixelSize,
    metadata: &SensorDngMetadata<'_>,
    post_raw: PostRawExposureMetadata,
    optical: SensorDngOpticalCalibration<'_>,
    color_calib: &SensorColorCalibration,
) -> Result<(), CaptureError> {
    dng_io::write_mosaic_dng_with_calibration(
        writer,
        raw_data,
        size.into(),
        &metadata.as_dng_io_with_color_calibration(color_calib),
        post_raw,
        optical,
    )
    .map_err(CaptureError::from)
}

/// Writes a strided sensor plane as a DNG 1.4 file with post-RAW, optical calibration, and
/// `CameraCalibration1/2`, `AnalogBalance`, and `DefaultCrop` forwarding into [`dng_io`].
///
/// # Errors
///
/// See [`write_sensor_raw_dng`].
pub fn write_sensor_raw_dng_with_color_calibration<W: Write>(
    writer: W,
    plane: SensorPlaneInput<'_>,
    metadata: &SensorDngMetadata<'_>,
    post_raw: PostRawExposureMetadata,
    optical: SensorDngOpticalCalibration<'_>,
    color_calib: &SensorColorCalibration,
) -> Result<(), CaptureError> {
    dng_io::write_sensor_raw_dng_with_calibration(
        writer,
        plane.into_dng_io(),
        &metadata.as_dng_io_with_color_calibration(color_calib),
        post_raw,
        optical,
    )
    .map_err(CaptureError::from)
}

/// Writes a strided sensor plane as a DNG 1.4 file with post-RAW and optical calibration tags.
///
/// # Errors
///
/// See [`write_sensor_raw_dng`].
pub fn write_sensor_raw_dng_with_calibration<W: Write>(
    writer: W,
    plane: SensorPlaneInput<'_>,
    metadata: &SensorDngMetadata<'_>,
    post_raw: PostRawExposureMetadata,
    optical: SensorDngOpticalCalibration<'_>,
) -> Result<(), CaptureError> {
    write_sensor_raw_dng_with_color_calibration(
        writer,
        plane,
        metadata,
        post_raw,
        optical,
        &SensorColorCalibration::default(),
    )
}
