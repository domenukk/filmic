//! 3-channel WB-adaptive Generalized Anscombe VST, orthonormal unit-variance `Y0U0V0` 3/5-scale
//! `B3`-spline Edge-Avoiding À-Trous Wavelets (`step = 1..16`, `125×125 px` receptive field),
//! separate Luma vs Chroma soft-thresholding, and exact unbiased `Mäkitalo`-Foi algebraic inverse
//! VST (`wide::f32x8` SIMD + Rayon), paired 1:1 with `denoise_vst_atrous.tmpl.wgsl`.

use dng_io::DngNoiseModel;
#[cfg(feature = "gpu")]
use gpu_compute::layout::ShaderType;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use crate::constants::{
    VST_ANSCOMBE_OFFSET, VST_ATROUS_FULL_SCALES, VST_ATROUS_PREVIEW_SCALES, VST_B3_BAND_NORMS,
    VST_B3_COARSE_WEIGHT, VST_B3_IMPULSE_WEIGHTS, VST_CHROMA_EDGE_WEIGHT, VST_EDGE_STOP_TAU,
    VST_INV_ASYMP_Z, VST_INV_QUAD_COEFF, VST_INV_ZERO_FLOOR_Z, VST_MIN_NOISE_A, VST_OPP_INV_SQRT2,
    VST_OPP_INV_SQRT3, VST_OPP_INV_SQRT6, VST_SQRT_1_5,
};

const SIMD_LANES: usize = 8;
const B3_TAPS: [f32; 5] = [0.0625, 0.25, 0.375, 0.25, 0.0625];
const WEIGHT_FLOOR: f32 = 1.0e-8;
const TWO_INV_SQRT6: f32 = 2.0 * VST_OPP_INV_SQRT6;
const INV_C1: f32 = 0.25 * VST_SQRT_1_5;
const INV_C2: f32 = 1.375;
const INV_C3: f32 = 0.625 * VST_SQRT_1_5;
const INV_OFF_MF: f32 = 0.125;
const LUMA_GAINS: [f32; VST_ATROUS_FULL_SCALES] = [2.15, 1.60, 0.0, 0.0, 0.0];
const CHROMA_GAINS: [f32; VST_ATROUS_FULL_SCALES] = [3.20, 5.50, 11.0, 18.0, 24.0];
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PAR_PIXELS: usize = 2_048;

/// Dyadic à-trous wavelet decomposition depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WaveletScaleMode {
    /// Fast 3-scale (`step = 1, 2, 4`, `29×29 px` span) pass for interactive previews.
    Preview3Scale,
    /// Full 5-scale (`step = 1, 2, 4, 8, 16`, `125×125 px` span) pass for full captures.
    Full5Scale,
}

impl WaveletScaleMode {
    /// Active dyadic scale count (`3` or `5`).
    #[must_use]
    pub const fn num_scales(self) -> usize {
        match self {
            Self::Preview3Scale => VST_ATROUS_PREVIEW_SCALES,
            Self::Full5Scale => VST_ATROUS_FULL_SCALES,
        }
    }
}

/// 144-byte GPU uniform buffer matching `struct WaveletDenoiseUniforms` in `denoise_vst_atrous.tmpl.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "gpu", derive(bytemuck::Pod, bytemuck::Zeroable, ShaderType))]
pub struct WaveletDenoiseUniforms {
    /// `[width, height, step_px, apply_rec2020_transform]`.
    pub dims_step_flags: [u32; 4],
    /// `[inv_a_r, inv_a_g, inv_a_b, residual_var_rho]`.
    pub inv_a_and_rho: [f32; 4],
    /// `[anscombe_off_r, anscombe_off_g, anscombe_off_b, inv_tau_edge_sq]`.
    pub anscombe_off_and_tau: [f32; 4],
    /// `[a_tilde_r, a_tilde_g, a_tilde_b, chroma_edge_weight]`.
    pub a_tilde_and_cw: [f32; 4],
    /// `[pedestal_r, pedestal_g, pedestal_b, thresh_y]`.
    pub pedestal_and_ty: [f32; 4],
    /// `[thresh_uv, 0.0, 0.0, 0.0]`.
    pub thresh_uv_pad: [f32; 4],
    /// Optional fused `cam_to_rec2020_d65 * ev_gain` row 0.
    pub cam_to_rec2020_row0: [f32; 4],
    /// Optional fused `cam_to_rec2020_d65 * ev_gain` row 1.
    pub cam_to_rec2020_row1: [f32; 4],
    /// Optional fused `cam_to_rec2020_d65 * ev_gain` row 2.
    pub cam_to_rec2020_row2: [f32; 4],
}

