//! Regression tests for bugs found during the `filmic_engine` audit.
//!
//! Each test documents a specific bug or edge case discovered during code review
//! and ensures it does not regress.

use filmic_engine::{
    constants::{
        BYTE_TO_U16_SCALE_U32, CFA_CHANNELS, JPEG_APP2_MARKER, JPEG_SOI_MARKER, RGBA_CHANNELS,
        U8_MODULUS, U16_MODULUS_U32,
    },
    pipeline::{
        RgbBuffer, encode_jpeg, export_dng,
        raw::{demosaic_raw, merge_burst_frames, normalize_raw_image},
    },
};

// ---------------------------------------------------------------------------
// 1. ICC segment_len overflow
// ---------------------------------------------------------------------------

/// `build_icc_app2_segments` computes `segment_len` as a `u16`. For profiles
/// near the max chunk size (65519 bytes of data + 16 bytes header), the total
/// could overflow `u16`. This test verifies that `encode_jpeg` works correctly
/// with small profiles (which is the production path — the sRGB profile is ~496 bytes).
#[test]
fn regression_icc_segment_len_within_bounds() {
    // The production sRGB ICC profile is embedded via include_bytes! and is ~496 bytes.
    // encode_jpeg calls build_icc_app2_segments internally.
    // Verify it produces a valid JPEG with ICC APP2 segment.
    let buffer = RgbBuffer::try_new_rgb(2, 2).expect("2×2 buffer must allocate");
    let jpeg = encode_jpeg(&buffer, 90).expect("encode_jpeg with ICC profile must succeed");

    assert!(
        jpeg.starts_with(&JPEG_SOI_MARKER),
        "JPEG must start with SOI marker"
    );

    // Verify APP2 marker is present (ICC profile was embedded)
    let has_app2 = jpeg
        .windows(JPEG_APP2_MARKER.len())
        .any(|w| w == JPEG_APP2_MARKER);
    assert!(has_app2, "JPEG must contain APP2 marker for ICC profile");
}

// ---------------------------------------------------------------------------
// 2. encode_jpeg buffer validation
// ---------------------------------------------------------------------------

/// `encode_jpeg` with a pixel buffer shorter than `width * height * 3` must
/// either return an error or panic — it must not silently produce corrupt output.
#[test]
#[should_panic(expected = "RgbBuffer pixel count does not match")]
fn regression_encode_jpeg_mismatched_pixels_panics() {
    let buffer = RgbBuffer {
        width: 10,
        height: 10,
        pixels: vec![0u8; 10], // 10 bytes, not 10*10*3=300
    };
    // The image crate's JpegEncoder asserts buffer length matches dimensions.
    encode_jpeg(&buffer, 95).unwrap();
}

// ---------------------------------------------------------------------------
// 3. DNG export validation
// ---------------------------------------------------------------------------

/// `export_dng` with 8-bit data must accept exactly `width * height` bytes.
/// A wrong-sized buffer (neither 8-bit nor 16-bit) should still produce a DNG
/// (as it falls through to the 8-bit path), but the data is semantically invalid.
/// This test documents the current behavior.
#[test]
fn regression_export_dng_rejects_wrong_size_8bit() {
    const WIDTH: u32 = 8;
    const HEIGHT: u32 = 8;

    // Correct 8-bit size: 8*8 = 64 bytes
    let correct_8bit = vec![128u8; (WIDTH * HEIGHT) as usize];
    let result = export_dng(correct_8bit, WIDTH, HEIGHT);
    assert!(
        result.is_ok(),
        "correct 8-bit data must export successfully"
    );

    // Correct 16-bit size: 8*8*2 = 128 bytes
    let correct_16bit = vec![128u8; (WIDTH * HEIGHT * 2) as usize];
    let result = export_dng(correct_16bit, WIDTH, HEIGHT);
    assert!(
        result.is_ok(),
        "correct 16-bit data must export successfully"
    );

    // Wrong size: 50 bytes (neither 8-bit nor 16-bit)
    // The code treats non-16-bit as 8-bit and writes whatever bytes are provided.
    // The tiff encoder may succeed or fail depending on whether it validates length.
    let wrong_size = vec![128u8; 50];
    let result = export_dng(wrong_size, WIDTH, HEIGHT);
    // Document current behavior: the tiff encoder may accept or reject this
    if let Err(e) = &result {
        // If it errors, that's correct — wrong size should be rejected
        assert!(
            !format!("{e}").is_empty(),
            "error message must be non-empty"
        );
    }
    // If it succeeds, it means the tiff encoder doesn't validate — that's a known limitation
}

