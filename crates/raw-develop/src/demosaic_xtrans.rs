//! Deterministic `wide::f32x8` SIMD + Rayon CPU reference implementation of
//! `demosaic_xtrans.tmpl.wgsl`: Fujifilm X-Trans `6×6` CFA directional homogeneity-guided green
//! interpolation (`0°`, `90°`, `+45°`, `-45°`), edge-aware `5×5` color-difference (`R - G`,
//! `B - G`) reconstruction, and `3×3` rank-order chroma-median false-color suppression.

use dng_io::{CfaColor, DngNoiseModel, XTransCfaPattern};
#[cfg(feature = "gpu")]
use gpu_compute::layout::ShaderType;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use crate::{
    RawDevelopError,
    constants::{
        HOT_PIXEL_DEFAULT_NOISE_A, HOT_PIXEL_DEFAULT_NOISE_B, XTRANS_CARDINAL_STEP_SCALE,
        XTRANS_CENTER_LINE_WEIGHT, XTRANS_CHROMA_EDGE_EPS, XTRANS_DIAGONAL_STEP_SCALE,
        XTRANS_DIR_COST_EPS, XTRANS_SIDE_LINE_WEIGHT, XTRANS_WEIGHT_DENOM_EPS,
    },
    false_color::suppress_false_color_and_specular_cpu,
    prepare_hlrecon::hot_pixel::filter_hot_pixels_xtrans,
};

const INV_THREE: f32 = 1.0 / 3.0;
const DIR_COUNT: usize = 4;
const LINE_WINDOW_LEN: usize = 5;
const LINE_WINDOW_RADIUS: isize = 2;
const CHROMA_WINDOW_RADIUS: isize = 2;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PARALLEL_PIXELS: usize = 4_096;

/// Four directional axes `(ux, uy, px, py, step_scale)` for X-Trans green reconstruction:
/// Horizontal (`0°`), Vertical (`90°`), Diagonal `+45°` (`NW-SE`), Diagonal `-45°` (`SW-NE`).
const XTRANS_DIRS: [(isize, isize, isize, isize, f32); DIR_COUNT] = [
    (1, 0, 0, 1, XTRANS_CARDINAL_STEP_SCALE),
    (0, 1, 1, 0, XTRANS_CARDINAL_STEP_SCALE),
    (1, 1, -1, 1, XTRANS_DIAGONAL_STEP_SCALE),
    (1, -1, 1, 1, XTRANS_DIAGONAL_STEP_SCALE),
];

/// 48-byte uniform buffer matching `struct DemosaicXTransUniforms` in `demosaic_xtrans.tmpl.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "gpu", derive(bytemuck::Pod, bytemuck::Zeroable, ShaderType))]
pub struct DemosaicXTransUniforms {
    /// `[width, height, false_color_enabled, hot_pixel_enabled]`.
    pub dims_and_flags: [u32; 4],
    /// Packed `36 × 2`-bit X-Trans CFA pattern `[word0, word1, word2, dpc_scale_bits]`.
    pub packed_cfa: [u32; 4],
    /// `[noise_a, noise_b, hot_noise_a, hot_noise_b]`.
    pub noise_params: [f32; 4],
}

/// Configuration for GPU (`demosaic_xtrans.tmpl.wgsl`) and CPU (`cpu_xtrans_demosaic_f32`)
/// Fujifilm X-Trans `6×6` CFA directional demosaicing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DemosaicXTransConfig {
    /// Mosaic width in pixels.
    pub width: u32,
    /// Mosaic height in pixels.
    pub height: u32,
    /// Active `6×6` X-Trans CFA pattern.
    pub cfa: XTransCfaPattern,
    /// Poisson shot-noise variance slope `a` for Pass-3 false-color deadband gating.
    pub noise_a: f32,
    /// Gaussian read-noise variance intercept `b` for Pass-3 false-color deadband gating.
    pub noise_b: f32,
    /// Defective-pixel sensitivity threshold (`0.0` disables; `0.1` default `1.0×` scale).
    pub dpc_threshold: f32,
    /// Enables Pass-3 `3×3` rank-order chroma-median false-color & clipped-specular suppression.
    pub false_color_suppression: bool,
}

impl DemosaicXTransConfig {
    /// Creates a clean base-ISO [`DemosaicXTransConfig`] with false-color suppression enabled.
    #[must_use]
    pub const fn new(width: u32, height: u32, cfa: XTransCfaPattern) -> Self {
        Self {
            width,
            height,
            cfa,
            noise_a: 0.0,
            noise_b: 0.0,
            dpc_threshold: crate::constants::DEFAULT_RAW_DPC_THRESHOLD,
            false_color_suppression: true,
        }
    }

    /// Builds [`DemosaicXTransConfig`] from sensor dimensions, [`XTransCfaPattern`], ISO, and
    /// optional calibrated [`DngNoiseModel`].
    #[must_use]
    pub fn from_sensor_and_noise(
        width: u32,
        height: u32,
        cfa: XTransCfaPattern,
        iso: u32,
        dng_noise: Option<DngNoiseModel>,
    ) -> Self {
        let nm = dng_noise.unwrap_or_else(|| DngNoiseModel::from_iso(iso));
        Self {
            width,
            height,
            cfa,
            noise_a: nm.noise_a,
            noise_b: nm.noise_b,
            dpc_threshold: crate::constants::DEFAULT_RAW_DPC_THRESHOLD,
            false_color_suppression: true,
        }
    }

