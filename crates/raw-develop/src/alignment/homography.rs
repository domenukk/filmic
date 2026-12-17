//! Hartley-normalized 8-DOF planar homography & 6-DOF affine DLT solvers, Jacobian fold-over
//! validation, sparse Shi-Tomasi pyramid tracking + Lucas-Kanade subpixel polish, deterministic
//! RANSAC, and L0 Huber Gauss-Newton homography refinement.

use wide::f32x8;

use super::{CfaLumaPyramid, CfaPyramidLevel};
use crate::constants::{
    BAYER_BURST_SUPERBLOCK_DIM, HOMOGRAPHY_COARSE_SEARCH_RADIUS, HOMOGRAPHY_CORNER_TRACE_WEIGHT,
    HOMOGRAPHY_GRID_MAX_COLS, HOMOGRAPHY_GRID_MAX_ROWS, HOMOGRAPHY_IDENTITY_EPSILON_CFA_PX,
    HOMOGRAPHY_INLIER_THRESHOLD_CFA_PX, HOMOGRAPHY_LK_ITERATIONS, HOMOGRAPHY_MAX_CORNER_JACOBIAN,
    HOMOGRAPHY_MAX_PERSPECTIVE_DRIFT, HOMOGRAPHY_MIN_CORNER_JACOBIAN, HOMOGRAPHY_MIN_CORNER_SCORE,
    HOMOGRAPHY_MIN_INLIERS_2DOF, HOMOGRAPHY_MIN_INLIERS_6DOF, HOMOGRAPHY_MIN_INLIERS_8DOF,
    HOMOGRAPHY_RANSAC_ITERATIONS, HOMOGRAPHY_RANSAC_SEED, HOMOGRAPHY_REFINE_SEARCH_RADIUS,
    f32_round_isize, f64_to_f32, isize_to_f32, usize_to_f32, usize_to_f64,
};

const PIVOT_EPS: f64 = 1.0e-11;
const GN_HUBER: f64 = 0.03;

/// Geometric motion model degree selected by RANSAC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AlignmentModelKind {
    /// Exact identity (`H = I`).
    Identity,
    /// Pure 2-DOF translation `(dx, dy)`.
    Translation2Dof,
    /// 6-DOF affine transformation.
    Affine6Dof,
    /// Full 8-DOF projective planar homography.
    Homography8Dof,
}

/// Matched 2D correspondence `(x_ref, y_ref) -> (x_tgt, y_tgt)` in full-res CFA pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CfaPointMatch {
    /// Reference horizontal CFA coordinate.
    pub x_ref: f64,
    /// Reference vertical CFA coordinate.
    pub y_ref: f64,
    /// Target horizontal CFA coordinate.
    pub x_tgt: f64,
    /// Target vertical CFA coordinate.
    pub y_tgt: f64,
}

/// Row-major `3×3` planar homography (`h[8] == 1.0`) mapping reference CFA to target CFA.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanarHomography {
    /// Row-major `3×3` homography matrix.
    pub h: [f64; 9],
    /// Selected geometric model degree.
    pub kind: AlignmentModelKind,
    /// Supporting RANSAC inlier count.
    pub inlier_count: usize,
}

impl PlanarHomography {
    /// Exact `3×3` identity homography.
    pub const IDENTITY: Self = Self {
        h: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        kind: AlignmentModelKind::Identity,
        inlier_count: 0,
    };

    /// Pure 2-DOF translation `(dx, dy)` in full-res CFA pixels.
    #[must_use]
    pub const fn from_translation(dx: f64, dy: f64, inlier_count: usize) -> Self {
        Self {
            h: [1.0, 0.0, dx, 0.0, 1.0, dy, 0.0, 0.0, 1.0],
            kind: AlignmentModelKind::Translation2Dof,
            inlier_count,
        }
    }

    /// Projects a full-resolution CFA coordinate `(x, y)` into target CFA space.
    #[inline]
    #[must_use]
    pub fn project_cfa(&self, x: f32, y: f32) -> (f32, f32) {
        if self.kind == AlignmentModelKind::Identity {
            return (x, y);
        }
        let (xf, yf) = (f64::from(x), f64::from(y));
        let d = self.h[6] * xf + self.h[7] * yf + self.h[8];
        if d.abs() < 1.0e-9 {
            return (x, y);
        }
        let inv = 1.0 / d;
        (
            f64_to_f32((self.h[0] * xf + self.h[1] * yf + self.h[2]) * inv),
            f64_to_f32((self.h[3] * xf + self.h[4] * yf + self.h[5]) * inv),
        )
    }

