//! Parallel `wide::f32x8` SIMD + `rayon` CPU reference for the linear pre-tonemap 7-octave
//! (`L0..=L6`) Burt-Adelson `B3`-spline `OpticalMistProfile` pyramid (`SUB_MODE_OPTICAL_MIST` in
//! `src/shaders/multiscale_pyramid.tmpl.wgsl`).

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use wide::f32x8;

use super::{
    MultiscalePyramidConfig, MultiscalePyramidDomain,
    cpu::{SIMD_LANES, decode_px, encode_px},
    filters::{convolve_b3_same_3ch, reduce_octave_b3},
};
use crate::{
    color_science::{OpticalMistParams, project_mist_for_burt_adelson_pyramid},
    constants::{
        PYRAMID_6_OCTAVES, PYRAMID_FAST_OCTAVES, PYRAMID_MAX_OCTAVES,
        PYRAMID_MIN_DIM_FOR_5_OCTAVES, PYRAMID_STANDARD_OCTAVES, RGB_CHANNELS,
    },
};

#[cfg(not(target_arch = "wasm32"))]
const MIN_PARALLEL_PIXELS: usize = 1024;
const TENT_W: [f32; 3] = [0.25, 0.50, 0.25];
const MIN_DIM_FOR_MIST_6_OCTAVES: u32 = 32;
const MIN_DIM_FOR_MIST_7_OCTAVES: u32 = 64;

/// Resolves the active dyadic octave count (`3..=7`) for the linear pre-tonemap optical mist RGB
/// pyramid from tile/frame dimensions `(width, height)`, unlocking all `7` octaves (`L0..=L6`,
/// `σ_6 ≈ 73.9 px`) on any frame with `min(width, height) >= 64`.
#[inline]
#[must_use]
pub const fn mist_octave_count_for_dims(width: u32, height: u32) -> usize {
    let min_dim = if width < height { width } else { height };
    if min_dim >= MIN_DIM_FOR_MIST_7_OCTAVES {
        PYRAMID_MAX_OCTAVES
    } else if min_dim >= MIN_DIM_FOR_MIST_6_OCTAVES {
        PYRAMID_6_OCTAVES
    } else if min_dim >= PYRAMID_MIN_DIM_FOR_5_OCTAVES {
        PYRAMID_STANDARD_OCTAVES
    } else {
        PYRAMID_FAST_OCTAVES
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

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "bounded pyramid coordinates (< 65536) fit losslessly in f32 and isize"
)]
fn upsample_mist_rgb_bilinear(
    coarse: &[[f32; RGB_CHANNELS]],
    (cw, ch): (usize, usize),
    (dw, dh): (usize, usize),
    seed: [f32; RGB_CHANNELS],
) -> Vec<[f32; RGB_CHANNELS]> {
    const CELL_CENTER_SHIFT: f32 = 0.25;
    let mut up = vec![[0.0_f32; RGB_CHANNELS]; dw * dh];
    let eval_up_row = |(y, dst_row): (usize, &mut [[f32; RGB_CHANNELS]])| {
        let fy = (y as f32) * 0.5 - CELL_CENTER_SHIFT;
        let by = fy.floor();
        let iy = by as isize;
        let ty = fy - by;
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let fx = (x as f32) * 0.5 - CELL_CENTER_SHIFT;
            let bx = fx.floor();
            let ix = bx as isize;
            let tx = fx - bx;
            let c00 = coarse[clamp_idx(ix, iy, cw, ch)];
            let c10 = coarse[clamp_idx(ix + 1, iy, cw, ch)];
            let c01 = coarse[clamp_idx(ix, iy + 1, cw, ch)];
            let c11 = coarse[clamp_idx(ix + 1, iy + 1, cw, ch)];
            *slot = std::array::from_fn(|c| {
                let top = c00[c] + (c10[c] - c00[c]) * tx;
                let bot = c01[c] + (c11[c] - c01[c]) * tx;
                (top + (bot - top) * ty) * seed[c]
            });
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if dw.saturating_mul(dh) >= MIN_PARALLEL_PIXELS {
        up.par_chunks_exact_mut(dw)
            .enumerate()
            .for_each(eval_up_row);
        return up;
    }
    up.chunks_exact_mut(dw).enumerate().for_each(eval_up_row);
    up
}

fn expand_and_accumulate_mist_rgb_level(
    coarse: &[[f32; RGB_CHANNELS]],
    coarse_dims: (usize, usize),
    cur_level: &[[f32; RGB_CHANNELS]],
    (dw, dh): (usize, usize),
    cur_w: [f32; RGB_CHANNELS],
    top_seed_w: Option<[f32; RGB_CHANNELS]>,
) -> Vec<[f32; RGB_CHANNELS]> {
    let up = upsample_mist_rgb_bilinear(
        coarse,
        coarse_dims,
        (dw, dh),
        top_seed_w.unwrap_or([1.0, 1.0, 1.0]),
    );
    let mut out = vec![[0.0_f32; RGB_CHANNELS]; dw * dh];
    let cw_v = cur_w.map(f32x8::splat);
    let eval_tent_row = |(y, dst_row): (usize, &mut [[f32; RGB_CHANNELS]])| {
        let cur_row = &cur_level[y * dw..(y + 1) * dw];
        let top_row = clamp_idx(0, y.cast_signed() - 1, 1, dh);
        let bot_row = clamp_idx(0, y.cast_signed() + 1, 1, dh);
        let rows = [
            &up[top_row * dw..(top_row + 1) * dw],
            &up[y * dw..(y + 1) * dw],
            &up[bot_row * dw..(bot_row + 1) * dw],
        ];
        let mut x = 0_usize;
        while x + SIMD_LANES <= dw {
            let mut sm = [f32x8::ZERO; RGB_CHANNELS];
            for (ry, &wy) in rows.iter().zip(TENT_W.iter()) {
                for (kx_i, &wx) in TENT_W.iter().enumerate() {
                    let w_v = f32x8::splat(wy * wx);
                    let kx = kx_i.cast_signed() - 1;
                    for (c, sm_c) in sm.iter_mut().enumerate() {
                        let lane = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| {
                            let sx = ((x + i).cast_signed() + kx)
                                .clamp(0, dw.saturating_sub(1).cast_signed())
                                .cast_unsigned();
                            ry[sx][c]
                        }));
                        *sm_c += lane * w_v;
                    }
                }
            }
            for (c, (sm_c, &w_c)) in sm.iter_mut().zip(cw_v.iter()).enumerate() {
                let cur_v = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| {
                    cur_row[x + i][c]
                }));
                *sm_c += cur_v * w_c;
            }
            let (r, g, b) = (sm[0].to_array(), sm[1].to_array(), sm[2].to_array());
            for i in 0..SIMD_LANES {
                dst_row[x + i] = [r[i], g[i], b[i]];
            }
            x += SIMD_LANES;
        }
        for px in x..dw {
            let mut sm = [0.0_f32; RGB_CHANNELS];
            for (ry, &wy) in rows.iter().zip(TENT_W.iter()) {
                for (kx_i, &wx) in TENT_W.iter().enumerate() {
                    let w = wy * wx;
                    let sx = (px.cast_signed() + kx_i.cast_signed() - 1)
                        .clamp(0, dw.saturating_sub(1).cast_signed())
                        .cast_unsigned();
                    let nb = ry[sx];
                    sm[0] += nb[0] * w;
                    sm[1] += nb[1] * w;
                    sm[2] += nb[2] * w;
                }
            }
            let cur = cur_row[px];
            dst_row[px] = [
                sm[0] + cur[0] * cur_w[0],
                sm[1] + cur[1] * cur_w[1],
                sm[2] + cur[2] * cur_w[2],
            ];
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if dw.saturating_mul(dh) >= MIN_PARALLEL_PIXELS {
        out.par_chunks_exact_mut(dw)
            .enumerate()
            .for_each(eval_tent_row);
        return out;
    }
    out.chunks_exact_mut(dw).enumerate().for_each(eval_tent_row);
    out
}

