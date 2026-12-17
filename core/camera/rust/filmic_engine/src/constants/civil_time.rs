//! Civil calendar, UTC offset, and EXIF/ISO-8601 timestamp conversion constants and pure helpers.

/// Milliseconds per second (`1_000`) for integer Unix timestamp arithmetic.
pub const MILLIS_PER_SECOND_I64: i64 = 1_000;
const SECONDS_PER_MINUTE_I64: i64 = 60;
const SECONDS_PER_HOUR_I64: i64 = 3_600;
const SECONDS_PER_DAY_I64: i64 = 86_400;
const UNIX_EPOCH_CIVIL_DAYS_OFFSET: i64 = 719_468;
const DAYS_PER_400Y_ERA: i64 = 146_097;
const LAST_DAY_OF_400Y_ERA: i64 = 146_096;
const DAYS_PER_100Y_CENTURY: i64 = 36_524;
const DAYS_PER_4Y_CYCLE: i64 = 1_460;
const DAYS_PER_COMMON_YEAR: i64 = 365;
const YEARS_PER_ERA: i64 = 400;
const YEARS_PER_CENTURY: i64 = 100;
const YEARS_PER_LEAP_CYCLE: i64 = 4;
const MARCH_MONTH_BLOCK_DAYS: i64 = 153;
const MARCH_MONTH_CYCLE: i64 = 5;
const MARCH_MAX_PRIMARY_MONTH_INDEX: i64 = 10;
const MARCH_TO_JAN_MONTH_OFFSET: i64 = 3;
const JAN_FEB_MONTH_WRAP_OFFSET: i64 = 9;
const EXIF_MIN_YEAR: i64 = 0;
const EXIF_MAX_YEAR: i64 = 9_999;

/// Converts a Unix epoch timestamp in milliseconds into UTC `(year, month, day, hour, minute, second)`
/// using Howard Hinnant's civil-from-days algorithm.
#[must_use]
pub const fn unix_ms_to_utc_ymdhms(unix_timestamp_ms: i64) -> (i32, u8, u8, u8, u8, u8) {
    let total_secs = unix_timestamp_ms.div_euclid(MILLIS_PER_SECOND_I64);
    let days = total_secs.div_euclid(SECONDS_PER_DAY_I64);
    let day_secs = total_secs.rem_euclid(SECONDS_PER_DAY_I64);
    // SAFETY-OF-CAST: `day_secs` is in `0..86_400`, so `hour` is in `0..=23`,
    // `minute` is in `0..=59`, and `second` is in `0..=59`.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "Euclidean day_secs bounds hour to 0..=23 and minute/second to 0..=59"
    )]
    let (hour, minute, second) = (
        (day_secs / SECONDS_PER_HOUR_I64) as u8,
        ((day_secs % SECONDS_PER_HOUR_I64) / SECONDS_PER_MINUTE_I64) as u8,
        (day_secs % SECONDS_PER_MINUTE_I64) as u8,
    );

    let shifted_days = days + UNIX_EPOCH_CIVIL_DAYS_OFFSET;
    let era = shifted_days.div_euclid(DAYS_PER_400Y_ERA);
    let doe = shifted_days.rem_euclid(DAYS_PER_400Y_ERA);
    let yoe = (doe - doe / DAYS_PER_4Y_CYCLE + doe / DAYS_PER_100Y_CENTURY
        - doe / LAST_DAY_OF_400Y_ERA)
        / DAYS_PER_COMMON_YEAR;
    let base_year = yoe + era * YEARS_PER_ERA;
    let doy =
        doe - (DAYS_PER_COMMON_YEAR * yoe + yoe / YEARS_PER_LEAP_CYCLE - yoe / YEARS_PER_CENTURY);
    let mp = (MARCH_MONTH_CYCLE * doy + 2) / MARCH_MONTH_BLOCK_DAYS;
    // SAFETY-OF-CAST: Hinnant's civil-from-days yields `doy` in `0..=365` and `mp` in `0..=11`,
    // bounding `day` to `1..=31` and `month` to `1..=12`.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "civil-from-days bounds day to 1..=31 and month to 1..=12"
    )]
    let (day, month) = (
        (doy - (MARCH_MONTH_BLOCK_DAYS * mp + 2) / MARCH_MONTH_CYCLE + 1) as u8,
        (if mp < MARCH_MAX_PRIMARY_MONTH_INDEX {
            mp + MARCH_TO_JAN_MONTH_OFFSET
        } else {
            mp - JAN_FEB_MONTH_WRAP_OFFSET
        }) as u8,
    );
    let raw_year = base_year + if month <= 2 { 1 } else { 0 };
    let clamped_year = if raw_year < EXIF_MIN_YEAR {
        EXIF_MIN_YEAR
    } else if raw_year > EXIF_MAX_YEAR {
        EXIF_MAX_YEAR
    } else {
        raw_year
    };
    // SAFETY-OF-CAST: `clamped_year` is clamped to `EXIF_MIN_YEAR..=EXIF_MAX_YEAR` (`0..=9999`),
    // which fits losslessly in `i32`.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped_year is bounded to 0..=9999"
    )]
    let year = clamped_year as i32;
    (year, month, day, hour, minute, second)
}

