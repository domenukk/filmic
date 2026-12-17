//! `wide::f32x8` SIMD kernels for `FNNET v1` perceptual transform, phase-locked Bayer/X-Trans
//! feature extraction, `3×3` hidden convolutions, and bilateral KPN synthesis.

use dng_io::{CfaColor, RawCfaLayout};
use wide::f32x8;

use super::{
    DemosaicNeuralConfig, sanitize_non_neg,
    weights::{
        CH_SIGMA_U, CONV_TAP_STRIDE, HEAD_RES_B, HEAD_RES_G, HEAD_RES_R, KERNEL_TAPS,
        KPN_CENTER_TAP, OFF_CONV2_B, OFF_CONV2_W, OFF_HEAD_B, OFF_HEAD_W,
    },
};
use crate::constants::{
    NEURAL_HIDDEN_CHANNELS, NEURAL_LEAKY_RELU_SLOPE, NEURAL_OUTPUT_HEADS, NEURAL_PU_PEDESTAL,
    NEURAL_RESIDUAL_SCALE,
};

const SIMD_LANES: usize = 8;
const BAYER_PERIOD: usize = 2;
const XTRANS_PERIOD: usize = 6;
const PU_SQRT_PEDESTAL: f32 = 0.031_622_776;
const DIR_EPS: f32 = 1.0e-4;
const CHROMA_EDGE_EPS: f32 = 1.0e-3;
const WEIGHT_EPS: f32 = 1.0e-6;
const MIN_NOISE_VAR: f32 = 1.0e-9;
const KPN_EDGE_TAU_SQ: f32 = 5.5;
const KPN_CHROMA_EDGE_W: f32 = 0.35;
const KPN_WIDE_BLEND_GAIN: f32 = 7.5;
const KPN_WIDE_MAX_BLEND: f32 = 0.65;
const KPN_MIN_SIGMA_U: f32 = 1.0e-4;
const LOGIT_MIN_CLAMP: f32 = -20.0;
const FEAT0_INTERIOR_MARGIN: usize = 3;
const AXIS_OUTER_GREEN_W: f32 = 0.5;
const NEG_HALF: f32 = -0.5;
const CARDINAL_INV_D2: f32 = 1.0;
const DIAGONAL_INV_D2: f32 = 0.5;
const AXIS_STEPS: [f32; 5] = [0.0, 1.0, 2.0, 3.0, 4.0];
const AXIS_INV_STEPS: [f32; 5] = [0.0, 1.0, 0.5, 1.0 / 3.0, 0.25];

#[derive(Copy, Clone)]
enum KpnEdgeStopping {
    Disabled,
    Enabled { inv_edge_denom: f32 },
}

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
pub(super) fn cfa_color_at(layout: RawCfaLayout, x: usize, y: usize) -> CfaColor {
    match layout {
        RawCfaLayout::Bayer(b) => b.cell()[((y & 1) << 1) | (x & 1)],
        RawCfaLayout::XTrans(xt) => xt.color_at(mod_xtrans_u32(y), mod_xtrans_u32(x)),
    }
}

#[inline]
const fn cfa_period(layout: RawCfaLayout) -> usize {
    match layout {
        RawCfaLayout::Bayer(_) => BAYER_PERIOD,
        RawCfaLayout::XTrans(_) => XTRANS_PERIOD,
    }
}

#[inline]
fn pu_fwd(x: f32) -> f32 {
    (x.max(0.0) + NEURAL_PU_PEDESTAL).sqrt() - PU_SQRT_PEDESTAL
}

#[inline]
fn pu_fwd_simd(x: f32x8) -> f32x8 {
    (x.max(f32x8::ZERO) + f32x8::splat(NEURAL_PU_PEDESTAL)).sqrt() - f32x8::splat(PU_SQRT_PEDESTAL)
}

#[inline]
fn pu_inv(u: f32) -> f32 {
    let s = (u + PU_SQRT_PEDESTAL).max(0.0);
    (s * s - NEURAL_PU_PEDESTAL).max(0.0)
}

#[inline]
fn pu_inv_simd(u: f32x8) -> f32x8 {
    let s = (u + f32x8::splat(PU_SQRT_PEDESTAL)).max(f32x8::ZERO);
    (s * s - f32x8::splat(NEURAL_PU_PEDESTAL)).max(f32x8::ZERO)
}

