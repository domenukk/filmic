//! Hardware-agnostic `4×4` Quad-Bayer (Tetrapixel / 4-cell) detection and `wide::f32x8` + Rayon
//! linear-domain remosaicing with per-phase `[f32; 4]` black/white calibration and `OpcodeList2`
//! `GainMap` lens-shading support.

use dng_io::{BayerCfa, CfaColor, DngGainMapOpcode};
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use crate::constants::{CFA_U16_MAX_F32, QUAD_BAYER_LINEAR_DETAIL_PEDESTAL, f32_round_u16};

const SIMD_LANES: usize = 8;
const QUAD_BLOCK_DIM: usize = 4;
const QUAD_CLUSTER_DIM: usize = 2;
const MIN_QUAD_DIM: usize = 16;
const MAX_SAMPLE_GRID: usize = 64;
const MIN_CLUSTER_CHROMA_NORM: f64 = 1.0 / 65_535.0;
const CLUSTER_TO_SITE_CHROMA_RATIO: f64 = 4.0;
const CLUSTER_TO_SITE_ENERGY_RATIO: f64 = 1.5;
const INTER_TO_INTRA_DIFF_RATIO: f64 = 1.2;
const GREEN_NEAR_WEIGHT: f32 = 0.375;
const GREEN_FAR_WEIGHT: f32 = 0.125;
const DETAIL_RATIO_MIN: f32 = 0.25;
const DETAIL_RATIO_MAX: f32 = 4.0;

fn split_quad_rgb(sums: [f64; 4], cell: [CfaColor; 4]) -> (f64, f64, f64) {
    let (mut red, mut green, mut blue) = (0.0_f64, 0.0_f64, 0.0_f64);
    for (color, val) in cell.into_iter().zip(sums) {
        match color {
            CfaColor::Red => red += val,
            CfaColor::Green => green += val,
            CfaColor::Blue => blue += val,
        }
    }
    (red * 0.25, green * 0.125, blue * 0.25)
}

#[derive(Default, Clone, Copy)]
struct ChromaStats {
    rmg: f64,
    bmg: f64,
    energy: f64,
}

impl ChromaStats {
    fn add(&mut self, (red, green, blue): (f64, f64, f64)) {
        self.rmg += red - green;
        self.bmg += blue - green;
        self.energy += (red - green).abs() + (blue - green).abs();
    }
    fn global_chroma(&self, inv_n: f64) -> f64 {
        (self.rmg * inv_n).abs() + (self.bmg * inv_n).abs()
    }
}

#[derive(Default, Clone, Copy)]
struct QuadEvidence {
    site: ChromaStats,
    cluster: ChromaStats,
    intra: f64,
    inter: f64,
    blocks: u32,
}

impl QuadEvidence {
    fn add_block<F: Fn(usize, usize) -> f64>(
        &mut self,
        r0: usize,
        c0: usize,
        cell: [CfaColor; 4],
        sample: &F,
    ) {
        let mut site_s = [0.0_f64; 4];
        let mut clus_s = [0.0_f64; 4];
        for cy in 0..QUAD_CLUSTER_DIM {
            for cx in 0..QUAD_CLUSTER_DIM {
                let (br, bc) = (r0 + cy * 2, c0 + cx * 2);
                let [p00, p01, p10, p11] = [
                    sample(br, bc),
                    sample(br, bc + 1),
                    sample(br + 1, bc),
                    sample(br + 1, bc + 1),
                ];
                site_s[0] += p00;
                site_s[1] += p01;
                site_s[2] += p10;
                site_s[3] += p11;
                clus_s[cy * 2 + cx] = p00 + p01 + p10 + p11;
                self.intra += (p00 - p01).abs() + (p10 - p11).abs();
            }
        }
        for dr in 0..QUAD_BLOCK_DIM {
            let row = r0 + dr;
            self.inter += (sample(row, c0) - sample(row, c0 + 2)).abs()
                + (sample(row, c0 + 1) - sample(row, c0 + 3)).abs();
        }
        self.site.add(split_quad_rgb(site_s, cell));
        self.cluster.add(split_quad_rgb(clus_s, cell));
        self.blocks = self.blocks.saturating_add(1);
    }

