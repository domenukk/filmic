//! `2×2` Bayer pre-demosaic lateral CA polynomial estimation, ROI reuse, and `wide::f32x8` SIMD
//! Catmull-Rom same-color subgrid warping.

use dng_io::{BayerCfa, CfaColor};
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use super::{
    AutoCaUniforms, CLIP_CEILING, DARK_NOISE_FLOOR, DIST_EPS, ESTIMATION_GRID_DIVISOR, EdgeObs,
    LateralCaPolynomial, MAX_CA_SHIFT_PX, MIN_CFA_DIM, MIN_RADIAL_COS, MIN_RADIAL_GRAD,
    MIN_RADIUS_FRAC, PATCH_LEN, PATCH_RAD, SIMD_LANES, norm_patch, normalize_auto_ca_strength,
    refine_radial_shift, solve_cubic_irls,
};
use crate::constants::{clamp_ordered_f32, f32_floor_isize, isize_to_f32, usize_to_f32};

const SUBGRID_MARGIN: usize = 3;
const MIN_WARP_DIM: usize = 4;
const BAYER_STEP_MIN_QUADS: usize = 2;
const GREEN_GRAD_EPS: f32 = 1.0e-5;
const GREEN_GRAD_DENOM_EPS: f32 = 2.0e-5;
const CATMULL_HALF: f32 = 0.5;
const CATMULL_1_5: f32 = 1.5;
const CATMULL_2_0: f32 = 2.0;
const CATMULL_2_5: f32 = 2.5;
const SUBGRID_PATCH_BORDER: f32 = 2.0;
const SUBGRID_MIN_COORD: f32 = 1.0;
const BAYER_SIMD_STRIDE_OFFSETS: [f32; SIMD_LANES] = [0.0, 2.0, 4.0, 6.0, 8.0, 10.0, 12.0, 14.0];

/// Estimates the lateral CA polynomial scaled by normalized `chromatic_aberration_amount`,
/// returning `None` when disabled, smaller than `16×16`, or below `0.03 px` peak shift.
#[must_use]
pub fn estimate_scaled_auto_ca_polynomial(
    cfa_f32: &[f32],
    width: u32,
    height: u32,
    cfa: BayerCfa,
    chromatic_aberration_amount: f32,
) -> Option<LateralCaPolynomial> {
    let strength = normalize_auto_ca_strength(chromatic_aberration_amount);
    if strength <= 0.0 {
        return None;
    }
    let (w, h) = (usize::try_from(width).ok()?, usize::try_from(height).ok()?);
    if w < MIN_CFA_DIM || h < MIN_CFA_DIM {
        return None;
    }
    let poly = estimate_raw_lateral_ca_polynomial(cfa_f32, w, h, cfa).scaled(strength);
    (!poly.is_negligible(w, h)).then_some(poly)
}

#[inline]
fn catmull_weights(t: f32) -> [f32; 4] {
    let t2 = t * t;
    let t3 = t2 * t;
    [
        -CATMULL_HALF * t3 + t2 - CATMULL_HALF * t,
        CATMULL_1_5 * t3 - CATMULL_2_5 * t2 + 1.0,
        -CATMULL_1_5 * t3 + CATMULL_2_0 * t2 + CATMULL_HALF * t,
        CATMULL_HALF * t3 - CATMULL_HALF * t2,
    ]
}

fn find_parity(cfa: BayerCfa, target: CfaColor) -> (usize, usize) {
    for ry in 0..2 {
        for rx in 0..2 {
            if cfa.cell()[ry * 2 + rx] == target {
                return (rx, ry);
            }
        }
    }
    (0, 0)
}

#[inline]
fn eval_c_sub_at(
    cfa_f32: &[f32],
    width: usize,
    (qx, qy): (usize, usize),
    (ox, oy): (usize, usize),
) -> f32 {
    cfa_f32[(2 * qy + oy) * width + (2 * qx + ox)]
}