pub(super) fn pu_fwd_buffer_simd(src: &[f32]) -> Vec<f32> {
    let mut out = vec![0.0_f32; src.len()];
    let (sb, sr) = src.as_chunks::<SIMD_LANES>();
    let (ob, or) = out.as_chunks_mut::<SIMD_LANES>();
    for (s_blk, o_blk) in sb.iter().zip(ob.iter_mut()) {
        *o_blk = pu_fwd_simd(f32x8::from(*s_blk)).to_array();
    }
    for (&s, o) in sr.iter().zip(or.iter_mut()) {
        *o = pu_fwd(s);
    }
    out
}

#[inline]
fn leaky_relu_simd(v: f32x8) -> f32x8 {
    let slope = f32x8::splat(NEURAL_LEAKY_RELU_SLOPE);
    v.simd_ge(f32x8::ZERO).bitselect(v, v * slope)
}

#[inline]
fn load_strided_simd8(row: &[f32], x0: usize, stride: usize) -> f32x8 {
    f32x8::from(std::array::from_fn(|l| row[x0 + l * stride]))
}

#[inline]
fn neighbor_inv_d2(dx: isize, dy: isize) -> f32 {
    match dx * dx + dy * dy {
        1 => CARDINAL_INV_D2,
        2 => DIAGONAL_INV_D2,
        4 => 0.25,
        5 => 0.2,
        8 => 0.125,
        _ => 1.0,
    }
}

fn local_green_3x3(
    cfa_u: &[f32],
    (w, h): (usize, usize),
    layout: RawCfaLayout,
    (cx, cy): (usize, usize),
) -> f32 {
    if cfa_color_at(layout, cx, cy) == CfaColor::Green {
        return cfa_u[cy * w + cx];
    }
    let (mut g_sum, mut w_sum) = (0.0_f32, 0.0_f32);
    for dy in -1_isize..=1 {
        let ny = cy.saturating_add_signed(dy).min(h - 1);
        for dx in -1_isize..=1 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let nx = cx.saturating_add_signed(dx).min(w - 1);
            if cfa_color_at(layout, nx, ny) == CfaColor::Green {
                let wt = neighbor_inv_d2(dx, dy);
                g_sum += cfa_u[ny * w + nx] * wt;
                w_sum += wt;
            }
        }
    }
    g_sum / w_sum.max(WEIGHT_EPS)
}

fn local_green_3x3_simd8(
    cfa_u: &[f32],
    (w, h): (usize, usize),
    layout: RawCfaLayout,
    (cx0, cy): (usize, usize),
    stride: usize,
) -> f32x8 {
    if cfa_color_at(layout, cx0, cy) == CfaColor::Green {
        return load_strided_simd8(&cfa_u[cy * w..(cy + 1) * w], cx0, stride);
    }
    let (mut g_sum, mut w_sum) = (f32x8::ZERO, 0.0_f32);
    for dy in -1_isize..=1 {
        let ny = cy.saturating_add_signed(dy).min(h - 1);
        let row = &cfa_u[ny * w..(ny + 1) * w];
        for dx in -1_isize..=1 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let nx0 = cx0.wrapping_add_signed(dx);
            if cfa_color_at(layout, nx0, ny) == CfaColor::Green {
                let wt = neighbor_inv_d2(dx, dy);
                g_sum += load_strided_simd8(row, nx0, stride) * f32x8::splat(wt);
                w_sum += wt;
            }
        }
    }
    g_sum * f32x8::splat(1.0 / w_sum.max(WEIGHT_EPS))
}

