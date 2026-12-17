//! Platform-independent GPS coordinate representation, validation, EXIF 2.3 `SubIFD`
//! (`GPSInfoIFDPointer = 0x8825`) rational DMS encoding, and ISO-6709 formatting.

use serde::{Deserialize, Serialize};

use super::error::{CaptureError, CaptureErrorKind};

/// Minimum valid latitude in decimal degrees.
pub const MIN_LATITUDE_DEG: f64 = -90.0;
/// Maximum valid latitude in decimal degrees.
pub const MAX_LATITUDE_DEG: f64 = 90.0;
/// Minimum valid longitude in decimal degrees.
pub const MIN_LONGITUDE_DEG: f64 = -180.0;
/// Maximum valid longitude in decimal degrees.
pub const MAX_LONGITUDE_DEG: f64 = 180.0;

/// Standard EXIF 2.3 `GPSVersionID` (`[2, 3, 0, 0]`).
pub const EXIF_GPS_VERSION_ID: [u8; 4] = [2, 3, 0, 0];

/// Scale factor for seconds rational in EXIF DMS (0.0001 arcsecond resolution, ~3mm).
pub const EXIF_GPS_SECONDS_SCALE: f64 = 10_000.0;
/// Denominator for seconds rational in EXIF DMS.
pub const EXIF_GPS_SECONDS_DENOM: u32 = 10_000;

/// Scale factor for altitude rational in EXIF (millimeters).
pub const EXIF_GPS_ALTITUDE_SCALE: f64 = 1000.0;
/// Denominator for altitude rational in EXIF.
pub const EXIF_GPS_ALTITUDE_DENOM: u32 = 1000;

/// Arcminutes per degree.
pub const MINUTES_PER_DEGREE: f64 = 60.0;
/// Arcseconds per minute.
pub const SECONDS_PER_MINUTE: f64 = 60.0;

/// TIFF IFD0 tag pointing to the GPS `SubIFD` (`GPSInfoIFDPointer = 0x8825`).
pub const TAG_GPS_IFD_POINTER: u16 = 0x8825;
/// GPS `SubIFD` tag for version ID (`GPSVersionID = 0x0000`).
pub const TAG_GPS_VERSION_ID: u16 = 0x0000;
/// GPS `SubIFD` tag for latitude reference (`GPSLatitudeRef = 0x0001`).
pub const TAG_GPS_LATITUDE_REF: u16 = 0x0001;
/// GPS `SubIFD` tag for latitude (`GPSLatitude = 0x0002`).
pub const TAG_GPS_LATITUDE: u16 = 0x0002;
/// GPS `SubIFD` tag for longitude reference (`GPSLongitudeRef = 0x0003`).
pub const TAG_GPS_LONGITUDE_REF: u16 = 0x0003;
/// GPS `SubIFD` tag for longitude (`GPSLongitude = 0x0004`).
pub const TAG_GPS_LONGITUDE: u16 = 0x0004;
/// GPS `SubIFD` tag for altitude reference (`GPSAltitudeRef = 0x0005`).
pub const TAG_GPS_ALTITUDE_REF: u16 = 0x0005;
/// GPS `SubIFD` tag for altitude (`GPSAltitude = 0x0006`).
pub const TAG_GPS_ALTITUDE: u16 = 0x0006;
/// GPS `SubIFD` tag for UTC time stamp (`GPSTimeStamp = 0x0007`).
pub const TAG_GPS_TIMESTAMP: u16 = 0x0007;
/// GPS `SubIFD` tag for UTC date stamp (`GPSDateStamp = 0x001D`).
pub const TAG_GPS_DATE_STAMP: u16 = 0x001D;

/// Altitude reference code for sea level or above (byte 0).
pub const GPS_ALTITUDE_REF_ABOVE_SEA_LEVEL: u8 = 0;
/// Altitude reference code for below sea level (byte 1).
pub const GPS_ALTITUDE_REF_BELOW_SEA_LEVEL: u8 = 1;

