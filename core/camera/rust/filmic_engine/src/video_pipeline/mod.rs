//! Video and 10-bit Log grading pipeline (`S7` & `S7b`).
//!
//! Shares the exact same [`FilmRecipe`] and `crate::pipeline::grading::grade_rgb_or_fallback`
//! compute kernels as live preview and still photography while providing:
//! - 180-degree shutter-angle default (`1 / (2 * fps)`) for manual video exposure (`S7`).
//! - Deterministic per-frame `SplitMix64` grain seed progression so film grain moves organically
//!   on every video frame while halation and vignette remain temporally locked (`S7`).
//! - Exponential moving average (`alpha = 0.15`) temporal smoothing for auto white balance and
//!   auto exposure so video clips never pump or flicker across scene changes (`S7`).
//! - On-device resolution/frame-rate sustainability benchmarking (`S7`).
//! - 10-bit ISO BMFF `colr` (`nclx`) container tag construction and non-destructive 10-bit Log
//!   (`ACEScct`, `HLG10`, `AppleLog`) frame post-development (`S7b`).

pub use camera_metering::{
    TemporalAutoExposureConfig, TemporalAutoExposureReading, TemporalAutoExposureState,
};
use serde::{Deserialize, Serialize};

use crate::{
    capture::error::{CaptureError, CaptureErrorKind},
    constants::{MILLIS_PER_SECOND, RGB_CHANNELS, Stopwatch},
    pipeline::grading::{grade_rgb_in_place_or_fallback, grade_rgb_or_fallback},
    presets::{FilmStockId, resolve_active_lut},
    recipe::{FilmRecipe, sanitize_recipe},
};

mod audio_time_stretch;
pub(crate) mod keyframes;
mod log_transfer;
mod timeline_json;

pub use audio_time_stretch::{
    BandRole, CrossoverConfig, OfflineStretchAlgorithm, OfflineStretchConfig,
    OfflineStretchSession, SpeedRampPoint, create_audio_stretch_session,
    destroy_audio_stretch_session, eval_speed_ramp, flush_audio_stretch_session_pcm16,
    push_audio_stretch_session_pcm16, set_audio_stretch_session_speed,
    time_stretch_interleaved_f32, time_stretch_pcm16_interleaved,
    time_stretch_pcm16_interleaved_with_config, time_stretch_ramp_interleaved_f32,
};
pub use keyframes::{
    KeyframeEasing, MAX_VIDEO_CROP_ZOOM, MAX_VIDEO_PAN_OFFSET, MIN_VIDEO_CROP_ZOOM,
    VideoFrameReframe, VideoGradeKeyframe, VideoGradeTimelineEnvelope,
    evaluate_video_grade_timeline, evaluate_video_reframe_for_frame,
    evaluate_video_reframe_timeline, evaluate_video_timeline_for_frame, has_video_trim_in_json,
    lerp_film_recipe, lerp_film_recipe_with_easing, lerp_video_reframe,
    lerp_video_reframe_with_easing, parse_video_timeline_from_json, smoothstep_unit,
};
#[cfg(test)]
use log_transfer::decode_apple_log_channel;
pub(crate) use log_transfer::decode_log_linear_lanes_to_linear_rec2020;
pub use log_transfer::{
    LOG_10BIT_LUT_LEN, LOG_DISPLAY_CUBE_CHANNELS, LogDecodeLut, LogTransferKind,
    MAX_10BIT_CODE_VALUE, MAX_LOG_CLIP_BATCH_FRAMES, MAX_LOG_DISPLAY_CUBE_EDGE,
    MIN_LOG_DISPLAY_CUBE_EDGE, MIN_LOG_VIDEO_BIT_DEPTH, MP4_COLR_NCLX_BOX_LEN, Mp4ColrBox,
    build_log_decode_lut, build_mp4_colr_box_10bit, decode_log_frame_10bit_into_linear_rec2020,
    decode_log_frame_10bit_into_srgb8, decode_log_rgb10_block_to_linear_rec2020,
    decode_log_rgb10_block_to_srgb8, decode_log_rgb10_pixel_to_linear_rec2020,
    decode_log_rgb10_pixel_to_srgb8, develop_log_clip_frames,
    develop_log_frame_10bit_to_graded_rgb8, encode_linear_rec2020_pixel_to_log_rgb10,
    encode_linear_rec2020_to_log_10bit, encode_linear_srgb_to_aces_cct_10bit,
    fill_log_display_cube_rgba, linear_srgb_channel_to_u8, log_decode_lut,
};
pub use timeline_json::{
    DEFAULT_VIDEO_PLAYBACK_SPEED, IDENTITY_VIDEO_PLAYBACK_SPEED_EPSILON, MAX_VIDEO_PLAYBACK_SPEED,
    MIN_VIDEO_PLAYBACK_SPEED, ParsedVideoTrimRangeUs, build_ffmpeg_atempo_filter_chain,
    merge_recipe_json_with_overrides, parse_video_trim_range_us,
};

