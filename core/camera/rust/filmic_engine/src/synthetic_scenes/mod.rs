//! Physically-modeled synthetic camera scenes and 16-bit RGGB Bayer RAW sensor simulation.

use std::sync::{Mutex, OnceLock};

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

mod samplers;

use samplers::{pseudo_noise, sample_scene_olpf};

use crate::{
    constants::{BYTES_PER_U16, RGB_CHANNELS, U8_MAX_F32},
    scopes::SyntheticScenePreset,
};

pub(crate) const OPTIMAL_SUBJECT_FOCUS_M: f32 = 1.2;
pub(crate) const CENTRAL_SUBJECT_MIN_NORM: f32 = 0.30;
pub(crate) const CENTRAL_SUBJECT_MAX_NORM: f32 = 0.70;
const OPTIMAL_BACKGROUND_FOCUS_M: f32 = 4.5;
const MIDGROUND_MIN_NORM: f32 = 0.18;
const MIDGROUND_MAX_NORM: f32 = 0.82;
const MIDGROUND_DEPTH_M: f32 = 2.5;
const BACKGROUND_DEPTH_M: f32 = 12.0;
const COLORCHECKER_MIN_U_NORM: f32 = 0.13;
const COLORCHECKER_MAX_U_NORM: f32 = 0.87;
const COLORCHECKER_MIN_V_NORM: f32 = 0.19;
const COLORCHECKER_MAX_V_NORM: f32 = 0.93;
const NEON_LEFT_SIGN_MIN_U_NORM: f32 = 0.15;
const NEON_LEFT_SIGN_MAX_U_NORM: f32 = 0.40;
const NEON_LEFT_SIGN_MIN_V_NORM: f32 = 0.18;
const NEON_LEFT_SIGN_MAX_V_NORM: f32 = 0.46;
const NEON_RIGHT_SIGN_MIN_U_NORM: f32 = 0.60;
const NEON_RIGHT_SIGN_MAX_U_NORM: f32 = 0.86;
const NEON_RIGHT_SIGN_MIN_V_NORM: f32 = 0.22;
const NEON_RIGHT_SIGN_MAX_V_NORM: f32 = 0.48;
const PORTRAIT_HEAD_CENTER_U_NORM: f32 = 0.52;
const PORTRAIT_HEAD_CENTER_V_NORM: f32 = 0.45;
const PORTRAIT_HEAD_RADIUS_U_NORM: f32 = 0.20;
const PORTRAIT_HEAD_RADIUS_V_NORM: f32 = 0.24;
const PORTRAIT_SHOULDERS_MIN_U_NORM: f32 = 0.23;
const PORTRAIT_SHOULDERS_MAX_U_NORM: f32 = 0.81;
const PORTRAIT_SHOULDERS_MIN_V_NORM: f32 = 0.60;
const PORTRAIT_SHOULDERS_MAX_V_NORM: f32 = 0.95;
const STILL_LIFE_CYLINDER_MIN_U_NORM: f32 = 0.26;
const STILL_LIFE_CYLINDER_MAX_U_NORM: f32 = 0.50;
const STILL_LIFE_CYLINDER_MIN_V_NORM: f32 = 0.27;
const STILL_LIFE_CYLINDER_MAX_V_NORM: f32 = 0.77;
const STILL_LIFE_SPHERE_CENTER_U_NORM: f32 = 0.64;
const STILL_LIFE_SPHERE_CENTER_V_NORM: f32 = 0.58;
const STILL_LIFE_SPHERE_VERTICAL_ASPECT: f32 = 0.85;
const STILL_LIFE_SPHERE_RADIUS_NORM: f32 = 0.145;
const ARCH_WINDOW_MIN_U_NORM: f32 = 0.54;
const ARCH_WINDOW_MAX_U_NORM: f32 = 0.72;
const ARCH_WINDOW_MIN_V_NORM: f32 = 0.32;
const ARCH_WINDOW_MAX_V_NORM: f32 = 0.70;
const MIN_FOCUS_DISTANCE_M: f32 = 0.25;
const MAX_SUBJECT_COC_RADIUS_F32: f32 = 4.0;
const MAX_BACKGROUND_COC_RADIUS_F32: f32 = 1.0;
const BASE_ISO_REFERENCE: f32 = 125.0;
const ISO_LATITUDE_EXPONENT: f32 = 0.35;
const BASE_SHUTTER_REFERENCE_S: f32 = 1.0 / 125.0;
const U16_MAX_F32: f32 = 65535.0;
const SHOT_NOISE_MIN_ISO: u32 = 1600;
const SHOT_NOISE_TIME_HZ: f32 = 60.0;
const MAX_CACHED_SYNTHETIC_PIXELS: usize = 1920 * 1080;
#[cfg(not(target_arch = "wasm32"))]
const MIN_PARALLEL_SYNTHETIC_PIXELS: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SyntheticFrameCacheKey {
    scene: SyntheticScenePreset,
    width: u32,
    height: u32,
    iso: u32,
    shutter_bits: u32,
    focus_bits: u32,
    effective_time_bits: u32,
}

