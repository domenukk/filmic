//! Multi-core `wide::f32x8` SIMD + Rayon `5×5` Malvar-He-Cutler / Hamilton-Adams Bayer
//! demosaicing with same-phase DPC, locally-flat GIC, and clipped-highlight blending across all
//! four [`BayerCfa`] layouts.

use dng_io::{BayerCfa, CfaColor};
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use crate::{
    RawDevelopError,
    constants::{SAME_PHASE_DPC_NEIGHBORS, clamp_ordered_f32, f32_unit_to_u8},
};

const SIMD_LANES: usize = 8;
const BAYER_STRIDE: usize = 2;
const BAYER_SIMD_SPAN: usize = SIMD_LANES * BAYER_STRIDE;
const MHC_PAD: usize = 2;
const CENTER_IDX: usize = 12;
const GRAD_EPS: f32 = 1.0e-5;
const GIC_MAX_FLAT: f32 = 0.004;
const HL_MAX_START: f32 = 0.94;
const HL_MIN_START: f32 = 0.78;
const INV_U16_MAX: f32 = 1.0 / 65_535.0;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PAR_PIXELS: usize = 4_096;

/// Clamps an isolated hot/dead CFA impulse against its 8 same-phase `±2` neighbors in a `5×5` patch.
#[inline]
#[must_use]
pub fn apply_dpc_5x5(patch: &[f32; 25], dpc_thresh: f32) -> f32 {
    let center = patch[CENTER_IDX];
    if dpc_thresh <= 0.0 {
        return center;
    }
    let nb: [f32; SAME_PHASE_DPC_NEIGHBORS] = [
        patch[0], patch[2], patch[4], patch[10], patch[14], patch[20], patch[22], patch[24],
    ];
    let (lo, hi) = nb
        .into_iter()
        .fold((nb[0], nb[0]), |(a, b), s| (a.min(s), b.max(s)));
    if center > hi + dpc_thresh || center < lo - dpc_thresh {
        clamp_ordered_f32(center, lo, hi)
    } else {
        center
    }
}

#[inline]
fn apply_gic_5x5(p: &[f32; 25], gic: f32, is_green: bool) -> f32 {
    let center = p[CENTER_IDX];
    if !is_green || gic <= 0.0 {
        return center;
    }
    let o_span = p[6].max(p[8]).max(p[16].max(p[18])) - p[6].min(p[8]).min(p[16].min(p[18]));
    let s_span = p[2].max(p[10]).max(p[14].max(p[22])) - p[2].min(p[10]).min(p[14].min(p[22]));
    let o_avg = 0.25 * (p[6] + p[8] + p[16] + p[18]);
    let s_avg = 0.25 * (p[2] + p[10] + p[14] + p[22]);
    let lim = gic.min(GIC_MAX_FLAT);
    if o_span < lim && s_span < lim && (center - s_avg).abs() < lim && (center - o_avg).abs() < gic
    {
        center + 0.25 * (o_avg - center)
    } else {
        center
    }
}

