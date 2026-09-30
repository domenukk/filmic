//! Real-time Frame Scopes (256-bin RGB/Luma Histogram, 64-column IRE Waveform, Clipping,
//! Focus Sharpness, and AWB Telemetry).

use serde::{Deserialize, Serialize};

use crate::color_science::awb::{AwbMethod, calculate_awb_gains};
pub use crate::synthetic_scenes::{
    generate_synthetic_bayer_16bit_le, generate_synthetic_rgb_frame,
};

/// Number of bins in per-channel and luma histograms.
pub const HISTOGRAM_BIN_COUNT: usize = 256;
/// Number of horizontal columns in the IRE waveform monitor.
pub const WAVEFORM_COLUMN_COUNT: usize = 64;
/// Default maximum dimension (width or height) for downscaled real-time scope evaluation (`S1`).
pub const DEFAULT_SCOPE_MAX_DIM: u32 = 256;

pub(crate) const RGB_CHANNELS: usize = 3;
pub(crate) const LUMA_R_COEFF: f32 = 0.2126;
pub(crate) const LUMA_G_COEFF: f32 = 0.7152;
pub(crate) const LUMA_B_COEFF: f32 = 0.0722;
pub(crate) const U8_MAX_F32: f32 = 255.0;
pub(crate) const FALSE_COLOR_CRUSH_MAX: f32 = 0.12;
pub(crate) const FALSE_COLOR_SHADOW_MAX: f32 = 0.24;
pub(crate) const FALSE_COLOR_MIDTONE_CENTER: f32 = 0.48;
pub(crate) const FALSE_COLOR_MIDTONE_HALF_WIDTH: f32 = 0.06;
pub(crate) const FALSE_COLOR_SKIN_MIN: f32 = 0.64;
pub(crate) const FALSE_COLOR_SKIN_MAX: f32 = 0.74;
pub(crate) const FALSE_COLOR_SHOULDER_MAX: f32 = 0.84;
pub(crate) const FALSE_COLOR_HIGHLIGHT_MIN: f32 = 0.84;
pub(crate) const ZEBRA_LUMA_THRESHOLD: f32 = 0.95;
pub(crate) const ZEBRA_TIME_SPEED: f32 = 50.0;
pub(crate) const ZEBRA_STRIPE_PERIOD: f32 = 20.0;
pub(crate) const PEAKING_SENSITIVITY_SCALE: f32 = 0.85;
pub(crate) const RECIPE_DEEP_LINK_PREFIX: &str = "filmic://recipe?json=";
const IRE_MAX: f32 = 100.0;
const SHADOW_CLIP_MAX_BIN: usize = 5;
const HIGHLIGHT_CLIP_MIN_BIN: usize = 250;

const DAYLIGHT_REFERENCE_K: f32 = 5500.0;

/// Built-in physically-modeled synthetic test scenes for live viewfinder simulation and RAW pipeline testing.
#[cfg_attr(not(target_arch = "wasm32"), derive(uniffi::Enum))]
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
#[cfg_attr(not(target_arch = "wasm32"), derive(uniffi::Enum))]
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
#[cfg_attr(not(target_arch = "wasm32"), derive(uniffi::Record))]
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
    let gains = calculate_awb_gains(rgb_bytes, width.max(1), algorithm.into(), None, 1.0);
    // Higher blue gain relative to red gain means the scene has a warm (low-K) cast
    // or conversely the neutral balance requires shifting toward `5500 * (r / b)`.
    let ratio = (gains.b / gains.r.max(0.1)).clamp(0.35, 2.5);
    let estimated_temperature_k = (DAYLIGHT_REFERENCE_K * ratio).clamp(2000.0, 12000.0);
    let estimated_tint = ((1.0 - gains.g) * 100.0).clamp(-100.0, 100.0);
    AwbTelemetry {
        r_gain: gains.r,
        g_gain: gains.g,
        b_gain: gains.b,
        estimated_temperature_k,
        estimated_tint,
    }
}

/// Single vertical column summary of the IRE luminance & RGB parade waveform monitor.
#[cfg_attr(not(target_arch = "wasm32"), derive(uniffi::Record))]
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

/// Complete real-time scopes and exposure/focus telemetry for a frame.
#[cfg_attr(not(target_arch = "wasm32"), derive(uniffi::Record))]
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
        }
    }
}