impl SyntheticFrameCacheKey {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "bounded 60 Hz frame tick index fits in u32"
    )]
    fn new(
        scene: SyntheticScenePreset,
        width: u32,
        height: u32,
        iso: u32,
        shutter_speed_s: f32,
        focus_distance_m: f32,
        time_sec: f32,
    ) -> Self {
        let effective_time_bits = if scene == SyntheticScenePreset::NeonNightStreet {
            time_sec.to_bits()
        } else if iso > SHOT_NOISE_MIN_ISO {
            (time_sec * SHOT_NOISE_TIME_HZ) as u32
        } else {
            0
        };
        Self {
            scene,
            width,
            height,
            iso,
            shutter_bits: shutter_speed_s.to_bits(),
            focus_bits: focus_distance_m.to_bits(),
            effective_time_bits,
        }
    }
}

type SyntheticFrameSlot = Mutex<Option<(SyntheticFrameCacheKey, Vec<u8>)>>;

fn synthetic_rgb_cache() -> &'static SyntheticFrameSlot {
    static CACHE: OnceLock<SyntheticFrameSlot> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn synthetic_bayer_cache() -> &'static SyntheticFrameSlot {
    static CACHE: OnceLock<SyntheticFrameSlot> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

/// Returns the physical scene depth in meters (`1.2` m on foreground subjects and the central
/// `[0.30..0.70] x [0.30..0.70]` patch, `2.5` m in the mid-ground, and `12.0` m in the background)
/// at normalized coordinates `(x_norm, y_norm)`.
#[must_use]
pub fn synthetic_scene_depth_meters(scene: SyntheticScenePreset, x_norm: f32, y_norm: f32) -> f32 {
    let u = x_norm.clamp(0.0, 1.0);
    let v = y_norm.clamp(0.0, 1.0);
    let in_central_subject = (CENTRAL_SUBJECT_MIN_NORM..=CENTRAL_SUBJECT_MAX_NORM).contains(&u)
        && (CENTRAL_SUBJECT_MIN_NORM..=CENTRAL_SUBJECT_MAX_NORM).contains(&v);
    let in_scene_foreground_subject = match scene {
        SyntheticScenePreset::ColorCheckerStudio => {
            (COLORCHECKER_MIN_U_NORM..=COLORCHECKER_MAX_U_NORM).contains(&u)
                && (COLORCHECKER_MIN_V_NORM..=COLORCHECKER_MAX_V_NORM).contains(&v)
        }
        SyntheticScenePreset::NeonNightStreet => {
            ((NEON_LEFT_SIGN_MIN_U_NORM..=NEON_LEFT_SIGN_MAX_U_NORM).contains(&u)
                && (NEON_LEFT_SIGN_MIN_V_NORM..=NEON_LEFT_SIGN_MAX_V_NORM).contains(&v))
                || ((NEON_RIGHT_SIGN_MIN_U_NORM..=NEON_RIGHT_SIGN_MAX_U_NORM).contains(&u)
                    && (NEON_RIGHT_SIGN_MIN_V_NORM..=NEON_RIGHT_SIGN_MAX_V_NORM).contains(&v))
        }
        SyntheticScenePreset::GoldenHourPortrait => {
            let norm_horiz = (u - PORTRAIT_HEAD_CENTER_U_NORM) / PORTRAIT_HEAD_RADIUS_U_NORM;
            let norm_vert = (v - PORTRAIT_HEAD_CENTER_V_NORM) / PORTRAIT_HEAD_RADIUS_V_NORM;
            norm_horiz.hypot(norm_vert) <= 1.0
                || ((PORTRAIT_SHOULDERS_MIN_U_NORM..=PORTRAIT_SHOULDERS_MAX_U_NORM).contains(&u)
                    && (PORTRAIT_SHOULDERS_MIN_V_NORM..=PORTRAIT_SHOULDERS_MAX_V_NORM).contains(&v))
        }
        SyntheticScenePreset::MonochromeStillLife => {
            let in_cylinder = (STILL_LIFE_CYLINDER_MIN_U_NORM..=STILL_LIFE_CYLINDER_MAX_U_NORM)
                .contains(&u)
                && (STILL_LIFE_CYLINDER_MIN_V_NORM..=STILL_LIFE_CYLINDER_MAX_V_NORM).contains(&v);
            let sphere_dist = (u - STILL_LIFE_SPHERE_CENTER_U_NORM)
                .hypot((v - STILL_LIFE_SPHERE_CENTER_V_NORM) * STILL_LIFE_SPHERE_VERTICAL_ASPECT);
            in_cylinder || sphere_dist <= STILL_LIFE_SPHERE_RADIUS_NORM
        }
        SyntheticScenePreset::HighContrastArchitecture => {
            (ARCH_WINDOW_MIN_U_NORM..=ARCH_WINDOW_MAX_U_NORM).contains(&u)
                && (ARCH_WINDOW_MIN_V_NORM..=ARCH_WINDOW_MAX_V_NORM).contains(&v)
        }
    };
    if in_central_subject || in_scene_foreground_subject {
        return OPTIMAL_SUBJECT_FOCUS_M;
    }
    let in_midground_box = (MIDGROUND_MIN_NORM..=MIDGROUND_MAX_NORM).contains(&u)
        && (MIDGROUND_MIN_NORM..=MIDGROUND_MAX_NORM).contains(&v);
    let in_midground =
        match scene {
            SyntheticScenePreset::ColorCheckerStudio
            | SyntheticScenePreset::MonochromeStillLife => in_midground_box,
            SyntheticScenePreset::GoldenHourPortrait => {
                in_midground_box || (v >= CENTRAL_SUBJECT_MAX_NORM && (0.20..=0.80).contains(&u))
            }
            SyntheticScenePreset::NeonNightStreet
            | SyntheticScenePreset::HighContrastArchitecture => in_midground_box || v >= 0.65,
        };
    if in_midground {
        MIDGROUND_DEPTH_M
    } else {
        BACKGROUND_DEPTH_M
    }
}

