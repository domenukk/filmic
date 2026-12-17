use filmic_engine::{
    constants::{
        BYTE_TO_U16_SCALE_U32, BYTES_PER_U16, CFA_CHANNELS, MID_GRAY_U8, MID_GRAY_U16,
        RGB_CHANNELS, RGBA_CHANNELS, U16_MODULUS_U32,
    },
    pipeline::{
        RgbBuffer,
        raw::{demosaic_raw, merge_burst_frames, normalize_raw_image},
    },
};

const TILE_W: usize = 4;
const TILE_H: usize = 4;
const PIXEL_COUNT: usize = TILE_W * TILE_H;
const TEST_RAW_SAMPLE: u16 = 1000;
const TEST_BLACK_LEVEL: u16 = 100;
const TEST_WHITE_LEVEL: u16 = 1000;
const TEST_EQUAL_LEVEL: u16 = 500;
const TEST_BELOW_LEVEL: u16 = 400;
const TEST_ABOVE_LEVEL: u16 = 600;

/// Build a trivial RGGB CFA for `normalize_raw_image`.
/// `dng_io::RawCfa` with a 2×2 RGGB pattern.
fn make_rggb_cfa() -> dng_io::RawCfa {
    dng_io::RawCfa::new("RGGB")
}

#[test]
fn normalize_zero_black_white_levels_does_not_divide_by_zero() {
    let cfa = make_rggb_cfa();
    let blacklevels: [u16; CFA_CHANNELS] = [0; CFA_CHANNELS];
    let whitelevels: [u16; CFA_CHANNELS] = [0; CFA_CHANNELS]; // range = 0

    let mut data = vec![TEST_RAW_SAMPLE; PIXEL_COUNT];
    // val(1000) >= white(0) → hits the `val >= white` branch, clamping to u16::MAX.
    normalize_raw_image(TILE_W, TILE_H, &cfa, &blacklevels, &whitelevels, &mut data);

    // With black=0, white=0: val(1000) >= white(0) → clamps to u16::MAX.
    // Note: despite zero range, the range==0 fallback is never reached
    // because val >= white fires first.
    for &v in &data {
        assert_eq!(
            v,
            u16::MAX,
            "values >= white level should clamp to u16::MAX"
        );
    }
}

#[test]
fn normalize_equal_black_white_levels_handles_gracefully() {
    let cfa = make_rggb_cfa();
    let level: u16 = TEST_EQUAL_LEVEL;
    let blacklevels: [u16; CFA_CHANNELS] = [level; CFA_CHANNELS];
    let whitelevels: [u16; CFA_CHANNELS] = [level; CFA_CHANNELS];

    // Values below, at, and above the threshold
    let pattern = [TEST_BELOW_LEVEL, TEST_EQUAL_LEVEL, TEST_ABOVE_LEVEL, 0];
    let mut data: Vec<u16> = (0..PIXEL_COUNT)
        .map(|i| pattern[i % CFA_CHANNELS])
        .collect();
    normalize_raw_image(TILE_W, TILE_H, &cfa, &blacklevels, &whitelevels, &mut data);

    for (i, &v) in data.iter().enumerate() {
        let original = pattern[i % CFA_CHANNELS];
        if original <= level {
            // val <= black → 0, or val == black == white → falls through to range==0 → 0
            assert_eq!(v, 0, "pixel {i} (orig={original}) <= black should map to 0");
        } else {
            // val > white → u16::MAX
            assert_eq!(
                v,
                u16::MAX,
                "pixel {i} (orig={original}) >= white should map to u16::MAX"
            );
        }
    }
}

#[test]
fn normalize_values_at_exact_boundaries() {
    let cfa = make_rggb_cfa();
    let black: u16 = TEST_BLACK_LEVEL;
    let white: u16 = TEST_WHITE_LEVEL;
    let blacklevels: [u16; CFA_CHANNELS] = [black; CFA_CHANNELS];
    let whitelevels: [u16; CFA_CHANNELS] = [white; CFA_CHANNELS];

    let mut data = vec![black; PIXEL_COUNT];
    normalize_raw_image(TILE_W, TILE_H, &cfa, &blacklevels, &whitelevels, &mut data);

    for &v in &data {
        assert_eq!(v, 0, "value == black_level should normalize to 0");
    }

    let mut data_white = vec![white; PIXEL_COUNT];
    normalize_raw_image(
        TILE_W,
        TILE_H,
        &cfa,
        &blacklevels,
        &whitelevels,
        &mut data_white,
    );

    for &v in &data_white {
        assert_eq!(
            v,
            u16::MAX,
            "value == white_level should normalize to u16::MAX"
        );
    }
}