#[cfg(test)]
use crate::constants::LUMINANCE_MAX;

/// Default exponential moving average smoothing factor for video auto-WB and auto-AE (`S7`).
pub const DEFAULT_VIDEO_TEMPORAL_ALPHA: f32 = 0.15;
/// Default nominal frame interval (`1 / 30` s) for temporal video auto-exposure metering (`S79.1`).
pub const DEFAULT_VIDEO_FRAME_DT_S: f32 = 1.0 / 30.0;

/// Maximum allowable video frame width for in-memory benchmarking and grading.
pub const MAX_VIDEO_BENCHMARK_WIDTH: u32 = 8192;
/// Maximum allowable video frame height for in-memory benchmarking and grading.
pub const MAX_VIDEO_BENCHMARK_HEIGHT: u32 = 4320;
/// Maximum allowable benchmark sample frame count.
pub const MAX_VIDEO_BENCHMARK_SAMPLES: u32 = 120;

/// Alias for [`VideoTemporalSmoother`] (`S7`).
pub type VideoTemporalState = VideoTemporalSmoother;

/// `SplitMix64` golden-ratio increment used for per-frame grain seed progression.
const SPLITMIX64_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;
/// `SplitMix64` first mix multiplier.
const SPLITMIX64_MUL_A: u64 = 0xBF58_476D_1CE4_E5B9;
/// `SplitMix64` second mix multiplier.
const SPLITMIX64_MUL_B: u64 = 0x94D0_49BB_1331_11EB;
/// Mask extracting 24 bits of mantissa for normalized `f32` grain seeds.
const SEED_MANTISSA_MASK: u64 = 0x00FF_FFFF;
/// Scale factor mapping a 24-bit mantissa into `[0.0, 1000.0)` for shader `time`.
const SEED_TIME_SCALE: f32 = 1000.0 / 16_777_216.0;
/// Base seed offset when deriving a `u64` seed from `recipe.time`.
const BASE_SEED_TIME_MULTIPLIER: f32 = 10_000.0;
/// Shutter angle 180-degree calculation multiplier (2 * fps).
const SHUTTER_ANGLE_180_MULTIPLIER: u32 = 2;
/// Bitmask for synthetic benchmark pattern generation.
const SAMPLE_PATTERN_BYTE_MASK: usize = 0xFF;

/// Neutral white-balance Kelvin reference used when mapping WB channel gains to temperature shift.
const WB_KELVIN_GAIN_SPAN: f32 = 1200.0;
/// Neutral tint scale used when mapping green/magenta WB balance to `recipe.tint`.
const WB_TINT_GAIN_SPAN: f32 = 50.0;
/// Minimum allowed exposure compensation in stops.
const MIN_EXPOSURE_COMP_EV: f32 = -4.0;
/// Maximum allowed exposure compensation in stops.
const MAX_EXPOSURE_COMP_EV: f32 = 4.0;
/// Minimum clamped temperature in Kelvin.
const MIN_TEMPERATURE_KELVIN: f32 = 2000.0;
/// Maximum clamped temperature in Kelvin.
const MAX_TEMPERATURE_KELVIN: f32 = 12_000.0;

/// Minimum temporal alpha for exponential moving average video smoothing.
const MIN_TEMPORAL_ALPHA: f32 = 0.01;
/// Minimum white-balance channel gain floor.
const MIN_WB_CHANNEL_GAIN_FLOOR: f32 = 0.1;
/// Maximum tint adjustment span (+/- 100).
const MAX_TINT_SPAN: f32 = 100.0;
/// Minimum allowable frame recipe contrast multiplier during video smoothing.
const MIN_VIDEO_CONTRAST_SCALE: f32 = 0.5;
/// Maximum allowable frame recipe contrast multiplier during video smoothing.
const MAX_VIDEO_CONTRAST_SCALE: f32 = 2.0;

