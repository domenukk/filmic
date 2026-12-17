//! Same-color `2×2` Bayer CFA subgrid monotone Catmull-Rom resampler (`wide::f32x8` SIMD +
//! Rayon) and Wiener ghost weight.

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use super::WarpedSameColorCfa;
use crate::{
    alignment::BurstAlignmentWarp,
    constants::{
        WIENER_GHOST_VARIANCE_K, WIENER_NOISE_EPSILON, clamp_ordered_f32, f32_floor_usize,
        usize_to_f32,
    },
};

const SIMD_LANES: usize = 8;

#[inline]
fn catmull(t: f32) -> [f32; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [
        -0.5 * t + t2 - 0.5 * t3,
        1.0 - 2.5 * t2 + 1.5 * t3,
        0.5 * t + 2.0 * t2 - 1.5 * t3,
        -0.5 * t2 + 0.5 * t3,
    ]
}

#[inline]
fn catmull_simd(t: f32x8) -> [f32x8; 4] {
    let t2 = t * t;
    let t3 = t2 * t;
    let half = f32x8::splat(0.5);
    let c15 = f32x8::splat(1.5);
    let c20 = f32x8::splat(2.0);
    let c25 = f32x8::splat(2.5);
    [
        t2 - half * t - half * t3,
        f32x8::ONE - c25 * t2 + c15 * t3,
        half * t + c20 * t2 - c15 * t3,
        half * t3 - half * t2,
    ]
}

fn sample_catmull_subgrid_simd8(
    src: &[f32],
    w: usize,
    (cx, cy): (usize, usize),
    oy: usize,
    oxs: [usize; SIMD_LANES],
    (u0s, v0s): ([usize; SIMD_LANES], [usize; SIMD_LANES]),
    (frac_col, frac_row): (f32x8, f32x8),
) -> ([f32; SIMD_LANES], [f32; SIMD_LANES]) {
    let idx =
        |b: usize, o: isize, lim: usize| b.checked_add_signed(o).map_or(0, |v| v.min(lim - 1));
    let wx = catmull_simd(frac_col);
    let wy = catmull_simd(frac_row);
    let (mut val, mut lo, mut hi) = (
        f32x8::ZERO,
        f32x8::splat(f32::INFINITY),
        f32x8::splat(f32::NEG_INFINITY),
    );
    for (iv, &wy_v) in wy.iter().enumerate() {
        let off_v = iv.cast_signed() - 1;
        let mut racc = f32x8::ZERO;
        for (iu, &wx_v) in wx.iter().enumerate() {
            let off_u = iu.cast_signed() - 1;
            let taps = f32x8::from(std::array::from_fn(|l| {
                let cv = idx(v0s[l], off_v, cy);
                let cu = idx(u0s[l], off_u, cx);
                src[(2 * cv + oy) * w + 2 * cu + oxs[l]]
            }));
            racc += wx_v * taps;
            if (1..=2).contains(&iv) && (1..=2).contains(&iu) {
                lo = lo.min(taps);
                hi = hi.max(taps);
            }
        }
        val += wy_v * racc;
    }
    let clamped = val.max(lo).min(hi);
    (clamped.to_array(), hi.to_array())
}

fn sample_catmull_subgrid(
    src: &[f32],
    w: usize,
    (cx, cy): (usize, usize),
    (ox, oy): (usize, usize),
    (u0, v0): (usize, usize),
    (fx, fy): (f32, f32),
) -> (f32, f32) {
    let idx =
        |b: usize, o: isize, lim: usize| b.checked_add_signed(o).map_or(0, |v| v.min(lim - 1));
    let (wx, wy) = (catmull(fx), catmull(fy));
    let us = [idx(u0, -1, cx), u0, idx(u0, 1, cx), idx(u0, 2, cx)];
    let vs = [idx(v0, -1, cy), v0, idx(v0, 1, cy), idx(v0, 2, cy)];
    let (mut val, mut lo, mut hi) = (0.0_f32, f32::INFINITY, f32::NEG_INFINITY);
    for (iv, &cv) in vs.iter().enumerate() {
        let ro = (2 * cv + oy) * w;
        let mut racc = 0.0_f32;
        for (iu, &cu) in us.iter().enumerate() {
            let s = src[ro + 2 * cu + ox];
            racc += wx[iu] * s;
            if (1..=2).contains(&iv) && (1..=2).contains(&iu) {
                (lo, hi) = (lo.min(s), hi.max(s));
            }
        }
        val += wy[iv] * racc;
    }
    (clamp_ordered_f32(val, lo, hi), hi)
}

