//! Clean-room `wide::f32x8` SIMD Fast Local Laplacian Pyramid (`llap`, Paris–Hasinoff–Kautz 2011 /
//! Aubry et al. 2014) with streaming reference-node accumulation and zero steady-state allocations.

use wide::f32x8;

use super::{
    LLAP_GAUSS_SIGMA_SCALE, LLAP_HIGHLIGHT_GAIN, LLAP_HIGHLIGHT_START, LLAP_INV_LOG_RANGE,
    LLAP_LOG_RANGE, LLAP_LUMA_FLOOR, LLAP_LUMA_RATIO_EPS, LLAP_MAX_G_OUT, LLAP_MAX_GAIN_RATIO,
    LLAP_MAX_LEVELS, LLAP_MIN_EFFECTIVE_SIGMA, LLAP_MIN_G_OUT, LLAP_REF_NODES,
    LLAP_REF_NODES_MAX_F32, LLAP_SHADOW_END, LLAP_SHADOW_GAIN, LocalLaplacianStageConfig,
    compute_llap_level_dims, decode_domain_px, encode_domain_px,
};
use crate::{
    color_science::{MultiscalePyramidDomain, apply_negative_scan_inversion_scalar_rgb},
    constants::RGB_CHANNELS,
    recipe::LLAP_ACTIVE_EPS,
};

const SIMD_LANES: usize = 8;
const BA_W0: f32 = 0.375;
const BA_W1: f32 = 0.25;
const BA_W2: f32 = 0.0625;
const UP_EVEN_SIDE: f32 = 0.125;
const UP_EVEN_CENTER: f32 = 0.75;
const UP_ODD_HALF: f32 = 0.5;
const SMOOTHSTEP_A: f32 = 3.0;
const SMOOTHSTEP_B: f32 = 2.0;
const LOG2_FLOOR_RECIP: f32 = 1.0 / LLAP_LUMA_FLOOR;
const REF_NODE_VALUES: [f32; LLAP_REF_NODES] = [
    0.0 / LLAP_REF_NODES_MAX_F32,
    1.0 / LLAP_REF_NODES_MAX_F32,
    2.0 / LLAP_REF_NODES_MAX_F32,
    3.0 / LLAP_REF_NODES_MAX_F32,
    4.0 / LLAP_REF_NODES_MAX_F32,
    5.0 / LLAP_REF_NODES_MAX_F32,
    6.0 / LLAP_REF_NODES_MAX_F32,
    7.0 / LLAP_REF_NODES_MAX_F32,
];

/// Reusable planar scratch workspace for zero-allocation repeated Fast Local Laplacian evaluation.
#[derive(Debug, Default)]
pub struct LocalLaplacianScratch {
    lin_rgb: Vec<[f32; RGB_CHANNELS]>,
    g_raw: Vec<f32>,
    y_in: Vec<f32>,
    g_pyr: [Vec<f32>; LLAP_MAX_LEVELS],
    g_base_pyr: [Vec<f32>; LLAP_MAX_LEVELS],
    l_out: [Vec<f32>; LLAP_MAX_LEVELS],
    rem_det: [Vec<f32>; LLAP_MAX_LEVELS],
    rem_ton: [Vec<f32>; LLAP_MAX_LEVELS],
    ds_horiz_a: Vec<f32>,
    ds_horiz_b: Vec<f32>,
    up_tmp_a: Vec<f32>,
    up_tmp_b: Vec<f32>,
    collapse_ping: Vec<f32>,
    collapse_pong: Vec<f32>,
}