/// Formats a Unix millisecond timestamp as an EXIF/TIFF 19-character UTC timestamp
/// (`"YYYY:MM:DD HH:MM:SS"`).
#[must_use]
pub fn format_exif_datetime_utc(unix_timestamp_ms: i64) -> String {
    format_exif_datetime_local(unix_timestamp_ms, 0)
}

/// Minutes per hour (`60`) for UTC offset arithmetic.
pub const MINUTES_PER_HOUR_I16: i16 = 60;

/// Milliseconds per minute (`60_000`) for UTC offset arithmetic.
pub const MILLIS_PER_MINUTE_I64: i64 = 60_000;

/// Westernmost civil UTC offset in minutes (`UTC-12:00`, Baker Island).
pub const MIN_UTC_OFFSET_MINUTES: i16 = -12 * MINUTES_PER_HOUR_I16;

/// Easternmost civil UTC offset in minutes (`UTC+14:00`, Line Islands).
pub const MAX_UTC_OFFSET_MINUTES: i16 = 14 * MINUTES_PER_HOUR_I16;

/// Number of calendar months (`12`).
const MONTHS_PER_YEAR: u8 = 12;
/// Largest valid day of a calendar month (`31`).
const MAX_DAY_OF_MONTH: u8 = 31;
/// Largest valid civil hour (`23`).
const MAX_CIVIL_HOUR: u8 = 23;
/// Largest valid civil minute (`59`).
const MAX_CIVIL_MINUTE: u8 = 59;
/// Largest valid civil second including a leap second (`60`).
const MAX_CIVIL_SECOND: u8 = 60;
/// Last month (`February`) that belongs to the previous March-based civil year.
const LAST_MONTH_OF_PREVIOUS_MARCH_YEAR: u8 = 2;

/// Clamps a UTC offset to the valid civil time-zone range `UTC-12:00..=UTC+14:00`.
#[must_use]
pub fn clamp_utc_offset_minutes(utc_offset_minutes: i16) -> i16 {
    utc_offset_minutes.clamp(MIN_UTC_OFFSET_MINUTES, MAX_UTC_OFFSET_MINUTES)
}

/// Converts a Unix epoch timestamp in milliseconds into **local civil**
/// `(year, month, day, hour, minute, second)` for a UTC offset in minutes (clamped to valid
/// time-zone bounds).
#[must_use]
pub fn unix_ms_to_local_ymdhms(
    unix_timestamp_ms: i64,
    utc_offset_minutes: i16,
) -> (i32, u8, u8, u8, u8, u8) {
    let offset_ms = i64::from(clamp_utc_offset_minutes(utc_offset_minutes)) * MILLIS_PER_MINUTE_I64;
    unix_ms_to_utc_ymdhms(unix_timestamp_ms.saturating_add(offset_ms))
}

