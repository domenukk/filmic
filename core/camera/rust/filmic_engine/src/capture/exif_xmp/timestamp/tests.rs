use super::*;
use crate::constants::{MAX_UTC_OFFSET_MINUTES, MIN_UTC_OFFSET_MINUTES};

/// `2023-11-14T22:13:20.123Z`.
const SAMPLE_UNIX_MS: i64 = 1_700_000_000_123;
/// Central European Summer Time (`UTC+02:00`), rolling the civil date over to the next day.
const CEST_OFFSET_MINUTES: i16 = 120;
/// Pacific Standard Time (`UTC-08:00`).
const PST_OFFSET_MINUTES: i16 = -480;
/// India Standard Time (`UTC+05:30`), a half-hour zone.
const IST_OFFSET_MINUTES: i16 = 330;
/// Out-of-range offset (`UTC+23:00`) that must clamp to `UTC+14:00`.
const INVALID_EAST_OFFSET_MINUTES: i16 = 1_380;
/// Millisecond fraction of [`SAMPLE_UNIX_MS`].
const SAMPLE_MILLIS_FRACTION: i64 = 123;
/// `SubSecTime = "5"` means five tenths of a second.
const HALF_SECOND_MS: i64 = 500;
/// Second burst frame within the same second.
const SECOND_BURST_FRAME: u32 = 2;
/// Twelfth burst frame within the same second.
const TWELFTH_BURST_FRAME: u32 = 12;

#[test]
fn fmc_stem_uses_local_civil_time_and_burst_suffix() {
    let cest = CaptureTimestamp::new(SAMPLE_UNIX_MS, CEST_OFFSET_MINUTES);
    assert_eq!(format_fmc_capture_stem(cest, 0), "FMC_20231115_001320");
    assert_eq!(
        format_fmc_capture_stem(cest, FMC_FIRST_SEQUENCE),
        "FMC_20231115_001320"
    );
    assert_eq!(
        format_fmc_capture_stem(cest, SECOND_BURST_FRAME),
        "FMC_20231115_001320_02"
    );
    assert_eq!(
        format_fmc_capture_stem(cest, TWELFTH_BURST_FRAME),
        "FMC_20231115_001320_12"
    );
    let pst = CaptureTimestamp::new(SAMPLE_UNIX_MS, PST_OFFSET_MINUTES);
    assert_eq!(format_fmc_capture_stem(pst, 0), "FMC_20231114_141320");
}

#[test]
fn exif_strings_render_local_datetime_offset_and_subsec() {
    let ist = CaptureTimestamp::new(SAMPLE_UNIX_MS, IST_OFFSET_MINUTES);
    assert_eq!(ist.exif_datetime(), "2023:11:15 03:43:20");
    assert_eq!(ist.exif_offset(), "+05:30");
    assert_eq!(ist.exif_subsec(), "123");
    let pst = CaptureTimestamp::new(SAMPLE_UNIX_MS, PST_OFFSET_MINUTES);
    assert_eq!(pst.exif_offset(), "-08:00");
    let utc = CaptureTimestamp::new(SAMPLE_UNIX_MS, 0);
    assert_eq!(utc.exif_offset(), "+00:00");
    assert_eq!(utc.exif_datetime(), "2023:11:14 22:13:20");
}

#[test]
fn offsets_clamp_to_valid_time_zone_bounds() {
    let clamped = CaptureTimestamp::new(SAMPLE_UNIX_MS, INVALID_EAST_OFFSET_MINUTES);
    assert_eq!(clamped.utc_offset_minutes, MAX_UTC_OFFSET_MINUTES);
    assert_eq!(clamped.exif_offset(), "+14:00");
    let west = CaptureTimestamp::new(SAMPLE_UNIX_MS, -INVALID_EAST_OFFSET_MINUTES);
    assert_eq!(west.utc_offset_minutes, MIN_UTC_OFFSET_MINUTES);
    assert_eq!(west.exif_offset(), "-12:00");
}

#[test]
fn exif_fields_round_trip_to_the_exact_instant() {
    for offset in [
        0,
        CEST_OFFSET_MINUTES,
        PST_OFFSET_MINUTES,
        IST_OFFSET_MINUTES,
    ] {
        let original = CaptureTimestamp::new(SAMPLE_UNIX_MS, offset);
        let parsed = CaptureTimestamp::from_exif_fields(
            &original.exif_datetime(),
            Some(&original.exif_offset()),
            Some(&original.exif_subsec()),
        )
        .unwrap();
        assert_eq!(parsed, original, "offset {offset}");
    }
}

#[test]
fn exif_field_parser_handles_nul_padding_missing_offset_and_garbage() {
    let parsed =
        CaptureTimestamp::from_exif_fields("2023:11:14 22:13:20\0", None, Some("5\0")).unwrap();
    assert_eq!(parsed.utc_offset_minutes, 0);
    assert_eq!(
        parsed.unix_epoch_ms,
        SAMPLE_UNIX_MS - SAMPLE_MILLIS_FRACTION + HALF_SECOND_MS
    );
    assert!(CaptureTimestamp::from_exif_fields("2023:13:14 22:13:20", None, None).is_none());
    assert!(CaptureTimestamp::from_exif_fields("not a date", None, None).is_none());
    assert!(
        CaptureTimestamp::from_exif_fields("2023:11:14 22:13:20", Some("0200"), None).is_none()
    );
}
