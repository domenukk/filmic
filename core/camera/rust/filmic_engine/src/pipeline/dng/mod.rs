//! DNG 1.4 writer for Bayer negatives and packed Camera2/iOS sensor streams, delegated to
//! [`dng_io`].

pub mod archival;
pub mod sensor_dng;
pub mod xmp_update;

use std::io::{Seek, Write};

pub use dng_io::{
    ANALOG_BALANCE_TAG, BASELINE_EXPOSURE_EPSILON_EV, BLACK_LEVEL_TAG, CAMERA_CALIBRATION_1_TAG,
    CAMERA_CALIBRATION_2_TAG, CFA_PATTERN_TAG, CFA_REPEAT_PATTERN_DIM_TAG, DEFAULT_BLACK_LEVEL,
    DEFAULT_CROP_ORIGIN_TAG, DEFAULT_CROP_SIZE_TAG, DNG_BACKWARD_VERSION_TAG, DNG_VERSION_TAG,
    DngGps, LINEARIZATION_TABLE_TAG, PostRawExposureMetadata, TAG_GPS_IFD_POINTER,
    UNIQUE_CAMERA_MODEL_TAG, WHITE_LEVEL_TAG, optimal_cfa_rows_per_strip, write_float16_mosaic_dng,
    write_mosaic_dng_jxl17,
};

pub use self::{
    archival::{
        ArchivalDngOutcome, ArchivalDngReport, compress_dng_archival_lossless_bytes,
        compress_dng_archival_lossless_file, finalize_archival_dng_bytes,
        finalize_archival_dng_bytes_with_gps, stamp_dng_gps_and_timestamp_bytes,
        stamp_dng_gps_bytes,
    },
    sensor_dng::{
        ANDROID_IMAGE_FORMAT_RAW_SENSOR, ANDROID_IMAGE_FORMAT_RAW10, ANDROID_IMAGE_FORMAT_RAW12,
        CaptureAcquisition, DngCompressionMode, LensShadingGrid, RAW10_MAX_SAMPLE,
        RAW12_MAX_SAMPLE, RAW16_MAX_SAMPLE, SensorBlackLevels, SensorDngMetadata,
        SensorDngOpticalCalibration, SensorRawFormat, Srational, Urational,
        acquisition_from_photo_exif, build_gain_map_opcode_list2, remap_rggb_black_levels_to_cfa,
        resolve_native_white_and_black_scale, unpack_sensor_raw_to_le_bytes, write_mosaic_dng,
        write_mosaic_dng_with_calibration, write_sensor_raw_dng,
        write_sensor_raw_dng_with_calibration,
    },
    xmp_update::{embed_or_update_dng_xmp, embed_or_update_dng_xmp_in_place},
};
use super::{
    cfa::BayerCfa,
    dng_opcode::{DngColorCalibration, invert_mat3},
    negative::RawMosaic,
};
use crate::capture::{
    error::CaptureError,
    exif_xmp::CaptureTimestamp,
    gps::GpsCoordinates,
    transform::{PixelRect, PixelSize, TiffOrientation},
};

/// Converts Filmic's validated [`GpsCoordinates`] into `dng_io::DngGps`.
#[must_use]
pub const fn dng_gps_from_coords(coords: GpsCoordinates) -> DngGps {
    DngGps {
        latitude_deg: coords.latitude_deg,
        longitude_deg: coords.longitude_deg,
        altitude_m: coords.altitude_m,
        timestamp_utc_unix_s: coords.timestamp_utc_unix_s,
    }
}

/// Camera make written into Filmic DNGs.
pub const DNG_CAMERA_MAKE: &str = crate::constants::DNG_MAKE_FILMIC;
/// Camera model written into Filmic DNGs.
pub const DNG_CAMERA_MODEL: &str = crate::constants::DNG_MODEL_FILMIC;
/// Bytes per 16-bit sample as `u32`.
#[cfg(test)]
const BYTES_PER_U16_U32: u32 = 2;
/// Vertical repeat factor of a 2×2 Bayer CFA cell.
#[cfg(test)]
const CFA_VERTICAL_REPEAT_ROWS: u32 = 2;
/// DNG `CalibrationIlluminant1 = 23` (`D50`).
const DNG_ILLUMINANT_D50_TAG: u16 = 23;
/// Native 16-bit integer sample depth for lossless DNG 1.7 JPEG XL mosaic export.
const JXL17_MOSAIC_BITS_PER_SAMPLE: u16 = 16;

