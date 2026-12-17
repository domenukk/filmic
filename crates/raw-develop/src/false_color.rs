//! Post-demosaic edge-aware `3×3` chroma-difference (`R-G`, `B-G`) rank-order false-color
//! suppression and pinpoint clipped-specular achromatic impulse repair (`wide::f32x8` SIMD +
//! Rayon), matching `demosaic_rcd.tmpl.wgsl` 1:1.

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use crate::constants::{
    LUMA_B, LUMA_G, LUMA_R, RCD_CLIPPED_SPECULAR_MIN_HI, RCD_CLIPPED_SPECULAR_MIN_LO,
    RCD_CLIPPED_SPECULAR_PEAK_HI, RCD_CLIPPED_SPECULAR_PEAK_LO, RCD_EPSILON,
    RCD_FALSE_COLOR_DEADBAND_HI, RCD_FALSE_COLOR_DEADBAND_LO, RCD_FALSE_COLOR_MID_CH_HI,
    RCD_FALSE_COLOR_MID_CH_LO, RCD_FALSE_COLOR_NOISE_HI_MULT, RCD_FALSE_COLOR_NOISE_LO_MULT,
    RCD_SPECULAR_ACHROMATIC_HI, RCD_SPECULAR_ACHROMATIC_LO, RCD_SPECULAR_LUMA_FLOOR_HI,
    RCD_SPECULAR_LUMA_FLOOR_LO, RCD_SPECULAR_LUMA_SPIKE_HI, RCD_SPECULAR_LUMA_SPIKE_LO,
    RCD_SPECULAR_PEAK_HI, RCD_SPECULAR_PEAK_LO, RCD_SPECULAR_REL_CHROMA_HI,
    RCD_SPECULAR_REL_CHROMA_LO,
};

const SIMD_LANES: usize = 8;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PARALLEL_PIXELS: usize = 4_096;

/// `3×3` neighborhood planes (8 horizontal pixels per SIMD vector) fed into edge-aware
/// false-color suppression and pinpoint clipped-specular repair.
pub(crate) struct RcdWindow3x3<'a> {
    pub(crate) r: &'a [f32x8; 9],
    pub(crate) g: &'a [f32x8; 9],
    pub(crate) b: &'a [f32x8; 9],
    pub(crate) y: &'a [f32x8; 9],
    pub(crate) dr: &'a [f32x8; 9],
    pub(crate) db: &'a [f32x8; 9],
}

#[inline]
fn load8(s: &[f32], off: usize) -> f32x8 {
    let mut tmp = [0.0_f32; SIMD_LANES];
    tmp.copy_from_slice(&s[off..off + SIMD_LANES]);
    f32x8::from(tmp)
}

#[inline]
fn cmp_swap(v: &mut [f32x8; 9], i: usize, j: usize) {
    let lo = v[i].min(v[j]);
    let hi = v[i].max(v[j]);
    v[i] = lo;
    v[j] = hi;
}

/// Branchless 25-comparator Bose-Nelson / Batcher sorting network sorting all 9 elements in
/// non-decreasing order (`v[0] <= ... <= v[8]`), yielding rank-`[2, 6]` trimmed bounds and exact
/// median `v[4]` simultaneously across 8 SIMD lanes.
#[inline]
#[must_use]
pub(crate) fn sort9_f32x8(mut v: [f32x8; 9]) -> [f32x8; 9] {
    const NETWORK: [(usize, usize); 25] = [
        (0, 1),
        (3, 4),
        (6, 7),
        (1, 2),
        (4, 5),
        (7, 8),
        (0, 1),
        (3, 4),
        (6, 7),
        (0, 3),
        (3, 6),
        (0, 3),
        (1, 4),
        (4, 7),
        (1, 4),
        (2, 5),
        (5, 8),
        (2, 5),
        (1, 3),
        (5, 7),
        (2, 6),
        (4, 6),
        (2, 4),
        (2, 3),
        (5, 6),
    ];
    for (i, j) in NETWORK {
        cmp_swap(&mut v, i, j);
    }
    v
}

#[inline]
fn smoothstep_f32x8(edge0: f32x8, edge1: f32x8, x: f32x8) -> f32x8 {
    let span = (edge1 - edge0).max(f32x8::splat(RCD_EPSILON));
    let t = ((x - edge0) / span).max(f32x8::ZERO).min(f32x8::ONE);
    t * t * (f32x8::splat(3.0) - f32x8::splat(2.0) * t)
}