/// Evaluates the Calibration Bench tap-to-focus target plane distance in meters (`1.2 m`
/// foreground, `2.5 m` midground, `4.5 m` background) at normalized `(x_norm, y_norm)` (`S5`).
#[must_use]
pub fn sample_synthetic_focus_target_depth_meters(
    scene: SyntheticScenePreset,
    x_norm: f32,
    y_norm: f32,
) -> f32 {
    const BENCH_NEON_LEFT_MIN_V: f32 = 0.24;
    const BENCH_NEON_RIGHT_MIN_V: f32 = 0.24;
    let u = x_norm.clamp(0.0, 1.0);
    let v = y_norm.clamp(0.0, 1.0);
    let in_central_subject = (CENTRAL_SUBJECT_MIN_NORM..=CENTRAL_SUBJECT_MAX_NORM).contains(&u)
        && (CENTRAL_SUBJECT_MIN_NORM..=CENTRAL_SUBJECT_MAX_NORM).contains(&v);
    let in_scene_foreground = match scene {
        SyntheticScenePreset::ColorCheckerStudio => in_central_subject,
        SyntheticScenePreset::NeonNightStreet => {
            ((NEON_LEFT_SIGN_MIN_U_NORM..=NEON_LEFT_SIGN_MAX_U_NORM).contains(&u)
                && (BENCH_NEON_LEFT_MIN_V..=NEON_LEFT_SIGN_MAX_V_NORM).contains(&v))
                || ((NEON_RIGHT_SIGN_MIN_U_NORM..=NEON_RIGHT_SIGN_MAX_U_NORM).contains(&u)
                    && (BENCH_NEON_RIGHT_MIN_V..=NEON_RIGHT_SIGN_MAX_V_NORM).contains(&v))
        }
        SyntheticScenePreset::GoldenHourPortrait => {
            let norm_horiz = (u - PORTRAIT_HEAD_CENTER_U_NORM) / PORTRAIT_HEAD_RADIUS_U_NORM;
            let norm_vert = (v - PORTRAIT_HEAD_CENTER_V_NORM) / PORTRAIT_HEAD_RADIUS_V_NORM;
            norm_horiz * norm_horiz + norm_vert * norm_vert <= 1.0
                || ((PORTRAIT_SHOULDERS_MIN_U_NORM..=PORTRAIT_SHOULDERS_MAX_U_NORM).contains(&u)
                    && (PORTRAIT_SHOULDERS_MIN_V_NORM..=PORTRAIT_SHOULDERS_MAX_V_NORM).contains(&v))
        }
        SyntheticScenePreset::MonochromeStillLife => {
            let in_cylinder = (STILL_LIFE_CYLINDER_MIN_U_NORM..=STILL_LIFE_CYLINDER_MAX_U_NORM)
                .contains(&u)
                && (STILL_LIFE_CYLINDER_MIN_V_NORM..=STILL_LIFE_CYLINDER_MAX_V_NORM).contains(&v);
            let sphere_dist = (u - STILL_LIFE_SPHERE_CENTER_U_NORM)
                .hypot((v - STILL_LIFE_SPHERE_CENTER_V_NORM) * STILL_LIFE_SPHERE_VERTICAL_ASPECT);
            in_cylinder || sphere_dist <= STILL_LIFE_SPHERE_RADIUS_NORM
        }
        SyntheticScenePreset::HighContrastArchitecture => {
            (ARCH_WINDOW_MIN_U_NORM..=ARCH_WINDOW_MAX_U_NORM).contains(&u)
                && (ARCH_WINDOW_MIN_V_NORM..=ARCH_WINDOW_MAX_V_NORM).contains(&v)
        }
    };
    if in_central_subject || in_scene_foreground {
        return OPTIMAL_SUBJECT_FOCUS_M;
    }
    if (MIDGROUND_MIN_NORM..=MIDGROUND_MAX_NORM).contains(&u)
        && (MIDGROUND_MIN_NORM..=MIDGROUND_MAX_NORM).contains(&v)
    {
        return MIDGROUND_DEPTH_M;
    }
    OPTIMAL_BACKGROUND_FOCUS_M
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded CoC blur radius (0..=4) and image dimensions fit in usize and f32"
)]
fn apply_coc_depth_box_blur(
    plane: &[[f32; 3]],
    img_w: usize,
    img_h: usize,
    scene: SyntheticScenePreset,
    focus_distance_m: f32,
) -> Vec<[f32; 3]> {
    let mut blurred = vec![[0.0_f32; 3]; plane.len()];
    let clamped_focus = focus_distance_m.max(MIN_FOCUS_DISTANCE_M);
    let blur_row = |py: usize, row_out: &mut [[f32; 3]]| {
        let v_coord = (py as f32 + 0.5) / img_h as f32;
        for (px, slot) in row_out.iter_mut().enumerate() {
            let u_coord = (px as f32 + 0.5) / img_w as f32;
            let depth_m = synthetic_scene_depth_meters(scene, u_coord, v_coord);
            let coc_norm =
                ((focus_distance_m - depth_m).abs() / (depth_m * clamped_focus)).clamp(0.0, 1.0);
            let max_rad = if (depth_m - OPTIMAL_SUBJECT_FOCUS_M).abs() <= f32::EPSILON {
                MAX_SUBJECT_COC_RADIUS_F32
            } else {
                MAX_BACKGROUND_COC_RADIUS_F32
            };
            let radius = (coc_norm * max_rad).round() as usize;
            if radius == 0 {
                *slot = plane[py * img_w + px];
            } else {
                let mut sum = [0.0_f32; 3];
                let mut count = 0.0_f32;
                let y_min = py.saturating_sub(radius);
                let y_max = (py + radius).min(img_h - 1);
                let x_min = px.saturating_sub(radius);
                let x_max = (px + radius).min(img_w - 1);
                for sy in y_min..=y_max {
                    let row_base = sy * img_w;
                    for sx in x_min..=x_max {
                        let sample = plane[row_base + sx];
                        sum[0] += sample[0];
                        sum[1] += sample[1];
                        sum[2] += sample[2];
                        count += 1.0;
                    }
                }
                *slot = [sum[0] / count, sum[1] / count, sum[2] / count];
            }
        }
    };

    #[cfg(not(target_arch = "wasm32"))]
    if plane.len() >= MIN_PARALLEL_SYNTHETIC_PIXELS {
        blurred
            .par_chunks_mut(img_w)
            .enumerate()
            .for_each(|(py, row_out)| blur_row(py, row_out));
        return blurred;
    }
    for (py, row_out) in blurred.chunks_mut(img_w).enumerate() {
        blur_row(py, row_out);
    }
    blurred
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 1.0] RGB channels and bounded pixel coordinates fit in usize and f32"
)]
fn generate_synthetic_coc_plane(
    scene: SyntheticScenePreset,
    (img_w, img_h): (usize, usize),
    iso: u32,
    shutter_speed_s: f32,
    focus_distance_m: f32,
    time_sec: f32,
    olpf_step_scale: f32,
) -> Vec<[f32; 3]> {
    let exposure_gain = ((iso.max(25) as f32 / BASE_ISO_REFERENCE).powf(ISO_LATITUDE_EXPONENT)
        * (shutter_speed_s.max(1.0 / 16000.0) / BASE_SHUTTER_REFERENCE_S))
        .clamp(0.15, 6.0);
    let noise_amplitude =
        ((iso.saturating_sub(SHOT_NOISE_MIN_ISO) as f32) / 64000.0).clamp(0.0, 0.04);
    let subject_defocus =
        ((focus_distance_m - OPTIMAL_SUBJECT_FOCUS_M).abs() / 2.5).clamp(0.0, 1.0);
    let bg_defocus = ((focus_distance_m - OPTIMAL_BACKGROUND_FOCUS_M).abs() / 3.5).clamp(0.0, 1.0);

    let du = olpf_step_scale / img_w as f32;
    let dv = olpf_step_scale / img_h as f32;
    let time_tick = (time_sec * SHOT_NOISE_TIME_HZ) as u32;

    let mut base_plane = vec![[0.0_f32; 3]; img_w * img_h];
    let fill_row = |py: usize, row_out: &mut [[f32; 3]]| {
        let v_coord = (py as f32 + 0.5) / img_h as f32;
        for (px, slot) in row_out.iter_mut().enumerate() {
            let u_coord = (px as f32 + 0.5) / img_w as f32;
            let mut rgb = sample_scene_olpf(
                scene,
                (u_coord, v_coord),
                (du, dv),
                (subject_defocus, bg_defocus),
                time_sec,
            );

            // Apply exposure gain & subtle high-ISO (>1600) sensor read floor in perceptual space
            let shot_noise = if noise_amplitude > 0.0 {
                let hash = pseudo_noise(px as u32, py as u32, time_tick);
                (hash - 0.5) * noise_amplitude
            } else {
                0.0
            };
            for ch in &mut rgb {
                let linear = ch.max(0.0).powf(2.2);
                let exposed = (linear * exposure_gain).max(0.0);
                // Soft highlight compression + sRGB gamma approximation
                let mapped = exposed / (1.0 + 0.25 * exposed);
                *ch = (mapped.powf(1.0 / 2.2) + shot_noise).clamp(0.0, 1.0);
            }
            *slot = rgb;
        }
    };

    #[cfg(not(target_arch = "wasm32"))]
    if base_plane.len() >= MIN_PARALLEL_SYNTHETIC_PIXELS {
        base_plane
            .par_chunks_mut(img_w)
            .enumerate()
            .for_each(|(py, row_out)| fill_row(py, row_out));
    } else {
        for (py, row_out) in base_plane.chunks_mut(img_w).enumerate() {
            fill_row(py, row_out);
        }
    }
    #[cfg(target_arch = "wasm32")]
    for (py, row_out) in base_plane.chunks_mut(img_w).enumerate() {
        fill_row(py, row_out);
    }

    apply_coc_depth_box_blur(&base_plane, img_w, img_h, scene, focus_distance_m)
}

