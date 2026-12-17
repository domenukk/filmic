//! Clean-room 4-level RGB Gaussian-pyramid edge-aware wide-halo chroma defringer:
//! damps coarse `(R-G, B-G)` where green luminance gradient exceeds `edge_threshold` and pulls
//! wide chromatic fringes smoothly toward unfringed neighborhood chroma, pairing `wide::f32x8`
//! SIMD + Rayon CPU execution 1:1 with `ca_defringe.tmpl.wgsl`.

#[cfg(feature = "gpu")]
use gpu_compute::layout::ShaderType;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use crate::{
    RawDevelopError,
    constants::{
        CA_DEFRINGE_COARSE_DECAY, CA_DEFRINGE_CONF_RAMP, CA_DEFRINGE_DEFAULT_EDGE_THRESHOLD,
        CA_DEFRINGE_DEFAULT_LEVELS, CA_DEFRINGE_MAX_LEVELS, CA_DEFRINGE_MIN_EDGE_THRESHOLD,
        CA_DEFRINGE_WEIGHT_EPS, f32_floor_usize, usize_to_f32,
    },
};

const SIMD_LANES: usize = 8;
const MIN_PYR_DIM: usize = 2;
const BINOM5: [f32; 5] = [0.0625, 0.25, 0.375, 0.25, 0.0625];
const BINOM5_RADIUS: isize = 2;
const EDGE_DILATE_GAIN: f32 = 3.0;
const CHROMA_GRAD_WEIGHT: f32 = 1.5;
const COARSE_EDGE_CONF_DAMP: f32 = 0.85;
const SMOOTHSTEP_THREE: f32 = 3.0;
const SMOOTHSTEP_TWO: f32 = 2.0;
const ASSEMBLE_TX_ODD_START: [f32; SIMD_LANES] = [0.25, 0.75, 0.25, 0.75, 0.25, 0.75, 0.25, 0.75];
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PAR_PIXELS: usize = 2_048;

type PyrTexel = [f32; 4];

/// 48-byte uniform buffer matching `struct CaDefringeUniforms` in `ca_defringe.tmpl.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "gpu", derive(bytemuck::Pod, bytemuck::Zeroable, ShaderType))]
pub struct CaDefringeUniforms {
    /// `[src_w, src_h, dst_w, dst_h]` for the active pyramid pass.
    pub dims: [u32; 4],
    /// `[full_w, full_h, 0, 0]`.
    pub full_dims: [u32; 4],
    /// `[amount, edge_threshold, inv_edge_thresh_sq, 0.0]`.
    pub params: [f32; 4],
}

/// Configuration for the 4-level wide-halo edge-aware chroma defringe pyramid.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct CaDefringeConfig {
    /// Defringe blend strength in `[0.0, 1.0]` (`<= 0.0` triggers zero-cost early no-op).
    pub amount: f32,
    /// Green-gradient edge threshold separating fringed edges from smooth interior chroma.
    pub edge_threshold: f32,
    /// Number of Gaussian pyramid levels (`1..=4`, default `4`).
    pub levels: usize,
}

impl Default for CaDefringeConfig {
    fn default() -> Self {
        Self {
            amount: 0.0,
            edge_threshold: CA_DEFRINGE_DEFAULT_EDGE_THRESHOLD,
            levels: CA_DEFRINGE_DEFAULT_LEVELS,
        }
    }
}

impl CaDefringeConfig {
    /// Creates a [`CaDefringeConfig`] with explicit `amount` (`[0.0, 1.0]`) and `edge_threshold`.
    #[must_use]
    pub fn new(amount: f32, edge_threshold: f32) -> Self {
        Self {
            amount: sanitize_amount(amount),
            edge_threshold: sanitize_threshold(edge_threshold),
            levels: CA_DEFRINGE_DEFAULT_LEVELS,
        }
    }

