//! Uncalibrated white-balance highlight reconstruction, legacy DNG `develop_raw_to_rgb` adapter,
//! and RGGB burst DNG byte helpers extracted from `pipeline/negative/mod.rs`.

use std::sync::Arc;

use super::{
    RawMosaic, SceneLinearRawPayload,
    burst::merge_mosaics,
    calibrate::{MosaicCalibContext, calibrate_mosaic_samples_with_gain_maps},
    decode_and_normalize_mosaic, decode_dng_mosaic, decode_raw_image, resolve_dng_noise_model,
    transform_camera_rgb_to_linear_rec2020_in_place_simd,
};
use crate::{
    capture::{
        error::{CaptureError, CaptureErrorKind},
        transform::PixelSize,
    },
    constants::CFA_CHANNELS,
    pipeline::{
        RgbBuffer,
        cfa::{BayerCfa, CfaColor},
        dng_opcode::{DngNoiseModel, apply_extracted_gain_maps_to_samples},
        grading::grade_scene_rec2020_plane_owned_with_noise_or_fallback,
        raw::{
            POST_WB_CLIP_CEILING, RAW_HIGHLIGHT_RECON_START, RawWhiteBalance,
            demosaic_bayer_u16_le_f32_with_recipe, demosaic_scene_linear_cfa_f32_for_recipe,
            finish_white_balanced_raw_rgb_with_noise, maybe_denoise_bayer_u16_le_cpu,
            neutral_highlight_blend,
        },
    },
    recipe::FilmRecipe,
};

fn compute_cfa_channel_bounds(
    blacklevels: [u16; CFA_CHANNELS],
    whitelevels: [u16; CFA_CHANNELS],
    samples: &[u16],
) -> [(f32, f32); CFA_CHANNELS] {
    let needs_max = whitelevels
        .iter()
        .zip(blacklevels.iter())
        .any(|(&w, &b)| w <= b);
    let max_sample = if needs_max {
        samples.iter().copied().max().unwrap_or(0)
    } else {
        0
    };
    std::array::from_fn(|c| {
        let black = f32::from(blacklevels[c]);
        let white = if whitelevels[c] > blacklevels[c] {
            f32::from(whitelevels[c])
        } else {
            f32::from(max_sample).max(black + 1.0)
        };
        (black, (white - black).max(1.0))
    })
}

// SAFETY-OF-CAST: Clamped [0.0, 1.0] * 65535.0 rounded f32 values fit in u16.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 65535.0] rounded f32 values fit in u16"
)]
fn reconstruct_uncalibrated_wb_quad_u16(
    cell: [CfaColor; CFA_CHANNELS],
    raw_quad: [f32; CFA_CHANNELS],
    wb_gains: [f32; 3],
) -> Option<[u16; CFA_CHANNELS]> {
    const U16_MAX_F32: f32 = 65535.0;
    let mut raw_r = 0.0_f32;
    let mut raw_g_max = 0.0_f32;
    let mut raw_b = 0.0_f32;
    for (slot_color, raw_val) in cell.into_iter().zip(raw_quad) {
        match slot_color {
            CfaColor::Red => raw_r = raw_val,
            CfaColor::Green => raw_g_max = raw_g_max.max(raw_val),
            CfaColor::Blue => raw_b = raw_val,
        }
    }
    let max_raw = raw_r.max(raw_g_max).max(raw_b);
    let max_wb = (raw_r * wb_gains[0])
        .max(raw_g_max * wb_gains[1])
        .max(raw_b * wb_gains[2]);
    if max_raw <= RAW_HIGHLIGHT_RECON_START && max_wb <= POST_WB_CLIP_CEILING {
        return None;
    }
    let blended = neutral_highlight_blend([raw_r, raw_g_max, raw_b], wb_gains);
    let peak = blended[0].max(blended[1]).max(blended[2]).max(1.0);
    let inv_peak = 1.0 / peak;
    let quantize = |v: f32| ((v * inv_peak).clamp(0.0, 1.0) * U16_MAX_F32).round() as u16;
    let r_u16 = quantize(blended[0]);
    let b_u16 = quantize(blended[2]);
    Some(std::array::from_fn(|i| match cell[i] {
        CfaColor::Red => r_u16,
        CfaColor::Blue => b_u16,
        CfaColor::Green => {
            let site_g = neutral_highlight_blend([raw_r, raw_quad[i], raw_b], wb_gains)[1];
            quantize(site_g)
        }
    }))
}

