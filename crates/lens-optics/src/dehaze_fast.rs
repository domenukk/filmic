//! He–Sun–Tang (2015) Fast Guided Filter `s = 4` subsampled dark-channel + linear `(mean_a, mean_b)`
//! coefficient evaluation and exact pixel-center bilinear upsampling onto the full-resolution
//! luminance guide `I_full`, matched 1:1 to `guided_dehaze.tmpl.wgsl`.

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;

use crate::dehaze_guided::{
    AIRLIGHT_MIN_CHANNEL, GUIDE_LUMA_MAX, GuidedDehazeScratch, recover_guided_dehaze_pixel,
    sanitize_airlight, sanitize_min_transmission,
};
use crate::finishing_simd::{luma709, sanitize_nonneg_scalar};
use crate::spatial_filters::{f64_to_f32, usize_to_f64};

/// Minimum short-edge dimension (`64 px`) at which He–Sun–Tang (2015) Fast Guided Filter `s = 4`
/// subsampling engages; smaller micro-tiles run at exact `s = 1` resolution.
pub const FAST_GUIDED_DEHAZE_MIN_DIM: usize = 64;
/// Subsampling stride (`s = 4`) for He–Sun–Tang (2015) Fast Guided Filter coefficient solving
/// (`16×` fewer coarse pixels, `4×` smaller 1D box radii = `64×` fewer filter taps).
pub const FAST_GUIDED_DEHAZE_SUBSAMPLE: usize = 4;

/// Resolved coarse grid geometry and scaled filter radii for Fast Guided Dehaze (shared 1:1
/// between CPU SIMD and `guided_dehaze.tmpl.wgsl`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FastGuidedDehazeGrid {
    /// Coarse grid width (`ceil(width / stride)`).
    pub sub_width: usize,
    /// Coarse grid height (`ceil(height / stride)`).
    pub sub_height: usize,
    /// Active subsampling factor (`4` when `min(width, height) >= 64`, `1` otherwise).
    pub stride: usize,
    /// Coarse dark-channel patch-min radius (`max((patch_radius + 2) / 4, 1)` when `patch_radius > 0`).
    pub sub_patch_radius: usize,
    /// Coarse guided-filter box radius (`max((guided_radius + 2) / 4, 1)` when `guided_radius > 0`).
    pub sub_guided_radius: usize,
}

/// Computes the canonical [`FastGuidedDehazeGrid`] for `(width, height)` and full-res radii.
#[inline]
#[must_use]
pub const fn fast_guided_dehaze_grid(
    width: usize,
    height: usize,
    patch_radius: usize,
    guided_radius: usize,
) -> FastGuidedDehazeGrid {
    let min_dim = if width < height { width } else { height };
    if min_dim >= FAST_GUIDED_DEHAZE_MIN_DIM {
        let s = FAST_GUIDED_DEHAZE_SUBSAMPLE;
        let half = s / 2;
        let sub_w = width.div_ceil(s);
        let sub_h = height.div_ceil(s);
        let sub_patch = if patch_radius == 0 {
            0
        } else {
            let scaled = patch_radius.saturating_add(half) / s;
            if scaled < 1 { 1 } else { scaled }
        };
        let sub_guided = if guided_radius == 0 {
            0
        } else {
            let scaled = guided_radius.saturating_add(half) / s;
            if scaled < 1 { 1 } else { scaled }
        };
        FastGuidedDehazeGrid {
            sub_width: if sub_w < 1 { 1 } else { sub_w },
            sub_height: if sub_h < 1 { 1 } else { sub_h },
            stride: s,
            sub_patch_radius: sub_patch,
            sub_guided_radius: sub_guided,
        }
    } else {
        FastGuidedDehazeGrid {
            sub_width: if width < 1 { 1 } else { width },
            sub_height: if height < 1 { 1 } else { height },
            stride: 1,
            sub_patch_radius: patch_radius,
            sub_guided_radius: guided_radius,
        }
    }
}

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const FAST_PARALLEL_MIN_PIXELS: usize = 65_536;
const SUBSAMPLE_INV_QUARTER: f32 = 0.25;
const PIXEL_CENTER_OFFSET: f32 = 0.5;