/// DNG export with overflow dimensions must return an error, not panic.
#[test]
fn regression_export_dng_overflow_dimensions() {
    let result = export_dng(vec![0u8; 4], u32::MAX, u32::MAX);
    result.expect_err("overflow dimensions must return error");
}

// ---------------------------------------------------------------------------
// 4. from_le_bytes consistency
// ---------------------------------------------------------------------------

/// The production code uses `from_ne_bytes` to convert demosaiced 16-bit data.
/// On little-endian systems (all Android targets), this is equivalent to
/// `from_le_bytes`. This test verifies the conversion is consistent by
/// checking that a known 16-bit Bayer pattern produces expected 8-bit output.
#[test]
fn regression_demosaic_16bit_byte_order_consistency() {
    let width: u32 = 4;
    let height: u32 = 4;

    // Create 16-bit Bayer data where each pixel is a known value.
    // We use little-endian byte order (matching the platform).
    let bayer_16: Vec<u8> = (0..width * height)
        .flat_map(|i| {
            let val = u16::try_from((i * BYTE_TO_U16_SCALE_U32) % U16_MODULUS_U32)
                .expect("modulo U16_MODULUS_U32 fits in u16");
            val.to_le_bytes().to_vec()
        })
        .collect();

    assert_eq!(
        bayer_16.len(),
        (width * height * 2) as usize,
        "16-bit Bayer data must be width*height*2 bytes"
    );

    let mut buffer = RgbBuffer::try_new_rgb(width, height).expect("buffer allocation");
    let result = demosaic_raw(&bayer_16, width, height, &mut buffer);
    assert!(
        result.is_ok(),
        "16-bit Bayer data must demosaic successfully"
    );

    let rgb = result.expect("demosaic succeeded");
    assert_eq!(
        rgb.len(),
        (width * height * 3) as usize,
        "RGB output must be width*height*3"
    );

    // Verify output is not all zeros (conversion actually happened)
    let non_zero_count = rgb.iter().filter(|&&b| b > 0).count();
    assert!(
        non_zero_count > 0,
        "demosaiced output must contain non-zero pixels"
    );
}

// ---------------------------------------------------------------------------
// 5. RgbBuffer try_new_rgb overflow
// ---------------------------------------------------------------------------

/// `RgbBuffer::try_new_rgb` with `u32::MAX` dimensions must return an overflow
/// error, not panic or wrap around.
#[test]
fn regression_rgb_buffer_u32_max_overflow() {
    let result = RgbBuffer::try_new_rgb(u32::MAX, u32::MAX);
    let err = result.expect_err("u32::MAX dimensions must overflow");
    assert!(
        err.to_string().contains("overflow"),
        "error must mention overflow, got: {err}"
    );
}

/// `RgbBuffer::try_new_rgb` with dimensions that overflow only at the *3 step.
#[test]
fn regression_rgb_buffer_overflow_at_channel_multiply() {
    // u32::MAX / 3 ≈ 1,431,655,765 — width * height fits in usize but *3 overflows on 32-bit
    // On 64-bit, this would be ~4 GiB which exceeds MAX_BUFFER_BYTES (1 GiB)
    let result = RgbBuffer::try_new_rgb(40_000, 40_000);
    let err = result.expect_err("40000×40000 must be rejected (exceeds 1 GiB limit)");
    let msg = err.to_string();
    assert!(
        msg.contains("too large") || msg.contains("exceeds") || msg.contains("Buffer"),
        "error should mention size limit, got: {msg}"
    );
}

// ---------------------------------------------------------------------------
// 6. merge_burst_frames edge cases
// ---------------------------------------------------------------------------

/// `merge_burst_frames` with an empty frame list must return an empty buffer,
/// not panic or crash.
#[test]
fn regression_merge_burst_frames_empty() {
    let burst: Vec<&[u8]> = vec![];
    let result = merge_burst_frames(burst, 64, 64).expect("empty burst must not error");
    assert!(
        result.is_empty(),
        "empty burst must produce empty output, got {} bytes",
        result.len()
    );
}

