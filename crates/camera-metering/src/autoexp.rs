//! Clean-room asymmetric temporal-IIR video auto-exposure metering.
//!
//! Accumulates a 256-bin `log2` luminance histogram over `[-15.0, +5.0]` EV using `wide::f32x8`
//! SIMD while rejecting bin-0 black/border/non-finite pixels, tracks the scene geometric-mean
//! luminance through an asymmetric continuous-time exponential IIR filter
//! `alpha = 1.0 - (-dt_s * rate).exp()` with independent brightening (`rate_up_hz`) and
//! darkening (`rate_down_hz`) adaptation rates, and outputs bounded EV compensation and linear
//! exposure gain toward `0.18` middle gray.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use wide::f32x8;

use crate::awb::{LUMA_B, LUMA_G, LUMA_R};

/// Number of histogram bins (`256`: bin `0` collects rejected black/sub-floor/non-finite pixels;
/// bins `1..=255` span `[min_log2_ev, max_log2_ev]`).
pub const AUTOEXP_HISTOGRAM_BINS: usize = 256;
/// Default minimum scene luminance in `log2` EV (`-15.0` EV, roughly `3.05e-5` linear).
pub const DEFAULT_MIN_LOG2_EV: f32 = -15.0;
/// Default maximum scene luminance in `log2` EV (`+5.0` EV = `32.0` linear).
pub const DEFAULT_MAX_LOG2_EV: f32 = 5.0;
/// Default target linear middle-gray reflectance (`0.18`, Zone V).
pub const DEFAULT_TARGET_MIDDLE_GRAY: f32 = 0.18;
/// Default upward luminance adaptation rate in Hz when the scene brightens (`measured > smoothed`).
pub const DEFAULT_RATE_UP_HZ: f32 = 2.5;
/// Default downward luminance adaptation rate in Hz when the scene darkens (`measured < smoothed`).
pub const DEFAULT_RATE_DOWN_HZ: f32 = 1.0;
/// Default minimum bounded exposure compensation delta in EV stops (`-4.0` EV).
pub const DEFAULT_MIN_EV_COMP: f32 = -4.0;
/// Default maximum bounded exposure compensation delta in EV stops (`+4.0` EV).
pub const DEFAULT_MAX_EV_COMP: f32 = 4.0;

const SIMD_LANES: usize = 8;
const ACTIVE_BIN_START: usize = 1;
const ACTIVE_BIN_MAX_OFFSET: f32 = 254.0;
const MIN_LOG2_EV_SPAN: f32 = 1.0;
const MIN_CONFIG_LOG2_EV: f32 = -30.0;
const MAX_CONFIG_MIN_LOG2_EV: f32 = 20.0;
const MAX_CONFIG_LOG2_EV: f32 = 30.0;
const MIN_TARGET_LUMA: f32 = 1.0e-4;
const MAX_TARGET_LUMA: f32 = 1.0;
const MAX_ADAPT_RATE_HZ: f32 = 60.0;
const MAX_ABS_EV_BOUND: f32 = 16.0;
const SRGB_CUTOFF: f32 = 0.04045;
const SRGB_LINEAR_DIVISOR: f32 = 12.92;
const SRGB_GAMMA_OFFSET: f32 = 0.055;
const SRGB_GAMMA_SCALE: f32 = 1.055;
const SRGB_GAMMA_EXP: f32 = 2.4;
const U8_MAX_F32: f32 = 255.0;
const HALF_ROUND: f32 = 0.5;
const BIN_BLOCKS_8: usize = AUTOEXP_HISTOGRAM_BINS / SIMD_LANES;

