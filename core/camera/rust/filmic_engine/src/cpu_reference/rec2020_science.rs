//! CPU reference wide-gamut `Rec.2020` `AgX` tonemap, residual-preserving 3D LUT sampler,
//! and `Kirk 2019 CIE 2006 LMS Yrg` output gamut-mapping helpers mirroring
//! `src/shaders/include/gamut_map_yrg.tmpl.wgsl` and `src/shaders/film_grade_image.tmpl.wgsl`.

use wide::f32x8;

use super::{
    GrainRowCache, PixelGradeContext, apply_chained_oklab_grading_stage,
    apply_linear_and_matrix_cpu, apply_optical_effects_stage_floats, context::TransferLutRefs,
    eval_post_matrix_gamut_warning_cpu, grade_pixel_rgb_floats_with_guided,
    iec_eotf_extended_channel, iec_oetf_extended_channel,
};
use crate::{
    color_science::{
        OutputColorSpace, SpectralEmulsionMode, SpectralEnlargerConfig,
        apply_negative_scan_inversion_scalar_rgb, apply_spectral_emulsion_cascade_block_simd,
        bleach_bypass::{BleachBypassMode, apply_bleach_bypass_cpu},
        cross_processing::{CrossProcessMode, apply_cross_process_cpu},
        evaluate_spectral_emulsion_cascade_cached_rec2020, gamut_map_linear_rec2020_yrg,
        iec_61966_2_1_eotf, iec_61966_2_1_oetf,
        infrared::{InfraredMode, apply_infrared_emulsion_cpu},
        linear_srgb_to_rec2020,
        solarization::{SolarizationMode, apply_sabattier_rgb},
    },
    constants::{CONTRAST_EPSILON, REC2020_LUMA_B, REC2020_LUMA_G, REC2020_LUMA_R, RGB_CHANNELS},
    cpu_reference::fast_transfer::{
        fast_agx_default_curved_and_work_lin_f32, fast_srgb_oetf_unit_f32,
    },
    presets::{evaluate_channel_curve_scalar, evaluate_master_curve_scalar},
    recipe::{FilmRecipe, SensorLogMode, TonemapMode},
    tone_curves::{
        AGX_REC2020_INSET_MATRIX, AGX_REC2020_OUTSET_MATRIX, SigmoidCurveParams,
        aces_tonemap_scalar, agx_tonemap_simd, agx_tonemap_with_inset_rgb,
        apply_ccd_highlight_knee_scalar, apply_contrast_pivot_scalar,
        apply_hd_zone_curve_block_simd, apply_hdr_contrast_scalar,
        apply_highlight_gamut_compression_agx_rgb, apply_s_curve_scalar,
        compute_optical_vignette_cos4_gain_shaped_cpu, reinhard_tonemap_rgb,
        reinhard_tonemap_with_luma_rgb, rescue_opponent_negative_luma_rgb, sigmoid_tonemap_rgb,
        sigmoid_tonemap_with_luma_rgb, smoothstep_scalar,
    },
};

const SIMD_LANES: usize = 8;
const AGX_REC2020_PEAK_EPS: f32 = 1.0e-7;
const AGX_REC2020_INSET_SCALE: f32 = 0.5;
const AGX_REC2020_ATTEN_STRENGTH: f32 = 0.55;
const AGX_REC2020_ATTEN_LO: f32 = 0.62;
const AGX_REC2020_ATTEN_HI: f32 = 0.96;
const AGX_REC2020_HI_ROLLOFF_LO: f32 = 0.35;
const AGX_REC2020_HI_ROLLOFF_HI: f32 = 2.20;
const AGX_REC2020_RATIO_BLEND: f32 = 0.55;
const AGX_REC2020_WORK_GAMMA: f32 = 2.2;
const AGX_REC2020_MIN_LOG_INPUT: f32 = 1.0e-12;