    fn is_quad(&self) -> bool {
        if self.blocks == 0 {
            return false;
        }
        let inv_n = 1.0 / f64::from(self.blocks);
        let sc = self.site.global_chroma(inv_n);
        let cc = self.cluster.global_chroma(inv_n);
        cc > MIN_CLUSTER_CHROMA_NORM
            && cc > sc * CLUSTER_TO_SITE_CHROMA_RATIO
            && self.cluster.energy > self.site.energy * CLUSTER_TO_SITE_ENERGY_RATIO
            && self.inter > self.intra * INTER_TO_INTRA_DIFF_RATIO
    }
}

#[inline]
pub(crate) fn sample_opcode2_gain(
    opcodes: &[DngGainMapOpcode],
    row: usize,
    col: usize,
    height: usize,
    width: usize,
) -> f32 {
    let mut gain = 1.0_f32;
    for gm in opcodes {
        if gm.plane == 0
            && gm.planes > 0
            && row >= gm.top
            && row < gm.bottom.min(height)
            && col >= gm.left
            && col < gm.right.min(width)
            && (row - gm.top).is_multiple_of(gm.row_pitch)
            && (col - gm.left).is_multiple_of(gm.col_pitch)
        {
            gain *= gm.sample_gain_for_plane(row, col, height, width, 0);
        }
    }
    gain
}

fn detect_quad_with<F: Fn(usize, usize) -> f64>(
    width: usize,
    height: usize,
    cfa: BayerCfa,
    sample: F,
) -> bool {
    if width < MIN_QUAD_DIM
        || height < MIN_QUAD_DIM
        || !width.is_multiple_of(QUAD_BLOCK_DIM)
        || !height.is_multiple_of(QUAD_BLOCK_DIM)
    {
        return false;
    }
    let (bv, bh) = (height / QUAD_BLOCK_DIM, width / QUAD_BLOCK_DIM);
    let (sv, sh) = ((bv / MAX_SAMPLE_GRID).max(1), (bh / MAX_SAMPLE_GRID).max(1));
    let cell = cfa.cell();
    let mut ev = QuadEvidence::default();
    for br in (0..bv).step_by(sv) {
        for bc in (0..bh).step_by(sh) {
            ev.add_block(br * QUAD_BLOCK_DIM, bc * QUAD_BLOCK_DIM, cell, &sample);
        }
    }
    ev.is_quad()
}

/// Detects whether a raw `u16` buffer uses an un-remosaiced `4×4` Quad-Bayer CFA pattern.
#[must_use]
pub fn is_quad_bayer_mosaic(width: usize, height: usize, cfa: BayerCfa, samples: &[u16]) -> bool {
    if samples.len() < width.saturating_mul(height) {
        return false;
    }
    let inv = 1.0 / f64::from(u16::MAX);
    detect_quad_with(width, height, cfa, |r, c| {
        f64::from(samples[r * width + c]) * inv
    })
}

/// Detects `4×4` Quad-Bayer layout after applying 4-phase black/white levels and `OpcodeList2` shading.
#[must_use]
pub fn is_quad_bayer_mosaic_calibrated(
    width: usize,
    height: usize,
    cfa: BayerCfa,
    phase_blacks: [f32; 4],
    phase_whites: [f32; 4],
    opcode_list_2: &[DngGainMapOpcode],
    samples: &[u16],
) -> bool {
    if samples.len() < width.saturating_mul(height) {
        return false;
    }
    let inv_spans: [f32; 4] =
        std::array::from_fn(|s| 1.0 / (phase_whites[s] - phase_blacks[s]).max(1.0));
    detect_quad_with(width, height, cfa, |r, c| {
        let slot = ((r & 1) << 1) | (c & 1);
        let raw = f32::from(samples[r * width + c]);
        let gm = sample_opcode2_gain(opcode_list_2, r, c, height, width);
        f64::from((raw - phase_blacks[slot]) * inv_spans[slot] * gm)
    })
}