    /// Packs [`DemosaicXTransUniforms`] for `demosaic_xtrans.tmpl.wgsl`.
    #[must_use]
    pub const fn to_gpu_uniforms(&self) -> DemosaicXTransUniforms {
        const MAX_SAFE_RAW_A: f32 = 0.25;
        const MAX_SAFE_RAW_B: f32 = 0.05;
        let [w0, w1, w2] = self.cfa.pack_u32_words();
        let valid_a = self.noise_a.is_finite() && self.noise_a > 0.0;
        let valid_b = self.noise_b.is_finite() && self.noise_b > 0.0;
        let (hot_a, hot_b) = if !valid_a && !valid_b {
            (HOT_PIXEL_DEFAULT_NOISE_A, HOT_PIXEL_DEFAULT_NOISE_B)
        } else {
            let ca = if valid_a {
                self.noise_a.min(MAX_SAFE_RAW_A)
            } else {
                0.0
            };
            let cb = if valid_b {
                self.noise_b.min(MAX_SAFE_RAW_B)
            } else {
                0.0
            };
            (ca, cb)
        };
        let (hot_enabled, dpc_scale) =
            crate::constants::resolve_dpc_hot_pixel_scale(self.dpc_threshold);
        DemosaicXTransUniforms {
            dims_and_flags: [
                self.width,
                self.height,
                self.false_color_suppression as u32,
                hot_enabled as u32,
            ],
            packed_cfa: [w0, w1, w2, dpc_scale.to_bits()],
            noise_params: [self.noise_a, self.noise_b, hot_a, hot_b],
        }
    }
}

#[inline]
fn clamp_isize(coord: isize, limit: usize) -> usize {
    if coord <= 0 {
        0
    } else {
        usize::try_from(coord).unwrap_or(0).min(limit - 1)
    }
}

#[inline]
fn color_at_usize(cfa: XTransCfaPattern, y: usize, x: usize) -> CfaColor {
    let row = u32::try_from(y).unwrap_or(u32::MAX);
    let col = u32::try_from(x).unwrap_or(u32::MAX);
    cfa.color_at(row, col)
}

#[inline]
fn eval_direction_green_and_cost(
    raw: &[f32],
    (w, h): (usize, usize),
    cfa: XTransCfaPattern,
    (cx, cy): (isize, isize),
    (ux, uy, px, py, step_scale): (isize, isize, isize, isize, f32),
) -> (f32, f32) {
    let xm2 = clamp_isize(cx - 2 * ux, w);
    let ym2 = clamp_isize(cy - 2 * uy, h);
    let xm1 = clamp_isize(cx - ux, w);
    let ym1 = clamp_isize(cy - uy, h);
    let xp1 = clamp_isize(cx + ux, w);
    let yp1 = clamp_isize(cy + uy, h);
    let xp2 = clamp_isize(cx + 2 * ux, w);
    let yp2 = clamp_isize(cy + 2 * uy, h);

    let is_green_neg2 = color_at_usize(cfa, ym2, xm2) == CfaColor::Green;
    let is_green_neg1 = color_at_usize(cfa, ym1, xm1) == CfaColor::Green;
    let is_green_pos1 = color_at_usize(cfa, yp1, xp1) == CfaColor::Green;
    let is_green_pos2 = color_at_usize(cfa, yp2, xp2) == CfaColor::Green;

    let vm2 = raw[ym2 * w + xm2];
    let vm1 = raw[ym1 * w + xm1];
    let vp1 = raw[yp1 * w + xp1];
    let vp2 = raw[yp2 * w + xp2];

    let g_cand = if is_green_neg1 && is_green_pos1 {
        f32::midpoint(vm1, vp1)
    } else if is_green_neg1 && is_green_pos2 {
        (2.0 * vm1 + vp2) * INV_THREE
    } else if is_green_neg2 && is_green_pos1 {
        (vm2 + 2.0 * vp1) * INV_THREE
    } else {
        let mut num = 0.0_f32;
        let mut den = 0.0_f32;
        if is_green_neg2 {
            num += 0.5 * vm2;
            den += 0.5;
        }
        if is_green_neg1 {
            num += vm1;
            den += 1.0;
        }
        if is_green_pos1 {
            num += vp1;
            den += 1.0;
        }
        if is_green_pos2 {
            num += 0.5 * vp2;
            den += 0.5;
        }
        num / den.max(XTRANS_WEIGHT_DENOM_EPS)
    };

    let mut energy = 0.0_f32;
    let mut pair_w = 0.0_f32;
    for k in -1_isize..=1_isize {
        let line_w = if k == 0 {
            XTRANS_CENTER_LINE_WEIGHT
        } else {
            XTRANS_SIDE_LINE_WEIGHT
        };
        let bx = cx + k * px;
        let by = cy + k * py;
        let mut vals = [0.0_f32; LINE_WINDOW_LEN];
        let mut cols = [CfaColor::Green; LINE_WINDOW_LEN];
        for s in -LINE_WINDOW_RADIUS..=LINE_WINDOW_RADIUS {
            let nx = clamp_isize(bx + s * ux, w);
            let ny = clamp_isize(by + s * uy, h);
            let slot = usize::try_from(s + LINE_WINDOW_RADIUS).unwrap_or(0);
            vals[slot] = raw[ny * w + nx];
            cols[slot] = color_at_usize(cfa, ny, nx);
        }
        for i in 0..LINE_WINDOW_LEN {
            let j_end = LINE_WINDOW_LEN.min(i + 4);
            for j in (i + 1)..j_end {
                if cols[i] == cols[j] {
                    let ds = f32::from(u8::try_from(j - i).unwrap_or(1));
                    let diff = (vals[i] - vals[j]) / ds;
                    let pw = (line_w * step_scale) / ds;
                    energy += pw * diff * diff;
                    pair_w += pw;
                }
            }
        }
    }
    let cost = energy / pair_w.max(XTRANS_WEIGHT_DENOM_EPS);
    (g_cand, cost)
}

