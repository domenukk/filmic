//! `6×6` Fujifilm X-Trans pre-demosaic lateral CA polynomial estimation and `wide::f32x8` SIMD
//! Moving Least Squares same-color warping.

use dng_io::{CfaColor, XTransCfaPattern};
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use super::{
    CLIP_CEILING, DARK_NOISE_FLOOR, DIST_EPS, ESTIMATION_GRID_DIVISOR, EdgeObs,
    LateralCaPolynomial, MAX_CA_SHIFT_PX, MIN_RADIAL_COS, MIN_RADIAL_GRAD, MIN_RADIUS_FRAC,
    PATCH_LEN, PATCH_RAD, SIMD_LANES, norm_patch, normalize_auto_ca_strength, refine_radial_shift,
    solve_cubic_irls,
};
use crate::constants::{clamp_ordered_f32, f32_round_isize, isize_to_f32, usize_to_f32};

const XTRANS_PERIOD: usize = 6;
const XTRANS_MLS_EPS: f32 = 0.08;
const XTRANS_MLS_REL_DET_EPS: f32 = 1.0e-3;
const XTRANS_MLS_EXACT_DIST2_EPS: f32 = 1.0e-8;
const XTRANS_MLS_WEIGHT_MIN: f32 = 1.0e-8;
const XTRANS_MLS_RADIUS: isize = 2;
const XTRANS_BLOCK_STEP: usize = 3;
const XTRANS_EST_MARGIN: usize = 6;
const XTRANS_PATCH_STEP: isize = 2;
const XTRANS_GRAD_STRIDE: usize = 2;
const XTRANS_SIMD_LANES: [f32; SIMD_LANES] = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0];

#[inline]
const fn mod_xtrans_u32(coord: usize) -> u32 {
    match coord % XTRANS_PERIOD {
        0 => 0,
        1 => 1,
        2 => 2,
        3 => 3,
        4 => 4,
        _ => 5,
    }
}

#[inline]
fn xtrans_color_at(cfa: XTransCfaPattern, x: usize, y: usize) -> CfaColor {
    cfa.color_at(mod_xtrans_u32(y), mod_xtrans_u32(x))
}

#[inline]
fn clamp_coord_isize(coord: isize, limit: usize) -> usize {
    if coord <= 0 {
        0
    } else {
        coord.cast_unsigned().min(limit - 1)
    }
}

/// Evaluates unbiased local green luminance on a `6×6` X-Trans mosaic at `(x, y)` via degree-1
/// Moving Least Squares (exact with zero spatial centroid bias on linear ramps despite asymmetric
/// `6×6` X-Trans Green neighborhoods).
#[inline]
fn eval_xtrans_green_at(
    cfa_f32: &[f32],
    (w, h): (usize, usize),
    cfa: XTransCfaPattern,
    (x, y): (usize, usize),
) -> f32 {
    if xtrans_color_at(cfa, x, y) == CfaColor::Green {
        return cfa_f32[y * w + x];
    }
    sample_xtrans_same_color_mls(
        cfa_f32,
        (w, h),
        cfa,
        CfaColor::Green,
        usize_to_f32(x),
        usize_to_f32(y),
    )
}