/// Working-space domain of the input plane fed into the grading pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkingSpaceMode {
    /// Legacy sRGB input (`0.0`).
    #[default]
    LegacySrgb,
    /// Unbounded scene-linear `ITU-R BT.2020 (D65)` (`1.0`, calibrated camera RAW / `LinearRaw`).
    SceneLinearRec2020,
    /// Wide-gamut display-referred `ITU-R BT.2020 (D65)` (`2.0`, imported `Display P3` photos).
    DisplayRec2020,
}

impl WorkingSpaceMode {
    /// Returns `true` when the active working space is wide-gamut `Rec.2020 (D65)`.
    #[inline]
    #[must_use]
    pub const fn is_rec2020(self) -> bool {
        matches!(self, Self::SceneLinearRec2020 | Self::DisplayRec2020)
    }

    /// Returns `true` when host-fused CIE `CAT16` white-balance adaptation is active.
    #[inline]
    #[must_use]
    pub const fn is_cat16_wb_fused(self) -> bool {
        matches!(self, Self::SceneLinearRec2020)
    }
}

#[inline]
fn mat3_mul_rgb(m: &[[f32; 3]; 3], c: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
    [
        m[0][0] * c[0] + m[0][1] * c[1] + m[0][2] * c[2],
        m[1][0] * c[0] + m[1][1] * c[1] + m[1][2] * c[2],
        m[2][0] * c[0] + m[2][1] * c[1] + m[2][2] * c[2],
    ]
}

#[inline]
fn mat3_mul_simd_rgb(
    mat: &[[f32; 3]; 3],
    red: f32x8,
    green: f32x8,
    blue: f32x8,
) -> (f32x8, f32x8, f32x8) {
    let out_r = f32x8::splat(mat[0][0]) * red
        + f32x8::splat(mat[0][1]) * green
        + f32x8::splat(mat[0][2]) * blue;
    let out_g = f32x8::splat(mat[1][0]) * red
        + f32x8::splat(mat[1][1]) * green
        + f32x8::splat(mat[1][2]) * blue;
    let out_b = f32x8::splat(mat[2][0]) * red
        + f32x8::splat(mat[2][1]) * green
        + f32x8::splat(mat[2][2]) * blue;
    (out_r, out_g, out_b)
}

#[inline]
fn smoothstep_simd(edge0: f32, edge1: f32, val: f32x8) -> f32x8 {
    let inv_span = f32x8::splat(1.0 / (edge1 - edge0));
    let frac = ((val - f32x8::splat(edge0)) * inv_span)
        .max(f32x8::ZERO)
        .min(f32x8::ONE);
    frac * frac * (f32x8::splat(3.0) - f32x8::splat(2.0) * frac)
}