#[inline]
fn reconstruct_green_pixel(
    raw: &[f32],
    (w, h): (usize, usize),
    cfa: XTransCfaPattern,
    x: usize,
    y: usize,
) -> f32 {
    if color_at_usize(cfa, y, x) == CfaColor::Green {
        return raw[y * w + x];
    }
    let cx = isize::try_from(x).unwrap_or(0);
    let cy = isize::try_from(y).unwrap_or(0);
    let mut g_sum = 0.0_f32;
    let mut w_sum = 0.0_f32;
    for dir in XTRANS_DIRS {
        let (g_cand, cost) = eval_direction_green_and_cost(raw, (w, h), cfa, (cx, cy), dir);
        let inv = 1.0 / (XTRANS_DIR_COST_EPS + cost);
        let wt = inv * inv;
        g_sum += wt * g_cand;
        w_sum += wt;
    }
    g_sum / w_sum.max(XTRANS_WEIGHT_DENOM_EPS)
}

#[inline]
fn reconstruct_rgb_pixel(
    raw: &[f32],
    green: &[f32],
    (width, height): (usize, usize),
    cfa: XTransCfaPattern,
    col: usize,
    row: usize,
) -> [f32; 3] {
    let idx = row * width + col;
    let g0 = green[idx];
    let c0 = color_at_usize(cfa, row, col);
    let raw0 = raw[idx];
    let cx = isize::try_from(col).unwrap_or(0);
    let cy = isize::try_from(row).unwrap_or(0);

    let mut red_diff_sum = 0.0_f32;
    let mut red_weight_sum = 0.0_f32;
    let mut blue_diff_sum = 0.0_f32;
    let mut blue_weight_sum = 0.0_f32;
    for dy in -CHROMA_WINDOW_RADIUS..=CHROMA_WINDOW_RADIUS {
        for dx in -CHROMA_WINDOW_RADIUS..=CHROMA_WINDOW_RADIUS {
            if dx == 0 && dy == 0 {
                continue;
            }
            let nx = clamp_isize(cx + dx, width);
            let ny = clamp_isize(cy + dy, height);
            let ch = color_at_usize(cfa, ny, nx);
            if ch == CfaColor::Green {
                continue;
            }
            let d2 = f32::from(u8::try_from(dx * dx + dy * dy).unwrap_or(1));
            let n_idx = ny * width + nx;
            let gq = green[n_idx];
            let cd = raw[n_idx] - gq;
            let wt = 1.0 / (d2 * (XTRANS_CHROMA_EDGE_EPS + (g0 - gq).abs()));
            if ch == CfaColor::Red {
                red_diff_sum += wt * cd;
                red_weight_sum += wt;
            } else {
                blue_diff_sum += wt * cd;
                blue_weight_sum += wt;
            }
        }
    }

    let red = if c0 == CfaColor::Red {
        raw0
    } else if red_weight_sum > XTRANS_WEIGHT_DENOM_EPS {
        (g0 + red_diff_sum / red_weight_sum).max(0.0)
    } else {
        g0.max(0.0)
    };
    let blue = if c0 == CfaColor::Blue {
        raw0
    } else if blue_weight_sum > XTRANS_WEIGHT_DENOM_EPS {
        (g0 + blue_diff_sum / blue_weight_sum).max(0.0)
    } else {
        g0.max(0.0)
    };
    [red, g0, blue]
}

const SIMD_LANES: usize = 8;
const XTRANS_STRIDE: usize = 6;
const XTRANS_SIMD_SPAN: usize = SIMD_LANES * XTRANS_STRIDE;
const XTRANS_INTERIOR_PAD: usize = 3;

#[inline]
fn gather_stride6_simd(buf: &[f32], row_off: usize, x0: usize) -> f32x8 {
    f32x8::from(std::array::from_fn(|l| {
        buf[row_off + x0 + l * XTRANS_STRIDE]
    }))
}

const PAIR_STEP_F32: [f32; 4] = [0.0, 1.0, 2.0, 3.0];

