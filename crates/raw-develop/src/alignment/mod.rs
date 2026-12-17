//! Portable SIMD (`wide::f32x8` / `wide::i32x8`) burst frame alignment: 4-level CFA-free `2×2`
//! quad luminance pyramid, RANSAC 8-DOF planar homography (with 6-DOF affine / 2-DOF translation
//! fallback and L0 Gauss-Newton polish), dense subpixel tile flow, and integer SAD block matching.

mod homography;

use dng_io::{CfaColor, XTransCfaPattern};
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::{f32x8, i32x8};

pub use self::homography::{
    AlignmentModelKind, CfaPointMatch, PlanarHomography, estimate_ransac_homography,
    is_homography_near_identity, is_valid_planar_homography, parabolic_subpixel_offset,
    polish_homography_gauss_newton_l0, solve_affine_6dof, solve_homography_8dof,
};
use crate::constants::{
    BAYER_BURST_SUPERBLOCK_DIM, CFA_PYRAMID_DEFAULT_LUMA_CAP, CFA_PYRAMID_MAX_LEVELS,
    CFA_PYRAMID_MIN_LEVEL_DIM, CFA_PYRAMID_SMOOTH_CENTER, CFA_PYRAMID_SMOOTH_SIDE,
    CFA_QUAD_MEAN_WEIGHT, CFA_U16_MAX_F32, LUMA_B, LUMA_G, LUMA_R, TILE_FLOW_COMPACT_QUAD_DIM,
    TILE_FLOW_IMPROVEMENT_RATIO, TILE_FLOW_MAX_RESIDUAL_CFA_PX, TILE_FLOW_MIN_TILE_VARIANCE,
    TILE_FLOW_QUAD_DIM, TILE_FLOW_SEARCH_RADIUS, XTRANS_BURST_SUPERBLOCK_DIM, clamp_ordered_f32,
    f32_floor_isize, f32_floor_usize, f32_round_isize, isize_to_f32, usize_to_f32,
};

const SIMD_LANES: usize = 8;
const XTRANS_PERIOD: usize = 6;
const XTRANS_SB_PERIOD_COLS: usize = 2;
const SEARCH_RANGE: i32 = 16;
const BLOCK_SIZE: usize = 64;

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
fn scale_clamp_row_simd(src: &[f32], dst: &mut [f32], gain: f32, cap: f32) {
    let gain_v = f32x8::splat(gain);
    let cap_v = f32x8::splat(cap);
    let (sb, sr) = src.as_chunks::<SIMD_LANES>();
    let (db, dr) = dst.as_chunks_mut::<SIMD_LANES>();
    for (s_blk, d_blk) in sb.iter().zip(db.iter_mut()) {
        *d_blk = (f32x8::from(*s_blk) * gain_v)
            .max(f32x8::ZERO)
            .min(cap_v)
            .to_array();
    }
    for (&s, d) in sr.iter().zip(dr.iter_mut()) {
        *d = clamp_ordered_f32(s * gain, 0.0, cap);
    }
}

fn fill_xtrans_l0_row_simd(
    cfa_f32: &[f32],
    w: usize,
    sw: usize,
    cfa: XTransCfaPattern,
    (gain, cap): (f32, f32),
    (by, dst_row): (usize, &mut [f32]),
) {
    let sb = XTRANS_BURST_SUPERBLOCK_DIM;
    let y0 = by * sb;
    let gain_v = f32x8::splat(gain);
    let cap_v = f32x8::splat(cap);
    let weight_red = f32x8::splat(LUMA_R);
    let weight_green = f32x8::splat(LUMA_G);
    let weight_blue = f32x8::splat(LUMA_B);

    for phase in 0..XTRANS_SB_PERIOD_COLS {
        let mut pat = [[0_usize; 3]; 3];
        let mut cnts = [0.0_f32; 3];
        for (sy, pat_row) in pat.iter_mut().enumerate().take(sb) {
            let yu = mod_xtrans_u32(y0 + sy);
            for (sx, pat_cell) in pat_row.iter_mut().enumerate().take(sb) {
                let xu = mod_xtrans_u32(phase * sb + sx);
                let ch = match cfa.color_at(yu, xu) {
                    CfaColor::Red => 0,
                    CfaColor::Green => 1,
                    CfaColor::Blue => 2,
                };
                *pat_cell = ch;
                cnts[ch] += 1.0;
            }
        }
        let inv_c = cnts.map(|c| f32x8::splat(1.0 / c.max(1.0)));
        let mut bx0 = phase;
        while bx0 + (SIMD_LANES - 1) * XTRANS_SB_PERIOD_COLS < sw {
            let mut sums = [f32x8::ZERO; 3];
            for (sy, pat_row) in pat.iter().enumerate() {
                let row = &cfa_f32[(y0 + sy) * w..(y0 + sy + 1) * w];
                for (sx, &ch) in pat_row.iter().enumerate() {
                    let base_x = bx0 * sb + sx;
                    let v = f32x8::from(std::array::from_fn(|l| row[base_x + l * XTRANS_PERIOD]));
                    sums[ch] += (v * gain_v).max(f32x8::ZERO).min(cap_v);
                }
            }
            let luma = (weight_red * (sums[0] * inv_c[0])
                + weight_green * (sums[1] * inv_c[1])
                + weight_blue * (sums[2] * inv_c[2]))
                .to_array();
            for (l, &val) in luma.iter().enumerate() {
                dst_row[bx0 + l * XTRANS_SB_PERIOD_COLS] = val;
            }
            bx0 += SIMD_LANES * XTRANS_SB_PERIOD_COLS;
        }
        for bx in (bx0..sw).step_by(XTRANS_SB_PERIOD_COLS) {
            let x0 = bx * sb;
            let mut sums = [0.0_f32; 3];
            for (sy, pat_row) in pat.iter().enumerate() {
                let row = &cfa_f32[(y0 + sy) * w..(y0 + sy + 1) * w];
                for (sx, &ch) in pat_row.iter().enumerate() {
                    sums[ch] += clamp_ordered_f32(row[x0 + sx] * gain, 0.0, cap);
                }
            }
            dst_row[bx] = LUMA_R * (sums[0] / cnts[0].max(1.0))
                + LUMA_G * (sums[1] / cnts[1].max(1.0))
                + LUMA_B * (sums[2] / cnts[2].max(1.0));
        }
    }
}