/// Downscales an 8-bit RGB buffer into a small buffer whose `width` and `height` are at most
/// `max_scope_dim` (`<= 256×256` by default) while preserving aspect ratio.
#[must_use]
// SAFETY-OF-CAST: Scaled dimensions are bounded by max_scope_dim (<= u32::MAX).
#[expect(
    clippy::cast_possible_truncation,
    reason = "scaled dimensions are bounded by max_scope_dim which fits in u32"
)]
pub fn downscale_rgb_for_scopes(
    rgb: &[u8],
    width: u32,
    height: u32,
    max_scope_dim: u32,
) -> (Vec<u8>, u32, u32) {
    let limit = max_scope_dim.max(1);
    let max_dim = width.max(height);
    if width == 0 || height == 0 || max_dim <= limit {
        return (rgb.to_vec(), width, height);
    }
    let dst_w = ((u64::from(width) * u64::from(limit)) / u64::from(max_dim)).max(1) as u32;
    let dst_h = ((u64::from(height) * u64::from(limit)) / u64::from(max_dim)).max(1) as u32;
    let src_w = width as usize;
    let src_h = height as usize;
    let out_w = dst_w as usize;
    let out_h = dst_h as usize;
    let expected_src_len = src_w.saturating_mul(src_h).saturating_mul(RGB_CHANNELS);
    if rgb.len() < expected_src_len {
        return (Vec::new(), 0, 0);
    }

    let mut downscaled = vec![0u8; out_w * out_h * RGB_CHANNELS];
    for dy in 0..out_h {
        let sy = (dy * src_h) / out_h;
        let src_row = sy * src_w;
        let dst_row = dy * out_w;
        for dx in 0..out_w {
            let sx = (dx * src_w) / out_w;
            let src_idx = (src_row + sx) * RGB_CHANNELS;
            let dst_idx = (dst_row + dx) * RGB_CHANNELS;
            downscaled[dst_idx] = rgb[src_idx];
            downscaled[dst_idx + 1] = rgb[src_idx + 1];
            downscaled[dst_idx + 2] = rgb[src_idx + 2];
        }
    }
    (downscaled, dst_w, dst_h)
}

/// Computes [`FrameScopes`] (256-bin RGB/Luma histograms, 64-column IRE waveform, focus sharpness
/// score, and AWB telemetry) on a downscaled copy of `rgb` (`<= max_scope_dim × max_scope_dim`)
/// whenever `width > max_scope_dim || height > max_scope_dim`, returning [`FrameScopes`] only (`S1`).
#[must_use]
pub fn compute_frame_scopes_downscaled(
    rgb: &[u8],
    width: u32,
    height: u32,
    max_scope_dim: u32,
) -> FrameScopes {
    let limit = max_scope_dim.max(1);
    if width == 0 || height == 0 {
        return FrameScopes::empty();
    }
    if width <= limit && height <= limit {
        return compute_frame_scopes(rgb, width, height, AwbAlgorithm::WeightedGrayWorld)
            .unwrap_or_else(|_| FrameScopes::empty());
    }
    let (downscaled, dst_w, dst_h) = downscale_rgb_for_scopes(rgb, width, height, limit);
    compute_frame_scopes(&downscaled, dst_w, dst_h, AwbAlgorithm::WeightedGrayWorld)
        .unwrap_or_else(|_| FrameScopes::empty())
}