fn eval_mhc_patch(p: &[f32; 25], cfa: BayerCfa, (col, row): (u32, u32)) -> [f32; 3] {
    let center = p[CENTER_IDX];
    let grad_horiz = (p[11] - p[13]).abs() + (2.0 * center - p[10] - p[14]).abs();
    let grad_vert = (p[7] - p[17]).abs() + (2.0 * center - p[2] - p[22]).abs();
    let (wh, wv) = (
        1.0 / (grad_horiz * grad_horiz + GRAD_EPS),
        1.0 / (grad_vert * grad_vert + GRAD_EPS),
    );
    let inv_w = 1.0 / (wh + wv);
    let green_at_rb = || {
        let gh = clamp_ordered_f32(
            f32::midpoint(p[11], p[13]) + 0.25 * (2.0 * center - p[10] - p[14]),
            p[11].min(p[13]).min(center),
            p[11].max(p[13]).max(center),
        );
        let gv = clamp_ordered_f32(
            f32::midpoint(p[7], p[17]) + 0.25 * (2.0 * center - p[2] - p[22]),
            p[7].min(p[17]).min(center),
            p[7].max(p[17]).max(center),
        );
        (wh * gh + wv * gv) * inv_w
    };
    let opp_at_rb = |green: f32| {
        let base = 0.25 * (p[6] + p[8] + p[16] + p[18]);
        let hf = 2.0 * green - 0.5 * (p[7] + p[11] + p[13] + p[17]);
        let lo = p[6].min(p[8]).min(p[16].min(p[18])).min(green.min(center));
        let hi = p[6].max(p[8]).max(p[16].max(p[18])).max(green.max(center));
        clamp_ordered_f32(base + hf, lo, hi)
    };
    match cfa.color_at(row, col) {
        CfaColor::Red => {
            let green = green_at_rb();
            [center, green, opp_at_rb(green)]
        }
        CfaColor::Blue => {
            let green = green_at_rb();
            [opp_at_rb(green), green, center]
        }
        CfaColor::Green => {
            let diag = center - 0.25 * (p[6] + p[8] + p[16] + p[18]);
            let sr = clamp_ordered_f32(
                f32::midpoint(p[11], p[13])
                    + (wh * 0.125 * (2.0 * center - p[10] - p[14]) + wv * diag) * inv_w,
                p[11].min(p[13]).min(center),
                p[11].max(p[13]).max(center),
            );
            let sc = clamp_ordered_f32(
                f32::midpoint(p[7], p[17])
                    + (wh * diag + wv * 0.125 * (2.0 * center - p[2] - p[22])) * inv_w,
                p[7].min(p[17]).min(center),
                p[7].max(p[17]).max(center),
            );
            if cfa.color_at(row, col ^ 1) == CfaColor::Red {
                [sr, center, sc]
            } else {
                [sc, center, sr]
            }
        }
    }
}

#[inline]
fn blend_clipped(rgb: [f32; 3]) -> [f32; 3] {
    let hi = rgb[0].max(rgb[1]).max(rgb[2]);
    let lo = rgb[0].min(rgb[1]).min(rgb[2]);
    if hi <= HL_MAX_START || lo <= HL_MIN_START {
        return rgb.map(|v| v.clamp(0.0, 1.0));
    }
    let t = (((hi - HL_MAX_START) / (1.0 - HL_MAX_START)).clamp(0.0, 1.0))
        * (((lo - HL_MIN_START) / (1.0 - HL_MIN_START)).clamp(0.0, 1.0));
    let smooth = t * t * (3.0 - 2.0 * t);
    rgb.map(|ch| (ch + (hi - ch) * smooth).clamp(0.0, 1.0))
}

fn demosaic_u16_pixel(
    src: &[u8],
    (w, h): (usize, usize),
    (px, py): (usize, usize),
    cfa: BayerCfa,
    (bl, inv_div, dpc, gic): (f32, f32, f32, f32),
) -> [f32; 3] {
    let (mx, my) = (
        isize::try_from(w - 1).unwrap_or(0),
        isize::try_from(h - 1).unwrap_or(0),
    );
    let (ix, iy) = (
        isize::try_from(px).unwrap_or(0),
        isize::try_from(py).unwrap_or(0),
    );
    let mut patch = [0.0_f32; 25];
    let mut k = 0;
    for dy in -2_isize..=2 {
        let sy = (iy + dy).clamp(0, my).cast_unsigned();
        for dx in -2_isize..=2 {
            let sx = (ix + dx).clamp(0, mx).cast_unsigned();
            let bi = (sy * w + sx) * 2;
            let raw = f32::from(u16::from_le_bytes([src[bi], src[bi + 1]])) * INV_U16_MAX;
            patch[k] = ((raw - bl) * inv_div).clamp(0.0, 1.0);
            k += 1;
        }
    }
    let (cu, ru) = (
        u32::try_from(px).unwrap_or(0),
        u32::try_from(py).unwrap_or(0),
    );
    patch[CENTER_IDX] = apply_dpc_5x5(&patch, dpc);
    patch[CENTER_IDX] = apply_gic_5x5(&patch, gic, cfa.color_at(ru, cu) == CfaColor::Green);
    blend_clipped(eval_mhc_patch(&patch, cfa, (cu, ru)))
}