#[inline]
fn eval_g_sub_at(
    cfa_f32: &[f32],
    (width, height): (usize, usize),
    (qx, qy): (usize, usize),
    (ox, oy): (usize, usize),
) -> f32 {
    let (mx, my) = (width - 1, height - 1);
    let (x, y) = (2 * qx + ox, 2 * qy + oy);
    let rm = &cfa_f32[y * width..(y + 1) * width];
    let ru = &cfa_f32[y.saturating_sub(1) * width..(y.saturating_sub(1) + 1) * width];
    let rd = &cfa_f32[(y + 1).min(my) * width..((y + 1).min(my) + 1) * width];
    let (gw, ge, gn, gs) = (rm[x.saturating_sub(1)], rm[(x + 1).min(mx)], ru[x], rd[x]);
    let (gh, gv) = ((gw - ge).abs(), (gn - gs).abs());
    let wh = (gv + GREEN_GRAD_EPS) / (gh + gv + GREEN_GRAD_DENOM_EPS);
    wh * 0.5 * (gw + ge) + (1.0 - wh) * 0.5 * (gn + gs)
}

fn sample_c_subgrid_direct(
    cfa_f32: &[f32],
    width: usize,
    (qw, qh): (usize, usize),
    (ox, oy): (usize, usize),
    fx: f32,
    fy: f32,
) -> f32 {
    let (bx, by) = (fx.floor(), fy.floor());
    let (ix, iy) = (f32_floor_isize(fx), f32_floor_isize(fy));
    let (wx, wy) = (catmull_weights(fx - bx), catmull_weights(fy - by));
    let (mx, my) = (
        qw.saturating_sub(1).cast_signed(),
        qh.saturating_sub(1).cast_signed(),
    );
    let x0 = (ix - 1).clamp(0, mx).cast_unsigned();
    let x1 = ix.clamp(0, mx).cast_unsigned();
    let x2 = (ix + 1).clamp(0, mx).cast_unsigned();
    let x3 = (ix + 2).clamp(0, mx).cast_unsigned();
    let mut acc = 0.0_f32;
    for (ky, &wrow) in wy.iter().enumerate() {
        let cy = (iy + ky.cast_signed() - 1).clamp(0, my).cast_unsigned();
        let row_off = (2 * cy + oy) * width;
        let rsum = cfa_f32[row_off + (2 * x0 + ox)] * wx[0]
            + cfa_f32[row_off + (2 * x1 + ox)] * wx[1]
            + cfa_f32[row_off + (2 * x2 + ox)] * wx[2]
            + cfa_f32[row_off + (2 * x3 + ox)] * wx[3];
        acc += rsum * wrow;
    }
    acc
}

fn shifted_patch(
    cfa_f32: &[f32],
    width: usize,
    q_dims: (usize, usize),
    parity: (usize, usize),
    (qx, qy): (usize, usize),
    (urx, ury): (f32, f32),
    shift_px: f32,
) -> Option<[f32; PATCH_LEN]> {
    let (sc, sr) = (0.5 * shift_px * urx, 0.5 * shift_px * ury);
    let (lc, lr) = (
        usize_to_f32(q_dims.0.saturating_sub(2)),
        usize_to_f32(q_dims.1.saturating_sub(2)),
    );
    let (qxf, qyf) = (usize_to_f32(qx), usize_to_f32(qy));
    if qxf - SUBGRID_PATCH_BORDER + sc < SUBGRID_MIN_COORD
        || qxf + SUBGRID_PATCH_BORDER + sc > lc
        || qyf - SUBGRID_PATCH_BORDER + sr < SUBGRID_MIN_COORD
        || qyf + SUBGRID_PATCH_BORDER + sr > lr
    {
        return None;
    }
    let mut raw = [0.0_f32; PATCH_LEN];
    let mut k = 0;
    for dy in -PATCH_RAD..=PATCH_RAD {
        let fy = qyf + isize_to_f32(dy) + sr;
        for dx in -PATCH_RAD..=PATCH_RAD {
            let val = sample_c_subgrid_direct(
                cfa_f32,
                width,
                q_dims,
                parity,
                qxf + isize_to_f32(dx) + sc,
                fy,
            );
            if !(DARK_NOISE_FLOOR..CLIP_CEILING).contains(&val) {
                return None;
            }
            raw[k] = val;
            k += 1;
        }
    }
    norm_patch(&raw)
}

