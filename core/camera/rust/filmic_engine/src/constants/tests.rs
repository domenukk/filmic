use super::*;

const EXPECTED_LUMA_SUM: f32 = 1.0;
const EXPECTED_U8_MODULUS: usize = 256;
const EXPECTED_U16_MODULUS: usize = 65_536;
const EXPECTED_ICC_HEADER_LEN: usize = 12;

#[test]
fn test_rec709_and_mono_filter_luma_weights_sum_to_unity() {
    for (name, weights) in [
        ("None (Rec.709)", MONO_FILTER_NONE_WEIGHTS),
        ("Yellow (#8)", MONO_FILTER_YELLOW_WEIGHTS),
        ("Orange (#21)", MONO_FILTER_ORANGE_WEIGHTS),
        ("Red (#25)", MONO_FILTER_RED_WEIGHTS),
        ("Green (#11)", MONO_FILTER_GREEN_WEIGHTS),
    ] {
        let sum = weights[0] + weights[1] + weights[2];
        assert!(
            (sum - EXPECTED_LUMA_SUM).abs() <= LUMA_SUM_TOLERANCE,
            "{name} weights must sum to 1.0 within tolerance, got {sum}"
        );
    }
}

#[test]
fn test_bit_depth_and_scaling_invariants() {
    assert_eq!(U8_MODULUS, EXPECTED_U8_MODULUS);
    assert_eq!(U8_MAX_MODULUS, usize::from(u8::MAX));
    assert_eq!(U16_MODULUS, EXPECTED_U16_MODULUS);
    assert_eq!(usize::try_from(U16_MODULUS_U32), Ok(U16_MODULUS));
    assert_eq!(u16::from(u8::MAX) * BYTE_TO_U16_SCALE, u16::MAX);
    assert_eq!(u32::from(BYTE_TO_U16_SCALE), BYTE_TO_U16_SCALE_U32);
    assert_eq!(u16::from(MID_GRAY_U8) * 256, MID_GRAY_U16);
    assert_eq!(BAYER_CFA_MODULUS_U32, 2);
    assert_eq!(BITS_PER_BYTE, u8::BITS);
    assert_eq!(SPIRV_WORD_BYTES, size_of::<u32>());
}

#[test]
fn test_container_headers_and_icc_constants() {
    assert_eq!(JPEG_SOI_MARKER, [0xFF, 0xD8]);
    assert_eq!(JPEG_APP2_MARKER, [0xFF, 0xE2]);
    assert_eq!(ICC_PROFILE_HEADER.len(), EXPECTED_ICC_HEADER_LEN);
    assert_eq!(TIFF_LE_HEADER.len(), 4);
    assert_eq!(TIFF_BE_HEADER.len(), 4);
    assert!(MIN_TIFF_HEADER_BYTES >= TIFF_LE_HEADER.len());
    assert!(u16::try_from(ICC_MAX_CHUNK_DATA + ICC_SEGMENT_OVERHEAD).is_ok());
    assert_eq!(DEFAULT_LUT_DIM, 33);
    assert_eq!(DEFAULT_LUT_DIM_U8, 33);
    assert_eq!(DEFAULT_LUT_ENTRIES, 35_937);
    assert_eq!(DEFAULT_LUT_FLOATS, 35_937 * RGBA_CHANNELS);
    assert_eq!(FALSE_COLOR_BOX_FILTER_RADIUS, 2);
    assert_eq!(ZEBRA_BOX_FILTER_RADIUS, 4);
    assert_eq!(DEFAULT_JPEG_QUALITY, 95);
    assert_eq!(MIN_JPEG_QUALITY, 1);
    assert_eq!(MAX_JPEG_QUALITY, 100);
    assert_eq!(DEFAULT_BATCH_OUTPUT_DIR, "output");
    assert_eq!(DEFAULT_FALLBACK_FILE_STEM, "output");
    assert_eq!(RGB_CHANNEL_R, 0);
    assert_eq!(RGB_CHANNEL_G, 1);
    assert_eq!(RGB_CHANNEL_B, 2);
    assert_eq!(MIN_CONCURRENT_BATCH_THREADS, 1);
    assert_eq!(MAX_CONCURRENT_BATCH_THREADS, 128);
    assert_eq!(P010_10BIT_EXTRACTION_SHIFT, 6);
    assert!((MAX_10BIT_VALUE_F32 - 1023.0).abs() < f32::EPSILON);
}