/// Configuration for Generalized Anscombe VST + `Y0U0V0` Edge-Avoiding À-Trous Wavelet denoising.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaveletDenoiseConfig {
    /// Per-channel WB-scaled shot-noise slopes `[a_R, a_G, a_B]`.
    pub a_tilde_rgb: [f32; 3],
    /// Per-channel WB-scaled read-noise variances `[b_R, b_G, b_B]`.
    pub b_tilde_rgb: [f32; 3],
    /// Luminance denoising strength (`[0.0, 1.0]`).
    pub denoise_luma: f32,
    /// Chrominance denoising strength (`[0.0, 1.0]`).
    pub denoise_chroma: f32,
    /// Fine-grain detail preservation factor (`[0.0, 1.0]`).
    pub luma_detail_preserve: f32,
    /// Number of dyadic wavelet scales (`3` or `5`).
    pub scale_mode: WaveletScaleMode,
    /// Edge-stopping range parameter `tau_edge` (default `3.6`).
    pub edge_stop_tau: f32,
    /// Relative chrominance edge weight (default `0.12`).
    pub chroma_edge_weight: f32,
}

fn approx_erfc(x: f32) -> f32 {
    let cx = x.max(0.0);
    if cx >= 6.0 {
        return 0.0;
    }
    let t = 1.0 / (1.0 + 0.327_591_1 * cx);
    let poly = ((((1.061_405_4 * t - 1.453_152_1) * t + 1.421_413_8) * t - 0.284_496_72) * t
        + 0.254_829_6)
        * t;
    (poly * (-cx * cx).exp()).clamp(0.0, 1.0)
}

fn retained_variance(thresh: &[f32; VST_ATROUS_FULL_SCALES], n_scales: usize) -> f32 {
    let mut ret = VST_B3_COARSE_WEIGHT;
    for s in 0..VST_ATROUS_FULL_SCALES {
        let g = if s < n_scales {
            approx_erfc((thresh[s] / VST_B3_BAND_NORMS[s].max(WEIGHT_FLOOR)) * VST_OPP_INV_SQRT2)
        } else {
            1.0
        };
        ret += VST_B3_IMPULSE_WEIGHTS[s] * g * g;
    }
    ret.clamp(0.0, 1.0)
}

impl WaveletDenoiseConfig {
    /// Builds [`WaveletDenoiseConfig`] from a [`DngNoiseModel`], luma/chroma strengths, detail
    /// preservation factor, and [`WaveletScaleMode`].
    #[must_use]
    pub fn from_noise_model(
        noise: DngNoiseModel,
        denoise_luma: f32,
        denoise_chroma: f32,
        luma_detail_preserve: f32,
        scale_mode: WaveletScaleMode,
    ) -> Self {
        let clean = |v: f32| {
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        Self {
            a_tilde_rgb: noise.noise_a_rgb.map(|a| a.max(VST_MIN_NOISE_A)),
            b_tilde_rgb: noise.noise_b_rgb.map(|b| b.max(0.0)),
            denoise_luma: clean(denoise_luma),
            denoise_chroma: clean(denoise_chroma),
            luma_detail_preserve: clean(luma_detail_preserve),
            scale_mode,
            edge_stop_tau: VST_EDGE_STOP_TAU,
            chroma_edge_weight: VST_CHROMA_EDGE_WEIGHT,
        }
    }

    /// Returns `true` when either luminance or chrominance denoising is active.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.denoise_luma > 0.0 || self.denoise_chroma > 0.0
    }

