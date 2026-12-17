//! Noise-profiled top-2 trimmed 8-neighbor order-statistic hot-pixel impulse filter with
//! cross-channel lens-PSF pinpoint star preservation for Bayer (`prepare_hlrecon`) and
//! Fujifilm X-Trans (`demosaic_xtrans`), matching WGSL compute kernels 1:1.

use dng_io::{CfaColor, XTransCfaPattern};
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use super::{BayerPrepareHlreconConfig, clamp_same_phase, color_idx};
use crate::{
    constants::{
        HLRECON_CLIP_THRESHOLD_FRAC, HOT_PIXEL_DEFAULT_NOISE_A, HOT_PIXEL_DEFAULT_NOISE_B,
        HOT_PIXEL_INV_TRIMMED_SIX, HOT_PIXEL_K_SIGMA, HOT_PIXEL_LINE_SPILL_FRAC,
        HOT_PIXEL_MAD_TO_SIGMA, HOT_PIXEL_MAX_TRIMMED_CLIP_FRAC, HOT_PIXEL_MIN_NOISE_VAR,
        HOT_PIXEL_MIN_STAR_CROSS_HITS, HOT_PIXEL_REL_MIN_MULT, HOT_PIXEL_STAR_MIN_SIGMA_MULT,
        HOT_PIXEL_STAR_SPILL_FRAC, HOT_PIXEL_WB_EPSILON, SAME_PHASE_DPC_NEIGHBORS,
        XTRANS_HOT_SPIRAL_OFFSETS, usize_to_f32,
    },
    quad_bayer::sample_opcode2_gain,
};

const XTRANS_PERIOD: isize = 6;
const XTRANS_OUTER_BG_RADIUS: isize = 3;
const XTRANS_MIN_FILTER_DIM: usize = 6;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_XTRANS_PARALLEL_PX: usize = 4_096;
const MAX_SAFE_RAW_NOISE_A: f32 = 0.25;
const MAX_SAFE_RAW_NOISE_B: f32 = 0.05;

/// Resolves `(noise_a, noise_b)` for hot-pixel detection, defaulting cleanly to nominal base-ISO
/// sensor noise when both inputs are zero, negative, or non-finite.
#[inline]
#[must_use]
pub(crate) fn resolve_hot_pixel_noise_ab((noise_a, noise_b): (f32, f32)) -> (f32, f32) {
    let valid_a = noise_a.is_finite() && noise_a > 0.0;
    let valid_b = noise_b.is_finite() && noise_b > 0.0;
    if !valid_a && !valid_b {
        return (HOT_PIXEL_DEFAULT_NOISE_A, HOT_PIXEL_DEFAULT_NOISE_B);
    }
    let clean_a = if valid_a {
        noise_a.min(MAX_SAFE_RAW_NOISE_A)
    } else {
        0.0
    };
    let clean_b = if valid_b {
        noise_b.min(MAX_SAFE_RAW_NOISE_B)
    } else {
        0.0
    };
    (clean_a, clean_b)
}

#[inline]
fn cmp_swap_scalar(v: &mut [f32], i: usize, j: usize) {
    let lo = v[i].min(v[j]);
    let hi = v[i].max(v[j]);
    v[i] = lo;
    v[j] = hi;
}

const SIMD_LANES: usize = 8;
const BAYER_STRIDE: usize = 2;
const BAYER_SIMD_SPAN: usize = SIMD_LANES * BAYER_STRIDE;
const XTRANS_STRIDE: usize = 6;
const XTRANS_SIMD_SPAN: usize = SIMD_LANES * XTRANS_STRIDE;
const XTRANS_SIMD_PAD: usize = 4;

const SORT8_PAIRS: [(usize, usize); 19] = [
    (0, 1),
    (2, 3),
    (4, 5),
    (6, 7),
    (0, 2),
    (1, 3),
    (4, 6),
    (5, 7),
    (1, 2),
    (5, 6),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
    (2, 4),
    (3, 5),
    (1, 2),
    (3, 4),
    (5, 6),
];

