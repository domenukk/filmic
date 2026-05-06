use filmic_engine::{alignment::calculate_alignment, pipeline::merge_burst_frames};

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
    let sx = 2;
    let sy = 3;
    frame2[((fy as i32 + sy) as usize * width as usize + (fx as i32 + sx) as usize) * 4 + 1] = 255;

    let offset = calculate_alignment(&frame1, &frame2, width, height);
    assert_eq!(offset.dx, sx);
    assert_eq!(offset.dy, sy);
}

#[test]
fn test_merge_burst_frames_averaging() {
    let width = 64;
    let height = 64;
    let mut frame1 = vec![100u8; (width * height * 4) as usize];
    let mut frame2 = vec![200u8; (width * height * 4) as usize];

    // Add same feature to avoid shift issues in this test
    frame1[(32 * width as usize + 32) * 4 + 1] = 255;
    frame2[(32 * width as usize + 32) * 4 + 1] = 255;

    let burst = vec![frame1, frame2];
    let burst_refs: Vec<&[u8]> = burst.iter().map(|f| f.as_slice()).collect();
    let merged = merge_burst_frames(burst_refs, width, height).into_owned();

    // Average of 100 and 200 should be 150
    assert_eq!(merged[0], 150);
}
