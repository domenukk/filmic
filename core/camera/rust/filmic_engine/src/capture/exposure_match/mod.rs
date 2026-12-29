//! Preview-matched exposure for RAW developments, shared by every platform.
//!
//! The live viewfinder shows the platform ISP's auto-exposed, tone-mapped frame. RAW negatives
//! are metered for highlight headroom and skip the ISP rendering, so a straight development is
//! usually darker than what the user framed (and brighter on some front sensors). When the
//! caller passes the viewfinder's mean luma at shutter release, [`solve_preview_exposure_match`]
//! finds the global exposure offset that makes the developed frame match it.
//!
//! The solve develops a decimated proxy of the negative through the exact same
//! [`develop_mosaic_with_ungraded_policy`] path and recipe as the full-size development (GPU when
//! available, CPU fallback otherwise), so stock tone curves and grading are part of the match. The
//! proxy is sampled at even strides, preserving the Bayer phase without touching every sensor pixel.

#[cfg(test)]
use super::develop::develop_mosaic;
use super::{
    develop::{
        OutputGeometry, UngradedPreviewPolicy, develop_mosaic_with_ungraded_policy,
        downsample::downscale_float_plane_to_fit,
    },
    error::CaptureError,
    finishing::{CaptureFinishing, FinishingPlan, PreviewExposureMatch, plan_finishing},
    transform::{PixelRect, PixelSize, orient_region},
};
#[cfg(test)]
use crate::scopes::{AwbAlgorithm, compute_frame_scopes};
use crate::{
    constants::{LUMA_B, LUMA_G, LUMA_R, RGB_CHANNELS, U8_MAX_F32, U8_MODULUS},
    cpu_reference::cpu_grade_scene_rec2020_plane_with_noise_reference,
    gpu_compute_pipeline::{FilmicComputePipeline, ResidentExposureMatchSession},
    pipeline::{
        grading::{
            ensure_compute_pipeline_ready, extensions::finish_advanced_color,
            is_hardware_gpu_device, try_get_compute_pipeline,
        },
        negative::{
            DecodedLinearRawDng, RawMosaic, SceneLinearRawPayload,
            transform_camera_rgb_to_linear_rec2020_in_place_simd,
        },
        raw::demosaic_scene_linear_cfa_f32_with_ca_poly,
    },
    presets::{FilmStockId, resolve_active_lut},
    recipe::FilmRecipe,
};

