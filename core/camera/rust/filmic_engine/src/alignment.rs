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
