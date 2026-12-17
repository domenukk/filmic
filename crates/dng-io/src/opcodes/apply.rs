//! SIMD + Rayon execution of DNG 1.4–1.7 `OpcodeList1/2/3` defect, LUT, polynomial, line
//! calibration, and `GainMap` opcodes.

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use super::{
    DngFixBadPixelsConstantOpcode, DngFixBadPixelsListOpcode, DngGainMapOpcode, DngLineCalibOpcode,
    DngMapPolynomialOpcode, DngMapTableOpcode, DngTrimBoundsOpcode, LineCalibKind,
    f32_to_u16_clamped, f64_to_f32,
};
use crate::types::{BayerCfa, CfaColor};

const GREEN_INNER_OFFSETS: [(isize, isize); 4] = [(-1, -1), (-1, 1), (1, -1), (1, 1)];
const CARDINAL_SAME_OFFSETS: [(isize, isize); 4] = [(-2, 0), (2, 0), (0, -2), (0, 2)];
const DIAG_SAME_OFFSETS: [(isize, isize); 4] = [(-2, -2), (-2, 2), (2, -2), (2, 2)];
const WIDE_GREEN_OFFSETS: [(isize, isize); 8] = [
    (-3, -1),
    (-3, 1),
    (3, -1),
    (3, 1),
    (-1, -3),
    (-1, 3),
    (1, -3),
    (1, 3),
];
const WIDE_SAME_OFFSETS: [(isize, isize); 12] = [
    (-4, 0),
    (4, 0),
    (0, -4),
    (0, 4),
    (-4, -2),
    (-4, 2),
    (4, -2),
    (4, 2),
    (-2, -4),
    (-2, 4),
    (2, -4),
    (2, 4),
];
const MAX_MEDIAN_RING: usize = 16;

/// Returns `true` when `(row, col)` falls on a Green photosite under DNG 1.7.1.0 §7.4.4 `BayerPhase`:
/// - `0`: top-left Green (`GRBG`, `(row + col)` even)
/// - `1`: top-right Green (`RGGB`, `(row + col)` odd)
/// - `2`: top-right Green (`BGGR`, `(row + col)` odd)
/// - `3`: top-left Green (`GBRG`, `(row + col)` even)
#[inline]
const fn is_dng_bayer_green(bayer_phase: u32, row: usize, col: usize) -> bool {
    let green_parity = match bayer_phase & 3 {
        0 | 3 => 0,
        _ => 1,
    };
    ((row ^ col) & 1) == green_parity
}

fn push_clean_neighbors<F: Fn(usize) -> bool>(
    raw: &[u16],
    (width, height): (usize, usize),
    (row, col): (usize, usize),
    offsets: &[(isize, isize)],
    is_bad: &F,
    ring: &mut [u16; MAX_MEDIAN_RING],
    count: &mut usize,
) {
    for &(dr, dc) in offsets {
        if *count >= MAX_MEDIAN_RING {
            break;
        }
        if let (Some(nr), Some(nc)) = (row.checked_add_signed(dr), col.checked_add_signed(dc))
            && nr < height
            && nc < width
        {
            let idx = nr * width + nc;
            if !is_bad(idx) {
                ring[*count] = raw[idx];
                *count += 1;
            }
        }
    }
}