/// Single octave of a [`CfaLumaPyramid`].
#[derive(Debug, Clone, PartialEq)]
pub struct CfaPyramidLevel {
    /// Width of this octave in samples.
    pub width: usize,
    /// Height of this octave in samples.
    pub height: usize,
    /// Row-major CFA-free luminance samples (`width * height`).
    pub luma: Vec<f32>,
}

impl CfaPyramidLevel {
    /// Samples `(x, y)` with border clamping.
    #[inline]
    #[must_use]
    pub fn sample_clamped(&self, x: isize, y: isize) -> f32 {
        if self.width == 0 || self.height == 0 {
            return 0.0;
        }
        let cx = x
            .clamp(0, isize::try_from(self.width - 1).unwrap_or(0))
            .cast_unsigned();
        let cy = y
            .clamp(0, isize::try_from(self.height - 1).unwrap_or(0))
            .cast_unsigned();
        self.luma[cy * self.width + cx]
    }

    /// Bilinearly samples `(fx, fy)` with border clamping.
    #[inline]
    #[must_use]
    pub fn sample_bilinear(&self, fx: f32, fy: f32) -> f32 {
        if self.width == 0 || self.height == 0 {
            return 0.0;
        }
        let cx = fx.clamp(0.0, usize_to_f32(self.width - 1));
        let cy = fy.clamp(0.0, usize_to_f32(self.height - 1));
        let (x0, y0) = (f32_floor_isize(cx), f32_floor_isize(cy));
        let (wx, wy) = (cx - cx.floor(), cy - cy.floor());
        let top = self.sample_clamped(x0, y0)
            + (self.sample_clamped(x0 + 1, y0) - self.sample_clamped(x0, y0)) * wx;
        let bot = self.sample_clamped(x0, y0 + 1)
            + (self.sample_clamped(x0 + 1, y0 + 1) - self.sample_clamped(x0, y0 + 1)) * wx;
        top + (bot - top) * wy
    }

    /// Extracts a `4×4` patch starting at `(ox, oy)` packed into two `f32x8` vectors.
    #[inline]
    #[must_use]
    pub fn extract_patch_4x4_simd(&self, ox: isize, oy: isize) -> [f32x8; 2] {
        let (mut r01, mut r23) = ([0.0_f32; 8], [0.0_f32; 8]);
        for dx in 0..4_isize {
            let u = dx.cast_unsigned();
            r01[u] = self.sample_clamped(ox + dx, oy);
            r01[u + 4] = self.sample_clamped(ox + dx, oy + 1);
            r23[u] = self.sample_clamped(ox + dx, oy + 2);
            r23[u + 4] = self.sample_clamped(ox + dx, oy + 3);
        }
        [f32x8::from(r01), f32x8::from(r23)]
    }

    /// Extracts an `8×8` patch starting at `(ox, oy)` as 8 `f32x8` rows.
    #[inline]
    #[must_use]
    pub fn extract_patch_8x8_simd(&self, ox: isize, oy: isize) -> [f32x8; 8] {
        if ox >= 0
            && oy >= 0
            && ox.cast_unsigned().saturating_add(8) <= self.width
            && oy.cast_unsigned().saturating_add(8) <= self.height
        {
            let (ux, uy) = (ox.cast_unsigned(), oy.cast_unsigned());
            return std::array::from_fn(|ry| {
                let s = (uy + ry) * self.width + ux;
                let mut arr = [0.0_f32; 8];
                arr.copy_from_slice(&self.luma[s..s + 8]);
                f32x8::from(arr)
            });
        }
        std::array::from_fn(|ry| {
            let y = oy + ry.cast_signed();
            f32x8::from(std::array::from_fn(|rx| {
                self.sample_clamped(ox + rx.cast_signed(), y)
            }))
        })
    }

    /// Extracts a `16×16` patch starting at `(ox, oy)` as 16 pairs of `f32x8` vectors.
    #[inline]
    #[must_use]
    pub fn extract_patch_16x16_simd(&self, ox: isize, oy: isize) -> [[f32x8; 2]; 16] {
        std::array::from_fn(|ry| {
            let y = oy + ry.cast_signed();
            if ox >= 0
                && y >= 0
                && ox.cast_unsigned().saturating_add(16) <= self.width
                && y.cast_unsigned() < self.height
            {
                let s = y.cast_unsigned() * self.width + ox.cast_unsigned();
                let (mut l, mut r) = ([0.0_f32; 8], [0.0_f32; 8]);
                l.copy_from_slice(&self.luma[s..s + 8]);
                r.copy_from_slice(&self.luma[s + 8..s + 16]);
                [f32x8::from(l), f32x8::from(r)]
            } else {
                [
                    f32x8::from(std::array::from_fn(|k| {
                        self.sample_clamped(ox + k.cast_signed(), y)
                    })),
                    f32x8::from(std::array::from_fn(|k| {
                        self.sample_clamped(ox + 8 + k.cast_signed(), y)
                    })),
                ]
            }
        })
    }
}