    fn reproj_err(&self, m: &CfaPointMatch) -> f64 {
        let d = self.h[6] * m.x_ref + self.h[7] * m.y_ref + self.h[8];
        if d.abs() < 1.0e-9 {
            return f64::INFINITY;
        }
        let px = (self.h[0] * m.x_ref + self.h[1] * m.y_ref + self.h[2]) / d;
        let py = (self.h[3] * m.x_ref + self.h[4] * m.y_ref + self.h[5]) / d;
        (px - m.x_tgt).hypot(py - m.y_tgt)
    }
}

/// Parabolic subpixel peak offset in `[-0.5, +0.5]` from symmetric cost triplet `(c_neg, c0, c_pos)`.
#[inline]
#[must_use]
pub fn parabolic_subpixel_offset(c_neg: f32, c_zero: f32, c_pos: f32) -> f32 {
    let d = 2.0 * (c_neg - 2.0 * c_zero + c_pos);
    if d <= 1.0e-6 || !d.is_finite() {
        0.0
    } else {
        ((c_neg - c_pos) / d).clamp(-0.5, 0.5)
    }
}

#[derive(Clone, Copy)]
struct Hartley {
    s: f64,
    tx: f64,
    ty: f64,
}

impl Hartley {
    fn fit<F: Fn(&CfaPointMatch) -> (f64, f64)>(
        ms: &[CfaPointMatch],
        idx: &[usize],
        f: F,
    ) -> Option<Self> {
        (!idx.is_empty()).then_some(())?;
        let inv = 1.0 / usize_to_f64(idx.len());
        let (sx, sy) = idx.iter().fold((0.0, 0.0), |(ax, ay), &i| {
            let (x, y) = f(&ms[i]);
            (ax + x, ay + y)
        });
        let (cx, cy) = (sx * inv, sy * inv);
        let md = idx.iter().fold(0.0, |a, &i| {
            let (x, y) = f(&ms[i]);
            a + (x - cx).hypot(y - cy)
        }) * inv;
        (md.is_finite() && md >= 1.0e-6).then(|| {
            let s = std::f64::consts::SQRT_2 / md;
            Self {
                s,
                tx: -s * cx,
                ty: -s * cy,
            }
        })
    }
    fn map(self, x: f64, y: f64) -> (f64, f64) {
        (self.s * x + self.tx, self.s * y + self.ty)
    }
    fn mat(self) -> [f64; 9] {
        [self.s, 0.0, self.tx, 0.0, self.s, self.ty, 0.0, 0.0, 1.0]
    }
    fn inv_mat(self) -> [f64; 9] {
        let is = 1.0 / self.s;
        [
            is,
            0.0,
            -self.tx * is,
            0.0,
            is,
            -self.ty * is,
            0.0,
            0.0,
            1.0,
        ]
    }
}

fn mul3(a: &[f64; 9], b: &[f64; 9]) -> [f64; 9] {
    std::array::from_fn(|i| {
        let (r, c) = (i / 3, i % 3);
        a[r * 3] * b[c] + a[r * 3 + 1] * b[3 + c] + a[r * 3 + 2] * b[6 + c]
    })
}

fn solve_lin<const N: usize>(a: &mut [[f64; N]; N], b: &mut [f64; N]) -> Option<[f64; N]> {
    for col in 0..N {
        let mut piv = col;
        let mut pk = a[col][col].abs();
        for (r, row) in a.iter().enumerate().skip(col + 1) {
            if row[col].abs() > pk {
                (pk, piv) = (row[col].abs(), r);
            }
        }
        if !pk.is_finite() || pk < PIVOT_EPS {
            return None;
        }
        a.swap(col, piv);
        b.swap(col, piv);
        let (inv, pr, pb) = (1.0 / a[col][col], a[col], b[col]);
        for (row, rhs) in a.iter_mut().zip(b.iter_mut()).skip(col + 1) {
            let f = row[col] * inv;
            row[col] = 0.0;
            for c in (col + 1)..N {
                row[c] -= f * pr[c];
            }
            *rhs -= f * pb;
        }
    }
    let mut x = [0.0_f64; N];
    for r in (0..N).rev() {
        let sum = (r + 1..N).fold(b[r], |s, c| s - a[r][c] * x[c]);
        let v = sum / a[r][r];
        v.is_finite().then_some(())?;
        x[r] = v;
    }
    Some(x)
}