impl LocalLaplacianScratch {
    /// Creates an empty scratch workspace that grows on first use and reuses capacity thereafter.
    #[inline]
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn ensure_capacity(
        &mut self,
        num_levels: usize,
        level_dims: [(u32, u32); LLAP_MAX_LEVELS],
        has_tone: bool,
    ) {
        let full_px = (level_dims[0].0 as usize).saturating_mul(level_dims[0].1 as usize);
        self.lin_rgb.resize(full_px, [0.0; RGB_CHANNELS]);
        self.g_raw.resize(full_px, 0.0);
        self.y_in.resize(full_px, 0.0);
        self.ds_horiz_a.resize(full_px, 0.0);
        self.ds_horiz_b.resize(full_px, 0.0);
        self.up_tmp_a.resize(full_px, 0.0);
        self.up_tmp_b.resize(full_px, 0.0);
        self.collapse_ping.resize(full_px, 0.0);
        self.collapse_pong.resize(full_px, 0.0);

        for lvl in 0..num_levels {
            let len = (level_dims[lvl].0 as usize).saturating_mul(level_dims[lvl].1 as usize);
            self.g_pyr[lvl].resize(len, 0.0);
            self.l_out[lvl].resize(len, 0.0);
            self.rem_det[lvl].resize(len, 0.0);
            if has_tone {
                self.g_base_pyr[lvl].resize(len, 0.0);
                self.rem_ton[lvl].resize(len, 0.0);
            }
        }
    }
}

#[inline]
fn load8(slice: &[f32]) -> f32x8 {
    let mut tmp = [0.0_f32; SIMD_LANES];
    tmp.copy_from_slice(&slice[..SIMD_LANES]);
    f32x8::from(tmp)
}

#[inline]
fn sanitize_nonneg(val: f32) -> f32 {
    if val.is_finite() { val.max(0.0) } else { 0.0 }
}

#[inline]
fn smoothstep_scalar(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (SMOOTHSTEP_A - SMOOTHSTEP_B * t)
}

#[inline]
fn smoothstep_simd8(edge0: f32, edge1: f32, x: f32x8) -> f32x8 {
    let inv = f32x8::splat(1.0 / (edge1 - edge0));
    let t = ((x - f32x8::splat(edge0)) * inv)
        .max(f32x8::ZERO)
        .min(f32x8::ONE);
    t * t * (f32x8::splat(SMOOTHSTEP_A) - f32x8::splat(SMOOTHSTEP_B) * t)
}

#[inline]
fn eval_tone_shift_scalar(u: f32, shadow_lift: f32, highlight_pull: f32) -> f32 {
    let s_w = 1.0 - smoothstep_scalar(0.0, LLAP_SHADOW_END, u);
    let h_w = smoothstep_scalar(LLAP_HIGHLIGHT_START, 1.0, u);
    shadow_lift * LLAP_SHADOW_GAIN * s_w - highlight_pull * LLAP_HIGHLIGHT_GAIN * h_w
}

#[inline]
fn eval_tone_shift_simd8(u: f32x8, shadow_lift: f32, highlight_pull: f32) -> f32x8 {
    let s_w = f32x8::ONE - smoothstep_simd8(0.0, LLAP_SHADOW_END, u);
    let h_w = smoothstep_simd8(LLAP_HIGHLIGHT_START, 1.0, u);
    f32x8::splat(shadow_lift * LLAP_SHADOW_GAIN) * s_w
        - f32x8::splat(highlight_pull * LLAP_HIGHLIGHT_GAIN) * h_w
}