/// Long edge (pixels) of the decimated proxy mosaic used for the solve (`256 px` preserves
/// `< 0.01 EV` global luma/std accuracy and full RCD demosaic parity at `4×` lower probe cost).
pub const PROXY_LONG_EDGE_PX: usize = 256;
/// Safeguarded secant clamp margin (`15%`) guaranteeing worst-case geometric bracket contraction.
const SECANT_BRACKET_MARGIN_FRAC: f32 = 0.15;
/// Minimum endpoint luma spread (IRE) required before taking a secant step over bisection.
const SECANT_MIN_LUMA_SPAN_IRE: f32 = 1.0e-3;
/// Viewfinder means at or below this (IRE) are treated as unreliable (lens cap, black frame).
pub const MIN_TARGET_LUMA_IRE: f32 = 1.0;
/// Viewfinder means at or above this (IRE) are treated as unreliable (fully clipped frame).
pub const MAX_TARGET_LUMA_IRE: f32 = 99.0;
/// Differences smaller than this (IRE) are left alone so near-matches never get re-rendered.
pub const MATCH_DEADBAND_IRE: f32 = 2.0;
/// Bisection stops once the proxy is within this many IRE of the target.
pub const MATCH_TOLERANCE_IRE: f32 = 0.6;
/// Largest brightening (EV) the solve may apply.
pub const MAX_POSITIVE_MATCH_EV: f32 = 2.25;
/// Largest darkening (EV) the solve may apply.
pub const MAX_NEGATIVE_MATCH_EV: f32 = -1.75;
/// Upper bound on safeguarded-secant / bisection iterations (early-exits within `MATCH_TOLERANCE_IRE`).
pub const MAX_MATCH_ITERATIONS: usize = 7;
/// Recipe exposure bounds enforced by `FilmRecipe::sanitize`.
const RECIPE_EXPOSURE_MIN_EV: f32 = -4.0;
/// Recipe exposure bounds enforced by `FilmRecipe::sanitize`.
const RECIPE_EXPOSURE_MAX_EV: f32 = 4.0;
/// Exposure offsets closer than this are reported as "no change".
const NO_CHANGE_EV: f32 = 0.05;
/// Highest 8-bit luma bin (`<= 15 IRE`) counted as a deep dark foreground surface (e.g. charcoal
/// doormat, dark wood shadow, night backdrop).
const DARK_FOREGROUND_MAX_BIN: usize = 38;
/// Basis-point denominator (`10_000` = 100.00%) used for cast-free histogram ratios and percentiles.
const BASIS_POINTS_FULL_SCALE: u64 = 10_000;
/// Basis-point denominator as `f32`.
const BASIS_POINTS_FULL_SCALE_F32: f32 = 10_000.0;
/// Basis-point max as `u16` (`10_000`).
const BASIS_POINTS_FULL_SCALE_U16: u16 = 10_000;
/// Histogram percentile in basis points (`7_500` = 75th percentile) measuring whether the main
/// non-background subject body is already well-exposed (unlike `p95`, which can be dominated by a
/// small `< 20%` sunlit window or skylight in an otherwise `-2 EV` underexposed room).
const SUBJECT_BODY_PERCENTILE_BPS: u64 = 7_500;
/// Histogram percentile in basis points (`9_500` = 95th percentile) used to measure where brighter
/// subject or window regions sit.
const SUBJECT_HIGHLIGHT_PERCENTILE_BPS: u64 = 9_500;
/// Dark-foreground fraction above which a bimodal low-key scene starts capping positive EV boost.
const LOW_KEY_DARK_FRACTION_START: f32 = 0.34;
/// Dark-foreground fraction at which the low-key positive EV cap reaches full strength.
const LOW_KEY_DARK_FRACTION_FULL: f32 = 0.48;
/// Minimum initial p75 subject-body luma (IRE) indicating the non-dark subject is already
/// well-exposed (distinguishes low-key scenes from backlit rooms with a small bright window).
const LOW_KEY_SUBJECT_P75_START_IRE: f32 = 34.0;
/// Initial p75 subject-body luma (IRE) at which the low-key positive EV cap reaches full strength.
const LOW_KEY_SUBJECT_P75_FULL_IRE: f32 = 43.0;
/// Maximum positive EV boost permitted on a strongly dark-dominant scene whose brighter subject
/// is already properly exposed (prevents lifting a black doormat to mid-grey and washing warm
/// wood into beige to chase an ISP-lifted mean luma).
const LOW_KEY_MAX_POSITIVE_EV: f32 = 0.35;
/// Initial p95 luma (IRE) above which the solver enforces a highlight-headroom ceiling so warm
/// midtone/highlight subjects are not pushed into highlight compression/desaturation.
const HIGHLIGHT_HEADROOM_GUARD_START_IRE: f32 = 48.0;
/// Maximum p95 luma (IRE) allowed when guarding already-exposed subject highlights.
const MAX_PROTECTED_SUBJECT_P95_IRE: f32 = 85.0;
/// Minimum `(target_ire - initial.mean_luma_ire)` gap identifying a hardware highlight-protected
/// backlit window/skylight capture when `p75 < LOW_KEY_SUBJECT_P75_START_IRE` while `p95 >= 48 IRE`.
const BACKLIT_WINDOW_MIN_LUMA_DEFICIT_IRE: f32 = 10.0;
/// Maximum highlight clipping ratio permitted for the small bright window pane on a backlit indoor
/// capture (`AgX` rolls off surrounding window frame smoothly while matching the indoor room to VF).
const MAX_BACKLIT_WINDOW_CLIP_RATIO: f32 = 0.14;
/// Maximum additional highlight clipping fraction a positive EV boost may introduce.
const MAX_ADDED_HIGHLIGHT_CLIP_RATIO: f32 = 0.02;
/// Maximum total highlight clipping ratio tolerated before rejecting a positive EV probe.
const MAX_TOTAL_HIGHLIGHT_CLIP_RATIO: f32 = 0.06;
/// Highest valid 8-bit luma histogram bin index (`255`).
const MAX_LUMA_BIN_F32: f32 = 255.0;
/// Highest 8-bit luma bin (`< 2%` IRE) counted as shadow clipping.
const SHADOW_CLIP_MAX_BIN: usize = 5;
/// Lowest 8-bit luma bin (`>= 98%` IRE) counted as highlight clipping (`scopes::HIGHLIGHT_CLIP_MIN_BIN`).
const HIGHLIGHT_CLIP_MIN_BIN: usize = 250;
/// IRE full-scale factor (`100.0`).
const IRE_FULL_SCALE: f32 = 100.0;
/// Minimum viewfinder luma standard deviation (IRE) required before matching tonal contrast
/// (leaves flat scenes such as walls, skies, or lens-cap frames strictly untouched).
pub const MIN_CONTRAST_MATCH_STD_IRE: f32 = 4.0;
/// Maximum viewfinder luma standard deviation (IRE) allowed for contrast matching.
pub const MAX_CONTRAST_MATCH_STD_IRE: f32 = 45.0;
/// Minimum proxy luma standard deviation (IRE) to evaluate a meaningful contrast ratio.
const MIN_PROXY_CONTRAST_STD_IRE: f32 = 3.0;
/// Relative contrast-spread deadband (`6%`): matches already within ±6% stay untouched.
const CONTRAST_MATCH_DEADBAND_RATIO: f32 = 0.06;
/// Absolute contrast-spread deadband (IRE).
const CONTRAST_MATCH_DEADBAND_IRE: f32 = 1.0;
/// Stop contrast bisection once within this many IRE of `target_luma_std_ire`.
const CONTRAST_MATCH_TOLERANCE_IRE: f32 = 0.4;
/// Largest positive `recipe.contrast` offset the solver may add to match the ISP preview curve.
pub const MAX_POSITIVE_CONTRAST_DELTA: f32 = 0.35;
/// Largest negative `recipe.contrast` offset the solver may subtract for softer preview curves.
pub const MAX_NEGATIVE_CONTRAST_DELTA: f32 = -0.20;
/// Smallest final matched `recipe.contrast`.
const MATCHED_CONTRAST_MIN: f32 = 0.65;
/// Largest final matched `recipe.contrast`.
const MATCHED_CONTRAST_MAX: f32 = 1.55;
/// Minimum absolute `contrast` change applied (`<= 0.02` is dropped as a no-op).
const NO_CHANGE_CONTRAST_DELTA: f32 = 0.02;
/// Contrast bisection iterations (`0.35 / 64 ≈ 0.0055` worst-case step resolution).
const MAX_CONTRAST_MATCH_ITERATIONS: usize = 6;
/// Maximum additional deep-shadow clipping fraction permitted during positive contrast boosts.
const MAX_ADDED_SHADOW_CLIP_RATIO: f32 = 0.02;
/// Maximum total deep-shadow clipping ratio tolerated before rejecting a contrast increase probe.
const MAX_TOTAL_SHADOW_CLIP_RATIO: f32 = 0.06;
/// Half-width (EV) for the final exposure re-center pass after shifting contrast.
const EV_RECENTER_HALF_SPAN: f32 = 0.5;
/// Bisection steps for re-centering mean luma after a contrast change.
const MAX_RECENTER_ITERATIONS: usize = 4;

/// Joint preview-match offsets applied to a RAW capture's `FilmRecipe` before final development.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PreviewToneMatch {
    /// Additive exposure compensation offset (EV) applied to `recipe.exposure_compensation`.
    pub exposure_ev: f32,
    /// Additive contrast offset applied to `recipe.contrast` (`0.0` when omitted or matched).
    pub contrast_delta: f32,
}

struct LumaExposureStats {
    luma_histogram: [u32; U8_MODULUS],
    mean_luma_ire: f32,
    std_luma_ire: f32,
    shadow_clipping_ratio: f32,
    highlight_clipping_ratio: f32,
}