/// Solves a Hartley-normalized 8-DOF planar homography over `indices`.
#[must_use]
pub fn solve_homography_8dof(matches: &[CfaPointMatch], indices: &[usize]) -> Option<[f64; 9]> {
    (indices.len() >= 4).then_some(())?;
    let nr = Hartley::fit(matches, indices, |p| (p.x_ref, p.y_ref))?;
    let nt = Hartley::fit(matches, indices, |p| (p.x_tgt, p.y_tgt))?;
    let (mut ata, mut atb) = ([[0.0_f64; 8]; 8], [0.0_f64; 8]);
    for &i in indices {
        let (sc, sr) = nr.map(matches[i].x_ref, matches[i].y_ref);
        let (dc, dr) = nt.map(matches[i].x_tgt, matches[i].y_tgt);
        let ec = [sc, sr, 1.0, 0.0, 0.0, 0.0, -dc * sc, -dc * sr];
        let er = [0.0, 0.0, 0.0, sc, sr, 1.0, -dr * sc, -dr * sr];
        for r in 0..8 {
            atb[r] += ec[r] * dc + er[r] * dr;
            for c in r..8 {
                ata[r][c] += ec[r] * ec[c] + er[r] * er[c];
            }
        }
    }
    for r in 1..8 {
        let (upper, lower) = ata.split_at_mut(r);
        for (dst, upper_row) in lower[0].iter_mut().zip(upper.iter()) {
            *dst = upper_row[r];
        }
    }
    let s = solve_lin(&mut ata, &mut atb)?;
    let hn = [s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7], 1.0];
    let dn = mul3(&nt.inv_mat(), &mul3(&hn, &nr.mat()));
    (dn[8].is_finite() && dn[8].abs() >= PIVOT_EPS).then(|| dn.map(|v| v / dn[8]))
}

/// Solves a Hartley-normalized 6-DOF affine transform over `indices`.
#[must_use]
pub fn solve_affine_6dof(matches: &[CfaPointMatch], indices: &[usize]) -> Option<[f64; 9]> {
    (indices.len() >= 3).then_some(())?;
    let nr = Hartley::fit(matches, indices, |p| (p.x_ref, p.y_ref))?;
    let (mut gc, mut rc, mut rr) = ([[0.0_f64; 3]; 3], [0.0_f64; 3], [0.0_f64; 3]);
    for &i in indices {
        let (sc, sr) = nr.map(matches[i].x_ref, matches[i].y_ref);
        let b = [sc, sr, 1.0];
        for r in 0..3 {
            rc[r] += b[r] * matches[i].x_tgt;
            rr[r] += b[r] * matches[i].y_tgt;
            for c in 0..3 {
                gc[r][c] += b[r] * b[c];
            }
        }
    }
    let mut gr = gc;
    let (xc, xr) = (solve_lin(&mut gc, &mut rc)?, solve_lin(&mut gr, &mut rr)?);
    Some(mul3(
        &[xc[0], xc[1], xc[2], xr[0], xr[1], xr[2], 0.0, 0.0, 1.0],
        &nr.mat(),
    ))
}

/// Validates orientation preservation, bounded Jacobian scale, and bounded perspective drift.
#[must_use]
pub fn is_valid_planar_homography(h: &[f64; 9], width: u32, height: u32) -> bool {
    if h.iter().any(|v| !v.is_finite()) || (h[8] - 1.0).abs() > 1.0e-6 {
        return false;
    }
    let (w, hh) = (f64::from(width), f64::from(height));
    for (x, y) in [(0.0, 0.0), (w, 0.0), (0.0, hh), (w, hh)] {
        let d = h[6] * x + h[7] * y + 1.0;
        if (d - 1.0).abs() > HOMOGRAPHY_MAX_PERSPECTIVE_DRIFT || d <= 0.25 {
            return false;
        }
        let (nx, ny, id2) = (
            h[0] * x + h[1] * y + h[2],
            h[3] * x + h[4] * y + h[5],
            1.0 / (d * d),
        );
        let det = ((h[0] * d - nx * h[6]) * id2) * ((h[4] * d - ny * h[7]) * id2)
            - ((h[1] * d - nx * h[7]) * id2) * ((h[3] * d - ny * h[6]) * id2);
        if !(HOMOGRAPHY_MIN_CORNER_JACOBIAN..=HOMOGRAPHY_MAX_CORNER_JACOBIAN).contains(&det) {
            return false;
        }
    }
    true
}