/// 4-level (`L0..L3`) CFA-free superblock luminance pyramid (`2×2` Bayer or `3×3` X-Trans).
#[derive(Debug, Clone, PartialEq)]
pub struct CfaLumaPyramid {
    /// Full-resolution CFA width.
    pub cfa_width: u32,
    /// Full-resolution CFA height.
    pub cfa_height: u32,
    /// Superblock edge length in CFA pixels (`2` for Bayer, `3` for X-Trans).
    pub superblock_dim: usize,
    /// Fine-to-coarse pyramid octaves (`levels[0]` = `(W/sb, H/sb)`).
    pub levels: Vec<CfaPyramidLevel>,
}

fn smooth_3tap(src: &[f32], dst: &mut [f32]) {
    let w = src.len();
    if w <= 1 {
        if w == 1 {
            dst[0] = src[0];
        }
        return;
    }
    dst[0] = (CFA_PYRAMID_SMOOTH_CENTER + CFA_PYRAMID_SMOOTH_SIDE) * src[0]
        + CFA_PYRAMID_SMOOTH_SIDE * src[1];
    let (cv, sv) = (
        f32x8::splat(CFA_PYRAMID_SMOOTH_CENTER),
        f32x8::splat(CFA_PYRAMID_SMOOTH_SIDE),
    );
    let chunks = (w - 2) / SIMD_LANES;
    for c in 0..chunks {
        let x0 = 1 + c * SIMD_LANES;
        let load = |o: usize| {
            let mut a = [0.0_f32; 8];
            a.copy_from_slice(&src[o..o + 8]);
            f32x8::from(a)
        };
        dst[x0..x0 + 8]
            .copy_from_slice(&(load(x0) * cv + (load(x0 - 1) + load(x0 + 1)) * sv).to_array());
    }
    for x in (1 + chunks * SIMD_LANES)..(w - 1) {
        dst[x] = CFA_PYRAMID_SMOOTH_CENTER * src[x]
            + CFA_PYRAMID_SMOOTH_SIDE * (src[x - 1] + src[x + 1]);
    }
    dst[w - 1] = (CFA_PYRAMID_SMOOTH_CENTER + CFA_PYRAMID_SMOOTH_SIDE) * src[w - 1]
        + CFA_PYRAMID_SMOOTH_SIDE * src[w - 2];
}

fn downsample_level(prev: &CfaPyramidLevel) -> Option<CfaPyramidLevel> {
    let (nw, nh) = (prev.width / 2, prev.height / 2);
    if nw < CFA_PYRAMID_MIN_LEVEL_DIM || nh < CFA_PYRAMID_MIN_LEVEL_DIM {
        return None;
    }
    let pw = prev.width;
    let mut hs = vec![0.0_f32; pw * prev.height];
    for y in 0..prev.height {
        smooth_3tap(
            &prev.luma[y * pw..(y + 1) * pw],
            &mut hs[y * pw..(y + 1) * pw],
        );
    }
    let mut luma = vec![0.0_f32; nw * nh];
    let q025 = f32x8::splat(CFA_QUAD_MEAN_WEIGHT);
    for ny in 0..nh {
        let (r0, r1) = (
            &hs[(2 * ny) * pw..(2 * ny + 1) * pw],
            &hs[(2 * ny + 1) * pw..(2 * ny + 2) * pw],
        );
        let dst = &mut luma[ny * nw..(ny + 1) * nw];
        let chunks = nw / SIMD_LANES;
        for c in 0..chunks {
            let bq = c * SIMD_LANES;
            let s = f32x8::from(std::array::from_fn(|k| r0[2 * (bq + k)]))
                + f32x8::from(std::array::from_fn(|k| r0[2 * (bq + k) + 1]))
                + f32x8::from(std::array::from_fn(|k| r1[2 * (bq + k)]))
                + f32x8::from(std::array::from_fn(|k| r1[2 * (bq + k) + 1]));
            dst[bq..bq + 8].copy_from_slice(&(s * q025).to_array());
        }
        for (nx, slot) in dst.iter_mut().enumerate().skip(chunks * SIMD_LANES) {
            *slot =
                (r0[2 * nx] + r0[2 * nx + 1] + r1[2 * nx] + r1[2 * nx + 1]) * CFA_QUAD_MEAN_WEIGHT;
        }
    }
    Some(CfaPyramidLevel {
        width: nw,
        height: nh,
        luma,
    })
}

impl CfaLumaPyramid {
    /// Builds a 4-level CFA-free pyramid from a linear `f32` Bayer CFA buffer.
    #[must_use]
    pub fn from_linear_cfa(cfa_f32: &[f32], width: u32, height: u32) -> Option<Self> {
        Self::from_linear_cfa_with_exposure_scale(
            cfa_f32,
            width,
            height,
            1.0,
            CFA_PYRAMID_DEFAULT_LUMA_CAP,
        )
    }

