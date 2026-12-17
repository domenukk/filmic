//! Standards-compliant JPEG APP1 EXIF (`Exif\0\0`) and APP1 XMP (`http://ns.adobe.com/xap/1.0/\0`)
//! recipe embedding and extraction (`S6`).
//!
//! Embeds camera acquisition metadata (`Make`, `Model`, `Orientation = 1`, `ExposureTime`,
//! `ISOSpeedRatings`, `FocalLength`, `FocalLengthIn35mmFilm`, `LensModel`) alongside the full
//! `.filmic` [`FilmRecipe`] in an Adobe XMP packet right after the JPEG SOI (`0xFFD8`) marker,
//! and extracts/validates the recipe from shared Filmic JPEG or DNG files.

use serde::{Deserialize, Serialize};

use super::{
    error::{CaptureError, CaptureErrorKind},
    gps::GpsCoordinates,
};
#[cfg(test)]
use crate::constants::TIFF_LE_HEADER;
use crate::{constants::JPEG_SOI_MARKER, presets::FilmStockId, recipe::FilmRecipe};

mod ifd_writer;
pub mod location_strip;
mod parser;
pub mod restamp;
pub mod timestamp;
pub mod webp;
mod xmp_writer;

pub use ifd_writer::{build_exif_tiff_body, build_exif_tiff_body_for_color_space};
pub use location_strip::{strip_photo_location_bytes, strip_xmp_location_metadata};
pub use parser::{
    CustomLutXmpIdentity, extract_capture_timestamp_from_photo,
    extract_custom_lut_identity_from_photo_xmp, extract_gps_from_photo_xmp,
    extract_recipe_from_photo_xmp, extract_source_photo_exif, extract_tiff_ifd0_xmp_slice,
    extract_user_caption_from_photo_xmp, import_recipe_from_photo_file,
    overlay_source_bytes_capture_exif, overlay_tiff_capture_exif, parse_jpeg_exif_metadata,
    parse_tiff_exif_metadata,
};
pub use restamp::{
    embed_jpeg_exif_and_xmp_with_timestamp, parse_civil_capture_timestamp_input,
    parse_gps_coordinate_input, re_stamp_dng_xmp_bytes, re_stamp_encoded_photo_bytes,
};
pub use timestamp::{CaptureTimestamp, format_fmc_capture_stem};
pub use xmp_writer::{
    build_recipe_xmp_packet, build_recipe_xmp_packet_with_gps,
    build_recipe_xmp_packet_with_metadata,
};

pub use crate::pipeline::dng::{embed_or_update_dng_xmp, embed_or_update_dng_xmp_in_place};

/// JPEG marker prefix byte (`0xFF`).
const JPEG_MARKER_PREFIX: u8 = 0xFF;

/// JPEG byte-stuffed zero (`0x00`), never a segment marker.
const JPEG_STUFFED_ZERO: u8 = 0x00;

/// JPEG standalone Temporary marker (`0xFF, 0x01`) with no length payload.
const JPEG_TEM_MARKER: u8 = 0x01;

/// First JPEG standalone Restart marker (`RST0 = 0xD0`, through `SOI = 0xD8`).
const JPEG_RST0_MARKER: u8 = 0xD0;

/// JPEG Start-Of-Image marker code (`0xD8`).
const JPEG_SOI_CODE: u8 = 0xD8;

/// JPEG APP1 marker (`0xFF, 0xE1`) used for both EXIF and XMP metadata segments.
pub const JPEG_APP1_MARKER: [u8; 2] = [0xFF, 0xE1];

/// JPEG Start-Of-Scan marker (`0xFF, 0xDA`).
const JPEG_SOS_MARKER: u8 = 0xDA;

/// JPEG End-Of-Image marker (`0xFF, 0xD9`).
const JPEG_EOI_MARKER: u8 = 0xD9;

/// Maximum accepted byte length (`4 MiB`) of a TIFF/DNG IFD0 `TAG_XMP` (`0x02BC`) packet,
/// shared across both the lossless DNG XMP writer and the IFD0 XMP reader.
pub const MAX_TIFF_XMP_TAG_BYTES: usize = 4 * 1024 * 1024;

/// Standard 6-byte APP1 EXIF header (`"Exif\0\0"`).
pub const EXIF_APP1_HEADER: &[u8; 6] = b"Exif\0\0";

pub use crate::constants::{XMP_APP1_HEADER, XMP_EXT_APP1_HEADER};

