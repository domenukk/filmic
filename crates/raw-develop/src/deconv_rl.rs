//! Deterministic `wide::f32x8` SIMD + Rayon implementation of `capture_deconv_rl.tmpl.wgsl`:
//! 4-iteration clip-safe, `mCoV` noise-gated multiplicative Richardson-Lucy (`7×7` separable
//! Gaussian PSF) optical capture deconvolution in linear camera RGB.

use dng_io::DngNoiseModel;
#[cfg(feature = "gpu")]
use gpu_compute::layout::ShaderType;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use crate::constants::{
    CAPTURE_DECONV_CLIP_FEATHER_RADIUS_PX, CAPTURE_DECONV_CLIP_THRESHOLD,
    CAPTURE_DECONV_CLIP_ZERO_RADIUS_PX, CAPTURE_DECONV_DEFAULT_SIGMA_PX,
    CAPTURE_DECONV_DENOM_EPSILON, CAPTURE_DECONV_LUMA_EPSILON, CAPTURE_DECONV_MAX_GAIN_DELTA_NEG,
    CAPTURE_DECONV_MAX_GAIN_DELTA_POS, CAPTURE_DECONV_MAX_SIGMA_PX,
    CAPTURE_DECONV_MCOV_NOISE_FLOOR_MULT, CAPTURE_DECONV_MCOV_NOISE_SPAN_MULT,
    CAPTURE_DECONV_MCOV_REL_MU_FLOOR, CAPTURE_DECONV_MIN_SIGMA_PX, CAPTURE_DECONV_RL_ITERATIONS,
    isize_to_f32,
};

const SIMD_LANES: usize = 8;
const PSF_RADIUS: usize = 3;
const HALO_CLIP: isize = 8;
const HALO_CLIP_USIZE: usize = 8;
const CLIP_DIST_SENTINEL_SQ: f32 = 100.0;
const CAM_LUMA: [f32; 3] = [0.25, 0.50, 0.25];
const INV_25: f32 = 1.0 / 25.0;
const LUMA_NOISE_FACTOR: f32 = 0.65;
const MIN_VAR_EPS: f32 = 1.0e-9;
const SIGMA_BASE_PX: f32 = 0.56;
const SIGMA_SLOPE_PX: f32 = 0.24;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PAR_PIXELS: usize = 2_048;

/// 96-byte uniform buffer matching `struct CaptureDeconvUniforms` in `capture_deconv_rl.tmpl.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "gpu", derive(bytemuck::Pod, bytemuck::Zeroable, ShaderType))]
pub struct CaptureDeconvUniforms {
    /// `[width, height, apply_rec2020_transform, 0]`.
    pub dims_and_flags: [u32; 4],
    /// `[strength, clip_threshold, noise_a, noise_b]`.
    pub strength_clip_noise: [f32; 4],
    /// Normalized 1D Gaussian PSF weights `[w0, w1, w2, w3]`.
    pub psf_weights: [f32; 4],
    /// Optional fused `cam_to_rec2020_d65 * ev_gain` row 0.
    pub cam_to_rec2020_row0: [f32; 4],
    /// Optional fused `cam_to_rec2020_d65 * ev_gain` row 1.
    pub cam_to_rec2020_row1: [f32; 4],
    /// Optional fused `cam_to_rec2020_d65 * ev_gain` row 2.
    pub cam_to_rec2020_row2: [f32; 4],
}

/// Configuration for 4-iteration clip-safe Richardson-Lucy optical capture deconvolution.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaptureDeconvConfig {
    /// Optical Gaussian PSF `sigma` in pixels (`[0.42, 1.15]`, default `0.68`).
    pub sigma_px: f32,
    /// Deconvolution blend strength (`[0.0, 1.0]`; `<= 0.0` bypasses).
    pub strength: f32,
    /// Linear camera RGB highlight saturation threshold (`0.96`).
    pub clip_threshold: f32,
    /// Poisson shot-noise slope `a`.
    pub noise_a: f32,
    /// Gaussian read-noise intercept `b`.
    pub noise_b: f32,
}

