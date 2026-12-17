//! `wide::f32x8` SIMD + Rayon kernels and GainMap-aware clip threshold sampling for
//! [`super`] (`hlrecon_pyramid`), matching `hlrecon_pyramid.tmpl.wgsl` 1:1.

use dng_io::{DngGainMapOpcode, PackedDngGainMap};
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use super::{
    BINOM5, CA_DESAT_CONF_CUTOFF, CA_DESAT_RATIO_FULL, CA_DESAT_RATIO_ONSET, HlreconMosaicCfa,
    HlreconPyramidConfig, INV_THREE, MAX_CHROMA_RATIO, MAX_RECON_MULT, MIN_CHROMA_RATIO,
    MIN_LOCAL_SUM, PYR_APPLY_CONF_FULL, PYR_COARSE_CONF_DECAY, PYR_FULL_CLIP_CHROMA_KEEP,
    PYR_WEIGHT_EPS, PyrTexel, SIG_MIN_ONSET, SIG_MIN_SPAN, SIG_PEAK_ONSET, SIG_PEAK_SPAN,
    UNCLIP_MARGIN_SPAN, WB_EPS,
};
use crate::quad_bayer::sample_opcode2_gain;

const SIMD_LANES: usize = 8;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PARALLEL_ROWS: usize = 16;

/// Gain-map clip-threshold source for CPU highlight pyramid & local opposed reconstruction.
#[derive(Copy, Clone, Debug)]
pub(crate) enum HlreconGainMapSource<'a> {
    None,
    Packed {
        map: &'a PackedDngGainMap,
        strip_y_offset: usize,
    },
    Opcodes(&'a [DngGainMapOpcode]),
}

impl HlreconGainMapSource<'_> {
    #[inline]
    pub(crate) fn sample_site_gain(
        &self,
        cfa: HlreconMosaicCfa,
        px: usize,
        py: usize,
        (w, h): (usize, usize),
    ) -> f32 {
        match *self {
            Self::None => 1.0,
            Self::Packed {
                map,
                strip_y_offset,
            } => {
                let plane_idx = match cfa {
                    HlreconMosaicCfa::XTrans(_) => 0,
                    HlreconMosaicCfa::Bayer(_) => {
                        let gy = strip_y_offset.saturating_add(py);
                        ((gy & 1) << 1) | (px & 1)
                    }
                };
                sample_packed_gain_map(map, plane_idx, px, py, strip_y_offset)
            }
            Self::Opcodes(ops) => sample_opcode2_gain(ops, py, px, h, w),
        }
    }

    #[inline]
    pub(crate) fn sample_channel_gain(
        &self,
        cfa: HlreconMosaicCfa,
        ch: usize,
        px: usize,
        py: usize,
        (w, h): (usize, usize),
    ) -> f32 {
        match *self {
            Self::None => 1.0,
            Self::Packed {
                map,
                strip_y_offset,
            } => {
                let plane_idx = match cfa {
                    HlreconMosaicCfa::XTrans(_) => 0,
                    HlreconMosaicCfa::Bayer(bayer) => {
                        let rep_slot = bayer
                            .cell()
                            .iter()
                            .position(|&c| super::cfa_color_to_idx(c) == ch)
                            .unwrap_or(0);
                        let full_row_bit = ((rep_slot >> 1) ^ (strip_y_offset & 1)) & 1;
                        (full_row_bit << 1) | (rep_slot & 1)
                    }
                };
                sample_packed_gain_map(map, plane_idx, px, py, strip_y_offset)
            }
            Self::Opcodes(ops) => match cfa {
                HlreconMosaicCfa::XTrans(_) => sample_opcode2_gain(ops, py, px, h, w),
                HlreconMosaicCfa::Bayer(bayer) => {
                    let rep_slot = bayer
                        .cell()
                        .iter()
                        .position(|&c| super::cfa_color_to_idx(c) == ch)
                        .unwrap_or(0);
                    let (sy, sx) = ((rep_slot >> 1) & 1, rep_slot & 1);
                    let (mut sum, mut cnt) = (0.0_f32, 0.0_f32);
                    let (cy, cx) = (
                        isize::try_from(py).unwrap_or(0),
                        isize::try_from(px).unwrap_or(0),
                    );
                    for dy in -1_isize..=1 {
                        let ny = clamp_idx(cy + dy, h);
                        if (ny & 1) != sy {
                            continue;
                        }
                        for dx in -1_isize..=1 {
                            let nx = clamp_idx(cx + dx, w);
                            if (nx & 1) != sx {
                                continue;
                            }
                            sum += sample_opcode2_gain(ops, ny, nx, h, w);
                            cnt += 1.0;
                        }
                    }
                    if cnt > 0.0 {
                        sum / cnt
                    } else {
                        let (pr, pc) = (((py & !1) | sy).min(h - 1), ((px & !1) | sx).min(w - 1));
                        sample_opcode2_gain(ops, pr, pc, h, w)
                    }
                }
            },
        }
    }

    #[inline]
    pub(crate) fn min_gain_floor(&self) -> f32 {
        match *self {
            Self::None => 1.0,
            Self::Packed { map, .. } => map
                .planes
                .iter()
                .copied()
                .filter(|v| v.is_finite() && *v > WB_EPS)
                .fold(1.0_f32, f32::min),
            Self::Opcodes(ops) => ops
                .iter()
                .map(|gm| {
                    gm.gains
                        .iter()
                        .copied()
                        .filter(|v| v.is_finite() && *v > WB_EPS)
                        .fold(1.0_f32, f32::min)
                })
                .fold(1.0_f32, |acc, g| (acc * g).max(WB_EPS)),
        }
    }
}

