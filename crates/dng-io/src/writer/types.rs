//! Strongly-typed DNG 1.4–1.7 acquisition, post-RAW exposure, optical calibration, sensor
//! metadata, and export option descriptors for [`super`].

use serde::{Deserialize, Serialize};

use super::{
    BASELINE_EXPOSURE_EPSILON_EV, DEFAULT_DNG_MAKE, DEFAULT_DNG_MODEL,
    NEUTRAL_POST_RAW_SENSITIVITY_BOOST,
};
use crate::{
    calibration::DngColorCalibration,
    opcodes::{LensShadingGrid, f64_to_f32},
    profile_tables::DngProfileTables,
    strip_and_sensor::{DEFAULT_BLACK_LEVEL, DngCompressionMode, SensorBlackLevels},
    types::{
        BayerCfa, DngOrientation, DngRect, DngTimestamp, RawCfaLayout, Srational, Urational,
        round_non_negative_f64_to_u32, utc_ymdhms_from_unix_secs,
    },
};

const FULL_FRAME_DIAG_MM: f64 = 43.266_615;
const MAX_UTC_OFFSET_MINS: u16 = 18 * 60;
const MIN_LATITUDE_DEG: f64 = -90.0;
const MAX_LATITUDE_DEG: f64 = 90.0;
const MIN_LONGITUDE_DEG: f64 = -180.0;
const MAX_LONGITUDE_DEG: f64 = 180.0;
const MINUTES_PER_DEGREE: f64 = 60.0;
const SECONDS_PER_MINUTE: f64 = 60.0;
const GPS_SECONDS_DENOM: u32 = 10_000;
const GPS_SECONDS_MAX_NUM: u32 = 599_999;
const GPS_ALTITUDE_DENOM: u32 = 1_000;

/// Geographic coordinates and optional UTC fix timestamp written into DNG `GPSInfoIFD` (`0x8825`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DngGps {
    /// Latitude in decimal degrees (`[-90.0, 90.0]`; `>= 0` is North, `< 0` is South).
    pub latitude_deg: f64,
    /// Longitude in decimal degrees (`[-180.0, 180.0]`; `>= 0` is East, `< 0` is West).
    pub longitude_deg: f64,
    /// Optional altitude in meters relative to sea level (`>= 0` above, `< 0` below).
    pub altitude_m: Option<f64>,
    /// Optional UTC fix timestamp in seconds since UNIX epoch (`GPSTimeStamp` / `GPSDateStamp`).
    pub timestamp_utc_unix_s: Option<u64>,
}

impl DngGps {
    /// Returns `true` when latitude, longitude, and optional altitude are finite and in range.
    #[must_use]
    pub fn is_valid(self) -> bool {
        self.latitude_deg.is_finite()
            && (MIN_LATITUDE_DEG..=MAX_LATITUDE_DEG).contains(&self.latitude_deg)
            && self.longitude_deg.is_finite()
            && (MIN_LONGITUDE_DEG..=MAX_LONGITUDE_DEG).contains(&self.longitude_deg)
            && self.altitude_m.is_none_or(f64::is_finite)
    }

