//! Sensor calibration of decoded Bayer mosaics: black/white normalization, white balance,
//! clipped-channel reconstruction, camera→sRGB matrix and the chrominance-preserving shoulder.

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

use crate::{
    constants::{
        SRGB_GAMMA_OFFSET, SRGB_GAMMA_SCALE, SRGB_INV_GAMMA, SRGB_LINEAR_CUT, SRGB_LINEAR_SLOPE,
    },
    pipeline::{
        cfa::{BayerCfa, CfaColor},
        dng_opcode::{
            DngGainMapOpcode, MAX_BASELINE_EXPOSURE_EV, MIN_BASELINE_EXPOSURE_EV,
            apply_extracted_gain_maps_to_samples, compute_camera_to_srgb_matrix,
        },
        raw::{RawCalibration, normalize_raw_mosaic},
    },
};

const HIGHLIGHT_SHOULDER_START: f32 = 0.80;
const HIGHLIGHT_SHOULDER_SPAN: f32 = 0.20;
const SENSOR_CHANNEL_CLIP_START: f32 = 0.82;
const SENSOR_CHANNEL_CLIP_SPAN: f32 = 0.14;
const SENSOR_CLIP_DESAT_START: f32 = 0.90;
const SENSOR_CLIP_DESAT_SPAN: f32 = 0.10;
const RGB_LEN: usize = 3;

#[inline]
pub(super) fn linear_to_srgb_scalar(linear: f32) -> f32 {
    let c = linear.clamp(0.0, 1.0);
    if c <= SRGB_LINEAR_CUT {
        (c * SRGB_LINEAR_SLOPE).clamp(0.0, 1.0)
    } else {
        (SRGB_GAMMA_SCALE * c.powf(SRGB_INV_GAMMA) - SRGB_GAMMA_OFFSET).clamp(0.0, 1.0)
    }
}

#[inline]
fn soft_shoulder_scalar(linear: f32) -> f32 {
    let x = linear.max(0.0);
    if x <= HIGHLIGHT_SHOULDER_START {
        x
    } else {
        let excess = x - HIGHLIGHT_SHOULDER_START;
        HIGHLIGHT_SHOULDER_START
            + HIGHLIGHT_SHOULDER_SPAN * (excess / (HIGHLIGHT_SHOULDER_SPAN + excess))
    }
}

#[inline]
fn apply_chrominance_preserving_shoulder(rgb: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|c| c.max(0.0));
    let peak = r.max(g).max(b);
    if peak <= HIGHLIGHT_SHOULDER_START {
        return [r, g, b];
    }
    let mapped_peak = soft_shoulder_scalar(peak);
    let scale = mapped_peak / peak.max(1e-6);
    let ratio_rgb = [r * scale, g * scale, b * scale];
    if peak <= 0.95 {
        return ratio_rgb;
    }
    let t = ((peak - 0.95) / 0.65).clamp(0.0, 1.0);
    let rolloff_blend = t * t * (3.0 - 2.0 * t);
    ratio_rgb.map(|c| c + (mapped_peak - c) * rolloff_blend)
}

