//! Video and 10-bit Log grading pipeline (`S7` & `S7b`).
//!
//! Shares the exact same [`FilmRecipe`] and [`crate::pipeline::grading::grade_rgb_or_fallback`]
//! compute kernels as live preview and still photography while providing:
//! - 180-degree shutter-angle default (`1 / (2 * fps)`) for manual video exposure (`S7`).
//! - Deterministic per-frame `SplitMix64` grain seed progression so film grain moves organically
//!   on every video frame while halation and vignette remain temporally locked (`S7`).
//! - Exponential moving average (`alpha = 0.15`) temporal smoothing for auto white balance and
//!   auto exposure so video clips never pump or flicker across scene changes (`S7`).
//! - On-device resolution/frame-rate sustainability benchmarking (`S7`).
//! - 10-bit ISO BMFF `colr` (`nclx`) container tag construction and non-destructive 10-bit Log
//!   (`ACEScct`, `HLG10`, `AppleLog`) frame post-development (`S7b`).

use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::{
    capture::error::{CaptureError, CaptureErrorKind},
    color_science::aces_cct::{
        aces_cct_decode_rgb, aces_cct_encode_rgb, ap1_to_srgb_linear, srgb_linear_to_ap1,
    },
    constants::{LUMINANCE_MAX, MILLIS_PER_SECOND, RGB_CHANNELS},
    pipeline::grading::grade_rgb_or_fallback,
    presets::{FilmStockId, resolve_active_lut_33},
    recipe::{FilmRecipe, sanitize_recipe},
};

/// IEC 61966-2-1 sRGB linear segment threshold.
const SRGB_LINEAR_CUT: f32 = 0.003_130_8;
/// IEC 61966-2-1 sRGB linear segment slope.
const SRGB_LINEAR_SLOPE: f32 = 12.92;
/// IEC 61966-2-1 sRGB power-law scale.
const SRGB_GAMMA_SCALE: f32 = 1.055;
/// IEC 61966-2-1 sRGB power-law offset.
const SRGB_GAMMA_OFFSET: f32 = 0.055;
/// IEC 61966-2-1 sRGB inverse gamma (`1.0 / 2.4`).
const SRGB_INV_GAMMA: f32 = 1.0 / 2.4;

/// Default exponential moving average smoothing factor for video auto-WB and auto-AE (`S7`).
pub const DEFAULT_VIDEO_TEMPORAL_ALPHA: f32 = 0.15;

/// Minimum valid bit depth for Log video recording (`S7b`: 8-bit log is strictly forbidden).
pub const MIN_LOG_VIDEO_BIT_DEPTH: u8 = 10;

/// Maximum 10-bit unsigned code value (`2^10 - 1`).
pub const MAX_10BIT_CODE_VALUE: u16 = 1023;

/// Maximum 10-bit code value as `f32`.
const MAX_10BIT_CODE_VALUE_F32: f32 = 1023.0;

/// Byte length of an ISO BMFF `colr` (`nclx`) box (`S7b`).
pub const MP4_COLR_NCLX_BOX_LEN: usize = 19;

/// Byte length of an ISO BMFF `colr` (`nclx`) box as `u32` (`S7b`).
const MP4_COLR_NCLX_BOX_LEN_U32: u32 = 19;

/// ISO BMFF `colr` (`nclx`) 19-byte atom payload (`S7b`).
pub type Mp4ColrBox = [u8; MP4_COLR_NCLX_BOX_LEN];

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

/// Neutral white-balance Kelvin reference used when mapping WB channel gains to temperature shift.
const WB_KELVIN_GAIN_SPAN: f32 = 1200.0;
/// Neutral tint scale used when mapping green/magenta WB balance to `recipe.tint`.
const WB_TINT_GAIN_SPAN: f32 = 0.5;
/// Minimum allowed exposure compensation in stops.
const MIN_EXPOSURE_COMP_EV: f32 = -3.0;
/// Maximum allowed exposure compensation in stops.
const MAX_EXPOSURE_COMP_EV: f32 = 3.0;
/// Minimum clamped temperature in Kelvin.
const MIN_TEMPERATURE_KELVIN: f32 = 2000.0;
/// Maximum clamped temperature in Kelvin.
const MAX_TEMPERATURE_KELVIN: f32 = 10_000.0;

