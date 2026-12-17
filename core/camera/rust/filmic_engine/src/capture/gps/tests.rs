use super::*;

const EPSILON: f64 = 0.0001;

#[test]
fn test_gps_coordinates_validation_and_dms_roundtrip() {
    // Zurich, Switzerland: 47.3769° N, 8.5417° E, 408.0m
    let zurich = GpsCoordinates::new(47.3769, 8.5417, Some(408.0)).unwrap();
    assert_eq!(zurich.latitude_ref(), 'N');
    assert_eq!(zurich.longitude_ref(), 'E');
    assert_eq!(
        zurich.altitude_ref(),
        Some(GPS_ALTITUDE_REF_ABOVE_SEA_LEVEL)
    );

    let lat_dms = zurich.latitude_dms_rationals();
    let lon_dms = zurich.longitude_dms_rationals();
    let alt_rat = zurich.altitude_rational().unwrap();

    let roundtrip_lat = dms_rationals_to_decimal(&lat_dms, 'N').unwrap();
    let roundtrip_lon = dms_rationals_to_decimal(&lon_dms, 'E').unwrap();
    let roundtrip_alt = altitude_rational_to_meters(alt_rat.0, alt_rat.1, 0).unwrap();

    assert!((roundtrip_lat - 47.3769).abs() < EPSILON);
    assert!((roundtrip_lon - 8.5417).abs() < EPSILON);
    assert!((roundtrip_alt - 408.0).abs() < 0.01);
}

#[test]
fn test_gps_negative_coordinates_southern_and_western_hemispheres() {
    // Santiago, Chile: -33.4489° S, -70.6693° W, 570.0m
    let santiago = GpsCoordinates::new(-33.4489, -70.6693, Some(570.0)).unwrap();
    assert_eq!(santiago.latitude_ref(), 'S');
    assert_eq!(santiago.longitude_ref(), 'W');

    let lat_dms = santiago.latitude_dms_rationals();
    let lon_dms = santiago.longitude_dms_rationals();

    let roundtrip_lat = dms_rationals_to_decimal(&lat_dms, 'S').unwrap();
    let roundtrip_lon = dms_rationals_to_decimal(&lon_dms, 'W').unwrap();

    assert!((roundtrip_lat - -33.4489).abs() < EPSILON);
    assert!((roundtrip_lon - -70.6693).abs() < EPSILON);
}

#[test]
fn test_gps_below_sea_level_altitude() {
    // Badwater Basin, Death Valley: -86.0m
    let death_valley = GpsCoordinates::new(36.2399, -116.8258, Some(-86.0)).unwrap();
    assert_eq!(
        death_valley.altitude_ref(),
        Some(GPS_ALTITUDE_REF_BELOW_SEA_LEVEL)
    );

    let alt_rat = death_valley.altitude_rational().unwrap();
    let roundtrip_alt = altitude_rational_to_meters(alt_rat.0, alt_rat.1, 1).unwrap();
    assert!((roundtrip_alt - -86.0).abs() < 0.01);
}

#[test]
fn test_iso6709_formatting_and_parsing() {
    let zurich = GpsCoordinates::new(47.376_912, 8.541_734, Some(408.0)).unwrap();
    let iso_str = zurich.to_iso6709();
    assert_eq!(iso_str, "+47.376912+008.541734+408.0/");

    let parsed = GpsCoordinates::from_iso6709(&iso_str).unwrap();
    assert!((parsed.latitude_deg - 47.376_912).abs() < 1.0e-6);
    assert!((parsed.longitude_deg - 8.541_734).abs() < 1.0e-6);
    assert_eq!(parsed.altitude_m, Some(408.0));

    // Legacy 4-digit ISO-6709 strings remain backward-compatible.
    let parsed_legacy = GpsCoordinates::from_iso6709("+47.3769+008.5417+408.0/").unwrap();
    assert!((parsed_legacy.latitude_deg - 47.3769).abs() < EPSILON);
    assert!((parsed_legacy.longitude_deg - 8.5417).abs() < EPSILON);
    assert_eq!(parsed_legacy.altitude_m, Some(408.0));

    // Negative coordinates without altitude
    let coords_neg = GpsCoordinates::new(-12.0464, -77.0428, None).unwrap();
    let iso_neg = coords_neg.to_iso6709();
    let parsed_neg = GpsCoordinates::from_iso6709(&iso_neg).unwrap();
    assert!((parsed_neg.latitude_deg - -12.0464).abs() < EPSILON);
    assert!((parsed_neg.longitude_deg - -77.0428).abs() < EPSILON);
    assert_eq!(parsed_neg.altitude_m, None);
}

#[test]
fn test_invalid_coordinates_rejected() {
    assert!(GpsCoordinates::new(95.0, 10.0, None).is_err());
    assert!(GpsCoordinates::new(-95.0, 10.0, None).is_err());
    assert!(GpsCoordinates::new(10.0, 185.0, None).is_err());
    assert!(GpsCoordinates::new(10.0, -185.0, None).is_err());
    assert!(GpsCoordinates::new(f64::NAN, 10.0, None).is_err());
    assert!(GpsCoordinates::new(10.0, 10.0, Some(f64::INFINITY)).is_err());
}