/// Configuration for [`TemporalAutoExposureState`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TemporalAutoExposureConfig {
    /// Minimum `log2` luminance tracked in bin `1` (pixels at or below `2^min_log2_ev` go to
    /// rejected bin `0`). Defaults to [`DEFAULT_MIN_LOG2_EV`] (`-15.0`).
    pub min_log2_ev: f32,
    /// Maximum `log2` luminance tracked in bin `255`. Defaults to [`DEFAULT_MAX_LOG2_EV`] (`+5.0`).
    pub max_log2_ev: f32,
    /// Target linear luminance (middle gray). Defaults to [`DEFAULT_TARGET_MIDDLE_GRAY`] (`0.18`).
    pub target_middle_gray: f32,
    /// Continuous-time IIR adaptation rate in Hz when scene luminance increases
    /// (`measured_log2 > smoothed_log2`). Defaults to [`DEFAULT_RATE_UP_HZ`] (`2.5`).
    pub rate_up_hz: f32,
    /// Continuous-time IIR adaptation rate in Hz when scene luminance decreases
    /// (`measured_log2 < smoothed_log2`). Defaults to [`DEFAULT_RATE_DOWN_HZ`] (`1.0`).
    pub rate_down_hz: f32,
    /// Lower bound on returned exposure compensation in EV stops. Defaults to [`DEFAULT_MIN_EV_COMP`].
    pub min_ev_delta: f32,
    /// Upper bound on returned exposure compensation in EV stops. Defaults to [`DEFAULT_MAX_EV_COMP`].
    pub max_ev_delta: f32,
}

impl Default for TemporalAutoExposureConfig {
    fn default() -> Self {
        Self {
            min_log2_ev: DEFAULT_MIN_LOG2_EV,
            max_log2_ev: DEFAULT_MAX_LOG2_EV,
            target_middle_gray: DEFAULT_TARGET_MIDDLE_GRAY,
            rate_up_hz: DEFAULT_RATE_UP_HZ,
            rate_down_hz: DEFAULT_RATE_DOWN_HZ,
            min_ev_delta: DEFAULT_MIN_EV_COMP,
            max_ev_delta: DEFAULT_MAX_EV_COMP,
        }
    }
}

impl TemporalAutoExposureConfig {
    /// Returns a finite, invariant-preserving copy of this configuration.
    #[must_use]
    pub fn sanitized(self) -> Self {
        let min_ev = if self.min_log2_ev.is_finite() {
            self.min_log2_ev
                .clamp(MIN_CONFIG_LOG2_EV, MAX_CONFIG_MIN_LOG2_EV)
        } else {
            DEFAULT_MIN_LOG2_EV
        };
        let max_ev = if self.max_log2_ev.is_finite() {
            self.max_log2_ev
                .clamp(min_ev + MIN_LOG2_EV_SPAN, MAX_CONFIG_LOG2_EV)
                .max(min_ev + MIN_LOG2_EV_SPAN)
        } else {
            DEFAULT_MAX_LOG2_EV.max(min_ev + MIN_LOG2_EV_SPAN)
        };
        let target_gray = if self.target_middle_gray.is_finite() && self.target_middle_gray > 0.0 {
            self.target_middle_gray
                .clamp(MIN_TARGET_LUMA, MAX_TARGET_LUMA)
        } else {
            DEFAULT_TARGET_MIDDLE_GRAY
        };
        let rate_up = if self.rate_up_hz.is_finite() {
            self.rate_up_hz.clamp(0.0, MAX_ADAPT_RATE_HZ)
        } else {
            DEFAULT_RATE_UP_HZ
        };
        let rate_down = if self.rate_down_hz.is_finite() {
            self.rate_down_hz.clamp(0.0, MAX_ADAPT_RATE_HZ)
        } else {
            DEFAULT_RATE_DOWN_HZ
        };
        let min_delta = if self.min_ev_delta.is_finite() {
            self.min_ev_delta.clamp(-MAX_ABS_EV_BOUND, MAX_ABS_EV_BOUND)
        } else {
            DEFAULT_MIN_EV_COMP
        };
        let max_delta = if self.max_ev_delta.is_finite() {
            self.max_ev_delta
                .clamp(-MAX_ABS_EV_BOUND, MAX_ABS_EV_BOUND)
                .max(min_delta)
        } else {
            DEFAULT_MAX_EV_COMP.max(min_delta)
        };
        Self {
            min_log2_ev: min_ev,
            max_log2_ev: max_ev,
            target_middle_gray: target_gray,
            rate_up_hz: rate_up,
            rate_down_hz: rate_down,
            min_ev_delta: min_delta,
            max_ev_delta: max_delta,
        }
    }