/// Computes the Rec. 709 population luminance standard deviation (IRE, `0.0..=50.0`) from a
/// 256-bin luminance histogram (`FrameScopes::luma_histogram`). Returns `None` when the histogram
/// is empty or has zero counted pixels.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "256-bin histogram totals and finite [0.0, 50.0] IRE std-dev fit cleanly in f64/f32"
)]
#[must_use]
pub fn histogram_luma_std_ire(luma_histogram: &[u32]) -> Option<f32> {
    if luma_histogram.is_empty() {
        return None;
    }
    let last_bin = luma_histogram.len().saturating_sub(1);
    if last_bin == 0 {
        return Some(0.0);
    }
    let bin_to_ire = f64::from(IRE_FULL_SCALE) / (last_bin as f64);
    let mut total = 0_u64;
    let mut sum = 0.0_f64;
    let mut sum_sq = 0.0_f64;
    for (bin, &count) in luma_histogram.iter().enumerate() {
        if count == 0 {
            continue;
        }
        let c = u64::from(count);
        let cf = c as f64;
        let ire = (bin as f64) * bin_to_ire;
        total = total.saturating_add(c);
        sum += cf * ire;
        sum_sq += cf * ire * ire;
    }
    if total == 0 {
        return None;
    }
    let total_f = total as f64;
    let mean = sum / total_f;
    let variance = (sum_sq / total_f - mean * mean).max(0.0);
    Some(variance.sqrt() as f32)
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 255.0] luma bin indices and small proxy pixel counts fit losslessly"
)]
fn compute_luma_exposure_stats(rgb_bytes: &[u8]) -> LumaExposureStats {
    let mut luma_histogram = [0_u32; U8_MODULUS];
    let pixels = rgb_bytes.as_chunks::<RGB_CHANNELS>().0;
    if pixels.is_empty() {
        return LumaExposureStats {
            luma_histogram,
            mean_luma_ire: 0.0,
            std_luma_ire: 0.0,
            shadow_clipping_ratio: 0.0,
            highlight_clipping_ratio: 0.0,
        };
    }
    let inv_u8 = 1.0_f32 / U8_MAX_F32;
    let mut luma_sum = 0.0_f64;
    let mut luma_sum_sq = 0.0_f64;
    for &[r, g, b] in pixels {
        let luma = (LUMA_R * f32::from(r) + LUMA_G * f32::from(g) + LUMA_B * f32::from(b)) * inv_u8;
        let clamped = luma.clamp(0.0, 1.0);
        let bin = ((clamped * U8_MAX_F32).round() as usize).min(U8_MODULUS - 1);
        luma_histogram[bin] += 1;
        let lf = f64::from(clamped);
        luma_sum += lf;
        luma_sum_sq += lf * lf;
    }
    let count_f64 = pixels.len() as f64;
    let mean_norm = luma_sum / count_f64;
    let var_norm = (luma_sum_sq / count_f64 - mean_norm * mean_norm).max(0.0);
    let shadows: u64 = luma_histogram[..=SHADOW_CLIP_MAX_BIN]
        .iter()
        .map(|&c| u64::from(c))
        .sum();
    let clipped: u64 = luma_histogram[HIGHLIGHT_CLIP_MIN_BIN..]
        .iter()
        .map(|&c| u64::from(c))
        .sum();
    let ire_scale = f64::from(IRE_FULL_SCALE);
    LumaExposureStats {
        luma_histogram,
        mean_luma_ire: (mean_norm * ire_scale) as f32,
        std_luma_ire: (var_norm.sqrt() * ire_scale) as f32,
        shadow_clipping_ratio: ((shadows as f64) / count_f64).clamp(0.0, 1.0) as f32,
        highlight_clipping_ratio: ((clipped as f64) / count_f64).clamp(0.0, 1.0) as f32,
    }
}

fn precompute_scene_linear_proxy_plane(
    proxy: &RawMosaic,
    plan: FinishingPlan,
    recipe: &FilmRecipe,
) -> Option<(Vec<[f32; RGB_CHANNELS]>, PixelSize)> {
    let sl = proxy.scene_linear.as_ref()?;
    let px_count = (proxy.size.width as usize).checked_mul(proxy.size.height as usize)?;
    if sl.cfa_f32.len() < px_count || proxy.size.width < 4 || proxy.size.height < 4 {
        return None;
    }
    // Zero per-probe noise-reduction and sharpening on the box-averaged 256 px proxy CFA so RCD
    // runs once (~1-2 ms) with exact directional demosaic parity and zero false-chroma bias.
    let demosaic_recipe = FilmRecipe {
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        sharpening: 0.0,
        chromatic_aberration_amount: 0.0,
        capture_sharpening: 0.0,
        ..recipe.clone()
    };
    let mut cam_rgb = match demosaic_scene_linear_cfa_f32_with_ca_poly(
        &sl.cfa_f32,
        proxy.size.width,
        proxy.size.height,
        proxy.cfa,
        &demosaic_recipe,
        None,
        None,
    ) {
        Ok(rgb) => rgb,
        Err(err) => {
            log::debug!("exposure-match proxy demosaic skipped: {err}");
            return None;
        }
    };
    SceneLinearRawPayload::apply_post_demosaic_opcodes_with_policy(
        sl,
        proxy.size.width as usize,
        proxy.size.height as usize,
        &mut cam_rgb,
        recipe.lens_correction.is_auto(),
    );
    transform_camera_rgb_to_linear_rec2020_in_place_simd(
        &mut cam_rgb,
        &sl.calibration.cam_to_rec2020_d65,
        sl.calibration.baseline_exposure_gain,
    );
    dng_io::guard_out_of_locus_rec2020_in_place_simd(&mut cam_rgb);
    let (oriented, oriented_size) =
        match orient_region(&cam_rgb, 1, proxy.size, plan.sensor_crop, plan.orientation) {
            Ok(pair) => pair,
            Err(err) => {
                log::debug!("exposure-match proxy orient_region skipped: {err}");
                return None;
            }
        };
    let target_long = plan.output_size.width.max(plan.output_size.height);
    let (target_plane, target_size) =
        if oriented_size.width.max(oriented_size.height) <= target_long {
            (oriented, oriented_size)
        } else {
            downscale_float_plane_to_fit(oriented, oriented_size, target_long)
        };
    Some((target_plane, target_size))
}