/// Formats a Unix millisecond timestamp as an EXIF/TIFF 19-character **local civil** timestamp
/// (`"YYYY:MM:DD HH:MM:SS"`) for a UTC offset in minutes.
#[must_use]
pub fn format_exif_datetime_local(unix_timestamp_ms: i64, utc_offset_minutes: i16) -> String {
    let (year, month, day, hour, minute, second) =
        unix_ms_to_local_ymdhms(unix_timestamp_ms, utc_offset_minutes);
    format!("{year:04}:{month:02}:{day:02} {hour:02}:{minute:02}:{second:02}")
}

/// Formats a UTC offset in minutes as an EXIF 2.31 `OffsetTime*` string (`"+HH:MM"` /
/// `"-HH:MM"`), clamped to valid time-zone bounds.
#[must_use]
pub fn format_exif_offset_time(utc_offset_minutes: i16) -> String {
    let clamped = clamp_utc_offset_minutes(utc_offset_minutes);
    let sign = if clamped < 0 { '-' } else { '+' };
    let magnitude = clamped.unsigned_abs();
    let minutes_per_hour = MINUTES_PER_HOUR_I16.unsigned_abs();
    let hours = magnitude / minutes_per_hour;
    let minutes = magnitude % minutes_per_hour;
    format!("{sign}{hours:02}:{minutes:02}")
}

/// Formats the millisecond fraction of a Unix timestamp as an EXIF `SubSecTime*` string (`"042"`).
#[must_use]
pub fn format_exif_subsec_millis(unix_timestamp_ms: i64) -> String {
    format!("{:03}", unix_timestamp_ms.rem_euclid(MILLIS_PER_SECOND_I64))
}

/// Largest valid civil second when excluding leap seconds (`59`).
const MAX_STANDARD_CIVIL_SECOND: u8 = 59;
/// Days in February during a common Gregorian year (`28`).
const FEB_COMMON_DAYS: u8 = 28;
/// Days in February during a leap Gregorian year (`29`).
const FEB_LEAP_DAYS: u8 = 29;
/// Days in 30-day Gregorian months (`April`, `June`, `September`, `November`).
const SHORT_MONTH_DAYS: u8 = 30;
/// Minimum 4-digit civil year accepted by human timestamp parsers (`1`).
const MIN_HUMAN_CIVIL_YEAR: i32 = 1;
/// Maximum 4-digit civil year accepted by human timestamp parsers (`9999`).
const MAX_HUMAN_CIVIL_YEAR: i32 = 9_999;

/// Returns `true` when `year` is a proleptic Gregorian leap year.
#[must_use]
pub const fn is_gregorian_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

/// Returns the exact number of calendar days (`28..=31`) in `(year, month)`, or `0` if `month` is
/// outside `1..=12`.
#[must_use]
pub const fn days_in_gregorian_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => MAX_DAY_OF_MONTH,
        4 | 6 | 9 | 11 => SHORT_MONTH_DAYS,
        2 => {
            if is_gregorian_leap_year(year) {
                FEB_LEAP_DAYS
            } else {
                FEB_COMMON_DAYS
            }
        }
        _ => 0,
    }
}

/// Validates a real Gregorian calendar `(year, month, day)` in `0001..=9999` and strict civil
/// clock `(hour, minute, second)` in `00..=23 : 00..=59 : 00..=59`.
#[must_use]
pub const fn is_valid_civil_ymdhms(
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
) -> bool {
    if year < MIN_HUMAN_CIVIL_YEAR || year > MAX_HUMAN_CIVIL_YEAR {
        return false;
    }
    let max_day = days_in_gregorian_month(year, month);
    max_day > 0
        && day >= 1
        && day <= max_day
        && hour <= MAX_CIVIL_HOUR
        && minute <= MAX_CIVIL_MINUTE
        && second <= MAX_STANDARD_CIVIL_SECOND
}