/// Computes full [`FrameScopes`] (256-bin RGB/Luma histograms, 64-column IRE waveform,
/// shadow/highlight clipping ratios, Sobel focus sharpness score, and AWB telemetry)
/// from an 8-bit RGB buffer.
///
/// # Errors
///
/// Returns an error string if `width == 0`, `height == 0`, or `rgb_bytes.len() < width * height * 3`.
// SAFETY-OF-CAST: Bounded 8-bit pixel values and image dimensions are converted between usize, f32, and f64.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded 8-bit pixel values and image dimensions are converted between usize, f32, and f64"
)]
pub fn compute_frame_scopes(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
    awb_algorithm: AwbAlgorithm,
) -> Result<FrameScopes, String> {
    if width == 0 || height == 0 {
        return Err("Frame dimensions must be strictly positive".to_string());
    }
    let img_w = width as usize;
    let img_h = height as usize;
    let pixel_count = img_w
        .checked_mul(img_h)
        .ok_or_else(|| "Frame dimension overflow".to_string())?;
    let expected_len = pixel_count
        .checked_mul(RGB_CHANNELS)
        .ok_or_else(|| "RGB byte length overflow".to_string())?;
    if rgb_bytes.len() < expected_len {
        return Err(format!(
            "RGB buffer too small: got {} bytes, expected at least {expected_len}",
            rgb_bytes.len()
        ));
    }

    let mut luma_histogram = vec![0u32; HISTOGRAM_BIN_COUNT];
    let mut red_histogram = vec![0u32; HISTOGRAM_BIN_COUNT];
    let mut green_histogram = vec![0u32; HISTOGRAM_BIN_COUNT];
    let mut blue_histogram = vec![0u32; HISTOGRAM_BIN_COUNT];

    let mut luma_sum = 0.0_f64;
    let col_count = WAVEFORM_COLUMN_COUNT.min(img_w).max(1);
    let col_stride = img_h * img_w.div_ceil(col_count);
    let mut col_lumas_flat = vec![0.0_f32; col_count * col_stride];
    let mut col_rgb_sums = [[0.0_f64; 3]; WAVEFORM_COLUMN_COUNT];
    let mut col_counts = [0usize; WAVEFORM_COLUMN_COUNT];

    for (px_idx, rgb) in rgb_bytes[..expected_len]
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .enumerate()
    {
        let red_u8 = rgb[0];
        let green_u8 = rgb[1];
        let blue_u8 = rgb[2];

        red_histogram[usize::from(red_u8)] += 1;
        green_histogram[usize::from(green_u8)] += 1;
        blue_histogram[usize::from(blue_u8)] += 1;

        let rf = f32::from(red_u8) / U8_MAX_F32;
        let gf = f32::from(green_u8) / U8_MAX_F32;
        let bf = f32::from(blue_u8) / U8_MAX_F32;
        let luma = (LUMA_R_COEFF * rf + LUMA_G_COEFF * gf + LUMA_B_COEFF * bf).clamp(0.0, 1.0);
        let luma_bin = ((luma * U8_MAX_F32).round() as usize).min(HISTOGRAM_BIN_COUNT - 1);
        luma_histogram[luma_bin] += 1;
        luma_sum += f64::from(luma);

        let px_x = px_idx % img_w;
        let col_idx = (px_x * col_count) / img_w;
        let sample_offset = col_counts[col_idx];
        if sample_offset < col_stride {
            col_lumas_flat[col_idx * col_stride + sample_offset] = luma * IRE_MAX;
        }
        col_rgb_sums[col_idx][0] += f64::from(rf * IRE_MAX);
        col_rgb_sums[col_idx][1] += f64::from(gf * IRE_MAX);
        col_rgb_sums[col_idx][2] += f64::from(bf * IRE_MAX);
        col_counts[col_idx] += 1;
    }

    let waveform_columns = build_waveform_columns(
        &mut col_lumas_flat,
        col_stride,
        &col_rgb_sums[..col_count],
        &col_counts[..col_count],
        col_count,
    );

    let total_f32 = pixel_count as f32;
    let shadow_clipped: u32 = luma_histogram[..=SHADOW_CLIP_MAX_BIN].iter().sum();
    let highlight_clipped: u32 = luma_histogram[HIGHLIGHT_CLIP_MIN_BIN..].iter().sum();
    let shadow_clipping_ratio = (shadow_clipped as f32 / total_f32).clamp(0.0, 1.0);
    let highlight_clipping_ratio = (highlight_clipped as f32 / total_f32).clamp(0.0, 1.0);
    let mean_luma_ire = ((luma_sum / pixel_count as f64) * f64::from(IRE_MAX)) as f32;
    let dynamic_range_stops = estimate_dynamic_range_stops(&luma_histogram, pixel_count);
    let focus_sharpness_score = compute_sobel_sharpness(&rgb_bytes[..expected_len], img_w, img_h);
    let awb = compute_awb_telemetry(&rgb_bytes[..expected_len], width, awb_algorithm);

    Ok(FrameScopes {
        luma_histogram,
        red_histogram,
        green_histogram,
        blue_histogram,
        waveform_columns,
        shadow_clipping_ratio,
        highlight_clipping_ratio,
        mean_luma_ire,
        dynamic_range_stops,
        focus_sharpness_score,
        estimated_temperature_k: awb.estimated_temperature_k,
        estimated_tint: awb.estimated_tint,
    })
}