#[inline]
fn histogram_dark_fraction(luma_histogram: &[u32]) -> f32 {
    let total: u64 = luma_histogram.iter().map(|&c| u64::from(c)).sum();
    if total == 0 {
        return 0.0;
    }
    let dark_end = DARK_FOREGROUND_MAX_BIN
        .saturating_add(1)
        .min(luma_histogram.len());
    let dark: u64 = luma_histogram[..dark_end]
        .iter()
        .map(|&c| u64::from(c))
        .sum();
    let ratio_bps = dark
        .saturating_mul(BASIS_POINTS_FULL_SCALE)
        .checked_div(total)
        .unwrap_or(0);
    let clamped_bps = u16::try_from(ratio_bps).unwrap_or(BASIS_POINTS_FULL_SCALE_U16);
    (f32::from(clamped_bps) / BASIS_POINTS_FULL_SCALE_F32).clamp(0.0, 1.0)
}

#[inline]
fn histogram_percentile_ire(luma_histogram: &[u32], percentile_bps: u64) -> f32 {
    let total: u64 = luma_histogram.iter().map(|&c| u64::from(c)).sum();
    if total == 0 || luma_histogram.is_empty() {
        return 0.0;
    }
    let clamped_bps = percentile_bps.min(BASIS_POINTS_FULL_SCALE);
    let threshold = total
        .saturating_mul(clamped_bps)
        .div_ceil(BASIS_POINTS_FULL_SCALE)
        .max(1);
    let mut cumulative = 0_u64;
    for (bin, &count) in luma_histogram.iter().enumerate() {
        cumulative = cumulative.saturating_add(u64::from(count));
        if cumulative >= threshold {
            let bin_u16 = u16::try_from(bin).unwrap_or(u16::from(u8::MAX));
            return (f32::from(bin_u16) / MAX_LUMA_BIN_F32) * IRE_FULL_SCALE;
        }
    }
    IRE_FULL_SCALE
}

#[inline]
fn positive_match_ev_cap(initial: &LumaExposureStats) -> f32 {
    let dark_fraction = histogram_dark_fraction(&initial.luma_histogram);
    let subject_p75_ire =
        histogram_percentile_ire(&initial.luma_histogram, SUBJECT_BODY_PERCENTILE_BPS);
    let dark_t = ((dark_fraction - LOW_KEY_DARK_FRACTION_START)
        / (LOW_KEY_DARK_FRACTION_FULL - LOW_KEY_DARK_FRACTION_START))
        .clamp(0.0, 1.0);
    let subject_t = ((subject_p75_ire - LOW_KEY_SUBJECT_P75_START_IRE)
        / (LOW_KEY_SUBJECT_P75_FULL_IRE - LOW_KEY_SUBJECT_P75_START_IRE))
        .clamp(0.0, 1.0);
    let low_key_strength = dark_t * subject_t;
    MAX_POSITIVE_MATCH_EV + (LOW_KEY_MAX_POSITIVE_EV - MAX_POSITIVE_MATCH_EV) * low_key_strength
}

#[inline]
fn is_backlit_window_capture(initial: &LumaExposureStats, target_ire: f32) -> bool {
    let p75_ire = histogram_percentile_ire(&initial.luma_histogram, SUBJECT_BODY_PERCENTILE_BPS);
    let p95_ire =
        histogram_percentile_ire(&initial.luma_histogram, SUBJECT_HIGHLIGHT_PERCENTILE_BPS);
    p75_ire < LOW_KEY_SUBJECT_P75_START_IRE
        && p95_ire >= HIGHLIGHT_HEADROOM_GUARD_START_IRE
        && (target_ire - initial.mean_luma_ire) >= BACKLIT_WINDOW_MIN_LUMA_DEFICIT_IRE
}

#[inline]
fn probe_violates_highlight_guard(
    initial: &LumaExposureStats,
    probe: &LumaExposureStats,
    target_ire: f32,
) -> bool {
    let initial_clip = initial.highlight_clipping_ratio;
    if is_backlit_window_capture(initial, target_ire) {
        let backlit_ceiling = MAX_BACKLIT_WINDOW_CLIP_RATIO.max(initial_clip);
        return probe.highlight_clipping_ratio > backlit_ceiling;
    }
    let clip_ceiling = (initial_clip + MAX_ADDED_HIGHLIGHT_CLIP_RATIO)
        .min(MAX_TOTAL_HIGHLIGHT_CLIP_RATIO.max(initial_clip));
    if probe.highlight_clipping_ratio > clip_ceiling {
        return true;
    }
    let initial_p95_ire =
        histogram_percentile_ire(&initial.luma_histogram, SUBJECT_HIGHLIGHT_PERCENTILE_BPS);
    if initial_p95_ire >= HIGHLIGHT_HEADROOM_GUARD_START_IRE {
        let probe_p95_ire =
            histogram_percentile_ire(&probe.luma_histogram, SUBJECT_HIGHLIGHT_PERCENTILE_BPS);
        let p95_ceiling = MAX_PROTECTED_SUBJECT_P95_IRE.max(initial_p95_ire);
        if probe_p95_ire > p95_ceiling {
            return true;
        }
    }
    false
}

#[inline]
fn probe_violates_contrast_clip_guard(base: &LumaExposureStats, probe: &LumaExposureStats) -> bool {
    let hi_ceiling = (base.highlight_clipping_ratio + MAX_ADDED_HIGHLIGHT_CLIP_RATIO)
        .min(MAX_TOTAL_HIGHLIGHT_CLIP_RATIO.max(base.highlight_clipping_ratio));
    if probe.highlight_clipping_ratio > hi_ceiling {
        return true;
    }
    let sh_ceiling = (base.shadow_clipping_ratio + MAX_ADDED_SHADOW_CLIP_RATIO)
        .min(MAX_TOTAL_SHADOW_CLIP_RATIO.max(base.shadow_clipping_ratio));
    probe.shadow_clipping_ratio > sh_ceiling
}