fn apply_mist_blend_row_simd(
    dst_row: &mut [[f32; RGB_CHANNELS]],
    scat_row: &[[f32; RGB_CHANNELS]],
    scatter_fraction: f32,
    domain: MultiscalePyramidDomain,
) {
    let p_v = f32x8::splat(scatter_fraction);
    let keep_v = f32x8::splat(1.0 - scatter_fraction);
    let (dst_blks, dst_rem) = dst_row.as_chunks_mut::<SIMD_LANES>();
    let (sc_blks, sc_rem) = scat_row.as_chunks::<SIMD_LANES>();
    for (d_blk, s_blk) in dst_blks.iter_mut().zip(sc_blks.iter()) {
        let lin: [[f32; RGB_CHANNELS]; SIMD_LANES] =
            std::array::from_fn(|i| decode_px(d_blk[i], domain));
        let out_ch: [[f32; SIMD_LANES]; RGB_CHANNELS] = std::array::from_fn(|c| {
            let lv = f32x8::from(lin.map(|p| p[c])).max(f32x8::ZERO);
            let sv = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| s_blk[i][c]))
                .max(f32x8::ZERO);
            (keep_v * lv + p_v * sv).max(f32x8::ZERO).to_array()
        });
        for i in 0..SIMD_LANES {
            d_blk[i] = encode_px([out_ch[0][i], out_ch[1][i], out_ch[2][i]], domain);
        }
    }
    let keep = 1.0 - scatter_fraction;
    for (dst, &sc) in dst_rem.iter_mut().zip(sc_rem.iter()) {
        let lin = decode_px(*dst, domain);
        let blended = [
            (keep * lin[0].max(0.0) + scatter_fraction * sc[0].max(0.0)).max(0.0),
            (keep * lin[1].max(0.0) + scatter_fraction * sc[1].max(0.0)).max(0.0),
            (keep * lin[2].max(0.0) + scatter_fraction * sc[2].max(0.0)).max(0.0),
        ];
        *dst = encode_px(blended, domain);
    }
}

