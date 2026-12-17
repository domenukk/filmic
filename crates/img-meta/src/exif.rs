//! Multi-container EXIF/TIFF/SubIFD/GPS binary parser (`JPEG`, `WebP`, `JPEG XL` + `brob`, `PNG`,
//! and Little/Big-Endian `TIFF`/`DNG`) delegating TIFF IFD extraction to
//! [`crate::tiff_capture_exif`].

use std::borrow::Cow;
#[cfg(feature = "jxl")]
use std::io::Read;

use serde::{Deserialize, Serialize};

use crate::{
    error::ImgMetaError,
    tiff_capture_exif::{CaptureExifWithApex, parse_tiff_capture_exif_with_apex},
    tiff_tags::TiffEndian,
    timestamp::ExifTimestamp,
};

const EXIF_HEADER: &[u8; 6] = b"Exif\0\0";
const BIGTIFF_LE: &[u8; 4] = b"II+\0";
const BIGTIFF_BE: &[u8; 4] = b"MM\0+";
const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const JXL_CONTAINER_SIG: [u8; 12] = [
    0x00, 0x00, 0x00, 0x0C, b'J', b'X', b'L', b' ', 0x0D, 0x0A, 0x87, 0x0A,
];
#[cfg(feature = "jxl")]
const MAX_BROTLI_EXIF_BYTES: usize = 4 * 1024 * 1024;

/// Validated WGS-84 geographic coordinates parsed from an EXIF `GPSInfoIFD`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ExifGps {
    /// Signed latitude in degrees (`[-90.0, +90.0]`, South negative).
    pub latitude_deg: f64,
    /// Signed longitude in degrees (`[-180.0, +180.0]`, West negative).
    pub longitude_deg: f64,
    /// Optional altitude in meters relative to sea level (below sea level negative).
    pub altitude_m: Option<f64>,
}

/// Camera, optical, exposure, timestamp, and GPS EXIF fields physically present in an image.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ParsedExif {
    /// Camera manufacturer (`Make = 0x010F`), trimmed and non-empty.
    pub make: Option<String>,
    /// Camera model (`Model = 0x0110`), trimmed and non-empty.
    pub model: Option<String>,
    /// Lens model (`LensModel = 0xA434`), trimmed and non-empty.
    pub lens_model: Option<String>,
    /// EXIF `Orientation` (`1..=8`) when present in `IFD0`.
    pub orientation: Option<u16>,
    /// Aperture f-number (`FNumber = 0x829D` with `ApertureValue = 0x9202` `2^(Av/2)` fallback).
    pub aperture_f_number: Option<f64>,
    /// Positive ISO speed (`ISOSpeedRatings = 0x8827` with `RecommendedExposureIndex = 0x8832` fallback).
    pub iso: Option<u32>,
    /// Exposure duration in seconds (`ExposureTime = 0x829A` with `ShutterSpeedValue` `2^(-Tv)` fallback).
    pub shutter_speed_s: Option<f64>,
    /// Physical focal length in millimeters (`FocalLength = 0x920A`).
    pub focal_length_mm: Option<f64>,
    /// 35mm-equivalent focal length in millimeters (`FocalLengthIn35mmFilm = 0xA405`).
    pub focal_length_35mm_equiv: Option<f64>,
    /// Effective focal length preferring `focal_length_35mm_equiv` over `focal_length_mm`.
    pub effective_focal_length_mm: Option<f64>,
    /// Civil capture timestamp (`DateTimeOriginal` / `DateTime` + offset + subseconds).
    pub timestamp: Option<ExifTimestamp>,
    /// Geographic coordinates from `GPSInfoIFD`.
    pub gps: Option<ExifGps>,
}

pub(crate) fn is_bigtiff_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(BIGTIFF_LE) || bytes.starts_with(BIGTIFF_BE)
}

fn strip_exif_prefix(slice: &[u8]) -> &[u8] {
    slice.strip_prefix(EXIF_HEADER).unwrap_or(slice)
}

fn is_classic_tiff_header(bytes: &[u8]) -> bool {
    TiffEndian::detect(bytes).is_ok()
}

