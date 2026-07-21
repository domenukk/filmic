//! Integer overflow protection stress tests.
//!
//! Verifies that extreme dimensions are rejected with clear error messages
//! rather than causing panics, OOM aborts, or silent data corruption.

use filmic_engine::{
    color_science::jpeg::encode_to_jpeg,
    pipeline::{RgbBuffer, raw::merge_burst_frames},
};

/// `RgbBuffer::try_new_rgb(u32::MAX, u32::MAX)` must return an overflow
/// error — the product `MAX * MAX * 3` far exceeds `usize::MAX`.
#[test]
fn test_rgb_buffer_max_dimensions_overflow() {
    let result = RgbBuffer::try_new_rgb(u32::MAX, u32::MAX);
    let err = result.expect_err("u32::MAX × u32::MAX must produce an overflow error");
    let msg = err.to_string();
    assert!(
        msg.contains("overflow") || msg.contains("too large"),
        "error must mention overflow or size limit, got: {msg}"
    );
}

/// Even a single overflowing dimension paired with a large second dimension
/// must be caught: `u32::MAX × 2` overflows at the `* 3` multiplication.
#[test]
fn test_rgb_buffer_single_overflow_dimension() {
    let result = RgbBuffer::try_new_rgb(u32::MAX, 2);
    let err = result.expect_err("u32::MAX × 2 × 3 overflows usize");
    let msg = err.to_string();
    assert!(
        msg.contains("overflow") || msg.contains("too large"),
        "error must mention overflow, got: {msg}"
    );
}

/// Dimensions that pass the overflow check but exceed the 1 GiB allocation
/// guard must still be rejected.
#[test]
fn test_rgb_buffer_exceeds_max_allocation() {
    // 20_000 × 20_000 × 3 = 1.2 GB > 1 GiB limit
    let result = RgbBuffer::try_new_rgb(20_000, 20_000);
    let err = result.expect_err("1.2 GB allocation must be rejected by the 1 GiB guard");
    let msg = err.to_string();
    assert!(
        msg.contains("too large") || msg.contains("exceeds") || msg.contains("limit"),
        "error must reference size limit, got: {msg}"
    );
}

/// `encode_to_jpeg` must detect overflow in `width * height * 4` and return
/// an error instead of panicking.
#[test]
fn test_encode_to_jpeg_overflow_dimensions() {
    let result = encode_to_jpeg(u32::MAX, u32::MAX, &[], 100);
    let err = result.expect_err("JPEG encoding with u32::MAX dims must fail");
    assert!(
        err.contains("overflow") || err.contains("does not match"),
        "error must mention overflow or buffer mismatch, got: {err}"
    );
}

/// `merge_burst_frames` must detect overflow in `width * RGBA_CHANNELS *
/// height` and return an error.
#[test]
fn test_merge_burst_frames_overflow_dimensions() {
    let frame1: &[u8] = &[0; 16];
    let frame2: &[u8] = &[0; 16];

    let result = merge_burst_frames(vec![frame1, frame2], u32::MAX, u32::MAX);
    let err = result.expect_err("merge with u32::MAX dims must fail");
    let msg = err.to_string();
    assert!(
        msg.contains("overflow"),
        "error must mention overflow, got: {msg}"
    );
}

/// `merge_burst_frames` with frames shorter than the expected length for
/// valid (non-overflowing) dimensions must return a clear error.
#[test]
fn test_merge_burst_frames_short_frame_error() {
    const WIDTH: u32 = 8;
    const HEIGHT: u32 = 8;
    // Expected: 8 * 4 * 8 = 256 bytes per frame (RGBA_CHANNELS = 4)
    let short_frame: &[u8] = &[0; 10];
    let another_short: &[u8] = &[0; 10];

    let result = merge_burst_frames(vec![short_frame, another_short], WIDTH, HEIGHT);
    let err = result.expect_err("frames shorter than expected must be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("shorter") || msg.contains("length") || msg.contains("bounds"),
        "error must describe the size mismatch, got: {msg}"
    );
}

/// A single-frame burst is a zero-copy fast path (returns `Cow::Borrowed`).
/// Verify it produces the exact same bytes.
#[test]
fn test_merge_burst_single_frame_passthrough() {
    let frame: Vec<u8> = (0..128).collect();

    let result =
        merge_burst_frames(vec![frame.as_slice()], 4, 4).expect("single-frame merge must succeed");

    assert_eq!(
        result.as_ref(),
        frame.as_slice(),
        "single-frame merge must return identical data"
    );
}

/// An empty burst must return an empty result without error.
#[test]
fn test_merge_burst_empty_returns_empty() {
    let result = merge_burst_frames(vec![], 0, 0).expect("empty burst must succeed");
    assert!(result.is_empty(), "empty burst must produce empty output");
}
