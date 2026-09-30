//! Real-time Frame Scopes (256-bin RGB/Luma Histogram, 64-column IRE Waveform, Clipping,
//! Focus Sharpness, and AWB Telemetry) and Physically-Modeled Synthetic Scene / Bayer Sensor Generator.

use serde::{Deserialize, Serialize};

use crate::color_science::awb::{AwbMethod, calculate_awb_gains};

/// Number of bins in per-channel and luma histograms.
pub const HISTOGRAM_BIN_COUNT: usize = 256;
/// Number of horizontal columns in the IRE waveform monitor.
pub const WAVEFORM_COLUMN_COUNT: usize = 64;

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
const OPTIMAL_SUBJECT_FOCUS_M: f32 = 1.2;
const OPTIMAL_BACKGROUND_FOCUS_M: f32 = 4.5;
const BASE_ISO_REFERENCE: f32 = 100.0;
const BASE_SHUTTER_REFERENCE_S: f32 = 1.0 / 125.0;
const BAYER_EXPOSURE_GAMMA: f32 = 0.35;
const BAYER_MIN_EXPOSURE_GAIN: f32 = 0.72;
const BAYER_MAX_EXPOSURE_GAIN: f32 = 2.40;
const BAYER_SENSOR_FLOOR: f32 = 0.20;
const BAYER_SENSOR_SPAN: f32 = 0.80;
const BAYER_SENSOR_GAMMA: f32 = 1.10;
const BAYER_SHOULDER_ROLLOFF: f32 = 0.20;
const U16_MAX_F32: f32 = 65535.0;
const DAYLIGHT_REFERENCE_K: f32 = 5500.0;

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
    let mut col_lumas: Vec<Vec<f32>> = vec![Vec::with_capacity(img_h); col_count];
    let mut col_rgb_sums: Vec<[f64; 3]> = vec![[0.0; 3]; col_count];
    let mut col_counts: Vec<usize> = vec![0; col_count];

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
        col_lumas[col_idx].push(luma * IRE_MAX);
        col_rgb_sums[col_idx][0] += f64::from(rf * IRE_MAX);
        col_rgb_sums[col_idx][1] += f64::from(gf * IRE_MAX);
        col_rgb_sums[col_idx][2] += f64::from(bf * IRE_MAX);
        col_counts[col_idx] += 1;
    }

    let waveform_columns =
        build_waveform_columns(&mut col_lumas, &col_rgb_sums, &col_counts, col_count);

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
    col_lumas: &mut [Vec<f32>],
    col_rgb_sums: &[[f64; 3]],
    col_counts: &[usize],
    col_count: usize,
) -> Vec<WaveformColumn> {
    let mut waveform_columns = Vec::with_capacity(col_count);
    let col_denom = (col_count.saturating_sub(1)).max(1) as f32;
    for col_idx in 0..col_count {
        let samples = &mut col_lumas[col_idx];
        samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let count_samples = samples.len();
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

/// Generates an 8-bit RGB synthetic camera frame (`width * height * 3` bytes) modeling
/// optical depth-of-field (`focus_distance_m`), exposure (`iso`, `shutter_speed_s`), and photon noise.
#[must_use]
// SAFETY-OF-CAST: Clamped [0.0, 1.0] RGB channels and bounded pixel coordinates are converted between usize, f32, and u8.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 1.0] RGB channels and bounded pixel coordinates are converted between usize, f32, and u8"
)]
pub fn generate_synthetic_rgb_frame(
    scene: SyntheticScenePreset,
    width: u32,
    height: u32,
    iso: u32,
    shutter_speed_s: f32,
    focus_distance_m: f32,
    time_sec: f32,
) -> Vec<u8> {
    let img_w = width.max(1) as usize;
    let img_h = height.max(1) as usize;
    let mut out = vec![0u8; img_w * img_h * RGB_CHANNELS];

    let exposure_gain = ((iso.max(25) as f32 / BASE_ISO_REFERENCE)
        * (shutter_speed_s.max(1.0 / 16000.0) / BASE_SHUTTER_REFERENCE_S))
        .clamp(0.15, 6.0);
    let noise_amplitude = ((iso.saturating_sub(1600) as f32) / 64000.0).clamp(0.0, 0.04);
    let subject_defocus =
        ((focus_distance_m - OPTIMAL_SUBJECT_FOCUS_M).abs() / 2.5).clamp(0.0, 1.0);
    let bg_defocus = ((focus_distance_m - OPTIMAL_BACKGROUND_FOCUS_M).abs() / 3.5).clamp(0.0, 1.0);

    let du = 0.30 / img_w as f32;
    let dv = 0.30 / img_h as f32;

    for py in 0..img_h {
        let v_coord = (py as f32 + 0.5) / img_h as f32;
        for px in 0..img_w {
            let u_coord = (px as f32 + 0.5) / img_w as f32;
            let mut rgb = sample_scene_olpf(
                scene,
                (u_coord, v_coord),
                (du, dv),
                (subject_defocus, bg_defocus),
                time_sec,
            );

            // Apply exposure gain & subtle high-ISO (>1600) sensor read floor in perceptual space
            let hash = pseudo_noise(px as u32, py as u32, (time_sec * 60.0) as u32);
            let shot_noise = (hash - 0.5) * noise_amplitude;
            for ch in &mut rgb {
                let linear = ch.max(0.0).powf(2.2);
                let exposed = (linear * exposure_gain).max(0.0);
                // Soft highlight compression + sRGB gamma approximation for 8-bit preview
                let mapped = exposed / (1.0 + 0.25 * exposed);
                *ch = (mapped.powf(1.0 / 2.2) + shot_noise).clamp(0.0, 1.0);
            }

            let idx = (py * img_w + px) * RGB_CHANNELS;
            out[idx] = (rgb[0] * U8_MAX_F32) as u8;
            out[idx + 1] = (rgb[1] * U8_MAX_F32) as u8;
            out[idx + 2] = (rgb[2] * U8_MAX_F32) as u8;
        }
    }

    out
}