#[cfg(test)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "sRGB values clamped to [0.0, 1.0] and scaled by 65535.0 fit in u16"
)]
pub(super) fn apply_camera_to_srgb_on_mosaic(
    width: usize,
    height: usize,
    cfa: BayerCfa,
    cam_to_srgb: &[[f32; 3]; 3],
    samples: &mut [u16],
) {
    const U16_MAX_F32: f32 = 65535.0;
    let even_w = width & !1;
    let even_h = height & !1;
    if even_w == 0 || even_h == 0 {
        return;
    }
    let cell = cfa.cell();
    let two_row_stride = width * 2;
    let active_samples = &mut samples[..even_h * width];

    let process_two_rows = |two_rows: &mut [u16]| {
        let (row0, row1) = two_rows.split_at_mut(width);
        for x in (0..even_w).step_by(2) {
            let quad_samples = [
                f32::from(row0[x]) / U16_MAX_F32,
                f32::from(row0[x + 1]) / U16_MAX_F32,
                f32::from(row1[x]) / U16_MAX_F32,
                f32::from(row1[x + 1]) / U16_MAX_F32,
            ];
            let mut r_val = 0.0_f32;
            let mut g_sum = 0.0_f32;
            let mut b_val = 0.0_f32;
            for (slot_color, sample) in cell.into_iter().zip(quad_samples) {
                match slot_color {
                    CfaColor::Red => r_val = sample,
                    CfaColor::Green => g_sum += sample,
                    CfaColor::Blue => b_val = sample,
                }
            }
            let g_avg = 0.5 * g_sum;
            let r_lin =
                cam_to_srgb[0][0] * r_val + cam_to_srgb[0][1] * g_avg + cam_to_srgb[0][2] * b_val;
            let b_lin =
                cam_to_srgb[2][0] * r_val + cam_to_srgb[2][1] * g_avg + cam_to_srgb[2][2] * b_val;
            let r_u16 = (linear_to_srgb_scalar(r_lin) * U16_MAX_F32).round() as u16;
            let b_u16 = (linear_to_srgb_scalar(b_lin) * U16_MAX_F32).round() as u16;

            let map_slot = |slot_color: CfaColor, site_sample: f32| -> u16 {
                match slot_color {
                    CfaColor::Red => r_u16,
                    CfaColor::Blue => b_u16,
                    CfaColor::Green => {
                        let g_lin = cam_to_srgb[1][0] * r_val
                            + cam_to_srgb[1][1] * site_sample
                            + cam_to_srgb[1][2] * b_val;
                        (linear_to_srgb_scalar(g_lin) * U16_MAX_F32).round() as u16
                    }
                }
            };
            row0[x] = map_slot(cell[0], quad_samples[0]);
            row0[x + 1] = map_slot(cell[1], quad_samples[1]);
            row1[x] = map_slot(cell[2], quad_samples[2]);
            row1[x + 1] = map_slot(cell[3], quad_samples[3]);
        }
    };

    #[cfg(not(target_arch = "wasm32"))]
    active_samples
        .par_chunks_exact_mut(two_row_stride)
        .for_each(process_two_rows);

    #[cfg(target_arch = "wasm32")]
    active_samples
        .chunks_exact_mut(two_row_stride)
        .for_each(process_two_rows);
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "sRGB values clamped to [0.0, 1.0] and scaled by 65535.0 fit in u16"
)]
fn transform_calibrated_bayer_quad(
    cell: [CfaColor; 4],
    sites: [(f32, f32); 4],
    cam_to_srgb: &[[f32; 3]; 3],
    ev_gain: f32,
) -> [u16; 4] {
    const U16_MAX_F32: f32 = 65535.0;
    let mut raw_r = 0.0_f32;
    let mut raw_g_max = 0.0_f32;
    let mut raw_b = 0.0_f32;
    let mut r_wb = 0.0_f32;
    let mut g_wb_sum = 0.0_f32;
    let mut b_wb = 0.0_f32;
    let mut max_raw = 0.0_f32;
    for (slot_color, (raw_norm, wb_val)) in cell.into_iter().zip(sites) {
        max_raw = max_raw.max(raw_norm);
        match slot_color {
            CfaColor::Red => {
                raw_r = raw_norm;
                r_wb = wb_val;
            }
            CfaColor::Green => {
                raw_g_max = raw_g_max.max(raw_norm);
                g_wb_sum += wb_val;
            }
            CfaColor::Blue => {
                raw_b = raw_norm;
                b_wb = wb_val;
            }
        }
    }
    let g_wb_avg = 0.5 * g_wb_sum;

    // Reconstruct clipped channels before applying cam_to_srgb so unequal white-balance
    // ceilings (e.g. wb_g = 1.0, wb_b = 1.7, wb_r = 2.1 in daylight) never cause a clipped
    // Green or Blue sensor channel to fall below unclipped Red/Blue and produce false
    // pink/magenta skies or highlights when multiplied by negative off-diagonal matrix terms.
    let b_clip = ((raw_b - SENSOR_CHANNEL_CLIP_START) / SENSOR_CHANNEL_CLIP_SPAN).clamp(0.0, 1.0);
    let r_clip = ((raw_r - SENSOR_CHANNEL_CLIP_START) / SENSOR_CHANNEL_CLIP_SPAN).clamp(0.0, 1.0);
    let g_clip =
        ((raw_g_max - SENSOR_CHANNEL_CLIP_START) / SENSOR_CHANNEL_CLIP_SPAN).clamp(0.0, 1.0);

    let b_eff = if raw_b >= raw_r && b_clip > 0.0 {
        b_wb + (b_wb.max(r_wb) - b_wb) * b_clip
    } else {
        b_wb
    };
    let r_eff = if raw_r >= raw_b && r_clip > 0.0 {
        r_wb + (r_wb.max(b_wb) - r_wb) * r_clip
    } else {
        r_wb
    };
    let g_target = g_wb_avg.max(b_eff).max(r_eff);
    let g_boost = (g_target - g_wb_avg).max(0.0) * g_clip;
    let g_eff_avg = g_wb_avg + g_boost;

    let raw_clip = ((max_raw - SENSOR_CLIP_DESAT_START) / SENSOR_CLIP_DESAT_SPAN).clamp(0.0, 1.0);
    let clip_blend = raw_clip;
    let neutral_peak = r_eff.max(g_eff_avg).max(b_eff);
    let r_in = r_eff + (neutral_peak - r_eff) * clip_blend;
    let b_in = b_eff + (neutral_peak - b_eff) * clip_blend;

    let eval_rgb = |g_site_wb: f32| -> [f32; 3] {
        let g_site_eff = g_site_wb + g_boost;
        let g_in = g_site_eff + (neutral_peak - g_site_eff) * clip_blend;
        let lin = [
            (cam_to_srgb[0][0] * r_in + cam_to_srgb[0][1] * g_in + cam_to_srgb[0][2] * b_in)
                * ev_gain,
            (cam_to_srgb[1][0] * r_in + cam_to_srgb[1][1] * g_in + cam_to_srgb[1][2] * b_in)
                * ev_gain,
            (cam_to_srgb[2][0] * r_in + cam_to_srgb[2][1] * g_in + cam_to_srgb[2][2] * b_in)
                * ev_gain,
        ];
        if (ev_gain - 1.0).abs() > 1e-3 || lin[0] > 1.0 || lin[1] > 1.0 || lin[2] > 1.0 {
            apply_chrominance_preserving_shoulder(lin)
        } else {
            lin
        }
    };
    let avg_rgb = eval_rgb(g_wb_avg);
    let r_u16 = (linear_to_srgb_scalar(avg_rgb[0]) * U16_MAX_F32).round() as u16;
    let b_u16 = (linear_to_srgb_scalar(avg_rgb[2]) * U16_MAX_F32).round() as u16;
    std::array::from_fn(|i| match cell[i] {
        CfaColor::Red => r_u16,
        CfaColor::Blue => b_u16,
        CfaColor::Green => {
            let g_rgb = eval_rgb(sites[i].1);
            (linear_to_srgb_scalar(g_rgb[1]) * U16_MAX_F32).round() as u16
        }
    })
}