/// Extracts the raw TIFF header slice (`II*\0...` or `MM\0*...`) from any supported container
/// (`TIFF`/`DNG`, `JPEG` `APP1`, `PNG` `eXIf`, `WebP` `EXIF`, or `JPEG XL` `Exif`/`brob`),
/// returning a typed [`ImgMetaError`] when missing, malformed, over-limit, or unsupported.
///
/// # Errors
///
/// Returns [`ImgMetaError::UnsupportedFeature`] for `BigTIFF` (`II+\0` / `MM\0+`) or Brotli-compressed
/// JPEG XL `brob` EXIF boxes when the `jxl` feature is disabled, [`ImgMetaError::PayloadLimit`]
/// when a decompressed `brob` EXIF payload exceeds 4 MiB, and [`ImgMetaError::MalformedContainer`]
/// when no valid EXIF TIFF payload is present or the container layout is malformed.
pub fn try_extract_container_exif_tiff(bytes: &[u8]) -> Result<Cow<'_, [u8]>, ImgMetaError> {
    if is_bigtiff_magic(bytes) {
        return Err(ImgMetaError::UnsupportedFeature(
            "BigTIFF (64-bit TIFF version 43) EXIF is not supported".to_owned(),
        ));
    }
    if is_classic_tiff_header(bytes) {
        return Ok(Cow::Borrowed(bytes));
    }
    if let Some(s) = extract_jpeg_exif(bytes)
        .or_else(|| extract_png_exif(bytes))
        .or_else(|| extract_webp_exif(bytes))
    {
        return Ok(Cow::Borrowed(s));
    }
    if bytes.starts_with(&JXL_CONTAINER_SIG) {
        return try_extract_jxl_exif(bytes);
    }
    Err(ImgMetaError::MalformedContainer(
        "container does not contain a valid EXIF TIFF payload".to_owned(),
    ))
}

/// Extracts the raw TIFF header slice (`II*\0...` or `MM\0*...`) from any supported container
/// (`TIFF`/`DNG`, `JPEG` `APP1`, `PNG` `eXIf`, `WebP` `EXIF`, or `JPEG XL` `Exif`/`brob`),
/// returning `None` when absent or malformed (use [`try_extract_container_exif_tiff`] for typed errors).
#[must_use]
pub fn extract_container_exif_tiff(bytes: &[u8]) -> Option<Cow<'_, [u8]>> {
    try_extract_container_exif_tiff(bytes).ok()
}

fn extract_jpeg_exif(bytes: &[u8]) -> Option<&[u8]> {
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut pos = 2_usize;
    while pos + 4 <= bytes.len() {
        if bytes[pos] != 0xFF {
            pos += 1;
            continue;
        }
        while pos < bytes.len() && bytes[pos] == 0xFF {
            pos += 1;
        }
        let &marker = bytes.get(pos)?;
        pos += 1;
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        if marker == 0x00 || (0xD0..=0xD7).contains(&marker) {
            continue;
        }
        let seg_b = bytes.get(pos..pos + 2)?;
        let seg_len = usize::from(u16::from_be_bytes([seg_b[0], seg_b[1]]));
        if seg_len < 2 || pos + seg_len > bytes.len() {
            break;
        }
        let payload = &bytes[pos + 2..pos + seg_len];
        if marker == 0xE1
            && let Some(tiff) = payload.strip_prefix(EXIF_HEADER)
            && is_classic_tiff_header(tiff)
        {
            return Some(tiff);
        }
        pos += seg_len;
    }
    None
}

fn extract_png_exif(bytes: &[u8]) -> Option<&[u8]> {
    if !bytes.starts_with(PNG_MAGIC) {
        return None;
    }
    let mut pos = PNG_MAGIC.len();
    while pos.checked_add(12)? <= bytes.len() {
        let len_b = bytes.get(pos..pos + 4)?;
        let len = u32::from_be_bytes([len_b[0], len_b[1], len_b[2], len_b[3]]) as usize;
        let kind = bytes.get(pos + 4..pos + 8)?;
        let data_start = pos + 8;
        let data_end = data_start.checked_add(len)?;
        if data_end.checked_add(4)? > bytes.len() {
            break;
        }
        if kind == b"eXIf" {
            let tiff = strip_exif_prefix(&bytes[data_start..data_end]);
            if is_classic_tiff_header(tiff) {
                return Some(tiff);
            }
        }
        pos = data_end + 4;
    }
    None
}

