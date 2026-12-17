use super::*;

#[test]
fn test_decode_calibration_illuminant() {
    assert_eq!(decode_calibration_illuminant(1), "Daylight");
    assert_eq!(decode_calibration_illuminant(3), "Tungsten (Incandescent)");
    assert_eq!(
        decode_calibration_illuminant(17),
        "Standard Light A (2856K)"
    );
    assert_eq!(decode_calibration_illuminant(20), "D55 (5500K)");
    assert_eq!(decode_calibration_illuminant(21), "D65 Daylight (6500K)");
    assert_eq!(decode_calibration_illuminant(23), "D50 (5000K)");
    assert_eq!(decode_calibration_illuminant(255), "Other Light Source");
    assert_eq!(decode_calibration_illuminant(999), "Unknown");
}

#[test]
fn test_decode_photometric_interpretation() {
    assert_eq!(decode_photometric_interpretation(1), "BlackIsZero");
    assert_eq!(decode_photometric_interpretation(2), "RGB");
    assert_eq!(decode_photometric_interpretation(6), "YCbCr");
    assert_eq!(
        decode_photometric_interpretation(32803),
        "CFA (Color Filter Array)"
    );
    assert_eq!(decode_photometric_interpretation(34892), "Linear Raw");
    assert_eq!(decode_photometric_interpretation(999), "Custom/Unknown");
}

#[test]
fn test_decode_compression() {
    assert_eq!(decode_compression(1), "Uncompressed");
    assert_eq!(decode_compression(5), "LZW");
    assert_eq!(decode_compression(7), "JPEG");
    assert_eq!(decode_compression(8), "Deflate (Zip)");
    assert_eq!(decode_compression(32773), "PackBits");
    assert_eq!(decode_compression(32946), "Adobe Deflate");
    assert_eq!(decode_compression(34712), "JPEG 2000");
    assert_eq!(decode_compression(34892), "Lossy JPEG");
    assert_eq!(decode_compression(50000), "JPEG XL");
    assert_eq!(decode_compression(52546), "JPEG XL");
    assert_eq!(decode_compression(999), "Other");
}

#[test]
fn test_decode_cfa_pattern_standard_and_custom() {
    let rggb = decode_cfa_pattern(&[0, 1, 1, 2]);
    assert!(rggb.contains("RGGB"));
    assert!(rggb.contains("Red, Green"));

    let bggr = decode_cfa_pattern(&[2, 1, 1, 0]);
    assert!(bggr.contains("BGGR"));

    let grbg = decode_cfa_pattern(&[1, 0, 2, 1]);
    assert!(grbg.contains("GRBG"));

    let gbrg = decode_cfa_pattern(&[1, 2, 0, 1]);
    assert!(gbrg.contains("GBRG"));

    let custom = decode_cfa_pattern(&[0, 0, 0, 0]);
    assert!(custom.contains("Custom Bayer"));

    let arbitrary = decode_cfa_pattern(&[0, 1]);
    assert_eq!(arbitrary, "[0, 1]");
}

#[test]
fn test_inspect_dng_bytes_invalid_input() {
    let bad_bytes = b"not a valid DNG header";
    let result = inspect_dng_bytes(bad_bytes);
    assert!(result.is_err());
    if let Err(err) = result {
        assert_eq!(err.kind, CaptureErrorKind::Decode);
    }
}

#[test]
fn dng_inspect_tag_constants_match_dng_1_4_specification() {
    assert_eq!(TIFF_TAG_OPCODE_LIST_1, 0xC740);
    assert_eq!(TIFF_TAG_OPCODE_LIST_2, 0xC741);
    assert_eq!(TIFF_TAG_OPCODE_LIST_3, 0xC74E);
    assert_eq!(TIFF_TAG_NOISE_PROFILE, 0xC761);
}

#[test]
fn min_bits_for_white_levels_derives_true_sensor_depth() {
    assert_eq!(min_bits_for_white_levels([0, 0, 0, 0]), 0);
    assert_eq!(min_bits_for_white_levels([1023, 1023, 1023, 1023]), 10);
    assert_eq!(min_bits_for_white_levels([4095, 4095, 4095, 4095]), 12);
    assert_eq!(min_bits_for_white_levels([15000, 15000, 15000, 15000]), 14);
    assert_eq!(min_bits_for_white_levels([15520, 15520, 15520, 15520]), 14);
    assert_eq!(min_bits_for_white_levels([65535, 65535, 65535, 65535]), 16);
}