#[cfg(feature = "gpu")]
pub(crate) fn sample_bayer_catmull_point(
    src: &[f32],
    (w, h): (usize, usize),
    (ox, oy): (usize, usize),
    (wx, wy): (f32, f32),
) -> (f32, f32) {
    let (cx, cy) = ((w / 2).max(1), (h / 2).max(1));
    let (bc, br) = (usize_to_f32(cx - 1), usize_to_f32(cy - 1));
    let gx = (0.5 * (wx - usize_to_f32(ox))).clamp(0.0, bc);
    let gy = (0.5 * (wy - usize_to_f32(oy))).clamp(0.0, br);
    let u0 = f32_floor_usize(gx).min(cx - 1);
    let v0 = f32_floor_usize(gy).min(cy - 1);
    sample_catmull_subgrid(
        src,
        w,
        (cx, cy),
        (ox, oy),
        (u0, v0),
        (
            (gx - usize_to_f32(u0)).clamp(0.0, 1.0),
            (gy - usize_to_f32(v0)).clamp(0.0, 1.0),
        ),
    )
}

type WarpRowItem<'a> = (usize, ((&'a mut [f32], &'a mut [f32]), &'a mut [bool]));

fn resample_row_simd(
    src_cfa: &[f32],
    (w, h): (usize, usize),
    warp: &BurstAlignmentWarp,
    (y, ((dr, tr), vr)): WarpRowItem<'_>,
) {
    let (cx, cy) = (w / 2, h / 2);
    let (bc, br) = (usize_to_f32(cx - 1), usize_to_f32(cy - 1));
    let (bw, bh) = (usize_to_f32(w) - 0.5, usize_to_f32(h) - 0.5);
    let (oy, yf) = (y & 1, usize_to_f32(y));
    let oyf = usize_to_f32(oy);
    let mut x0 = 0_usize;
    while x0 + SIMD_LANES <= w {
        let mut in_bounds = [false; SIMD_LANES];
        let mut oxs = [0_usize; SIMD_LANES];
        let mut u0s = [0_usize; SIMD_LANES];
        let mut v0s = [0_usize; SIMD_LANES];
        let mut fxs = [0.0_f32; SIMD_LANES];
        let mut fys = [0.0_f32; SIMD_LANES];
        let mut any_valid = false;
        for l in 0..SIMD_LANES {
            let x = x0 + l;
            let ox = x & 1;
            oxs[l] = ox;
            let (wx, wy) = warp.warp_cfa(usize_to_f32(x), yf);
            if wx < -0.5 || wx > bw || wy < -0.5 || wy > bh {
                continue;
            }
            in_bounds[l] = true;
            any_valid = true;
            let gx = ((wx - usize_to_f32(ox)) * 0.5).clamp(0.0, bc);
            let gy = ((wy - oyf) * 0.5).clamp(0.0, br);
            let (u0, v0) = (
                f32_floor_usize(gx).min(cx - 1),
                f32_floor_usize(gy).min(cy - 1),
            );
            u0s[l] = u0;
            v0s[l] = v0;
            fxs[l] = (gx - usize_to_f32(u0)).clamp(0.0, 1.0);
            fys[l] = (gy - usize_to_f32(v0)).clamp(0.0, 1.0);
        }
        if any_valid {
            let (interps, peaks) = sample_catmull_subgrid_simd8(
                src_cfa,
                w,
                (cx, cy),
                oy,
                oxs,
                (u0s, v0s),
                (f32x8::from(fxs), f32x8::from(fys)),
            );
            for l in 0..SIMD_LANES {
                let x = x0 + l;
                if in_bounds[l] {
                    (dr[x], tr[x], vr[x]) = (interps[l], peaks[l], true);
                } else {
                    (dr[x], tr[x], vr[x]) = (0.0, 0.0, false);
                }
            }
        } else {
            for l in 0..SIMD_LANES {
                let x = x0 + l;
                (dr[x], tr[x], vr[x]) = (0.0, 0.0, false);
            }
        }
        x0 += SIMD_LANES;
    }
    for x in x0..w {
        let ox = x & 1;
        let (wx, wy) = warp.warp_cfa(usize_to_f32(x), yf);
        if wx < -0.5 || wx > bw || wy < -0.5 || wy > bh {
            (dr[x], tr[x], vr[x]) = (0.0, 0.0, false);
            continue;
        }
        let gx = ((wx - usize_to_f32(ox)) * 0.5).clamp(0.0, bc);
        let gy = ((wy - oyf) * 0.5).clamp(0.0, br);
        let (u0, v0) = (
            f32_floor_usize(gx).min(cx - 1),
            f32_floor_usize(gy).min(cy - 1),
        );
        let (interp, pk) = sample_catmull_subgrid(
            src_cfa,
            w,
            (cx, cy),
            (ox, oy),
            (u0, v0),
            (
                (gx - usize_to_f32(u0)).clamp(0.0, 1.0),
                (gy - usize_to_f32(v0)).clamp(0.0, 1.0),
            ),
        );
        (dr[x], tr[x], vr[x]) = (interp, pk, true);
    }
}

