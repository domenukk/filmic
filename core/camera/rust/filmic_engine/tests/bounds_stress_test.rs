use filmic_engine::pipeline::{EngineError, RgbBuffer};

#[test]
fn test_rgb_buffer_overflow() {
    let width = u32::MAX;
    let height = u32::MAX;
    let result = RgbBuffer::try_new_rgb(width, height);

    {
        let err = result.as_ref().unwrap_err();
        log::debug!("Expected error: {:?}", err);
    }
    if let Err(EngineError::ProcessingError(msg)) = result {
        assert_eq!(msg, "Buffer size overflow");
    } else {
        panic!("Expected Buffer size overflow error, got {:?}", result);
    }
}

use filmic_engine::pipeline::raw::merge_burst_frames;

#[test]
fn test_merge_burst_frames_overflow() {
    let width = u32::MAX;
    let height = u32::MAX;
    let frame1: &[u8] = &[0; 10];
    let frame2: &[u8] = &[0; 10];
    let result = merge_burst_frames(vec![frame1, frame2], width, height);

    {
        let err = result.as_ref().unwrap_err();
        log::debug!("Expected error: {:?}", err);
    }
    let err_msg = result.unwrap_err().to_string();
    assert_eq!(err_msg, "Buffer size overflow");
}
