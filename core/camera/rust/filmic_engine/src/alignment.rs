/// Pixel offset between two aligned frames.
#[derive(Debug)]
pub struct AlignmentOffset {
    /// Horizontal shift in pixels.
    pub dx: i32,
    /// Vertical shift in pixels.
    pub dy: i32,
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
    // Bytes per pixel (RGBA)
    const BPP: usize = 4;
    // Green channel offset within each pixel
    const GREEN: usize = 1;

    // Search window size (pixels)
    let search_range: i32 = 16;
    let block_size: usize = 64;

    // Minimum dimensions: the central block plus the search range on both sides.
    #[allow(clippy::cast_sign_loss)] // search_range is a positive constant
    let min_extent = block_size + search_range as usize;
    let min_dim = min_extent * 2;
    if (width as usize) < min_dim || (height as usize) < min_dim {
        return AlignmentOffset { dx: 0, dy: 0 };
    }

    // Pick a central block for matching
    let cx = (width as usize) / 2;
    let cy = (height as usize) / 2;
    let w = width as usize;
    #[allow(clippy::cast_possible_wrap)] // image dimensions are always < i32::MAX
    let (width_i32, height_i32) = (width as i32, height as i32);

    let (mut match_x, mut match_y) = (0_i32, 0_i32);
    let mut min_sad = u64::MAX;

    // 1. Calculate SAD at (0,0) first to set a baseline
    let mut baseline_sad: u64 = 0;
    let mut best_valid: u64 = 0;
    for by in 0..block_size {
        for bx in 0..block_size {
            let y = cy + by;
            let x = cx + bx;
            let base_idx = (y * w + x) * BPP + GREEN;
            if base_idx < base_frame.len() && base_idx < target_frame.len() {
                let diff =
                    (i16::from(base_frame[base_idx]) - i16::from(target_frame[base_idx])).abs();
                // diff.abs() is in [0, 255], always fits in u64
                #[allow(clippy::cast_sign_loss)] // abs() guarantees non-negative
                {
                    baseline_sad += diff as u64;
                }
                best_valid += 1;
            }
        }
    }
    if best_valid > 0 {
        min_sad = baseline_sad; // Use raw SAD for baseline
        if min_sad == 0 {
            return AlignmentOffset { dx: 0, dy: 0 };
        }
    }

    // 2. Search the rest of the range
    for dy in -search_range..=search_range {
        for dx in -search_range..=search_range {
            if dx == 0 && dy == 0 {
                continue;
            }

            let mut sad: u64 = 0;
            let mut valid_pixels: u64 = 0;

            for by in 0..block_size {
                for bx in 0..block_size {
                    let y = cy + by;
                    let x = cx + bx;

                    // target_y/target_x are i32; checked above that cx/cy are large enough.
                    #[allow(clippy::cast_possible_wrap, clippy::cast_possible_truncation)]
                    // y, x are bounded by image dimensions (< i32::MAX)
                    let target_y = y as i32 + dy;
                    #[allow(clippy::cast_possible_wrap, clippy::cast_possible_truncation)]
                    let target_x = x as i32 + dx;

                    if target_y >= 0
                        && target_y < height_i32
                        && target_x >= 0
                        && target_x < width_i32
                    {
                        let base_idx = (y * w + x) * BPP + GREEN;
                        // target_y/target_x are non-negative per the guard above
                        #[allow(clippy::cast_sign_loss)]
                        let target_idx = (target_y as usize * w + target_x as usize) * BPP + GREEN;

                        if target_idx < target_frame.len() && base_idx < base_frame.len() {
                            let diff = (i16::from(base_frame[base_idx])
                                - i16::from(target_frame[target_idx]))
                            .abs();
                            #[allow(clippy::cast_sign_loss)] // abs() guarantees non-negative
                            {
                                sad += diff as u64;
                            }
                            valid_pixels += 1;
                        }
                    }
                }
            }

            if valid_pixels > 0 {
                // If block sizes differ (at edges), we must normalize.
                // To avoid precision loss, we compare sad * best_valid < min_sad * valid_pixels
                if sad * best_valid < min_sad * valid_pixels {
                    min_sad = sad;
                    best_valid = valid_pixels; // Update baseline valid count
                    match_x = dx;
                    match_y = dy;
                }
                if min_sad == 0 {
                    return AlignmentOffset {
                        dx: match_x,
                        dy: match_y,
                    };
                }
            }
        }
    }

    AlignmentOffset {
        dx: match_x,
        dy: match_y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Width and height for test frames. Must be large enough to accommodate the
    /// central block (64×64 starting at center) plus the search range (±16).
    const TEST_WIDTH: u32 = 256;
    const TEST_HEIGHT: u32 = 256;
    /// Bytes per pixel — alignment.rs reads index 1 of each 4-byte pixel (green channel).
    const BPP: usize = 4;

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
                    .wrapping_mul(137)
                    .wrapping_add(y.wrapping_mul(97))
                    .wrapping_add(x.wrapping_mul(y).wrapping_mul(13));
                #[allow(clippy::cast_possible_truncation)] // % 256 guarantees value fits in u8
                {
                    frame[idx + 1] = (hash % 256) as u8;
                }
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
        #[allow(clippy::cast_possible_wrap)] // test constants fit in i32
        let (test_w, test_h) = (TEST_WIDTH as i32, TEST_HEIGHT as i32);
        let mut target = vec![0u8; base.len()];
        for y in 0..test_h {
            for x in 0..test_w {
                let src_x = x - expected_x;
                let src_y = y - expected_y;
                if src_x >= 0 && src_x < test_w && src_y >= 0 && src_y < test_h {
                    // All values are non-negative per the loop range and if condition
                    #[allow(clippy::cast_sign_loss)]
                    let dst_idx = (y as usize * TEST_WIDTH as usize + x as usize) * BPP;
                    #[allow(clippy::cast_sign_loss)]
                    let src_idx = (src_y as usize * TEST_WIDTH as usize + src_x as usize) * BPP;
                    target[dst_idx + 1] = base[src_idx + 1];
                }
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
}