fn extract_webp_exif(bytes: &[u8]) -> Option<&[u8]> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return None;
    }
    let mut pos = 12_usize;
    while pos.checked_add(8)? <= bytes.len() {
        let kind = bytes.get(pos..pos + 4)?;
        let len_b = bytes.get(pos + 4..pos + 8)?;
        let len = u32::from_le_bytes([len_b[0], len_b[1], len_b[2], len_b[3]]) as usize;
        let data_start = pos + 8;
        let data_end = data_start.checked_add(len)?;
        if data_end > bytes.len() {
            break;
        }
        if kind == b"EXIF" {
            let tiff = strip_exif_prefix(&bytes[data_start..data_end]);
            if is_classic_tiff_header(tiff) {
                return Some(tiff);
            }
        }
        pos = data_end.saturating_add(len & 1);
    }
    None
}

#[cfg(feature = "jxl")]
fn decode_jxl_brob_exif(compressed: &[u8]) -> Result<Cow<'static, [u8]>, ImgMetaError> {
    let mut decoded = Vec::new();
    let mut reader = brotli_decompressor::Decompressor::new(compressed, 4096);
    (&mut reader)
        .take((MAX_BROTLI_EXIF_BYTES as u64) + 1)
        .read_to_end(&mut decoded)
        .map_err(|err| {
            ImgMetaError::MalformedContainer(format!(
                "failed to decompress JPEG XL brob EXIF payload: {err}"
            ))
        })?;
    if decoded.len() > MAX_BROTLI_EXIF_BYTES {
        return Err(ImgMetaError::PayloadLimit(format!(
            "decompressed JPEG XL brob EXIF exceeds maximum {MAX_BROTLI_EXIF_BYTES} bytes"
        )));
    }
    let slice = parse_jxl_exif_box_payload(&decoded).ok_or_else(|| {
        ImgMetaError::MalformedContainer(
            "decompressed JPEG XL brob EXIF does not contain a valid TIFF header".to_owned(),
        )
    })?;
    Ok(Cow::Owned(slice.to_vec()))
}

#[cfg(not(feature = "jxl"))]
fn decode_jxl_brob_exif(_compressed: &[u8]) -> Result<Cow<'static, [u8]>, ImgMetaError> {
    Err(ImgMetaError::UnsupportedFeature(
        "JPEG XL brob EXIF decompression requires the `jxl` feature".to_owned(),
    ))
}

fn try_extract_jxl_exif(bytes: &[u8]) -> Result<Cow<'_, [u8]>, ImgMetaError> {
    let mut pos = 0_usize;
    while pos.checked_add(8).is_some_and(|end| end <= bytes.len()) {
        let Some(hdr) = bytes.get(pos..pos + 8) else {
            break;
        };
        let raw_size = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);
        let kind = &hdr[4..8];
        let (hdr_len, box_end) = if raw_size == 1 {
            let ext = bytes.get(pos + 8..pos + 16).ok_or_else(|| {
                ImgMetaError::MalformedContainer("truncated JPEG XL extended box header".to_owned())
            })?;
            let sz = usize::try_from(u64::from_be_bytes([
                ext[0], ext[1], ext[2], ext[3], ext[4], ext[5], ext[6], ext[7],
            ]))
            .map_err(|_| {
                ImgMetaError::MalformedContainer("JPEG XL extended box size overflow".to_owned())
            })?;
            let end = pos.checked_add(sz).ok_or_else(|| {
                ImgMetaError::MalformedContainer("JPEG XL box end offset overflow".to_owned())
            })?;
            (16_usize, end)
        } else if raw_size == 0 {
            (8_usize, bytes.len())
        } else {
            let sz = raw_size as usize;
            if sz < 8 {
                return Err(ImgMetaError::MalformedContainer(format!(
                    "invalid JPEG XL box size {sz}"
                )));
            }
            let end = pos.checked_add(sz).ok_or_else(|| {
                ImgMetaError::MalformedContainer("JPEG XL box end offset overflow".to_owned())
            })?;
            (8_usize, end)
        };
        if box_end > bytes.len() || pos + hdr_len > box_end {
            return Err(ImgMetaError::MalformedContainer(
                "truncated JPEG XL box payload".to_owned(),
            ));
        }
        let payload = &bytes[pos + hdr_len..box_end];
        if kind == b"Exif" {
            let slice = parse_jxl_exif_box_payload(payload).ok_or_else(|| {
                ImgMetaError::MalformedContainer("malformed JPEG XL Exif box payload".to_owned())
            })?;
            return Ok(Cow::Borrowed(slice));
        }
        if kind == b"brob" && payload.len() > 4 && &payload[0..4] == b"Exif" {
            return decode_jxl_brob_exif(&payload[4..]);
        }
        pos = box_end;
    }
    Err(ImgMetaError::MalformedContainer(
        "JPEG XL container does not contain a valid EXIF box".to_owned(),
    ))
}