/// Metadata written alongside the mosaic.
#[derive(Debug, Clone, PartialEq)]
pub struct DngExportOptions {
    /// Layout of the stored mosaic.
    pub cfa: BayerCfa,
    /// Transform from stored pixels to upright (`Orientation`, `0x0112`).
    pub orientation: TiffOrientation,
    /// Framing crop in stored pixel coordinates, or `None` to show the whole sensor.
    pub default_crop: Option<PixelRect>,
    /// Sensor black level written to DNG `BlackLevel` (`0xC61A`).
    pub black_level: u16,
    /// Optional UTF-8 Adobe XMP XML packet written to DNG `TAG_XMP` (`0x02BC`, `TYPE_BYTE = 1`).
    pub xmp_packet: Option<Vec<u8>>,
    /// Optional geographic coordinates written to DNG `GPSInfoIFD` (`0x8825`).
    pub gps: Option<GpsCoordinates>,
    /// Capture instant + UTC offset written as local civil `DateTimeOriginal` / `OffsetTime*`.
    pub capture_time: Option<CaptureTimestamp>,
    /// Per-shot camera exposure, aperture, ISO, and focal length preserved in the DNG Exif `SubIFD`.
    pub acquisition: CaptureAcquisition,
    /// Optional camera manufacturer override (`Make`, `0x010F`).
    pub make: Option<String>,
    /// Optional camera model override (`Model`, `0x0110`).
    pub model: Option<String>,
    /// Optional linear camera color calibration (`ForwardMatrix1`, `ColorMatrix1`, `AsShotNeutral`).
    pub scene_calibration: Option<DngColorCalibration>,
    /// Optional exact 4-phase `[f32; 4]` black levels (emitted as `RATIONAL` when fractional).
    pub black_levels_f32: Option<[f32; 4]>,
    /// Optional row-major `3×3` `CameraCalibration1` (`0xC623`).
    pub camera_calibration_1: Option<[f32; 9]>,
    /// Optional row-major `3×3` `CameraCalibration2` (`0xC624`).
    pub camera_calibration_2: Option<[f32; 9]>,
    /// Optional 3-element `AnalogBalance` (`0xC627`).
    pub analog_balance: Option<[f32; 3]>,
    /// Optional `BaselineExposure` (`0xC62A`) EV stops (preserves `> 1.0` HDR burst headroom).
    pub baseline_exposure_ev: Option<f32>,
    /// Optional interleaved `[S_i, O_i]` `NoiseProfile` (`0xC761`) doubles.
    pub noise_profile: Option<Vec<f64>>,
    /// Optional serialized post-demosaic `OpcodeList3` (`0xC74E`) blob.
    pub opcode_list_3: Option<Vec<u8>>,
}

impl Default for DngExportOptions {
    fn default() -> Self {
        Self {
            cfa: BayerCfa::Rggb,
            orientation: TiffOrientation::TopLeft,
            default_crop: None,
            black_level: DEFAULT_BLACK_LEVEL,
            xmp_packet: None,
            gps: None,
            capture_time: None,
            acquisition: CaptureAcquisition::default(),
            make: None,
            model: None,
            scene_calibration: None,
            black_levels_f32: None,
            camera_calibration_1: None,
            camera_calibration_2: None,
            analog_balance: None,
            baseline_exposure_ev: None,
            noise_profile: None,
            opcode_list_3: None,
        }
    }
}

fn build_cfa_noise_profile_doubles(
    nm: super::dng_opcode::DngNoiseModel,
    cfa: BayerCfa,
    inv_gain: f32,
) -> Vec<f64> {
    let inv_g2 = inv_gain * inv_gain;
    let mut out = Vec::with_capacity(8);
    for color in cfa.cell() {
        let ch = match color {
            super::cfa::CfaColor::Red => 0,
            super::cfa::CfaColor::Green => 1,
            super::cfa::CfaColor::Blue => 2,
        };
        out.push(f64::from((nm.noise_a_rgb[ch] * inv_gain).max(0.0)));
        out.push(f64::from((nm.noise_b_rgb[ch] * inv_g2).max(0.0)));
    }
    out
}