    /// Returns `true` when chroma defringing is active (`amount > 0.0`).
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.amount.is_finite() && self.amount > 0.0
    }

    /// Computes pyramid level dimensions `L0..L_k` (`1..=4`) for `(width, height)`.
    #[must_use]
    pub fn level_dimensions(&self, width: usize, height: usize) -> Vec<(usize, usize)> {
        if width == 0 || height == 0 {
            return Vec::new();
        }
        let max_levels = self.levels.clamp(1, CA_DEFRINGE_MAX_LEVELS);
        let mut dims = Vec::with_capacity(max_levels);
        let (mut lw, mut lh) = (width, height);
        dims.push((lw, lh));
        while dims.len() < max_levels && (lw > MIN_PYR_DIM || lh > MIN_PYR_DIM) {
            lw = lw.div_ceil(2);
            lh = lh.div_ceil(2);
            dims.push((lw, lh));
        }
        dims
    }

    /// Packs [`CaDefringeUniforms`] for a pass `(src_w, src_h) -> (dst_w, dst_h)` on `(full_w, full_h)`.
    #[must_use]
    pub fn pass_uniforms(
        &self,
        (src_w, src_h): (usize, usize),
        (dst_w, dst_h): (usize, usize),
        (full_w, full_h): (usize, usize),
    ) -> Option<CaDefringeUniforms> {
        let thresh = sanitize_threshold(self.edge_threshold);
        let inv_t2 = 1.0 / (thresh * thresh);
        Some(CaDefringeUniforms {
            dims: [
                u32::try_from(src_w).ok()?,
                u32::try_from(src_h).ok()?,
                u32::try_from(dst_w).ok()?,
                u32::try_from(dst_h).ok()?,
            ],
            full_dims: [
                u32::try_from(full_w).ok()?,
                u32::try_from(full_h).ok()?,
                0,
                0,
            ],
            params: [sanitize_amount(self.amount), thresh, inv_t2, 0.0],
        })
    }
}

