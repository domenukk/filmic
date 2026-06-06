use filmic_engine::{
    color_science::jpeg,
    pipeline::{RgbBuffer, raw},
};

#[test]
fn stress_test_rgb_buffer_overflow() {
    // Generate maximum bounds to trigger usize checks safely
    let width = u32::MAX;
    let height = u32::MAX;

    // 1. RgbBuffer
    let result = RgbBuffer::try_new_rgb(width, height);
    {
        let err = result.as_ref().unwrap_err();
        log::debug!("Expected error: {:?}", err);
    }
    assert_eq!(
        result.unwrap_err().to_string(),
        "Processing error: Buffer size overflow" // mapped to EngineError::ProcessingError internally
    );
}

#[test]
fn stress_test_merge_burst_frames_overflow() {
    let width = u32::MAX;
    let height = u32::MAX;
    let frame1: &[u8] = &[0; 10];
    let frame2: &[u8] = &[0; 10];

    // 2. raw::merge_burst_frames
    let result = raw::merge_burst_frames(vec![frame1, frame2], width, height);
    {
        let err = result.as_ref().unwrap_err();
        log::debug!("Expected error: {:?}", err);
    }
    assert_eq!(result.unwrap_err().to_string(), "Buffer size overflow");
}

#[test]
fn stress_test_jpeg_encode_overflow() {
    let width = u32::MAX;
    let height = u32::MAX;
    let dummy_rgba: &[u8] = &[0; 0];

    // 3. jpeg::encode_to_jpeg
    let result = jpeg::encode_to_jpeg(width, height, dummy_rgba, 100);
    {
        let err = result.as_ref().unwrap_err();
        log::debug!("Expected error: {:?}", err);
    }
    assert_eq!(result.unwrap_err(), "Buffer size overflow");
}

/*
For Vulkan functions, it's a bit harder to test without a valid GPU context,
but we can verify some functions that can be tested directly.
*/

#[test]
fn stress_test_valid_minimal_bounds() {
    let width = 0;
    let height = 0;

    // RgbBuffer
    let result = RgbBuffer::try_new_rgb(width, height);
    result.as_ref().unwrap();
    let buffer = result.unwrap();
    assert_eq!(buffer.pixels.len(), 0);
}

#[test]
fn stress_test_valid_medium_bounds() {
    let width = 1920;
    let height = 1080;

    // RgbBuffer
    let result = RgbBuffer::try_new_rgb(width, height);
    result.as_ref().unwrap();
    let buffer = result.unwrap();
    assert_eq!(buffer.pixels.len(), 1920 * 1080 * 3);
}