fn repair_bayer_defect_u16<F: Fn(usize) -> bool>(
    raw: &[u16],
    dims: (usize, usize),
    (row, col): (usize, usize),
    bayer_phase: u32,
    is_bad: &F,
) -> u16 {
    let mut ring = [0_u16; MAX_MEDIAN_RING];
    let mut n = 0_usize;
    let is_green = is_dng_bayer_green(bayer_phase, row, col);
    if is_green {
        push_clean_neighbors(
            raw,
            dims,
            (row, col),
            &GREEN_INNER_OFFSETS,
            is_bad,
            &mut ring,
            &mut n,
        );
        push_clean_neighbors(
            raw,
            dims,
            (row, col),
            &CARDINAL_SAME_OFFSETS,
            is_bad,
            &mut ring,
            &mut n,
        );
        if n == 0 {
            push_clean_neighbors(
                raw,
                dims,
                (row, col),
                &WIDE_GREEN_OFFSETS,
                is_bad,
                &mut ring,
                &mut n,
            );
            push_clean_neighbors(
                raw,
                dims,
                (row, col),
                &WIDE_SAME_OFFSETS,
                is_bad,
                &mut ring,
                &mut n,
            );
        }
    } else {
        push_clean_neighbors(
            raw,
            dims,
            (row, col),
            &CARDINAL_SAME_OFFSETS,
            is_bad,
            &mut ring,
            &mut n,
        );
        push_clean_neighbors(
            raw,
            dims,
            (row, col),
            &DIAG_SAME_OFFSETS,
            is_bad,
            &mut ring,
            &mut n,
        );
        if n == 0 {
            push_clean_neighbors(
                raw,
                dims,
                (row, col),
                &WIDE_SAME_OFFSETS,
                is_bad,
                &mut ring,
                &mut n,
            );
        }
    }
    if n == 0 {
        return raw[row * dims.0 + col];
    }
    ring[..n].sort_unstable();
    if n.is_multiple_of(2) {
        let sum = u32::from(ring[n / 2 - 1]) + u32::from(ring[n / 2]) + 1;
        u16::try_from(sum / 2).unwrap_or(ring[n / 2])
    } else {
        ring[n / 2]
    }
}

/// Applies `OpcodeList1` `MapTable`, `FixBadPixelsConstant`, and `FixBadPixelsList` to raw `u16`
/// CFA samples, honoring DNG `BayerPhase` (`0..=3`) and rejecting co-defective neighbors.
pub fn apply_stage1_defect_and_table_opcodes_u16(
    raw_u16: &mut [u16],
    width: usize,
    height: usize,
    bad_consts: &[DngFixBadPixelsConstantOpcode],
    bad_lists: &[DngFixBadPixelsListOpcode],
    map_tables: &[DngMapTableOpcode],
) {
    let total = width.saturating_mul(height);
    if width == 0 || height == 0 || raw_u16.len() < total {
        return;
    }
    for mt in map_tables {
        let Some((t, l, b, r)) = mt.area.clamped_bounds(height, width) else {
            continue;
        };
        let (rp, cp) = (mt.area.row_pitch.max(1), mt.area.col_pitch.max(1));
        let last = mt.table.len().saturating_sub(1);
        let mut row = t;
        while row < b {
            let mut col = l;
            while col < r {
                let slot = &mut raw_u16[row * width + col];
                *slot = mt.table[usize::from(*slot).min(last)];
                col = col.saturating_add(cp);
            }
            row = row.saturating_add(rp);
        }
    }
    for bc in bad_consts {
        if !raw_u16[..total].contains(&bc.constant_value) {
            continue;
        }
        let snapshot = raw_u16[..total].to_vec();
        let is_bad = |idx: usize| snapshot[idx] == bc.constant_value;
        for r in 0..height {
            for c in 0..width {
                let idx = r * width + c;
                if is_bad(idx) {
                    raw_u16[idx] = repair_bayer_defect_u16(
                        &snapshot,
                        (width, height),
                        (r, c),
                        bc.bayer_phase,
                        &is_bad,
                    );
                }
            }
        }
    }
    for bl in bad_lists {
        if bl.points.is_empty() && bl.rects.is_empty() {
            continue;
        }
        let mut bad_mask = vec![false; total];
        let mut any_marked = false;
        for &(ru, cu) in &bl.points {
            let (r, c) = (ru as usize, cu as usize);
            if r < height && c < width {
                bad_mask[r * width + c] = true;
                any_marked = true;
            }
        }
        for &[tu, lu, bu, ru] in &bl.rects {
            let (t, l) = ((tu as usize).min(height), (lu as usize).min(width));
            let (b, r) = ((bu as usize).min(height), (ru as usize).min(width));
            for rr in t..b {
                for cc in l..r {
                    bad_mask[rr * width + cc] = true;
                    any_marked = true;
                }
            }
        }
        if !any_marked {
            continue;
        }
        let snapshot = raw_u16[..total].to_vec();
        let is_bad = |idx: usize| bad_mask[idx];
        for r in 0..height {
            for c in 0..width {
                let idx = r * width + c;
                if bad_mask[idx] {
                    raw_u16[idx] = repair_bayer_defect_u16(
                        &snapshot,
                        (width, height),
                        (r, c),
                        bl.bayer_phase,
                        &is_bad,
                    );
                }
            }
        }
    }
}