/// TIFF IFD0 tag for camera manufacturer (`Make = 0x010F`).
pub const TAG_MAKE: u16 = 0x010F;
/// TIFF IFD0 tag for camera model (`Model = 0x0110`).
pub const TAG_MODEL: u16 = 0x0110;
/// TIFF IFD0 tag for image orientation (`Orientation = 0x0112`).
pub const TAG_ORIENTATION: u16 = 0x0112;
/// TIFF IFD0 tag for processing software (`Software = 0x0131`).
pub const TAG_SOFTWARE: u16 = 0x0131;
/// TIFF IFD0 tag for the file modification time in local civil time (`DateTime = 0x0132`).
pub const TAG_DATE_TIME: u16 = 0x0132;
/// TIFF/DNG IFD0 tag for embedded Adobe XMP packet (`XMP = 0x02BC`, `TYPE_BYTE = 1`).
pub const TAG_XMP: u16 = 0x02BC;
/// TIFF IFD0 tag pointing to the Exif `SubIFD` (`ExifIFDPointer = 0x8769`).
pub const TAG_EXIF_IFD_POINTER: u16 = 0x8769;

/// Canonical brand-free default EXIF `Make` / `Model` / `Software` string (`"Filmic"`).
pub const DEFAULT_EXIF_IDENTITY: &str = "Filmic";

/// Canonical Adobe `x:xmptk` toolkit attribute written on `<x:xmpmeta>` elements.
pub const FILMIC_XMP_TOOLKIT: &str = "Filmic 1.0";

/// Canonical unified Filmic XMP namespace URI shared across photo and video containers.
pub const FILMIC_XMP_NAMESPACE: &str = "https://filmic.camera/ns/1.0/";

/// Legacy Filmic photo XMP namespace URI still accepted by the reader for backwards compatibility.
pub const FILMIC_XMP_LEGACY_NAMESPACE: &str = "https://filmic.app/ns/recipe/1.0/";

/// Exif `SubIFD` tag for exposure time in seconds (`ExposureTime = 0x829A`).
pub const TAG_EXPOSURE_TIME: u16 = 0x829A;
/// Exif `SubIFD` tag for aperture f-number (`FNumber = 0x829D`).
pub const TAG_F_NUMBER: u16 = 0x829D;
/// Exif `SubIFD` tag for exposure program (`ExposureProgram = 0x8822`).
pub const TAG_EXPOSURE_PROGRAM: u16 = 0x8822;
/// Exif `SubIFD` tag for ISO speed rating (`ISOSpeedRatings = 0x8827`).
pub const TAG_ISO_SPEED_RATINGS: u16 = 0x8827;
/// Exif 2.3 `SubIFD` tag for sensitivity type (`SensitivityType = 0x8830`).
pub const TAG_SENSITIVITY_TYPE: u16 = 0x8830;
/// Exif 2.3 `SubIFD` tag for 32-bit ISO (`RecommendedExposureIndex = 0x8832`).
pub const TAG_RECOMMENDED_EXPOSURE_INDEX: u16 = 0x8832;
/// Exif `SubIFD` tag for the Exif version (`ExifVersion = 0x9000`, `UNDEFINED[4]`).
pub const TAG_EXIF_VERSION: u16 = 0x9000;
/// Exif `SubIFD` tag for the local civil capture time (`DateTimeOriginal = 0x9003`).
pub const TAG_DATE_TIME_ORIGINAL: u16 = 0x9003;
/// Exif `SubIFD` tag for the local civil digitization time (`DateTimeDigitized = 0x9004`).
pub const TAG_DATE_TIME_DIGITIZED: u16 = 0x9004;
/// Exif 2.31 `SubIFD` tag for the UTC offset of `DateTime` (`OffsetTime = 0x9010`).
pub const TAG_OFFSET_TIME: u16 = 0x9010;
/// Exif 2.31 `SubIFD` tag for the UTC offset of `DateTimeOriginal` (`OffsetTimeOriginal = 0x9011`).
pub const TAG_OFFSET_TIME_ORIGINAL: u16 = 0x9011;
/// Exif 2.31 `SubIFD` tag for the UTC offset of `DateTimeDigitized` (`OffsetTimeDigitized = 0x9012`).
pub const TAG_OFFSET_TIME_DIGITIZED: u16 = 0x9012;
/// Exif `SubIFD` tag for APEX lens aperture (`ApertureValue = 0x9202`, `RATIONAL` `2 * log2(f)`).
pub const TAG_APERTURE_VALUE: u16 = 0x9202;
/// Exif `SubIFD` tag for exposure bias in EV (`ExposureBiasValue = 0x9204`, `SRATIONAL`).
pub const TAG_EXPOSURE_BIAS_VALUE: u16 = 0x9204;
/// Exif `SubIFD` tag for maximum lens APEX aperture (`MaxApertureValue = 0x9205`, `RATIONAL` `2 * log2(f_max)`).
pub const TAG_MAX_APERTURE_VALUE: u16 = 0x9205;
/// Exif `SubIFD` tag for metering mode (`MeteringMode = 0x9207`).
pub const TAG_METERING_MODE: u16 = 0x9207;
/// Exif `SubIFD` tag for flash state (`Flash = 0x9209`).
pub const TAG_FLASH: u16 = 0x9209;
/// Exif `SubIFD` tag for physical lens focal length in mm (`FocalLength = 0x920A`).
pub const TAG_FOCAL_LENGTH: u16 = 0x920A;
/// Exif `SubIFD` tag for the sub-second fraction of `DateTimeOriginal` (`SubSecTimeOriginal = 0x9291`).
pub const TAG_SUB_SEC_TIME_ORIGINAL: u16 = 0x9291;
/// Exif `SubIFD` tag for the color space (`ColorSpace = 0xA001`).
pub const TAG_COLOR_SPACE: u16 = 0xA001;
/// Exif `SubIFD` tag for valid image width (`PixelXDimension = 0xA002`).
pub const TAG_PIXEL_X_DIMENSION: u16 = 0xA002;
/// Exif `SubIFD` tag for valid image height (`PixelYDimension = 0xA003`).
pub const TAG_PIXEL_Y_DIMENSION: u16 = 0xA003;
/// Exif `SubIFD` tag for exposure mode (`ExposureMode = 0xA402`).
pub const TAG_EXPOSURE_MODE: u16 = 0xA402;
/// Exif `SubIFD` tag for white balance mode (`WhiteBalance = 0xA403`).
pub const TAG_WHITE_BALANCE: u16 = 0xA403;
/// Exif `SubIFD` tag for digital zoom ratio (`DigitalZoomRatio = 0xA404`).
pub const TAG_DIGITAL_ZOOM_RATIO: u16 = 0xA404;
/// Exif `SubIFD` tag for 35mm equivalent focal length (`FocalLengthIn35mmFilm = 0xA405`).
pub const TAG_FOCAL_LENGTH_35MM: u16 = 0xA405;
/// Exif `SubIFD` tag for lens specification (`LensSpecification = 0xA432`, `RATIONAL[4]`).
pub const TAG_LENS_SPECIFICATION: u16 = 0xA432;
/// Exif `SubIFD` tag for lens manufacturer (`LensMake = 0xA433`).
pub const TAG_LENS_MAKE: u16 = 0xA433;
/// Exif `SubIFD` tag for lens model name (`LensModel = 0xA434`).
pub const TAG_LENS_MODEL: u16 = 0xA434;
const EXIF_VERSION_2_32: [u8; 4] = *b"0232";
/// EXIF 2.3 `SensitivityType` (`0x8830`) value indicating `RecommendedExposureIndex` (`2`).
pub const EXIF_SENSITIVITY_TYPE_REI: u16 = 2;
/// EXIF `ColorSpace` (`0xA001`) value for standard sRGB (`1`).
pub const EXIF_COLOR_SPACE_SRGB: u16 = 1;
/// EXIF `ColorSpace` (`0xA001`) value for wide-gamut / ICC-defined profiles such as Display P3 (`0xFFFF`).
pub const EXIF_COLOR_SPACE_UNCALIBRATED: u16 = 0xFFFF;