/// Applies edge-aware rank-`[2, 6]` chroma-difference (`R-G`, `B-G`) false-color suppression and
/// pinpoint clipped-specular achromatic impulse repair to 8 pixels in parallel while preserving
/// exact luminance `Y` and leaving straight edges, `90°` corners, and smooth color patches
/// bit-exact (`delta == 0.0`).
#[inline]
#[must_use]
pub(crate) fn suppress_false_color_and_specular_3x3_simd(
    win: &RcdWindow3x3<'_>,
    (noise_a, noise_b): (f32, f32),
) -> (f32x8, f32x8, f32x8) {
    let sr = sort9_f32x8(*win.dr);
    let sb = sort9_f32x8(*win.db);
    let sy = sort9_f32x8(*win.y);
    let (red_med, blue_med, luma_med) = (sr[4], sb[4], sy[4]);
    let (r0, g0, b0, y0) = (win.r[4], win.g[4], win.b[4], win.y[4]);
    let (red_diff0, blue_diff0) = (win.dr[4], win.db[4]);

    let peak = r0.max(g0).max(b0);
    let low_ch = r0.min(g0).min(b0);
    let middle_ch = (r0 + g0 + b0) - peak - low_ch;

    let clamped_red = red_diff0.max(sr[2]).min(sr[6]);
    let clamped_blue = blue_diff0.max(sb[2]).min(sb[6]);
    let excess = (red_diff0 - clamped_red)
        .abs()
        .max((blue_diff0 - clamped_blue).abs());
    let sigma_c = (f32x8::splat(noise_a) * y0.max(f32x8::ZERO) + f32x8::splat(noise_b))
        .max(f32x8::ZERO)
        .sqrt();
    let dead_lo = f32x8::splat(RCD_FALSE_COLOR_DEADBAND_LO)
        .max(f32x8::splat(RCD_FALSE_COLOR_NOISE_LO_MULT) * sigma_c);
    let dead_hi = f32x8::splat(RCD_FALSE_COLOR_DEADBAND_HI)
        .max(f32x8::splat(RCD_FALSE_COLOR_NOISE_HI_MULT) * sigma_c);
    let g_mid = smoothstep_f32x8(
        f32x8::splat(RCD_FALSE_COLOR_MID_CH_LO),
        f32x8::splat(RCD_FALSE_COLOR_MID_CH_HI),
        middle_ch,
    );
    let w_fc = smoothstep_f32x8(dead_lo, dead_hi, excess) * g_mid;
    let fc_red = red_diff0 + (clamped_red - red_diff0) * w_fc;
    let fc_blue = blue_diff0 + (clamped_blue - blue_diff0) * w_fc;

    let luma_spike = y0 - luma_med;
    let chroma_from_med = (fc_red - red_med).abs().max((fc_blue - blue_med).abs());
    let rel_chroma = chroma_from_med / peak.max(f32x8::splat(RCD_EPSILON));
    let g_peak = smoothstep_f32x8(
        f32x8::splat(RCD_SPECULAR_PEAK_LO),
        f32x8::splat(RCD_SPECULAR_PEAK_HI),
        peak,
    );
    let g_luma = smoothstep_f32x8(
        f32x8::splat(RCD_SPECULAR_LUMA_FLOOR_LO),
        f32x8::splat(RCD_SPECULAR_LUMA_FLOOR_HI),
        y0,
    ) * smoothstep_f32x8(
        f32x8::splat(RCD_SPECULAR_LUMA_SPIKE_LO),
        f32x8::splat(RCD_SPECULAR_LUMA_SPIKE_HI),
        luma_spike,
    );
    let g_chroma = smoothstep_f32x8(
        f32x8::splat(RCD_SPECULAR_REL_CHROMA_LO),
        f32x8::splat(RCD_SPECULAR_REL_CHROMA_HI),
        rel_chroma,
    );
    let w_spec = g_peak * g_luma * g_chroma;
    let achromatic_mix = smoothstep_f32x8(
        f32x8::splat(RCD_SPECULAR_ACHROMATIC_LO),
        f32x8::splat(RCD_SPECULAR_ACHROMATIC_HI),
        peak,
    );
    let keep_med = f32x8::ONE - achromatic_mix;
    let target_red = red_med * keep_med;
    let target_blue = blue_med * keep_med;
    let spec_red = fc_red + (target_red - fc_red) * w_spec;
    let spec_blue = fc_blue + (target_blue - fc_blue) * w_spec;

    // 3. All-channel sensor-clipped specular core neutralization (asymmetric WB magenta/cyan cast).
    let w_clip = smoothstep_f32x8(
        f32x8::splat(RCD_CLIPPED_SPECULAR_MIN_LO),
        f32x8::splat(RCD_CLIPPED_SPECULAR_MIN_HI),
        low_ch,
    ) * smoothstep_f32x8(
        f32x8::splat(RCD_CLIPPED_SPECULAR_PEAK_LO),
        f32x8::splat(RCD_CLIPPED_SPECULAR_PEAK_HI),
        peak,
    );
    let keep_clip = f32x8::ONE - w_clip;
    let out_red = spec_red * keep_clip;
    let out_blue = spec_blue * keep_clip;

    let delta_red = out_red - red_diff0;
    let delta_blue = out_blue - blue_diff0;
    let dg = -(f32x8::splat(LUMA_R) * delta_red + f32x8::splat(LUMA_B) * delta_blue);
    (r0 + dg + delta_red, g0 + dg, b0 + dg + delta_blue)
}

