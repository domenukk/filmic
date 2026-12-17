//! High-precision multi-exposure composite engine for 16-bit Bayer RAW and RGB negatives.
//!
//! Provides mathematically exact scene-linear blending, phase-locked Bayer alignment,
//! exposure compensation auto-gain, and per-pixel coverage normalization.

use std::borrow::Cow;

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

mod rgb_composite;
mod scene_linear_blend;

pub use self::rgb_composite::composite_rgb_buffers;
#[cfg(test)]
use super::RgbBuffer;
use super::{
    cfa::{BayerCfa, CfaColor},
    negative::RawMosaic,
};
use crate::{
    alignment::{AlignmentOffset, calculate_bayer_alignment},
    capture::{
        error::{CaptureError, CaptureErrorKind},
        transform::PixelSize,
    },
};

/// Bytes per 16-bit integer sample.
const BYTES_PER_U16: usize = 2;
/// Bayer cell dimension (2x2).
const BAYER_CELL_DIM: usize = 2;
/// Half-pixel center offset for bilinear coordinate mapping.
const PIXEL_CENTER_OFFSET: f32 = 0.5;
/// Scale factor from pixel coordinates to 2x2 Bayer cell coordinates.
const CELL_COORD_SCALE: f32 = 0.5;

/// Maximum 16-bit sample value in scene-linear space.
pub const U16_MAX_F32: f32 = 65535.0;
/// Default Gaussian hat standard deviation for photometric weighting.
const PHOTOMETRIC_SIGMA_SQ_2: f32 = 2.0 * 0.2 * 0.2;
/// Minimum weight epsilon to prevent division by zero in photometric blend.
const WEIGHT_EPSILON: f32 = 1e-6;
/// RGB bytes per pixel.
const RGB_CHANNELS: usize = 3;

/// Mathematical blend operators for multi-exposure composites.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MultiExposureBlendMode {
    /// Linear photon summation (A + B). Classic analog film double exposure.
    #[default]
    Additive,
    /// Equal energy distribution ((A + B) / N). Prevents highlight blowout.
    Average,
    /// Minimum sample selection (min(A, B)). Preserves dense shadows and silhouettes.
    Darken,
    /// Maximum sample selection (max(A, B)). Preserves specular highlights and light trails.
    Lighten,
    /// Inverted multiplication (1 - (1-A)(1-B)). Preserves delicate midtones.
    Screen,
    /// Subtractive light attenuation ((A * B) / 65535).
    Multiply,
    /// Radiance-weighted irradiance estimation using Gaussian confidence hat weighting.
    Photometric,
}

/// Exposure compensation strategy for multi-frame accumulation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum EvCompensationMode {
    /// Automatically attenuates additive frames by 1/N (-log2(N) EV stops).
    #[default]
    Auto,
    /// Manual fixed EV stop adjustment applied to subsequent frames.
    Manual(f32),
    /// Pure unattenuated sensor accumulation (1.0x gain).
    None,
}

impl EvCompensationMode {
    /// Computes the linear exposure gain multiplier for a given frame index and total frame count.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "frame counts in multi-exposure composites are small (<= 64) and fit in f32 losslessly"
    )]
    pub fn compute_gain(
        &self,
        frame_index: usize,
        total_frames: usize,
        blend_mode: MultiExposureBlendMode,
    ) -> f32 {
        let n = total_frames.max(1) as f32;
        match self {
            Self::Auto => match blend_mode {
                MultiExposureBlendMode::Additive => 1.0 / n,
                _ => 1.0,
            },
            Self::Manual(ev_offset) => {
                if frame_index == 0 {
                    1.0
                } else {
                    2.0_f32.powf(*ev_offset)
                }
            }
            Self::None => 1.0,
        }
    }
}

/// Frame registration and camera translation alignment mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RegistrationMode {
    /// Tripod capture: no frame translation.
    #[default]
    None,
    /// Handheld Bayer: phase-locked 2x2 even pixel shifts preserving CFA layout.
    PhaseLockedBayer,
    /// Handheld RGB: integer pixel translation on structural green channel.
    StandardRgb,
}

/// Border margin handling for translation-aligned frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BorderCoveragePolicy {
    /// Normalizes border pixels by their actual contributing frame count, eliminating dark bands.
    #[default]
    NormalizeByCoverage,
    /// Keeps raw accumulation without coverage division.
    DirectAccumulation,
}

