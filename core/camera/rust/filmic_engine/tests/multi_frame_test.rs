use filmic_engine::{alignment::calculate_alignment, pipeline::raw::merge_burst_frames};

#[test]
fn test_calculate_alignment_identity() {
    let width = 256;
    let height = 256;
    let mut frame = vec![128u8; (width * height * 4) as usize];
    // Add a feature
    frame[(128 * width as usize + 128) * 4 + 1] = 255;

    let offset = calculate_alignment(&frame, &frame, width, height);
    assert_eq!(offset.dx, 0);
    assert_eq!(offset.dy, 0);
}

#[test]
fn test_calculate_alignment_shift() {
    let width = 256;
    let height = 256;
    let mut frame1 = vec![128u8; (width * height * 4) as usize];
    let mut frame2 = vec![128u8; (width * height * 4) as usize];

    // Create a feature in frame1
    let fx = 128;
    let fy = 128;
    frame1[(fy * width as usize + fx) * 4 + 1] = 255; // Green dot

    // Shift feature in frame2 by (2, 3)
    let shift_x: usize = 2;
    let shift_y: usize = 3;
    frame2[((fy + shift_y) * width as usize + (fx + shift_x)) * 4 + 1] = 255;

    let offset = calculate_alignment(&frame1, &frame2, width, height);
    assert_eq!(offset.dx, 2);
    assert_eq!(offset.dy, 3);
}

#[test]
fn test_merge_burst_frames_averaging() {
    let width: u32 = 64;
    let height: u32 = 64;
    let mut frame1 = vec![100u8; (width * height * 4) as usize];
    let mut frame2 = vec![200u8; (width * height * 4) as usize];

    // Add same feature to avoid shift issues in this test
    frame1[(32 * width as usize + 32) * 4 + 1] = 255;
    frame2[(32 * width as usize + 32) * 4 + 1] = 255;

    let burst = vec![frame1.as_slice(), frame2.as_slice()];
    let merged = merge_burst_frames(burst, width, height)
        .unwrap()
        .into_owned();

    // Average of 100 and 200 should be 150
    assert_eq!(merged[0], 150);

    // Check multiple positions across the buffer
    assert_eq!(merged[1], 150, "second byte should also average to 150");
    assert_eq!(merged[3], 150, "alpha channel should average to 150");

    // Check a position in the middle of the buffer
    let mid_idx = (16 * width as usize + 16) * 4;
    assert_eq!(
        merged[mid_idx], 150,
        "mid-buffer pixel R should average to 150"
    );

    // Check the feature pixel at (32,32) green channel
    let feature_idx = (32 * width as usize + 32) * 4 + 1;
    // Both frames have 255 at this position, so average = (255+255)/2 = 255
    assert_eq!(
        merged[feature_idx], 255,
        "feature pixel green channel should be 255 (both frames have 255)"
    );

    // Check near the end of the buffer
    let near_end = (63 * width as usize + 63) * 4;
    assert_eq!(
        merged[near_end], 150,
        "near-end pixel should average to 150"
    );
}