/// CPU twin of `agx_tonemap_rec2020` in `src/shaders/include/gamut_map_yrg.tmpl.wgsl`.
#[inline]
#[must_use]
pub fn agx_tonemap_rec2020_cpu(
    val_in: [f32; RGB_CHANNELS],
    inset_strength: f32,
) -> [f32; RGB_CHANNELS] {
    let pos =
        rescue_opponent_negative_luma_rgb(val_in, [REC2020_LUMA_R, REC2020_LUMA_G, REC2020_LUMA_B]);
    let peak = pos[0].max(pos[1]).max(pos[2]);
    if peak <= AGX_REC2020_PEAK_EPS {
        return [0.0, 0.0, 0.0];
    }
    let s = inset_strength.clamp(0.0, 1.0) * AGX_REC2020_INSET_SCALE;
    let inset = mat3_mul_rgb(&AGX_REC2020_INSET_MATRIX, pos);
    let c_in: [f32; RGB_CHANNELS] = std::array::from_fn(|i| pos[i] + (inset[i] - pos[i]) * s);
    let pairs = c_in.map(fast_agx_default_curved_and_work_lin_f32);
    let curved = [pairs[0].0, pairs[1].0, pairs[2].0];
    let lin_d = [pairs[0].1, pairs[1].1, pairs[2].1];
    let peak_d = curved[0].max(curved[1]).max(curved[2]);
    let atten = 1.0
        - AGX_REC2020_ATTEN_STRENGTH
            * smoothstep_scalar(AGX_REC2020_ATTEN_LO, AGX_REC2020_ATTEN_HI, peak_d);
    let outset = mat3_mul_rgb(&AGX_REC2020_OUTSET_MATRIX, lin_d);
    let out_w = s * atten;
    let out_lin: [f32; RGB_CHANNELS] =
        std::array::from_fn(|i| (lin_d[i] + (outset[i] - lin_d[i]) * out_w).max(0.0));

    // Peak-norm chroma ratio preserves exact D65 achromatic invariance (`peak == y_in` on neutrals)
    // and midtone RGB ratios while keeping `max(ratio_lin) == peak_lin_d <= 1.0`, eliminating the
    // bright-blue highlight fold-back where `y_d / y_in` overshot `1.0` before `hi_rolloff`.
    let (_, peak_lin_d) = fast_agx_default_curved_and_work_lin_f32(peak);
    let ratio_scale = peak_lin_d / peak.max(AGX_REC2020_PEAK_EPS);
    let ratio_lin = pos.map(|v| v * ratio_scale);
    let hi_rolloff = smoothstep_scalar(AGX_REC2020_HI_ROLLOFF_LO, AGX_REC2020_HI_ROLLOFF_HI, peak);
    let mut blended_lin: [f32; RGB_CHANNELS] = std::array::from_fn(|i| {
        let mid = out_lin[i] + (ratio_lin[i] - out_lin[i]) * AGX_REC2020_RATIO_BLEND;
        mid + (out_lin[i] - mid) * hi_rolloff
    });
    let max_b = blended_lin[0].max(blended_lin[1]).max(blended_lin[2]);
    if max_b > 1.0 {
        let yb = (REC2020_LUMA_R * blended_lin[0]
            + REC2020_LUMA_G * blended_lin[1]
            + REC2020_LUMA_B * blended_lin[2])
            .min(1.0);
        let inv_max = 1.0 / max_b;
        blended_lin = blended_lin.map(|v| yb + (v - yb) * inv_max);
    }
    blended_lin.map(fast_srgb_oetf_unit_f32)
}

