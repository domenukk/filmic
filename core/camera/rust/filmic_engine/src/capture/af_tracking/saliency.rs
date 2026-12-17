//! GPU/CPU saliency grid evaluation, BMP/RGB pixel sampling, and coarse portrait/object patch
//! scoring for autofocus subject tracking (`S5`).

use super::{
    AfTrackingRequest, DEFAULT_OBJECT_BOX_NORM, FACE_GRID_COLS, FACE_GRID_ROWS,
    FOREGROUND_OBJECT_CORE_EDGE_MIN, MAX_OBJECT_TRACK_CONFIDENCE, MAX_TRACKED_BOX_NORM,
    MIN_FRAME_DIMENSION, MIN_OBJECT_BOX_SCALE_RATIO, MIN_OBJECT_TRACK_CONFIDENCE,
    MIN_TRACKED_BOX_NORM, OBJECT_COLOR_DIST_GAIN, OBJECT_COLOR_SIM_MIN,
    OBJECT_CONFIDENCE_WEIGHT_GAIN, OBJECT_INNER_CORE_RADIUS_NORM, OBJECT_RADIAL_FALLOFF_GAIN,
    OBJECT_RADIAL_FALLOFF_MIN, OBJECT_SEARCH_RADIUS_NORM, OBJECT_SEARCH_STEPS, RawBox,
    SPREAD_SCALE_FACTOR, WEIGHT_EPSILON, weighted_spatial_std_devs,
};
use crate::{
    constants::{RGB_CHANNELS, U8_MAX_F32},
    gpu_frame_transform::{AF_FACE_GRID_CELLS, AF_OBJECT_SEARCH_CELLS, AfSaliencyGridOutput},
};

const BMP_HEADER_LEN: usize = 54;

/// Evaluates the `16 × 12` portrait face saliency grid and `13 × 13` object patch on the GPU
/// when a hardware compute device is active, falling back to the CPU reference implementation.
#[must_use]
pub fn evaluate_af_saliency_grid(
    rgb_bytes: &[u8],
    request: &AfTrackingRequest,
) -> AfSaliencyGridOutput {
    let (ref_pt, anchor_pt) = resolve_object_search_ref_and_anchor(request);
    let is_bmp = is_bmp_24bit(rgb_bytes, request.width as usize, request.height as usize);
    if !is_bmp
        && let Some((pipeline, _)) = crate::pipeline::grading::try_get_compute_pipeline()
        && crate::pipeline::grading::is_hardware_gpu_device(pipeline.device())
    {
        match pipeline.gpu_evaluate_af_saliency_grid(
            rgb_bytes,
            request.width,
            request.height,
            ref_pt,
            anchor_pt,
        ) {
            Ok(grid) => return grid,
            Err(err) => {
                log::debug!("GPU AF saliency grid fallback to CPU reference: {err}");
            }
        }
    }
    cpu_evaluate_af_saliency_grid(rgb_bytes, request)
}

