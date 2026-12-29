//! Bayer-phase-preserving area box-averaged proxy decimation for exposure matching.

use crate::{
    capture::transform::{PixelRect, PixelSize, TiffOrientation},
    constants::RGB_CHANNELS,
    pipeline::negative::{RawMosaic, SceneLinearRawPayload},
};

/// Pixels per Bayer cell edge.
const CFA_CELL: usize = 2;

fn average_cfa_cell_block(
    mosaic: &RawMosaic,
    (width, total_px, has_u16): (usize, usize, bool),
    row_range: std::ops::Range<usize>,
    col_range: std::ops::Range<usize>,
) -> ([u16; 4], [f32; 4]) {
    let mut phase_sums = [0_u64; 4];
    let mut lin_sums = [0.0_f32; 4];
    let sl_cfa = mosaic
        .scene_linear
        .as_deref()
        .filter(|sl| sl.cfa_f32.len() >= total_px)
        .map(|sl| sl.cfa_f32.as_slice());
    let u16_slice = has_u16.then_some(mosaic.samples.as_slice());
    let rows_n = row_range.end.saturating_sub(row_range.start) as u64;
    let cols_n = col_range.end.saturating_sub(col_range.start) as u64;
    let cell_count = rows_n.saturating_mul(cols_n);
    if let Some(samples) = u16_slice {
        for src_cell_row in row_range.clone() {
            let r0 = (src_cell_row * CFA_CELL) * width;
            let r1 = r0 + width;
            for src_cell_col in col_range.clone() {
                let c0 = src_cell_col * CFA_CELL;
                phase_sums[0] += u64::from(samples[r0 + c0]);
                phase_sums[1] += u64::from(samples[r0 + c0 + 1]);
                phase_sums[2] += u64::from(samples[r1 + c0]);
                phase_sums[3] += u64::from(samples[r1 + c0 + 1]);
            }
        }
    }
    if let Some(cfa) = sl_cfa {
        for src_cell_row in row_range {
            let r0 = (src_cell_row * CFA_CELL) * width;
            let r1 = r0 + width;
            for src_cell_col in col_range.clone() {
                let c0 = src_cell_col * CFA_CELL;
                lin_sums[0] += cfa[r0 + c0];
                lin_sums[1] += cfa[r0 + c0 + 1];
                lin_sums[2] += cfa[r1 + c0];
                lin_sums[3] += cfa[r1 + c0 + 1];
            }
        }
    }
    let denom = cell_count.max(1);
    let half = denom / 2;
    let phase_u16 = if has_u16 {
        phase_sums.map(|s| u16::try_from((s + half) / denom).unwrap_or(u16::MAX))
    } else {
        [0_u16; 4]
    };
    let denom_u16 = u16::try_from(denom).unwrap_or(u16::MAX).max(1);
    let inv_c = 1.0_f32 / f32::from(denom_u16);
    let linear_f32 = lin_sums.map(|s| s * inv_c);
    (phase_u16, linear_f32)
}

