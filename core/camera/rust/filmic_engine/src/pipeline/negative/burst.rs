//! Burst helpers: linear-CFA pyramid homography + Wiener deghosting + radiometric `ISO * t / N^2`
//! HDR merge, cross-resolution / cross-format frame normalization, and un-headered Bayer dimension
//! inference.

use super::{
    RawMosaic,
    burst_hdr::{
        BurstMergeFrame, WarpedSameColorCfa, extract_dng_radiometric_exposure,
        merge_linear_cfa_burst_wiener_hdr, resample_same_color_cfa_subgrid_into,
        resolve_mosaic_radiometric_exposure,
    },
    decode_and_normalize_mosaic,
};
use crate::{
    alignment::{CfaLumaPyramid, estimate_ransac_homography, refine_dense_tile_flow},
    capture::{
        error::{CaptureError, CaptureErrorKind},
        transform::PixelSize,
    },
    constants::CFA_U16_MAX_F32,
    pipeline::cfa::BayerCfa,
};

/// Decodes a DNG buffer into a [`BurstMergeFrame`] carrying both its calibrated scene-linear
/// [`RawMosaic`] and its explicit [`super::burst_hdr::FrameRadiometricExposure`] (`ISO * t / N^2`).
///
/// # Errors
///
/// Returns a [`CaptureError`] if DNG decoding fails.
pub fn decode_dng_burst_frame(bytes: &[u8]) -> Result<BurstMergeFrame, CaptureError> {
    let mosaic = decode_and_normalize_mosaic(bytes)?;
    let baseline_gain = mosaic
        .scene_linear
        .as_ref()
        .map_or(1.0, |sl| sl.calibration.baseline_exposure_gain);
    let exposure = extract_dng_radiometric_exposure(bytes, baseline_gain, mosaic.dng_noise);
    Ok(BurstMergeFrame { mosaic, exposure })
}

/// Merges explicit [`BurstMergeFrame`] entries via linear-CFA 4-level pyramid homography + `16x16`
/// subpixel tile flow + Poisson-Gaussian Wiener ghost rejection + radiometric HDR bracket merge.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`], [`CaptureErrorKind::DimensionMismatch`], or
/// [`CaptureErrorKind::CfaMismatch`] on invalid inputs.
pub fn merge_burst_mosaics_hdr(frames: &[BurstMergeFrame]) -> Result<RawMosaic, CaptureError> {
    merge_linear_cfa_burst_wiener_hdr(frames)
}

/// Merges burst frames, resampling any secondary frames whose dimensions or CFA pattern differ
/// from frame 0 via [`crate::pipeline::multi_exposure::resample_raw_mosaic_to_target`].
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] for an empty burst.
pub fn merge_mosaics_resampled(frames: Vec<RawMosaic>) -> Result<RawMosaic, CaptureError> {
    let mut iter = frames.into_iter();
    let Some(first) = iter.next() else {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            "burst has no frames",
        ));
    };
    let (target_size, target_cfa) = (first.size, first.cfa);
    let mut normalized = Vec::with_capacity(iter.len() + 1);
    normalized.push(first);
    for frame in iter {
        normalized.push(if frame.size == target_size && frame.cfa == target_cfa {
            frame
        } else {
            crate::pipeline::multi_exposure::resample_raw_mosaic_to_target(
                &frame,
                target_size,
                target_cfa,
            )
        });
    }
    merge_mosaics(normalized)
}

