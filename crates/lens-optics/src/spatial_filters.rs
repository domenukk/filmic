//! Reusable `O(N)` 2D separable spatial filters with `wide::f32x8` / `wide::f64x4` SIMD passes:
//! - Van Herk / Gil–Werman exact sliding-window minimum filter (`3` comparisons per pixel,
//!   independent of window radius).
//! - Integral-sum / sliding-window box mean filter (`f64` horizontal prefix + row-major
//!   `wide::f64x4` vertical SIMD accumulation).

use wide::{f32x8, f64x4};

pub(crate) const SIMD_F32_LANES: usize = 8;
const SIMD_F64_LANES: usize = 4;

#[inline]
pub(crate) fn f64_to_f32(val: f64) -> f32 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded optical plane average fits cleanly in f32"
    )]
    {
        val as f32
    }
}

#[inline]
pub(crate) fn usize_to_f64(val: usize) -> f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "bounded pixel count and window size fit cleanly in f64"
    )]
    {
        val as f64
    }
}

#[inline]
pub(crate) fn load_f32x8(slice: &[f32]) -> f32x8 {
    let mut buf = [0.0_f32; SIMD_F32_LANES];
    buf.copy_from_slice(&slice[..SIMD_F32_LANES]);
    f32x8::from(buf)
}

#[inline]
fn load_f64x4_from_f32(slice: &[f32]) -> f64x4 {
    f64x4::from([
        f64::from(slice[0]),
        f64::from(slice[1]),
        f64::from(slice[2]),
        f64::from(slice[3]),
    ])
}

#[inline]
fn load_f64x4(slice: &[f64]) -> f64x4 {
    let mut buf = [0.0_f64; SIMD_F64_LANES];
    buf.copy_from_slice(&slice[..SIMD_F64_LANES]);
    f64x4::from(buf)
}

#[inline]
fn add_row_f32_to_f64_simd(col_sum: &mut [f64], row: &[f32]) {
    let width = col_sum.len();
    let mut col_x = 0_usize;
    while col_x + SIMD_F64_LANES <= width {
        let sum_v = load_f64x4(&col_sum[col_x..]) + load_f64x4_from_f32(&row[col_x..]);
        col_sum[col_x..col_x + SIMD_F64_LANES].copy_from_slice(&sum_v.to_array());
        col_x += SIMD_F64_LANES;
    }
    while col_x < width {
        col_sum[col_x] += f64::from(row[col_x]);
        col_x += 1;
    }
}

#[inline]
fn sub_row_f32_from_f64_simd(col_sum: &mut [f64], row: &[f32]) {
    let width = col_sum.len();
    let mut col_x = 0_usize;
    while col_x + SIMD_F64_LANES <= width {
        let sum_v = load_f64x4(&col_sum[col_x..]) - load_f64x4_from_f32(&row[col_x..]);
        col_sum[col_x..col_x + SIMD_F64_LANES].copy_from_slice(&sum_v.to_array());
        col_x += SIMD_F64_LANES;
    }
    while col_x < width {
        col_sum[col_x] -= f64::from(row[col_x]);
        col_x += 1;
    }
}

#[inline]
fn write_scaled_col_sum_simd(dst_row: &mut [f32], col_sum: &[f64], inv_count: f64) {
    let width = dst_row.len();
    let scale_v = f64x4::splat(inv_count);
    let mut col_x = 0_usize;
    while col_x + SIMD_F64_LANES <= width {
        let arr = (load_f64x4(&col_sum[col_x..]) * scale_v).to_array();
        dst_row[col_x] = f64_to_f32(arr[0]);
        dst_row[col_x + 1] = f64_to_f32(arr[1]);
        dst_row[col_x + 2] = f64_to_f32(arr[2]);
        dst_row[col_x + 3] = f64_to_f32(arr[3]);
        col_x += SIMD_F64_LANES;
    }
    while col_x < width {
        dst_row[col_x] = f64_to_f32(col_sum[col_x] * inv_count);
        col_x += 1;
    }
}

