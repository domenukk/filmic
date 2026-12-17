//! Deterministic `wide::f32x8` SIMD + Rayon implementation of `demosaic_rcd.tmpl.wgsl`:
//! Ratio Corrected Demosaicing (`RCD`, Sanz Rodríguez) with same-phase DPC, locally-flat GIC,
//! phase-preserving mirror boundary handling, and automatic High-ISO Dual `9-tap Wiener LMMSE`
//! (Zhang & Wu 2005) + `3×3` Scharr luminance detail blending.

use dng_io::{BayerCfa, CfaColor, DngNoiseModel};
#[cfg(feature = "gpu")]
use gpu_compute::layout::ShaderType;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use crate::{
    RawDevelopError,
    constants::{
        LUMA_B, LUMA_G, LUMA_R, RCD_DPC_OUTER_CROSS_WEIGHT, RCD_DUAL_LMMSE_MIN_ISO,
        RCD_DUAL_LMMSE_MIN_NOISE_SIGMA, RCD_DUAL_LUMA_NOISE_SCALE, RCD_DUAL_MIDGREY_REF,
        RCD_DUAL_SCHARR_T0_SIGMA_MULT, RCD_DUAL_SCHARR_T1_SIGMA_MULT, RCD_EPSILON,
        RCD_RATIO_PEDESTAL, RCD_TILE_HALO_RADIUS, RCD_WIENER_CHROMA_VAR_MULT,
        RCD_WIENER_LUMA_VAR_MULT, SAME_PHASE_DPC_NEIGHBORS, clamp_ordered_f32,
        pack_cfa_quad_colors,
    },
    false_color::{
        RcdWindow3x3, suppress_false_color_and_specular_3x3_simd, suppress_false_color_row,
    },
};

const SIMD_LANES: usize = 8;
const BAND_HEIGHT: usize = 64;
const GIC_MAX_FLAT_VAR: f32 = 0.004;
const INV_NINE: f32 = 1.0 / 9.0;
const INV_SIXTEEN: f32 = 1.0 / 16.0;
const HF_LAP_SCALE: f32 = 0.35;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PARALLEL_PIXELS: usize = 4_096;

/// 48-byte uniform buffer matching `struct DemosaicRcdUniforms` in `demosaic_rcd.tmpl.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "gpu", derive(bytemuck::Pod, bytemuck::Zeroable, ShaderType))]
pub struct DemosaicRcdUniforms {
    /// `[width, height, packed_cfa_colors, dual_lmmse_enabled]`.
    pub dims_and_cfa: [u32; 4],
    /// `[black_level, dpc_threshold, gic_threshold, pedestal]`.
    pub sensor_params: [f32; 4],
    /// `[noise_a, noise_b, scharr_t0_mult, scharr_t1_mult]`.
    pub noise_and_dual: [f32; 4],
}

/// Configuration for GPU and `wide::f32x8` SIMD Ratio Corrected Demosaicing (`RCD`) and optional
/// High-ISO Dual `RCD + Wiener LMMSE` blending.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DemosaicRcdConfig {
    /// Mosaic width in pixels.
    pub width: u32,
    /// Mosaic height in pixels.
    pub height: u32,
    /// Stored `2×2` Bayer CFA layout.
    pub cfa: BayerCfa,
    /// Optional residual black-level offset subtracted per site.
    pub black_level: f32,
    /// Same-phase `±2` defective-pixel threshold (`0.0` disables).
    pub dpc_threshold: f32,
    /// Flat-region `Gr/Gb` green-imbalance threshold (`0.0` disables).
    pub gic_threshold: f32,
    /// Poisson shot-noise variance slope `a`.
    pub noise_a: f32,
    /// Gaussian read-noise variance intercept `b`.
    pub noise_b: f32,
    /// Enables high-ISO `9-tap Wiener LMMSE` + `3×3` Scharr detail blending.
    pub dual_lmmse: bool,
}

impl DemosaicRcdConfig {
    /// Creates a clean base-ISO [`DemosaicRcdConfig`] (`dual_lmmse = false`).
    #[must_use]
    pub const fn new(width: u32, height: u32, cfa: BayerCfa) -> Self {
        Self {
            width,
            height,
            cfa,
            black_level: 0.0,
            dpc_threshold: 0.0,
            gic_threshold: 0.0,
            noise_a: 0.0,
            noise_b: 0.0,
            dual_lmmse: false,
        }
    }

