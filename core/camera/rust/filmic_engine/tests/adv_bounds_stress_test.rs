use filmic_engine::{
    color_science::jpeg,
    constants::RGB_CHANNELS,
    pipeline::{RgbBuffer, raw},
};

const DUMMY_FRAME_LEN: usize = 10;
const JPEG_MAX_QUALITY: u8 = 100;
const FHD_WIDTH: u32 = 1920;
const FHD_HEIGHT: u32 = 1080;

#[test]
fn stress_test_rgb_buffer_overflow() {
    let width = u32::MAX;
    let height = u32::MAX;

    let result = RgbBuffer::try_new_rgb(width, height);
    {
        let err = result.as_ref().unwrap_err();
        log::debug!("Expected error: {err:?}");
    }
    assert_eq!(
        result.unwrap_err().to_string(),
        "Processing error: Buffer size overflow"
    );
}

#[test]
fn stress_test_merge_burst_frames_overflow() {
    let width = u32::MAX;
    let height = u32::MAX;
    let frame1: &[u8] = &[0; DUMMY_FRAME_LEN];
    let frame2: &[u8] = &[0; DUMMY_FRAME_LEN];

    let result = raw::merge_burst_frames(vec![frame1, frame2], width, height);
    {
        let err = result.as_ref().unwrap_err();
        log::debug!("Expected error: {err:?}");
    }
    assert_eq!(result.unwrap_err().to_string(), "Buffer size overflow");
}

#[test]
fn stress_test_jpeg_encode_overflow() {
    let width = u32::MAX;
    let height = u32::MAX;
    let dummy_rgba: &[u8] = &[];

    let result = jpeg::encode_to_jpeg(width, height, dummy_rgba, JPEG_MAX_QUALITY);
    {
        let err = result.as_ref().unwrap_err();
        log::debug!("Expected error: {err:?}");
    }
    assert_eq!(result.unwrap_err(), "Buffer size overflow");
}

#[test]
fn stress_test_valid_minimal_bounds() {
    let width = 0;
    let height = 0;

    let result = RgbBuffer::try_new_rgb(width, height);
    result.as_ref().unwrap();
    let buffer = result.unwrap();
    assert_eq!(buffer.pixels.len(), 0);
}

#[test]
fn stress_test_valid_medium_bounds() {
    let result = RgbBuffer::try_new_rgb(FHD_WIDTH, FHD_HEIGHT);
    result.as_ref().unwrap();
    let buffer = result.unwrap();
    assert_eq!(
        buffer.pixels.len(),
        (FHD_WIDTH * FHD_HEIGHT) as usize * RGB_CHANNELS
    );
}