/// Configurable GPS tagging mode for photo and video captures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum GpsTaggingMode {
    /// Do not tag photos or videos with GPS coordinates (privacy default).
    #[default]
    Off,
    /// Tag photos and videos with GPS coordinates when an authentic location fix is available.
    On,
}

/// Strongly-typed, platform-independent geographic coordinates and acquisition metrics.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GpsCoordinates {
    /// Latitude in decimal degrees `[-90.0, 90.0]`. Positive is North, negative is South.
    pub latitude_deg: f64,
    /// Longitude in decimal degrees `[-180.0, 180.0]`. Positive is East, negative is West.
    pub longitude_deg: f64,
    /// Altitude in meters relative to sea level, if available.
    pub altitude_m: Option<f64>,
    /// UTC timestamp of the location fix in seconds since UNIX epoch, if available.
    pub timestamp_utc_unix_s: Option<u64>,
}

fn validate_bounded_coordinate(
    value: f64,
    min: f64,
    max: f64,
    label: &str,
) -> Result<(), CaptureError> {
    if !value.is_finite() || !(min..=max).contains(&value) {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("{label} {value} must be finite and within [{min}, {max}]"),
        ));
    }
    Ok(())
}

impl GpsCoordinates {
    /// Constructs and validates a [`GpsCoordinates`] record.
    ///
    /// # Errors
    ///
    /// Returns [`CaptureErrorKind::InvalidInput`] if latitude or longitude are non-finite or
    /// out of physical bounds (`[-90.0, 90.0]` / `[-180.0, 180.0]`), or if altitude is non-finite.
    pub fn new(
        latitude_deg: f64,
        longitude_deg: f64,
        altitude_m: Option<f64>,
    ) -> Result<Self, CaptureError> {
        Self::with_timestamp(latitude_deg, longitude_deg, altitude_m, None)
    }

    /// Constructs and validates a [`GpsCoordinates`] record with a UTC timestamp.
    ///
    /// # Errors
    ///
    /// Returns [`CaptureErrorKind::InvalidInput`] if coordinates fail validation.
    pub fn with_timestamp(
        latitude_deg: f64,
        longitude_deg: f64,
        altitude_m: Option<f64>,
        timestamp_utc_unix_s: Option<u64>,
    ) -> Result<Self, CaptureError> {
        let coords = Self {
            latitude_deg,
            longitude_deg,
            altitude_m,
            timestamp_utc_unix_s,
        };
        coords.validate()?;
        Ok(coords)
    }

    /// Validates coordinate invariants.
    ///
    /// # Errors
    ///
    /// Returns [`CaptureErrorKind::InvalidInput`] if values violate geographic boundaries.
    pub fn validate(&self) -> Result<(), CaptureError> {
        validate_bounded_coordinate(
            self.latitude_deg,
            MIN_LATITUDE_DEG,
            MAX_LATITUDE_DEG,
            "latitude",
        )?;
        validate_bounded_coordinate(
            self.longitude_deg,
            MIN_LONGITUDE_DEG,
            MAX_LONGITUDE_DEG,
            "longitude",
        )?;
        if let Some(alt) = self.altitude_m
            && !alt.is_finite()
        {
            return Err(CaptureError::new(
                CaptureErrorKind::InvalidInput,
                format!("altitude {alt} must be finite"),
            ));
        }
        Ok(())
    }

    /// EXIF latitude reference character: `'N'` for North (>= 0.0), `'S'` for South (< 0.0).
    #[must_use]
    pub fn latitude_ref(&self) -> char {
        if self.latitude_deg >= 0.0 { 'N' } else { 'S' }
    }

    /// EXIF longitude reference character: `'E'` for East (>= 0.0), `'W'` for West (< 0.0).
    #[must_use]
    pub fn longitude_ref(&self) -> char {
        if self.longitude_deg >= 0.0 { 'E' } else { 'W' }
    }

    /// EXIF altitude reference byte: `0` for above sea level (>= 0.0), `1` for below sea level (< 0.0).
    #[must_use]
    pub fn altitude_ref(&self) -> Option<u8> {
        self.altitude_m.map(|alt| {
            if alt >= 0.0 {
                GPS_ALTITUDE_REF_ABOVE_SEA_LEVEL
            } else {
                GPS_ALTITUDE_REF_BELOW_SEA_LEVEL
            }
        })
    }