#[inline]
fn next_bracketed_probe(
    low: f32,
    high: f32,
    low_y: Option<f32>,
    high_y: Option<f32>,
    target_y: f32,
) -> f32 {
    let mid = f32::midpoint(low, high);
    let span = high - low;
    if !span.is_finite() || span <= 0.0 {
        return mid;
    }
    if let (Some(ly), Some(hy)) = (low_y, high_y) {
        let dy = hy - ly;
        if dy.is_finite() && dy.abs() >= SECANT_MIN_LUMA_SPAN_IRE {
            let secant = low + ((target_y - ly) / dy) * span;
            if secant.is_finite() {
                let margin = span * SECANT_BRACKET_MARGIN_FRAC;
                return secant.clamp(low + margin, high - margin);
            }
        }
    }
    mid
}

fn bisect_exposure_offset(
    initial_scopes: &LumaExposureStats,
    target_ire: f32,
    scopes_at: &mut impl FnMut(f32, f32) -> Result<LumaExposureStats, CaptureError>,
) -> Result<(f32, Option<LumaExposureStats>), CaptureError> {
    let initial_ire = initial_scopes.mean_luma_ire;
    if !initial_ire.is_finite() || (target_ire - initial_ire).abs() < MATCH_DEADBAND_IRE {
        return Ok((0.0, None));
    }
    let brightening = target_ire > initial_ire;
    let (mut low, mut high, mut low_y, mut high_y) = if brightening {
        (
            0.0,
            positive_match_ev_cap(initial_scopes),
            Some(initial_ire),
            None,
        )
    } else {
        (MAX_NEGATIVE_MATCH_EV, 0.0, None, Some(initial_ire))
    };
    let mut best_ev = 0.0_f32;
    let mut best_diff = (target_ire - initial_ire).abs();
    let mut best_stats: Option<LumaExposureStats> = None;
    for _ in 0..MAX_MATCH_ITERATIONS {
        let mid = next_bracketed_probe(low, high, low_y, high_y, target_ire);
        let probe_scopes = scopes_at(mid, 0.0)?;
        if brightening && probe_violates_highlight_guard(initial_scopes, &probe_scopes, target_ire)
        {
            high = mid;
            high_y = None;
            continue;
        }
        let probe_ire = probe_scopes.mean_luma_ire;
        let diff = (target_ire - probe_ire).abs();
        if diff < best_diff {
            best_diff = diff;
            best_ev = mid;
            best_stats = Some(probe_scopes);
        }
        if diff <= MATCH_TOLERANCE_IRE {
            break;
        }
        if probe_ire < target_ire {
            low = mid;
            low_y = Some(probe_ire);
        } else {
            high = mid;
            high_y = Some(probe_ire);
        }
    }
    Ok((best_ev, best_stats))
}

fn bisect_contrast_delta(
    base_stats: &LumaExposureStats,
    base_contrast: f32,
    best_ev: f32,
    target_std_ire: f32,
    scopes_at: &mut impl FnMut(f32, f32) -> Result<LumaExposureStats, CaptureError>,
) -> Result<(f32, Option<f32>), CaptureError> {
    if !target_std_ire.is_finite()
        || !(MIN_CONTRAST_MATCH_STD_IRE..=MAX_CONTRAST_MATCH_STD_IRE).contains(&target_std_ire)
    {
        return Ok((0.0, None));
    }
    let base_std = base_stats.std_luma_ire;
    if !base_std.is_finite() || base_std < MIN_PROXY_CONTRAST_STD_IRE {
        return Ok((0.0, None));
    }
    let std_diff = target_std_ire - base_std;
    let rel_diff = (std_diff / base_std).abs();
    if std_diff.abs() < CONTRAST_MATCH_DEADBAND_IRE || rel_diff < CONTRAST_MATCH_DEADBAND_RATIO {
        return Ok((0.0, None));
    }
    let increasing = std_diff > 0.0;
    let max_pos = (MATCHED_CONTRAST_MAX - base_contrast).clamp(0.0, MAX_POSITIVE_CONTRAST_DELTA);
    let min_neg = (MATCHED_CONTRAST_MIN - base_contrast).clamp(MAX_NEGATIVE_CONTRAST_DELTA, 0.0);
    let (mut low, mut high, mut low_y, mut high_y) = if increasing {
        if max_pos < NO_CHANGE_CONTRAST_DELTA {
            return Ok((0.0, None));
        }
        (0.0, max_pos, Some(base_std), None)
    } else {
        if min_neg.abs() < NO_CHANGE_CONTRAST_DELTA {
            return Ok((0.0, None));
        }
        (min_neg, 0.0, None, Some(base_std))
    };
    let mut best_delta = 0.0_f32;
    let mut best_diff = std_diff.abs();
    let mut best_mean_ire: Option<f32> = None;
    for _ in 0..MAX_CONTRAST_MATCH_ITERATIONS {
        let mid = next_bracketed_probe(low, high, low_y, high_y, target_std_ire);
        let probe = scopes_at(best_ev, mid)?;
        if increasing && probe_violates_contrast_clip_guard(base_stats, &probe) {
            high = mid;
            high_y = None;
            continue;
        }
        let probe_std = probe.std_luma_ire;
        let diff = (target_std_ire - probe_std).abs();
        if diff < best_diff {
            best_diff = diff;
            best_delta = mid;
            best_mean_ire = Some(probe.mean_luma_ire);
        }
        if diff <= CONTRAST_MATCH_TOLERANCE_IRE {
            break;
        }
        if probe_std < target_std_ire {
            low = mid;
            low_y = Some(probe_std);
        } else {
            high = mid;
            high_y = Some(probe_std);
        }
    }
    if best_delta.abs() < NO_CHANGE_CONTRAST_DELTA {
        return Ok((0.0, None));
    }
    Ok((best_delta, best_mean_ire))
}