#[inline]
fn apply_dpc_5x5_simd(patch: &[f32x8; 25], dpc_thresh: f32) -> f32x8 {
    let center = patch[CENTER_IDX];
    if dpc_thresh <= 0.0 {
        return center;
    }
    let nb = [
        patch[0], patch[2], patch[4], patch[10], patch[14], patch[20], patch[22], patch[24],
    ];
    let (lo, hi) = nb
        .into_iter()
        .fold((nb[0], nb[0]), |(a, b), s| (a.min(s), b.max(s)));
    let tv = f32x8::splat(dpc_thresh);
    let outlier = center.simd_gt(hi + tv) | center.simd_lt(lo - tv);
    outlier.bitselect(center.max(lo).min(hi), center)
}

#[inline]
fn apply_gic_5x5_simd(p: &[f32x8; 25], gic: f32, is_green: bool) -> f32x8 {
    let center = p[CENTER_IDX];
    if !is_green || gic <= 0.0 {
        return center;
    }
    let q025 = f32x8::splat(0.25);
    let o_span = p[6].max(p[8]).max(p[16].max(p[18])) - p[6].min(p[8]).min(p[16].min(p[18]));
    let s_span = p[2].max(p[10]).max(p[14].max(p[22])) - p[2].min(p[10]).min(p[14].min(p[22]));
    let o_avg = q025 * (p[6] + p[8] + p[16] + p[18]);
    let s_avg = q025 * (p[2] + p[10] + p[14] + p[22]);
    let lim = f32x8::splat(gic.min(GIC_MAX_FLAT));
    let flat = o_span.simd_lt(lim)
        & s_span.simd_lt(lim)
        & (center - s_avg).abs().simd_lt(lim)
        & (center - o_avg).abs().simd_lt(f32x8::splat(gic));
    flat.bitselect(center + q025 * (o_avg - center), center)
}

fn eval_mhc_patch_simd(p: &[f32x8; 25], color: CfaColor, green_row_has_red: bool) -> [f32x8; 3] {
    let center = p[CENTER_IDX];
    let two = f32x8::splat(2.0);
    let half = f32x8::splat(0.5);
    let q025 = f32x8::splat(0.25);
    let eps = f32x8::splat(GRAD_EPS);
    let grad_h = (p[11] - p[13]).abs() + (two * center - p[10] - p[14]).abs();
    let grad_v = (p[7] - p[17]).abs() + (two * center - p[2] - p[22]).abs();
    let wh = f32x8::ONE / (grad_h * grad_h + eps);
    let wv = f32x8::ONE / (grad_v * grad_v + eps);
    let inv_w = f32x8::ONE / (wh + wv);
    let green_at_rb = || {
        let gh = ((p[11] + p[13]) * half + q025 * (two * center - p[10] - p[14]))
            .max(p[11].min(p[13]).min(center))
            .min(p[11].max(p[13]).max(center));
        let gv = ((p[7] + p[17]) * half + q025 * (two * center - p[2] - p[22]))
            .max(p[7].min(p[17]).min(center))
            .min(p[7].max(p[17]).max(center));
        (wh * gh + wv * gv) * inv_w
    };
    let opp_at_rb = |green: f32x8| {
        let base = q025 * (p[6] + p[8] + p[16] + p[18]);
        let hf = two * green - half * (p[7] + p[11] + p[13] + p[17]);
        let lo = p[6].min(p[8]).min(p[16].min(p[18])).min(green.min(center));
        let hi = p[6].max(p[8]).max(p[16].max(p[18])).max(green.max(center));
        (base + hf).max(lo).min(hi)
    };
    match color {
        CfaColor::Red => {
            let green = green_at_rb();
            [center, green, opp_at_rb(green)]
        }
        CfaColor::Blue => {
            let green = green_at_rb();
            [opp_at_rb(green), green, center]
        }
        CfaColor::Green => {
            let diag = center - q025 * (p[6] + p[8] + p[16] + p[18]);
            let c125 = f32x8::splat(0.125);
            let sr = ((p[11] + p[13]) * half
                + (wh * c125 * (two * center - p[10] - p[14]) + wv * diag) * inv_w)
                .max(p[11].min(p[13]).min(center))
                .min(p[11].max(p[13]).max(center));
            let sc = ((p[7] + p[17]) * half
                + (wh * diag + wv * c125 * (two * center - p[2] - p[22])) * inv_w)
                .max(p[7].min(p[17]).min(center))
                .min(p[7].max(p[17]).max(center));
            if green_row_has_red {
                [sr, center, sc]
            } else {
                [sc, center, sr]
            }
        }
    }
}

