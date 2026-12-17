//! Separable Burt-Adelson `B3`-spline convolution (`convolve_b3_same_3ch`, `reduce_octave_b3`)
//! and coarse-to-fine bilinear+tent pyramid expansion (`expand_and_accumulate_step`) for
//! [`super::apply_multiscale_pyramid_in_place_cpu`].

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use wide::f32x8;

use super::{
    PyramidExpandStepWeights,
    cpu::{SIMD_LANES, eigf_ab, load8},
};
use crate::constants::{RGB_CHANNELS, TONE_EQ_EDGE_SIGMA_EV, TONE_EQ_EDGE_WEIGHT_FLOOR};

#[cfg(not(target_arch = "wasm32"))]
const MIN_PARALLEL_PIXELS: usize = 65_536;

const B3_WEIGHTS: [f32; 5] = [0.0625, 0.25, 0.375, 0.25, 0.0625];
const B3_PAD_RADIUS: usize = 2;
const TENT_WEIGHTS: [f32; 3] = [0.25, 0.50, 0.25];
const INV_TONE_EQ_EDGE_SIGMA_EV: f32 = 1.0 / TONE_EQ_EDGE_SIGMA_EV;

/// Inputs for a single coarse-to-fine edge-stopped pyramid expansion step.
pub(super) struct ExpandStepInputs<'a> {
    pub(super) coarse_state: &'a [[f32; 4]],
    pub(super) coarse_level: &'a [[f32; 3]],
    pub(super) cur_level: &'a [[f32; 3]],
    /// Optional unblurred `L0` `[l_raw, y_lin]` guide (used at `dst_lvl == 0` for sharp silhouette
    /// edge-stopping; `None` at coarse levels where `cur_level[i][0]` serves as the guide).
    pub(super) raw_l0_guide: Option<&'a [[f32; 2]]>,
    pub(super) coarse_dims: (usize, usize),
    pub(super) dst_dims: (usize, usize),
}

/// Rational-squared edge-stopping range kernel `1 / (1 + (dl / sigma_r)^2)^2`, bit-identical
/// between WGSL and Rust CPU (no transcendental `exp` driver drift).
#[inline]
fn edge_stop_weight(dl: f32) -> f32 {
    let d = dl * INV_TONE_EQ_EDGE_SIGMA_EV;
    let inv = 1.0 / (1.0 + d * d);
    inv * inv
}

#[inline]
fn guide_luma_at(cur_level: &[[f32; 3]], raw_l0: Option<&[[f32; 2]]>, idx: usize) -> f32 {
    match raw_l0 {
        Some(raw) => raw[idx][0],
        None => cur_level[idx][0],
    }
}

#[inline]
fn clamp_idx(x: isize, y: isize, w: usize, h: usize) -> usize {
    let cx = x
        .clamp(0, w.saturating_sub(1).cast_signed())
        .cast_unsigned();
    let cy = y
        .clamp(0, h.saturating_sub(1).cast_signed())
        .cast_unsigned();
    cy * w + cx
}