/// Reusable scratch buffers for zero-allocation separable 2D Van Herk min & box mean passes.
#[derive(Debug, Default)]
pub(crate) struct SpatialFilterScratch {
    pub(crate) horiz_plane: Vec<f32>,
    line_prefix: Vec<f32>,
    line_suffix: Vec<f32>,
    v_prefix: Vec<f32x8>,
    v_suffix: Vec<f32x8>,
    prefix_f64: Vec<f64>,
    col_sum_f64: Vec<f64>,
}

impl SpatialFilterScratch {
    pub(crate) fn ensure_min_buffers(&mut self, width: usize, height: usize, total: usize) {
        self.horiz_plane.resize(total, 0.0);
        let max_dim = width.max(height);
        self.line_prefix.resize(max_dim, 0.0);
        self.line_suffix.resize(max_dim, 0.0);
        self.v_prefix.resize(height, f32x8::ZERO);
        self.v_suffix.resize(height, f32x8::ZERO);
    }

    pub(crate) fn ensure_all_buffers(&mut self, width: usize, height: usize, total: usize) {
        self.ensure_min_buffers(width, height, total);
        self.prefix_f64.resize(width + 1, 0.0);
        self.col_sum_f64.resize(width, 0.0);
    }

    fn van_herk_min_horiz(&mut self, src: &[f32], dims: (usize, usize), radius: usize) {
        let (width, height) = dims;
        let total = width * height;
        let rx = radius.min(width.saturating_sub(1));
        if rx == 0 {
            self.horiz_plane[..total].copy_from_slice(&src[..total]);
            return;
        }
        let win_x = 2 * rx + 1;
        for row_y in 0..height {
            let row_off = row_y * width;
            let srow = &src[row_off..row_off + width];
            let hrow = &mut self.horiz_plane[row_off..row_off + width];
            for (col_x, &val) in srow.iter().enumerate() {
                self.line_prefix[col_x] = if col_x % win_x == 0 {
                    val
                } else {
                    self.line_prefix[col_x - 1].min(val)
                };
            }
            for col_x in (0..width).rev() {
                let val = srow[col_x];
                self.line_suffix[col_x] = if col_x + 1 == width || (col_x + 1) % win_x == 0 {
                    val
                } else {
                    self.line_suffix[col_x + 1].min(val)
                };
            }
            for (col_x, out_slot) in hrow.iter_mut().enumerate() {
                let left = col_x.saturating_sub(rx);
                let right = (col_x + rx).min(width - 1);
                *out_slot = if left == 0 {
                    self.line_prefix[right]
                } else if right + 1 == width && left / win_x == right / win_x {
                    self.line_suffix[left]
                } else {
                    self.line_suffix[left].min(self.line_prefix[right])
                };
            }
        }
    }

    fn van_herk_min_vert_simd(&mut self, dst: &mut [f32], dims: (usize, usize), radius: usize) {
        let (width, height) = dims;
        let total = width * height;
        let ry = radius.min(height.saturating_sub(1));
        if ry == 0 {
            dst[..total].copy_from_slice(&self.horiz_plane[..total]);
            return;
        }
        let win_y = 2 * ry + 1;
        let mut col_x = 0_usize;
        while col_x + SIMD_F32_LANES <= width {
            for row_y in 0..height {
                let val = load_f32x8(&self.horiz_plane[row_y * width + col_x..]);
                self.v_prefix[row_y] = if row_y % win_y == 0 {
                    val
                } else {
                    self.v_prefix[row_y - 1].min(val)
                };
            }
            for row_y in (0..height).rev() {
                let val = load_f32x8(&self.horiz_plane[row_y * width + col_x..]);
                self.v_suffix[row_y] = if row_y + 1 == height || (row_y + 1) % win_y == 0 {
                    val
                } else {
                    self.v_suffix[row_y + 1].min(val)
                };
            }
            for row_y in 0..height {
                let top = row_y.saturating_sub(ry);
                let bot = (row_y + ry).min(height - 1);
                let out_v = if top == 0 {
                    self.v_prefix[bot]
                } else if bot + 1 == height && top / win_y == bot / win_y {
                    self.v_suffix[top]
                } else {
                    self.v_suffix[top].min(self.v_prefix[bot])
                };
                dst[row_y * width + col_x..row_y * width + col_x + SIMD_F32_LANES]
                    .copy_from_slice(&out_v.to_array());
            }
            col_x += SIMD_F32_LANES;
        }
        while col_x < width {
            for row_y in 0..height {
                let val = self.horiz_plane[row_y * width + col_x];
                self.line_prefix[row_y] = if row_y % win_y == 0 {
                    val
                } else {
                    self.line_prefix[row_y - 1].min(val)
                };
            }
            for row_y in (0..height).rev() {
                let val = self.horiz_plane[row_y * width + col_x];
                self.line_suffix[row_y] = if row_y + 1 == height || (row_y + 1) % win_y == 0 {
                    val
                } else {
                    self.line_suffix[row_y + 1].min(val)
                };
            }
            for row_y in 0..height {
                let top = row_y.saturating_sub(ry);
                let bot = (row_y + ry).min(height - 1);
                dst[row_y * width + col_x] = if top == 0 {
                    self.line_prefix[bot]
                } else if bot + 1 == height && top / win_y == bot / win_y {
                    self.line_suffix[top]
                } else {
                    self.line_suffix[top].min(self.line_prefix[bot])
                };
            }
            col_x += 1;
        }
    }