fn normalize_linear_simd(
    width: usize,
    height: usize,
    phase_blacks: [f32; 4],
    phase_whites: [f32; 4],
    op2: &[DngGainMapOpcode],
    samples: &[u16],
) -> Vec<f32> {
    let inv_spans: [f32; 4] =
        std::array::from_fn(|s| 1.0 / (phase_whites[s] - phase_blacks[s]).max(1.0));
    let mut lin = vec![0.0_f32; width * height];
    let norm_row = |(y, dst_row): (usize, &mut [f32])| {
        let src_row = &samples[y * width..(y + 1) * width];
        let bs = (y & 1) << 1;
        let bp = [phase_blacks[bs], phase_blacks[bs + 1]];
        let sp = [inv_spans[bs], inv_spans[bs + 1]];
        let bv = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| bp[i & 1]));
        let sv = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| sp[i & 1]));
        let (sb, sr) = src_row.as_chunks::<SIMD_LANES>();
        let (db, dr) = dst_row.as_chunks_mut::<SIMD_LANES>();
        for (bx, (d, s)) in db.iter_mut().zip(sb).enumerate() {
            let mut v = (f32x8::from(s.map(f32::from)) - bv) * sv;
            if !op2.is_empty() {
                let x0 = bx * SIMD_LANES;
                v *= f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|k| {
                    sample_opcode2_gain(op2, y, x0 + k, height, width)
                }));
            }
            *d = v.to_array();
        }
        let rx0 = sb.len() * SIMD_LANES;
        for (i, (d, &raw)) in dr.iter_mut().zip(sr).enumerate() {
            let x = rx0 + i;
            *d = (f32::from(raw) - bp[x & 1])
                * sp[x & 1]
                * sample_opcode2_gain(op2, y, x, height, width);
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    lin.par_chunks_exact_mut(width)
        .enumerate()
        .for_each(norm_row);
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    lin.chunks_exact_mut(width).enumerate().for_each(norm_row);
    lin
}

