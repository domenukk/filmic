//! One-shot editable Layer-1 Auto-Assist solvers (Rust SSOT + CLI + clip-locked video).
//!
//! Every solver operates strictly on Layer 1 ([`super::NegativeDevelopState`]) — never changing
//! base film stocks, grain, toning, or creative color wheels — and writes concrete editable slider
//! values so users can inspect and refine every adjustment in a single Undo step.

use serde::{Deserialize, Serialize};

use super::{PhotoEditDocument, modifiers::EditDocumentError};
use crate::{
    color_science::{
        NegativeScanConfig, detect_sensor_dust_spots_rgb8, estimate_auto_horizon_and_keystone_rgb8,
        sample_negative_film_border_dmin_simd, working_space::srgb_u8_to_linear_lut,
    },
    constants::{MAX_TEMP_K, MAX_TINT, MIN_TEMP_K, MIN_TINT, RGB_CHANNELS},
    pipeline::dng_opcode::DngNoiseModel,
    scopes::{AwbAlgorithm, compute_awb_telemetry},
};

const LUMA_HIST_BINS: usize = 1024;
const TARGET_MIDTONE_LINEAR: f32 = 0.18;
const MIN_LOG_LUMA: f32 = 1e-4;
const AUTO_TONE_MIN_EV: f32 = -2.0;
const AUTO_TONE_MAX_EV: f32 = 2.0;
const AUTO_TONE_EV_DAMPING: f32 = 0.82;
const HIGHLIGHT_GUARD_LINEAR: f32 = 0.90;
const MAX_AUTO_HIGHLIGHT_ROLLOFF: f32 = 0.85;
const SHADOW_TARGET_P05_LINEAR: f32 = 0.016;
const MIN_AUTO_SHADOW_LIFT: f32 = -0.20;
const MAX_AUTO_SHADOW_LIFT: f32 = 0.45;
const BASE_CLEAN_ISO: f32 = 100.0;
const MAX_AUTO_DENOISE_LUMA: f32 = 0.48;
const MAX_AUTO_DENOISE_CHROMA: f32 = 0.72;
const DEFAULT_AUTO_DUST_MAX_SPOTS: usize = 16;

/// Strongly-typed Layer-1 scene-correction solver selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AutoSolveKind {
    /// Estimates neutral scene temperature/tint while preserving the stock's relative AWB shifts.
    WhiteBalance,
    /// Estimates balanced midtone exposure + highlight clip protection + restrained shadow lift.
    Tone,
    /// Computes restrained luminance & chroma noise reduction from ISO and DNG `0xC761` noise profile.
    Denoise,
    /// Estimates horizon roll angle and vertical keystone tilt from structural edges.
    Level,
    /// Detects sensor dust spots via multiscale `DoG` and appends non-duplicate spot heal strokes.
    Dust,
    /// Samples the clear film border strip (`Dmin`) to calibrate scanned negative inversion.
    NegativeDmin,
}

/// Strongly-typed summary of concrete Layer-1 values written by an [`AutoSolveKind`] execution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutoSolveResult {
    /// Solver that produced this update.
    pub kind: AutoSolveKind,
    /// Resulting manual white-balance temperature in Kelvin.
    pub temperature_k: f32,
    /// Resulting manual white-balance green/magenta tint.
    pub tint: f32,
    /// Resulting per-image exposure compensation (`EV`).
    pub exposure_compensation: f32,
    /// Resulting highlight shoulder rolloff (`[0.0, 1.0]`).
    pub highlight_rolloff: f32,
    /// Resulting shadow lift (`[-1.0, +1.0]`).
    pub shadow_lift: f32,
    /// Resulting luminance denoise strength (`[0.0, 1.0]`).
    pub denoise_luma: f32,
    /// Resulting chrominance denoise strength (`[0.0, 1.0]`).
    pub denoise_chroma: f32,
    /// Resulting horizon straightening angle (`degrees`).
    pub horizon_roll_deg: f32,
    /// Resulting vertical keystone tilt.
    pub keystone_pitch: f32,
    /// Number of newly appended sensor dust heal strokes (`0` for non-dust solvers).
    pub added_dust_spots: u32,
    /// Calibrated `NegativeScanConfig` when `kind == AutoSolveKind::NegativeDmin`.
    pub negative_scan_config: Option<NegativeScanConfig>,
    /// Solver confidence in `[0.0, 1.0]`.
    pub confidence: f32,
    /// Number of frames aggregated (`1` for stills, `1..=9` for clip-locked video solves).
    pub sampled_frame_count: u32,
    /// Concise human-readable telemetry readout (e.g. `"5200K +4"`, `"+0.45 EV"`).
    pub summary: String,
}