fn normalize_and_apply_camera_to_srgb_on_mosaic(
    width: usize,
    height: usize,
    cfa: BayerCfa,
    calibration: &RawCalibration<'_>,
    cam_to_srgb: &[[f32; 3]; 3],
    ev_gain: f32,
    samples: &mut [u16],
) {
    const U16_MAX_F32: f32 = 65535.0;
    let even_w = width & !1;
    let even_h = height & !1;
    if even_w == 0 || even_h == 0 || samples.len() < even_h * width {
        return;
    }
    let cell = cfa.cell();
    let wb = calibration.white_balance;
    let wb_gains = [wb.gain(0), wb.gain(1), wb.gain(2)];
    let mut bounds = [(0.0_f32, U16_MAX_F32); RGB_LEN];
    for (slot, (&black_u16, &white_u16)) in bounds.iter_mut().zip(
        calibration
            .blacklevels
            .iter()
            .zip(calibration.whitelevels.iter()),
    ) {
        let black = f32::from(black_u16);
        let white = f32::from(white_u16).max(black + 1.0);
        *slot = (black, white - black);
    }
    let normalize_site = |slot_color: CfaColor, raw_u16: u16| -> (f32, f32) {
        let ch = match slot_color {
            CfaColor::Red => 0,
            CfaColor::Green => 1,
            CfaColor::Blue => 2,
        };
        let (black, span) = bounds[ch];
        let norm = ((f32::from(raw_u16) - black) / span).clamp(0.0, 1.0);
        (norm, norm * wb_gains[ch])
    };
    let two_row_stride = width * 2;
    let active_samples = &mut samples[..even_h * width];
    let process_two_rows = |two_rows: &mut [u16]| {
        let (row0, row1) = two_rows.split_at_mut(width);
        for x in (0..even_w).step_by(2) {
            let sites = [
                normalize_site(cell[0], row0[x]),
                normalize_site(cell[1], row0[x + 1]),
                normalize_site(cell[2], row1[x]),
                normalize_site(cell[3], row1[x + 1]),
            ];
            let quad = transform_calibrated_bayer_quad(cell, sites, cam_to_srgb, ev_gain);
            row0[x] = quad[0];
            row0[x + 1] = quad[1];
            row1[x] = quad[2];
            row1[x + 1] = quad[3];
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    active_samples
        .par_chunks_exact_mut(two_row_stride)
        .for_each(process_two_rows);
    #[cfg(target_arch = "wasm32")]
    active_samples
        .chunks_exact_mut(two_row_stride)
        .for_each(process_two_rows);
}

#[cfg(test)]
pub(crate) fn cpu_calibrate_mosaic_reference_for_test(
    width: usize,
    height: usize,
    cfa: BayerCfa,
    calibration: &RawCalibration<'_>,
    cam_to_srgb: Option<&[[f32; 3]; 3]>,
    ev_gain: f32,
    samples: &mut [u16],
) {
    if let Some(mat) = cam_to_srgb {
        normalize_and_apply_camera_to_srgb_on_mosaic(
            width,
            height,
            cfa,
            calibration,
            mat,
            ev_gain,
            samples,
        );
    } else {
        normalize_raw_mosaic(width, height, calibration, samples);
    }
}

/// Everything needed to calibrate one decoded Bayer mosaic.
pub(super) struct MosaicCalibContext<'a> {
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) cfa: BayerCfa,
    pub(super) xyz_to_cam: &'a [[f32; 3]; 4],
    pub(super) blacklevels: [u16; 4],
    pub(super) whitelevels: [u16; 4],
    pub(super) calibration: &'a RawCalibration<'a>,
    pub(super) gain_maps: &'a [DngGainMapOpcode],
}

