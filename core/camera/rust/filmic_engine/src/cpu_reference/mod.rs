//! Deterministic CPU reference film-grading pipeline and preview overlays.
//!
//! Mirrors the GPU compute shader stages in `film_grade_image.tmpl.wgsl`: linear exposure, WB,
//! 4×4 color matrix, Sobotka `AgX` Inset/Outset tonemap, master S-curve, `C^1` per-channel curves,
//! OKLCH 8-band selective color, spherical Beer-Lambert Color Chrome dye absorption, saturation,
//! `OKLab` luminance-invariant print split-toning, vignette, tetrahedral 33³ 3D LUT interpolation,
//! and 3-layer optical-density film grain.

pub(crate) mod fast_transfer;
pub mod grain_emulsion;
pub mod oklch_science;
pub mod pregrade_optics;
pub mod rec2020_science;
pub mod spatial_denoise;
pub mod wavelet_denoise;

pub use pregrade_optics::CpuTileWindow;
pub use wavelet_denoise::{
    WaveletDenoiseConfig, WaveletDenoiseRecipeExt, WaveletDenoiseUniforms, WaveletScaleMode,
    capture_wavelet_scale_mode_for_recipe, cpu_denoise_vst_atrous, cpu_denoise_vst_atrous_in_place,
};

use crate::{
    color_science::{
        apply_narrowband_custom_filter_rec2020, apply_narrowband_sodium_notch_rec2020,
        apply_negative_scan_inversion_scalar_rgb, apply_spectral_emulsion_mode_pixel,
        bleach_bypass::BleachBypassMode,
        compress_out_of_gamut_rec2020,
        cross_processing::CrossProcessMode,
        evaluate_lut_in_space_cpu, iec_61966_2_1_eotf, iec_61966_2_1_oetf,
        infrared::InfraredMode,
        is_linear_working_rgb_out_of_gamut, is_post_matrix_linear_rgb_out_of_gamut,
        linear_rec2020_to_srgb, linear_srgb_to_rec2020,
        solarization::SolarizationMode,
        toning::{DarkroomToner, apply_chemical_darkroom_toner_cpu},
        zone_system::apply_hd_zone_curve_rgb,
    },
    constants::{
        LUMA_B, LUMA_G, LUMA_R, RGB_CHANNELS, SRGB_GAMMA_OFFSET, SRGB_GAMMA_SCALE, SRGB_INV_GAMMA,
        U8_MAX_F32,
    },
    cpu_reference::{
        oklch_science::{
            ChainedOklabPreSatParams, ChainedSplitToningParams, HslBandRefs,
            apply_chained_oklab_pre_sat_cpu, apply_oklab_split_toning_with_luts,
            apply_oklch_skin_protection_with_luts, apply_portrait_skin_fidelity_with_luts,
            oklab_chroma_fast,
        },
        rec2020_science::{
            apply_post_hd_darkroom_lane, apply_pre_hd_tone_curves_lane,
            apply_stage7_output_gamut_map_with_luts, finish_raw_display_to_master,
            grade_pixel_block_8_floats_with_guided, tonemap_rgb_for_working_space_cpu,
        },
    },
    cpu_reference_overlays::apply_preview_overlays_pixel_floats,
    cpu_reference_spatial::{
        CpuGrainParams, GrainRowCache, apply_cpu_film_grain_pixel_cached, luma_of, smoothstep,
    },
    presets::evaluate_master_curve_scalar,
    recipe::TonemapMode,
    tone_curves::{
        apply_ccd_highlight_knee_scalar, apply_highlight_gamut_compression_agx_rgb,
        compute_optical_vignette_cos4_gain_shaped_cpu,
    },
};
pub use crate::{
    cpu_reference_overlays::apply_preview_overlays_in_place,
    cpu_reference_spatial::{
        apply_spatial_clarity_halation_cas_cpu, grain_tonal_weight_reference, has_spatial_filters,
    },
};