/// Evaluates [`agx_tonemap_rec2020_cpu`] across 8 `Rec.2020` pixels simultaneously using
/// `wide::f32x8` and [`agx_tonemap_simd`].
#[inline]
#[must_use]
pub fn agx_tonemap_rec2020_block_simd(
    block: &[[f32; RGB_CHANNELS]; SIMD_LANES],
    inset_strength: f32,
) -> [[f32; RGB_CHANNELS]; SIMD_LANES] {
    let luma_w = [REC2020_LUMA_R, REC2020_LUMA_G, REC2020_LUMA_B];
    let rescued: [[f32; RGB_CHANNELS]; SIMD_LANES] =
        std::array::from_fn(|i| rescue_opponent_negative_luma_rgb(block[i], luma_w));
    let pos_r = f32x8::from(rescued.map(|px| px[0]));
    let pos_g = f32x8::from(rescued.map(|px| px[1]));
    let pos_b = f32x8::from(rescued.map(|px| px[2]));
    let peak = pos_r.max(pos_g).max(pos_b);

    let s_v = f32x8::splat(inset_strength.clamp(0.0, 1.0) * AGX_REC2020_INSET_SCALE);
    let (ins_r, ins_g, ins_b) = mat3_mul_simd_rgb(&AGX_REC2020_INSET_MATRIX, pos_r, pos_g, pos_b);
    let curved_r = agx_tonemap_simd(pos_r + (ins_r - pos_r) * s_v);
    let curved_g = agx_tonemap_simd(pos_g + (ins_g - pos_g) * s_v);
    let curved_b = agx_tonemap_simd(pos_b + (ins_b - pos_b) * s_v);

    let floor_v = f32x8::splat(AGX_REC2020_MIN_LOG_INPUT);
    let gamma_v = f32x8::splat(AGX_REC2020_WORK_GAMMA);
    let lin_r = (curved_r.max(floor_v).ln() * gamma_v).exp();
    let lin_g = (curved_g.max(floor_v).ln() * gamma_v).exp();
    let lin_b = (curved_b.max(floor_v).ln() * gamma_v).exp();

    let peak_d = curved_r.max(curved_g).max(curved_b);
    let atten = f32x8::ONE
        - f32x8::splat(AGX_REC2020_ATTEN_STRENGTH)
            * smoothstep_simd(AGX_REC2020_ATTEN_LO, AGX_REC2020_ATTEN_HI, peak_d);
    let out_w = s_v * atten;
    let (raw_r, raw_g, raw_b) = mat3_mul_simd_rgb(&AGX_REC2020_OUTSET_MATRIX, lin_r, lin_g, lin_b);
    let out_r = (lin_r + (raw_r - lin_r) * out_w).max(f32x8::ZERO);
    let out_g = (lin_g + (raw_g - lin_g) * out_w).max(f32x8::ZERO);
    let out_b = (lin_b + (raw_b - lin_b) * out_w).max(f32x8::ZERO);

    let peak_curved = agx_tonemap_simd(peak);
    let peak_lin_d = (peak_curved.max(floor_v).ln() * gamma_v).exp();
    let ratio_scale = peak_lin_d / peak.max(f32x8::splat(AGX_REC2020_PEAK_EPS));
    let hi_rolloff = smoothstep_simd(AGX_REC2020_HI_ROLLOFF_LO, AGX_REC2020_HI_ROLLOFF_HI, peak);
    let ratio_w = f32x8::splat(AGX_REC2020_RATIO_BLEND);

    let mid_r = out_r + (pos_r * ratio_scale - out_r) * ratio_w;
    let mid_g = out_g + (pos_g * ratio_scale - out_g) * ratio_w;
    let mid_b = out_b + (pos_b * ratio_scale - out_b) * ratio_w;
    let blend_r = (mid_r + (out_r - mid_r) * hi_rolloff).to_array();
    let blend_g = (mid_g + (out_g - mid_g) * hi_rolloff).to_array();
    let blend_b = (mid_b + (out_b - mid_b) * hi_rolloff).to_array();
    let peak_arr = peak.to_array();

    std::array::from_fn(|lane| {
        if peak_arr[lane] <= AGX_REC2020_PEAK_EPS {
            return [0.0, 0.0, 0.0];
        }
        let mut blended = [blend_r[lane], blend_g[lane], blend_b[lane]];
        let max_b = blended[0].max(blended[1]).max(blended[2]);
        if max_b > 1.0 {
            let yb = (REC2020_LUMA_R * blended[0]
                + REC2020_LUMA_G * blended[1]
                + REC2020_LUMA_B * blended[2])
                .min(1.0);
            let inv_max = 1.0 / max_b;
            blended = blended.map(|v| yb + (v - yb) * inv_max);
        }
        blended.map(fast_srgb_oetf_unit_f32)
    })
}

/// CPU twin of `reinhard_tonemap_rec2020` in `src/shaders/include/gamut_map_yrg.tmpl.wgsl`.
#[inline]
#[must_use]
pub fn reinhard_tonemap_rec2020_cpu(val_in: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
    reinhard_tonemap_with_luma_rgb(val_in, [REC2020_LUMA_R, REC2020_LUMA_G, REC2020_LUMA_B])
}