/// Returns `true` when all 4 frame corners move by `< 1e-3` CFA pixels.
#[must_use]
pub fn is_homography_near_identity(h: &[f64; 9], width: u32, height: u32) -> bool {
    let (w, hh) = (f64::from(width), f64::from(height));
    [(0.0, 0.0), (w, 0.0), (0.0, hh), (w, hh)]
        .into_iter()
        .all(|(x, y)| {
            let d = h[6] * x + h[7] * y + h[8];
            d.abs() >= PIVOT_EPS
                && ((h[0] * x + h[1] * y + h[2]) / d - x)
                    .hypot((h[3] * x + h[4] * y + h[5]) / d - y)
                    <= HOMOGRAPHY_IDENTITY_EPSILON_CFA_PX
        })
}

fn huber_cost(
    rl: &CfaPyramidLevel,
    tl: &CfaPyramidLevel,
    mat: &[f64; 9],
    step: usize,
    sb: f64,
) -> f64 {
    let inv_sb = 1.0 / sb;
    let (bu, bv) = (
        usize_to_f64(tl.width.saturating_sub(2)),
        usize_to_f64(tl.height.saturating_sub(2)),
    );
    let (mut cost, mut cnt) = (0.0_f64, 0_u32);
    for qy in (4..rl.height.saturating_sub(4)).step_by(step) {
        for qx in (4..rl.width.saturating_sub(4)).step_by(step) {
            let (xf, yf) = (sb * usize_to_f64(qx), sb * usize_to_f64(qy));
            let denom = mat[6] * xf + mat[7] * yf + 1.0;
            if denom <= 0.25 {
                continue;
            }
            let su = inv_sb * (mat[0] * xf + mat[1] * yf + mat[2]) / denom;
            let sv = inv_sb * (mat[3] * xf + mat[4] * yf + mat[5]) / denom;
            if su < 1.0 || su > bu || sv < 1.0 || sv > bv {
                continue;
            }
            let res = f64::from(
                tl.sample_bilinear(f64_to_f32(su), f64_to_f32(sv)) - rl.luma[qy * rl.width + qx],
            );
            cost += if res.abs() <= GN_HUBER {
                0.5 * res * res
            } else {
                GN_HUBER * (res.abs() - 0.5 * GN_HUBER)
            };
            cnt = cnt.saturating_add(1);
        }
    }
    if cnt == 0 {
        f64::INFINITY
    } else {
        cost / f64::from(cnt)
    }
}

/// Refines `init_h` via 6-step Huber-weighted Gauss-Newton image alignment on `L0` (`2×2` Bayer).
#[must_use]
pub fn polish_homography_gauss_newton_l0(
    ref_l0: &CfaPyramidLevel,
    tgt_l0: &CfaPyramidLevel,
    init_h: [f64; 9],
    dims: (u32, u32),
    projective_8dof: bool,
) -> [f64; 9] {
    polish_homography_gauss_newton_l0_scaled(
        ref_l0,
        tgt_l0,
        init_h,
        dims,
        projective_8dof,
        BAYER_BURST_SUPERBLOCK_DIM,
    )
}