    /// EXIF `GPSLatitudeRef` (`"N"` or `"S"`).
    #[must_use]
    pub fn latitude_ref(self) -> &'static str {
        if self.latitude_deg >= 0.0 { "N" } else { "S" }
    }

    /// EXIF `GPSLongitudeRef` (`"E"` or `"W"`).
    #[must_use]
    pub fn longitude_ref(self) -> &'static str {
        if self.longitude_deg >= 0.0 { "E" } else { "W" }
    }

    /// EXIF `GPSLatitude` (`0x0002`) rational DMS triple `[deg/1, min/1, sec_10000/10000]`.
    #[must_use]
    pub fn latitude_dms(self) -> [Urational; 3] {
        decimal_deg_to_dms(self.latitude_deg)
    }

    /// EXIF `GPSLongitude` (`0x0004`) rational DMS triple `[deg/1, min/1, sec_10000/10000]`.
    #[must_use]
    pub fn longitude_dms(self) -> [Urational; 3] {
        decimal_deg_to_dms(self.longitude_deg)
    }

    /// EXIF `(GPSAltitudeRef, GPSAltitude)` (`0` = above sea level, `1` = below sea level).
    #[must_use]
    pub fn altitude_ref_and_rational(self) -> Option<(u8, Urational)> {
        let alt = self.altitude_m.filter(|v| v.is_finite())?;
        let alt_ref = u8::from(alt < 0.0);
        let mm = round_non_negative_f64_to_u32(alt.abs() * f64::from(GPS_ALTITUDE_DENOM));
        Some((alt_ref, Urational(mm, GPS_ALTITUDE_DENOM)))
    }

    /// EXIF `(GPSTimeStamp [HH/1, MM/1, SS/1], GPSDateStamp "YYYY:MM:DD")` in UTC, if known.
    #[must_use]
    pub fn utc_time_and_date_stamp(self) -> Option<([Urational; 3], String)> {
        let unix_s = self.timestamp_utc_unix_s?;
        let (year, month, day, hour, minute, second) = utc_ymdhms_from_unix_secs(unix_s)?;
        Some((
            [
                Urational(hour, 1),
                Urational(minute, 1),
                Urational(second, 1),
            ],
            format!("{year:04}:{month:02}:{day:02}"),
        ))
    }
}

fn decimal_deg_to_dms(decimal_deg: f64) -> [Urational; 3] {
    let abs_val = decimal_deg.abs();
    let deg = abs_val.floor();
    let rem_min = (abs_val - deg) * MINUTES_PER_DEGREE;
    let min = rem_min.floor();
    let rem_sec = (rem_min - min) * SECONDS_PER_MINUTE;
    let deg_u32 = round_non_negative_f64_to_u32(deg);
    let min_u32 = round_non_negative_f64_to_u32(min).min(59);
    let sec_u32 = round_non_negative_f64_to_u32(rem_sec * f64::from(GPS_SECONDS_DENOM))
        .min(GPS_SECONDS_MAX_NUM);
    [
        Urational(deg_u32, 1),
        Urational(min_u32, 1),
        Urational(sec_u32, GPS_SECONDS_DENOM),
    ]
}

/// Post-RAW sensitivity boost and 32-bit `RecommendedExposureIndex` metadata.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PostRawExposureMetadata {
    /// Unclamped 32-bit effective ISO (`0x8832`).
    pub recommended_exposure_index: Option<u32>,
    /// DNG `BaselineExposure` (`0xC62A`) in EV stops.
    pub baseline_exposure_ev: Option<f32>,
}

impl PostRawExposureMetadata {
    /// Computes `log2(max(post_raw_boost, 100) / 100)` clamped to `[-8.0, +8.0]` EV.
    #[must_use]
    pub fn baseline_exposure_ev_from_post_raw_boost(post_raw_boost: i32) -> f32 {
        let b = post_raw_boost.max(NEUTRAL_POST_RAW_SENSITIVITY_BOOST);
        if b <= NEUTRAL_POST_RAW_SENSITIVITY_BOOST {
            return 0.0;
        }
        f64_to_f32((f64::from(b) / 100.0).log2().clamp(-8.0, 8.0))
    }

    /// Computes effective output ISO `(raw_sensor_iso * max(post_raw_boost, 100)) / 100`.
    #[must_use]
    pub fn effective_iso_from_sensor_and_boost(
        raw_sensor_iso: i32,
        post_raw_boost: i32,
    ) -> Option<u32> {
        let raw = u64::try_from(raw_sensor_iso).ok().filter(|&v| v > 0)?;
        let boost =
            u64::try_from(post_raw_boost.max(NEUTRAL_POST_RAW_SENSITIVITY_BOOST)).unwrap_or(100);
        Some(u32::try_from(raw.saturating_mul(boost) / 100).unwrap_or(u32::MAX)).filter(|&v| v > 0)
    }