fn downsample_b3_plane_simd(
    src: &[f32],
    (src_w, src_h): (usize, usize),
    dst: &mut [f32],
    (dst_w, dst_h): (usize, usize),
    horiz: &mut [f32],
) {
    let last_src_col = src_w.saturating_sub(1);
    for y in 0..src_h {
        let srow = &src[y * src_w..(y + 1) * src_w];
        let hrow = &mut horiz[y * dst_w..(y + 1) * dst_w];
        for (dx, slot) in hrow.iter_mut().enumerate() {
            let cx = dx * 2;
            let xm2 = cx.saturating_sub(2);
            let xm1 = cx.saturating_sub(1);
            let x0 = cx.min(last_src_col);
            let xp1 = (cx + 1).min(last_src_col);
            let xp2 = (cx + 2).min(last_src_col);
            *slot = BA_W2 * (srow[xm2] + srow[xp2])
                + BA_W1 * (srow[xm1] + srow[xp1])
                + BA_W0 * srow[x0];
        }
    }

    let last_src_row = src_h.saturating_sub(1);
    let w0_v = f32x8::splat(BA_W0);
    let w1_v = f32x8::splat(BA_W1);
    let w2_v = f32x8::splat(BA_W2);
    for dy in 0..dst_h {
        let cy = dy * 2;
        let ym2 = cy.saturating_sub(2) * dst_w;
        let ym1 = cy.saturating_sub(1) * dst_w;
        let y0 = cy.min(last_src_row) * dst_w;
        let yp1 = (cy + 1).min(last_src_row) * dst_w;
        let yp2 = (cy + 2).min(last_src_row) * dst_w;
        let drow = &mut dst[dy * dst_w..(dy + 1) * dst_w];

        let mut dx = 0_usize;
        while dx + SIMD_LANES <= dst_w {
            let v = w2_v * (load8(&horiz[ym2 + dx..]) + load8(&horiz[yp2 + dx..]))
                + w1_v * (load8(&horiz[ym1 + dx..]) + load8(&horiz[yp1 + dx..]))
                + w0_v * load8(&horiz[y0 + dx..]);
            drow[dx..dx + SIMD_LANES].copy_from_slice(&v.to_array());
            dx += SIMD_LANES;
        }
        while dx < dst_w {
            drow[dx] = BA_W2 * (horiz[ym2 + dx] + horiz[yp2 + dx])
                + BA_W1 * (horiz[ym1 + dx] + horiz[yp1 + dx])
                + BA_W0 * horiz[y0 + dx];
            dx += 1;
        }
    }
}

fn upsample_b3_plane_simd(
    coarse: &[f32],
    (cw, ch): (usize, usize),
    dst: &mut [f32],
    (dw, dh): (usize, usize),
    horiz: &mut [f32],
) {
    let last_coarse_col = cw.saturating_sub(1);
    for cy in 0..ch {
        let srow = &coarse[cy * cw..(cy + 1) * cw];
        let hrow = &mut horiz[cy * dw..(cy + 1) * dw];
        for (dx, slot) in hrow.iter_mut().enumerate() {
            let c = dx / 2;
            if dx.is_multiple_of(2) {
                let c0 = c.saturating_sub(1).min(last_coarse_col);
                let c1 = c.min(last_coarse_col);
                let c2 = (c + 1).min(last_coarse_col);
                *slot = UP_EVEN_SIDE * (srow[c0] + srow[c2]) + UP_EVEN_CENTER * srow[c1];
            } else {
                let c0 = c.min(last_coarse_col);
                let c1 = (c + 1).min(last_coarse_col);
                *slot = UP_ODD_HALF * (srow[c0] + srow[c1]);
            }
        }
    }

    let last_coarse_row = ch.saturating_sub(1);
    let side_v = f32x8::splat(UP_EVEN_SIDE);
    let ctr_v = f32x8::splat(UP_EVEN_CENTER);
    let half_v = f32x8::splat(UP_ODD_HALF);
    for dy in 0..dh {
        let c = dy / 2;
        let drow = &mut dst[dy * dw..(dy + 1) * dw];
        if dy.is_multiple_of(2) {
            let r0 = c.saturating_sub(1).min(last_coarse_row) * dw;
            let r1 = c.min(last_coarse_row) * dw;
            let r2 = (c + 1).min(last_coarse_row) * dw;
            let mut dx = 0_usize;
            while dx + SIMD_LANES <= dw {
                let v = side_v * (load8(&horiz[r0 + dx..]) + load8(&horiz[r2 + dx..]))
                    + ctr_v * load8(&horiz[r1 + dx..]);
                drow[dx..dx + SIMD_LANES].copy_from_slice(&v.to_array());
                dx += SIMD_LANES;
            }
            while dx < dw {
                drow[dx] = UP_EVEN_SIDE * (horiz[r0 + dx] + horiz[r2 + dx])
                    + UP_EVEN_CENTER * horiz[r1 + dx];
                dx += 1;
            }
        } else {
            let r0 = c.min(last_coarse_row) * dw;
            let r1 = (c + 1).min(last_coarse_row) * dw;
            let mut dx = 0_usize;
            while dx + SIMD_LANES <= dw {
                let v = half_v * (load8(&horiz[r0 + dx..]) + load8(&horiz[r1 + dx..]));
                drow[dx..dx + SIMD_LANES].copy_from_slice(&v.to_array());
                dx += SIMD_LANES;
            }
            while dx < dw {
                drow[dx] = UP_ODD_HALF * (horiz[r0 + dx] + horiz[r1 + dx]);
                dx += 1;
            }
        }
    }
}