    /// Builds [`DemosaicRcdConfig`] from sensor parameters, ISO, and optional [`DngNoiseModel`],
    /// activating `dual_lmmse` when `iso >= 1600` or mid-grey noise exceeds `0.018`.
    #[must_use]
    pub fn from_sensor_and_noise(
        width: u32,
        height: u32,
        cfa: BayerCfa,
        (black_level, dpc_threshold, gic_threshold): (f32, f32, f32),
        iso: u32,
        dng_noise: Option<DngNoiseModel>,
    ) -> Self {
        let nm = dng_noise.unwrap_or_else(|| DngNoiseModel::from_iso(iso));
        let eff_iso = dng_noise.map_or(iso, |m| m.iso.max(iso));
        let sigma = (nm.noise_a * RCD_DUAL_MIDGREY_REF + nm.noise_b)
            .max(0.0)
            .sqrt();
        Self {
            width,
            height,
            cfa,
            black_level,
            dpc_threshold,
            gic_threshold,
            noise_a: nm.noise_a,
            noise_b: nm.noise_b,
            dual_lmmse: eff_iso >= RCD_DUAL_LMMSE_MIN_ISO || sigma > RCD_DUAL_LMMSE_MIN_NOISE_SIGMA,
        }
    }

    /// Packs [`DemosaicRcdUniforms`] for `demosaic_rcd.tmpl.wgsl`.
    #[must_use]
    pub const fn to_gpu_uniforms(&self) -> DemosaicRcdUniforms {
        DemosaicRcdUniforms {
            dims_and_cfa: [
                self.width,
                self.height,
                pack_cfa_quad_colors(self.cfa),
                self.dual_lmmse as u32,
            ],
            sensor_params: [
                self.black_level,
                self.dpc_threshold,
                self.gic_threshold,
                RCD_RATIO_PEDESTAL,
            ],
            noise_and_dual: [
                self.noise_a,
                self.noise_b,
                RCD_DUAL_SCHARR_T0_SIGMA_MULT,
                RCD_DUAL_SCHARR_T1_SIGMA_MULT,
            ],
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
fn store8(s: &mut [f32], off: usize, v: f32x8) {
    s[off..off + SIMD_LANES].copy_from_slice(&v.to_array());
}

#[inline]
fn mirror_cfa(coord: isize, limit: usize) -> usize {
    if limit <= 1 {
        return 0;
    }
    if limit == 2 {
        return (coord & 1).cast_unsigned();
    }
    let max_i = isize::try_from(limit).unwrap_or(1) - 1;
    let mut c = coord.abs();
    if c > max_i {
        c = 2 * max_i - c;
    }
    if c < 0 {
        c &= 1;
    }
    if c > max_i {
        c = if (max_i & 1) == (c & 1) {
            max_i
        } else {
            max_i - 1
        };
    }
    c.cast_unsigned()
}

#[inline]
fn cfa_at(cfa: BayerCfa, gx: isize, gy: isize) -> CfaColor {
    cfa.cell()[(((gy & 1) << 1) | (gx & 1)).cast_unsigned()]
}

#[inline]
fn load_dpc(
    src: &[f32],
    (w, h): (usize, usize),
    (gx, gy): (isize, isize),
    bl: f32,
    dt: f32,
) -> f32 {
    let raw = |x: isize, y: isize| src[mirror_cfa(y, h) * w + mirror_cfa(x, w)] - bl;
    let center = raw(gx, gy);
    if dt <= 0.0 {
        return center;
    }
    let nb: [f32; SAME_PHASE_DPC_NEIGHBORS] = [
        raw(gx - 2, gy - 2),
        raw(gx, gy - 2),
        raw(gx + 2, gy - 2),
        raw(gx - 2, gy),
        raw(gx + 2, gy),
        raw(gx - 2, gy + 2),
        raw(gx, gy + 2),
        raw(gx + 2, gy + 2),
    ];
    let (lo, hi) = nb
        .into_iter()
        .fold((nb[0], nb[0]), |(a, b), s| (a.min(s), b.max(s)));
    if center < lo - dt {
        return clamp_ordered_f32(center, lo, hi);
    }
    if center > hi + dt {
        let cross_hi = raw(gx - 1, gy)
            .max(raw(gx + 1, gy))
            .max(raw(gx, gy - 1))
            .max(raw(gx, gy + 1));
        let outer_cross_avg = RCD_DPC_OUTER_CROSS_WEIGHT
            * (raw(gx - 2, gy - 1)
                + raw(gx + 2, gy - 1)
                + raw(gx - 2, gy + 1)
                + raw(gx + 2, gy + 1)
                + raw(gx - 1, gy - 2)
                + raw(gx + 1, gy - 2)
                + raw(gx - 1, gy + 2)
                + raw(gx + 1, gy + 2));
        let is_optical_pinpoint = cross_hi > hi + dt && (cross_hi - outer_cross_avg) > dt;
        if !is_optical_pinpoint {
            return clamp_ordered_f32(center, lo, hi);
        }
    }
    center
}

const DPC_STAGE_PAD_RADIUS: usize = 2;

#[inline]
fn apply_gic_from_neighbors(c: f32, o: [f32; 4], s: [f32; 4], gic_threshold: f32) -> f32 {
    let o_span = o[0].max(o[1]).max(o[2].max(o[3])) - o[0].min(o[1]).min(o[2].min(o[3]));
    let s_span = s[0].max(s[1]).max(s[2].max(s[3])) - s[0].min(s[1]).min(s[2].min(s[3]));
    let o_avg = 0.25 * (o[0] + o[1] + o[2] + o[3]);
    let s_avg = 0.25 * (s[0] + s[1] + s[2] + s[3]);
    let lim = gic_threshold.min(GIC_MAX_FLAT_VAR);
    if o_span < lim && s_span < lim && (c - s_avg).abs() < lim && (c - o_avg).abs() < gic_threshold
    {
        c + crate::constants::gic_blend_for_threshold(gic_threshold) * (o_avg - c)
    } else {
        c
    }
}

fn load_filtered(
    src: &[f32],
    dims: (usize, usize),
    (gx, gy): (isize, isize),
    cfg: &DemosaicRcdConfig,
) -> f32 {
    let c = load_dpc(src, dims, (gx, gy), cfg.black_level, cfg.dpc_threshold);
    if cfg.gic_threshold <= 0.0 || cfa_at(cfg.cfa, gx, gy) != CfaColor::Green {
        return c;
    }
    let dpc = |x, y| load_dpc(src, dims, (x, y), cfg.black_level, cfg.dpc_threshold);
    let o = [
        dpc(gx - 1, gy - 1),
        dpc(gx + 1, gy - 1),
        dpc(gx - 1, gy + 1),
        dpc(gx + 1, gy + 1),
    ];
    let s = [
        dpc(gx, gy - 2),
        dpc(gx - 2, gy),
        dpc(gx + 2, gy),
        dpc(gx, gy + 2),
    ];
    apply_gic_from_neighbors(c, o, s, cfg.gic_threshold)
}

fn fill_cfa_pad_band(
    src: &[f32],
    (width, height): (usize, usize),
    (y0, hi): (isize, isize),
    (cs, ch): (usize, usize),
    cfg: &DemosaicRcdConfig,
    cfa_pad: &mut [f32],
) {
    if cfg.dpc_threshold > 0.0 && cfg.gic_threshold > 0.0 {
        // Stage a per-band `(ch + 4) × (cs + 4)` DPC plane so GIC reads pre-filtered neighbors
        // directly from L1 cache instead of re-evaluating 9×9=81 raw lookups per green site.
        let pad_r = DPC_STAGE_PAD_RADIUS;
        let pad_ri = isize::try_from(pad_r).unwrap_or(2);
        let dpc_w = cs + 2 * pad_r;
        let dpc_h = ch + 2 * pad_r;
        let mut dpc_buf = vec![0.0_f32; dpc_w * dpc_h];
        for dy in 0..dpc_h {
            let gy = y0 + isize::try_from(dy).unwrap_or(0) - hi - pad_ri;
            let row = &mut dpc_buf[dy * dpc_w..(dy + 1) * dpc_w];
            for (dx, slot) in row.iter_mut().enumerate() {
                let gx = isize::try_from(dx).unwrap_or(0) - hi - pad_ri;
                *slot = load_dpc(
                    src,
                    (width, height),
                    (gx, gy),
                    cfg.black_level,
                    cfg.dpc_threshold,
                );
            }
        }
        for ty in 0..ch {
            let gy = y0 + isize::try_from(ty).unwrap_or(0) - hi;
            let cy = ty + pad_r;
            let dst_row = &mut cfa_pad[ty * cs..(ty + 1) * cs];
            for (tx, slot) in dst_row.iter_mut().enumerate() {
                let gx = isize::try_from(tx).unwrap_or(0) - hi;
                let cx = tx + pad_r;
                let center = dpc_buf[cy * dpc_w + cx];
                if cfa_at(cfg.cfa, gx, gy) == CfaColor::Green {
                    let opp_green = [
                        dpc_buf[(cy - 1) * dpc_w + cx - 1],
                        dpc_buf[(cy - 1) * dpc_w + cx + 1],
                        dpc_buf[(cy + 1) * dpc_w + cx - 1],
                        dpc_buf[(cy + 1) * dpc_w + cx + 1],
                    ];
                    let same_green = [
                        dpc_buf[(cy - 2) * dpc_w + cx],
                        dpc_buf[cy * dpc_w + cx - 2],
                        dpc_buf[cy * dpc_w + cx + 2],
                        dpc_buf[(cy + 2) * dpc_w + cx],
                    ];
                    *slot =
                        apply_gic_from_neighbors(center, opp_green, same_green, cfg.gic_threshold);
                } else {
                    *slot = center;
                }
            }
        }
        return;
    }
    for ty in 0..ch {
        let gy = y0 + isize::try_from(ty).unwrap_or(0) - hi;
        let dst_row = &mut cfa_pad[ty * cs..(ty + 1) * cs];
        for (tx, slot) in dst_row.iter_mut().enumerate() {
            *slot = load_filtered(
                src,
                (width, height),
                (isize::try_from(tx).unwrap_or(0) - hi, gy),
                cfg,
            );
        }
    }
}

fn axis_fluct(
    cfa_pad: &[f32],
    cs: usize,
    (sw, sh, ss): (usize, usize, usize),
    (ux, uy): (isize, isize),
    out: &mut [f32],
) {
    let (half, q025, two, four) = (
        f32x8::splat(0.5),
        f32x8::splat(0.25),
        f32x8::splat(2.0),
        f32x8::splat(4.0),
    );
    let step = uy * isize::try_from(cs).unwrap_or(0) + ux;
    for ay in 0..sh {
        let cy = ay + 3;
        let row = &mut out[ay * ss..(ay + 1) * ss];
        for ax in (0..sw).step_by(SIMD_LANES) {
            let ci = isize::try_from(cy * cs + ax + 3).unwrap_or(0);
            let at = |k: isize| load8(cfa_pad, (ci + k * step).cast_unsigned());
            let (m3, m2, m1, p0, p1, p2, p3) = (at(-3), at(-2), at(-1), at(0), at(1), at(2), at(3));
            let d1 = m1 - p1;
            let l2 = m2 - two * p0 + p2;
            let h4 = m3 - two * m2 - m1 + four * p0 - p1 - two * p2 + p3;
            store8(row, ax, d1 * d1 + half * l2 * l2 + q025 * h4 * h4);
        }
    }
}

fn smooth_ratio(
    sa: &[f32],
    sb: &[f32],
    ss: usize,
    (ow, oh, os, off): (usize, usize, usize, usize),
    diag: bool,
    out: &mut [f32],
) {
    let (half, e8, eps, heps) = (
        f32x8::splat(0.5),
        f32x8::splat(0.125),
        f32x8::splat(RCD_EPSILON),
        f32x8::splat(0.5 * RCD_EPSILON),
    );
    for oy in 0..oh {
        let ay = oy + off;
        let dst = &mut out[oy * os..(oy + 1) * os];
        for ox in (0..ow).step_by(SIMD_LANES) {
            let ax = ox + off;
            let sm = |b: &[f32]| {
                let nb = if diag {
                    load8(b, (ay - 1) * ss + ax - 1)
                        + load8(b, (ay - 1) * ss + ax + 1)
                        + load8(b, (ay + 1) * ss + ax - 1)
                        + load8(b, (ay + 1) * ss + ax + 1)
                } else {
                    load8(b, (ay - 1) * ss + ax)
                        + load8(b, (ay + 1) * ss + ax)
                        + load8(b, ay * ss + ax - 1)
                        + load8(b, ay * ss + ax + 1)
                };
                half * load8(b, ay * ss + ax) + e8 * nb
            };
            let (a, b) = (sm(sa), sm(sb));
            store8(dst, ox, (a + heps) / (a + b + eps));
        }
    }
}

#[inline]
fn ratio_green(c0: f32x8, cm1: f32x8, cm2: f32x8) -> f32x8 {
    let z = f32x8::ZERO;
    let (c0p, cm1p, cm2p) = (c0.max(z), cm1.max(z), cm2.max(z));
    let l0 = f32x8::splat(0.5) * (c0p + cm1p);
    let l1 = f32x8::splat(0.5) * (cm2p + cm1p);
    let ped = f32x8::splat(RCD_RATIO_PEDESTAL);
    let r = (f32x8::splat(2.0) * (l0 + ped))
        / (f32x8::splat(2.0 * RCD_RATIO_PEDESTAL + RCD_EPSILON) + l0 + l1);
    cm1p * r + cm1.min(z)
}

fn green_band(
    cfa_pad: &[f32],
    cs: usize,
    vh: &[f32],
    (vw, vh_h, vs): (usize, usize, usize),
    y0: isize,
    cfa: BayerCfa,
    out: &mut [f32],
) {
    let (eps, heps) = (f32x8::splat(RCD_EPSILON), f32x8::splat(0.5 * RCD_EPSILON));
    for sy in 0..vh_h {
        let gy = y0 + isize::try_from(sy).unwrap_or(0) - 2;
        let cy = sy + 4;
        let gmask = f32x8::from(std::array::from_fn(|l| {
            if cfa_at(cfa, isize::try_from(l).unwrap_or(0) - 2, gy) == CfaColor::Green {
                1.0
            } else {
                0.0
            }
        }));
        let dst = &mut out[sy * vs..(sy + 1) * vs];
        for sx in (0..vw).step_by(SIMD_LANES) {
            let cx = sx + 4;
            let c0 = load8(cfa_pad, cy * cs + cx);
            let axis = |step: isize| {
                let base = isize::try_from(cy * cs + cx).unwrap_or(0);
                let at = |k: isize| load8(cfa_pad, (base + k * step).cast_unsigned());
                let (m1, m2, m3, p1, p2, p3) = (at(-1), at(-2), at(-3), at(1), at(2), at(3));
                let (gm, gp) = (ratio_green(c0, m1, m2), ratio_green(c0, p1, p2));
                let wm = (c0 - m2) * (c0 - m2) + (m1 - m3) * (m1 - m3);
                let wp = (c0 - p2) * (c0 - p2) + (p1 - p3) * (p1 - p3);
                (gm + (gp - gm) * ((wm + heps) / (wm + wp + eps)))
                    .max(m1.min(p1))
                    .min(m1.max(p1))
            };
            let (gh, gv) = (axis(1), axis(isize::try_from(cs).unwrap_or(0)));
            let gi = gv + (gh - gv) * load8(vh, sy * vs + sx);
            store8(dst, sx, gi + (c0 - gi) * gmask);
        }
    }
}

struct Planes<'a> {
    cfa: &'a [f32],
    cs: usize,
    g: &'a [f32],
    vh: &'a [f32],
    vs: usize,
    pq: &'a [f32],
    ps: usize,
}

fn rcd_rgb_row(
    pl: &Planes<'_>,
    (qy, pq_w, gy): (usize, usize, isize),
    cfa: BayerCfa,
    (or, og, ob): (&mut [f32], &mut [f32], &mut [f32]),
) {
    let (eps, heps, q025, q125) = (
        f32x8::splat(RCD_EPSILON),
        f32x8::splat(0.5 * RCD_EPSILON),
        f32x8::splat(0.25),
        f32x8::splat(1.25),
    );
    let (sy, cy) = (qy + 1, qy + 5);
    let cols: [CfaColor; SIMD_LANES] =
        std::array::from_fn(|l| cfa_at(cfa, isize::try_from(l).unwrap_or(0) - 1, gy));
    let next_r: [bool; SIMD_LANES] =
        std::array::from_fn(|l| cfa_at(cfa, isize::try_from(l).unwrap_or(0), gy) == CfaColor::Red);
    for qx in (0..pq_w).step_by(SIMD_LANES) {
        let (sx, cx) = (qx + 1, qx + 5);
        let (c0, g0) = (load8(pl.cfa, cy * pl.cs + cx), load8(pl.g, sy * pl.vs + sx));
        let dc = [
            load8(pl.cfa, (cy - 1) * pl.cs + cx - 1),
            load8(pl.cfa, (cy + 1) * pl.cs + cx + 1),
            load8(pl.cfa, (cy - 1) * pl.cs + cx + 1),
            load8(pl.cfa, (cy + 1) * pl.cs + cx - 1),
        ];
        let dd = [
            dc[0] - load8(pl.g, (sy - 1) * pl.vs + sx - 1),
            dc[1] - load8(pl.g, (sy + 1) * pl.vs + sx + 1),
            dc[2] - load8(pl.g, (sy - 1) * pl.vs + sx + 1),
            dc[3] - load8(pl.g, (sy + 1) * pl.vs + sx - 1),
        ];
        let sq = |a: f32x8| a * a;
        let (s0, s1) = (
            sq(c0 - load8(pl.cfa, (cy - 2) * pl.cs + cx - 2)),
            sq(c0 - load8(pl.cfa, (cy + 2) * pl.cs + cx + 2)),
        );
        let (s2, s3) = (
            sq(c0 - load8(pl.cfa, (cy - 2) * pl.cs + cx + 2)),
            sq(c0 - load8(pl.cfa, (cy + 2) * pl.cs + cx - 2)),
        );
        let dp = dd[0] + (dd[1] - dd[0]) * ((s0 + heps) / (s0 + s1 + eps));
        let dq = dd[2] + (dd[3] - dd[2]) * ((s2 + heps) / (s2 + s3 + eps));
        let opp = (g0 + dp + (dq - dp) * load8(pl.pq, qy * pl.ps + qx))
            .max(dc[0].min(dc[1]).min(dc[2].min(dc[3])).min(g0))
            .min(dc[0].max(dc[1]).max(dc[2].max(dc[3])).max(g0));

        let (cw, ce) = (
            load8(pl.cfa, cy * pl.cs + cx - 1),
            load8(pl.cfa, cy * pl.cs + cx + 1),
        );
        let kw = sq(c0 - load8(pl.cfa, cy * pl.cs + cx - 2))
            / (q025 + load8(pl.vh, sy * pl.vs + sx - 1));
        let ke = sq(c0 - load8(pl.cfa, cy * pl.cs + cx + 2))
            / (q025 + load8(pl.vh, sy * pl.vs + sx + 1));
        let (dw, de) = (
            cw - load8(pl.g, sy * pl.vs + sx - 1),
            ce - load8(pl.g, sy * pl.vs + sx + 1),
        );
        let hi = (g0 + dw + (de - dw) * ((kw + heps) / (kw + ke + eps)))
            .max(cw.min(ce).min(g0))
            .min(cw.max(ce).max(g0));

        let (cn, cs_v) = (
            load8(pl.cfa, (cy - 1) * pl.cs + cx),
            load8(pl.cfa, (cy + 1) * pl.cs + cx),
        );
        let kn = sq(c0 - load8(pl.cfa, (cy - 2) * pl.cs + cx))
            / (q125 - load8(pl.vh, (sy - 1) * pl.vs + sx));
        let ks = sq(c0 - load8(pl.cfa, (cy + 2) * pl.cs + cx))
            / (q125 - load8(pl.vh, (sy + 1) * pl.vs + sx));
        let (dn, ds) = (
            cn - load8(pl.g, (sy - 1) * pl.vs + sx),
            cs_v - load8(pl.g, (sy + 1) * pl.vs + sx),
        );
        let vi = (g0 + dn + (ds - dn) * ((kn + heps) / (kn + ks + eps)))
            .max(cn.min(cs_v).min(g0))
            .min(cn.max(cs_v).max(g0));

        let (ca, ga, oa, ha, va) = (
            c0.to_array(),
            g0.to_array(),
            opp.to_array(),
            hi.to_array(),
            vi.to_array(),
        );
        for l in 0..SIMD_LANES {
            let (rp, gp, bp) = match cols[l] {
                CfaColor::Red => (ca[l], ga[l], oa[l]),
                CfaColor::Blue => (oa[l], ga[l], ca[l]),
                CfaColor::Green if next_r[l] => (ha[l], ga[l], va[l]),
                CfaColor::Green => (va[l], ga[l], ha[l]),
            };
            (or[qx + l], og[qx + l], ob[qx + l]) = (rp, gp, bp);
        }
    }
}

fn scharr_mask(yt: &[f32x8; 9], sig_sq: f32x8) -> f32x8 {
    let i16 = f32x8::splat(INV_SIXTEEN);
    let sh = (f32x8::splat(3.0) * (yt[2] - yt[0] + yt[8] - yt[6])
        + f32x8::splat(10.0) * (yt[5] - yt[3]))
        * i16;
    let sv = (f32x8::splat(3.0) * (yt[6] - yt[0] + yt[8] - yt[2])
        + f32x8::splat(10.0) * (yt[7] - yt[1]))
        * i16;
    let y2 = f32x8::splat(2.0) * yt[4];
    let lap =
        f32x8::splat(HF_LAP_SCALE) * (y2 - yt[3] - yt[5]).abs().max((y2 - yt[1] - yt[7]).abs());
    let det = (sh * sh + sv * sv).sqrt().max(lap);
    let sl = f32x8::splat(RCD_DUAL_LUMA_NOISE_SCALE) * sig_sq.sqrt();
    let t0 = f32x8::splat(RCD_DUAL_SCHARR_T0_SIGMA_MULT) * sl;
    let t1 = f32x8::splat(RCD_DUAL_SCHARR_T1_SIGMA_MULT) * sl;
    let t = ((det - t0) / (t1 - t0).max(f32x8::splat(RCD_EPSILON)))
        .max(f32x8::ZERO)
        .min(f32x8::ONE);
    t * t * (f32x8::splat(3.0) - f32x8::splat(2.0) * t)
}

fn blend_lmmse_row(
    (rr, rg, rb): (&[f32], &[f32], &[f32]),
    ps: usize,
    qy: usize,
    img_w: usize,
    cfg: &DemosaicRcdConfig,
    dst: &mut [[f32; 3]],
) {
    let (inv9, eps) = (f32x8::splat(INV_NINE), f32x8::splat(RCD_EPSILON));
    let (lr, lg, lb) = (
        f32x8::splat(LUMA_R),
        f32x8::splat(LUMA_G),
        f32x8::splat(LUMA_B),
    );
    for col in (0..img_w).step_by(SIMD_LANES) {
        let qx = col + 1;
        let (mut rt, mut gt, mut bt) = ([f32x8::ZERO; 9], [f32x8::ZERO; 9], [f32x8::ZERO; 9]);
        let (mut yt, mut drt, mut dbt) = ([f32x8::ZERO; 9], [f32x8::ZERO; 9], [f32x8::ZERO; 9]);
        let (mut my, mut mg, mut mdr, mut mdb) =
            (f32x8::ZERO, f32x8::ZERO, f32x8::ZERO, f32x8::ZERO);
        for k in 0..9 {
            let off = (qy + k / 3 - 1) * ps + qx + (k % 3) - 1;
            let (rv, gv, bv) = (load8(rr, off), load8(rg, off), load8(rb, off));
            let yv = lr * rv + lg * gv + lb * bv;
            let (drv, dbv) = (rv - gv, bv - gv);
            (rt[k], gt[k], bt[k]) = (rv, gv, bv);
            (yt[k], drt[k], dbt[k]) = (yv, drv, dbv);
            (my, mg, mdr, mdb) = (my + yv, mg + gv, mdr + drv, mdb + dbv);
        }
        (my, mg, mdr, mdb) = (my * inv9, mg * inv9, mdr * inv9, mdb * inv9);
        let (mut vg, mut vdr, mut vdb) = (f32x8::ZERO, f32x8::ZERO, f32x8::ZERO);
        for k in 0..9 {
            vg += (gt[k] - mg) * (gt[k] - mg);
            vdr += (drt[k] - mdr) * (drt[k] - mdr);
            vdb += (dbt[k] - mdb) * (dbt[k] - mdb);
        }
        let s2 = (f32x8::splat(cfg.noise_a) * my.max(f32x8::ZERO) + f32x8::splat(cfg.noise_b))
            .max(f32x8::splat(1.0e-8));
        let (nvg, nvc) = (
            f32x8::splat(RCD_WIENER_LUMA_VAR_MULT) * s2,
            f32x8::splat(RCD_WIENER_CHROMA_VAR_MULT) * s2,
        );
        let wien = |v: f32x8, nv: f32x8, m: f32x8, c: f32x8| {
            let sg = (v * inv9 - nv).max(f32x8::ZERO);
            m + (sg / (sg + nv + eps)) * (c - m)
        };
        let lmmse_green = wien(vg, nvg, mg, gt[4]);
        let lmmse_red = lmmse_green + wien(vdr, nvc, mdr, drt[4]);
        let lmmse_blue = lmmse_green + wien(vdb, nvc, mdb, dbt[4]);
        let m = scharr_mask(&yt, s2);
        let window = RcdWindow3x3 {
            r: &rt,
            g: &gt,
            b: &bt,
            y: &yt,
            dr: &drt,
            db: &dbt,
        };
        let (rc, gc, bc) =
            suppress_false_color_and_specular_3x3_simd(&window, (cfg.noise_a, cfg.noise_b));
        let ro = (lmmse_red + (rc - lmmse_red) * m).to_array();
        let go = (lmmse_green + (gc - lmmse_green) * m).to_array();
        let bo = (lmmse_blue + (bc - lmmse_blue) * m).to_array();
        for l in 0..(img_w - col).min(SIMD_LANES) {
            dst[col + l] = [ro[l], go[l], bo[l]];
        }
    }
}

fn process_band(
    src: &[f32],
    (w, h): (usize, usize),
    y_start: usize,
    band: &mut [[f32; 3]],
    cfg: &DemosaicRcdConfig,
) {
    let bh = band.len() / w;
    let halo = RCD_TILE_HALO_RADIUS;
    let pq_w = (w + 2).next_multiple_of(SIMD_LANES);
    let ps = pq_w + SIMD_LANES;
    let vh_w = (w + 4).next_multiple_of(SIMD_LANES);
    let vs = vh_w + SIMD_LANES;
    let st_w = (w + 6).next_multiple_of(SIMD_LANES);
    let ss = st_w + SIMD_LANES;
    let cs = ss + 6;
    let (ch, sh, vh_h, pq_h) = (bh + 2 * halo, bh + 6, bh + 4, bh + 2);
    let y0 = isize::try_from(y_start).unwrap_or(0);
    let hi = isize::try_from(halo).unwrap_or(6);
    let mut cfa_pad = vec![0.0_f32; cs * ch];
    fill_cfa_pad_band(src, (w, h), (y0, hi), (cs, ch), cfg, &mut cfa_pad);
    let (mut sa, mut sb) = (vec![0.0_f32; ss * sh], vec![0.0_f32; ss * sh]);
    axis_fluct(&cfa_pad, cs, (st_w, sh, ss), (0, 1), &mut sa);
    axis_fluct(&cfa_pad, cs, (st_w, sh, ss), (1, 0), &mut sb);
    let mut vh = vec![0.0_f32; vs * vh_h];
    smooth_ratio(&sa, &sb, ss, (vh_w, vh_h, vs, 1), false, &mut vh);
    let mut g = vec![0.0_f32; vs * vh_h];
    green_band(&cfa_pad, cs, &vh, (vh_w, vh_h, vs), y0, cfg.cfa, &mut g);
    axis_fluct(&cfa_pad, cs, (st_w, sh, ss), (1, 1), &mut sa);
    axis_fluct(&cfa_pad, cs, (st_w, sh, ss), (1, -1), &mut sb);
    let mut pq = vec![0.0_f32; ps * pq_h];
    smooth_ratio(&sa, &sb, ss, (pq_w, pq_h, ps, 2), true, &mut pq);
    let pl = Planes {
        cfa: &cfa_pad,
        cs,
        g: &g,
        vh: &vh,
        vs,
        pq: &pq,
        ps,
    };
    let (mut rr, mut rg, mut rb) = (
        vec![0.0; ps * pq_h],
        vec![0.0; ps * pq_h],
        vec![0.0; ps * pq_h],
    );
    for qy in 0..pq_h {
        let rs = qy * ps;
        rcd_rgb_row(
            &pl,
            (qy, pq_w, y0 + isize::try_from(qy).unwrap_or(0) - 1),
            cfg.cfa,
            (
                &mut rr[rs..rs + ps],
                &mut rg[rs..rs + ps],
                &mut rb[rs..rs + ps],
            ),
        );
    }
    if cfg.dual_lmmse {
        for (ry, dst) in band.chunks_exact_mut(w).enumerate() {
            blend_lmmse_row((&rr, &rg, &rb), ps, ry + 1, w, cfg, dst);
        }
    } else {
        for (ry, dst) in band.chunks_exact_mut(w).enumerate() {
            suppress_false_color_row(
                (&rr, &rg, &rb),
                ps,
                ry + 1,
                w,
                (cfg.noise_a, cfg.noise_b),
                dst,
            );
        }
    }
}

/// Demosaics an unbounded scene-linear `f32` Bayer CFA plane into linear RGB (`Vec<[f32; 3]>`)
/// via `wide::f32x8` SIMD + Rayon, matching `demosaic_rcd.tmpl.wgsl`.
///
/// # Errors
///
/// Returns [`RawDevelopError`] if dimensions are zero, overflow, or `cfa_f32` is shorter than
/// `width * height`.
pub fn cpu_rcd_demosaic_bayer_f32(
    cfa_f32: &[f32],
    cfg: &DemosaicRcdConfig,
) -> Result<Vec<[f32; 3]>, RawDevelopError> {
    let w = usize::try_from(cfg.width)
        .map_err(|_| RawDevelopError::BufferOverflow("Width overflow".to_owned()))?;
    let h = usize::try_from(cfg.height)
        .map_err(|_| RawDevelopError::BufferOverflow("Height overflow".to_owned()))?;
    if w == 0 || h == 0 {
        return Err(RawDevelopError::InvalidDimensions(
            "Bayer mosaic dimensions must be > 0".to_owned(),
        ));
    }
    let count = w
        .checked_mul(h)
        .ok_or_else(|| RawDevelopError::BufferOverflow("Buffer size overflow".to_owned()))?;
    if cfa_f32.len() < count {
        return Err(RawDevelopError::BufferTooShort {
            actual: cfa_f32.len(),
            expected: count,
        });
    }
    let src = &cfa_f32[..count];
    let mut out = vec![[0.0_f32; 3]; count];
    let band_px = w.saturating_mul(BAND_HEIGHT).max(w);
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if count >= MIN_PARALLEL_PIXELS {
        out.par_chunks_mut(band_px)
            .enumerate()
            .for_each(|(i, s)| process_band(src, (w, h), i * BAND_HEIGHT, s, cfg));
        return Ok(out);
    }
    for (i, s) in out.chunks_mut(band_px).enumerate() {
        process_band(src, (w, h), i * BAND_HEIGHT, s, cfg);
    }
    Ok(out)
}