fn eval_axis_green_and_cost(
    cfa_u: &[f32],
    (w, h): (usize, usize),
    layout: RawCfaLayout,
    (cx, cy): (usize, usize),
    (ux, uy): (isize, isize),
) -> (f32, f32) {
    let mut vals = [0.0_f32; 5];
    let mut cols = [CfaColor::Green; 5];
    for (slot, k) in (-2_isize..=2).enumerate() {
        let nx = cx.saturating_add_signed(k * ux).min(w - 1);
        let ny = cy.saturating_add_signed(k * uy).min(h - 1);
        vals[slot] = cfa_u[ny * w + nx];
        cols[slot] = cfa_color_at(layout, nx, ny);
    }
    let (mut g_num, mut g_den) = (0.0_f32, 0.0_f32);
    if cols[1] == CfaColor::Green {
        g_num += vals[1];
        g_den += 1.0;
    }
    if cols[3] == CfaColor::Green {
        g_num += vals[3];
        g_den += 1.0;
    }
    if cols[0] == CfaColor::Green {
        g_num += AXIS_OUTER_GREEN_W * vals[0];
        g_den += AXIS_OUTER_GREEN_W;
    }
    if cols[4] == CfaColor::Green {
        g_num += AXIS_OUTER_GREEN_W * vals[4];
        g_den += AXIS_OUTER_GREEN_W;
    }
    let g_cand = if g_den > WEIGHT_EPS {
        g_num / g_den
    } else {
        vals[2]
    };
    let (mut energy, mut pair_w) = (0.0_f32, 0.0_f32);
    for i in 0..5 {
        for j in (i + 1)..5 {
            if cols[i] == cols[j] {
                let d_idx = j - i;
                let diff = (vals[i] - vals[j]) / AXIS_STEPS[d_idx];
                let pw = AXIS_INV_STEPS[d_idx];
                energy += pw * diff * diff;
                pair_w += pw;
            }
        }
    }
    (g_cand, energy / pair_w.max(WEIGHT_EPS))
}

fn eval_axis_green_and_cost_simd8(
    cfa_u: &[f32],
    (w, h): (usize, usize),
    layout: RawCfaLayout,
    (cx0, cy): (usize, usize),
    (ux, uy): (isize, isize),
    stride: usize,
) -> (f32x8, f32x8) {
    let mut vals = [f32x8::ZERO; 5];
    let mut cols = [CfaColor::Green; 5];
    for (slot, k) in (-2_isize..=2).enumerate() {
        let nx0 = cx0.wrapping_add_signed(k * ux);
        let ny = cy.saturating_add_signed(k * uy).min(h - 1);
        vals[slot] = load_strided_simd8(&cfa_u[ny * w..(ny + 1) * w], nx0, stride);
        cols[slot] = cfa_color_at(layout, nx0, ny);
    }
    let (mut g_num, mut g_den) = (f32x8::ZERO, 0.0_f32);
    if cols[1] == CfaColor::Green {
        g_num += vals[1];
        g_den += 1.0;
    }
    if cols[3] == CfaColor::Green {
        g_num += vals[3];
        g_den += 1.0;
    }
    if cols[0] == CfaColor::Green {
        g_num += vals[0] * f32x8::splat(AXIS_OUTER_GREEN_W);
        g_den += AXIS_OUTER_GREEN_W;
    }
    if cols[4] == CfaColor::Green {
        g_num += vals[4] * f32x8::splat(AXIS_OUTER_GREEN_W);
        g_den += AXIS_OUTER_GREEN_W;
    }
    let g_cand = if g_den > WEIGHT_EPS {
        g_num * f32x8::splat(1.0 / g_den)
    } else {
        vals[2]
    };
    let (mut energy, mut pair_w) = (f32x8::ZERO, 0.0_f32);
    for i in 0..5 {
        for j in (i + 1)..5 {
            if cols[i] == cols[j] {
                let d_idx = j - i;
                let inv_ds = AXIS_INV_STEPS[d_idx];
                let diff = (vals[i] - vals[j]) * f32x8::splat(inv_ds);
                energy += diff * diff * f32x8::splat(inv_ds);
                pair_w += inv_ds;
            }
        }
    }
    (g_cand, energy * f32x8::splat(1.0 / pair_w.max(WEIGHT_EPS)))
}