fn measure_edge(
    cfa_f32: &[f32],
    full_dims: (usize, usize),
    q_dims: (usize, usize),
    (qx, qy): (usize, usize),
    parity: (usize, usize),
    (cx, cy, r_max): (f32, f32, f32),
) -> Option<EdgeObs> {
    let (ox, oy) = parity;
    let (dx, dy) = (
        usize_to_f32(2 * qx + ox) - cx,
        usize_to_f32(2 * qy + oy) - cy,
    );
    let dist = dx.hypot(dy);
    let r_norm = dist / r_max;
    (r_norm >= MIN_RADIUS_FRAC).then_some(())?;
    let ur = (dx / dist, dy / dist);
    let gx = 0.5
        * (eval_g_sub_at(cfa_f32, full_dims, (qx + 1, qy), parity)
            - eval_g_sub_at(cfa_f32, full_dims, (qx - 1, qy), parity));
    let gy = 0.5
        * (eval_g_sub_at(cfa_f32, full_dims, (qx, qy + 1), parity)
            - eval_g_sub_at(cfa_f32, full_dims, (qx, qy - 1), parity));
    let grad_r = (gx * ur.0 + gy * ur.1).abs();
    if grad_r < MIN_RADIAL_GRAD || grad_r < MIN_RADIAL_COS * gx.hypot(gy) {
        return None;
    }
    let width = full_dims.0;
    let mut g_raw = [0.0_f32; PATCH_LEN];
    let mut k = 0;
    for wy in (qy - 2)..=(qy + 2) {
        for wx in (qx - 2)..=(qx + 2) {
            let gv = eval_g_sub_at(cfa_f32, full_dims, (wx, wy), parity);
            let cv = eval_c_sub_at(cfa_f32, width, (wx, wy), parity);
            if !(DARK_NOISE_FLOOR..CLIP_CEILING).contains(&gv)
                || !(DARK_NOISE_FLOOR..CLIP_CEILING).contains(&cv)
            {
                return None;
            }
            g_raw[k] = gv;
            k += 1;
        }
    }
    let g_norm = norm_patch(&g_raw)?;
    refine_radial_shift(&g_norm, r_norm, grad_r, |s| {
        shifted_patch(cfa_f32, width, q_dims, parity, (qx, qy), ur, s)
    })
}

/// Estimates Green-anchored radial cubic lateral CA polynomials directly from a linear `f32` CFA plane.
#[must_use]
pub fn estimate_raw_lateral_ca_polynomial(
    cfa_f32: &[f32],
    width: usize,
    height: usize,
    cfa: BayerCfa,
) -> LateralCaPolynomial {
    let (qw, qh) = (width / 2, height / 2);
    if width < MIN_CFA_DIM
        || height < MIN_CFA_DIM
        || qw <= 2 * SUBGRID_MARGIN
        || qh <= 2 * SUBGRID_MARGIN
        || cfa_f32.len() < width.saturating_mul(height)
    {
        return LateralCaPolynomial::IDENTITY;
    }
    let (cx, cy) = (
        0.5 * usize_to_f32(width) - 0.5,
        0.5 * usize_to_f32(height) - 0.5,
    );
    let r_max = cx.hypot(cy).max(1.0);
    let step_q = (qw.max(qh) / ESTIMATION_GRID_DIVISOR).max(BAYER_STEP_MIN_QUADS);
    let fit = |target: CfaColor| -> [f32; 2] {
        let parity = find_parity(cfa, target);
        let rows: Vec<usize> = (SUBGRID_MARGIN..qh - SUBGRID_MARGIN)
            .step_by(step_q)
            .collect();
        let scan = |&qy: &usize| -> Vec<EdgeObs> {
            (SUBGRID_MARGIN..qw - SUBGRID_MARGIN)
                .step_by(step_q)
                .filter_map(|qx| {
                    measure_edge(
                        cfa_f32,
                        (width, height),
                        (qw, qh),
                        (qx, qy),
                        parity,
                        (cx, cy, r_max),
                    )
                })
                .collect()
        };
        #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
        let obs: Vec<EdgeObs> = rows.par_iter().map(scan).collect::<Vec<_>>().concat();
        #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
        let obs: Vec<EdgeObs> = rows.iter().flat_map(scan).collect();
        solve_cubic_irls(&obs, r_max)
    };
    LateralCaPolynomial {
        red_c1_c2: fit(CfaColor::Red),
        blue_c1_c2: fit(CfaColor::Blue),
    }
}