/// ITU-R BT.2100 HLG constants (`S7b`).
const HLG_A: f32 = 0.178_832_77;
const HLG_B: f32 = 0.284_668_92;
const HLG_C: f32 = 0.559_910_7;
const HLG_CUT: f32 = 0.5;
const HLG_LOW_DIVISOR: f32 = 3.0;
const HLG_LINEAR_SCALE: f32 = 1.0 / 12.0;

/// Apple Log transfer constants (`S7b`).
const APPLE_LOG_R0: f32 = -0.056_410_88;
const APPLE_LOG_C: f32 = 47.287_112;
const APPLE_LOG_BETA: f32 = 0.009_640_52;
const APPLE_LOG_GAMMA: f32 = 0.085_504_79;
const APPLE_LOG_DELTA: f32 = 0.693_369_45;
const APPLE_LOG_PT: f32 = 0.14;

/// 3×3 row-major matrix transforming linear ITU-R BT.2020 (D65) to linear sRGB / Rec.709 (D65).
const BT2020_LINEAR_TO_SRGB_LINEAR_MATRIX: [f32; 9] = [
    1.660_491,
    -0.587_641_1,
    -0.072_849_86,
    -0.124_550_47,
    1.132_899_9,
    -0.008_349_42,
    -0.018_150_76,
    -0.100_578_9,
    1.118_729_7,
];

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
    clamped_fps.saturating_mul(2)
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
    pub const fn new(alpha: f32) -> Self {
        let clamped_alpha = if alpha <= 0.0 || alpha > 1.0 {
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
    // SAFETY-OF-CAST: clamped non-negative recipe.time * 10_000.0 fits in u64.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "non-negative finite recipe.time scaled by 10_000 fits in u64"
    )]
    pub fn smooth_frame_recipe(
        &mut self,
        base: &FilmRecipe,
        measured_wb_gains: [f32; 3],
        measured_ev_delta: f32,
        frame_index: u64,
    ) -> FilmRecipe {
        let a = self.alpha.clamp(0.01, 1.0);
        if self.initialized {
            for (smoothed, measured) in self.smoothed_wb_gains.iter_mut().zip(measured_wb_gains) {
                *smoothed += a * (measured - *smoothed);
            }
            self.smoothed_exposure_ev += a * (measured_ev_delta - self.smoothed_exposure_ev);
        } else {
            self.initialized = true;
            for (smoothed, measured) in self.smoothed_wb_gains.iter_mut().zip(measured_wb_gains) {
                *smoothed = 1.0 + a * (measured - 1.0);
            }
            self.smoothed_exposure_ev = a * measured_ev_delta;
        }

        let mut frame_recipe = sanitize_recipe(base.clone());
        let base_seed = if base.time.is_finite() && base.time >= 0.0 {
            (base.time * BASE_SEED_TIME_MULTIPLIER) as u64
        } else {
            0
        };
        frame_recipe.time = next_video_frame_grain_seed(base_seed, frame_index);
        frame_recipe.exposure_compensation = (base.exposure_compensation
            + self.smoothed_exposure_ev)
            .clamp(MIN_EXPOSURE_COMP_EV, MAX_EXPOSURE_COMP_EV);

        let r_gain = self.smoothed_wb_gains[0].max(0.1);
        let g_gain = self.smoothed_wb_gains[1].max(0.1);
        let b_gain = self.smoothed_wb_gains[2].max(0.1);
        let warmth_shift = (r_gain - b_gain) * WB_KELVIN_GAIN_SPAN;
        let tint_shift = (g_gain - f32::midpoint(r_gain, b_gain)) * WB_TINT_GAIN_SPAN;
        frame_recipe.temperature =
            (base.temperature + warmth_shift).clamp(MIN_TEMPERATURE_KELVIN, MAX_TEMPERATURE_KELVIN);
        frame_recipe.tint = (base.tint + tint_shift).clamp(-1.0, 1.0);

        // Halation and vignette must stay strictly constant across video frames.
        frame_recipe.vignette_amount = base.vignette_amount;
        frame_recipe.halation_amount = base.halation_amount;
        frame_recipe
    }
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