fn extract_luma_and_g_planes(
    pixels: &[[f32; RGB_CHANNELS]],
    cfg: &LocalLaplacianStageConfig,
    has_tone: bool,
    scratch: &mut LocalLaplacianScratch,
) {
    let total = pixels.len();
    let [wr, wg, wb] = cfg.luma_weights;
    let apply_neg = cfg.negative_scan.enabled;
    let is_srgb_domain = cfg.domain == MultiscalePyramidDomain::SrgbOetf;
    let clean = cfg.params.sanitized();
    let sh = clean.shadow_lift;
    let hi = clean.highlight_pull;

    for idx in 0..total {
        let mut lin = decode_domain_px(pixels[idx], cfg.domain);
        if apply_neg {
            lin = apply_negative_scan_inversion_scalar_rgb(lin, &cfg.negative_scan);
            if is_srgb_domain {
                lin = lin.map(|c| c.clamp(0.0, 1.0));
            }
        }
        let pos = [
            sanitize_nonneg(lin[0]),
            sanitize_nonneg(lin[1]),
            sanitize_nonneg(lin[2]),
        ];
        scratch.lin_rgb[idx] = pos;
        let y_val = sanitize_nonneg(wr * pos[0] + wg * pos[1] + wb * pos[2]);
        scratch.y_in[idx] = y_val;
        let g_raw = (y_val.max(LLAP_LUMA_FLOOR) * LOG2_FLOOR_RECIP).log2() * LLAP_INV_LOG_RANGE;
        let g_clamped = g_raw.clamp(0.0, 1.0);
        scratch.g_raw[idx] = g_raw;
        scratch.g_pyr[0][idx] = g_clamped;
        if has_tone {
            scratch.g_base_pyr[0][idx] = g_clamped + eval_tone_shift_scalar(g_clamped, sh, hi);
        }
    }
}

fn remap_node_level0_simd(
    g0: &[f32],
    gk: f32,
    inv_2s2: f32,
    (has_tone, sh, hi): (bool, f32, f32),
    rem_det: &mut [f32],
    rem_ton: &mut [f32],
) {
    let total = g0.len();
    let gk_v = f32x8::splat(gk);
    let neg_inv_2s2_v = f32x8::splat(-inv_2s2);
    let tk = if has_tone {
        eval_tone_shift_scalar(gk, sh, hi)
    } else {
        0.0
    };
    let tk_v = f32x8::splat(tk);

    let mut idx = 0_usize;
    while idx + SIMD_LANES <= total {
        let gv = load8(&g0[idx..]);
        let d = gv - gk_v;
        let e = (d * d * neg_inv_2s2_v).exp();
        let det = d * e;
        rem_det[idx..idx + SIMD_LANES].copy_from_slice(&det.to_array());
        if has_tone {
            let tv = eval_tone_shift_simd8(gv, sh, hi);
            let ton = (tv - tk_v) * (f32x8::ONE - e);
            rem_ton[idx..idx + SIMD_LANES].copy_from_slice(&ton.to_array());
        }
        idx += SIMD_LANES;
    }
    while idx < total {
        let g = g0[idx];
        let d = g - gk;
        let e = (-(d * d) * inv_2s2).exp();
        rem_det[idx] = d * e;
        if has_tone {
            let tv = eval_tone_shift_scalar(g, sh, hi);
            rem_ton[idx] = (tv - tk) * (1.0 - e);
        }
        idx += 1;
    }
}