/// CPU twin of `sigmoid_tonemap_rec2020` in `src/shaders/include/gamut_map_yrg.tmpl.wgsl`.
#[inline]
#[must_use]
pub fn sigmoid_tonemap_rec2020_cpu(val_in: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
    sigmoid_tonemap_with_luma_rgb(
        val_in,
        [REC2020_LUMA_R, REC2020_LUMA_G, REC2020_LUMA_B],
        SigmoidCurveParams::DEFAULT,
    )
}

/// Strongly-typed CPU twin of `apply_tonemap_mode` across all [`WorkingSpaceMode`] and
/// [`TonemapMode`] variants without raw integer mode codes.
#[inline]
#[must_use]
pub fn tonemap_rgb_for_working_space_mode_cpu(
    val_in: [f32; RGB_CHANNELS],
    tonemap_mode: TonemapMode,
    agx_inset_strength: f32,
    working_space: WorkingSpaceMode,
) -> [f32; RGB_CHANNELS] {
    match tonemap_mode {
        TonemapMode::Sigmoid if working_space.is_rec2020() => sigmoid_tonemap_rec2020_cpu(val_in),
        TonemapMode::Sigmoid => sigmoid_tonemap_rgb(val_in),
        TonemapMode::AgX if working_space == WorkingSpaceMode::SceneLinearRec2020 => {
            agx_tonemap_rec2020_cpu(val_in, agx_inset_strength)
        }
        TonemapMode::AgX => agx_tonemap_with_inset_rgb(val_in, agx_inset_strength),
        TonemapMode::Aces => val_in.map(aces_tonemap_scalar),
        TonemapMode::Reinhard if working_space.is_rec2020() => reinhard_tonemap_rec2020_cpu(val_in),
        TonemapMode::Reinhard => reinhard_tonemap_rgb(val_in),
    }
}

/// Strongly-typed 8-pixel `wide::f32x8` SIMD twin of [`tonemap_rgb_for_working_space_mode_cpu`],
/// invoking [`agx_tonemap_simd`] (via [`agx_tonemap_rec2020_block_simd`] /
/// `agx_tonemap_with_inset_block_simd`) and `sigmoid_tonemap_block_simd` across 8 pixels.
#[inline]
#[must_use]
pub fn tonemap_block_8_for_working_space_mode_simd(
    block: &[[f32; RGB_CHANNELS]; SIMD_LANES],
    tonemap_mode: TonemapMode,
    agx_inset_strength: f32,
    working_space: WorkingSpaceMode,
) -> [[f32; RGB_CHANNELS]; SIMD_LANES] {
    match tonemap_mode {
        TonemapMode::AgX if working_space == WorkingSpaceMode::SceneLinearRec2020 => {
            agx_tonemap_rec2020_block_simd(block, agx_inset_strength)
        }
        TonemapMode::AgX => {
            crate::tone_curves::agx_tonemap_with_inset_block_simd(block, agx_inset_strength)
        }
        TonemapMode::Sigmoid => {
            let weights = if working_space.is_rec2020() {
                [REC2020_LUMA_R, REC2020_LUMA_G, REC2020_LUMA_B]
            } else {
                [
                    crate::constants::LUMA_R,
                    crate::constants::LUMA_G,
                    crate::constants::LUMA_B,
                ]
            };
            crate::tone_curves::sigmoid_tonemap_block_simd(block, weights)
        }
        TonemapMode::Aces | TonemapMode::Reinhard => block.map(|px| {
            tonemap_rgb_for_working_space_mode_cpu(
                px,
                tonemap_mode,
                agx_inset_strength,
                working_space,
            )
        }),
    }
}

/// CPU twin of `apply_tonemap_mode` across all [`WorkingSpaceMode`] and `tonemap_mode in 0..=3`.
#[inline]
#[must_use]
pub fn tonemap_rgb_for_working_space_cpu(
    val_in: [f32; RGB_CHANNELS],
    tonemap_mode: i32,
    agx_inset_strength: f32,
    working_space: WorkingSpaceMode,
) -> [f32; RGB_CHANNELS] {
    tonemap_rgb_for_working_space_mode_cpu(
        val_in,
        TonemapMode::from_code(tonemap_mode),
        agx_inset_strength,
        working_space,
    )
}