    #[inline]
    fn ev_span(self) -> f32 {
        (self.max_log2_ev - self.min_log2_ev).max(MIN_LOG2_EV_SPAN)
    }

    #[inline]
    fn target_log2_luma(self) -> f32 {
        self.target_middle_gray.log2()
    }
}

/// Output of one [`TemporalAutoExposureState`] update step.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TemporalAutoExposureReading {
    /// Instantaneous geometric-mean scene luminance (`log2` EV) of active non-black pixels.
    pub measured_log2_luma: f32,
    /// Temporally filtered `log2` luminance after applying the asymmetric exponential IIR.
    pub smoothed_log2_luma: f32,
    /// Bounded exposure compensation in EV stops (`[min_ev_delta, max_ev_delta]`) toward
    /// `target_middle_gray`.
    pub exposure_delta_ev: f32,
    /// Linear multiplicative gain (`2.0_f32.powf(exposure_delta_ev)`).
    pub linear_gain: f32,
    /// Number of valid non-black pixels accumulated in bins `1..=255`.
    pub active_pixel_count: u64,
    /// Number of black, sub-floor, or non-finite pixels rejected into bin `0`.
    pub rejected_black_count: u64,
}

/// Asymmetric temporal-IIR video auto-exposure state machine.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TemporalAutoExposureState {
    config: TemporalAutoExposureConfig,
    smoothed_log2_luma: f32,
    initialized: bool,
}

impl Default for TemporalAutoExposureState {
    fn default() -> Self {
        Self::new(TemporalAutoExposureConfig::default())
    }
}

impl TemporalAutoExposureState {
    /// Creates an uninitialized auto-exposure state with `config`.
    #[must_use]
    pub fn new(config: TemporalAutoExposureConfig) -> Self {
        let clean = config.sanitized();
        Self {
            config: clean,
            smoothed_log2_luma: clean.target_log2_luma(),
            initialized: false,
        }
    }

    /// Resets the temporal filter so the next valid frame initializes immediately without lag.
    pub fn reset(&mut self) {
        self.smoothed_log2_luma = self.config.target_log2_luma();
        self.initialized = false;
    }

    /// Returns the current bounded EV compensation delta toward `target_middle_gray`.
    #[must_use]
    pub fn current_ev_delta(&self) -> f32 {
        (self.config.target_log2_luma() - self.smoothed_log2_luma)
            .clamp(self.config.min_ev_delta, self.config.max_ev_delta)
    }

    /// Returns the current bounded linear exposure gain (`2.0_f32.powf(current_ev_delta())`).
    #[must_use]
    pub fn current_linear_gain(&self) -> f32 {
        2.0_f32.powf(self.current_ev_delta())
    }

    /// Updates the asymmetric exponential IIR from a pre-accumulated 256-bin `log2` luminance
    /// histogram and frame delta `dt_s` (seconds).
    #[must_use]
    pub fn update_from_histogram(
        &mut self,
        histogram: &[u32; AUTOEXP_HISTOGRAM_BINS],
        dt_s: f32,
    ) -> TemporalAutoExposureReading {
        let (measured_opt, active_pixel_count, rejected_black_count) =
            mean_log2_luma_from_histogram(histogram, self.config);
        let Some(measured_log2_luma) = measured_opt else {
            let exposure_delta_ev = self.current_ev_delta();
            return TemporalAutoExposureReading {
                measured_log2_luma: self.smoothed_log2_luma,
                smoothed_log2_luma: self.smoothed_log2_luma,
                exposure_delta_ev,
                linear_gain: self.current_linear_gain(),
                active_pixel_count,
                rejected_black_count,
            };
        };

        let safe_dt = if dt_s.is_finite() && dt_s > 0.0 {
            dt_s
        } else {
            0.0
        };
        if self.initialized {
            let rate = if measured_log2_luma > self.smoothed_log2_luma {
                self.config.rate_up_hz
            } else {
                self.config.rate_down_hz
            };
            let alpha = (1.0 - (-safe_dt * rate).exp()).clamp(0.0, 1.0);
            self.smoothed_log2_luma += alpha * (measured_log2_luma - self.smoothed_log2_luma);
        } else {
            self.smoothed_log2_luma = measured_log2_luma;
            self.initialized = true;
        }

        let exposure_delta_ev = self.current_ev_delta();
        TemporalAutoExposureReading {
            measured_log2_luma,
            smoothed_log2_luma: self.smoothed_log2_luma,
            exposure_delta_ev,
            linear_gain: self.current_linear_gain(),
            active_pixel_count,
            rejected_black_count,
        }
    }