/// Configuration settings for the multi-exposure composite engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct MultiExposureConfig {
    /// Active blend operator.
    pub blend_mode: MultiExposureBlendMode,
    /// Exposure compensation auto-gain mode.
    pub ev_compensation: EvCompensationMode,
    /// Registration and translation alignment mode.
    pub registration: RegistrationMode,
    /// Border coverage policy.
    pub border_policy: BorderCoveragePolicy,
}

/// Finds the `(ox, oy)` sub-cell site in `cfa` (`0..2 x 0..2`) matching `color`,
/// preferring `(pref_x, pref_y)` when its filter color already matches.
const fn find_cfa_site_offset(
    cfa: BayerCfa,
    color: CfaColor,
    pref_x: u32,
    pref_y: u32,
) -> (usize, usize) {
    if cfa.color_at(pref_y, pref_x).dng_code() == color.dng_code() {
        return (pref_x as usize, pref_y as usize);
    }
    let cell = cfa.cell();
    let mut idx = 0;
    while idx < 4 {
        if cell[idx].dng_code() == color.dng_code() {
            return (idx % BAYER_CELL_DIM, idx / BAYER_CELL_DIM);
        }
        idx += 1;
    }
    (0, 0)
}

/// Resamples a [`RawMosaic`] to `target_size` and `target_cfa` using phase-aware bilinear
/// interpolation on each CFA color subgrid so multi-resolution (e.g. wide `4080×3072` +
/// telephoto `4000×3000`) or cross-CFA Bayer negatives blend without cross-channel artifacts.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "sensor coordinates fit in f32/usize and bilinear u16 samples are clamped to [0.0, 65535.0]"
)]
pub fn resample_raw_mosaic_to_target(
    source: &RawMosaic,
    target_size: PixelSize,
    target_cfa: BayerCfa,
) -> RawMosaic {
    if source.size == target_size && source.cfa == target_cfa {
        return source.clone();
    }
    let dst_w = target_size.width as usize;
    let dst_h = target_size.height as usize;
    let dst_count = dst_w.saturating_mul(dst_h);
    let src_w = source.size.width as usize;
    let src_h = source.size.height as usize;
    if dst_count == 0
        || src_w == 0
        || src_h == 0
        || source.samples.len() < src_w.saturating_mul(src_h)
    {
        return RawMosaic {
            size: target_size,
            cfa: target_cfa,
            samples: vec![0; dst_count],
            dng_noise: source.dng_noise,
            scene_linear: None,
        };
    }
    if src_w < BAYER_CELL_DIM || src_h < BAYER_CELL_DIM {
        return RawMosaic {
            size: target_size,
            cfa: target_cfa,
            samples: vec![source.samples[0]; dst_count],
            dng_noise: source.dng_noise,
            scene_linear: None,
        };
    }

    let cells_x = src_w / BAYER_CELL_DIM;
    let cells_y = src_h / BAYER_CELL_DIM;
    let col_bound_f32 = (cells_x - 1) as f32;
    let row_bound_f32 = (cells_y - 1) as f32;
    let scale_x = (src_w as f32) / (dst_w as f32);
    let scale_y = (src_h as f32) / (dst_h as f32);
    let mut samples = vec![0_u16; dst_count];

    let resample_row = |(ty, row): (usize, &mut [u16])| {
        let fy = ((ty as f32) + PIXEL_CENTER_OFFSET) * scale_y - PIXEL_CENTER_OFFSET;
        let row_u32 = ty as u32;
        let pref_y = row_u32 & 1;
        for (tx, dst_sample) in row.iter_mut().enumerate() {
            let col_u32 = tx as u32;
            let target_color = target_cfa.color_at(row_u32, col_u32);
            let (ox, oy) = find_cfa_site_offset(source.cfa, target_color, col_u32 & 1, pref_y);
            let fx = ((tx as f32) + PIXEL_CENTER_OFFSET) * scale_x - PIXEL_CENTER_OFFSET;
            let gx = ((fx - (ox as f32)) * CELL_COORD_SCALE).clamp(0.0, col_bound_f32);
            let gy = ((fy - (oy as f32)) * CELL_COORD_SCALE).clamp(0.0, row_bound_f32);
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

            let s00 = f32::from(source.samples[row0 + col0]);
            let s10 = f32::from(source.samples[row0 + col1]);
            let s01 = f32::from(source.samples[row1 + col0]);
            let s11 = f32::from(source.samples[row1 + col1]);
            let top = s00 + (s10 - s00) * wx;
            let bot = s01 + (s11 - s01) * wx;
            *dst_sample = (top + (bot - top) * wy).clamp(0.0, U16_MAX_F32).round() as u16;
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    samples
        .par_chunks_exact_mut(dst_w)
        .enumerate()
        .for_each(resample_row);
    #[cfg(target_arch = "wasm32")]
    samples
        .chunks_exact_mut(dst_w)
        .enumerate()
        .for_each(resample_row);

    let scene_linear = source.scene_linear.as_ref().and_then(|sl| {
        scene_linear_blend::resample_scene_linear_payload_to_target(
            source,
            sl,
            target_size,
            target_cfa,
        )
    });

    RawMosaic {
        size: target_size,
        cfa: target_cfa,
        samples,
        dng_noise: source.dng_noise,
        scene_linear,
    }
}

fn validate_and_normalize_raw_mosaics(
    frames: &[RawMosaic],
) -> Result<Vec<Cow<'_, RawMosaic>>, CaptureError> {
    if frames.is_empty() {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            "multi-exposure requires at least 1 frame",
        ));
    }
    for (idx, frame) in frames.iter().enumerate() {
        if frame.size.is_empty() {
            return Err(CaptureError::new(
                CaptureErrorKind::InvalidInput,
                format!("frame {idx} has empty dimensions {:?}", frame.size),
            ));
        }
        let expected_pixels = (frame.size.width as usize)
            .checked_mul(frame.size.height as usize)
            .ok_or_else(|| {
                CaptureError::new(CaptureErrorKind::Develop, "dimensions overflow usize")
            })?;
        if frame.samples.len() != expected_pixels {
            return Err(CaptureError::new(
                CaptureErrorKind::InvalidInput,
                format!(
                    "frame {idx} samples len {} differs from expected {expected_pixels}",
                    frame.samples.len()
                ),
            ));
        }
    }
    let first = &frames[0];
    Ok(frames
        .iter()
        .enumerate()
        .map(|(idx, frame)| {
            if idx == 0 || (frame.size == first.size && frame.cfa == first.cfa) {
                Cow::Borrowed(frame)
            } else {
                Cow::Owned(resample_raw_mosaic_to_target(frame, first.size, first.cfa))
            }
        })
        .collect())
}