fn fill_decimated_cfa_buffers(
    mosaic: &RawMosaic,
    (width, total_px, has_u16): (usize, usize, bool),
    (cells_w, cells_h): (usize, usize),
    (out_cells_w, out_cells_h): (usize, usize),
    samples: &mut [u16],
    lin_cfa: &mut Option<Vec<f32>>,
) {
    let out_w = out_cells_w * CFA_CELL;
    let cell_pair_stride = out_w * CFA_CELL;
    let compute_cell_row = |out_cell_row: usize,
                            u16_pair_opt: Option<&mut [u16]>,
                            lin_pair_opt: Option<&mut [f32]>| {
        let r_start = (out_cell_row * cells_h) / out_cells_h;
        let r_end = (((out_cell_row + 1) * cells_h) / out_cells_h)
            .max(r_start + 1)
            .min(cells_h);
        let mut u16_rows = u16_pair_opt.map(|s| s.split_at_mut(out_w));
        let mut lin_rows = lin_pair_opt.map(|s| s.split_at_mut(out_w));
        for out_cell_col in 0..out_cells_w {
            let c_start = (out_cell_col * cells_w) / out_cells_w;
            let c_end = (((out_cell_col + 1) * cells_w) / out_cells_w)
                .max(c_start + 1)
                .min(cells_w);
            let (phase_u16, linear_f32) = average_cfa_cell_block(
                mosaic,
                (width, total_px, has_u16),
                r_start..r_end,
                c_start..c_end,
            );
            let dst_col = out_cell_col * CFA_CELL;
            if let Some((ref mut r0, ref mut r1)) = u16_rows {
                r0[dst_col] = phase_u16[0];
                r0[dst_col + 1] = phase_u16[1];
                r1[dst_col] = phase_u16[2];
                r1[dst_col + 1] = phase_u16[3];
            }
            if let Some((ref mut r0, ref mut r1)) = lin_rows {
                r0[dst_col] = linear_f32[0];
                r0[dst_col + 1] = linear_f32[1];
                r1[dst_col] = linear_f32[2];
                r1[dst_col + 1] = linear_f32[3];
            }
        }
    };

    #[cfg(not(target_arch = "wasm32"))]
    if total_px >= crate::cpu_reference::MIN_CPU_PARALLEL_PIXELS {
        use rayon::prelude::*;
        match (has_u16, lin_cfa.as_mut()) {
            (true, Some(out_lin)) => {
                samples
                    .par_chunks_exact_mut(cell_pair_stride)
                    .zip(out_lin.par_chunks_exact_mut(cell_pair_stride))
                    .enumerate()
                    .for_each(|(row, (u16_p, lin_p))| {
                        compute_cell_row(row, Some(u16_p), Some(lin_p));
                    });
            }
            (true, None) => {
                samples
                    .par_chunks_exact_mut(cell_pair_stride)
                    .enumerate()
                    .for_each(|(row, u16_p)| compute_cell_row(row, Some(u16_p), None));
            }
            (false, Some(out_lin)) => {
                out_lin
                    .par_chunks_exact_mut(cell_pair_stride)
                    .enumerate()
                    .for_each(|(row, lin_p)| compute_cell_row(row, None, Some(lin_p)));
            }
            (false, None) => {}
        }
        return;
    }
    for out_cell_row in 0..out_cells_h {
        let off = out_cell_row * cell_pair_stride;
        let u16_p = has_u16.then(|| &mut samples[off..off + cell_pair_stride]);
        let lin_p = lin_cfa
            .as_mut()
            .map(|v| &mut v[off..off + cell_pair_stride]);
        compute_cell_row(out_cell_row, u16_p, lin_p);
    }
}

/// Bayer-phase-preserving area box-averaged proxy: partitions the sensor's `2×2` CFA superpixel
/// grid into proportional blocks so the long edge is at most `long_edge_px`, averaging each of the
/// four `(dy, dx)` Bayer phases across every covered source superpixel.
///
/// Eliminates nearest-neighbor point-sampling aliasing so high-frequency moiré, fine checkerboards,
/// and sub-stride specular glints cannot bias [`super::solve_preview_exposure_match`]. Returns
/// `None` for mosaics smaller than one `2×2` CFA cell.
#[must_use]
pub fn decimated_proxy(mosaic: &RawMosaic, long_edge_px: usize) -> Option<RawMosaic> {
    decimated_proxy_inner(mosaic, long_edge_px, false)
}

/// Decimated proxy tailored for [`super::solve_preview_tone_match`]: skips redundant 16-bit
/// `samples` box-averaging when `scene_linear` `cfa_f32` already covers the sensor frame and
/// the proxy is large enough (`>= 4×4`) for direct scene-linear RCD demosaic.
#[must_use]
pub(super) fn decimated_proxy_for_tone_match(
    mosaic: &RawMosaic,
    long_edge_px: usize,
) -> Option<RawMosaic> {
    decimated_proxy_inner(mosaic, long_edge_px, true)
}