#[inline]
const fn offset_d2_f32(dx: isize, dy: isize) -> f32 {
    match dx * dx + dy * dy {
        2 => 2.0,
        4 => 4.0,
        5 => 5.0,
        8 => 8.0,
        _ => 1.0,
    }
}

fn eval_direction_green_and_cost_simd8(
    raw: &[f32],
    (w, h): (usize, usize),
    cfa: XTransCfaPattern,
    (x0, y): (usize, usize),
    (ux, uy, px, py, step_scale): (isize, isize, isize, isize, f32),
) -> (f32x8, f32x8) {
    let ym2 = y.saturating_add_signed(-2 * uy).min(h - 1);
    let ym1 = y.saturating_add_signed(-uy).min(h - 1);
    let yp1 = y.saturating_add_signed(uy).min(h - 1);
    let yp2 = y.saturating_add_signed(2 * uy).min(h - 1);
    let xm2 = x0.saturating_add_signed(-2 * ux).min(w - 1);
    let xm1 = x0.saturating_add_signed(-ux).min(w - 1);
    let xp1 = x0.saturating_add_signed(ux).min(w - 1);
    let xp2 = x0.saturating_add_signed(2 * ux).min(w - 1);

    let is_green_neg2 = color_at_usize(cfa, ym2, xm2) == CfaColor::Green;
    let is_green_neg1 = color_at_usize(cfa, ym1, xm1) == CfaColor::Green;
    let is_green_pos1 = color_at_usize(cfa, yp1, xp1) == CfaColor::Green;
    let is_green_pos2 = color_at_usize(cfa, yp2, xp2) == CfaColor::Green;

    let vm2 = gather_stride6_simd(raw, ym2 * w, xm2);
    let vm1 = gather_stride6_simd(raw, ym1 * w, xm1);
    let vp1 = gather_stride6_simd(raw, yp1 * w, xp1);
    let vp2 = gather_stride6_simd(raw, yp2 * w, xp2);

    let g_cand = if is_green_neg1 && is_green_pos1 {
        (vm1 + vp1) * f32x8::splat(0.5)
    } else if is_green_neg1 && is_green_pos2 {
        (f32x8::splat(2.0) * vm1 + vp2) * f32x8::splat(INV_THREE)
    } else if is_green_neg2 && is_green_pos1 {
        (vm2 + f32x8::splat(2.0) * vp1) * f32x8::splat(INV_THREE)
    } else {
        let (mut num, mut den) = (f32x8::ZERO, 0.0_f32);
        if is_green_neg2 {
            num += f32x8::splat(0.5) * vm2;
            den += 0.5;
        }
        if is_green_neg1 {
            num += vm1;
            den += 1.0;
        }
        if is_green_pos1 {
            num += vp1;
            den += 1.0;
        }
        if is_green_pos2 {
            num += f32x8::splat(0.5) * vp2;
            den += 0.5;
        }
        num * f32x8::splat(1.0 / den.max(XTRANS_WEIGHT_DENOM_EPS))
    };

    let (mut energy, mut pair_w) = (f32x8::ZERO, 0.0_f32);
    for k in -1_isize..=1_isize {
        let line_w = if k == 0 {
            XTRANS_CENTER_LINE_WEIGHT
        } else {
            XTRANS_SIDE_LINE_WEIGHT
        };
        let mut vals = [f32x8::ZERO; LINE_WINDOW_LEN];
        let mut cols = [CfaColor::Green; LINE_WINDOW_LEN];
        for (slot, s) in (-LINE_WINDOW_RADIUS..=LINE_WINDOW_RADIUS).enumerate() {
            let nx = x0.saturating_add_signed(k * px + s * ux).min(w - 1);
            let ny = y.saturating_add_signed(k * py + s * uy).min(h - 1);
            vals[slot] = gather_stride6_simd(raw, ny * w, nx);
            cols[slot] = color_at_usize(cfa, ny, nx);
        }
        for i in 0..LINE_WINDOW_LEN {
            for j in (i + 1)..LINE_WINDOW_LEN.min(i + 4) {
                if cols[i] == cols[j] {
                    let ds = PAIR_STEP_F32[j - i];
                    let diff = (vals[i] - vals[j]) * f32x8::splat(1.0 / ds);
                    let pw = (line_w * step_scale) / ds;
                    energy += f32x8::splat(pw) * diff * diff;
                    pair_w += pw;
                }
            }
        }
    }
    let cost = energy * f32x8::splat(1.0 / pair_w.max(XTRANS_WEIGHT_DENOM_EPS));
    (g_cand, cost)
}