/// Default upright EXIF orientation (`TopLeft = 1`) for developed JPEGs (`S4`).
pub const DEFAULT_DEVELOPED_ORIENTATION: u16 = 1;

pub(super) const TIFF_TYPE_BYTE: u16 = 1;
pub(super) const TIFF_TYPE_ASCII: u16 = 2;
pub(super) const TIFF_TYPE_SHORT: u16 = 3;
pub(super) const TIFF_TYPE_LONG: u16 = 4;
pub(super) const TIFF_TYPE_RATIONAL: u16 = 5;
pub(super) const TIFF_TYPE_UNDEFINED: u16 = 7;
pub(super) const TIFF_TYPE_SRATIONAL: u16 = 10;

pub(super) const IFD_ENTRY_BYTES: usize = 12;
pub(super) const IFD_COUNT_BYTES: usize = 2;
pub(super) const IFD_NEXT_OFFSET_BYTES: usize = 4;
pub(super) const INLINE_VALUE_LIMIT: usize = 4;
pub(super) const RATIONAL_BYTES: usize = 8;
const FOCAL_LENGTH_DENOMINATOR: u32 = 1000;
const DIGITAL_CROP_EPSILON: f32 = 1.0005;
const DIGITAL_ZOOM_DENOMINATOR: u32 = 1000;
pub(super) const APERTURE_F_NUMBER_DENOMINATOR: u32 = 100;
const APEX_RATIONAL_DENOMINATOR: u32 = 10_000;
pub(super) const NANOS_PER_SECOND: u64 = 1_000_000_000;
const DEFAULT_EXPOSURE_NUM: u32 = 1;
const DEFAULT_EXPOSURE_DEN: u32 = 60;
pub(super) const DEFAULT_ISO_SPEED: u16 = 400;
pub(super) const DEFAULT_FOCAL_MM: f32 = 6.8;
pub(super) const DEFAULT_FOCAL_35MM: u16 = 24;
pub(super) const DEFAULT_LENS_MODEL: &str = "Filmic Standard 24mm";
pub(super) const EXIF_TIFF_INITIAL_CAPACITY: usize = 512;