/// Returns the 180-degree shutter-angle denominator (`2 * fps`) for a target video frame rate (`S7`).
///
/// For example:
/// - `24 fps` -> `48` (`1/48 s`)
/// - `30 fps` -> `60` (`1/60 s`)
/// - `60 fps` -> `120` (`1/120 s`)
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub const fn default_180_degree_shutter_denominator(fps: u32) -> u32 {
    let clamped_fps = if fps == 0 { 1 } else { fps };
    clamped_fps.saturating_mul(SHUTTER_ANGLE_180_MULTIPLIER)
}

/// Computes a deterministic per-frame grain seed in `(0.0, 1000.0)` using `SplitMix64` (`S7`).
///
/// Advancing this seed every frame makes film grain move organically like real motion-picture
/// film stock while halation and vignette stay temporally locked.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
// SAFETY-OF-CAST: 24-bit masked integer fits losslessly in f32 (24-bit mantissa).
#[expect(
    clippy::cast_precision_loss,
    reason = "24-bit masked integer fits losslessly in f32 mantissa"
)]
pub fn next_video_frame_grain_seed(base_seed: u64, frame_index: u64) -> f32 {
    let mut z = base_seed.wrapping_add(frame_index.wrapping_add(1).wrapping_mul(SPLITMIX64_GAMMA));
    z = (z ^ (z >> 30)).wrapping_mul(SPLITMIX64_MUL_A);
    z = (z ^ (z >> 27)).wrapping_mul(SPLITMIX64_MUL_B);
    z ^= z >> 31;
    let mantissa = (z & SEED_MANTISSA_MASK).max(1);
    (mantissa as f32) * SEED_TIME_SCALE
}

/// Exponential moving average smoother for video auto white-balance and auto exposure (`S7`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoTemporalSmoother {
    /// EMA smoothing factor in `(0.0, 1.0]`. Defaults to [`DEFAULT_VIDEO_TEMPORAL_ALPHA`] (`0.15`).
    pub alpha: f32,
    /// Temporally smoothed RGB white-balance gains `[R, G, B]`.
    pub smoothed_wb_gains: [f32; 3],
    /// Temporally smoothed auto-exposure offset in EV stops.
    pub smoothed_exposure_ev: f32,
    /// Whether at least one frame has initialized the smoother state.
    pub initialized: bool,
}

impl Default for VideoTemporalSmoother {
    fn default() -> Self {
        Self::new(DEFAULT_VIDEO_TEMPORAL_ALPHA)
    }
}

impl VideoTemporalSmoother {
    /// Creates a new [`VideoTemporalSmoother`] with the given EMA `alpha`.
    #[must_use]
    pub fn new(alpha: f32) -> Self {
        let clamped_alpha = if !(MIN_TEMPORAL_ALPHA..=1.0).contains(&alpha) || !alpha.is_finite() {
            DEFAULT_VIDEO_TEMPORAL_ALPHA
        } else {
            alpha
        };
        Self {
            alpha: clamped_alpha,
            smoothed_wb_gains: [1.0, 1.0, 1.0],
            smoothed_exposure_ev: 0.0,
            initialized: false,
        }
    }