fn extract_feat0_scalar_px(
    cfa_u: &[f32],
    (w, h): (usize, usize),
    layout: RawCfaLayout,
    (na, nb, strength): (f32, f32, f32),
    (x, y): (usize, usize),
) -> [f32; NEURAL_HIDDEN_CHANNELS] {
    let c0 = cfa_color_at(layout, x, y);
    let raw_u0 = cfa_u[y * w + x];

    let dh = eval_axis_green_and_cost(cfa_u, (w, h), layout, (x, y), (1, 0));
    let dv = eval_axis_green_and_cost(cfa_u, (w, h), layout, (x, y), (0, 1));
    let dd1 = eval_axis_green_and_cost(cfa_u, (w, h), layout, (x, y), (1, 1));
    let dd2 = eval_axis_green_and_cost(cfa_u, (w, h), layout, (x, y), (1, -1));

    let g_base = if c0 == CfaColor::Green {
        raw_u0
    } else {
        let wh = 1.0 / (dh.1 + DIR_EPS);
        let wv = 1.0 / (dv.1 + DIR_EPS);
        let wd1 = 1.0 / (dd1.1 + DIR_EPS);
        let wd2 = 1.0 / (dd2.1 + DIR_EPS);
        (wh * dh.0 + wv * dv.0 + wd1 * dd1.0 + wd2 * dd2.0) / (wh + wv + wd1 + wd2).max(WEIGHT_EPS)
    };

    let (mut r_num, mut r_den, mut b_num, mut b_den) = (0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);
    for dy in -2_isize..=2 {
        let ny = y.saturating_add_signed(dy).min(h - 1);
        for dx in -2_isize..=2 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let nx = x.saturating_add_signed(dx).min(w - 1);
            let ch = cfa_color_at(layout, nx, ny);
            if ch == CfaColor::Green {
                continue;
            }
            let gn = local_green_3x3(cfa_u, (w, h), layout, (nx, ny));
            let cd = cfa_u[ny * w + nx] - gn;
            let wt = neighbor_inv_d2(dx, dy) / (CHROMA_EDGE_EPS + (gn - g_base).abs());
            if ch == CfaColor::Red {
                r_num += wt * cd;
                r_den += wt;
            } else {
                b_num += wt * cd;
                b_den += wt;
            }
        }
    }
    let r_base = if c0 == CfaColor::Red {
        raw_u0
    } else {
        (g_base + r_num / r_den.max(WEIGHT_EPS)).max(0.0)
    };
    let b_base = if c0 == CfaColor::Blue {
        raw_u0
    } else {
        (g_base + b_num / b_den.max(WEIGHT_EPS)).max(0.0)
    };
    let dir_hv = (dv.1 - dh.1) / (dv.1 + dh.1 + DIR_EPS);
    let dir_diag = (dd2.1 - dd1.1) / (dd2.1 + dd1.1 + DIR_EPS);
    let edge_mag = dh.1.min(dv.1).min(dd1.1.min(dd2.1)).max(0.0).sqrt();
    let chroma_spread = (r_base - g_base).abs() + (b_base - g_base).abs();
    let luma_lin = pu_inv(g_base);
    let sigma_lin = (na * luma_lin + nb).max(MIN_NOISE_VAR).sqrt();
    let sigma_u = strength * sigma_lin / (2.0 * (luma_lin + NEURAL_PU_PEDESTAL).sqrt());
    [
        r_base,
        g_base,
        b_base,
        dir_hv,
        dir_diag,
        edge_mag,
        chroma_spread,
        sigma_u,
    ]
}

