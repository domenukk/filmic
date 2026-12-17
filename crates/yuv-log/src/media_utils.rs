//! Pure-Rust media utilities shared across Android, iOS/macOS, and desktop pipelines:
//! little-endian PCM-16 RMS/peak amplitude DSP, black poster-frame detection, VFR median PTS
//! clip timing resolution, display-order frame timeline rebasing, and upright encoder/preview
//! stream geometry (`D4` rotation + even-aligned sizing).

/// Every sampled 8-bit RGB channel at or below this threshold counts as black.
pub const POSTER_BLACK_CHANNEL_THRESHOLD: u8 = 12;
/// Samples per axis on the poster black-frame inspection grid.
pub const POSTER_BLACK_SAMPLE_GRID_SIZE: usize = 16;
/// Default aspect tolerance (`0.05`) when selecting a preview YUV stream size.
pub const DEFAULT_PREVIEW_ASPECT_TOLERANCE: f64 = 0.05;
/// Minimum long-edge pixels (`1280`) preferred for HD preview stream selection.
pub const MIN_HD_PREVIEW_LONG_SIDE: i32 = 1280;
/// Minimum long-edge pixels (`960`) required before an aspect-matched preview size may beat a
/// higher-resolution HD candidate, preventing blurry 480p SD (`720x480`) from overriding HD
/// telephoto streams while still letting crisp sub-1280 aspect matches (`1200x900`) win over 16:9.
pub const MIN_NON_SD_PREVIEW_LONG_SIDE: i32 = 960;
/// Minimum CPU preview dimension (`64 px`).
pub const MIN_CPU_PREVIEW_DIMENSION: i32 = 64;
/// Preferred/max CPU preview dimension (`480 px`).
pub const MAX_CPU_PREVIEW_DIMENSION: i32 = 480;

const PCM16_BYTES_PER_SAMPLE: usize = 2;
const PCM16_FULL_SCALE: f64 = 32_768.0;
const RGB_CHANNELS: usize = 3;
const FULL_TURN_DEGREES: i32 = 360;
const QUARTER_TURN_DEGREES: i32 = 90;
const HALF_QUARTER_TURN_DEGREES: i32 = QUARTER_TURN_DEGREES / 2;
const THREE_QUARTER_TURN_DEGREES: i32 = 270;
const EVEN_MASK: i32 = -2;
const ASPECT_TIE_EPSILON: f64 = 1e-4;
const MIN_VALID_CLIP_FPS: i32 = 1;
const MAX_VALID_CLIP_FPS: i32 = 240;
const MIN_VALID_DURATION_MS: i32 = 1;
const MIN_CADENCE_DELTAS: usize = 2;
const MICROS_PER_SECOND_F64: f64 = 1_000_000.0;
const MICROS_PER_SECOND_I64: i64 = 1_000_000;
const MICROS_PER_MILLI_I64: i64 = 1_000;
const MILLIS_PER_SECOND_F64: f64 = 1_000.0;
const HALF_MILLI_US: i64 = 500;

/// Linear RMS and peak amplitude (`0.0..=1.0`) computed from little-endian PCM-16 audio bytes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pcm16Amplitude {
    /// Root-mean-square normalized linear amplitude in `[0.0, 1.0]`.
    pub rms_linear: f32,
    /// Peak absolute normalized linear amplitude in `[0.0, 1.0]`.
    pub peak_linear: f32,
}