/// Merges multiple [`RawMosaic`] Bayer negatives into a composited 16-bit Bayer mosaic,
/// resampling any secondary frames whose dimensions or CFA differ to match frame 0.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] for an empty frame slice or malformed buffer length.
pub fn composite_raw_mosaics(
    frames: &[RawMosaic],
    config: &MultiExposureConfig,
) -> Result<RawMosaic, CaptureError> {
    let normalized = validate_and_normalize_raw_mosaics(frames)?;
    let first = &frames[0];
    if normalized.len() == 1 {
        return Ok(first.clone());
    }

    let width = first.size.width;
    let height = first.size.height;
    let pixel_count = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| CaptureError::new(CaptureErrorKind::Develop, "dimensions overflow usize"))?;

    if let Some(composited_sl) =
        scene_linear_blend::try_composite_scene_linear_mosaics(&normalized, config)
    {
        return Ok(composited_sl);
    }

    // Calculate registration offsets relative to frame 0 for legacy uncalibrated u16 fallback
    let offsets: Vec<AlignmentOffset> = match config.registration {
        RegistrationMode::PhaseLockedBayer => normalized
            .iter()
            .map(|f| calculate_bayer_alignment(&first.samples, &f.samples, width, height))
            .collect(),
        _ => vec![AlignmentOffset { dx: 0, dy: 0 }; normalized.len()],
    };

    let total_frames = normalized.len();
    let gains = compute_frame_gains(total_frames, config);

    let mut accum_samples = vec![0.0_f32; pixel_count];
    let mut coverage = vec![0.0_f32; pixel_count];
    let mut target = FrameAccumulationTarget {
        width: width as usize,
        height: height as usize,
        blend_mode: config.blend_mode,
        accum: &mut accum_samples,
        coverage: &mut coverage,
    };

    accumulate_bayer_frames(&normalized, &offsets, &gains, &mut target);

    let samples: Vec<u16> = finalize_samples(
        &accum_samples,
        &coverage,
        total_frames,
        config.blend_mode,
        config.border_policy,
    );

    Ok(RawMosaic {
        size: first.size,
        cfa: first.cfa,
        samples,
        dng_noise: first.dng_noise,
        scene_linear: None,
    })
}