fn fill_green_row_simd(
    raw: &[f32],
    (w, h): (usize, usize),
    cfa: XTransCfaPattern,
    y: usize,
    row: &mut [f32],
) {
    let safe_end = w.saturating_sub(XTRANS_INTERIOR_PAD);
    let mut simd_end = XTRANS_INTERIOR_PAD;
    if safe_end >= XTRANS_INTERIOR_PAD + XTRANS_SIMD_SPAN {
        let blocks = (safe_end - XTRANS_INTERIOR_PAD) / XTRANS_SIMD_SPAN;
        simd_end = XTRANS_INTERIOR_PAD + blocks * XTRANS_SIMD_SPAN;
        let eps_v = f32x8::splat(XTRANS_DIR_COST_EPS);
        let den_v = f32x8::splat(XTRANS_WEIGHT_DENOM_EPS);
        for blk in 0..blocks {
            let base_x = XTRANS_INTERIOR_PAD + blk * XTRANS_SIMD_SPAN;
            for phase in 0..XTRANS_STRIDE {
                let x0 = base_x + phase;
                if color_at_usize(cfa, y, x0) == CfaColor::Green {
                    let gv = gather_stride6_simd(raw, y * w, x0).to_array();
                    for l in 0..SIMD_LANES {
                        row[x0 + l * XTRANS_STRIDE] = gv[l];
                    }
                    continue;
                }
                let (mut g_sum, mut w_sum) = (f32x8::ZERO, f32x8::ZERO);
                for dir in XTRANS_DIRS {
                    let (gc, cost) =
                        eval_direction_green_and_cost_simd8(raw, (w, h), cfa, (x0, y), dir);
                    let inv = f32x8::ONE / (eps_v + cost);
                    let wt = inv * inv;
                    g_sum += wt * gc;
                    w_sum += wt;
                }
                let res = (g_sum / w_sum.max(den_v)).to_array();
                for l in 0..SIMD_LANES {
                    row[x0 + l * XTRANS_STRIDE] = res[l];
                }
            }
        }
    }
    let pad_lim = XTRANS_INTERIOR_PAD.min(w);
    for (x, slot) in row.iter_mut().enumerate().take(pad_lim) {
        *slot = reconstruct_green_pixel(raw, (w, h), cfa, x, y);
    }
    for (x, slot) in row
        .iter_mut()
        .enumerate()
        .take(w)
        .skip(simd_end.max(pad_lim))
    {
        *slot = reconstruct_green_pixel(raw, (w, h), cfa, x, y);
    }
}

fn fill_rgb_row_simd(
    raw: &[f32],
    green: &[f32],
    (w, h): (usize, usize),
    cfa: XTransCfaPattern,
    y: usize,
    row: &mut [[f32; 3]],
) {
    let safe_end = w.saturating_sub(XTRANS_INTERIOR_PAD);
    let mut simd_end = XTRANS_INTERIOR_PAD;
    if safe_end >= XTRANS_INTERIOR_PAD + XTRANS_SIMD_SPAN {
        let blocks = (safe_end - XTRANS_INTERIOR_PAD) / XTRANS_SIMD_SPAN;
        simd_end = XTRANS_INTERIOR_PAD + blocks * XTRANS_SIMD_SPAN;
        let edge_eps = f32x8::splat(XTRANS_CHROMA_EDGE_EPS);
        let den_eps = f32x8::splat(XTRANS_WEIGHT_DENOM_EPS);
        for blk in 0..blocks {
            let base_x = XTRANS_INTERIOR_PAD + blk * XTRANS_SIMD_SPAN;
            for phase in 0..XTRANS_STRIDE {
                let x0 = base_x + phase;
                let c0 = color_at_usize(cfa, y, x0);
                let g0 = gather_stride6_simd(green, y * w, x0);
                let raw0 = gather_stride6_simd(raw, y * w, x0);
                let (mut r_sum, mut r_w) = (f32x8::ZERO, f32x8::ZERO);
                let (mut b_sum, mut b_w) = (f32x8::ZERO, f32x8::ZERO);
                for dy in -CHROMA_WINDOW_RADIUS..=CHROMA_WINDOW_RADIUS {
                    let ny = y.saturating_add_signed(dy).min(h - 1);
                    let row_off = ny * w;
                    for dx in -CHROMA_WINDOW_RADIUS..=CHROMA_WINDOW_RADIUS {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let nx = x0.saturating_add_signed(dx).min(w - 1);
                        let ch = color_at_usize(cfa, ny, nx);
                        if ch == CfaColor::Green {
                            continue;
                        }
                        let d2 = offset_d2_f32(dx, dy);
                        let gq = gather_stride6_simd(green, row_off, nx);
                        let cd = gather_stride6_simd(raw, row_off, nx) - gq;
                        let wt = f32x8::ONE / (f32x8::splat(d2) * (edge_eps + (g0 - gq).abs()));
                        if ch == CfaColor::Red {
                            r_sum += wt * cd;
                            r_w += wt;
                        } else {
                            b_sum += wt * cd;
                            b_w += wt;
                        }
                    }
                }
                let red = if c0 == CfaColor::Red {
                    raw0
                } else {
                    let ok = r_w.simd_gt(den_eps);
                    ok.bitselect(
                        (g0 + r_sum / r_w.max(den_eps)).max(f32x8::ZERO),
                        g0.max(f32x8::ZERO),
                    )
                };
                let blue = if c0 == CfaColor::Blue {
                    raw0
                } else {
                    let ok = b_w.simd_gt(den_eps);
                    ok.bitselect(
                        (g0 + b_sum / b_w.max(den_eps)).max(f32x8::ZERO),
                        g0.max(f32x8::ZERO),
                    )
                };
                let (ra, ga, ba) = (red.to_array(), g0.to_array(), blue.to_array());
                for l in 0..SIMD_LANES {
                    row[x0 + l * XTRANS_STRIDE] = [ra[l], ga[l], ba[l]];
                }
            }
        }
    }
    let pad_lim = XTRANS_INTERIOR_PAD.min(w);
    for (x, slot) in row.iter_mut().enumerate().take(pad_lim) {
        *slot = reconstruct_rgb_pixel(raw, green, (w, h), cfa, x, y);
    }
    for (x, slot) in row
        .iter_mut()
        .enumerate()
        .take(w)
        .skip(simd_end.max(pad_lim))
    {
        *slot = reconstruct_rgb_pixel(raw, green, (w, h), cfa, x, y);
    }
}