#[inline]
fn blend_clipped_simd(rgb: [f32x8; 3]) -> [f32x8; 3] {
    let hi = rgb[0].max(rgb[1]).max(rgb[2]);
    let lo = rgb[0].min(rgb[1]).min(rgb[2]);
    let active = hi.simd_gt(f32x8::splat(HL_MAX_START)) & lo.simd_gt(f32x8::splat(HL_MIN_START));
    let th = ((hi - f32x8::splat(HL_MAX_START)) * f32x8::splat(1.0 / (1.0 - HL_MAX_START)))
        .max(f32x8::ZERO)
        .min(f32x8::ONE);
    let tl = ((lo - f32x8::splat(HL_MIN_START)) * f32x8::splat(1.0 / (1.0 - HL_MIN_START)))
        .max(f32x8::ZERO)
        .min(f32x8::ONE);
    let t = th * tl;
    let smooth = t * t * (f32x8::splat(3.0) - f32x8::splat(2.0) * t);
    rgb.map(|ch| {
        let blended = (ch + (hi - ch) * smooth).max(f32x8::ZERO).min(f32x8::ONE);
        let plain = ch.max(f32x8::ZERO).min(f32x8::ONE);
        active.bitselect(blended, plain)
    })
}

/// Quantizes a `[0.0, 1.0]` `[f32; 3]` image plane into packed `RGB8` bytes via `wide::f32x8`.
#[must_use]
pub fn quantize_rgb_float_plane(plane: &[[f32; 3]]) -> Vec<u8> {
    let mut out = vec![0_u8; plane.len().saturating_mul(3)];
    let dst = out.as_chunks_mut::<3>().0;
    let quantize_slice = |(d_slice, s_slice): (&mut [[u8; 3]], &[[f32; 3]])| {
        let scale = f32x8::splat(255.0);
        let (db, dr) = d_slice.as_chunks_mut::<SIMD_LANES>();
        let (sb, sr) = s_slice.as_chunks::<SIMD_LANES>();
        for (dc, sc) in db.iter_mut().zip(sb) {
            for ch in 0..3 {
                let v = f32x8::from(sc.map(|p| p[ch]));
                let finite = v.simd_ge(f32x8::ZERO);
                let q = (finite.bitselect(v, f32x8::ZERO).min(f32x8::ONE) * scale)
                    .round()
                    .to_array();
                for l in 0..SIMD_LANES {
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "clamped [0.0, 255.0] rounded f32 fits losslessly in u8"
                    )]
                    {
                        dc[l][ch] = q[l] as u8;
                    }
                }
            }
        }
        for (d, &rgb) in dr.iter_mut().zip(sr) {
            *d = rgb.map(f32_unit_to_u8);
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if plane.len() >= MIN_PAR_PIXELS {
        dst.par_chunks_mut(512)
            .zip(plane.par_chunks(512))
            .for_each(quantize_slice);
        return out;
    }
    quantize_slice((dst, plane));
    out
}