fn recenter_exposure_with_contrast(
    initial_scopes: &LumaExposureStats,
    target_ire: f32,
    start_ev: f32,
    start_mean_ire: f32,
    contrast_delta: f32,
    scopes_at: &mut impl FnMut(f32, f32) -> Result<LumaExposureStats, CaptureError>,
) -> Result<(f32, Option<LumaExposureStats>), CaptureError> {
    if !start_mean_ire.is_finite() || (target_ire - start_mean_ire).abs() < MATCH_DEADBAND_IRE {
        return Ok((start_ev, None));
    }
    let ev_max = positive_match_ev_cap(initial_scopes);
    let mut low = (start_ev - EV_RECENTER_HALF_SPAN).max(MAX_NEGATIVE_MATCH_EV);
    let mut high = (start_ev + EV_RECENTER_HALF_SPAN).min(ev_max);
    let mut best_ev = start_ev;
    let mut best_diff = (target_ire - start_mean_ire).abs();
    let mut best_stats: Option<LumaExposureStats> = None;
    let (mut low_y, mut high_y) = if start_mean_ire < target_ire {
        low = start_ev;
        (Some(start_mean_ire), None)
    } else {
        high = start_ev;
        (None, Some(start_mean_ire))
    };
    for _ in 0..MAX_RECENTER_ITERATIONS {
        if high <= low {
            break;
        }
        let mid = next_bracketed_probe(low, high, low_y, high_y, target_ire);
        let probe = scopes_at(mid, contrast_delta)?;
        let brightening = mid > start_ev;
        if brightening && probe_violates_highlight_guard(initial_scopes, &probe, target_ire) {
            high = mid;
            high_y = None;
            continue;
        }
        let probe_ire = probe.mean_luma_ire;
        let diff = (target_ire - probe_ire).abs();
        if diff < best_diff {
            best_diff = diff;
            best_ev = mid;
            best_stats = Some(probe);
        }
        if diff <= MATCH_TOLERANCE_IRE {
            break;
        }
        if probe_ire < target_ire {
            low = mid;
            low_y = Some(probe_ire);
        } else {
            high = mid;
            high_y = Some(probe_ire);
        }
    }
    Ok((best_ev, best_stats))
}

fn refine_contrast_after_recenter(
    guard_ref: &LumaExposureStats,
    recentered: &LumaExposureStats,
    (base_contrast, best_ev, start_delta, target_std): (f32, f32, f32, f32),
    scopes_at: &mut impl FnMut(f32, f32) -> Result<LumaExposureStats, CaptureError>,
) -> Result<f32, CaptureError> {
    let cur_std = recentered.std_luma_ire;
    if !cur_std.is_finite() || (target_std - cur_std).abs() <= CONTRAST_MATCH_DEADBAND_IRE {
        return Ok(start_delta);
    }
    let max_pos = (MATCHED_CONTRAST_MAX - base_contrast).clamp(0.0, MAX_POSITIVE_CONTRAST_DELTA);
    let min_neg = (MATCHED_CONTRAST_MIN - base_contrast).clamp(MAX_NEGATIVE_CONTRAST_DELTA, 0.0);
    let (mut low, mut high, mut low_y, mut high_y) = if cur_std > target_std {
        (min_neg.min(0.0), start_delta, None, Some(cur_std))
    } else {
        (start_delta, max_pos, Some(cur_std), None)
    };
    let mut best_delta = start_delta;
    let mut best_diff = (target_std - cur_std).abs();
    for _ in 0..MAX_RECENTER_ITERATIONS {
        if high <= low {
            break;
        }
        let mid = next_bracketed_probe(low, high, low_y, high_y, target_std);
        let probe = scopes_at(best_ev, mid)?;
        if mid > 0.0 && probe_violates_contrast_clip_guard(guard_ref, &probe) {
            high = mid;
            high_y = None;
            continue;
        }
        let diff = (target_std - probe.std_luma_ire).abs();
        if diff < best_diff {
            best_diff = diff;
            best_delta = mid;
        }
        if diff <= CONTRAST_MATCH_TOLERANCE_IRE {
            break;
        }
        if probe.std_luma_ire < target_std {
            low = mid;
            low_y = Some(probe.std_luma_ire);
        } else {
            high = mid;
            high_y = Some(probe.std_luma_ire);
        }
    }
    Ok(best_delta)
}

fn try_create_gpu_exposure_session<'a>(
    pipeline: &'a FilmicComputePipeline,
    backend: &str,
    plane: &[[f32; RGB_CHANNELS]],
    size: PixelSize,
    probe_base: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    lut_slice: Option<&[f32]>,
) -> Option<ResidentExposureMatchSession<'a>> {
    let mut session_recipe = probe_base.for_raw_input();
    if stock_id.is_some() {
        session_recipe.film_stock = stock_id;
    }
    match pipeline.create_exposure_match_session(
        plane,
        size.width,
        size.height,
        &session_recipe,
        lut_slice,
    ) {
        Ok(session) => Some(session),
        Err(err) => {
            log::warn!(
                "GPU exposure-match session init failed on {backend} ({}x{}), falling back: {err}",
                size.width,
                size.height
            );
            None
        }
    }
}

fn finalize_tone_match_offsets(
    base_ev: f32,
    best_ev: f32,
    base_contrast: f32,
    contrast_delta: f32,
) -> PreviewToneMatch {
    let matched_ev = (base_ev + best_ev).clamp(RECIPE_EXPOSURE_MIN_EV, RECIPE_EXPOSURE_MAX_EV);
    let applied_ev = matched_ev - base_ev;
    let exposure_ev = if applied_ev.abs() < NO_CHANGE_EV {
        0.0
    } else {
        applied_ev
    };
    let applied_contrast = (base_contrast + contrast_delta)
        .clamp(MATCHED_CONTRAST_MIN, MATCHED_CONTRAST_MAX)
        - base_contrast;
    let contrast_delta = if applied_contrast.abs() < NO_CHANGE_CONTRAST_DELTA {
        0.0
    } else {
        applied_contrast
    };
    PreviewToneMatch {
        exposure_ev,
        contrast_delta,
    }
}