fn convolve_b3_same_3ch_horizontal(src: &[[f32; 3]], w: usize, h: usize) -> Vec<[f32; 3]> {
    let mut tmp = vec![[0.0_f32; 3]; w * h];
    let pad_len = B3_PAD_RADIUS + w + SIMD_LANES + B3_PAD_RADIUS;
    let (w0, w1, w2) = (
        f32x8::splat(B3_WEIGHTS[0]),
        f32x8::splat(B3_WEIGHTS[1]),
        f32x8::splat(B3_WEIGHTS[2]),
    );
    let eval_row = |pads: &mut [Vec<f32>; RGB_CHANNELS], (y, dst_row): (usize, &mut [[f32; 3]])| {
        let src_row = &src[y * w..(y + 1) * w];
        let first = src_row[0];
        let last = src_row[w - 1];
        for (ch, pad) in pads.iter_mut().enumerate() {
            pad[..B3_PAD_RADIUS].fill(first[ch]);
            for (x, px) in src_row.iter().enumerate() {
                pad[B3_PAD_RADIUS + x] = px[ch];
            }
            pad[B3_PAD_RADIUS + w..].fill(last[ch]);
        }
        for x in (0..w).step_by(SIMD_LANES) {
            let ctr = x + B3_PAD_RADIUS;
            let mut out_ch = [[0.0_f32; SIMD_LANES]; RGB_CHANNELS];
            for (ch, pad) in pads.iter().enumerate() {
                let v = load8(pad, ctr - 2) * w0
                    + load8(pad, ctr - 1) * w1
                    + load8(pad, ctr) * w2
                    + load8(pad, ctr + 1) * w1
                    + load8(pad, ctr + 2) * w0;
                out_ch[ch] = v.to_array();
            }
            let lanes = (w - x).min(SIMD_LANES);
            for i in 0..lanes {
                dst_row[x + i] = [out_ch[0][i], out_ch[1][i], out_ch[2][i]];
            }
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if w.saturating_mul(h) >= MIN_PARALLEL_PIXELS {
        tmp.par_chunks_exact_mut(w)
            .enumerate()
            .for_each_init(|| std::array::from_fn(|_| vec![0.0_f32; pad_len]), eval_row);
        return tmp;
    }
    let mut pads: [Vec<f32>; RGB_CHANNELS] = std::array::from_fn(|_| vec![0.0_f32; pad_len]);
    for item in tmp.chunks_exact_mut(w).enumerate() {
        eval_row(&mut pads, item);
    }
    tmp
}

pub(super) fn convolve_b3_same_3ch(src: &[[f32; 3]], w: usize, h: usize) -> Vec<[f32; 3]> {
    let tmp = convolve_b3_same_3ch_horizontal(src, w, h);
    let mut out = vec![[0.0_f32; 3]; w * h];
    let eval_v_row = |(y, dst_row): (usize, &mut [[f32; 3]])| {
        let rows: [&[[f32; 3]]; 5] = std::array::from_fn(|k_idx| {
            let sy = (y.cast_signed() + k_idx.cast_signed() - 2)
                .clamp(0, h.saturating_sub(1).cast_signed())
                .cast_unsigned();
            &tmp[sy * w..(sy + 1) * w]
        });
        let (blocks, rem) = dst_row.as_chunks_mut::<SIMD_LANES>();
        for (bi, blk) in blocks.iter_mut().enumerate() {
            let base = bi * SIMD_LANES;
            let mut acc = [f32x8::ZERO; 3];
            for (r_slice, &wy) in rows.iter().zip(B3_WEIGHTS.iter()) {
                let wy_v = f32x8::splat(wy);
                for (ch, acc_ch) in acc.iter_mut().enumerate() {
                    let lane = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| {
                        r_slice[base + i][ch]
                    }));
                    *acc_ch += lane * wy_v;
                }
            }
            let a0 = acc[0].to_array();
            let a1 = acc[1].to_array();
            let a2 = acc[2].to_array();
            for i in 0..SIMD_LANES {
                blk[i] = [a0[i], a1[i], a2[i]];
            }
        }
        let rem_base = blocks.len() * SIMD_LANES;
        for (i, slot) in rem.iter_mut().enumerate() {
            let x = rem_base + i;
            let mut acc = [0.0_f32; 3];
            for (r_slice, &wy) in rows.iter().zip(B3_WEIGHTS.iter()) {
                let s = r_slice[x];
                acc[0] += s[0] * wy;
                acc[1] += s[1] * wy;
                acc[2] += s[2] * wy;
            }
            *slot = acc;
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if w.saturating_mul(h) >= MIN_PARALLEL_PIXELS {
        out.par_chunks_exact_mut(w).enumerate().for_each(eval_v_row);
        return out;
    }
    out.chunks_exact_mut(w).enumerate().for_each(eval_v_row);
    out
}

pub(super) fn reduce_octave_b3(
    src: &[[f32; 3]],
    (sw, sh): (usize, usize),
    (dw, dh): (usize, usize),
) -> Vec<[f32; 3]> {
    let mut horiz = vec![[0.0_f32; 3]; dw * sh];
    let filter_horizontal_row = |(sy, dst_row): (usize, &mut [[f32; 3]])| {
        let src_row = &src[sy * sw..(sy + 1) * sw];
        let max_x = sw.saturating_sub(1).cast_signed();
        for (dx, slot) in dst_row.iter_mut().enumerate() {
            let sx = (dx * 2).cast_signed();
            let left2 = src_row[(sx - 2).clamp(0, max_x).cast_unsigned()];
            let left1 = src_row[(sx - 1).clamp(0, max_x).cast_unsigned()];
            let center = src_row[sx.clamp(0, max_x).cast_unsigned()];
            let right1 = src_row[(sx + 1).clamp(0, max_x).cast_unsigned()];
            let right2 = src_row[(sx + 2).clamp(0, max_x).cast_unsigned()];
            *slot = [
                B3_WEIGHTS[0] * (left2[0] + right2[0])
                    + B3_WEIGHTS[1] * (left1[0] + right1[0])
                    + B3_WEIGHTS[2] * center[0],
                B3_WEIGHTS[0] * (left2[1] + right2[1])
                    + B3_WEIGHTS[1] * (left1[1] + right1[1])
                    + B3_WEIGHTS[2] * center[1],
                B3_WEIGHTS[0] * (left2[2] + right2[2])
                    + B3_WEIGHTS[1] * (left1[2] + right1[2])
                    + B3_WEIGHTS[2] * center[2],
            ];
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if dw.saturating_mul(sh) >= MIN_PARALLEL_PIXELS {
        horiz
            .par_chunks_exact_mut(dw)
            .enumerate()
            .for_each(filter_horizontal_row);
    } else {
        horiz
            .chunks_exact_mut(dw)
            .enumerate()
            .for_each(filter_horizontal_row);
    }
    #[cfg(target_arch = "wasm32")]
    horiz
        .chunks_exact_mut(dw)
        .enumerate()
        .for_each(filter_horizontal_row);

    let mut out = vec![[0.0_f32; 3]; dw * dh];
    let max_y = sh.saturating_sub(1).cast_signed();
    let filter_vertical_row = |(dy, dst_row): (usize, &mut [[f32; 3]])| {
        let sy = (dy * 2).cast_signed();
        let top2 = &horiz[(sy - 2).clamp(0, max_y).cast_unsigned() * dw..][..dw];
        let top1 = &horiz[(sy - 1).clamp(0, max_y).cast_unsigned() * dw..][..dw];
        let mid = &horiz[sy.clamp(0, max_y).cast_unsigned() * dw..][..dw];
        let bot1 = &horiz[(sy + 1).clamp(0, max_y).cast_unsigned() * dw..][..dw];
        let bot2 = &horiz[(sy + 2).clamp(0, max_y).cast_unsigned() * dw..][..dw];
        for (x, slot) in dst_row.iter_mut().enumerate() {
            *slot = [
                B3_WEIGHTS[0] * (top2[x][0] + bot2[x][0])
                    + B3_WEIGHTS[1] * (top1[x][0] + bot1[x][0])
                    + B3_WEIGHTS[2] * mid[x][0],
                B3_WEIGHTS[0] * (top2[x][1] + bot2[x][1])
                    + B3_WEIGHTS[1] * (top1[x][1] + bot1[x][1])
                    + B3_WEIGHTS[2] * mid[x][1],
                B3_WEIGHTS[0] * (top2[x][2] + bot2[x][2])
                    + B3_WEIGHTS[1] * (top1[x][2] + bot1[x][2])
                    + B3_WEIGHTS[2] * mid[x][2],
            ];
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if dw.saturating_mul(dh) >= MIN_PARALLEL_PIXELS {
        out.par_chunks_exact_mut(dw)
            .enumerate()
            .for_each(filter_vertical_row);
    } else {
        out.chunks_exact_mut(dw)
            .enumerate()
            .for_each(filter_vertical_row);
    }
    #[cfg(target_arch = "wasm32")]
    out.chunks_exact_mut(dw)
        .enumerate()
        .for_each(filter_vertical_row);
    out
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "bounded pyramid coordinates (< 65536) fit losslessly in f32 and isize"
)]
fn upsample_coarse_edge_aware(inputs: &ExpandStepInputs<'_>) -> (Vec<[f32; 4]>, Vec<f32>) {
    let (cw, ch) = inputs.coarse_dims;
    let (dw, dh) = inputs.dst_dims;
    let coarse_state = inputs.coarse_state;
    let coarse_level = inputs.coarse_level;
    let cur_level = inputs.cur_level;
    let raw_l0 = inputs.raw_l0_guide;

    let mut up_exp = vec![[0.0_f32; 4]; dw * dh];
    let mut up_l = vec![0.0_f32; dw * dh];
    let eval_up_row = |(y, (exp_row, l_row)): (usize, (&mut [[f32; 4]], &mut [f32]))| {
        let fy = (y as f32) * 0.5;
        let by = fy.floor();
        let iy = by as isize;
        let ty = fy - by;
        let wy0 = 1.0 - ty;
        let row_base = y * dw;
        for x in 0..dw {
            let fx = (x as f32) * 0.5;
            let bx = fx.floor();
            let ix = bx as isize;
            let tx = fx - bx;
            let wx0 = 1.0 - tx;
            let i00 = clamp_idx(ix, iy, cw, ch);
            let i10 = clamp_idx(ix + 1, iy, cw, ch);
            let i01 = clamp_idx(ix, iy + 1, cw, ch);
            let i11 = clamp_idx(ix + 1, iy + 1, cw, ch);
            let (c00, c10, c01, c11) = (
                coarse_state[i00],
                coarse_state[i10],
                coarse_state[i01],
                coarse_state[i11],
            );

            let l_ref = guide_luma_at(cur_level, raw_l0, row_base + x);
            let w00 = (wx0 * wy0) * edge_stop_weight((c00[0] * l_ref + c00[1]) - l_ref);
            let w10 = (tx * wy0) * edge_stop_weight((c10[0] * l_ref + c10[1]) - l_ref);
            let w01 = (wx0 * ty) * edge_stop_weight((c01[0] * l_ref + c01[1]) - l_ref);
            let w11 = (tx * ty) * edge_stop_weight((c11[0] * l_ref + c11[1]) - l_ref);
            let w_sum = w00 + w10 + w01 + w11;
            let (a_up, b_up) = if w_sum > TONE_EQ_EDGE_WEIGHT_FLOOR {
                (
                    (c00[0] * w00 + c10[0] * w10 + c01[0] * w01 + c11[0] * w11) / w_sum,
                    (c00[1] * w00 + c10[1] * w10 + c01[1] * w01 + c11[1] * w11) / w_sum,
                )
            } else {
                (1.0, 0.0)
            };

            let h_top = c00[2] + (c10[2] - c00[2]) * tx;
            let h_bot = c01[2] + (c11[2] - c01[2]) * tx;
            let d_top = c00[3] + (c10[3] - c00[3]) * tx;
            let d_bot = c01[3] + (c11[3] - c01[3]) * tx;
            exp_row[x] = [
                a_up,
                b_up,
                h_top + (h_bot - h_top) * ty,
                d_top + (d_bot - d_top) * ty,
            ];

            let l_top = coarse_level[i00][0] + (coarse_level[i10][0] - coarse_level[i00][0]) * tx;
            let l_bot = coarse_level[i01][0] + (coarse_level[i11][0] - coarse_level[i01][0]) * tx;
            l_row[x] = l_top + (l_bot - l_top) * ty;
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if dw.saturating_mul(dh) >= MIN_PARALLEL_PIXELS {
        up_exp
            .par_chunks_exact_mut(dw)
            .zip(up_l.par_chunks_exact_mut(dw))
            .enumerate()
            .for_each(eval_up_row);
    } else {
        up_exp
            .chunks_exact_mut(dw)
            .zip(up_l.chunks_exact_mut(dw))
            .enumerate()
            .for_each(eval_up_row);
    }
    #[cfg(target_arch = "wasm32")]
    up_exp
        .chunks_exact_mut(dw)
        .zip(up_l.chunks_exact_mut(dw))
        .enumerate()
        .for_each(eval_up_row);
    (up_exp, up_l)
}

fn tent_and_accumulate_level(
    inputs: &ExpandStepInputs<'_>,
    up_exp: &[[f32; 4]],
    up_l: &[f32],
    step: PyramidExpandStepWeights,
) -> Vec<[f32; 4]> {
    let (dw, dh) = inputs.dst_dims;
    let cur_level = inputs.cur_level;
    let raw_l0 = inputs.raw_l0_guide;

    let mut out = vec![[0.0_f32; 4]; dw * dh];
    let eval_tent_row = |(y, dst_row): (usize, &mut [[f32; 4]])| {
        let row_base = y * dw;
        let cur_row = &cur_level[row_base..row_base + dw];
        for (x, (slot, &cur)) in dst_row.iter_mut().zip(cur_row.iter()).enumerate() {
            let l_ref = guide_luma_at(cur_level, raw_l0, row_base + x);
            let mut a_acc = 0.0_f32;
            let mut b_acc = 0.0_f32;
            let mut ab_w_sum = 0.0_f32;
            let mut sm_h = 0.0_f32;
            let mut sm_d = 0.0_f32;
            let mut sm_l = 0.0_f32;
            for (ky_i, &wy) in TENT_WEIGHTS.iter().enumerate() {
                let ky = ky_i.cast_signed() - 1;
                for (kx_i, &wx) in TENT_WEIGHTS.iter().enumerate() {
                    let kx = kx_i.cast_signed() - 1;
                    let w = wy * wx;
                    let idx = clamp_idx(x.cast_signed() + kx, y.cast_signed() + ky, dw, dh);
                    let nb = up_exp[idx];
                    let w_ab = w * edge_stop_weight((nb[0] * l_ref + nb[1]) - l_ref);
                    a_acc += nb[0] * w_ab;
                    b_acc += nb[1] * w_ab;
                    ab_w_sum += w_ab;
                    sm_h += nb[2] * w;
                    sm_d += nb[3] * w;
                    sm_l += up_l[idx] * w;
                }
            }
            let (sm_a, sm_b) = if ab_w_sum > TONE_EQ_EDGE_WEIGHT_FLOOR {
                (a_acc / ab_w_sum, b_acc / ab_w_sum)
            } else {
                (1.0, 0.0)
            };
            let cur_ab = eigf_ab(cur[0], cur[1]);
            let eff_eigf_w =
                step.eigf_blend_w * edge_stop_weight((cur_ab[0] * l_ref + cur_ab[1]) - l_ref);
            let a_out = sm_a + (cur_ab[0] - sm_a) * eff_eigf_w;
            let b_out = sm_b + (cur_ab[1] - sm_b) * eff_eigf_w;
            let h_out = sm_h + cur[2] * step.hal_bounce_w;
            let d_out = sm_d + (cur[0] - sm_l) * step.detail_band_w;
            *slot = [a_out, b_out, h_out, d_out];
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if dw.saturating_mul(dh) >= MIN_PARALLEL_PIXELS {
        out.par_chunks_exact_mut(dw)
            .enumerate()
            .for_each(eval_tent_row);
    } else {
        out.chunks_exact_mut(dw).enumerate().for_each(eval_tent_row);
    }
    #[cfg(target_arch = "wasm32")]
    out.chunks_exact_mut(dw).enumerate().for_each(eval_tent_row);
    out
}

pub(super) fn expand_and_accumulate_step(
    inputs: &ExpandStepInputs<'_>,
    step: PyramidExpandStepWeights,
) -> Vec<[f32; 4]> {
    let (up_exp, up_l) = upsample_coarse_edge_aware(inputs);
    tent_and_accumulate_level(inputs, &up_exp, &up_l, step)
}