pub(super) fn calibrate_uncalibrated_wb_with_highlight_recon(
    ctx: &MosaicCalibContext<'_>,
    samples: &mut [u16],
) {
    let mut pre_wb = samples.to_vec();
    if !ctx.gain_maps.is_empty() {
        apply_extracted_gain_maps_to_samples(
            ctx.gain_maps,
            ctx.width,
            ctx.height,
            ctx.cfa,
            ctx.blacklevels,
            ctx.whitelevels,
            &mut pre_wb,
        );
    }
    calibrate_mosaic_samples_with_gain_maps(ctx, samples);
    let even_w = ctx.width & !1;
    let even_h = ctx.height & !1;
    if even_w == 0 || even_h == 0 {
        return;
    }
    let bounds = compute_cfa_channel_bounds(ctx.blacklevels, ctx.whitelevels, &pre_wb);
    let wb = ctx.calibration.white_balance;
    let wb_gains = [wb.gain(0), wb.gain(1), wb.gain(2)];
    let cell = ctx.cfa.cell();
    let norm_site = |slot_color: CfaColor, raw_u16: u16| -> f32 {
        let ch = usize::from(slot_color.dng_code());
        let (black, span) = bounds[ch];
        ((f32::from(raw_u16) - black) / span).clamp(0.0, 1.0)
    };
    for y in (0..even_h).step_by(2) {
        let r0 = y * ctx.width;
        let r1 = (y + 1) * ctx.width;
        for x in (0..even_w).step_by(2) {
            let raw_quad = [
                norm_site(cell[0], pre_wb[r0 + x]),
                norm_site(cell[1], pre_wb[r0 + x + 1]),
                norm_site(cell[2], pre_wb[r1 + x]),
                norm_site(cell[3], pre_wb[r1 + x + 1]),
            ];
            if let Some(quad_u16) = reconstruct_uncalibrated_wb_quad_u16(cell, raw_quad, wb_gains) {
                samples[r0 + x] = quad_u16[0];
                samples[r0 + x + 1] = quad_u16[1];
                samples[r1 + x] = quad_u16[2];
                samples[r1 + x + 1] = quad_u16[3];
            }
        }
    }
}

fn develop_scene_linear_mosaic_to_rgb(
    mosaic: &RawMosaic,
    sl: &Arc<SceneLinearRawPayload>,
    sanitized: &FilmRecipe,
    dng_noise: Option<DngNoiseModel>,
) -> Result<RgbBuffer, Box<dyn std::error::Error>> {
    let mut cam_rgb = demosaic_scene_linear_cfa_f32_for_recipe(
        &sl.cfa_f32,
        mosaic.size.width,
        mosaic.size.height,
        mosaic.cfa,
        sanitized,
        dng_noise,
    )?;
    SceneLinearRawPayload::apply_post_demosaic_opcodes_with_policy(
        sl,
        mosaic.size.width as usize,
        mosaic.size.height as usize,
        &mut cam_rgb,
        sanitized.lens_correction.is_auto(),
    );
    transform_camera_rgb_to_linear_rec2020_in_place_simd(
        &mut cam_rgb,
        &sl.calibration.cam_to_rec2020_d65,
        sl.calibration.baseline_exposure_gain,
    );
    dng_io::guard_out_of_locus_rec2020_in_place_simd(&mut cam_rgb);
    let post_vst_recipe = FilmRecipe {
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        ..sanitized.clone()
    };
    let scaled_noise =
        dng_noise.map(|nm| nm.with_linear_gain(sl.calibration.baseline_exposure_gain));
    let stock_id = sanitized.film_stock;
    let (pixels, _) = grade_scene_rec2020_plane_owned_with_noise_or_fallback(
        cam_rgb,
        mosaic.size.width,
        mosaic.size.height,
        &post_vst_recipe,
        None,
        stock_id,
        scaled_noise,
    );
    Ok(RgbBuffer {
        width: mosaic.size.width,
        height: mosaic.size.height,
        pixels,
    })
}