    /// Per-scale `(thresh_y, thresh_uv)` soft-thresholding pairs.
    #[must_use]
    pub fn scale_thresholds(
        &self,
    ) -> ([f32; VST_ATROUS_FULL_SCALES], [f32; VST_ATROUS_FULL_SCALES]) {
        let eff_y = self.denoise_luma * (1.0 - 0.5 * self.luma_detail_preserve).clamp(0.25, 1.0);
        (
            std::array::from_fn(|s| eff_y * LUMA_GAINS[s] * VST_B3_BAND_NORMS[s]),
            std::array::from_fn(|s| self.denoise_chroma * CHROMA_GAINS[s] * VST_B3_BAND_NORMS[s]),
        )
    }

    /// Residual unit-noise variance fraction `rho in [0, 1]` for unbiased inverse VST.
    #[must_use]
    pub fn residual_variance_rho(&self) -> f32 {
        let (ty, tuv) = self.scale_thresholds();
        let n = self.scale_mode.num_scales();
        ((retained_variance(&ty, n) + 2.0 * retained_variance(&tuv, n)) / 3.0).clamp(0.0, 1.0)
    }

    /// Packs [`WaveletDenoiseUniforms`] for `scale_idx` and optional `(cam_to_rec2020, ev_gain)`.
    #[must_use]
    pub fn to_gpu_uniforms(
        &self,
        width: u32,
        height: u32,
        scale_idx: usize,
        rec2020_transform: Option<(&[[f32; 3]; 3], f32)>,
    ) -> WaveletDenoiseUniforms {
        let at = self.a_tilde_rgb.map(|a| a.max(VST_MIN_NOISE_A));
        let bt = self.b_tilde_rgb.map(|b| b.max(0.0));
        let ia = at.map(|a| 1.0 / a);
        let ped: [f32; 3] = std::array::from_fn(|c| bt[c] * ia[c] * ia[c]);
        let off: [f32; 3] = std::array::from_fn(|c| VST_ANSCOMBE_OFFSET + ped[c]);
        let (ty, tuv) = self.scale_thresholds();
        let s = scale_idx.min(VST_ATROUS_FULL_SCALES - 1);
        let step = 1_u32 << u32::try_from(s).unwrap_or(0);
        let inv_tau = 1.0 / (self.edge_stop_tau * self.edge_stop_tau).max(WEIGHT_FLOOR);
        let (flag, r0, r1, r2) = rec2020_transform.map_or(
            (
                0_u32,
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
            ),
            |(m, ev)| {
                (
                    1_u32,
                    [m[0][0] * ev, m[0][1] * ev, m[0][2] * ev, 0.0],
                    [m[1][0] * ev, m[1][1] * ev, m[1][2] * ev, 0.0],
                    [m[2][0] * ev, m[2][1] * ev, m[2][2] * ev, 0.0],
                )
            },
        );
        WaveletDenoiseUniforms {
            dims_step_flags: [width, height, step, flag],
            inv_a_and_rho: [ia[0], ia[1], ia[2], self.residual_variance_rho()],
            anscombe_off_and_tau: [off[0], off[1], off[2], inv_tau],
            a_tilde_and_cw: [at[0], at[1], at[2], self.chroma_edge_weight],
            pedestal_and_ty: [ped[0], ped[1], ped[2], ty[s]],
            thresh_uv_pad: [tuv[s], 0.0, 0.0, 0.0],
            cam_to_rec2020_row0: r0,
            cam_to_rec2020_row1: r1,
            cam_to_rec2020_row2: r2,
        }
    }
}

