//! Clean-room Dark-Channel Prior + He–Sun–Tang `O(N)` Guided-Filter Transmission Dehaze
//! (`vkdt/dehaze` equivalent) with `O(1)`-per-pixel separable Van Herk sliding-window minimum
//! filtering, automatic top-`0.1%` colored airlight estimation, and `wide::f32x8` / `wide::f64x4`
//! SIMD row passes.

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use crate::error::LensOpticsError;
use crate::finishing_simd::{
    LUMA_B, LUMA_G, LUMA_R, luma709, sanitize_nonneg_scalar, sanitize_nonneg_simd8, smoothstep,
    smoothstep_simd8,
};
use crate::spatial_filters::{
    SIMD_F32_LANES, SpatialFilterScratch, f64_to_f32, load_f32x8, usize_to_f64,
};

/// Minimum allowed [`GuidedDehazeConfig::strength`] (`-1.0` adds strong atmospheric fog).
pub const MIN_GUIDED_DEHAZE_STRENGTH: f32 = -1.0;
/// Maximum allowed [`GuidedDehazeConfig::strength`] (`+1.0` applies full dark-channel haze removal).
pub const MAX_GUIDED_DEHAZE_STRENGTH: f32 = 1.0;
/// Default half-width (`7 px` -> `15×15` patch) for the dark-channel patch minimum filter.
pub const DEFAULT_GUIDED_PATCH_RADIUS: usize = 7;
/// Default half-width (`28 px` -> `57×57` window, `4×` [`DEFAULT_GUIDED_PATCH_RADIUS`]) for
/// He–Sun–Tang guided transmission refinement.
pub const DEFAULT_GUIDED_FILTER_RADIUS: usize = 28;
/// Default variance regularization `eps` (`1e-3`) for guided filter edge snapping.
pub const DEFAULT_GUIDED_FILTER_EPS: f32 = 1.0e-3;
/// Strict minimum permitted variance regularization `eps` (`1e-7`) preventing subnormal division
/// overflow and `NaN`/`Inf` guided filter slopes.
pub const MIN_GUIDED_FILTER_EPS: f32 = 1.0e-7;
/// Default lower transmission clamp `t_0` (`0.10`) preventing noise blow-up in dense haze/sky.
pub const DEFAULT_GUIDED_MIN_TRANSMISSION: f32 = 0.10;
/// Strict minimum permitted transmission floor (`1e-3`) guarding radiance recovery division.
pub const MIN_ALLOWED_TRANSMISSION: f32 = 1.0e-3;
/// Default normalized dark-channel onset (`0.72`) where sky-guard attenuation begins.
pub const DEFAULT_SKY_GUARD_START: f32 = 0.72;
/// Default normalized dark-channel ceiling (`0.96`) where sky-guard attenuation saturates.
pub const DEFAULT_SKY_GUARD_END: f32 = 0.96;
/// Lower safety clamp (`1e-3`) keeping estimated/resolved airlight channels strictly positive.
pub const AIRLIGHT_MIN_CHANNEL: f32 = 1.0e-3;
/// Upper finite clamp (`1e4`) keeping estimated/resolved airlight channels bounded on HDR inputs.
pub const AIRLIGHT_MAX_CHANNEL: f32 = 1.0e4;

const AIRLIGHT_TOP_DIVISOR: usize = 1_000;
/// Maximum long-edge dimension (`512 px`) for fast pyramid airlight estimation so multi-MP frames
/// avoid allocating full-resolution Van Herk dark-channel buffers while preserving `A` within `1e-3`.
pub const AIRLIGHT_PYRAMID_MAX_EDGE: usize = 512;
use crate::dehaze_fast::{FastGuidedDehazeGrid, fast_guided_dehaze_grid};
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const AIRLIGHT_PARALLEL_MIN_PIXELS: usize = 65_536;
const DEFAULT_NEUTRAL_AIRLIGHT: [f32; 3] = [0.86, 0.86, 0.86];
const FOG_AUTO_AIRLIGHT_FLOOR: f32 = 0.86;
const FOG_VEIL_GAIN: f32 = 0.45;
const FOG_LUMA_ATTENUATION: f32 = 0.45;
const SKY_GUARD_ATTENUATION: f32 = 0.45;
const SKY_GUARD_SPAN_EPS: f32 = 1.0e-6;
pub(crate) const GUIDE_LUMA_MAX: f32 = 4.0;

/// Configuration for Dark-Channel Patch-Min + He–Sun–Tang Guided-Filter Dehaze.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GuidedDehazeConfig {
    /// Dehaze strength in `[MIN_GUIDED_DEHAZE_STRENGTH, MAX_GUIDED_DEHAZE_STRENGTH]`.
    /// `0.0` is an exact `0-ULP` no-op; positive values remove haze; negative values synthesize
    /// atmospheric fog toward the resolved airlight `A`.
    pub strength: f32,
    /// Half-width in pixels of the square `(2 * patch_radius + 1)^2` dark-channel minimum patch.
    pub patch_radius: usize,
    /// Half-width in pixels of the He–Sun–Tang guided filter box window.
    pub guided_radius: usize,
    /// Regularization `eps > 0` added to local guide variance `var_I + eps`.
    pub guided_eps: f32,
    /// Minimum refined transmission floor `t_0` in `[MIN_ALLOWED_TRANSMISSION, 1.0]`.
    pub min_transmission: f32,
    /// Optional explicit linear RGB atmospheric airlight `A`; when `None`, estimated from the
    /// top `0.1%` brightest dark-channel pixels.
    pub airlight_override: Option<[f32; 3]>,
    /// Normalized dark-channel onset `[0.0, 1.0]` where sky-guard damping begins.
    pub sky_guard_start: f32,
    /// Normalized dark-channel ceiling `[sky_guard_start, 1.0]` where sky-guard damping saturates.
    /// Setting `sky_guard_start == sky_guard_end` disables sky-guard damping.
    pub sky_guard_end: f32,
}

impl Default for GuidedDehazeConfig {
    fn default() -> Self {
        Self {
            strength: 0.0,
            patch_radius: DEFAULT_GUIDED_PATCH_RADIUS,
            guided_radius: DEFAULT_GUIDED_FILTER_RADIUS,
            guided_eps: DEFAULT_GUIDED_FILTER_EPS,
            min_transmission: DEFAULT_GUIDED_MIN_TRANSMISSION,
            airlight_override: None,
            sky_guard_start: DEFAULT_SKY_GUARD_START,
            sky_guard_end: DEFAULT_SKY_GUARD_END,
        }
    }
}

