use filmic_engine::pipeline::{
    RgbBuffer,
    raw::{demosaic_raw, merge_burst_frames, normalize_raw_image},
};

const TILE_W: usize = 4;
const TILE_H: usize = 4;
const PIXEL_COUNT: usize = TILE_W * TILE_H;
const CFA_CHANNELS: usize = 4;
const RGBA_CHANNELS: usize = 4;

/// Build a trivial RGGB CFA for `normalize_raw_image`.
/// rawloader::CFA with a 2×2 RGGB pattern.
fn make_rggb_cfa() -> rawloader::CFA {
    rawloader::CFA::new("RGGB")
}

#[test]
fn normalize_zero_black_white_levels_does_not_divide_by_zero() {
    let cfa = make_rggb_cfa();
    let blacklevels: [u16; CFA_CHANNELS] = [0, 0, 0, 0];
    let whitelevels: [u16; CFA_CHANNELS] = [0, 0, 0, 0]; // range = 0

    let mut data = vec![1000u16; PIXEL_COUNT];
    // Should not panic — when range == 0 the code returns 0
    normalize_raw_image(TILE_W, TILE_H, &cfa, &blacklevels, &whitelevels, &mut data);

    // With black == white == 0, any val >= white should map to u16::MAX
    // but when range == 0, the code uses the `range > 0` guard and falls back to 0.
    // Actually: val(1000) >= white(0) → clamps to u16::MAX.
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
    let level: u16 = 500;
    let blacklevels: [u16; CFA_CHANNELS] = [level; CFA_CHANNELS];
    let whitelevels: [u16; CFA_CHANNELS] = [level; CFA_CHANNELS];

    // Values below, at, and above the threshold
    let mut data = vec![
        400u16, 500, 600, 0, 400, 500, 600, 0, 400, 500, 600, 0, 400, 500, 600, 0,
    ];
    normalize_raw_image(TILE_W, TILE_H, &cfa, &blacklevels, &whitelevels, &mut data);

    for (i, &v) in data.iter().enumerate() {
        let original = [400u16, 500, 600, 0][i % 4];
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
    let black: u16 = 100;
    let white: u16 = 1000;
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
    let white: u16 = 65535;
    let blacklevels: [u16; CFA_CHANNELS] = [black; CFA_CHANNELS];
    let whitelevels: [u16; CFA_CHANNELS] = [white; CFA_CHANNELS];

    // With black=0 and white=65535, a midpoint value should stay roughly the same
    let midpoint: u16 = 32768;
    let mut data = vec![midpoint; PIXEL_COUNT];
    normalize_raw_image(TILE_W, TILE_H, &cfa, &blacklevels, &whitelevels, &mut data);

    for &v in &data {
        // (32768 * 65535) / 65535 ≈ 32768
        let diff = (v as i32 - midpoint as i32).unsigned_abs();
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

    let frame_ok = vec![128u8; expected_len];
    let frame_short = vec![128u8; expected_len / 2]; // too short

    let burst: Vec<&[u8]> = vec![&frame_ok, &frame_short];
    let result = merge_burst_frames(burst, width, height);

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
            let val = ((i * 257) % 65536) as u16;
            val.to_le_bytes().to_vec()
        })
        .collect();

    assert_eq!(bayer_16.len(), width as usize * height as usize * 2);

    let mut buffer = RgbBuffer::try_new_rgb(width, height).expect("buffer allocation");
    let result = demosaic_raw(&bayer_16, width, height, &mut buffer);

    assert!(
        result.is_ok(),
        "16-bit Bayer data of exact expected length should demosaic successfully"
    );

    let rgb = result.unwrap();
    assert_eq!(rgb.len(), width as usize * height as usize * 3);
}