/// Pure-Rust CPU reference evaluator for [`AfSaliencyGridOutput`], matching `OP_AF_SALIENCY_GRID`
/// in `src/shaders/frame_transform.tmpl.wgsl`.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded 16x12 and 13x13 AF saliency grid coordinates fit in usize and f32"
)]
pub fn cpu_evaluate_af_saliency_grid(
    rgb_bytes: &[u8],
    request: &AfTrackingRequest,
) -> AfSaliencyGridOutput {
    let mut out = AfSaliencyGridOutput {
        face_cells: [[0.0; 2]; AF_FACE_GRID_CELLS],
        object_cells: [[0.0; 2]; AF_OBJECT_SEARCH_CELLS],
    };
    if !has_valid_rgb_frame(rgb_bytes, request.width, request.height) {
        return out;
    }
    let w_px = request.width as usize;
    let h_px = request.height as usize;

    for gy in 0..FACE_GRID_ROWS {
        let ny = (gy as f32 + 0.5) / FACE_GRID_ROWS as f32;
        let py = ((ny * h_px as f32) as usize).clamp(1, h_px - 2);
        for gx in 0..FACE_GRID_COLS {
            let nx = (gx as f32 + 0.5) / FACE_GRID_COLS as f32;
            let px = ((nx * w_px as f32) as usize).clamp(1, w_px - 2);
            let skin = skin_portrait_likelihood(rgb_bytes, w_px, px, py);
            let edge = local_sobel_gradient(rgb_bytes, w_px, px, py);
            let base_score = skin * (0.55 + 0.45 * edge);
            out.face_cells[gy * FACE_GRID_COLS + gx] = [base_score, edge];
        }
    }

    let ((ref_x, ref_y), (anchor_x, anchor_y)) = resolve_object_search_ref_and_anchor(request);
    let target_rgb = sample_rgb_normalized(rgb_bytes, w_px, h_px, anchor_x, anchor_y);
    for sy in 0..OBJECT_SEARCH_STEPS {
        let ty = (sy as f32 / (OBJECT_SEARCH_STEPS - 1) as f32) * 2.0 - 1.0;
        let ny = (ref_y + ty * OBJECT_SEARCH_RADIUS_NORM).clamp(0.04, 0.96);
        let py = ((ny * h_px as f32) as usize).clamp(1, h_px - 2);
        for sx in 0..OBJECT_SEARCH_STEPS {
            let tx = (sx as f32 / (OBJECT_SEARCH_STEPS - 1) as f32) * 2.0 - 1.0;
            let nx = (ref_x + tx * OBJECT_SEARCH_RADIUS_NORM).clamp(0.04, 0.96);
            let px = ((nx * w_px as f32) as usize).clamp(1, w_px - 2);
            let cand_rgb = sample_rgb_at(rgb_bytes, w_px, px, py);
            let color_dist = ((cand_rgb[0] - target_rgb[0]).powi(2)
                + (cand_rgb[1] - target_rgb[1]).powi(2)
                + (cand_rgb[2] - target_rgb[2]).powi(2))
            .sqrt();
            let color_sim =
                (1.0 - color_dist * OBJECT_COLOR_DIST_GAIN).clamp(OBJECT_COLOR_SIM_MIN, 1.0);
            let edge = local_sobel_gradient(rgb_bytes, w_px, px, py);
            let spatial_prior = (1.0 - OBJECT_RADIAL_FALLOFF_GAIN * tx.hypot(ty))
                .clamp(OBJECT_RADIAL_FALLOFF_MIN, 1.0);
            let weight = (0.30 + 0.70 * edge) * color_sim * spatial_prior;
            out.object_cells[sy * OBJECT_SEARCH_STEPS + sx] = [weight, edge];
        }
    }
    out
}

pub(super) fn resolve_object_search_ref_and_anchor(
    request: &AfTrackingRequest,
) -> ((f32, f32), (f32, f32)) {
    let resolve_axis = |prev: f32, anchor: f32| -> (f32, f32) {
        let clamped_anchor = anchor.clamp(0.05, 0.95);
        let ref_coord = if request.has_previous_track {
            prev.clamp(0.05, 0.95)
        } else if request.has_anchor_point {
            clamped_anchor
        } else {
            0.5
        };
        let anchor_coord = if request.has_anchor_point {
            clamped_anchor
        } else {
            ref_coord
        };
        (ref_coord, anchor_coord)
    };
    let (ref_x, anchor_x) = resolve_axis(request.prev_center_x_norm, request.anchor_x_norm);
    let (ref_y, anchor_y) = resolve_axis(request.prev_center_y_norm, request.anchor_y_norm);
    ((ref_x, ref_y), (anchor_x, anchor_y))
}

