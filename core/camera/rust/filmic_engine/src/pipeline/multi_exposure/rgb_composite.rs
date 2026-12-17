//! 8-bit `RgbBuffer` multi-exposure validation, registration, and blend accumulation helpers.

use std::borrow::Cow;

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

use super::{
    BorderCoveragePolicy, FrameAccumulationTarget, MultiExposureBlendMode, MultiExposureConfig,
    RGB_CHANNELS, RegistrationMode, blend_scalar_with_max, compute_frame_gains,
    normalize_accumulated_sample, sample_blend_weight,
};
use crate::{
    alignment::{AlignmentOffset, calculate_alignment},
    capture::{
        error::{CaptureError, CaptureErrorKind},
        image_ops::resize_rgb_buffer_to_match,
        transform::PixelSize,
    },
    pipeline::RgbBuffer,
};

fn validate_and_normalize_rgb_frames(
    frames: &[RgbBuffer],
) -> Result<Vec<Cow<'_, RgbBuffer>>, CaptureError> {
    if frames.is_empty() {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            "multi-exposure requires at least 1 RGB buffer",
        ));
    }
    for (idx, frame) in frames.iter().enumerate() {
        if frame.width == 0 || frame.height == 0 {
            return Err(CaptureError::new(
                CaptureErrorKind::InvalidInput,
                format!(
                    "frame {idx} has invalid dimensions {}x{}",
                    frame.width, frame.height
                ),
            ));
        }
        let expected_len = (frame.width as usize)
            .checked_mul(frame.height as usize)
            .and_then(|px| px.checked_mul(RGB_CHANNELS))
            .ok_or_else(|| {
                CaptureError::new(CaptureErrorKind::Develop, "RGB buffer size overflow")
            })?;
        if frame.pixels.len() != expected_len {
            return Err(CaptureError::new(
                CaptureErrorKind::InvalidInput,
                format!(
                    "frame {idx} pixels len {} != expected {expected_len}",
                    frame.pixels.len()
                ),
            ));
        }
    }
    let first = &frames[0];
    let target_size = PixelSize {
        width: first.width,
        height: first.height,
    };
    frames
        .iter()
        .enumerate()
        .map(|(idx, frame)| {
            if idx == 0 || (frame.width == first.width && frame.height == first.height) {
                Ok(Cow::Borrowed(frame))
            } else {
                resize_rgb_buffer_to_match(frame.clone(), target_size).map(Cow::Owned)
            }
        })
        .collect()
}

#[inline]
fn blend_rgb_scalar(
    current: f32,
    incoming: f32,
    is_first: bool,
    mode: MultiExposureBlendMode,
) -> f32 {
    blend_scalar_with_max(current, incoming, is_first, mode, 255.0)
}

