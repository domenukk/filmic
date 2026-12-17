//! Civil EXIF `DateTimeOriginal` + `OffsetTimeOriginal` + `SubSecTimeOriginal` parser.

use serde::{Deserialize, Serialize};

/// Civil capture timestamp parsed from EXIF `DateTimeOriginal` / `DateTime`, optional
/// `OffsetTimeOriginal` (`±HH:MM`), and optional `SubSecTimeOriginal`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExifTimestamp {
    /// Milliseconds since `1970-01-01T00:00:00Z`.
    pub unix_epoch_ms: i64,
    /// Signed local UTC offset in minutes (`[-840, +840]`; `0` when unspecified).
    pub utc_offset_minutes: i16,
}

impl ExifTimestamp {
    /// Parses an EXIF `"YYYY:MM:DD HH:MM:SS"` (or ISO `"YYYY-MM-DDTHH:MM:SS"`) timestamp with
    /// optional `offset_text` (`"+01:00"`, `"-05:30"`, `"Z"`) and `subsec_text` (`"250"` -> `250 ms`).
    #[must_use]
    pub fn parse_exif_fields(
        datetime_text: &str,
        offset_text: Option<&str>,
        subsec_text: Option<&str>,
    ) -> Option<Self> {
        let trimmed = datetime_text.trim();
        if trimmed.len() < 19 {
            return None;
        }
        let year: i32 = trimmed.get(0..4)?.parse().ok()?;
        let month: u32 = trimmed.get(5..7)?.parse().ok()?;
        let day: u32 = trimmed.get(8..10)?.parse().ok()?;
        let hour: u32 = trimmed.get(11..13)?.parse().ok()?;
        let minute: u32 = trimmed.get(14..16)?.parse().ok()?;
        let second: u32 = trimmed.get(17..19)?.parse().ok()?;
        if !(1..=9999).contains(&year)
            || !(1..=12).contains(&month)
            || !(1..=max_days_in_month(year, month)).contains(&day)
            || hour > 23
            || minute > 59
            || second > 60
        {
            return None;
        }
        let days = days_from_civil(year, month, day);
        let local_secs = days.checked_mul(86_400)?.checked_add(
            i64::from(hour) * 3_600 + i64::from(minute) * 60 + i64::from(second.min(59)),
        )?;
        let offset_mins = offset_text.and_then(parse_utc_offset_minutes).unwrap_or(0);
        let utc_secs = local_secs.checked_sub(i64::from(offset_mins) * 60)?;
        let millis = subsec_text.map_or(0_i64, parse_subsec_millis);
        Some(Self {
            unix_epoch_ms: utc_secs.checked_mul(1_000)?.checked_add(millis)?,
            utc_offset_minutes: offset_mins,
        })
    }
}

const fn is_leap_year(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0)
}

const fn max_days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Howard Hinnant civil-to-days algorithm (`1970-01-01` -> `0`).
fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn parse_utc_offset_minutes(raw: &str) -> Option<i16> {
    let s = raw.trim();
    if s.eq_ignore_ascii_case("Z") {
        return Some(0);
    }
    let sign: i16 = match s.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let rest = &s[1..];
    let (hh_str, mm_str) = if let Some(pair) = rest.split_once(':') {
        pair
    } else if rest.len() == 4 {
        (&rest[0..2], &rest[2..4])
    } else {
        return None;
    };
    let hh: i16 = hh_str.parse().ok()?;
    let mm: i16 = mm_str.parse().ok()?;
    if !(0..=14).contains(&hh) || !(0..=59).contains(&mm) {
        return None;
    }
    let total = sign * (hh * 60 + mm);
    (-840..=840).contains(&total).then_some(total)
}

fn parse_subsec_millis(raw: &str) -> i64 {
    let digits: Vec<u8> = raw.bytes().take_while(u8::is_ascii_digit).take(3).collect();
    if digits.is_empty() {
        return 0;
    }
    let mut val = 0_i64;
    for &b in &digits {
        val = val * 10 + i64::from(b - b'0');
    }
    for _ in digits.len()..3 {
        val *= 10;
    }
    val
}