fn forward_vst_plane(plane: &[[f32; 3]], ia: [f32; 3], off: [f32; 3]) -> Vec<[f32; 3]> {
    let mut out = vec![[0.0_f32; 3]; plane.len()];
    let fwd_blk = |(db, sb): (&mut [[f32; 3]; 8], &[[f32; 3]; 8])| {
        let two = f32x8::splat(2.0);
        let zc = |c: usize| {
            two * (f32x8::from(sb.map(|p| p[c])) * f32x8::splat(ia[c]) + f32x8::splat(off[c]))
                .max(f32x8::ZERO)
                .sqrt()
        };
        let (zr, zg, zb) = (zc(0), zc(1), zc(2));
        let y0 = (f32x8::splat(VST_OPP_INV_SQRT3) * (zr + zg + zb)).to_array();
        let u0 = (f32x8::splat(VST_OPP_INV_SQRT2) * (zr - zb)).to_array();
        let v0 = (f32x8::splat(VST_OPP_INV_SQRT6) * (zr + zb) - f32x8::splat(TWO_INV_SQRT6) * zg)
            .to_array();
        *db = std::array::from_fn(|l| [y0[l], u0[l], v0[l]]);
    };
    let (sb, sr) = plane.as_chunks::<SIMD_LANES>();
    let (db, dr) = out.as_chunks_mut::<SIMD_LANES>();
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if plane.len() >= MIN_PAR_PIXELS {
        db.par_iter_mut().zip(sb.par_iter()).for_each(fwd_blk);
    } else {
        db.iter_mut().zip(sb).for_each(fwd_blk);
    }
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    db.iter_mut().zip(sb).for_each(fwd_blk);
    for (d, &p) in dr.iter_mut().zip(sr) {
        let z = [0, 1, 2].map(|c| 2.0 * (p[c] * ia[c] + off[c]).max(0.0).sqrt());
        *d = [
            VST_OPP_INV_SQRT3 * (z[0] + z[1] + z[2]),
            VST_OPP_INV_SQRT2 * (z[0] - z[2]),
            VST_OPP_INV_SQRT6 * (z[0] + z[2]) - TWO_INV_SQRT6 * z[1],
        ];
    }
    out
}