pub(crate) fn polish_homography_gauss_newton_l0_scaled(
    ref_l0: &CfaPyramidLevel,
    tgt_l0: &CfaPyramidLevel,
    init_h: [f64; 9],
    (width, height): (u32, u32),
    projective_8dof: bool,
    superblock_dim: usize,
) -> [f64; 9] {
    if ref_l0.width < 12 || ref_l0.height < 12 {
        return init_h;
    }
    let sb = usize_to_f64(superblock_dim.max(1));
    let inv_sb = 1.0 / sb;
    let step = (ref_l0.width.max(ref_l0.height) / 80).max(1);
    let (bu, bv) = (
        usize_to_f64(tgt_l0.width - 2),
        usize_to_f64(tgt_l0.height - 2),
    );
    let mut cur = init_h;
    let mut best = huber_cost(ref_l0, tgt_l0, &cur, step, sb);
    for _ in 0..6 {
        let (mut jtj, mut jtr) = ([[0.0_f64; 8]; 8], [0.0_f64; 8]);
        for qy in (4..ref_l0.height - 4).step_by(step) {
            for qx in (4..ref_l0.width - 4).step_by(step) {
                let (xf, yf) = (sb * usize_to_f64(qx), sb * usize_to_f64(qy));
                let d = cur[6] * xf + cur[7] * yf + 1.0;
                if d <= 0.25 {
                    continue;
                }
                let id = 1.0 / d;
                let (xw, yw) = (
                    (cur[0] * xf + cur[1] * yf + cur[2]) * id,
                    (cur[3] * xf + cur[4] * yf + cur[5]) * id,
                );
                if inv_sb * xw < 1.0 || inv_sb * xw > bu || inv_sb * yw < 1.0 || inv_sb * yw > bv {
                    continue;
                }
                let (uf, vf) = (f64_to_f32(inv_sb * xw), f64_to_f32(inv_sb * yw));
                let res =
                    f64::from(tgt_l0.sample_bilinear(uf, vf) - ref_l0.luma[qy * ref_l0.width + qx]);
                let gu = f64::from(
                    tgt_l0.sample_bilinear(uf + 0.5, vf) - tgt_l0.sample_bilinear(uf - 0.5, vf),
                );
                let gv = f64::from(
                    tgt_l0.sample_bilinear(uf, vf + 0.5) - tgt_l0.sample_bilinear(uf, vf - 0.5),
                );
                let (sc, gd) = (inv_sb * id, gu * xw + gv * yw);
                let p = f64::from(u8::from(projective_8dof));
                let j = [
                    sc * gu * xf,
                    sc * gu * yf,
                    sc * gu,
                    sc * gv * xf,
                    sc * gv * yf,
                    sc * gv,
                    -p * sc * gd * xf,
                    -p * sc * gd * yf,
                ];
                let w = 1.0 / (res.abs() / GN_HUBER).max(1.0);
                for r in 0..8 {
                    jtr[r] -= w * j[r] * res;
                    for c in r..8 {
                        jtj[r][c] += w * j[r] * j[c];
                    }
                }
            }
        }
        for r in 0..8 {
            let (upper, lower) = jtj.split_at_mut(r);
            let row = &mut lower[0];
            row[r] = (row[r] * (1.0 + 1.0e-6)).max(1.0e-9);
            for (dst, upper_row) in row.iter_mut().zip(upper.iter()) {
                *dst = upper_row[r];
            }
        }
        if !projective_8dof {
            (jtj[6][6], jtj[7][7], jtr[6], jtr[7]) = (1.0, 1.0, 0.0, 0.0);
        }
        let Some(dl) = solve_lin(&mut jtj, &mut jtr) else {
            break;
        };
        let cand = [
            cur[0] + dl[0],
            cur[1] + dl[1],
            cur[2] + dl[2],
            cur[3] + dl[3],
            cur[4] + dl[4],
            cur[5] + dl[5],
            if projective_8dof { cur[6] + dl[6] } else { 0.0 },
            if projective_8dof { cur[7] + dl[7] } else { 0.0 },
            1.0,
        ];
        if !is_valid_planar_homography(&cand, width, height) {
            break;
        }
        let c_cost = huber_cost(ref_l0, tgt_l0, &cand, step, sb);
        if c_cost < best {
            (cur, best) = (cand, c_cost);
        } else {
            break;
        }
    }
    cur
}

fn select_corners(l0: &CfaPyramidLevel) -> Vec<(usize, usize)> {
    if l0.width < 12 || l0.height < 12 {
        return Vec::new();
    }
    let (w, sx, sy) = (l0.width, l0.width - 8, l0.height - 8);
    let (cols, rows) = (
        (sx / 6).clamp(2, HOMOGRAPHY_GRID_MAX_COLS),
        (sy / 6).clamp(2, HOMOGRAPHY_GRID_MAX_ROWS),
    );
    let mut out = Vec::with_capacity(cols * rows);
    for gr in 0..rows {
        let (y0, y1) = (
            4 + (gr * sy) / rows,
            4 + (((gr + 1) * sy) / rows).max(gr * sy / rows + 1),
        );
        for gc in 0..cols {
            let (x0, x1) = (
                4 + (gc * sx) / cols,
                4 + (((gc + 1) * sx) / cols).max(gc * sx / cols + 1),
            );
            let (mut bs, mut bp) = (HOMOGRAPHY_MIN_CORNER_SCORE, None);
            for y in y0..y1.min(l0.height - 4) {
                for x in x0..x1.min(w - 4) {
                    let (mut sxx, mut syy, mut sxy) = (0.0_f32, 0.0, 0.0);
                    for dy in -1_isize..=1 {
                        let ry = y.checked_add_signed(dy).unwrap_or(y);
                        for dx in -1_isize..=1 {
                            let rx = x.checked_add_signed(dx).unwrap_or(x);
                            let gx = 0.5 * (l0.luma[ry * w + rx + 1] - l0.luma[ry * w + rx - 1]);
                            let gy =
                                0.5 * (l0.luma[(ry + 1) * w + rx] - l0.luma[(ry - 1) * w + rx]);
                            (sxx, syy, sxy) = (sxx + gx * gx, syy + gy * gy, sxy + gx * gy);
                        }
                    }
                    let tr = sxx + syy;
                    let sc = 0.5 * (tr - ((sxx - syy).powi(2) + 4.0 * sxy * sxy).sqrt())
                        + HOMOGRAPHY_CORNER_TRACE_WEIGHT * tr;
                    if sc > bs {
                        (bs, bp) = (sc, Some((x, y)));
                    }
                }
            }
            out.extend(bp);
        }
    }
    out
}