/// Demosaics an unbounded scene-linear Fujifilm X-Trans `6×6` CFA `f32` plane into linear `[R, G, B]`
/// using directional homogeneity-guided green interpolation, edge-aware `5×5` color-difference
/// reconstruction, and optional `3×3` rank-order false-color suppression (matching
/// `demosaic_xtrans.tmpl.wgsl` 1:1).
///
/// # Errors
///
/// Returns [`RawDevelopError`] if dimensions are zero, overflow, or `cfa_f32` is shorter than
/// `width * height`.
pub fn cpu_xtrans_demosaic_f32(
    cfa_f32: &[f32],
    cfg: &DemosaicXTransConfig,
) -> Result<Vec<[f32; 3]>, RawDevelopError> {
    let (w, h) = (cfg.width as usize, cfg.height as usize);
    let count = w.checked_mul(h).filter(|&n| n > 0).ok_or_else(|| {
        RawDevelopError::InvalidDimensions(format!(
            "X-Trans mosaic dimensions {}x{} must be positive",
            cfg.width, cfg.height
        ))
    })?;
    if cfa_f32.len() < count {
        return Err(RawDevelopError::BufferTooShort {
            actual: cfa_f32.len(),
            expected: count,
        });
    }
    let raw_in = &cfa_f32[..count];
    let cfa = cfg.cfa;
    let (hot_enabled, dpc_scale) = crate::constants::resolve_dpc_hot_pixel_scale(cfg.dpc_threshold);
    let cleaned_raw = hot_enabled.then(|| {
        filter_hot_pixels_xtrans(raw_in, (w, h), cfa, (cfg.noise_a, cfg.noise_b), dpc_scale)
    });
    let raw = cleaned_raw.as_deref().unwrap_or(raw_in);

    let mut green = vec![0.0_f32; count];
    let fill_green_row = |(y, row): (usize, &mut [f32])| {
        fill_green_row_simd(raw, (w, h), cfa, y, row);
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if count >= MIN_PARALLEL_PIXELS {
        green
            .par_chunks_exact_mut(w)
            .enumerate()
            .for_each(fill_green_row);
    } else {
        green
            .chunks_exact_mut(w)
            .enumerate()
            .for_each(fill_green_row);
    }
    #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
    green
        .chunks_exact_mut(w)
        .enumerate()
        .for_each(fill_green_row);

    let mut rgb = vec![[0.0_f32; 3]; count];
    let fill_rgb_row = |(y, row): (usize, &mut [[f32; 3]])| {
        fill_rgb_row_simd(raw, &green, (w, h), cfa, y, row);
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if count >= MIN_PARALLEL_PIXELS {
        rgb.par_chunks_exact_mut(w)
            .enumerate()
            .for_each(fill_rgb_row);
    } else {
        rgb.chunks_exact_mut(w).enumerate().for_each(fill_rgb_row);
    }
    #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
    rgb.chunks_exact_mut(w).enumerate().for_each(fill_rgb_row);

    if cfg.false_color_suppression {
        Ok(suppress_false_color_and_specular_cpu(
            &rgb,
            cfg.width,
            cfg.height,
            cfg.noise_a,
            cfg.noise_b,
        ))
    } else {
        Ok(rgb)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_W: u32 = 48;
    const TEST_H: u32 = 36;
    #[cfg(feature = "gpu")]
    const ODD_W: u32 = 37;
    #[cfg(feature = "gpu")]
    const ODD_H: u32 = 29;
    #[cfg(feature = "gpu")]
    const GPU_PARITY_LIMIT: f32 = 5.0e-4;
    const NEUTRAL_CHROMA_TOL: f32 = 1.0e-4;
    const MIN_GRATING_PSNR_GAIN_DB: f64 = 20.0;
    const MAX_GRATING_FALSE_COLOR: f64 = 1.0e-3;

    fn sample_xtrans(rgb: &[[f32; 3]], w: usize, h: usize, cfa: XTransCfaPattern) -> Vec<f32> {
        let mut out = Vec::with_capacity(w * h);
        for y in 0..h {
            let yu = u32::try_from(y).unwrap();
            for x in 0..w {
                let xu = u32::try_from(x).unwrap();
                let px = rgb[y * w + x];
                let val = match cfa.color_at(yu, xu) {
                    CfaColor::Red => px[0],
                    CfaColor::Green => px[1],
                    CfaColor::Blue => px[2],
                };
                out.push(val);
            }
        }
        out
    }

    fn naive_isotropic_xtrans(
        raw: &[f32],
        w: usize,
        h: usize,
        cfa: XTransCfaPattern,
    ) -> Vec<[f32; 3]> {
        let mut out = vec![[0.0_f32; 3]; w * h];
        for y in 0..h {
            let cy = isize::try_from(y).unwrap();
            for x in 0..w {
                let cx = isize::try_from(x).unwrap();
                let mut sums = [0.0_f32; 3];
                let mut wts = [0.0_f32; 3];
                for dy in -2_isize..=2_isize {
                    for dx in -2_isize..=2_isize {
                        let nx = clamp_isize(cx + dx, w);
                        let ny = clamp_isize(cy + dy, h);
                        let ch = usize::from(color_at_usize(cfa, ny, nx).dng_code());
                        let d2 = dx * dx + dy * dy;
                        let wt = if d2 == 0 {
                            100.0
                        } else {
                            1.0 / f32::from(u8::try_from(d2).unwrap())
                        };
                        sums[ch] += wt * raw[ny * w + nx];
                        wts[ch] += wt;
                    }
                }
                out[y * w + x] = std::array::from_fn(|c| sums[c] / wts[c].max(1.0e-6));
            }
        }
        out
    }

    fn interior_psnr_and_fc(
        gt: &[[f32; 3]],
        est: &[[f32; 3]],
        width: usize,
        height: usize,
    ) -> (f64, f64) {
        let mut mse = 0.0_f64;
        let mut fc = 0.0_f64;
        let mut count = 0_u32;
        for row in 6..(height - 6) {
            for col in 6..(width - 6) {
                let target = gt[row * width + col];
                let sample = est[row * width + col];
                for ch in 0..3 {
                    mse += f64::from(sample[ch] - target[ch]).powi(2);
                }
                let red_err = ((sample[0] - sample[1]) - (target[0] - target[1])).abs();
                let blue_err = ((sample[2] - sample[1]) - (target[2] - target[1])).abs();
                fc += f64::from(red_err.max(blue_err));
                count += 1;
            }
        }
        let denom = f64::from(count.max(1));
        let psnr = 10.0 * (1.0 / (mse / (3.0 * denom)).max(1.0e-12)).log10();
        (psnr, fc / denom)
    }

    #[test]
    fn directional_xtrans_beats_isotropic_on_cardinal_and_diagonal_gratings() {
        type GratingFn = fn(usize, usize, f32) -> f32;
        let (w, h) = (TEST_W as usize, TEST_H as usize);
        let cfa = XTransCfaPattern::FUJIFILM_DEFAULT;
        let tau = std::f32::consts::TAU;
        let gratings: [(&str, GratingFn); 4] = [
            ("horiz", |_, y, t| {
                0.5 + 0.35 * (t * f32::from(u16::try_from(y).unwrap()) / 4.0).sin()
            }),
            ("vert", |x, _, t| {
                0.5 + 0.35 * (t * f32::from(u16::try_from(x).unwrap()) / 4.0).sin()
            }),
            ("diag_p45", |x, y, t| {
                let d = f32::from(i16::try_from(x).unwrap() - i16::try_from(y).unwrap());
                0.5 + 0.35 * (t * d / 4.0).sin()
            }),
            ("diag_m45", |x, y, t| {
                let d = f32::from(u16::try_from(x + y).unwrap());
                0.5 + 0.35 * (t * d / 4.0).sin()
            }),
        ];
        for (name, f) in gratings {
            let gt: Vec<[f32; 3]> = (0..h)
                .flat_map(|y| (0..w).map(move |x| [f(x, y, tau); 3]))
                .collect();
            let raw = sample_xtrans(&gt, w, h, cfa);
            let naive = naive_isotropic_xtrans(&raw, w, h, cfa);
            let dir =
                cpu_xtrans_demosaic_f32(&raw, &DemosaicXTransConfig::new(TEST_W, TEST_H, cfa))
                    .expect("directional X-Trans");
            let (p_naive, fc_naive) = interior_psnr_and_fc(&gt, &naive, w, h);
            let (p_dir, fc_dir) = interior_psnr_and_fc(&gt, &dir, w, h);
            assert!(
                p_dir >= p_naive + MIN_GRATING_PSNR_GAIN_DB,
                "{name}: directional PSNR {p_dir:.2} dB did not beat naive {p_naive:.2} dB by {MIN_GRATING_PSNR_GAIN_DB} dB"
            );
            assert!(
                fc_dir < MAX_GRATING_FALSE_COLOR && fc_dir < fc_naive * 0.05,
                "{name}: directional false color {fc_dir:.5} too high (naive {fc_naive:.5})"
            );
        }
    }

    #[test]
    fn xtrans_neutral_ramp_and_saturated_patches_preserve_chroma_without_channel_swap() {
        let (w, h) = (TEST_W as usize, TEST_H as usize);
        let cfa = XTransCfaPattern::FUJIFILM_DEFAULT;
        let ramp_gt: Vec<[f32; 3]> = (0..h)
            .flat_map(|_| {
                (0..w).map(|x| {
                    let v = 0.05
                        + 0.85 * f32::from(u16::try_from(x).unwrap())
                            / f32::from(u16::try_from(w - 1).unwrap());
                    [v, v, v]
                })
            })
            .collect();
        let ramp_raw = sample_xtrans(&ramp_gt, w, h, cfa);
        let ramp_out =
            cpu_xtrans_demosaic_f32(&ramp_raw, &DemosaicXTransConfig::new(TEST_W, TEST_H, cfa))
                .expect("ramp X-Trans");
        for (y, row) in ramp_out.chunks_exact(w).enumerate().take(h - 4).skip(4) {
            for (x, &[r, g, b]) in row.iter().enumerate().take(w - 4).skip(4) {
                let spread = r.max(g).max(b) - r.min(g).min(b);
                assert!(
                    spread < NEUTRAL_CHROMA_TOL,
                    "neutral ramp chroma cast at ({x},{y}): [{r}, {g}, {b}]"
                );
            }
        }

        let patches = [
            [0.85_f32, 0.10, 0.10],
            [0.10, 0.85, 0.10],
            [0.10, 0.10, 0.85],
            [0.85, 0.85, 0.10],
            [0.10, 0.85, 0.85],
            [0.85, 0.10, 0.85],
        ];
        for target in patches {
            let gt = vec![target; w * h];
            let raw = sample_xtrans(&gt, w, h, cfa);
            let out =
                cpu_xtrans_demosaic_f32(&raw, &DemosaicXTransConfig::new(TEST_W, TEST_H, cfa))
                    .expect("patch X-Trans");
            let center = out[(h / 2) * w + (w / 2)];
            for c in 0..3 {
                assert!(
                    (center[c] - target[c]).abs() < NEUTRAL_CHROMA_TOL,
                    "patch {target:?} channel {c} mismatch: got {center:?}"
                );
            }
        }
    }

    #[cfg(feature = "gpu")]
    #[test]
    fn xtrans_gpu_wgsl_matches_cpu_reference_strictly_across_interior_and_borders() {
        use std::sync::Arc;

        use gpu_compute::ComputeDevice;

        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "windows"))]
        let device: Arc<dyn ComputeDevice> =
            if let Ok(vk) = gpu_compute::vulkan::Context::builder().build() {
                Arc::new(vk)
            } else {
                Arc::new(gpu_compute::wgpu::WgpuDevice::new().expect("GPU compute device"))
            };
        #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "windows")))]
        let device: Arc<dyn ComputeDevice> = Arc::new(
            gpu_compute::vulkan::Context::builder()
                .build()
                .expect("Vulkan compute device"),
        );
        let gpu = crate::RawDevelopGpuPipeline::new(device).expect("compile RawDevelopGpuPipeline");

        for ((w, h), cfa, fc) in [
            ((TEST_W, TEST_H), XTransCfaPattern::FUJIFILM_DEFAULT, true),
            (
                (ODD_W, ODD_H),
                XTransCfaPattern::FUJIFILM_DEFAULT.shifted(2, 5),
                true,
            ),
            ((ODD_W, ODD_H), XTransCfaPattern::FUJIFILM_DEFAULT, false),
        ] {
            let (wu, hu) = (w as usize, h as usize);
            let scene: Vec<[f32; 3]> = (0..hu)
                .flat_map(|y| {
                    (0..wu).map(move |x| {
                        let xf = f32::from(u16::try_from(x).unwrap())
                            / f32::from(u16::try_from(wu).unwrap());
                        let yf = f32::from(u16::try_from(y).unwrap())
                            / f32::from(u16::try_from(hu).unwrap());
                        let ring = (((xf - 0.5).hypot(yf - 0.5)) * 20.0).sin() * 0.25 + 0.45;
                        let spike = if x == wu / 2 && y == hu / 2 {
                            1.35
                        } else {
                            0.0
                        };
                        [
                            (ring * 1.15 + 0.15 * xf + spike).max(0.02),
                            (ring + 0.10 * yf + spike).max(0.02),
                            (ring * 0.85 + 0.12 * (1.0 - xf) + spike).max(0.02),
                        ]
                    })
                })
                .collect();
            let raw = sample_xtrans(&scene, wu, hu, cfa);
            let mut cfg = DemosaicXTransConfig::new(w, h, cfa);
            cfg.false_color_suppression = fc;
            let cpu = cpu_xtrans_demosaic_f32(&raw, &cfg).expect("CPU X-Trans");
            let wgsl = gpu.demosaic_xtrans(&raw, &cfg).expect("GPU X-Trans");
            assert_eq!(cpu.len(), wgsl.len());
            let max_diff = cpu
                .iter()
                .flatten()
                .zip(wgsl.iter().flatten())
                .map(|(a, b)| (a - b).abs())
                .fold(0.0_f32, f32::max);
            assert!(
                max_diff < GPU_PARITY_LIMIT,
                "X-Trans GPU vs CPU parity drift on {w}x{h} (fc={fc}): {max_diff} >= {GPU_PARITY_LIMIT}"
            );
        }
    }
}