/// Generates a 16-bit little-endian RGGB Bayer RAW sensor buffer (`width * height * 2` bytes)
/// from the synthetic scene for full RAW demosaic pipeline and DNG export testing.
#[must_use]
// SAFETY-OF-CAST: Clamped [0.0, 1.0] CFA signal and bounded pixel coordinates are converted between usize, f32, and u16.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 1.0] CFA signal and bounded pixel coordinates are converted between usize, f32, and u16"
)]
pub fn generate_synthetic_bayer_16bit_le(
    scene: SyntheticScenePreset,
    width: u32,
    height: u32,
    iso: u32,
    shutter_speed_s: f32,
    focus_distance_m: f32,
    time_sec: f32,
) -> Vec<u8> {
    let img_w = width.max(2) as usize;
    let img_h = height.max(2) as usize;
    let mut raw_bytes = Vec::with_capacity(img_w * img_h * 2);

    let raw_exposure = (iso.max(25) as f32 / BASE_ISO_REFERENCE)
        * (shutter_speed_s.max(1.0 / 16000.0) / BASE_SHUTTER_REFERENCE_S);
    let exposure_gain = raw_exposure
        .powf(BAYER_EXPOSURE_GAMMA)
        .clamp(BAYER_MIN_EXPOSURE_GAIN, BAYER_MAX_EXPOSURE_GAIN);
    let subject_defocus =
        ((focus_distance_m - OPTIMAL_SUBJECT_FOCUS_M).abs() / 2.5).clamp(0.0, 1.0);
    let bg_defocus = ((focus_distance_m - OPTIMAL_BACKGROUND_FOCUS_M).abs() / 3.5).clamp(0.0, 1.0);
    // Physically-modeled birefringent Optical Low-Pass Filter (OLPF) kernel radius
    // across a 2x2 RGGB Bayer cell to prevent Nyquist chrominance aliasing ("zippering").
    let olpf_step_u = 0.52 / img_w as f32;
    let olpf_step_v = 0.52 / img_h as f32;

    for py in 0..img_h {
        let v_coord = (py as f32 + 0.5) / img_h as f32;
        for px in 0..img_w {
            let u_coord = (px as f32 + 0.5) / img_w as f32;
            let rgb = sample_scene_olpf(
                scene,
                (u_coord, v_coord),
                (olpf_step_u, olpf_step_v),
                (subject_defocus, bg_defocus),
                time_sec,
            );
            // RGGB CFA pattern:
            // Even row, even col -> R
            // Even row, odd col  -> G
            // Odd row,  even col -> G
            // Odd row,  odd col  -> B
            let cfa_val = match (py & 1, px & 1) {
                (0, 0) => rgb[0],
                (0, 1) | (1, 0) => rgb[1],
                _ => rgb[2],
            };
            // Map scene reflectance into balanced sensor photon counts for the RAW grading pipeline
            let sensor_signal = (BAYER_SENSOR_FLOOR
                + BAYER_SENSOR_SPAN * cfa_val.max(0.0).powf(BAYER_SENSOR_GAMMA))
                * exposure_gain;
            let normalized =
                (sensor_signal / (1.0 + BAYER_SHOULDER_ROLLOFF * sensor_signal)).clamp(0.0, 1.0);
            let sample_u16 = (normalized * U16_MAX_F32) as u16;
            raw_bytes.extend_from_slice(&sample_u16.to_le_bytes());
        }
    }

    raw_bytes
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

const MACBETH_PATCHES: [[f32; 3]; 24] = [
    [0.45, 0.32, 0.27], // Dark skin
    [0.76, 0.58, 0.50], // Light skin
    [0.36, 0.48, 0.62], // Blue sky
    [0.34, 0.42, 0.26], // Foliage
    [0.51, 0.50, 0.69], // Blue flower
    [0.40, 0.74, 0.67], // Bluish green
    [0.84, 0.49, 0.18], // Orange
    [0.29, 0.36, 0.65], // Purplish blue
    [0.76, 0.33, 0.38], // Moderate red
    [0.36, 0.24, 0.42], // Purple
    [0.62, 0.74, 0.25], // Yellow green
    [0.88, 0.64, 0.18], // Orange yellow
    [0.18, 0.24, 0.58], // Blue
    [0.27, 0.58, 0.28], // Green
    [0.69, 0.20, 0.22], // Red
    [0.91, 0.78, 0.12], // Yellow
    [0.73, 0.34, 0.58], // Magenta
    [0.12, 0.52, 0.65], // Cyan
    [0.95, 0.95, 0.94], // White 9.5
    [0.78, 0.78, 0.78], // Neutral 8
    [0.62, 0.62, 0.62], // Neutral 6.5
    [0.44, 0.44, 0.44], // Neutral 5
    [0.27, 0.27, 0.27], // Neutral 3.5
    [0.10, 0.10, 0.10], // Black 2
];

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-5)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[inline]
fn sample_scene_olpf(
    scene: SyntheticScenePreset,
    uv: (f32, f32),
    step: (f32, f32),
    defocus: (f32, f32),
    time_sec: f32,
) -> [f32; 3] {
    let (u, v) = uv;
    let (step_u, step_v) = step;
    let (subject_defocus, bg_defocus) = defocus;
    let c = sample_scene_linear(scene, u, v, subject_defocus, bg_defocus, time_sec);
    let tl = sample_scene_linear(
        scene,
        (u - step_u).clamp(0.0, 1.0),
        (v - step_v).clamp(0.0, 1.0),
        subject_defocus,
        bg_defocus,
        time_sec,
    );
    let tr = sample_scene_linear(
        scene,
        (u + step_u).clamp(0.0, 1.0),
        (v - step_v).clamp(0.0, 1.0),
        subject_defocus,
        bg_defocus,
        time_sec,
    );
    let bl = sample_scene_linear(
        scene,
        (u - step_u).clamp(0.0, 1.0),
        (v + step_v).clamp(0.0, 1.0),
        subject_defocus,
        bg_defocus,
        time_sec,
    );
    let br = sample_scene_linear(
        scene,
        (u + step_u).clamp(0.0, 1.0),
        (v + step_v).clamp(0.0, 1.0),
        subject_defocus,
        bg_defocus,
        time_sec,
    );
    [
        0.40 * c[0] + 0.15 * (tl[0] + tr[0] + bl[0] + br[0]),
        0.40 * c[1] + 0.15 * (tl[1] + tr[1] + bl[1] + br[1]),
        0.40 * c[2] + 0.15 * (tl[2] + tr[2] + bl[2] + br[2]),
    ]
}