#[inline]
fn sample_same_color(
    cfa_f32: &[f32],
    width: usize,
    (sw, sh): (isize, isize),
    (rx, ry): (usize, usize),
    sqx: f32,
    sqy: f32,
) -> f32 {
    let at = |qx: isize, qy: isize| {
        let cx = qx.clamp(0, (sw - 1).max(0)).cast_unsigned();
        let cy = qy.clamp(0, (sh - 1).max(0)).cast_unsigned();
        cfa_f32[(cy * 2 + ry) * width + (cx * 2 + rx)]
    };
    let (bx, by) = (sqx.floor(), sqy.floor());
    let (iqx, iqy) = (f32_floor_isize(sqx), f32_floor_isize(sqy));
    let (wx, wy) = (catmull_weights(sqx - bx), catmull_weights(sqy - by));
    let [c00, c10, c01, c11] = [
        at(iqx, iqy),
        at(iqx + 1, iqy),
        at(iqx, iqy + 1),
        at(iqx + 1, iqy + 1),
    ];
    let mut acc = 0.0_f32;
    for (ky, &wrow) in wy.iter().enumerate() {
        let sy = iqy + ky.cast_signed() - 1;
        acc += (at(iqx - 1, sy) * wx[0]
            + at(iqx, sy) * wx[1]
            + at(iqx + 1, sy) * wx[2]
            + at(iqx + 2, sy) * wx[3])
            * wrow;
    }
    clamp_ordered_f32(
        acc,
        c00.min(c10).min(c01).min(c11),
        c00.max(c10).max(c01).max(c11),
    )
}

#[derive(Copy, Clone)]
struct BayerWarpCtx {
    width: usize,
    sub_dims: (isize, isize),
    tile_origin: (usize, usize),
    geom: (f32, f32, f32),
    cfa: BayerCfa,
    poly: LateralCaPolynomial,
}