#[test]
fn normalize_midrange_values_scale_proportionally() {
    let cfa = make_rggb_cfa();
    let black: u16 = 0;
    let white: u16 = u16::MAX;
    let blacklevels: [u16; CFA_CHANNELS] = [black; CFA_CHANNELS];
    let whitelevels: [u16; CFA_CHANNELS] = [white; CFA_CHANNELS];

    // With black=0 and white=65535, a midpoint value should stay roughly the same
    let midpoint: u16 = MID_GRAY_U16;
    let mut data = vec![midpoint; PIXEL_COUNT];
    normalize_raw_image(TILE_W, TILE_H, &cfa, &blacklevels, &whitelevels, &mut data);

    for &v in &data {
        // (32768 * 65535) / 65535 ≈ 32768
        let diff = (i32::from(v) - i32::from(midpoint)).unsigned_abs();
        assert!(
            diff < 2,
            "full-range normalization should preserve midpoint: got {v}, expected ≈{midpoint}"
        );
    }
}

#[test]
fn merge_burst_frames_rejects_mismatched_frame_sizes() {
    let width: u32 = 4;
    let height: u32 = 4;
    let expected_len = width as usize * height as usize * RGBA_CHANNELS;

    let frame_ok = vec![MID_GRAY_U8; expected_len];
    let frame_short = vec![MID_GRAY_U8; expected_len / 2]; // too short

    let burst: Vec<&[u8]> = vec![&frame_ok, &frame_short];
    let result = merge_burst_frames(&burst, width, height);

    assert!(
        result.is_err(),
        "merge_burst_frames should reject frames shorter than expected"
    );
    let err_msg = result.unwrap_err().to_string();
    assert!(
        err_msg.contains("shorter"),
        "error message should mention 'shorter', got: {err_msg}"
    );
}

#[test]
fn demosaic_16bit_data_correct_length() {
    let width: u32 = 4;
    let height: u32 = 4;
    let bayer_16: Vec<u8> = (0..width * height)
        .flat_map(|i| {
            let val = u16::try_from((i * BYTE_TO_U16_SCALE_U32) % U16_MODULUS_U32)
                .expect("modulo U16_MODULUS_U32 fits in u16");
            val.to_le_bytes().to_vec()
        })
        .collect();

    assert_eq!(
        bayer_16.len(),
        width as usize * height as usize * BYTES_PER_U16
    );

    let mut buffer = RgbBuffer::try_new_rgb(width, height).expect("buffer allocation");
    let result = demosaic_raw(&bayer_16, width, height, &mut buffer);

    assert!(
        result.is_ok(),
        "16-bit Bayer data of exact expected length should demosaic successfully"
    );

    let rgb = result.unwrap();
    assert_eq!(rgb.len(), width as usize * height as usize * RGB_CHANNELS);
}

/// Documents that the `range == 0` fallback in `normalize_raw_image` is dead code.
///
/// When `black == white`, the preceding guards cover all cases:
/// - `val <= black` → 0  (handles val <= black, including val == black == white)
/// - `val >= white` → `u16::MAX`  (handles val >= white)
///
/// The `else` branch (which contains the `range == 0` check) requires
/// `val > black AND val < white`, which is impossible when `black == white`.
#[test]
fn normalize_range_zero_branch_is_dead_code() {
    let cfa = make_rggb_cfa();
    let level: u16 = 500;
    let blacklevels: [u16; CFA_CHANNELS] = [level; CFA_CHANNELS];
    let whitelevels: [u16; CFA_CHANNELS] = [level; CFA_CHANNELS];

    // Every possible u16 value falls into one of the two preceding guards:
    // - val <= 500 → 0
    // - val >= 500 → u16::MAX
    // This covers all of u16, leaving no value that could reach the `else` branch.
    let mut below = vec![499u16; PIXEL_COUNT];
    normalize_raw_image(TILE_W, TILE_H, &cfa, &blacklevels, &whitelevels, &mut below);
    for &v in &below {
        assert_eq!(v, 0, "val < black=white must map to 0");
    }

    let mut at_level = vec![level; PIXEL_COUNT];
    normalize_raw_image(
        TILE_W,
        TILE_H,
        &cfa,
        &blacklevels,
        &whitelevels,
        &mut at_level,
    );
    for &v in &at_level {
        // val(500) <= black(500) is true, so this hits the first guard
        assert_eq!(
            v, 0,
            "val == black == white must map to 0 (hits val<=black guard)"
        );
    }

    let mut above = vec![501u16; PIXEL_COUNT];
    normalize_raw_image(TILE_W, TILE_H, &cfa, &blacklevels, &whitelevels, &mut above);
    for &v in &above {
        // val(501) >= white(500) is true, so this hits the second guard
        assert_eq!(
            v,
            u16::MAX,
            "val > black=white must map to u16::MAX (hits val>=white guard)"
        );
    }
}
