//! Clean-room pre-demosaic Poisson-Gaussian edge-avoiding à-trous mosaic wavelet denoiser for
//! both `2×2` Bayer (4 packed phase planes) and `6×6` Fujifilm X-Trans (`3×3` superblocks),
//! pairing `wide::f32x8` SIMD + Rayon CPU execution 1:1 with `denoise_mosaic.tmpl.wgsl`.

use dng_io::{CfaColor, DngNoiseModel, RawCfaLayout, XTransCfaPattern};
#[cfg(feature = "gpu")]
use gpu_compute::layout::ShaderType;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use crate::{
    RawDevelopError,
    constants::{
        MOSAIC_DENOISE_DEFAULT_DETAIL_SLOPE, MOSAIC_DENOISE_DEFAULT_EDGE_TAU,
        MOSAIC_DENOISE_DEFAULT_SCALES, MOSAIC_DENOISE_MAX_SCALES, MOSAIC_DENOISE_MIN_VAR,
        MOSAIC_DENOISE_SCALE_GAINS, MOSAIC_DENOISE_XTRANS_INTRA_GAIN, XTRANS_SUPERBLOCK_BLUE_COUNT,
        XTRANS_SUPERBLOCK_GREEN_COUNT, XTRANS_SUPERBLOCK_RED_COUNT, clamp_ordered_f32,
        pack_cfa_quad_colors,
    },
};

const SIMD_LANES: usize = 8;
const BLOCK_BAYER: usize = 2;
const BLOCK_XTRANS: usize = 3;
const BLOCK_BAYER_U32: u32 = 2;
const BLOCK_XTRANS_U32: u32 = 3;
const XTRANS_PERIOD: usize = 6;
const BAYER_CH_NORM: f32 = 0.25;
const XTRANS_CH_NORM: f32 = 1.0 / 3.0;
const SPATIAL_TAPS: [f32; 3] = [0.25, 0.5, 0.25];
const WEIGHT_FLOOR: f32 = 1.0e-8;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PAR_BLOCKS: usize = 512;

/// Uniform flag bit indicating the first à-trous wavelet scale (`scale_idx == 0`).
pub const MOSAIC_DENOISE_FLAG_FIRST_SCALE: u32 = 1 << 0;
/// Uniform flag bit indicating the final à-trous wavelet scale (`scale_idx + 1 == num_scales`).
pub const MOSAIC_DENOISE_FLAG_FINAL_SCALE: u32 = 1 << 1;
/// Uniform flag bit enabling explicit per-phase `[phase_min, phase_max]` output clamping.
pub const MOSAIC_DENOISE_FLAG_CLAMP_BOUNDS: u32 = 1 << 2;

/// 128-byte uniform buffer matching `struct MosaicDenoiseUniforms` in `denoise_mosaic.tmpl.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "gpu", derive(bytemuck::Pod, bytemuck::Zeroable, ShaderType))]
pub struct MosaicDenoiseUniforms {
    /// `[width, height, sb_w, sb_h]`.
    pub dims: [u32; 4],
    /// `[block_size (2=Bayer, 3=XTrans), step_px, flags, 0]`.
    pub mode_step_flags: [u32; 4],
    /// Packed CFA pattern words (`[packed_2x2, 0, 0, 0]` or X-Trans `[w0, w1, w2, 0]`).
    pub packed_cfa: [u32; 4],
    /// Per-slot Poisson shot-noise slopes `[a0, a1, a2, a3]`.
    pub noise_a: [f32; 4],
    /// Per-slot Gaussian read-noise variances `[b0, b1, b2, b3]`.
    pub noise_b: [f32; 4],
    /// `[strength, scale_gain, inv_edge_tau_sq, detail_slope]`.
    pub params: [f32; 4],
    /// Per-slot lower clamp bounds `[min0, min1, min2, min3]`.
    pub phase_min: [f32; 4],
    /// Per-slot upper clamp bounds `[max0, max1, max2, max3]`.
    pub phase_max: [f32; 4],
}

/// Optional per-phase `[min, max]` black/clip clamping bounds for pre-demosaic mosaic denoising.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct MosaicPhaseBounds {
    /// Lower bound per phase slot (Bayer: 4 quad slots; X-Trans: `[R, G, B, 0]`).
    pub min: [f32; 4],
    /// Upper bound per phase slot (Bayer: 4 quad slots; X-Trans: `[R, G, B, 0]`).
    pub max: [f32; 4],
}