#[test]
fn test_shader_and_color_science_constants() {
    const {
        assert!(LIGHT_LEAK_CORNER_INTENSITY > 0.0 && LIGHT_LEAK_CORNER_INTENSITY <= 1.0);
        assert!(VIGNETTE_FALLOFF_EXPONENT > 1.0);
        assert!(HALATION_DIFFUSION_RADIUS_SCALE > 1.0);
        assert!(CAS_PEAK_LIMITER_FLOOR > 0.0 && CAS_PEAK_LIMITER_FLOOR < 1e-3);
        assert!(LOCAL_TM_GAUSSIAN_RADIUS == 2);
        assert!(SUBTRACTIVE_CMY_DENSITY_EXPONENT > 1.0);
        assert!(SPLIT_TONE_SHADOW_PIVOT < SPLIT_TONE_HIGHLIGHT_PIVOT);
        assert!(CLARITY_BILATERAL_RANGE_SIGMA > 0.0);
        assert!(BOX_MULLER_MIN_U1 > 0.0 && BOX_MULLER_MIN_U1 <= 1e-4);
        assert!(GRAIN_SALT_SECONDARY_OFFSET > 0);
        assert!(CUBE_LUT_FLOAT_PRECISION == 6);
        assert!(CUBE_EXTENSION_STR.len() == 4);
        assert!(FILMIC_EXTENSION_STR.len() == 6);
    }
}

#[test]
fn test_unix_ms_to_utc_ymdhms_and_exif_datetime_formatting() {
    const EXIF_DATETIME_ASCII_LEN: usize = 19;
    const EPOCH_MS: i64 = 0;
    const SUBSECOND_END_OF_EPOCH_SEC_MS: i64 = 999;
    const PRE_EPOCH_MINUS_1MS: i64 = -1;
    const LEAP_2024_FEB_29_LAST_SEC_MS: i64 = 1_709_251_199_000;
    const LEAP_2000_FEB_29_NOON_MS: i64 = 951_825_600_000;
    const NON_LEAP_2100_FEB_28_LAST_SEC_MS: i64 = 4_107_542_399_000;
    const CAPTURE_2026_NOV_10_MS: i64 = 1_794_319_768_500;
    const ANCIENT_NEGATIVE_YEAR_MS: i64 = -63_000_000_000_000;
    const FAR_FUTURE_OVER_9999_MS: i64 = 253_402_300_800_000;
    const ONE_SECOND_MS: i64 = 1_000;

    assert_eq!(unix_ms_to_utc_ymdhms(EPOCH_MS), (1970, 1, 1, 0, 0, 0));
    assert_eq!(
        unix_ms_to_utc_ymdhms(SUBSECOND_END_OF_EPOCH_SEC_MS),
        (1970, 1, 1, 0, 0, 0)
    );
    assert_eq!(format_exif_datetime_utc(EPOCH_MS), "1970:01:01 00:00:00");
    assert_eq!(
        format_exif_datetime_utc(EPOCH_MS).len(),
        EXIF_DATETIME_ASCII_LEN
    );

    // Negative timestamps use Euclidean division (`-1 ms` -> `1969-12-31 23:59:59`).
    assert_eq!(
        unix_ms_to_utc_ymdhms(PRE_EPOCH_MINUS_1MS),
        (1969, 12, 31, 23, 59, 59)
    );
    assert_eq!(
        format_exif_datetime_utc(PRE_EPOCH_MINUS_1MS),
        "1969:12:31 23:59:59"
    );

    // Leap year 2024 Feb 29 -> Mar 1 rollover.
    assert_eq!(
        format_exif_datetime_utc(LEAP_2024_FEB_29_LAST_SEC_MS),
        "2024:02:29 23:59:59"
    );
    assert_eq!(
        format_exif_datetime_utc(LEAP_2024_FEB_29_LAST_SEC_MS + ONE_SECOND_MS),
        "2024:03:01 00:00:00"
    );

    // 400-year leap year (2000-02-29) vs. 100-year non-leap century (2100-02-28 -> 2100-03-01).
    assert_eq!(
        format_exif_datetime_utc(LEAP_2000_FEB_29_NOON_MS),
        "2000:02:29 12:00:00"
    );
    assert_eq!(
        format_exif_datetime_utc(NON_LEAP_2100_FEB_28_LAST_SEC_MS),
        "2100:02:28 23:59:59"
    );
    assert_eq!(
        format_exif_datetime_utc(NON_LEAP_2100_FEB_28_LAST_SEC_MS + ONE_SECOND_MS),
        "2100:03:01 00:00:00"
    );

    // Real capture timestamp with subsecond ms truncated cleanly.
    assert_eq!(
        format_exif_datetime_utc(CAPTURE_2026_NOV_10_MS),
        "2026:11:10 14:09:28"
    );

    // 4-digit EXIF year clamping at `[0000, 9999]`.
    let clamped_low = format_exif_datetime_utc(ANCIENT_NEGATIVE_YEAR_MS);
    assert_eq!(clamped_low.len(), EXIF_DATETIME_ASCII_LEN);
    assert!(clamped_low.starts_with("0000:"), "got {clamped_low}");

    let clamped_high = format_exif_datetime_utc(FAR_FUTURE_OVER_9999_MS);
    assert_eq!(clamped_high.len(), EXIF_DATETIME_ASCII_LEN);
    assert!(clamped_high.starts_with("9999:01:01"), "got {clamped_high}");
}