fn compute_superpixel_means(width: usize, height: usize, linear: &[f32]) -> Vec<f32> {
    let (hw, hh) = (width / 2, height / 2);
    let mut qbar = vec![0.0_f32; hw * hh];
    let q025 = f32x8::splat(0.25);
    let eval = |(y, out): (usize, &mut [f32])| {
        let r0 = &linear[(2 * y) * width..(2 * y + 1) * width];
        let r1 = &linear[(2 * y + 1) * width..(2 * y + 2) * width];
        let chunks = hw / SIMD_LANES;
        for c in 0..chunks {
            let bq = c * SIMD_LANES;
            let bpx = bq * 2;
            let p00 = f32x8::from(std::array::from_fn(|k| r0[bpx + 2 * k]));
            let p01 = f32x8::from(std::array::from_fn(|k| r0[bpx + 2 * k + 1]));
            let p10 = f32x8::from(std::array::from_fn(|k| r1[bpx + 2 * k]));
            let p11 = f32x8::from(std::array::from_fn(|k| r1[bpx + 2 * k + 1]));
            out[bq..bq + SIMD_LANES].copy_from_slice(&((p00 + p01 + p10 + p11) * q025).to_array());
        }
        for x in (chunks * SIMD_LANES)..hw {
            out[x] = 0.25 * (r0[2 * x] + r0[2 * x + 1] + r1[2 * x] + r1[2 * x + 1]);
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    qbar.par_chunks_exact_mut(hw).enumerate().for_each(eval);
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    qbar.chunks_exact_mut(hw).enumerate().for_each(eval);
    qbar
}

#[inline]
const fn axis_neighbours(idx: usize, len: usize) -> (usize, usize) {
    let prev = if idx > 0 {
        idx - 1
    } else if idx + 1 < len {
        idx + 1
    } else {
        len - 1
    };
    let next = if idx + 1 < len {
        idx + 1
    } else {
        idx.saturating_sub(1)
    };
    (prev, next)
}

#[inline]
fn estimate_cluster(
    qbar: &[f32],
    (hw, hh): (usize, usize),
    (y, x): (usize, usize),
    (dy, dx): (usize, usize),
    target: CfaColor,
) -> f32 {
    let at = |r: usize, c: usize| qbar[r * hw + c];
    let (py, ny) = axis_neighbours(y, hh);
    let (px, nx) = axis_neighbours(x, hw);
    if target == CfaColor::Green {
        let (yn, yf) = if dy == 0 { (py, ny) } else { (ny, py) };
        let (xn, xf) = if dx == 0 { (px, nx) } else { (nx, px) };
        return GREEN_NEAR_WEIGHT * (at(yn, x) + at(y, xn))
            + GREEN_FAR_WEIGHT * (at(yf, x) + at(y, xf));
    }
    let taps = |i: usize, off: usize, (p, n): (usize, usize)| {
        if (i & 1) == off {
            (i, i, 0.0_f32)
        } else if off == 0 {
            (p, n, 0.25)
        } else {
            (p, n, 0.75)
        }
    };
    let (ya, yb, wy) = taps(y, dy, (py, ny));
    let (xa, xb, wx) = taps(x, dx, (px, nx));
    let top = (1.0 - wx) * at(ya, xa) + wx * at(ya, xb);
    let bot = (1.0 - wx) * at(yb, xa) + wx * at(yb, xb);
    (1.0 - wy) * top + wy * bot
}

fn remosaic_pair_simd(
    y: usize,
    two_rows: &mut [f32],
    width: usize,
    qbar: &[f32],
    (hw, hh): (usize, usize),
    cell: [CfaColor; 4],
) {
    let (up, dn) = two_rows.split_at_mut(width);
    let mut rows = [up, dn];
    let ped = f32x8::splat(QUAD_BAYER_LINEAR_DETAIL_PEDESTAL);
    let (lo, hi) = (
        f32x8::splat(DETAIL_RATIO_MIN),
        f32x8::splat(DETAIL_RATIO_MAX),
    );
    let chunks = hw / SIMD_LANES;
    for c in 0..chunks {
        let x0 = c * SIMD_LANES;
        let qbv = f32x8::from(std::array::from_fn(|k| qbar[y * hw + x0 + k]));
        for (dy, row) in rows.iter_mut().enumerate() {
            for dx in 0..2 {
                let target = cell[(dy << 1) | dx];
                let qv = f32x8::from(std::array::from_fn(|k| row[2 * (x0 + k) + dx]));
                let ch = f32x8::from(std::array::from_fn(|k| {
                    let x = x0 + k;
                    if cell[((y & 1) << 1) | (x & 1)] == target {
                        qbar[y * hw + x]
                    } else {
                        estimate_cluster(qbar, (hw, hh), (y, x), (dy, dx), target)
                    }
                }));
                let sc = ((ch.max(f32x8::ZERO) + ped) / (qbv.max(f32x8::ZERO) + ped))
                    .max(lo)
                    .min(hi);
                let arr = (ch + (qv - qbv) * sc).to_array();
                for (k, &val) in arr.iter().enumerate() {
                    let x = x0 + k;
                    if cell[((y & 1) << 1) | (x & 1)] != target {
                        row[2 * x + dx] = val;
                    }
                }
            }
        }
    }
    for x in (chunks * SIMD_LANES)..hw {
        let blk = cell[((y & 1) << 1) | (x & 1)];
        let qb = qbar[y * hw + x];
        for (dy, row) in rows.iter_mut().enumerate() {
            for dx in 0..2 {
                let target = cell[(dy << 1) | dx];
                if blk != target {
                    let ch = estimate_cluster(qbar, (hw, hh), (y, x), (dy, dx), target);
                    let sc = ((ch.max(0.0) + QUAD_BAYER_LINEAR_DETAIL_PEDESTAL)
                        / (qb.max(0.0) + QUAD_BAYER_LINEAR_DETAIL_PEDESTAL))
                        .clamp(DETAIL_RATIO_MIN, DETAIL_RATIO_MAX);
                    row[2 * x + dx] = ch + (row[2 * x + dx] - qb) * sc;
                }
            }
        }
    }
}

/// Remosaics a linear `f32` `4×4` Quad-Bayer plane in place into a standard `2×2` Bayer mosaic.
pub fn remosaic_quad_bayer_linear_f32_in_place(
    width: usize,
    height: usize,
    cfa: BayerCfa,
    linear_cfa: &mut [f32],
) {
    let (hw, hh) = (width / 2, height / 2);
    if hw < 2 || hh < 2 || linear_cfa.len() < height.saturating_mul(width) {
        return;
    }
    let qbar = compute_superpixel_means(width, height, linear_cfa);
    let cell = cfa.cell();
    let stride = width * 2;
    let active = &mut linear_cfa[..hh * stride];
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    active
        .par_chunks_exact_mut(stride)
        .enumerate()
        .for_each(|(y, rows)| remosaic_pair_simd(y, rows, width, &qbar, (hw, hh), cell));
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    active
        .chunks_exact_mut(stride)
        .enumerate()
        .for_each(|(y, rows)| remosaic_pair_simd(y, rows, width, &qbar, (hw, hh), cell));
}

/// Linearizes a `u16` Quad-Bayer plane with 4-phase black/white + `OpcodeList2` and remosaics to `2×2`.
#[must_use]
pub fn remosaic_quad_bayer_with_phase_blacks_f32(
    width: usize,
    height: usize,
    cfa: BayerCfa,
    phase_blacks: [f32; 4],
    phase_whites: [f32; 4],
    opcode_list_2: &[DngGainMapOpcode],
    samples: &[u16],
) -> Vec<f32> {
    if samples.len() < width.saturating_mul(height) {
        return Vec::new();
    }
    let mut linear = normalize_linear_simd(
        width,
        height,
        phase_blacks,
        phase_whites,
        opcode_list_2,
        samples,
    );
    remosaic_quad_bayer_linear_f32_in_place(width, height, cfa, &mut linear);
    linear
}

/// When `samples` is detected as Quad-Bayer, remosaics and returns `(quantized_u16, max_gain)`.
#[must_use]
pub fn remosaic_quad_bayer_for_prepare_if_needed(
    width: usize,
    height: usize,
    cfa: BayerCfa,
    phase_blacks: [f32; 4],
    phase_whites: [f32; 4],
    opcode_list_2: &[DngGainMapOpcode],
    samples: &[u16],
) -> Option<(Vec<u16>, f32)> {
    if !is_quad_bayer_mosaic_calibrated(
        width,
        height,
        cfa,
        phase_blacks,
        phase_whites,
        opcode_list_2,
        samples,
    ) {
        return None;
    }
    let linear = remosaic_quad_bayer_with_phase_blacks_f32(
        width,
        height,
        cfa,
        phase_blacks,
        phase_whites,
        opcode_list_2,
        samples,
    );
    let max_gain = linear.iter().copied().fold(1.0_f32, f32::max);
    let scale = CFA_U16_MAX_F32 / max_gain;
    let out = linear
        .iter()
        .map(|&v| f32_round_u16(v.max(0.0) * scale, CFA_U16_MAX_F32))
        .collect();
    Some((out, max_gain))
}

/// Remosaics a `4×4` Quad-Bayer `u16` mosaic in place using 4-phase `f32` black/white levels.
pub fn remosaic_quad_bayer_in_place_phase_f32(
    width: usize,
    height: usize,
    cfa: BayerCfa,
    phase_blacks: [f32; 4],
    phase_whites: [f32; 4],
    samples: &mut [u16],
) {
    if width < 4 || height < 4 || samples.len() < width.saturating_mul(height) {
        return;
    }
    let linear = remosaic_quad_bayer_with_phase_blacks_f32(
        width,
        height,
        cfa,
        phase_blacks,
        phase_whites,
        &[],
        samples,
    );
    let spans: [f32; 4] = std::array::from_fn(|s| (phase_whites[s] - phase_blacks[s]).max(1.0));
    for y in 0..height {
        let bs = (y & 1) << 1;
        for x in 0..width {
            let slot = bs | (x & 1);
            let raw = linear[y * width + x] * spans[slot] + phase_blacks[slot];
            samples[y * width + x] = f32_round_u16(raw, phase_whites[slot].max(1.0));
        }
    }
}

/// Remosaics a `4×4` Quad-Bayer `u16` mosaic in place using 4-phase `u16` black/white levels.
pub fn remosaic_quad_bayer_in_place(
    width: usize,
    height: usize,
    cfa: BayerCfa,
    phase_blacks: [u16; 4],
    phase_whites: [u16; 4],
    samples: &mut [u16],
) {
    remosaic_quad_bayer_in_place_phase_f32(
        width,
        height,
        cfa,
        phase_blacks.map(f32::from),
        phase_whites.map(f32::from),
        samples,
    );
}