/// Applies the 9-exponential [`OpticalMistParams`] PSF across a 7-octave (`L0..=L6`) downsampled
/// Burt-Adelson `B3`-spline RGB pyramid in place using `wide::f32x8` SIMD + `rayon`, matching
/// `multiscale_pyramid.tmpl.wgsl` (`SUB_MODE_OPTICAL_MIST`) 1:1 (`0-ULP` no-op when inactive).
pub(super) fn apply_optical_mist_pyramid_with_boost_in_place_cpu(
    plane: &mut [[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    domain: MultiscalePyramidDomain,
    params: OpticalMistParams,
    full_long_edge_override: Option<u32>,
    highlight_boost: f32,
) {
    let (w0, h0) = (width as usize, height as usize);
    let n = w0.saturating_mul(h0);
    if !params.is_active() || n == 0 || plane.len() < n {
        return;
    }
    let num_octaves = mist_octave_count_for_dims(width, height);
    let long_edge = full_long_edge_override
        .unwrap_or_else(|| width.max(height))
        .max(1);
    let proj = project_mist_for_burt_adelson_pyramid(params, long_edge, num_octaves);
    if proj.scatter_fraction <= 0.0 {
        return;
    }
    let slice = &mut plane[..n];
    let oct_dims = MultiscalePyramidConfig::compute_octave_dims(width, height, num_octaves);

    let l0_linear: Vec<[f32; RGB_CHANNELS]> = slice
        .iter()
        .map(|&px| {
            let pos = decode_px(px, domain).map(|v| v.max(0.0));
            crate::color_science::apply_pre_halation_highlight_boost_rgb(pos, highlight_boost)
        })
        .collect();
    let mut levels: Vec<Vec<[f32; RGB_CHANNELS]>> = Vec::with_capacity(num_octaves);
    levels.push(convolve_b3_same_3ch(&l0_linear, w0, h0));
    for lvl in 1..num_octaves {
        let (sw, sh) = (oct_dims[lvl - 1].0 as usize, oct_dims[lvl - 1].1 as usize);
        let (dw, dh) = (oct_dims[lvl].0 as usize, oct_dims[lvl].1 as usize);
        levels.push(reduce_octave_b3(&levels[lvl - 1], (sw, sh), (dw, dh)));
    }

    let top = num_octaves - 1;
    let mut acc: Option<Vec<[f32; RGB_CHANNELS]>> = None;
    for dst_lvl in (0..top).rev() {
        let is_top = dst_lvl == top - 1;
        let coarse_ref = match acc.as_deref() {
            Some(prev) => prev,
            None => levels[top].as_slice(),
        };
        let (cw, ch) = (
            oct_dims[dst_lvl + 1].0 as usize,
            oct_dims[dst_lvl + 1].1 as usize,
        );
        let (dw, dh) = (oct_dims[dst_lvl].0 as usize, oct_dims[dst_lvl].1 as usize);
        acc = Some(expand_and_accumulate_mist_rgb_level(
            coarse_ref,
            (cw, ch),
            &levels[dst_lvl],
            (dw, dh),
            proj.octave_weights_rgb[dst_lvl],
            is_top.then_some(proj.octave_weights_rgb[top]),
        ));
    }
    let Some(scattered) = acc else {
        return;
    };

    #[cfg(not(target_arch = "wasm32"))]
    if n >= MIN_PARALLEL_PIXELS {
        slice
            .par_chunks_exact_mut(w0)
            .zip(scattered.par_chunks_exact(w0))
            .for_each(|(d_row, s_row)| {
                apply_mist_blend_row_simd(d_row, s_row, proj.scatter_fraction, domain);
            });
        return;
    }
    for (d_row, s_row) in slice.chunks_exact_mut(w0).zip(scattered.chunks_exact(w0)) {
        apply_mist_blend_row_simd(d_row, s_row, proj.scatter_fraction, domain);
    }
}

/// Applies the 9-exponential [`OpticalMistParams`] PSF across a 7-octave (`L0..=L6`) downsampled
/// Burt-Adelson `B3`-spline RGB pyramid in place using `wide::f32x8` SIMD + `rayon` (`0-ULP` no-op
/// when inactive).
pub fn apply_optical_mist_pyramid_in_place_cpu(
    plane: &mut [[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    domain: MultiscalePyramidDomain,
    params: OpticalMistParams,
    full_long_edge_override: Option<u32>,
) {
    apply_optical_mist_pyramid_with_boost_in_place_cpu(
        plane,
        width,
        height,
        domain,
        params,
        full_long_edge_override,
        0.0,
    );
}