/// Computes linear RMS and peak amplitude (`0.0..=1.0`) over a slice of little-endian signed
/// 16-bit PCM audio bytes without heap allocation.
#[must_use]
pub fn compute_pcm16_amplitude_le(pcm: &[u8]) -> Pcm16Amplitude {
    use wide::i32x8;

    const SIMD_SAMPLES: usize = 8;
    const SIMD_BYTES: usize = SIMD_SAMPLES * PCM16_BYTES_PER_SAMPLE;
    let sample_count = pcm.len() / PCM16_BYTES_PER_SAMPLE;
    if sample_count == 0 {
        return Pcm16Amplitude::default();
    }
    let mut sum_sq: u64 = 0;
    let mut peak_vec = i32x8::ZERO;
    let (simd_chunks, tail_bytes) = pcm.as_chunks::<SIMD_BYTES>();
    for block in simd_chunks {
        let samples = i32x8::from_array([
            i32::from(i16::from_le_bytes([block[0], block[1]])),
            i32::from(i16::from_le_bytes([block[2], block[3]])),
            i32::from(i16::from_le_bytes([block[4], block[5]])),
            i32::from(i16::from_le_bytes([block[6], block[7]])),
            i32::from(i16::from_le_bytes([block[8], block[9]])),
            i32::from(i16::from_le_bytes([block[10], block[11]])),
            i32::from(i16::from_le_bytes([block[12], block[13]])),
            i32::from(i16::from_le_bytes([block[14], block[15]])),
        ]);
        peak_vec = peak_vec.max(samples.abs());
        // `(-32768)^2 == 1_073_741_824 <= i32::MAX`, so lane-wise `i32` squaring never overflows.
        let sq = (samples * samples).to_array();
        for lane_sq in sq {
            sum_sq = sum_sq.saturating_add(u64::from(lane_sq.cast_unsigned()));
        }
    }
    let mut peak_abs = peak_vec.to_array().into_iter().max().unwrap_or(0);
    for chunk in tail_bytes.as_chunks::<PCM16_BYTES_PER_SAMPLE>().0 {
        let sample = i32::from(i16::from_le_bytes(*chunk));
        let mag = sample.abs();
        if mag > peak_abs {
            peak_abs = mag;
        }
        let sq = (sample * sample).cast_unsigned();
        sum_sq = sum_sq.saturating_add(u64::from(sq));
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "PCM chunk sample count and squared integer sum fit comfortably in f64 range"
    )]
    let mean_sq = (sum_sq as f64) / ((sample_count as f64) * PCM16_FULL_SCALE * PCM16_FULL_SCALE);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "unit-clamped audio amplitudes fit cleanly in f32"
    )]
    let rms = mean_sq.sqrt().clamp(0.0, 1.0) as f32;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "unit-clamped audio peak fits cleanly in f32"
    )]
    let peak = (f64::from(peak_abs) / PCM16_FULL_SCALE).clamp(0.0, 1.0) as f32;
    Pcm16Amplitude {
        rms_linear: rms,
        peak_linear: peak,
    }
}

/// Returns `true` when `rgb` (`width × height` packed `RGB8`) is undersized or effectively solid
/// black (`<= POSTER_BLACK_CHANNEL_THRESHOLD` across the `16×16` inspection grid).
#[must_use]
pub fn is_rgb8_frame_effectively_black(rgb: &[u8], width: usize, height: usize) -> bool {
    let Some(expected) = width
        .checked_mul(height)
        .and_then(|px| px.checked_mul(RGB_CHANNELS))
    else {
        return true;
    };
    if width == 0 || height == 0 || rgb.len() < expected {
        return true;
    }
    let steps_x = POSTER_BLACK_SAMPLE_GRID_SIZE.min(width);
    let steps_y = POSTER_BLACK_SAMPLE_GRID_SIZE.min(height);
    for gy in 0..steps_y {
        let y = (gy * height) / steps_y;
        for gx in 0..steps_x {
            let x = (gx * width) / steps_x;
            let base = (y * width + x) * RGB_CHANNELS;
            if rgb[base] > POSTER_BLACK_CHANNEL_THRESHOLD
                || rgb[base + 1] > POSTER_BLACK_CHANNEL_THRESHOLD
                || rgb[base + 2] > POSTER_BLACK_CHANNEL_THRESHOLD
            {
                return false;
            }
        }
    }
    true
}

/// Filters negative values, deduplicates, sorts, and rebases raw demuxer sample timestamps (`µs`)
/// to start at `0`.
#[must_use]
pub fn rebase_display_sample_times_us(sample_times_us: &[i64]) -> Vec<i64> {
    let mut valid: Vec<i64> = sample_times_us
        .iter()
        .copied()
        .filter(|&t| t >= 0)
        .collect();
    valid.sort_unstable();
    valid.dedup();
    let Some(&origin) = valid.first() else {
        return Vec::new();
    };
    for ts in &mut valid {
        *ts -= origin;
    }
    valid
}