    /// Builds [`PostRawExposureMetadata`] from effective ISO and post-RAW boost.
    #[must_use]
    pub fn from_effective_iso_and_post_raw_boost(effective_iso: i32, post_raw_boost: i32) -> Self {
        let ev = Self::baseline_exposure_ev_from_post_raw_boost(post_raw_boost);
        Self {
            recommended_exposure_index: u32::try_from(effective_iso).ok().filter(|&v| v > 0),
            baseline_exposure_ev: (ev.is_finite() && ev.abs() > BASELINE_EXPOSURE_EPSILON_EV)
                .then_some(ev),
        }
    }
}

/// Optional hardware noise profile and stage-1/stage-3 DNG opcode lists written into IFD0.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SensorDngOpticalCalibration<'a> {
    /// Interleaved DNG `NoiseProfile` (`0xC761`, `TYPE_DOUBLE`) `[S_0, O_0, ...]` pairs.
    pub noise_profile: Option<&'a [f64]>,
    /// Pre-black `OpcodeList1` (`0xC740`) binary payload.
    pub opcode_list_1: Option<&'a [u8]>,
    /// Post-demosaic `OpcodeList3` (`0xC74E`) binary payload.
    pub opcode_list_3: Option<&'a [u8]>,
}

/// Per-shot camera exposure, ISO, aperture, focal length, and UTC offset for the Exif `SubIFD`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CaptureAcquisition {
    /// Local civil UTC offset in minutes (`OffsetTimeOriginal`).
    pub utc_offset_minutes: Option<i16>,
    /// Exposure duration in nanoseconds (`ExposureTime`, `0x829A`).
    pub exposure_time_ns: Option<u64>,
    /// ISO sensitivity (`ISOSpeedRatings`, `0x8827`, clamped to `u16::MAX`).
    pub iso: Option<u16>,
    /// Lens f-number (`FNumber`, `0x829D` + APEX `ApertureValue`, `0x9202`).
    pub f_number: Option<f32>,
    /// Widest lens aperture f-number (`MaxApertureValue`, `0x9205`).
    pub max_aperture_f_number: Option<f32>,
    /// Physical focal length in mm (`FocalLength`, `0x920A`).
    pub focal_length_mm: Option<f32>,
    /// 35 mm-equivalent focal length in mm (`FocalLengthIn35mmFilm`, `0xA405`).
    pub focal_length_35mm: Option<u16>,
}

impl CaptureAcquisition {
    /// Constructs from raw camera values, filtering out non-positive/non-finite entries.
    #[must_use]
    pub fn from_camera_values(
        utc_offset_minutes: i32,
        exposure_time_ns: i64,
        iso: i32,
        f_number: f32,
        focal_length_mm: f32,
        sensor_diagonal_mm: f32,
    ) -> Self {
        let pos = |v: f32| (v.is_finite() && v > 0.0).then_some(v);
        let focal = pos(focal_length_mm);
        let focal_length_35mm = focal.zip(pos(sensor_diagonal_mm)).and_then(|(f, diag)| {
            let eq = (f64::from(f) * FULL_FRAME_DIAG_MM / f64::from(diag)).round();
            (eq >= 1.0 && eq <= f64::from(u16::MAX))
                .then(|| u16::try_from(round_non_negative_f64_to_u32(eq)).ok())
                .flatten()
        });
        let vf = pos(f_number);
        Self {
            utc_offset_minutes: i16::try_from(utc_offset_minutes)
                .ok()
                .filter(|m| m.unsigned_abs() <= MAX_UTC_OFFSET_MINS),
            exposure_time_ns: u64::try_from(exposure_time_ns).ok().filter(|&ns| ns > 0),
            iso: u32::try_from(iso)
                .ok()
                .filter(|&v| v > 0)
                .map(|v| u16::try_from(v).unwrap_or(u16::MAX)),
            f_number: vf,
            max_aperture_f_number: vf,
            focal_length_mm: focal,
            focal_length_35mm,
        }
    }
}

