//! Precomputed 1025-entry `Lanczos3` LUT resampler and SIMD/Rayon evaluators for DNG 1.7.1.0
//! `FixVignetteRadial` (`ID = 3`), `WarpRectilinear` (`ID = 1`), and `WarpFisheye` (`ID = 2`).

use std::sync::LazyLock;

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use super::{
    DngFixVignetteRadialOpcode, DngWarpFisheyeOpcode, DngWarpRectilinearOpcode, FISHEYE_COEFFS,
    FIX_VIGNETTE_COEFFS, RGB_WARP_PLANES, WARP_PLANE_COEFFS,
};
use crate::{
    opcodes::f64_to_f32,
    types::{floor_non_negative_f32_to_u32, usize_to_f32},
};

const MIN_VIGNETTE_GAIN: f32 = 0.05;
const MAX_VIGNETTE_GAIN: f32 = 16.0;
const SIMD_LANES: usize = 8;
const LANCZOS_TAPS: usize = 6;
const LANCZOS_A: f32 = 3.0;
const LANCZOS3_LUT_INTERVALS_U16: u16 = 1024;
/// Number of intervals in the precomputed `[0.0, 3.0]` Lanczos-3 kernel lookup table.
pub const LANCZOS3_LUT_INTERVALS: usize = LANCZOS3_LUT_INTERVALS_U16 as usize;
/// Number of entries (`1025`) in the precomputed `[0.0, 3.0]` Lanczos-3 kernel lookup table.
pub const LANCZOS3_LUT_LEN: usize = LANCZOS3_LUT_INTERVALS + 1;
const LANCZOS3_LUT_SCALE: f32 = (LANCZOS3_LUT_INTERVALS_U16 as f32) / LANCZOS_A;

static LANCZOS3_KERNEL_LUT: LazyLock<[f32; LANCZOS3_LUT_LEN]> = LazyLock::new(|| {
    let mut lut = [0.0_f32; LANCZOS3_LUT_LEN];
    lut[0] = 1.0;
    let step = f64::from(LANCZOS_A) / f64::from(LANCZOS3_LUT_INTERVALS_U16);
    for (idx, slot) in lut
        .iter_mut()
        .enumerate()
        .take(LANCZOS3_LUT_INTERVALS)
        .skip(1)
    {
        let x = (u32::try_from(idx).map_or(0.0, f64::from)) * step;
        let px = std::f64::consts::PI * x;
        let px_a = px / f64::from(LANCZOS_A);
        *slot = f64_to_f32((px.sin() * px_a.sin()) / (px * px_a));
    }
    lut[LANCZOS3_LUT_INTERVALS] = 0.0;
    lut
});

#[inline]
fn sample_lanczos3_lut(abs_x: f32, lut: &[f32; LANCZOS3_LUT_LEN]) -> f32 {
    if abs_x >= LANCZOS_A {
        return 0.0;
    }
    let pos = abs_x * LANCZOS3_LUT_SCALE;
    let idx = (floor_non_negative_f32_to_u32(pos) as usize).min(LANCZOS3_LUT_INTERVALS - 1);
    let frac = pos - usize_to_f32(idx);
    let a = lut[idx];
    a + frac * (lut[idx + 1] - a)
}

#[inline]
fn lanczos3_weights(frac: f32, lut: &[f32; LANCZOS3_LUT_LEN]) -> [f32; LANCZOS_TAPS] {
    let f = frac.clamp(0.0, 1.0);
    let w = [
        sample_lanczos3_lut(f + 2.0, lut),
        sample_lanczos3_lut(f + 1.0, lut),
        sample_lanczos3_lut(f, lut),
        sample_lanczos3_lut(1.0 - f, lut),
        sample_lanczos3_lut(2.0 - f, lut),
        sample_lanczos3_lut(3.0 - f, lut),
    ];
    let sum = w[0] + w[1] + w[2] + w[3] + w[4] + w[5];
    let inv = if sum.abs() > 1.0e-6 { 1.0 / sum } else { 0.0 };
    w.map(|v| v * inv)
}