/// Computes `4×4` (or `stride × stride`) block-minimum normalized dark channel `nmin_sub` and
/// block-averaged luminance guide `guide_sub` at `(grid.sub_width, grid.sub_height)`.
pub(crate) fn fill_subsampled_norm_min_and_guide(
    pixels: &[[f32; 3]],
    (width, height): (usize, usize),
    grid: FastGuidedDehazeGrid,
    airlight: [f32; 3],
    norm_min_out: &mut [f32],
    guide_out: &mut [f32],
) {
    let air = sanitize_airlight(airlight);
    let inv_air = [
        1.0 / air[0].max(AIRLIGHT_MIN_CHANNEL),
        1.0 / air[1].max(AIRLIGHT_MIN_CHANNEL),
        1.0 / air[2].max(AIRLIGHT_MIN_CHANNEL),
    ];
    let inv_air_luma = 1.0 / luma709(air).max(AIRLIGHT_MIN_CHANNEL);
    let sw = grid.sub_width;
    let stride = grid.stride;

    let eval_sub_row = |(sy, (nmin_row, guide_row)): (usize, (&mut [f32], &mut [f32]))| {
        let y0 = sy * stride;
        let y1 = (y0 + stride).min(height);
        for sx in 0..sw {
            let x0 = sx * stride;
            let x1 = (x0 + stride).min(width);
            let mut min_dc = f32::INFINITY;
            let mut sum_guide = 0.0_f32;
            let mut count = 0_usize;
            for y in y0..y1 {
                let row = &pixels[y * width + x0..y * width + x1];
                for &px in row {
                    let red = sanitize_nonneg_scalar(px[0]);
                    let green = sanitize_nonneg_scalar(px[1]);
                    let blue = sanitize_nonneg_scalar(px[2]);
                    let nmin = (red * inv_air[0])
                        .min(green * inv_air[1])
                        .min(blue * inv_air[2]);
                    if nmin < min_dc {
                        min_dc = nmin;
                    }
                    let guide =
                        (luma709([red, green, blue]) * inv_air_luma).clamp(0.0, GUIDE_LUMA_MAX);
                    sum_guide += guide;
                    count += 1;
                }
            }
            let inv_cnt = 1.0 / f64_to_f32(usize_to_f64(count.max(1)));
            nmin_row[sx] = if min_dc.is_finite() { min_dc } else { 0.0 };
            guide_row[sx] = sum_guide * inv_cnt;
        }
    };

    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if width.saturating_mul(height) >= FAST_PARALLEL_MIN_PIXELS {
        norm_min_out
            .par_chunks_exact_mut(sw)
            .zip(guide_out.par_chunks_exact_mut(sw))
            .enumerate()
            .for_each(eval_sub_row);
        return;
    }

    norm_min_out
        .chunks_exact_mut(sw)
        .zip(guide_out.chunks_exact_mut(sw))
        .enumerate()
        .for_each(eval_sub_row);
}

#[derive(Clone, Copy)]
struct BilinearAxisTap {
    i0: usize,
    i1: usize,
    frac: f32,
}

#[inline]
fn subsample_coord_tap(coord: usize, sub_len: usize, inv_stride: f32) -> BilinearAxisTap {
    let max_idx = sub_len.saturating_sub(1);
    if max_idx == 0 {
        return BilinearAxisTap {
            i0: 0,
            i1: 0,
            frac: 0.0,
        };
    }
    let pos =
        (f64_to_f32(usize_to_f64(coord)) + PIXEL_CENTER_OFFSET) * inv_stride - PIXEL_CENTER_OFFSET;
    if pos <= 0.0 {
        return BilinearAxisTap {
            i0: 0,
            i1: 0,
            frac: 0.0,
        };
    }
    let max_f = f64_to_f32(usize_to_f64(max_idx));
    if pos >= max_f {
        return BilinearAxisTap {
            i0: max_idx,
            i1: max_idx,
            frac: 0.0,
        };
    }
    // `coord / 4` maps `[4k+2, 4k+3, 4k+4, 4k+5] -> k`, matching `floor((coord + 0.5) / 4 - 0.5)`.
    let i0 = coord.saturating_sub(2) / 4;
    let clamped_i0 = i0.min(max_idx);
    let i1 = (clamped_i0 + 1).min(max_idx);
    let frac = (pos - f64_to_f32(usize_to_f64(clamped_i0))).clamp(0.0, 1.0);
    BilinearAxisTap {
        i0: clamped_i0,
        i1,
        frac,
    }
}