    /// Converts latitude into 3 EXIF rationals: `[(deg, 1), (min, 1), (sec_10000, 10000)]`.
    #[must_use]
    pub fn latitude_dms_rationals(&self) -> [(u32, u32); 3] {
        decimal_to_dms_rationals(self.latitude_deg)
    }

    /// Converts longitude into 3 EXIF rationals: `[(deg, 1), (min, 1), (sec_10000, 10000)]`.
    #[must_use]
    pub fn longitude_dms_rationals(&self) -> [(u32, u32); 3] {
        decimal_to_dms_rationals(self.longitude_deg)
    }

    /// Converts altitude into an EXIF rational `(millimeters, 1000)`, or `None`.
    #[must_use]
    pub fn altitude_rational(&self) -> Option<(u32, u32)> {
        self.altitude_m.map(altitude_to_rational)
    }

    /// Formats coordinates into standard ISO-6709 string representation with 6 decimal places
    /// (~0.11 m resolution).
    ///
    /// Examples:
    /// - `+47.376900+008.541700/`
    /// - `+47.376900+008.541700+408.0/`
    /// - `-33.868800+151.209300-15.5/`
    #[must_use]
    pub fn to_iso6709(&self) -> String {
        let sign = |v: f64| if v >= 0.0 { '+' } else { '-' };
        let lat_sign = sign(self.latitude_deg);
        let lon_sign = sign(self.longitude_deg);
        let lat_abs = self.latitude_deg.abs();
        let lon_abs = self.longitude_deg.abs();

        if let Some(alt) = self.altitude_m {
            let alt_sign = sign(alt);
            let alt_abs = alt.abs();
            format!("{lat_sign}{lat_abs:09.6}{lon_sign}{lon_abs:010.6}{alt_sign}{alt_abs:0.1}/")
        } else {
            format!("{lat_sign}{lat_abs:09.6}{lon_sign}{lon_abs:010.6}/")
        }
    }

    /// Parses coordinates from standard ISO-6709 string format.
    ///
    /// # Errors
    ///
    /// Returns [`CaptureErrorKind::Decode`] if the format is invalid or values are out of range.
    pub fn from_iso6709(s: &str) -> Result<Self, CaptureError> {
        let trimmed = s.trim().trim_end_matches('/');
        if trimmed.len() < 8 {
            return Err(CaptureError::new(
                CaptureErrorKind::Decode,
                format!("ISO-6709 coordinate string '{s}' is too short"),
            ));
        }

        // Must start with + or -
        if !trimmed.starts_with('+') && !trimmed.starts_with('-') {
            return Err(CaptureError::new(
                CaptureErrorKind::Decode,
                format!("ISO-6709 coordinate string '{s}' must start with '+' or '-'"),
            ));
        }

        // Find the second sign (+ or -) that separates latitude and longitude
        let lon_sign_idx = trimmed[1..]
            .find(['+', '-'])
            .map(|idx| idx + 1)
            .ok_or_else(|| {
                CaptureError::new(
                    CaptureErrorKind::Decode,
                    format!("missing longitude sign in ISO-6709 string '{s}'"),
                )
            })?;

        let lat_str = &trimmed[..lon_sign_idx];
        let rest = &trimmed[lon_sign_idx..];

        // Check if there is an altitude sign
        let (lon_str, alt_str) = if let Some(alt_sign_offset) = rest[1..].find(['+', '-']) {
            let alt_idx = alt_sign_offset + 1;
            (&rest[..alt_idx], Some(&rest[alt_idx..]))
        } else {
            (rest, None)
        };

        let lat = parse_iso6709_component(lat_str, "latitude")?;
        let lon = parse_iso6709_component(lon_str, "longitude")?;
        let alt = alt_str
            .map(|s| parse_iso6709_component(s, "altitude"))
            .transpose()?;

        Self::new(lat, lon, alt)
    }
}