    /// Smooths `measured_wb_gains` and `measured_ev_delta` via an exponential moving average and
    /// returns the per-frame [`FilmRecipe`] with an advanced grain seed (`S7`).
    ///
    /// Spatial parameters (`vignette_amount`, `halation_amount`) are preserved unchanged from `base`
    /// so they never pump or jitter across frames.
    #[must_use]
    pub fn smooth_frame_recipe(
        &mut self,
        base: &FilmRecipe,
        measured_wb_gains: [f32; 3],
        measured_ev_delta: f32,
        frame_index: u64,
    ) -> FilmRecipe {
        let a = if self.alpha.is_finite() {
            self.alpha.clamp(MIN_TEMPORAL_ALPHA, 1.0)
        } else {
            DEFAULT_VIDEO_TEMPORAL_ALPHA
        };
        let clean_gains = [
            if measured_wb_gains[0].is_finite() {
                measured_wb_gains[0]
            } else {
                1.0
            },
            if measured_wb_gains[1].is_finite() {
                measured_wb_gains[1]
            } else {
                1.0
            },
            if measured_wb_gains[2].is_finite() {
                measured_wb_gains[2]
            } else {
                1.0
            },
        ];
        let clean_ev = if measured_ev_delta.is_finite() {
            measured_ev_delta
        } else {
            0.0
        };

        if self.initialized {
            for (smoothed, measured) in self.smoothed_wb_gains.iter_mut().zip(clean_gains) {
                *smoothed += a * (measured - *smoothed);
            }
            self.smoothed_exposure_ev += a * (clean_ev - self.smoothed_exposure_ev);
        } else {
            self.initialized = true;
            self.smoothed_wb_gains = clean_gains;
            self.smoothed_exposure_ev = clean_ev;
        }

        let mut frame_recipe = sanitize_recipe(base.clone());
        advance_recipe_grain_seed(&mut frame_recipe, frame_index);
        frame_recipe.exposure_compensation = (frame_recipe.exposure_compensation
            + self.smoothed_exposure_ev)
            .clamp(MIN_EXPOSURE_COMP_EV, MAX_EXPOSURE_COMP_EV);

        let r_gain = self.smoothed_wb_gains[0].max(MIN_WB_CHANNEL_GAIN_FLOOR);
        let g_gain = self.smoothed_wb_gains[1].max(MIN_WB_CHANNEL_GAIN_FLOOR);
        let b_gain = self.smoothed_wb_gains[2].max(MIN_WB_CHANNEL_GAIN_FLOOR);
        let warmth_shift = (r_gain - b_gain) * WB_KELVIN_GAIN_SPAN;
        let tint_shift = (g_gain - f32::midpoint(r_gain, b_gain)) * WB_TINT_GAIN_SPAN;
        frame_recipe.temperature = (frame_recipe.effective_temperature_k() + warmth_shift)
            .clamp(MIN_TEMPERATURE_KELVIN, MAX_TEMPERATURE_KELVIN);
        frame_recipe.tint =
            (frame_recipe.effective_tint() + tint_shift).clamp(-MAX_TINT_SPAN, MAX_TINT_SPAN);
        frame_recipe.smart_awb = false;
        frame_recipe.contrast = frame_recipe
            .contrast
            .clamp(MIN_VIDEO_CONTRAST_SCALE, MAX_VIDEO_CONTRAST_SCALE);

        frame_recipe
    }
}

// SAFETY-OF-CAST: clamped non-negative recipe.time * 10_000.0 fits in u64.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "non-negative finite recipe.time scaled by 10_000 fits in u64"
)]
pub(crate) fn advance_recipe_grain_seed(frame_recipe: &mut FilmRecipe, frame_index: u64) {
    let base_seed = if frame_recipe.time.is_finite() && frame_recipe.time >= 0.0 {
        (frame_recipe.time * BASE_SEED_TIME_MULTIPLIER) as u64
    } else {
        0
    };
    frame_recipe.time = next_video_frame_grain_seed(base_seed, frame_index);
}

/// Prepares a per-frame [`FilmRecipe`] for unbounded `SceneLinearRec2020` (`is_raw = 1`)
/// 10-bit Log video grading:
/// - Sanitizes `recipe` and switches to `.for_raw_input()` (`is_raw = 1`).
/// - Evaluates and locks [`FilmRecipe::effective_temperature_k`] and [`FilmRecipe::effective_tint`]
///   into manual `temperature`/`tint` with `smart_awb = false` and `smart_exposure = false` so
///   stock WB shifts and [`VideoTemporalSmoother`] updates are honored with zero per-frame pumping.
/// - Resets `log_mode = 0` so development always grades to positive display output.
/// - Advances `frame_recipe.time` via `SplitMix64` (`advance_recipe_grain_seed`) so film grain
///   evolves organically each frame while spatial `halation` and `vignette` remain locked.
#[must_use]
pub(crate) fn prepare_log_video_frame_recipe(recipe: &FilmRecipe, frame_index: u64) -> FilmRecipe {
    let mut frame_recipe = sanitize_recipe(recipe.clone()).for_raw_input();
    let locked_temp_k = frame_recipe.effective_temperature_k();
    let locked_tint = frame_recipe.effective_tint();
    frame_recipe.temperature = locked_temp_k;
    frame_recipe.tint = locked_tint;
    frame_recipe.awb_shift_kelvin = 0.0;
    frame_recipe.awb_shift_tint = 0.0;
    frame_recipe.smart_awb = false;
    frame_recipe.smart_exposure = false;
    frame_recipe.log_mode = crate::recipe::SensorLogMode::LinearScene;
    // Hardware HEVC/H.264 video frames are already temporally denoised by the camera ISP; skip
    // heavy 5-scale Bayer RAW VST wavelets during multi-hundred-frame clip development.
    frame_recipe.denoise_luma = 0.0;
    frame_recipe.denoise_chroma = 0.0;
    advance_recipe_grain_seed(&mut frame_recipe, frame_index);
    frame_recipe
}