fn validate_rgb8_frame(rgb: &[u8], width: u32, height: u32) -> Result<(), EditDocumentError> {
    if width == 0 || height == 0 || rgb.is_empty() {
        return Err(EditDocumentError::EmptyImage);
    }
    let expected = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(RGB_CHANNELS);
    if rgb.len() < expected {
        return Err(EditDocumentError::InvalidDimensions {
            width,
            height,
            actual_bytes: rgb.len(),
        });
    }
    Ok(())
}

fn build_result(
    kind: AutoSolveKind,
    doc: &PhotoEditDocument,
    added_dust_spots: u32,
    confidence: f32,
    sampled_frame_count: u32,
    summary: String,
) -> AutoSolveResult {
    AutoSolveResult {
        kind,
        temperature_k: doc.negative.temperature,
        tint: doc.negative.tint,
        exposure_compensation: doc.negative.exposure_compensation,
        highlight_rolloff: doc.negative.highlight_rolloff,
        shadow_lift: doc.negative.shadow_lift,
        denoise_luma: doc.negative.denoise_luma,
        denoise_chroma: doc.negative.denoise_chroma,
        horizon_roll_deg: doc.negative.horizon_roll_deg,
        keystone_pitch: doc.negative.keystone_pitch,
        added_dust_spots,
        negative_scan_config: doc.negative.negative_scan_config,
        confidence,
        sampled_frame_count,
        summary,
    }
}

fn percentile_from_hist(hist: &[u64; LUMA_HIST_BINS], total: u64, fraction: f64) -> f32 {
    if total == 0 {
        return TARGET_MIDTONE_LINEAR;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "histogram pixel counts fit accurately in f64 percentile thresholds"
    )]
    let target_f64 = (total as f64) * fraction.clamp(0.0, 1.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped non-negative percentile rank fits in u64"
    )]
    let target = target_f64.round() as u64;
    let mut accum = 0_u64;
    for (idx, &count) in hist.iter().enumerate() {
        accum += count;
        if accum >= target {
            #[expect(
                clippy::cast_precision_loss,
                reason = "1024-bin index fits losslessly in f32"
            )]
            let norm = (idx as f32 + 0.5) / (LUMA_HIST_BINS as f32);
            return norm;
        }
    }
    1.0
}