    /// Accumulates a 256-bin `log2` luminance histogram from packed `RGB8` sRGB pixels via
    /// `wide::f32x8` SIMD and advances the asymmetric temporal IIR by `dt_s` seconds.
    #[must_use]
    pub fn update_srgb8(&mut self, rgb_bytes: &[u8], dt_s: f32) -> TemporalAutoExposureReading {
        let hist = accumulate_log2_luma_histogram_srgb8(rgb_bytes, self.config);
        self.update_from_histogram(&hist, dt_s)
    }

    /// Accumulates a 256-bin `log2` luminance histogram from scene-linear `RGB` `[f32; 3]`
    /// pixels via `wide::f32x8` SIMD and advances the asymmetric temporal IIR by `dt_s` seconds.
    #[must_use]
    pub fn update_linear_rgb(
        &mut self,
        linear_rgb: &[[f32; 3]],
        dt_s: f32,
    ) -> TemporalAutoExposureReading {
        let hist = accumulate_log2_luma_histogram_linear_rgb(linear_rgb, self.config);
        self.update_from_histogram(&hist, dt_s)
    }
}

fn srgb8_to_linear_lut() -> &'static [f32; AUTOEXP_HISTOGRAM_BINS] {
    static LUT: OnceLock<[f32; AUTOEXP_HISTOGRAM_BINS]> = OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|i| {
            let norm = f32::from(u8::try_from(i).unwrap_or(0)) / U8_MAX_F32;
            if norm <= SRGB_CUTOFF {
                norm / SRGB_LINEAR_DIVISOR
            } else {
                ((norm + SRGB_GAMMA_OFFSET) / SRGB_GAMMA_SCALE).powf(SRGB_GAMMA_EXP)
            }
        })
    })
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bin index is strictly clamped to 0..=255 before casting to usize"
)]
fn luma_scalar_to_bin(luma: f32, min_linear_luma: f32, min_log2_ev: f32, bin_scale: f32) -> usize {
    if !luma.is_finite() || luma <= min_linear_luma {
        return 0;
    }
    let off = ((luma.log2() - min_log2_ev) * bin_scale).clamp(0.0, ACTIVE_BIN_MAX_OFFSET);
    ((off + 1.0 + HALF_ROUND) as usize).min(AUTOEXP_HISTOGRAM_BINS - 1)
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "SIMD bin lanes are strictly clamped to 0..=255 before casting to usize"
)]
fn accumulate_luma_block_simd(
    luma_v: f32x8,
    min_linear_v: f32x8,
    max_finite_v: f32x8,
    min_ev_v: f32x8,
    scale_v: f32x8,
    hist: &mut [u32; AUTOEXP_HISTOGRAM_BINS],
) {
    let valid = luma_v.simd_gt(min_linear_v) & luma_v.simd_le(max_finite_v);
    let safe_luma = valid.select(luma_v, f32x8::ONE);
    let log2_v = safe_luma.ln() * f32x8::splat(std::f32::consts::LOG2_E);
    let off_v = ((log2_v - min_ev_v) * scale_v)
        .max(f32x8::ZERO)
        .min(f32x8::splat(ACTIVE_BIN_MAX_OFFSET));
    let bin_v = valid.select(off_v + f32x8::splat(1.0 + HALF_ROUND), f32x8::ZERO);
    for lane_bin in bin_v.to_array() {
        let idx = (lane_bin as usize).min(AUTOEXP_HISTOGRAM_BINS - 1);
        hist[idx] = hist[idx].saturating_add(1);
    }
}