/// Resamples a 3-channel linear `f32` RGB image at continuous pixel coordinate `(fx, fy)` using a
/// normalized separable `6×6` `Lanczos3` filter evaluated from a 1025-entry linearly interpolated LUT.
#[must_use]
pub fn sample_lanczos3_rgb_f32(
    src: &[[f32; 3]],
    (width, height): (usize, usize),
    fx: f32,
    fy: f32,
) -> [f32; 3] {
    if width == 0 || height == 0 || src.len() < width.saturating_mul(height) {
        return [0.0; 3];
    }
    let lut = &*LANCZOS3_KERNEL_LUT;
    let max_x = usize_to_f32(width - 1);
    let max_y = usize_to_f32(height - 1);
    let cx = fx.clamp(0.0, max_x);
    let cy = fy.clamp(0.0, max_y);
    let floor_col = cx.floor();
    let floor_row = cy.floor();
    let ix = (floor_non_negative_f32_to_u32(floor_col) as usize)
        .min(width - 1)
        .cast_signed();
    let iy = (floor_non_negative_f32_to_u32(floor_row) as usize)
        .min(height - 1)
        .cast_signed();
    let wx = lanczos3_weights(cx - floor_col, lut);
    let wy = lanczos3_weights(cy - floor_row, lut);
    let (hi_x, hi_y) = ((width - 1).cast_signed(), (height - 1).cast_signed());
    let cols: [usize; LANCZOS_TAPS] =
        std::array::from_fn(|k| (ix + k.cast_signed() - 2).clamp(0, hi_x).cast_unsigned());
    let mut acc = [0.0_f32; 3];
    for (ky, &w_row) in wy.iter().enumerate() {
        let row = (iy + ky.cast_signed() - 2).clamp(0, hi_y).cast_unsigned();
        let row_slice = &src[row * width..(row + 1) * width];
        let mut r_acc = [0.0_f32; 3];
        for (kx, &w_col) in wx.iter().enumerate() {
            let px = row_slice[cols[kx]];
            r_acc[0] += px[0] * w_col;
            r_acc[1] += px[1] * w_col;
            r_acc[2] += px[2] * w_col;
        }
        acc[0] += r_acc[0] * w_row;
        acc[1] += r_acc[1] * w_row;
        acc[2] += r_acc[2] * w_row;
    }
    acc
}

pub(super) fn center_and_max_radius(
    (cx, cy): (f64, f64),
    width: usize,
    height: usize,
) -> (f32, f32, f32) {
    let wf = f64::from(u32::try_from(width).unwrap_or(u32::MAX));
    let hf = f64::from(u32::try_from(height).unwrap_or(u32::MAX));
    let (x0, y0) = (cx * wf, cy * hf);
    let m = x0
        .abs()
        .max((wf - x0).abs())
        .hypot(y0.abs().max((hf - y0).abs()))
        .max(1.0);
    (f64_to_f32(x0), f64_to_f32(y0), f64_to_f32(m))
}

#[inline]
pub(super) const fn usize_f32(v: usize) -> f32 {
    usize_to_f32(v)
}

#[inline]
fn eval_vignette_f32x8(r2: f32x8, coeffs: &[f64; FIX_VIGNETTE_COEFFS]) -> f32x8 {
    let [k0, k1, k2, k3, k4] = coeffs.map(|v| f32x8::splat(f64_to_f32(v)));
    let poly = f32x8::ONE + r2 * (k0 + r2 * (k1 + r2 * (k2 + r2 * (k3 + r2 * k4))));
    poly.max(f32x8::splat(MIN_VIGNETTE_GAIN))
        .min(f32x8::splat(MAX_VIGNETTE_GAIN))
}

pub(super) fn for_each_row_mut<T: Send, F: Fn((usize, &mut [T])) + Send + Sync>(
    plane: &mut [T],
    width: usize,
    row_fn: F,
) {
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    plane
        .par_chunks_exact_mut(width)
        .enumerate()
        .for_each(row_fn);
    #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
    plane.chunks_exact_mut(width).enumerate().for_each(row_fn);
}