/// Grades a single 8-bit RGB video frame through the shared [`FilmicComputePipeline`]
/// (`film_grade_image` kernel) with a deterministic per-frame grain seed (`S7`).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if `width == 0`, `height == 0`, or `rgb.len()` does
/// not equal `width * height * 3`.
// SAFETY-OF-CAST: non-negative finite recipe.time * 10_000.0 fits in u64.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "non-negative finite recipe.time scaled by 10_000 fits in u64"
)]
pub fn grade_video_frame_rgb(
    rgb: &[u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    frame_index: u64,
) -> Result<Vec<u8>, CaptureError> {
    if width == 0 || height == 0 {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("video frame dimensions must be > 0, got {width}x{height}"),
        ));
    }
    let expected_len = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(RGB_CHANNELS);
    if rgb.len() != expected_len {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!(
                "video frame RGB byte length mismatch: got {}, expected {expected_len}",
                rgb.len()
            ),
        ));
    }

    let mut frame_recipe = sanitize_recipe(recipe.clone());
    let base_seed = if recipe.time.is_finite() && recipe.time >= 0.0 {
        (recipe.time * BASE_SEED_TIME_MULTIPLIER) as u64
    } else {
        0
    };
    frame_recipe.time = next_video_frame_grain_seed(base_seed, frame_index);
    frame_recipe.vignette_amount = recipe.vignette_amount;
    frame_recipe.halation_amount = recipe.halation_amount;

    let lut = resolve_active_lut_33(stock_id);
    let (graded, _backend) = grade_rgb_or_fallback(
        rgb,
        width,
        height,
        &frame_recipe,
        lut.as_deref().map(Vec::as_slice),
        stock_id,
    );
    Ok(graded)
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
    if mode.width == 0 || mode.height == 0 || mode.fps == 0 || sample_frames == 0 {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!(
                "invalid video benchmark parameters: {}x{} @ {} fps, sample_frames={sample_frames}",
                mode.width, mode.height, mode.fps
            ),
        ));
    }

    let frame_budget_ms = MILLIS_PER_SECOND / (mode.fps as f32);
    let byte_len = (mode.width as usize)
        .saturating_mul(mode.height as usize)
        .saturating_mul(RGB_CHANNELS);
    let sample_rgb: Vec<u8> = (0..byte_len).map(|idx| (idx & 0xFF) as u8).collect();

    let mut total_ms = 0.0_f32;
    let mut dropped_frames = 0_u32;
    for frame_idx in 0..sample_frames {
        let started = Instant::now();
        let graded = grade_video_frame_rgb(
            &sample_rgb,
            mode.width,
            mode.height,
            recipe,
            None,
            u64::from(frame_idx),
        )?;
        if graded.is_empty() {
            return Err(CaptureError::new(
                CaptureErrorKind::Develop,
                "benchmark video frame produced empty output",
            ));
        }
        let elapsed_ms = started.elapsed().as_secs_f32() * MILLIS_PER_SECOND;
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

/// 10-bit Log transfer curve and colour primaries (`S7b`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LogTransferKind {
    /// `ACEScct` log transfer with ACES AP1 primaries (`S7b` Filmic Log from RAW).
    AcesCctAp1,
    /// ITU-R BT.2100 Hybrid Log-Gamma (HLG10) with BT.2020 primaries (`S7b` Android Camera2).
    Hlg10Bt2020,
    /// Apple Log with BT.2020 primaries (`S7b` iOS `AVFoundation` `AVCaptureColorSpace.appleLog`).
    AppleLogBt2020,
}

/// Builds the 19-byte ISO BMFF `colr` (`nclx`) container atom for a 10-bit Log MP4/MOV track (`S7b`).
///
/// Strictly rejects `bit_depth < 10` (`S7b`: never encode log in 8-bit).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] when `bit_depth < 10`.
pub fn build_mp4_colr_box_10bit(
    transfer: LogTransferKind,
    bit_depth: u8,
) -> Result<Mp4ColrBox, CaptureError> {
    if bit_depth < MIN_LOG_VIDEO_BIT_DEPTH {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!(
                "Log video requires >= {MIN_LOG_VIDEO_BIT_DEPTH}-bit encoding, got {bit_depth}-bit"
            ),
        ));
    }

    // ISO/IEC 23001-8 / ITU-T H.273 code points:
    // - colour_primaries = 9 (ITU-R BT.2020 / ACES container signaling)
    // - transfer_characteristics = 18 (ARIB STD-B67 HLG), 16 (SMPTE ST 2084 / ACEScct container),
    //   or 2 (Unspecified for Apple Log custom curve)
    // - matrix_coefficients = 9 (BT.2020 non-constant luminance)
    let colour_primaries: u16 = 9;
    let transfer_characteristics: u16 = match transfer {
        LogTransferKind::Hlg10Bt2020 => 18,
        LogTransferKind::AcesCctAp1 => 16,
        LogTransferKind::AppleLogBt2020 => 2,
    };
    let matrix_coefficients: u16 = 9;
    let full_range_flag: u8 = 0;

    let size_bytes = MP4_COLR_NCLX_BOX_LEN_U32.to_be_bytes();
    let primaries_bytes = colour_primaries.to_be_bytes();
    let transfer_bytes = transfer_characteristics.to_be_bytes();
    let matrix_bytes = matrix_coefficients.to_be_bytes();

    Ok([
        size_bytes[0],
        size_bytes[1],
        size_bytes[2],
        size_bytes[3],
        b'c',
        b'o',
        b'l',
        b'r',
        b'n',
        b'c',
        b'l',
        b'x',
        primaries_bytes[0],
        primaries_bytes[1],
        transfer_bytes[0],
        transfer_bytes[1],
        matrix_bytes[0],
        matrix_bytes[1],
        full_range_flag,
    ])
}