fn demosaic_u16_row_simd(
    src: &[u8],
    (w, h): (usize, usize),
    py: usize,
    cfa: BayerCfa,
    (bl, inv_div, dpc, gic): (f32, f32, f32, f32),
    row: &mut [[f32; 3]],
) {
    let cell = cfa.cell();
    let py_bit = (py & 1) << 1;
    let safe_end = w.saturating_sub(MHC_PAD);
    let mut simd_end = MHC_PAD;
    if py >= MHC_PAD && py + MHC_PAD < h && safe_end >= MHC_PAD + BAYER_SIMD_SPAN {
        let blocks = (safe_end - MHC_PAD) / BAYER_SIMD_SPAN;
        simd_end = MHC_PAD + blocks * BAYER_SIMD_SPAN;
        let bl_v = f32x8::splat(bl);
        let id_v = f32x8::splat(inv_div);
        let inv_u16 = f32x8::splat(INV_U16_MAX);
        for blk in 0..blocks {
            let base_x = MHC_PAD + blk * BAYER_SIMD_SPAN;
            for phase in 0..BAYER_STRIDE {
                let x0 = base_x + phase;
                let col = cell[py_bit | (x0 & 1)];
                let green_row_red = cell[py_bit | ((x0 ^ 1) & 1)] == CfaColor::Red;
                let mut patch = [f32x8::ZERO; 25];
                let mut k = 0_usize;
                for dy in -2_isize..=2 {
                    let sy = py.saturating_add_signed(dy);
                    let row_off = sy * w;
                    for dx in -2_isize..=2 {
                        let sx0 = x0.saturating_add_signed(dx);
                        let raw_v = f32x8::from(std::array::from_fn(|l| {
                            let bi = (row_off + sx0 + l * BAYER_STRIDE) * 2;
                            f32::from(u16::from_le_bytes([src[bi], src[bi + 1]]))
                        }));
                        patch[k] = ((raw_v * inv_u16 - bl_v) * id_v)
                            .max(f32x8::ZERO)
                            .min(f32x8::ONE);
                        k += 1;
                    }
                }
                patch[CENTER_IDX] = apply_dpc_5x5_simd(&patch, dpc);
                patch[CENTER_IDX] = apply_gic_5x5_simd(&patch, gic, col == CfaColor::Green);
                let out_v = blend_clipped_simd(eval_mhc_patch_simd(&patch, col, green_row_red));
                let (ra, ga, ba) = (
                    out_v[0].to_array(),
                    out_v[1].to_array(),
                    out_v[2].to_array(),
                );
                for l in 0..SIMD_LANES {
                    row[x0 + l * BAYER_STRIDE] = [ra[l], ga[l], ba[l]];
                }
            }
        }
    }
    let pad_lim = MHC_PAD.min(w);
    for (x, slot) in row.iter_mut().enumerate().take(pad_lim) {
        *slot = demosaic_u16_pixel(src, (w, h), (x, py), cfa, (bl, inv_div, dpc, gic));
    }
    for (x, slot) in row
        .iter_mut()
        .enumerate()
        .take(w)
        .skip(simd_end.max(pad_lim))
    {
        *slot = demosaic_u16_pixel(src, (w, h), (x, py), cfa, (bl, inv_div, dpc, gic));
    }
}