fn decimated_proxy_inner(
    mosaic: &RawMosaic,
    long_edge_px: usize,
    prefer_scene_linear_only: bool,
) -> Option<RawMosaic> {
    const MIN_SCENE_LINEAR_DEMOSAIC_DIM: u32 = 4;
    let (Ok(width), Ok(height)) = (
        usize::try_from(mosaic.size.width),
        usize::try_from(mosaic.size.height),
    ) else {
        return None;
    };
    let total_px = width.checked_mul(height)?;
    let raw_has_u16 = mosaic.samples.len() >= total_px;
    let has_lin = mosaic
        .scene_linear
        .as_ref()
        .is_some_and(|sl| sl.cfa_f32.len() >= total_px);
    if !raw_has_u16 && !has_lin {
        return None;
    }
    let (cells_w, cells_h) = (width / CFA_CELL, height / CFA_CELL);
    if cells_w == 0 || cells_h == 0 {
        return None;
    }
    let target_cells = (long_edge_px / CFA_CELL).max(1);
    let max_cells = cells_w.max(cells_h);
    let (out_cells_w, out_cells_h) = if max_cells <= target_cells {
        (cells_w, cells_h)
    } else {
        (
            cells_w
                .saturating_mul(target_cells)
                .checked_div(max_cells)?
                .max(1),
            cells_h
                .saturating_mul(target_cells)
                .checked_div(max_cells)?
                .max(1),
        )
    };
    let (out_w, out_h) = (out_cells_w * CFA_CELL, out_cells_h * CFA_CELL);
    let (Ok(out_width), Ok(out_height)) = (u32::try_from(out_w), u32::try_from(out_h)) else {
        return None;
    };
    let skip_u16 = prefer_scene_linear_only
        && has_lin
        && out_width >= MIN_SCENE_LINEAR_DEMOSAIC_DIM
        && out_height >= MIN_SCENE_LINEAR_DEMOSAIC_DIM;
    let has_u16 = raw_has_u16 && !skip_u16;
    let mut samples = if has_u16 {
        vec![0_u16; out_w * out_h]
    } else {
        Vec::new()
    };
    let mut lin_cfa = has_lin.then(|| vec![0.0_f32; out_w * out_h]);
    fill_decimated_cfa_buffers(
        mosaic,
        (width, total_px, has_u16),
        (cells_w, cells_h),
        (out_cells_w, out_cells_h),
        &mut samples,
        &mut lin_cfa,
    );
    let scene_linear = match (lin_cfa, mosaic.scene_linear.as_ref()) {
        (Some(cfa_f32), Some(sl)) => {
            let proxy_sl = std::sync::Arc::new(SceneLinearRawPayload {
                cfa_f32,
                calibration: sl.calibration,
                opcode_list_3: Vec::new(),
            });
            // `FixVignetteRadial` / `WarpRectilinear` use normalized coordinates, so the proxy
            // must carry them: without the corner gain (e.g. mobile camera DNGs) it develops darker
            // than the full frame and the solve over-brightens the capture.
            crate::pipeline::negative::clone_oriented_post_demosaic_lens_opcodes(
                sl,
                &proxy_sl,
                TiffOrientation::TopLeft,
            );
            Some(proxy_sl)
        }
        _ => None,
    };
    Some(RawMosaic {
        size: PixelSize {
            width: out_width,
            height: out_height,
        },
        cfa: mosaic.cfa,
        samples,
        dng_noise: mosaic.dng_noise,
        scene_linear,
    })
}

fn partition_edge(index: usize, extent: usize, out_extent: usize) -> usize {
    let idx = u64::try_from(index).unwrap_or(u64::MAX);
    let ext = u64::try_from(extent).unwrap_or(u64::MAX);
    let out_ext = u64::try_from(out_extent).unwrap_or(1).max(1);
    let edge = idx.saturating_mul(ext) / out_ext;
    usize::try_from(edge).unwrap_or(extent)
}

fn partition_span(
    origin: usize,
    index: usize,
    extent: usize,
    out_extent: usize,
) -> std::ops::Range<usize> {
    let start = partition_edge(index, extent, out_extent);
    let end = partition_edge(index + 1, extent, out_extent)
        .max(start + 1)
        .min(extent);
    (origin + start)..(origin + end)
}

