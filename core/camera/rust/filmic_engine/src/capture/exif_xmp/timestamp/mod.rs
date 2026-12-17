//! Unified capture timestamp (`S41.1` items 4 & 5): a Unix instant plus the photographer's UTC
//! offset, rendered as **local civil time** everywhere it is shown or embedded — EXIF
//! `DateTimeOriginal` / `OffsetTimeOriginal` / `SubSecTimeOriginal` in JPEG, WebP, and DNG, and
//! the `FMC_YYYYMMDD_HHMMSS` media file stem — so every artefact of a frame carries the exact same
//! capture instant with zero drift.

use serde::{Deserialize, Serialize};

use crate::constants::{
    MILLIS_PER_MINUTE_I64, MINUTES_PER_HOUR_I16, civil_ymdhms_to_unix_seconds,
    clamp_utc_offset_minutes, format_exif_datetime_local, format_exif_offset_time,
    format_exif_subsec_millis, unix_ms_to_local_ymdhms,
};

/// Media file-name prefix shared by Filmic Camera photos, DNGs, videos, and sidecars (`FMC`).
pub const FMC_MEDIA_PREFIX: &str = "FMC";

/// First same-second burst sequence number; larger values append `_NN` to the stem.
pub const FMC_FIRST_SEQUENCE: u32 = 1;

/// Number of whitespace/colon separated fields in an EXIF `DateTime*` value.
const EXIF_DATETIME_FIELD_COUNT: usize = 6;
/// Number of colon separated fields in an EXIF `OffsetTime*` value (`HH:MM`).
const EXIF_OFFSET_FIELD_COUNT: usize = 2;
/// Number of significant `SubSecTime*` digits kept (milliseconds).
const SUBSEC_MILLI_DIGITS: usize = 3;
/// Decimal radix used when scaling `SubSecTime*` digits.
const DECIMAL_RADIX: i64 = 10;
/// Milliseconds per second.
const MILLIS_PER_SECOND: i64 = 1_000;

/// Capture instant (`unix_epoch_ms`) plus the local UTC offset (`utc_offset_minutes`) in effect
/// where the frame was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CaptureTimestamp {
    /// Milliseconds since the Unix epoch (UTC).
    pub unix_epoch_ms: i64,
    /// Local offset from UTC in minutes (e.g. `+120` for CEST, `-420` for PDT).
    pub utc_offset_minutes: i16,
}

impl CaptureTimestamp {
    /// Builds a timestamp, clamping `utc_offset_minutes` to `UTC-12:00..=UTC+14:00`.
    #[must_use]
    pub fn new(unix_epoch_ms: i64, utc_offset_minutes: i16) -> Self {
        Self {
            unix_epoch_ms,
            utc_offset_minutes: clamp_utc_offset_minutes(utc_offset_minutes),
        }
    }
}

impl From<CaptureTimestamp> for dng_io::DngTimestamp {
    fn from(ts: CaptureTimestamp) -> Self {
        Self {
            unix_epoch_ms: ts.unix_epoch_ms,
            utc_offset_minutes: ts.utc_offset_minutes,
        }
    }
}

impl From<dng_io::DngTimestamp> for CaptureTimestamp {
    fn from(ts: dng_io::DngTimestamp) -> Self {
        Self::new(ts.unix_epoch_ms, ts.utc_offset_minutes)
    }
}

impl CaptureTimestamp {
    /// Local civil `(year, month, day, hour, minute, second)` of the capture.
    #[must_use]
    pub fn local_ymdhms(self) -> (i32, u8, u8, u8, u8, u8) {
        unix_ms_to_local_ymdhms(self.unix_epoch_ms, self.utc_offset_minutes)
    }

    /// EXIF `DateTime*` value in local civil time (`"YYYY:MM:DD HH:MM:SS"`).
    #[must_use]
    pub fn exif_datetime(self) -> String {
        format_exif_datetime_local(self.unix_epoch_ms, self.utc_offset_minutes)
    }