pub(crate) fn try_develop_dng_raw_to_rgb(
    raw_bytes: &[u8],
    white_balance: RawWhiteBalance,
    sanitized: &FilmRecipe,
) -> Option<Result<RgbBuffer, Box<dyn std::error::Error>>> {
    if let Some(linear_raw_res) =
        crate::capture::develop::try_decode_linear_raw_or_xtrans_dng(raw_bytes, sanitized)
    {
        let develop_lr = || -> Result<RgbBuffer, Box<dyn std::error::Error>> {
            let decoded = linear_raw_res?;
            let post_vst_recipe = FilmRecipe {
                denoise_luma: if decoded.vst_denoise_applied {
                    0.0
                } else {
                    sanitized.denoise_luma
                },
                denoise_chroma: if decoded.vst_denoise_applied {
                    0.0
                } else {
                    sanitized.denoise_chroma
                },
                chromatic_aberration_amount: if decoded.pre_ca_applied {
                    0.0
                } else {
                    sanitized.chromatic_aberration_amount
                },
                ..sanitized.clone()
            };
            let scaled_noise = decoded
                .dng_noise
                .map(|nm| nm.with_linear_gain(decoded.calibration.baseline_exposure_gain));
            let stock_id = sanitized.film_stock;
            let (pixels, _) = grade_scene_rec2020_plane_owned_with_noise_or_fallback(
                decoded.plane_rec2020,
                decoded.size.width,
                decoded.size.height,
                &post_vst_recipe,
                None,
                stock_id,
                scaled_noise,
            );
            Ok(RgbBuffer {
                width: decoded.size.width,
                height: decoded.size.height,
                pixels,
            })
        };
        return Some(develop_lr());
    }

    let Ok(mut mosaic) = decode_dng_mosaic(raw_bytes) else {
        return None;
    };
    let dng_noise = Some(resolve_dng_noise_model(raw_bytes, sanitized.iso));
    mosaic.dng_noise = dng_noise;

    let develop = || -> Result<RgbBuffer, Box<dyn std::error::Error>> {
        if let Some(ref sl) = mosaic.scene_linear {
            return develop_scene_linear_mosaic_to_rgb(&mosaic, sl, sanitized, dng_noise);
        }
        let mosaic_bytes = mosaic.as_le_bytes();
        let denoised = maybe_denoise_bayer_u16_le_cpu(
            &mosaic_bytes,
            mosaic.size.width,
            mosaic.size.height,
            sanitized,
            dng_noise,
        )?;
        let plane = demosaic_bayer_u16_le_f32_with_recipe(
            &denoised,
            mosaic.size.width,
            mosaic.size.height,
            mosaic.cfa,
            sanitized.black_level,
            sanitized.dpc_threshold,
            sanitized.gic_threshold,
        )?;
        let effective_wb = if white_balance.is_identity() {
            decode_raw_image(raw_bytes).map_or(RawWhiteBalance::IDENTITY, |img| {
                RawWhiteBalance::of_image(&img)
            })
        } else {
            white_balance
        };
        Ok(finish_white_balanced_raw_rgb_with_noise(
            plane,
            mosaic.size.width,
            mosaic.size.height,
            effective_wb,
            sanitized,
            dng_noise,
        ))
    };
    Some(develop())
}

pub(crate) fn merge_dng_burst_to_rggb_le_bytes(
    burst: &[&[u8]],
    width: u32,
    height: u32,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let frames = burst
        .iter()
        .map(|frame| decode_and_normalize_mosaic(frame))
        .collect::<Result<Vec<_>, CaptureError>>()?;
    let merged = merge_mosaics(frames)?;
    let expected = PixelSize { width, height };
    if merged.size != expected {
        return Err(CaptureError::new(
            CaptureErrorKind::DimensionMismatch,
            format!(
                "DNG burst is {:?}, caller expected {expected:?}",
                merged.size
            ),
        )
        .into());
    }
    if merged.cfa != BayerCfa::Rggb {
        return Err(CaptureError::new(
            CaptureErrorKind::UnsupportedCfa,
            format!(
                "{:?} DNG burst cannot be returned as RGGB bytes; use the CFA-aware negative path",
                merged.cfa
            ),
        )
        .into());
    }
    Ok(merged.to_le_bytes())
}