fn compute_frame_gains(total_frames: usize, config: &MultiExposureConfig) -> Vec<f32> {
    (0..total_frames)
        .map(|i| {
            config
                .ev_compensation
                .compute_gain(i, total_frames, config.blend_mode)
        })
        .collect()
}

#[inline]
fn photometric_gaussian_weight(sample: f32, max_val: f32) -> f32 {
    let z = (sample / max_val).clamp(0.0, 1.0);
    (-(z - 0.5) * (z - 0.5) / PHOTOMETRIC_SIGMA_SQ_2).exp()
}

#[inline]
fn sample_blend_weight(
    sample_scaled: f32,
    max_val: f32,
    blend_mode: MultiExposureBlendMode,
) -> f32 {
    if blend_mode == MultiExposureBlendMode::Photometric {
        photometric_gaussian_weight(sample_scaled, max_val)
    } else {
        1.0
    }
}

/// Target buffers and dimensions for parallel multi-exposure frame accumulation.
struct FrameAccumulationTarget<'a> {
    width: usize,
    height: usize,
    blend_mode: MultiExposureBlendMode,
    accum: &'a mut [f32],
    coverage: &'a mut [f32],
}

/// Accumulates Bayer frame pixels in parallel rows with spatial alignment and blend math.
// SAFETY-OF-CAST: Bounded sensor dimensions and checked coordinate shifts fit in isize/usize.
#[expect(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "bounded sensor coordinates and checked shifts fit in isize/usize"
)]
fn accumulate_bayer_frames(
    frames: &[Cow<'_, RawMosaic>],
    offsets: &[AlignmentOffset],
    gains: &[f32],
    target: &mut FrameAccumulationTarget<'_>,
) {
    let width = target.width;
    let height = target.height;
    let blend_mode = target.blend_mode;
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
                let src_row_start = (ty as usize) * width;
                for (x, cov_cell) in cov_row.iter_mut().enumerate() {
                    let tx = (x as isize) + dx;
                    if tx >= 0 && (tx as usize) < width {
                        let src_idx = src_row_start + (tx as usize);
                        let sample_raw = f32::from(frame.samples[src_idx]);
                        let sample_scaled = sample_raw * gain;
                        let weight = sample_blend_weight(sample_scaled, U16_MAX_F32, blend_mode);

                        accum_row[x] =
                            blend_scalar(accum_row[x], sample_scaled, is_first, blend_mode);
                        if is_first {
                            *cov_cell = weight;
                        } else {
                            *cov_cell += weight;
                        }
                    }
                }
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        target
            .accum
            .par_chunks_exact_mut(width)
            .zip(target.coverage.par_chunks_exact_mut(width))
            .enumerate()
            .for_each(blend_row);
        #[cfg(target_arch = "wasm32")]
        target
            .accum
            .chunks_exact_mut(width)
            .zip(target.coverage.chunks_exact_mut(width))
            .enumerate()
            .for_each(blend_row);
    }
}

/// Computes the scalar blend of an accumulator value and a new sample value normalized by `max_val`.
#[inline]
fn blend_scalar_with_max(
    current: f32,
    incoming: f32,
    is_first: bool,
    mode: MultiExposureBlendMode,
    max_val: f32,
) -> f32 {
    match mode {
        MultiExposureBlendMode::Additive | MultiExposureBlendMode::Average => {
            if is_first {
                incoming
            } else {
                current + incoming
            }
        }
        MultiExposureBlendMode::Darken => {
            if is_first {
                incoming
            } else {
                current.min(incoming)
            }
        }
        MultiExposureBlendMode::Lighten => {
            if is_first {
                incoming
            } else {
                current.max(incoming)
            }
        }
        MultiExposureBlendMode::Screen => {
            if is_first {
                incoming
            } else {
                let a = current / max_val;
                let b = incoming / max_val;
                (1.0 - (1.0 - a) * (1.0 - b)) * max_val
            }
        }
        MultiExposureBlendMode::Multiply => {
            if is_first {
                incoming
            } else {
                (current * incoming) / max_val
            }
        }
        MultiExposureBlendMode::Photometric => {
            let weighted = incoming * photometric_gaussian_weight(incoming, max_val);
            if is_first {
                weighted
            } else {
                current + weighted
            }
        }
    }
}