/// Infers `(width, height)` for an un-headered Bayer buffer of `sample_count` pixels given
/// reference dimensions `(ref_width, ref_height)`.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    reason = "sensor dimensions and aspect ratios fit in f64 for divisor selection"
)]
pub fn infer_bayer_dimensions(
    sample_count: usize,
    ref_width: u32,
    ref_height: u32,
) -> Option<PixelSize> {
    const MIN_BAYER_DIM: usize = 2;
    if sample_count < MIN_BAYER_DIM * MIN_BAYER_DIM || ref_width == 0 || ref_height == 0 {
        return None;
    }
    if sample_count == (ref_width as usize).checked_mul(ref_height as usize)? {
        return Some(PixelSize {
            width: ref_width,
            height: ref_height,
        });
    }
    let target_aspect = f64::from(ref_width) / f64::from(ref_height);
    let mut best: Option<(bool, f64, PixelSize)> = None;
    for d in MIN_BAYER_DIM..=sample_count.isqrt() {
        if !sample_count.is_multiple_of(d) {
            continue;
        }
        let q = sample_count / d;
        for (w, h) in [(q, d), (d, q)] {
            let (Ok(w_u32), Ok(h_u32)) = (u32::try_from(w), u32::try_from(h)) else {
                continue;
            };
            let both_even = (w & 1) == 0 && (h & 1) == 0;
            let aspect_diff = ((w as f64) / (h as f64) - target_aspect).abs();
            let replace = best.is_none_or(|(best_even, best_diff, _)| {
                (both_even && !best_even) || (both_even == best_even && aspect_diff < best_diff)
            });
            if replace {
                let size = PixelSize {
                    width: w_u32,
                    height: h_u32,
                };
                best = Some((both_even, aspect_diff, size));
            }
        }
    }
    best.map(|(_, _, size)| size)
}

fn decode_raw_bayer_slice_to_mosaic(
    bytes: &[u8],
    ref_width: u32,
    ref_height: u32,
) -> Option<RawMosaic> {
    const BYTES_PER_U16: usize = 2;
    const MIN_BAYER_U16_BYTES: usize = 8;
    const U8_TO_U16_SCALE: u16 = 257;
    if bytes.len() >= MIN_BAYER_U16_BYTES
        && bytes.len().is_multiple_of(BYTES_PER_U16)
        && let Some(size) =
            infer_bayer_dimensions(bytes.len() / BYTES_PER_U16, ref_width, ref_height)
    {
        let samples: Vec<u16> = bytes
            .as_chunks::<BYTES_PER_U16>()
            .0
            .iter()
            .map(|&chunk| u16::from_le_bytes(chunk))
            .collect();
        return Some(RawMosaic {
            size,
            cfa: BayerCfa::Rggb,
            samples,
            dng_noise: None,
            scene_linear: None,
        });
    }
    let size = infer_bayer_dimensions(bytes.len(), ref_width, ref_height)?;
    let samples = bytes
        .iter()
        .map(|&b| u16::from(b) * U8_TO_U16_SCALE)
        .collect();
    Some(RawMosaic {
        size,
        cfa: BayerCfa::Rggb,
        samples,
        dng_noise: None,
        scene_linear: None,
    })
}

fn encode_mosaic_to_dng_bytes(mosaic: &RawMosaic) -> Option<Vec<u8>> {
    use crate::pipeline::dng::{DngExportOptions, export_dng_with_options};
    let mut cursor = std::io::Cursor::new(Vec::new());
    let options = DngExportOptions {
        cfa: mosaic.cfa,
        orientation: mosaic.source_orientation(),
        ..DngExportOptions::default()
    }
    .with_mosaic_calibration(mosaic);
    export_dng_with_options(&mut cursor, &mosaic.to_le_bytes(), mosaic.size, &options)
        .is_ok()
        .then(|| cursor.into_inner())
}

fn try_decode_all_mosaics(frames: &[Vec<u8>]) -> Option<Vec<RawMosaic>> {
    let mut out = Vec::with_capacity(frames.len());
    for frame in frames {
        let Ok(mosaic) = decode_and_normalize_mosaic(frame) else {
            return None;
        };
        out.push(mosaic);
    }
    Some(out)
}