/// Camera acquisition EXIF metadata embedded into developed Filmic JPEGs (`S6`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhotoExifMetadata {
    /// Camera manufacturer (`0x010F`).
    pub make: String,
    /// Camera model (`0x0110`).
    pub model: String,
    /// Exposure time numerator in seconds (`0x829A`).
    pub exposure_time_num: u32,
    /// Exposure time denominator in seconds (`0x829A`).
    pub exposure_time_den: u32,
    /// ISO sensitivity (`0x8827`).
    pub iso_speed: u16,
    /// Physical focal length in millimeters (`0x920A`).
    pub focal_length_mm: f32,
    /// 35mm-equivalent focal length in millimeters (`0xA405`).
    pub focal_length_35mm_equiv: u16,
    /// Lens model identifier (`0xA434`).
    pub lens_model: String,
    /// TIFF/EXIF orientation code (`0x0112`), defaulting to `1` (`TopLeft`) for developed JPEGs.
    pub orientation: u16,
    /// Optional geographic coordinates and acquisition metrics (`TAG_GPS_IFD_POINTER = 0x8825`).
    pub gps: Option<GpsCoordinates>,
    /// Aperture f-number rational (`0x829D`), if known.
    #[serde(default)]
    pub f_number: Option<(u32, u32)>,
    /// Maximum widest lens aperture f-number rational (`MaxApertureValue = 0x9205`), if known;
    /// defaults to [`Self::f_number`] when encoding fixed-aperture lenses.
    #[serde(default)]
    pub max_aperture_f_number: Option<(u32, u32)>,
    /// Local capture time `"YYYY:MM:DD HH:MM:SS"` (`DateTimeOriginal`), if known.
    #[serde(default)]
    pub date_time_original: Option<String>,
    /// UTC offset of [`Self::date_time_original`] such as `"+08:00"` (`OffsetTimeOriginal`).
    #[serde(default)]
    pub offset_time_original: Option<String>,
    /// Sub-second fraction of [`Self::date_time_original`] (`SubSecTimeOriginal = 0x9291`), if known.
    #[serde(default)]
    pub subsec_time_original: Option<String>,
    /// 32-bit `RecommendedExposureIndex` (`0x8832`) emitted alongside `SensitivityType = 2`.
    #[serde(default)]
    pub recommended_exposure_index: Option<u32>,
    /// Digital zoom ratio (`DigitalZoomRatio = 0xA404`), if digitally cropped.
    #[serde(default)]
    pub digital_zoom_ratio: Option<(u32, u32)>,
    /// Exposure compensation in EV (`ExposureBiasValue = 0x9204`, `SRATIONAL`).
    #[serde(default)]
    pub exposure_bias_ev: Option<(i32, i32)>,
    /// EXIF white balance mode (`WhiteBalance = 0xA403`).
    #[serde(default)]
    pub white_balance: Option<u16>,
    /// Lens manufacturer (`LensMake = 0xA433`).
    #[serde(default)]
    pub lens_make: Option<String>,
    /// Lens specification (`LensSpecification = 0xA432`, 4 rationals).
    #[serde(default)]
    pub lens_specification: Option<[(u32, u32); 4]>,
    /// EXIF flash bitmask (`Flash = 0x9209`).
    #[serde(default)]
    pub flash: Option<u16>,
    /// EXIF metering mode (`MeteringMode = 0x9207`).
    #[serde(default)]
    pub metering_mode: Option<u16>,
    /// EXIF exposure program (`ExposureProgram = 0x8822`).
    #[serde(default)]
    pub exposure_program: Option<u16>,
    /// EXIF exposure mode (`ExposureMode = 0xA402`).
    #[serde(default)]
    pub exposure_mode: Option<u16>,
    /// Valid output image width (`PixelXDimension = 0xA002`).
    #[serde(default)]
    pub pixel_x_dimension: Option<u32>,
    /// Valid output image height (`PixelYDimension = 0xA003`).
    #[serde(default)]
    pub pixel_y_dimension: Option<u32>,
}

impl Default for PhotoExifMetadata {
    fn default() -> Self {
        Self {
            make: DEFAULT_EXIF_IDENTITY.to_string(),
            model: DEFAULT_EXIF_IDENTITY.to_string(),
            exposure_time_num: DEFAULT_EXPOSURE_NUM,
            exposure_time_den: DEFAULT_EXPOSURE_DEN,
            iso_speed: DEFAULT_ISO_SPEED,
            focal_length_mm: DEFAULT_FOCAL_MM,
            focal_length_35mm_equiv: DEFAULT_FOCAL_35MM,
            lens_model: DEFAULT_LENS_MODEL.to_string(),
            orientation: DEFAULT_DEVELOPED_ORIENTATION,
            gps: None,
            f_number: None,
            max_aperture_f_number: None,
            date_time_original: None,
            offset_time_original: None,
            subsec_time_original: None,
            recommended_exposure_index: None,
            digital_zoom_ratio: None,
            exposure_bias_ev: None,
            white_balance: None,
            lens_make: None,
            lens_specification: None,
            flash: None,
            metering_mode: None,
            exposure_program: None,
            exposure_mode: None,
            pixel_x_dimension: None,
            pixel_y_dimension: None,
        }
    }
}