fn atrous_row(
    cur: &[[f32; 3]],
    (w, h, py, step): (usize, usize, usize, isize),
    (inv_tau, cw, ty, tuv): (f32, f32, f32, f32),
    dst_next: &mut [[f32; 3]],
    dst_acc: &mut [[f32; 3]],
) {
    let (mx, my) = (
        w.saturating_sub(1).cast_signed(),
        h.saturating_sub(1).cast_signed(),
    );
    let rows: [&[[f32; 3]]; 5] = std::array::from_fn(|ky| {
        let sy = (py.cast_signed() + (ky.cast_signed() - 2) * step)
            .clamp(0, my)
            .cast_unsigned();
        &cur[sy * w..(sy + 1) * w]
    });
    let (ntv, cwv, tyv, tuvv) = (
        f32x8::splat(-inv_tau),
        f32x8::splat(cw),
        f32x8::splat(ty),
        f32x8::splat(tuv),
    );
    let shrink_v = |v: f32x8, t: f32x8| (v.abs() - t).max(f32x8::ZERO).copysign(v);
    let shrink_s = |v: f32, t: f32| (v.abs() - t).max(0.0).copysign(v);
    let mut x0 = 0;
    while x0 + SIMD_LANES <= w {
        let c0 = f32x8::from(std::array::from_fn(|l| rows[2][x0 + l][0]));
        let c1 = f32x8::from(std::array::from_fn(|l| rows[2][x0 + l][1]));
        let c2 = f32x8::from(std::array::from_fn(|l| rows[2][x0 + l][2]));
        let (mut sy, mut su, mut sv, mut sw) = (f32x8::ZERO, f32x8::ZERO, f32x8::ZERO, f32x8::ZERO);
        for (ky, &wy) in B3_TAPS.iter().enumerate() {
            for (kx, &wx) in B3_TAPS.iter().enumerate() {
                let bdx = x0.cast_signed() + (kx.cast_signed() - 2) * step;
                let (mut t0, mut t1, mut t2) = ([0.0; 8], [0.0; 8], [0.0; 8]);
                for l in 0..SIMD_LANES {
                    let q = rows[ky][(bdx + l.cast_signed()).clamp(0, mx).cast_unsigned()];
                    (t0[l], t1[l], t2[l]) = (q[0], q[1], q[2]);
                }
                let (qy, qu, qv) = (f32x8::from(t0), f32x8::from(t1), f32x8::from(t2));
                let (dy, du, dv) = (qy - c0, qu - c1, qv - c2);
                let wt =
                    f32x8::splat(wy * wx) * ((dy * dy + cwv * (du * du + dv * dv)) * ntv).exp();
                (sy, su, sv, sw) = (sy + qy * wt, su + qu * wt, sv + qv * wt, sw + wt);
            }
        }
        let iw = f32x8::ONE / sw.max(f32x8::splat(WEIGHT_FLOOR));
        let (ny, nu, nv) = (sy * iw, su * iw, sv * iw);
        let (dy, du, dv) = (
            shrink_v(c0 - ny, tyv).to_array(),
            shrink_v(c1 - nu, tuvv).to_array(),
            shrink_v(c2 - nv, tuvv).to_array(),
        );
        let (nya, nua, nva) = (ny.to_array(), nu.to_array(), nv.to_array());
        for l in 0..SIMD_LANES {
            dst_next[x0 + l] = [nya[l], nua[l], nva[l]];
            dst_acc[x0 + l][0] += dy[l];
            dst_acc[x0 + l][1] += du[l];
            dst_acc[x0 + l][2] += dv[l];
        }
        x0 += SIMD_LANES;
    }
    for px in x0..w {
        let ctr = rows[2][px];
        let (mut sc, mut sw) = ([0.0_f32; 3], 0.0_f32);
        for (ky, &wy) in B3_TAPS.iter().enumerate() {
            for (kx, &wx) in B3_TAPS.iter().enumerate() {
                let sx = (px.cast_signed() + (kx.cast_signed() - 2) * step)
                    .clamp(0, mx)
                    .cast_unsigned();
                let q = rows[ky][sx];
                let (dy, du, dv) = (q[0] - ctr[0], q[1] - ctr[1], q[2] - ctr[2]);
                let wt = (wy * wx) * (-(dy * dy + cw * (du * du + dv * dv)) * inv_tau).exp();
                (sc[0], sc[1], sc[2], sw) = (
                    sc[0] + q[0] * wt,
                    sc[1] + q[1] * wt,
                    sc[2] + q[2] * wt,
                    sw + wt,
                );
            }
        }
        let cn = sc.map(|v| v / sw.max(WEIGHT_FLOOR));
        dst_next[px] = cn;
        dst_acc[px][0] += shrink_s(ctr[0] - cn[0], ty);
        dst_acc[px][1] += shrink_s(ctr[1] - cn[1], tuv);
        dst_acc[px][2] += shrink_s(ctr[2] - cn[2], tuv);
    }
}

#[inline]
fn invert_vst_scalar(z: f32, rho: f32) -> f32 {
    let d_mf = if z <= VST_INV_ZERO_FLOOR_Z {
        0.0
    } else if z <= VST_INV_ASYMP_Z {
        let dz = z - VST_INV_ZERO_FLOOR_Z;
        VST_INV_QUAD_COEFF * dz * dz
    } else {
        let iz = 1.0 / z;
        let iz2 = iz * iz;
        0.25 * z * z + INV_C1 * iz - INV_C2 * iz2 + INV_C3 * iz2 * iz - INV_OFF_MF
    };
    (1.0 - rho) * d_mf + rho * (0.25 * z * z - VST_ANSCOMBE_OFFSET).max(0.0)
}