/// CPU twin of the Stage 7 output gamut mapping at the end of `apply_color_grading_stage`.
#[inline]
pub(super) fn apply_stage7_output_gamut_map_with_luts(
    color: [f32; RGB_CHANNELS],
    working_space: WorkingSpaceMode,
    output_space: OutputColorSpace,
    luts: TransferLutRefs,
) -> [f32; RGB_CHANNELS] {
    if working_space.is_rec2020() {
        let lin_2020 = color.map(|ch| luts.srgb_eotf_f32(ch));
        gamut_map_linear_rec2020_yrg(lin_2020, output_space).map(|ch| luts.srgb_oetf_unit_f32(ch))
    } else if output_space == OutputColorSpace::DisplayP3 {
        let lin_srgb = color.map(|ch| luts.srgb_eotf_f32(ch));
        gamut_map_linear_rec2020_yrg(linear_srgb_to_rec2020(lin_srgb), output_space)
            .map(|ch| luts.srgb_oetf_unit_f32(ch))
    } else {
        color
    }
}

#[inline]
pub(super) fn apply_pre_hd_tone_curves_lane(
    master_rgb: [f32; RGB_CHANNELS],
    ctx: &PixelGradeContext<'_>,
) -> [f32; RGB_CHANNELS] {
    let recipe = ctx.recipe;
    let ir_rgb = if ctx.infrared_mode != InfraredMode::None && recipe.infrared_intensity > 0.0 {
        apply_infrared_emulsion_cpu(master_rgb, ctx.infrared_mode, recipe.infrared_intensity)
    } else {
        master_rgb
    };
    [
        evaluate_channel_curve_scalar(ir_rgb[0], recipe.curves_toe_r, recipe.curves_shoulder_r),
        evaluate_channel_curve_scalar(ir_rgb[1], recipe.curves_toe_g, recipe.curves_shoulder_g),
        evaluate_channel_curve_scalar(ir_rgb[2], recipe.curves_toe_b, recipe.curves_shoulder_b),
    ]
}

#[inline]
pub(super) fn apply_post_hd_darkroom_lane(
    mut rgb: [f32; RGB_CHANNELS],
    ctx: &PixelGradeContext<'_>,
) -> [f32; RGB_CHANNELS] {
    let recipe = ctx.recipe;
    if ctx.cross_process_mode != CrossProcessMode::None {
        rgb = apply_cross_process_cpu(rgb, ctx.cross_process_mode);
    }
    if ctx.solarization_mode != SolarizationMode::None && recipe.solarization_intensity > 0.0 {
        rgb = apply_sabattier_rgb(
            rgb,
            ctx.solarization_mode,
            recipe.solarization_intensity,
            recipe.solarization_threshold,
        );
    }
    if ctx.bleach_bypass_mode != BleachBypassMode::None && recipe.bleach_bypass_intensity > 0.0 {
        rgb = apply_bleach_bypass_cpu(rgb, ctx.bleach_bypass_mode, recipe.bleach_bypass_intensity);
    }
    rgb
}