/// Evaluates a continuous same-color channel (`Red` or `Blue`) at arbitrary subpixel `(u, v)` on
/// a `6×6` X-Trans mosaic via weighted degree-1 Moving Least Squares (exact on linear ramps,
/// zero cross-channel contamination, range-clamped to local same-color taps).
fn sample_xtrans_same_color_mls(
    cfa_f32: &[f32],
    (w, h): (usize, usize),
    cfa: XTransCfaPattern,
    target: CfaColor,
    u: f32,
    v: f32,
) -> f32 {
    let uc = u.clamp(0.0, usize_to_f32(w - 1));
    let vc = v.clamp(0.0, usize_to_f32(h - 1));
    let (ix0, iy0) = (f32_round_isize(uc), f32_round_isize(vc));
    let (mut m00, mut m01, mut m02, mut m11, mut m12, mut m22) = (0.0_f32, 0.0, 0.0, 0.0, 0.0, 0.0);
    let (mut b0, mut b1, mut b2) = (0.0_f32, 0.0, 0.0);
    let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
    for dy in -XTRANS_MLS_RADIUS..=XTRANS_MLS_RADIUS {
        let ny = clamp_coord_isize(iy0 + dy, h);
        let ry = usize_to_f32(ny) - vc;
        for dx in -XTRANS_MLS_RADIUS..=XTRANS_MLS_RADIUS {
            let nx = clamp_coord_isize(ix0 + dx, w);
            if xtrans_color_at(cfa, nx, ny) != target {
                continue;
            }
            let rx = usize_to_f32(nx) - uc;
            let val = cfa_f32[ny * w + nx];
            let d2 = rx * rx + ry * ry;
            if d2 <= XTRANS_MLS_EXACT_DIST2_EPS {
                return val;
            }
            lo = lo.min(val);
            hi = hi.max(val);
            let wt = 1.0 / (d2 + XTRANS_MLS_EPS);
            m00 += wt;
            m01 += wt * rx;
            m02 += wt * ry;
            m11 += wt * rx * rx;
            m12 += wt * rx * ry;
            m22 += wt * ry * ry;
            b0 += wt * val;
            b1 += wt * rx * val;
            b2 += wt * ry * val;
        }
    }
    if m00 <= XTRANS_MLS_WEIGHT_MIN {
        return 0.0;
    }
    let c00 = m11 * m22 - m12 * m12;
    let c01 = m12 * m02 - m01 * m22;
    let c02 = m01 * m12 - m11 * m02;
    let det = m00 * c00 + m01 * c01 + m02 * c02;
    let det_floor = XTRANS_MLS_REL_DET_EPS * (m00 * m11 * m22).max(XTRANS_MLS_WEIGHT_MIN);
    let est = if det > det_floor {
        (b0 * c00 + b1 * c01 + b2 * c02) / det
    } else {
        b0 / m00
    };
    clamp_ordered_f32(est, lo, hi)
}

fn shifted_xtrans_patch(
    cfa_f32: &[f32],
    dims: (usize, usize),
    cfa: XTransCfaPattern,
    target: CfaColor,
    (px, py): (usize, usize),
    (urx, ury): (f32, f32),
    shift_px: f32,
) -> Option<[f32; PATCH_LEN]> {
    let (sc, sr) = (shift_px * urx, shift_px * ury);
    let (pxf, pyf) = (usize_to_f32(px), usize_to_f32(py));
    let margin = usize_to_f32(XTRANS_EST_MARGIN);
    if pxf + sc < margin
        || pxf + sc > usize_to_f32(dims.0) - 1.0 - margin
        || pyf + sr < margin
        || pyf + sr > usize_to_f32(dims.1) - 1.0 - margin
    {
        return None;
    }
    let mut raw = [0.0_f32; PATCH_LEN];
    let mut k = 0;
    for dy in -PATCH_RAD..=PATCH_RAD {
        let fy = pyf + isize_to_f32(dy * XTRANS_PATCH_STEP) + sr;
        for dx in -PATCH_RAD..=PATCH_RAD {
            let fx = pxf + isize_to_f32(dx * XTRANS_PATCH_STEP) + sc;
            let val = sample_xtrans_same_color_mls(cfa_f32, dims, cfa, target, fx, fy);
            if !(DARK_NOISE_FLOOR..CLIP_CEILING).contains(&val) {
                return None;
            }
            raw[k] = val;
            k += 1;
        }
    }
    norm_patch(&raw)
}

fn measure_xtrans_edge(
    cfa_f32: &[f32],
    dims: (usize, usize),
    cfa: XTransCfaPattern,
    target: CfaColor,
    (px, py): (usize, usize),
    (cx, cy, r_max): (f32, f32, f32),
) -> Option<EdgeObs> {
    let (dx, dy) = (usize_to_f32(px) - cx, usize_to_f32(py) - cy);
    let dist = dx.hypot(dy);
    let r_norm = dist / r_max;
    (r_norm >= MIN_RADIUS_FRAC).then_some(())?;
    let ur = (dx / dist, dy / dist);
    let gx = 0.5
        * (eval_xtrans_green_at(cfa_f32, dims, cfa, (px + XTRANS_GRAD_STRIDE, py))
            - eval_xtrans_green_at(cfa_f32, dims, cfa, (px - XTRANS_GRAD_STRIDE, py)));
    let gy = 0.5
        * (eval_xtrans_green_at(cfa_f32, dims, cfa, (px, py + XTRANS_GRAD_STRIDE))
            - eval_xtrans_green_at(cfa_f32, dims, cfa, (px, py - XTRANS_GRAD_STRIDE)));
    let grad_r = (gx * ur.0 + gy * ur.1).abs();
    if grad_r < MIN_RADIAL_GRAD || grad_r < MIN_RADIAL_COS * gx.hypot(gy) {
        return None;
    }
    let mut g_raw = [0.0_f32; PATCH_LEN];
    let mut k = 0;
    for wy in -PATCH_RAD..=PATCH_RAD {
        let sy = py
            .saturating_add_signed(wy * XTRANS_PATCH_STEP)
            .min(dims.1 - 1);
        for wx in -PATCH_RAD..=PATCH_RAD {
            let sx = px
                .saturating_add_signed(wx * XTRANS_PATCH_STEP)
                .min(dims.0 - 1);
            let gv = eval_xtrans_green_at(cfa_f32, dims, cfa, (sx, sy));
            if !(DARK_NOISE_FLOOR..CLIP_CEILING).contains(&gv) {
                return None;
            }
            g_raw[k] = gv;
            k += 1;
        }
    }
    let g_norm = norm_patch(&g_raw)?;
    refine_radial_shift(&g_norm, r_norm, grad_r, |s| {
        shifted_xtrans_patch(cfa_f32, dims, cfa, target, (px, py), ur, s)
    })
}