fn match_subpixel(
    rl: &CfaPyramidLevel,
    tl: &CfaPyramidLevel,
    (rx, ry): (f32, f32),
    (gx, gy): (f32, f32),
    rad: i32,
    use8: bool,
) -> (f32, f32) {
    let (oc, or) = (f32_round_isize(rx), f32_round_isize(ry));
    let (ac, ar) = (f32_round_isize(rx + gx), f32_round_isize(ry + gy));
    if use8 {
        let bp = rl.extract_patch_8x8_simd(oc - 4, or - 4);
        let (mut bs, mut win) = (f32::INFINITY, (ac, ar));
        for dy in -rad..=rad {
            for dx in -rad..=rad {
                let (tx, ty) = (ac + dx as isize, ar + dy as isize);
                let c = tl.extract_patch_8x8_simd(tx - 4, ty - 4);
                let s = (0..8)
                    .fold(f32x8::ZERO, |a, r| a + (bp[r] - c[r]).abs())
                    .reduce_add();
                if s < bs {
                    (bs, win) = (s, (tx, ty));
                }
            }
        }
        let ssd = |ox: isize, oy: isize| {
            let c = tl.extract_patch_8x8_simd(win.0 - 4 + ox, win.1 - 4 + oy);
            (0..8)
                .fold(f32x8::ZERO, |a, r| a + (bp[r] - c[r]) * (bp[r] - c[r]))
                .reduce_add()
        };
        let e0 = ssd(0, 0);
        (
            isize_to_f32(win.0 - oc) + parabolic_subpixel_offset(ssd(-1, 0), e0, ssd(1, 0)),
            isize_to_f32(win.1 - or) + parabolic_subpixel_offset(ssd(0, -1), e0, ssd(0, 1)),
        )
    } else {
        let bp = rl.extract_patch_4x4_simd(oc - 1, or - 1);
        let (mut bs, mut win) = (f32::INFINITY, (ac, ar));
        for dy in -rad..=rad {
            for dx in -rad..=rad {
                let (tx, ty) = (ac + dx as isize, ar + dy as isize);
                let c = tl.extract_patch_4x4_simd(tx - 1, ty - 1);
                let s = ((bp[0] - c[0]).abs() + (bp[1] - c[1]).abs()).reduce_add();
                if s < bs {
                    (bs, win) = (s, (tx, ty));
                }
            }
        }
        let ssd = |ox: isize, oy: isize| {
            let c = tl.extract_patch_4x4_simd(win.0 - 1 + ox, win.1 - 1 + oy);
            let (d0, d1) = (bp[0] - c[0], bp[1] - c[1]);
            (d0 * d0 + d1 * d1).reduce_add()
        };
        let e0 = ssd(0, 0);
        (
            isize_to_f32(win.0 - oc) + parabolic_subpixel_offset(ssd(-1, 0), e0, ssd(1, 0)),
            isize_to_f32(win.1 - or) + parabolic_subpixel_offset(ssd(0, -1), e0, ssd(0, 1)),
        )
    }
}