fn precompute_x_taps(width: usize, sub_width: usize, stride: usize) -> Vec<BilinearAxisTap> {
    let inv_stride = if stride == 4 {
        SUBSAMPLE_INV_QUARTER
    } else {
        1.0 / f64_to_f32(usize_to_f64(stride.max(1)))
    };
    (0..width)
        .map(|x| subsample_coord_tap(x, sub_width, inv_stride))
        .collect()
}

#[inline]
fn eval_upsampled_trans_pixel(
    px: [f32; 3],
    inv_air_luma: f32,
    min_t: f32,
    tx: BilinearAxisTap,
    (a_y0, a_y1, b_y0, b_y1): (&[f32], &[f32], &[f32], &[f32]),
    fy: f32,
) -> f32 {
    let a0 = a_y0[tx.i0] + (a_y0[tx.i1] - a_y0[tx.i0]) * tx.frac;
    let a1 = a_y1[tx.i0] + (a_y1[tx.i1] - a_y1[tx.i0]) * tx.frac;
    let slope = a0 + (a1 - a0) * fy;

    let b0 = b_y0[tx.i0] + (b_y0[tx.i1] - b_y0[tx.i0]) * tx.frac;
    let b1 = b_y1[tx.i0] + (b_y1[tx.i1] - b_y1[tx.i0]) * tx.frac;
    let bias = b0 + (b1 - b0) * fy;

    let red = sanitize_nonneg_scalar(px[0]);
    let green = sanitize_nonneg_scalar(px[1]);
    let blue = sanitize_nonneg_scalar(px[2]);
    let guide_full = (luma709([red, green, blue]) * inv_air_luma).clamp(0.0, GUIDE_LUMA_MAX);
    let raw_t = slope * guide_full + bias;
    if raw_t.is_finite() {
        raw_t.clamp(min_t, 1.0)
    } else {
        min_t
    }
}

/// Evaluates the full-resolution refined transmission plane `t(x, y)` by bilinearly upsampling
/// subsampled `(mean_a, mean_b)` from `scratch` onto the full-resolution guide `I_full`.
pub(crate) fn evaluate_upsampled_transmission(
    pixels: &[[f32; 3]],
    (width, height): (usize, usize),
    grid: FastGuidedDehazeGrid,
    airlight: [f32; 3],
    min_transmission: f32,
    scratch: &GuidedDehazeScratch,
) -> Vec<f32> {
    let air = sanitize_airlight(airlight);
    let inv_air_luma = 1.0 / luma709(air).max(AIRLIGHT_MIN_CHANNEL);
    let min_t = sanitize_min_transmission(min_transmission);
    let sw = grid.sub_width;
    let sub_total = sw * grid.sub_height;
    let mean_a = &scratch.corr_i[..sub_total];
    let mean_b = &scratch.corr_ip[..sub_total];
    let x_taps = precompute_x_taps(width, sw, grid.stride);
    let inv_stride = if grid.stride == 4 {
        SUBSAMPLE_INV_QUARTER
    } else {
        1.0 / f64_to_f32(usize_to_f64(grid.stride.max(1)))
    };

    let mut out = vec![1.0_f32; width * height];
    let fill_row = |(y, out_row): (usize, &mut [f32])| {
        let ty = subsample_coord_tap(y, grid.sub_height, inv_stride);
        let a_y0 = &mean_a[ty.i0 * sw..(ty.i0 + 1) * sw];
        let a_y1 = &mean_a[ty.i1 * sw..(ty.i1 + 1) * sw];
        let b_y0 = &mean_b[ty.i0 * sw..(ty.i0 + 1) * sw];
        let b_y1 = &mean_b[ty.i1 * sw..(ty.i1 + 1) * sw];
        let px_row = &pixels[y * width..(y + 1) * width];
        for x in 0..width {
            out_row[x] = eval_upsampled_trans_pixel(
                px_row[x],
                inv_air_luma,
                min_t,
                x_taps[x],
                (a_y0, a_y1, b_y0, b_y1),
                ty.frac,
            );
        }
    };

    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if width.saturating_mul(height) >= FAST_PARALLEL_MIN_PIXELS {
        out.par_chunks_exact_mut(width)
            .enumerate()
            .for_each(fill_row);
        return out;
    }

    out.chunks_exact_mut(width).enumerate().for_each(fill_row);
    out
}