fn validate_and_prepare_video_frame_recipe(
    rgb_len: usize,
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    frame_index: u64,
) -> Result<FilmRecipe, CaptureError> {
    if width == 0 || height == 0 {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("video frame dimensions must be > 0, got {width}x{height}"),
        ));
    }
    let expected_len = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(RGB_CHANNELS);
    if rgb_len != expected_len {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("video frame RGB byte length mismatch: got {rgb_len}, expected {expected_len}"),
        ));
    }

    let mut frame_recipe = sanitize_recipe(recipe.clone()).for_rgb_input();
    frame_recipe.log_mode = crate::recipe::SensorLogMode::LinearScene;
    // Hardware SDR video streams are already denoised by the camera ISP; skip redundant per-frame
    // bilateral luma/chroma denoising so stocks preserve natural sensor micro-texture and save GPU/CPU work.
    frame_recipe.denoise_luma = 0.0;
    frame_recipe.denoise_chroma = 0.0;
    advance_recipe_grain_seed(&mut frame_recipe, frame_index);
    Ok(frame_recipe)
}

/// Monotonic partial blend (`65%`) applied to [`TemporalAutoExposureReading::exposure_delta_ev`]
/// when `FilmRecipe::smart_exposure` is active so dark shots lift cleanly while brighter scenes
/// remain strictly brighter than darker scenes (`L_out ∝ L_in^0.35`, never collapsing to constant grey).
const SMART_VIDEO_AE_BLEND: f32 = 0.65;

/// Opt-in asymmetric temporal-IIR auto-exposure controller for video frame pipelines (`S79.1`),
/// backed by [`camera_metering::TemporalAutoExposureState`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VideoTemporalAutoExposure {
    state: TemporalAutoExposureState,
}

impl Default for VideoTemporalAutoExposure {
    fn default() -> Self {
        Self::new(TemporalAutoExposureConfig::default())
    }
}

impl VideoTemporalAutoExposure {
    /// Creates a new video temporal auto-exposure controller with `config`.
    #[must_use]
    pub fn new(config: TemporalAutoExposureConfig) -> Self {
        Self {
            state: TemporalAutoExposureState::new(config),
        }
    }

    /// Resets the temporal filter so the next non-black frame initializes without lag.
    pub fn reset(&mut self) {
        self.state.reset();
    }

    /// Measures `rgb` (`width × height × 3`) through the 256-bin `log2` luminance histogram and
    /// asymmetric temporal IIR (`dt_s`), returning a prepared SDR video [`FilmRecipe`] (with
    /// smoothed EV delta, zeroed redundant ISP denoise, and advanced per-frame grain seed) paired
    /// with the [`TemporalAutoExposureReading`].
    ///
    /// # Errors
    ///
    /// Returns [`CaptureErrorKind::InvalidInput`] if dimensions are zero or `rgb.len()` mismatches.
    pub fn prepare_smoothed_video_frame_recipe(
        &mut self,
        rgb: &[u8],
        width: u32,
        height: u32,
        base: &FilmRecipe,
        dt_s: f32,
        frame_index: u64,
    ) -> Result<(FilmRecipe, TemporalAutoExposureReading), CaptureError> {
        let mut frame_recipe =
            validate_and_prepare_video_frame_recipe(rgb.len(), width, height, base, frame_index)?;
        let reading = self.state.update_srgb8(rgb, dt_s);
        frame_recipe.exposure_compensation = (frame_recipe.exposure_compensation
            + reading.exposure_delta_ev * SMART_VIDEO_AE_BLEND)
            .clamp(MIN_EXPOSURE_COMP_EV, MAX_EXPOSURE_COMP_EV);
        frame_recipe.smart_exposure = false;
        Ok((frame_recipe, reading))
    }