/// Exact 19-comparator Batcher odd-even merge sort on 8 `f32` values (`v[0] <= ... <= v[7]`).
#[inline]
#[must_use]
pub(crate) fn sort8_f32(mut v: [f32; SAME_PHASE_DPC_NEIGHBORS]) -> [f32; SAME_PHASE_DPC_NEIGHBORS] {
    for (i, j) in SORT8_PAIRS {
        cmp_swap_scalar(&mut v, i, j);
    }
    v
}

#[inline]
fn sort8_f32x8(mut v: [f32x8; SAME_PHASE_DPC_NEIGHBORS]) -> [f32x8; SAME_PHASE_DPC_NEIGHBORS] {
    for (i, j) in SORT8_PAIRS {
        let lo = v[i].min(v[j]);
        let hi = v[i].max(v[j]);
        v[i] = lo;
        v[j] = hi;
    }
    v
}

#[inline]
fn trimmed6_mean_and_mad_simd(s: &[f32x8; SAME_PHASE_DPC_NEIGHBORS]) -> (f32x8, f32x8) {
    let inv6 = f32x8::splat(HOT_PIXEL_INV_TRIMMED_SIX);
    let mu_hat = (s[0] + s[1] + s[2] + s[3] + s[4] + s[5]) * inv6;
    let s_hat = ((s[0] - mu_hat).abs()
        + (s[1] - mu_hat).abs()
        + (s[2] - mu_hat).abs()
        + (s[3] - mu_hat).abs()
        + (s[4] - mu_hat).abs()
        + (s[5] - mu_hat).abs())
        * inv6;
    (mu_hat, s_hat)
}

#[inline]
fn trimmed_low2_mean4(mut vals: [f32; 4]) -> f32 {
    cmp_swap_scalar(&mut vals, 0, 1);
    cmp_swap_scalar(&mut vals, 2, 3);
    cmp_swap_scalar(&mut vals, 0, 2);
    cmp_swap_scalar(&mut vals, 1, 3);
    cmp_swap_scalar(&mut vals, 1, 2);
    f32::midpoint(vals[0], vals[1])
}

#[inline]
fn trimmed6_mean_and_mad(s: &[f32; SAME_PHASE_DPC_NEIGHBORS]) -> (f32, f32) {
    let mu_hat = (s[0] + s[1] + s[2] + s[3] + s[4] + s[5]) * HOT_PIXEL_INV_TRIMMED_SIX;
    let s_hat = ((s[0] - mu_hat).abs()
        + (s[1] - mu_hat).abs()
        + (s[2] - mu_hat).abs()
        + (s[3] - mu_hat).abs()
        + (s[4] - mu_hat).abs()
        + (s[5] - mu_hat).abs())
        * HOT_PIXEL_INV_TRIMMED_SIX;
    (mu_hat, s_hat)
}

struct BayerHotPixelCtx<'a> {
    base: &'a [f32],
    cfg: &'a BayerPrepareHlreconConfig<'a>,
    phase_wb: [f32; 4],
    cell_colors: [usize; 4],
    shot_a: f32,
    read_b: f32,
    dpc_scale: f32,
}