/// Resolved frame rate, duration (`ms`), and optional frame count for a recorded/imported clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedClipTiming {
    /// Resolved integer frame rate clamped to `1..=240`.
    pub fps: i32,
    /// Resolved duration in milliseconds (`>= 1`).
    pub duration_ms: i32,
    /// Resolved frame count when derivable from sample timestamps or container metadata.
    pub frame_count: Option<i32>,
}

fn round_valid_fps(rate: Option<f64>) -> Option<i32> {
    let val = rate?;
    if !val.is_finite() || val <= 0.0 {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped positive FPS fits losslessly in i32"
    )]
    let rounded =
        val.round()
            .clamp(f64::from(MIN_VALID_CLIP_FPS), f64::from(MAX_VALID_CLIP_FPS)) as i32;
    Some(rounded)
}

/// Demuxer and container metadata inputs passed to [`resolve_clip_timing`].
#[derive(Debug, Clone, Copy, Default)]
pub struct ClipTimingInput<'a> {
    /// Raw presentation sample timestamps in microseconds (any order; negatives ignored).
    pub sample_times_us: &'a [i64],
    /// Optional container track frame rate (`KEY_FRAME_RATE`).
    pub track_frame_rate: Option<f64>,
    /// Optional capture frame rate (`METADATA_KEY_CAPTURE_FRAMERATE`).
    pub capture_frame_rate: Option<f64>,
    /// Optional frame count reported by `MediaMetadataRetriever`.
    pub retriever_frame_count: Option<i32>,
    /// Optional container track duration in microseconds.
    pub track_duration_us: Option<i64>,
    /// Optional retriever duration in milliseconds.
    pub retriever_duration_ms: Option<i32>,
    /// Fallback integer frame rate when metadata and samples are absent.
    pub fallback_fps: i32,
    /// Fallback duration in milliseconds when metadata and samples are absent.
    pub fallback_duration_ms: i32,
}

/// Resolves clip frame rate, duration (`ms`), and frame count from raw sample PTS (`µs`) using
/// median inter-frame delta (immune to VFR / camera-switch hold gaps).
#[must_use]
pub fn resolve_clip_timing(input: &ClipTimingInput<'_>) -> ResolvedClipTiming {
    let mut sorted_pts: Vec<i64> = input
        .sample_times_us
        .iter()
        .copied()
        .filter(|&t| t >= 0)
        .collect();
    sorted_pts.sort_unstable();
    sorted_pts.dedup();

    let mut deltas = Vec::with_capacity(sorted_pts.len().saturating_sub(1));
    for pair in sorted_pts.windows(2) {
        let d = pair[1] - pair[0];
        if d > 0 {
            deltas.push(d);
        }
    }
    deltas.sort_unstable();

    let median_delta_us = (!deltas.is_empty()).then(|| {
        let mid = deltas.len() / 2;
        if deltas.len() % 2 == 1 {
            deltas[mid]
        } else {
            i64::midpoint(deltas[mid - 1], deltas[mid])
        }
    });

    #[expect(
        clippy::cast_precision_loss,
        reason = "inter-frame microsecond delta fits losslessly in IEEE-754 f64"
    )]
    let cadence_fps = match median_delta_us {
        Some(med)
            if med > 0
                && (deltas.len() >= MIN_CADENCE_DELTAS
                    || (input.track_frame_rate.is_none()
                        && input.capture_frame_rate.is_none())) =>
        {
            round_valid_fps(Some(MICROS_PER_SECOND_F64 / (med as f64)))
        }
        _ => None,
    };

    let track_duration_ms = input.track_duration_us.filter(|&d| d > 0).map(|d| {
        i32::try_from(((d + HALF_MILLI_US) / MICROS_PER_MILLI_I64).min(i64::from(i32::MAX)))
            .unwrap_or(i32::MAX)
    });
    let clean_retriever_duration_ms = input.retriever_duration_ms.filter(|&d| d > 0);
    let metadata_duration_ms = track_duration_ms.or(clean_retriever_duration_ms);
    let frame_count_rate = match (input.retriever_frame_count, metadata_duration_ms) {
        (Some(cnt), Some(dur)) if cnt > 0 && dur > 0 => round_valid_fps(Some(
            f64::from(cnt) * MILLIS_PER_SECOND_F64 / f64::from(dur),
        )),
        _ => None,
    };

    let resolved_fps = cadence_fps
        .or_else(|| round_valid_fps(input.track_frame_rate))
        .or_else(|| round_valid_fps(input.capture_frame_rate))
        .or(frame_count_rate)
        .unwrap_or_else(|| {
            input
                .fallback_fps
                .clamp(MIN_VALID_CLIP_FPS, MAX_VALID_CLIP_FPS)
        });

    let pts_duration_ms =
        if let (Some(&first), Some(&last)) = (sorted_pts.first(), sorted_pts.last()) {
            let span_us = last - first;
            let tail_step_us =
                median_delta_us.unwrap_or(MICROS_PER_SECOND_I64 / i64::from(resolved_fps));
            let ms = ((span_us + tail_step_us + HALF_MILLI_US) / MICROS_PER_MILLI_I64)
                .clamp(i64::from(MIN_VALID_DURATION_MS), i64::from(i32::MAX));
            Some(i32::try_from(ms).unwrap_or(i32::MAX))
        } else {
            None
        };

    let resolved_duration_ms = match (pts_duration_ms, metadata_duration_ms) {
        (Some(a), Some(b)) => a.max(b),
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => input.fallback_duration_ms,
    }
    .max(MIN_VALID_DURATION_MS);

    let resolved_frame_count = (!sorted_pts.is_empty())
        .then(|| i32::try_from(sorted_pts.len()).unwrap_or(i32::MAX))
        .or_else(|| input.retriever_frame_count.filter(|&c| c > 0));

    ResolvedClipTiming {
        fps: resolved_fps,
        duration_ms: resolved_duration_ms,
        frame_count: resolved_frame_count,
    }
}