#[test]
fn test_stopwatch_and_millis_per_second_constants() {
    assert!((f64::from(MILLIS_PER_SECOND) - MILLIS_PER_SECOND_F64).abs() <= f64::EPSILON);
    let sw = Stopwatch::start();
    assert!(sw.elapsed_ms_f64() >= 0.0);
    assert!(sw.elapsed_ms() >= 0.0);
}

#[test]
fn test_ap1_rec2020_matrices_preserve_neutrals_and_invert_cleanly() {
    const MATRIX_IDENTITY_TOLERANCE: f32 = 1e-5;
    const MIN_HLG_SPECULAR_HEADROOM: f32 = 3.5;

    for row in AP1_TO_REC2020 {
        let sum = row[0] + row[1] + row[2];
        assert!(
            (sum - EXPECTED_LUMA_SUM).abs() <= f32::EPSILON,
            "AP1_TO_REC2020 row {row:?} sum {sum} != 1.0"
        );
    }
    for row in REC2020_TO_AP1 {
        let sum = row[0] + row[1] + row[2];
        assert!(
            (sum - EXPECTED_LUMA_SUM).abs() <= f32::EPSILON,
            "REC2020_TO_AP1 row {row:?} sum {sum} != 1.0"
        );
    }
    for (r, ap1_row) in AP1_TO_REC2020.iter().enumerate() {
        let mut prod_row = [0.0_f32; RGB_CHANNELS];
        for (k, &w) in ap1_row.iter().enumerate() {
            for (out, &b) in prod_row.iter_mut().zip(&REC2020_TO_AP1[k]) {
                *out += w * b;
            }
        }
        for (c, &prod) in prod_row.iter().enumerate() {
            let target = if r == c { EXPECTED_LUMA_SUM } else { 0.0 };
            assert!(
                (prod - target).abs() <= MATRIX_IDENTITY_TOLERANCE,
                "AP1<->Rec2020 product[{r}][{c}] = {prod}, expected {target}"
            );
        }
    }
    const {
        assert!(HLG_BT2408_DIFFUSE_WHITE_SCALE > MIN_HLG_SPECULAR_HEADROOM);
    }
}