// SAFETY-OF-CAST: Column counts and IRE sums are bounded by image dimensions and [0.0, 100.0].
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "column counts and IRE sums are bounded by image dimensions and [0.0, 100.0]"
)]
fn build_waveform_columns(
    col_lumas_flat: &mut [f32],
    col_stride: usize,
    col_rgb_sums: &[[f64; 3]],
    col_counts: &[usize],
    col_count: usize,
) -> Vec<WaveformColumn> {
    let mut waveform_columns = Vec::with_capacity(col_count);
    let col_denom = (col_count.saturating_sub(1)).max(1) as f32;
    for col_idx in 0..col_count {
        let count_samples = col_counts[col_idx].min(col_stride);
        let base = col_idx * col_stride;
        let samples = &mut col_lumas_flat[base..base + count_samples];
        samples.sort_unstable_by(f32::total_cmp);
        let (min_ire, p10_ire, median_ire, p90_ire, max_ire) = if count_samples == 0 {
            (0.0, 0.0, 0.0, 0.0, 0.0)
        } else {
            (
                samples[0],
                samples[(count_samples * 10) / 100],
                samples[count_samples / 2],
                samples[(count_samples * 90) / 100],
                samples[count_samples - 1],
            )
        };
        let cnt = (col_counts[col_idx].max(1)) as f64;
        waveform_columns.push(WaveformColumn {
            x_norm: col_idx as f32 / col_denom,
            min_ire,
            p10_ire,
            median_ire,
            p90_ire,
            max_ire,
            mean_r_ire: (col_rgb_sums[col_idx][0] / cnt) as f32,
            mean_g_ire: (col_rgb_sums[col_idx][1] / cnt) as f32,
            mean_b_ire: (col_rgb_sums[col_idx][2] / cnt) as f32,
        });
    }
    waveform_columns
}

// SAFETY-OF-CAST: Histogram bin indices (0..256) and percentile targets fit in f32/u32.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "histogram bin indices (0..256) and percentile targets fit in f32/u32"
)]
fn estimate_dynamic_range_stops(luma_histogram: &[u32], pixel_count: usize) -> f32 {
    let p01_target = (pixel_count / 100).max(1) as u32;
    let p99_target = ((pixel_count * 99) / 100).max(1) as u32;
    let mut cumulative = 0u32;
    let mut low_bin = 1usize;
    let mut high_bin = 255usize;
    for (bin, &count) in luma_histogram.iter().enumerate() {
        cumulative += count;
        if cumulative >= p01_target {
            low_bin = bin.max(1);
            break;
        }
    }
    cumulative = 0;
    for (bin, &count) in luma_histogram.iter().enumerate() {
        cumulative += count;
        if cumulative >= p99_target {
            high_bin = bin.max(low_bin);
            break;
        }
    }
    let min_linear = (low_bin as f32 / U8_MAX_F32).powf(2.2).max(1e-4);
    let max_linear = (high_bin as f32 / U8_MAX_F32).powf(2.2).max(min_linear);
    (max_linear / min_linear).log2().clamp(0.0, 16.0)
}

// SAFETY-OF-CAST: Sample count is bounded by (width / 64) * (height / 64).
#[expect(
    clippy::cast_precision_loss,
    reason = "sample_count is bounded by image grid dimensions and fits in f32"
)]
fn compute_sobel_sharpness(rgb_bytes: &[u8], img_w: usize, img_h: usize) -> f32 {
    if img_w < 3 || img_h < 3 {
        return 0.0;
    }
    let luma_at = |px: usize, py: usize| -> f32 {
        let idx = (py * img_w + px) * RGB_CHANNELS;
        let red = f32::from(rgb_bytes[idx]);
        let green = f32::from(rgb_bytes[idx + 1]);
        let blue = f32::from(rgb_bytes[idx + 2]);
        (LUMA_R_COEFF * red + LUMA_G_COEFF * green + LUMA_B_COEFF * blue) / U8_MAX_F32
    };

    let step_x = (img_w / 64).max(1);
    let step_y = (img_h / 64).max(1);
    let mut edge_sum = 0.0_f32;
    let mut sample_count = 0usize;

    let mut py = 1;
    while py + 1 < img_h {
        let mut px = 1;
        while px + 1 < img_w {
            let gx = luma_at(px + 1, py) - luma_at(px - 1, py);
            let gy = luma_at(px, py + 1) - luma_at(px, py - 1);
            edge_sum += (gx * gx + gy * gy).sqrt();
            sample_count += 1;
            px += step_x;
        }
        py += step_y;
    }

    if sample_count == 0 {
        return 0.0;
    }
    ((edge_sum / sample_count as f32) * 320.0).clamp(0.0, 100.0)
}