mod context;
mod dispatch;
pub mod grade_f32;
mod scope_lut;
mod uniform_dispatch;
use context::{
    PixelGradeContext, TransferLutRefs, resolve_effective_raw_chroma_recipe,
    resolve_recipe_noise_a_and_iso,
};
pub use dispatch::{
    cpu_grade_display_rec2020_plane_owned_with_noise_reference,
    cpu_grade_float_plane_owned_reference, cpu_grade_float_plane_owned_with_noise_reference,
    cpu_grade_float_plane_reference, cpu_grade_float_plane_with_noise_reference,
    cpu_grade_rgb_floats, cpu_grade_rgb_into_reference, cpu_grade_rgb_reference,
    cpu_grade_rgb_scope_fast_into, cpu_grade_scene_rec2020_plane_owned_with_noise_reference,
    cpu_grade_scene_rec2020_plane_with_noise_reference,
};
pub(crate) use dispatch::{
    cpu_grade_float_window_into_reference, cpu_grade_rgb_window_into_reference,
    evaluate_preclip_gamut_mask_cpu,
};
pub use grade_f32::{
    cpu_grade_display_rec2020_plane_to_rgb_f32, cpu_grade_float_plane_to_rgb_f32,
    cpu_grade_rgb_to_rgb_f32, cpu_grade_scene_rec2020_floats,
    cpu_grade_scene_rec2020_plane_to_rgb_f32,
};
pub(crate) use scope_lut::try_grade_rgb_live_preview_lut_into;
pub use uniform_dispatch::{
    cpu_grade_float_plane_preview_with_uniforms_reference,
    cpu_grade_float_plane_with_uniforms_reference, cpu_grade_rgb_tiled_with_uniforms_reference,
    cpu_grade_rgb_with_uniforms_reference,
};

const SATURATION_EPSILON: f32 = 0.01;
const TONER_INTENSITY_EPSILON: f32 = 1.0e-4;
const EV_EPSILON: f32 = 0.01;
const SUBTRACTIVE_DENSITY_STRENGTH: f32 = 0.06;
const SUBTRACTIVE_MIN_ATTENUATION: f32 = 0.72;
const LIGHT_LEAK_RED: f32 = 0.98;
const LIGHT_LEAK_GREEN: f32 = 0.31;

const LOG_MODE_DECODE: i32 = 2;
const AWB_HIGHLIGHT_TAPER_MIN_START: f32 = 0.72;
const AWB_HIGHLIGHT_TAPER_MAX_START: f32 = 0.85;
const AWB_HIGHLIGHT_TAPER_STRENGTH: f32 = 0.85;
const SIMD_BLOCK_LANES: usize = 8;

#[inline]
fn iec_eotf_extended_channel(enc: f32, luts: TransferLutRefs) -> f32 {
    luts.srgb_eotf_f32(enc.max(0.0))
}