impl CaptureDeconvConfig {
    /// Creates an explicit [`CaptureDeconvConfig`] with `sigma_px` clamped to `[0.42, 1.15]`.
    #[must_use]
    pub const fn new(sigma_px: f32, strength: f32, noise_a: f32, noise_b: f32) -> Self {
        Self {
            sigma_px: sigma_px.clamp(CAPTURE_DECONV_MIN_SIGMA_PX, CAPTURE_DECONV_MAX_SIGMA_PX),
            strength,
            clip_threshold: CAPTURE_DECONV_CLIP_THRESHOLD,
            noise_a,
            noise_b,
        }
    }

    /// Resolves [`CaptureDeconvConfig`] from requested `sharpening`, ISO, optional [`DngNoiseModel`],
    /// and sensor `crop_factor`.
    #[must_use]
    pub fn from_sharpening_and_noise(
        sharpening: f32,
        iso: u32,
        dng_noise: Option<DngNoiseModel>,
        crop_factor: f32,
    ) -> Self {
        if !sharpening.is_finite() || sharpening <= 0.0 {
            return Self::new(CAPTURE_DECONV_DEFAULT_SIGMA_PX, 0.0, 0.0, 0.0);
        }
        let nm = dng_noise.unwrap_or_else(|| DngNoiseModel::from_iso(iso));
        let crop = if crop_factor.is_finite() && crop_factor > 1.0 {
            crop_factor
        } else {
            1.0
        };
        let sigma = (SIGMA_BASE_PX + SIGMA_SLOPE_PX * sharpening.clamp(0.0, 1.5)) / crop;
        Self::new(sigma, sharpening.clamp(0.0, 1.0), nm.noise_a, nm.noise_b)
    }

    /// Returns `true` when `strength > 0.0`.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.strength > 0.0
    }

    /// Computes normalized 1D symmetric `7-tap` Gaussian weights `[w0, w1, w2, w3]`.
    #[must_use]
    pub fn psf_weights_4(&self) -> [f32; 4] {
        let s = self
            .sigma_px
            .clamp(CAPTURE_DECONV_MIN_SIGMA_PX, CAPTURE_DECONV_MAX_SIGMA_PX);
        let k = -0.5 / (s * s);
        let (r1, r2, r3) = (k.exp(), (4.0 * k).exp(), (9.0 * k).exp());
        let inv = 1.0 / (1.0 + 2.0 * (r1 + r2 + r3));
        [inv, r1 * inv, r2 * inv, r3 * inv]
    }

    /// Packs [`CaptureDeconvUniforms`], optionally fusing `cam_to_rec2020_d65 * ev_gain`.
    #[must_use]
    pub fn to_gpu_uniforms(
        &self,
        width: u32,
        height: u32,
        rec2020_transform: Option<(&[[f32; 3]; 3], f32)>,
    ) -> CaptureDeconvUniforms {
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
        CaptureDeconvUniforms {
            dims_and_flags: [width, height, flag, 0],
            strength_clip_noise: [
                self.strength.clamp(0.0, 1.0),
                self.clip_threshold,
                self.noise_a,
                self.noise_b,
            ],
            psf_weights: self.psf_weights_4(),
            cam_to_rec2020_row0: r0,
            cam_to_rec2020_row1: r1,
            cam_to_rec2020_row2: r2,
        }
    }
}

#[inline]
fn load8(s: &[f32], off: usize) -> f32x8 {
    let mut tmp = [0.0_f32; SIMD_LANES];
    tmp.copy_from_slice(&s[off..off + SIMD_LANES]);
    f32x8::from(tmp)
}

#[inline]
fn pad_clamped(src: &[f32], pad: usize, dst: &mut [f32]) {
    dst[..pad].fill(src[0]);
    dst[pad..pad + src.len()].copy_from_slice(src);
    dst[pad + src.len()..].fill(src[src.len() - 1]);
}

type LumaExtractItem<'a> = ((&'a mut [f32; 8], &'a mut [f32; 8]), &'a [[f32; 3]; 8]);