fn warp_row(cfa_f32: &[f32], ctx: BayerWarpCtx, (y, dst_row): (usize, &mut [f32])) {
    let (width, sub_dims) = (ctx.width, ctx.sub_dims);
    let (tile_x, tile_y) = ctx.tile_origin;
    let (cx, cy, inv_rm2) = ctx.geom;
    let (cfa, poly) = (ctx.cfa, ctx.poly);
    let ry = y & 1;
    let rx = usize::from(cfa.cell()[ry * 2] == CfaColor::Green);
    let [c1, c2] = match cfa.cell()[ry * 2 + rx] {
        CfaColor::Red => poly.red_c1_c2,
        CfaColor::Blue => poly.blue_c1_c2,
        CfaColor::Green => return,
    };
    if c1 == 0.0 && c2 == 0.0 {
        return;
    }
    let tile_col_q = usize_to_f32(tile_x >> 1);
    let tile_row_q = usize_to_f32(tile_y >> 1);
    let gyf = usize_to_f32(tile_y + y);
    let dy = gyf - cy;
    let (dy2_v, irm_v) = (f32x8::splat(dy * dy), f32x8::splat(inv_rm2));
    let (c1_v, c2_v) = (f32x8::splat(c1), f32x8::splat(c2));
    let (pcf, prf) = (usize_to_f32(rx), usize_to_f32(ry));
    let qw = width / 2;
    let groups = qw / SIMD_LANES;
    let lanes = f32x8::from(BAYER_SIMD_STRIDE_OFFSETS);
    for g in 0..groups {
        let qx0 = g * SIMD_LANES;
        let gxv = f32x8::splat(usize_to_f32(tile_x + 2 * qx0 + rx)) + lanes;
        let dxv = gxv - f32x8::splat(cx);
        let dsq = dxv * dxv + dy2_v;
        let r2 = dsq * irm_v;
        let deltas = (c1_v * r2 + c2_v * r2 * r2).to_array();
        let dists = dsq.sqrt().to_array();
        let (gxa, dxa) = (gxv.to_array(), dxv.to_array());
        for lane in 0..SIMD_LANES {
            let mut delta = deltas[lane];
            if dists[lane] * delta.abs() > MAX_CA_SHIFT_PX {
                let lim = MAX_CA_SHIFT_PX / dists[lane].max(DIST_EPS);
                delta = delta.clamp(-lim, lim);
            }
            dst_row[2 * (qx0 + lane) + rx] = sample_same_color(
                cfa_f32,
                width,
                sub_dims,
                (rx, ry),
                0.5 * (gxa[lane] + dxa[lane] * delta - pcf) - tile_col_q,
                0.5 * (gyf + dy * delta - prf) - tile_row_q,
            );
        }
    }
    for qx in (groups * SIMD_LANES)..qw {
        let x = 2 * qx + rx;
        let gxf = usize_to_f32(tile_x + x);
        let dx = gxf - cx;
        let dsq = dx * dx + dy * dy;
        let r2 = dsq * inv_rm2;
        let mut delta = c1 * r2 + c2 * r2 * r2;
        let dist = dsq.sqrt();
        if dist * delta.abs() > MAX_CA_SHIFT_PX {
            let lim = MAX_CA_SHIFT_PX / dist.max(DIST_EPS);
            delta = delta.clamp(-lim, lim);
        }
        dst_row[x] = sample_same_color(
            cfa_f32,
            width,
            sub_dims,
            (rx, ry),
            0.5 * (gxf + dx * delta - pcf) - tile_col_q,
            0.5 * (gyf + dy * delta - prf) - tile_row_q,
        );
    }
}