#[inline]
fn iec_eotf_signed_channel(enc: f32, luts: TransferLutRefs) -> f32 {
    if !enc.is_finite() {
        return enc;
    }
    if enc < 0.0 {
        -luts.srgb_eotf_f32(-enc)
    } else {
        luts.srgb_eotf_f32(enc)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum PreviewOverlayPass {
    #[default]
    Disabled,
    Enabled,
}

impl PreviewOverlayPass {
    #[inline]
    pub(super) const fn is_enabled(self) -> bool {
        matches!(self, Self::Enabled)
    }
}

#[inline]
fn eval_post_matrix_gamut_warning_cpu(base_rgb: [f32; 3], ctx: &PixelGradeContext<'_>) -> bool {
    let space = ctx.recipe.gamut_warning_space;
    if !ctx.preview_overlay_pass.is_enabled() || !space.is_active() {
        return false;
    }
    if !base_rgb.iter().all(|v| v.is_finite()) {
        return true;
    }
    let luts = ctx.transfer_luts;
    let is_display_encoded =
        !ctx.is_raw && ctx.recipe.log_mode != crate::recipe::SensorLogMode::AcesCct;
    let ev_active = ctx.ev_stops.abs() > EV_EPSILON;
    let exposure_raw = if is_display_encoded && ev_active {
        base_rgb.map(|ch| {
            iec_oetf_extended_channel(iec_eotf_extended_channel(ch, luts) * ctx.ev_gain, luts)
        })
    } else {
        base_rgb
    };
    let exposure_base = apply_narrowband_spectral_stage_cpu(exposure_raw, ctx, is_display_encoded);
    let linear_ev_mul = if !is_display_encoded && ev_active {
        ctx.ev_gain
    } else {
        1.0
    };
    let awb = ctx.awb;
    let eff_awb = if ctx.working_space.is_cat16_wb_fused() {
        [1.0, 1.0, 1.0]
    } else {
        let min_in = exposure_base[0].min(exposure_base[1]).min(exposure_base[2]);
        let max_in = exposure_base[0].max(exposure_base[1]).max(exposure_base[2]);
        let hi_t = smoothstep(AWB_HIGHLIGHT_TAPER_MIN_START, 1.0, min_in)
            * smoothstep(AWB_HIGHLIGHT_TAPER_MAX_START, 1.0, max_in)
            * AWB_HIGHLIGHT_TAPER_STRENGTH;
        let awb_luma = LUMA_R * awb[0] + LUMA_G * awb[1] + LUMA_B * awb[2];
        [
            awb[0] + (awb_luma - awb[0]) * hi_t,
            awb[1] + (awb_luma - awb[1]) * hi_t,
            awb[2] + (awb_luma - awb[2]) * hi_t,
        ]
    };
    let red_in = exposure_base[0] * linear_ev_mul * eff_awb[0];
    let green_in = exposure_base[1] * linear_ev_mul * eff_awb[1];
    let blue_in = exposure_base[2] * linear_ev_mul * eff_awb[2];
    let cm = &ctx.cm;
    let mat_c = if ctx.recipe.mono_contrast_filter == crate::recipe::MonoContrastFilter::None {
        [
            cm[0] * red_in + cm[1] * green_in + cm[2] * blue_in + cm[3],
            cm[4] * red_in + cm[5] * green_in + cm[6] * blue_in + cm[7],
            cm[8] * red_in + cm[9] * green_in + cm[10] * blue_in + cm[11],
        ]
    } else {
        let [wr, wg, wb] = ctx
            .recipe
            .mono_contrast_filter
            .channel_weights_for_space(ctx.is_raw || ctx.working_space.is_rec2020());
        let mono_luma = (wr * red_in + wg * green_in + wb * blue_in).max(0.0);
        [mono_luma, mono_luma, mono_luma]
    };
    if !mat_c.iter().all(|v| v.is_finite()) {
        return true;
    }
    let lin = if is_display_encoded {
        mat_c.map(|ch| iec_eotf_signed_channel(ch, luts))
    } else {
        mat_c
    };
    is_post_matrix_linear_rgb_out_of_gamut(lin, ctx.working_space.is_rec2020(), ctx.is_raw, space)
}

#[inline]
fn iec_oetf_extended_channel(lin: f32, luts: TransferLutRefs) -> f32 {
    let x = lin.max(0.0);
    if x <= 1.0 {
        luts.srgb_oetf_unit_f32(x)
    } else {
        SRGB_GAMMA_SCALE * x.powf(SRGB_INV_GAMMA) - SRGB_GAMMA_OFFSET
    }
}

#[inline]
fn apply_narrowband_spectral_stage_cpu(
    color_in: [f32; 3],
    ctx: &PixelGradeContext<'_>,
    is_display_encoded: bool,
) -> [f32; 3] {
    if ctx.sodium_notch_strength.is_none() && ctx.custom_narrowband.is_none() {
        return color_in;
    }
    let luts = ctx.transfer_luts;
    let lin = if is_display_encoded {
        color_in.map(|ch| iec_eotf_extended_channel(ch, luts))
    } else {
        color_in
    };
    let is_rec2020 = ctx.working_space.is_rec2020();
    let r2020 = if is_rec2020 {
        lin
    } else {
        linear_srgb_to_rec2020(lin)
    };
    let filtered = if let Some(ref nb) = ctx.custom_narrowband {
        apply_narrowband_custom_filter_rec2020(r2020, nb)
    } else if let Some(strength) = ctx.sodium_notch_strength {
        apply_narrowband_sodium_notch_rec2020(r2020, strength)
    } else {
        r2020
    };
    let out_lin = if is_rec2020 {
        filtered
    } else {
        linear_rec2020_to_srgb(filtered).map(|c| c.max(0.0))
    };
    if is_display_encoded {
        out_lin.map(|ch| iec_oetf_extended_channel(ch, luts))
    } else {
        out_lin
    }
}

fn apply_linear_and_matrix_cpu(
    base_rgb: [f32; 3],
    ctx: &PixelGradeContext<'_>,
    is_display_encoded: bool,
) -> [f32; 3] {
    let luts = ctx.transfer_luts;
    let ev_active = ctx.ev_stops.abs() > EV_EPSILON;
    let exposure_raw = if is_display_encoded && ev_active {
        base_rgb.map(|ch| {
            iec_oetf_extended_channel(iec_eotf_extended_channel(ch, luts) * ctx.ev_gain, luts)
        })
    } else {
        base_rgb
    };
    let exposure_base = apply_narrowband_spectral_stage_cpu(exposure_raw, ctx, is_display_encoded);
    let linear_ev_mul = if !is_display_encoded && ev_active {
        ctx.ev_gain
    } else {
        1.0
    };
    let awb = ctx.awb;
    let cm = &ctx.cm;
    let recipe = ctx.recipe;
    let working_space = ctx.working_space;
    let eff_awb = if working_space.is_cat16_wb_fused() {
        [1.0, 1.0, 1.0]
    } else {
        let min_in = exposure_base[0].min(exposure_base[1]).min(exposure_base[2]);
        let max_in = exposure_base[0].max(exposure_base[1]).max(exposure_base[2]);
        let hi_t = smoothstep(AWB_HIGHLIGHT_TAPER_MIN_START, 1.0, min_in)
            * smoothstep(AWB_HIGHLIGHT_TAPER_MAX_START, 1.0, max_in)
            * AWB_HIGHLIGHT_TAPER_STRENGTH;
        let awb_luma = LUMA_R * awb[0] + LUMA_G * awb[1] + LUMA_B * awb[2];
        [
            awb[0] + (awb_luma - awb[0]) * hi_t,
            awb[1] + (awb_luma - awb[1]) * hi_t,
            awb[2] + (awb_luma - awb[2]) * hi_t,
        ]
    };
    let red_in = exposure_base[0] * linear_ev_mul * eff_awb[0];
    let green_in = exposure_base[1] * linear_ev_mul * eff_awb[1];
    let blue_in = exposure_base[2] * linear_ev_mul * eff_awb[2];
    let is_rec2020_mono = ctx.is_raw || working_space.is_rec2020();
    if recipe.mono_contrast_filter == crate::recipe::MonoContrastFilter::None {
        let raw_mapped = [
            cm[0] * red_in + cm[1] * green_in + cm[2] * blue_in + cm[3],
            cm[4] * red_in + cm[5] * green_in + cm[6] * blue_in + cm[7],
            cm[8] * red_in + cm[9] * green_in + cm[10] * blue_in + cm[11],
        ];
        let mapped = if working_space.is_rec2020() {
            compress_out_of_gamut_rec2020(raw_mapped)
        } else {
            raw_mapped.map(|v| v.max(0.0))
        };
        if recipe.monochrome_mode() {
            let [wr, wg, wb] =
                crate::recipe::MonoContrastFilter::None.channel_weights_for_space(is_rec2020_mono);
            let mono_luma = (wr * mapped[0] + wg * mapped[1] + wb * mapped[2]).max(0.0);
            [mono_luma, mono_luma, mono_luma]
        } else {
            mapped
        }
    } else {
        let [wr, wg, wb] = recipe
            .mono_contrast_filter
            .channel_weights_for_space(is_rec2020_mono);
        let mono_luma = (wr * red_in + wg * green_in + wb * blue_in).max(0.0);
        [mono_luma, mono_luma, mono_luma]
    }
}

fn evaluate_master_rgb_cpu(
    base_rgb: [f32; 3],
    uv: (f32, f32),
    ctx: &PixelGradeContext<'_>,
) -> ([f32; 3], [f32; 3]) {
    let recipe = ctx.recipe;
    let is_display_encoded =
        !ctx.is_raw && recipe.log_mode != crate::recipe::SensorLogMode::AcesCct;
    let mut mapped = apply_linear_and_matrix_cpu(base_rgb, ctx, is_display_encoded);
    let luts = ctx.transfer_luts;
    if recipe.vignette_amount > 0.0 {
        let vig_lin = compute_optical_vignette_cos4_gain_shaped_cpu(
            [uv.0, uv.1],
            ctx.full_aspect_ratio,
            recipe.vignette_amount,
            recipe.vignette_midpoint,
            recipe.vignette_feather,
        );
        mapped = if is_display_encoded {
            mapped.map(|ch| {
                iec_oetf_extended_channel(iec_eotf_extended_channel(ch, luts) * vig_lin, luts)
            })
        } else {
            mapped.map(|ch| ch * vig_lin)
        };
    }
    let use_spectral_cascade = ctx.spectral_emulsion_mode.is_analytical_cascade();
    let (master, skin_ref) = if ctx.is_raw {
        let display = if use_spectral_cascade {
            apply_spectral_emulsion_mode_pixel(
                mapped,
                ctx.spectral_emulsion_mode,
                &ctx.enlarger_config,
            )
            .map(iec_61966_2_1_oetf)
        } else {
            tonemap_rgb_for_working_space_cpu(
                mapped,
                recipe.tonemap_mode.code(),
                ctx.sensitometry.agx_inset_strength,
                ctx.working_space,
            )
        };
        (
            finish_raw_display_to_master(display, recipe),
            display.map(|c| c.clamp(0.0, 1.0)),
        )
    } else {
        let crgb = if use_spectral_cascade {
            let scene_est = if is_display_encoded {
                mapped.map(|ch| iec_eotf_extended_channel(ch, luts))
            } else {
                mapped
            };
            apply_spectral_emulsion_mode_pixel(
                scene_est,
                ctx.spectral_emulsion_mode,
                &ctx.enlarger_config,
            )
            .map(iec_61966_2_1_oetf)
        } else if recipe.tonemap_mode == TonemapMode::AgX {
            apply_highlight_gamut_compression_agx_rgb(mapped, ctx.sensitometry.agx_inset_strength)
        } else {
            tonemap_rgb_for_working_space_cpu(
                mapped,
                recipe.tonemap_mode.code(),
                ctx.sensitometry.agx_inset_strength,
                ctx.working_space,
            )
        };
        (
            crgb.map(|ch| evaluate_master_curve_scalar(ch, recipe)),
            crgb.map(|ch| ch.clamp(0.0, 1.0)),
        )
    };
    let master = if ctx.sensitometry.sensor_model.is_compact_ccd() {
        master.map(apply_ccd_highlight_knee_scalar)
    } else {
        master
    };
    (master, skin_ref)
}

const U8_TO_NORM_F32: [f32; 256] = {
    let mut table = [0.0f32; 256];
    let mut i: u8 = 0;
    loop {
        table[i as usize] = (i as f32) / U8_MAX_F32;
        if i == u8::MAX {
            break;
        }
        i += 1;
    }
    table
};

#[inline]
fn decode_rgb_px(px_rgb: [u8; RGB_CHANNELS], decode_log: bool) -> [f32; 3] {
    let c = [
        U8_TO_NORM_F32[usize::from(px_rgb[0])],
        U8_TO_NORM_F32[usize::from(px_rgb[1])],
        U8_TO_NORM_F32[usize::from(px_rgb[2])],
    ];
    if decode_log {
        c.map(|v| (2.0_f32.powf(v) - 1.0).max(0.0))
    } else {
        c
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) const MIN_CPU_PARALLEL_PIXELS: usize = 65_536;

fn decode_base_plane_cpu(
    rgb_bytes: &[u8],
    pixel_count: usize,
    is_raw: bool,
    log_mode: i32,
) -> Vec<[f32; 3]> {
    let decode_log = !is_raw && log_mode == LOG_MODE_DECODE;
    let rgb_chunks = &rgb_bytes.as_chunks::<{ RGB_CHANNELS }>().0[..pixel_count];
    #[cfg(not(target_arch = "wasm32"))]
    if pixel_count >= MIN_CPU_PARALLEL_PIXELS {
        use rayon::prelude::*;
        return rgb_chunks
            .par_iter()
            .map(|&px| decode_rgb_px(px, decode_log))
            .collect();
    }
    rgb_chunks
        .iter()
        .map(|&px| decode_rgb_px(px, decode_log))
        .collect()
}

#[inline]
fn apply_tone_and_curves_stage(master_rgb: [f32; 3], ctx: &PixelGradeContext<'_>) -> [f32; 3] {
    let recipe = ctx.recipe;
    let mut rgb = apply_pre_hd_tone_curves_lane(master_rgb, ctx);
    if ctx.has_hd_zone_curve {
        rgb = apply_hd_zone_curve_rgb(
            rgb,
            recipe.hd_gamma,
            recipe.hd_toe,
            recipe.hd_shoulder,
            recipe.curves_midpoint,
        );
    }
    if let Some(ref lut) = ctx.color_curves_lut {
        rgb = lut.apply_tone_curves_rgb(rgb);
    }
    apply_post_hd_darkroom_lane(rgb, ctx)
}

#[inline]
fn apply_saturation_stage_cpu(color: [f32; 3], ctx: &PixelGradeContext<'_>) -> [f32; 3] {
    let recipe = ctx.recipe;
    let is_rec2020 = ctx.working_space.is_rec2020();
    let pre_sat = color.map(|v| v.clamp(0.0, 1.0));
    if recipe.saturation <= SATURATION_EPSILON {
        let [wr, wg, wb] = recipe
            .mono_contrast_filter
            .channel_weights_for_space(is_rec2020);
        let luma = (wr * pre_sat[0] + wg * pre_sat[1] + wb * pre_sat[2]).clamp(0.0, 1.0);
        return [luma, luma, luma];
    }
    if recipe.saturation > 1.0 + SATURATION_EPSILON {
        let luts = ctx.transfer_luts;
        let lab_raw = oklch_science::working_color_to_oklab_with_luts(pre_sat, is_rec2020, luts);
        let c_before = oklab_chroma_fast(lab_raw[1], lab_raw[2]);
        let c_scale = 1.0 + (recipe.saturation - 1.0) * 0.88;
        let l_hk = oklch_science::oklch_hk_compensate_lightness_with_luts(
            lab_raw[0],
            c_before,
            c_before * c_scale,
            luts,
        );
        let [mut red, mut green, mut blue] =
            oklch_science::gamut_safe_oklab_to_working_rgb_with_luts(
                [l_hk, lab_raw[1] * c_scale, lab_raw[2] * c_scale],
                is_rec2020,
                ctx.output_space,
                luts,
            );
        let max_c = red.max(green).max(blue);
        let min_c = red.min(green).min(blue);
        let chroma = max_c - min_c;
        let boost = recipe.saturation - 1.0;
        let density = (1.0 - SUBTRACTIVE_DENSITY_STRENGTH * chroma * chroma * boost)
            .clamp(SUBTRACTIVE_MIN_ATTENUATION, 1.0);
        red *= density;
        green *= density;
        blue *= density;
        return apply_oklch_skin_protection_with_luts(
            pre_sat,
            [red, green, blue],
            recipe.saturation,
            is_rec2020,
            ctx.output_space,
            luts,
        );
    }
    let [wr, wg, wb] = recipe
        .mono_contrast_filter
        .channel_weights_for_space(is_rec2020);
    let luma = wr * pre_sat[0] + wg * pre_sat[1] + wb * pre_sat[2];
    [
        (luma + (pre_sat[0] - luma) * recipe.saturation).clamp(0.0, 1.0),
        (luma + (pre_sat[1] - luma) * recipe.saturation).clamp(0.0, 1.0),
        (luma + (pre_sat[2] - luma) * recipe.saturation).clamp(0.0, 1.0),
    ]
}

#[inline]
fn apply_chained_oklab_grading_stage(
    rgb: [f32; 3],
    guided_oklab_model: Option<crate::color_science::GuidedOklabLinearModel>,
    ctx: &PixelGradeContext<'_>,
) -> [f32; 3] {
    let recipe = ctx.recipe;
    let is_rec2020 = ctx.working_space.is_rec2020();
    let has_sat = (recipe.saturation - 1.0).abs() > SATURATION_EPSILON;
    let has_toner = ctx.darkroom_toner != DarkroomToner::None
        && recipe.toner_intensity > TONER_INTENSITY_EPSILON;
    let has_split = recipe.split_shadow_saturation > 0.0 || recipe.split_highlight_saturation > 0.0;
    let chain_split = has_split && !has_sat && !has_toner;
    let split_params = (
        recipe.split_shadow_saturation,
        recipe.split_highlight_saturation,
        recipe.split_balance,
    );

    let mut color = apply_chained_oklab_pre_sat_cpu(
        rgb,
        &ChainedOklabPreSatParams {
            hsl_bands: ctx.has_hsl_adjustments.then_some(HslBandRefs {
                sat: &ctx.sat_bands,
                lum: &ctx.lum_bands,
                hue: &ctx.hue_shift_bands_deg,
            }),
            color_curves_lut: ctx.color_curves_lut.as_ref(),
            guided_oklab_model,
            guided_oklab_strength: ctx.guided_oklab_chroma_smooth,
            cc_strength: ctx.sensitometry.color_chrome_strength,
            cc_blue: ctx.sensitometry.color_chrome_blue,
            chained_split: chain_split.then_some(ChainedSplitToningParams {
                shadow_saturation: recipe.split_shadow_saturation,
                highlight_saturation: recipe.split_highlight_saturation,
                balance: recipe.split_balance,
                shadow_dir: ctx.shadow_oklab_dir,
                highlight_dir: ctx.highlight_oklab_dir,
            }),
            working_is_rec2020: is_rec2020,
            output_space: ctx.output_space,
            luts: ctx.transfer_luts,
        },
    );
    if has_sat {
        color = apply_saturation_stage_cpu(color, ctx);
    }
    if has_toner {
        color = apply_chemical_darkroom_toner_cpu(
            color,
            ctx.darkroom_toner,
            recipe.toner_intensity,
            recipe.toner_balance,
        );
    }
    if has_split && !chain_split {
        color = apply_oklab_split_toning_with_luts(
            color,
            split_params,
            ctx.shadow_oklab_dir,
            ctx.highlight_oklab_dir,
            is_rec2020,
            ctx.output_space,
            ctx.transfer_luts,
        );
    }
    color
}

#[inline]
fn should_apply_portrait_skin_fidelity(ctx: &PixelGradeContext<'_>) -> bool {
    let r = ctx.recipe;
    !(r.saturation <= SATURATION_EPSILON
        || r.mono_contrast_filter != crate::recipe::MonoContrastFilter::None
        || ctx.infrared_mode != InfraredMode::None
        || matches!(
            ctx.cross_process_mode,
            CrossProcessMode::E6InC41 | CrossProcessMode::C41InE6
        )
        || ctx.solarization_mode != SolarizationMode::None
        || (ctx.darkroom_toner != DarkroomToner::None && r.toner_intensity > 1.0e-4)
        || (ctx.bleach_bypass_mode != BleachBypassMode::None && r.bleach_bypass_intensity > 1.0e-4))
}

#[inline]
fn apply_optical_effects_stage_floats(
    (rgb, skin_ref_rgb, post_matrix_oob): ([f32; 3], [f32; 3], bool),
    coords: (usize, usize),
    uv: (f32, f32),
    ctx: &PixelGradeContext<'_>,
    grain_cache: &mut GrainRowCache,
) -> [f32; 3] {
    let (px, py) = coords;
    let (u_coord, v_coord) = uv;
    let recipe = ctx.recipe;
    let is_rec2020 = ctx.working_space.is_rec2020();

    let [mut red, mut green, mut blue] = rgb;

    if recipe.light_leak_intensity > 0.0 {
        let one_minus_u = (1.0 - u_coord).max(0.0);
        let leak = one_minus_u * one_minus_u * recipe.light_leak_intensity;
        red = (red + LIGHT_LEAK_RED * leak).clamp(0.0, 1.0);
        green = (green + LIGHT_LEAK_GREEN * leak).clamp(0.0, 1.0);
    }

    if let Some(lut_data) = ctx.lut_slice {
        [red, green, blue] = evaluate_lut_in_space_cpu(
            [red, green, blue],
            is_rec2020,
            lut_data,
            ctx.lut_dim,
            ctx.lut_space,
            ctx.lut_interp,
        );
    }

    let luts = ctx.transfer_luts;
    if recipe.light_leak_intensity <= 1.0e-4 && should_apply_portrait_skin_fidelity(ctx) {
        [red, green, blue] = apply_portrait_skin_fidelity_with_luts(
            skin_ref_rgb,
            [red, green, blue],
            recipe.saturation,
            &ctx.hue_shift_bands_deg,
            is_rec2020,
            ctx.output_space,
            luts,
        );
    }

    let out_of_gamut = ctx.preview_overlay_pass.is_enabled()
        && recipe.gamut_warning_space.is_active()
        && (post_matrix_oob
            || is_linear_working_rgb_out_of_gamut(
                [red, green, blue].map(|ch| iec_eotf_signed_channel(ch, luts)),
                is_rec2020,
                recipe.gamut_warning_space,
            ));

    [red, green, blue] = apply_stage7_output_gamut_map_with_luts(
        [red, green, blue],
        ctx.working_space,
        ctx.output_space,
        luts,
    );
    let pre_grain_rgb = [red, green, blue];
    let global_coords = (
        px.saturating_add(ctx.tile_offset.0),
        py.saturating_add(ctx.tile_offset.1),
    );

    if ctx.eff_grain_amount > 0.0 {
        let grain_params = CpuGrainParams {
            max_dim: ctx.grain_max_dim,
            amount: ctx.eff_grain_amount,
            roughness: ctx.eff_grain_roughness,
            color_correlation: ctx.eff_grain_corr,
            time_sec: recipe.effective_grain_seed(),
            gauge_mm: ctx.grain_gauge_mm,
            seed_u32_override: ctx.grain_seed_override,
            sensor_model: ctx.sensitometry.sensor_model,
        };
        [red, green, blue] = apply_cpu_film_grain_pixel_cached(
            [red, green, blue],
            global_coords,
            grain_params,
            grain_cache,
        );
    }

    let mask_atten = crate::optics::evaluate_framing_mask_cpu(
        [u_coord, v_coord],
        ctx.full_aspect_ratio,
        ctx.framing_mask,
        ctx.framing_mask_opacity,
    );
    let mut out = [
        (red * mask_atten).clamp(0.0, 1.0),
        (green * mask_atten).clamp(0.0, 1.0),
        (blue * mask_atten).clamp(0.0, 1.0),
    ];
    if ctx.preview_overlay_pass.is_enabled() {
        let pre_grain_masked = pre_grain_rgb.map(|c| (c * mask_atten).clamp(0.0, 1.0));
        out = apply_preview_overlays_pixel_floats(
            out,
            pre_grain_masked,
            coords,
            global_coords,
            out_of_gamut && mask_atten >= 0.5,
            ctx.is_raw || is_rec2020,
            recipe,
        );
    }
    out
}

#[inline]
fn grade_pixel_rgb_floats_with_guided(
    spatial_rgb_in: [f32; 3],
    guided_model: Option<crate::color_science::GuidedOklabLinearModel>,
    coords: (usize, usize),
    uv: (f32, f32),
    ctx: &PixelGradeContext<'_>,
    grain_cache: &mut GrainRowCache,
) -> [f32; 3] {
    let recipe = ctx.recipe;
    let spatial_rgb = if ctx.neg_scan.enabled {
        if ctx.is_raw {
            apply_negative_scan_inversion_scalar_rgb(spatial_rgb_in, &ctx.neg_scan)
        } else {
            let lin = spatial_rgb_in.map(iec_61966_2_1_eotf);
            apply_negative_scan_inversion_scalar_rgb(lin, &ctx.neg_scan)
                .map(|c| iec_61966_2_1_oetf(c.clamp(0.0, 1.0)))
        }
    } else {
        spatial_rgb_in
    };

    if recipe.log_mode == crate::recipe::SensorLogMode::FilmicLog2 {
        let linear_for_log = if ctx.is_raw {
            apply_linear_and_matrix_cpu(spatial_rgb, ctx, false)
        } else {
            spatial_rgb
        };
        return linear_for_log.map(|c| (c.max(0.0) + 1.0).log2().clamp(0.0, 1.0));
    }

    let post_matrix_oob = eval_post_matrix_gamut_warning_cpu(spatial_rgb, ctx);
    let (master_rgb, skin_ref_rgb) = evaluate_master_rgb_cpu(spatial_rgb, uv, ctx);
    let curved_rgb = apply_tone_and_curves_stage(master_rgb, ctx);
    let graded_rgb = apply_chained_oklab_grading_stage(curved_rgb, guided_model, ctx);
    apply_optical_effects_stage_floats(
        (graded_rgb, skin_ref_rgb, post_matrix_oob),
        coords,
        uv,
        ctx,
        grain_cache,
    )
}

#[cfg(test)]
mod tests;