#[expect(
    clippy::cast_precision_loss,
    reason = "bounded 13x13 object search window coordinates fit in f32"
)]
pub(super) fn track_rgb_object_patch_with_grid(
    rgb_bytes: &[u8],
    request: &AfTrackingRequest,
    saliency_grid: Option<&AfSaliencyGridOutput>,
) -> Option<RawBox> {
    let ((ref_x, ref_y), _) = resolve_object_search_ref_and_anchor(request);

    if !has_valid_rgb_frame(rgb_bytes, request.width, request.height) {
        return Some(RawBox {
            cx: ref_x,
            cy: ref_y,
            w: DEFAULT_OBJECT_BOX_NORM,
            h: DEFAULT_OBJECT_BOX_NORM,
            confidence: 0.70,
            core_edge: FOREGROUND_OBJECT_CORE_EDGE_MIN,
        });
    }
    let grid = saliency_grid?;

    let mut weight_sum = 0.0_f32;
    let mut weighted_x = 0.0_f32;
    let mut weighted_y = 0.0_f32;
    let mut core_edge_sum = 0.0_f32;
    let mut core_weight_sum = 0.0_f32;
    let mut samples = [(0.0_f32, 0.0_f32, 0.0_f32); OBJECT_SEARCH_STEPS * OBJECT_SEARCH_STEPS];

    for sy in 0..OBJECT_SEARCH_STEPS {
        let ty = (sy as f32 / (OBJECT_SEARCH_STEPS - 1) as f32) * 2.0 - 1.0;
        let ny = (ref_y + ty * OBJECT_SEARCH_RADIUS_NORM).clamp(0.04, 0.96);
        for sx in 0..OBJECT_SEARCH_STEPS {
            let tx = (sx as f32 / (OBJECT_SEARCH_STEPS - 1) as f32) * 2.0 - 1.0;
            let nx = (ref_x + tx * OBJECT_SEARCH_RADIUS_NORM).clamp(0.04, 0.96);
            let idx = sy * OBJECT_SEARCH_STEPS + sx;
            let [weight, edge] = grid.object_cells[idx];
            samples[idx] = (nx, ny, weight);
            weight_sum += weight;
            weighted_x += nx * weight;
            weighted_y += ny * weight;
            if tx.hypot(ty) <= OBJECT_INNER_CORE_RADIUS_NORM {
                core_edge_sum += edge * weight;
                core_weight_sum += weight;
            }
        }
    }

    if weight_sum <= WEIGHT_EPSILON {
        return None;
    }
    let cx = (weighted_x / weight_sum).clamp(0.06, 0.94);
    let cy = (weighted_y / weight_sum).clamp(0.06, 0.94);
    let (std_x, std_y) = weighted_spatial_std_devs(&samples, (cx, cy), weight_sum, 0.0);
    let box_w = (std_x * SPREAD_SCALE_FACTOR)
        .max(DEFAULT_OBJECT_BOX_NORM * MIN_OBJECT_BOX_SCALE_RATIO)
        .clamp(MIN_TRACKED_BOX_NORM, MAX_TRACKED_BOX_NORM);
    let box_h = (std_y * SPREAD_SCALE_FACTOR)
        .max(DEFAULT_OBJECT_BOX_NORM * MIN_OBJECT_BOX_SCALE_RATIO)
        .clamp(MIN_TRACKED_BOX_NORM, MAX_TRACKED_BOX_NORM);
    let mean_weight = weight_sum / (OBJECT_SEARCH_STEPS * OBJECT_SEARCH_STEPS) as f32;
    let confidence = (mean_weight * OBJECT_CONFIDENCE_WEIGHT_GAIN)
        .clamp(MIN_OBJECT_TRACK_CONFIDENCE, MAX_OBJECT_TRACK_CONFIDENCE);
    let core_edge = if core_weight_sum > WEIGHT_EPSILON {
        (core_edge_sum / core_weight_sum).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Some(RawBox {
        cx,
        cy,
        w: box_w,
        h: box_h,
        confidence,
        core_edge,
    })
}

pub(super) fn bmp_24bit_row_stride_if_header(bytes: &[u8], width: usize) -> Option<usize> {
    if bytes.len() < BMP_HEADER_LEN || bytes[0] != b'B' || bytes[1] != b'M' {
        return None;
    }
    Some((width.saturating_mul(RGB_CHANNELS) + 3) & !3)
}

pub(super) fn is_bmp_24bit(bytes: &[u8], width: usize, height: usize) -> bool {
    let Some(row_stride) = bmp_24bit_row_stride_if_header(bytes, width) else {
        return false;
    };
    let required = BMP_HEADER_LEN.saturating_add(row_stride.saturating_mul(height));
    bytes.len() >= required
}

pub(super) fn has_valid_rgb_frame(rgb_bytes: &[u8], width: u32, height: u32) -> bool {
    if width < MIN_FRAME_DIMENSION || height < MIN_FRAME_DIMENSION {
        return false;
    }
    let w = width as usize;
    let h = height as usize;
    if is_bmp_24bit(rgb_bytes, w, h) {
        return true;
    }
    let required = w.saturating_mul(h).saturating_mul(RGB_CHANNELS);
    rgb_bytes.len() >= required
}

pub(super) fn sample_rgb_at(rgb_bytes: &[u8], width: usize, px: usize, py: usize) -> [f32; 3] {
    if let Some(row_stride) = bmp_24bit_row_stride_if_header(rgb_bytes, width) {
        let idx = BMP_HEADER_LEN + py * row_stride + px * RGB_CHANNELS;
        if idx + 2 < rgb_bytes.len() {
            return [rgb_bytes[idx + 2], rgb_bytes[idx + 1], rgb_bytes[idx]]
                .map(|b| f32::from(b) / U8_MAX_F32);
        }
    }
    let idx = (py * width + px) * RGB_CHANNELS;
    [rgb_bytes[idx], rgb_bytes[idx + 1], rgb_bytes[idx + 2]].map(|b| f32::from(b) / U8_MAX_F32)
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 1.0] normalized coordinates map safely into pixel bounds"
)]
pub(super) fn sample_rgb_normalized(
    rgb_bytes: &[u8],
    width: usize,
    height: usize,
    x_norm: f32,
    y_norm: f32,
) -> [f32; 3] {
    let px = ((x_norm.clamp(0.0, 1.0) * (width - 1) as f32).round() as usize).min(width - 1);
    let py = ((y_norm.clamp(0.0, 1.0) * (height - 1) as f32).round() as usize).min(height - 1);
    sample_rgb_at(rgb_bytes, width, px, py)
}