/// Validated camera acquisition fields used to construct [`PhotoExifMetadata`] for re-stamping.
pub(crate) struct RestampExifFields<'a> {
    pub make: &'a str,
    pub model: &'a str,
    pub lens_model: &'a str,
    pub shutter_speed_s: f64,
    pub iso: u32,
    pub focal_length_mm: f32,
    pub focal_length_35mm_equiv: u16,
    pub aperture_f_number: Option<f64>,
    pub capture_timestamp: Option<CaptureTimestamp>,
    pub gps: Option<GpsCoordinates>,
    pub fallback_recipe: &'a FilmRecipe,
}

impl PhotoExifMetadata {
    /// Constructs [`PhotoExifMetadata`] from validated restamp fields, falling back to `fallback_recipe`
    /// and [`PhotoExifMetadata::default`] when optional fields are unset.
    pub(crate) fn from_restamp_fields(
        fields: &RestampExifFields<'_>,
    ) -> Result<Self, CaptureError> {
        if let Some(ref coords) = fields.gps {
            coords.validate()?;
        }
        let (exposure_time_num, exposure_time_den) =
            if fields.shutter_speed_s.is_finite() && fields.shutter_speed_s > 0.0 {
                // SAFETY-OF-CAST: `NANOS_PER_SECOND` (`1e9`) fits losslessly in `f64`, and the product
                // is clamped to `1.0..=u64::MAX as f64` before rounding to `u64`.
                #[expect(
                    clippy::cast_precision_loss,
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "positive shutter_speed_s * 1e9 clamped to 1.0..=u64::MAX fits in u64"
                )]
                let ns = (fields.shutter_speed_s * (NANOS_PER_SECOND as f64))
                    .clamp(1.0, u64::MAX as f64)
                    .round() as u64;
                exposure_ns_to_rational(ns)
            } else {
                exposure_ns_to_rational(fields.fallback_recipe.exposure_time_ns)
            };
        let raw_iso = if fields.iso > 0 {
            fields.iso
        } else {
            fields.fallback_recipe.iso
        };
        let iso_speed =
            u16::try_from(raw_iso.clamp(1, u32::from(u16::MAX))).unwrap_or(DEFAULT_ISO_SPEED);
        let focal_length_mm = if fields.focal_length_mm.is_finite() && fields.focal_length_mm > 0.0
        {
            fields.focal_length_mm
        } else {
            DEFAULT_FOCAL_MM
        };
        let focal_length_35mm_equiv = if fields.focal_length_35mm_equiv > 0 {
            fields.focal_length_35mm_equiv
        } else {
            DEFAULT_FOCAL_35MM
        };
        let f_number = fields
            .aperture_f_number
            .filter(|&f| f.is_finite() && f > 0.0)
            .and_then(|f| round_positive_f64_to_u32(f * f64::from(APERTURE_F_NUMBER_DENOMINATOR)))
            .map(|num| (num.max(1), APERTURE_F_NUMBER_DENOMINATOR));
        let resolve = |s: &str, fallback: &str| {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                fallback.to_string()
            } else {
                trimmed.to_string()
            }
        };
        let recommended_exposure_index = (raw_iso > u32::from(u16::MAX)).then_some(raw_iso);
        Ok(Self {
            make: resolve(fields.make, DEFAULT_EXIF_IDENTITY),
            model: resolve(fields.model, DEFAULT_EXIF_IDENTITY),
            exposure_time_num,
            exposure_time_den,
            iso_speed,
            focal_length_mm,
            focal_length_35mm_equiv,
            lens_model: resolve(fields.lens_model, DEFAULT_LENS_MODEL),
            orientation: DEFAULT_DEVELOPED_ORIENTATION,
            gps: fields.gps,
            f_number,
            max_aperture_f_number: f_number,
            date_time_original: fields
                .capture_timestamp
                .map(CaptureTimestamp::exif_datetime),
            offset_time_original: fields.capture_timestamp.map(CaptureTimestamp::exif_offset),
            subsec_time_original: fields.capture_timestamp.map(CaptureTimestamp::exif_subsec),
            recommended_exposure_index,
            ..Self::default()
        })
    }

    /// Applies a digital zoom / crop factor (`> 1.0005`), leaving physical `focal_length_mm`
    /// untouched, multiplying `digital_zoom_ratio` (`0xA404`) by `crop_factor`, and rounding
    /// `focal_length_35mm_equiv` (`0xA405`) by `crop_factor`.
    pub fn apply_digital_crop(&mut self, crop_factor: f32) {
        if !crop_factor.is_finite() || crop_factor <= DIGITAL_CROP_EPSILON {
            return;
        }
        let crop_f64 = f64::from(crop_factor);
        let prev_ratio = self
            .digital_zoom_ratio
            .filter(|&(n, d)| n > 0 && d > 0)
            .map_or(1.0_f64, |(n, d)| f64::from(n) / f64::from(d));
        let next_ratio = prev_ratio * crop_f64;
        if let Some(num) =
            round_positive_f64_to_u32(next_ratio * f64::from(DIGITAL_ZOOM_DENOMINATOR))
        {
            self.digital_zoom_ratio = Some((num.max(1), DIGITAL_ZOOM_DENOMINATOR));
        }
        if self.focal_length_35mm_equiv > 0
            && let Some(scaled_35) =
                round_positive_f64_to_u32(f64::from(self.focal_length_35mm_equiv) * crop_f64)
        {
            self.focal_length_35mm_equiv = u16::try_from(scaled_35.max(1)).unwrap_or(u16::MAX);
        }
    }

    /// Updates `PixelXDimension` (`0xA002`) and `PixelYDimension` (`0xA003`) to match the encoded
    /// output image dimensions.
    pub fn set_pixel_dimensions(&mut self, width: u32, height: u32) {
        self.pixel_x_dimension = (width > 0).then_some(width);
        self.pixel_y_dimension = (height > 0).then_some(height);
    }

    /// Constructs [`PhotoExifMetadata`] from a [`FilmRecipe`] and optional camera make/model strings,
    /// setting `orientation = 1` (`TopLeft`) for already-rotated developed JPEGs (`S4`).
    #[must_use]
    pub fn from_recipe_and_camera(
        recipe: &FilmRecipe,
        make: Option<&str>,
        model: Option<&str>,
    ) -> Self {
        let (exposure_time_num, exposure_time_den) =
            exposure_ns_to_rational(recipe.exposure_time_ns);
        let iso_speed =
            u16::try_from(recipe.iso.clamp(1, u32::from(u16::MAX))).unwrap_or(DEFAULT_ISO_SPEED);
        let recommended_exposure_index = (recipe.iso > u32::from(u16::MAX)).then_some(recipe.iso);
        let resolved_make = make
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_EXIF_IDENTITY)
            .to_string();
        let resolved_model = model
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_EXIF_IDENTITY)
            .to_string();
        Self {
            make: resolved_make,
            model: resolved_model,
            exposure_time_num,
            exposure_time_den,
            iso_speed,
            recommended_exposure_index,
            ..Self::default()
        }
    }
}