/// Applies gain maps, black/white normalization, white balance and the camera→sRGB matrix,
/// preferring the fused hardware GPU kernel and falling back to the CPU reference.
pub(super) fn calibrate_mosaic_samples_with_gain_maps(
    ctx: &MosaicCalibContext<'_>,
    samples: &mut [u16],
) {
    let cam_to_srgb = compute_camera_to_srgb_matrix(ctx.xyz_to_cam);
    let baseline_ev = ctx.xyz_to_cam[3][0];
    let ev_gain = if cam_to_srgb.is_some() && baseline_ev.is_finite() && baseline_ev.abs() > 1e-4 {
        2.0_f32.powf(baseline_ev.clamp(MIN_BASELINE_EXPOSURE_EV, MAX_BASELINE_EXPOSURE_EV))
    } else {
        1.0
    };
    let calib_params = crate::gpu_bayer_calibrate::HardwareCalibParams {
        width: ctx.width,
        height: ctx.height,
        cfa: ctx.cfa,
        calibration: ctx.calibration,
        cam_to_srgb: cam_to_srgb.as_ref(),
        ev_gain,
        gain_maps: ctx.gain_maps,
    };
    if crate::gpu_bayer_calibrate::try_calibrate_mosaic_on_hardware_gpu(&calib_params, samples) {
        return;
    }
    if !ctx.gain_maps.is_empty() {
        apply_extracted_gain_maps_to_samples(
            ctx.gain_maps,
            ctx.width,
            ctx.height,
            ctx.cfa,
            ctx.blacklevels,
            ctx.whitelevels,
            samples,
        );
    }
    if let Some(mat) = &cam_to_srgb {
        normalize_and_apply_camera_to_srgb_on_mosaic(
            ctx.width,
            ctx.height,
            ctx.cfa,
            ctx.calibration,
            mat,
            ev_gain,
            samples,
        );
    } else {
        normalize_raw_mosaic(ctx.width, ctx.height, ctx.calibration, samples);
    }
}