/// Computes the 16-bit scalar blend of an accumulator value and a new sample value.
#[inline]
fn blend_scalar(current: f32, incoming: f32, is_first: bool, mode: MultiExposureBlendMode) -> f32 {
    blend_scalar_with_max(current, incoming, is_first, mode, U16_MAX_F32)
}

#[inline]
#[expect(
    clippy::cast_precision_loss,
    reason = "total_frames in multi-exposure is small (<= 64) and fits in 24-bit f32 mantissa"
)]
fn normalize_accumulated_sample(
    val: f32,
    cov: f32,
    total_frames: usize,
    blend_mode: MultiExposureBlendMode,
    border_policy: BorderCoveragePolicy,
) -> Option<f32> {
    if cov < WEIGHT_EPSILON {
        return None;
    }
    Some(match blend_mode {
        MultiExposureBlendMode::Average => {
            let divisor = match border_policy {
                BorderCoveragePolicy::NormalizeByCoverage => cov,
                BorderCoveragePolicy::DirectAccumulation => total_frames as f32,
            };
            val / divisor.max(1.0)
        }
        MultiExposureBlendMode::Photometric => val / cov.max(WEIGHT_EPSILON),
        _ => val,
    })
}

/// Normalizes accumulated float values into 16-bit integer samples.
// SAFETY-OF-CAST: Clamped [0.0, 65535.0] values fit in u16.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "normalized multi-exposure pixel sums are clamped to [0.0, 65535.0] before u16 cast"
)]
fn finalize_samples(
    accum: &[f32],
    coverage: &[f32],
    total_frames: usize,
    blend_mode: MultiExposureBlendMode,
    border_policy: BorderCoveragePolicy,
) -> Vec<u16> {
    let map_sample = |(&val, &cov): (&f32, &f32)| {
        normalize_accumulated_sample(val, cov, total_frames, blend_mode, border_policy)
            .map_or(0, |norm| norm.clamp(0.0, U16_MAX_F32).round() as u16)
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        accum
            .par_iter()
            .zip(coverage.par_iter())
            .map(map_sample)
            .collect()
    }
    #[cfg(target_arch = "wasm32")]
    {
        accum.iter().zip(coverage.iter()).map(map_sample).collect()
    }
}

/// Blends raw 16-bit little-endian byte slices directly for FFI and CLI pipelines.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::DimensionMismatch`] when byte lengths differ.
pub fn composite_raw_u16_slices(
    frames: &[&[u8]],
    width: u32,
    height: u32,
    config: &MultiExposureConfig,
) -> Result<Vec<u8>, CaptureError> {
    let expected_len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(BYTES_PER_U16))
        .ok_or_else(|| CaptureError::new(CaptureErrorKind::Develop, "dimensions overflow usize"))?;

    for (idx, frame) in frames.iter().enumerate() {
        if frame.len() != expected_len {
            return Err(CaptureError::new(
                CaptureErrorKind::DimensionMismatch,
                format!("frame {idx} len {} != expected {expected_len}", frame.len()),
            ));
        }
    }

    let mosaics: Vec<RawMosaic> = frames
        .iter()
        .map(|slice| {
            let samples: Vec<u16> = slice
                .as_chunks::<BYTES_PER_U16>()
                .0
                .iter()
                .map(|&chunk| u16::from_le_bytes(chunk))
                .collect();
            RawMosaic {
                size: PixelSize { width, height },
                cfa: BayerCfa::Rggb,
                samples,
                dng_noise: None,
                scene_linear: None,
            }
        })
        .collect();

    let composited = composite_raw_mosaics(&mosaics, config)?;
    Ok(composited.to_le_bytes())
}

#[cfg(test)]
mod tests;