fn extract_feat0_phase_simd8(
    cfa_u: &[f32],
    (w, h): (usize, usize),
    layout: RawCfaLayout,
    (na, nb, strength): (f32, f32, f32),
    (x0, y, stride): (usize, usize, usize),
    dst_row: &mut [[f32; NEURAL_HIDDEN_CHANNELS]],
) {
    let c0 = cfa_color_at(layout, x0, y);
    let raw_u0 = load_strided_simd8(&cfa_u[y * w..(y + 1) * w], x0, stride);
    let dh = eval_axis_green_and_cost_simd8(cfa_u, (w, h), layout, (x0, y), (1, 0), stride);
    let dv = eval_axis_green_and_cost_simd8(cfa_u, (w, h), layout, (x0, y), (0, 1), stride);
    let dd1 = eval_axis_green_and_cost_simd8(cfa_u, (w, h), layout, (x0, y), (1, 1), stride);
    let dd2 = eval_axis_green_and_cost_simd8(cfa_u, (w, h), layout, (x0, y), (1, -1), stride);

    let dir_eps_v = f32x8::splat(DIR_EPS);
    let w_eps_v = f32x8::splat(WEIGHT_EPS);
    let g_base = if c0 == CfaColor::Green {
        raw_u0
    } else {
        let wh = f32x8::ONE / (dh.1 + dir_eps_v);
        let wv = f32x8::ONE / (dv.1 + dir_eps_v);
        let wd1 = f32x8::ONE / (dd1.1 + dir_eps_v);
        let wd2 = f32x8::ONE / (dd2.1 + dir_eps_v);
        (wh * dh.0 + wv * dv.0 + wd1 * dd1.0 + wd2 * dd2.0) / (wh + wv + wd1 + wd2).max(w_eps_v)
    };

    let (mut r_num, mut r_den, mut b_num, mut b_den) =
        (f32x8::ZERO, f32x8::ZERO, f32x8::ZERO, f32x8::ZERO);
    let ce_eps_v = f32x8::splat(CHROMA_EDGE_EPS);
    for dy in -2_isize..=2 {
        let ny = y.saturating_add_signed(dy).min(h - 1);
        let row = &cfa_u[ny * w..(ny + 1) * w];
        for dx in -2_isize..=2 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let nx0 = x0.wrapping_add_signed(dx);
            let ch = cfa_color_at(layout, nx0, ny);
            if ch == CfaColor::Green {
                continue;
            }
            let gn = local_green_3x3_simd8(cfa_u, (w, h), layout, (nx0, ny), stride);
            let cd = load_strided_simd8(row, nx0, stride) - gn;
            let wt = f32x8::splat(neighbor_inv_d2(dx, dy)) / (ce_eps_v + (gn - g_base).abs());
            if ch == CfaColor::Red {
                r_num += wt * cd;
                r_den += wt;
            } else {
                b_num += wt * cd;
                b_den += wt;
            }
        }
    }
    let r_base = if c0 == CfaColor::Red {
        raw_u0
    } else {
        (g_base + r_num / r_den.max(w_eps_v)).max(f32x8::ZERO)
    };
    let b_base = if c0 == CfaColor::Blue {
        raw_u0
    } else {
        (g_base + b_num / b_den.max(w_eps_v)).max(f32x8::ZERO)
    };
    let dir_hv = (dv.1 - dh.1) / (dv.1 + dh.1 + dir_eps_v);
    let dir_diag = (dd2.1 - dd1.1) / (dd2.1 + dd1.1 + dir_eps_v);
    let edge_mag = dh.1.min(dv.1).min(dd1.1.min(dd2.1)).max(f32x8::ZERO).sqrt();
    let chroma_spread = (r_base - g_base).abs() + (b_base - g_base).abs();

    let luma_lin = pu_inv_simd(g_base);
    let sigma_lin = (f32x8::splat(na) * luma_lin + f32x8::splat(nb))
        .max(f32x8::splat(MIN_NOISE_VAR))
        .sqrt();
    let sigma_u = f32x8::splat(strength) * sigma_lin
        / (f32x8::splat(2.0) * (luma_lin + f32x8::splat(NEURAL_PU_PEDESTAL)).sqrt());

    let chans = [
        r_base.to_array(),
        g_base.to_array(),
        b_base.to_array(),
        dir_hv.to_array(),
        dir_diag.to_array(),
        edge_mag.to_array(),
        chroma_spread.to_array(),
        sigma_u.to_array(),
    ];
    for l in 0..SIMD_LANES {
        dst_row[x0 + l * stride] = std::array::from_fn(|c| chans[c][l]);
    }
}

pub(super) fn extract_feat0_row(
    cfa_u: &[f32],
    (w, h): (usize, usize),
    cfg: &DemosaicNeuralConfig,
    y: usize,
    dst_row: &mut [[f32; NEURAL_HIDDEN_CHANNELS]],
) {
    let noise_params = (
        sanitize_non_neg(cfg.noise_a),
        sanitize_non_neg(cfg.noise_b),
        sanitize_non_neg(cfg.denoise_strength),
    );
    let period = cfa_period(cfg.cfa);
    let simd_span = (SIMD_LANES - 1) * period + FEAT0_INTERIOR_MARGIN;
    if w <= FEAT0_INTERIOR_MARGIN + simd_span {
        for (x, slot) in dst_row.iter_mut().enumerate() {
            *slot = extract_feat0_scalar_px(cfa_u, (w, h), cfg.cfa, noise_params, (x, y));
        }
        return;
    }
    let max_x0 = w - 1 - simd_span;
    for (x, slot) in dst_row.iter_mut().enumerate().take(FEAT0_INTERIOR_MARGIN) {
        *slot = extract_feat0_scalar_px(cfa_u, (w, h), cfg.cfa, noise_params, (x, y));
    }
    for phase in 0..period {
        let rem = (phase + period - (FEAT0_INTERIOR_MARGIN % period)) % period;
        let mut x0 = FEAT0_INTERIOR_MARGIN + rem;
        while x0 <= max_x0 {
            extract_feat0_phase_simd8(
                cfa_u,
                (w, h),
                cfg.cfa,
                noise_params,
                (x0, y, period),
                dst_row,
            );
            x0 += SIMD_LANES * period;
        }
        for tail_x in (x0..w).step_by(period) {
            dst_row[tail_x] =
                extract_feat0_scalar_px(cfa_u, (w, h), cfg.cfa, noise_params, (tail_x, y));
        }
    }
}