    /// Builds a 4-level CFA-free pyramid scaled by `exposure_gain` and clamped to `[0, clip_ceiling]`.
    #[must_use]
    pub fn from_linear_cfa_with_exposure_scale(
        cfa_f32: &[f32],
        width: u32,
        height: u32,
        exposure_gain: f32,
        clip_ceiling: f32,
    ) -> Option<Self> {
        let gain = if exposure_gain.is_finite() && exposure_gain > 0.0 {
            exposure_gain
        } else {
            1.0
        };
        let cap = if clip_ceiling.is_finite() && clip_ceiling > 0.0 {
            clip_ceiling
        } else {
            CFA_PYRAMID_DEFAULT_LUMA_CAP
        };
        let (w, h) = (width as usize, height as usize);
        let (qw, qh) = (w / 2, h / 2);
        if qw < 2 || qh < 2 || cfa_f32.len() < w.checked_mul(h)? {
            return None;
        }
        let mut hf = vec![0.0_f32; w * h];
        let mut scaled_row = vec![0.0_f32; w];
        for (y, hr) in hf.chunks_exact_mut(w).enumerate() {
            scale_clamp_row_simd(&cfa_f32[y * w..(y + 1) * w], &mut scaled_row, gain, cap);
            smooth_3tap(&scaled_row, hr);
        }
        let mut l0 = vec![0.0_f32; qw * qh];
        let ctr_v = f32x8::splat(CFA_PYRAMID_SMOOTH_CENTER);
        let side_v = f32x8::splat(CFA_PYRAMID_SMOOTH_SIDE);
        for (qy, dr) in l0.chunks_exact_mut(qw).enumerate() {
            let cy = 2 * qy;
            let (rp, rc, rn) = (
                &hf[cy.saturating_sub(1) * w..(cy.saturating_sub(1) + 1) * w],
                &hf[cy * w..(cy + 1) * w],
                &hf[(cy + 1).min(h - 1) * w..((cy + 1).min(h - 1) + 1) * w],
            );
            let mut qx = 0_usize;
            while qx + SIMD_LANES <= qw {
                let p_v = f32x8::from(std::array::from_fn(|l| rp[2 * (qx + l)]));
                let c_v = f32x8::from(std::array::from_fn(|l| rc[2 * (qx + l)]));
                let n_v = f32x8::from(std::array::from_fn(|l| rn[2 * (qx + l)]));
                dr[qx..qx + SIMD_LANES]
                    .copy_from_slice(&(ctr_v * c_v + side_v * (p_v + n_v)).to_array());
                qx += SIMD_LANES;
            }
            for (offset, slot) in dr[qx..].iter_mut().enumerate() {
                let px = 2 * (qx + offset);
                *slot = CFA_PYRAMID_SMOOTH_CENTER * rc[px]
                    + CFA_PYRAMID_SMOOTH_SIDE * (rp[px] + rn[px]);
            }
        }
        let mut levels = vec![CfaPyramidLevel {
            width: qw,
            height: qh,
            luma: l0,
        }];
        while levels.len() < CFA_PYRAMID_MAX_LEVELS {
            let Some(next) = levels.last().and_then(downsample_level) else {
                break;
            };
            levels.push(next);
        }
        Some(Self {
            cfa_width: width,
            cfa_height: height,
            superblock_dim: BAYER_BURST_SUPERBLOCK_DIM,
            levels,
        })
    }

    /// Builds a 4-level CFA-free `3×3` superblock luminance pyramid from a linear `f32` `6×6`
    /// Fujifilm X-Trans CFA buffer.
    #[must_use]
    pub fn from_linear_xtrans_cfa(
        cfa_f32: &[f32],
        width: u32,
        height: u32,
        cfa: XTransCfaPattern,
    ) -> Option<Self> {
        Self::from_linear_xtrans_cfa_with_exposure_scale(
            cfa_f32,
            width,
            height,
            cfa,
            1.0,
            CFA_PYRAMID_DEFAULT_LUMA_CAP,
        )
    }

    /// Builds a 4-level CFA-free `3×3` superblock luminance pyramid from a linear `f32` `6×6`
    /// Fujifilm X-Trans CFA buffer scaled by `exposure_gain` and clamped to `[0, clip_ceiling]`.
    #[must_use]
    pub fn from_linear_xtrans_cfa_with_exposure_scale(
        cfa_f32: &[f32],
        width: u32,
        height: u32,
        cfa: XTransCfaPattern,
        exposure_gain: f32,
        clip_ceiling: f32,
    ) -> Option<Self> {
        let gain = if exposure_gain.is_finite() && exposure_gain > 0.0 {
            exposure_gain
        } else {
            1.0
        };
        let cap = if clip_ceiling.is_finite() && clip_ceiling > 0.0 {
            clip_ceiling
        } else {
            CFA_PYRAMID_DEFAULT_LUMA_CAP
        };
        let (w, h) = (width as usize, height as usize);
        let sb = XTRANS_BURST_SUPERBLOCK_DIM;
        let (sw, sh) = (w / sb, h / sb);
        if sw < 2 || sh < 2 || cfa_f32.len() < w.checked_mul(h)? {
            return None;
        }
        let mut l0 = vec![0.0_f32; sw * sh];
        for (by, dst_row) in l0.chunks_exact_mut(sw).enumerate() {
            fill_xtrans_l0_row_simd(cfa_f32, w, sw, cfa, (gain, cap), (by, dst_row));
        }
        let mut levels = vec![CfaPyramidLevel {
            width: sw,
            height: sh,
            luma: l0,
        }];
        while levels.len() < CFA_PYRAMID_MAX_LEVELS {
            let Some(next) = levels.last().and_then(downsample_level) else {
                break;
            };
            levels.push(next);
        }
        Some(Self {
            cfa_width: width,
            cfa_height: height,
            superblock_dim: sb,
            levels,
        })
    }

    /// Builds a 4-level CFA-free pyramid from a 16-bit integer Bayer CFA slice.
    #[must_use]
    pub fn from_u16_cfa(samples: &[u16], width: u32, height: u32) -> Option<Self> {
        let n = (width as usize).checked_mul(height as usize)?;
        let inv = 1.0 / CFA_U16_MAX_F32;
        let lin: Vec<f32> = samples
            .get(..n)?
            .iter()
            .map(|&v| f32::from(v) * inv)
            .collect();
        Self::from_linear_cfa_with_exposure_scale(&lin, width, height, 1.0, 1.0)
    }
}