/// Fuses bilinear `(mean_a, mean_b)` upsampling, full-resolution guide evaluation, and Koschmieder
/// radiance recovery in a single streaming pass over `pixels` (zero full-res scratch buffers).
pub(crate) fn recover_radiance_from_subsampled_ab(
    pixels: &mut [[f32; 3]],
    (width, height): (usize, usize),
    grid: FastGuidedDehazeGrid,
    airlight: [f32; 3],
    min_transmission: f32,
    scratch: &GuidedDehazeScratch,
) -> (f32, f32) {
    let air = sanitize_airlight(airlight);
    let inv_air_luma = 1.0 / luma709(air).max(AIRLIGHT_MIN_CHANNEL);
    let min_t_floor = sanitize_min_transmission(min_transmission);
    let sw = grid.sub_width;
    let sub_total = sw * grid.sub_height;
    let mean_a = &scratch.corr_i[..sub_total];
    let mean_b = &scratch.corr_ip[..sub_total];
    let x_taps = precompute_x_taps(width, sw, grid.stride);
    let inv_stride = if grid.stride == 4 {
        SUBSAMPLE_INV_QUARTER
    } else {
        1.0 / f64_to_f32(usize_to_f64(grid.stride.max(1)))
    };

    let apply_row = |(y, row): (usize, &mut [[f32; 3]])| -> (f32, f64) {
        let ty = subsample_coord_tap(y, grid.sub_height, inv_stride);
        let a_y0 = &mean_a[ty.i0 * sw..(ty.i0 + 1) * sw];
        let a_y1 = &mean_a[ty.i1 * sw..(ty.i1 + 1) * sw];
        let b_y0 = &mean_b[ty.i0 * sw..(ty.i0 + 1) * sw];
        let b_y1 = &mean_b[ty.i1 * sw..(ty.i1 + 1) * sw];
        let mut row_min = 1.0_f32;
        let mut row_sum = 0.0_f64;
        for (x, px) in row.iter_mut().enumerate() {
            let trans = eval_upsampled_trans_pixel(
                *px,
                inv_air_luma,
                min_t_floor,
                x_taps[x],
                (a_y0, a_y1, b_y0, b_y1),
                ty.frac,
            );
            *px = recover_guided_dehaze_pixel(*px, air, trans, min_t_floor);
            row_min = row_min.min(trans);
            row_sum += f64::from(trans);
        }
        (row_min, row_sum)
    };

    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    let (min_t, sum_t) = if width.saturating_mul(height) >= FAST_PARALLEL_MIN_PIXELS {
        pixels
            .par_chunks_exact_mut(width)
            .enumerate()
            .map(apply_row)
            .reduce(
                || (1.0_f32, 0.0_f64),
                |(m0, s0), (m1, s1)| (m0.min(m1), s0 + s1),
            )
    } else {
        pixels
            .chunks_exact_mut(width)
            .enumerate()
            .map(apply_row)
            .fold((1.0_f32, 0.0_f64), |(m0, s0), (m1, s1)| {
                (m0.min(m1), s0 + s1)
            })
    };

    #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
    let (min_t, sum_t) = pixels
        .chunks_exact_mut(width)
        .enumerate()
        .map(apply_row)
        .fold((1.0_f32, 0.0_f64), |(m0, s0), (m1, s1)| {
            (m0.min(m1), s0 + s1)
        });

    let total = width.saturating_mul(height).max(1);
    (min_t, f64_to_f32(sum_t / usize_to_f64(total)))
}