const RANGEFINDER_PATCH_MIN_NORM: f32 = 0.30;
const RANGEFINDER_PATCH_MAX_NORM: f32 = 0.70;
const RANGEFINDER_SOBEL_SCALE: f32 = 320.0;
const RANGEFINDER_ALIGNED_TOLERANCE: f32 = 0.05;
const RANGEFINDER_OFFSET_GAIN: f32 = 1.35;
const RANGEFINDER_MIN_PEAK_SHARPNESS: f32 = 1e-4;
const RANGEFINDER_DIRECTION_EPSILON: f32 = 1e-5;

/// Optical rangefinder split-image / ghost patch alignment state (`S5`).
#[cfg_attr(not(target_arch = "wasm32"), derive(uniffi::Record))]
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

/// Computes the Sobel edge sharpness score (`0.0..=100.0`) inside the central rangefinder patch
/// `[0.30..0.70] x [0.30..0.70]` of an 8-bit RGB frame buffer.
#[must_use]
// SAFETY-OF-CAST: Bounded image dimensions and central-patch pixel counts fit in usize and f32.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded image dimensions and central-patch pixel counts fit in usize and f32"
)]
pub fn compute_central_patch_sharpness(rgb_bytes: &[u8], width: u32, height: u32) -> f32 {
    let img_w = width as usize;
    let img_h = height as usize;
    if img_w < 3 || img_h < 3 || rgb_bytes.len() < img_w * img_h * RGB_CHANNELS {
        return 0.0;
    }
    let luma_at = |px: usize, py: usize| -> f32 {
        let idx = (py * img_w + px) * RGB_CHANNELS;
        let red = f32::from(rgb_bytes[idx]);
        let green = f32::from(rgb_bytes[idx + 1]);
        let blue = f32::from(rgb_bytes[idx + 2]);
        (LUMA_R_COEFF * red + LUMA_G_COEFF * green + LUMA_B_COEFF * blue) / U8_MAX_F32
    };

    let x_start = ((img_w as f32 * RANGEFINDER_PATCH_MIN_NORM).floor() as usize).max(1);
    let x_end = ((img_w as f32 * RANGEFINDER_PATCH_MAX_NORM).ceil() as usize).min(img_w - 1);
    let y_start = ((img_h as f32 * RANGEFINDER_PATCH_MIN_NORM).floor() as usize).max(1);
    let y_end = ((img_h as f32 * RANGEFINDER_PATCH_MAX_NORM).ceil() as usize).min(img_h - 1);
    if x_start >= x_end || y_start >= y_end {
        return compute_sobel_sharpness(rgb_bytes, img_w, img_h);
    }

    let mut edge_sum = 0.0_f32;
    let mut sample_count = 0usize;
    for py in y_start..y_end {
        for px in x_start..x_end {
            let gx = luma_at(px + 1, py) - luma_at(px - 1, py);
            let gy = luma_at(px, py + 1) - luma_at(px, py - 1);
            edge_sum += (gx * gx + gy * gy).sqrt();
            sample_count += 1;
        }
    }
    if sample_count == 0 {
        return 0.0;
    }
    ((edge_sum / sample_count as f32) * RANGEFINDER_SOBEL_SCALE).clamp(0.0, 100.0)
}