    /// EXIF `OffsetTime*` value (`"+HH:MM"` / `"-HH:MM"`).
    #[must_use]
    pub fn exif_offset(self) -> String {
        format_exif_offset_time(self.utc_offset_minutes)
    }

    /// EXIF `SubSecTime*` value (milliseconds, `"042"`).
    #[must_use]
    pub fn exif_subsec(self) -> String {
        format_exif_subsec_millis(self.unix_epoch_ms)
    }

    /// Reconstructs a timestamp from EXIF `DateTimeOriginal` (local civil), optional
    /// `OffsetTimeOriginal` (missing = UTC), and optional `SubSecTimeOriginal` fields.
    #[must_use]
    pub fn from_exif_fields(
        datetime: &str,
        offset: Option<&str>,
        subsec: Option<&str>,
    ) -> Option<Self> {
        let local_seconds = parse_exif_datetime_seconds(datetime)?;
        let utc_offset_minutes = match offset {
            Some(text) => parse_exif_offset_minutes(text)?,
            None => 0,
        };
        let millis = subsec.map_or(0, parse_exif_subsec_millis);
        let local_ms = local_seconds
            .checked_mul(MILLIS_PER_SECOND)?
            .checked_add(millis)?;
        let offset_ms = i64::from(utc_offset_minutes).checked_mul(MILLIS_PER_MINUTE_I64)?;
        Some(Self::new(
            local_ms.checked_sub(offset_ms)?,
            utc_offset_minutes,
        ))
    }
}

fn clean_exif_text(text: &str) -> &str {
    text.trim_end_matches('\0').trim()
}

fn parse_exif_datetime_seconds(datetime: &str) -> Option<i64> {
    let fields: Vec<&str> = clean_exif_text(datetime).split([':', ' ']).collect();
    let [year, month, day, hour, minute, second] =
        <[&str; EXIF_DATETIME_FIELD_COUNT]>::try_from(fields).ok()?;
    civil_ymdhms_to_unix_seconds(
        year.parse().ok()?,
        month.parse().ok()?,
        day.parse().ok()?,
        hour.parse().ok()?,
        minute.parse().ok()?,
        second.parse().ok()?,
    )
}

fn parse_exif_offset_minutes(offset: &str) -> Option<i16> {
    let text = clean_exif_text(offset);
    let (negative, body) = match text.split_at_checked(1)? {
        ("+", rest) => (false, rest),
        ("-", rest) => (true, rest),
        _ => return None,
    };
    let fields: Vec<&str> = body.split(':').collect();
    let [hours_text, minutes_text] = <[&str; EXIF_OFFSET_FIELD_COUNT]>::try_from(fields).ok()?;
    let hours = hours_text.parse::<i16>().ok()?;
    let minutes = minutes_text.parse::<i16>().ok()?;
    let magnitude = hours
        .checked_mul(MINUTES_PER_HOUR_I16)?
        .checked_add(minutes)?;
    Some(clamp_utc_offset_minutes(if negative {
        -magnitude
    } else {
        magnitude
    }))
}

fn parse_exif_subsec_millis(subsec: &str) -> i64 {
    clean_exif_text(subsec)
        .bytes()
        .take_while(u8::is_ascii_digit)
        .chain(std::iter::repeat(b'0'))
        .take(SUBSEC_MILLI_DIGITS)
        .fold(0, |acc, digit| {
            acc * DECIMAL_RADIX + i64::from(digit - b'0')
        })
}

/// Formats the canonical media stem `FMC_YYYYMMDD_HHMMSS` in **local civil time**, appending a
/// two-digit `_NN` suffix for same-second burst frames (`sequence > 1`).
#[must_use]
pub fn format_fmc_capture_stem(timestamp: CaptureTimestamp, sequence: u32) -> String {
    let (year, month, day, hour, minute, second) = timestamp.local_ymdhms();
    let base =
        format!("{FMC_MEDIA_PREFIX}_{year:04}{month:02}{day:02}_{hour:02}{minute:02}{second:02}");
    if sequence > FMC_FIRST_SEQUENCE {
        format!("{base}_{sequence:02}")
    } else {
        base
    }
}

#[cfg(test)]
mod tests;