fn sample_scene_linear(
    scene: SyntheticScenePreset,
    u: f32,
    v: f32,
    subject_defocus: f32,
    bg_defocus: f32,
    time_sec: f32,
) -> [f32; 3] {
    match scene {
        SyntheticScenePreset::ColorCheckerStudio => {
            sample_color_checker_studio(u, v, subject_defocus, bg_defocus)
        }
        SyntheticScenePreset::NeonNightStreet => {
            sample_neon_night_street(u, v, subject_defocus, bg_defocus, time_sec)
        }
        SyntheticScenePreset::GoldenHourPortrait => {
            sample_golden_hour_portrait(u, v, subject_defocus, bg_defocus)
        }
        SyntheticScenePreset::HighContrastArchitecture => {
            let beam_coord = u * 1.35 - v * 0.85;
            let softness = 0.015 + 0.035 * subject_defocus;
            let shaft_1 = smoothstep(0.05 - softness, 0.05 + softness, beam_coord)
                * (1.0 - smoothstep(0.46 - softness, 0.46 + softness, beam_coord));
            let shaft_2 = smoothstep(0.62 - softness, 0.62 + softness, beam_coord)
                * (1.0 - smoothstep(0.84 - softness, 0.84 + softness, beam_coord));
            let shaft = (shaft_1 + 0.75 * shaft_2).clamp(0.0, 1.0);
            let rib = ((u * 110.0).sin() * (1.0 - 0.85 * subject_defocus)) * 0.16;
            let pillar = ((u * 18.0).cos() * 0.06) * (1.0 - 0.5 * subject_defocus);
            let base = (0.11 + rib * 0.25 + pillar) + shaft * (0.62 + rib * 0.75);
            [base * 1.03, base * 0.99, base * 0.94]
        }
        SyntheticScenePreset::MonochromeStillLife => {
            let zone = ((u * 11.0).floor() / 10.0).clamp(0.0, 1.0);
            let mut val = 0.06 + 0.72 * zone.powf(1.6) * (0.85 - 0.25 * v);
            // Brushed silver cylinder on the left-center
            let cyl_offset_u = (u - 0.38).abs();
            let cyl_offset_v = (v - 0.52).abs();
            let cyl_mask = (1.0 - smoothstep(0.11, 0.12 + 0.02 * subject_defocus, cyl_offset_u))
                * (1.0 - smoothstep(0.24, 0.25 + 0.02 * subject_defocus, cyl_offset_v));
            if cyl_mask > 0.0 {
                let cyl_norm = ((u - 0.38) / 0.12 * std::f32::consts::FRAC_PI_2)
                    .cos()
                    .max(0.0);
                let fine_etch = ((v * 180.0).sin() * 0.07) * (1.0 - subject_defocus);
                let cyl_val = (0.10 + 0.86 * cyl_norm.powf(1.3) + fine_etch).clamp(0.0, 1.15);
                val = val * (1.0 - cyl_mask) + cyl_val * cyl_mask;
            }
            // Glass sphere on the right-center with specular highlight
            let sph_offset_u = u - 0.64;
            let sph_offset_v = (v - 0.58) * 0.85;
            let sph_r = (sph_offset_u * sph_offset_u + sph_offset_v * sph_offset_v).sqrt();
            let sph_mask = 1.0 - smoothstep(0.13, 0.14 + 0.02 * subject_defocus, sph_r);
            if sph_mask > 0.0 {
                let rim = (sph_r / 0.14).clamp(0.0, 1.0).powi(2);
                let spec_d = ((u - 0.60).powi(2) + (v - 0.51).powi(2)).sqrt();
                let spec = (1.0 - smoothstep(0.01, 0.035 + 0.02 * subject_defocus, spec_d)) * 0.95;
                let sph_val = (0.18 + 0.52 * rim + spec).clamp(0.0, 1.15);
                val = val * (1.0 - sph_mask) + sph_val * sph_mask;
            }
            [val, val, val]
        }
    }
}

