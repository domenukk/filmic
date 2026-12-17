use super::*;
use crate::constants::U8_MODULUS;

/// Width and height for test frames. Must be large enough to accommodate the
/// central block (64×64 starting at center) plus the search range (±16).
const TEST_WIDTH: u32 = 256;
const TEST_HEIGHT: u32 = 256;
const RGB_BPP: usize = 3;
const RGBA_BPP: usize = 4;
const HASH_PRIME_X: usize = 137;
const HASH_PRIME_Y: usize = 97;
const HASH_PRIME_XY: usize = 13;

/// Creates a test frame with a hash-based pattern on the green channel (`channel 1`).
fn make_gradient_frame(width: u32, height: u32, bpp: usize) -> Vec<u8> {
    let pixel_count = (width as usize) * (height as usize);
    let mut frame = vec![0u8; pixel_count * bpp];
    for y in 0..height as usize {
        for x in 0..width as usize {
            let idx = (y * width as usize + x) * bpp;
            let hash = x
                .wrapping_mul(HASH_PRIME_X)
                .wrapping_add(y.wrapping_mul(HASH_PRIME_Y))
                .wrapping_add(x.wrapping_mul(y).wrapping_mul(HASH_PRIME_XY));
            frame[idx + 1] = u8::try_from(hash % U8_MODULUS).expect("modulo 256 fits in u8");
        }
    }
    frame
}

fn shift_green_frame(
    base: &[u8],
    width: usize,
    height: usize,
    bpp: usize,
    shift_x: usize,
    shift_y: usize,
) -> Vec<u8> {
    let mut target = vec![0u8; base.len()];
    for y in shift_y..height {
        for x in shift_x..width {
            let src_x = x - shift_x;
            let src_y = y - shift_y;
            let dst_idx = (y * width + x) * bpp;
            let src_idx = (src_y * width + src_x) * bpp;
            target[dst_idx + 1] = base[src_idx + 1];
        }
    }
    target
}

#[test]
fn test_calculate_alignment_identity() {
    let frame = make_gradient_frame(TEST_WIDTH, TEST_HEIGHT, RGBA_BPP);
    let offset = calculate_alignment(&frame, &frame, TEST_WIDTH, TEST_HEIGHT);
    assert_eq!(offset.dx, 0, "identical frames must have zero dx");
    assert_eq!(offset.dy, 0, "identical frames must have zero dy");
}

#[test]
fn test_calculate_alignment_known_offset() {
    let base = make_gradient_frame(TEST_WIDTH, TEST_HEIGHT, RGBA_BPP);
    let (expected_x, expected_y) = (3_i32, 2_i32);
    let target = shift_green_frame(
        &base,
        TEST_WIDTH as usize,
        TEST_HEIGHT as usize,
        RGBA_BPP,
        3,
        2,
    );

    let offset = calculate_alignment(&base, &target, TEST_WIDTH, TEST_HEIGHT);
    assert_eq!(
        offset.dx,
        expected_x,
        "expected dx={expected_x}, got dx={actual}",
        actual = offset.dx
    );
    assert_eq!(
        offset.dy,
        expected_y,
        "expected dy={expected_y}, got dy={actual}",
        actual = offset.dy
    );
}

#[test]
fn test_calculate_alignment_known_offset_rgb_3channel() {
    let (expected_x, expected_y) = (3_i32, 2_i32);
    let base = make_gradient_frame(TEST_WIDTH, TEST_HEIGHT, RGB_BPP);
    let target = shift_green_frame(
        &base,
        TEST_WIDTH as usize,
        TEST_HEIGHT as usize,
        RGB_BPP,
        3,
        2,
    );
    let offset = calculate_alignment(&base, &target, TEST_WIDTH, TEST_HEIGHT);
    assert_eq!(offset.dx, expected_x);
    assert_eq!(offset.dy, expected_y);
}

#[test]
fn test_calculate_alignment_too_small() {
    // Image smaller than block_size*2 + search_range*2 = 160
    let tiny = vec![0u8; 32 * 32 * 4];
    let offset = calculate_alignment(&tiny, &tiny, 32, 32);
    assert_eq!(offset.dx, 0, "too-small image must return zero dx");
    assert_eq!(offset.dy, 0, "too-small image must return zero dy");
}

#[test]
fn test_calculate_alignment_undersized_slice_returns_zero_safely() {
    let empty: [u8; 0] = [];
    let offset = calculate_alignment(&empty, &empty, TEST_WIDTH, TEST_HEIGHT);
    assert_eq!(offset.dx, 0);
    assert_eq!(offset.dy, 0);

    let short = vec![0u8; 64];
    let offset_short = calculate_alignment(&short, &short, TEST_WIDTH, TEST_HEIGHT);
    assert_eq!(offset_short.dx, 0);
    assert_eq!(offset_short.dy, 0);
}

#[test]
fn test_calculate_bayer_alignment_known_even_offset() {
    let pixel_count = (TEST_WIDTH as usize) * (TEST_HEIGHT as usize);
    let mut base = vec![0u16; pixel_count];
    for y in 0..TEST_HEIGHT as usize {
        for x in 0..TEST_WIDTH as usize {
            let idx = y * (TEST_WIDTH as usize) + x;
            let hash = x
                .wrapping_mul(HASH_PRIME_X)
                .wrapping_add(y.wrapping_mul(HASH_PRIME_Y))
                .wrapping_add(x.wrapping_mul(y).wrapping_mul(HASH_PRIME_XY));
            base[idx] = u16::try_from(hash % 65536).expect("fits in u16");
        }
    }

    // Shift by even offset (dx = 4, dy = 2) to preserve 2x2 Bayer phase
    let (shift_x, shift_y) = (4_usize, 2_usize);
    let (test_w, test_h) = (TEST_WIDTH as usize, TEST_HEIGHT as usize);
    let mut target = vec![0u16; pixel_count];
    for y in shift_y..test_h {
        for x in shift_x..test_w {
            let src_idx = (y - shift_y) * test_w + (x - shift_x);
            let dst_idx = y * test_w + x;
            target[dst_idx] = base[src_idx];
        }
    }

    let offset = calculate_bayer_alignment(&base, &target, TEST_WIDTH, TEST_HEIGHT);
    assert_eq!(offset.dx, 4, "expected bayer dx=4");
    assert_eq!(offset.dy, 2, "expected bayer dy=2");
}

#[test]
fn test_simd_sad_handles_full_scale_extremes_without_overflow() {
    let pixel_count = (TEST_WIDTH as usize) * (TEST_HEIGHT as usize);
    let base_rgb = vec![0_u8; pixel_count * RGB_BPP];
    let target_rgb = vec![u8::MAX; pixel_count * RGB_BPP];
    let rgb_off = calculate_alignment(&base_rgb, &target_rgb, TEST_WIDTH, TEST_HEIGHT);
    assert!(rgb_off.dx.abs() <= 16 && rgb_off.dy.abs() <= 16);

    let base_bayer = vec![0_u16; pixel_count];
    let target_bayer = vec![u16::MAX; pixel_count];
    let bayer_off = calculate_bayer_alignment(&base_bayer, &target_bayer, TEST_WIDTH, TEST_HEIGHT);
    assert_eq!(bayer_off.dx % 2, 0);
    assert_eq!(bayer_off.dy % 2, 0);
    assert!(bayer_off.dx.abs() <= 16 && bayer_off.dy.abs() <= 16);
}