/// Estimates Green-anchored radial cubic lateral CA polynomial `(c1, c2)` directly from a linear
/// `f32` `6×6` Fujifilm X-Trans CFA mosaic.
#[must_use]
pub fn estimate_xtrans_auto_ca_polynomial(
    cfa_f32: &[f32],
    width: usize,
    height: usize,
    cfa: XTransCfaPattern,
) -> LateralCaPolynomial {
    if width <= 2 * XTRANS_EST_MARGIN + XTRANS_BLOCK_STEP
        || height <= 2 * XTRANS_EST_MARGIN + XTRANS_BLOCK_STEP
        || cfa_f32.len() < width.saturating_mul(height)
    {
        return LateralCaPolynomial::IDENTITY;
    }
    let (cx, cy) = (
        0.5 * usize_to_f32(width) - 0.5,
        0.5 * usize_to_f32(height) - 0.5,
    );
    let r_max = cx.hypot(cy).max(1.0);
    let step_px = ((width.max(height) / ESTIMATION_GRID_DIVISOR).max(XTRANS_BLOCK_STEP)
        / XTRANS_BLOCK_STEP)
        .max(1)
        * XTRANS_BLOCK_STEP;
    let fit = |target: CfaColor| -> [f32; 2] {
        let ys: Vec<usize> = (XTRANS_EST_MARGIN..height - XTRANS_EST_MARGIN)
            .step_by(step_px)
            .collect();
        let scan = |&py: &usize| -> Vec<EdgeObs> {
            (XTRANS_EST_MARGIN..width - XTRANS_EST_MARGIN)
                .step_by(step_px)
                .filter_map(|px| {
                    measure_xtrans_edge(
                        cfa_f32,
                        (width, height),
                        cfa,
                        target,
                        (px, py),
                        (cx, cy, r_max),
                    )
                })
                .collect()
        };
        #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
        let obs: Vec<EdgeObs> = ys.par_iter().map(scan).collect::<Vec<_>>().concat();
        #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
        let obs: Vec<EdgeObs> = ys.iter().flat_map(scan).collect();
        solve_cubic_irls(&obs, r_max)
    };
    LateralCaPolynomial {
        red_c1_c2: fit(CfaColor::Red),
        blue_c1_c2: fit(CfaColor::Blue),
    }
}

/// Estimates and scales a `6×6` X-Trans lateral CA polynomial by `chromatic_aberration_amount`,
/// returning `None` when disabled, too small, or below `0.03 px` peak shift.
#[must_use]
pub fn estimate_scaled_xtrans_auto_ca_polynomial(
    cfa_f32: &[f32],
    width: u32,
    height: u32,
    cfa: XTransCfaPattern,
    chromatic_aberration_amount: f32,
) -> Option<LateralCaPolynomial> {
    let strength = normalize_auto_ca_strength(chromatic_aberration_amount);
    if strength <= 0.0 {
        return None;
    }
    let (w, h) = (usize::try_from(width).ok()?, usize::try_from(height).ok()?);
    let poly = estimate_xtrans_auto_ca_polynomial(cfa_f32, w, h, cfa).scaled(strength);
    (!poly.is_negligible(w, h)).then_some(poly)
}