// SAFETY-OF-CAST: Clamped [0.0, 0.9999] chart UV coordinates map into 6x4 Macbeth grid indices.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 0.9999] chart UV coordinates map into 6x4 Macbeth grid indices"
)]
fn sample_color_checker_studio(u: f32, v: f32, subject_defocus: f32, bg_defocus: f32) -> [f32; 3] {
    let dx = u - 0.5;
    let dy = v - 0.5;
    let dist = (dx * dx + dy * dy).sqrt();
    let mut rgb = [
        0.15 * (1.0 - 0.48 * dist),
        0.15 * (1.0 - 0.48 * dist),
        0.16 * (1.0 - 0.40 * dist),
    ];

    // Warm tungsten studio key lamp with smooth inverse-square bloom
    let bulb_d = ((u - 0.84).powi(2) + (v - 0.15).powi(2)).sqrt();
    let bulb_radius = 0.055 + 0.035 * bg_defocus;
    if bulb_d < bulb_radius {
        let falloff = (1.0 - smoothstep(0.0, bulb_radius, bulb_d)).powi(2);
        rgb[0] += 1.35 * falloff;
        rgb[1] += 1.08 * falloff;
        rgb[2] += 0.78 * falloff;
    }

    // Smooth matte chart holder surround
    let chart_feather = 0.008 + 0.015 * subject_defocus;
    let in_chart_u = smoothstep(0.14 - chart_feather, 0.14 + chart_feather, u)
        * (1.0 - smoothstep(0.86 - chart_feather, 0.86 + chart_feather, u));
    let in_chart_v = smoothstep(0.20 - chart_feather, 0.20 + chart_feather, v)
        * (1.0 - smoothstep(0.79 - chart_feather, 0.79 + chart_feather, v));
    let chart_mask = in_chart_u * in_chart_v;

    if chart_mask > 0.001 {
        let cu = ((u - 0.15) / 0.70).clamp(0.0, 0.9999);
        let cv = ((v - 0.22) / 0.55).clamp(0.0, 0.9999);
        let col = ((cu * 6.0).floor() as usize).min(5);
        let row = ((cv * 4.0).floor() as usize).min(3);
        let cell_u = (cu * 6.0).fract();
        let cell_v = (cv * 4.0).fract();
        let border = 0.065 + 0.10 * subject_defocus;
        let mut patch_color = MACBETH_PATCHES[row * 6 + col];

        if row == 0 && col == 0 {
            let stripe = ((cu * 140.0).sin() * (cv * 140.0).cos()).abs();
            let contrast_atten = 1.0 - 0.85 * subject_defocus;
            let mod_factor = 0.86 + 0.26 * stripe * contrast_atten;
            patch_color[0] *= mod_factor;
            patch_color[1] *= mod_factor;
            patch_color[2] *= mod_factor;
        }

        let edge_dist = cell_u.min(1.0 - cell_u).min(cell_v.min(1.0 - cell_v));
        let blend = smoothstep(0.02, border, edge_dist);
        let frame_gray = [0.045, 0.045, 0.048];
        let chart_rgb = lerp_rgb(frame_gray, patch_color, blend);
        rgb = lerp_rgb(rgb, chart_rgb, chart_mask);
    }

    // Continuous + stepped densitometer wedge below the Macbeth chart
    let in_wedge_v = smoothstep(0.825 - chart_feather, 0.825 + chart_feather, v)
        * (1.0 - smoothstep(0.915 - chart_feather, 0.915 + chart_feather, v));
    let wedge_mask = in_chart_u * in_wedge_v;
    if wedge_mask > 0.001 {
        let ramp = ((u - 0.15) / 0.70).clamp(0.0, 1.0);
        let wedge_rgb = [ramp, ramp, ramp];
        rgb = lerp_rgb(rgb, wedge_rgb, wedge_mask);
    }

    rgb
}