/// Upright width and height in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EncodeDimensions {
    /// Width in pixels.
    pub width: i32,
    /// Height in pixels.
    pub height: i32,
}

/// Normalizes an angle in degrees into `[0, 360)`.
#[inline]
#[must_use]
pub const fn normalize_degrees_360(degrees: i32) -> i32 {
    degrees.rem_euclid(FULL_TURN_DEGREES)
}

/// Snaps any angle in degrees to the nearest quarter turn (`0`, `90`, `180`, `270`).
#[inline]
#[must_use]
pub const fn snap_to_quarter_turn(degrees: i32) -> i32 {
    let normalized = normalize_degrees_360(degrees);
    normalize_degrees_360(
        ((normalized + HALF_QUARTER_TURN_DEGREES) / QUARTER_TURN_DEGREES) * QUARTER_TURN_DEGREES,
    )
}

/// Returns `true` when `rotation_degrees` swaps width and height (`90°` or `270°`).
#[inline]
#[must_use]
pub const fn is_quarter_turn_rotated(rotation_degrees: i32) -> bool {
    let n = normalize_degrees_360(rotation_degrees);
    n == QUARTER_TURN_DEGREES || n == THREE_QUARTER_TURN_DEGREES
}

/// Camera lens facing direction used when aligning sensor mount orientation with display or
/// device rotation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CameraLensFacing {
    /// Rear-facing camera rotating with the device.
    Back,
    /// Front-facing selfie camera rotating in the opposite direction and mirrored in preview.
    Front,
    /// External (USB/tethered) camera whose optical axis does not rotate with the device display.
    External,
}

/// Computes `(rotation_degrees, mirror_horizontal)` turning a sensor-native frame into an upright
/// video buffer for `facing` (`External` cameras ignore `device_orientation_degrees`, matching
/// `capture::orientation::dng_tiff_orientation`).
#[inline]
#[must_use]
pub const fn compute_video_stage_transform_for_facing(
    sensor_orientation_degrees: i32,
    facing: CameraLensFacing,
    device_orientation_degrees: i32,
) -> (i32, bool) {
    let sensor = snap_to_quarter_turn(sensor_orientation_degrees);
    let device = snap_to_quarter_turn(device_orientation_degrees);
    match facing {
        CameraLensFacing::Front => (normalize_degrees_360(sensor - device), true),
        CameraLensFacing::Back => (normalize_degrees_360(sensor + device), false),
        CameraLensFacing::External => (sensor, false),
    }
}