/// Strips micro-spatial convolutions, optical distortion, grain, and local detail effects that
/// have negligible (`< 0.005 EV`) impact on global exposure/contrast matching while keeping all
/// tone curves, stock matrices, 3D LUTs, Tone Equalizer, LTM, Grad ND, `NegScan`, and vignettes.
fn prepare_exposure_match_probe_recipe(recipe: &FilmRecipe) -> FilmRecipe {
    let mut probe = recipe.without_framing_matte();
    probe.grain_amount = 0.0;
    probe.denoise_luma = 0.0;
    probe.denoise_chroma = 0.0;
    probe.defringe_amount = 0.0;
    probe.moire_suppression = 0.0;
    probe.dir_coupler_strength = 0.0;
    probe.capture_sharpening = 0.0;
    probe.sharpening = 0.0;
    probe.halation_amount = 0.0;
    probe.diffusion_amount = 0.0;
    probe.clarity = 0.0;
    probe.optical_mist_strength = 0.0;
    probe.local_laplacian_config = None;
    probe.chromatic_aberration_amount = 0.0;
    probe.spectral_dispersion_amount = 0.0;
    probe.lens_distortion_amount = 0.0;
    probe.lens_distortion_k2 = 0.0;
    probe.flare_anamorphic_streak = 0.0;
    probe.flare_ghost_intensity = 0.0;
    probe.spot_heals.clear();
    probe
}

fn evaluate_scene_linear_probe(
    plane: &[[f32; RGB_CHANNELS]],
    size: PixelSize,
    probe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> LumaExposureStats {
    let raw_probe = probe.for_raw_input();
    let graded_rgb = finish_advanced_color(
        cpu_grade_scene_rec2020_plane_with_noise_reference(
            plane,
            size.width,
            size.height,
            &raw_probe,
            stock_id,
            None,
        ),
        (size.width, size.height),
        &raw_probe,
    );
    compute_luma_exposure_stats(&graded_rgb)
}

fn is_valid_tone_match_target(target: PreviewExposureMatch) -> bool {
    let target_ire = target.target_mean_luma_ire;
    target_ire.is_finite()
        && target_ire > MIN_TARGET_LUMA_IRE
        && target_ire < MAX_TARGET_LUMA_IRE
        && target.preview_recipe_offset_ev.is_finite()
}

fn solve_contrast_and_recenter(
    initial_scopes: &LumaExposureStats,
    std_ref: &LumaExposureStats,
    (base_contrast, target_ire, target_std): (f32, f32, f32),
    start_ev: f32,
    scopes_at: &mut impl FnMut(f32, f32) -> Result<LumaExposureStats, CaptureError>,
) -> Result<(f32, f32), CaptureError> {
    let mut best_ev = start_ev;
    let (mut delta, post_mean_ire) =
        bisect_contrast_delta(std_ref, base_contrast, best_ev, target_std, scopes_at)?;
    if delta.abs() >= NO_CHANGE_CONTRAST_DELTA
        && let Some(mean_ire) = post_mean_ire
    {
        let (recentered_ev, recentered_stats) = recenter_exposure_with_contrast(
            initial_scopes,
            target_ire,
            best_ev,
            mean_ire,
            delta,
            scopes_at,
        )?;
        best_ev = recentered_ev;
        if let Some(ref stats) = recentered_stats {
            delta = refine_contrast_after_recenter(
                std_ref,
                stats,
                (base_contrast, best_ev, delta, target_std),
                scopes_at,
            )?;
        }
    }
    Ok((best_ev, delta))
}

#[derive(Clone, Copy)]
enum ToneMatchProxy<'a> {
    SceneLinear {
        plane: &'a [[f32; RGB_CHANNELS]],
        size: PixelSize,
    },
    RawMosaic {
        mosaic: &'a RawMosaic,
        plan: FinishingPlan,
    },
}

fn solve_tone_match_core(
    source: ToneMatchProxy<'_>,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    target: PreviewExposureMatch,
) -> Result<PreviewToneMatch, CaptureError> {
    let target_ire = target.target_mean_luma_ire;
    let probe_base = prepare_exposure_match_probe_recipe(recipe);
    let (base_ev, base_contrast) = (probe_base.exposure_compensation, probe_base.contrast);
    let reference_ev = base_ev + target.preview_recipe_offset_ev;
    let lut_arc = resolve_active_lut(stock_id).map(|l| l.floats);
    let lut_slice = lut_arc.as_deref().map(Vec::as_slice);
    let sl_ref = match source {
        ToneMatchProxy::SceneLinear { plane, size } => Some((plane, size)),
        ToneMatchProxy::RawMosaic { .. } => None,
    };
    let gpu_pipeline = sl_ref.and_then(|_| {
        ensure_compute_pipeline_ready();
        try_get_compute_pipeline().filter(|(p, _)| is_hardware_gpu_device(p.device()))
    });
    let mut gpu_session =
        gpu_pipeline
            .as_ref()
            .zip(sl_ref)
            .and_then(|((pipeline, backend), (plane, size))| {
                try_create_gpu_exposure_session(
                    pipeline,
                    backend,
                    plane,
                    size,
                    &probe_base,
                    stock_id,
                    lut_slice,
                )
            });
    let mut scopes_at =
        |delta_ev: f32, delta_contrast: f32| -> Result<LumaExposureStats, CaptureError> {
            let probe_ev =
                (reference_ev + delta_ev).clamp(RECIPE_EXPOSURE_MIN_EV, RECIPE_EXPOSURE_MAX_EV);
            let probe_contrast =
                (base_contrast + delta_contrast).clamp(MATCHED_CONTRAST_MIN, MATCHED_CONTRAST_MAX);
            if let Some(ref mut session) = gpu_session {
                match session.evaluate_probe(probe_ev, probe_contrast) {
                    Ok(summary) => {
                        return Ok(LumaExposureStats {
                            luma_histogram: summary.luma_histogram,
                            mean_luma_ire: summary.mean_luma_ire,
                            std_luma_ire: summary.std_luma_ire,
                            shadow_clipping_ratio: summary.shadow_clipping_ratio,
                            highlight_clipping_ratio: summary.highlight_clipping_ratio,
                        });
                    }
                    Err(err) => {
                        log::warn!("GPU exposure-match probe failed, falling back: {err}");
                        gpu_session = None;
                    }
                }
            }
            let mut probe = probe_base.clone();
            probe.exposure_compensation = probe_ev;
            probe.contrast = probe_contrast;
            match source {
                ToneMatchProxy::SceneLinear { plane, size } => {
                    Ok(evaluate_scene_linear_probe(plane, size, &probe, stock_id))
                }
                ToneMatchProxy::RawMosaic { mosaic, plan } => {
                    let developed = develop_mosaic_with_ungraded_policy(
                        mosaic,
                        &probe,
                        stock_id,
                        OutputGeometry::Finished(plan),
                        UngradedPreviewPolicy::Omit,
                    )?;
                    Ok(compute_luma_exposure_stats(&developed.graded.pixels))
                }
            }
        };

    let initial_scopes = scopes_at(0.0, 0.0)?;
    let (mut best_ev, matched_ev_stats) =
        bisect_exposure_offset(&initial_scopes, target_ire, &mut scopes_at)?;
    let contrast_delta = if let Some(target_std) = target.target_luma_std_ire {
        let std_ref = matched_ev_stats.as_ref().unwrap_or(&initial_scopes);
        let (final_ev, delta) = solve_contrast_and_recenter(
            &initial_scopes,
            std_ref,
            (base_contrast, target_ire, target_std),
            best_ev,
            &mut scopes_at,
        )?;
        best_ev = final_ev;
        delta
    } else {
        0.0
    };
    Ok(finalize_tone_match_offsets(
        base_ev,
        best_ev,
        base_contrast,
        contrast_delta,
    ))
}