impl GuidedDehazeConfig {
    /// Creates a [`GuidedDehazeConfig`] with standard physical defaults and the given `strength`.
    #[inline]
    #[must_use]
    pub fn with_strength(strength: f32) -> Self {
        Self {
            strength,
            ..Self::default()
        }
    }

    /// Validates all parameters for finiteness and physical bounds.
    ///
    /// # Errors
    ///
    /// Returns [`LensOpticsError::InvalidParameter`] if any field is non-finite or out of bounds.
    pub fn validate(&self) -> Result<(), LensOpticsError> {
        if !self.strength.is_finite()
            || !(MIN_GUIDED_DEHAZE_STRENGTH..=MAX_GUIDED_DEHAZE_STRENGTH).contains(&self.strength)
        {
            return Err(LensOpticsError::InvalidParameter(format!(
                "guided dehaze strength {} must be finite and within [{MIN_GUIDED_DEHAZE_STRENGTH}, {MAX_GUIDED_DEHAZE_STRENGTH}]",
                self.strength
            )));
        }
        if !self.guided_eps.is_finite() || self.guided_eps < MIN_GUIDED_FILTER_EPS {
            return Err(LensOpticsError::InvalidParameter(format!(
                "guided_eps {} must be finite and >= {MIN_GUIDED_FILTER_EPS}",
                self.guided_eps
            )));
        }
        if !self.min_transmission.is_finite()
            || !(MIN_ALLOWED_TRANSMISSION..=1.0).contains(&self.min_transmission)
        {
            return Err(LensOpticsError::InvalidParameter(format!(
                "min_transmission {} must be finite and within [{MIN_ALLOWED_TRANSMISSION}, 1.0]",
                self.min_transmission
            )));
        }
        if let Some(air) = self.airlight_override {
            for (ch, &val) in air.iter().enumerate() {
                if !val.is_finite() || !(AIRLIGHT_MIN_CHANNEL..=AIRLIGHT_MAX_CHANNEL).contains(&val)
                {
                    return Err(LensOpticsError::InvalidParameter(format!(
                        "airlight_override[{ch}] = {val} must be finite and within [{AIRLIGHT_MIN_CHANNEL}, {AIRLIGHT_MAX_CHANNEL}]"
                    )));
                }
            }
        }
        if !self.sky_guard_start.is_finite()
            || !self.sky_guard_end.is_finite()
            || !(0.0..=1.0).contains(&self.sky_guard_start)
            || !(0.0..=1.0).contains(&self.sky_guard_end)
            || self.sky_guard_start > self.sky_guard_end
        {
            return Err(LensOpticsError::InvalidParameter(format!(
                "sky_guard bounds ({}, {}) must be finite, within [0.0, 1.0], and satisfy start <= end",
                self.sky_guard_start, self.sky_guard_end
            )));
        }
        Ok(())
    }
}

/// Diagnostic summary returned by [`apply_guided_dehaze_plane_simd`] and
/// [`apply_guided_dehaze_plane_with_scratch`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GuidedDehazeReport {
    /// Resolved linear RGB atmospheric airlight `A`.
    pub airlight: [f32; 3],
    /// Minimum refined transmission `t` observed across the frame (`1.0` when `strength == 0.0`).
    pub min_refined_transmission: f32,
    /// Arithmetic mean refined transmission `t` across the frame (`1.0` when `strength == 0.0`).
    pub mean_refined_transmission: f32,
}

/// Reusable planar scratch workspace avoiding per-frame heap allocations across repeated calls to
/// [`apply_guided_dehaze_plane_with_scratch`].
#[derive(Debug, Default)]
pub struct GuidedDehazeScratch {
    guide: Vec<f32>,
    trans: Vec<f32>,
    mean_i: Vec<f32>,
    mean_p: Vec<f32>,
    pub(crate) corr_i: Vec<f32>,
    pub(crate) corr_ip: Vec<f32>,
    temp_plane: Vec<f32>,
    spatial: SpatialFilterScratch,
}

impl GuidedDehazeScratch {
    /// Creates an empty scratch workspace that grows on first use and reuses capacity thereafter.
    #[inline]
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn ensure_plane_buffers(&mut self, width: usize, height: usize, total: usize) {
        self.guide.resize(total, 0.0);
        self.trans.resize(total, 0.0);
        self.mean_i.resize(total, 0.0);
        self.mean_p.resize(total, 0.0);
        self.corr_i.resize(total, 0.0);
        self.corr_ip.resize(total, 0.0);
        self.temp_plane.resize(total, 0.0);
        self.spatial.ensure_all_buffers(width, height, total);
    }

    fn ensure_min_filter_buffers(&mut self, width: usize, height: usize, total: usize) {
        self.temp_plane.resize(total, 0.0);
        self.trans.resize(total, 0.0);
        self.spatial.ensure_min_buffers(width, height, total);
    }
}

fn validate_plane_dims(len: usize, width: usize, height: usize) -> Result<usize, LensOpticsError> {
    if width == 0 || height == 0 {
        return Err(LensOpticsError::InvalidDimensions(format!(
            "plane dimensions ({width}x{height}) must be non-zero"
        )));
    }
    let Some(total) = width.checked_mul(height) else {
        return Err(LensOpticsError::InvalidDimensions(format!(
            "plane dimensions ({width}x{height}) overflow usize"
        )));
    };
    if len != total {
        return Err(LensOpticsError::InvalidDimensions(format!(
            "pixel buffer length {len} does not match {width}x{height} ({total})"
        )));
    }
    Ok(total)
}