impl BayerHotPixelCtx<'_> {
    fn has_optical_star_or_line(
        &self,
        (col, row): (usize, usize),
        (ym2, ym1, yp1, yp2): (usize, usize, usize, usize),
        (mu_hat, excess, gain_wb, sigma_raw): (f32, f32, f32, f32),
    ) -> bool {
        let width = self.cfg.width;
        let row_bit = (row & 1) << 1;
        let opp_row_bit = ((row ^ 1) & 1) << 1;
        let slot_c = row_bit | (col & 1);
        let slot_h = row_bit | ((col ^ 1) & 1);
        let slot_v = opp_row_bit | (col & 1);
        let slot_d = opp_row_bit | ((col ^ 1) & 1);
        let wb_c = self.phase_wb[slot_c].max(HOT_PIXEL_WB_EPSILON);
        let scale_h = gain_wb * (self.phase_wb[slot_h].max(HOT_PIXEL_WB_EPSILON) / wb_c);
        let scale_v = gain_wb * (self.phase_wb[slot_v].max(HOT_PIXEL_WB_EPSILON) / wb_c);
        let scale_d = gain_wb * (self.phase_wb[slot_d].max(HOT_PIXEL_WB_EPSILON) / wb_c);

        let col_i = isize::try_from(col).unwrap_or(0);
        let (xm2, xp2) = (
            clamp_same_phase(col_i - 2, width),
            clamp_same_phase(col_i + 2, width),
        );
        let (xm1, xp1) = (
            clamp_same_phase(col_i - 1, width),
            clamp_same_phase(col_i + 1, width),
        );
        let outer_horiz = trimmed_low2_mean4([
            self.base[ym2 * width + xm1],
            self.base[ym2 * width + xp1],
            self.base[yp2 * width + xm1],
            self.base[yp2 * width + xp1],
        ]);
        let outer_vert = trimmed_low2_mean4([
            self.base[ym1 * width + xm2],
            self.base[ym1 * width + xp2],
            self.base[yp1 * width + xm2],
            self.base[yp1 * width + xp2],
        ]);

        let raw_excess = excess / gain_wb;
        let min_raw_spill = HOT_PIXEL_STAR_MIN_SIGMA_MULT * sigma_raw;
        let mut cross_hits = 0_u32;
        for (cv, bg_q, sc_q) in [
            (self.base[row * width + xm1], outer_horiz, scale_h),
            (self.base[row * width + xp1], outer_horiz, scale_h),
            (self.base[ym1 * width + col], outer_vert, scale_v),
            (self.base[yp1 * width + col], outer_vert, scale_v),
        ] {
            let sp_wb = cv - bg_q;
            let sp_raw = sp_wb / sc_q;
            if (sp_wb >= HOT_PIXEL_STAR_SPILL_FRAC * excess
                || sp_raw >= HOT_PIXEL_STAR_SPILL_FRAC * raw_excess)
                && sp_raw > min_raw_spill
            {
                cross_hits += 1;
            }
        }
        let same_diag = self.cell_colors[slot_d] == self.cell_colors[slot_c];
        let outer_diag = if same_diag {
            mu_hat
        } else {
            f32::midpoint(outer_horiz / scale_h, outer_vert / scale_v) * scale_d
        };
        if !same_diag {
            for cv in [
                self.base[ym1 * width + xm1],
                self.base[ym1 * width + xp1],
                self.base[yp1 * width + xm1],
                self.base[yp1 * width + xp1],
            ] {
                let sp_wb = cv - outer_diag;
                let sp_raw = sp_wb / scale_d;
                if (sp_wb >= HOT_PIXEL_STAR_SPILL_FRAC * excess
                    || sp_raw >= HOT_PIXEL_STAR_SPILL_FRAC * raw_excess)
                    && sp_raw > min_raw_spill
                {
                    cross_hits += 1;
                }
            }
        }
        if cross_hits >= HOT_PIXEL_MIN_STAR_CROSS_HITS {
            return true;
        }
        let main_a = (self.base[ym1 * width + xm1] - outer_diag) / scale_d;
        let main_b = (self.base[yp1 * width + xp1] - outer_diag) / scale_d;
        let anti_a = (self.base[ym1 * width + xp1] - outer_diag) / scale_d;
        let anti_b = (self.base[yp1 * width + xm1] - outer_diag) / scale_d;
        let line_thresh = HOT_PIXEL_LINE_SPILL_FRAC * raw_excess;
        (main_a >= line_thresh
            && main_b >= line_thresh
            && main_a > min_raw_spill
            && main_b > min_raw_spill)
            || (anti_a >= line_thresh
                && anti_b >= line_thresh
                && anti_a > min_raw_spill
                && anti_b > min_raw_spill)
    }

    fn eval_pixel(&self, col: usize, row: usize, rows: (usize, usize, usize, usize)) -> f32 {
        let (width, height) = (self.cfg.width, self.cfg.height);
        let (ym2, _, _, yp2) = rows;
        let val = self.base[row * width + col];
        let slot_c = ((row & 1) << 1) | (col & 1);
        let wb_c = self.phase_wb[slot_c].max(HOT_PIXEL_WB_EPSILON);
        let gain_wb = (wb_c * sample_opcode2_gain(self.cfg.opcode_list_2, row, col, height, width))
            .max(HOT_PIXEL_WB_EPSILON);
        let tau = HLRECON_CLIP_THRESHOLD_FRAC * gain_wb;

        let col_i = isize::try_from(col).unwrap_or(0);
        let (xm2, xp2) = (
            clamp_same_phase(col_i - 2, width),
            clamp_same_phase(col_i + 2, width),
        );
        let sorted = sort8_f32([
            self.base[ym2 * width + xm2],
            self.base[ym2 * width + col],
            self.base[ym2 * width + xp2],
            self.base[row * width + xm2],
            self.base[row * width + xp2],
            self.base[yp2 * width + xm2],
            self.base[yp2 * width + col],
            self.base[yp2 * width + xp2],
        ]);
        let (mu_hat, s_hat) = trimmed6_mean_and_mad(&sorted);
        let raw_mu = (mu_hat / gain_wb).max(0.0);
        let sigma_raw = (self.shot_a * raw_mu + self.read_b)
            .max(HOT_PIXEL_MIN_NOISE_VAR)
            .sqrt();
        let sigma_eff = (gain_wb * sigma_raw).max(HOT_PIXEL_MAD_TO_SIGMA * s_hat);
        let excess = val - mu_hat;
        let rel_mult = 1.0 + (HOT_PIXEL_REL_MIN_MULT - 1.0) * self.dpc_scale;
        if !(mu_hat < HOT_PIXEL_MAX_TRIMMED_CLIP_FRAC * tau
            && excess > (HOT_PIXEL_K_SIGMA * self.dpc_scale) * sigma_eff
            && val > mu_hat.max(0.0) * rel_mult)
        {
            return val;
        }
        if self.has_optical_star_or_line((col, row), rows, (mu_hat, excess, gain_wb, sigma_raw)) {
            val
        } else {
            f32::midpoint(sorted[2], sorted[3])
        }
    }
    fn eval_bayer_row_simd(
        &self,
        y: usize,
        rows: (usize, usize, usize, usize),
        dst_row: &mut [f32],
    ) {
        let w = self.cfg.width;
        let (ym2, _, _, yp2) = rows;
        let pad = 2_usize;
        let safe_end = w.saturating_sub(pad);
        let mut simd_end = pad;
        if self.cfg.opcode_list_2.is_empty() && safe_end >= pad + BAYER_SIMD_SPAN {
            let blocks = (safe_end - pad) / BAYER_SIMD_SPAN;
            simd_end = pad + blocks * BAYER_SIMD_SPAN;
            let shot_v = f32x8::splat(self.shot_a);
            let read_v = f32x8::splat(self.read_b);
            let min_var_v = f32x8::splat(HOT_PIXEL_MIN_NOISE_VAR);
            let mad_v = f32x8::splat(HOT_PIXEL_MAD_TO_SIGMA);
            let k_sig_v = f32x8::splat(HOT_PIXEL_K_SIGMA * self.dpc_scale);
            let rel_v = f32x8::splat(1.0 + (HOT_PIXEL_REL_MIN_MULT - 1.0) * self.dpc_scale);
            let gather = |r: usize, x0: usize| {
                f32x8::from(std::array::from_fn(|l| {
                    self.base[r * w + x0 + l * BAYER_STRIDE]
                }))
            };
            for blk in 0..blocks {
                let base_x = pad + blk * BAYER_SIMD_SPAN;
                for phase in 0..BAYER_STRIDE {
                    let x0 = base_x + phase;
                    let slot_c = ((y & 1) << 1) | (x0 & 1);
                    let gain_wb = self.phase_wb[slot_c].max(HOT_PIXEL_WB_EPSILON);
                    let tau_lim = f32x8::splat(
                        HOT_PIXEL_MAX_TRIMMED_CLIP_FRAC * HLRECON_CLIP_THRESHOLD_FRAC * gain_wb,
                    );
                    let inv_g = f32x8::splat(1.0 / gain_wb);
                    let gain_v = f32x8::splat(gain_wb);
                    let val = gather(y, x0);
                    let sorted = sort8_f32x8([
                        gather(ym2, x0 - 2),
                        gather(ym2, x0),
                        gather(ym2, x0 + 2),
                        gather(y, x0 - 2),
                        gather(y, x0 + 2),
                        gather(yp2, x0 - 2),
                        gather(yp2, x0),
                        gather(yp2, x0 + 2),
                    ]);
                    let (mu_hat, s_hat) = trimmed6_mean_and_mad_simd(&sorted);
                    let raw_mu = (mu_hat * inv_g).max(f32x8::ZERO);
                    let sigma_raw = (shot_v * raw_mu + read_v).max(min_var_v).sqrt();
                    let sigma_eff = (gain_v * sigma_raw).max(mad_v * s_hat);
                    let excess = val - mu_hat;
                    let cand_mask = mu_hat.simd_lt(tau_lim)
                        & excess.simd_gt(k_sig_v * sigma_eff)
                        & val.simd_gt(mu_hat.max(f32x8::ZERO) * rel_v);
                    let (val_a, mu_a, exc_a, sig_a, s2_a, s3_a) = (
                        val.to_array(),
                        mu_hat.to_array(),
                        excess.to_array(),
                        sigma_raw.to_array(),
                        sorted[2].to_array(),
                        sorted[3].to_array(),
                    );
                    let mask_a = cand_mask.to_array();
                    for l in 0..SIMD_LANES {
                        let col = x0 + l * BAYER_STRIDE;
                        dst_row[col] = if mask_a[l].to_bits() != 0 {
                            if self.has_optical_star_or_line(
                                (col, y),
                                rows,
                                (mu_a[l], exc_a[l], gain_wb, sig_a[l]),
                            ) {
                                val_a[l]
                            } else {
                                f32::midpoint(s2_a[l], s3_a[l])
                            }
                        } else {
                            val_a[l]
                        };
                    }
                }
            }
        }
        let pad_lim = pad.min(w);
        for (x, slot) in dst_row.iter_mut().enumerate().take(pad_lim) {
            *slot = self.eval_pixel(x, y, rows);
        }
        for (x, slot) in dst_row
            .iter_mut()
            .enumerate()
            .take(w)
            .skip(simd_end.max(pad_lim))
        {
            *slot = self.eval_pixel(x, y, rows);
        }
    }
}