/// Encodes linear sRGB `[R, G, B, ...]` samples into 10-bit `[0..1023]` `ACEScct` AP1 code values (`S7b`).
#[must_use]
// SAFETY-OF-CAST: clamped [0.0, 1023.0] rounded f32 fits losslessly in u16.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 1023.0] rounded f32 fits in u16"
)]
pub fn encode_linear_srgb_to_aces_cct_10bit(linear_srgb: &[f32]) -> Vec<u16> {
    let mut out = Vec::with_capacity(linear_srgb.len());
    for pixel in linear_srgb.as_chunks::<RGB_CHANNELS>().0 {
        let ap1 = srgb_linear_to_ap1([pixel[0], pixel[1], pixel[2]]);
        let cct = aces_cct_encode_rgb(ap1);
        for channel in cct {
            let code = (channel.clamp(0.0, 1.0) * MAX_10BIT_CODE_VALUE_F32).round() as u16;
            out.push(code.min(MAX_10BIT_CODE_VALUE));
        }
    }
    out
}

/// Converts a single linear sRGB channel `[0.0, 1.0]` to an 8-bit IEC 61966-2-1 sRGB byte.
#[inline]
#[must_use]
// SAFETY-OF-CAST: clamped [0.0, 255.0] rounded f32 fits in u8.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 255.0] rounded f32 fits in u8"
)]
pub fn linear_srgb_channel_to_u8(linear: f32) -> u8 {
    let clamped = linear.clamp(0.0, 1.0);
    let encoded = if clamped <= SRGB_LINEAR_CUT {
        clamped * SRGB_LINEAR_SLOPE
    } else {
        SRGB_GAMMA_SCALE * clamped.powf(SRGB_INV_GAMMA) - SRGB_GAMMA_OFFSET
    };
    (encoded.clamp(0.0, 1.0) * LUMINANCE_MAX).round() as u8
}

#[inline]
fn decode_hlg_channel(hlg: f32) -> f32 {
    let e = hlg.clamp(0.0, 1.0);
    if e <= HLG_CUT {
        (e * e) / HLG_LOW_DIVISOR
    } else {
        (((e - HLG_C) / HLG_A).exp() + HLG_B) * HLG_LINEAR_SCALE
    }
}

#[inline]
fn decode_apple_log_channel(log_val: f32) -> f32 {
    let p = log_val.clamp(0.0, 1.0);
    if p < 0.0 {
        APPLE_LOG_R0
    } else if p < APPLE_LOG_PT {
        (p / APPLE_LOG_C).sqrt() + APPLE_LOG_R0
    } else {
        2.0_f32.powf((p - APPLE_LOG_DELTA) / APPLE_LOG_GAMMA) - APPLE_LOG_BETA
    }
    .max(0.0)
}

#[inline]
fn bt2020_linear_to_srgb_linear(rgb: [f32; 3]) -> [f32; 3] {
    let m = &BT2020_LINEAR_TO_SRGB_LINEAR_MATRIX;
    [
        m[0] * rgb[0] + m[1] * rgb[1] + m[2] * rgb[2],
        m[3] * rgb[0] + m[4] * rgb[1] + m[5] * rgb[2],
        m[6] * rgb[0] + m[7] * rgb[1] + m[8] * rgb[2],
    ]
}