#[inline]
fn sanitize_amount(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[inline]
fn sanitize_threshold(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 {
        v.max(CA_DEFRINGE_MIN_EDGE_THRESHOLD)
    } else {
        CA_DEFRINGE_DEFAULT_EDGE_THRESHOLD
    }
}

#[inline]
fn smooth01(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (SMOOTHSTEP_THREE - SMOOTHSTEP_TWO * x)
}

#[inline]
fn smooth01_simd(t: f32x8) -> f32x8 {
    let x = t.max(f32x8::ZERO).min(f32x8::ONE);
    x * x * (f32x8::splat(SMOOTHSTEP_THREE) - f32x8::splat(SMOOTHSTEP_TWO) * x)
}

#[inline]
fn eval_l0_scalar(
    px: [f32; 3],
    (pl, pr, pu, pd): ([f32; 3], [f32; 3], [f32; 3], [f32; 3]),
    inv_t2: f32,
) -> PyrTexel {
    let gx = 0.5 * (pr[1] - pl[1]);
    let gy = 0.5 * (pd[1] - pu[1]);
    let rgx = 0.5 * ((pr[0] - pr[1]) - (pl[0] - pl[1]));
    let rgy = 0.5 * ((pd[0] - pd[1]) - (pu[0] - pu[1]));
    let bgx = 0.5 * ((pr[2] - pr[1]) - (pl[2] - pl[1]));
    let bgy = 0.5 * ((pd[2] - pd[1]) - (pu[2] - pu[1]));
    let luma_grad_sq = gx * gx + gy * gy;
    let chroma_grad_sq = rgx * rgx + rgy * rgy + bgx * bgx + bgy * bgy;
    let wc = (-(luma_grad_sq + CHROMA_GRAD_WEIGHT * chroma_grad_sq) * inv_t2).exp();
    let ev = 1.0 - (-luma_grad_sq * inv_t2).exp();
    [px[0] - px[1], px[2] - px[1], ev, wc]
}

#[inline]
fn load_rgb_simd8(row: &[[f32; 3]], off: usize) -> [f32x8; 3] {
    std::array::from_fn(|ch| f32x8::from(std::array::from_fn(|l| row[off + l][ch])))
}

fn build_l0_level(rgb: &[[f32; 3]], (w, h): (usize, usize), inv_t2: f32) -> Vec<PyrTexel> {
    let mut out = vec![[0.0_f32; 4]; w * h];
    let fill_row = |(y, dst_row): (usize, &mut [PyrTexel])| {
        let row_c = &rgb[y * w..(y + 1) * w];
        let row_u = &rgb[y.saturating_sub(1) * w..(y.saturating_sub(1) + 1) * w];
        let row_d = &rgb[(y + 1).min(h - 1) * w..((y + 1).min(h - 1) + 1) * w];
        let neg_inv_t2 = f32x8::splat(-inv_t2);
        let half = f32x8::splat(0.5);
        let cw_v = f32x8::splat(CHROMA_GRAD_WEIGHT);

        let mut x0 = 0_usize;
        if w >= SIMD_LANES + 2 {
            x0 = 1;
            dst_row[0] = eval_l0_scalar(row_c[0], (row_c[0], row_c[1], row_u[0], row_d[0]), inv_t2);
            while x0 + SIMD_LANES < w {
                let ctr = load_rgb_simd8(row_c, x0);
                let left = load_rgb_simd8(row_c, x0 - 1);
                let right = load_rgb_simd8(row_c, x0 + 1);
                let up = load_rgb_simd8(row_u, x0);
                let down = load_rgb_simd8(row_d, x0);
                let gx = half * (right[1] - left[1]);
                let gy = half * (down[1] - up[1]);
                let rgx = half * ((right[0] - right[1]) - (left[0] - left[1]));
                let rgy = half * ((down[0] - down[1]) - (up[0] - up[1]));
                let bgx = half * ((right[2] - right[1]) - (left[2] - left[1]));
                let bgy = half * ((down[2] - down[1]) - (up[2] - up[1]));
                let luma_grad_sq = gx * gx + gy * gy;
                let chroma_grad_sq = rgx * rgx + rgy * rgy + bgx * bgx + bgy * bgy;
                let wc = ((luma_grad_sq + cw_v * chroma_grad_sq) * neg_inv_t2).exp();
                let ev = f32x8::ONE - (luma_grad_sq * neg_inv_t2).exp();
                let (rg_a, bg_a, ev_a, wc_a) = (
                    (ctr[0] - ctr[1]).to_array(),
                    (ctr[2] - ctr[1]).to_array(),
                    ev.to_array(),
                    wc.to_array(),
                );
                for l in 0..SIMD_LANES {
                    dst_row[x0 + l] = [rg_a[l], bg_a[l], ev_a[l], wc_a[l]];
                }
                x0 += SIMD_LANES;
            }
        }
        for x in x0..w {
            dst_row[x] = eval_l0_scalar(
                row_c[x],
                (
                    row_c[x.saturating_sub(1)],
                    row_c[(x + 1).min(w - 1)],
                    row_u[x],
                    row_d[x],
                ),
                inv_t2,
            );
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if w * h >= MIN_PAR_PIXELS {
        out.par_chunks_exact_mut(w).enumerate().for_each(fill_row);
        return out;
    }
    out.chunks_exact_mut(w).enumerate().for_each(fill_row);
    out
}

#[inline]
fn downsample_scalar_px(srows: &[&[PyrTexel]; 5], sw: usize, dx_out: usize) -> PyrTexel {
    let cx = dx_out * 2;
    let (mut rg_acc, mut bg_acc, mut edge_acc, mut w_acc) = (0.0_f32, 0.0, 0.0, 0.0);
    for (ky, &wy) in BINOM5.iter().enumerate() {
        let srow = srows[ky];
        for (kx, &wx) in BINOM5.iter().enumerate() {
            let bw = wy * wx;
            let sx = cx
                .saturating_add_signed(kx.cast_signed() - BINOM5_RADIUS)
                .min(sw - 1);
            let tap = srow[sx];
            let tw = bw * tap[3];
            rg_acc += tap[0] * tw;
            bg_acc += tap[1] * tw;
            edge_acc += tap[2] * bw;
            w_acc += tw;
        }
    }
    let edge_c = (edge_acc * EDGE_DILATE_GAIN).clamp(0.0, 1.0);
    if w_acc <= CA_DEFRINGE_WEIGHT_EPS {
        [0.0, 0.0, edge_c, 0.0]
    } else {
        let damp = 1.0 - edge_c;
        let wc = w_acc.clamp(0.0, 1.0);
        let w_comp = 1.0 - wc;
        [
            (rg_acc / w_acc) * damp,
            (bg_acc / w_acc) * damp,
            edge_c,
            (1.0 - w_comp * w_comp) * (1.0 - COARSE_EDGE_CONF_DAMP * edge_c),
        ]
    }
}

fn downsample_simd8_interior(srows: &[&[PyrTexel]; 5], dx0: usize, dst: &mut [PyrTexel]) {
    let (mut rg_acc, mut bg_acc, mut edge_acc, mut w_acc) =
        (f32x8::ZERO, f32x8::ZERO, f32x8::ZERO, f32x8::ZERO);
    let base_cx = dx0 * 2 - 2;
    for (ky, &wy) in BINOM5.iter().enumerate() {
        let srow = srows[ky];
        for (kx, &wx) in BINOM5.iter().enumerate() {
            let bw = f32x8::splat(wy * wx);
            let off = base_cx + kx;
            let t0 = f32x8::from(std::array::from_fn(|l| srow[off + 2 * l][0]));
            let t1 = f32x8::from(std::array::from_fn(|l| srow[off + 2 * l][1]));
            let t2 = f32x8::from(std::array::from_fn(|l| srow[off + 2 * l][2]));
            let t3 = f32x8::from(std::array::from_fn(|l| srow[off + 2 * l][3]));
            let tw = bw * t3;
            rg_acc += t0 * tw;
            bg_acc += t1 * tw;
            edge_acc += t2 * bw;
            w_acc += tw;
        }
    }
    let edge_c = (edge_acc * f32x8::splat(EDGE_DILATE_GAIN))
        .max(f32x8::ZERO)
        .min(f32x8::ONE);
    let valid = w_acc.simd_gt(f32x8::splat(CA_DEFRINGE_WEIGHT_EPS));
    let safe_w = valid.bitselect(w_acc, f32x8::ONE);
    let damp = f32x8::ONE - edge_c;
    let wc = w_acc.max(f32x8::ZERO).min(f32x8::ONE);
    let w_comp = f32x8::ONE - wc;
    let rg_out = valid.bitselect((rg_acc / safe_w) * damp, f32x8::ZERO);
    let bg_out = valid.bitselect((bg_acc / safe_w) * damp, f32x8::ZERO);
    let w_out = valid.bitselect(
        (f32x8::ONE - w_comp * w_comp)
            * (f32x8::ONE - f32x8::splat(COARSE_EDGE_CONF_DAMP) * edge_c),
        f32x8::ZERO,
    );
    let (rg_a, bg_a, ec_a, wo_a) = (
        rg_out.to_array(),
        bg_out.to_array(),
        edge_c.to_array(),
        w_out.to_array(),
    );
    for l in 0..SIMD_LANES {
        dst[dx0 + l] = [rg_a[l], bg_a[l], ec_a[l], wo_a[l]];
    }
}

fn downsample_pyramid_level(
    src: &[PyrTexel],
    (sw, sh): (usize, usize),
    (dw, dh): (usize, usize),
) -> Vec<PyrTexel> {
    let mut out = vec![[0.0_f32; 4]; dw * dh];
    let fill_row = |(dy_out, dst_row): (usize, &mut [PyrTexel])| {
        let cy = dy_out * 2;
        let srows: [&[PyrTexel]; 5] = std::array::from_fn(|ky| {
            let sy = cy
                .saturating_add_signed(ky.cast_signed() - BINOM5_RADIUS)
                .min(sh - 1);
            &src[sy * sw..(sy + 1) * sw]
        });
        let mut dx0 = 0_usize;
        if dw > SIMD_LANES + 1 && sw >= 2 * (SIMD_LANES + 1) {
            dst_row[0] = downsample_scalar_px(&srows, sw, 0);
            dx0 = 1;
            while dx0 + SIMD_LANES <= dw && 2 * (dx0 + SIMD_LANES - 1) + 2 < sw {
                downsample_simd8_interior(&srows, dx0, dst_row);
                dx0 += SIMD_LANES;
            }
        }
        for (dx_out, slot) in dst_row.iter_mut().enumerate().take(dw).skip(dx0) {
            *slot = downsample_scalar_px(&srows, sw, dx_out);
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if dw * dh >= MIN_PAR_PIXELS {
        out.par_chunks_exact_mut(dw).enumerate().for_each(fill_row);
        return out;
    }
    out.chunks_exact_mut(dw).enumerate().for_each(fill_row);
    out
}

#[inline]
fn sample_pyr_premul_bilinear(
    src: &[PyrTexel],
    (sw, sh): (usize, usize),
    fx: f32,
    fy: f32,
) -> PyrTexel {
    let cx = fx.clamp(0.0, usize_to_f32(sw - 1));
    let cy = fy.clamp(0.0, usize_to_f32(sh - 1));
    let x0 = f32_floor_usize(cx).min(sw - 1);
    let y0 = f32_floor_usize(cy).min(sh - 1);
    let x1 = (x0 + 1).min(sw - 1);
    let y1 = (y0 + 1).min(sh - 1);
    let tx = cx - usize_to_f32(x0);
    let ty = cy - usize_to_f32(y0);

    let premul = |p: PyrTexel| [p[0] * p[3], p[1] * p[3], p[2], p[3]];
    let q00 = premul(src[y0 * sw + x0]);
    let q10 = premul(src[y0 * sw + x1]);
    let q01 = premul(src[y1 * sw + x0]);
    let q11 = premul(src[y1 * sw + x1]);
    std::array::from_fn(|c| {
        let top = q00[c] + (q10[c] - q00[c]) * tx;
        let bot = q01[c] + (q11[c] - q01[c]) * tx;
        top + (bot - top) * ty
    })
}

#[inline]
fn assemble_scalar_px(
    coarse: &[PyrTexel],
    (sw, sh): (usize, usize),
    f: PyrTexel,
    x: usize,
    fy: f32,
) -> PyrTexel {
    let fx = f32::midpoint(usize_to_f32(x), 0.5) - 0.5;
    let up = sample_pyr_premul_bilinear(coarse, (sw, sh), fx, fy);
    let halo_edge = f[2].max(up[2].clamp(0.0, 1.0) * CA_DEFRINGE_COARSE_DECAY);
    if up[3] <= CA_DEFRINGE_WEIGHT_EPS {
        [f[0], f[1], halo_edge, f[3]]
    } else {
        let rg_up = up[0] / up[3];
        let bg_up = up[1] / up[3];
        let w_up = up[3] * CA_DEFRINGE_COARSE_DECAY;
        let pull = halo_edge.clamp(0.0, 1.0) * smooth01(up[3] / CA_DEFRINGE_CONF_RAMP);
        [
            f[0] + (rg_up - f[0]) * pull,
            f[1] + (bg_up - f[1]) * pull,
            halo_edge,
            f[3].max(w_up),
        ]
    }
}

fn assemble_simd8_interior(
    (c_row0, c_row1): (&[PyrTexel], &[PyrTexel]),
    frac_y: f32x8,
    frow: &[PyrTexel],
    x0: usize,
    dst_row: &mut [PyrTexel],
) {
    let frac_x = f32x8::from(ASSEMBLE_TX_ODD_START);
    let c0 = (x0 - 1) >> 1;
    let load_premul = |row: &[PyrTexel], delta: usize| -> [f32x8; 4] {
        let p0 = f32x8::from(std::array::from_fn(|l| row[c0 + (l >> 1) + delta][0]));
        let p1 = f32x8::from(std::array::from_fn(|l| row[c0 + (l >> 1) + delta][1]));
        let p2 = f32x8::from(std::array::from_fn(|l| row[c0 + (l >> 1) + delta][2]));
        let p3 = f32x8::from(std::array::from_fn(|l| row[c0 + (l >> 1) + delta][3]));
        [p0 * p3, p1 * p3, p2, p3]
    };
    let q00 = load_premul(c_row0, 0);
    let q10 = load_premul(c_row0, 1);
    let q01 = load_premul(c_row1, 0);
    let q11 = load_premul(c_row1, 1);
    let up: [f32x8; 4] = std::array::from_fn(|c| {
        let top = q00[c] + (q10[c] - q00[c]) * frac_x;
        let bot = q01[c] + (q11[c] - q01[c]) * frac_x;
        top + (bot - top) * frac_y
    });
    let f: [f32x8; 4] =
        std::array::from_fn(|c| f32x8::from(std::array::from_fn(|l| frow[x0 + l][c])));
    let decay_v = f32x8::splat(CA_DEFRINGE_COARSE_DECAY);
    let halo_edge = f[2].max(up[2].max(f32x8::ZERO).min(f32x8::ONE) * decay_v);
    let valid = up[3].simd_gt(f32x8::splat(CA_DEFRINGE_WEIGHT_EPS));
    let safe_w = valid.bitselect(up[3], f32x8::ONE);
    let rg_up = up[0] / safe_w;
    let bg_up = up[1] / safe_w;
    let w_up = up[3] * decay_v;
    let pull = halo_edge.max(f32x8::ZERO).min(f32x8::ONE)
        * smooth01_simd(up[3] / f32x8::splat(CA_DEFRINGE_CONF_RAMP));
    let rg_out = valid.bitselect(f[0] + (rg_up - f[0]) * pull, f[0]);
    let bg_out = valid.bitselect(f[1] + (bg_up - f[1]) * pull, f[1]);
    let w_out = valid.bitselect(f[3].max(w_up), f[3]);
    let (rg_a, bg_a, he_a, wo_a) = (
        rg_out.to_array(),
        bg_out.to_array(),
        halo_edge.to_array(),
        w_out.to_array(),
    );
    for l in 0..SIMD_LANES {
        dst_row[x0 + l] = [rg_a[l], bg_a[l], he_a[l], wo_a[l]];
    }
}

fn assemble_pyramid_level(
    coarse: &[PyrTexel],
    fine: &[PyrTexel],
    (sw, sh): (usize, usize),
    (dw, dh): (usize, usize),
) -> Vec<PyrTexel> {
    let mut out = vec![[0.0_f32; 4]; dw * dh];
    let fill_row = |(y, dst_row): (usize, &mut [PyrTexel])| {
        let fy = f32::midpoint(usize_to_f32(y), 0.5) - 0.5;
        let cy = fy.clamp(0.0, usize_to_f32(sh - 1));
        let y0 = f32_floor_usize(cy).min(sh - 1);
        let y1 = (y0 + 1).min(sh - 1);
        let ty_v = f32x8::splat(cy - usize_to_f32(y0));
        let c_row0 = &coarse[y0 * sw..(y0 + 1) * sw];
        let c_row1 = &coarse[y1 * sw..(y1 + 1) * sw];
        let frow = &fine[y * dw..(y + 1) * dw];

        let mut x0 = 0_usize;
        if dw > SIMD_LANES && sw >= 5 {
            dst_row[0] = assemble_scalar_px(coarse, (sw, sh), frow[0], 0, fy);
            x0 = 1;
            while x0 + SIMD_LANES <= dw && ((x0 - 1) >> 1) + 4 < sw {
                assemble_simd8_interior((c_row0, c_row1), ty_v, frow, x0, dst_row);
                x0 += SIMD_LANES;
            }
        }
        for x in x0..dw {
            dst_row[x] = assemble_scalar_px(coarse, (sw, sh), frow[x], x, fy);
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if dw * dh >= MIN_PAR_PIXELS {
        out.par_chunks_exact_mut(dw).enumerate().for_each(fill_row);
        return out;
    }
    out.chunks_exact_mut(dw).enumerate().for_each(fill_row);
    out
}

fn apply_defringe_final_in_place(rgb: &mut [[f32; 3]], assembled_l0: &[PyrTexel], amount: f32) {
    let amt_v = f32x8::splat(amount);
    let apply_blk = |(dst_blk, pyr_blk): (&mut [[f32; 3]; SIMD_LANES], &[PyrTexel; SIMD_LANES])| {
        let r = f32x8::from(dst_blk.map(|p| p[0]));
        let g = f32x8::from(dst_blk.map(|p| p[1]));
        let b = f32x8::from(dst_blk.map(|p| p[2]));
        let rg_sm = f32x8::from(pyr_blk.map(|p| p[0]));
        let bg_sm = f32x8::from(pyr_blk.map(|p| p[1]));
        let halo = f32x8::from(pyr_blk.map(|p| p[2]))
            .max(f32x8::ZERO)
            .min(f32x8::ONE);
        let blend = (amt_v * halo).max(f32x8::ZERO).min(f32x8::ONE);
        let rg0 = r - g;
        let bg0 = b - g;
        let r_out = (g + rg0 + (rg_sm - rg0) * blend).to_array();
        let g_out = g.to_array();
        let b_out = (g + bg0 + (bg_sm - bg0) * blend).to_array();
        for l in 0..SIMD_LANES {
            dst_blk[l] = [r_out[l], g_out[l], b_out[l]];
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    let pixel_count = rgb.len();
    let (db, dr) = rgb.as_chunks_mut::<SIMD_LANES>();
    let (pb, pr) = assembled_l0.as_chunks::<SIMD_LANES>();
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if pixel_count >= MIN_PAR_PIXELS {
        db.par_iter_mut().zip(pb.par_iter()).for_each(apply_blk);
    } else {
        db.iter_mut().zip(pb).for_each(apply_blk);
    }
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    db.iter_mut().zip(pb).for_each(apply_blk);
    for (px, &ap) in dr.iter_mut().zip(pr) {
        let rg0 = px[0] - px[1];
        let bg0 = px[2] - px[1];
        let blend = (amount * ap[2].clamp(0.0, 1.0)).clamp(0.0, 1.0);
        let rg_new = rg0 + (ap[0] - rg0) * blend;
        let bg_new = bg0 + (ap[1] - bg0) * blend;
        *px = [px[1] + rg_new, px[1], px[1] + bg_new];
    }
}

fn run_ca_defringe_validated(
    rgb: &mut [[f32; 3]],
    width: usize,
    height: usize,
    cfg: &CaDefringeConfig,
) {
    if !cfg.is_active() {
        return;
    }
    let levels = cfg.level_dimensions(width, height);
    if levels.is_empty() {
        return;
    }
    let thresh = sanitize_threshold(cfg.edge_threshold);
    let inv_t2 = 1.0 / (thresh * thresh);
    let mut pyr = Vec::with_capacity(levels.len());
    pyr.push(build_l0_level(rgb, (width, height), inv_t2));
    for lvl in 1..levels.len() {
        let next = downsample_pyramid_level(&pyr[lvl - 1], levels[lvl - 1], levels[lvl]);
        pyr.push(next);
    }
    let Some(mut cur) = pyr.pop() else {
        return;
    };
    for lvl in (0..levels.len() - 1).rev() {
        cur = assemble_pyramid_level(&cur, &pyr[lvl], levels[lvl + 1], levels[lvl]);
    }
    apply_defringe_final_in_place(rgb, &cur, sanitize_amount(cfg.amount));
}

/// Fallible 4-level wide-halo edge-aware chroma defringing in place on a linear `[f32; 3]` RGB
/// plane using `wide::f32x8` SIMD + Rayon, matching `ca_defringe.tmpl.wgsl` 1:1.
///
/// # Errors
///
/// Returns [`RawDevelopError::InvalidDimensions`] when `width * height == 0` or overflows, and
/// [`RawDevelopError::BufferTooShort`] when `rgb.len() < width * height`.
pub fn try_cpu_ca_defringe_in_place(
    rgb: &mut [[f32; 3]],
    width: usize,
    height: usize,
    cfg: &CaDefringeConfig,
) -> Result<(), RawDevelopError> {
    let count = width
        .checked_mul(height)
        .filter(|&n| n > 0)
        .ok_or_else(|| {
            RawDevelopError::InvalidDimensions(format!(
                "ca defringe dimensions {width}x{height} must be positive"
            ))
        })?;
    if rgb.len() < count {
        return Err(RawDevelopError::BufferTooShort {
            actual: rgb.len(),
            expected: count,
        });
    }
    run_ca_defringe_validated(&mut rgb[..count], width, height, cfg);
    Ok(())
}

/// Fallible allocating wrapper around [`try_cpu_ca_defringe_in_place`].
///
/// # Errors
///
/// Returns [`RawDevelopError::InvalidDimensions`] or [`RawDevelopError::BufferTooShort`] if
/// dimensions or buffer length are invalid.
pub fn try_cpu_ca_defringe_rgb_f32(
    rgb: &[[f32; 3]],
    width: usize,
    height: usize,
    cfg: &CaDefringeConfig,
) -> Result<Vec<[f32; 3]>, RawDevelopError> {
    let count = width
        .checked_mul(height)
        .filter(|&n| n > 0)
        .ok_or_else(|| {
            RawDevelopError::InvalidDimensions(format!(
                "ca defringe dimensions {width}x{height} must be positive"
            ))
        })?;
    if rgb.len() < count {
        return Err(RawDevelopError::BufferTooShort {
            actual: rgb.len(),
            expected: count,
        });
    }
    let mut out = rgb[..count].to_vec();
    run_ca_defringe_validated(&mut out, width, height, cfg);
    Ok(out)
}

/// Applies 4-level wide-halo edge-aware chroma defringing in place on a linear `[f32; 3]` RGB
/// plane using `wide::f32x8` SIMD + Rayon, matching `ca_defringe.tmpl.wgsl` 1:1.
pub fn cpu_ca_defringe_in_place(
    rgb: &mut [[f32; 3]],
    width: usize,
    height: usize,
    cfg: &CaDefringeConfig,
) {
    let Some(count) = width.checked_mul(height).filter(|&n| n > 0) else {
        return;
    };
    if rgb.len() < count {
        return;
    }
    run_ca_defringe_validated(&mut rgb[..count], width, height, cfg);
}

/// Allocating wrapper around [`cpu_ca_defringe_in_place`].
#[must_use]
pub fn cpu_ca_defringe_rgb_f32(
    rgb: &[[f32; 3]],
    width: usize,
    height: usize,
    cfg: &CaDefringeConfig,
) -> Vec<[f32; 3]> {
    let n = width.saturating_mul(height).min(rgb.len());
    let mut out = rgb[..n].to_vec();
    cpu_ca_defringe_in_place(&mut out, width, height, cfg);
    out
}