/// Configuration for clean-room pre-demosaic Poisson-Gaussian à-trous mosaic wavelet denoising.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct MosaicDenoiseConfig {
    /// Active `2×2` Bayer or `6×6` Fujifilm X-Trans CFA layout.
    pub cfa: RawCfaLayout,
    /// Per-channel `[a_R, a_G, a_B]` Poisson shot-noise variance slopes.
    pub noise_a_rgb: [f32; 3],
    /// Per-channel `[b_R, b_G, b_B]` Gaussian read-noise variances.
    pub noise_b_rgb: [f32; 3],
    /// Overall denoising strength (`<= 0.0` triggers zero-cost early no-op; typical `0.0..=2.0`).
    pub strength: f32,
    /// Number of dyadic à-trous wavelet scales (`1..=4`, default `3`).
    pub num_scales: usize,
    /// Edge-stopping range parameter in noise sigmas (default `3.2`).
    pub edge_stop_tau: f32,
    /// Residual detail-slope preservation fraction in `[0.0, 1.0]` (default `0.15`).
    pub detail_slope: f32,
    /// Optional exact per-phase black/clip bounds enforced during full-resolution reconstruction.
    pub phase_bounds: Option<MosaicPhaseBounds>,
}

impl MosaicDenoiseConfig {
    /// Creates a [`MosaicDenoiseConfig`] from a [`RawCfaLayout`], [`DngNoiseModel`], and strength.
    #[must_use]
    pub fn from_noise_model(cfa: RawCfaLayout, noise: DngNoiseModel, strength: f32) -> Self {
        Self {
            cfa,
            noise_a_rgb: noise.noise_a_rgb.map(sanitize_non_neg),
            noise_b_rgb: noise.noise_b_rgb.map(sanitize_non_neg),
            strength: sanitize_strength(strength),
            num_scales: MOSAIC_DENOISE_DEFAULT_SCALES,
            edge_stop_tau: MOSAIC_DENOISE_DEFAULT_EDGE_TAU,
            detail_slope: MOSAIC_DENOISE_DEFAULT_DETAIL_SLOPE,
            phase_bounds: None,
        }
    }

    /// Creates a [`MosaicDenoiseConfig`] from scalar `(noise_a, noise_b)` and strength.
    #[must_use]
    pub fn from_noise_ab(cfa: RawCfaLayout, (noise_a, noise_b): (f32, f32), strength: f32) -> Self {
        let a = sanitize_non_neg(noise_a);
        let b = sanitize_non_neg(noise_b);
        Self {
            cfa,
            noise_a_rgb: [a; 3],
            noise_b_rgb: [b; 3],
            strength: sanitize_strength(strength),
            num_scales: MOSAIC_DENOISE_DEFAULT_SCALES,
            edge_stop_tau: MOSAIC_DENOISE_DEFAULT_EDGE_TAU,
            detail_slope: MOSAIC_DENOISE_DEFAULT_DETAIL_SLOPE,
            phase_bounds: None,
        }
    }