fn apply_poly_simd(
    cfa_f32: &mut [f32],
    width: usize,
    height: usize,
    poly: &DngMapPolynomialOpcode,
) {
    let Some((top, left, bottom, right)) = poly.area.clamped_bounds(height, width) else {
        return;
    };
    let cf32: Vec<f32> = poly.coeffs.iter().map(|&c| f64_to_f32(c)).collect();
    if poly.area.row_pitch == 1 && poly.area.col_pitch == 1 {
        let eval_row = |row_slice: &mut [f32]| {
            let sub = &mut row_slice[left..right];
            let (chunks, rem) = sub.as_chunks_mut::<8>();
            for blk in chunks {
                let sv = f32x8::from(*blk);
                let mut acc = f32x8::ZERO;
                for &c in cf32.iter().rev() {
                    acc = acc.mul_add(sv, f32x8::splat(c));
                }
                *blk = acc.to_array();
            }
            for slot in rem {
                let s = f64::from(*slot);
                let acc = poly
                    .coeffs
                    .iter()
                    .rev()
                    .fold(0.0_f64, |a, &c| a.mul_add(s, c));
                if acc.is_finite() {
                    *slot = f64_to_f32(acc);
                }
            }
        };
        let active = &mut cfa_f32[top * width..bottom * width];
        #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
        active.par_chunks_exact_mut(width).for_each(eval_row);
        #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
        active.chunks_exact_mut(width).for_each(eval_row);
        return;
    }
    let (rp, cp) = (poly.area.row_pitch.max(1), poly.area.col_pitch.max(1));
    let mut row = top;
    while row < bottom {
        let mut col = left;
        while col < right {
            let slot = &mut cfa_f32[row * width + col];
            let s = f64::from(*slot);
            let acc = poly
                .coeffs
                .iter()
                .rev()
                .fold(0.0_f64, |a, &c| a.mul_add(s, c));
            if acc.is_finite() {
                *slot = f64_to_f32(acc);
            }
            col = col.saturating_add(cp);
        }
        row = row.saturating_add(rp);
    }
}

fn apply_line_span_simd(sub: &mut [f32], row_idx: usize, lc: &DngLineCalibOpcode) {
    match lc.kind {
        LineCalibKind::DeltaPerRow => {
            if let Some(&d) = lc.values.get(row_idx) {
                let dv = f32x8::splat(d);
                let (chunks, rem) = sub.as_chunks_mut::<8>();
                for blk in chunks {
                    *blk = (f32x8::from(*blk) + dv).to_array();
                }
                for v in rem {
                    *v += d;
                }
            }
        }
        LineCalibKind::ScalePerRow => {
            if let Some(&s) = lc.values.get(row_idx) {
                let sv = f32x8::splat(s);
                let (chunks, rem) = sub.as_chunks_mut::<8>();
                for blk in chunks {
                    *blk = (f32x8::from(*blk) * sv).to_array();
                }
                for v in rem {
                    *v *= s;
                }
            }
        }
        LineCalibKind::DeltaPerColumn => {
            let n = sub.len().min(lc.values.len());
            let (sc, sr) = sub[..n].as_chunks_mut::<8>();
            let (vc, vr) = lc.values[..n].as_chunks::<8>();
            for (b, d) in sc.iter_mut().zip(vc) {
                *b = (f32x8::from(*b) + f32x8::from(*d)).to_array();
            }
            for (v, &d) in sr.iter_mut().zip(vr) {
                *v += d;
            }
        }
        LineCalibKind::ScalePerColumn => {
            let n = sub.len().min(lc.values.len());
            let (sc, sr) = sub[..n].as_chunks_mut::<8>();
            let (vc, vr) = lc.values[..n].as_chunks::<8>();
            for (b, s) in sc.iter_mut().zip(vc) {
                *b = (f32x8::from(*b) * f32x8::from(*s)).to_array();
            }
            for (v, &s) in sr.iter_mut().zip(vr) {
                *v *= s;
            }
        }
    }
}