fn compute_tone_metrics_rgb8(rgb: &[u8], width: u32, height: u32) -> (f32, f32, f32) {
    let lut = srgb_u8_to_linear_lut();
    let pixel_count = (width as usize) * (height as usize);
    let stride = (pixel_count / 65_536).max(1);
    let mut hist = [0_u64; LUMA_HIST_BINS];
    let mut sampled = 0_u64;
    #[expect(
        clippy::cast_precision_loss,
        reason = "1023 max histogram bin fits losslessly in f32"
    )]
    let max_bin_f = (LUMA_HIST_BINS - 1) as f32;

    let mut idx = 0_usize;
    while idx < pixel_count {
        let base = idx * RGB_CHANNELS;
        let r = lut[usize::from(rgb[base])];
        let g = lut[usize::from(rgb[base + 1])];
        let b = lut[usize::from(rgb[base + 2])];
        let y = (0.2126 * r + 0.7152 * g + 0.0722 * b).clamp(0.0, 1.0);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped y in [0.0, 1.0] maps into [0, LUMA_HIST_BINS - 1]"
        )]
        let bin = (y * max_bin_f).round() as usize;
        hist[bin.min(LUMA_HIST_BINS - 1)] += 1;
        sampled += 1;
        idx += stride;
    }

    let p05 = percentile_from_hist(&hist, sampled, 0.05);
    let p50 = percentile_from_hist(&hist, sampled, 0.50);
    let p995 = percentile_from_hist(&hist, sampled, 0.995);

    let raw_ev = (TARGET_MIDTONE_LINEAR / p50.max(MIN_LOG_LUMA)).log2() * AUTO_TONE_EV_DAMPING;
    let mut ev = raw_ev.clamp(AUTO_TONE_MIN_EV, AUTO_TONE_MAX_EV);
    let gain = 2.0_f32.powf(ev);
    let projected_p995 = p995 * gain;
    let highlight_rolloff = if projected_p995 > HIGHLIGHT_GUARD_LINEAR {
        let headroom_over = (projected_p995 - HIGHLIGHT_GUARD_LINEAR) / 1.2;
        if projected_p995 > 1.35 && ev > 0.0 {
            ev = (ev - (projected_p995 / 1.25).log2()).clamp(AUTO_TONE_MIN_EV, AUTO_TONE_MAX_EV);
        }
        headroom_over.clamp(0.0, MAX_AUTO_HIGHLIGHT_ROLLOFF)
    } else {
        0.0
    };
    let final_gain = 2.0_f32.powf(ev);
    let projected_p05 = p05 * final_gain;
    let shadow_lift = if projected_p05 < SHADOW_TARGET_P05_LINEAR {
        ((SHADOW_TARGET_P05_LINEAR - projected_p05) * 14.0)
            .clamp(MIN_AUTO_SHADOW_LIFT, MAX_AUTO_SHADOW_LIFT)
    } else if projected_p05 > 0.06 {
        (-(projected_p05 - 0.06) * 1.6).clamp(MIN_AUTO_SHADOW_LIFT, 0.0)
    } else {
        0.0
    };

    // Round to crisp 0.05 EV / 0.01 UI slider increments for clean Vernier readouts.
    let clean_ev = (ev * 20.0).round() / 20.0;
    let clean_hi = (highlight_rolloff * 100.0).round() / 100.0;
    let clean_sh = (shadow_lift * 100.0).round() / 100.0;
    (clean_ev, clean_hi, clean_sh)
}

fn median_f32(values: &mut [f32]) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f32::total_cmp);
    let mid = values.len() / 2;
    if values.len() % 2 == 1 {
        values[mid]
    } else {
        values[mid - 1].midpoint(values[mid])
    }
}

/// One-shot editable Auto White Balance solver writing manual `temperature` and `tint` onto
/// Layer 1 while preserving the loaded stock's relative `awb_shift_{kelvin,tint}`.
///
/// # Errors
///
/// Returns [`EditDocumentError`] if the RGB8 buffer is empty or has mismatched dimensions.
pub fn auto_solve_wb_rgb8(
    rgb: &[u8],
    width: u32,
    height: u32,
    doc: &PhotoEditDocument,
) -> Result<(PhotoEditDocument, AutoSolveResult), EditDocumentError> {
    validate_rgb8_frame(rgb, width, height)?;
    let telemetry = compute_awb_telemetry(rgb, width, AwbAlgorithm::WeightedGrayWorld);
    let temp = (telemetry
        .estimated_temperature_k
        .clamp(MIN_TEMP_K, MAX_TEMP_K)
        / 10.0)
        .round()
        * 10.0;
    let tint = telemetry.estimated_tint.clamp(MIN_TINT, MAX_TINT).round();
    let mut updated = doc.clone();
    updated.negative.smart_awb = false;
    updated.negative.temperature = temp;
    updated.negative.tint = tint;
    let summary = format!("{temp:.0}K {tint:+.0}");
    let res = build_result(AutoSolveKind::WhiteBalance, &updated, 0, 0.9, 1, summary);
    Ok((updated, res))
}

/// One-shot editable Auto Exposure / Tone solver (linear midtone key + 99.5% highlight clip guard).
///
/// # Errors
///
/// Returns [`EditDocumentError`] if the RGB8 buffer is empty or has mismatched dimensions.
pub fn auto_solve_tone_rgb8(
    rgb: &[u8],
    width: u32,
    height: u32,
    doc: &PhotoEditDocument,
) -> Result<(PhotoEditDocument, AutoSolveResult), EditDocumentError> {
    validate_rgb8_frame(rgb, width, height)?;
    let (ev, hi, sh) = compute_tone_metrics_rgb8(rgb, width, height);
    let mut updated = doc.clone();
    updated.negative.smart_exposure = false;
    updated.negative.exposure_compensation = ev;
    updated.negative.highlight_rolloff = hi;
    updated.negative.shadow_lift = sh;
    let summary = format!("{ev:+.2} EV · H {:.0}% · S {:+.0}%", hi * 100.0, sh * 100.0);
    let res = build_result(AutoSolveKind::Tone, &updated, 0, 0.9, 1, summary);
    Ok((updated, res))
}

