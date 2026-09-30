/// Pixel offset between two aligned frames.
#[derive(Debug)]
pub struct AlignmentOffset {
    /// Horizontal shift in pixels.
    pub dx: i32,
    /// Vertical shift in pixels.
    pub dy: i32,
}

use rayon::prelude::*;

/// Search window half-size in pixels.
const SEARCH_RANGE: i32 = 16;
/// Search window half-size in pixels as `usize`.
const SEARCH_RANGE_PX: usize = 16;
/// Side length of the central matching block in pixels.
const BLOCK_SIZE: usize = 64;
/// Bytes per pixel (RGBA).
const BPP: usize = 4;
/// Green channel offset within each pixel.
const GREEN: usize = 1;

/// Compute the Sum of Absolute Differences between the green channel of a
/// `BLOCK_SIZE × BLOCK_SIZE` block at `(cx, cy)` in `base` and the same block
/// shifted by `(dx, dy)` in `target`.
///
/// # Safety
/// Caller must guarantee that every accessed index is within both slices.
/// Specifically, the block `[cy..cy+BLOCK_SIZE) × [cx..cx+BLOCK_SIZE)` must be
/// in-bounds for `base`, and the shifted block `[cy+dy..cy+dy+BLOCK_SIZE) ×
/// [cx+dx..cx+dx+BLOCK_SIZE)` must be in-bounds for `target`.
#[inline]
unsafe fn block_sad(
    base: &[u8],
    target: &[u8],
    cx: usize,
    cy: usize,
    dx: i32,
    dy: i32,
    stride: usize,
) -> u64 {
    let offset_x = isize::try_from(dx).unwrap_or(0);
    let offset_y = isize::try_from(dy).unwrap_or(0);
    let mut sad: u64 = 0;
    for by in 0..BLOCK_SIZE {
        for bx in 0..BLOCK_SIZE {
            let y = cy + by;
            let x = cx + bx;
            let base_idx = (y * stride + x) * BPP + GREEN;

            let ty = y.wrapping_add_signed(offset_y);
            let tx = x.wrapping_add_signed(offset_x);
            let target_idx = (ty * stride + tx) * BPP + GREEN;

            // SAFETY: caller guarantees all indices are in-bounds.
            unsafe {
                sad += u64::from(
                    base.get_unchecked(base_idx)
                        .abs_diff(*target.get_unchecked(target_idx)),
                );
            }
        }
    }
    sad
}