fn demosaic_f32_unbounded_row_simd(
    src: &[f32],
    (w, h): (usize, usize),
    py: usize,
    cfa: BayerCfa,
    (black_level, dpc, gic): (f32, f32, f32),
    row: &mut [[f32; 3]],
) {
    let cell = cfa.cell();
    let py_bit = (py & 1) << 1;
    let ru = u32::from((py & 1) != 0);
    let safe_end = w.saturating_sub(MHC_PAD);
    let mut simd_end = MHC_PAD;
    if py >= MHC_PAD && py + MHC_PAD < h && safe_end >= MHC_PAD + BAYER_SIMD_SPAN {
        let blocks = (safe_end - MHC_PAD) / BAYER_SIMD_SPAN;
        simd_end = MHC_PAD + blocks * BAYER_SIMD_SPAN;
        let bl_v = f32x8::splat(black_level);
        for blk in 0..blocks {
            let base_x = MHC_PAD + blk * BAYER_SIMD_SPAN;
            for phase in 0..BAYER_STRIDE {
                let x0 = base_x + phase;
                let col = cell[py_bit | (x0 & 1)];
                let green_row_red = cell[py_bit | ((x0 ^ 1) & 1)] == CfaColor::Red;
                let mut patch = [f32x8::ZERO; 25];
                let mut k = 0_usize;
                for dy in -2_isize..=2 {
                    let sy = py.saturating_add_signed(dy);
                    let row_off = sy * w;
                    for dx in -2_isize..=2 {
                        let sx0 = x0.saturating_add_signed(dx);
                        patch[k] = f32x8::from(std::array::from_fn(|l| {
                            src[row_off + sx0 + l * BAYER_STRIDE]
                        })) - bl_v;
                        k += 1;
                    }
                }
                patch[CENTER_IDX] = apply_dpc_5x5_simd(&patch, dpc);
                patch[CENTER_IDX] = apply_gic_5x5_simd(&patch, gic, col == CfaColor::Green);
                let out_v = eval_mhc_patch_simd(&patch, col, green_row_red);
                let (ra, ga, ba) = (
                    out_v[0].to_array(),
                    out_v[1].to_array(),
                    out_v[2].to_array(),
                );
                for l in 0..SIMD_LANES {
                    row[x0 + l * BAYER_STRIDE] = [ra[l], ga[l], ba[l]];
                }
            }
        }
    }
    let eval_scalar = |x: usize| {
        let cu = u32::from((x & 1) != 0);
        let mut patch = [0.0_f32; 25];
        let mut k = 0;
        for dy in -2_isize..=2 {
            let sy = py.saturating_add_signed(dy).min(h - 1);
            for dx in -2_isize..=2 {
                let sx = x.saturating_add_signed(dx).min(w - 1);
                patch[k] = src[sy * w + sx] - black_level;
                k += 1;
            }
        }
        patch[CENTER_IDX] = apply_dpc_5x5(&patch, dpc);
        patch[CENTER_IDX] = apply_gic_5x5(&patch, gic, cell[py_bit | (x & 1)] == CfaColor::Green);
        eval_mhc_patch(&patch, cfa, (cu, ru))
    };
    let pad_lim = MHC_PAD.min(w);
    for (x, slot) in row.iter_mut().enumerate().take(pad_lim) {
        *slot = eval_scalar(x);
    }
    for (x, slot) in row
        .iter_mut()
        .enumerate()
        .take(w)
        .skip(simd_end.max(pad_lim))
    {
        *slot = eval_scalar(x);
    }
}