/// Develops a 10-bit Log RGB frame (`[0..1023]` per channel) into a graded 8-bit sRGB frame
/// through `aces_cct_decode_rgb` / inverse HLG / inverse Apple Log -> `ap1_to_srgb_linear` ->
/// `film_grade_image` (`S7b`).
///
/// The input `log_rgb10` slice is borrowed immutably so the original Log negative is never modified.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if dimensions are zero, `log_rgb10.len()` does not
/// match `width * height * 3`, or any sample exceeds [`MAX_10BIT_CODE_VALUE`] (`1023`).
pub fn develop_log_frame_10bit_to_graded_rgb8(
    log_rgb10: &[u16],
    width: u32,
    height: u32,
    transfer: LogTransferKind,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    frame_index: u64,
) -> Result<Vec<u8>, CaptureError> {
    if width == 0 || height == 0 {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("log video frame dimensions must be > 0, got {width}x{height}"),
        ));
    }
    let expected_len = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(RGB_CHANNELS);
    if log_rgb10.len() != expected_len {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!(
                "10-bit log frame sample count mismatch: got {}, expected {expected_len}",
                log_rgb10.len()
            ),
        ));
    }

    let mut srgb8 = Vec::with_capacity(expected_len);
    for pixel in log_rgb10.as_chunks::<RGB_CHANNELS>().0 {
        if pixel[0] > MAX_10BIT_CODE_VALUE
            || pixel[1] > MAX_10BIT_CODE_VALUE
            || pixel[2] > MAX_10BIT_CODE_VALUE
        {
            return Err(CaptureError::new(
                CaptureErrorKind::InvalidInput,
                format!(
                    "10-bit log sample out of range 0..={MAX_10BIT_CODE_VALUE}: [{}, {}, {}]",
                    pixel[0], pixel[1], pixel[2]
                ),
            ));
        }
        let norm = [
            f32::from(pixel[0]) / MAX_10BIT_CODE_VALUE_F32,
            f32::from(pixel[1]) / MAX_10BIT_CODE_VALUE_F32,
            f32::from(pixel[2]) / MAX_10BIT_CODE_VALUE_F32,
        ];
        let srgb_linear = match transfer {
            LogTransferKind::AcesCctAp1 => {
                let ap1_linear = aces_cct_decode_rgb(norm);
                ap1_to_srgb_linear(ap1_linear)
            }
            LogTransferKind::Hlg10Bt2020 => {
                let bt2020 = [
                    decode_hlg_channel(norm[0]),
                    decode_hlg_channel(norm[1]),
                    decode_hlg_channel(norm[2]),
                ];
                bt2020_linear_to_srgb_linear(bt2020)
            }
            LogTransferKind::AppleLogBt2020 => {
                let bt2020 = [
                    decode_apple_log_channel(norm[0]),
                    decode_apple_log_channel(norm[1]),
                    decode_apple_log_channel(norm[2]),
                ];
                bt2020_linear_to_srgb_linear(bt2020)
            }
        };
        srgb8.push(linear_srgb_channel_to_u8(srgb_linear[0]));
        srgb8.push(linear_srgb_channel_to_u8(srgb_linear[1]));
        srgb8.push(linear_srgb_channel_to_u8(srgb_linear[2]));
    }

    grade_video_frame_rgb(&srgb8, width, height, recipe, stock_id, frame_index)
}

/// Develops a sequence of 10-bit Log frames into graded 8-bit sRGB frames without mutating
/// the original Log clip frames (`S7b`).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if `frames_rgb10` is empty or any frame is invalid.
pub fn develop_log_clip_frames(
    frames_rgb10: &[Vec<u16>],
    width: u32,
    height: u32,
    transfer: LogTransferKind,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<Vec<Vec<u8>>, CaptureError> {
    if frames_rgb10.is_empty() {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            "cannot develop an empty log video clip",
        ));
    }
    let mut graded_frames = Vec::with_capacity(frames_rgb10.len());
    for (idx, frame) in frames_rgb10.iter().enumerate() {
        graded_frames.push(develop_log_frame_10bit_to_graded_rgb8(
            frame, width, height, transfer, recipe, stock_id, idx as u64,
        )?);
    }
    Ok(graded_frames)
}

#[cfg(test)]
#[path = "video_pipeline_tests.rs"]
mod tests;