fn normalize_unheadered_bayer_frames(
    frames: Vec<Vec<u8>>,
    width: u32,
    height: u32,
) -> Vec<Vec<u8>> {
    const BYTES_PER_U16: usize = 2;
    const BITS_PER_BYTE: u32 = 8;
    let target_size = PixelSize { width, height };
    let expected_px = (width as usize).saturating_mul(height as usize);
    let expected_16 = expected_px.saturating_mul(BYTES_PER_U16);
    let base_len = frames[0].len();
    if base_len == expected_16 && frames.iter().any(|f| f.len() != expected_16) {
        return frames
            .into_iter()
            .map(|frame| {
                if frame.len() == expected_16 {
                    return frame;
                }
                decode_raw_bayer_slice_to_mosaic(&frame, width, height).map_or(frame, |mosaic| {
                    crate::pipeline::multi_exposure::resample_raw_mosaic_to_target(
                        &mosaic,
                        target_size,
                        BayerCfa::Rggb,
                    )
                    .to_le_bytes()
                })
            })
            .collect();
    }
    if base_len == expected_px && frames.iter().any(|f| f.len() != expected_px) {
        return frames
            .into_iter()
            .map(|frame| {
                if frame.len() == expected_px {
                    return frame;
                }
                decode_raw_bayer_slice_to_mosaic(&frame, width, height).map_or(frame, |mosaic| {
                    crate::pipeline::multi_exposure::resample_raw_mosaic_to_target(
                        &mosaic,
                        target_size,
                        BayerCfa::Rggb,
                    )
                    .samples
                    .into_iter()
                    .map(|s| u8::try_from(s >> BITS_PER_BYTE).unwrap_or(u8::MAX))
                    .collect()
                })
            })
            .collect();
    }
    frames
}

/// Normalizes multi-resolution or cross-format burst frames so `merge_and_develop_burst_raw`
/// can merge DNGs of differing resolutions/CFAs, raw Bayer slices of differing resolutions,
/// or mixed DNG + JPEG/BMP + raw Bayer frames without failing with `DimensionMismatch`.
#[must_use]
pub fn normalize_burst_raw_frames(frames: Vec<Vec<u8>>, width: u32, height: u32) -> Vec<Vec<u8>> {
    if frames.len() <= 1 {
        return frames;
    }
    if let Some(mosaics) = try_decode_all_mosaics(&frames) {
        let first_size = mosaics[0].size;
        let first_cfa = mosaics[0].cfa;
        if !mosaics
            .iter()
            .skip(1)
            .any(|m| m.size != first_size || m.cfa != first_cfa)
        {
            return frames;
        }
        return frames
            .into_iter()
            .zip(mosaics)
            .enumerate()
            .map(|(idx, (orig_bytes, mosaic))| {
                if idx == 0 || (mosaic.size == first_size && mosaic.cfa == first_cfa) {
                    return orig_bytes;
                }
                let resampled = crate::pipeline::multi_exposure::resample_raw_mosaic_to_target(
                    &mosaic, first_size, first_cfa,
                );
                if let Some(dng_bytes) = encode_mosaic_to_dng_bytes(&resampled) {
                    dng_bytes
                } else {
                    log::warn!(
                        "Failed to re-encode resampled burst frame {idx} ({:?} -> {first_size:?}); retaining original frame bytes",
                        mosaic.size
                    );
                    orig_bytes
                }
            })
            .collect();
    }
    let is_container = |b: &[u8]| {
        b.starts_with(crate::constants::TIFF_LE_HEADER)
            || b.starts_with(crate::constants::TIFF_BE_HEADER)
            || image::guess_format(b).is_ok()
    };
    let any_container = frames.iter().any(|f| is_container(f));
    let all_container = frames.iter().all(|f| is_container(f));
    if any_container && !all_container {
        return frames
            .into_iter()
            .map(|frame| {
                if !is_container(&frame)
                    && let Some(mosaic) = decode_raw_bayer_slice_to_mosaic(&frame, width, height)
                    && let Some(dng) = encode_mosaic_to_dng_bytes(&mosaic)
                {
                    dng
                } else {
                    frame
                }
            })
            .collect();
    }
    if !any_container && width > 0 && height > 0 {
        return normalize_unheadered_bayer_frames(frames, width, height);
    }
    frames
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 65535.0] aligned u16 burst averages fit losslessly in u16"
)]
fn merge_uncalibrated_u16_mosaics_aligned(frames: &[RawMosaic]) -> Result<RawMosaic, CaptureError> {
    let first = &frames[0];
    let (w, h) = (first.size.width, first.size.height);
    let count = (w as usize).saturating_mul(h as usize);
    for (index, frame) in frames.iter().enumerate().skip(1) {
        if frame.size != first.size {
            return Err(CaptureError::new(
                CaptureErrorKind::DimensionMismatch,
                format!(
                    "frame {index} is {:?}, frame 0 is {:?}",
                    frame.size, first.size
                ),
            ));
        }
        if frame.cfa != first.cfa {
            return Err(CaptureError::new(
                CaptureErrorKind::CfaMismatch,
                format!(
                    "frame {index} is {:?}, frame 0 is {:?}",
                    frame.cfa, first.cfa
                ),
            ));
        }
    }
    let inv_u16 = 1.0 / CFA_U16_MAX_F32;
    let ref_f32: Vec<f32> = first
        .samples
        .iter()
        .map(|&s| f32::from(s) * inv_u16)
        .collect();
    let ref_pyr = CfaLumaPyramid::from_linear_cfa_with_exposure_scale(&ref_f32, w, h, 1.0, 1.0);
    let mut sum_f32 = ref_f32;
    let mut wt_f32 = vec![1.0_f32; count];
    let mut warped = WarpedSameColorCfa::with_capacity(count);

    for frame in frames.iter().skip(1) {
        let tgt_f32: Vec<f32> = frame
            .samples
            .iter()
            .map(|&s| f32::from(s) * inv_u16)
            .collect();
        let warp = if let (Some(rp), Some(tp)) = (
            ref_pyr.as_ref(),
            CfaLumaPyramid::from_linear_cfa_with_exposure_scale(&tgt_f32, w, h, 1.0, 1.0).as_ref(),
        ) {
            let homography = estimate_ransac_homography(rp, tp);
            let tile_flow = refine_dense_tile_flow(rp, tp, &homography);
            crate::alignment::BurstAlignmentWarp {
                homography,
                tile_flow,
            }
        } else {
            crate::alignment::BurstAlignmentWarp::identity(w, h)
        };
        resample_same_color_cfa_subgrid_into(&tgt_f32, w, h, &warp, &mut warped);
        for i in 0..count {
            if warped.valid[i] {
                sum_f32[i] += warped.aligned[i];
                wt_f32[i] += 1.0;
            }
        }
    }
    let samples: Vec<u16> = sum_f32
        .iter()
        .zip(&wt_f32)
        .map(|(&s, &wt)| {
            ((s / wt) * CFA_U16_MAX_F32)
                .round()
                .clamp(0.0, CFA_U16_MAX_F32) as u16
        })
        .collect();
    Ok(RawMosaic {
        size: first.size,
        cfa: first.cfa,
        samples,
        dng_noise: None,
        scene_linear: None,
    })
}