impl DngExportOptions {
    /// Attaches linear camera color calibration, HDR `BaselineExposure` headroom, variance-weighted
    /// `NoiseProfile`, and post-demosaic `OpcodeList3` tags when `mosaic` carries a scene-linear payload.
    #[must_use]
    pub fn with_mosaic_calibration(mut self, mosaic: &RawMosaic) -> Self {
        if let Some(ref sl) = mosaic.scene_linear {
            let cal = sl.calibration;
            let has_hr = cal.hdr_headroom_ev.is_finite()
                && cal.hdr_headroom_ev.abs() > BASELINE_EXPOSURE_EPSILON_EV;
            if cal.has_camera_matrix || has_hr {
                self.scene_calibration = Some(cal);
            }
            if has_hr && self.baseline_exposure_ev.is_none() {
                self.baseline_exposure_ev = Some(cal.hdr_headroom_ev);
            }
            if self.noise_profile.is_none()
                && let Some(nm) = mosaic.dng_noise
            {
                // Stored u16 pixels equal `cfa_f32 * base_gain / 2^hdr_headroom_ev`; record the
                // matching stored-domain Poisson-Gaussian parameters so reload * `2^hdr_headroom_ev`
                // restores the exact variance-weighted noise model.
                let net_scale = if has_hr {
                    cal.baseline_exposure_gain * 2.0_f32.powf(-cal.hdr_headroom_ev)
                } else {
                    cal.baseline_exposure_gain
                };
                self.noise_profile =
                    Some(build_cfa_noise_profile_doubles(nm, mosaic.cfa, net_scale));
            }
            if self.opcode_list_3.is_none()
                && (!sl.opcode_list_3.is_empty() || !cal.stage3_lens.is_empty())
            {
                let mut entries: Vec<Vec<u8>> = sl
                    .opcode_list_3
                    .iter()
                    .map(|gm| gm.encode_opcode_bytes(0))
                    .collect();
                entries.extend(cal.stage3_lens.encode_opcode_entries(1));
                self.opcode_list_3 = Some(dng_io::encode_dng_opcode_list_stream(&entries));
            }
        }
        self
    }
}

fn mat3_to_srationals(mat: &[[f32; 3]; 3]) -> [Srational; 9] {
    [
        Srational::from_f32(mat[0][0]),
        Srational::from_f32(mat[0][1]),
        Srational::from_f32(mat[0][2]),
        Srational::from_f32(mat[1][0]),
        Srational::from_f32(mat[1][1]),
        Srational::from_f32(mat[1][2]),
        Srational::from_f32(mat[2][0]),
        Srational::from_f32(mat[2][1]),
        Srational::from_f32(mat[2][2]),
    ]
}

fn resolve_make_model(options: &DngExportOptions) -> (&str, &str) {
    let make_str = options
        .make
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DNG_CAMERA_MAKE);
    let model_str = options
        .model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DNG_CAMERA_MODEL);
    (make_str, model_str)
}

fn build_dng_io_export_metadata<'a>(
    options: &'a DngExportOptions,
    make_str: &'a str,
    model_str: &'a str,
) -> (
    dng_io::SensorDngMetadata<'a>,
    PostRawExposureMetadata,
    SensorDngOpticalCalibration<'a>,
) {
    let (color_matrix_1, forward_matrix_1, calibration_illuminant_1, as_shot_neutral) =
        if let Some(calib) = options.scene_calibration.filter(|c| c.has_camera_matrix) {
            let fm1 = Some(mat3_to_srationals(&calib.cam_to_xyz_d50));
            let cm1 = invert_mat3(&calib.cam_to_xyz_d50).map(|inv| mat3_to_srationals(&inv));
            let neutral = Some([Urational(10_000, 10_000); 3]);
            (cm1, fm1, Some(DNG_ILLUMINANT_D50_TAG), neutral)
        } else {
            (None, None, None, None)
        };
    let black_levels = options.black_levels_f32.map_or(
        SensorBlackLevels::Scalar(options.black_level),
        SensorBlackLevels::CfaQuad,
    );
    let meta = dng_io::SensorDngMetadata {
        make: make_str,
        model: model_str,
        unique_camera_model: model_str,
        software: DNG_CAMERA_MAKE,
        capture_time: options.capture_time.map(Into::into),
        acquisition: options.acquisition,
        cfa: options.cfa,
        orientation: options.orientation.into(),
        black_levels,
        camera_white_level: None,
        default_crop: options.default_crop.map(Into::into),
        color_matrix_1,
        color_matrix_2: None,
        camera_calibration_1: options.camera_calibration_1,
        camera_calibration_2: options.camera_calibration_2,
        analog_balance: options.analog_balance,
        forward_matrix_1,
        forward_matrix_2: None,
        calibration_illuminant_1,
        calibration_illuminant_2: None,
        as_shot_neutral,
        lens_shading: None,
        xmp_packet: options.xmp_packet.as_deref(),
        gps: options.gps.map(dng_gps_from_coords),
        compression: DngCompressionMode::ArchivalLossless,
    };
    let post = PostRawExposureMetadata {
        recommended_exposure_index: None,
        baseline_exposure_ev: options.baseline_exposure_ev,
    };
    let extra = SensorDngOpticalCalibration {
        noise_profile: options.noise_profile.as_deref(),
        opcode_list_1: None,
        opcode_list_3: options.opcode_list_3.as_deref(),
    };
    (meta, post, extra)
}