const fn gcd_u64(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

/// Converts an exposure time in nanoseconds into a reduced EXIF `ExposureTime` rational.
#[must_use]
pub(crate) fn exposure_ns_to_rational(exposure_ns: u64) -> (u32, u32) {
    if exposure_ns == 0 {
        return (DEFAULT_EXPOSURE_NUM, DEFAULT_EXPOSURE_DEN);
    }
    let divisor = gcd_u64(exposure_ns, NANOS_PER_SECOND).max(1);
    let mut num = exposure_ns / divisor;
    let mut den = NANOS_PER_SECOND / divisor;
    while num > u64::from(u32::MAX) || den > u64::from(u32::MAX) {
        num = (num / 2).max(1);
        den = (den / 2).max(1);
    }
    (
        u32::try_from(num).unwrap_or(DEFAULT_EXPOSURE_NUM),
        u32::try_from(den).unwrap_or(DEFAULT_EXPOSURE_DEN),
    )
}

/// Converts a focal length in millimetres into an EXIF `FocalLength` rational (`1/1000 mm`).
#[must_use]
pub(crate) fn focal_length_rational(focal_mm: f32) -> (u32, u32) {
    const FOCAL_LENGTH_DENOM_F64: f64 = 1000.0;
    let clamped = f64::from(focal_mm.clamp(0.0, 65_535.0)) * FOCAL_LENGTH_DENOM_F64;
    let num = round_positive_f64_to_u32(clamped).unwrap_or(0);
    (num, FOCAL_LENGTH_DENOMINATOR)
}

#[inline]
pub(super) fn round_positive_f64_to_u32(val: f64) -> Option<u32> {
    if !val.is_finite() || val < 0.0 {
        return None;
    }
    let clamped = val.min(f64::from(u32::MAX));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped non-negative f64 in 0.0..=f64::from(u32::MAX) fits in u32"
    )]
    Some(clamped.round() as u32)
}

/// Converts a positive f-number (`f/N`) into an EXIF `RATIONAL` APEX aperture value
/// `A_v = 2 * log2(N)` (`0x9202` `ApertureValue` / `0x9205` `MaxApertureValue`, `1/10_000` EV).
#[must_use]
pub fn f_number_to_apex_rational(f_number: f64) -> Option<(u32, u32)> {
    if !f_number.is_finite() || f_number <= 0.0 {
        return None;
    }
    let apex_ev = (2.0 * f_number.log2()).clamp(0.0, 32.0);
    let num = round_positive_f64_to_u32(apex_ev * f64::from(APEX_RATIONAL_DENOMINATOR))?;
    Some((num, APEX_RATIONAL_DENOMINATOR))
}