/// Dense per-tile subpixel residual displacement field `(dx_cfa, dy_cfa)` atop [`PlanarHomography`].
#[derive(Debug, Clone, PartialEq)]
pub struct TileFlowField {
    /// Full-resolution CFA width.
    pub cfa_width: u32,
    /// Full-resolution CFA height.
    pub cfa_height: u32,
    /// Tile edge length in `L0` superblocks (`16` or `8`).
    pub tile_quad_dim: usize,
    /// Superblock edge length in CFA pixels (`2` for Bayer, `3` for X-Trans).
    pub superblock_dim: usize,
    /// Horizontal tile count.
    pub grid_cols: usize,
    /// Vertical tile count.
    pub grid_rows: usize,
    /// Row-major residual X shifts in CFA pixels.
    pub residual_dx_cfa: Vec<f32>,
    /// Row-major residual Y shifts in CFA pixels.
    pub residual_dy_cfa: Vec<f32>,
}

impl TileFlowField {
    /// Zero residual flow field of `(cfa_width, cfa_height)` (`2×2` Bayer superblocks).
    #[must_use]
    pub const fn zero(cfa_width: u32, cfa_height: u32) -> Self {
        Self::zero_for_superblock(cfa_width, cfa_height, BAYER_BURST_SUPERBLOCK_DIM)
    }

    /// Zero residual flow field of `(cfa_width, cfa_height)` with explicit `superblock_dim`.
    #[must_use]
    pub const fn zero_for_superblock(
        cfa_width: u32,
        cfa_height: u32,
        superblock_dim: usize,
    ) -> Self {
        Self {
            cfa_width,
            cfa_height,
            tile_quad_dim: TILE_FLOW_QUAD_DIM,
            superblock_dim,
            grid_cols: 0,
            grid_rows: 0,
            residual_dx_cfa: Vec::new(),
            residual_dy_cfa: Vec::new(),
        }
    }

    /// Bilinearly samples the residual `(dx_cfa, dy_cfa)` at `(x_cfa, y_cfa)`.
    #[must_use]
    pub fn sample_residual_cfa(&self, x_cfa: f32, y_cfa: f32) -> (f32, f32) {
        if self.grid_cols == 0 || self.grid_rows == 0 || self.residual_dx_cfa.is_empty() {
            return (0.0, 0.0);
        }
        let sb = self.superblock_dim.max(1);
        let step = usize_to_f32((self.tile_quad_dim / 2).max(1) * sb);
        let first = usize_to_f32((self.tile_quad_dim / 2) * sb);
        let gx = ((x_cfa - first) / step).clamp(0.0, usize_to_f32(self.grid_cols - 1));
        let gy = ((y_cfa - first) / step).clamp(0.0, usize_to_f32(self.grid_rows - 1));
        let (c0, r0) = (
            f32_floor_usize(gx).min(self.grid_cols - 1),
            f32_floor_usize(gy).min(self.grid_rows - 1),
        );
        let (c1, r1) = (
            (c0 + 1).min(self.grid_cols - 1),
            (r0 + 1).min(self.grid_rows - 1),
        );
        let (wx, wy) = (gx - usize_to_f32(c0), gy - usize_to_f32(r0));
        let bl = |b: &[f32]| {
            let t = b[r0 * self.grid_cols + c0] * (1.0 - wx) + b[r0 * self.grid_cols + c1] * wx;
            let bt = b[r1 * self.grid_cols + c0] * (1.0 - wx) + b[r1 * self.grid_cols + c1] * wx;
            t + (bt - t) * wy
        };
        (bl(&self.residual_dx_cfa), bl(&self.residual_dy_cfa))
    }
}

fn search_patch_8(
    rl: &CfaPyramidLevel,
    tl: &CfaPyramidLevel,
    (rx, ry): (isize, isize),
    (gx, gy): (isize, isize),
) -> (isize, isize) {
    let base = rl.extract_patch_8x8_simd(rx - 4, ry - 4);
    let (mut best_s, mut best) = (f32::INFINITY, (gx, gy));
    for dy in -TILE_FLOW_SEARCH_RADIUS..=TILE_FLOW_SEARCH_RADIUS {
        for dx in -TILE_FLOW_SEARCH_RADIUS..=TILE_FLOW_SEARCH_RADIUS {
            let (tx, ty) = (gx + dx as isize, gy + dy as isize);
            let cand = tl.extract_patch_8x8_simd(tx - 4, ty - 4);
            let sad: f32 = (0..8)
                .fold(f32x8::ZERO, |a, r| a + (base[r] - cand[r]).abs())
                .reduce_add();
            if sad < best_s {
                (best_s, best) = (sad, (tx, ty));
            }
        }
    }
    best
}

fn ssd8(a: &[f32x8; 8], b: &[f32x8; 8]) -> f32 {
    (0..8)
        .fold(f32x8::ZERO, |s, r| {
            let d = a[r] - b[r];
            s + d * d
        })
        .reduce_add()
}

fn ssd16(a: &[[f32x8; 2]; 16], b: &[[f32x8; 2]; 16]) -> f32 {
    (0..16)
        .fold(f32x8::ZERO, |s, r| {
            let (d0, d1) = (a[r][0] - b[r][0], a[r][1] - b[r][1]);
            s + d0 * d0 + d1 * d1
        })
        .reduce_add()
}