fn fill_pixel_channel_min_simd(pixels: &[[f32; 3]], out: &mut [f32]) {
    let total = pixels.len();
    let mut idx = 0_usize;
    while idx + SIMD_F32_LANES <= total {
        let mut lane_red = [0.0_f32; SIMD_F32_LANES];
        let mut lane_green = [0.0_f32; SIMD_F32_LANES];
        let mut lane_blue = [0.0_f32; SIMD_F32_LANES];
        for lane in 0..SIMD_F32_LANES {
            lane_red[lane] = pixels[idx + lane][0];
            lane_green[lane] = pixels[idx + lane][1];
            lane_blue[lane] = pixels[idx + lane][2];
        }
        let min_v = sanitize_nonneg_simd8(f32x8::from(lane_red))
            .min(sanitize_nonneg_simd8(f32x8::from(lane_green)))
            .min(sanitize_nonneg_simd8(f32x8::from(lane_blue)));
        out[idx..idx + SIMD_F32_LANES].copy_from_slice(&min_v.to_array());
        idx += SIMD_F32_LANES;
    }
    while idx < total {
        let red = sanitize_nonneg_scalar(pixels[idx][0]);
        let green = sanitize_nonneg_scalar(pixels[idx][1]);
        let blue = sanitize_nonneg_scalar(pixels[idx][2]);
        out[idx] = red.min(green).min(blue);
        idx += 1;
    }
}

fn box_average_row_block_simd(
    pixels: &[[f32; 3]],
    width: usize,
    (x0, x1): (usize, usize),
    (y0, y1): (usize, usize),
) -> [f32; 3] {
    let mut sum_r = 0.0_f64;
    let mut sum_g = 0.0_f64;
    let mut sum_b = 0.0_f64;
    for y in y0..y1 {
        let row = &pixels[y * width + x0..y * width + x1];
        let mut x = 0_usize;
        let mut red_acc = f32x8::ZERO;
        let mut green_acc = f32x8::ZERO;
        let mut blue_acc = f32x8::ZERO;
        while x + SIMD_F32_LANES <= row.len() {
            let mut red_lanes = [0.0_f32; SIMD_F32_LANES];
            let mut green_lanes = [0.0_f32; SIMD_F32_LANES];
            let mut blue_lanes = [0.0_f32; SIMD_F32_LANES];
            for lane in 0..SIMD_F32_LANES {
                let px = row[x + lane];
                red_lanes[lane] = px[0];
                green_lanes[lane] = px[1];
                blue_lanes[lane] = px[2];
            }
            red_acc += sanitize_nonneg_simd8(f32x8::from(red_lanes));
            green_acc += sanitize_nonneg_simd8(f32x8::from(green_lanes));
            blue_acc += sanitize_nonneg_simd8(f32x8::from(blue_lanes));
            x += SIMD_F32_LANES;
        }
        sum_r += f64::from(red_acc.reduce_add());
        sum_g += f64::from(green_acc.reduce_add());
        sum_b += f64::from(blue_acc.reduce_add());
        while x < row.len() {
            let px = row[x];
            sum_r += f64::from(sanitize_nonneg_scalar(px[0]));
            sum_g += f64::from(sanitize_nonneg_scalar(px[1]));
            sum_b += f64::from(sanitize_nonneg_scalar(px[2]));
            x += 1;
        }
    }
    let inv = 1.0 / usize_to_f64((y1 - y0).saturating_mul(x1 - x0).max(1));
    [
        f64_to_f32(sum_r * inv),
        f64_to_f32(sum_g * inv),
        f64_to_f32(sum_b * inv),
    ]
}