#[inline]
fn prepare_neg_scan_and_vignette_lane(
    spatial_rgb_in: [f32; RGB_CHANNELS],
    uv: (f32, f32),
    ctx: &PixelGradeContext<'_>,
) -> [f32; RGB_CHANNELS] {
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
    let is_display_encoded = !ctx.is_raw && recipe.log_mode != SensorLogMode::AcesCct;
    let mut mapped = apply_linear_and_matrix_cpu(spatial_rgb, ctx, is_display_encoded);
    if recipe.vignette_amount > 0.0 {
        let luts = ctx.transfer_luts;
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
    mapped
}

#[inline]
pub(super) fn finish_raw_display_to_master(
    display: [f32; RGB_CHANNELS],
    recipe: &FilmRecipe,
) -> [f32; RGB_CHANNELS] {
    display.map(|d| {
        let adjusted = if (recipe.contrast - 1.0).abs() > CONTRAST_EPSILON {
            apply_contrast_pivot_scalar(d, recipe.contrast)
        } else {
            d
        };
        let punched = apply_hdr_contrast_scalar(adjusted, recipe);
        apply_s_curve_scalar(punched, recipe.curves_midpoint).clamp(0.0, 1.0)
    })
}

#[inline]
fn eval_spectral_cascade_display_block_simd(
    scene_8: &[[f32; RGB_CHANNELS]; SIMD_LANES],
    mode: SpectralEmulsionMode,
    enlarger: &SpectralEnlargerConfig,
) -> [[f32; RGB_CHANNELS]; SIMD_LANES] {
    if mode.is_full_spectral_41band() {
        return std::array::from_fn(|i| {
            evaluate_spectral_emulsion_cascade_cached_rec2020(scene_8[i], enlarger)
                .map(iec_61966_2_1_oetf)
        });
    }
    let r = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| scene_8[i][0]));
    let g = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| scene_8[i][1]));
    let b = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| scene_8[i][2]));
    let [or, og, ob] = apply_spectral_emulsion_cascade_block_simd([r, g, b], enlarger);
    let (ra, ga, ba) = (or.to_array(), og.to_array(), ob.to_array());
    std::array::from_fn(|i| {
        [
            iec_61966_2_1_oetf(ra[i]),
            iec_61966_2_1_oetf(ga[i]),
            iec_61966_2_1_oetf(ba[i]),
        ]
    })
}

#[inline]
fn evaluate_master_block_8_simd(
    pre_tm: &[[f32; RGB_CHANNELS]; SIMD_LANES],
    ctx: &PixelGradeContext<'_>,
) -> (
    [[f32; RGB_CHANNELS]; SIMD_LANES],
    [[f32; RGB_CHANNELS]; SIMD_LANES],
) {
    let recipe = ctx.recipe;
    let use_spectral = ctx.spectral_emulsion_mode.is_analytical_cascade();
    let (mut master_8, skin_ref_8) = if ctx.is_raw {
        let display_8 = if use_spectral {
            eval_spectral_cascade_display_block_simd(
                pre_tm,
                ctx.spectral_emulsion_mode,
                &ctx.enlarger_config,
            )
        } else {
            tonemap_block_8_for_working_space_mode_simd(
                pre_tm,
                recipe.tonemap_mode,
                ctx.sensitometry.agx_inset_strength,
                ctx.working_space,
            )
        };
        let skin_8 = display_8.map(|px| px.map(|ch| ch.clamp(0.0, 1.0)));
        let m8 = display_8.map(|px| finish_raw_display_to_master(px, recipe));
        (m8, skin_8)
    } else {
        let is_display_encoded = recipe.log_mode != SensorLogMode::AcesCct;
        let mapped_8 = if use_spectral {
            let luts = ctx.transfer_luts;
            let scene_8 = if is_display_encoded {
                pre_tm.map(|px| px.map(|ch| iec_eotf_extended_channel(ch, luts)))
            } else {
                *pre_tm
            };
            eval_spectral_cascade_display_block_simd(
                &scene_8,
                ctx.spectral_emulsion_mode,
                &ctx.enlarger_config,
            )
        } else if recipe.tonemap_mode == TonemapMode::AgX {
            pre_tm.map(|px| {
                apply_highlight_gamut_compression_agx_rgb(px, ctx.sensitometry.agx_inset_strength)
            })
        } else {
            tonemap_block_8_for_working_space_mode_simd(
                pre_tm,
                recipe.tonemap_mode,
                ctx.sensitometry.agx_inset_strength,
                ctx.working_space,
            )
        };
        let skin_8 = mapped_8.map(|px| px.map(|ch| ch.clamp(0.0, 1.0)));
        let m8 = mapped_8.map(|px| px.map(|ch| evaluate_master_curve_scalar(ch, recipe)));
        (m8, skin_8)
    };
    if ctx.sensitometry.sensor_model.is_compact_ccd() {
        for px in &mut master_8 {
            *px = px.map(apply_ccd_highlight_knee_scalar);
        }
    }
    (master_8, skin_ref_8)
}

