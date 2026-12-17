//! Real-time Frame Scopes (256-bin RGB/Luma Histogram, 64-column IRE Waveform, Clipping, Focus
//! Sharpness, Pre-Grain Focus Peaking, and AWB Telemetry) delegating to [`camera_metering`].

pub mod peaking;
pub mod spot_meter;
pub mod vectorscope;

use camera_metering::{
    CropRect, FrameMetering, WaveformColumnStats, compute_cropped_metering_downscaled,
    compute_frame_metering_with_2d, compute_rangefinder_alignment, estimate_awb_kelvin_and_tint,
};
pub use camera_metering::{
    DEFAULT_SCOPE_MAX_DIM, FALSE_COLOR_CRUSH_MAX, FALSE_COLOR_HIGHLIGHT_MIN,
    FALSE_COLOR_MIDTONE_CENTER, FALSE_COLOR_MIDTONE_HALF_WIDTH, FALSE_COLOR_SHADOW_MAX,
    FALSE_COLOR_SHOULDER_MAX, FALSE_COLOR_SKIN_MAX, FALSE_COLOR_SKIN_MIN, HISTOGRAM_BIN_COUNT,
    PEAKING_SENSITIVITY_SCALE, WAVEFORM_COLUMN_COUNT, ZEBRA_LUMA_THRESHOLD,
    compute_central_patch_sharpness, downscale_rgb_for_scopes,
};
pub use peaking::{
    PEAKING_NOISE_CORE_FLOOR, RANGEFINDER_DIAL_IDLE_EPSILON_M, RANGEFINDER_FOCUS_JUMP_RESET_M,
    RANGEFINDER_IDLE_PEAK_DECAY, RANGEFINDER_SCENE_CHANGE_REL_STEP, RANGEFINDER_SWEEP_PEAK_DECAY,
    SHARPNESS_NOISE_CORE_FLOOR, apply_focus_peaking_from_clean_source, compute_focus_peaking_mask,
    decay_or_reset_rangefinder_peak,
};
use serde::{Deserialize, Serialize};
pub use spot_meter::{
    SPOT_METER_MAX_EV, SPOT_METER_MAX_RADIUS_NORM, SPOT_METER_MIN_EV, SPOT_METER_MIN_LINEAR_LUMA,
    SPOT_METER_MIN_RADIUS_NORM, SPOT_METER_TARGET_LINEAR_LUMA, SPOT_METER_THIRD_STOP_SCALE,
    compute_spot_meter_exposure_ev,
};
pub use vectorscope::{
    NormalizedScopes2dBins, RGB_PARADE_BIN_COUNT, RGB_PARADE_COLS, RGB_PARADE_LANE_COUNT,
    RGB_PARADE_PLANE_BINS, RGB_PARADE_ROWS, RawScopes2dCounts, SCOPE_LOG_DENSITY_GAIN,
    VECTORSCOPE_BIN_COUNT, VECTORSCOPE_CENTER_COORD, VECTORSCOPE_GRID_DIM,
    compute_2d_scopes_counts_rgb8_simd, compute_2d_scopes_rgb8_simd,
    compute_okab_vectorscope_bin_scalar, normalize_2d_scopes_counts,
    normalize_scope_counts_logarithmic,
};

use crate::color_science::awb::AwbMethod;
#[cfg(test)]
use crate::constants::RGB_CHANNELS;
pub use crate::synthetic_scenes::{
    generate_synthetic_bayer_16bit_le, generate_synthetic_rgb_frame,
};

pub(crate) const ZEBRA_TIME_SPEED: f32 = 50.0;
pub(crate) const ZEBRA_STRIPE_PERIOD: f32 = 20.0;
pub(crate) const RECIPE_DEEP_LINK_PREFIX: &str = "filmic://recipe?json=";
const DAYLIGHT_REFERENCE_K: f32 = 5500.0;

/// Built-in physically-modeled synthetic test scenes for live viewfinder simulation and RAW pipeline testing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SyntheticScenePreset {
    /// Macbeth 24-patch color rendition chart, grayscale step wedge, skin-tone patch, and specular filament.
    ColorCheckerStudio,
    /// Rainy night street with high-contrast neon signage, specular reflections, and deep shadows.
    NeonNightStreet,
    /// Warm golden-hour portrait sphere at 1.2m focus plane with background bokeh highlights at 4.5m.
    GoldenHourPortrait,
    /// High-contrast brutalist concrete geometry with fine resolution grates and sunlight shafts.
    HighContrastArchitecture,
    /// Silver-gelatin darkroom still life with 11-zone tonal scale and metallic highlights.
    MonochromeStillLife,
}