fn sample_neon_night_street(
    u: f32,
    v: f32,
    subject_defocus: f32,
    bg_defocus: f32,
    time_sec: f32,
) -> [f32; 3] {
    let horizon = 0.54;
    let horizon_blend = smoothstep(horizon - 0.02, horizon + 0.02, v);
    let sky_ratio = (v / horizon).clamp(0.0, 1.0);
    let sky_rgb = [
        0.025 + 0.06 * sky_ratio,
        0.035 + 0.09 * sky_ratio,
        0.09 + 0.18 * sky_ratio,
    ];
    let road_ratio = ((v - horizon) / (1.0 - horizon)).clamp(0.0, 1.0);
    let ripple = ((v * 115.0 + time_sec * 2.0).sin() * 0.5 + 0.5) * (1.0 - subject_defocus * 0.7);
    // Wet asphalt reflections of left magenta neon and right cyan neon
    let left_refl = (-((u - 0.27) / 0.14).powi(2)).exp() * (1.0 - road_ratio * 0.55);
    let right_refl = (-((u - 0.73) / 0.14).powi(2)).exp() * (1.0 - road_ratio * 0.55);
    let road_rgb = [
        0.03 + (0.14 + 0.42 * left_refl) * ripple,
        0.04 + (0.10 + 0.34 * right_refl) * ripple,
        0.07 + (0.18 + 0.18 * left_refl + 0.46 * right_refl) * ripple,
    ];
    let mut rgb = lerp_rgb(sky_rgb, road_rgb, horizon_blend);

    let feather = 0.012 + 0.022 * subject_defocus;

    // Left warm crimson/magenta neon sign with soft halation aura
    let left_u = smoothstep(0.16 - feather, 0.16 + feather, u)
        * (1.0 - smoothstep(0.38 - feather, 0.38 + feather, u));
    let left_v = smoothstep(0.20 - feather, 0.20 + feather, v)
        * (1.0 - smoothstep(0.44 - feather, 0.44 + feather, v));
    let left_mask = left_u * left_v;
    if left_mask > 0.001 {
        let grill = ((v * 120.0).sin().abs()) * (1.0 - 0.85 * subject_defocus);
        let sign_rgb = [1.18 * (0.70 + 0.30 * grill), 0.18, 0.28];
        rgb = lerp_rgb(rgb, sign_rgb, left_mask);
    }

    // Right electric cyan/teal neon sign with soft aura
    let right_u = smoothstep(0.62 - feather, 0.62 + feather, u)
        * (1.0 - smoothstep(0.84 - feather, 0.84 + feather, u));
    let right_v = smoothstep(0.24 - feather, 0.24 + feather, v)
        * (1.0 - smoothstep(0.46 - feather, 0.46 + feather, v));
    let right_mask = right_u * right_v;
    if right_mask > 0.001 {
        let grill = ((u * 120.0).cos().abs()) * (1.0 - 0.85 * subject_defocus);
        let sign_rgb = [0.14, 0.88 * (0.70 + 0.30 * grill), 1.14];
        rgb = lerp_rgb(rgb, sign_rgb, right_mask);
    }

    // Distant streetlamp & taillight bokeh orbs
    for (bx, by, col) in [
        (0.46_f32, 0.48_f32, [1.25, 0.34, 0.14]),
        (0.54_f32, 0.45_f32, [1.15, 0.86, 0.30]),
        (0.50_f32, 0.51_f32, [0.26, 0.82, 1.18]),
    ] {
        let dist = ((u - bx).powi(2) + (v - by).powi(2)).sqrt();
        let rad = 0.026 + 0.042 * bg_defocus;
        if dist < rad {
            let edge_fade = 1.0 - smoothstep(rad * 0.65, rad, dist);
            let intensity = edge_fade * (1.0 - 0.35 * bg_defocus);
            rgb[0] += col[0] * intensity;
            rgb[1] += col[1] * intensity;
            rgb[2] += col[2] * intensity;
        }
    }

    rgb
}