    /// Exact `O(1)`-per-pixel separable 2D sliding-window minimum filter (`(2*radius + 1)^2`
    /// clamped at boundaries).
    pub(crate) fn van_herk_min_2d(
        &mut self,
        src: &[f32],
        dst: &mut [f32],
        dims: (usize, usize),
        radius: usize,
    ) {
        let total = dims.0 * dims.1;
        if total == 0 {
            return;
        }
        if radius == 0 {
            dst[..total].copy_from_slice(&src[..total]);
            return;
        }
        self.van_herk_min_horiz(src, dims, radius);
        self.van_herk_min_vert_simd(dst, dims, radius);
    }

    /// Exact `O(N)` separable 2D box-filter mean (`f64` horizontal prefix sums + row-major
    /// `wide::f64x4` vertical SIMD accumulation).
    pub(crate) fn box_mean_2d(
        &mut self,
        src: &[f32],
        dst: &mut [f32],
        dims: (usize, usize),
        radius: usize,
    ) {
        let (width, height) = dims;
        let total = width * height;
        if total == 0 {
            return;
        }
        if radius == 0 {
            dst[..total].copy_from_slice(&src[..total]);
            return;
        }
        let rx = radius.min(width.saturating_sub(1));
        if rx == 0 {
            self.horiz_plane[..total].copy_from_slice(&src[..total]);
        } else {
            for row_y in 0..height {
                let row_off = row_y * width;
                self.prefix_f64[0] = 0.0;
                for col_x in 0..width {
                    self.prefix_f64[col_x + 1] =
                        self.prefix_f64[col_x] + f64::from(src[row_off + col_x]);
                }
                for col_x in 0..width {
                    let x0 = col_x.saturating_sub(rx);
                    let x1 = (col_x + rx + 1).min(width);
                    let count = usize_to_f64((x1 - x0).max(1));
                    self.horiz_plane[row_off + col_x] =
                        f64_to_f32((self.prefix_f64[x1] - self.prefix_f64[x0]) / count);
                }
            }
        }

        let ry = radius.min(height.saturating_sub(1));
        if ry == 0 {
            dst[..total].copy_from_slice(&self.horiz_plane[..total]);
            return;
        }
        let col_sum = &mut self.col_sum_f64[..width];
        col_sum.fill(0.0);
        for init_y in 0..=ry {
            add_row_f32_to_f64_simd(
                col_sum,
                &self.horiz_plane[init_y * width..(init_y + 1) * width],
            );
        }
        for row_y in 0..height {
            let y0 = row_y.saturating_sub(ry);
            let y1 = (row_y + ry + 1).min(height);
            let inv_count = 1.0 / usize_to_f64((y1 - y0).max(1));
            write_scaled_col_sum_simd(
                &mut dst[row_y * width..(row_y + 1) * width],
                col_sum,
                inv_count,
            );
            if row_y >= ry {
                let leave_y = row_y - ry;
                sub_row_f32_from_f64_simd(
                    col_sum,
                    &self.horiz_plane[leave_y * width..(leave_y + 1) * width],
                );
            }
            let enter_y = row_y + ry + 1;
            if enter_y < height {
                add_row_f32_to_f64_simd(
                    col_sum,
                    &self.horiz_plane[enter_y * width..(enter_y + 1) * width],
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BRUTE_TEST_SEED_A: u32 = 1_664_525;
    const BRUTE_TEST_SEED_C: u32 = 1_013_904_223;
    const BRUTE_TEST_NORM: f32 = 65_535.0;
    const BOX_MEAN_TOL: f32 = 1.0e-5;

    fn pseudo_plane(width: usize, height: usize) -> Vec<f32> {
        let mut state = 0x1234_5678_u32;
        (0..width * height)
            .map(|_| {
                state = state
                    .wrapping_mul(BRUTE_TEST_SEED_A)
                    .wrapping_add(BRUTE_TEST_SEED_C);
                f32::from(u16::try_from(state >> 16).unwrap_or(0)) / BRUTE_TEST_NORM
            })
            .collect()
    }

    fn brute_min_2d(src: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
        let mut out = vec![0.0_f32; width * height];
        for row_y in 0..height {
            let y0 = row_y.saturating_sub(radius);
            let y1 = (row_y + radius).min(height - 1);
            for col_x in 0..width {
                let x0 = col_x.saturating_sub(radius);
                let x1 = (col_x + radius).min(width - 1);
                let mut min_val = f32::INFINITY;
                for yy in y0..=y1 {
                    for xx in x0..=x1 {
                        min_val = min_val.min(src[yy * width + xx]);
                    }
                }
                out[row_y * width + col_x] = min_val;
            }
        }
        out
    }

    fn brute_box_mean_2d(src: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
        let mut out = vec![0.0_f32; width * height];
        for row_y in 0..height {
            let y0 = row_y.saturating_sub(radius);
            let y1 = (row_y + radius).min(height - 1);
            for col_x in 0..width {
                let x0 = col_x.saturating_sub(radius);
                let x1 = (col_x + radius).min(width - 1);
                let mut sum = 0.0_f64;
                let mut cnt = 0_usize;
                for yy in y0..=y1 {
                    for xx in x0..=x1 {
                        sum += f64::from(src[yy * width + xx]);
                        cnt += 1;
                    }
                }
                out[row_y * width + col_x] = f64_to_f32(sum / usize_to_f64(cnt));
            }
        }
        out
    }

    #[test]
    fn van_herk_min_2d_matches_brute_force_bit_for_bit_across_odd_dims() {
        let mut scratch = SpatialFilterScratch::default();
        for (width, height) in [(1, 1), (5, 7), (13, 11), (19, 17), (29, 9)] {
            let src = pseudo_plane(width, height);
            let total = width * height;
            let mut got = vec![0.0_f32; total];
            scratch.ensure_min_buffers(width, height, total);
            for radius in [0_usize, 1, 2, 6, 40] {
                let expected = brute_min_2d(&src, width, height, radius);
                scratch.van_herk_min_2d(&src, &mut got, (width, height), radius);
                for idx in 0..total {
                    assert_eq!(
                        got[idx].to_bits(),
                        expected[idx].to_bits(),
                        "van_herk mismatch at {width}x{height} r={radius} idx={idx}"
                    );
                }
            }
        }
    }

    #[test]
    fn box_mean_2d_matches_brute_force_across_odd_dims() {
        let mut scratch = SpatialFilterScratch::default();
        for (width, height) in [(1, 1), (5, 7), (13, 11), (19, 17), (25, 13)] {
            let src = pseudo_plane(width, height);
            let total = width * height;
            let mut got = vec![0.0_f32; total];
            scratch.ensure_all_buffers(width, height, total);
            for radius in [0_usize, 1, 2, 5, 32] {
                let expected = brute_box_mean_2d(&src, width, height, radius);
                scratch.box_mean_2d(&src, &mut got, (width, height), radius);
                for idx in 0..total {
                    assert!(
                        (got[idx] - expected[idx]).abs() < BOX_MEAN_TOL,
                        "box_mean mismatch at {width}x{height} r={radius} idx={idx}: got={} exp={}",
                        got[idx],
                        expected[idx]
                    );
                }
            }
        }
    }
}