fn apply_vignette_generic<T: Send, F: Fn(&mut T, f32) + Sync>(
    opcodes: &[DngFixVignetteRadialOpcode],
    width: usize,
    height: usize,
    plane: &mut [T],
    scale_elem: F,
) {
    let total = width.saturating_mul(height);
    if opcodes.is_empty() || width == 0 || height == 0 || plane.len() < total {
        return;
    }
    let lanes = f32x8::from([0.5, 1.5, 2.5, 3.5, 4.5, 5.5, 6.5, 7.5]);
    for op in opcodes {
        if op.is_identity() {
            continue;
        }
        let (xc, yc, m) = center_and_max_radius(op.optical_center, width, height);
        let inv_m2 = 1.0 / (m * m);
        for_each_row_mut(&mut plane[..total], width, |(row, slice)| {
            let dy = usize_f32(row) + 0.5 - yc;
            let (dy2_v, inv_v, xc_v) = (
                f32x8::splat(dy * dy),
                f32x8::splat(inv_m2),
                f32x8::splat(xc),
            );
            let (chunks, rem) = slice.as_chunks_mut::<SIMD_LANES>();
            for (ci, blk) in chunks.iter_mut().enumerate() {
                let dx = f32x8::splat(usize_f32(ci * SIMD_LANES)) + lanes - xc_v;
                let gains = eval_vignette_f32x8((dx * dx + dy2_v) * inv_v, &op.coeffs).to_array();
                for lane in 0..SIMD_LANES {
                    scale_elem(&mut blk[lane], gains[lane]);
                }
            }
            if !rem.is_empty() {
                let dx = f32x8::splat(usize_f32(chunks.len() * SIMD_LANES)) + lanes - xc_v;
                let gains = eval_vignette_f32x8((dx * dx + dy2_v) * inv_v, &op.coeffs).to_array();
                for (lane, item) in rem.iter_mut().enumerate() {
                    scale_elem(item, gains[lane]);
                }
            }
        });
    }
}

/// Applies `FixVignetteRadial` (`ID = 3`) onto a linear `f32` CFA buffer using `wide::f32x8` SIMD.
pub fn apply_fix_vignette_radial_cfa_f32_simd(
    opcodes: &[DngFixVignetteRadialOpcode],
    width: usize,
    height: usize,
    cfa_f32: &mut [f32],
) {
    apply_vignette_generic(opcodes, width, height, cfa_f32, |v, g| *v *= g);
}

/// Applies `FixVignetteRadial` (`ID = 3`) onto a 3-channel linear RGB buffer using `wide::f32x8` SIMD.
pub fn apply_fix_vignette_radial_rgb_f32_simd(
    opcodes: &[DngFixVignetteRadialOpcode],
    width: usize,
    height: usize,
    rgb_plane: &mut [[f32; 3]],
) {
    apply_vignette_generic(opcodes, width, height, rgb_plane, |px, g| {
        *px = [px[0] * g, px[1] * g, px[2] * g];
    });
}

const INSCRIBED_EDGE_SAMPLES: usize = 32;
const INSCRIBED_BISECTION_STEPS: usize = 18;
const INSCRIBED_SCALE_MIN: f64 = 0.5;
const INSCRIBED_SCALE_SAFETY: f64 = 0.999_5;

#[inline]
fn eval_warp_scalar_f64(
    x: f64,
    y: f64,
    (xc, yc, m): (f64, f64, f64),
    scale: f64,
    coeffs: &[f64; WARP_PLANE_COEFFS],
) -> (f64, f64) {
    let dx = (x - xc) * (scale / m);
    let dy = (y - yc) * (scale / m);
    let dx2 = dx * dx;
    let dy2 = dy * dy;
    let r2 = dx2 + dy2;
    let [kr0, kr1, kr2, kr3, kt0, kt1] = *coeffs;
    let f_rad = kr0 + r2 * (kr1 + r2 * (kr2 + r2 * kr3));
    let two_xy = 2.0 * dx * dy;
    let hw = f_rad * dx + kt0 * two_xy + kt1 * (r2 + 2.0 * dx2);
    let vw = f_rad * dy + kt1 * two_xy + kt0 * (r2 + 2.0 * dy2);
    (xc + m * hw, yc + m * vw)
}