/// Applies pre-demosaic lateral CA correction (`poly`) on a linear `f32` `6×6` Fujifilm X-Trans
/// CFA mosaic via `wide::f32x8` radial math + same-color Moving Least Squares, preserving exact
/// `6×6` X-Trans CFA phase and leaving all Green photosites 0-ULP untouched.
#[must_use]
pub fn apply_xtrans_auto_ca_cfa_f32_simd(
    cfa_f32: &[f32],
    width: usize,
    height: usize,
    cfa: XTransCfaPattern,
    poly: LateralCaPolynomial,
) -> Vec<f32> {
    let total = width.saturating_mul(height);
    if width < XTRANS_PERIOD || height < XTRANS_PERIOD || cfa_f32.len() < total {
        return cfa_f32.to_vec();
    }
    if poly == LateralCaPolynomial::IDENTITY {
        return cfa_f32[..total].to_vec();
    }
    let mut out = cfa_f32[..total].to_vec();
    let (cx, cy) = (
        0.5 * usize_to_f32(width) - 0.5,
        0.5 * usize_to_f32(height) - 0.5,
    );
    let inv_rm2 = 1.0 / (cx * cx + cy * cy).max(1.0);
    let lanes = f32x8::from(XTRANS_SIMD_LANES);
    let warp_xtrans_row = |(y, dst_row): (usize, &mut [f32])| {
        let yf = usize_to_f32(y);
        let dy = yf - cy;
        let dy2_v = f32x8::splat(dy * dy);
        let irm_v = f32x8::splat(inv_rm2);
        let groups = width / SIMD_LANES;
        for g in 0..groups {
            let x0 = g * SIMD_LANES;
            let xv = f32x8::splat(usize_to_f32(x0)) + lanes;
            let dxv = xv - f32x8::splat(cx);
            let dsq = dxv * dxv + dy2_v;
            let r2 = dsq * irm_v;
            let r4 = r2 * r2;
            let d_red = (f32x8::splat(poly.red_c1_c2[0]) * r2
                + f32x8::splat(poly.red_c1_c2[1]) * r4)
                .to_array();
            let d_blue = (f32x8::splat(poly.blue_c1_c2[0]) * r2
                + f32x8::splat(poly.blue_c1_c2[1]) * r4)
                .to_array();
            let dists = dsq.sqrt().to_array();
            let (xa, dxa) = (xv.to_array(), dxv.to_array());
            for lane in 0..SIMD_LANES {
                let x = x0 + lane;
                let col = xtrans_color_at(cfa, x, y);
                let mut delta = match col {
                    CfaColor::Red => d_red[lane],
                    CfaColor::Blue => d_blue[lane],
                    CfaColor::Green => continue,
                };
                if delta == 0.0 {
                    continue;
                }
                if dists[lane] * delta.abs() > MAX_CA_SHIFT_PX {
                    let lim = MAX_CA_SHIFT_PX / dists[lane].max(DIST_EPS);
                    delta = delta.clamp(-lim, lim);
                }
                dst_row[x] = sample_xtrans_same_color_mls(
                    cfa_f32,
                    (width, height),
                    cfa,
                    col,
                    xa[lane] + dxa[lane] * delta,
                    yf + dy * delta,
                );
            }
        }
        let tail_start = groups * SIMD_LANES;
        for (x, slot) in dst_row.iter_mut().enumerate().take(width).skip(tail_start) {
            let col = xtrans_color_at(cfa, x, y);
            let [c1, c2] = match col {
                CfaColor::Red => poly.red_c1_c2,
                CfaColor::Blue => poly.blue_c1_c2,
                CfaColor::Green => continue,
            };
            if c1 == 0.0 && c2 == 0.0 {
                continue;
            }
            let xf = usize_to_f32(x);
            let dx = xf - cx;
            let dsq = dx * dx + dy * dy;
            let r2 = dsq * inv_rm2;
            let mut delta = c1 * r2 + c2 * r2 * r2;
            let dist = dsq.sqrt();
            if dist * delta.abs() > MAX_CA_SHIFT_PX {
                let lim = MAX_CA_SHIFT_PX / dist.max(DIST_EPS);
                delta = delta.clamp(-lim, lim);
            }
            *slot = sample_xtrans_same_color_mls(
                cfa_f32,
                (width, height),
                cfa,
                col,
                xf + dx * delta,
                yf + dy * delta,
            );
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    out.par_chunks_exact_mut(width)
        .enumerate()
        .for_each(warp_xtrans_row);
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    out.chunks_exact_mut(width)
        .enumerate()
        .for_each(warp_xtrans_row);
    out
}