/// Resamples `src_cfa` into an existing [`WarpedSameColorCfa`] scratch buffer without reallocating.
pub fn resample_same_color_cfa_subgrid_into(
    src_cfa: &[f32],
    width: u32,
    height: u32,
    warp: &BurstAlignmentWarp,
    out: &mut WarpedSameColorCfa,
) {
    let (w, h) = (width as usize, height as usize);
    let count = w * h;
    if warp.is_identity() || w < 2 || h < 2 || src_cfa.len() < count {
        let n = count.min(src_cfa.len());
        out.aligned.clear();
        out.aligned.extend_from_slice(&src_cfa[..n]);
        out.max_tap.clear();
        out.max_tap.extend_from_slice(&src_cfa[..n]);
        out.valid.clear();
        out.valid.resize(count, true);
        return;
    }
    out.aligned.resize(count, 0.0);
    out.max_tap.resize(count, 0.0);
    out.valid.clear();
    out.valid.resize(count, false);
    let run = |item: WarpRowItem<'_>| resample_row_simd(src_cfa, (w, h), warp, item);
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    out.aligned
        .par_chunks_exact_mut(w)
        .zip(out.max_tap.par_chunks_exact_mut(w))
        .zip(out.valid.par_chunks_exact_mut(w))
        .enumerate()
        .for_each(run);
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    out.aligned
        .chunks_exact_mut(w)
        .zip(out.max_tap.chunks_exact_mut(w))
        .zip(out.valid.chunks_exact_mut(w))
        .enumerate()
        .for_each(run);
}

/// Resamples `src_cfa` onto the reference Bayer CFA grid strictly within each same-color `2×2`
/// subgrid using monotone range-clamped `4×4` Catmull-Rom interpolation.
#[must_use]
pub fn resample_same_color_cfa_subgrid(
    src_cfa: &[f32],
    width: u32,
    height: u32,
    warp: &BurstAlignmentWarp,
) -> WarpedSameColorCfa {
    let count = (width as usize).saturating_mul(height as usize);
    let mut out = WarpedSameColorCfa::with_capacity(count);
    resample_same_color_cfa_subgrid_into(src_cfa, width, height, warp, &mut out);
    out
}

/// Smooth Poisson-Gaussian Wiener ghost-rejection weight `1 / (1 + (delta_sq / (k * sigma_sq + eps))^2)`.
#[inline]
#[must_use]
pub fn wiener_ghost_rejection_weight(delta_sq: f32, sigma_sq: f32) -> f32 {
    let r =
        delta_sq.max(0.0) / (WIENER_GHOST_VARIANCE_K * sigma_sq.max(0.0) + WIENER_NOISE_EPSILON);
    1.0 / (1.0 + r * r)
}

/// Vectorized `wide::f32x8` Poisson-Gaussian Wiener ghost-rejection weight matching
/// [`wiener_ghost_rejection_weight`] 1:1.
#[inline]
#[must_use]
pub fn wiener_ghost_rejection_weight_simd(delta_sq: f32x8, sigma_sq: f32x8) -> f32x8 {
    let k_v = f32x8::splat(WIENER_GHOST_VARIANCE_K);
    let eps_v = f32x8::splat(WIENER_NOISE_EPSILON);
    let r = delta_sq.max(f32x8::ZERO) / (k_v * sigma_sq.max(f32x8::ZERO) + eps_v);
    f32x8::ONE / (f32x8::ONE + r * r)
}