#[expect(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "bounded sensor coordinates and checked shifts fit in isize/usize"
)]
fn accumulate_rgb_frames(
    frames: &[Cow<'_, RgbBuffer>],
    offsets: &[AlignmentOffset],
    gains: &[f32],
    target: &mut FrameAccumulationTarget<'_>,
) {
    let width = target.width;
    let height = target.height;
    let blend_mode = target.blend_mode;
    let row_stride = width * RGB_CHANNELS;
    for (f_idx, (frame, (offset, &gain))) in frames
        .iter()
        .zip(offsets.iter().zip(gains.iter()))
        .enumerate()
    {
        let is_first = f_idx == 0;
        let dx = offset.dx as isize;
        let dy = offset.dy as isize;

        let blend_row = |(y, (accum_row, cov_row)): (usize, (&mut [f32], &mut [f32]))| {
            let ty = (y as isize) + dy;
            if ty >= 0 && (ty as usize) < height {
                let src_row_start = (ty as usize) * row_stride;
                for (x, cov_cell) in cov_row
                    .as_chunks_mut::<RGB_CHANNELS>()
                    .0
                    .iter_mut()
                    .enumerate()
                {
                    let tx = (x as isize) + dx;
                    if tx >= 0 && (tx as usize) < width {
                        for (c, cov_c) in cov_cell.iter_mut().enumerate() {
                            let dst_idx = x * RGB_CHANNELS + c;
                            let src_idx = src_row_start + (tx as usize) * RGB_CHANNELS + c;
                            let sample = f32::from(frame.pixels[src_idx]) * gain;
                            let weight = sample_blend_weight(sample, 255.0, blend_mode);
                            accum_row[dst_idx] =
                                blend_rgb_scalar(accum_row[dst_idx], sample, is_first, blend_mode);
                            if is_first {
                                *cov_c = weight;
                            } else {
                                *cov_c += weight;
                            }
                        }
                    }
                }
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        target
            .accum
            .par_chunks_exact_mut(row_stride)
            .zip(target.coverage.par_chunks_exact_mut(row_stride))
            .enumerate()
            .for_each(blend_row);
        #[cfg(target_arch = "wasm32")]
        target
            .accum
            .chunks_exact_mut(row_stride)
            .zip(target.coverage.chunks_exact_mut(row_stride))
            .enumerate()
            .for_each(blend_row);
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "normalized pixel sums are clamped to [0.0, 255.0] before u8 cast"
)]
fn finalize_rgb_pixels(
    accum: &[f32],
    cov: &[f32],
    total_frames: usize,
    blend_mode: MultiExposureBlendMode,
    border_policy: BorderCoveragePolicy,
) -> Vec<u8> {
    let map_px = |(&val, &c): (&f32, &f32)| {
        normalize_accumulated_sample(val, c, total_frames, blend_mode, border_policy)
            .map_or(0, |norm| norm.clamp(0.0, 255.0).round() as u8)
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        accum.par_iter().zip(cov.par_iter()).map(map_px).collect()
    }
    #[cfg(target_arch = "wasm32")]
    {
        accum.iter().zip(cov.iter()).map(map_px).collect()
    }
}

/// Merges multiple [`RgbBuffer`] frames into a composite RGB buffer, resampling any
/// secondary frames whose dimensions differ to match frame 0.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] for an empty slice or malformed buffer length.
pub fn composite_rgb_buffers(
    frames: &[RgbBuffer],
    config: &MultiExposureConfig,
) -> Result<RgbBuffer, CaptureError> {
    let normalized = validate_and_normalize_rgb_frames(frames)?;
    let first = &frames[0];
    if normalized.len() == 1 {
        return Ok(first.clone());
    }

    let width = first.width as usize;
    let height = first.height as usize;
    let channel_count = width
        .checked_mul(height)
        .and_then(|px| px.checked_mul(RGB_CHANNELS))
        .ok_or_else(|| CaptureError::new(CaptureErrorKind::Develop, "RGB buffer size overflow"))?;

    let offsets: Vec<AlignmentOffset> = match config.registration {
        RegistrationMode::StandardRgb => normalized
            .iter()
            .map(|f| calculate_alignment(&first.pixels, &f.pixels, first.width, first.height))
            .collect(),
        _ => vec![AlignmentOffset { dx: 0, dy: 0 }; normalized.len()],
    };

    let total_frames = normalized.len();
    let gains = compute_frame_gains(total_frames, config);

    let mut accum = vec![0.0_f32; channel_count];
    let mut cov = vec![0.0_f32; channel_count];
    let mut target = FrameAccumulationTarget {
        width,
        height,
        blend_mode: config.blend_mode,
        accum: &mut accum,
        coverage: &mut cov,
    };

    accumulate_rgb_frames(&normalized, &offsets, &gains, &mut target);

    let pixels = finalize_rgb_pixels(
        &accum,
        &cov,
        total_frames,
        config.blend_mode,
        config.border_policy,
    );

    Ok(RgbBuffer {
        width: first.width,
        height: first.height,
        pixels,
    })
}