impl SyntheticScenePreset {
    /// Returns all synthetic scene presets.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::ColorCheckerStudio,
            Self::NeonNightStreet,
            Self::GoldenHourPortrait,
            Self::HighContrastArchitecture,
            Self::MonochromeStillLife,
        ]
    }

    /// Human-readable title for the scene.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::ColorCheckerStudio => "ColorChecker Studio",
            Self::NeonNightStreet => "Neon Night Street",
            Self::GoldenHourPortrait => "Golden Hour Portrait",
            Self::HighContrastArchitecture => "Brutalist Sunlight",
            Self::MonochromeStillLife => "Zone System Still Life",
        }
    }
}

/// Auto white balance algorithm selection for live scopes and one-shot WB calibration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AwbAlgorithm {
    /// Standard Gray-World assumption across all pixels.
    GrayWorld,
    /// Weighted Gray-World excluding clipped and oversaturated pixels.
    WeightedGrayWorld,
    /// White-Patch global channel maximum normalization.
    WhitePatch,
}

impl From<AwbAlgorithm> for AwbMethod {
    fn from(value: AwbAlgorithm) -> Self {
        match value {
            AwbAlgorithm::GrayWorld => Self::GrayWorld,
            AwbAlgorithm::WeightedGrayWorld => Self::WeightedGrayWorld,
            AwbAlgorithm::WhitePatch => Self::WhitePatch,
        }
    }
}

/// Auto white balance channel gains and estimated correlated color temperature / tint.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AwbTelemetry {
    /// Red channel gain multiplier.
    pub r_gain: f32,
    /// Green channel gain multiplier.
    pub g_gain: f32,
    /// Blue channel gain multiplier.
    pub b_gain: f32,
    /// Estimated scene correlated color temperature in Kelvin (`2000.0..=12000.0`).
    pub estimated_temperature_k: f32,
    /// Estimated green/magenta tint (`-100.0..=100.0`).
    pub estimated_tint: f32,
}

/// Computes [`AwbTelemetry`] for an 8-bit RGB frame buffer.
#[must_use]
pub fn compute_awb_telemetry(
    rgb_bytes: &[u8],
    width: u32,
    algorithm: AwbAlgorithm,
) -> AwbTelemetry {
    let est = estimate_awb_kelvin_and_tint(rgb_bytes, width, algorithm.into());
    AwbTelemetry {
        r_gain: est.r_gain,
        g_gain: est.g_gain,
        b_gain: est.b_gain,
        estimated_temperature_k: est.estimated_temperature_k,
        estimated_tint: est.estimated_tint,
    }
}

/// Single vertical column summary of the IRE luminance & RGB parade waveform monitor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WaveformColumn {
    /// Normalized horizontal position in `[0.0, 1.0]`.
    pub x_norm: f32,
    /// Minimum luminance in `[0.0, 100.0]` IRE.
    pub min_ire: f32,
    /// 10th percentile luminance in `[0.0, 100.0]` IRE.
    pub p10_ire: f32,
    /// Median (50th percentile) luminance in `[0.0, 100.0]` IRE.
    pub median_ire: f32,
    /// 90th percentile luminance in `[0.0, 100.0]` IRE.
    pub p90_ire: f32,
    /// Maximum luminance in `[0.0, 100.0]` IRE.
    pub max_ire: f32,
    /// Mean red channel level in `[0.0, 100.0]` IRE.
    pub mean_r_ire: f32,
    /// Mean green channel level in `[0.0, 100.0]` IRE.
    pub mean_g_ire: f32,
    /// Mean blue channel level in `[0.0, 100.0]` IRE.
    pub mean_b_ire: f32,
}

impl From<WaveformColumnStats> for WaveformColumn {
    fn from(col: WaveformColumnStats) -> Self {
        Self {
            x_norm: col.x_norm,
            min_ire: col.min_ire,
            p10_ire: col.p10_ire,
            median_ire: col.median_ire,
            p90_ire: col.p90_ire,
            max_ire: col.max_ire,
            mean_r_ire: col.mean_r_ire,
            mean_g_ire: col.mean_g_ire,
            mean_b_ire: col.mean_b_ire,
        }
    }
}

