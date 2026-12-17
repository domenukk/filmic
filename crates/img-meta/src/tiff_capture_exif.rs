//! Structured camera capture EXIF and GPS field projection on top of [`crate::parse_tiff_ifd_tags`].

use serde::{Deserialize, Serialize};

use crate::{
    error::ImgMetaError,
    exif::ExifGps,
    tiff_tags::{
        BYTES_PER_SHORT, MAX_TIFF_IFD_ENTRIES, TIFF_TYPE_ASCII, TIFF_TYPE_BYTE,
        TIFF_TYPE_UNDEFINED, TiffEndian, TiffIfdScope, TiffParsedTag, TiffTagValue,
        parse_tiff_ifd_tags, read_ifd_entry, read_tiff_value_slice, validate_ifd0,
    },
};

const TAG_MAKE: u16 = 0x010F;
const TAG_MODEL: u16 = 0x0110;
const TAG_ORIENTATION: u16 = 0x0112;
const TAG_SOFTWARE: u16 = 0x0131;
const TAG_DATE_TIME: u16 = 0x0132;
const TAG_EXPOSURE_TIME: u16 = 0x829A;
const TAG_F_NUMBER: u16 = 0x829D;
const TAG_EXPOSURE_PROGRAM: u16 = 0x8822;
const TAG_ISO_SPEED_RATINGS: u16 = 0x8827;
const TAG_RECOMMENDED_EXPOSURE_INDEX: u16 = 0x8832;
const TAG_DATE_TIME_ORIGINAL: u16 = 0x9003;
const TAG_OFFSET_TIME_ORIGINAL: u16 = 0x9011;
const TAG_SHUTTER_SPEED_VALUE: u16 = 0x9201;
const TAG_APERTURE_VALUE: u16 = 0x9202;
const TAG_EXPOSURE_BIAS: u16 = 0x9204;
const TAG_MAX_APERTURE_VALUE: u16 = 0x9205;
const TAG_METERING_MODE: u16 = 0x9207;
const TAG_FLASH: u16 = 0x9209;
const TAG_FOCAL_LENGTH: u16 = 0x920A;
const TAG_USER_COMMENT: u16 = 0x9286;
const TAG_SUB_SEC_TIME_ORIGINAL: u16 = 0x9291;
const TAG_COLOR_SPACE: u16 = 0xA001;
const TAG_PIXEL_X_DIMENSION: u16 = 0xA002;
const TAG_PIXEL_Y_DIMENSION: u16 = 0xA003;
const TAG_EXPOSURE_MODE: u16 = 0xA402;
const TAG_WHITE_BALANCE: u16 = 0xA403;
const TAG_DIGITAL_ZOOM_RATIO: u16 = 0xA404;
const TAG_FOCAL_LENGTH_35MM: u16 = 0xA405;
const TAG_LENS_SPECIFICATION: u16 = 0xA432;
const TAG_LENS_MAKE: u16 = 0xA433;
const TAG_LENS_MODEL: u16 = 0xA434;

const TAG_GPS_LAT_REF: u16 = 0x0001;
const TAG_GPS_LAT: u16 = 0x0002;
const TAG_GPS_LON_REF: u16 = 0x0003;
const TAG_GPS_LON: u16 = 0x0004;
const TAG_GPS_ALT_REF: u16 = 0x0005;
const TAG_GPS_ALT: u16 = 0x0006;

const APERTURE_F_NUMBER_DENOMINATOR: u32 = 100;
const MIN_APEX_EV: f64 = -8.0;
const MAX_APEX_EV: f64 = 32.0;
const MIN_ORIENTATION: u16 = 1;
const MAX_ORIENTATION: u16 = 8;
const MINUTES_PER_DEGREE: f64 = 60.0;
const SECONDS_PER_DEGREE: f64 = 3600.0;
const MAX_LATITUDE_DEG: f64 = 90.0;
const MAX_LONGITUDE_DEG: f64 = 180.0;
const GPS_ALTITUDE_BELOW_SEA_LEVEL: u8 = 1;
const USER_COMMENT_PREFIX_LEN: usize = 8;

