//! Real-time camera exposure, color, white-balance, and focus metering using `gpu-compute` WGSL
//! compute shaders and `wide::f32x8` SIMD.
//!
//! # Example
//!
//! ```rust
//! use camera_metering::{
//!     AwbMethod, CameraMeteringError, compute_frame_metering, compute_spot_meter_exposure_ev,
//! };
//!
//! let mid_grey = vec![117_u8; 16 * 16 * 3];
//! assert_eq!(compute_spot_meter_exposure_ev(&mid_grey, 16, 16, 0.5, 0.5, 0.1), 0.0);
//! let m = compute_frame_metering(&mid_grey, 16, 16, AwbMethod::GrayWorld)?;
//! assert_eq!(m.luma_histogram[117], 256);
//! assert_eq!(m.vectorscope_bins.len(), 64 * 64);
//! # Ok::<(), CameraMeteringError>(())
//! ```

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod autoexp;
mod awb;
mod bounded_ae;
mod error;
mod focus_and_spot;
#[cfg(feature = "gpu")]
mod gpu;
mod histogram;
mod vectorscope;

/// Embedded `wgsl-tmpl` compute shader module for `scopes_accumulate.tmpl.wgsl`.
#[cfg(feature = "gpu")]
pub mod shaders {
    include!(concat!(env!("OUT_DIR"), "/metering_shaders.rs"));
}

pub use autoexp::{
    AUTOEXP_HISTOGRAM_BINS, DEFAULT_MAX_EV_COMP, DEFAULT_MAX_LOG2_EV, DEFAULT_MIN_EV_COMP,
    DEFAULT_MIN_LOG2_EV, DEFAULT_RATE_DOWN_HZ, DEFAULT_RATE_UP_HZ, DEFAULT_TARGET_MIDDLE_GRAY,
    TemporalAutoExposureConfig, TemporalAutoExposureReading, TemporalAutoExposureState,
    accumulate_log2_luma_histogram_linear_rgb, accumulate_log2_luma_histogram_srgb8,
    mean_log2_luma_from_histogram,
};
pub use awb::{
    AwbEstimate, AwbGains, AwbMethod, BoundingBox, calculate_awb_gains,
    estimate_awb_kelvin_and_tint,
};
pub use bounded_ae::{
    AutoExposureLimits, CLAMP_RELEASE_HYSTERESIS_RATIO, DEFAULT_HANDHELD_SHUTTER_KNEE_NS,
    DEFAULT_RECIPROCAL_SAFETY_FACTOR, ExposurePair, FALLBACK_TARGET_LUMA_Y, LUMA_SAMPLE_GRID_STEPS,
    MAX_LUMA_RATIO_STEP, MAX_TARGET_LUMA_Y, MIN_LUMA_RATIO_STEP, MIN_MEASURED_LUMA_Y,
    MIN_TARGET_LUMA_Y, NEUTRAL_POST_RAW_SENSITIVITY_BOOST, NormalizedLumaRoi, SensorExposureBounds,
    effective_preview_iso, estimate_scene_metered_exposure_from_luma, evaluate_clamped_ae_release,
    resolve_auto_exposure_limit_exposure_nanos, resolve_bounded_auto_exposure, sample_y_plane_luma,
};
pub use error::CameraMeteringError;
pub use focus_and_spot::{
    FALSE_COLOR_CRUSH_MAX, FALSE_COLOR_HIGHLIGHT_MIN, FALSE_COLOR_MIDTONE_CENTER,
    FALSE_COLOR_MIDTONE_HALF_WIDTH, FALSE_COLOR_SHADOW_MAX, FALSE_COLOR_SHOULDER_MAX,
    FALSE_COLOR_SKIN_MAX, FALSE_COLOR_SKIN_MIN, PEAKING_NOISE_CORE_FLOOR,
    PEAKING_SENSITIVITY_SCALE, RANGEFINDER_DIAL_IDLE_EPSILON_M, RANGEFINDER_FOCUS_JUMP_RESET_M,
    RANGEFINDER_IDLE_PEAK_DECAY, RANGEFINDER_SCENE_CHANGE_REL_STEP, RANGEFINDER_SWEEP_PEAK_DECAY,
    RangefinderAlignment, SHARPNESS_NOISE_CORE_FLOOR, SPOT_METER_MAX_EV,
    SPOT_METER_MAX_RADIUS_NORM, SPOT_METER_MIN_EV, SPOT_METER_MIN_LINEAR_LUMA,
    SPOT_METER_MIN_RADIUS_NORM, SPOT_METER_TARGET_LINEAR_LUMA, SPOT_METER_THIRD_STOP_SCALE,
    ZEBRA_LUMA_THRESHOLD, apply_false_color_in_place, apply_focus_peaking_from_clean_source,
    apply_zebra_in_place, compute_central_patch_sharpness, compute_focus_peaking_mask,
    compute_rangefinder_alignment, compute_region_sobel_sharpness, compute_spot_meter_exposure_ev,
    decay_or_reset_rangefinder_peak,
};
#[cfg(feature = "gpu")]
pub use gpu::{
    MeteringGpuAccumulator, ScopesAccumulatePushConstants, accumulate_2d_scopes_counts_gpu,
    accumulate_2d_scopes_gpu,
};
pub use histogram::{
    CropRect, DEFAULT_SCOPE_MAX_DIM, FrameMetering, HISTOGRAM_BIN_COUNT, WAVEFORM_COLUMN_COUNT,
    WaveformColumnStats, compute_cropped_metering_downscaled, compute_frame_metering,
    compute_frame_metering_downscaled, compute_frame_metering_with_2d, downscale_rgb_for_scopes,
};
pub use vectorscope::{
    NormalizedScopes2dBins, RGB_PARADE_BIN_COUNT, RGB_PARADE_COLS, RGB_PARADE_LANE_COUNT,
    RGB_PARADE_PLANE_BINS, RGB_PARADE_ROWS, RawScopes2dCounts, SCOPE_LOG_DENSITY_GAIN,
    VECTORSCOPE_BIN_COUNT, VECTORSCOPE_CENTER_COORD, VECTORSCOPE_GRID_DIM,
    compute_2d_scopes_counts_rgb8_simd, compute_2d_scopes_rgb8_simd,
    compute_okab_vectorscope_bin_scalar, normalize_2d_scopes_counts,
    normalize_scope_counts_logarithmic,
};