    /// Measures a scene-linear `RGB` `[f32; 3]` Log frame through the asymmetric temporal IIR
    /// (`dt_s`), returning a prepared Log video [`FilmRecipe`] and [`TemporalAutoExposureReading`].
    #[must_use]
    pub fn prepare_smoothed_log_video_frame_recipe(
        &mut self,
        linear_rgb: &[[f32; RGB_CHANNELS]],
        base: &FilmRecipe,
        dt_s: f32,
        frame_index: u64,
    ) -> (FilmRecipe, TemporalAutoExposureReading) {
        let mut frame_recipe = prepare_log_video_frame_recipe(base, frame_index);
        let reading = self.state.update_linear_rgb(linear_rgb, dt_s);
        frame_recipe.exposure_compensation = (frame_recipe.exposure_compensation
            + reading.exposure_delta_ev * SMART_VIDEO_AE_BLEND)
            .clamp(MIN_EXPOSURE_COMP_EV, MAX_EXPOSURE_COMP_EV);
        (frame_recipe, reading)
    }
}

/// Functional helper delegating to [`VideoTemporalAutoExposure::prepare_smoothed_video_frame_recipe`].
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if dimensions are zero or `rgb.len()` mismatches.
pub fn prepare_smoothed_video_frame_recipe(
    ae: &mut VideoTemporalAutoExposure,
    rgb: &[u8],
    width: u32,
    height: u32,
    base: &FilmRecipe,
    dt_s: f32,
    frame_index: u64,
) -> Result<(FilmRecipe, TemporalAutoExposureReading), CaptureError> {
    ae.prepare_smoothed_video_frame_recipe(rgb, width, height, base, dt_s, frame_index)
}

/// Grades a single 8-bit `RGB` video frame after updating `ae` via its asymmetric temporal-IIR
/// `log2` luminance histogram meter, returning `(graded_rgb, reading)`.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if `width == 0`, `height == 0`, or `rgb.len()` does
/// not equal `width * height * 3`.
pub fn grade_video_frame_rgb_with_temporal_ae(
    ae: &mut VideoTemporalAutoExposure,
    rgb: &[u8],
    (width, height): (u32, u32),
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    dt_s: f32,
    frame_index: u64,
) -> Result<(Vec<u8>, TemporalAutoExposureReading), CaptureError> {
    let (frame_recipe, reading) =
        ae.prepare_smoothed_video_frame_recipe(rgb, width, height, recipe, dt_s, frame_index)?;
    let lut = resolve_active_lut(stock_id).map(|l| l.floats);
    let (graded, execution_backend) = grade_rgb_or_fallback(
        rgb,
        width,
        height,
        &frame_recipe,
        lut.as_deref().map(Vec::as_slice),
        stock_id,
    );
    log::trace!("graded temporal-AE video frame via {execution_backend}");
    Ok((graded, reading))
}