/// Complete strongly-typed DNG 1.4–1.7 metadata and color/optical calibration descriptor.
#[derive(Debug, Clone)]
pub struct SensorDngMetadata<'a> {
    /// Camera manufacturer (`Make`, `0x010F`).
    pub make: &'a str,
    /// Camera model (`Model`, `0x0110`).
    pub model: &'a str,
    /// Non-localized camera model (`UniqueCameraModel`, `0xC614`).
    pub unique_camera_model: &'a str,
    /// Writing software identifier (`Software`, `0x0131`); falls back to `make` when empty.
    pub software: &'a str,
    /// Capture timestamp (`DateTime` + `DateTimeOriginal` + `OffsetTime*` + `SubSecTimeOriginal`).
    pub capture_time: Option<DngTimestamp>,
    /// Per-shot exposure, ISO, aperture, and focal length.
    pub acquisition: CaptureAcquisition,
    /// Stored Bayer CFA pattern (`0x828E`).
    pub cfa: BayerCfa,
    /// Display orientation (`0x0112`).
    pub orientation: DngOrientation,
    /// Sensor black level(s) (`0xC61A`; emitted as exact `RATIONAL` when fractional).
    pub black_levels: SensorBlackLevels,
    /// Optional explicit sensor white level (`0xC61D`).
    pub camera_white_level: Option<u32>,
    /// Optional active framing crop (`DefaultCropOrigin` `0xC61F` / `DefaultCropSize` `0xC620`).
    pub default_crop: Option<DngRect>,
    /// Optional `ColorMatrix1` (`0xC621`).
    pub color_matrix_1: Option<[Srational; 9]>,
    /// Optional `ColorMatrix2` (`0xC622`).
    pub color_matrix_2: Option<[Srational; 9]>,
    /// Optional row-major `3×3` `CameraCalibration1` (`0xC623`, emitted as `SRATIONAL`).
    pub camera_calibration_1: Option<[f32; 9]>,
    /// Optional row-major `3×3` `CameraCalibration2` (`0xC624`, emitted as `SRATIONAL`).
    pub camera_calibration_2: Option<[f32; 9]>,
    /// Optional 3-element `AnalogBalance` diagonal (`0xC627`, emitted as `RATIONAL`).
    pub analog_balance: Option<[f32; 3]>,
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
    /// Optional 4-channel RGGB lens-shading grid serialized into `OpcodeList2` (`0xC741`).
    pub lens_shading: Option<LensShadingGrid<'a>>,
    /// Optional UTF-8 XMP XML packet (`0x02BC`).
    pub xmp_packet: Option<&'a [u8]>,
    /// Optional geographic coordinates written to DNG `GPSInfoIFD` (`0x8825`).
    pub gps: Option<DngGps>,
    /// Strip compression strategy.
    pub compression: DngCompressionMode,
}

impl SensorDngMetadata<'_> {
    /// Attaches geographic coordinates (`GPSInfoIFD` `0x8825`).
    #[must_use]
    pub const fn with_gps(mut self, gps: DngGps) -> Self {
        self.gps = Some(gps);
        self
    }

    /// Attaches a row-major `3×3` `CameraCalibration1` (`0xC623`) matrix.
    #[must_use]
    pub const fn with_camera_calibration_1(mut self, cc1: [f32; 9]) -> Self {
        self.camera_calibration_1 = Some(cc1);
        self
    }

    /// Attaches a row-major `3×3` `CameraCalibration2` (`0xC624`) matrix.
    #[must_use]
    pub const fn with_camera_calibration_2(mut self, cc2: [f32; 9]) -> Self {
        self.camera_calibration_2 = Some(cc2);
        self
    }

    /// Attaches a 3-element `AnalogBalance` (`0xC627`) diagonal vector.
    #[must_use]
    pub const fn with_analog_balance(mut self, ab: [f32; 3]) -> Self {
        self.analog_balance = Some(ab);
        self
    }

    /// Attaches `DefaultCropOrigin` (`0xC61F`) and `DefaultCropSize` (`0xC620`).
    #[must_use]
    pub const fn with_default_crop(mut self, crop: DngRect) -> Self {
        self.default_crop = Some(crop);
        self
    }
}