fn accumulate_node_band_simd(
    g_lvl: &[f32],
    (rem_det_lvl, up_det): (&[f32], &[f32]),
    rem_ton_opt: Option<(&[f32], &[f32])>,
    l_out: &mut [f32],
    k_f32: f32,
    band_w: f32,
) {
    let total = g_lvl.len();
    let max_k_v = f32x8::splat(LLAP_REF_NODES_MAX_F32);
    let k_v = f32x8::splat(k_f32);
    let bw_v = f32x8::splat(band_w);

    let mut idx = 0_usize;
    while idx + SIMD_LANES <= total {
        let pos = (load8(&g_lvl[idx..]) * max_k_v)
            .max(f32x8::ZERO)
            .min(max_k_v);
        let wk = (f32x8::ONE - (pos - k_v).abs()).max(f32x8::ZERO);
        let ld = load8(&rem_det_lvl[idx..]) - load8(&up_det[idx..]);
        let mut delta = bw_v * ld;
        if let Some((rt, ut)) = rem_ton_opt {
            delta += load8(&rt[idx..]) - load8(&ut[idx..]);
        }
        let next = load8(&l_out[idx..]) + wk * delta;
        l_out[idx..idx + SIMD_LANES].copy_from_slice(&next.to_array());
        idx += SIMD_LANES;
    }
    while idx < total {
        let pos = (g_lvl[idx] * LLAP_REF_NODES_MAX_F32).clamp(0.0, LLAP_REF_NODES_MAX_F32);
        let wk = (1.0 - (pos - k_f32).abs()).max(0.0);
        if wk > 0.0 {
            let ld = rem_det_lvl[idx] - up_det[idx];
            let lt = rem_ton_opt.map_or(0.0, |(rt, ut)| rt[idx] - ut[idx]);
            l_out[idx] += wk * (band_w * ld + lt);
        }
        idx += 1;
    }
}

fn reconstruct_rgb_plane_simd(
    pixels: &mut [[f32; RGB_CHANNELS]],
    g_rec: &[f32],
    cfg: &LocalLaplacianStageConfig,
    scratch: &LocalLaplacianScratch,
) {
    let total = pixels.len();
    for (idx, out_px) in pixels.iter_mut().enumerate().take(total) {
        let g_raw = scratch.g_raw[idx];
        let g0 = scratch.g_pyr[0][idx];
        let g_out = (g_raw + (g_rec[idx] - g0)).clamp(LLAP_MIN_G_OUT, LLAP_MAX_G_OUT);
        let y_out = LLAP_LUMA_FLOOR * (g_out * LLAP_LOG_RANGE).exp2();
        let y_in = scratch.y_in[idx];
        let lin = scratch.lin_rgb[idx];
        let scaled = if y_in > LLAP_LUMA_RATIO_EPS && y_out.is_finite() {
            let ratio = (y_out / y_in).clamp(0.0, LLAP_MAX_GAIN_RATIO);
            [lin[0] * ratio, lin[1] * ratio, lin[2] * ratio]
        } else {
            lin
        };
        *out_px = encode_domain_px(scaled, cfg.domain);
    }
}

fn build_input_gaussian_and_laplacian_pyramids(
    num_levels: usize,
    level_dims: [(u32, u32); LLAP_MAX_LEVELS],
    has_tone: bool,
    scratch: &mut LocalLaplacianScratch,
) {
    for lvl in 1..num_levels {
        let (sw, sh) = (
            level_dims[lvl - 1].0 as usize,
            level_dims[lvl - 1].1 as usize,
        );
        let (dw, dh) = (level_dims[lvl].0 as usize, level_dims[lvl].1 as usize);
        let (left_g, right_g) = scratch.g_pyr.split_at_mut(lvl);
        downsample_b3_plane_simd(
            &left_g[lvl - 1][..sw * sh],
            (sw, sh),
            &mut right_g[0][..dw * dh],
            (dw, dh),
            &mut scratch.ds_horiz_a[..dw * sh],
        );
        if has_tone {
            let (left_b, right_b) = scratch.g_base_pyr.split_at_mut(lvl);
            downsample_b3_plane_simd(
                &left_b[lvl - 1][..sw * sh],
                (sw, sh),
                &mut right_b[0][..dw * dh],
                (dw, dh),
                &mut scratch.ds_horiz_a[..dw * sh],
            );
        }
    }

    for lvl in 0..num_levels.saturating_sub(1) {
        let (dw, dh) = (level_dims[lvl].0 as usize, level_dims[lvl].1 as usize);
        let (cw, ch) = (
            level_dims[lvl + 1].0 as usize,
            level_dims[lvl + 1].1 as usize,
        );
        let len = dw * dh;
        upsample_b3_plane_simd(
            &scratch.g_pyr[lvl + 1][..cw * ch],
            (cw, ch),
            &mut scratch.up_tmp_a[..len],
            (dw, dh),
            &mut scratch.ds_horiz_a[..dw * ch],
        );
        let g_slice = &scratch.g_pyr[lvl][..len];
        let up_slice = &scratch.up_tmp_a[..len];
        let l_slice = &mut scratch.l_out[lvl][..len];
        for i in 0..len {
            l_slice[i] = g_slice[i] - up_slice[i];
        }
    }
}