/// Develops a batch of 10-bit Log RGB video frames using [`VideoTemporalAutoExposure`] when
/// `sanitized_recipe.smart_exposure` is active (`S79.1`), maintaining bit-for-bit parity with
/// `develop_log_video_clip_frames_flat`.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if `log_frames_10bit` is empty, exceeds
/// [`MAX_LOG_CLIP_BATCH_FRAMES`], has invalid dimensions, or contains out-of-range 10-bit codes.
pub(crate) fn develop_log_clip_frames_with_temporal_ae(
    log_frames_10bit: &[Vec<u16>],
    (width, height): (u32, u32),
    transfer: LogTransferKind,
    sanitized_recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<Vec<Vec<u8>>, CaptureError> {
    if log_frames_10bit.is_empty() {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            crate::constants::ERR_EMPTY_DEVELOPED_BATCH,
        ));
    }
    if log_frames_10bit.len() > MAX_LOG_CLIP_BATCH_FRAMES {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!(
                "batch frame count {} exceeds maximum in-memory limit ({MAX_LOG_CLIP_BATCH_FRAMES} frames)",
                log_frames_10bit.len(),
            ),
        ));
    }
    let samples_per_frame = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(RGB_CHANNELS))
        .ok_or_else(|| {
            CaptureError::new(
                CaptureErrorKind::InvalidInput,
                format!("invalid log video frame dimensions: {width}x{height}"),
            )
        })?;
    let resolved_stock = stock_id.or(sanitized_recipe.film_stock);
    let lut = resolve_active_lut(resolved_stock).map(|l| l.floats);
    let lut_slice = lut.as_deref().map(Vec::as_slice);
    let mut linear_rec2020 = Vec::with_capacity((width as usize).saturating_mul(height as usize));
    let mut temporal_ae = VideoTemporalAutoExposure::default();
    let mut developed = Vec::with_capacity(log_frames_10bit.len());
    for (idx, frame_u16) in log_frames_10bit.iter().enumerate() {
        crate::workload_priority::yield_video_development_if_needed();
        decode_log_frame_10bit_into_linear_rec2020(
            frame_u16,
            width,
            height,
            transfer,
            &mut linear_rec2020,
        )?;
        let frame_index = u64::try_from(idx).unwrap_or(0);
        let (frame_recipe, reading) = temporal_ae.prepare_smoothed_log_video_frame_recipe(
            &linear_rec2020,
            sanitized_recipe,
            DEFAULT_VIDEO_FRAME_DT_S,
            frame_index,
        );
        let mut out_rgb = vec![0_u8; samples_per_frame];
        let execution_backend =
            crate::pipeline::grading::grade_scene_rec2020_plane_into_or_fallback(
                &linear_rec2020,
                &mut out_rgb,
                (width, height),
                &frame_recipe,
                lut_slice,
                stock_id,
                None,
            );
        log::trace!(
            "developed temporal-AE 10-bit log clip frame {frame_index} via {execution_backend}: delta_ev={:+.2} gain={:.3}",
            reading.exposure_delta_ev,
            reading.linear_gain
        );
        developed.push(out_rgb);
    }
    Ok(developed)
}

/// Functional wrapper around [`VideoTemporalSmoother::smooth_frame_recipe`] (`S7`).
#[must_use]
pub fn prepare_video_frame_recipe(
    smoother: &mut VideoTemporalSmoother,
    base: &FilmRecipe,
    measured_wb_gains: [f32; 3],
    measured_ev_delta: f32,
    frame_index: u64,
) -> FilmRecipe {
    smoother.smooth_frame_recipe(base, measured_wb_gains, measured_ev_delta, frame_index)
}

/// Grades a single 8-bit RGB video frame through the shared
/// [`crate::gpu_compute_pipeline::FilmicComputePipeline`] (`film_grade_image` kernel) with a
/// deterministic per-frame grain seed (`S7`).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if `width == 0`, `height == 0`, or `rgb.len()` does
/// not equal `width * height * 3`.
pub fn grade_video_frame_rgb(
    rgb: &[u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    frame_index: u64,
) -> Result<Vec<u8>, CaptureError> {
    let frame_recipe =
        validate_and_prepare_video_frame_recipe(rgb.len(), width, height, recipe, frame_index)?;

    let lut = resolve_active_lut(stock_id).map(|l| l.floats);
    let (graded, execution_backend) = grade_rgb_or_fallback(
        rgb,
        width,
        height,
        &frame_recipe,
        lut.as_deref().map(Vec::as_slice),
        stock_id,
    );
    log::trace!("graded video frame via {execution_backend}");
    Ok(graded)
}

/// Grades a single 8-bit RGB video frame in place (`rgb`) through the shared
/// [`crate::gpu_compute_pipeline::FilmicComputePipeline`] (`film_grade_image` kernel) without
/// allocating a new `Vec<u8>` (`S7`).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if `width == 0`, `height == 0`, or `rgb.len()` does
/// not equal `width * height * 3`.
pub fn grade_video_frame_rgb_in_place(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    frame_index: u64,
) -> Result<(), CaptureError> {
    let frame_recipe =
        validate_and_prepare_video_frame_recipe(rgb.len(), width, height, recipe, frame_index)?;

    let lut = resolve_active_lut(stock_id).map(|l| l.floats);
    let execution_backend = grade_rgb_in_place_or_fallback(
        rgb,
        width,
        height,
        &frame_recipe,
        lut.as_deref().map(Vec::as_slice),
        stock_id,
    );
    log::trace!("graded video frame in place via {execution_backend}");
    Ok(())
}

/// Resolution and frame-rate specification for a candidate video recording mode (`S7`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VideoModeSpec {
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// Target frame rate in frames per second (`24`, `30`, `60`).
    pub fps: u32,
}