fn extract_luma_and_peak(plane: &[[f32; 3]]) -> (Vec<f32>, Vec<f32>) {
    let (mut y_obs, mut max_c) = (vec![0.0_f32; plane.len()], vec![0.0_f32; plane.len()]);
    let [wr, wg, wb] = CAM_LUMA.map(f32x8::splat);
    let eval = |((yb, mb), sb): LumaExtractItem<'_>| {
        let (r, g, b) = (
            f32x8::from(sb.map(|p| p[0])),
            f32x8::from(sb.map(|p| p[1])),
            f32x8::from(sb.map(|p| p[2])),
        );
        *yb = (wr * r + wg * g + wb * b).max(f32x8::ZERO).to_array();
        *mb = r.max(g).max(b).to_array();
    };
    let (sb, sr) = plane.as_chunks::<SIMD_LANES>();
    let (yb, yr) = y_obs.as_chunks_mut::<SIMD_LANES>();
    let (mb, mr) = max_c.as_chunks_mut::<SIMD_LANES>();
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if plane.len() >= MIN_PAR_PIXELS {
        yb.par_iter_mut()
            .zip(mb.par_iter_mut())
            .zip(sb.par_iter())
            .for_each(eval);
    } else {
        yb.iter_mut().zip(mb.iter_mut()).zip(sb).for_each(eval);
    }
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    yb.iter_mut().zip(mb.iter_mut()).zip(sb).for_each(eval);
    for ((yd, md), &[r, g, b]) in yr.iter_mut().zip(mr).zip(sr) {
        *yd = (CAM_LUMA[0] * r + CAM_LUMA[1] * g + CAM_LUMA[2] * b).max(0.0);
        *md = r.max(g).max(b);
    }
    (y_obs, max_c)
}