pub(super) fn filter_hot_pixels_bayer(
    base: &[f32],
    cfg: &BayerPrepareHlreconConfig<'_>,
    phase_wb: [f32; 4],
    raw_noise: (f32, f32),
    dpc_scale: f32,
) -> Vec<f32> {
    let (w, h) = (cfg.width, cfg.height);
    let (shot_a, read_b) = resolve_hot_pixel_noise_ab(raw_noise);
    let clean_scale = if dpc_scale.is_finite() && dpc_scale > 0.0 {
        dpc_scale
    } else {
        1.0
    };
    let ctx = BayerHotPixelCtx {
        base,
        cfg,
        phase_wb,
        cell_colors: cfg.cfa.cell().map(color_idx),
        shot_a,
        read_b,
        dpc_scale: clean_scale,
    };
    let mut out = vec![0.0_f32; w * h];
    let run = |(y, dst_row): (usize, &mut [f32])| {
        let yi = isize::try_from(y).unwrap_or(0);
        let rows = (
            clamp_same_phase(yi - 2, h),
            clamp_same_phase(yi - 1, h),
            clamp_same_phase(yi + 1, h),
            clamp_same_phase(yi + 2, h),
        );
        ctx.eval_bayer_row_simd(y, rows, dst_row);
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    out.par_chunks_exact_mut(w).enumerate().for_each(run);
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    out.chunks_exact_mut(w).enumerate().for_each(run);
    out
}

#[inline]
fn clamp_xtrans_phase(coord: isize, limit: usize) -> usize {
    let lim_i = isize::try_from(limit).unwrap_or(XTRANS_PERIOD);
    let wrapped = if coord < 0 {
        (coord + XTRANS_PERIOD).min(lim_i - 1)
    } else if coord >= lim_i {
        (coord - XTRANS_PERIOD).max(0)
    } else {
        coord
    };
    wrapped.max(0).cast_unsigned().min(limit - 1)
}

#[inline]
fn clamp_xtrans_clamped(coord: isize, limit: usize) -> usize {
    if coord <= 0 {
        0
    } else {
        coord.cast_unsigned().min(limit - 1)
    }
}

#[inline]
fn xtrans_color_idx(cfa: XTransCfaPattern, x: usize, y: usize) -> usize {
    let row = u32::try_from(y).unwrap_or(u32::MAX);
    let col = u32::try_from(x).unwrap_or(u32::MAX);
    match cfa.color_at(row, col) {
        CfaColor::Red => 0,
        CfaColor::Green => 1,
        CfaColor::Blue => 2,
    }
}

fn filter_single_xtrans_pixel(
    raw: &[f32],
    (w, h): (usize, usize),
    cfa: XTransCfaPattern,
    (cx, cy): (usize, usize),
    (hot_a, hot_b, dpc_scale): (f32, f32, f32),
) -> f32 {
    let val = raw[cy * w + cx];
    let c0 = xtrans_color_idx(cfa, cx, cy);
    let cxi = isize::try_from(cx).unwrap_or(0);
    let cyi = isize::try_from(cy).unwrap_or(0);

    let mut same8 = [val; SAME_PHASE_DPC_NEIGHBORS];
    let mut cnt = 0_usize;
    for (dx, dy) in XTRANS_HOT_SPIRAL_OFFSETS {
        let nx = clamp_xtrans_phase(cxi + dx, w);
        let ny = clamp_xtrans_phase(cyi + dy, h);
        if xtrans_color_idx(cfa, nx, ny) == c0 {
            same8[cnt] = raw[ny * w + nx];
            cnt += 1;
            if cnt == SAME_PHASE_DPC_NEIGHBORS {
                break;
            }
        }
    }
    let s = sort8_f32(same8);
    let (mu_hat, s_hat) = trimmed6_mean_and_mad(&s);
    let sigma_n = (hot_a * mu_hat.max(0.0) + hot_b)
        .max(HOT_PIXEL_MIN_NOISE_VAR)
        .sqrt();
    let sigma_eff = sigma_n.max(HOT_PIXEL_MAD_TO_SIGMA * s_hat);
    let excess = val - mu_hat;
    let rel_mult = 1.0 + (HOT_PIXEL_REL_MIN_MULT - 1.0) * dpc_scale;
    if !(excess > (HOT_PIXEL_K_SIGMA * dpc_scale) * sigma_eff && val > mu_hat.max(0.0) * rel_mult) {
        return val;
    }

    let mut bg_sum = [0.0_f32; 3];
    let mut bg_top1 = [f32::NEG_INFINITY; 3];
    let mut bg_top2 = [f32::NEG_INFINITY; 3];
    let mut bg_cnt = [0_usize; 3];
    for dy in -XTRANS_OUTER_BG_RADIUS..=XTRANS_OUTER_BG_RADIUS {
        for dx in -XTRANS_OUTER_BG_RADIUS..=XTRANS_OUTER_BG_RADIUS {
            if dx.abs().max(dy.abs()) < 2 {
                continue;
            }
            let nx = clamp_xtrans_phase(cxi + dx, w);
            let ny = clamp_xtrans_phase(cyi + dy, h);
            let ch = xtrans_color_idx(cfa, nx, ny);
            let v = raw[ny * w + nx];
            bg_sum[ch] += v;
            bg_cnt[ch] += 1;
            if v >= bg_top1[ch] {
                bg_top2[ch] = bg_top1[ch];
                bg_top1[ch] = v;
            } else if v > bg_top2[ch] {
                bg_top2[ch] = v;
            }
        }
    }
    let bg_ch: [f32; 3] = std::array::from_fn(|c| {
        if bg_cnt[c] > 2 {
            (bg_sum[c] - bg_top1[c] - bg_top2[c]) / usize_to_f32(bg_cnt[c] - 2)
        } else if bg_cnt[c] > 0 {
            bg_sum[c] / usize_to_f32(bg_cnt[c])
        } else {
            mu_hat
        }
    });

    let min_spill = HOT_PIXEL_STAR_MIN_SIGMA_MULT * sigma_n;
    let mut cross_hits = 0_u32;
    for dy in -1_isize..=1 {
        for dx in -1_isize..=1 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let nx = clamp_xtrans_clamped(cxi + dx, w);
            let ny = clamp_xtrans_clamped(cyi + dy, h);
            let ch = xtrans_color_idx(cfa, nx, ny);
            if ch != c0 {
                let spill = raw[ny * w + nx] - bg_ch[ch];
                if spill >= HOT_PIXEL_STAR_SPILL_FRAC * excess && spill > min_spill {
                    cross_hits += 1;
                }
            }
        }
    }
    if cross_hits >= HOT_PIXEL_MIN_STAR_CROSS_HITS {
        return val;
    }
    let line_thresh = HOT_PIXEL_LINE_SPILL_FRAC * excess;
    for (ux, uy) in [(1_isize, 0_isize), (0, 1), (1, 1), (1, -1)] {
        let (x1, y1) = (
            clamp_xtrans_clamped(cxi - ux, w),
            clamp_xtrans_clamped(cyi - uy, h),
        );
        let (x2, y2) = (
            clamp_xtrans_clamped(cxi + ux, w),
            clamp_xtrans_clamped(cyi + uy, h),
        );
        let sp1 = raw[y1 * w + x1] - bg_ch[xtrans_color_idx(cfa, x1, y1)];
        let sp2 = raw[y2 * w + x2] - bg_ch[xtrans_color_idx(cfa, x2, y2)];
        if sp1 >= line_thresh && sp2 >= line_thresh && sp1 > min_spill && sp2 > min_spill {
            return val;
        }
    }
    f32::midpoint(s[2], s[3])
}

