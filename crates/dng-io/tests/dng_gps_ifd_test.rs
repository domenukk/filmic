//! Gate R tests verifying DNG `GPSInfoIFD` (`0x8825`) writer emission, UTC timestamp/datestamp
//! tags (`0x0007`/`0x001D`), archival stamping, and removal without pixel-strip corruption.

use std::borrow::Cow;

use dng_io::{
    ArchivalDngOutcome, BayerCfa, DngCompressionMode, DngGps, DngOrientation, DngSize,
    DngTimestamp, SensorBlackLevels, SensorDngMetadata, TAG_GPS_IFD_POINTER, decode_dng_mosaic,
    finalize_archival_dng_bytes_with_gps, stamp_dng_gps_bytes, write_mosaic_dng,
};

const TEST_SIZE: DngSize = DngSize {
    width: 16,
    height: 12,
};
const ZURICH_LAT: f64 = 47.376_912;
const ZURICH_LON: f64 = 8.541_734;
const ZURICH_ALT_M: f64 = 408.25;
// 2026-07-15 14:25:36 UTC
const ZURICH_UTC_UNIX_S: u64 = 1_784_125_536;
const SYDNEY_LAT: f64 = -33.868_820;
const SYDNEY_LON: f64 = 151.209_295;
const BELOW_SEA_ALT_M: f64 = -15.5;

fn synthetic_mosaic_bytes() -> (Vec<u16>, Vec<u8>) {
    let px = (TEST_SIZE.width * TEST_SIZE.height) as usize;
    let samples: Vec<u16> = (0..px)
        .map(|i| u16::try_from(64 + (i * 17) % 900).expect("10-bit sample"))
        .collect();
    let le: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    (samples, le)
}

fn find_ifd0_tag(bytes: &[u8], target_tag: u16) -> Option<u32> {
    let first_ifd = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    let count = usize::from(u16::from_le_bytes([bytes[first_ifd], bytes[first_ifd + 1]]));
    for idx in 0..count {
        let off = first_ifd + 2 + idx * 12;
        let tag = u16::from_le_bytes([bytes[off], bytes[off + 1]]);
        if tag == target_tag {
            return Some(u32::from_le_bytes([
                bytes[off + 8],
                bytes[off + 9],
                bytes[off + 10],
                bytes[off + 11],
            ]));
        }
    }
    None
}

fn read_gps_ifd_tags(bytes: &[u8]) -> Option<(Vec<u16>, Option<String>)> {
    let gps_off = find_ifd0_tag(bytes, TAG_GPS_IFD_POINTER)? as usize;
    let count = usize::from(u16::from_le_bytes([bytes[gps_off], bytes[gps_off + 1]]));
    let mut tags = Vec::with_capacity(count);
    let mut date_stamp = None;
    for idx in 0..count {
        let off = gps_off + 2 + idx * 12;
        let tag = u16::from_le_bytes([bytes[off], bytes[off + 1]]);
        let len = u32::from_le_bytes([
            bytes[off + 4],
            bytes[off + 5],
            bytes[off + 6],
            bytes[off + 7],
        ]) as usize;
        let val_off = u32::from_le_bytes([
            bytes[off + 8],
            bytes[off + 9],
            bytes[off + 10],
            bytes[off + 11],
        ]) as usize;
        tags.push(tag);
        if tag == 0x001D && len > 4 && val_off + len <= bytes.len() {
            let raw = &bytes[val_off..val_off + len];
            date_stamp = Some(
                String::from_utf8_lossy(raw)
                    .trim_end_matches('\0')
                    .to_string(),
            );
        }
    }
    Some((tags, date_stamp))
}