/// Computes the optical rangefinder split-image patch state (`S5`) from the central-patch
/// Sobel edge sharpness `S`, running peak sharpness `S_peak`, and focus dial movement `dial_delta_m`:
/// `offset = sign * k * (1 - S / S_peak)` with `aligned = (1 - S / S_peak) <= 0.05`.
#[must_use]
pub fn compute_rangefinder_patch_state(
    rgb: &[u8],
    width: u32,
    height: u32,
    prev_peak_sharpness: f32,
    prev_sharpness: f32,
    dial_delta_m: f32,
) -> RangefinderPatchState {
    let current_sharpness = compute_central_patch_sharpness(rgb, width, height);
    let peak_sharpness = prev_peak_sharpness
        .max(current_sharpness)
        .max(RANGEFINDER_MIN_PEAK_SHARPNESS);
    let relative_deficit = (1.0 - current_sharpness / peak_sharpness).clamp(0.0, 1.0);
    let aligned = relative_deficit <= RANGEFINDER_ALIGNED_TOLERANCE;
    let offset_norm = if aligned {
        0.0
    } else {
        let direction_product = (current_sharpness - prev_sharpness) * dial_delta_m;
        let sign = if direction_product < -RANGEFINDER_DIRECTION_EPSILON {
            -1.0
        } else if direction_product > RANGEFINDER_DIRECTION_EPSILON {
            1.0
        } else if dial_delta_m < 0.0 {
            -1.0
        } else {
            1.0
        };
        (sign * RANGEFINDER_OFFSET_GAIN * relative_deficit).clamp(-1.0, 1.0)
    };
    RangefinderPatchState {
        offset_norm,
        current_sharpness,
        peak_sharpness,
        aligned,
    }
}