fn polish_lk(
    rl: &CfaPyramidLevel,
    tl: &CfaPyramidLevel,
    (qx0, qy0): (usize, usize),
    seed: (f32, f32),
) -> (f32, f32) {
    let (cx, cy) = (qx0.cast_signed(), qy0.cast_signed());
    let (mut hxx, mut hxy, mut hyy) = (0.0_f32, 0.0, 0.0);
    let mut g = [(0.0_f32, 0.0, 0.0); 64];
    for (k, slot) in g.iter_mut().enumerate() {
        let (u, v) = ((k % 8).cast_signed() - 4, (k / 8).cast_signed() - 4);
        let (px, py) = (cx + u, cy + v);
        let gx = 0.5 * (rl.sample_clamped(px + 1, py) - rl.sample_clamped(px - 1, py));
        let gy = 0.5 * (rl.sample_clamped(px, py + 1) - rl.sample_clamped(px, py - 1));
        (hxx, hxy, hyy) = (hxx + gx * gx, hxy + gx * gy, hyy + gy * gy);
        *slot = (rl.sample_clamped(px, py), gx, gy);
    }
    let det = hxx * hyy - hxy * hxy;
    if det <= 1.0e-9 {
        return seed;
    }
    let (qxf, qyf) = (usize_to_f32(qx0), usize_to_f32(qy0));
    let ssd = |dx: f32, dy: f32| -> f32 {
        (0..64_usize)
            .map(|k| {
                let (u, v) = (
                    isize_to_f32((k % 8).cast_signed() - 4),
                    isize_to_f32((k / 8).cast_signed() - 4),
                );
                (g[k].0 - tl.sample_bilinear(qxf + u + dx, qyf + v + dy)).powi(2)
            })
            .sum()
    };
    let init = ssd(seed.0, seed.1);
    let (mut dx, mut dy) = seed;
    for _ in 0..HOMOGRAPHY_LK_ITERATIONS {
        let (mut bx, mut by) = (0.0_f32, 0.0);
        for (k, &(rv, gx, gy)) in g.iter().enumerate() {
            let (u, v) = (
                isize_to_f32((k % 8).cast_signed() - 4),
                isize_to_f32((k / 8).cast_signed() - 4),
            );
            let e = rv - tl.sample_bilinear(qxf + u + dx, qyf + v + dy);
            (bx, by) = (bx + gx * e, by + gy * e);
        }
        let (sx, sy) = ((hyy * bx - hxy * by) / det, (hxx * by - hxy * bx) / det);
        if !sx.is_finite() || !sy.is_finite() || sx.hypot(sy) > 1.0 {
            break;
        }
        (dx, dy) = (dx + sx, dy + sy);
    }
    if ssd(dx, dy) <= init { (dx, dy) } else { seed }
}

struct Rng(u64);

impl Rng {
    fn sample<const K: usize>(&mut self, total: usize) -> Option<[usize; K]> {
        (total >= K).then_some(())?;
        let (mut out, mut n) = ([0_usize; K], 0);
        while n < K {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            let c = usize::try_from((z ^ (z >> 31)) % (total as u64)).unwrap_or(0);
            if !out[..n].contains(&c) {
                out[n] = c;
                n += 1;
            }
        }
        Some(out)
    }
}

fn inliers_of(h: &[f64; 9], ms: &[CfaPointMatch]) -> Vec<usize> {
    let m = PlanarHomography {
        h: *h,
        kind: AlignmentModelKind::Homography8Dof,
        inlier_count: 0,
    };
    ms.iter()
        .enumerate()
        .filter_map(|(i, p)| (m.reproj_err(p) <= HOMOGRAPHY_INLIER_THRESHOLD_CFA_PX).then_some(i))
        .collect()
}

fn ransac_model<const K: usize>(
    ms: &[CfaPointMatch],
    (w, h): (u32, u32),
    (seed, min_in, kind): (u64, usize, AlignmentModelKind),
    solve: fn(&[CfaPointMatch], &[usize]) -> Option<[f64; 9]>,
) -> Option<PlanarHomography> {
    (ms.len() >= min_in).then_some(())?;
    let mut rng = Rng(seed);
    let mut best = Vec::new();
    for _ in 0..HOMOGRAPHY_RANSAC_ITERATIONS {
        let sub = rng.sample::<K>(ms.len())?;
        if let Some(ch) = solve(ms, &sub).filter(|m| is_valid_planar_homography(m, w, h)) {
            let inl = inliers_of(&ch, ms);
            if inl.len() > best.len() {
                best = inl;
            }
        }
    }
    (best.len() >= min_in).then_some(())?;
    let rh = solve(ms, &best).filter(|m| is_valid_planar_homography(m, w, h))?;
    let fin = inliers_of(&rh, ms);
    (fin.len() >= min_in).then_some(())?;
    let ph = solve(ms, &fin).unwrap_or(rh);
    is_valid_planar_homography(&ph, w, h).then_some(PlanarHomography {
        h: ph,
        kind,
        inlier_count: fin.len(),
    })
}