/// Converts a rational `FNumber` `(num, den)` into an EXIF `RATIONAL` APEX aperture value.
#[must_use]
pub fn rational_f_number_to_apex((num, den): (u32, u32)) -> Option<(u32, u32)> {
    if num == 0 || den == 0 {
        return None;
    }
    f_number_to_apex_rational(f64::from(num) / f64::from(den))
}

/// Converts a floating-point APEX aperture value `A_v` into a `1/100`-scaled `FNumber` rational
/// via `f = 2^(A_v / 2)`.
#[must_use]
pub fn apex_f64_to_f_number_rational(apex_ev: f64) -> Option<(u32, u32)> {
    if !apex_ev.is_finite() || !(-8.0..=32.0).contains(&apex_ev) {
        return None;
    }
    let f_number = (0.5 * apex_ev).exp2();
    let num =
        round_positive_f64_to_u32(f_number * f64::from(APERTURE_F_NUMBER_DENOMINATOR))?.max(1);
    Some((num, APERTURE_F_NUMBER_DENOMINATOR))
}

#[cfg(test)]
pub(super) fn build_exif_app1_segment(
    exif: &PhotoExifMetadata,
    capture_time: Option<CaptureTimestamp>,
) -> Result<Vec<u8>, CaptureError> {
    build_exif_app1_segment_for_color_space(
        exif,
        capture_time,
        crate::color_science::OutputColorSpace::Srgb,
    )
}

pub(super) fn build_exif_app1_segment_for_color_space(
    exif: &PhotoExifMetadata,
    capture_time: Option<CaptureTimestamp>,
    color_space: crate::color_science::OutputColorSpace,
) -> Result<Vec<u8>, CaptureError> {
    let tiff_buf = build_exif_tiff_body_for_color_space(exif, capture_time, color_space)?;
    wrap_jpeg_app1_segment(EXIF_APP1_HEADER, &tiff_buf, "EXIF")
}

/// Everything embedded into a delivered photo: EXIF acquisition data, the local capture
/// timestamp, the `.filmic` recipe XMP packet, and any user-authored caption.
#[derive(Debug, Clone, Copy)]
pub struct PhotoEmbedMetadata<'a> {
    /// Camera acquisition EXIF.
    pub exif: &'a PhotoExifMetadata,
    /// Capture instant and UTC offset (`DateTime*`, `OffsetTime*`, `SubSecTimeOriginal`).
    pub capture_time: Option<CaptureTimestamp>,
    /// Recipe serialized into the XMP packet.
    pub recipe: &'a FilmRecipe,
    /// Film stock written as `filmic:StockId`.
    pub stock_id: Option<FilmStockId>,
    /// Optional user-authored caption written as `filmic:UserCaption`.
    pub user_caption: Option<&'a str>,
}

/// Serialized EXIF TIFF body and XMP packet of a [`PhotoEmbedMetadata`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhotoMetadataBlobs {
    /// TIFF-structured EXIF body (no `Exif\0\0` header).
    pub exif_tiff: Vec<u8>,
    /// UTF-8 Adobe XMP packet.
    pub xmp_packet: String,
}

impl PhotoEmbedMetadata<'_> {
    /// Serializes the EXIF body and the XMP packet.
    ///
    /// # Errors
    ///
    /// Returns [`CaptureErrorKind::Encode`] if EXIF or XMP serialization fails.
    pub fn to_blobs(&self) -> Result<PhotoMetadataBlobs, CaptureError> {
        let output_space = self.recipe.color_space;
        Ok(PhotoMetadataBlobs {
            exif_tiff: build_exif_tiff_body_for_color_space(
                self.exif,
                self.capture_time,
                output_space,
            )?,
            xmp_packet: build_recipe_xmp_packet_with_metadata(
                self.recipe,
                self.stock_id,
                self.exif.gps.as_ref(),
                self.user_caption,
            )?,
        })
    }
}

fn wrap_jpeg_app1_segment(
    header: &[u8],
    body: &[u8],
    label: &str,
) -> Result<Vec<u8>, CaptureError> {
    let payload_len = 2 + header.len() + body.len();
    let seg_len = u16::try_from(payload_len).map_err(|_| {
        CaptureError::new(
            CaptureErrorKind::Encode,
            format!("{label} APP1 segment exceeds 65535 bytes"),
        )
    })?;

    let mut seg = Vec::with_capacity(2 + payload_len);
    seg.extend_from_slice(&JPEG_APP1_MARKER);
    seg.extend_from_slice(&seg_len.to_be_bytes());
    seg.extend_from_slice(header);
    seg.extend_from_slice(body);
    Ok(seg)
}

const fn is_xml_10_illegal_char(ch: char) -> bool {
    matches!(
        ch,
        '\0'..='\x08' | '\x0B' | '\x0C' | '\x0E'..='\x1F' | '\u{FFFE}' | '\u{FFFF}'
    )
}