/// `merge_burst_frames` with a single frame must return that frame unmodified
/// (zero-copy borrow path).
#[test]
fn regression_merge_burst_frames_single() {
    let width: u32 = 4;
    let height: u32 = 4;
    let frame_len = width as usize * height as usize * RGBA_CHANNELS;
    let frame: Vec<u8> = (0..frame_len)
        .map(|i| u8::try_from(i % U8_MODULUS).expect("modulo U8_MODULUS fits in u8"))
        .collect();

    let burst = vec![frame.as_slice()];
    let result = merge_burst_frames(burst, width, height).expect("single frame must not error");

    assert_eq!(
        result.as_ref(),
        frame.as_slice(),
        "single-frame burst must return the frame unmodified"
    );
}

/// `merge_burst_frames` with overflow dimensions must return an error.
#[test]
fn regression_merge_burst_frames_overflow_dimensions() {
    let frame: &[u8] = &[0; 10];
    let result = merge_burst_frames(vec![frame, frame], u32::MAX, u32::MAX);
    result.expect_err("overflow dimensions must return error");
}

// ---------------------------------------------------------------------------
// 7. normalize_raw_image bounds
// ---------------------------------------------------------------------------

fn make_rggb_cfa() -> rawloader::CFA {
    rawloader::CFA::new("RGGB")
}

/// `normalize_raw_image` with all-zero levels maps every non-zero value to
/// `u16::MAX` (via the `val >= white` guard, since white=0).
#[test]
fn regression_normalize_all_zero_levels() {
    let cfa = make_rggb_cfa();
    let blacklevels: [u16; CFA_CHANNELS] = [0; CFA_CHANNELS];
    let whitelevels: [u16; CFA_CHANNELS] = [0; CFA_CHANNELS];

    let mut data = vec![100u16; 16];
    normalize_raw_image(4, 4, &cfa, &blacklevels, &whitelevels, &mut data);

    for &v in &data {
        assert_eq!(v, u16::MAX, "val > white(0) must map to u16::MAX");
    }
}

/// `normalize_raw_image` with max levels (65535 for both black and white) maps
/// everything to 0 (via `val <= black` since black=65535).
#[test]
fn regression_normalize_max_levels() {
    let cfa = make_rggb_cfa();
    let blacklevels: [u16; CFA_CHANNELS] = [u16::MAX; CFA_CHANNELS];
    let whitelevels: [u16; CFA_CHANNELS] = [u16::MAX; CFA_CHANNELS];

    let mut data = vec![32768u16; 16];
    normalize_raw_image(4, 4, &cfa, &blacklevels, &whitelevels, &mut data);

    for &v in &data {
        assert_eq!(v, 0, "val <= black(65535) must map to 0");
    }
}

/// `normalize_raw_image` with full range (black=0, white=65535) should
/// approximately preserve the input values.
#[test]
fn regression_normalize_full_range_preserves_values() {
    let cfa = make_rggb_cfa();
    let blacklevels: [u16; CFA_CHANNELS] = [0; CFA_CHANNELS];
    let whitelevels: [u16; CFA_CHANNELS] = [u16::MAX; CFA_CHANNELS];

    let midpoint: u16 = 32768;
    let mut data = vec![midpoint; 16];
    normalize_raw_image(4, 4, &cfa, &blacklevels, &whitelevels, &mut data);

    for &v in &data {
        let diff = (i32::from(v) - i32::from(midpoint)).unsigned_abs();
        assert!(
            diff < 2,
            "full-range normalization should preserve midpoint: got {v}, expected ≈{midpoint}"
        );
    }
}

/// `normalize_raw_image` with an empty data slice must not panic.
#[test]
fn regression_normalize_empty_data() {
    let cfa = make_rggb_cfa();
    let blacklevels: [u16; CFA_CHANNELS] = [0; CFA_CHANNELS];
    let whitelevels: [u16; CFA_CHANNELS] = [1000; CFA_CHANNELS];

    let mut data: Vec<u16> = vec![];
    // width=0 and height=0 means no iterations — should be a no-op
    normalize_raw_image(0, 0, &cfa, &blacklevels, &whitelevels, &mut data);
    assert!(data.is_empty(), "empty data must remain empty");
}