/// Encodes an 8-bit RGB buffer into an uncompressed 24-bit BMP image in memory for instant
/// zero-decode-overhead rendering in Flutter `Image.memory` across all platforms.
#[must_use]
// SAFETY-OF-CAST: Preview BMP file sizes and pixel array sizes fit well within u32.
#[expect(
    clippy::cast_possible_truncation,
    reason = "preview BMP file sizes and pixel array sizes fit well within u32"
)]
pub fn encode_rgb_to_bmp(rgb_bytes: &[u8], width: u32, height: u32) -> Vec<u8> {
    let img_w = width as usize;
    let img_h = height as usize;
    let row_stride = (img_w * 3 + 3) & !3;
    let pixel_array_size = row_stride * img_h;
    let file_size = 54 + pixel_array_size;
    let mut bmp = Vec::with_capacity(file_size);

    // BMP File Header (14 bytes)
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&(file_size as u32).to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&54u32.to_le_bytes());

    // DIB Header (BITMAPINFOHEADER, 40 bytes) — negative height for top-down row order
    bmp.extend_from_slice(&40u32.to_le_bytes());
    bmp.extend_from_slice(&width.cast_signed().to_le_bytes());
    bmp.extend_from_slice(&(-height.cast_signed()).to_le_bytes());
    bmp.extend_from_slice(&1u16.to_le_bytes());
    bmp.extend_from_slice(&24u16.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&(pixel_array_size as u32).to_le_bytes());
    bmp.extend_from_slice(&2835u32.to_le_bytes());
    bmp.extend_from_slice(&2835u32.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());

    let padding = [0u8; 3];
    let pad_len = row_stride - img_w * 3;
    for py in 0..img_h {
        let row_start = py * img_w * 3;
        for px_col in 0..img_w {
            let px = row_start + px_col * 3;
            if px + 2 < rgb_bytes.len() {
                bmp.push(rgb_bytes[px + 2]); // B
                bmp.push(rgb_bytes[px + 1]); // G
                bmp.push(rgb_bytes[px]); // R
            } else {
                bmp.extend_from_slice(&[0, 0, 0]);
            }
        }
        if pad_len > 0 {
            bmp.extend_from_slice(&padding[..pad_len]);
        }
    }

    bmp
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthetic_scenes::{OPTIMAL_SUBJECT_FOCUS_M, synthetic_scene_depth_meters};

    #[test]
    fn test_compute_frame_scopes_histograms_and_waveform() {
        let rgb = generate_synthetic_rgb_frame(
            SyntheticScenePreset::ColorCheckerStudio,
            128,
            96,
            100,
            1.0 / 125.0,
            OPTIMAL_SUBJECT_FOCUS_M,
            0.0,
        );
        let scopes = compute_frame_scopes(&rgb, 128, 96, AwbAlgorithm::GrayWorld)
            .expect("compute_frame_scopes should succeed");
        assert_eq!(scopes.luma_histogram.len(), HISTOGRAM_BIN_COUNT);
        assert_eq!(scopes.red_histogram.len(), HISTOGRAM_BIN_COUNT);
        assert_eq!(scopes.waveform_columns.len(), WAVEFORM_COLUMN_COUNT);
        let total_luma: u32 = scopes.luma_histogram.iter().sum();
        assert_eq!(total_luma, 128 * 96);
        assert!(scopes.mean_luma_ire > 5.0 && scopes.mean_luma_ire < 95.0);
        assert!(scopes.focus_sharpness_score > 0.0);
    }

    #[test]
    fn test_focus_sharpness_peaks_at_optimal_subject_distance() {
        let sharp_rgb = generate_synthetic_rgb_frame(
            SyntheticScenePreset::HighContrastArchitecture,
            128,
            96,
            100,
            1.0 / 125.0,
            OPTIMAL_SUBJECT_FOCUS_M,
            0.0,
        );
        let defocused_rgb = generate_synthetic_rgb_frame(
            SyntheticScenePreset::HighContrastArchitecture,
            128,
            96,
            100,
            1.0 / 125.0,
            4.0,
            0.0,
        );
        let sharp_scopes = compute_frame_scopes(&sharp_rgb, 128, 96, AwbAlgorithm::GrayWorld)
            .expect("sharp scopes should succeed");
        let defocused_scopes =
            compute_frame_scopes(&defocused_rgb, 128, 96, AwbAlgorithm::GrayWorld)
                .expect("defocused scopes should succeed");
        assert!(
            sharp_scopes.focus_sharpness_score > defocused_scopes.focus_sharpness_score,
            "Expected focused frame sharpness ({}) > defocused ({})",
            sharp_scopes.focus_sharpness_score,
            defocused_scopes.focus_sharpness_score
        );
    }

    #[test]
    fn test_rangefinder_patch_state_sweep_peaks_and_aligns_at_subject_focus() {
        const FOCUS_SWEEP_M: [f32; 5] = [0.5, 0.8, 1.2, 2.5, 5.0];
        const OPTIMAL_INDEX: usize = 2;
        const W: u32 = 128;
        const H: u32 = 96;

        for &scene in SyntheticScenePreset::all() {
            assert!(
                (synthetic_scene_depth_meters(scene, 0.5, 0.5) - OPTIMAL_SUBJECT_FOCUS_M).abs()
                    < f32::EPSILON
            );
            assert!((synthetic_scene_depth_meters(scene, 0.05, 0.05) - 12.0).abs() < f32::EPSILON);

            let frames: Vec<Vec<u8>> = FOCUS_SWEEP_M
                .iter()
                .map(|&d| generate_synthetic_rgb_frame(scene, W, H, 100, 1.0 / 125.0, d, 0.0))
                .collect();

            let sharpnesses: Vec<f32> = frames
                .iter()
                .map(|rgb| compute_central_patch_sharpness(rgb, W, H))
                .collect();

            let peak_s = sharpnesses[OPTIMAL_INDEX];
            for (idx, &s) in sharpnesses.iter().enumerate() {
                if idx != OPTIMAL_INDEX {
                    assert!(
                        peak_s > s,
                        "Expected central-patch sharpness for {scene:?} to peak at 1.2m ({peak_s}), but got {s} at {}m",
                        FOCUS_SWEEP_M[idx]
                    );
                }
            }

            // Simulate sweeping the focus dial across [0.5, 0.8, 1.2, 2.5, 5.0]
            let mut running_peak = 0.0_f32;
            let mut prev_s = 0.0_f32;
            let mut prev_d = FOCUS_SWEEP_M[0];
            let mut states = Vec::with_capacity(FOCUS_SWEEP_M.len());
            for (idx, (&d, rgb)) in FOCUS_SWEEP_M.iter().zip(frames.iter()).enumerate() {
                let delta_m = if idx == 0 { 0.1 } else { d - prev_d };
                let state =
                    compute_rangefinder_patch_state(rgb, W, H, running_peak, prev_s, delta_m);
                running_peak = state.peak_sharpness;
                prev_s = state.current_sharpness;
                prev_d = d;
                states.push(state);
            }

            // At 1.2m (index 2), rangefinder patch must be aligned with offset_norm == 0.0
            assert!(
                states[OPTIMAL_INDEX].aligned,
                "Expected RangefinderPatchState.aligned == true at 1.2m for {scene:?}"
            );
            assert!(
                states[OPTIMAL_INDEX].offset_norm.abs() <= f32::EPSILON,
                "Expected offset_norm == 0.0 at 1.2m for {scene:?}, got {}",
                states[OPTIMAL_INDEX].offset_norm
            );
            // At 2.5m and 5.0m (after passing the 1.2m peak), patch must be unaligned with non-zero offset
            for &defocused_idx in &[3usize, 4usize] {
                assert!(
                    !states[defocused_idx].aligned,
                    "Expected unaligned patch at {}m for {scene:?}",
                    FOCUS_SWEEP_M[defocused_idx]
                );
                assert!(
                    states[defocused_idx].offset_norm.abs() > 0.05,
                    "Expected non-zero offset_norm at {}m for {scene:?}, got {}",
                    FOCUS_SWEEP_M[defocused_idx],
                    states[defocused_idx].offset_norm
                );
            }

            // Also verify approaching 1.2m when peak_sharpness is already known (e.g. return sweep)
            let state_at_0_5 =
                compute_rangefinder_patch_state(&frames[0], W, H, peak_s, peak_s, -0.7);
            assert!(!state_at_0_5.aligned);
            assert!(state_at_0_5.offset_norm.abs() > 0.05);
            let state_at_1_2 = compute_rangefinder_patch_state(
                &frames[OPTIMAL_INDEX],
                W,
                H,
                state_at_0_5.peak_sharpness,
                state_at_0_5.current_sharpness,
                0.7,
            );
            assert!(state_at_1_2.aligned);
            assert!(state_at_1_2.offset_norm.abs() <= f32::EPSILON);
        }
    }

    #[test]
    fn test_encode_rgb_to_bmp_valid_header_and_size() {
        let rgb = vec![128u8; 16 * 12 * 3];
        let bmp = encode_rgb_to_bmp(&rgb, 16, 12);
        assert_eq!(&bmp[0..2], b"BM");
        assert_eq!(bmp.len(), 54 + 16 * 12 * 3);
    }

    #[test]
    // SAFETY-OF-CAST: Test pixel coordinates (0..1920, 0..1440) scaled to [0..255] fit in u8.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "test pixel coordinates scaled to [0..255] fit in u8"
    )]
    fn test_compute_frame_scopes_downscaled_1920x1440_matches_downscaled_image() {
        const FULL_W: u32 = 1920;
        const FULL_H: u32 = 1440;
        let mut rgb = vec![0u8; (FULL_W as usize) * (FULL_H as usize) * RGB_CHANNELS];
        for py in 0..(FULL_H as usize) {
            for px in 0..(FULL_W as usize) {
                let idx = (py * (FULL_W as usize) + px) * RGB_CHANNELS;
                rgb[idx] = ((px * 255) / (FULL_W as usize - 1)) as u8;
                rgb[idx + 1] = ((py * 255) / (FULL_H as usize - 1)) as u8;
                rgb[idx + 2] = if ((px / 32) + (py / 32)) % 2 == 0 {
                    220
                } else {
                    35
                };
            }
        }

        let scopes = compute_frame_scopes_downscaled(&rgb, FULL_W, FULL_H, DEFAULT_SCOPE_MAX_DIM);
        let (downscaled, dst_w, dst_h) =
            downscale_rgb_for_scopes(&rgb, FULL_W, FULL_H, DEFAULT_SCOPE_MAX_DIM);
        assert_eq!(dst_w, 256);
        assert_eq!(dst_h, 192);
        let expected =
            compute_frame_scopes(&downscaled, dst_w, dst_h, AwbAlgorithm::WeightedGrayWorld)
                .expect("downscaled scopes should succeed");

        assert_eq!(scopes, expected);
        assert_eq!(scopes.luma_histogram.len(), HISTOGRAM_BIN_COUNT);
        assert_eq!(scopes.waveform_columns.len(), WAVEFORM_COLUMN_COUNT);
        let total_luma: u32 = scopes.luma_histogram.iter().sum();
        assert_eq!(total_luma, dst_w * dst_h);
        assert!(scopes.focus_sharpness_score > 0.0);
    }
}