/// Accumulates a 256-bin `log2` luminance histogram from scene-linear `RGB` `[f32; 3]` pixels
/// using `wide::f32x8` SIMD, mapping black/sub-floor/non-finite samples into rejected bin `0`.
#[must_use]
pub fn accumulate_log2_luma_histogram_linear_rgb(
    linear_rgb: &[[f32; 3]],
    config: TemporalAutoExposureConfig,
) -> [u32; AUTOEXP_HISTOGRAM_BINS] {
    let cfg = config.sanitized();
    let min_linear = 2.0_f32.powf(cfg.min_log2_ev);
    let bin_scale = ACTIVE_BIN_MAX_OFFSET / cfg.ev_span();
    let red_w = f32x8::splat(LUMA_R);
    let green_w = f32x8::splat(LUMA_G);
    let blue_w = f32x8::splat(LUMA_B);
    let min_linear_v = f32x8::splat(min_linear);
    let max_finite_v = f32x8::splat(f32::MAX);
    let min_ev_v = f32x8::splat(cfg.min_log2_ev);
    let scale_v = f32x8::splat(bin_scale);

    let mut hist = [0_u32; AUTOEXP_HISTOGRAM_BINS];
    let (blocks, tail) = linear_rgb.as_chunks::<SIMD_LANES>();
    for blk in blocks {
        let r_v = f32x8::from(blk.map(|p| p[0]));
        let g_v = f32x8::from(blk.map(|p| p[1]));
        let b_v = f32x8::from(blk.map(|p| p[2]));
        let luma_v = red_w * r_v + green_w * g_v + blue_w * b_v;
        accumulate_luma_block_simd(
            luma_v,
            min_linear_v,
            max_finite_v,
            min_ev_v,
            scale_v,
            &mut hist,
        );
    }
    for &[r, g, b] in tail {
        let luma = LUMA_R * r + LUMA_G * g + LUMA_B * b;
        let idx = luma_scalar_to_bin(luma, min_linear, cfg.min_log2_ev, bin_scale);
        hist[idx] = hist[idx].saturating_add(1);
    }
    hist
}

/// Accumulates a 256-bin `log2` luminance histogram from packed `RGB8` sRGB pixels using a
/// precomputed IEC 61966-2-1 EOTF LUT and `wide::f32x8` SIMD.
#[must_use]
pub fn accumulate_log2_luma_histogram_srgb8(
    rgb_bytes: &[u8],
    config: TemporalAutoExposureConfig,
) -> [u32; AUTOEXP_HISTOGRAM_BINS] {
    let cfg = config.sanitized();
    let lut = srgb8_to_linear_lut();
    let min_linear = 2.0_f32.powf(cfg.min_log2_ev);
    let bin_scale = ACTIVE_BIN_MAX_OFFSET / cfg.ev_span();
    let red_w = f32x8::splat(LUMA_R);
    let green_w = f32x8::splat(LUMA_G);
    let blue_w = f32x8::splat(LUMA_B);
    let min_linear_v = f32x8::splat(min_linear);
    let max_finite_v = f32x8::splat(f32::MAX);
    let min_ev_v = f32x8::splat(cfg.min_log2_ev);
    let scale_v = f32x8::splat(bin_scale);

    let mut hist = [0_u32; AUTOEXP_HISTOGRAM_BINS];
    let pixels = rgb_bytes.as_chunks::<3>().0;
    let (blocks, tail) = pixels.as_chunks::<SIMD_LANES>();
    for blk in blocks {
        let r_v = f32x8::from(blk.map(|p| lut[usize::from(p[0])]));
        let g_v = f32x8::from(blk.map(|p| lut[usize::from(p[1])]));
        let b_v = f32x8::from(blk.map(|p| lut[usize::from(p[2])]));
        let luma_v = red_w * r_v + green_w * g_v + blue_w * b_v;
        accumulate_luma_block_simd(
            luma_v,
            min_linear_v,
            max_finite_v,
            min_ev_v,
            scale_v,
            &mut hist,
        );
    }
    for &[r, g, b] in tail {
        let luma = LUMA_R * lut[usize::from(r)]
            + LUMA_G * lut[usize::from(g)]
            + LUMA_B * lut[usize::from(b)];
        let idx = luma_scalar_to_bin(luma, min_linear, cfg.min_log2_ev, bin_scale);
        hist[idx] = hist[idx].saturating_add(1);
    }
    hist
}