/// Computes `(rotation_degrees, mirror_horizontal)` turning a sensor-native frame into an upright
/// video buffer.
#[inline]
#[must_use]
pub const fn compute_video_stage_transform(
    sensor_orientation_degrees: i32,
    is_front: bool,
    device_orientation_degrees: i32,
) -> (i32, bool) {
    let facing = if is_front {
        CameraLensFacing::Front
    } else {
        CameraLensFacing::Back
    };
    compute_video_stage_transform_for_facing(
        sensor_orientation_degrees,
        facing,
        device_orientation_degrees,
    )
}

/// Computes relative clockwise preview degrees (`0`, `90`, `180`, `270`) matching AOSP Camera2 /
/// `CameraX` and `capture::orientation::dng_tiff_orientation`:
/// - [`CameraLensFacing::Front`]: `(sensor + display) mod 360`
/// - [`CameraLensFacing::Back`]: `(sensor - display) mod 360`
/// - [`CameraLensFacing::External`]: `sensor mod 360` (external cameras do not rotate with the
///   host display).
#[inline]
#[must_use]
pub const fn compute_relative_preview_rotation_degrees_for_facing(
    sensor_orientation_degrees: i32,
    display_rotation_degrees: i32,
    facing: CameraLensFacing,
) -> i32 {
    let sensor = normalize_degrees_360(sensor_orientation_degrees);
    let display = normalize_degrees_360(display_rotation_degrees);
    match facing {
        CameraLensFacing::Front => normalize_degrees_360(sensor + display),
        CameraLensFacing::Back => normalize_degrees_360(sensor - display),
        CameraLensFacing::External => sensor,
    }
}

/// Computes relative clockwise degrees (`0`, `90`, `180`, `270`) matching AOSP Camera2 / `CameraX`.
#[inline]
#[must_use]
pub const fn compute_relative_preview_rotation_degrees(
    sensor_orientation_degrees: i32,
    display_rotation_degrees: i32,
    is_front: bool,
) -> i32 {
    let facing = if is_front {
        CameraLensFacing::Front
    } else {
        CameraLensFacing::Back
    };
    compute_relative_preview_rotation_degrees_for_facing(
        sensor_orientation_degrees,
        display_rotation_degrees,
        facing,
    )
}

/// Scales `(width, height)` down (never up) to fit `(max_long_side, max_short_side)` while
/// preserving aspect ratio, clamping to `min_dimension`, and rounding down to even values.
#[must_use]
pub fn fit_even_encode_dimensions(
    width: i32,
    height: i32,
    max_long_side: i32,
    max_short_side: i32,
    min_dimension: i32,
) -> EncodeDimensions {
    let min_dim = min_dimension.max(2);
    let safe_w = width.max(min_dim);
    let safe_h = height.max(min_dim);
    let is_portrait = safe_w < safe_h;
    let max_allowed_w = if is_portrait {
        max_short_side
    } else {
        max_long_side
    }
    .max(min_dim);
    let max_allowed_h = if is_portrait {
        max_long_side
    } else {
        max_short_side
    }
    .max(min_dim);
    let scale = 1.0_f64
        .min(f64::from(max_allowed_w) / f64::from(safe_w))
        .min(f64::from(max_allowed_h) / f64::from(safe_h));
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped positive pixel dimension fits in i32"
    )]
    let scaled_w = (f64::from(safe_w) * scale).round() as i32;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped positive pixel dimension fits in i32"
    )]
    let scaled_h = (f64::from(safe_h) * scale).round() as i32;
    EncodeDimensions {
        width: (scaled_w.clamp(min_dim, max_allowed_w) & EVEN_MASK).max(min_dim),
        height: (scaled_h.clamp(min_dim, max_allowed_h) & EVEN_MASK).max(min_dim),
    }
}

/// Computes upright, even Vulkan preview texture dimensions matching the sensor's aspect ratio.
#[must_use]
pub fn compute_upright_texture_dimensions(
    negative_width: i32,
    negative_height: i32,
    sensor_orientation_degrees: i32,
    preview_width: i32,
    preview_height: i32,
) -> EncodeDimensions {
    let neg_w = i64::from(negative_width.max(negative_height).max(1));
    let neg_h = i64::from(negative_width.min(negative_height).max(1));
    let max_side = (preview_width.max(preview_height) & EVEN_MASK).max(MIN_CPU_PREVIEW_DIMENSION);
    let short_raw =
        i32::try_from((i64::from(max_side) * neg_h) / neg_w).unwrap_or(MIN_CPU_PREVIEW_DIMENSION);
    let short_side = (short_raw & EVEN_MASK).max(MIN_CPU_PREVIEW_DIMENSION);
    if sensor_orientation_degrees == QUARTER_TURN_DEGREES
        || sensor_orientation_degrees == THREE_QUARTER_TURN_DEGREES
    {
        EncodeDimensions {
            width: short_side,
            height: max_side,
        }
    } else {
        EncodeDimensions {
            width: max_side,
            height: short_side,
        }
    }
}