/// Complete real-time scopes and exposure/focus telemetry for a frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameScopes {
    /// 256-bin Rec.709 luminance histogram.
    pub luma_histogram: Vec<u32>,
    /// 256-bin red channel histogram.
    pub red_histogram: Vec<u32>,
    /// 256-bin green channel histogram.
    pub green_histogram: Vec<u32>,
    /// 256-bin blue channel histogram.
    pub blue_histogram: Vec<u32>,
    /// 64-column IRE waveform distribution across the horizontal axis.
    pub waveform_columns: Vec<WaveformColumn>,
    /// Fraction of pixels (`0.0..=1.0`) clipped in deep shadows (`< 2%` luma).
    pub shadow_clipping_ratio: f32,
    /// Fraction of pixels (`0.0..=1.0`) clipped in highlights (`> 98%` luma).
    pub highlight_clipping_ratio: f32,
    /// Mean scene luminance in IRE (`0.0..=100.0`).
    pub mean_luma_ire: f32,
    /// Estimated scene dynamic range in EV stops.
    pub dynamic_range_stops: f32,
    /// Sobel edge sharpness score (`0.0..=100.0`) for manual focus assist.
    pub focus_sharpness_score: f32,
    /// Auto white balance estimated color temperature in Kelvin.
    pub estimated_temperature_k: f32,
    /// Auto white balance estimated tint (`-100.0..=100.0`).
    pub estimated_tint: f32,
    /// `64 × 64` (`4,096` bins) normalized `[0.0..1.0]` logarithmic Ottosson `OKab` polar vectorscope grid.
    #[serde(default)]
    pub vectorscope_bins: Vec<f32>,
    /// `3 × 64 × 64` (`12,288` bins) normalized `[0.0..1.0]` logarithmic 2D RGB parade density grid.
    #[serde(default)]
    pub rgb_parade_bins: Vec<f32>,
}

impl From<FrameMetering> for FrameScopes {
    fn from(m: FrameMetering) -> Self {
        Self {
            luma_histogram: m.luma_histogram,
            red_histogram: m.red_histogram,
            green_histogram: m.green_histogram,
            blue_histogram: m.blue_histogram,
            waveform_columns: m
                .waveform_columns
                .into_iter()
                .map(WaveformColumn::from)
                .collect(),
            shadow_clipping_ratio: m.shadow_clipping_ratio,
            highlight_clipping_ratio: m.highlight_clipping_ratio,
            mean_luma_ire: m.mean_luma_ire,
            dynamic_range_stops: m.dynamic_range_stops,
            focus_sharpness_score: m.focus_sharpness_score,
            estimated_temperature_k: m.estimated_temperature_k,
            estimated_tint: m.estimated_tint,
            vectorscope_bins: m.vectorscope_bins,
            rgb_parade_bins: m.rgb_parade_bins,
        }
    }
}

impl FrameScopes {
    /// Returns a zeroed [`FrameScopes`] used when an empty or invalid buffer is supplied.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            luma_histogram: vec![0; HISTOGRAM_BIN_COUNT],
            red_histogram: vec![0; HISTOGRAM_BIN_COUNT],
            green_histogram: vec![0; HISTOGRAM_BIN_COUNT],
            blue_histogram: vec![0; HISTOGRAM_BIN_COUNT],
            waveform_columns: Vec::new(),
            shadow_clipping_ratio: 0.0,
            highlight_clipping_ratio: 0.0,
            mean_luma_ire: 0.0,
            dynamic_range_stops: 0.0,
            focus_sharpness_score: 0.0,
            estimated_temperature_k: DAYLIGHT_REFERENCE_K,
            estimated_tint: 0.0,
            vectorscope_bins: Vec::new(),
            rgb_parade_bins: Vec::new(),
        }
    }
}

fn evaluate_2d_scopes_gpu_or_simd(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
) -> NormalizedScopes2dBins {
    #[cfg(not(target_arch = "wasm32"))]
    if (width as usize).saturating_mul(height as usize) >= crate::constants::GPU_SCOPES_MIN_PIXELS
        && crate::pipeline::grading::has_hardware_gpu_adapter()
        && let Some((pipeline, _)) = crate::pipeline::grading::try_get_compute_pipeline()
    {
        match pipeline.accumulate_2d_scopes_rgb8(rgb_bytes, width, height) {
            Ok(bins) => return bins,
            Err(err) => {
                log::debug!("GPU scopes_accumulate fallback to SIMD CPU: {err}");
            }
        }
    }
    compute_2d_scopes_rgb8_simd(rgb_bytes, width, height)
}

/// Computes [`FrameScopes`] on a downscaled copy of `rgb_bytes` (`<= max_dim × max_dim`) with
/// `awb_algorithm`.
#[must_use]
pub fn compute_frame_scopes_downscaled_with_awb(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
    max_dim: u32,
    awb_algorithm: AwbAlgorithm,
) -> FrameScopes {
    if width == 0 || height == 0 {
        return FrameScopes::empty();
    }
    let (downscaled, dst_w, dst_h) = downscale_rgb_for_scopes(rgb_bytes, width, height, max_dim);
    compute_frame_scopes(&downscaled, dst_w, dst_h, awb_algorithm)
        .unwrap_or_else(|_| FrameScopes::empty())
}

