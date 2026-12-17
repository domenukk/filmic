//! Unbounded scene-linear (`f32`) CFA resampling, 4-level pyramid homography + subpixel tile-flow
//! registration, and multi-exposure compositing helpers for calibrated [`RawMosaic`] frames
//! carrying [`SceneLinearRawPayload`].

use std::{borrow::Cow, sync::Arc};

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

use super::{
    BAYER_CELL_DIM, BorderCoveragePolicy, CELL_COORD_SCALE, MultiExposureBlendMode,
    MultiExposureConfig, PIXEL_CENTER_OFFSET, RegistrationMode, U16_MAX_F32, blend_scalar_with_max,
    compute_frame_gains, find_cfa_site_offset, normalize_accumulated_sample, sample_blend_weight,
};
use crate::{
    alignment::{
        BurstAlignmentWarp, CfaLumaPyramid, estimate_ransac_homography, refine_dense_tile_flow,
    },
    capture::transform::PixelSize,
    pipeline::{
        cfa::BayerCfa,
        negative::{
            RawMosaic, SceneLinearRawPayload, quantize_linear_cfa_f32_to_u16_simd,
            resample_same_color_cfa_subgrid,
        },
    },
};

const SCENE_LINEAR_UNIT_WHITE: f32 = 1.0;

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "sensor coordinates fit in f32/usize for phase-aware CFA bilinear resampling"
)]
pub(super) fn resample_scene_linear_payload_to_target(
    source: &RawMosaic,
    sl: &SceneLinearRawPayload,
    target_size: PixelSize,
    target_cfa: BayerCfa,
) -> Option<Arc<SceneLinearRawPayload>> {
    let src_w = source.size.width as usize;
    let src_h = source.size.height as usize;
    let dst_w = target_size.width as usize;
    let dst_h = target_size.height as usize;
    let dst_count = dst_w.saturating_mul(dst_h);
    if dst_count == 0
        || src_w < BAYER_CELL_DIM
        || src_h < BAYER_CELL_DIM
        || sl.cfa_f32.len() < src_w.saturating_mul(src_h)
    {
        return None;
    }

    let cells_x = src_w / BAYER_CELL_DIM;
    let cells_y = src_h / BAYER_CELL_DIM;
    let col_bound = (cells_x - 1) as f32;
    let row_bound = (cells_y - 1) as f32;
    let scale_x = (src_w as f32) / (dst_w as f32);
    let scale_y = (src_h as f32) / (dst_h as f32);
    let mut cfa_f32 = vec![0.0_f32; dst_count];

    let resample_row = |(ty, row): (usize, &mut [f32])| {
        let fy = ((ty as f32) + PIXEL_CENTER_OFFSET) * scale_y - PIXEL_CENTER_OFFSET;
        let row_u32 = ty as u32;
        let pref_y = row_u32 & 1;
        for (tx, dst_val) in row.iter_mut().enumerate() {
            let col_u32 = tx as u32;
            let target_color = target_cfa.color_at(row_u32, col_u32);
            let (ox, oy) = find_cfa_site_offset(source.cfa, target_color, col_u32 & 1, pref_y);
            let fx = ((tx as f32) + PIXEL_CENTER_OFFSET) * scale_x - PIXEL_CENTER_OFFSET;
            let gx = ((fx - (ox as f32)) * CELL_COORD_SCALE).clamp(0.0, col_bound);
            let gy = ((fy - (oy as f32)) * CELL_COORD_SCALE).clamp(0.0, row_bound);
            let bx0 = (gx.floor() as usize).min(cells_x - 1);
            let bx1 = (bx0 + 1).min(cells_x - 1);
            let by0 = (gy.floor() as usize).min(cells_y - 1);
            let by1 = (by0 + 1).min(cells_y - 1);
            let wx = (gx - (bx0 as f32)).clamp(0.0, 1.0);
            let wy = (gy - (by0 as f32)).clamp(0.0, 1.0);

            let row0 = (by0 * BAYER_CELL_DIM + oy) * src_w;
            let row1 = (by1 * BAYER_CELL_DIM + oy) * src_w;
            let col0 = bx0 * BAYER_CELL_DIM + ox;
            let col1 = bx1 * BAYER_CELL_DIM + ox;

            let s00 = sl.cfa_f32[row0 + col0];
            let s10 = sl.cfa_f32[row0 + col1];
            let s01 = sl.cfa_f32[row1 + col0];
            let s11 = sl.cfa_f32[row1 + col1];
            let top = s00 + (s10 - s00) * wx;
            let bot = s01 + (s11 - s01) * wx;
            *dst_val = top + (bot - top) * wy;
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    cfa_f32
        .par_chunks_exact_mut(dst_w)
        .enumerate()
        .for_each(resample_row);
    #[cfg(target_arch = "wasm32")]
    cfa_f32
        .chunks_exact_mut(dst_w)
        .enumerate()
        .for_each(resample_row);

    Some(Arc::new(SceneLinearRawPayload {
        cfa_f32,
        calibration: sl.calibration,
        opcode_list_3: Vec::new(),
    }))
}

fn extract_frame_scene_linear_cow(frame: &RawMosaic) -> Cow<'_, [f32]> {
    if let Some(ref sl) = frame.scene_linear {
        return Cow::Borrowed(&sl.cfa_f32);
    }
    let inv = 1.0 / U16_MAX_F32;
    Cow::Owned(frame.samples.iter().map(|&s| f32::from(s) * inv).collect())
}

struct WarpedBlendSlice<'a> {
    aligned: &'a [f32],
    valid: &'a [bool],
    gain: f32,
    is_first: bool,
    width: usize,
    blend_mode: MultiExposureBlendMode,
}

