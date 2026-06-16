#[derive(Debug)]
pub struct AlignmentOffset {
    pub dx: i32,
    pub dy: i32,
}

/// Simple block-matching alignment for RAW Bayer frames.
/// For performance, we downsample the structural green channel to find the best match.
#[must_use]
pub fn calculate_alignment(
    base_frame: &[u8],
    target_frame: &[u8],
    width: u32,
    height: u32,
) -> AlignmentOffset {
    // Search window size (pixels)
    let search_range = 16;
    let block_size = 64;

    // Pick a central block for matching
    let cx = (width / 2) as usize;
    let cy = (height / 2) as usize;

    let mut best_dx = 0;
    let mut best_dy = 0;
    let mut min_sad = u64::MAX;

    // 1. Calculate SAD at (0,0) first to set a baseline
    let mut sad0: u64 = 0;
    let mut valid0 = 0;
    for by in 0..block_size {
        for bx in 0..block_size {
            let y = cy + by;
            let x = cx + bx;
            let base_idx = (y * width as usize + x) * 4;
            if base_idx + 1 < base_frame.len() && base_idx + 1 < target_frame.len() {
                let diff = (i16::from(base_frame[base_idx + 1])
                    - i16::from(target_frame[base_idx + 1]))
                .abs();
                sad0 += diff as u64;
                valid0 += 1;
            }
        }
    }
    if valid0 > 0 {
        min_sad = sad0; // Use raw SAD for baseline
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
            let mut valid_pixels = 0;

            for by in 0..block_size {
                for bx in 0..block_size {
                    let y = cy + by;
                    let x = cx + bx;

                    let target_y = y as i32 + dy;
                    let target_x = x as i32 + dx;

                    if target_y >= 0
                        && target_y < height as i32
                        && target_x >= 0
                        && target_x < width as i32
                    {
                        let base_idx = (y * width as usize + x) * 4;
                        let target_idx =
                            (target_y as usize * width as usize + target_x as usize) * 4;

                        if target_idx + 1 < target_frame.len() && base_idx + 1 < base_frame.len() {
                            let diff = (i16::from(base_frame[base_idx + 1])
                                - i16::from(target_frame[target_idx + 1]))
                            .abs();
                            sad += diff as u64;
                            valid_pixels += 1;
                        }
                    }
                }
            }

            if valid_pixels > 0 {
                // If block sizes differ (at edges), we must normalize.
                // To avoid precision loss, we compare sad * valid0 < sad0 * valid_pixels
                if sad * (valid0 as u64) < min_sad * (valid_pixels as u64) {
                    min_sad = sad;
                    valid0 = valid_pixels; // Update baseline valid count
                    best_dx = dx;
                    best_dy = dy;
                }
                if min_sad == 0 {
                    return AlignmentOffset {
                        dx: best_dx,
                        dy: best_dy,
                    };
                }
            }
        }
    }

    AlignmentOffset {
        dx: best_dx,
        dy: best_dy,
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
                frame[idx + 1] = (hash % 256) as u8;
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
        let shift_dx: i32 = 3;
        let shift_dy: i32 = 2;
        let mut target = vec![0u8; base.len()];
        for y in 0..TEST_HEIGHT as i32 {
            for x in 0..TEST_WIDTH as i32 {
                let src_x = x - shift_dx;
                let src_y = y - shift_dy;
                if src_x >= 0
                    && src_x < TEST_WIDTH as i32
                    && src_y >= 0
                    && src_y < TEST_HEIGHT as i32
                {
                    let dst_idx = (y as usize * TEST_WIDTH as usize + x as usize) * BPP;
                    let src_idx = (src_y as usize * TEST_WIDTH as usize + src_x as usize) * BPP;
                    target[dst_idx + 1] = base[src_idx + 1];
                }
            }
        }

        let offset = calculate_alignment(&base, &target, TEST_WIDTH, TEST_HEIGHT);
        assert_eq!(
            offset.dx, shift_dx,
            "expected dx={shift_dx}, got dx={}",
            offset.dx
        );
        assert_eq!(
            offset.dy, shift_dy,
            "expected dy={shift_dy}, got dy={}",
            offset.dy
        );
    }
}