pub(super) fn xml_escape_attribute(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len() + 64);
    for ch in input.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '\t' => escaped.push_str("&#9;"),
            '\n' => escaped.push_str("&#10;"),
            '\r' => escaped.push_str("&#13;"),
            c if is_xml_10_illegal_char(c) => {}
            _ => escaped.push(ch),
        }
    }
    escaped
}

#[cfg(test)]
use xmp_writer::build_xmp_app1_segment;

pub(super) fn next_jpeg_segment(jpeg_bytes: &[u8], offset: usize) -> Option<(u8, &[u8], usize)> {
    if offset >= jpeg_bytes.len() || jpeg_bytes[offset] != JPEG_MARKER_PREFIX {
        return None;
    }
    let mut marker_pos = offset + 1;
    while marker_pos < jpeg_bytes.len() && jpeg_bytes[marker_pos] == JPEG_MARKER_PREFIX {
        marker_pos += 1;
    }
    if marker_pos >= jpeg_bytes.len() {
        return None;
    }
    let marker = jpeg_bytes[marker_pos];
    if marker == JPEG_STUFFED_ZERO || marker == JPEG_SOS_MARKER || marker == JPEG_EOI_MARKER {
        return None;
    }
    let after_marker = marker_pos + 1;
    if marker == JPEG_TEM_MARKER || (JPEG_RST0_MARKER..=JPEG_SOI_CODE).contains(&marker) {
        return Some((
            marker,
            &jpeg_bytes[after_marker..after_marker],
            after_marker,
        ));
    }
    if marker_pos.checked_add(3)? > jpeg_bytes.len() {
        return None;
    }
    let seg_len = usize::from(u16::from_be_bytes([
        jpeg_bytes[after_marker],
        jpeg_bytes[after_marker + 1],
    ]));
    if seg_len < 2 {
        return None;
    }
    let next_offset = after_marker.checked_add(seg_len)?;
    if next_offset > jpeg_bytes.len() {
        return None;
    }
    Some((
        marker,
        &jpeg_bytes[after_marker + 2..next_offset],
        next_offset,
    ))
}

fn push_coalesced_range(ranges: &mut Vec<std::ops::Range<usize>>, start: usize, end: usize) {
    if start >= end {
        return;
    }
    if let Some(last) = ranges.last_mut()
        && last.end == start
    {
        last.end = end;
    } else {
        ranges.push(start..end);
    }
}

/// Scans all JPEG header segments from SOI up to `SOS` (`0xFFDA`), stripping every existing
/// `APP1 Exif\0\0`, `APP1 http://ns.adobe.com/xap/1.0/\0`, and `APP1 http://ns.adobe.com/xmp/extension/\0`
/// segment while preserving all other segments (`APP0 JFIF`, `COM`, `APP2 ICC_PROFILE`, `DQT`,
/// `SOF`, `DHT`, standalone markers) and the entropy-coded scan body.
pub(super) fn collect_preserved_jpeg_ranges(
    jpeg_bytes: &[u8],
) -> (Vec<std::ops::Range<usize>>, usize) {
    let mut ranges = Vec::with_capacity(4);
    let mut offset = JPEG_SOI_MARKER.len();
    while let Some((marker, payload, next_offset)) = next_jpeg_segment(jpeg_bytes, offset) {
        let is_exif_or_xmp = [JPEG_MARKER_PREFIX, marker] == JPEG_APP1_MARKER
            && (payload.starts_with(EXIF_APP1_HEADER)
                || payload.starts_with(XMP_APP1_HEADER)
                || payload.starts_with(XMP_EXT_APP1_HEADER));
        if !is_exif_or_xmp {
            push_coalesced_range(&mut ranges, offset, next_offset);
        }
        offset = next_offset;
    }
    push_coalesced_range(&mut ranges, offset, jpeg_bytes.len());
    let preserved_len = ranges.iter().map(std::ops::Range::len).sum();
    (ranges, preserved_len)
}

/// Embeds standard APP1 `Exif\0\0` metadata and an APP1 XMP packet (`http://ns.adobe.com/xap/1.0/\0`)
/// carrying `filmic:FormatVersion="filmic-recipe-v1"`, `filmic:StockId`, and `filmic:RecipeJson`
/// immediately after the JPEG SOI (`0xFFD8`) marker.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if `jpeg_bytes` does not begin with a valid JPEG SOI
/// marker, or [`CaptureErrorKind::Encode`] if building the EXIF/XMP segments fails.
pub fn embed_jpeg_exif_and_recipe_xmp(
    jpeg_bytes: &[u8],
    exif: &PhotoExifMetadata,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<Vec<u8>, CaptureError> {
    embed_jpeg_exif_and_xmp_with_timestamp(jpeg_bytes, exif, None, recipe, stock_id, None)
}

#[cfg(test)]
mod tests;