fn xtrans_phase_spiral8(
    cfa: XTransCfaPattern,
    phase_x: usize,
    phase_y: usize,
) -> [(isize, isize); SAME_PHASE_DPC_NEIGHBORS] {
    let c0 = xtrans_color_idx(cfa, phase_x, phase_y);
    let mut out = [(0_isize, 0_isize); SAME_PHASE_DPC_NEIGHBORS];
    let mut cnt = 0_usize;
    for (dx, dy) in XTRANS_HOT_SPIRAL_OFFSETS {
        let nx = (phase_x.cast_signed() + dx)
            .rem_euclid(XTRANS_PERIOD)
            .cast_unsigned();
        let ny = (phase_y.cast_signed() + dy)
            .rem_euclid(XTRANS_PERIOD)
            .cast_unsigned();
        if xtrans_color_idx(cfa, nx, ny) == c0 {
            out[cnt] = (dx, dy);
            cnt += 1;
            if cnt == SAME_PHASE_DPC_NEIGHBORS {
                break;
            }
        }
    }
    out
}

fn filter_xtrans_row_simd(
    raw: &[f32],
    (w, h): (usize, usize),
    cfa: XTransCfaPattern,
    y: usize,
    hot_cfg: (f32, f32, f32),
    row: &mut [f32],
) {
    let (hot_a, hot_b, dpc_scale) = hot_cfg;
    let safe_end = w.saturating_sub(XTRANS_SIMD_PAD);
    let mut simd_end = XTRANS_SIMD_PAD;
    if y >= XTRANS_SIMD_PAD
        && y + XTRANS_SIMD_PAD < h
        && safe_end >= XTRANS_SIMD_PAD + XTRANS_SIMD_SPAN
    {
        let blocks = (safe_end - XTRANS_SIMD_PAD) / XTRANS_SIMD_SPAN;
        simd_end = XTRANS_SIMD_PAD + blocks * XTRANS_SIMD_SPAN;
        let shot_v = f32x8::splat(hot_a);
        let read_v = f32x8::splat(hot_b);
        let min_var_v = f32x8::splat(HOT_PIXEL_MIN_NOISE_VAR);
        let mad_v = f32x8::splat(HOT_PIXEL_MAD_TO_SIGMA);
        let k_sig_v = f32x8::splat(HOT_PIXEL_K_SIGMA * dpc_scale);
        let rel_v = f32x8::splat(1.0 + (HOT_PIXEL_REL_MIN_MULT - 1.0) * dpc_scale);
        let phase_y = y % XTRANS_STRIDE;
        for blk in 0..blocks {
            let base_x = XTRANS_SIMD_PAD + blk * XTRANS_SIMD_SPAN;
            for phase in 0..XTRANS_STRIDE {
                let x0 = base_x + phase;
                let offsets = xtrans_phase_spiral8(cfa, x0 % XTRANS_STRIDE, phase_y);
                let val = f32x8::from(std::array::from_fn(|l| raw[y * w + x0 + l * XTRANS_STRIDE]));
                let same8: [f32x8; SAME_PHASE_DPC_NEIGHBORS] = std::array::from_fn(|k| {
                    let (dx, dy) = offsets[k];
                    let ny = y.saturating_add_signed(dy).min(h - 1);
                    let nx0 = x0.saturating_add_signed(dx).min(w - 1);
                    f32x8::from(std::array::from_fn(|l| {
                        raw[ny * w + nx0 + l * XTRANS_STRIDE]
                    }))
                });
                let sorted = sort8_f32x8(same8);
                let (mu_hat, s_hat) = trimmed6_mean_and_mad_simd(&sorted);
                let sigma_n = (shot_v * mu_hat.max(f32x8::ZERO) + read_v)
                    .max(min_var_v)
                    .sqrt();
                let sigma_eff = sigma_n.max(mad_v * s_hat);
                let excess = val - mu_hat;
                let cand = excess.simd_gt(k_sig_v * sigma_eff)
                    & val.simd_gt(mu_hat.max(f32x8::ZERO) * rel_v);
                let val_a = val.to_array();
                let mask_a = cand.to_array();
                for l in 0..SIMD_LANES {
                    let cx = x0 + l * XTRANS_STRIDE;
                    row[cx] = if mask_a[l].to_bits() != 0 {
                        filter_single_xtrans_pixel(raw, (w, h), cfa, (cx, y), hot_cfg)
                    } else {
                        val_a[l]
                    };
                }
            }
        }
    }
    let pad_lim = XTRANS_SIMD_PAD.min(w);
    for (x, slot) in row.iter_mut().enumerate().take(pad_lim) {
        *slot = filter_single_xtrans_pixel(raw, (w, h), cfa, (x, y), hot_cfg);
    }
    for (x, slot) in row
        .iter_mut()
        .enumerate()
        .take(w)
        .skip(simd_end.max(pad_lim))
    {
        *slot = filter_single_xtrans_pixel(raw, (w, h), cfa, (x, y), hot_cfg);
    }
}