/// One-shot editable Auto Denoise solver calibrated from capture ISO and optional DNG `0xC761`
/// `NoiseProfile` shot/read variance. Always stays restrained so organic film grain and fine micro-
/// detail remain crisp while suppressing color blotches.
#[must_use]
pub fn auto_solve_denoise_for_sensor(
    iso: u32,
    dng_noise: Option<DngNoiseModel>,
    doc: &PhotoEditDocument,
) -> (PhotoEditDocument, AutoSolveResult) {
    let effective_iso = dng_noise.map_or(iso, |model| model.iso.max(iso)).max(25);
    #[expect(
        clippy::cast_precision_loss,
        reason = "ISO sensitivity fits accurately in f32"
    )]
    let iso_stops = (effective_iso as f32 / BASE_CLEAN_ISO).max(1.0).log2();
    let base_luma = (iso_stops * 0.055 - 0.04).clamp(0.0, MAX_AUTO_DENOISE_LUMA);
    let base_chroma = (iso_stops * 0.115).clamp(0.04, MAX_AUTO_DENOISE_CHROMA);

    let (luma, chroma, confidence) = if let Some(noise) = dng_noise {
        let sigma_mid =
            (noise.noise_a.max(0.0) * TARGET_MIDTONE_LINEAR + noise.noise_b.max(0.0)).sqrt();
        let profile_luma = (sigma_mid * 6.5).clamp(0.0, MAX_AUTO_DENOISE_LUMA);
        let profile_chroma = (sigma_mid * 11.5).clamp(0.04, MAX_AUTO_DENOISE_CHROMA);
        (
            0.5 * base_luma + 0.5 * profile_luma,
            0.5 * base_chroma + 0.5 * profile_chroma,
            0.95,
        )
    } else {
        (base_luma, base_chroma, 0.78)
    };

    let clean_luma = (luma * 100.0).round() / 100.0;
    let clean_chroma = (chroma * 100.0).round() / 100.0;
    let mut updated = doc.clone();
    updated.negative.denoise_luma = clean_luma;
    updated.negative.denoise_chroma = clean_chroma;
    let summary = format!(
        "L {:.0}% · C {:.0}% (ISO {effective_iso})",
        clean_luma * 100.0,
        clean_chroma * 100.0
    );
    let res = build_result(AutoSolveKind::Denoise, &updated, 0, confidence, 1, summary);
    (updated, res)
}

/// One-shot Auto Level horizon & vertical keystone solver delegating to
/// [`estimate_auto_horizon_and_keystone_rgb8`].
///
/// # Errors
///
/// Returns [`EditDocumentError`] if the frame is invalid or edge detection fails.
pub fn auto_solve_level_rgb8(
    rgb: &[u8],
    width: u32,
    height: u32,
    doc: &PhotoEditDocument,
) -> Result<(PhotoEditDocument, AutoSolveResult), EditDocumentError> {
    validate_rgb8_frame(rgb, width, height)?;
    let suggestion = estimate_auto_horizon_and_keystone_rgb8(rgb, width, height)
        .map_err(EditDocumentError::AutoSolverFailed)?;
    let mut updated = doc.clone();
    updated.negative.horizon_roll_deg = suggestion.horizon_roll_deg;
    updated.negative.keystone_pitch = suggestion.keystone_pitch;
    let summary = format!("{:+.1}°", suggestion.horizon_roll_deg);
    let res = build_result(
        AutoSolveKind::Level,
        &updated,
        0,
        suggestion.confidence,
        1,
        summary,
    );
    Ok((updated, res))
}