/// Computes `(mean_log2_luma, active_pixel_count, rejected_black_count)` from `histogram`,
/// rejecting bin `0` black pixels and accumulating bins `1..=255` via `wide::f32x8` SIMD.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "normalized histogram weights in (0, 1] and 0..255 bin indices fit cleanly in f32"
)]
pub fn mean_log2_luma_from_histogram(
    histogram: &[u32; AUTOEXP_HISTOGRAM_BINS],
    config: TemporalAutoExposureConfig,
) -> (Option<f32>, u64, u64) {
    let cfg = config.sanitized();
    let rejected_black = u64::from(histogram[0]);
    let active_count: u64 = histogram[ACTIVE_BIN_START..]
        .iter()
        .map(|&count| u64::from(count))
        .sum();
    if active_count == 0 {
        return (None, 0, rejected_black);
    }

    let inv_active = (1.0 / (active_count as f64)) as f32;
    let ev_step = cfg.ev_span() / ACTIVE_BIN_MAX_OFFSET;
    let inv_active_v = f32x8::splat(inv_active);
    let min_ev_v = f32x8::splat(cfg.min_log2_ev);
    let step_v = f32x8::splat(ev_step);
    let mut acc_ev = f32x8::ZERO;

    for blk_idx in 0..BIN_BLOCKS_8 {
        let base = blk_idx * SIMD_LANES;
        let counts_arr: [f32; SIMD_LANES] = std::array::from_fn(|lane| {
            let bin = base + lane;
            if bin == 0 { 0.0 } else { histogram[bin] as f32 }
        });
        let offsets_arr: [f32; SIMD_LANES] = std::array::from_fn(|lane| {
            let bin = base + lane;
            if bin == 0 {
                0.0
            } else {
                (bin - ACTIVE_BIN_START) as f32
            }
        });
        let prob_v = f32x8::from(counts_arr) * inv_active_v;
        let bin_ev_v = min_ev_v + f32x8::from(offsets_arr) * step_v;
        acc_ev += prob_v * bin_ev_v;
    }

    (Some(acc_ev.reduce_add()), active_count, rejected_black)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIDDLE_GRAY_SRGB8: u8 = 117;
    const FRAME_DT_30FPS_S: f32 = 1.0 / 30.0;
    const EV_BIN_TOLERANCE: f32 = 0.02;
    const STEP_DT_S: f32 = 0.25;
    const BRIGHT_LINEAR_GRAY: f32 = 0.72;
    const DARK_LINEAR_GRAY: f32 = 0.045;
    const MID_LINEAR_GRAY: f32 = 0.18;

    #[test]
    fn middle_gray_targets_near_zero_ev_and_rejects_black_letterbox_pixels() {
        let mut linear = vec![[MID_LINEAR_GRAY; 3]; 128];
        linear.extend(std::iter::repeat_n([0.0, 0.0, 0.0], 120));
        linear.push([f32::NAN, 0.2, 0.2]);
        linear.push([f32::INFINITY, 0.2, 0.2]);
        linear.push([-1.0, -1.0, -1.0]);
        linear.extend(std::iter::repeat_n([1.0e-7; 3], 5));

        let mut ae = TemporalAutoExposureState::default();
        let reading = ae.update_linear_rgb(&linear, FRAME_DT_30FPS_S);
        assert_eq!(reading.active_pixel_count, 128);
        assert_eq!(reading.rejected_black_count, 128);
        assert!(
            reading.exposure_delta_ev.abs() <= EV_BIN_TOLERANCE,
            "18% linear gray should yield ~0 EV delta even with 50% black border, got {}",
            reading.exposure_delta_ev
        );
        assert!((reading.linear_gain - 1.0).abs() <= EV_BIN_TOLERANCE);

        let srgb_gray = vec![MIDDLE_GRAY_SRGB8; 37 * 3];
        let mut srgb_ae = TemporalAutoExposureState::default();
        let srgb_reading = srgb_ae.update_srgb8(&srgb_gray, FRAME_DT_30FPS_S);
        assert_eq!(srgb_reading.active_pixel_count, 37);
        assert_eq!(srgb_reading.rejected_black_count, 0);
        assert!(srgb_reading.exposure_delta_ev.abs() <= 0.05);
    }

    #[test]
    fn asymmetric_iir_adapts_faster_on_brightening_than_darkening_and_bounds_gain() {
        let cfg = TemporalAutoExposureConfig {
            rate_up_hz: 4.0,
            rate_down_hz: 0.5,
            min_ev_delta: -2.0,
            max_ev_delta: 2.0,
            ..TemporalAutoExposureConfig::default()
        };
        let mid_frame = vec![[MID_LINEAR_GRAY; 3]; 32];
        let bright_frame = vec![[BRIGHT_LINEAR_GRAY; 3]; 32];
        let dark_frame = vec![[DARK_LINEAR_GRAY; 3]; 32];

        let mut up_ae = TemporalAutoExposureState::new(cfg);
        let init_up = up_ae.update_linear_rgb(&mid_frame, STEP_DT_S);
        let step_up = up_ae.update_linear_rgb(&bright_frame, STEP_DT_S);
        let delta_up = (step_up.smoothed_log2_luma - init_up.smoothed_log2_luma).abs();

        let mut down_ae = TemporalAutoExposureState::new(cfg);
        let init_down = down_ae.update_linear_rgb(&mid_frame, STEP_DT_S);
        let step_down = down_ae.update_linear_rgb(&dark_frame, STEP_DT_S);
        let delta_down = (step_down.smoothed_log2_luma - init_down.smoothed_log2_luma).abs();

        assert!(
            delta_up > delta_down * 3.0,
            "rate_up_hz=4.0 must converge much faster than rate_down_hz=0.5 (delta_up={delta_up}, delta_down={delta_down})"
        );

        let extreme_bright = vec![[24.0_f32; 3]; 16];
        let mut clamp_ae = TemporalAutoExposureState::new(cfg);
        let clamped = clamp_ae.update_linear_rgb(&extreme_bright, STEP_DT_S);
        assert!((clamped.exposure_delta_ev - (-2.0)).abs() <= 1e-6);
        assert!((clamped.linear_gain - 0.25).abs() <= 1e-6);
    }

    #[test]
    fn empty_or_all_black_frames_and_invalid_dt_preserve_finite_state() {
        let mut ae = TemporalAutoExposureState::default();
        let empty = ae.update_srgb8(&[], FRAME_DT_30FPS_S);
        assert!(!ae.initialized);
        assert_eq!(empty.active_pixel_count, 0);
        assert!((empty.exposure_delta_ev - 0.0).abs() <= 1e-6);

        let dark_scene = vec![[DARK_LINEAR_GRAY; 3]; 19];
        let first = ae.update_linear_rgb(&dark_scene, f32::NAN);
        assert!(ae.initialized);
        assert!(first.exposure_delta_ev.is_finite() && first.exposure_delta_ev > 1.5);

        let black_scene = vec![[0.0_f32; 3]; 19];
        let held = ae.update_linear_rgb(&black_scene, FRAME_DT_30FPS_S);
        assert_eq!(held.active_pixel_count, 0);
        assert_eq!(held.rejected_black_count, 19);
        assert!((held.smoothed_log2_luma - first.smoothed_log2_luma).abs() <= 1e-6);

        let bright_scene = vec![[BRIGHT_LINEAR_GRAY; 3]; 19];
        for bad_dt in [0.0_f32, -0.5, f32::NAN] {
            let held_dt = ae.update_linear_rgb(&bright_scene, bad_dt);
            assert!((held_dt.smoothed_log2_luma - first.smoothed_log2_luma).abs() <= 1e-6);
        }
    }
}