#[test]
fn write_mosaic_dng_emits_gps_subifd_with_utc_timestamp_and_date_stamp() {
    let (samples, raw_le) = synthetic_mosaic_bytes();
    let gps = DngGps {
        latitude_deg: ZURICH_LAT,
        longitude_deg: ZURICH_LON,
        altitude_m: Some(ZURICH_ALT_M),
        timestamp_utc_unix_s: Some(ZURICH_UTC_UNIX_S),
    };
    let meta = SensorDngMetadata {
        make: "Filmic",
        model: "GpsTest",
        unique_camera_model: "Filmic GpsTest",
        cfa: BayerCfa::Rggb,
        orientation: DngOrientation::TopLeft,
        black_levels: SensorBlackLevels::Scalar(64),
        camera_white_level: Some(1023),
        gps: Some(gps),
        compression: DngCompressionMode::ArchivalLossless,
        ..SensorDngMetadata::default()
    };
    let mut dng = Vec::new();
    write_mosaic_dng(&mut dng, &raw_le, TEST_SIZE, &meta).expect("write DNG with GPS");

    let (tags, date_stamp) = read_gps_ifd_tags(&dng).expect("GPSInfoIFD 0x8825 must be present");
    assert_eq!(
        tags,
        vec![
            0x0000, 0x0001, 0x0002, 0x0003, 0x0004, 0x0005, 0x0006, 0x0007, 0x001D
        ]
    );
    assert_eq!(date_stamp.as_deref(), Some("2026:07:15"));

    let inspected = img_meta::inspect_exif(&dng);
    let parsed_gps = inspected.gps.expect("img-meta must parse DNG GPSInfoIFD");
    assert!((parsed_gps.latitude_deg - ZURICH_LAT).abs() < 1.0e-5);
    assert!((parsed_gps.longitude_deg - ZURICH_LON).abs() < 1.0e-5);
    assert!((parsed_gps.altitude_m.expect("altitude") - ZURICH_ALT_M).abs() < 0.01);

    let decoded = decode_dng_mosaic(&dng).expect("decode DNG pixels");
    assert_eq!(decoded.samples, samples);
}

#[test]
fn stamp_and_remove_dng_gps_and_archival_finalize_preserve_pixels() {
    let (samples, raw_le) = synthetic_mosaic_bytes();
    let staging_meta = SensorDngMetadata {
        make: "Filmic",
        model: "ArchivalGps",
        unique_camera_model: "Filmic ArchivalGps",
        cfa: BayerCfa::Rggb,
        orientation: DngOrientation::TopLeft,
        black_levels: SensorBlackLevels::Scalar(64),
        camera_white_level: Some(1023),
        compression: DngCompressionMode::FastCaptureStaging,
        ..SensorDngMetadata::default()
    };
    let mut staged = Vec::new();
    write_mosaic_dng(&mut staged, &raw_le, TEST_SIZE, &staging_meta).expect("write staged DNG");
    assert!(find_ifd0_tag(&staged, TAG_GPS_IFD_POINTER).is_none());

    let zurich = DngGps {
        latitude_deg: ZURICH_LAT,
        longitude_deg: ZURICH_LON,
        altitude_m: Some(ZURICH_ALT_M),
        timestamp_utc_unix_s: Some(ZURICH_UTC_UNIX_S),
    };
    let capture_ts = DngTimestamp::new(1_784_125_536_250, 120);
    let archived = finalize_archival_dng_bytes_with_gps(&staged, Some(capture_ts), Some(zurich))
        .expect("archival compress + timestamp + GPS");
    assert_eq!(archived.outcome, ArchivalDngOutcome::Compressed);
    assert!(archived.capture_time_stamped);
    let parsed = img_meta::inspect_exif(&archived.bytes)
        .gps
        .expect("GPS stamped during archival finalize");
    assert!((parsed.latitude_deg - ZURICH_LAT).abs() < 1.0e-5);

    let sydney = DngGps {
        latitude_deg: SYDNEY_LAT,
        longitude_deg: SYDNEY_LON,
        altitude_m: Some(BELOW_SEA_ALT_M),
        timestamp_utc_unix_s: None,
    };
    let replaced = stamp_dng_gps_bytes(&archived.bytes, Some(sydney)).expect("replace GPS");
    assert!(matches!(replaced, Cow::Owned(_)));
    let parsed_sydney = img_meta::inspect_exif(&replaced)
        .gps
        .expect("replaced GPS readable");
    assert!((parsed_sydney.latitude_deg - SYDNEY_LAT).abs() < 1.0e-5);
    assert!((parsed_sydney.longitude_deg - SYDNEY_LON).abs() < 1.0e-5);
    assert!((parsed_sydney.altitude_m.expect("below-sea alt") - BELOW_SEA_ALT_M).abs() < 0.01);

    let unchanged = stamp_dng_gps_bytes(&replaced, Some(sydney)).expect("idempotent GPS stamp");
    assert!(matches!(unchanged, Cow::Borrowed(_)));

    let stripped = stamp_dng_gps_bytes(&replaced, None).expect("remove GPS 0x8825");
    assert!(matches!(stripped, Cow::Owned(_)));
    assert!(find_ifd0_tag(&stripped, TAG_GPS_IFD_POINTER).is_none());
    assert!(img_meta::inspect_exif(&stripped).gps.is_none());

    let decoded = decode_dng_mosaic(&stripped).expect("pixels survive all GPS edits");
    assert_eq!(decoded.samples, samples);
}