#[inline]
pub(super) fn grade_pixel_block_8_floats_with_guided(
    spatial_block: [[f32; RGB_CHANNELS]; SIMD_LANES],
    guided_model_block: [Option<crate::color_science::GuidedOklabLinearModel>; SIMD_LANES],
    coords_base: (usize, usize),
    uvs: [(f32, f32); SIMD_LANES],
    ctx: &PixelGradeContext<'_>,
    grain_cache: &mut GrainRowCache,
) -> [[f32; RGB_CHANNELS]; SIMD_LANES] {
    if ctx.recipe.log_mode == SensorLogMode::FilmicLog2 {
        return std::array::from_fn(|lane| {
            grade_pixel_rgb_floats_with_guided(
                spatial_block[lane],
                guided_model_block[lane],
                (coords_base.0 + lane, coords_base.1),
                uvs[lane],
                ctx,
                grain_cache,
            )
        });
    }
    let check_oob =
        ctx.preview_overlay_pass.is_enabled() && ctx.recipe.gamut_warning_space.is_active();
    let post_matrix_oob_8: [bool; SIMD_LANES] = if check_oob {
        std::array::from_fn(|lane| {
            let src = if ctx.neg_scan.enabled {
                if ctx.is_raw {
                    apply_negative_scan_inversion_scalar_rgb(spatial_block[lane], &ctx.neg_scan)
                } else {
                    let lin = spatial_block[lane].map(iec_61966_2_1_eotf);
                    apply_negative_scan_inversion_scalar_rgb(lin, &ctx.neg_scan)
                        .map(|c| iec_61966_2_1_oetf(c.clamp(0.0, 1.0)))
                }
            } else {
                spatial_block[lane]
            };
            eval_post_matrix_gamut_warning_cpu(src, ctx)
        })
    } else {
        [false; SIMD_LANES]
    };
    let pre_tm: [[f32; RGB_CHANNELS]; SIMD_LANES] = std::array::from_fn(|lane| {
        prepare_neg_scan_and_vignette_lane(spatial_block[lane], uvs[lane], ctx)
    });
    let (master_8, skin_ref_8) = evaluate_master_block_8_simd(&pre_tm, ctx);
    let pre_hd_8 = master_8.map(|px| apply_pre_hd_tone_curves_lane(px, ctx));
    let hd_8 = if ctx.has_hd_zone_curve {
        apply_hd_zone_curve_block_simd(
            &pre_hd_8,
            ctx.recipe.hd_gamma,
            ctx.recipe.hd_toe,
            ctx.recipe.hd_shoulder,
            ctx.recipe.curves_midpoint,
        )
    } else {
        pre_hd_8
    };
    let curved_8 = if let Some(ref lut) = ctx.color_curves_lut {
        lut.apply_tone_curves_block_simd(&hd_8)
    } else {
        hd_8
    };
    std::array::from_fn(|lane| {
        let darkroom = apply_post_hd_darkroom_lane(curved_8[lane], ctx);
        let graded = apply_chained_oklab_grading_stage(darkroom, guided_model_block[lane], ctx);
        apply_optical_effects_stage_floats(
            (graded, skin_ref_8[lane], post_matrix_oob_8[lane]),
            (coords_base.0 + lane, coords_base.1),
            uvs[lane],
            ctx,
            grain_cache,
        )
    })
}