/// Estimates a global 8-DOF planar homography (with 6-DOF affine / 2-DOF translation fallback and
fn ransac_translation_2dof(ms: &[CfaPointMatch]) -> PlanarHomography {
    let mut best = Vec::new();
    for m in ms {
        let inl = inliers_of(
            &PlanarHomography::from_translation(m.x_tgt - m.x_ref, m.y_tgt - m.y_ref, 0).h,
            ms,
        );
        if inl.len() > best.len() {
            best = inl;
        }
    }
    if best.len() < HOMOGRAPHY_MIN_INLIERS_2DOF {
        return PlanarHomography::IDENTITY;
    }
    let inv = 1.0 / usize_to_f64(best.len());
    let (sx, sy) = best.iter().fold((0.0, 0.0), |(ax, ay), &i| {
        (
            ax + ms[i].x_tgt - ms[i].x_ref,
            ay + ms[i].y_tgt - ms[i].y_ref,
        )
    });
    PlanarHomography::from_translation(sx * inv, sy * inv, best.len())
}

/// Estimates a globally consistent planar warp (`8-DOF` -> `6-DOF` -> `2-DOF` + dense subpixel
/// L0 Gauss-Newton refinement) from `ref_pyr` to `tgt_pyr`.
#[must_use]
pub fn estimate_ransac_homography(
    ref_pyr: &CfaLumaPyramid,
    tgt_pyr: &CfaLumaPyramid,
) -> PlanarHomography {
    let nl = ref_pyr.levels.len().min(tgt_pyr.levels.len());
    if nl == 0 {
        return PlanarHomography::IDENTITY;
    }
    let sb_dim = ref_pyr.superblock_dim.max(1);
    let sb = usize_to_f64(sb_dim);
    let mut ms = Vec::new();
    for (qx, qy) in select_corners(&ref_pyr.levels[0]) {
        let (mut dx, mut dy) = (0.0_f32, 0.0_f32);
        for lvl in (0..nl).rev() {
            let sc = 1.0 / usize_to_f32(1_usize << lvl);
            let pred = if lvl == nl - 1 {
                (0.0, 0.0)
            } else {
                (dx * 2.0, dy * 2.0)
            };
            let rad = if lvl == nl - 1 {
                HOMOGRAPHY_COARSE_SEARCH_RADIUS
            } else {
                HOMOGRAPHY_REFINE_SEARCH_RADIUS
            };
            let rl = &ref_pyr.levels[lvl];
            (dx, dy) = match_subpixel(
                rl,
                &tgt_pyr.levels[lvl],
                (usize_to_f32(qx) * sc, usize_to_f32(qy) * sc),
                pred,
                rad,
                lvl <= 1 && rl.width.min(rl.height) >= 24,
            );
        }
        let (px, py) = polish_lk(&ref_pyr.levels[0], &tgt_pyr.levels[0], (qx, qy), (dx, dy));
        let (tx, ty) = (usize_to_f32(qx) + px, usize_to_f32(qy) + py);
        if tx >= 1.0
            && ty >= 1.0
            && tx <= usize_to_f32(tgt_pyr.levels[0].width) - 2.0
            && ty <= usize_to_f32(tgt_pyr.levels[0].height) - 2.0
        {
            ms.push(CfaPointMatch {
                x_ref: sb * usize_to_f64(qx),
                y_ref: sb * usize_to_f64(qy),
                x_tgt: sb * f64::from(tx),
                y_tgt: sb * f64::from(ty),
            });
        }
    }
    let dims = (ref_pyr.cfa_width, ref_pyr.cfa_height);
    let mut solved = ransac_model::<4>(
        &ms,
        dims,
        (
            HOMOGRAPHY_RANSAC_SEED,
            HOMOGRAPHY_MIN_INLIERS_8DOF,
            AlignmentModelKind::Homography8Dof,
        ),
        solve_homography_8dof,
    )
    .or_else(|| {
        ransac_model::<3>(
            &ms,
            dims,
            (
                HOMOGRAPHY_RANSAC_SEED ^ 0xA5A5_5A5A_F00D_CAFE,
                HOMOGRAPHY_MIN_INLIERS_6DOF,
                AlignmentModelKind::Affine6Dof,
            ),
            solve_affine_6dof,
        )
    })
    .unwrap_or_else(|| ransac_translation_2dof(&ms));
    if matches!(
        solved.kind,
        AlignmentModelKind::Homography8Dof | AlignmentModelKind::Affine6Dof
    ) {
        solved.h = polish_homography_gauss_newton_l0_scaled(
            &ref_pyr.levels[0],
            &tgt_pyr.levels[0],
            solved.h,
            dims,
            solved.kind == AlignmentModelKind::Homography8Dof,
            sb_dim,
        );
    }
    if is_homography_near_identity(&solved.h, dims.0, dims.1) {
        PlanarHomography::IDENTITY
    } else {
        solved
    }
}