/// Structured camera capture EXIF fields extracted from a raw TIFF payload (`IFD0`, `SubIFDs`,
/// `ExifIFD`, and `GPSInfoIFD`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TiffCaptureExifFields {
    /// Camera manufacturer (`Make = 0x010F`), preferring `IFD0`.
    pub make: Option<String>,
    /// Camera model (`Model = 0x0110`), preferring `IFD0`.
    pub model: Option<String>,
    /// Lens model identifier (`LensModel = 0xA434`).
    pub lens: Option<String>,
    /// Exposure time rational `(numerator, denominator)` in seconds (`ExposureTime = 0x829A`).
    pub exposure_time: Option<(u32, u32)>,
    /// Aperture f-number rational (`FNumber = 0x829D` with `ApertureValue = 0x9202` APEX fallback).
    pub f_number: Option<(u32, u32)>,
    /// Widest lens aperture f-number rational decoded from `MaxApertureValue = 0x9205` (APEX).
    pub max_aperture_f_number: Option<(u32, u32)>,
    /// ISO speed (`ISOSpeedRatings = 0x8827` with `RecommendedExposureIndex = 0x8832` fallback).
    pub iso: Option<u32>,
    /// Physical focal length rational in millimeters (`FocalLength = 0x920A`).
    pub focal_length: Option<(u32, u32)>,
    /// 35mm-equivalent focal length in millimeters (`FocalLengthIn35mmFilm = 0xA405`).
    pub focal_length_35mm: Option<u16>,
    /// Exposure compensation rational in EV (`ExposureBiasValue = 0x9204`).
    pub exposure_bias: Option<(i32, i32)>,
    /// EXIF white balance mode (`WhiteBalance = 0xA403`: `0` = Auto, `1` = Manual).
    pub white_balance: Option<u16>,
    /// EXIF orientation code (`Orientation = 0x0112`, `1..=8`, `IFD0` only).
    pub orientation: Option<u16>,
    /// Local civil capture time (`DateTimeOriginal = 0x9003`).
    pub datetime_original: Option<String>,
    /// File modification timestamp from `IFD0` (`DateTime = 0x0132`).
    pub datetime: Option<String>,
    /// UTC offset of [`Self::datetime_original`] (`OffsetTimeOriginal = 0x9011`).
    pub offset_time_original: Option<String>,
    /// Fractional seconds of [`Self::datetime_original`] (`SubSecTimeOriginal = 0x9291`).
    pub subsec_time_original: Option<String>,
    /// Processing software string (`Software = 0x0131`), preferring `IFD0`.
    pub software: Option<String>,
    /// Decoded user comment text (`UserComment = 0x9286`).
    pub user_comment: Option<String>,
    /// EXIF color space identifier (`ColorSpace = 0xA001`: `1` = sRGB, `0xFFFF` = Uncalibrated).
    pub color_space: Option<u16>,
    /// Validated WGS-84 GPS coordinates from `GPSInfoIFD` (`0x8825`).
    pub gps: Option<ExifGps>,
    /// 32-bit `RecommendedExposureIndex` (`0x8832`) when explicitly recorded.
    #[serde(default)]
    pub recommended_exposure_index: Option<u32>,
    /// EXIF exposure program (`ExposureProgram = 0x8822`).
    #[serde(default)]
    pub exposure_program: Option<u16>,
    /// EXIF metering mode (`MeteringMode = 0x9207`).
    #[serde(default)]
    pub metering_mode: Option<u16>,
    /// EXIF flash state bitmask (`Flash = 0x9209`).
    #[serde(default)]
    pub flash: Option<u16>,
    /// EXIF valid image width (`PixelXDimension = 0xA002`).
    #[serde(default)]
    pub pixel_x_dimension: Option<u32>,
    /// EXIF valid image height (`PixelYDimension = 0xA003`).
    #[serde(default)]
    pub pixel_y_dimension: Option<u32>,
    /// EXIF exposure mode (`ExposureMode = 0xA402`: `0` = Auto, `1` = Manual, `2` = Bracket).
    #[serde(default)]
    pub exposure_mode: Option<u16>,
    /// EXIF digital zoom ratio (`DigitalZoomRatio = 0xA404`).
    #[serde(default)]
    pub digital_zoom_ratio: Option<(u32, u32)>,
    /// EXIF lens specification (`LensSpecification = 0xA432`, 4 rationals `[min_fl, max_fl, min_f, max_f]`).
    #[serde(default)]
    pub lens_specification: Option<[(u32, u32); 4]>,
    /// EXIF lens manufacturer (`LensMake = 0xA433`).
    #[serde(default)]
    pub lens_make: Option<String>,
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "value is explicitly range-checked <= u8::MAX"
)]
const fn u32_to_u8(val: u32) -> Option<u8> {
    if val <= u8::MAX as u32 {
        Some(val as u8)
    } else {
        None
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "value is explicitly range-checked <= u16::MAX"
)]
const fn u32_to_u16(val: u32) -> Option<u16> {
    if val <= u16::MAX as u32 {
        Some(val as u16)
    } else {
        None
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped positive f-number scaled by 100 in [1.0, u32::MAX] fits losslessly in u32"
)]
fn apex_ev_to_f_number_rational(apex_ev: f64) -> Option<(u32, u32)> {
    if !apex_ev.is_finite() || !(MIN_APEX_EV..=MAX_APEX_EV).contains(&apex_ev) {
        return None;
    }
    let scaled = ((0.5 * apex_ev).exp2() * f64::from(APERTURE_F_NUMBER_DENOMINATOR)).round();
    if !(1.0..=f64::from(u32::MAX)).contains(&scaled) {
        return None;
    }
    Some((scaled as u32, APERTURE_F_NUMBER_DENOMINATOR))
}