fn coarse_tile_flow(
    rp: &CfaLumaPyramid,
    tp: &CfaLumaPyramid,
    (cx0, cy0): (usize, usize),
    init: (f32, f32),
) -> (f32, f32) {
    let (mut fc, mut fr) = init;
    let nl = rp.levels.len().min(tp.levels.len());
    if nl >= 3 {
        let (rx2, ry2) = ((cx0 / 4).cast_signed(), (cy0 / 4).cast_signed());
        let g2 = (
            f32_round_isize((usize_to_f32(cx0) + fc) * 0.25),
            f32_round_isize((usize_to_f32(cy0) + fr) * 0.25),
        );
        let base = rp.levels[2].extract_patch_4x4_simd(rx2 - 2, ry2 - 2);
        let (mut bs, mut b2) = (f32::INFINITY, g2);
        for dy in -TILE_FLOW_SEARCH_RADIUS..=TILE_FLOW_SEARCH_RADIUS {
            for dx in -TILE_FLOW_SEARCH_RADIUS..=TILE_FLOW_SEARCH_RADIUS {
                let (tx, ty) = (g2.0 + dx as isize, g2.1 + dy as isize);
                let c = tp.levels[2].extract_patch_4x4_simd(tx - 2, ty - 2);
                let s = ((base[0] - c[0]).abs() + (base[1] - c[1]).abs()).reduce_add();
                if s < bs {
                    (bs, b2) = (s, (tx, ty));
                }
            }
        }
        (fc, fr) = (
            isize_to_f32((b2.0 - rx2) * 4),
            isize_to_f32((b2.1 - ry2) * 4),
        );
    }
    if nl >= 2 {
        let r1 = ((cx0 / 2).cast_signed(), (cy0 / 2).cast_signed());
        let g1 = (
            f32_round_isize(f32::midpoint(usize_to_f32(cx0), fc)),
            f32_round_isize(f32::midpoint(usize_to_f32(cy0), fr)),
        );
        let b1 = search_patch_8(&rp.levels[1], &tp.levels[1], r1, g1);
        (fc, fr) = (
            isize_to_f32((b1.0 - r1.0) * 2),
            isize_to_f32((b1.1 - r1.1) * 2),
        );
    }
    (fc, fr)
}

fn refine_tile_compact_8(
    rl0: &CfaPyramidLevel,
    tl0: &CfaPyramidLevel,
    r0: (isize, isize),
    g0: (isize, isize),
    half: isize,
) -> (isize, isize, f32, f32, f32) {
    let b8 = rl0.extract_patch_8x8_simd(r0.0 - half, r0.1 - half);
    let (sm, sq) = b8
        .iter()
        .fold((f32x8::ZERO, f32x8::ZERO), |(a, q), &r| (a + r, q + r * r));
    let mn = sm.reduce_add() / 64.0;
    let bt = search_patch_8(rl0, tl0, r0, g0);
    let at = |ox: isize, oy: isize| {
        ssd8(
            &b8,
            &tl0.extract_patch_8x8_simd(bt.0 - half + ox, bt.1 - half + oy),
        )
    };
    let e0 = at(0, 0);
    (
        bt.0,
        bt.1,
        parabolic_subpixel_offset(at(-1, 0), e0, at(1, 0)),
        parabolic_subpixel_offset(at(0, -1), e0, at(0, 1)),
        (sq.reduce_add() / 64.0 - mn * mn).max(0.0),
    )
}

fn refine_tile(
    rp: &CfaLumaPyramid,
    tp: &CfaLumaPyramid,
    gh: &PlanarHomography,
    (cx0, cy0): (usize, usize),
    tdim: usize,
) -> (f32, f32) {
    let sb = usize_to_f32(rp.superblock_dim.max(1));
    let inv_sb = 1.0 / sb;
    let (xc, yc) = (sb * usize_to_f32(cx0), sb * usize_to_f32(cy0));
    let (pc, pr) = gh.project_cfa(xc, yc);
    let (bc0, br0) = ((pc - xc) * inv_sb, (pr - yc) * inv_sb);
    let (fc, fr) = coarse_tile_flow(rp, tp, (cx0, cy0), (bc0, br0));
    let (rl0, tl0) = (&rp.levels[0], &tp.levels[0]);
    let (half, r0) = (
        (tdim / 2).cast_signed(),
        (cx0.cast_signed(), cy0.cast_signed()),
    );
    let g0 = (
        f32_round_isize(usize_to_f32(cx0) + fc),
        f32_round_isize(usize_to_f32(cy0) + fr),
    );
    let (wc, wr, sx, sy, var) = if tdim >= TILE_FLOW_QUAD_DIM {
        let b16 = rl0.extract_patch_16x16_simd(r0.0 - half, r0.1 - half);
        let (sm, sq) = b16.iter().fold((f32x8::ZERO, f32x8::ZERO), |(a, q), r| {
            (a + r[0] + r[1], q + r[0] * r[0] + r[1] * r[1])
        });
        let mn = sm.reduce_add() / 256.0;
        let (mut ms, mut win) = (f32::INFINITY, g0);
        for dy in -TILE_FLOW_SEARCH_RADIUS..=TILE_FLOW_SEARCH_RADIUS {
            for dx in -TILE_FLOW_SEARCH_RADIUS..=TILE_FLOW_SEARCH_RADIUS {
                let (tx, ty) = (g0.0 + dx as isize, g0.1 + dy as isize);
                let c = tl0.extract_patch_16x16_simd(tx - half, ty - half);
                let sad = (0..16)
                    .fold(f32x8::ZERO, |a, r| {
                        a + (b16[r][0] - c[r][0]).abs() + (b16[r][1] - c[r][1]).abs()
                    })
                    .reduce_add();
                if sad < ms {
                    (ms, win) = (sad, (tx, ty));
                }
            }
        }
        let at = |ox: isize, oy: isize| {
            ssd16(
                &b16,
                &tl0.extract_patch_16x16_simd(win.0 - half + ox, win.1 - half + oy),
            )
        };
        let e0 = at(0, 0);
        (
            win.0,
            win.1,
            parabolic_subpixel_offset(at(-1, 0), e0, at(1, 0)),
            parabolic_subpixel_offset(at(0, -1), e0, at(0, 1)),
            (sq.reduce_add() / 256.0 - mn * mn).max(0.0),
        )
    } else {
        refine_tile_compact_8(rl0, tl0, r0, g0, half)
    };
    if var < TILE_FLOW_MIN_TILE_VARIANCE {
        return (0.0, 0.0);
    }
    let cc = (sb * ((isize_to_f32(wc - r0.0) + sx) - bc0)).clamp(
        -TILE_FLOW_MAX_RESIDUAL_CFA_PX,
        TILE_FLOW_MAX_RESIDUAL_CFA_PX,
    );
    let cr = (sb * ((isize_to_f32(wr - r0.1) + sy) - br0)).clamp(
        -TILE_FLOW_MAX_RESIDUAL_CFA_PX,
        TILE_FLOW_MAX_RESIDUAL_CFA_PX,
    );
    let eval_sad = |(dc, dr): (f32, f32)| -> f32 {
        (0..tdim.cast_signed())
            .flat_map(|ry| {
                (0..tdim.cast_signed()).map(move |rx| (r0.0 - half + rx, r0.1 - half + ry))
            })
            .map(|(qx, qy)| {
                let (px, py) = gh.project_cfa(sb * isize_to_f32(qx), sb * isize_to_f32(qy));
                (rl0.sample_clamped(qx, qy)
                    - tl0.sample_bilinear((px + dc) * inv_sb, (py + dr) * inv_sb))
                .abs()
            })
            .sum()
    };
    if eval_sad((cc, cr)) < TILE_FLOW_IMPROVEMENT_RATIO * eval_sad((0.0, 0.0)) {
        (cc, cr)
    } else {
        (0.0, 0.0)
    }
}