fn average_rgb_block(
    plane: &[[f32; RGB_CHANNELS]],
    stride: usize,
    row_range: std::ops::Range<usize>,
    col_range: std::ops::Range<usize>,
) -> [f32; RGB_CHANNELS] {
    let mut sum = [0.0_f64; RGB_CHANNELS];
    let mut valid_px = 0.0_f64;
    for row in row_range {
        let base = row * stride;
        for &px in &plane[base + col_range.start..base + col_range.end] {
            if px[0].is_finite() && px[1].is_finite() && px[2].is_finite() {
                sum[0] += f64::from(px[0]);
                sum[1] += f64::from(px[1]);
                sum[2] += f64::from(px[2]);
                valid_px += 1.0_f64;
            }
        }
    }
    if valid_px == 0.0_f64 {
        return [0.0; RGB_CHANNELS];
    }
    let inv = 1.0_f64 / valid_px;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "mean of finite f32 scene-linear samples is clamped into f32 range"
    )]
    let out = [
        (sum[0] * inv).clamp(f64::from(f32::MIN), f64::from(f32::MAX)) as f32,
        (sum[1] * inv).clamp(f64::from(f32::MIN), f64::from(f32::MAX)) as f32,
        (sum[2] * inv).clamp(f64::from(f32::MIN), f64::from(f32::MAX)) as f32,
    ];
    out
}

/// Zero-clone area box-averaged proxy over `crop` of a 3-channel scene-linear `Rec.2020` float
/// plane (`cpp == 3` `LinearRaw` `ProRAW` / `ExpertRAW` / `X-Trans`), capping the long edge at
/// `long_edge_px`.
///
/// Averaging `crop` directly keeps full proxy resolution under digital zoom while allocating at
/// most `long_edge_px² × 12` bytes (`<= 768 KiB` at `256 px`) instead of cloning 48 MP planes.
/// Returns `None` when `plane`, `size`, or `crop` is empty or out of bounds.
#[must_use]
pub fn decimated_linear_raw_proxy_plane(
    plane: &[[f32; RGB_CHANNELS]],
    size: PixelSize,
    crop: PixelRect,
    long_edge_px: usize,
) -> Option<(Vec<[f32; RGB_CHANNELS]>, PixelSize)> {
    let (Ok(src_w), Ok(src_h)) = (usize::try_from(size.width), usize::try_from(size.height)) else {
        return None;
    };
    let total_px = src_w.checked_mul(src_h)?;
    if total_px == 0 || plane.len() < total_px {
        return None;
    }
    let (Ok(crop_x), Ok(crop_y), Ok(crop_w), Ok(crop_h)) = (
        usize::try_from(crop.x),
        usize::try_from(crop.y),
        usize::try_from(crop.width),
        usize::try_from(crop.height),
    ) else {
        return None;
    };
    if crop_w == 0
        || crop_h == 0
        || crop_x.checked_add(crop_w)? > src_w
        || crop_y.checked_add(crop_h)? > src_h
    {
        return None;
    }
    let target_long = long_edge_px.max(1);
    let max_dim = crop_w.max(crop_h);
    let (out_w, out_h) = if max_dim <= target_long {
        (crop_w, crop_h)
    } else {
        (
            partition_edge(crop_w, target_long, max_dim).max(1),
            partition_edge(crop_h, target_long, max_dim).max(1),
        )
    };
    let (Ok(out_width), Ok(out_height)) = (u32::try_from(out_w), u32::try_from(out_h)) else {
        return None;
    };
    let mut out = vec![[0.0_f32; RGB_CHANNELS]; out_w.checked_mul(out_h)?];
    let fill_row = |out_row: usize, dst_row: &mut [[f32; RGB_CHANNELS]]| {
        let row_span = partition_span(crop_y, out_row, crop_h, out_h);
        for (out_col, dst_px) in dst_row.iter_mut().enumerate() {
            let col_span = partition_span(crop_x, out_col, crop_w, out_w);
            *dst_px = average_rgb_block(plane, src_w, row_span.clone(), col_span);
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        let region_pixels = crop_w.saturating_mul(crop_h);
        if region_pixels >= crate::cpu_reference::MIN_CPU_PARALLEL_PIXELS {
            use rayon::prelude::*;
            out.par_chunks_exact_mut(out_w)
                .enumerate()
                .for_each(|(row, dst_row)| fill_row(row, dst_row));
            return Some((
                out,
                PixelSize {
                    width: out_width,
                    height: out_height,
                },
            ));
        }
    }
    for (row, dst_row) in out.chunks_exact_mut(out_w).enumerate() {
        fill_row(row, dst_row);
    }
    Some((
        out,
        PixelSize {
            width: out_width,
            height: out_height,
        },
    ))
}