/// Picks the optimal sensor-native preview YUV `(width, height)` from `available_sizes`.
#[must_use]
pub fn select_preview_yuv_size(
    available_sizes: &[EncodeDimensions],
    target_width: i32,
    target_height: i32,
    negative_width: i32,
    negative_height: i32,
    aspect_tolerance: f64,
) -> Option<EncodeDimensions> {
    if available_sizes.is_empty() {
        return None;
    }
    let sensor_target_w = target_width.max(target_height);
    let sensor_target_h = target_width.min(target_height);
    let neg_w = f64::from(negative_width.max(negative_height).max(1));
    let neg_h = f64::from(negative_width.min(negative_height).max(1));
    let target_aspect = neg_w / neg_h;

    let bounded: Vec<EncodeDimensions> = available_sizes
        .iter()
        .copied()
        .filter(|s| {
            s.width.max(s.height) <= sensor_target_w && s.width.min(s.height) <= sensor_target_h
        })
        .collect();
    let bounded_slice = if bounded.is_empty() {
        available_sizes
    } else {
        &bounded
    };
    let aspect_delta = |s: EncodeDimensions| -> f64 {
        let cw = f64::from(s.width.max(s.height).max(1));
        let ch = f64::from(s.width.min(s.height).max(1));
        ((cw / ch) - target_aspect).abs()
    };

    let min_pref_long = sensor_target_w.min(MIN_HD_PREVIEW_LONG_SIDE);
    let min_non_sd_long = sensor_target_w.min(MIN_NON_SD_PREVIEW_LONG_SIDE);
    let prefer_hd = |items: &[EncodeDimensions]| -> Vec<EncodeDimensions> {
        let hd: Vec<EncodeDimensions> = items
            .iter()
            .copied()
            .filter(|s| s.width.max(s.height) >= min_pref_long)
            .collect();
        if hd.is_empty() { items.to_vec() } else { hd }
    };
    let non_sd_pool: Vec<EncodeDimensions> = bounded_slice
        .iter()
        .copied()
        .filter(|s| s.width.max(s.height) >= min_non_sd_long)
        .collect();
    let aspect_pool = if non_sd_pool.is_empty() {
        bounded_slice
    } else {
        &non_sd_pool
    };

    let aspect_matched: Vec<EncodeDimensions> = aspect_pool
        .iter()
        .copied()
        .filter(|&s| aspect_delta(s) <= aspect_tolerance)
        .collect();
    let candidates: Vec<EncodeDimensions> = if aspect_matched.is_empty() {
        let pool = prefer_hd(bounded_slice);
        let best_delta = pool
            .iter()
            .copied()
            .map(aspect_delta)
            .fold(f64::INFINITY, f64::min);
        pool.into_iter()
            .filter(|&s| aspect_delta(s) <= best_delta + ASPECT_TIE_EPSILON)
            .collect()
    } else {
        prefer_hd(&aspect_matched)
    };

    candidates.into_iter().min_by_key(|s| {
        (s.width.max(s.height) - sensor_target_w).abs()
            + (s.width.min(s.height) - sensor_target_h).abs()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm16_black_frame_timing_and_geometry_match_contract() {
        let samples: Vec<u8> = [16_384_i16, -16_384_i16]
            .into_iter()
            .flat_map(i16::to_le_bytes)
            .collect();
        let amp = compute_pcm16_amplitude_le(&samples);
        assert!((amp.rms_linear - 0.5).abs() < 1e-4);
        assert!((amp.peak_linear - 0.5).abs() < 1e-4);

        let black = vec![12_u8; 32 * 24 * 3];
        assert!(is_rgb8_frame_effectively_black(&black, 32, 24));
        let mut lit = black;
        lit[0] = 200;
        assert!(!is_rgb8_frame_effectively_black(&lit, 32, 24));

        assert_eq!(
            rebase_display_sample_times_us(&[1_066_000, 1_000_000, 1_033_000, -5, 1_033_000]),
            vec![0, 33_000, 66_000]
        );
        let timing = resolve_clip_timing(&ClipTimingInput {
            sample_times_us: &[0, 33_333, 66_667, 800_000, 833_333],
            fallback_fps: 24,
            fallback_duration_ms: 1000,
            ..ClipTimingInput::default()
        });
        assert_eq!(timing.fps, 30);
        assert_eq!(timing.frame_count, Some(5));
        assert!(timing.duration_ms >= 866);
    }

    #[test]
    fn external_lens_facing_stays_invariant_across_nonzero_display_rotations() {
        for sensor in [0, 90, 180, 270] {
            for display in [0, 90, 180, 270] {
                assert_eq!(
                    compute_relative_preview_rotation_degrees_for_facing(
                        sensor,
                        display,
                        CameraLensFacing::External
                    ),
                    sensor
                );
                assert_eq!(
                    compute_video_stage_transform_for_facing(
                        sensor,
                        CameraLensFacing::External,
                        display
                    ),
                    (sensor, false)
                );
                assert_eq!(
                    compute_relative_preview_rotation_degrees_for_facing(
                        sensor,
                        display,
                        CameraLensFacing::Back
                    ),
                    normalize_degrees_360(sensor - display)
                );
                assert_eq!(
                    compute_relative_preview_rotation_degrees_for_facing(
                        sensor,
                        display,
                        CameraLensFacing::Front
                    ),
                    normalize_degrees_360(sensor + display)
                );
            }
        }
    }

    #[test]
    fn select_preview_yuv_size_filters_aspect_first_then_prefers_hd() {
        const TOL: f64 = 0.05;

        // 1. Aspect match wins over non-matching HD size (`1200x900` 4:3 beats `1920x1080` 16:9).
        let mixed = [
            EncodeDimensions {
                width: 1920,
                height: 1080,
            },
            EncodeDimensions {
                width: 1200,
                height: 900,
            },
        ];
        assert_eq!(
            select_preview_yuv_size(&mixed, 1920, 1440, 4000, 3000, TOL),
            Some(EncodeDimensions {
                width: 1200,
                height: 900,
            })
        );

        // 2. Among aspect-matched sizes, prefer HD (`>= 1280`) closest to target.
        let same_aspect = [
            EncodeDimensions {
                width: 640,
                height: 480,
            },
            EncodeDimensions {
                width: 1280,
                height: 960,
            },
            EncodeDimensions {
                width: 1920,
                height: 1440,
            },
            EncodeDimensions {
                width: 1920,
                height: 1080,
            },
        ];
        assert_eq!(
            select_preview_yuv_size(&same_aspect, 1920, 1440, 4000, 3000, TOL),
            Some(EncodeDimensions {
                width: 1920,
                height: 1440,
            })
        );

        // 3. When no non-SD output matches `aspect_tolerance` (e.g. 1.453:1 tele `3976x2736` where
        //    Camera2 offers `720x480` 1.5:1 SD alongside HD 4:3 `1920x1440` and 16:9 `1920x1080`),
        //    never downgrade to blurry 480p SD — fall back cleanly to the closest-aspect HD size
        //    (`1920x1440`, delta 0.120 vs 0.325).
        let tele_with_sd = [
            EncodeDimensions {
                width: 3976,
                height: 2736,
            },
            EncodeDimensions {
                width: 1920,
                height: 1440,
            },
            EncodeDimensions {
                width: 1920,
                height: 1080,
            },
            EncodeDimensions {
                width: 1440,
                height: 1080,
            },
            EncodeDimensions {
                width: 1280,
                height: 960,
            },
            EncodeDimensions {
                width: 720,
                height: 480,
            },
            EncodeDimensions {
                width: 640,
                height: 480,
            },
        ];
        assert_eq!(
            select_preview_yuv_size(&tele_with_sd, 1920, 1440, 3976, 2736, TOL),
            Some(EncodeDimensions {
                width: 1920,
                height: 1440,
            })
        );
    }
}