fn box_downsample_rgb_for_airlight_simd(
    pixels: &[[f32; 3]],
    (width, height): (usize, usize),
    stride: usize,
) -> (Vec<[f32; 3]>, usize, usize) {
    let dw = width.div_ceil(stride).max(1);
    let dh = height.div_ceil(stride).max(1);
    let mut small = vec![[0.0_f32; 3]; dw * dh];
    let fill_row = |(dy, dst_row): (usize, &mut [[f32; 3]])| {
        let y0 = dy * stride;
        let y1 = (y0 + stride).min(height);
        for (dx, dst_px) in dst_row.iter_mut().enumerate() {
            let x0 = dx * stride;
            let x1 = (x0 + stride).min(width);
            *dst_px = box_average_row_block_simd(pixels, width, (x0, x1), (y0, y1));
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if width.saturating_mul(height) >= AIRLIGHT_PARALLEL_MIN_PIXELS {
        small
            .par_chunks_exact_mut(dw)
            .enumerate()
            .for_each(fill_row);
        return (small, dw, dh);
    }
    small.chunks_exact_mut(dw).enumerate().for_each(fill_row);
    (small, dw, dh)
}

fn estimate_airlight_fullres_with_scratch(
    pixels: &[[f32; 3]],
    dims: (usize, usize),
    patch_radius: usize,
    scratch: &mut GuidedDehazeScratch,
) -> [f32; 3] {
    let total = dims.0 * dims.1;
    scratch.ensure_min_filter_buffers(dims.0, dims.1, total);

    fill_pixel_channel_min_simd(pixels, &mut scratch.temp_plane[..total]);
    scratch.spatial.van_herk_min_2d(
        &scratch.temp_plane[..total],
        &mut scratch.trans[..total],
        dims,
        patch_radius,
    );

    let dark_channel = &scratch.trans[..total];
    let select_buf = &mut scratch.spatial.horiz_plane[..total];
    select_buf.copy_from_slice(dark_channel);

    let top_count = total.div_ceil(AIRLIGHT_TOP_DIVISOR).max(1);
    let kth = total.saturating_sub(top_count);
    let (_, threshold_ref, _) = select_buf.select_nth_unstable_by(kth, f32::total_cmp);
    let threshold = *threshold_ref;

    let mut strict_sum = [0.0_f64; 3];
    let mut strict_count = 0_usize;
    let mut tie_sum = [0.0_f64; 3];
    let mut tie_count = 0_usize;

    for (idx, &dc) in dark_channel.iter().enumerate() {
        let px = pixels[idx];
        let red = f64::from(sanitize_nonneg_scalar(px[0]));
        let green = f64::from(sanitize_nonneg_scalar(px[1]));
        let blue = f64::from(sanitize_nonneg_scalar(px[2]));
        if dc > threshold {
            strict_sum[0] += red;
            strict_sum[1] += green;
            strict_sum[2] += blue;
            strict_count += 1;
        } else if dc >= threshold {
            tie_sum[0] += red;
            tie_sum[1] += green;
            tie_sum[2] += blue;
            tie_count += 1;
        }
    }

    let needed_ties = top_count.saturating_sub(strict_count);
    let used_ties = needed_ties.min(tie_count);
    let denom = usize_to_f64((strict_count + used_ties).max(1));
    let tie_weight = if tie_count > 0 && used_ties > 0 {
        usize_to_f64(used_ties) / usize_to_f64(tie_count)
    } else {
        0.0
    };

    std::array::from_fn(|ch| {
        let avg = (strict_sum[ch] + tie_sum[ch] * tie_weight) / denom;
        let val = f64_to_f32(avg);
        if val.is_finite() {
            val.clamp(AIRLIGHT_MIN_CHANNEL, AIRLIGHT_MAX_CHANNEL)
        } else {
            AIRLIGHT_MIN_CHANNEL
        }
    })
}

fn estimate_airlight_with_scratch(
    pixels: &[[f32; 3]],
    dims: (usize, usize),
    patch_radius: usize,
    scratch: &mut GuidedDehazeScratch,
) -> [f32; 3] {
    let long_edge = dims.0.max(dims.1);
    if long_edge > AIRLIGHT_PYRAMID_MAX_EDGE {
        let stride = long_edge.div_ceil(AIRLIGHT_PYRAMID_MAX_EDGE);
        let (small, dw, dh) = box_downsample_rgb_for_airlight_simd(pixels, dims, stride);
        let scaled_radius = if patch_radius == 0 {
            0
        } else {
            ((patch_radius.saturating_add(stride / 2)) / stride).max(1)
        };
        return estimate_airlight_fullres_with_scratch(&small, (dw, dh), scaled_radius, scratch);
    }
    estimate_airlight_fullres_with_scratch(pixels, dims, patch_radius, scratch)
}

/// Estimates the colored linear RGB atmospheric airlight `A` from the top `0.1%` brightest
/// dark-channel pixels using separable `O(1)`-per-pixel Van Herk minimum filtering, clamped safely
/// within `[AIRLIGHT_MIN_CHANNEL, AIRLIGHT_MAX_CHANNEL]`.
///
/// # Errors
///
/// Returns [`LensOpticsError::InvalidDimensions`] when `width == 0`, `height == 0`, or
/// `pixels.len() != width * height`.
pub fn estimate_guided_dehaze_airlight(
    pixels: &[[f32; 3]],
    width: usize,
    height: usize,
    patch_radius: usize,
) -> Result<[f32; 3], LensOpticsError> {
    let _total = validate_plane_dims(pixels.len(), width, height)?;
    let mut scratch = GuidedDehazeScratch::new();
    Ok(estimate_airlight_with_scratch(
        pixels,
        (width, height),
        patch_radius,
        &mut scratch,
    ))
}

fn fill_norm_min_and_guide_simd(
    pixels: &[[f32; 3]],
    airlight: [f32; 3],
    norm_min_out: &mut [f32],
    guide_out: &mut [f32],
) {
    let total = pixels.len();
    let inv_air = [
        1.0 / airlight[0].max(AIRLIGHT_MIN_CHANNEL),
        1.0 / airlight[1].max(AIRLIGHT_MIN_CHANNEL),
        1.0 / airlight[2].max(AIRLIGHT_MIN_CHANNEL),
    ];
    let inv_air_luma = 1.0 / luma709(airlight).max(AIRLIGHT_MIN_CHANNEL);
    let inv_red_v = f32x8::splat(inv_air[0]);
    let inv_green_v = f32x8::splat(inv_air[1]);
    let inv_blue_v = f32x8::splat(inv_air[2]);
    let inv_luma_v = f32x8::splat(inv_air_luma);
    let weight_red_v = f32x8::splat(LUMA_R);
    let weight_green_v = f32x8::splat(LUMA_G);
    let weight_blue_v = f32x8::splat(LUMA_B);
    let guide_max_v = f32x8::splat(GUIDE_LUMA_MAX);

    let mut idx = 0_usize;
    while idx + SIMD_F32_LANES <= total {
        let mut lane_red = [0.0_f32; SIMD_F32_LANES];
        let mut lane_green = [0.0_f32; SIMD_F32_LANES];
        let mut lane_blue = [0.0_f32; SIMD_F32_LANES];
        for lane in 0..SIMD_F32_LANES {
            lane_red[lane] = pixels[idx + lane][0];
            lane_green[lane] = pixels[idx + lane][1];
            lane_blue[lane] = pixels[idx + lane][2];
        }
        let red_v = sanitize_nonneg_simd8(f32x8::from(lane_red));
        let green_v = sanitize_nonneg_simd8(f32x8::from(lane_green));
        let blue_v = sanitize_nonneg_simd8(f32x8::from(lane_blue));
        let nmin = (red_v * inv_red_v)
            .min(green_v * inv_green_v)
            .min(blue_v * inv_blue_v);
        let guide = ((red_v * weight_red_v + green_v * weight_green_v + blue_v * weight_blue_v)
            * inv_luma_v)
            .max(f32x8::ZERO)
            .min(guide_max_v);
        norm_min_out[idx..idx + SIMD_F32_LANES].copy_from_slice(&nmin.to_array());
        guide_out[idx..idx + SIMD_F32_LANES].copy_from_slice(&guide.to_array());
        idx += SIMD_F32_LANES;
    }

    while idx < total {
        let red = sanitize_nonneg_scalar(pixels[idx][0]);
        let green = sanitize_nonneg_scalar(pixels[idx][1]);
        let blue = sanitize_nonneg_scalar(pixels[idx][2]);
        norm_min_out[idx] = (red * inv_air[0])
            .min(green * inv_air[1])
            .min(blue * inv_air[2]);
        guide_out[idx] = (luma709([red, green, blue]) * inv_air_luma).clamp(0.0, GUIDE_LUMA_MAX);
        idx += 1;
    }
}

fn build_raw_transmission_simd(dark_norm: &mut [f32], config: &GuidedDehazeConfig) {
    let total = dark_norm.len();
    let has_sky_guard = config.sky_guard_end > config.sky_guard_start + SKY_GUARD_SPAN_EPS;
    let strength_v = f32x8::splat(config.strength);
    let min_t_v = f32x8::splat(config.min_transmission);
    let atten_v = f32x8::splat(SKY_GUARD_ATTENUATION);

    let mut idx = 0_usize;
    while idx + SIMD_F32_LANES <= total {
        let dark_v = load_f32x8(&dark_norm[idx..])
            .max(f32x8::ZERO)
            .min(f32x8::ONE);
        let sky_guard = if has_sky_guard {
            f32x8::ONE
                - atten_v * smoothstep_simd8(config.sky_guard_start, config.sky_guard_end, dark_v)
        } else {
            f32x8::ONE
        };
        let trans_v = (f32x8::ONE - strength_v * sky_guard * dark_v)
            .max(min_t_v)
            .min(f32x8::ONE);
        dark_norm[idx..idx + SIMD_F32_LANES].copy_from_slice(&trans_v.to_array());
        idx += SIMD_F32_LANES;
    }

    while idx < total {
        let dark = dark_norm[idx].clamp(0.0, 1.0);
        let sky_guard = if has_sky_guard {
            1.0 - SKY_GUARD_ATTENUATION
                * smoothstep(config.sky_guard_start, config.sky_guard_end, dark)
        } else {
            1.0
        };
        dark_norm[idx] =
            (1.0 - config.strength * sky_guard * dark).clamp(config.min_transmission, 1.0);
        idx += 1;
    }
}

fn mul_planes_simd(lhs: &[f32], rhs: &[f32], dst: &mut [f32]) {
    let total = dst.len();
    let mut idx = 0_usize;
    while idx + SIMD_F32_LANES <= total {
        let prod = load_f32x8(&lhs[idx..]) * load_f32x8(&rhs[idx..]);
        dst[idx..idx + SIMD_F32_LANES].copy_from_slice(&prod.to_array());
        idx += SIMD_F32_LANES;
    }
    while idx < total {
        dst[idx] = lhs[idx] * rhs[idx];
        idx += 1;
    }
}

#[inline]
pub(crate) fn sanitize_min_transmission(min_transmission: f32) -> f32 {
    if min_transmission.is_finite() {
        min_transmission.clamp(MIN_ALLOWED_TRANSMISSION, 1.0)
    } else {
        MIN_ALLOWED_TRANSMISSION
    }
}

#[inline]
pub(crate) fn sanitize_airlight(airlight: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|ch| {
        let val = airlight[ch];
        if val.is_finite() {
            val.clamp(AIRLIGHT_MIN_CHANNEL, AIRLIGHT_MAX_CHANNEL)
        } else {
            DEFAULT_NEUTRAL_AIRLIGHT[ch]
        }
    })
}

fn solve_guided_ab_simd(scratch: &mut GuidedDehazeScratch, total: usize, guided_eps: f32) {
    let eps = if guided_eps.is_finite() {
        guided_eps.max(MIN_GUIDED_FILTER_EPS)
    } else {
        DEFAULT_GUIDED_FILTER_EPS
    };
    let eps_v = f32x8::splat(eps);
    let mut idx = 0_usize;
    while idx + SIMD_F32_LANES <= total {
        let guide_mean = load_f32x8(&scratch.mean_i[idx..]);
        let trans_mean = load_f32x8(&scratch.mean_p[idx..]);
        let guide_sq_mean = load_f32x8(&scratch.corr_i[idx..]);
        let cross_mean = load_f32x8(&scratch.corr_ip[idx..]);
        let variance = (guide_sq_mean - guide_mean * guide_mean).max(f32x8::ZERO);
        let covariance = cross_mean - guide_mean * trans_mean;
        let raw_slope = covariance / (variance + eps_v);
        let slope_v = raw_slope.is_finite().bitselect(raw_slope, f32x8::ZERO);
        let raw_bias = trans_mean - slope_v * guide_mean;
        let bias_v = raw_bias.is_finite().bitselect(raw_bias, trans_mean);
        scratch.temp_plane[idx..idx + SIMD_F32_LANES].copy_from_slice(&slope_v.to_array());
        scratch.trans[idx..idx + SIMD_F32_LANES].copy_from_slice(&bias_v.to_array());
        idx += SIMD_F32_LANES;
    }
    while idx < total {
        let guide_mean = scratch.mean_i[idx];
        let trans_mean = scratch.mean_p[idx];
        let variance = (scratch.corr_i[idx] - guide_mean * guide_mean).max(0.0);
        let covariance = scratch.corr_ip[idx] - guide_mean * trans_mean;
        let raw_slope = covariance / (variance + eps);
        let slope = if raw_slope.is_finite() {
            raw_slope
        } else {
            0.0
        };
        let raw_bias = trans_mean - slope * guide_mean;
        scratch.temp_plane[idx] = slope;
        scratch.trans[idx] = if raw_bias.is_finite() {
            raw_bias
        } else {
            trans_mean
        };
        idx += 1;
    }
}

fn eval_guided_output_simd(scratch: &mut GuidedDehazeScratch, total: usize, min_transmission: f32) {
    let min_t = sanitize_min_transmission(min_transmission);
    let min_t_v = f32x8::splat(min_t);
    let mut idx = 0_usize;
    while idx + SIMD_F32_LANES <= total {
        let slope_mean = load_f32x8(&scratch.corr_i[idx..]);
        let bias_mean = load_f32x8(&scratch.corr_ip[idx..]);
        let guide_v = load_f32x8(&scratch.guide[idx..]);
        let raw_q = slope_mean * guide_v + bias_mean;
        let refined_v = raw_q
            .is_finite()
            .bitselect(raw_q, min_t_v)
            .max(min_t_v)
            .min(f32x8::ONE);
        scratch.trans[idx..idx + SIMD_F32_LANES].copy_from_slice(&refined_v.to_array());
        idx += SIMD_F32_LANES;
    }
    while idx < total {
        let raw_q = scratch.corr_i[idx] * scratch.guide[idx] + scratch.corr_ip[idx];
        scratch.trans[idx] = if raw_q.is_finite() {
            raw_q.clamp(min_t, 1.0)
        } else {
            min_t
        };
        idx += 1;
    }
}

fn solve_guided_mean_ab_simd(
    dims: (usize, usize),
    radius: usize,
    guided_eps: f32,
    scratch: &mut GuidedDehazeScratch,
) {
    let total = dims.0 * dims.1;
    if radius == 0 {
        scratch.corr_i[..total].fill(0.0);
        scratch.corr_ip[..total].copy_from_slice(&scratch.trans[..total]);
        return;
    }

    scratch.spatial.box_mean_2d(
        &scratch.guide[..total],
        &mut scratch.mean_i[..total],
        dims,
        radius,
    );
    scratch.spatial.box_mean_2d(
        &scratch.trans[..total],
        &mut scratch.mean_p[..total],
        dims,
        radius,
    );

    mul_planes_simd(
        &scratch.guide[..total],
        &scratch.guide[..total],
        &mut scratch.temp_plane[..total],
    );
    scratch.spatial.box_mean_2d(
        &scratch.temp_plane[..total],
        &mut scratch.corr_i[..total],
        dims,
        radius,
    );

    mul_planes_simd(
        &scratch.guide[..total],
        &scratch.trans[..total],
        &mut scratch.temp_plane[..total],
    );
    scratch.spatial.box_mean_2d(
        &scratch.temp_plane[..total],
        &mut scratch.corr_ip[..total],
        dims,
        radius,
    );

    solve_guided_ab_simd(scratch, total, guided_eps);

    scratch.spatial.box_mean_2d(
        &scratch.temp_plane[..total],
        &mut scratch.corr_i[..total],
        dims,
        radius,
    );
    scratch.spatial.box_mean_2d(
        &scratch.trans[..total],
        &mut scratch.corr_ip[..total],
        dims,
        radius,
    );
}

fn refine_transmission_guided_simd(
    dims: (usize, usize),
    config: &GuidedDehazeConfig,
    scratch: &mut GuidedDehazeScratch,
) {
    let total = dims.0 * dims.1;
    if config.guided_radius == 0 {
        return;
    }
    solve_guided_mean_ab_simd(dims, config.guided_radius, config.guided_eps, scratch);
    eval_guided_output_simd(scratch, total, config.min_transmission);
}

/// Scalar single-pixel Koschmieder radiance recovery `(rgb - airlight) / t + airlight`.
#[inline]
#[must_use]
pub fn recover_guided_dehaze_pixel(
    rgb: [f32; 3],
    airlight: [f32; 3],
    transmission: f32,
    min_transmission: f32,
) -> [f32; 3] {
    let min_t = sanitize_min_transmission(min_transmission);
    let air = sanitize_airlight(airlight);
    let t_safe = if transmission.is_finite() {
        transmission.clamp(min_t, 1.0)
    } else {
        1.0
    };
    let inv_t = 1.0 / t_safe;
    std::array::from_fn(|ch| {
        let val = sanitize_nonneg_scalar(rgb[ch]);
        let recovered = (val - air[ch]) * inv_t + air[ch];
        if recovered.is_finite() {
            recovered.max(0.0)
        } else {
            0.0
        }
    })
}

/// Scalar single-pixel Koschmieder atmospheric fog veil (`strength < 0` twin).
#[inline]
#[must_use]
pub fn apply_guided_fog_pixel(
    rgb: [f32; 3],
    airlight: [f32; 3],
    fog_strength: f32,
    min_transmission: f32,
) -> ([f32; 3], f32) {
    let min_t = sanitize_min_transmission(min_transmission);
    let air = sanitize_airlight(airlight);
    let strength = if fog_strength.is_finite() {
        fog_strength.clamp(0.0, MAX_GUIDED_DEHAZE_STRENGTH)
    } else {
        0.0
    };
    let red = sanitize_nonneg_scalar(rgb[0]);
    let green = sanitize_nonneg_scalar(rgb[1]);
    let blue = sanitize_nonneg_scalar(rgb[2]);
    let luma = luma709([red, green, blue]).clamp(0.0, 1.0);
    let fog_alpha = strength * FOG_VEIL_GAIN * (1.0 - FOG_LUMA_ATTENUATION * luma);
    let trans = (1.0 - fog_alpha).clamp(min_t, 1.0);
    let veil = 1.0 - trans;
    let out = [
        red + (air[0] - red.min(air[0])) * veil,
        green + (air[1] - green.min(air[1])) * veil,
        blue + (air[2] - blue.min(air[2])) * veil,
    ];
    (out, trans)
}

fn recover_radiance_plane_simd(
    pixels: &mut [[f32; 3]],
    transmission: &[f32],
    airlight: [f32; 3],
    min_transmission: f32,
) -> (f32, f32) {
    let total = pixels.len();
    let min_t_floor = sanitize_min_transmission(min_transmission);
    let air = sanitize_airlight(airlight);
    let air_red_v = f32x8::splat(air[0]);
    let air_green_v = f32x8::splat(air[1]);
    let air_blue_v = f32x8::splat(air[2]);
    let min_t_v = f32x8::splat(min_t_floor);

    let mut min_t = 1.0_f32;
    let mut sum_t = 0.0_f64;
    let mut idx = 0_usize;

    while idx + SIMD_F32_LANES <= total {
        let mut lane_red = [0.0_f32; SIMD_F32_LANES];
        let mut lane_green = [0.0_f32; SIMD_F32_LANES];
        let mut lane_blue = [0.0_f32; SIMD_F32_LANES];
        for lane in 0..SIMD_F32_LANES {
            lane_red[lane] = pixels[idx + lane][0];
            lane_green[lane] = pixels[idx + lane][1];
            lane_blue[lane] = pixels[idx + lane][2];
        }
        let red_v = sanitize_nonneg_simd8(f32x8::from(lane_red));
        let green_v = sanitize_nonneg_simd8(f32x8::from(lane_green));
        let blue_v = sanitize_nonneg_simd8(f32x8::from(lane_blue));
        let raw_t = load_f32x8(&transmission[idx..]);
        let trans_v = raw_t
            .is_finite()
            .bitselect(raw_t, min_t_v)
            .max(min_t_v)
            .min(f32x8::ONE);
        let inv_t = f32x8::ONE / trans_v;
        let out_red = sanitize_nonneg_simd8((red_v - air_red_v) * inv_t + air_red_v).to_array();
        let out_green =
            sanitize_nonneg_simd8((green_v - air_green_v) * inv_t + air_green_v).to_array();
        let out_blue = sanitize_nonneg_simd8((blue_v - air_blue_v) * inv_t + air_blue_v).to_array();
        let trans_arr = trans_v.to_array();
        for lane in 0..SIMD_F32_LANES {
            pixels[idx + lane] = [out_red[lane], out_green[lane], out_blue[lane]];
            min_t = min_t.min(trans_arr[lane]);
            sum_t += f64::from(trans_arr[lane]);
        }
        idx += SIMD_F32_LANES;
    }

    while idx < total {
        let raw_t = transmission[idx];
        let trans = if raw_t.is_finite() {
            raw_t.clamp(min_t_floor, 1.0)
        } else {
            min_t_floor
        };
        pixels[idx] = recover_guided_dehaze_pixel(pixels[idx], air, trans, min_t_floor);
        min_t = min_t.min(trans);
        sum_t += f64::from(trans);
        idx += 1;
    }

    let mean_t = f64_to_f32(sum_t / usize_to_f64(total.max(1)));
    (min_t, mean_t)
}

fn apply_fog_plane_simd(
    pixels: &mut [[f32; 3]],
    airlight: [f32; 3],
    fog_strength: f32,
    min_transmission: f32,
) -> (f32, f32) {
    let total = pixels.len();
    let air_red_v = f32x8::splat(airlight[0]);
    let air_green_v = f32x8::splat(airlight[1]);
    let air_blue_v = f32x8::splat(airlight[2]);
    let weight_red_v = f32x8::splat(LUMA_R);
    let weight_green_v = f32x8::splat(LUMA_G);
    let weight_blue_v = f32x8::splat(LUMA_B);
    let gain_v = f32x8::splat(fog_strength * FOG_VEIL_GAIN);
    let luma_att_v = f32x8::splat(FOG_LUMA_ATTENUATION);
    let min_t_v = f32x8::splat(min_transmission);

    let mut min_t = 1.0_f32;
    let mut sum_t = 0.0_f64;
    let mut idx = 0_usize;

    while idx + SIMD_F32_LANES <= total {
        let mut lane_red = [0.0_f32; SIMD_F32_LANES];
        let mut lane_green = [0.0_f32; SIMD_F32_LANES];
        let mut lane_blue = [0.0_f32; SIMD_F32_LANES];
        for lane in 0..SIMD_F32_LANES {
            lane_red[lane] = pixels[idx + lane][0];
            lane_green[lane] = pixels[idx + lane][1];
            lane_blue[lane] = pixels[idx + lane][2];
        }
        let red_v = sanitize_nonneg_simd8(f32x8::from(lane_red));
        let green_v = sanitize_nonneg_simd8(f32x8::from(lane_green));
        let blue_v = sanitize_nonneg_simd8(f32x8::from(lane_blue));
        let luma_v = (red_v * weight_red_v + green_v * weight_green_v + blue_v * weight_blue_v)
            .max(f32x8::ZERO)
            .min(f32x8::ONE);
        let fog_alpha = gain_v * (f32x8::ONE - luma_att_v * luma_v);
        let trans_v = (f32x8::ONE - fog_alpha).max(min_t_v).min(f32x8::ONE);
        let veil_v = f32x8::ONE - trans_v;
        let out_red = (red_v + (air_red_v - red_v.min(air_red_v)) * veil_v).to_array();
        let out_green = (green_v + (air_green_v - green_v.min(air_green_v)) * veil_v).to_array();
        let out_blue = (blue_v + (air_blue_v - blue_v.min(air_blue_v)) * veil_v).to_array();
        let trans_arr = trans_v.to_array();
        for lane in 0..SIMD_F32_LANES {
            pixels[idx + lane] = [out_red[lane], out_green[lane], out_blue[lane]];
            min_t = min_t.min(trans_arr[lane]);
            sum_t += f64::from(trans_arr[lane]);
        }
        idx += SIMD_F32_LANES;
    }

    while idx < total {
        let (out, trans) =
            apply_guided_fog_pixel(pixels[idx], airlight, fog_strength, min_transmission);
        pixels[idx] = out;
        min_t = min_t.min(trans);
        sum_t += f64::from(trans);
        idx += 1;
    }

    let mean_t = f64_to_f32(sum_t / usize_to_f64(total.max(1)));
    (min_t, mean_t)
}

fn compute_transmission_into_scratch(
    pixels: &[[f32; 3]],
    dims: (usize, usize),
    config: &GuidedDehazeConfig,
    scratch: &mut GuidedDehazeScratch,
) -> [f32; 3] {
    let total = dims.0 * dims.1;
    let airlight = match config.airlight_override {
        Some(a) => a,
        None => estimate_airlight_with_scratch(pixels, dims, config.patch_radius, scratch),
    };
    scratch.ensure_plane_buffers(dims.0, dims.1, total);

    fill_norm_min_and_guide_simd(
        pixels,
        airlight,
        &mut scratch.temp_plane[..total],
        &mut scratch.guide[..total],
    );
    scratch.spatial.van_herk_min_2d(
        &scratch.temp_plane[..total],
        &mut scratch.trans[..total],
        dims,
        config.patch_radius,
    );
    build_raw_transmission_simd(&mut scratch.trans[..total], config);
    refine_transmission_guided_simd(dims, config, scratch);
    airlight
}

fn compute_subsampled_ab_into_scratch(
    pixels: &[[f32; 3]],
    dims: (usize, usize),
    grid: FastGuidedDehazeGrid,
    config: &GuidedDehazeConfig,
    scratch: &mut GuidedDehazeScratch,
) -> [f32; 3] {
    let airlight = match config.airlight_override {
        Some(a) => a,
        None => estimate_airlight_with_scratch(pixels, dims, config.patch_radius, scratch),
    };
    let sub_dims = (grid.sub_width, grid.sub_height);
    let sub_total = sub_dims.0 * sub_dims.1;
    scratch.ensure_plane_buffers(sub_dims.0, sub_dims.1, sub_total);
    crate::dehaze_fast::fill_subsampled_norm_min_and_guide(
        pixels,
        dims,
        grid,
        airlight,
        &mut scratch.temp_plane[..sub_total],
        &mut scratch.guide[..sub_total],
    );
    scratch.spatial.van_herk_min_2d(
        &scratch.temp_plane[..sub_total],
        &mut scratch.trans[..sub_total],
        sub_dims,
        grid.sub_patch_radius,
    );
    build_raw_transmission_simd(&mut scratch.trans[..sub_total], config);
    solve_guided_mean_ab_simd(sub_dims, grid.sub_guided_radius, config.guided_eps, scratch);
    airlight
}

/// Computes the resolved linear RGB airlight `A` and the He–Sun–Tang guided-filtered transmission
/// map `t(x, y) in [min_transmission, 1.0]` without modifying `pixels`.
///
/// # Errors
///
/// Returns [`LensOpticsError::InvalidDimensions`] on empty or mismatched plane dimensions and
/// [`LensOpticsError::InvalidParameter`] on invalid [`GuidedDehazeConfig`] parameters.
pub fn compute_guided_dehaze_transmission(
    pixels: &[[f32; 3]],
    width: usize,
    height: usize,
    config: &GuidedDehazeConfig,
) -> Result<([f32; 3], Vec<f32>), LensOpticsError> {
    let total = validate_plane_dims(pixels.len(), width, height)?;
    config.validate()?;
    if config.strength == 0.0 {
        let airlight = config.airlight_override.unwrap_or(DEFAULT_NEUTRAL_AIRLIGHT);
        return Ok((airlight, vec![1.0_f32; total]));
    }
    let mut scratch = GuidedDehazeScratch::new();
    if config.strength > 0.0 {
        let grid =
            fast_guided_dehaze_grid(width, height, config.patch_radius, config.guided_radius);
        if grid.stride > 1 {
            let airlight = compute_subsampled_ab_into_scratch(
                pixels,
                (width, height),
                grid,
                config,
                &mut scratch,
            );
            let trans = crate::dehaze_fast::evaluate_upsampled_transmission(
                pixels,
                (width, height),
                grid,
                airlight,
                config.min_transmission,
                &scratch,
            );
            return Ok((airlight, trans));
        }
        let airlight =
            compute_transmission_into_scratch(pixels, (width, height), config, &mut scratch);
        return Ok((airlight, scratch.trans[..total].to_vec()));
    }
    let fog_strength = -config.strength;
    let airlight = match config.airlight_override {
        Some(a) => a,
        None => estimate_airlight_with_scratch(
            pixels,
            (width, height),
            config.patch_radius,
            &mut scratch,
        )
        .map(|c| c.max(FOG_AUTO_AIRLIGHT_FLOOR)),
    };
    let mut trans = vec![1.0_f32; total];
    for (idx, &px) in pixels.iter().enumerate() {
        let (_, trans_val) =
            apply_guided_fog_pixel(px, airlight, fog_strength, config.min_transmission);
        trans[idx] = trans_val;
    }
    Ok((airlight, trans))
}

/// Applies Dark-Channel Patch-Min + He–Sun–Tang Guided-Filter Dehaze in place across a linear RGB
/// image plane (`width * height`), reusing `scratch` to avoid per-frame heap allocations.
///
/// Returns exact `0-ULP` identity without touching `pixels` when `config.strength == 0.0`.
///
/// # Errors
///
/// Returns [`LensOpticsError::InvalidDimensions`] on empty or mismatched plane dimensions and
/// [`LensOpticsError::InvalidParameter`] on invalid [`GuidedDehazeConfig`] parameters.
pub fn apply_guided_dehaze_plane_with_scratch(
    pixels: &mut [[f32; 3]],
    width: usize,
    height: usize,
    config: &GuidedDehazeConfig,
    scratch: &mut GuidedDehazeScratch,
) -> Result<GuidedDehazeReport, LensOpticsError> {
    let total = validate_plane_dims(pixels.len(), width, height)?;
    config.validate()?;

    if config.strength == 0.0 {
        return Ok(GuidedDehazeReport {
            airlight: config.airlight_override.unwrap_or(DEFAULT_NEUTRAL_AIRLIGHT),
            min_refined_transmission: 1.0,
            mean_refined_transmission: 1.0,
        });
    }

    if config.strength > 0.0 {
        let grid =
            fast_guided_dehaze_grid(width, height, config.patch_radius, config.guided_radius);
        if grid.stride > 1 {
            let airlight =
                compute_subsampled_ab_into_scratch(pixels, (width, height), grid, config, scratch);
            let (min_t, mean_t) = crate::dehaze_fast::recover_radiance_from_subsampled_ab(
                pixels,
                (width, height),
                grid,
                airlight,
                config.min_transmission,
                scratch,
            );
            return Ok(GuidedDehazeReport {
                airlight,
                min_refined_transmission: min_t,
                mean_refined_transmission: mean_t,
            });
        }
        let airlight = compute_transmission_into_scratch(pixels, (width, height), config, scratch);
        let (min_t, mean_t) = recover_radiance_plane_simd(
            pixels,
            &scratch.trans[..total],
            airlight,
            config.min_transmission,
        );
        return Ok(GuidedDehazeReport {
            airlight,
            min_refined_transmission: min_t,
            mean_refined_transmission: mean_t,
        });
    }

    let fog_strength = -config.strength;
    let airlight = match config.airlight_override {
        Some(a) => a,
        None => {
            estimate_airlight_with_scratch(pixels, (width, height), config.patch_radius, scratch)
                .map(|c| c.max(FOG_AUTO_AIRLIGHT_FLOOR))
        }
    };
    let (min_t, mean_t) =
        apply_fog_plane_simd(pixels, airlight, fog_strength, config.min_transmission);
    Ok(GuidedDehazeReport {
        airlight,
        min_refined_transmission: min_t,
        mean_refined_transmission: mean_t,
    })
}

/// Applies Dark-Channel Patch-Min + He–Sun–Tang Guided-Filter Dehaze in place across a linear RGB
/// image plane (`width * height`).
///
/// Convenience wrapper around [`apply_guided_dehaze_plane_with_scratch`] allocating a temporary
/// [`GuidedDehazeScratch`]. For repeated frame processing, prefer reusing [`GuidedDehazeScratch`].
///
/// # Errors
///
/// Returns [`LensOpticsError::InvalidDimensions`] on empty or mismatched plane dimensions and
/// [`LensOpticsError::InvalidParameter`] on invalid [`GuidedDehazeConfig`] parameters.
pub fn apply_guided_dehaze_plane_simd(
    pixels: &mut [[f32; 3]],
    width: usize,
    height: usize,
    config: &GuidedDehazeConfig,
) -> Result<GuidedDehazeReport, LensOpticsError> {
    let mut scratch = GuidedDehazeScratch::new();
    apply_guided_dehaze_plane_with_scratch(pixels, width, height, config, &mut scratch)
}