    /// Returns `true` when denoising is enabled (`strength > 0.0`).
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.strength.is_finite() && self.strength > 0.0
    }

    /// Superblock edge length (`2` for Bayer, `3` for X-Trans).
    #[must_use]
    pub const fn block_size(&self) -> usize {
        match self.cfa {
            RawCfaLayout::Bayer(_) => BLOCK_BAYER,
            RawCfaLayout::XTrans(_) => BLOCK_XTRANS,
        }
    }

    #[inline]
    const fn block_size_u32(&self) -> u32 {
        match self.cfa {
            RawCfaLayout::Bayer(_) => BLOCK_BAYER_U32,
            RawCfaLayout::XTrans(_) => BLOCK_XTRANS_U32,
        }
    }

    /// Clamped dyadic à-trous scale count (`1..=MOSAIC_DENOISE_MAX_SCALES`).
    #[must_use]
    pub fn effective_scales(&self) -> usize {
        self.num_scales.clamp(1, MOSAIC_DENOISE_MAX_SCALES)
    }

    /// Computes superblock grid dimensions `(sb_w, sb_h)` for `(width, height)`.
    #[must_use]
    pub const fn superblock_dims(&self, width: usize, height: usize) -> (usize, usize) {
        let blk = self.block_size();
        (width.div_ceil(blk), height.div_ceil(blk))
    }

    fn slot_noise_ab(&self) -> ([f32; 4], [f32; 4]) {
        match self.cfa {
            RawCfaLayout::Bayer(bayer) => {
                let cell = bayer.cell();
                let na =
                    std::array::from_fn(|s| sanitize_non_neg(self.noise_a_rgb[color_idx(cell[s])]));
                let nb =
                    std::array::from_fn(|s| sanitize_non_neg(self.noise_b_rgb[color_idx(cell[s])]));
                (na, nb)
            }
            RawCfaLayout::XTrans(_) => (
                [
                    sanitize_non_neg(self.noise_a_rgb[0]),
                    sanitize_non_neg(self.noise_a_rgb[1]),
                    sanitize_non_neg(self.noise_a_rgb[2]),
                    0.0,
                ],
                [
                    sanitize_non_neg(self.noise_b_rgb[0]),
                    sanitize_non_neg(self.noise_b_rgb[1]),
                    sanitize_non_neg(self.noise_b_rgb[2]),
                    0.0,
                ],
            ),
        }
    }

    /// Packs [`MosaicDenoiseUniforms`] for a given `(width, height)` and wavelet `scale_idx`.
    #[must_use]
    pub fn to_gpu_uniforms(
        &self,
        width: u32,
        height: u32,
        scale_idx: usize,
    ) -> MosaicDenoiseUniforms {
        let blk = self.block_size_u32();
        let sb_w = width.div_ceil(blk);
        let sb_h = height.div_ceil(blk);
        let n_scales = self.effective_scales();
        let s = scale_idx.min(n_scales - 1);
        let step = 1_u32
            << match s {
                0 => 0_u32,
                1 => 1_u32,
                2 => 2_u32,
                _ => 3_u32,
            };
        let mut flags = 0_u32;
        if s == 0 {
            flags |= MOSAIC_DENOISE_FLAG_FIRST_SCALE;
        }
        if s + 1 == n_scales {
            flags |= MOSAIC_DENOISE_FLAG_FINAL_SCALE;
        }
        let (phase_min, phase_max) = if let Some(b) = self.phase_bounds {
            flags |= MOSAIC_DENOISE_FLAG_CLAMP_BOUNDS;
            (b.min, b.max)
        } else {
            ([0.0; 4], [1.0; 4])
        };
        let packed_cfa = match self.cfa {
            RawCfaLayout::Bayer(b) => [pack_cfa_quad_colors(b), 0, 0, 0],
            RawCfaLayout::XTrans(xt) => {
                let [w0, w1, w2] = xt.pack_u32_words();
                [w0, w1, w2, 0]
            }
        };
        let (noise_a, noise_b) = self.slot_noise_ab();
        let tau = if self.edge_stop_tau.is_finite() && self.edge_stop_tau > 0.0 {
            self.edge_stop_tau
        } else {
            MOSAIC_DENOISE_DEFAULT_EDGE_TAU
        };
        let inv_tau_sq = 1.0 / (tau * tau).max(WEIGHT_FLOOR);
        let slope = if self.detail_slope.is_finite() {
            self.detail_slope.clamp(0.0, 1.0)
        } else {
            MOSAIC_DENOISE_DEFAULT_DETAIL_SLOPE
        };
        MosaicDenoiseUniforms {
            dims: [width, height, sb_w, sb_h],
            mode_step_flags: [blk, step, flags, 0],
            packed_cfa,
            noise_a,
            noise_b,
            params: [
                sanitize_strength(self.strength),
                MOSAIC_DENOISE_SCALE_GAINS[s],
                inv_tau_sq,
                slope,
            ],
            phase_min,
            phase_max,
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum MosaicTopology {
    BayerQuad,
    XTransTriad,
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum AtrousPassPosition {
    Single,
    First,
    Middle,
    Final,
}

impl AtrousPassPosition {
    #[inline]
    const fn from_index(scale_idx: usize, num_scales: usize) -> Self {
        match (scale_idx == 0, scale_idx + 1 >= num_scales) {
            (true, true) => Self::Single,
            (true, false) => Self::First,
            (false, true) => Self::Final,
            (false, false) => Self::Middle,
        }
    }

    #[inline]
    const fn initializes_accum(self) -> bool {
        matches!(self, Self::Single | Self::First)
    }

    #[inline]
    const fn emits_final_reconstruction(self) -> bool {
        matches!(self, Self::Single | Self::Final)
    }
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
const fn color_idx(c: CfaColor) -> usize {
    match c {
        CfaColor::Red => 0,
        CfaColor::Green => 1,
        CfaColor::Blue => 2,
    }
}

#[inline]
fn xtrans_color_idx(xt: XTransCfaPattern, x: usize, y: usize) -> usize {
    color_idx(xt.color_at(mod_xtrans_u32(y), mod_xtrans_u32(x)))
}

#[inline]
fn sanitize_non_neg(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

#[inline]
fn sanitize_strength(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

#[inline]
fn soft_shrink_scalar(detail: f32, thresh: f32, slope: f32) -> f32 {
    let mag = (detail.abs() - thresh).max(0.0);
    let shrunk = if detail >= 0.0 { mag } else { -mag };
    shrunk + slope * (detail - shrunk)
}

#[inline]
fn soft_shrink_simd(detail: f32x8, thresh: f32x8, slope: f32x8) -> f32x8 {
    let mag = (detail.abs() - thresh).max(f32x8::ZERO);
    let neg_mag = f32x8::ZERO - mag;
    let shrunk = detail.simd_ge(f32x8::ZERO).bitselect(mag, neg_mag);
    shrunk + slope * (detail - shrunk)
}

fn pack_superblocks_bayer(cfa: &[f32], (w, h): (usize, usize)) -> Vec<[f32; 4]> {
    let (sb_w, sb_h) = (w.div_ceil(BLOCK_BAYER), h.div_ceil(BLOCK_BAYER));
    let mut out = vec![[0.0_f32; 4]; sb_w * sb_h];
    let fill_row = |(by, dst_row): (usize, &mut [[f32; 4]])| {
        let y0 = (by * BLOCK_BAYER).min(h - 1);
        let y1 = (y0 + 1).min(h - 1);
        let r0 = &cfa[y0 * w..(y0 + 1) * w];
        let r1 = &cfa[y1 * w..(y1 + 1) * w];
        for (bx, slot) in dst_row.iter_mut().enumerate() {
            let x0 = (bx * BLOCK_BAYER).min(w - 1);
            let x1 = (x0 + 1).min(w - 1);
            *slot = [r0[x0], r0[x1], r1[x0], r1[x1]];
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if sb_w * sb_h >= MIN_PAR_BLOCKS {
        out.par_chunks_exact_mut(sb_w)
            .enumerate()
            .for_each(fill_row);
        return out;
    }
    out.chunks_exact_mut(sb_w).enumerate().for_each(fill_row);
    out
}

fn pack_superblocks_xtrans(
    cfa: &[f32],
    (w, h): (usize, usize),
    xt: XTransCfaPattern,
) -> Vec<[f32; 4]> {
    let (sb_w, sb_h) = (w.div_ceil(BLOCK_XTRANS), h.div_ceil(BLOCK_XTRANS));
    let mut out = vec![[0.0_f32; 4]; sb_w * sb_h];
    let fill_row = |(by, dst_row): (usize, &mut [[f32; 4]])| {
        let y0 = (by * BLOCK_XTRANS).min(h - 1);
        for (bx, slot) in dst_row.iter_mut().enumerate() {
            let x0 = (bx * BLOCK_XTRANS).min(w - 1);
            let (mut sums, mut cnts) = ([0.0_f32; 3], [0.0_f32; 3]);
            for sy in 0..BLOCK_XTRANS {
                let y = (y0 + sy).min(h - 1);
                for sx in 0..BLOCK_XTRANS {
                    let x = (x0 + sx).min(w - 1);
                    let ch = xtrans_color_idx(xt, x, y);
                    sums[ch] += cfa[y * w + x];
                    cnts[ch] += 1.0;
                }
            }
            *slot = [
                sums[0] / cnts[0].max(1.0),
                sums[1] / cnts[1].max(1.0),
                sums[2] / cnts[2].max(1.0),
                0.0,
            ];
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if sb_w * sb_h >= MIN_PAR_BLOCKS {
        out.par_chunks_exact_mut(sb_w)
            .enumerate()
            .for_each(fill_row);
        return out;
    }
    out.chunks_exact_mut(sb_w).enumerate().for_each(fill_row);
    out
}

#[derive(Copy, Clone)]
struct AtrousScaleCtx {
    sb_w: usize,
    sb_h: usize,
    step: isize,
    topology: MosaicTopology,
    position: AtrousPassPosition,
    noise_a: [f32; 4],
    noise_b: [f32; 4],
    var_div: [f32; 4],
    ch_norm: f32,
    inv_tau_sq: f32,
    scale_mul: f32,
    slope: f32,
}

fn atrous_superblock_scalar_px(
    rows: &[&[[f32; 4]]; 3],
    px: usize,
    mx: isize,
    ctx: AtrousScaleCtx,
    dst_slot: &mut [f32; 4],
    acc_slot: &mut [f32; 4],
) {
    let ctr = rows[1][px];
    let safe_var: [f32; 4] = std::array::from_fn(|ch| {
        ((ctx.noise_a[ch] * ctr[ch].max(0.0) + ctx.noise_b[ch]) / ctx.var_div[ch])
            .max(MOSAIC_DENOISE_MIN_VAR)
    });
    let inv_var = safe_var.map(|v| 1.0 / v);
    let sigma = safe_var.map(f32::sqrt);
    let (mut sv, mut sw) = ([0.0_f32; 4], 0.0_f32);
    for (ky, &wy) in SPATIAL_TAPS.iter().enumerate() {
        for (kx, &wx) in SPATIAL_TAPS.iter().enumerate() {
            let sx = (px.cast_signed() + (kx.cast_signed() - 1) * ctx.step)
                .clamp(0, mx)
                .cast_unsigned();
            let q = rows[ky][sx];
            let d = [q[0] - ctr[0], q[1] - ctr[1], q[2] - ctr[2], q[3] - ctr[3]];
            let mut d2 =
                d[0] * d[0] * inv_var[0] + d[1] * d[1] * inv_var[1] + d[2] * d[2] * inv_var[2];
            if ctx.topology == MosaicTopology::BayerQuad {
                d2 += d[3] * d[3] * inv_var[3];
            }
            let wt = (wy * wx) * (-0.5 * d2 * ctx.ch_norm * ctx.inv_tau_sq).exp();
            for ch in 0..4 {
                sv[ch] += q[ch] * wt;
            }
            sw += wt;
        }
    }
    let inv_sw = 1.0 / sw.max(WEIGHT_FLOOR);
    let cn = sv.map(|v| v * inv_sw);
    let dh: [f32; 4] = std::array::from_fn(|ch| {
        soft_shrink_scalar(ctr[ch] - cn[ch], ctx.scale_mul * sigma[ch], ctx.slope)
    });
    let acc_new = if ctx.position.initializes_accum() {
        dh
    } else {
        std::array::from_fn(|ch| acc_slot[ch] + dh[ch])
    };
    if ctx.position.emits_final_reconstruction() {
        *dst_slot = std::array::from_fn(|ch| cn[ch] + acc_new[ch]);
    } else {
        *dst_slot = cn;
        *acc_slot = acc_new;
    }
}

fn atrous_superblock_row(
    src: &[[f32; 4]],
    py: usize,
    ctx: AtrousScaleCtx,
    dst_row: &mut [[f32; 4]],
    acc_row: &mut [[f32; 4]],
) {
    let (mx, my) = (
        ctx.sb_w.saturating_sub(1).cast_signed(),
        ctx.sb_h.saturating_sub(1).cast_signed(),
    );
    let rows: [&[[f32; 4]]; 3] = std::array::from_fn(|ky| {
        let sy = (py.cast_signed() + (ky.cast_signed() - 1) * ctx.step)
            .clamp(0, my)
            .cast_unsigned();
        &src[sy * ctx.sb_w..(sy + 1) * ctx.sb_w]
    });
    let min_var_v = f32x8::splat(MOSAIC_DENOISE_MIN_VAR);
    let w_floor_v = f32x8::splat(WEIGHT_FLOOR);
    let neg_half_norm_tau = f32x8::splat(-0.5 * ctx.ch_norm * ctx.inv_tau_sq);
    let scale_mul_v = f32x8::splat(ctx.scale_mul);
    let slope_v = f32x8::splat(ctx.slope);
    let shot_v = ctx.noise_a.map(f32x8::splat);
    let read_v = ctx.noise_b.map(f32x8::splat);
    let inv_div_v = ctx.var_div.map(|d| f32x8::splat(1.0 / d));

    let mut x0 = 0_usize;
    while x0 + SIMD_LANES <= ctx.sb_w {
        let c: [f32x8; 4] =
            std::array::from_fn(|ch| f32x8::from(std::array::from_fn(|l| rows[1][x0 + l][ch])));
        let safe_var: [f32x8; 4] = std::array::from_fn(|ch| {
            ((shot_v[ch] * c[ch].max(f32x8::ZERO) + read_v[ch]) * inv_div_v[ch]).max(min_var_v)
        });
        let inv_var: [f32x8; 4] = std::array::from_fn(|ch| f32x8::ONE / safe_var[ch]);
        let sigma: [f32x8; 4] = std::array::from_fn(|ch| safe_var[ch].sqrt());
        let (mut sv, mut sw) = ([f32x8::ZERO; 4], f32x8::ZERO);

        for (ky, &wy) in SPATIAL_TAPS.iter().enumerate() {
            for (kx, &wx) in SPATIAL_TAPS.iter().enumerate() {
                let bdx = x0.cast_signed() + (kx.cast_signed() - 1) * ctx.step;
                let qv: [f32x8; 4] = std::array::from_fn(|ch| {
                    f32x8::from(std::array::from_fn(|l| {
                        let sx = (bdx + l.cast_signed()).clamp(0, mx).cast_unsigned();
                        rows[ky][sx][ch]
                    }))
                });
                let d0 = qv[0] - c[0];
                let d1 = qv[1] - c[1];
                let d2 = qv[2] - c[2];
                let mut d2_sum = d0 * d0 * inv_var[0] + d1 * d1 * inv_var[1] + d2 * d2 * inv_var[2];
                if ctx.topology == MosaicTopology::BayerQuad {
                    let d3 = qv[3] - c[3];
                    d2_sum += d3 * d3 * inv_var[3];
                }
                let wt = f32x8::splat(wy * wx) * (d2_sum * neg_half_norm_tau).exp();
                for ch in 0..4 {
                    sv[ch] += qv[ch] * wt;
                }
                sw += wt;
            }
        }
        let inv_sw = f32x8::ONE / sw.max(w_floor_v);
        let cn: [f32x8; 4] = std::array::from_fn(|ch| sv[ch] * inv_sw);
        let dh: [f32x8; 4] = std::array::from_fn(|ch| {
            soft_shrink_simd(c[ch] - cn[ch], scale_mul_v * sigma[ch], slope_v)
        });
        let acc_new: [f32x8; 4] = if ctx.position.initializes_accum() {
            dh
        } else {
            std::array::from_fn(|ch| {
                f32x8::from(std::array::from_fn(|l| acc_row[x0 + l][ch])) + dh[ch]
            })
        };
        let out_v: [f32x8; 4] = if ctx.position.emits_final_reconstruction() {
            std::array::from_fn(|ch| cn[ch] + acc_new[ch])
        } else {
            cn
        };
        let out_a = out_v.map(f32x8::to_array);
        let acc_a = acc_new.map(f32x8::to_array);
        for l in 0..SIMD_LANES {
            dst_row[x0 + l] = [out_a[0][l], out_a[1][l], out_a[2][l], out_a[3][l]];
            if !ctx.position.emits_final_reconstruction() {
                acc_row[x0 + l] = [acc_a[0][l], acc_a[1][l], acc_a[2][l], acc_a[3][l]];
            }
        }
        x0 += SIMD_LANES;
    }

    for px in x0..ctx.sb_w {
        atrous_superblock_scalar_px(&rows, px, mx, ctx, &mut dst_row[px], &mut acc_row[px]);
    }
}

fn reconstruct_mosaic_bayer(
    sb_denoised: &[[f32; 4]],
    (w, h): (usize, usize),
    bounds: Option<MosaicPhaseBounds>,
) -> Vec<f32> {
    let sb_w = w.div_ceil(BLOCK_BAYER);
    let mut out = vec![0.0_f32; w * h];
    let fill_row = |(y, row): (usize, &mut [f32])| {
        let by = y >> 1;
        let ry = (y & 1) << 1;
        let sb_row = &sb_denoised[by * sb_w..(by + 1) * sb_w];
        for (x, dst) in row.iter_mut().enumerate() {
            let slot = ry | (x & 1);
            let mut val = sb_row[x >> 1][slot];
            if let Some(b) = bounds {
                val = clamp_ordered_f32(val, b.min[slot], b.max[slot]);
            }
            *dst = val;
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if w * h >= MIN_PAR_BLOCKS * 4 {
        out.par_chunks_exact_mut(w).enumerate().for_each(fill_row);
        return out;
    }
    out.chunks_exact_mut(w).enumerate().for_each(fill_row);
    out
}

fn reconstruct_mosaic_xtrans(
    cfa_in: &[f32],
    sb_orig: &[[f32; 4]],
    sb_denoised: &[[f32; 4]],
    (w, h): (usize, usize),
    xt: XTransCfaPattern,
    cfg: &MosaicDenoiseConfig,
) -> Vec<f32> {
    let sb_w = w.div_ceil(BLOCK_XTRANS);
    let (na, nb) = cfg.slot_noise_ab();
    let strength = sanitize_strength(cfg.strength);
    let slope = if cfg.detail_slope.is_finite() {
        cfg.detail_slope.clamp(0.0, 1.0)
    } else {
        MOSAIC_DENOISE_DEFAULT_DETAIL_SLOPE
    };
    let bounds = cfg.phase_bounds;
    let mut out = vec![0.0_f32; w * h];
    let fill_row = |(y, row): (usize, &mut [f32])| {
        let by = y / BLOCK_XTRANS;
        let orig_row = &sb_orig[by * sb_w..(by + 1) * sb_w];
        let hat_row = &sb_denoised[by * sb_w..(by + 1) * sb_w];
        let src_row = &cfa_in[y * w..(y + 1) * w];
        for (x, dst) in row.iter_mut().enumerate() {
            let bx = x / BLOCK_XTRANS;
            let ch = xtrans_color_idx(xt, x, y);
            let sb_hat_c = hat_row[bx][ch];
            let sb_org_c = orig_row[bx][ch];
            let r_intra = src_row[x] - sb_org_c;
            let sigma_site = (na[ch] * sb_hat_c.max(0.0) + nb[ch])
                .max(MOSAIC_DENOISE_MIN_VAR)
                .sqrt();
            let t_intra = strength * MOSAIC_DENOISE_XTRANS_INTRA_GAIN * sigma_site;
            let r_out = soft_shrink_scalar(r_intra, t_intra, slope);
            let mut val = sb_hat_c + r_out;
            if let Some(b) = bounds {
                val = clamp_ordered_f32(val, b.min[ch], b.max[ch]);
            }
            *dst = val;
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if w * h >= MIN_PAR_BLOCKS * 4 {
        out.par_chunks_exact_mut(w).enumerate().for_each(fill_row);
        return out;
    }
    out.chunks_exact_mut(w).enumerate().for_each(fill_row);
    out
}

/// Fallible pre-demosaic Poisson-Gaussian edge-avoiding à-trous mosaic wavelet denoiser returning
/// [`RawDevelopError`] on zero/overflowing dimensions or a short CFA buffer.
///
/// # Errors
///
/// Returns [`RawDevelopError::InvalidDimensions`] when `width * height == 0` or overflows, and
/// [`RawDevelopError::BufferTooShort`] when `cfa_f32.len() < width * height`.
pub fn try_cpu_denoise_mosaic_f32(
    cfa_f32: &[f32],
    width: usize,
    height: usize,
    cfg: &MosaicDenoiseConfig,
) -> Result<Vec<f32>, RawDevelopError> {
    let count = width
        .checked_mul(height)
        .filter(|&n| n > 0)
        .ok_or_else(|| {
            RawDevelopError::InvalidDimensions(format!(
                "mosaic denoise dimensions {width}x{height} must be positive"
            ))
        })?;
    if cfa_f32.len() < count {
        return Err(RawDevelopError::BufferTooShort {
            actual: cfa_f32.len(),
            expected: count,
        });
    }
    Ok(run_denoise_mosaic_validated(
        &cfa_f32[..count],
        (width, height),
        cfg,
    ))
}

fn run_denoise_mosaic_validated(
    slice: &[f32],
    (width, height): (usize, usize),
    cfg: &MosaicDenoiseConfig,
) -> Vec<f32> {
    if !cfg.is_active() {
        return slice.to_vec();
    }
    let sb_orig = match cfg.cfa {
        RawCfaLayout::Bayer(_) => pack_superblocks_bayer(slice, (width, height)),
        RawCfaLayout::XTrans(xt) => pack_superblocks_xtrans(slice, (width, height), xt),
    };
    let (sb_w, sb_h) = cfg.superblock_dims(width, height);
    let sb_count = sb_w * sb_h;
    let mut buf_even = sb_orig.clone();
    let mut buf_odd = vec![[0.0_f32; 4]; sb_count];
    let mut accum = vec![[0.0_f32; 4]; sb_count];

    let topology = match cfg.cfa {
        RawCfaLayout::Bayer(_) => MosaicTopology::BayerQuad,
        RawCfaLayout::XTrans(_) => MosaicTopology::XTransTriad,
    };
    let (noise_a, noise_b) = cfg.slot_noise_ab();
    let (var_div, ch_norm) = match topology {
        MosaicTopology::BayerQuad => ([1.0, 1.0, 1.0, 1.0], BAYER_CH_NORM),
        MosaicTopology::XTransTriad => (
            [
                XTRANS_SUPERBLOCK_RED_COUNT,
                XTRANS_SUPERBLOCK_GREEN_COUNT,
                XTRANS_SUPERBLOCK_BLUE_COUNT,
                1.0,
            ],
            XTRANS_CH_NORM,
        ),
    };
    let tau = if cfg.edge_stop_tau.is_finite() && cfg.edge_stop_tau > 0.0 {
        cfg.edge_stop_tau
    } else {
        MOSAIC_DENOISE_DEFAULT_EDGE_TAU
    };
    let inv_tau_sq = 1.0 / (tau * tau).max(WEIGHT_FLOOR);
    let slope = if cfg.detail_slope.is_finite() {
        cfg.detail_slope.clamp(0.0, 1.0)
    } else {
        MOSAIC_DENOISE_DEFAULT_DETAIL_SLOPE
    };
    let strength = sanitize_strength(cfg.strength);
    let n_scales = cfg.effective_scales();

    for (s, &gain) in MOSAIC_DENOISE_SCALE_GAINS.iter().enumerate().take(n_scales) {
        let ctx = AtrousScaleCtx {
            sb_w,
            sb_h,
            step: 1_isize << s,
            topology,
            position: AtrousPassPosition::from_index(s, n_scales),
            noise_a,
            noise_b,
            var_div,
            ch_norm,
            inv_tau_sq,
            scale_mul: strength * gain,
            slope,
        };
        let (src, dst) = if s % 2 == 0 {
            (buf_even.as_slice(), buf_odd.as_mut_slice())
        } else {
            (buf_odd.as_slice(), buf_even.as_mut_slice())
        };
        #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
        if sb_count >= MIN_PAR_BLOCKS {
            dst.par_chunks_exact_mut(sb_w)
                .zip(accum.par_chunks_exact_mut(sb_w))
                .enumerate()
                .for_each(|(py, (dr, ar))| atrous_superblock_row(src, py, ctx, dr, ar));
            continue;
        }
        for (py, (dr, ar)) in dst
            .chunks_exact_mut(sb_w)
            .zip(accum.chunks_exact_mut(sb_w))
            .enumerate()
        {
            atrous_superblock_row(src, py, ctx, dr, ar);
        }
    }
    let final_sb = if n_scales.is_multiple_of(2) {
        &buf_even
    } else {
        &buf_odd
    };
    match cfg.cfa {
        RawCfaLayout::Bayer(_) => {
            reconstruct_mosaic_bayer(final_sb, (width, height), cfg.phase_bounds)
        }
        RawCfaLayout::XTrans(xt) => {
            reconstruct_mosaic_xtrans(slice, &sb_orig, final_sb, (width, height), xt, cfg)
        }
    }
}

/// Runs clean-room pre-demosaic Poisson-Gaussian edge-avoiding à-trous mosaic wavelet denoising
/// on a scene-linear `2×2` Bayer or `6×6` Fujifilm X-Trans CFA buffer, matching
/// `denoise_mosaic.tmpl.wgsl` 1:1.
///
/// Returns an unmodified copy immediately (zero-cost early no-op) when `cfg.strength <= 0.0` or
/// when inputs are malformed; prefer [`try_cpu_denoise_mosaic_f32`] when validating untrusted inputs.
#[must_use]
pub fn cpu_denoise_mosaic_f32(
    cfa_f32: &[f32],
    width: usize,
    height: usize,
    cfg: &MosaicDenoiseConfig,
) -> Vec<f32> {
    let Some(count) = width.checked_mul(height).filter(|&n| n > 0) else {
        return cfa_f32.to_vec();
    };
    if cfa_f32.len() < count {
        return cfa_f32.to_vec();
    }
    run_denoise_mosaic_validated(&cfa_f32[..count], (width, height), cfg)
}