impl Default for SensorDngMetadata<'static> {
    fn default() -> Self {
        Self {
            make: DEFAULT_DNG_MAKE,
            model: DEFAULT_DNG_MODEL,
            unique_camera_model: DEFAULT_DNG_MODEL,
            software: "",
            capture_time: None,
            acquisition: CaptureAcquisition::default(),
            cfa: BayerCfa::Rggb,
            orientation: DngOrientation::TopLeft,
            black_levels: SensorBlackLevels::Scalar(DEFAULT_BLACK_LEVEL),
            camera_white_level: None,
            default_crop: None,
            color_matrix_1: None,
            color_matrix_2: None,
            camera_calibration_1: None,
            camera_calibration_2: None,
            analog_balance: None,
            forward_matrix_1: None,
            forward_matrix_2: None,
            calibration_illuminant_1: None,
            calibration_illuminant_2: None,
            as_shot_neutral: None,
            lens_shading: None,
            xmp_packet: None,
            gps: None,
            compression: DngCompressionMode::ArchivalLossless,
        }
    }
}

/// High-level archival export options for [`super::export_dng_with_options`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DngExportOptions {
    /// Stored Bayer CFA layout.
    pub cfa: BayerCfa,
    /// Display orientation.
    pub orientation: DngOrientation,
    /// Optional default framing crop (`DefaultCropOrigin` `0xC61F` / `DefaultCropSize` `0xC620`).
    pub default_crop: Option<DngRect>,
    /// Uniform scalar black level (overridden by `black_levels_f32` when provided).
    pub black_level: u16,
    /// Optional exact 4-phase `[f32; 4]` black levels (written as `RATIONAL` when fractional).
    pub black_levels_f32: Option<[f32; 4]>,
    /// Optional UTF-8 XMP packet.
    pub xmp_packet: Option<Vec<u8>>,
    /// Optional geographic coordinates (`GPSInfoIFD` `0x8825`).
    pub gps: Option<DngGps>,
    /// Optional capture instant.
    pub capture_time: Option<DngTimestamp>,
    /// Per-shot camera acquisition metadata.
    pub acquisition: CaptureAcquisition,
    /// Optional camera `Make` override.
    pub make: Option<String>,
    /// Optional camera `Model` override.
    pub model: Option<String>,
    /// Optional `Software` tag override.
    pub software: Option<String>,
    /// Optional pre-solved camera color calibration preserved as `ForwardMatrix1`/`ColorMatrix1`.
    pub scene_calibration: Option<DngColorCalibration>,
    /// Optional `CameraCalibration1` (`0xC623`) row-major `3×3` matrix.
    pub camera_calibration_1: Option<[f32; 9]>,
    /// Optional `CameraCalibration2` (`0xC624`) row-major `3×3` matrix.
    pub camera_calibration_2: Option<[f32; 9]>,
    /// Optional `AnalogBalance` (`0xC627`) diagonal vector.
    pub analog_balance: Option<[f32; 3]>,
    /// Optional explicit `BaselineExposure` (`0xC62A`) EV override.
    pub baseline_exposure_ev: Option<f32>,
    /// Optional interleaved `[S_i, O_i]` `NoiseProfile` (`0xC761`) doubles.
    pub noise_profile: Option<Vec<f64>>,
    /// Optional serialized post-demosaic `OpcodeList3` (`0xC74E`) blob.
    pub opcode_list_3: Option<Vec<u8>>,
}

/// Optional DNG 1.4/1.7 extended CFA layout (`6×6` Fujifilm X-Trans) and non-linear camera
/// profile tables (`ProfileHueSatMap`, `ProfileLookTable`, `ProfileToneCurve`) for
/// [`super::write_mosaic_dng_with_profile_and_cfa`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DngProfileAndCfaSpec<'a> {
    /// Optional explicit CFA layout override (`RawCfaLayout::XTrans` writes `6×6` tags);
    /// when `None`, falls back to `SensorDngMetadata::cfa`.
    pub cfa_layout: Option<RawCfaLayout>,
    /// Optional DNG 1.4/1.7 profile tables written into `IFD0`.
    pub profile_tables: Option<&'a DngProfileTables>,
}