fn stream_reference_nodes_into_laplacian(
    total: usize,
    num_levels: usize,
    level_dims: [(u32, u32); LLAP_MAX_LEVELS],
    cfg: &LocalLaplacianStageConfig,
    has_tone: bool,
    scratch: &mut LocalLaplacianScratch,
) {
    let clean = cfg.params.sanitized();
    let eff_sigma = (clean.edge_sigma * LLAP_GAUSS_SIGMA_SCALE).max(LLAP_MIN_EFFECTIVE_SIGMA);
    let inv_2s2 = 1.0 / (2.0 * eff_sigma * eff_sigma);

    for (k_idx, &gk) in REF_NODE_VALUES.iter().enumerate() {
        let k_f32 = f32::from(u8::try_from(k_idx).unwrap_or(0));
        remap_node_level0_simd(
            &scratch.g_pyr[0][..total],
            gk,
            inv_2s2,
            (has_tone, clean.shadow_lift, clean.highlight_pull),
            &mut scratch.rem_det[0][..total],
            &mut scratch.rem_ton[0],
        );
        for lvl in 1..num_levels {
            let (sw, sh) = (
                level_dims[lvl - 1].0 as usize,
                level_dims[lvl - 1].1 as usize,
            );
            let (dw, dh) = (level_dims[lvl].0 as usize, level_dims[lvl].1 as usize);
            let (left_d, right_d) = scratch.rem_det.split_at_mut(lvl);
            downsample_b3_plane_simd(
                &left_d[lvl - 1][..sw * sh],
                (sw, sh),
                &mut right_d[0][..dw * dh],
                (dw, dh),
                &mut scratch.ds_horiz_a[..dw * sh],
            );
            if has_tone {
                let (left_t, right_t) = scratch.rem_ton.split_at_mut(lvl);
                downsample_b3_plane_simd(
                    &left_t[lvl - 1][..sw * sh],
                    (sw, sh),
                    &mut right_t[0][..dw * dh],
                    (dw, dh),
                    &mut scratch.ds_horiz_b[..dw * sh],
                );
            }
        }
        for lvl in 0..num_levels.saturating_sub(1) {
            let (dw, dh) = (level_dims[lvl].0 as usize, level_dims[lvl].1 as usize);
            let (cw, ch) = (
                level_dims[lvl + 1].0 as usize,
                level_dims[lvl + 1].1 as usize,
            );
            let len = dw * dh;
            upsample_b3_plane_simd(
                &scratch.rem_det[lvl + 1][..cw * ch],
                (cw, ch),
                &mut scratch.up_tmp_a[..len],
                (dw, dh),
                &mut scratch.ds_horiz_a[..dw * ch],
            );
            let ton_opt = if has_tone {
                upsample_b3_plane_simd(
                    &scratch.rem_ton[lvl + 1][..cw * ch],
                    (cw, ch),
                    &mut scratch.up_tmp_b[..len],
                    (dw, dh),
                    &mut scratch.ds_horiz_b[..dw * ch],
                );
                Some((&scratch.rem_ton[lvl][..len], &scratch.up_tmp_b[..len]))
            } else {
                None
            };
            accumulate_node_band_simd(
                &scratch.g_pyr[lvl][..len],
                (&scratch.rem_det[lvl][..len], &scratch.up_tmp_a[..len]),
                ton_opt,
                &mut scratch.l_out[lvl][..len],
                k_f32,
                cfg.band_weight(lvl),
            );
        }
    }
}