/// Applies `OpcodeList2` `MapPolynomial` and `Delta/ScalePerRow/Column` onto a linear `f32` CFA plane
/// using `wide::f32x8` SIMD and Rayon.
pub fn apply_poly_and_line_opcodes_cfa_f32_simd(
    cfa_f32: &mut [f32],
    width: usize,
    height: usize,
    polys: &[DngMapPolynomialOpcode],
    lines: &[DngLineCalibOpcode],
) {
    if width == 0 || height == 0 || cfa_f32.len() < width.saturating_mul(height) {
        return;
    }
    for poly in polys {
        apply_poly_simd(cfa_f32, width, height, poly);
    }
    for lc in lines {
        let Some((top, left, bottom, right)) = lc.area.clamped_bounds(height, width) else {
            continue;
        };
        let (rp, cp) = (lc.area.row_pitch.max(1), lc.area.col_pitch.max(1));
        let (mut r_idx, mut row) = (0_usize, top);
        while row < bottom {
            if cp == 1 {
                apply_line_span_simd(
                    &mut cfa_f32[row * width + left..row * width + right],
                    r_idx,
                    lc,
                );
            } else {
                let (mut c_idx, mut col) = (0_usize, left);
                while col < right {
                    let slot = &mut cfa_f32[row * width + col];
                    match lc.kind {
                        LineCalibKind::DeltaPerRow => {
                            *slot += lc.values.get(r_idx).copied().unwrap_or(0.0);
                        }
                        LineCalibKind::ScalePerRow => {
                            *slot *= lc.values.get(r_idx).copied().unwrap_or(1.0);
                        }
                        LineCalibKind::DeltaPerColumn => {
                            *slot += lc.values.get(c_idx).copied().unwrap_or(0.0);
                        }
                        LineCalibKind::ScalePerColumn => {
                            *slot *= lc.values.get(c_idx).copied().unwrap_or(1.0);
                        }
                    }
                    c_idx += 1;
                    col = col.saturating_add(cp);
                }
            }
            r_idx += 1;
            row = row.saturating_add(rp);
        }
    }
}

#[inline]
fn cfa_gain_map_plane(gm: &DngGainMapOpcode, phase: usize, cell: Option<&[CfaColor; 4]>) -> usize {
    match gm.map_planes {
        0 | 1 => 0,
        3 => match cell.map(|c| c[phase]) {
            Some(CfaColor::Red) => 0,
            Some(CfaColor::Green) => 1,
            Some(CfaColor::Blue) => 2,
            None => phase % 3,
        },
        4 => phase,
        other => phase % other,
    }
}

/// Applies `OpcodeList1` (`0xC740`) `GainMap`s onto raw 16-bit CFA samples before black subtraction.
pub fn apply_opcode_list1_pre_black_cfa(
    opcodes: &[DngGainMapOpcode],
    width: usize,
    height: usize,
    samples: &mut [u16],
) {
    if opcodes.is_empty()
        || width == 0
        || height == 0
        || samples.len() < width.saturating_mul(height)
    {
        return;
    }
    for gm in opcodes {
        if gm.plane != 0 || gm.planes == 0 || gm.map_planes == 0 {
            continue;
        }
        let (rp, cp) = (gm.row_pitch.max(1), gm.col_pitch.max(1));
        let (mut row, end_r, end_c) = (gm.top, gm.bottom.min(height), gm.right.min(width));
        while row < end_r {
            let mut col = gm.left;
            while col < end_c {
                let phase = ((row & 1) << 1) | (col & 1);
                let mp = cfa_gain_map_plane(gm, phase, None);
                let gain = gm.sample_gain_for_plane(row, col, height, width, mp);
                let slot = &mut samples[row * width + col];
                *slot = f32_to_u16_clamped(f32::from(*slot) * gain, u16::MAX);
                col = col.saturating_add(cp);
            }
            row = row.saturating_add(rp);
        }
    }
}