/// One-shot Auto Dust spot detector delegating to [`detect_sensor_dust_spots_rgb8`].
///
/// # Errors
///
/// Returns [`EditDocumentError`] if the frame is invalid or dust detection fails.
pub fn auto_solve_dust_rgb8(
    rgb: &[u8],
    width: u32,
    height: u32,
    doc: &PhotoEditDocument,
) -> Result<(PhotoEditDocument, AutoSolveResult), EditDocumentError> {
    validate_rgb8_frame(rgb, width, height)?;
    let new_spots = detect_sensor_dust_spots_rgb8(
        rgb,
        width,
        height,
        &doc.negative.spot_heals,
        DEFAULT_AUTO_DUST_MAX_SPOTS,
    )
    .map_err(EditDocumentError::AutoSolverFailed)?;
    let added = u32::try_from(new_spots.len()).unwrap_or(u32::MAX);
    let mut updated = doc.clone();
    updated.negative.spot_heals.extend(new_spots);
    let summary = format!("{added} spot(s)");
    let res = build_result(
        AutoSolveKind::Dust,
        &updated,
        added,
        if added > 0 { 0.88 } else { 0.50 },
        1,
        summary,
    );
    Ok((updated, res))
}

/// One-shot scanned negative `Dmin` film-border calibration using the SIMD trimmed-median estimator.
///
/// # Errors
///
/// Returns [`EditDocumentError`] if the frame is empty or dimensions do not match `rgb`.
pub fn auto_solve_negative_dmin_rgb8(
    rgb: &[u8],
    width: u32,
    height: u32,
    doc: &PhotoEditDocument,
) -> Result<(PhotoEditDocument, AutoSolveResult), EditDocumentError> {
    validate_rgb8_frame(rgb, width, height)?;
    let lut = srgb_u8_to_linear_lut();
    let w = width as usize;
    let h = height as usize;
    let strip_h = (h / 12).max(1);
    let mut strip_plane = Vec::with_capacity(w * strip_h);
    for px in rgb[..(w * strip_h * RGB_CHANNELS)]
        .as_chunks::<RGB_CHANNELS>()
        .0
    {
        strip_plane.push([
            lut[usize::from(px[0])],
            lut[usize::from(px[1])],
            lut[usize::from(px[2])],
        ]);
    }
    let dmin =
        sample_negative_film_border_dmin_simd(&strip_plane, (w, strip_h), (0, 0, w, strip_h));
    let mut cfg = doc
        .negative
        .negative_scan_config
        .unwrap_or_else(|| NegativeScanConfig::orange_mask_c41(dmin));
    cfg.enabled = true;
    cfg.dmin_rgb = dmin;
    let clean_cfg = cfg.sanitized();

    let mut updated = doc.clone();
    updated.negative.negative_scan_inversion = true;
    updated.negative.negative_scan_config = Some(clean_cfg);
    let summary = format!(
        "Dmin {:.2}/{:.2}/{:.2}",
        clean_cfg.dmin_rgb[0], clean_cfg.dmin_rgb[1], clean_cfg.dmin_rgb[2]
    );
    let res = build_result(AutoSolveKind::NegativeDmin, &updated, 0, 0.90, 1, summary);
    Ok((updated, res))
}

/// Unified still-photo Layer-1 Auto-Assist dispatcher.
///
/// # Errors
///
/// Returns [`EditDocumentError`] if the frame is invalid or an underlying solver fails.
pub fn auto_solve_rgb8(
    kind: AutoSolveKind,
    rgb: &[u8],
    width: u32,
    height: u32,
    iso: u32,
    dng_noise: Option<DngNoiseModel>,
    doc: &PhotoEditDocument,
) -> Result<(PhotoEditDocument, AutoSolveResult), EditDocumentError> {
    match kind {
        AutoSolveKind::WhiteBalance => auto_solve_wb_rgb8(rgb, width, height, doc),
        AutoSolveKind::Tone => auto_solve_tone_rgb8(rgb, width, height, doc),
        AutoSolveKind::Denoise => Ok(auto_solve_denoise_for_sensor(iso, dng_noise, doc)),
        AutoSolveKind::Level => auto_solve_level_rgb8(rgb, width, height, doc),
        AutoSolveKind::Dust => auto_solve_dust_rgb8(rgb, width, height, doc),
        AutoSolveKind::NegativeDmin => auto_solve_negative_dmin_rgb8(rgb, width, height, doc),
    }
}