fn accumulate_warped_scene_linear_frame(
    src: &WarpedBlendSlice<'_>,
    accum: &mut [f32],
    coverage: &mut [f32],
) {
    let width = src.width;
    let blend_row = |(y, (accum_row, cov_row)): (usize, (&mut [f32], &mut [f32]))| {
        let row_off = y * width;
        for (x, cov_cell) in cov_row.iter_mut().enumerate() {
            if !src.valid[row_off + x] {
                continue;
            }
            let sample_scaled = src.aligned[row_off + x] * src.gain;
            let weight =
                sample_blend_weight(sample_scaled, SCENE_LINEAR_UNIT_WHITE, src.blend_mode);
            accum_row[x] = blend_scalar_with_max(
                accum_row[x],
                sample_scaled,
                src.is_first,
                src.blend_mode,
                SCENE_LINEAR_UNIT_WHITE,
            );
            if src.is_first {
                *cov_cell = weight;
            } else {
                *cov_cell += weight;
            }
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    accum
        .par_chunks_exact_mut(width)
        .zip(coverage.par_chunks_exact_mut(width))
        .enumerate()
        .for_each(blend_row);
    #[cfg(target_arch = "wasm32")]
    accum
        .chunks_exact_mut(width)
        .zip(coverage.chunks_exact_mut(width))
        .enumerate()
        .for_each(blend_row);
}

pub(super) fn try_composite_scene_linear_mosaics(
    normalized: &[Cow<'_, RawMosaic>],
    config: &MultiExposureConfig,
) -> Option<RawMosaic> {
    let first = normalized.first()?;
    let first_sl = first.scene_linear.as_ref()?;
    let width = first.size.width;
    let height = first.size.height;
    let w_usize = width as usize;
    let pixel_count = w_usize.checked_mul(height as usize)?;
    let total_frames = normalized.len();
    let gains = compute_frame_gains(total_frames, config);

    let align_bayer = config.registration == RegistrationMode::PhaseLockedBayer;
    let ref_pyr = align_bayer
        .then(|| CfaLumaPyramid::from_linear_cfa(&first_sl.cfa_f32, width, height))
        .flatten();

    let mut accum = vec![0.0_f32; pixel_count];
    let mut coverage = vec![0.0_f32; pixel_count];
    let mut all_identity = normalized.iter().all(|f| f.scene_linear.is_some());

    for (f_idx, (frame, &gain)) in normalized.iter().zip(&gains).enumerate() {
        let src_cfa = extract_frame_scene_linear_cow(frame);
        let warp = if f_idx == 0 || !align_bayer {
            BurstAlignmentWarp::identity(width, height)
        } else if let (Some(rp), Some(tp)) = (
            ref_pyr.as_ref(),
            CfaLumaPyramid::from_linear_cfa(&src_cfa, width, height).as_ref(),
        ) {
            let homography = estimate_ransac_homography(rp, tp);
            let tile_flow = refine_dense_tile_flow(rp, tp, &homography);
            BurstAlignmentWarp {
                homography,
                tile_flow,
            }
        } else {
            BurstAlignmentWarp::identity(width, height)
        };
        if !warp.is_identity() {
            all_identity = false;
        }
        let warped = resample_same_color_cfa_subgrid(&src_cfa, width, height, &warp);
        let slice_spec = WarpedBlendSlice {
            aligned: &warped.aligned,
            valid: &warped.valid,
            gain,
            is_first: f_idx == 0,
            width: w_usize,
            blend_mode: config.blend_mode,
        };
        accumulate_warped_scene_linear_frame(&slice_spec, &mut accum, &mut coverage);
    }

    let border_policy: BorderCoveragePolicy = config.border_policy;
    let normalize_px = |(&val, &cov): (&f32, &f32)| {
        normalize_accumulated_sample(val, cov, total_frames, config.blend_mode, border_policy)
            .unwrap_or(0.0)
    };
    #[cfg(not(target_arch = "wasm32"))]
    let cfa_f32: Vec<f32> = accum
        .par_iter()
        .zip(coverage.par_iter())
        .map(normalize_px)
        .collect();
    #[cfg(target_arch = "wasm32")]
    let cfa_f32: Vec<f32> = accum
        .iter()
        .zip(coverage.iter())
        .map(normalize_px)
        .collect();
    let samples =
        quantize_linear_cfa_f32_to_u16_simd(&cfa_f32, first_sl.calibration.baseline_exposure_gain);
    let opcode_list_3 = if all_identity {
        first_sl.opcode_list_3.clone()
    } else {
        Vec::new()
    };

    Some(RawMosaic {
        size: first.size,
        cfa: first.cfa,
        samples,
        dng_noise: first.dng_noise,
        scene_linear: Some(Arc::new(SceneLinearRawPayload {
            cfa_f32,
            calibration: first_sl.calibration,
            opcode_list_3,
        })),
    })
}