fn parse_jxl_exif_box_payload(payload: &[u8]) -> Option<&[u8]> {
    if payload.len() < 12 {
        return None;
    }
    let tiff_off = u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]) as usize;
    let start = 4_usize.checked_add(tiff_off)?;
    let candidate = strip_exif_prefix(payload.get(start..)?);
    is_classic_tiff_header(candidate).then_some(candidate)
}

fn positive_rational_f64((num, den): (u32, u32)) -> Option<f64> {
    if num == 0 || den == 0 {
        return None;
    }
    let v = f64::from(num) / f64::from(den);
    (v.is_finite() && v > 0.0).then_some(v)
}

fn parsed_exif_from_capture(parsed: CaptureExifWithApex) -> ParsedExif {
    let CaptureExifWithApex {
        fields,
        has_explicit_f_number,
        raw_apex_f_number,
        raw_apex_shutter_s,
    } = parsed;
    let aperture_f_number = if has_explicit_f_number {
        fields.f_number.and_then(positive_rational_f64)
    } else {
        raw_apex_f_number.or_else(|| fields.f_number.and_then(positive_rational_f64))
    };
    let shutter_speed_s = fields
        .exposure_time
        .and_then(positive_rational_f64)
        .or(raw_apex_shutter_s);
    let focal_length_mm = fields.focal_length.and_then(positive_rational_f64);
    let focal_length_35mm_equiv = fields.focal_length_35mm.filter(|&v| v > 0).map(f64::from);
    let effective_focal_length_mm = focal_length_35mm_equiv
        .filter(|&v| v > 0.0)
        .or_else(|| focal_length_mm.filter(|&v| v > 0.0));
    let timestamp = fields
        .datetime_original
        .as_deref()
        .or(fields.datetime.as_deref())
        .and_then(|dt| {
            ExifTimestamp::parse_exif_fields(
                dt,
                fields.offset_time_original.as_deref(),
                fields.subsec_time_original.as_deref(),
            )
        });
    ParsedExif {
        make: fields.make,
        model: fields.model,
        lens_model: fields.lens,
        orientation: fields.orientation,
        aperture_f_number,
        iso: fields.iso,
        shutter_speed_s,
        focal_length_mm,
        focal_length_35mm_equiv,
        effective_focal_length_mm,
        timestamp,
        gps: fields.gps,
    }
}

/// Parses and validates a raw TIFF/EXIF payload (`II*\0...` or `MM\0*...`), returning a typed
/// [`ImgMetaError`] when the TIFF header or `IFD0` directory table is unsupported or truncated.
///
/// # Errors
///
/// Returns [`ImgMetaError::UnsupportedFeature`] for `BigTIFF` (`II+\0` / `MM\0+`), and
/// [`ImgMetaError::MalformedContainer`] when the TIFF header magic, `IFD0` offset, or `IFD0`
/// entry table is invalid or truncated.
pub fn try_parse_tiff_exif(tiff: &[u8]) -> Result<ParsedExif, ImgMetaError> {
    parse_tiff_capture_exif_with_apex(tiff).map(parsed_exif_from_capture)
}

/// Parses [`ParsedExif`] from any supported container (`JPEG`, `WebP`, `JPEG XL`, `PNG`, or
/// Little/Big-Endian `TIFF`/`DNG`) without decoding image pixels.
#[must_use]
pub fn inspect_exif(bytes: &[u8]) -> ParsedExif {
    let Some(tiff_cow) = extract_container_exif_tiff(bytes) else {
        return ParsedExif::default();
    };
    match try_parse_tiff_exif(tiff_cow.as_ref()) {
        Ok(parsed) => parsed,
        Err(err) => {
            log::debug!("inspect_exif: ignoring malformed TIFF/EXIF payload: {err}");
            ParsedExif::default()
        }
    }
}