fn decode_utf16_comment(bytes: &[u8], big_endian: bool) -> Option<String> {
    let units: Vec<u16> = bytes
        .as_chunks::<BYTES_PER_SHORT>()
        .0
        .iter()
        .map(|&pair| {
            if big_endian {
                u16::from_be_bytes(pair)
            } else {
                u16::from_le_bytes(pair)
            }
        })
        .take_while(|&code| code != 0)
        .collect();
    let text = String::from_utf16_lossy(&units).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

fn decode_user_comment(value: &TiffTagValue, endian: TiffEndian) -> Option<String> {
    match value {
        TiffTagValue::Ascii(s) => (!s.is_empty()).then(|| s.clone()),
        TiffTagValue::Bytes(bytes) if bytes.len() >= USER_COMMENT_PREFIX_LEN => {
            let (prefix, body) = bytes.split_at(USER_COMMENT_PREFIX_LEN);
            if prefix == b"UNICODE\0" {
                if let Some(rest) = body.strip_prefix(&[0xFE, 0xFF]) {
                    return decode_utf16_comment(rest, true);
                }
                if let Some(rest) = body.strip_prefix(&[0xFF, 0xFE]) {
                    return decode_utf16_comment(rest, false);
                }
                if body.len().is_multiple_of(BYTES_PER_SHORT) && body.contains(&0) {
                    return decode_utf16_comment(body, endian == TiffEndian::Big);
                }
            }
            let payload = if matches!(
                prefix,
                b"ASCII\0\0\0" | b"UNICODE\0" | b"JIS\0\0\0\0\0" | [0, 0, 0, 0, 0, 0, 0, 0]
            ) {
                body
            } else {
                bytes.as_slice()
            };
            let end = payload
                .iter()
                .position(|&b| b == 0)
                .unwrap_or(payload.len());
            let text = String::from_utf8_lossy(&payload[..end]).trim().to_owned();
            (!text.is_empty()).then_some(text)
        }
        TiffTagValue::Bytes(bytes) => {
            let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            let text = String::from_utf8_lossy(&bytes[..end]).trim().to_owned();
            (!text.is_empty()).then_some(text)
        }
        _ => None,
    }
}

#[derive(Default)]
struct GpsAccum {
    lat_ref: Option<char>,
    lon_ref: Option<char>,
    lat_deg: Option<f64>,
    lon_deg: Option<f64>,
    alt_ref: u8,
    alt_m: Option<f64>,
}

impl GpsAccum {
    fn apply(&mut self, tag: &TiffParsedTag) {
        let first_char = |v: &TiffTagValue| match v {
            TiffTagValue::Ascii(s) => s.chars().next().map(|c| c.to_ascii_uppercase()),
            TiffTagValue::Bytes(b) => b.first().map(|&c| char::from(c).to_ascii_uppercase()),
            _ => None,
        };
        match tag.tag {
            TAG_GPS_LAT_REF => self.lat_ref = first_char(&tag.value).or(self.lat_ref),
            TAG_GPS_LON_REF => self.lon_ref = first_char(&tag.value).or(self.lon_ref),
            TAG_GPS_LAT => self.lat_deg = dms_to_degrees(&tag.value).or(self.lat_deg),
            TAG_GPS_LON => self.lon_deg = dms_to_degrees(&tag.value).or(self.lon_deg),
            TAG_GPS_ALT_REF => {
                if let Some(v) = tag.value.first_uint().and_then(u32_to_u8) {
                    self.alt_ref = v;
                }
            }
            TAG_GPS_ALT => self.alt_m = tag.value.first_f64().or(self.alt_m),
            _ => {}
        }
    }

    fn finish(self) -> Option<ExifGps> {
        let lat_abs = self.lat_deg?;
        let lon_abs = self.lon_deg?;
        let lat = if self.lat_ref == Some('S') {
            -lat_abs
        } else {
            lat_abs
        };
        let lon = if self.lon_ref == Some('W') {
            -lon_abs
        } else {
            lon_abs
        };
        if !(-MAX_LATITUDE_DEG..=MAX_LATITUDE_DEG).contains(&lat)
            || !(-MAX_LONGITUDE_DEG..=MAX_LONGITUDE_DEG).contains(&lon)
        {
            return None;
        }
        let altitude_m = self.alt_m.filter(|v| v.is_finite()).map(|a| {
            if self.alt_ref == GPS_ALTITUDE_BELOW_SEA_LEVEL {
                -a.abs()
            } else {
                a
            }
        });
        Some(ExifGps {
            latitude_deg: lat,
            longitude_deg: lon,
            altitude_m,
        })
    }
}

fn dms_to_degrees(value: &TiffTagValue) -> Option<f64> {
    let TiffTagValue::Rationals(rats) = value else {
        return None;
    };
    let &[(dn, dd), (mn, md), (sn, sd)] = rats.get(..3)? else {
        return None;
    };
    if dd == 0 || md == 0 || sd == 0 {
        return None;
    }
    let deg = f64::from(dn) / f64::from(dd)
        + (f64::from(mn) / f64::from(md)) / MINUTES_PER_DEGREE
        + (f64::from(sn) / f64::from(sd)) / SECONDS_PER_DEGREE;
    (deg.is_finite() && deg >= 0.0).then_some(deg)
}

#[derive(Default)]
struct CaptureExifAccum {
    fields: TiffCaptureExifFields,
    apex_f_number: Option<(u32, u32)>,
    raw_apex_f_number: Option<f64>,
    raw_apex_shutter_s: Option<f64>,
    iso_speed: Option<u32>,
    rei_iso: Option<u32>,
    gps: GpsAccum,
}

pub(crate) struct CaptureExifWithApex {
    pub(crate) fields: TiffCaptureExifFields,
    pub(crate) has_explicit_f_number: bool,
    pub(crate) raw_apex_f_number: Option<f64>,
    pub(crate) raw_apex_shutter_s: Option<f64>,
}

fn non_empty_ascii(value: &TiffTagValue) -> Option<String> {
    value.as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}

impl CaptureExifAccum {
    fn apply_identity_and_time(&mut self, entry: &TiffParsedTag, endian: TiffEndian) {
        match entry.tag {
            TAG_MAKE if self.fields.make.is_none() => {
                self.fields.make = non_empty_ascii(&entry.value);
            }
            TAG_MODEL if self.fields.model.is_none() => {
                self.fields.model = non_empty_ascii(&entry.value);
            }
            TAG_SOFTWARE if self.fields.software.is_none() => {
                self.fields.software = non_empty_ascii(&entry.value);
            }
            TAG_ORIENTATION
                if entry.scope == TiffIfdScope::Ifd0 && self.fields.orientation.is_none() =>
            {
                self.fields.orientation = entry
                    .value
                    .first_uint()
                    .and_then(u32_to_u16)
                    .filter(|v| (MIN_ORIENTATION..=MAX_ORIENTATION).contains(v));
            }
            TAG_DATE_TIME if self.fields.datetime.is_none() => {
                self.fields.datetime = non_empty_ascii(&entry.value);
            }
            TAG_LENS_MAKE => {
                self.fields.lens_make =
                    non_empty_ascii(&entry.value).or(self.fields.lens_make.take());
            }
            TAG_LENS_MODEL => {
                self.fields.lens = non_empty_ascii(&entry.value).or(self.fields.lens.take());
            }
            TAG_DATE_TIME_ORIGINAL => {
                self.fields.datetime_original =
                    non_empty_ascii(&entry.value).or(self.fields.datetime_original.take());
            }
            TAG_OFFSET_TIME_ORIGINAL => {
                self.fields.offset_time_original =
                    non_empty_ascii(&entry.value).or(self.fields.offset_time_original.take());
            }
            TAG_SUB_SEC_TIME_ORIGINAL => {
                self.fields.subsec_time_original =
                    non_empty_ascii(&entry.value).or(self.fields.subsec_time_original.take());
            }
            TAG_USER_COMMENT => {
                self.fields.user_comment =
                    decode_user_comment(&entry.value, endian).or(self.fields.user_comment.take());
            }
            _ => {}
        }
    }

    fn apply_exposure_tags(&mut self, entry: &TiffParsedTag) {
        match entry.tag {
            TAG_EXPOSURE_TIME => {
                self.fields.exposure_time = entry
                    .value
                    .first_rational()
                    .filter(|&(_, d)| d > 0)
                    .or(self.fields.exposure_time);
            }
            TAG_F_NUMBER => {
                self.fields.f_number = entry
                    .value
                    .first_rational()
                    .filter(|&(n, d)| n > 0 && d > 0)
                    .or(self.fields.f_number);
            }
            TAG_SHUTTER_SPEED_VALUE => {
                if let Some(tv) = entry.value.first_f64() {
                    let s = (-tv).exp2();
                    if s.is_finite() && s > 0.0 {
                        self.raw_apex_shutter_s = Some(s);
                    }
                }
            }
            TAG_APERTURE_VALUE => {
                if let Some(av) = entry.value.first_f64() {
                    let f = (av * 0.5).exp2();
                    if f.is_finite() && f > 0.0 {
                        self.raw_apex_f_number = Some(f);
                    }
                    self.apex_f_number = apex_ev_to_f_number_rational(av).or(self.apex_f_number);
                }
            }
            TAG_MAX_APERTURE_VALUE => {
                self.fields.max_aperture_f_number = entry
                    .value
                    .first_f64()
                    .and_then(apex_ev_to_f_number_rational)
                    .or(self.fields.max_aperture_f_number);
            }
            TAG_EXPOSURE_PROGRAM => {
                self.fields.exposure_program = entry
                    .value
                    .first_uint()
                    .and_then(u32_to_u16)
                    .or(self.fields.exposure_program);
            }
            TAG_ISO_SPEED_RATINGS => {
                self.iso_speed = entry
                    .value
                    .first_uint()
                    .filter(|&v| v > 0)
                    .or(self.iso_speed);
            }
            TAG_RECOMMENDED_EXPOSURE_INDEX => {
                self.rei_iso = entry.value.first_uint().filter(|&v| v > 0).or(self.rei_iso);
                self.fields.recommended_exposure_index = self.rei_iso;
            }
            TAG_METERING_MODE => {
                self.fields.metering_mode = entry
                    .value
                    .first_uint()
                    .and_then(u32_to_u16)
                    .or(self.fields.metering_mode);
            }
            TAG_FLASH => {
                self.fields.flash = entry
                    .value
                    .first_uint()
                    .and_then(u32_to_u16)
                    .or(self.fields.flash);
            }
            TAG_EXPOSURE_MODE => {
                self.fields.exposure_mode = entry
                    .value
                    .first_uint()
                    .and_then(u32_to_u16)
                    .or(self.fields.exposure_mode);
            }
            TAG_EXPOSURE_BIAS => {
                self.fields.exposure_bias = entry
                    .value
                    .first_srational()
                    .filter(|&(_, d)| d != 0)
                    .or(self.fields.exposure_bias);
            }
            TAG_WHITE_BALANCE => {
                self.fields.white_balance = entry
                    .value
                    .first_uint()
                    .and_then(u32_to_u16)
                    .or(self.fields.white_balance);
            }
            _ => {}
        }
    }

    fn apply_optics_and_geometry_tags(&mut self, entry: &TiffParsedTag) {
        match entry.tag {
            TAG_FOCAL_LENGTH => {
                self.fields.focal_length = entry
                    .value
                    .first_rational()
                    .filter(|&(n, d)| n > 0 && d > 0)
                    .or(self.fields.focal_length);
            }
            TAG_PIXEL_X_DIMENSION => {
                self.fields.pixel_x_dimension = entry
                    .value
                    .first_uint()
                    .filter(|&v| v > 0)
                    .or(self.fields.pixel_x_dimension);
            }
            TAG_PIXEL_Y_DIMENSION => {
                self.fields.pixel_y_dimension = entry
                    .value
                    .first_uint()
                    .filter(|&v| v > 0)
                    .or(self.fields.pixel_y_dimension);
            }
            TAG_DIGITAL_ZOOM_RATIO => {
                self.fields.digital_zoom_ratio = entry
                    .value
                    .first_rational()
                    .filter(|&(n, d)| n > 0 && d > 0)
                    .or(self.fields.digital_zoom_ratio);
            }
            TAG_LENS_SPECIFICATION => {
                if let TiffTagValue::Rationals(ref rats) = entry.value
                    && let Some(&spec) = rats.first_chunk::<4>()
                    && spec.iter().all(|&(_, d)| d > 0)
                {
                    self.fields.lens_specification = Some(spec);
                }
            }
            TAG_FOCAL_LENGTH_35MM => {
                self.fields.focal_length_35mm = entry
                    .value
                    .first_uint()
                    .filter(|&v| v > 0)
                    .and_then(u32_to_u16)
                    .or(self.fields.focal_length_35mm);
            }
            TAG_COLOR_SPACE => {
                self.fields.color_space = entry
                    .value
                    .first_uint()
                    .and_then(u32_to_u16)
                    .or(self.fields.color_space);
            }
            _ => {}
        }
    }

    fn apply(&mut self, entry: &TiffParsedTag, endian: TiffEndian) {
        if entry.scope == TiffIfdScope::GpsIfd {
            self.gps.apply(entry);
            return;
        }
        self.apply_identity_and_time(entry, endian);
        self.apply_exposure_tags(entry);
        self.apply_optics_and_geometry_tags(entry);
    }

    fn finish(mut self) -> CaptureExifWithApex {
        let has_explicit_f_number = self.fields.f_number.is_some();
        self.fields.f_number = self.fields.f_number.or(self.apex_f_number);
        self.fields.iso = match self.iso_speed {
            Some(v) if v < u32::from(u16::MAX) => Some(v),
            other => self.rei_iso.or(other),
        };
        self.fields.gps = self.gps.finish();
        CaptureExifWithApex {
            fields: self.fields,
            has_explicit_f_number,
            raw_apex_f_number: self.raw_apex_f_number,
            raw_apex_shutter_s: self.raw_apex_shutter_s,
        }
    }
}

pub(crate) fn parse_tiff_capture_exif_with_apex(
    tiff_bytes: &[u8],
) -> Result<CaptureExifWithApex, ImgMetaError> {
    let endian = TiffEndian::detect(tiff_bytes)?;
    let tags = parse_tiff_ifd_tags(tiff_bytes)?;
    let mut acc = CaptureExifAccum::default();
    for entry in &tags {
        acc.apply(entry, endian);
    }
    Ok(acc.finish())
}

/// Parses structured camera capture EXIF fields from a raw Little- or Big-Endian TIFF payload
/// (`IFD0`, `SubIFDs`, `ExifIFD`, and `GPSInfoIFD`).
///
/// # Errors
///
/// Returns [`ImgMetaError::UnsupportedFeature`] for `BigTIFF`, and
/// [`ImgMetaError::MalformedContainer`] when the TIFF header, `IFD0` offset, or `IFD0` entry
/// table is invalid or truncated.
pub fn parse_tiff_capture_exif_fields(
    tiff_bytes: &[u8],
) -> Result<TiffCaptureExifFields, ImgMetaError> {
    parse_tiff_capture_exif_with_apex(tiff_bytes).map(|parsed| parsed.fields)
}

/// Extracts the raw zero-copy byte payload of a byte/ASCII/undefined `IFD0` tag (such as `XMP =
/// 0x02BC`) up to `max_bytes`, returning `Ok(None)` if the tag is absent or out of bounds.
///
/// # Errors
///
/// Returns [`ImgMetaError::UnsupportedFeature`] for `BigTIFF`, [`ImgMetaError::PayloadLimit`]
/// when the tag's declared length exceeds `max_bytes`, and [`ImgMetaError::MalformedContainer`]
/// when the TIFF header or `IFD0` table is invalid or truncated.
pub fn extract_tiff_ifd0_tag_bytes(
    tiff_bytes: &[u8],
    target_tag: u16,
    max_bytes: usize,
) -> Result<Option<&[u8]>, ImgMetaError> {
    let (endian, ifd0) = validate_ifd0(tiff_bytes)?;
    let entry_count = endian
        .read_u16(tiff_bytes, ifd0)
        .map_or(0, |n| usize::from(n).min(MAX_TIFF_IFD_ENTRIES));
    for i in 0..entry_count {
        let Some((tag, type_id, count, val_bytes)) = read_ifd_entry(tiff_bytes, endian, ifd0, i)
        else {
            break;
        };
        let is_byte_like = matches!(
            type_id,
            TIFF_TYPE_BYTE | TIFF_TYPE_ASCII | TIFF_TYPE_UNDEFINED
        );
        if tag != target_tag || !is_byte_like || count == 0 {
            continue;
        }
        let len = count as usize;
        if len > max_bytes {
            return Err(ImgMetaError::PayloadLimit(format!(
                "TIFF IFD0 tag 0x{target_tag:04X} length {len} exceeds maximum {max_bytes} bytes"
            )));
        }
        let slice = read_tiff_value_slice(tiff_bytes, endian, val_bytes, len, len);
        if !slice.is_empty() {
            return Ok(Some(slice));
        }
    }
    Ok(None)
}