/// Result of benchmarking a [`VideoModeSpec`] on the current device (`S7`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VideoBenchmarkReport {
    /// Mode that was benchmarked.
    pub mode: VideoModeSpec,
    /// Measured average grading time per frame in milliseconds.
    pub avg_frame_ms: f32,
    /// Target frame budget (`1000.0 / fps`) in milliseconds.
    pub frame_budget_ms: f32,
    /// True when `avg_frame_ms <= frame_budget_ms && dropped_frames == 0`.
    pub sustainable: bool,
    /// Number of benchmark sample frames that exceeded `frame_budget_ms`.
    pub dropped_frames: u32,
}

/// Benchmarks `sample_frames` real grading passes at `mode.width × mode.height` and reports
/// whether the device can sustain `mode.fps` without dropping frames (`S7`).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if any dimension, `fps`, or `sample_frames` is zero.
// SAFETY-OF-CAST: fps and sample_frames are small positive integers that fit in f32; pixel index mod 256 fits in u8.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "fps, sample_frames, and modulo-256 byte values fit in f32 and u8"
)]
pub fn benchmark_video_grading_mode(
    mode: VideoModeSpec,
    recipe: &FilmRecipe,
    sample_frames: u32,
) -> Result<VideoBenchmarkReport, CaptureError> {
    if mode.width == 0
        || mode.height == 0
        || mode.fps == 0
        || sample_frames == 0
        || mode.width > MAX_VIDEO_BENCHMARK_WIDTH
        || mode.height > MAX_VIDEO_BENCHMARK_HEIGHT
        || sample_frames > MAX_VIDEO_BENCHMARK_SAMPLES
    {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!(
                "invalid video benchmark parameters: {}x{} @ {} fps (bounds: max {}x{}), sample_frames={sample_frames} (max {MAX_VIDEO_BENCHMARK_SAMPLES})",
                mode.width,
                mode.height,
                mode.fps,
                MAX_VIDEO_BENCHMARK_WIDTH,
                MAX_VIDEO_BENCHMARK_HEIGHT
            ),
        ));
    }

    let frame_budget_ms = MILLIS_PER_SECOND / (mode.fps as f32);
    let byte_len = (mode.width as usize)
        .saturating_mul(mode.height as usize)
        .saturating_mul(RGB_CHANNELS);
    let mut sample_rgb: Vec<u8> = (0..byte_len)
        .map(|idx| (idx & SAMPLE_PATTERN_BYTE_MASK) as u8)
        .collect();

    let mut total_ms = 0.0_f32;
    let mut dropped_frames = 0_u32;
    for frame_idx in 0..sample_frames {
        let started = Stopwatch::start();
        grade_video_frame_rgb_in_place(
            &mut sample_rgb,
            mode.width,
            mode.height,
            recipe,
            None,
            u64::from(frame_idx),
        )?;
        let elapsed_ms = started.elapsed_ms();
        total_ms += elapsed_ms;
        if elapsed_ms > frame_budget_ms {
            dropped_frames = dropped_frames.saturating_add(1);
        }
    }

    let avg_frame_ms = total_ms / (sample_frames as f32);
    let sustainable = avg_frame_ms <= frame_budget_ms && dropped_frames == 0;
    Ok(VideoBenchmarkReport {
        mode,
        avg_frame_ms,
        frame_budget_ms,
        sustainable,
        dropped_frames,
    })
}

/// Encodes a compact ISO BMFF MP4 container (`ftyp` + `moov` [with optional 10-bit `colr` `nclx`
/// box] + `mdat`) via [`img_meta::build_minimal_mp4`] (`S7`/`S7b`).
#[must_use]
pub fn build_minimal_mp4_container_bytes(
    width: u32,
    height: u32,
    fps: u32,
    duration_ms: u32,
    orientation_degrees: i32,
    colr_box_bytes: Option<&[u8]>,
    payload_tag: &str,
) -> Vec<u8> {
    img_meta::build_minimal_mp4(&img_meta::MinimalMp4Spec {
        width,
        height,
        fps,
        duration_ms,
        orientation_degrees,
        colr_box_bytes,
        payload_tag,
    })
}

#[cfg(test)]
mod tests;