pub(crate) fn filter_hot_pixels_xtrans(
    raw: &[f32],
    (w, h): (usize, usize),
    cfa: XTransCfaPattern,
    noise_ab: (f32, f32),
    dpc_scale: f32,
) -> Vec<f32> {
    if w < XTRANS_MIN_FILTER_DIM || h < XTRANS_MIN_FILTER_DIM {
        return raw[..w * h].to_vec();
    }
    let (hot_a, hot_b) = resolve_hot_pixel_noise_ab(noise_ab);
    let clean_scale = if dpc_scale.is_finite() && dpc_scale > 0.0 {
        dpc_scale
    } else {
        1.0
    };
    let hot_cfg = (hot_a, hot_b, clean_scale);
    let count = w * h;
    let mut cleaned = vec![0.0_f32; count];
    let fill_row = |(y, row): (usize, &mut [f32])| {
        filter_xtrans_row_simd(raw, (w, h), cfa, y, hot_cfg, row);
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if count >= MIN_XTRANS_PARALLEL_PX {
        cleaned
            .par_chunks_exact_mut(w)
            .enumerate()
            .for_each(fill_row);
    } else {
        cleaned.chunks_exact_mut(w).enumerate().for_each(fill_row);
    }
    #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
    cleaned.chunks_exact_mut(w).enumerate().for_each(fill_row);
    cleaned
}