#[inline]
pub(crate) fn usize_to_f32(v: usize) -> f32 {
    f32::from(u16::try_from(v).unwrap_or(u16::MAX))
}

#[inline]
pub(crate) fn floor_nonneg_to_usize(v: f32, limit_excl: usize) -> usize {
    if !v.is_finite() || v <= 0.0 || limit_excl <= 1 {
        return 0;
    }
    let max_idx = limit_excl - 1;
    let floored = v.floor();
    let (mut lo, mut hi) = (0_usize, max_idx);
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        if usize_to_f32(mid) <= floored {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

#[inline]
fn sample_packed_gain_map(
    map: &PackedDngGainMap,
    plane_idx: usize,
    px: usize,
    py: usize,
    strip_y_offset: usize,
) -> f32 {
    let pts_v = map.grid[0] as usize;
    let pts_h = map.grid[1] as usize;
    if pts_v == 0 || pts_h == 0 {
        return 1.0;
    }
    let top = map.grid[2] as usize;
    let left = map.grid[3] as usize;
    let bottom = map.bounds[0] as usize;
    let right = map.bounds[1] as usize;
    let gy_px = strip_y_offset.saturating_add(py);
    if gy_px < top || gy_px >= bottom || px < left || px >= right {
        return 1.0;
    }
    let full_h = usize_to_f32((map.bounds[2] as usize).max(1));
    let full_w = usize_to_f32((map.bounds[3] as usize).max(1));
    let rel_v = (usize_to_f32(gy_px) + 0.5) / full_h;
    let rel_h = (usize_to_f32(px) + 0.5) / full_w;
    let max_grid_v = usize_to_f32(pts_v.saturating_sub(1));
    let max_grid_h = usize_to_f32(pts_h.saturating_sub(1));

    let gy = ((rel_v - map.geom[0]) * map.geom[2]).clamp(0.0, max_grid_v);
    let gx = ((rel_h - map.geom[1]) * map.geom[3]).clamp(0.0, max_grid_h);
    let y0 = floor_nonneg_to_usize(gy, pts_v);
    let x0 = floor_nonneg_to_usize(gx, pts_h);
    let y1 = (y0 + 1).min(pts_v - 1);
    let x1 = (x0 + 1).min(pts_h - 1);
    let fy = gy - usize_to_f32(y0);
    let fx = gx - usize_to_f32(x0);

    let stride = pts_v * pts_h;
    let base = (plane_idx & 3) * stride;
    if base + stride > map.planes.len() {
        return 1.0;
    }
    let g00 = map.planes[base + y0 * pts_h + x0];
    let g01 = map.planes[base + y0 * pts_h + x1];
    let g10 = map.planes[base + y1 * pts_h + x0];
    let g11 = map.planes[base + y1 * pts_h + x1];
    let top_v = g00 + (g01 - g00) * fx;
    let bot_v = g10 + (g11 - g10) * fx;
    top_v + (bot_v - top_v) * fy
}

#[inline]
pub(super) fn smooth01(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[inline]
pub(super) fn clamp_idx(coord: isize, limit: usize) -> usize {
    if coord <= 0 {
        0
    } else {
        coord.cast_unsigned().min(limit - 1)
    }
}

#[inline]
fn desaturate_boundary_fringe(rgb: [f32; 3], unclip_conf: f32, desat_max_blend: f32) -> [f32; 3] {
    if desat_max_blend <= 0.0 || unclip_conf >= CA_DESAT_CONF_CUTOFF {
        return rgb;
    }
    let hi = rgb[0].max(rgb[1]).max(rgb[2]);
    let lo = rgb[0].min(rgb[1]).min(rgb[2]).max(PYR_WEIGHT_EPS);
    let ratio = hi / lo;
    if ratio <= CA_DESAT_RATIO_ONSET {
        return rgb;
    }
    let rim = 1.0 - unclip_conf / CA_DESAT_CONF_CUTOFF;
    let excess =
        smooth01((ratio - CA_DESAT_RATIO_ONSET) / (CA_DESAT_RATIO_FULL - CA_DESAT_RATIO_ONSET));
    let blend = desat_max_blend * rim * excess;
    let avg = (rgb[0] + rgb[1] + rgb[2]) * INV_THREE;
    rgb.map(|c| c + (avg - c) * blend)
}

/// `wide::f32x8` fast-skip scan returning `true` iff any photosite reaches its onset threshold.
pub(super) fn mosaic_has_clipped_highlights_simd(
    cfg: &HlreconPyramidConfig,
    cfa_f32: &[f32],
    gm: HlreconGainMapSource<'_>,
) -> bool {
    let expected = cfg.width.saturating_mul(cfg.height);
    if expected == 0 || cfa_f32.len() < expected {
        return false;
    }
    let clip_frac = cfg.effective_clip_frac();
    let (onset_frac, _) = cfg.hlrecon.smooth_onset_and_span();
    let base_onsets = cfg
        .wb_gains_rgb
        .map(|w| onset_frac * clip_frac * w.max(WB_EPS));
    let min_gain = gm.min_gain_floor().max(WB_EPS);
    let min_onset = base_onsets[0].min(base_onsets[1]).min(base_onsets[2]) * min_gain;
    let min_onset_v = f32x8::splat(min_onset);
    let w = cfg.width;
    let h = cfg.height;
    for (y, row) in cfa_f32[..expected].chunks_exact(w).enumerate() {
        let (chunks, rem) = row.as_chunks::<SIMD_LANES>();
        for (bi, blk) in chunks.iter().enumerate() {
            if f32x8::from(*blk).simd_ge(min_onset_v).any() {
                let x0 = bi * SIMD_LANES;
                for (lane, &v) in blk.iter().enumerate() {
                    let x = x0 + lane;
                    let gain = gm.sample_site_gain(cfg.cfa, x, y, (w, h)).max(WB_EPS);
                    if v >= base_onsets[cfg.cfa.color_idx_at(x, y)] * gain {
                        return true;
                    }
                }
            }
        }
        let rx0 = chunks.len() * SIMD_LANES;
        for (i, &v) in rem.iter().enumerate() {
            let x = rx0 + i;
            if v >= min_onset {
                let gain = gm.sample_site_gain(cfg.cfa, x, y, (w, h)).max(WB_EPS);
                if v >= base_onsets[cfg.cfa.color_idx_at(x, y)] * gain {
                    return true;
                }
            }
        }
    }
    false
}

pub(super) fn gather_l0_level(
    cfg: &HlreconPyramidConfig,
    cfa_f32: &[f32],
    (l0_w, l0_h): (usize, usize),
    gm: HlreconGainMapSource<'_>,
) -> Vec<PyrTexel> {
    let blk = cfg.cfa.block_size();
    let wb = cfg.wb_gains_rgb.map(|g| g.max(WB_EPS));
    let min_wb = wb[0].min(wb[1]).min(wb[2]);
    let clip_frac = cfg.effective_clip_frac();
    let desat_max = cfg.hlrecon.desat_max_blend();
    let (w, h) = (cfg.width, cfg.height);
    let mut out = vec![[0.0_f32; 4]; l0_w * l0_h];

    let fill_row = |(by, row): (usize, &mut [PyrTexel])| {
        let y0 = (by * blk).min(h - 1);
        for (bx, dst) in row.iter_mut().enumerate() {
            let x0 = (bx * blk).min(w - 1);
            let (mut sums, mut cnts, mut conf) = ([0.0_f32; 3], [0.0_f32; 3], 1.0_f32);
            for sy in 0..blk {
                let y = (y0 + sy).min(h - 1);
                for sx in 0..blk {
                    let x = (x0 + sx).min(w - 1);
                    let ch = cfg.cfa.color_idx_at(x, y);
                    let sv = cfa_f32[y * w + x];
                    let gain = gm.sample_site_gain(cfg.cfa, x, y, (w, h)).max(WB_EPS);
                    let tau = clip_frac * wb[ch] * gain;
                    let span = (UNCLIP_MARGIN_SPAN * tau).max(PYR_WEIGHT_EPS);
                    conf = conf.min(((tau - sv) / span).clamp(0.0, 1.0));
                    sums[ch] += sv.max(0.0);
                    cnts[ch] += 1.0;
                }
            }
            if conf <= 0.0 || cnts[0] <= 0.0 || cnts[1] <= 0.0 || cnts[2] <= 0.0 {
                continue;
            }
            let raw_rgb = [sums[0] / cnts[0], sums[1] / cnts[1], sums[2] / cnts[2]];
            let peak = raw_rgb[0].max(raw_rgb[1]).max(raw_rgb[2]);
            let low = raw_rgb[0].min(raw_rgb[1]).min(raw_rgb[2]);
            let sig = smooth01((peak - SIG_PEAK_ONSET * min_wb) / (SIG_PEAK_SPAN * min_wb))
                * smooth01((low - SIG_MIN_ONSET * min_wb) / (SIG_MIN_SPAN * min_wb));
            let wt = conf * sig;
            if wt > PYR_WEIGHT_EPS {
                let clean = desaturate_boundary_fringe(raw_rgb, conf, desat_max);
                *dst = [clean[0], clean[1], clean[2], wt];
            }
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if l0_h >= MIN_PARALLEL_ROWS {
        out.par_chunks_exact_mut(l0_w)
            .enumerate()
            .for_each(fill_row);
        return out;
    }
    out.chunks_exact_mut(l0_w).enumerate().for_each(fill_row);
    out
}

pub(super) fn reduce_5x5_level_simd(
    src: &[PyrTexel],
    (src_w, src_h): (usize, usize),
    (dst_w, dst_h): (usize, usize),
) -> Vec<PyrTexel> {
    let mut dst = vec![[0.0_f32; 4]; dst_w * dst_h];
    let eps_v = f32x8::splat(PYR_WEIGHT_EPS);
    let fill_row = |(dy, row): (usize, &mut [PyrTexel])| {
        let cy = isize::try_from(dy * 2).unwrap_or(0);
        let sy_rows: [usize; 5] =
            std::array::from_fn(|ky| clamp_idx(cy + isize::try_from(ky).unwrap_or(2) - 2, src_h));
        let (blocks, tail) = row.as_chunks_mut::<SIMD_LANES>();
        for (bi, blk) in blocks.iter_mut().enumerate() {
            let dx0 = bi * SIMD_LANES;
            let (mut r_acc, mut g_acc, mut b_acc, mut w_acc) =
                (f32x8::ZERO, f32x8::ZERO, f32x8::ZERO, f32x8::ZERO);
            for (ky, &wy) in BINOM5.iter().enumerate() {
                let srow = &src[sy_rows[ky] * src_w..(sy_rows[ky] + 1) * src_w];
                for (kx, &wx) in BINOM5.iter().enumerate() {
                    let bw = f32x8::splat(wy * wx);
                    let off_k = isize::try_from(kx).unwrap_or(2) - 2;
                    let mut tr = [0.0_f32; SIMD_LANES];
                    let mut tg = [0.0_f32; SIMD_LANES];
                    let mut tb = [0.0_f32; SIMD_LANES];
                    let mut tw = [0.0_f32; SIMD_LANES];
                    for lane in 0..SIMD_LANES {
                        let cx = isize::try_from((dx0 + lane) * 2).unwrap_or(0);
                        let tap = srow[clamp_idx(cx + off_k, src_w)];
                        tr[lane] = tap[0];
                        tg[lane] = tap[1];
                        tb[lane] = tap[2];
                        tw[lane] = tap[3];
                    }
                    let eff_w = bw * f32x8::from(tw);
                    r_acc = f32x8::from(tr).mul_add(eff_w, r_acc);
                    g_acc = f32x8::from(tg).mul_add(eff_w, g_acc);
                    b_acc = f32x8::from(tb).mul_add(eff_w, b_acc);
                    w_acc += eff_w;
                }
            }
            let valid = w_acc.simd_gt(eps_v);
            let safe_w = valid.select(w_acc, f32x8::ONE);
            let inv_w = f32x8::ONE / safe_w;
            let w_comp = f32x8::ONE - w_acc.max(f32x8::ZERO).min(f32x8::ONE);
            let w_pull = f32x8::ONE - w_comp * w_comp;
            let ro = valid.select(r_acc * inv_w, f32x8::ZERO).to_array();
            let go = valid.select(g_acc * inv_w, f32x8::ZERO).to_array();
            let bo = valid.select(b_acc * inv_w, f32x8::ZERO).to_array();
            let wo = valid.select(w_pull, f32x8::ZERO).to_array();
            for lane in 0..SIMD_LANES {
                blk[lane] = [ro[lane], go[lane], bo[lane], wo[lane]];
            }
        }
        let tail_x0 = blocks.len() * SIMD_LANES;
        for (i, slot) in tail.iter_mut().enumerate() {
            let cx = isize::try_from((tail_x0 + i) * 2).unwrap_or(0);
            let (mut rgb, mut w_acc) = ([0.0_f32; 3], 0.0_f32);
            for (ky, &wy) in BINOM5.iter().enumerate() {
                let srow = &src[sy_rows[ky] * src_w..(sy_rows[ky] + 1) * src_w];
                for (kx, &wx) in BINOM5.iter().enumerate() {
                    let sx = clamp_idx(cx + isize::try_from(kx).unwrap_or(2) - 2, src_w);
                    let tap = srow[sx];
                    let tw = wy * wx * tap[3];
                    rgb[0] += tap[0] * tw;
                    rgb[1] += tap[1] * tw;
                    rgb[2] += tap[2] * tw;
                    w_acc += tw;
                }
            }
            if w_acc > PYR_WEIGHT_EPS {
                let w_comp = 1.0 - w_acc.clamp(0.0, 1.0);
                let w_pull = 1.0 - w_comp * w_comp;
                *slot = [rgb[0] / w_acc, rgb[1] / w_acc, rgb[2] / w_acc, w_pull];
            }
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if dst_h >= MIN_PARALLEL_ROWS {
        dst.par_chunks_exact_mut(dst_w)
            .enumerate()
            .for_each(fill_row);
        return dst;
    }
    dst.chunks_exact_mut(dst_w).enumerate().for_each(fill_row);
    dst
}

#[inline]
pub(super) fn sample_pyr_premul_bilinear(
    src: &[PyrTexel],
    (sw, sh): (usize, usize),
    (fx, fy): (f32, f32),
) -> PyrTexel {
    let cx = fx.clamp(0.0, usize_to_f32(sw - 1));
    let cy = fy.clamp(0.0, usize_to_f32(sh - 1));
    let x0 = floor_nonneg_to_usize(cx, sw);
    let y0 = floor_nonneg_to_usize(cy, sh);
    let x1 = (x0 + 1).min(sw - 1);
    let y1 = (y0 + 1).min(sh - 1);
    let (tx, ty) = (cx - usize_to_f32(x0), cy - usize_to_f32(y0));
    let premul = |p: PyrTexel| [p[0] * p[3], p[1] * p[3], p[2] * p[3], p[3]];
    let q00 = premul(src[y0 * sw + x0]);
    let q10 = premul(src[y0 * sw + x1]);
    let q01 = premul(src[y1 * sw + x0]);
    let q11 = premul(src[y1 * sw + x1]);
    std::array::from_fn(|k| {
        let top = q00[k] + (q10[k] - q00[k]) * tx;
        let bot = q01[k] + (q11[k] - q01[k]) * tx;
        top + (bot - top) * ty
    })
}

pub(super) fn assemble_up_level_simd(
    coarse: &[PyrTexel],
    (sw, sh): (usize, usize),
    fine: &[PyrTexel],
    (dw, dh): (usize, usize),
) -> Vec<PyrTexel> {
    let mut dst = vec![[0.0_f32; 4]; dw * dh];
    let eps_v = f32x8::splat(PYR_WEIGHT_EPS);
    let decay_v = f32x8::splat(PYR_COARSE_CONF_DECAY);
    let fill_row = |(y, dst_row): (usize, &mut [PyrTexel])| {
        let fy = f32::midpoint(usize_to_f32(y), 0.5) - 0.5;
        let fine_row = &fine[y * dw..(y + 1) * dw];
        let (dst_blocks, dst_tail) = dst_row.as_chunks_mut::<SIMD_LANES>();
        let (fine_blocks, fine_tail) = fine_row.as_chunks::<SIMD_LANES>();
        for (bi, (db, fb)) in dst_blocks.iter_mut().zip(fine_blocks).enumerate() {
            let x0 = bi * SIMD_LANES;
            let mut up_r = [0.0_f32; SIMD_LANES];
            let mut up_g = [0.0_f32; SIMD_LANES];
            let mut up_b = [0.0_f32; SIMD_LANES];
            let mut up_w = [0.0_f32; SIMD_LANES];
            for lane in 0..SIMD_LANES {
                let fx = f32::midpoint(usize_to_f32(x0 + lane), 0.5) - 0.5;
                let up = sample_pyr_premul_bilinear(coarse, (sw, sh), (fx, fy));
                up_r[lane] = up[0];
                up_g[lane] = up[1];
                up_b[lane] = up[2];
                up_w[lane] = up[3];
            }
            let (ur, ug, ub, uw) = (
                f32x8::from(up_r),
                f32x8::from(up_g),
                f32x8::from(up_b),
                f32x8::from(up_w),
            );
            let (fr, fg, fb_v, fw) = (
                f32x8::from(fb.map(|p| p[0])),
                f32x8::from(fb.map(|p| p[1])),
                f32x8::from(fb.map(|p| p[2])),
                f32x8::from(fb.map(|p| p[3])),
            );
            let has_up = uw.simd_gt(eps_v);
            let safe_uw = has_up.select(uw, f32x8::ONE);
            let inv_uw = f32x8::ONE / safe_uw;
            let (cur, cug, cub) = (ur * inv_uw, ug * inv_uw, ub * inv_uw);
            let w_up = uw * decay_v;

            let has_fine = fw.simd_gt(eps_v);
            let om = f32x8::ONE - fw.max(f32x8::ZERO).min(f32x8::ONE);
            let om2 = om * om;
            let om4 = om2 * om2;
            let alpha = f32x8::ONE - om4 * om4;

            let blend_r = has_fine.select((fr - cur).mul_add(alpha, cur), cur);
            let blend_g = has_fine.select((fg - cug).mul_add(alpha, cug), cug);
            let blend_b = has_fine.select((fb_v - cub).mul_add(alpha, cub), cub);
            let blend_w = has_fine.select(fw.max(w_up), w_up);

            let ro = has_up.select(blend_r, fr).to_array();
            let go = has_up.select(blend_g, fg).to_array();
            let bo = has_up.select(blend_b, fb_v).to_array();
            let wo = has_up.select(blend_w, fw).to_array();
            for lane in 0..SIMD_LANES {
                db[lane] = [ro[lane], go[lane], bo[lane], wo[lane]];
            }
        }
        let tail_x0 = dst_blocks.len() * SIMD_LANES;
        for (i, (slot, &f)) in dst_tail.iter_mut().zip(fine_tail).enumerate() {
            let fx = f32::midpoint(usize_to_f32(tail_x0 + i), 0.5) - 0.5;
            let up = sample_pyr_premul_bilinear(coarse, (sw, sh), (fx, fy));
            if up[3] <= PYR_WEIGHT_EPS {
                *slot = f;
                continue;
            }
            let c_up = [up[0] / up[3], up[1] / up[3], up[2] / up[3]];
            let w_up = up[3] * PYR_COARSE_CONF_DECAY;
            if f[3] <= PYR_WEIGHT_EPS {
                *slot = [c_up[0], c_up[1], c_up[2], w_up];
            } else {
                let om = 1.0 - f[3].clamp(0.0, 1.0);
                let om2 = om * om;
                let om4 = om2 * om2;
                let a = 1.0 - om4 * om4;
                *slot = [
                    c_up[0] + (f[0] - c_up[0]) * a,
                    c_up[1] + (f[1] - c_up[1]) * a,
                    c_up[2] + (f[2] - c_up[2]) * a,
                    f[3].max(w_up),
                ];
            }
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if dh >= MIN_PARALLEL_ROWS {
        dst.par_chunks_exact_mut(dw).enumerate().for_each(fill_row);
        return dst;
    }
    dst.chunks_exact_mut(dw).enumerate().for_each(fill_row);
    dst
}

fn eval_local_opposed(
    cfg: &HlreconPyramidConfig,
    cfa_f32: &[f32],
    (px, py): (usize, usize),
    center_ch: usize,
    gm: HlreconGainMapSource<'_>,
) -> (f32, f32, u8) {
    let radius: isize = match cfg.cfa {
        HlreconMosaicCfa::Bayer(_) => 1,
        HlreconMosaicCfa::XTrans(_) => 2,
    };
    let (mut sums, mut cnts) = ([0.0_f32; 3], [0.0_f32; 3]);
    let (cx, cy) = (
        isize::try_from(px).unwrap_or(0),
        isize::try_from(py).unwrap_or(0),
    );
    let (w, h) = (cfg.width, cfg.height);
    for dy in -radius..=radius {
        let ny = clamp_idx(cy + dy, h);
        for dx in -radius..=radius {
            if dx == 0 && dy == 0 {
                continue;
            }
            let nx = clamp_idx(cx + dx, w);
            let ch = cfg.cfa.color_idx_at(nx, ny);
            sums[ch] += cfa_f32[ny * w + nx].max(0.0);
            cnts[ch] += 1.0;
        }
    }
    let wb = cfg.wb_gains_rgb.map(|g| g.max(WB_EPS));
    let clip_frac = cfg.effective_clip_frac();
    let (mut sum_cb, mut unc_cb, mut max_o) = (0.0_f32, 0.0_f32, 0.0_f32);
    let (mut unc_n, mut clip_n, mut mask, mut unc_sum) = (0_u8, 0_u8, 0_u8, 0.0_f32);
    for ch in 0..3 {
        if ch == center_ch {
            continue;
        }
        let mean_c = (sums[ch] / cnts[ch].max(1.0)).max(0.0);
        let root = mean_c.cbrt();
        sum_cb += root;
        max_o = max_o.max(mean_c);
        let gain = gm
            .sample_channel_gain(cfg.cfa, ch, px, py, (w, h))
            .max(WB_EPS);
        if mean_c >= clip_frac * wb[ch] * gain {
            clip_n += 1;
        } else {
            unc_cb += root;
            unc_n += 1;
            mask |= 1_u8 << ch;
            unc_sum += mean_c;
        }
    }
    let half_cb = 0.5 * sum_cb;
    let base_ref = half_cb * half_cb * half_cb;
    let eff = if clip_n == 1 && unc_n > 0 {
        base_ref.max(unc_cb * unc_cb * unc_cb)
    } else if clip_n >= 2 {
        base_ref.max(max_o)
    } else {
        base_ref
    };
    (eff, unc_sum, mask)
}

pub(super) fn apply_assembled_l0_to_mosaic_simd(
    cfg: &HlreconPyramidConfig,
    cfa_in: &[f32],
    l0: &[PyrTexel],
    (l0_w, l0_h): (usize, usize),
    gm: HlreconGainMapSource<'_>,
) -> Vec<f32> {
    let inv_blk = 1.0 / usize_to_f32(cfg.cfa.block_size());
    let wb = cfg.wb_gains_rgb.map(|g| g.max(WB_EPS));
    let clip_frac = cfg.effective_clip_frac();
    let (onset_frac, span_frac) = cfg.hlrecon.smooth_onset_and_span();
    let min_gain = gm.min_gain_floor().max(WB_EPS);
    let min_onset = onset_frac * clip_frac * wb[0].min(wb[1]).min(wb[2]) * min_gain;
    let min_onset_v = f32x8::splat(min_onset);
    let (w, h) = (cfg.width, cfg.height);
    let mut out = cfa_in.to_vec();

    let eval_site = |px: usize, py: usize, by: f32, val: f32| -> f32 {
        let ch = cfg.cfa.color_idx_at(px, py);
        let gain = gm.sample_site_gain(cfg.cfa, px, py, (w, h)).max(WB_EPS);
        let tau = clip_frac * wb[ch] * gain;
        let onset = onset_frac * tau;
        if val < onset {
            return val;
        }
        let bx = (usize_to_f32(px) + 0.5) * inv_blk - 0.5;
        let premul = sample_pyr_premul_bilinear(l0, (l0_w, l0_h), (bx, by));
        let (opp_ref, unclip_sum, unclip_mask) = eval_local_opposed(cfg, cfa_in, (px, py), ch, gm);
        let mut recon = opp_ref;
        if premul[3] > PYR_WEIGHT_EPS {
            let c_pyr = [
                premul[0] / premul[3],
                premul[1] / premul[3],
                premul[2] / premul[3],
            ];
            let pyr_alpha = smooth01(premul[3] / PYR_APPLY_CONF_FULL);
            if unclip_mask != 0 && unclip_sum > MIN_LOCAL_SUM {
                let s_pyr: f32 = (0..3)
                    .filter(|&k| (unclip_mask & (1_u8 << k)) != 0)
                    .map(|k| c_pyr[k])
                    .sum();
                if s_pyr > MIN_LOCAL_SUM {
                    let ratio = (c_pyr[ch] / s_pyr).clamp(MIN_CHROMA_RATIO, MAX_CHROMA_RATIO);
                    let guided = (unclip_sum * ratio).min(MAX_RECON_MULT * tau.max(unclip_sum));
                    recon = opp_ref + (guided - opp_ref) * pyr_alpha;
                }
            } else {
                let peak_local = val.max(opp_ref);
                let max_pyr = c_pyr[0].max(c_pyr[1]).max(c_pyr[2]).max(PYR_WEIGHT_EPS);
                let rel_tint = (c_pyr[ch] / max_pyr).clamp(0.5, 1.0);
                recon =
                    peak_local * (1.0 + (rel_tint - 1.0) * (PYR_FULL_CLIP_CHROMA_KEEP * pyr_alpha));
            }
        }
        let target = val.max(recon);
        let blend_t = ((val - onset) / (span_frac * tau).max(PYR_WEIGHT_EPS)).clamp(0.0, 1.0);
        val + (target - val) * blend_t
    };

    let run_row = |(py, row): (usize, &mut [f32])| {
        let by = (usize_to_f32(py) + 0.5) * inv_blk - 0.5;
        let (blocks, tail) = row.as_chunks_mut::<SIMD_LANES>();
        for (bi, blk) in blocks.iter_mut().enumerate() {
            if f32x8::from(*blk).simd_ge(min_onset_v).any() {
                let x0 = bi * SIMD_LANES;
                for (lane, dst) in blk.iter_mut().enumerate() {
                    if *dst >= min_onset {
                        *dst = eval_site(x0 + lane, py, by, *dst);
                    }
                }
            }
        }
        let rx0 = blocks.len() * SIMD_LANES;
        for (i, dst) in tail.iter_mut().enumerate() {
            if *dst >= min_onset {
                *dst = eval_site(rx0 + i, py, by, *dst);
            }
        }
    };

    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if h >= MIN_PARALLEL_ROWS {
        out.par_chunks_exact_mut(w).enumerate().for_each(run_row);
        return out;
    }
    out.chunks_exact_mut(w).enumerate().for_each(run_row);
    out
}