/// Computes [`FrameScopes`] on a downscaled copy of `rgb` (`<= max_scope_dim × max_scope_dim`)
/// using [`AwbAlgorithm::WeightedGrayWorld`] (`S1`).
#[must_use]
pub fn compute_frame_scopes_downscaled(
    rgb: &[u8],
    width: u32,
    height: u32,
    max_scope_dim: u32,
) -> FrameScopes {
    compute_frame_scopes_downscaled_with_awb(
        rgb,
        width,
        height,
        max_scope_dim,
        AwbAlgorithm::WeightedGrayWorld,
    )
}

/// Computes [`FrameScopes`] on a downscaled copy of `rgb` (`<= max_scope_dim × max_scope_dim`)
/// restricted to pixel sub-rectangle `rect` inside `(width, height)`.
#[must_use]
pub fn compute_cropped_frame_scopes_downscaled(
    rgb: &[u8],
    width: u32,
    height: u32,
    rect: crate::capture::transform::PixelRect,
    max_scope_dim: u32,
) -> FrameScopes {
    if width == 0 || height == 0 || rect.width == 0 || rect.height == 0 {
        return FrameScopes::empty();
    }
    if rect.x == 0 && rect.y == 0 && rect.width == width && rect.height == height {
        return compute_frame_scopes_downscaled(rgb, width, height, max_scope_dim);
    }
    let crop = CropRect {
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
    };
    FrameScopes::from(compute_cropped_metering_downscaled(
        rgb,
        width,
        height,
        crop,
        max_scope_dim,
    ))
}

/// Computes full [`FrameScopes`] from an 8-bit RGB buffer using [`AwbAlgorithm::WeightedGrayWorld`].
///
/// # Errors
///
/// Returns an error string if `width == 0`, `height == 0`, or `rgb_bytes.len() < width * height * 3`.
pub fn calculate_scopes_from_rgb(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
) -> Result<FrameScopes, String> {
    compute_frame_scopes(rgb_bytes, width, height, AwbAlgorithm::WeightedGrayWorld)
}

/// Computes full [`FrameScopes`] (histograms, 64-column IRE waveform, clipping, dynamic range,
/// Sobel sharpness, AWB telemetry, `64×64` `OKab` vectorscope, and `3×64×64` RGB parade).
///
/// # Errors
///
/// Returns an error string if `width == 0`, `height == 0`, or `rgb_bytes.len() < width * height * 3`.
pub fn compute_frame_scopes(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
    awb_algorithm: AwbAlgorithm,
) -> Result<FrameScopes, String> {
    compute_frame_metering_with_2d(
        rgb_bytes,
        width,
        height,
        awb_algorithm.into(),
        evaluate_2d_scopes_gpu_or_simd,
    )
    .map(FrameScopes::from)
    .map_err(|err| err.to_string())
}

/// Optical rangefinder split-image / ghost patch alignment state (`S5`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RangefinderPatchState {
    /// Signed normalized horizontal ghost displacement in `[-1.0, 1.0]` (`0.0` when aligned).
    pub offset_norm: f32,
    /// Current central-patch Sobel edge energy `S` (`0.0..=100.0`).
    pub current_sharpness: f32,
    /// Running peak central-patch Sobel edge energy `S_peak` (`>= current_sharpness`).
    pub peak_sharpness: f32,
    /// `true` when `(1.0 - S / S_peak) <= 0.05` (within 5% of peak sharpness).
    pub aligned: bool,
}

/// Computes the optical rangefinder split-image patch state (`S5`, `AF-10`, `AF-11`).
#[must_use]
pub fn compute_rangefinder_patch_state(
    rgb: &[u8],
    width: u32,
    height: u32,
    prev_peak_sharpness: f32,
    prev_sharpness: f32,
    dial_delta_m: f32,
) -> RangefinderPatchState {
    let align = compute_rangefinder_alignment(
        rgb,
        width,
        height,
        prev_peak_sharpness,
        prev_sharpness,
        dial_delta_m,
    );
    RangefinderPatchState {
        offset_norm: align.offset_norm,
        current_sharpness: align.current_sharpness,
        peak_sharpness: align.peak_sharpness,
        aligned: align.aligned,
    }
}

/// Encodes packed `RGB8` bytes into an uncompressed top-down 24-bit `BMP` buffer in memory,
/// delegating to [`img_codecs::encode_rgb8_to_bmp`].
#[must_use]
pub fn encode_rgb_to_bmp(rgb_bytes: &[u8], width: u32, height: u32) -> Vec<u8> {
    match img_codecs::encode_rgb8_to_bmp(rgb_bytes, width, height) {
        Ok(bmp) => bmp,
        Err(err) => {
            log::warn!(
                "encode_rgb_to_bmp({width}x{height}, {} bytes) failed: {err}",
                rgb_bytes.len()
            );
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests;