pub(crate) fn median_3x3(field: &[f32], cols: usize, rows: usize) -> Vec<f32> {
    if cols <= 2 || rows <= 2 {
        return field.to_vec();
    }
    let mut out = vec![0.0_f32; cols * rows];
    for r in 0..rows {
        for c in 0..cols {
            let mut w = [0.0_f32; 9];
            for k in 0..9_isize {
                let nr = r.checked_add_signed(k / 3 - 1).unwrap_or(0).min(rows - 1);
                let nc = c.checked_add_signed(k % 3 - 1).unwrap_or(0).min(cols - 1);
                w[k.cast_unsigned()] = field[nr * cols + nc];
            }
            w.sort_by(f32::total_cmp);
            out[r * cols + c] = w[4];
        }
    }
    out
}

/// Refines dense subpixel tile optical flow (`L2 -> L0`) atop `global_h`.
#[must_use]
pub fn refine_dense_tile_flow(
    ref_pyr: &CfaLumaPyramid,
    tgt_pyr: &CfaLumaPyramid,
    global_h: &PlanarHomography,
) -> TileFlowField {
    let sb = ref_pyr.superblock_dim.max(1);
    if ref_pyr.levels.is_empty() || tgt_pyr.levels.is_empty() {
        return TileFlowField::zero_for_superblock(ref_pyr.cfa_width, ref_pyr.cfa_height, sb);
    }
    let (w0, h0) = (ref_pyr.levels[0].width, ref_pyr.levels[0].height);
    let tdim = if w0.min(h0) < 32 {
        TILE_FLOW_COMPACT_QUAD_DIM
    } else {
        TILE_FLOW_QUAD_DIM
    };
    if w0 < tdim || h0 < tdim {
        return TileFlowField::zero_for_superblock(ref_pyr.cfa_width, ref_pyr.cfa_height, sb);
    }
    let half = tdim / 2;
    let stride = half.max(1);
    let (gc, gr) = (((w0 - tdim) / stride) + 1, ((h0 - tdim) / stride) + 1);
    let mut pairs = vec![(0.0_f32, 0.0_f32); gc * gr];
    let run = |(tr, row): (usize, &mut [(f32, f32)])| {
        let cy = (tr * stride + half).min(h0 - half);
        for (tc, s) in row.iter_mut().enumerate() {
            *s = refine_tile(
                ref_pyr,
                tgt_pyr,
                global_h,
                ((tc * stride + half).min(w0 - half), cy),
                tdim,
            );
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    pairs.par_chunks_exact_mut(gc).enumerate().for_each(run);
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    pairs.chunks_exact_mut(gc).enumerate().for_each(run);
    let dx: Vec<f32> = pairs.iter().map(|p| p.0).collect();
    let dy: Vec<f32> = pairs.iter().map(|p| p.1).collect();
    TileFlowField {
        cfa_width: ref_pyr.cfa_width,
        cfa_height: ref_pyr.cfa_height,
        tile_quad_dim: tdim,
        superblock_dim: sb,
        grid_cols: gc,
        grid_rows: gr,
        residual_dx_cfa: median_3x3(&dx, gc, gr),
        residual_dy_cfa: median_3x3(&dy, gc, gr),
    }
}

/// Combined global [`PlanarHomography`] + dense [`TileFlowField`] burst alignment warp.
#[derive(Debug, Clone, PartialEq)]
pub struct BurstAlignmentWarp {
    /// Global 8-DOF homography / 6-DOF affine / 2-DOF translation.
    pub homography: PlanarHomography,
    /// Dense local non-rigid residual tile flow.
    pub tile_flow: TileFlowField,
}

impl BurstAlignmentWarp {
    /// Exact identity warp for `(cfa_width, cfa_height)`.
    #[must_use]
    pub const fn identity(cfa_width: u32, cfa_height: u32) -> Self {
        Self {
            homography: PlanarHomography::IDENTITY,
            tile_flow: TileFlowField::zero(cfa_width, cfa_height),
        }
    }

    /// Returns `true` when both homography and tile flow are identically zero.
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.homography.kind == AlignmentModelKind::Identity
            && self.tile_flow.residual_dx_cfa.iter().all(|&v| v == 0.0)
            && self.tile_flow.residual_dy_cfa.iter().all(|&v| v == 0.0)
    }

    /// Projects reference full-res CFA coordinate `(x_cfa, y_cfa)` into target CFA space.
    #[inline]
    #[must_use]
    pub fn warp_cfa(&self, x_cfa: f32, y_cfa: f32) -> (f32, f32) {
        let (hx, hy) = self.homography.project_cfa(x_cfa, y_cfa);
        let (rx, ry) = self.tile_flow.sample_residual_cfa(x_cfa, y_cfa);
        (hx + rx, hy + ry)
    }
}

/// Estimates [`BurstAlignmentWarp`] aligning `target_pyramid` onto `reference_pyramid`.
#[must_use]
pub fn align_linear_cfa_pyramids(
    reference_pyramid: &CfaLumaPyramid,
    target_pyramid: &CfaLumaPyramid,
) -> BurstAlignmentWarp {
    let homography = estimate_ransac_homography(reference_pyramid, target_pyramid);
    let tile_flow = refine_dense_tile_flow(reference_pyramid, target_pyramid, &homography);
    BurstAlignmentWarp {
        homography,
        tile_flow,
    }
}

/// Integer pixel displacement between two aligned frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AlignmentOffset {
    /// Horizontal shift in pixels.
    pub dx: i32,
    /// Vertical shift in pixels.
    pub dy: i32,
}