/// Converts a civil `(year, month, day, hour, minute, second)` into seconds since the Unix epoch
/// (Howard Hinnant's days-from-civil), or `None` when a field is out of range.
#[must_use]
pub fn civil_ymdhms_to_unix_seconds(
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
) -> Option<i64> {
    if !(1..=MONTHS_PER_YEAR).contains(&month)
        || !(1..=MAX_DAY_OF_MONTH).contains(&day)
        || hour > MAX_CIVIL_HOUR
        || minute > MAX_CIVIL_MINUTE
        || second > MAX_CIVIL_SECOND
    {
        return None;
    }
    let march_year = i64::from(year) - i64::from(month <= LAST_MONTH_OF_PREVIOUS_MARCH_YEAR);
    let era = march_year.div_euclid(YEARS_PER_ERA);
    let yoe = march_year.rem_euclid(YEARS_PER_ERA);
    let month_i64 = i64::from(month);
    let march_month = if month > LAST_MONTH_OF_PREVIOUS_MARCH_YEAR {
        month_i64 - MARCH_TO_JAN_MONTH_OFFSET
    } else {
        month_i64 + JAN_FEB_MONTH_WRAP_OFFSET
    };
    let doy = (MARCH_MONTH_BLOCK_DAYS * march_month + 2) / MARCH_MONTH_CYCLE + i64::from(day) - 1;
    let doe =
        yoe * DAYS_PER_COMMON_YEAR + yoe / YEARS_PER_LEAP_CYCLE - yoe / YEARS_PER_CENTURY + doy;
    let days = era * DAYS_PER_400Y_ERA + doe - UNIX_EPOCH_CIVIL_DAYS_OFFSET;
    Some(
        days * SECONDS_PER_DAY_I64
            + i64::from(hour) * SECONDS_PER_HOUR_I64
            + i64::from(minute) * SECONDS_PER_MINUTE_I64
            + i64::from(second),
    )
}

const CIVIL_YEAR_DIGITS: usize = 4;
const CIVIL_TWO_DIGITS: usize = 2;
const CIVIL_SUBSEC_MILLI_DIGITS: usize = 3;
const CIVIL_DECIMAL_RADIX_I64: i64 = 10;
const CIVIL_COMPACT_OFFSET_LEN: usize = 4;

fn parse_exact_civil_digits<T: std::str::FromStr>(slice: &str, len: usize) -> Option<T> {
    (slice.len() == len && slice.bytes().all(|b| b.is_ascii_digit()))
        .then(|| slice.parse().ok())
        .flatten()
}

fn parse_explicit_civil_utc_offset(tz: &str) -> Option<i16> {
    if matches!(tz.to_ascii_lowercase().as_str(), "z" | "utc" | "gmt") {
        return Some(0);
    }
    let body = if tz.len() >= 3 && matches!(&tz.to_ascii_lowercase()[..3], "utc" | "gmt") {
        tz[3..].trim_start()
    } else {
        tz
    };
    let (neg, rest) = match body.split_at_checked(1)? {
        ("+", r) => (false, r),
        ("-", r) => (true, r),
        _ => return None,
    };
    let (hh, mm): (i16, i16) = if let Some((h, m)) = rest.split_once(':') {
        (
            parse_exact_civil_digits(h, CIVIL_TWO_DIGITS)?,
            parse_exact_civil_digits(m, CIVIL_TWO_DIGITS)?,
        )
    } else if rest.len() == CIVIL_COMPACT_OFFSET_LEN {
        (
            parse_exact_civil_digits(&rest[..CIVIL_TWO_DIGITS], CIVIL_TWO_DIGITS)?,
            parse_exact_civil_digits(&rest[CIVIL_TWO_DIGITS..], CIVIL_TWO_DIGITS)?,
        )
    } else {
        (parse_exact_civil_digits(rest, CIVIL_TWO_DIGITS)?, 0)
    };
    let max_offset_min = i16::from(MAX_CIVIL_MINUTE);
    let signed = (mm <= max_offset_min)
        .then(|| hh.checked_mul(MINUTES_PER_HOUR_I16)?.checked_add(mm))
        .flatten()?
        * if neg { -1 } else { 1 };
    (MIN_UTC_OFFSET_MINUTES..=MAX_UTC_OFFSET_MINUTES)
        .contains(&signed)
        .then_some(signed)
}