/// Merges burst frames in linear `f32` CFA space using 4-level pyramid RANSAC homography +
/// `16x16` subpixel tile flow + Poisson-Gaussian Wiener ghost rejection + radiometric
/// `ISO * t / N^2` exposure-bracket HDR fusion.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] for an empty burst, and
/// [`CaptureErrorKind::DimensionMismatch`] or [`CaptureErrorKind::CfaMismatch`] when frames differ.
pub fn merge_mosaics(frames: Vec<RawMosaic>) -> Result<RawMosaic, CaptureError> {
    if frames.is_empty() {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            "burst has no frames",
        ));
    }
    if frames.len() == 1 {
        return Ok(frames.into_iter().next().unwrap_or(RawMosaic {
            size: PixelSize {
                width: 0,
                height: 0,
            },
            cfa: BayerCfa::Rggb,
            samples: Vec::new(),
            dng_noise: None,
            scene_linear: None,
        }));
    }
    let has_calibrated_or_noise = frames
        .iter()
        .any(|f| f.scene_linear.is_some() || f.dng_noise.is_some());
    if !has_calibrated_or_noise {
        return merge_uncalibrated_u16_mosaics_aligned(&frames);
    }
    let burst_frames: Vec<BurstMergeFrame> = frames
        .into_iter()
        .map(|mosaic| {
            let exposure = resolve_mosaic_radiometric_exposure(&mosaic);
            BurstMergeFrame { mosaic, exposure }
        })
        .collect();
    merge_linear_cfa_burst_wiener_hdr(&burst_frames)
}