/// Generates an 8-bit RGB synthetic camera frame (`width * height * 3` bytes) modeling
/// optical depth-of-field (`focus_distance_m`), exposure (`iso`, `shutter_speed_s`), and photon noise.
#[must_use]
// SAFETY-OF-CAST: Clamped [0.0, 1.0] RGB channels and bounded pixel coordinates are converted between usize, f32, and u8.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 1.0] RGB channels are converted to u8"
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
    let pixel_count = img_w.saturating_mul(img_h);
    let cache_key = SyntheticFrameCacheKey::new(
        scene,
        width.max(1),
        height.max(1),
        iso,
        shutter_speed_s,
        focus_distance_m,
        time_sec,
    );
    if pixel_count <= MAX_CACHED_SYNTHETIC_PIXELS
        && let Ok(guard) = synthetic_rgb_cache().lock()
        && let Some((cached_key, cached_bytes)) = guard.as_ref()
        && *cached_key == cache_key
    {
        return cached_bytes.clone();
    }

    let mut out = vec![0u8; pixel_count * RGB_CHANNELS];
    let coc_plane = generate_synthetic_coc_plane(
        scene,
        (img_w, img_h),
        iso,
        shutter_speed_s,
        focus_distance_m,
        time_sec,
        0.30,
    );
    for (dst_px, &rgb) in out
        .as_chunks_mut::<RGB_CHANNELS>()
        .0
        .iter_mut()
        .zip(coc_plane.iter())
    {
        *dst_px = [
            (rgb[0] * U8_MAX_F32) as u8,
            (rgb[1] * U8_MAX_F32) as u8,
            (rgb[2] * U8_MAX_F32) as u8,
        ];
    }

    if pixel_count <= MAX_CACHED_SYNTHETIC_PIXELS
        && let Ok(mut guard) = synthetic_rgb_cache().lock()
    {
        *guard = Some((cache_key, out.clone()));
    }

    out
}