/// Applies post-demosaic edge-aware false-color suppression and pinpoint clipped-specular repair
/// across one padded RCD RGB band row (`qy` in `1..pq_h - 1`, stride `ps`).
pub(crate) fn suppress_false_color_row(
    (rr, rg, rb): (&[f32], &[f32], &[f32]),
    ps: usize,
    qy: usize,
    img_w: usize,
    noise_ab: (f32, f32),
    dst: &mut [[f32; 3]],
) {
    let (lr, lg, lb) = (
        f32x8::splat(LUMA_R),
        f32x8::splat(LUMA_G),
        f32x8::splat(LUMA_B),
    );
    for col in (0..img_w).step_by(SIMD_LANES) {
        let qx = col + 1;
        let mut rt = [f32x8::ZERO; 9];
        let mut gt = [f32x8::ZERO; 9];
        let mut bt = [f32x8::ZERO; 9];
        let mut yt = [f32x8::ZERO; 9];
        let mut drt = [f32x8::ZERO; 9];
        let mut dbt = [f32x8::ZERO; 9];
        for k in 0..9 {
            let off = (qy + k / 3 - 1) * ps + qx + (k % 3) - 1;
            let (rv, gv, bv) = (load8(rr, off), load8(rg, off), load8(rb, off));
            rt[k] = rv;
            gt[k] = gv;
            bt[k] = bv;
            yt[k] = lr * rv + lg * gv + lb * bv;
            drt[k] = rv - gv;
            dbt[k] = bv - gv;
        }
        let win = RcdWindow3x3 {
            r: &rt,
            g: &gt,
            b: &bt,
            y: &yt,
            dr: &drt,
            db: &dbt,
        };
        let (ro, go, bo) = suppress_false_color_and_specular_3x3_simd(&win, noise_ab);
        let (ra, ga, ba) = (ro.to_array(), go.to_array(), bo.to_array());
        for l in 0..(img_w - col).min(SIMD_LANES) {
            dst[col + l] = [ra[l], ga[l], ba[l]];
        }
    }
}

fn fill_padded_row_triplet(
    rgb: &[[f32; 3]],
    (w, h): (usize, usize),
    y: usize,
    ps: usize,
    (rr, rg, rb): (&mut [f32], &mut [f32], &mut [f32]),
) {
    let row_y = y.min(h - 1);
    let src = &rgb[row_y * w..(row_y + 1) * w];
    let first = src[0];
    let last = src[w - 1];
    rr[0] = first[0];
    rg[0] = first[1];
    rb[0] = first[2];
    for (x, &[r, g, b]) in src.iter().enumerate() {
        rr[x + 1] = r;
        rg[x + 1] = g;
        rb[x + 1] = b;
    }
    for x in (w + 1)..ps {
        rr[x] = last[0];
        rg[x] = last[1];
        rb[x] = last[2];
    }
}

/// Standalone `wide::f32x8` SIMD + Rayon post-demosaic edge-aware `3×3` chroma-difference median
/// false-color suppression and pinpoint clipped-specular achromatic impulse repair on an unbounded
/// scene-linear `[f32; 3]` RGB plane.
///
/// Mirrors the Stage 5 pass fused inside `demosaic_rcd.tmpl.wgsl` and
/// [`crate::cpu_rcd_demosaic_bayer_f32`], leaving flat regions, smooth gradients, straight step
/// edges, and `90°` corners bit-exact (`delta == 0.0`).
#[must_use]
pub fn suppress_false_color_and_specular_cpu(
    rgb: &[[f32; 3]],
    width: u32,
    height: u32,
    noise_a: f32,
    noise_b: f32,
) -> Vec<[f32; 3]> {
    let (w, h) = (width as usize, height as usize);
    let Some(count) = w.checked_mul(h) else {
        return Vec::new();
    };
    if w == 0 || h == 0 || rgb.len() < count {
        return Vec::new();
    }
    let src = &rgb[..count];
    let ps = (w + 2).next_multiple_of(SIMD_LANES) + SIMD_LANES;
    let mut out = vec![[0.0_f32; 3]; count];
    let run_row = |(rr, rg, rb): &mut (Vec<f32>, Vec<f32>, Vec<f32>),
                   (y, dst_row): (usize, &mut [[f32; 3]])| {
        for (ry, src_y) in [y.saturating_sub(1), y, (y + 1).min(h - 1)]
            .into_iter()
            .enumerate()
        {
            let off = ry * ps;
            fill_padded_row_triplet(
                src,
                (w, h),
                src_y,
                ps,
                (
                    &mut rr[off..off + ps],
                    &mut rg[off..off + ps],
                    &mut rb[off..off + ps],
                ),
            );
        }
        suppress_false_color_row((rr, rg, rb), ps, 1, w, (noise_a, noise_b), dst_row);
    };
    let init_scratch = || {
        (
            vec![0.0_f32; 3 * ps],
            vec![0.0_f32; 3 * ps],
            vec![0.0_f32; 3 * ps],
        )
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if count >= MIN_PARALLEL_PIXELS {
        out.par_chunks_exact_mut(w)
            .enumerate()
            .for_each_init(init_scratch, run_row);
        return out;
    }
    let mut scratch = init_scratch();
    for item in out.chunks_exact_mut(w).enumerate() {
        run_row(&mut scratch, item);
    }
    out
}