impl AlignmentOffset {
    /// Zero shift `(0, 0)`.
    pub const ZERO: Self = Self { dx: 0, dy: 0 };
}

fn best_sad_offset<F: Fn(i32, i32) -> u64 + Sync>(step: i32, sad_fn: F) -> AlignmentOffset {
    let base = sad_fn(0, 0);
    if base == 0 {
        return AlignmentOffset::ZERO;
    }
    let steps: Vec<i32> = (-SEARCH_RANGE..=SEARCH_RANGE)
        .step_by(step.unsigned_abs() as usize)
        .collect();
    let row_best = |&dy: &i32| {
        steps
            .iter()
            .fold((AlignmentOffset::ZERO, u64::MAX), |(bo, bs), &dx| {
                let s = sad_fn(dx, dy);
                if s < bs {
                    (AlignmentOffset { dx, dy }, s)
                } else {
                    (bo, bs)
                }
            })
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    let (win, ws) = steps
        .par_iter()
        .map(row_best)
        .min_by_key(|x| x.1)
        .unwrap_or((AlignmentOffset::ZERO, u64::MAX));
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    let (win, ws) = steps
        .iter()
        .map(row_best)
        .min_by_key(|x| x.1)
        .unwrap_or((AlignmentOffset::ZERO, u64::MAX));
    if ws < base {
        win
    } else {
        AlignmentOffset::ZERO
    }
}

/// Fast `wide::i32x8` SIMD green-channel SAD block-matching alignment for `RGB8` or `RGBA8` frames.
#[must_use]
pub fn calculate_alignment(base: &[u8], target: &[u8], width: u32, height: u32) -> AlignmentOffset {
    let (w, h) = (width as usize, height as usize);
    let Some(px) = w.checked_mul(h) else {
        return AlignmentOffset::ZERO;
    };
    if w < 160 || h < 160 {
        return AlignmentOffset::ZERO;
    }
    let bpp = if base.len() >= px * 4 && target.len() >= px * 4 {
        4
    } else if base.len() >= px * 3 && target.len() >= px * 3 {
        3
    } else {
        return AlignmentOffset::ZERO;
    };
    let (ox, oy) = (w / 2, h / 2);
    best_sad_offset(1, |dx, dy| {
        let (Some(tx), Some(ty)) = (
            ox.checked_add_signed(dx as isize),
            oy.checked_add_signed(dy as isize),
        ) else {
            return u64::MAX;
        };
        let mut acc = i32x8::ZERO;
        for r in 0..BLOCK_SIZE {
            let (bs, ts) = (((oy + r) * w + ox) * bpp, ((ty + r) * w + tx) * bpp);
            for c in 0..8 {
                let bv = i32x8::from(std::array::from_fn(|l| {
                    i32::from(base[bs + (c * 8 + l) * bpp + 1])
                }));
                let tv = i32x8::from(std::array::from_fn(|l| {
                    i32::from(target[ts + (c * 8 + l) * bpp + 1])
                }));
                acc += (bv - tv).abs();
            }
        }
        u64::try_from(acc.reduce_add()).unwrap_or(u64::MAX)
    })
}

/// Fast `wide::i32x8` SIMD `2×2`-phase-locked SAD block-matching alignment for 16-bit Bayer frames.
#[must_use]
pub fn calculate_bayer_alignment(
    base: &[u16],
    target: &[u16],
    width: u32,
    height: u32,
) -> AlignmentOffset {
    let (w, h) = (width as usize, height as usize);
    let Some(px) = w.checked_mul(h) else {
        return AlignmentOffset::ZERO;
    };
    if w < 160 || h < 160 || base.len() < px || target.len() < px {
        return AlignmentOffset::ZERO;
    }
    let (ox, oy) = ((w / 2) & !1, (h / 2) & !1);
    best_sad_offset(2, |dx, dy| {
        let (Some(tx), Some(ty)) = (
            ox.checked_add_signed(dx as isize),
            oy.checked_add_signed(dy as isize),
        ) else {
            return u64::MAX;
        };
        let mut acc = i32x8::ZERO;
        for r in 0..32 {
            let (bs, ts) = ((oy + r * 2) * w + ox, (ty + r * 2) * w + tx);
            for c in 0..4 {
                let bv = i32x8::from(std::array::from_fn(|l| {
                    i32::from(base[bs + (c * 8 + l) * 2])
                }));
                let tv = i32x8::from(std::array::from_fn(|l| {
                    i32::from(target[ts + (c * 8 + l) * 2])
                }));
                acc += (bv - tv).abs();
            }
        }
        u64::try_from(acc.reduce_add()).unwrap_or(u64::MAX)
    })
}