pub(super) fn eval_conv3x3_simd(
    src: &[[f32; NEURAL_HIDDEN_CHANNELS]],
    (w, h): (usize, usize),
    (cx, cy): (usize, usize),
    w_slice: &[f32],
    b_slice: &[f32],
) -> f32x8 {
    let mut b_arr = [0.0_f32; NEURAL_HIDDEN_CHANNELS];
    b_arr.copy_from_slice(&b_slice[..NEURAL_HIDDEN_CHANNELS]);
    let mut acc = f32x8::from(b_arr);
    let mut k_idx = 0_usize;
    for dy in -1_isize..=1 {
        let ny = cy.saturating_add_signed(dy).min(h - 1);
        for dx in -1_isize..=1 {
            let nx = cx.saturating_add_signed(dx).min(w - 1);
            let f = src[ny * w + nx];
            let k_base = k_idx * CONV_TAP_STRIDE;
            for (ic, &xv) in f.iter().enumerate() {
                if xv != 0.0 {
                    let w_off = k_base + ic * NEURAL_HIDDEN_CHANNELS;
                    let mut w_arr = [0.0_f32; NEURAL_HIDDEN_CHANNELS];
                    w_arr.copy_from_slice(&w_slice[w_off..w_off + NEURAL_HIDDEN_CHANNELS]);
                    acc += f32x8::splat(xv) * f32x8::from(w_arr);
                }
            }
            k_idx += 1;
        }
    }
    leaky_relu_simd(acc)
}

fn eval_kpn_ring(
    feat0: &[[f32; NEURAL_HIDDEN_CHANNELS]],
    (w, h): (usize, usize),
    (cx, cy, step): (usize, usize, isize),
    c_rgb: [f32; 3],
    k_w: &[f32; KERNEL_TAPS],
    edge_stop: KpnEdgeStopping,
) -> [f32; 3] {
    let (mut sum_rgb, mut sum_w) = ([0.0_f32; 3], 0.0_f32);
    let mut tap = 0_usize;
    for dy in -1_isize..=1 {
        let ny = cy.saturating_add_signed(dy * step).min(h - 1);
        for dx in -1_isize..=1 {
            let nx = cx.saturating_add_signed(dx * step).min(w - 1);
            let q = feat0[ny * w + nx];
            let mut wt = k_w[tap];
            if let KpnEdgeStopping::Enabled { inv_edge_denom } = edge_stop
                && !(dx == 0 && dy == 0)
            {
                let dr = q[0] - c_rgb[0];
                let dg = q[1] - c_rgb[1];
                let db = q[2] - c_rgb[2];
                let cr = dr - dg;
                let cb = db - dg;
                let d2 = dg * dg + KPN_CHROMA_EDGE_W * (cr * cr + cb * cb);
                wt *= (NEG_HALF * d2 * inv_edge_denom).exp();
            }
            sum_rgb[0] += q[0] * wt;
            sum_rgb[1] += q[1] * wt;
            sum_rgb[2] += q[2] * wt;
            sum_w += wt;
            tap += 1;
        }
    }
    let inv_w = 1.0 / sum_w.max(WEIGHT_EPS);
    [sum_rgb[0] * inv_w, sum_rgb[1] * inv_w, sum_rgb[2] * inv_w]
}