fn collapse_laplacian_pyramid(
    num_levels: usize,
    level_dims: [(u32, u32); LLAP_MAX_LEVELS],
    has_tone: bool,
    scratch: &mut LocalLaplacianScratch,
) -> bool {
    let top = num_levels - 1;
    let top_len = (level_dims[top].0 as usize).saturating_mul(level_dims[top].1 as usize);
    let base_src = if has_tone {
        &scratch.g_base_pyr[top][..top_len]
    } else {
        &scratch.g_pyr[top][..top_len]
    };
    scratch.collapse_ping[..top_len].copy_from_slice(base_src);
    let mut cur_in_ping = true;
    for lvl in (0..top).rev() {
        let (dw, dh) = (level_dims[lvl].0 as usize, level_dims[lvl].1 as usize);
        let (cw, ch) = (
            level_dims[lvl + 1].0 as usize,
            level_dims[lvl + 1].1 as usize,
        );
        let len = dw * dh;
        let (src_cur, dst_next) = if cur_in_ping {
            (
                &scratch.collapse_ping[..cw * ch],
                &mut scratch.collapse_pong[..len],
            )
        } else {
            (
                &scratch.collapse_pong[..cw * ch],
                &mut scratch.collapse_ping[..len],
            )
        };
        upsample_b3_plane_simd(
            src_cur,
            (cw, ch),
            dst_next,
            (dw, dh),
            &mut scratch.ds_horiz_a[..dw * ch],
        );
        let l_slice = &scratch.l_out[lvl][..len];
        for i in 0..len {
            dst_next[i] += l_slice[i];
        }
        cur_in_ping = !cur_in_ping;
    }
    cur_in_ping
}

/// Applies the clean-room Fast Local Laplacian Pyramid in place over `pixels` (`width × height`),
/// reusing `scratch` to avoid per-frame heap allocations.
///
/// Guarantees exact `0-ULP` identity when `!cfg.is_active()` (or empty dimensions).
pub fn apply_local_laplacian_in_place_with_scratch(
    pixels: &mut [[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    cfg: &LocalLaplacianStageConfig,
    scratch: &mut LocalLaplacianScratch,
) {
    let total = (width as usize).saturating_mul(height as usize);
    if !cfg.is_active() || total == 0 || pixels.len() < total {
        return;
    }
    let slice = &mut pixels[..total];
    let (num_levels, level_dims) = compute_llap_level_dims(width, height);
    let clean = cfg.params.sanitized();
    let has_tone =
        clean.shadow_lift.abs() > LLAP_ACTIVE_EPS || clean.highlight_pull.abs() > LLAP_ACTIVE_EPS;
    scratch.ensure_capacity(num_levels, level_dims, has_tone);

    extract_luma_and_g_planes(slice, cfg, has_tone, scratch);
    build_input_gaussian_and_laplacian_pyramids(num_levels, level_dims, has_tone, scratch);
    stream_reference_nodes_into_laplacian(total, num_levels, level_dims, cfg, has_tone, scratch);
    let cur_in_ping = collapse_laplacian_pyramid(num_levels, level_dims, has_tone, scratch);
    let g_rec = if cur_in_ping {
        &scratch.collapse_ping[..total]
    } else {
        &scratch.collapse_pong[..total]
    };
    reconstruct_rgb_plane_simd(slice, g_rec, cfg, scratch);
}

/// Convenience out-of-place wrapper around [`apply_local_laplacian_in_place_with_scratch`].
#[must_use]
pub fn apply_local_laplacian_cpu(
    pixels: &[[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    cfg: &LocalLaplacianStageConfig,
) -> Vec<[f32; RGB_CHANNELS]> {
    let mut out = pixels.to_vec();
    let mut scratch = LocalLaplacianScratch::new();
    apply_local_laplacian_in_place_with_scratch(&mut out, width, height, cfg, &mut scratch);
    out
}