/// Applies `OpcodeList2` (`0xC741`) `GainMap`s onto an unclamped linear `f32` CFA plane.
pub fn apply_opcode_list2_linear_cfa(
    opcodes: &[DngGainMapOpcode],
    width: usize,
    height: usize,
    cfa_f32: &mut [f32],
) {
    if opcodes.is_empty()
        || width == 0
        || height == 0
        || cfa_f32.len() < width.saturating_mul(height)
    {
        return;
    }
    for gm in opcodes {
        if gm.plane != 0 || gm.planes == 0 || gm.map_planes == 0 {
            continue;
        }
        let (rp, cp) = (gm.row_pitch.max(1), gm.col_pitch.max(1));
        let (mut row, end_r, end_c) = (gm.top, gm.bottom.min(height), gm.right.min(width));
        while row < end_r {
            let mut col = gm.left;
            while col < end_c {
                let phase = ((row & 1) << 1) | (col & 1);
                let mp = cfa_gain_map_plane(gm, phase, None);
                cfa_f32[row * width + col] *= gm.sample_gain_for_plane(row, col, height, width, mp);
                col = col.saturating_add(cp);
            }
            row = row.saturating_add(rp);
        }
    }
}

/// Applies `OpcodeList3` (`0xC74E`) `GainMap`s post-demosaic to a 3-channel linear RGB buffer.
pub fn apply_opcode_list3_linear_rgb(
    opcodes: &[DngGainMapOpcode],
    width: usize,
    height: usize,
    rgb_plane: &mut [[f32; 3]],
) {
    if opcodes.is_empty()
        || width == 0
        || height == 0
        || rgb_plane.len() < width.saturating_mul(height)
    {
        return;
    }
    let apply_row = |(row, slice): (usize, &mut [[f32; 3]])| {
        for gm in opcodes {
            let (rp, cp) = (gm.row_pitch.max(1), gm.col_pitch.max(1));
            if gm.map_planes == 0
                || row < gm.top
                || row >= gm.bottom.min(height)
                || !(row - gm.top).is_multiple_of(rp)
            {
                continue;
            }
            let (end_c, p_end) = (gm.right.min(width), (gm.plane + gm.planes).min(3));
            let mut col = gm.left;
            while col < end_c {
                for (ch, val) in slice[col].iter_mut().enumerate().take(p_end).skip(gm.plane) {
                    let mp = (ch - gm.plane).min(gm.map_planes - 1);
                    *val *= gm.sample_gain_for_plane(row, col, height, width, mp);
                }
                col = col.saturating_add(cp);
            }
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    rgb_plane[..width * height]
        .par_chunks_exact_mut(width)
        .enumerate()
        .for_each(apply_row);
    #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
    rgb_plane[..width * height]
        .chunks_exact_mut(width)
        .enumerate()
        .for_each(apply_row);
}

/// Applies `OpcodeList2` `GainMap`s onto black/white-bounded 16-bit Bayer CFA samples, indexing
/// `blacklevels`/`whitelevels` in exact spatial `2×2` mosaic order `[slot(0,0), slot(0,1), slot(1,0), slot(1,1)]`
/// and mapping multi-plane `GainMap` channels through `cfa`.
pub fn apply_extracted_gain_maps_to_samples(
    gain_maps: &[DngGainMapOpcode],
    width: usize,
    height: usize,
    cfa: BayerCfa,
    blacklevels: [u16; 4],
    whitelevels: [u16; 4],
    samples: &mut [u16],
) {
    if gain_maps.is_empty()
        || width == 0
        || height == 0
        || samples.len() < width.saturating_mul(height)
    {
        return;
    }
    let cell = cfa.cell();
    let blacks = blacklevels.map(f32::from);
    let whites: [u16; 4] =
        std::array::from_fn(|i| whitelevels[i].max(blacklevels[i].saturating_add(1)));
    for gm in gain_maps {
        if gm.plane != 0 || gm.planes == 0 || gm.map_planes == 0 {
            continue;
        }
        let (rp, cp) = (gm.row_pitch.max(1), gm.col_pitch.max(1));
        let (mut row, end_r, end_c) = (gm.top, gm.bottom.min(height), gm.right.min(width));
        while row < end_r {
            let mut col = gm.left;
            while col < end_c {
                let phase = ((row & 1) << 1) | (col & 1);
                let mp = cfa_gain_map_plane(gm, phase, Some(&cell));
                let gain = gm.sample_gain_for_plane(row, col, height, width, mp);
                let slot = &mut samples[row * width + col];
                let lin = blacks[phase] + (f32::from(*slot) - blacks[phase]).max(0.0) * gain;
                *slot = f32_to_u16_clamped(lin, whites[phase]);
                col = col.saturating_add(cp);
            }
            row = row.saturating_add(rp);
        }
    }
}

/// Result tuple returned by [`apply_trim_bounds_u16`], [`apply_trim_bounds_f32`], and
/// [`apply_trim_bounds_rgb_f32`]: `(trimmed_samples, new_width, new_height, crop_top, crop_left)`.
pub type TrimmedPlane<T> = (Vec<T>, usize, usize, usize, usize);

fn trim_plane_generic<T: Copy>(
    samples: &[T],
    (width, height): (usize, usize),
    op: &DngTrimBoundsOpcode,
) -> Option<TrimmedPlane<T>> {
    let total = width.checked_mul(height)?;
    if total == 0 || samples.len() < total {
        return None;
    }
    let (top, left, bottom, right) = op.clamped_bounds(height, width)?;
    let (new_w, new_h) = (right - left, bottom - top);
    let mut out = Vec::with_capacity(new_w.checked_mul(new_h)?);
    for row in top..bottom {
        let start = row * width + left;
        out.extend_from_slice(&samples[start..start + new_w]);
    }
    Some((out, new_w, new_h, top, left))
}

/// Executes `TrimBounds` (`ID = 6`) on a single-plane `u16` CFA buffer, returning
/// `(trimmed_samples, new_width, new_height, crop_top, crop_left)` or `None` if bounds are empty.
#[must_use]
pub fn apply_trim_bounds_u16(
    samples: &[u16],
    dims: (usize, usize),
    op: &DngTrimBoundsOpcode,
) -> Option<TrimmedPlane<u16>> {
    trim_plane_generic(samples, dims, op)
}

/// Executes `TrimBounds` (`ID = 6`) on a single-plane `f32` CFA buffer, returning
/// `(trimmed_samples, new_width, new_height, crop_top, crop_left)` or `None` if bounds are empty.
#[must_use]
pub fn apply_trim_bounds_f32(
    samples: &[f32],
    dims: (usize, usize),
    op: &DngTrimBoundsOpcode,
) -> Option<TrimmedPlane<f32>> {
    trim_plane_generic(samples, dims, op)
}

/// Executes `TrimBounds` (`ID = 6`) on a 3-channel linear `f32` RGB buffer, returning
/// `(trimmed_rgb, new_width, new_height, crop_top, crop_left)` or `None` if bounds are empty.
#[must_use]
pub fn apply_trim_bounds_rgb_f32(
    rgb: &[[f32; 3]],
    dims: (usize, usize),
    op: &DngTrimBoundsOpcode,
) -> Option<TrimmedPlane<[f32; 3]>> {
    trim_plane_generic(rgb, dims, op)
}