fn sample_golden_hour_backdrop(u: f32, v: f32, bg_defocus: f32) -> [f32; 3] {
    let mut rgb = [
        (0.78 - 0.40 * v).clamp(0.10, 0.90),
        (0.50 - 0.26 * v).clamp(0.08, 0.70),
        (0.30 - 0.12 * v).clamp(0.06, 0.50),
    ];
    let hill_line = 0.66 + 0.03 * (u * 5.5).sin();
    let hill_mask = smoothstep(hill_line - 0.03, hill_line + 0.03, v);
    let hill_rgb = [0.22, 0.15, 0.14];
    rgb = lerp_rgb(rgb, hill_rgb, hill_mask * 0.65);

    // Setting golden sun & soft background bokeh circles at 4.5m
    let sun_d = ((u - 0.24).powi(2) + (v - 0.22).powi(2)).sqrt();
    let sun_r = 0.085 + 0.045 * bg_defocus;
    if sun_d < sun_r {
        let glow = (1.0 - smoothstep(0.0, sun_r, sun_d)).powi(2);
        rgb[0] += 1.15 * glow;
        rgb[1] += 0.86 * glow;
        rgb[2] += 0.42 * glow;
    }
    for (bx, by, b_rad, b_col) in [
        (0.18_f32, 0.48_f32, 0.042_f32, [0.45, 0.32, 0.16]),
        (0.80_f32, 0.34_f32, 0.050_f32, [0.42, 0.28, 0.18]),
        (0.76_f32, 0.60_f32, 0.038_f32, [0.38, 0.26, 0.15]),
    ] {
        let bd = ((u - bx).powi(2) + (v - by).powi(2)).sqrt();
        let rad = b_rad + 0.025 * bg_defocus;
        if bd < rad {
            let fade = 1.0 - smoothstep(rad * 0.55, rad, bd);
            rgb[0] += b_col[0] * fade;
            rgb[1] += b_col[1] * fade;
            rgb[2] += b_col[2] * fade;
        }
    }
    rgb
}