fn eval_kpn_ring_simd8(
    feat0: &[[f32; NEURAL_HIDDEN_CHANNELS]],
    (w, h): (usize, usize),
    (x0, y, step): (usize, usize, isize),
    c_rgb: [f32x8; 3],
    k_w: &[f32x8; KERNEL_TAPS],
    inv_edge_denom: f32x8,
    use_edge_mask: f32x8,
) -> [f32x8; 3] {
    let (mut sum_r, mut sum_g, mut sum_b, mut sum_w) =
        (f32x8::ZERO, f32x8::ZERO, f32x8::ZERO, f32x8::ZERO);
    let chroma_w_v = f32x8::splat(KPN_CHROMA_EDGE_W);
    let neg_half_v = f32x8::splat(NEG_HALF);
    let mut tap = 0_usize;
    for dy in -1_isize..=1 {
        let ny = y.saturating_add_signed(dy * step).min(h - 1);
        let row = &feat0[ny * w..(ny + 1) * w];
        for dx in -1_isize..=1 {
            let shift = dx * step;
            let q_r = f32x8::from(std::array::from_fn(|l| {
                row[(x0 + l).saturating_add_signed(shift).min(w - 1)][0]
            }));
            let q_g = f32x8::from(std::array::from_fn(|l| {
                row[(x0 + l).saturating_add_signed(shift).min(w - 1)][1]
            }));
            let q_b = f32x8::from(std::array::from_fn(|l| {
                row[(x0 + l).saturating_add_signed(shift).min(w - 1)][2]
            }));
            let mut wt = k_w[tap];
            if tap != KPN_CENTER_TAP {
                let dr = q_r - c_rgb[0];
                let dg = q_g - c_rgb[1];
                let db = q_b - c_rgb[2];
                let cr = dr - dg;
                let cb = db - dg;
                let d2 = dg * dg + chroma_w_v * (cr * cr + cb * cb);
                let edge_wt = (neg_half_v * d2 * inv_edge_denom).exp();
                wt = use_edge_mask.bitselect(wt * edge_wt, wt);
            }
            sum_r += q_r * wt;
            sum_g += q_g * wt;
            sum_b += q_b * wt;
            sum_w += wt;
            tap += 1;
        }
    }
    let inv_w = f32x8::ONE / sum_w.max(f32x8::splat(WEIGHT_EPS));
    [sum_r * inv_w, sum_g * inv_w, sum_b * inv_w]
}

fn eval_head_logits_px(
    feat1: &[[f32; NEURAL_HIDDEN_CHANNELS]],
    (width, height): (usize, usize),
    ws: &[f32],
    (px, py): (usize, usize),
) -> ([f32; KERNEL_TAPS], [f32; 3]) {
    let idx = py * width + px;
    let h1_c = f32x8::from(feat1[idx]);
    let h2 = (eval_conv3x3_simd(
        feat1,
        (width, height),
        (px, py),
        &ws[OFF_CONV2_W..OFF_CONV2_B],
        &ws[OFF_CONV2_B..OFF_HEAD_W],
    ) + h1_c)
        .to_array();
    let mut head = [0.0_f32; NEURAL_OUTPUT_HEADS];
    for (ho, h_slot) in head.iter_mut().enumerate() {
        let mut acc = ws[OFF_HEAD_B + ho];
        for (ic, &hv) in h2.iter().enumerate() {
            acc += hv * ws[OFF_HEAD_W + ic * NEURAL_OUTPUT_HEADS + ho];
        }
        *h_slot = acc;
    }
    let max_logit = head[..KERNEL_TAPS]
        .iter()
        .copied()
        .fold(f32::NEG_INFINITY, f32::max);
    let k_w: [f32; KERNEL_TAPS] =
        std::array::from_fn(|m| (head[m] - max_logit).clamp(LOGIT_MIN_CLAMP, 0.0).exp());
    let res = [
        head[HEAD_RES_R].tanh() * NEURAL_RESIDUAL_SCALE,
        head[HEAD_RES_G].tanh() * NEURAL_RESIDUAL_SCALE,
        head[HEAD_RES_B].tanh() * NEURAL_RESIDUAL_SCALE,
    ];
    (k_w, res)
}