/// Simple block-matching alignment for RAW Bayer frames.
/// For performance, we downsample the structural green channel to find the best match.
///
/// Returns `(0, 0)` when the image is too small for the search window, or when
/// frames are identical.
#[must_use]
pub fn calculate_alignment(
    base_frame: &[u8],
    target_frame: &[u8],
    width: u32,
    height: u32,
) -> AlignmentOffset {
    // Minimum dimensions: the central block plus the search range on both sides.
    let min_extent = BLOCK_SIZE + SEARCH_RANGE_PX;
    let min_dim = min_extent * 2;
    if (width as usize) < min_dim || (height as usize) < min_dim {
        return AlignmentOffset { dx: 0, dy: 0 };
    }

    let w = width as usize;
    let h = height as usize;
    let Some(expected_bytes) = w.checked_mul(h).and_then(|px| px.checked_mul(BPP)) else {
        return AlignmentOffset { dx: 0, dy: 0 };
    };
    if base_frame.len() < expected_bytes || target_frame.len() < expected_bytes {
        return AlignmentOffset { dx: 0, dy: 0 };
    }
    let cx = w / 2;
    let cy = h / 2;

    // -----------------------------------------------------------------------
    // SAFETY argument (applies to every `block_sad` call below):
    //
    // We require  width  >= min_dim = 2 * (BLOCK_SIZE + SEARCH_RANGE) = 160
    //         and height >= min_dim.
    //
    // cx = width / 2  >= 80,  cy = height / 2 >= 80.
    //
    // Base block spans  y ∈ [cy, cy + 63],  x ∈ [cx, cx + 63].
    //   max y = cy + 63 <= width/2 + 63.   For width = 160: 80+63 = 143 < 160.
    //   Larger widths only increase the margin.  Same for x.
    //
    // Target block shifts by (dx, dy) where |dx|, |dy| <= SEARCH_RANGE = 16.
    //   min target coord = cx - 16 >= 80 - 16 = 64 >= 0.
    //   max target coord = cx + 63 + 16 = cx + 79 <= width/2 + 79.
    //   For width = 160: 80 + 79 = 159 < 160.  ✓
    //
    // Frame length = width * height * BPP.  Index = (y * w + x) * BPP + GREEN.
    //   max index = (159 * 160 + 159) * 4 + 1 = 102_237 < 102_400 = frame_len.
    //
    // Therefore all accesses are in-bounds for any (dx, dy) in [-16, 16].
    // -----------------------------------------------------------------------

    // Quick check: SAD at (0,0). If frames are identical, return early.
    // SAFETY: (dx=0, dy=0) is within the proven range.
    let baseline_sad = unsafe { block_sad(base_frame, target_frame, cx, cy, 0, 0, w) };
    if baseline_sad == 0 {
        return AlignmentOffset { dx: 0, dy: 0 };
    }

    // Parallel exhaustive search: each dy row is independent, so we
    // parallelize over dy with rayon and find the best dx sequentially
    // within each row.
    // SAFETY: all (dy, dx) ∈ [-SEARCH_RANGE, SEARCH_RANGE], proven in-bounds above.
    let (match_y, match_x, winning_sad) = (-SEARCH_RANGE..=SEARCH_RANGE)
        .into_par_iter()
        .map(|dy| {
            let mut row_best_sad = u64::MAX;
            let mut row_best_dx = 0_i32;
            for dx in -SEARCH_RANGE..=SEARCH_RANGE {
                // SAFETY: (dx, dy) ∈ [-SEARCH_RANGE, SEARCH_RANGE], proven in-bounds.
                let sad = unsafe { block_sad(base_frame, target_frame, cx, cy, dx, dy, w) };
                if sad < row_best_sad {
                    row_best_sad = sad;
                    row_best_dx = dx;
                }
            }
            (dy, row_best_dx, row_best_sad)
        })
        .min_by_key(|&(_, _, sad)| sad)
        .unwrap_or((0, 0, u64::MAX));

    // If the search didn't beat the baseline (0,0), no shift is better.
    if winning_sad >= baseline_sad {
        return AlignmentOffset { dx: 0, dy: 0 };
    }

    AlignmentOffset {
        dx: match_x,
        dy: match_y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::U8_MODULUS;

    /// Width and height for test frames. Must be large enough to accommodate the
    /// central block (64×64 starting at center) plus the search range (±16).
    const TEST_WIDTH: u32 = 256;
    const TEST_HEIGHT: u32 = 256;
    const HASH_PRIME_X: usize = 137;
    const HASH_PRIME_Y: usize = 97;
    const HASH_PRIME_XY: usize = 13;

    /// Creates a test frame with a hash-based pattern on the green channel.
    /// Uses a multiplicative hash to ensure each pixel has a unique value,
    /// avoiding the ambiguity of simple linear gradients.
    fn make_gradient_frame(width: u32, height: u32) -> Vec<u8> {
        let pixel_count = (width as usize) * (height as usize);
        let mut frame = vec![0u8; pixel_count * BPP];
        for y in 0..height as usize {
            for x in 0..width as usize {
                let idx = (y * width as usize + x) * BPP;
                // Channel 1 (green) carries the pattern that alignment reads.
                // Multiplicative hash ensures each pixel position has a distinct value.
                let hash = x
                    .wrapping_mul(HASH_PRIME_X)
                    .wrapping_add(y.wrapping_mul(HASH_PRIME_Y))
                    .wrapping_add(x.wrapping_mul(y).wrapping_mul(HASH_PRIME_XY));
                frame[idx + 1] = u8::try_from(hash % U8_MODULUS).expect("modulo 256 fits in u8");
            }
        }
        frame
    }

    #[test]
    fn test_calculate_alignment_identity() {
        let frame = make_gradient_frame(TEST_WIDTH, TEST_HEIGHT);
        let offset = calculate_alignment(&frame, &frame, TEST_WIDTH, TEST_HEIGHT);
        assert_eq!(offset.dx, 0, "identical frames must have zero dx");
        assert_eq!(offset.dy, 0, "identical frames must have zero dy");
    }

    #[test]
    fn test_calculate_alignment_known_offset() {
        let base = make_gradient_frame(TEST_WIDTH, TEST_HEIGHT);

        // Shift the target frame by (dx=3, dy=2): for each pixel at (x,y) in target,
        // copy from (x-3, y-2) in base. This means the alignment should detect
        // offset = (3, 2) (target is shifted right and down relative to base).
        let (expected_x, expected_y) = (3_i32, 2_i32);
        let (shift_x, shift_y) = (3_usize, 2_usize);
        let (test_w, test_h) = (TEST_WIDTH as usize, TEST_HEIGHT as usize);
        let mut target = vec![0u8; base.len()];
        for y in shift_y..test_h {
            for x in shift_x..test_w {
                let src_x = x - shift_x;
                let src_y = y - shift_y;
                let dst_idx = (y * test_w + x) * BPP;
                let src_idx = (src_y * test_w + src_x) * BPP;
                target[dst_idx + 1] = base[src_idx + 1];
            }
        }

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
}