fn sample_golden_hour_portrait(u: f32, v: f32, subject_defocus: f32, bg_defocus: f32) -> [f32; 3] {
    let mut rgb = sample_golden_hour_backdrop(u, v, bg_defocus);
    let feather = 0.010 + 0.024 * subject_defocus;

    // Shoulders & collar silhouette (v in 0.72..1.0)
    let shoulder_u = (u - 0.52) / 0.29;
    let shoulder_v = (v - 0.96) / 0.28;
    let sh_d = (shoulder_u * shoulder_u + shoulder_v * shoulder_v).sqrt();
    let shoulder_mask = 1.0 - smoothstep(1.0 - feather * 2.5, 1.0 + feather * 2.5, sh_d);
    if shoulder_mask > 0.001 {
        let rim = (1.0 - shoulder_u.clamp(-1.0, 1.0)) * 0.12;
        let jacket_rgb = [0.16 + rim, 0.14 + rim * 0.7, 0.15 + rim * 0.4];
        rgb = lerp_rgb(rgb, jacket_rgb, shoulder_mask);
    }

    // Neck column with soft chin shadow
    let neck_dx = (u - 0.52).abs();
    let neck_in_v = smoothstep(0.60, 0.64, v) * (1.0 - smoothstep(0.78, 0.83, v));
    let neck_mask = (1.0 - smoothstep(0.058 - feather, 0.058 + feather, neck_dx)) * neck_in_v;
    if neck_mask > 0.001 {
        let chin_shadow = smoothstep(0.62, 0.74, v);
        let neck_light = 0.52 + 0.26 * chin_shadow - (u - 0.52) * 1.1;
        let neck_rgb = [0.74 * neck_light, 0.54 * neck_light, 0.42 * neck_light];
        rgb = lerp_rgb(rgb, neck_rgb, neck_mask);
    }

    // Hair silhouette & warm golden rim-light around head
    let hx = (u - 0.52) / 0.195;
    let hy = (v - 0.45) / 0.235;
    let hd = (hx * hx + hy * hy).sqrt();
    let hair_mask = 1.0 - smoothstep(1.0 - feather * 2.0, 1.0 + feather * 2.0, hd);
    if hair_mask > 0.001 {
        let strand = ((u * 95.0 + v * 30.0).sin() * 0.045) * (1.0 - subject_defocus);
        let rim_sun = ((-hx).max(0.0) * (-hy + 0.3).max(0.0)).powf(1.4) * 0.55;
        let hair_rgb = [
            (0.20 + rim_sun * 0.95 + strand).clamp(0.05, 1.0),
            (0.13 + rim_sun * 0.62 + strand * 0.7).clamp(0.04, 0.85),
            (0.10 + rim_sun * 0.28 + strand * 0.4).clamp(0.03, 0.65),
        ];
        rgb = lerp_rgb(rgb, hair_rgb, hair_mask);
    }

    // Sculpted 3D Face oval with eyes, catchlights, eyebrows, nose bridge, and lips
    let fx = (u - 0.52) / 0.145;
    let fy = (v - 0.47) / 0.185;
    let fd = (fx * fx + fy * fy).sqrt();
    let face_mask = 1.0 - smoothstep(1.0 - feather * 2.2, 1.0 + feather * 2.2, fd);
    if face_mask > 0.001 {
        let nz = (1.0 - (fd.min(1.0)).powi(2)).sqrt();
        let key_light = (-fx * 0.42 - fy * 0.22 + nz * 0.82).clamp(0.28, 1.12);
        let pore_tex = ((u * 72.0).sin() * (v * 72.0).cos()) * 0.015 * (1.0 - subject_defocus);
        let cheek_blush = (-((fx.abs() - 0.45).powi(2) + (fy - 0.12).powi(2)) * 12.0).exp() * 0.06;
        let mut face_rgb = [
            (0.80 * key_light + cheek_blush + pore_tex).clamp(0.08, 1.05),
            (0.59 * key_light + pore_tex).clamp(0.06, 0.96),
            (0.46 * key_light + pore_tex).clamp(0.05, 0.88),
        ];

        for eye_cx in [0.472_f32, 0.568_f32] {
            let brow_d = (((u - eye_cx) / 0.028).powi(2) + ((v - 0.418) / 0.007).powi(2)).sqrt();
            let brow_w = 1.0 - smoothstep(0.7, 1.2 + subject_defocus, brow_d);
            face_rgb = lerp_rgb(face_rgb, [0.18, 0.12, 0.10], brow_w * 0.75);

            let eye_d = (((u - eye_cx) / 0.020).powi(2) + ((v - 0.445) / 0.011).powi(2)).sqrt();
            let eye_w = 1.0 - smoothstep(0.75, 1.15 + subject_defocus * 0.8, eye_d);
            if eye_w > 0.001 {
                face_rgb = lerp_rgb(face_rgb, [0.86, 0.83, 0.80], eye_w);
                let iris_d = ((u - eye_cx).powi(2) + (v - 0.445).powi(2)).sqrt();
                let iris_w = 1.0 - smoothstep(0.006, 0.011 + 0.005 * subject_defocus, iris_d);
                face_rgb = lerp_rgb(face_rgb, [0.16, 0.11, 0.09], iris_w);
                let catch_d = ((u - (eye_cx - 0.003)).powi(2) + (v - 0.442).powi(2)).sqrt();
                let catch_w = (1.0 - smoothstep(0.0015, 0.0045 + 0.006 * subject_defocus, catch_d))
                    * (1.0 - 0.6 * subject_defocus);
                face_rgb = lerp_rgb(face_rgb, [1.0, 0.98, 0.94], catch_w);
            }
        }

        let nose_bridge = (-((u - 0.516) / 0.010).powi(2)).exp()
            * smoothstep(0.44, 0.47, v)
            * (1.0 - smoothstep(0.51, 0.54, v));
        face_rgb[0] += 0.07 * nose_bridge;
        face_rgb[1] += 0.05 * nose_bridge;
        face_rgb[2] += 0.04 * nose_bridge;

        let lip_d =
            (((u - eye_lip_center()) / 0.032).powi(2) + ((v - 0.562) / 0.013).powi(2)).sqrt();
        let lip_w = 1.0 - smoothstep(0.7, 1.15 + subject_defocus * 0.6, lip_d);
        face_rgb = lerp_rgb(face_rgb, [0.64, 0.34, 0.32], lip_w * 0.72);

        let bang_mask = (1.0 - smoothstep(0.30, 0.37, v + (u - 0.48) * 0.25)) * face_mask;
        face_rgb = lerp_rgb(face_rgb, [0.22, 0.14, 0.11], bang_mask * 0.85);

        rgb = lerp_rgb(rgb, face_rgb, face_mask);
    }

    rgb
}

#[inline]
const fn eye_lip_center() -> f32 {
    0.52
}

#[inline]
// SAFETY-OF-CAST: 24-bit masked integer (n & 0x00FF_FFFF) fits losslessly in f32 mantissa.
#[expect(
    clippy::cast_precision_loss,
    reason = "24-bit masked integer (n & 0x00FF_FFFF) fits losslessly in 24-bit f32 mantissa"
)]
fn pseudo_noise(x: u32, y: u32, frame: u32) -> f32 {
    let mut n = x
        .wrapping_mul(374_761_393)
        .wrapping_add(y.wrapping_mul(668_265_263))
        .wrapping_add(frame.wrapping_mul(2_147_483_647));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    n ^= n >> 16;
    (n & 0x00FF_FFFF) as f32 / 16_777_215.0
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn test_encode_rgb_to_bmp_valid_header_and_size() {
        let rgb = vec![128u8; 16 * 12 * 3];
        let bmp = encode_rgb_to_bmp(&rgb, 16, 12);
        assert_eq!(&bmp[0..2], b"BM");
        assert_eq!(bmp.len(), 54 + 16 * 12 * 3);
    }
}