pub(super) fn luma_at(rgb_bytes: &[u8], width: usize, px: usize, py: usize) -> f32 {
    let [r, g, b] = sample_rgb_at(rgb_bytes, width, px, py);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

pub(super) fn local_sobel_gradient(rgb_bytes: &[u8], width: usize, px: usize, py: usize) -> f32 {
    let gx = luma_at(rgb_bytes, width, px + 1, py) - luma_at(rgb_bytes, width, px - 1, py);
    let gy = luma_at(rgb_bytes, width, px, py + 1) - luma_at(rgb_bytes, width, px, py - 1);
    (gx.hypot(gy) * 2.2).clamp(0.0, 1.0)
}

fn skin_portrait_likelihood(rgb_bytes: &[u8], width: usize, px: usize, py: usize) -> f32 {
    let [r, g, b] = sample_rgb_at(rgb_bytes, width, px, py);
    let luma = 0.299 * r + 0.587 * g + 0.114 * b;
    if !(0.12..=0.94).contains(&luma) {
        return 0.0;
    }
    let cb = 128.0 - 43.0 * r - 84.7 * g + 127.7 * b;
    let cr = 128.0 + 127.7 * r - 106.9 * g - 20.8 * b;
    let blue_chroma_delta = ((cb - 108.0).abs() / 28.0).clamp(0.0, 2.0);
    let red_chroma_delta = ((cr - 152.0).abs() / 26.0).clamp(0.0, 2.0);
    let warmth_bonus = if r > g && g >= b * 0.85 { 1.0 } else { 0.45 };
    ((1.0 - f32::midpoint(blue_chroma_delta, red_chroma_delta)).clamp(0.0, 1.0) * warmth_bonus)
        .clamp(0.0, 1.0)
}