/// Applies pre-demosaic lateral CA correction (`poly`) on a cropped Bayer ROI anchored at
/// `(roi_x, roi_y)` within full sensor frame `(full_w, full_h)` via `wide::f32x8` SIMD + Rayon,
/// matching `auto_ca.tmpl.wgsl` tile uniforms 1:1.
#[must_use]
pub fn apply_auto_ca_cfa_roi_f32_simd(
    cfa_f32: &[f32],
    (roi_w, roi_h): (usize, usize),
    (roi_x, roi_y): (usize, usize),
    (full_w, full_h): (usize, usize),
    cfa: BayerCfa,
    poly: LateralCaPolynomial,
) -> Vec<f32> {
    let total = roi_w.saturating_mul(roi_h);
    if roi_w < MIN_WARP_DIM || roi_h < MIN_WARP_DIM || cfa_f32.len() < total {
        return cfa_f32.to_vec();
    }
    if poly == LateralCaPolynomial::IDENTITY {
        return cfa_f32[..total].to_vec();
    }
    let fw = if full_w > 0 { full_w } else { roi_w };
    let fh = if full_h > 0 { full_h } else { roi_h };
    let mut out = cfa_f32[..total].to_vec();
    let (cx, cy) = (0.5 * usize_to_f32(fw) - 0.5, 0.5 * usize_to_f32(fh) - 0.5);
    let ctx = BayerWarpCtx {
        width: roi_w,
        sub_dims: ((roi_w / 2).cast_signed(), (roi_h / 2).cast_signed()),
        tile_origin: (roi_x, roi_y),
        geom: (cx, cy, 1.0 / (cx * cx + cy * cy).max(1.0)),
        cfa,
        poly,
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    out.par_chunks_exact_mut(roi_w)
        .enumerate()
        .for_each(|r| warp_row(cfa_f32, ctx, r));
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    out.chunks_exact_mut(roi_w)
        .enumerate()
        .for_each(|r| warp_row(cfa_f32, ctx, r));
    out
}

/// Applies pre-demosaic lateral CA correction (`poly`) on a linear `f32` Bayer CFA plane via
/// `wide::f32x8` SIMD + Rayon, leaving all Green photosites 0-ULP untouched.
#[must_use]
pub fn apply_auto_ca_cfa_f32_simd(
    cfa_f32: &[f32],
    width: usize,
    height: usize,
    cfa: BayerCfa,
    poly: LateralCaPolynomial,
) -> Vec<f32> {
    apply_auto_ca_cfa_roi_f32_simd(cfa_f32, (width, height), (0, 0), (width, height), cfa, poly)
}

/// Reuses a pre-estimated full-frame [`LateralCaPolynomial`] for a cropped Bayer `1:1` loupe ROI
/// (or estimates one in full-frame radial coordinates when `full_frame_poly` is `None`), returning
/// the active polynomial paired with tile-aware [`AutoCaUniforms`] anchored to `(full_w, full_h)`.
#[must_use]
pub fn estimate_or_reuse_auto_ca_for_roi(
    cfa_f32: &[f32],
    (roi_w, roi_h): (u32, u32),
    (roi_x, roi_y): (u32, u32),
    (full_w, full_h): (u32, u32),
    cfa: BayerCfa,
    chromatic_aberration_amount: f32,
    full_frame_poly: Option<LateralCaPolynomial>,
) -> Option<(LateralCaPolynomial, AutoCaUniforms)> {
    let strength = normalize_auto_ca_strength(chromatic_aberration_amount);
    if strength <= 0.0 {
        return None;
    }
    let (rw, rh) = (usize::try_from(roi_w).ok()?, usize::try_from(roi_h).ok()?);
    let (fw, fh) = (usize::try_from(full_w).ok()?, usize::try_from(full_h).ok()?);
    if rw < MIN_CFA_DIM || rh < MIN_CFA_DIM || fw < MIN_CFA_DIM || fh < MIN_CFA_DIM {
        return None;
    }
    if let Some(poly) = full_frame_poly {
        if poly.is_negligible(fw, fh) {
            return None;
        }
        return Some((
            poly,
            poly.to_tiled_gpu_uniforms((roi_w, roi_h), (roi_x, roi_y), (full_w, full_h), cfa),
        ));
    }
    let (qw, qh) = (rw / 2, rh / 2);
    if qw <= 2 * SUBGRID_MARGIN || qh <= 2 * SUBGRID_MARGIN || cfa_f32.len() < rw.saturating_mul(rh)
    {
        return None;
    }
    let (col_off_full, row_off_full) = (usize::try_from(roi_x).ok()?, usize::try_from(roi_y).ok()?);
    let (center_col_local, center_row_local) = (
        0.5 * usize_to_f32(fw) - 0.5 - usize_to_f32(col_off_full),
        0.5 * usize_to_f32(fh) - 0.5 - usize_to_f32(row_off_full),
    );
    let r_max_full = (0.5 * usize_to_f32(fw) - 0.5)
        .hypot(0.5 * usize_to_f32(fh) - 0.5)
        .max(1.0);
    let step_q = (qw.max(qh) / ESTIMATION_GRID_DIVISOR).max(BAYER_STEP_MIN_QUADS);
    let fit = |target: CfaColor| -> [f32; 2] {
        let parity = find_parity(cfa, target);
        let obs: Vec<EdgeObs> = (SUBGRID_MARGIN..qh - SUBGRID_MARGIN)
            .step_by(step_q)
            .flat_map(|qy| {
                (SUBGRID_MARGIN..qw - SUBGRID_MARGIN)
                    .step_by(step_q)
                    .filter_map(move |qx| {
                        measure_edge(
                            cfa_f32,
                            (rw, rh),
                            (qw, qh),
                            (qx, qy),
                            parity,
                            (center_col_local, center_row_local, r_max_full),
                        )
                    })
            })
            .collect();
        solve_cubic_irls(&obs, r_max_full)
    };
    let poly = LateralCaPolynomial {
        red_c1_c2: fit(CfaColor::Red),
        blue_c1_c2: fit(CfaColor::Blue),
    }
    .scaled(strength);
    (!poly.is_negligible(fw, fh)).then(|| {
        (
            poly,
            poly.to_tiled_gpu_uniforms((roi_w, roi_h), (roi_x, roi_y), (full_w, full_h), cfa),
        )
    })
}