/// Demosaics a 16-bit little-endian Bayer mosaic into `[0.0, 1.0]` `[f32; 3]` RGB via `5×5` MHC.
///
/// # Errors
///
/// Returns [`RawDevelopError`] if dimensions are zero, overflow, or
/// `u16_le_bytes.len() < width * height * 2`.
pub fn cpu_mhc_demosaic_bayer_u16_le_f32(
    u16_le_bytes: &[u8],
    width: u32,
    height: u32,
    cfa: BayerCfa,
    black_level: f32,
    dpc_threshold: f32,
    gic_threshold: f32,
) -> Result<Vec<[f32; 3]>, RawDevelopError> {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 {
        return Err(RawDevelopError::InvalidDimensions(
            "Bayer mosaic dimensions must be > 0".to_owned(),
        ));
    }
    let px = w
        .checked_mul(h)
        .ok_or_else(|| RawDevelopError::BufferOverflow("Buffer size overflow".to_owned()))?;
    let need = px
        .checked_mul(2)
        .ok_or_else(|| RawDevelopError::BufferOverflow("Buffer size overflow".to_owned()))?;
    if u16_le_bytes.len() < need {
        return Err(RawDevelopError::BufferTooShort {
            actual: u16_le_bytes.len(),
            expected: need,
        });
    }
    let bl = black_level.clamp(0.0, 0.99);
    let params = (
        bl,
        1.0 / (1.0 - bl).max(1.0e-5),
        dpc_threshold,
        gic_threshold,
    );
    let src = &u16_le_bytes[..need];
    let mut out = vec![[0.0_f32; 3]; px];
    let run = |(py, row): (usize, &mut [[f32; 3]])| {
        demosaic_u16_row_simd(src, (w, h), py, cfa, params, row);
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if px >= MIN_PAR_PIXELS {
        out.par_chunks_exact_mut(w).enumerate().for_each(run);
        return Ok(out);
    }
    out.chunks_exact_mut(w).enumerate().for_each(run);
    Ok(out)
}

/// Demosaics a 16-bit little-endian Bayer mosaic directly into packed `RGB8` bytes via `5×5` MHC.
///
/// # Errors
///
/// See [`cpu_mhc_demosaic_bayer_u16_le_f32`].
pub fn cpu_mhc_demosaic_bayer_u16_le(
    u16_le_bytes: &[u8],
    width: u32,
    height: u32,
    cfa: BayerCfa,
    black_level: f32,
    dpc_threshold: f32,
    gic_threshold: f32,
) -> Result<Vec<u8>, RawDevelopError> {
    Ok(quantize_rgb_float_plane(
        &cpu_mhc_demosaic_bayer_u16_le_f32(
            u16_le_bytes,
            width,
            height,
            cfa,
            black_level,
            dpc_threshold,
            gic_threshold,
        )?,
    ))
}

/// Demosaics an unbounded scene-linear `f32` Bayer CFA plane into unbounded `[f32; 3]` RGB via
/// `5×5` MHC, preserving negative shadow tails and `> 1.0` highlight headroom.
///
/// # Errors
///
/// Returns [`RawDevelopError`] if dimensions are zero, overflow, or
/// `cfa_f32.len() < width * height`.
pub fn cpu_mhc_demosaic_bayer_f32_unbounded(
    cfa_f32: &[f32],
    width: u32,
    height: u32,
    cfa: BayerCfa,
    black_level: f32,
    dpc_threshold: f32,
    gic_threshold: f32,
) -> Result<Vec<[f32; 3]>, RawDevelopError> {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 {
        return Err(RawDevelopError::InvalidDimensions(
            "Bayer mosaic dimensions must be > 0".to_owned(),
        ));
    }
    let px = w
        .checked_mul(h)
        .ok_or_else(|| RawDevelopError::BufferOverflow("Buffer size overflow".to_owned()))?;
    if cfa_f32.len() < px {
        return Err(RawDevelopError::BufferTooShort {
            actual: cfa_f32.len(),
            expected: px,
        });
    }
    let src = &cfa_f32[..px];
    let mut out = vec![[0.0_f32; 3]; px];
    let run = |(py, row): (usize, &mut [[f32; 3]])| {
        demosaic_f32_unbounded_row_simd(
            src,
            (w, h),
            py,
            cfa,
            (black_level, dpc_threshold, gic_threshold),
            row,
        );
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if px >= MIN_PAR_PIXELS {
        out.par_chunks_exact_mut(w).enumerate().for_each(run);
        return Ok(out);
    }
    out.chunks_exact_mut(w).enumerate().for_each(run);
    Ok(out)
}