/// Separable Pass 1 (horizontal): computes exact minimum `dx^2` to any clipped pixel (`>= clip_tau`)
/// within `[-HALO_CLIP, +HALO_CLIP]` per row, matching `capture_deconv_rl.tmpl.wgsl` (`17` taps vs `289`).
fn compute_horizontal_clip_dx_sq(max_c: &[f32], (w, h): (usize, usize), clip_tau: f32) -> Vec<f32> {
    let pad_len = w + 2 * HALO_CLIP_USIZE;
    let mut dx_sq = vec![CLIP_DIST_SENTINEL_SQ; w * h];
    let run_row = |clipped_pad: &mut Vec<u8>, (y, dst): (usize, &mut [f32])| {
        let src_row = &max_c[y * w..(y + 1) * w];
        if !src_row.iter().any(|&v| v >= clip_tau) {
            return;
        }
        let first_clip = u8::from(src_row[0] >= clip_tau);
        let last_clip = u8::from(src_row[w - 1] >= clip_tau);
        clipped_pad[..HALO_CLIP_USIZE].fill(first_clip);
        for (slot, &v) in clipped_pad[HALO_CLIP_USIZE..HALO_CLIP_USIZE + w]
            .iter_mut()
            .zip(src_row)
        {
            *slot = u8::from(v >= clip_tau);
        }
        clipped_pad[HALO_CLIP_USIZE + w..].fill(last_clip);
        for (x, out_d2) in dst.iter_mut().enumerate() {
            let cx = x + HALO_CLIP_USIZE;
            let mut best = CLIP_DIST_SENTINEL_SQ;
            for dx in -HALO_CLIP..=HALO_CLIP {
                let idx = (cx.cast_signed() + dx).cast_unsigned();
                if clipped_pad[idx] != 0 {
                    best = best.min(isize_to_f32(dx * dx));
                }
            }
            *out_d2 = best;
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if w * h >= MIN_PAR_PIXELS {
        dx_sq
            .par_chunks_exact_mut(w)
            .enumerate()
            .for_each_init(|| vec![0_u8; pad_len], run_row);
        return dx_sq;
    }
    let mut clipped_pad = vec![0_u8; pad_len];
    for item in dx_sq.chunks_exact_mut(w).enumerate() {
        run_row(&mut clipped_pad, item);
    }
    dx_sq
}

/// Separable Pass 2 (vertical): evaluates exact Euclidean `min(dy^2 + clip_dx_sq[ny][x])` over
/// `17` vertical taps, matching `compute_dilated_unclipped_weight_separable` in `capture_deconv_rl.tmpl.wgsl`.
#[inline]
fn dilated_clip_weight_separable(
    clip_dx_sq: &[f32],
    (w, my): (usize, isize),
    (x, yi): (usize, isize),
) -> f32 {
    let z2 = CAPTURE_DECONV_CLIP_ZERO_RADIUS_PX * CAPTURE_DECONV_CLIP_ZERO_RADIUS_PX;
    let f2 = CAPTURE_DECONV_CLIP_FEATHER_RADIUS_PX * CAPTURE_DECONV_CLIP_FEATHER_RADIUS_PX;
    let inv = 1.0 / (CAPTURE_DECONV_CLIP_FEATHER_RADIUS_PX - CAPTURE_DECONV_CLIP_ZERO_RADIUS_PX);
    let mut best = CLIP_DIST_SENTINEL_SQ;
    for dy in -HALO_CLIP..=HALO_CLIP {
        let ny = (yi + dy).clamp(0, my).cast_unsigned();
        let d2 = isize_to_f32(dy * dy) + clip_dx_sq[ny * w + x];
        best = best.min(d2);
    }
    if best <= z2 {
        0.0
    } else if best >= f2 {
        1.0
    } else {
        let t = ((best.sqrt() - CAPTURE_DECONV_CLIP_ZERO_RADIUS_PX) * inv).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

fn compute_mask_plane(
    y_obs: &[f32],
    max_c: &[f32],
    (w, h): (usize, usize),
    cfg: &CaptureDeconvConfig,
) -> Vec<f32> {
    let strength = cfg.strength.clamp(0.0, 1.0);
    let any_clip = max_c.iter().any(|&v| v >= cfg.clip_threshold);
    let clip_dx_sq =
        any_clip.then(|| compute_horizontal_clip_dx_sq(max_c, (w, h), cfg.clip_threshold));
    let my = isize::try_from(h - 1).unwrap_or(0);
    let pad_w = 2 + w + SIMD_LANES + 2;
    let mut mask = vec![0.0_f32; w * h];
    let run = |p5: &mut Vec<f32>, (y, dst): (usize, &mut [f32])| {
        let yi = isize::try_from(y).unwrap_or(0);
        for (ry, dy) in (-2_isize..=2).enumerate() {
            let cy = (yi + dy).clamp(0, my).cast_unsigned();
            pad_clamped(
                &y_obs[cy * w..(cy + 1) * w],
                2,
                &mut p5[ry * pad_w..(ry + 1) * pad_w],
            );
        }
        let inv25 = f32x8::splat(INV_25);
        for x in (0..w).step_by(SIMD_LANES) {
            let mut sum = f32x8::ZERO;
            for ry in 0..5 {
                for dx in 0..5 {
                    sum += load8(p5, ry * pad_w + x + dx);
                }
            }
            let mu = sum * inv25;
            let mut svar = f32x8::ZERO;
            for ry in 0..5 {
                for dx in 0..5 {
                    let d = load8(p5, ry * pad_w + x + dx) - mu;
                    svar += d * d;
                }
            }
            let sn2 = f32x8::splat(LUMA_NOISE_FACTOR)
                * (f32x8::splat(cfg.noise_a) * mu.max(f32x8::ZERO) + f32x8::splat(cfg.noise_b));
            let fl = f32x8::splat(CAPTURE_DECONV_MCOV_NOISE_FLOOR_MULT) * sn2;
            let rm = f32x8::splat(CAPTURE_DECONV_MCOV_REL_MU_FLOOR) * mu;
            let rv = rm * rm + f32x8::splat(MIN_VAR_EPS);
            let span = (f32x8::splat(CAPTURE_DECONV_MCOV_NOISE_SPAN_MULT) * sn2 + rv)
                .max(f32x8::splat(MIN_VAR_EPS));
            let tm = ((svar * inv25 - (fl + f32x8::splat(0.25) * rv)) / span)
                .max(f32x8::ZERO)
                .min(f32x8::ONE);
            let mcov = (tm * tm * (f32x8::splat(3.0) - f32x8::splat(2.0) * tm)).to_array();
            for lane in 0..(w - x).min(SIMD_LANES) {
                let m = mcov[lane];
                if m <= 0.0 {
                    dst[x + lane] = 0.0;
                    continue;
                }
                let cw = clip_dx_sq.as_deref().map_or(1.0, |dx_sq| {
                    dilated_clip_weight_separable(dx_sq, (w, my), (x + lane, yi))
                });
                dst[x + lane] = strength * cw * m;
            }
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if w * h >= MIN_PAR_PIXELS {
        mask.par_chunks_exact_mut(w)
            .enumerate()
            .for_each_init(|| vec![0.0_f32; 5 * pad_w], run);
        return mask;
    }
    let mut p5 = vec![0.0_f32; 5 * pad_w];
    for item in mask.chunks_exact_mut(w).enumerate() {
        run(&mut p5, item);
    }
    mask
}

fn convolve_7tap(
    src: &[f32],
    (w, h): (usize, usize),
    wt: [f32; 4],
    tmp: &mut [f32],
    dst: &mut [f32],
) {
    let [w0, w1, w2, w3] = wt.map(f32x8::splat);
    let pad_len = PSF_RADIUS + w + SIMD_LANES + PSF_RADIUS;
    let h_pass = |padded: &mut Vec<f32>, (ry, out): (usize, &mut [f32])| {
        pad_clamped(&src[ry * w..(ry + 1) * w], PSF_RADIUS, padded);
        for col in (0..w).step_by(SIMD_LANES) {
            let ctr = col + PSF_RADIUS;
            let conv = w0 * load8(padded, ctr)
                + w1 * (load8(padded, ctr - 1) + load8(padded, ctr + 1))
                + w2 * (load8(padded, ctr - 2) + load8(padded, ctr + 2))
                + w3 * (load8(padded, ctr - 3) + load8(padded, ctr + 3));
            let count = (w - col).min(SIMD_LANES);
            out[col..col + count].copy_from_slice(&conv.to_array()[..count]);
        }
    };
    let my = isize::try_from(h - 1).unwrap_or(0);
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if w * h >= MIN_PAR_PIXELS {
        tmp.par_chunks_exact_mut(w)
            .enumerate()
            .for_each_init(|| vec![0.0_f32; pad_len], h_pass);
    } else {
        let mut padded = vec![0.0_f32; pad_len];
        for item in tmp.chunks_exact_mut(w).enumerate() {
            h_pass(&mut padded, item);
        }
    }
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    {
        let mut padded = vec![0.0_f32; pad_len];
        for item in tmp.chunks_exact_mut(w).enumerate() {
            h_pass(&mut padded, item);
        }
    }

    let v_pass = |(ry, out): (usize, &mut [f32])| {
        let yi = isize::try_from(ry).unwrap_or(0);
        let off: [usize; 7] = std::array::from_fn(|k| {
            (yi + isize::try_from(k).unwrap_or(0) - 3)
                .clamp(0, my)
                .cast_unsigned()
                * w
        });
        let (blks, rem) = out.as_chunks_mut::<SIMD_LANES>();
        for (bx, d) in blks.iter_mut().enumerate() {
            let c = bx * SIMD_LANES;
            *d = (w0 * load8(tmp, off[3] + c)
                + w1 * (load8(tmp, off[2] + c) + load8(tmp, off[4] + c))
                + w2 * (load8(tmp, off[1] + c) + load8(tmp, off[5] + c))
                + w3 * (load8(tmp, off[0] + c) + load8(tmp, off[6] + c)))
            .to_array();
        }
        let c0 = blks.len() * SIMD_LANES;
        for (i, d) in rem.iter_mut().enumerate() {
            let c = c0 + i;
            *d = wt[0] * tmp[off[3] + c]
                + wt[1] * (tmp[off[2] + c] + tmp[off[4] + c])
                + wt[2] * (tmp[off[1] + c] + tmp[off[5] + c])
                + wt[3] * (tmp[off[0] + c] + tmp[off[6] + c]);
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if w * h >= MIN_PAR_PIXELS {
        dst.par_chunks_exact_mut(w).enumerate().for_each(v_pass);
    } else {
        dst.chunks_exact_mut(w).enumerate().for_each(v_pass);
    }
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    dst.chunks_exact_mut(w).enumerate().for_each(v_pass);
}

/// Runs 4-iteration clip-safe, `mCoV` noise-gated multiplicative Richardson-Lucy deconvolution in
/// place on a linear camera RGB plane (`wide::f32x8` SIMD + Rayon).
pub fn cpu_capture_deconv_rl_in_place(
    plane: &mut [[f32; 3]],
    width: u32,
    height: u32,
    cfg: &CaptureDeconvConfig,
) {
    let (w, h) = (width as usize, height as usize);
    let Some(count) = w.checked_mul(h) else {
        return;
    };
    if !cfg.is_active() || count == 0 || plane.len() < count {
        return;
    }
    let active = &mut plane[..count];
    let (y_obs, max_c) = extract_luma_and_peak(active);
    let mask = compute_mask_plane(&y_obs, &max_c, (w, h), cfg);
    drop(max_c);
    let wt = cfg.psf_weights_4();
    let mut y_cur = y_obs.clone();
    let (mut tmp, mut scratch, mut corr) = (vec![0.0; count], vec![0.0; count], vec![0.0; count]);
    let deps = f32x8::splat(CAPTURE_DECONV_DENOM_EPSILON);
    for _ in 0..CAPTURE_DECONV_RL_ITERATIONS {
        convolve_7tap(&y_cur, (w, h), wt, &mut tmp, &mut scratch);
        let (sb, sr) = scratch.as_chunks_mut::<SIMD_LANES>();
        let (ob, or) = y_obs.as_chunks::<SIMD_LANES>();
        for (s, o) in sb.iter_mut().zip(ob) {
            *s = (f32x8::from(*o) / f32x8::from(*s).max(deps)).to_array();
        }
        for (s, &o) in sr.iter_mut().zip(or) {
            *s = o / s.max(CAPTURE_DECONV_DENOM_EPSILON);
        }
        convolve_7tap(&scratch, (w, h), wt, &mut tmp, &mut corr);
        let (yb, yr) = y_cur.as_chunks_mut::<SIMD_LANES>();
        let (cb, cr) = corr.as_chunks::<SIMD_LANES>();
        for (y, c) in yb.iter_mut().zip(cb) {
            *y = (f32x8::from(*y) * f32x8::from(*c)).to_array();
        }
        for (y, &c) in yr.iter_mut().zip(cr) {
            *y *= c;
        }
    }
    for (((px, &y0), &y4), &m) in active.iter_mut().zip(&y_obs).zip(&y_cur).zip(&mask) {
        let delta = ((y4 / y0.max(CAPTURE_DECONV_LUMA_EPSILON)) - 1.0).clamp(
            CAPTURE_DECONV_MAX_GAIN_DELTA_NEG,
            CAPTURE_DECONV_MAX_GAIN_DELTA_POS,
        );
        let g = 1.0 + m * delta;
        *px = [px[0] * g, px[1] * g, px[2] * g];
    }
}

/// Allocating wrapper around [`cpu_capture_deconv_rl_in_place`].
#[must_use]
pub fn cpu_capture_deconv_rl(
    plane: &[[f32; 3]],
    width: u32,
    height: u32,
    cfg: &CaptureDeconvConfig,
) -> Vec<[f32; 3]> {
    let mut out = plane.to_vec();
    cpu_capture_deconv_rl_in_place(&mut out, width, height, cfg);
    out
}