/// Denoises a 3-channel linear RGB plane in place via Generalized Anscombe VST, 3/5-scale `Y0U0V0`
/// Edge-Avoiding À-Trous Wavelets, and exact unbiased `Mäkitalo`-Foi inverse VST.
pub fn cpu_denoise_vst_atrous_in_place(
    plane: &mut [[f32; 3]],
    width: u32,
    height: u32,
    cfg: &WaveletDenoiseConfig,
) {
    let (w, h) = (width as usize, height as usize);
    let Some(count) = w.checked_mul(h) else {
        return;
    };
    if !cfg.is_active() || count == 0 || plane.len() < count {
        return;
    }
    let slice = &mut plane[..count];
    let at = cfg.a_tilde_rgb.map(|a| a.max(VST_MIN_NOISE_A));
    let bt = cfg.b_tilde_rgb.map(|b| b.max(0.0));
    let ia = at.map(|a| 1.0 / a);
    let ped: [f32; 3] = std::array::from_fn(|c| bt[c] * ia[c] * ia[c]);
    let off: [f32; 3] = std::array::from_fn(|c| VST_ANSCOMBE_OFFSET + ped[c]);
    let mut even = forward_vst_plane(slice, ia, off);
    let mut odd = vec![[0.0_f32; 3]; count];
    let mut accum = vec![[0.0_f32; 3]; count];
    let (ty, tuv) = cfg.scale_thresholds();
    let inv_tau = 1.0 / (cfg.edge_stop_tau * cfg.edge_stop_tau).max(WEIGHT_FLOOR);
    let n_scales = cfg.scale_mode.num_scales();
    for s in 0..n_scales {
        let p = (inv_tau, cfg.chroma_edge_weight, ty[s], tuv[s]);
        let step = 1_isize << s;
        let (src, dst) = if s % 2 == 0 {
            (even.as_slice(), odd.as_mut_slice())
        } else {
            (odd.as_slice(), even.as_mut_slice())
        };
        #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
        if count >= MIN_PAR_PIXELS {
            dst.par_chunks_exact_mut(w)
                .zip(accum.par_chunks_exact_mut(w))
                .enumerate()
                .for_each(|(py, (nr, ar))| atrous_row(src, (w, h, py, step), p, nr, ar));
            continue;
        }
        for (py, (nr, ar)) in dst
            .chunks_exact_mut(w)
            .zip(accum.chunks_exact_mut(w))
            .enumerate()
        {
            atrous_row(src, (w, h, py, step), p, nr, ar);
        }
    }
    let coarse = if n_scales.is_multiple_of(2) {
        &even
    } else {
        &odd
    };
    let rho = cfg.residual_variance_rho();
    let inv_px = |(d, (&c, &a)): (&mut [f32; 3], (&[f32; 3], &[f32; 3]))| {
        let (yh, uh, vh) = (c[0] + a[0], c[1] + a[1], c[2] + a[2]);
        let zr = VST_OPP_INV_SQRT3 * yh + VST_OPP_INV_SQRT2 * uh + VST_OPP_INV_SQRT6 * vh;
        let zg = VST_OPP_INV_SQRT3 * yh - TWO_INV_SQRT6 * vh;
        let zb = VST_OPP_INV_SQRT3 * yh - VST_OPP_INV_SQRT2 * uh + VST_OPP_INV_SQRT6 * vh;
        *d = [
            at[0] * (invert_vst_scalar(zr, rho) - ped[0]),
            at[1] * (invert_vst_scalar(zg, rho) - ped[1]),
            at[2] * (invert_vst_scalar(zb, rho) - ped[2]),
        ];
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if count >= MIN_PAR_PIXELS {
        slice
            .par_iter_mut()
            .zip(coarse.par_iter().zip(accum.par_iter()))
            .for_each(inv_px);
        return;
    }
    slice
        .iter_mut()
        .zip(coarse.iter().zip(&accum))
        .for_each(inv_px);
}

/// Allocating wrapper around [`cpu_denoise_vst_atrous_in_place`].
#[must_use]
pub fn cpu_denoise_vst_atrous(
    plane: &[[f32; 3]],
    width: u32,
    height: u32,
    cfg: &WaveletDenoiseConfig,
) -> Vec<[f32; 3]> {
    let n = (width as usize)
        .saturating_mul(height as usize)
        .min(plane.len());
    let mut out = plane[..n].to_vec();
    cpu_denoise_vst_atrous_in_place(&mut out, width, height, cfg);
    out
}