fn parse_civil_clock_fields(clock: &str) -> Option<(u8, u8, u8, i64)> {
    match *clock.split(':').collect::<Vec<_>>().as_slice() {
        [h, m] => Some((
            parse_exact_civil_digits(h, CIVIL_TWO_DIGITS)?,
            parse_exact_civil_digits(m, CIVIL_TWO_DIGITS)?,
            0,
            0,
        )),
        [h, m, sec_raw] => {
            let (s_part, ms) = if let Some((s, frac)) = sec_raw.split_once('.') {
                if frac.is_empty() || !frac.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                let ms = frac
                    .bytes()
                    .chain(std::iter::repeat(b'0'))
                    .take(CIVIL_SUBSEC_MILLI_DIGITS)
                    .fold(0_i64, |acc, b| {
                        acc * CIVIL_DECIMAL_RADIX_I64 + i64::from(b - b'0')
                    });
                (s, ms)
            } else {
                (sec_raw, 0)
            };
            Some((
                parse_exact_civil_digits(h, CIVIL_TWO_DIGITS)?,
                parse_exact_civil_digits(m, CIVIL_TWO_DIGITS)?,
                parse_exact_civil_digits(s_part, CIVIL_TWO_DIGITS)?,
                ms,
            ))
        }
        _ => None,
    }
}

/// Parses human civil date-time text (`"YYYY-MM-DD HH:MM[:SS]"`, `"YYYY:MM:DD HH:MM:SS"`, or
/// ISO-8601 `"YYYY-MM-DDTHH:MM:SS±HH:MM"` / `"Z"`) into `(unix_epoch_ms, utc_offset_minutes)`.
#[must_use]
pub fn parse_civil_datetime_to_unix_ms(
    input: &str,
    default_utc_offset_minutes: i16,
) -> Option<(i64, i16)> {
    let trimmed = input.trim();
    if !trimmed.is_ascii() {
        return None;
    }
    let sep_idx = trimmed.find(['T', 't', ' '])?;
    let date_str = &trimmed[..sep_idx];
    let date_sep = match (date_str.contains('-'), date_str.contains(':')) {
        (true, false) => '-',
        (false, true) => ':',
        _ => return None,
    };
    let [y_s, m_s, d_s] =
        <[&str; 3]>::try_from(date_str.split(date_sep).collect::<Vec<_>>()).ok()?;
    let (year, month, day) = (
        parse_exact_civil_digits::<i32>(y_s, CIVIL_YEAR_DIGITS)?,
        parse_exact_civil_digits::<u8>(m_s, CIVIL_TWO_DIGITS)?,
        parse_exact_civil_digits::<u8>(d_s, CIVIL_TWO_DIGITS)?,
    );
    let time_tz = if matches!(trimmed.as_bytes()[sep_idx], b'T' | b't') {
        &trimmed[sep_idx + 1..]
    } else {
        trimmed[sep_idx..].trim_start_matches(' ')
    };
    let tz_split = time_tz
        .find([' ', '+', '-', 'Z', 'z', 'U', 'u', 'G', 'g'])
        .unwrap_or(time_tz.len());
    let (clock_str, tz_raw) = time_tz.split_at(tz_split);
    let (hour, minute, second, millis) = parse_civil_clock_fields(clock_str)?;
    if !is_valid_civil_ymdhms(year, month, day, hour, minute, second) {
        return None;
    }
    let tz = tz_raw.trim();
    let offset_min = if tz.is_empty() {
        clamp_utc_offset_minutes(default_utc_offset_minutes)
    } else {
        parse_explicit_civil_utc_offset(tz)?
    };
    let local_ms = civil_ymdhms_to_unix_seconds(year, month, day, hour, minute, second)?
        .checked_mul(MILLIS_PER_SECOND_I64)?
        .checked_add(millis)?;
    let offset_ms = i64::from(offset_min).checked_mul(MILLIS_PER_MINUTE_I64)?;
    Some((local_ms.checked_sub(offset_ms)?, offset_min))
}