/// Flicker-free **clip-locked** Video Auto-Assist solver aggregating `1..=N` evenly sampled frames
/// (typically `5–9` frames across the trimmed clip) via robust per-parameter medians so video clips
/// never pump exposure, white balance, or horizon angle frame-to-frame.
///
/// # Errors
///
/// Returns [`EditDocumentError`] if `frames` is empty or any sampled frame has invalid dimensions.
pub fn auto_solve_video_rgb8(
    kind: AutoSolveKind,
    frames: &[(&[u8], u32, u32)],
    iso: u32,
    dng_noise: Option<DngNoiseModel>,
    doc: &PhotoEditDocument,
) -> Result<(PhotoEditDocument, AutoSolveResult), EditDocumentError> {
    if frames.is_empty() {
        return Err(EditDocumentError::EmptyImage);
    }
    let count = u32::try_from(frames.len()).unwrap_or(u32::MAX);
    match kind {
        AutoSolveKind::Denoise => {
            let (updated, mut res) = auto_solve_denoise_for_sensor(iso, dng_noise, doc);
            res.sampled_frame_count = count;
            Ok((updated, res))
        }
        AutoSolveKind::WhiteBalance => {
            let mut temps = Vec::with_capacity(frames.len());
            let mut tints = Vec::with_capacity(frames.len());
            for &(rgb, w, h) in frames {
                validate_rgb8_frame(rgb, w, h)?;
                let est = compute_awb_telemetry(rgb, w, AwbAlgorithm::WeightedGrayWorld);
                temps.push(est.estimated_temperature_k.clamp(MIN_TEMP_K, MAX_TEMP_K));
                tints.push(est.estimated_tint.clamp(MIN_TINT, MAX_TINT));
            }
            let temp = (median_f32(&mut temps) / 10.0).round() * 10.0;
            let tint = median_f32(&mut tints).round();
            let mut updated = doc.clone();
            updated.negative.smart_awb = false;
            updated.negative.temperature = temp;
            updated.negative.tint = tint;
            let summary = format!("{temp:.0}K {tint:+.0} ({count} frames)");
            let res = build_result(kind, &updated, 0, 0.92, count, summary);
            Ok((updated, res))
        }
        AutoSolveKind::Tone => {
            let mut evs = Vec::with_capacity(frames.len());
            let mut his = Vec::with_capacity(frames.len());
            let mut shs = Vec::with_capacity(frames.len());
            for &(rgb, w, h) in frames {
                validate_rgb8_frame(rgb, w, h)?;
                let (ev, hi, sh) = compute_tone_metrics_rgb8(rgb, w, h);
                evs.push(ev);
                his.push(hi);
                shs.push(sh);
            }
            let ev = (median_f32(&mut evs) * 20.0).round() / 20.0;
            let hi = (median_f32(&mut his) * 100.0).round() / 100.0;
            let sh = (median_f32(&mut shs) * 100.0).round() / 100.0;
            let mut updated = doc.clone();
            updated.negative.smart_exposure = false;
            updated.negative.exposure_compensation = ev;
            updated.negative.highlight_rolloff = hi;
            updated.negative.shadow_lift = sh;
            let summary = format!("{ev:+.2} EV ({count} frames)");
            let res = build_result(kind, &updated, 0, 0.92, count, summary);
            Ok((updated, res))
        }
        AutoSolveKind::Level => {
            let mut rolls = Vec::with_capacity(frames.len());
            let mut pitches = Vec::with_capacity(frames.len());
            let mut confs = Vec::with_capacity(frames.len());
            for &(rgb, w, h) in frames {
                validate_rgb8_frame(rgb, w, h)?;
                let s = estimate_auto_horizon_and_keystone_rgb8(rgb, w, h)
                    .map_err(EditDocumentError::AutoSolverFailed)?;
                rolls.push(s.horizon_roll_deg);
                pitches.push(s.keystone_pitch);
                confs.push(s.confidence);
            }
            let roll = (median_f32(&mut rolls) * 10.0).round() / 10.0;
            let pitch = (median_f32(&mut pitches) * 100.0).round() / 100.0;
            let conf = median_f32(&mut confs);
            let mut updated = doc.clone();
            updated.negative.horizon_roll_deg = roll;
            updated.negative.keystone_pitch = pitch;
            let summary = format!("{roll:+.1}° ({count} frames)");
            let res = build_result(kind, &updated, 0, conf, count, summary);
            Ok((updated, res))
        }
        AutoSolveKind::Dust | AutoSolveKind::NegativeDmin => {
            let mid = frames[frames.len() / 2];
            let (updated, mut res) =
                auto_solve_rgb8(kind, mid.0, mid.1, mid.2, iso, dng_noise, doc)?;
            res.sampled_frame_count = count;
            Ok((updated, res))
        }
    }
}
