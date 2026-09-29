use filmic_engine::{
    alignment::calculate_alignment, constants::RGBA_CHANNELS, pipeline::raw::merge_burst_frames,
};

const ALIGN_DIM: u32 = 256;
const ALIGN_FEATURE_POS: usize = 128;
const SHIFT_X: usize = 2;
const SHIFT_Y: usize = 3;
const EXPECTED_DX: i32 = 2;
const EXPECTED_DY: i32 = 3;
const BURST_DIM: u32 = 64;
const BURST_FEATURE_POS: usize = 32;
const BURST_MID_POS: usize = 16;
const BURST_END_POS: usize = 63;
const BASE_VAL: u8 = 128;
const PEAK_VAL: u8 = 255;
const FRAME1_VAL: u8 = 100;
const FRAME2_VAL: u8 = 200;
const EXPECTED_AVG_VAL: u8 = 150;
const GREEN_CH: usize = 1;
const ALPHA_CH: usize = 3;

#[test]
fn test_calculate_alignment_identity() {
    let mut frame = vec![BASE_VAL; (ALIGN_DIM * ALIGN_DIM) as usize * RGBA_CHANNELS];
    frame
        [(ALIGN_FEATURE_POS * ALIGN_DIM as usize + ALIGN_FEATURE_POS) * RGBA_CHANNELS + GREEN_CH] =
        PEAK_VAL;

    let offset = calculate_alignment(&frame, &frame, ALIGN_DIM, ALIGN_DIM);
    assert_eq!(offset.dx, 0);
    assert_eq!(offset.dy, 0);
}

#[test]
fn test_calculate_alignment_shift() {
    let mut frame1 = vec![BASE_VAL; (ALIGN_DIM * ALIGN_DIM) as usize * RGBA_CHANNELS];
    let mut frame2 = vec![BASE_VAL; (ALIGN_DIM * ALIGN_DIM) as usize * RGBA_CHANNELS];

    let fx = ALIGN_FEATURE_POS;
    let fy = ALIGN_FEATURE_POS;
    frame1[(fy * ALIGN_DIM as usize + fx) * RGBA_CHANNELS + GREEN_CH] = PEAK_VAL;
    frame2[((fy + SHIFT_Y) * ALIGN_DIM as usize + (fx + SHIFT_X)) * RGBA_CHANNELS + GREEN_CH] =
        PEAK_VAL;

    let offset = calculate_alignment(&frame1, &frame2, ALIGN_DIM, ALIGN_DIM);
    assert_eq!(offset.dx, EXPECTED_DX);
    assert_eq!(offset.dy, EXPECTED_DY);
}

#[test]
fn test_merge_burst_frames_averaging() {
    let mut frame1 = vec![FRAME1_VAL; (BURST_DIM * BURST_DIM) as usize * RGBA_CHANNELS];
    let mut frame2 = vec![FRAME2_VAL; (BURST_DIM * BURST_DIM) as usize * RGBA_CHANNELS];

    let feature_idx =
        (BURST_FEATURE_POS * BURST_DIM as usize + BURST_FEATURE_POS) * RGBA_CHANNELS + GREEN_CH;
    frame1[feature_idx] = PEAK_VAL;
    frame2[feature_idx] = PEAK_VAL;

    let burst = vec![frame1.as_slice(), frame2.as_slice()];
    let merged = merge_burst_frames(burst, BURST_DIM, BURST_DIM)
        .unwrap()
        .into_owned();

    assert_eq!(merged[0], EXPECTED_AVG_VAL);
    assert_eq!(
        merged[GREEN_CH], EXPECTED_AVG_VAL,
        "second byte should also average to 150"
    );
    assert_eq!(
        merged[ALPHA_CH], EXPECTED_AVG_VAL,
        "alpha channel should average to 150"
    );

    let mid_idx = (BURST_MID_POS * BURST_DIM as usize + BURST_MID_POS) * RGBA_CHANNELS;
    assert_eq!(
        merged[mid_idx], EXPECTED_AVG_VAL,
        "mid-buffer pixel R should average to 150"
    );

    assert_eq!(
        merged[feature_idx], PEAK_VAL,
        "feature pixel green channel should be 255 (both frames have 255)"
    );

    let near_end = (BURST_END_POS * BURST_DIM as usize + BURST_END_POS) * RGBA_CHANNELS;
    assert_eq!(
        merged[near_end], EXPECTED_AVG_VAL,
        "near-end pixel should average to 150"
    );
}