fn parse_iso6709_component(s: &str, label: &str) -> Result<f64, CaptureError> {
    s.parse().map_err(|err| {
        CaptureError::new(
            CaptureErrorKind::Decode,
            format!("invalid {label} '{s}' in ISO-6709: {err}"),
        )
    })
}

// SAFETY-OF-CAST: Degrees and minutes fit losslessly into u32. Seconds * 10,000 fits in u32 (max 600,000).
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "deg fits in [0, 180], min in [0, 59], sec_10000 in [0, 600000]"
)]
fn decimal_to_dms_rationals(decimal_deg: f64) -> [(u32, u32); 3] {
    let abs_val = decimal_deg.abs();
    let deg = abs_val.floor();
    let rem_min = (abs_val - deg) * MINUTES_PER_DEGREE;
    let min = rem_min.floor();
    let rem_sec = (rem_min - min) * SECONDS_PER_MINUTE;
    let sec_scaled = (rem_sec * EXIF_GPS_SECONDS_SCALE).round();

    let deg_u32 = deg as u32;
    let min_u32 = min as u32;
    let sec_u32 = (sec_scaled as u32).min(599_999);

    [
        (deg_u32, 1),
        (min_u32, 1),
        (sec_u32, EXIF_GPS_SECONDS_DENOM),
    ]
}

// SAFETY-OF-CAST: Altitude magnitude in mm is clamped to u32::MAX.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to u32::MAX before casting"
)]
fn altitude_to_rational(altitude_m: f64) -> (u32, u32) {
    let abs_mm = (altitude_m.abs() * EXIF_GPS_ALTITUDE_SCALE).round();
    let clamped_mm = abs_mm.clamp(0.0, f64::from(u32::MAX)) as u32;
    (clamped_mm, EXIF_GPS_ALTITUDE_DENOM)
}

/// Reconstructs a decimal degree coordinate from EXIF DMS rationals and reference character.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Decode`] if rationals have zero denominators or values are invalid.
pub fn dms_rationals_to_decimal(dms: &[(u32, u32)], ref_char: char) -> Result<f64, CaptureError> {
    if dms.len() < 3 {
        return Err(CaptureError::new(
            CaptureErrorKind::Decode,
            "EXIF DMS requires at least 3 rational pairs [deg, min, sec]",
        ));
    }
    for (idx, &(_, den)) in dms.iter().take(3).enumerate() {
        if den == 0 {
            return Err(CaptureError::new(
                CaptureErrorKind::Decode,
                format!("EXIF DMS element {idx} has zero denominator"),
            ));
        }
    }

    let deg = f64::from(dms[0].0) / f64::from(dms[0].1);
    let min = f64::from(dms[1].0) / f64::from(dms[1].1);
    let sec = f64::from(dms[2].0) / f64::from(dms[2].1);

    let total_abs =
        deg + (min / MINUTES_PER_DEGREE) + (sec / (MINUTES_PER_DEGREE * SECONDS_PER_MINUTE));

    let is_negative = match ref_char.to_ascii_uppercase() {
        'S' | 'W' => true,
        'N' | 'E' => false,
        other => {
            return Err(CaptureError::new(
                CaptureErrorKind::Decode,
                format!("unrecognized EXIF GPS reference character '{other}'"),
            ));
        }
    };

    Ok(if is_negative { -total_abs } else { total_abs })
}

/// Reconstructs altitude in meters from EXIF rational and reference code.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Decode`] if denominator is zero.
pub fn altitude_rational_to_meters(num: u32, den: u32, alt_ref: u8) -> Result<f64, CaptureError> {
    if den == 0 {
        return Err(CaptureError::new(
            CaptureErrorKind::Decode,
            "EXIF altitude rational has zero denominator",
        ));
    }
    let abs_m = f64::from(num) / f64::from(den);
    Ok(if alt_ref == GPS_ALTITUDE_REF_BELOW_SEA_LEVEL {
        -abs_m
    } else {
        abs_m
    })
}

#[cfg(test)]
mod tests;