/// Computes the largest uniform center-anchored zoom-in scale `s in [0.5, 1.0]` such that every
/// perimeter sample of the destination `width × height` image maps strictly inside the source
/// rectangle `[0.5, width - 0.5] × [0.5, height - 0.5]` across every plane polynomial of `op`.
///
/// Leaves already-inscribed warps (such as pure barrel `kr1 < 0` or identity) at exact `1.0` so
/// rectilinear center framing and barrel un-warp parity remain 0-ULP unchanged, while preventing
/// pincushion / wavy mobile distortion polynomials (`f(r) > 1.0`) from pulling out-of-bounds
/// coordinates and smearing border clamp lines along the frame perimeter.
fn compute_warp_rectilinear_inscribed_scale(
    op: &DngWarpRectilinearOpcode,
    width: usize,
    height: usize,
) -> f32 {
    if width < 4 || height < 4 || op.plane_coeffs.is_empty() {
        return 1.0;
    }
    let wf = f64::from(u32::try_from(width).unwrap_or(u32::MAX));
    let hf = f64::from(u32::try_from(height).unwrap_or(u32::MAX));
    let (xc, yc) = (op.optical_center.0 * wf, op.optical_center.1 * hf);
    let m = xc
        .abs()
        .max((wf - xc).abs())
        .hypot(yc.abs().max((hf - yc).abs()))
        .max(1.0);
    let lo_x = 0.5_f64;
    let hi_x = wf - 0.5;
    let lo_y = 0.5_f64;
    let hi_y = hf - 0.5;
    let denom = f64::from(u32::try_from(INSCRIBED_EDGE_SAMPLES).unwrap_or(1));
    let all_inside = |scale: f64| -> bool {
        for coeffs in &op.plane_coeffs {
            for i in 0..=INSCRIBED_EDGE_SAMPLES {
                let t = f64::from(u32::try_from(i).unwrap_or(0)) / denom;
                let tx = lo_x + t * (hi_x - lo_x);
                let ty = lo_y + t * (hi_y - lo_y);
                for (px, py) in [(tx, lo_y), (tx, hi_y), (lo_x, ty), (hi_x, ty)] {
                    let (sx, sy) = eval_warp_scalar_f64(px, py, (xc, yc, m), scale, coeffs);
                    if !sx.is_finite()
                        || !sy.is_finite()
                        || sx < lo_x
                        || sx > hi_x
                        || sy < lo_y
                        || sy > hi_y
                    {
                        return false;
                    }
                }
            }
        }
        true
    };
    if all_inside(1.0) {
        return 1.0;
    }
    let (mut lo, mut hi) = (INSCRIBED_SCALE_MIN, 1.0_f64);
    if !all_inside(lo) {
        return f64_to_f32(lo);
    }
    for _ in 0..INSCRIBED_BISECTION_STEPS {
        let mid = f64::midpoint(lo, hi);
        if all_inside(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    f64_to_f32((lo * INSCRIBED_SCALE_SAFETY).clamp(INSCRIBED_SCALE_MIN, 1.0))
}

fn eval_warp_f32x8(
    x_v: f32x8,
    y_s: f32,
    (xc, yc, m): (f32, f32, f32),
    scale: f32,
    coeffs: &[f64; WARP_PLANE_COEFFS],
) -> ([f32; SIMD_LANES], [f32; SIMD_LANES]) {
    let inv_m = scale / m;
    let dx = (x_v - f32x8::splat(xc)) * f32x8::splat(inv_m);
    let dy = f32x8::splat((y_s - yc) * inv_m);
    let (dx2, dy2) = (dx * dx, dy * dy);
    let r2 = dx2 + dy2;
    let [kr0, kr1, kr2, kr3, kt0, kt1] = coeffs.map(|v| f32x8::splat(f64_to_f32(v)));
    let f_rad = kr0 + r2 * (kr1 + r2 * (kr2 + r2 * kr3));
    let two_xy = (dx + dx) * dy;
    let hw = f_rad * dx + kt0 * two_xy + kt1 * (r2 + dx2 + dx2);
    let vw = f_rad * dy + kt1 * two_xy + kt0 * (r2 + dy2 + dy2);
    let (mv, half) = (f32x8::splat(m), f32x8::splat(0.5));
    (
        (f32x8::splat(xc) + mv * hw - half).to_array(),
        (f32x8::splat(yc) + mv * vw - half).to_array(),
    )
}

/// Applies `WarpRectilinear` (`ID = 1`) onto a 3-channel linear RGB image via `wide::f32x8` + `Lanczos3`.
pub fn apply_warp_rectilinear_rgb_f32_simd(
    opcodes: &[DngWarpRectilinearOpcode],
    width: usize,
    height: usize,
    rgb_plane: &mut [[f32; 3]],
) {
    let total = width.saturating_mul(height);
    if opcodes.is_empty() || width == 0 || height == 0 || rgb_plane.len() < total {
        return;
    }
    let lanes = f32x8::from([0.5, 1.5, 2.5, 3.5, 4.5, 5.5, 6.5, 7.5]);
    for op in opcodes {
        if op.is_identity() {
            continue;
        }
        let src = rgb_plane[..total].to_vec();
        let geom = center_and_max_radius(op.optical_center, width, height);
        let inscribed_scale = compute_warp_rectilinear_inscribed_scale(op, width, height);
        let eval_span = |xv: f32x8, ys: f32, dst: &mut [[f32; 3]]| {
            if op.plane_coeffs.len() == 1 {
                let (fx, fy) = eval_warp_f32x8(xv, ys, geom, inscribed_scale, &op.plane_coeffs[0]);
                for (lane, out) in dst.iter_mut().enumerate() {
                    *out = sample_lanczos3_rgb_f32(&src, (width, height), fx[lane], fy[lane]);
                }
            } else {
                for ch in 0..3 {
                    let (fx, fy) =
                        eval_warp_f32x8(xv, ys, geom, inscribed_scale, &op.plane_coeffs[ch]);
                    for (lane, out) in dst.iter_mut().enumerate() {
                        out[ch] =
                            sample_lanczos3_rgb_f32(&src, (width, height), fx[lane], fy[lane])[ch];
                    }
                }
            }
        };
        for_each_row_mut(&mut rgb_plane[..total], width, |(row, dst_row)| {
            let ys = usize_f32(row) + 0.5;
            let (chunks, rem) = dst_row.as_chunks_mut::<SIMD_LANES>();
            for (ci, blk) in chunks.iter_mut().enumerate() {
                eval_span(f32x8::splat(usize_f32(ci * SIMD_LANES)) + lanes, ys, blk);
            }
            if !rem.is_empty() {
                eval_span(
                    f32x8::splat(usize_f32(chunks.len() * SIMD_LANES)) + lanes,
                    ys,
                    rem,
                );
            }
        });
    }
}

/// Evaluates the exact DNG 1.7.1.0 §7.4.2 `WarpFisheye` (`ID = 2`) inverse map:
/// `theta = atan(r)`, `f(theta) = kr0*theta + kr1*theta^3 + kr2*theta^5 + kr3*theta^7`,
/// returning continuous source coordinates `(x_src, y_src)` in `[0, width] × [0, height]` pixel-edge space.
#[must_use]
pub fn eval_warp_fisheye_source_coord(
    (px, py): (f64, f64),
    (width, height): (usize, usize),
    optical_center: (f64, f64),
    coeffs: &[f64; FISHEYE_COEFFS],
) -> (f64, f64) {
    let wf = f64::from(u32::try_from(width).unwrap_or(u32::MAX));
    let hf = f64::from(u32::try_from(height).unwrap_or(u32::MAX));
    let (cx, cy) = (optical_center.0 * wf, optical_center.1 * hf);
    let max_r = cx
        .abs()
        .max((wf - cx).abs())
        .hypot(cy.abs().max((hf - cy).abs()))
        .max(1.0);
    eval_fisheye_xy_f64((px, py), (cx, cy, 1.0 / max_r, max_r), coeffs)
}

#[inline]
fn eval_fisheye_xy_f64(
    (px, py): (f64, f64),
    (cx, cy, inv_r, max_r): (f64, f64, f64, f64),
    c: &[f64; FISHEYE_COEFFS],
) -> (f64, f64) {
    let (dx, dy) = ((px - cx) * inv_r, (py - cy) * inv_r);
    let r = dx.hypot(dy);
    if r <= 1.0e-12 {
        return (cx, cy);
    }
    let th = r.atan();
    let th2 = th * th;
    let f = th
        * c[3]
            .mul_add(th2, c[2])
            .mul_add(th2, c[1])
            .mul_add(th2, c[0]);
    let s = (f / r) * max_r;
    (cx + dx * s, cy + dy * s)
}

#[inline]
fn eval_fisheye_sample_xy(
    (px, py): (f64, f64),
    geom: (f64, f64, f64, f64),
    (max_x, max_y): (f64, f64),
    c: &[f64; FISHEYE_COEFFS],
) -> (f32, f32) {
    let (xw, yw) = eval_fisheye_xy_f64((px, py), geom, c);
    (
        f64_to_f32((xw - 0.5).clamp(0.0, max_x)),
        f64_to_f32((yw - 0.5).clamp(0.0, max_y)),
    )
}

/// Applies `WarpFisheye` (`ID = 2`, 1 or 3 planes) onto a 3-channel linear RGB image via `6×6` `Lanczos3`.
pub fn apply_warp_fisheye_rgb_f32(
    rgb: &mut [[f32; 3]],
    width: usize,
    height: usize,
    opcodes: &[DngWarpFisheyeOpcode],
) {
    let total = width.saturating_mul(height);
    if width < 2 || height < 2 || rgb.len() < total || opcodes.is_empty() {
        return;
    }
    let wf = f64::from(u32::try_from(width).unwrap_or(u32::MAX));
    let hf = f64::from(u32::try_from(height).unwrap_or(u32::MAX));
    let bounds = (wf - 1.0, hf - 1.0);
    for op in opcodes {
        if op.plane_coeffs.is_empty() {
            continue;
        }
        let (cx, cy) = (op.optical_center.0 * wf, op.optical_center.1 * hf);
        let max_r = cx
            .abs()
            .max((wf - cx).abs())
            .hypot(cy.abs().max((hf - cy).abs()))
            .max(1.0);
        let geom = (cx, cy, 1.0 / max_r, max_r);
        let src = rgb[..total].to_vec();
        for_each_row_mut(&mut rgb[..total], width, |(row, dst_row)| {
            let y = f64::from(u32::try_from(row).unwrap_or(0)) + 0.5;
            for (col, slot) in dst_row.iter_mut().enumerate() {
                let x = f64::from(u32::try_from(col).unwrap_or(0)) + 0.5;
                if op.plane_coeffs.len() == 1 {
                    let (sx, sy) =
                        eval_fisheye_sample_xy((x, y), geom, bounds, &op.plane_coeffs[0]);
                    *slot = sample_lanczos3_rgb_f32(&src, (width, height), sx, sy);
                } else if op.plane_coeffs.len() >= RGB_WARP_PLANES {
                    *slot = std::array::from_fn(|ch| {
                        let (sx, sy) =
                            eval_fisheye_sample_xy((x, y), geom, bounds, &op.plane_coeffs[ch]);
                        sample_lanczos3_rgb_f32(&src, (width, height), sx, sy)[ch]
                    });
                }
            }
        });
    }
}