/// Writes an 8-bit or 16-bit little-endian Bayer mosaic of `size` as a losslessly
/// Deflate-compressed DNG 1.4 file preserving calibration, fractional `RATIONAL` black levels,
/// `CameraCalibration1/2`, `DefaultCrop`, HDR `BaselineExposure` headroom, and `NoiseProfile`.
///
/// # Errors
///
/// Returns [`CaptureError`] on invalid data length, invalid default crop, or encoding failure.
pub fn export_dng_with_options<W: Write + Seek>(
    writer: W,
    raw_data: &[u8],
    size: PixelSize,
    options: &DngExportOptions,
) -> Result<(), CaptureError> {
    let (make_str, model_str) = resolve_make_model(options);
    let (meta, post, extra) = build_dng_io_export_metadata(options, make_str, model_str);
    dng_io::write_mosaic_dng_with_calibration(writer, raw_data, size.into(), &meta, post, extra)
        .map_err(CaptureError::from)
}

/// Writes a calibrated [`RawMosaic`] as a lossless IEEE 754 `f16` (`SampleFormat = 3`,
/// `BitsPerSample = 16`, `Compression = 8` Deflate, TIFF Tech Note 3 `Predictor = 3`) HDR DNG
/// preserving full unbounded `< 0.0` shadow noise and `> 1.0` radiometric highlight headroom.
///
/// # Errors
///
/// Returns [`CaptureError`] if `mosaic` lacks a scene-linear payload or encoding fails.
pub fn export_hdr_float16_dng<W: Write>(
    writer: W,
    mosaic: &RawMosaic,
    options: &DngExportOptions,
) -> Result<(), CaptureError> {
    let sl = mosaic.scene_linear.as_ref().ok_or_else(|| {
        CaptureError::new(
            crate::capture::error::CaptureErrorKind::InvalidInput,
            "export_hdr_float16_dng requires a SceneLinearRawPayload",
        )
    })?;
    let (make_str, model_str) = resolve_make_model(options);
    let mut f16_opts = options.clone();
    f16_opts.cfa = mosaic.cfa;
    f16_opts.black_level = DEFAULT_BLACK_LEVEL;
    f16_opts.black_levels_f32 = None;
    f16_opts.scene_calibration = Some(sl.calibration);
    f16_opts.baseline_exposure_ev = (sl.calibration.baseline_exposure_ev.abs()
        > BASELINE_EXPOSURE_EPSILON_EV)
        .then_some(sl.calibration.baseline_exposure_ev);
    f16_opts.noise_profile = mosaic
        .dng_noise
        .map(|nm| build_cfa_noise_profile_doubles(nm, mosaic.cfa, 1.0));
    if f16_opts.opcode_list_3.is_none()
        && (!sl.opcode_list_3.is_empty() || !sl.calibration.stage3_lens.is_empty())
    {
        let mut entries: Vec<Vec<u8>> = sl
            .opcode_list_3
            .iter()
            .map(|gm| gm.encode_opcode_bytes(0))
            .collect();
        entries.extend(sl.calibration.stage3_lens.encode_opcode_entries(1));
        f16_opts.opcode_list_3 = Some(dng_io::encode_dng_opcode_list_stream(&entries));
    }
    let (meta, post, extra) = build_dng_io_export_metadata(&f16_opts, make_str, model_str);
    write_float16_mosaic_dng(writer, &sl.cfa_f32, mosaic.size.into(), &meta, post, extra)
        .map_err(CaptureError::from)
}

/// Writes a 16-bit [`RawMosaic`] as a bit-exact lossless DNG 1.7 JPEG XL (`DNGVersion = 1.7.0.0`,
/// `Compression = 52546`) file preserving calibration, `DefaultCrop`, HDR `BaselineExposure`,
/// `NoiseProfile`, `OpcodeList3`, and XMP recipe metadata.
///
/// # Errors
///
/// Returns [`CaptureError`] on invalid sample length, invalid default crop, or JXL/I/O failure.
pub fn export_mosaic_dng_jxl17<W: Write>(
    writer: W,
    mosaic: &RawMosaic,
    options: &DngExportOptions,
) -> Result<(), CaptureError> {
    let (make_str, model_str) = resolve_make_model(options);
    let (meta, post, extra) = build_dng_io_export_metadata(options, make_str, model_str);
    write_mosaic_dng_jxl17(
        writer,
        &mosaic.samples,
        mosaic.size.into(),
        JXL17_MOSAIC_BITS_PER_SAMPLE,
        &meta,
        post,
        extra,
    )
    .map_err(CaptureError::from)
}

/// Writes an upright, uncropped `RGGB` mosaic as a DNG (see [`export_dng_with_options`]).
///
/// # Errors
///
/// Returns an error if the data length does not match `width × height` samples or encoding fails.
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
mod tests;

#[cfg(test)]
pub(crate) mod test_support;