/// Exposure (EV) and optional tonal-contrast offsets to apply to `recipe` so the developed
/// `mosaic` matches the live viewfinder reference in `target`.
///
/// Always matches mean brightness against `target.target_mean_luma_ire` (when outside
/// [`MATCH_DEADBAND_IRE`]). When `target.target_luma_std_ire` is supplied on a scene with real
/// tonal spread (`>= MIN_CONTRAST_MATCH_STD_IRE`), also solves a bounded global `recipe.contrast`
/// delta (guarded against added shadow/highlight clipping) and re-centers mean brightness.
///
/// # Errors
///
/// Returns the [`CaptureError`] of the proxy framing plan or development.
pub fn solve_preview_tone_match(
    mosaic: &RawMosaic,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    finishing: CaptureFinishing,
    target: PreviewExposureMatch,
) -> Result<PreviewToneMatch, CaptureError> {
    if !is_valid_tone_match_target(target) {
        return Ok(PreviewToneMatch::default());
    }
    let Some(proxy) = proxy::decimated_proxy_for_tone_match(mosaic, PROXY_LONG_EDGE_PX) else {
        return Ok(PreviewToneMatch::default());
    };
    let plan = plan_finishing(proxy.size, finishing)?;
    let probe_base = prepare_exposure_match_probe_recipe(recipe);
    let cached_sl_plane = precompute_scene_linear_proxy_plane(&proxy, plan, &probe_base);
    let source = match cached_sl_plane.as_ref() {
        Some((plane, size)) => ToneMatchProxy::SceneLinear {
            plane: plane.as_slice(),
            size: *size,
        },
        None => ToneMatchProxy::RawMosaic {
            mosaic: &proxy,
            plan,
        },
    };
    solve_tone_match_core(source, recipe, stock_id, target)
}

/// Exposure (EV) and optional tonal-contrast offsets to apply to `recipe` so a decoded 3-channel
/// `LinearRaw` negative (`cpp == 3`, Apple `ProRAW` / Samsung `ExpertRAW` / `X-Trans`) matches
/// the live viewfinder reference in `target`, without cloning the full-resolution float plane.
///
/// # Errors
///
/// Returns the [`CaptureError`] of the framing plan or proxy orientation transform.
pub fn solve_preview_tone_match_linear_raw(
    decoded: &DecodedLinearRawDng,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    finishing: CaptureFinishing,
    target: PreviewExposureMatch,
) -> Result<PreviewToneMatch, CaptureError> {
    if !is_valid_tone_match_target(target) {
        return Ok(PreviewToneMatch::default());
    }
    let full_plan = plan_finishing(decoded.size, finishing)?;
    let Some((proxy_plane, proxy_size)) = decimated_linear_raw_proxy_plane(
        &decoded.plane_rec2020,
        decoded.size,
        full_plan.sensor_crop,
        PROXY_LONG_EDGE_PX,
    ) else {
        return Ok(PreviewToneMatch::default());
    };
    let (oriented, oriented_size) = orient_region(
        &proxy_plane,
        1,
        proxy_size,
        PixelRect::full(proxy_size),
        full_plan.orientation,
    )?;
    let target_long = full_plan
        .output_size
        .width
        .max(full_plan.output_size.height);
    let (sl_plane, sl_size) = if oriented_size.width.max(oriented_size.height) <= target_long {
        (oriented, oriented_size)
    } else {
        downscale_float_plane_to_fit(oriented, oriented_size, target_long)
    };
    solve_tone_match_core(
        ToneMatchProxy::SceneLinear {
            plane: sl_plane.as_slice(),
            size: sl_size,
        },
        recipe,
        stock_id,
        target,
    )
}

/// Exposure offset (EV) to add to `recipe.exposure_compensation` so the developed `mosaic`
/// matches the viewfinder reference in `target`. Returns `0.0` when the reference is unusable
/// or already within [`MATCH_DEADBAND_IRE`].
///
/// Convenience wrapper over [`solve_preview_tone_match`] returning the solved `exposure_ev`.
///
/// # Errors
///
/// Returns the [`CaptureError`] of the proxy framing plan or development.
pub fn solve_preview_exposure_match(
    mosaic: &RawMosaic,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    finishing: CaptureFinishing,
    target: PreviewExposureMatch,
) -> Result<f32, CaptureError> {
    solve_preview_tone_match(mosaic, recipe, stock_id, finishing, target).map(|m| m.exposure_ev)
}

mod proxy;
pub use proxy::{decimated_linear_raw_proxy_plane, decimated_proxy};

#[cfg(test)]
mod tests;