/// Generates a 16-bit little-endian RGGB Bayer RAW sensor buffer (`width * height * 2` bytes)
/// from the synthetic scene for full RAW demosaic pipeline and DNG export testing.
#[must_use]
// SAFETY-OF-CAST: Clamped [0.0, 1.0] CFA signal and bounded pixel coordinates are converted between usize, f32, and u16.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 1.0] CFA signal is converted to u16"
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
    let pixel_count = img_w.saturating_mul(img_h);
    let cache_key = SyntheticFrameCacheKey::new(
        scene,
        width.max(2),
        height.max(2),
        iso,
        shutter_speed_s,
        focus_distance_m,
        time_sec,
    );
    if pixel_count <= MAX_CACHED_SYNTHETIC_PIXELS
        && let Ok(guard) = synthetic_bayer_cache().lock()
        && let Some((cached_key, cached_bytes)) = guard.as_ref()
        && *cached_key == cache_key
    {
        return cached_bytes.clone();
    }

    let coc_plane = generate_synthetic_coc_plane(
        scene,
        (img_w, img_h),
        iso,
        shutter_speed_s,
        focus_distance_m,
        time_sec,
        1.0,
    );
    let mut raw_bytes = vec![0u8; pixel_count * BYTES_PER_U16];
    let stride_bytes = img_w * BYTES_PER_U16;
    let fill_bayer_row = |py: usize, row_out: &mut [u8]| {
        for (px, dst_sample) in row_out
            .as_chunks_mut::<BYTES_PER_U16>()
            .0
            .iter_mut()
            .enumerate()
        {
            let cfa_val = sample_bayer_cfa_olpf(&coc_plane, img_w, img_h, px, py).clamp(0.0, 1.0);
            let sample_u16 = (cfa_val * U16_MAX_F32).round() as u16;
            *dst_sample = sample_u16.to_le_bytes();
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if pixel_count >= MIN_PARALLEL_SYNTHETIC_PIXELS {
        raw_bytes
            .par_chunks_mut(stride_bytes)
            .enumerate()
            .for_each(|(py, row_out)| fill_bayer_row(py, row_out));
    } else {
        for (py, row_out) in raw_bytes.chunks_mut(stride_bytes).enumerate() {
            fill_bayer_row(py, row_out);
        }
    }
    #[cfg(target_arch = "wasm32")]
    for (py, row_out) in raw_bytes.chunks_mut(stride_bytes).enumerate() {
        fill_bayer_row(py, row_out);
    }

    if pixel_count <= MAX_CACHED_SYNTHETIC_PIXELS
        && let Ok(mut guard) = synthetic_bayer_cache().lock()
    {
        *guard = Some((cache_key, raw_bytes.clone()));
    }

    raw_bytes
}

fn bayer_luma(rgb: [f32; 3]) -> f32 {
    0.25 * rgb[0] + 0.50 * rgb[1] + 0.25 * rgb[2]
}

fn sample_bayer_cfa_olpf(
    coc_plane: &[[f32; 3]],
    img_w: usize,
    img_h: usize,
    px: usize,
    py: usize,
) -> f32 {
    let ch = match (py & 1, px & 1) {
        (0, 0) => 0,
        (0, 1) | (1, 0) => 1,
        _ => 2,
    };
    let row_far_north = py.saturating_sub(2);
    let y_m = py.saturating_sub(1);
    let y_p = (py + 1).min(img_h - 1);
    let row_far_south = (py + 2).min(img_h - 1);
    let col_far_west = px.saturating_sub(2);
    let x_m = px.saturating_sub(1);
    let x_p = (px + 1).min(img_w - 1);
    let col_far_east = (px + 2).min(img_w - 1);

    // 3x3 binomial [1, 2, 1] x [1, 2, 1] / 16 birefringent luminance OLPF kernel:
    // Preserves crisp spatial detail while placing a zero at the 0.5 cycles/px Nyquist limit.
    let center = bayer_luma(coc_plane[py * img_w + px]);
    let north = bayer_luma(coc_plane[y_m * img_w + px]);
    let south = bayer_luma(coc_plane[y_p * img_w + px]);
    let west = bayer_luma(coc_plane[py * img_w + x_m]);
    let east = bayer_luma(coc_plane[py * img_w + x_p]);
    let nw = bayer_luma(coc_plane[y_m * img_w + x_m]);
    let ne = bayer_luma(coc_plane[y_m * img_w + x_p]);
    let sw = bayer_luma(coc_plane[y_p * img_w + x_m]);
    let se = bayer_luma(coc_plane[y_p * img_w + x_p]);
    let luma_olpf =
        0.25 * center + 0.125 * (north + south + west + east) + 0.0625 * (nw + ne + sw + se);

    // 5x5 tent chrominance OLPF at the 0.25 cycles/px 2x2 RGGB sublattice Nyquist frequency
    // so small specular highlights (e.g. eye catchlights) never cause false-color CFA aliasing.
    let mut chroma_sum = 0.0_f32;
    for (sy, wy) in [
        (row_far_north, 1.0_f32),
        (y_m, 2.0),
        (py, 3.0),
        (y_p, 2.0),
        (row_far_south, 1.0),
    ] {
        for (sx, wx) in [
            (col_far_west, 1.0_f32),
            (x_m, 2.0),
            (px, 3.0),
            (x_p, 2.0),
            (col_far_east, 1.0),
        ] {
            let sample = coc_plane[sy * img_w + sx];
            chroma_sum += (sample[ch] - bayer_luma(sample)) * (wy * wx);
        }
    }
    (luma_olpf + chroma_sum / 81.0).max(0.0)
}