pub(super) fn eval_neural_head_row(
    feat0: &[[f32; NEURAL_HIDDEN_CHANNELS]],
    feat1: &[[f32; NEURAL_HIDDEN_CHANNELS]],
    (w, h): (usize, usize),
    ws: &[f32],
    y: usize,
    row: &mut [[f32; 3]],
) {
    let mut x0 = 0_usize;
    while x0 + SIMD_LANES <= w {
        let mut kw_lanes = [[0.0_f32; SIMD_LANES]; KERNEL_TAPS];
        let mut res_lanes = [[0.0_f32; SIMD_LANES]; 3];
        for l in 0..SIMD_LANES {
            let (k_w, res) = eval_head_logits_px(feat1, (w, h), ws, (x0 + l, y));
            for tap in 0..KERNEL_TAPS {
                kw_lanes[tap][l] = k_w[tap];
            }
            for c in 0..3 {
                res_lanes[c][l] = res[c];
            }
        }
        let k_w_v: [f32x8; KERNEL_TAPS] = kw_lanes.map(f32x8::from);
        let res_v: [f32x8; 3] = res_lanes.map(f32x8::from);
        let row_f0 = &feat0[y * w + x0..y * w + x0 + SIMD_LANES];
        let c_rgb: [f32x8; 3] =
            std::array::from_fn(|c| f32x8::from(std::array::from_fn(|l| row_f0[l][c])));
        let sigma_u = f32x8::from(std::array::from_fn(|l| row_f0[l][CH_SIGMA_U])).max(f32x8::ZERO);
        let use_edge_mask = sigma_u.simd_gt(f32x8::ZERO);
        let sigma_eff = sigma_u.max(f32x8::splat(KPN_MIN_SIGMA_U));
        let inv_edge_denom = f32x8::ONE / (f32x8::splat(KPN_EDGE_TAU_SQ) * sigma_eff * sigma_eff);

        let kpn_near = eval_kpn_ring_simd8(
            feat0,
            (w, h),
            (x0, y, 1),
            c_rgb,
            &k_w_v,
            inv_edge_denom,
            use_edge_mask,
        );
        let any_edge = row_f0.iter().any(|f| f[CH_SIGMA_U] > 0.0);
        let kpn_rgb = if any_edge {
            let kpn_wide = eval_kpn_ring_simd8(
                feat0,
                (w, h),
                (x0, y, 2),
                c_rgb,
                &k_w_v,
                inv_edge_denom,
                use_edge_mask,
            );
            let alpha = (sigma_u * f32x8::splat(KPN_WIDE_BLEND_GAIN))
                .max(f32x8::ZERO)
                .min(f32x8::splat(KPN_WIDE_MAX_BLEND));
            std::array::from_fn(|c| {
                use_edge_mask.bitselect(
                    kpn_near[c] + (kpn_wide[c] - kpn_near[c]) * alpha,
                    kpn_near[c],
                )
            })
        } else {
            kpn_near
        };
        let out_c: [[f32; SIMD_LANES]; 3] = std::array::from_fn(|c| {
            pu_inv_simd((kpn_rgb[c] + res_v[c]).max(f32x8::ZERO)).to_array()
        });
        for l in 0..SIMD_LANES {
            row[x0 + l] = [out_c[0][l], out_c[1][l], out_c[2][l]];
        }
        x0 += SIMD_LANES;
    }

    for (x, slot) in row.iter_mut().enumerate().skip(x0) {
        let (k_w, res) = eval_head_logits_px(feat1, (w, h), ws, (x, y));
        let f0_c = feat0[y * w + x];
        let c_rgb = [f0_c[0], f0_c[1], f0_c[2]];
        let sigma_u = f0_c[CH_SIGMA_U].max(0.0);
        let edge_stop = if sigma_u > 0.0 {
            let sigma_eff = sigma_u.max(KPN_MIN_SIGMA_U);
            KpnEdgeStopping::Enabled {
                inv_edge_denom: 1.0 / (KPN_EDGE_TAU_SQ * sigma_eff * sigma_eff),
            }
        } else {
            KpnEdgeStopping::Disabled
        };
        let kpn_near = eval_kpn_ring(feat0, (w, h), (x, y, 1), c_rgb, &k_w, edge_stop);
        let kpn_rgb = match edge_stop {
            KpnEdgeStopping::Enabled { .. } => {
                let kpn_wide = eval_kpn_ring(feat0, (w, h), (x, y, 2), c_rgb, &k_w, edge_stop);
                let alpha = (sigma_u * KPN_WIDE_BLEND_GAIN).clamp(0.0, KPN_WIDE_MAX_BLEND);
                std::array::from_fn(|c| kpn_near[c] + (kpn_wide[c] - kpn_near[c]) * alpha)
            }
            KpnEdgeStopping::Disabled => kpn_near,
        };
        *slot = std::array::from_fn(|c| pu_inv((kpn_rgb[c] + res[c]).max(0.0)));
    }
}
