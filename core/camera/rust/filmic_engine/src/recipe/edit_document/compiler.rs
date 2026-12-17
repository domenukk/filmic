//! Pure `< 5 µs` 3-layer compiler (`PhotoEditDocument -> FilmRecipe`), lossless legacy
//! decomposer (`FilmRecipe -> PhotoEditDocument`), and shared lab push/pull stop evaluation.

use super::{
    FilmSimLook, NegativeDevelopState, PhotoEditDocument,
    modifiers::{
        MAX_PUSH_PULL_STOPS, MIN_PUSH_PULL_STOPS, ModifierBlendMode, ModifierId, RecipeModifier,
        RecipeModifierPayload,
    },
};
use crate::{
    color_science::{
        SpectralGlassFilter, bleach_bypass::BleachBypassMode, cross_processing::CrossProcessMode,
        infrared::InfraredMode, solarization::SolarizationMode, toning::DarkroomToner,
    },
    presets::{FilmFormatGauge, FilmStockId, preset_for_stock},
    recipe::{FilmRecipe, MonoContrastFilter, sanitize_recipe},
};

const FLOAT_MATCH_EPS: f32 = 1e-5;

/// Shared laboratory push/pull development offsets for integer and interpolated stops.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PushPullStopOffsets {
    pub exposure_ev: f32,
    pub contrast: f32,
    pub grain_amount: f32,
    pub grain_roughness: f32,
    pub shadow_lift: f32,
}

fn lerp_offsets(a: PushPullStopOffsets, b: PushPullStopOffsets, t: f32) -> PushPullStopOffsets {
    PushPullStopOffsets {
        exposure_ev: a.exposure_ev + (b.exposure_ev - a.exposure_ev) * t,
        contrast: a.contrast + (b.contrast - a.contrast) * t,
        grain_amount: a.grain_amount + (b.grain_amount - a.grain_amount) * t,
        grain_roughness: a.grain_roughness + (b.grain_roughness - a.grain_roughness) * t,
        shadow_lift: a.shadow_lift + (b.shadow_lift - a.shadow_lift) * t,
    }
}

/// Evaluates canonical lab push/pull stop deltas (`-2.0..=+3.0` stops), matching
/// `roll_character::PushPull` bit-for-bit at integer stops and smoothly interpolating between them.
#[must_use]
pub fn evaluate_push_pull_stop_offsets(delta_stops: f32) -> PushPullStopOffsets {
    const PULL_1: PushPullStopOffsets = PushPullStopOffsets {
        exposure_ev: -0.50,
        contrast: -0.14,
        grain_amount: -0.06,
        grain_roughness: -0.08,
        shadow_lift: -0.02,
    };
    const BOX_SPEED: PushPullStopOffsets = PushPullStopOffsets {
        exposure_ev: 0.0,
        contrast: 0.0,
        grain_amount: 0.0,
        grain_roughness: 0.0,
        shadow_lift: 0.0,
    };
    const PUSH_1: PushPullStopOffsets = PushPullStopOffsets {
        exposure_ev: 0.60,
        contrast: 0.16,
        grain_amount: 0.10,
        grain_roughness: 0.14,
        shadow_lift: 0.03,
    };
    const PUSH_2: PushPullStopOffsets = PushPullStopOffsets {
        exposure_ev: 1.15,
        contrast: 0.32,
        grain_amount: 0.22,
        grain_roughness: 0.28,
        shadow_lift: 0.06,
    };
    let d = if delta_stops.is_finite() {
        delta_stops.clamp(MIN_PUSH_PULL_STOPS, MAX_PUSH_PULL_STOPS)
    } else {
        0.0
    };
    if d < 0.0 {
        lerp_offsets(BOX_SPEED, PULL_1, -d)
    } else if d <= 1.0 {
        lerp_offsets(BOX_SPEED, PUSH_1, d)
    } else {
        lerp_offsets(PUSH_1, PUSH_2, d - 1.0)
    }
}

fn apply_negative_layer(out: &mut FilmRecipe, neg: &NegativeDevelopState) {
    out.smart_awb = neg.smart_awb;
    out.temperature = neg.temperature;
    out.tint = neg.tint;
    out.smart_exposure = neg.smart_exposure;
    out.shadow_lift = neg.shadow_lift;
    out.highlight_rolloff = neg.highlight_rolloff;
    out.sharpening = neg.sharpening;
    out.denoise_chroma = neg.denoise_chroma;
    out.denoise_luma = neg.denoise_luma;
    out.face_priority_weight = neg.face_priority_weight;
    out.hdr_intensity = neg.hdr_intensity;
    out.chromatic_aberration_amount = neg.chromatic_aberration_amount;
    out.lens_distortion_amount = neg.lens_distortion_amount;
    out.iso = neg.iso;
    out.exposure_time_ns = neg.exposure_time_ns;
    out.exposure_compensation = neg.exposure_compensation;
    out.peaking_sensitivity = neg.peaking_sensitivity;
    out.peaking_color = neg.peaking_color;
    out.overlays = neg.overlays;
    out.time = neg.time;
    out.log_mode = neg.log_mode;
    out.black_level = neg.black_level;
    out.is_raw = neg.is_raw;
    out.color_space = neg.color_space;
    out.dpc_threshold = neg.dpc_threshold;
    out.gic_threshold = neg.gic_threshold;
    out.highlight_reconstruct = neg.highlight_reconstruct;
    out.lens_shading_r = neg.lens_shading_r;
    out.lens_shading_g = neg.lens_shading_g;
    out.lens_shading_b = neg.lens_shading_b;
    out.local_tonemap_strength = neg.local_tonemap_strength;
    out.lens_distortion_k2 = neg.lens_distortion_k2;
    out.desqueeze_ratio = neg.desqueeze_ratio;
    out.framing_mask = neg.framing_mask;
    out.framing_mask_mode = neg.framing_mask_mode;
    out.capture_sharpening = neg.capture_sharpening;
    out.negative_scan_inversion = neg.negative_scan_inversion;
    out.horizon_roll_deg = neg.horizon_roll_deg;
    out.keystone_pitch = neg.keystone_pitch;
    out.keystone_yaw = neg.keystone_yaw;
    out.defringe_amount = neg.defringe_amount;
    out.moire_suppression = neg.moire_suppression;
    out.lens_correction = neg.lens_correction;
    out.color_slices.clone_from(&neg.color_slices);
    out.spot_heals.clone_from(&neg.spot_heals);
    out.local_layers.clone_from(&neg.local_layers);
    out.negative_scan_config = neg.negative_scan_config;
}

fn apply_stock_color_and_hsl(out: &mut FilmRecipe, st: &FilmSimLook) {
    out.film_stock = st.film_stock;
    out.color_matrix.clone_from(&st.color_matrix);
    out.name.clone_from(&st.name);
    out.author.clone_from(&st.author);
    out.description.clone_from(&st.description);
    out.saturation = st.saturation;
    out.contrast = st.contrast;
    out.curves_midpoint = st.curves_midpoint;
    out.curves_toe_r = st.curves_toe_r;
    out.curves_toe_g = st.curves_toe_g;
    out.curves_toe_b = st.curves_toe_b;
    out.curves_shoulder_r = st.curves_shoulder_r;
    out.curves_shoulder_g = st.curves_shoulder_g;
    out.curves_shoulder_b = st.curves_shoulder_b;
    out.hsl_sat_reds = st.hsl_sat_reds;
    out.hsl_sat_oranges = st.hsl_sat_oranges;
    out.hsl_sat_yellows = st.hsl_sat_yellows;
    out.hsl_sat_greens = st.hsl_sat_greens;
    out.hsl_sat_cyans = st.hsl_sat_cyans;
    out.hsl_sat_blues = st.hsl_sat_blues;
    out.hsl_sat_purples = st.hsl_sat_purples;
    out.hsl_sat_magentas = st.hsl_sat_magentas;
    out.hsl_lum_reds = st.hsl_lum_reds;
    out.hsl_lum_oranges = st.hsl_lum_oranges;
    out.hsl_lum_yellows = st.hsl_lum_yellows;
    out.hsl_lum_greens = st.hsl_lum_greens;
    out.hsl_lum_cyans = st.hsl_lum_cyans;
    out.hsl_lum_blues = st.hsl_lum_blues;
    out.hsl_lum_purples = st.hsl_lum_purples;
    out.hsl_lum_magentas = st.hsl_lum_magentas;
    out.hsl_hue_red = st.hsl_hue_red;
    out.hsl_hue_orange = st.hsl_hue_orange;
    out.hsl_hue_yellow = st.hsl_hue_yellow;
    out.hsl_hue_green = st.hsl_hue_green;
    out.hsl_hue_aqua = st.hsl_hue_aqua;
    out.hsl_hue_blue = st.hsl_hue_blue;
    out.hsl_hue_purple = st.hsl_hue_purple;
    out.hsl_hue_magenta = st.hsl_hue_magenta;
    out.split_shadow_hue = st.split_shadow_hue;
    out.split_shadow_saturation = st.split_shadow_saturation;
    out.split_highlight_hue = st.split_highlight_hue;
    out.split_highlight_saturation = st.split_highlight_saturation;
    out.split_balance = st.split_balance;
    out.color_balance_three_way = st.color_balance_three_way;
}

fn apply_stock_emulsion_and_effects(out: &mut FilmRecipe, st: &FilmSimLook) {
    out.clarity = st.base_clarity;
    out.vignette_amount = st.base_vignette_amount;
    out.vignette_midpoint = st.base_vignette_midpoint;
    out.vignette_feather = st.base_vignette_feather;
    out.light_leak_intensity = st.base_light_leak_intensity;
    out.halation_amount = st.base_halation_amount;
    out.grain_amount = st.base_grain_amount;
    out.grain_roughness = st.base_grain_roughness;
    out.grain_color_correlation = st.base_grain_color_correlation;
    out.tonemap_mode = st.tonemap_mode;
    out.mono_contrast_filter = st.base_mono_contrast_filter;
    out.flare_anamorphic_streak = st.base_flare_anamorphic_streak;
    out.flare_streak_tint = st.base_flare_streak_tint;
    out.flare_ghost_intensity = st.base_flare_ghost_intensity;
    out.spectral_dispersion_amount = st.base_spectral_dispersion_amount;
    out.aperture_blades = st.base_aperture_blades;
    out.darkroom_toner = st.base_darkroom_toner;
    out.toner_intensity = st.base_toner_intensity;
    out.toner_balance = st.base_toner_balance;
    out.hd_gamma = st.hd_gamma;
    out.hd_toe = st.hd_toe;
    out.hd_shoulder = st.hd_shoulder;
    out.cross_process_mode = st.base_cross_process_mode;
    out.solarization_mode = st.base_solarization_mode;
    out.solarization_intensity = st.base_solarization_intensity;
    out.solarization_threshold = st.base_solarization_threshold;
    out.bleach_bypass_mode = st.base_bleach_bypass_mode;
    out.bleach_bypass_intensity = st.base_bleach_bypass_intensity;
    out.infrared_mode = st.base_infrared_mode;
    out.infrared_intensity = st.base_infrared_intensity;
    out.film_format_gauge = st.base_film_format_gauge;
    out.dir_coupler_strength = st.dir_coupler_strength;
    out.default_exposure_ev = st.default_exposure_ev;
    out.awb_shift_kelvin = st.awb_shift_kelvin;
    out.awb_shift_tint = st.awb_shift_tint;
    out.diffusion_amount = st.base_diffusion_amount;
    out.dehaze_amount = st.base_dehaze_amount;
    out.hdr_headroom = st.hdr_headroom;
    out.stock_intensity = st.stock_intensity;
    out.optical_mist_profile = st.base_optical_mist_profile;
    out.optical_mist_strength = st.base_optical_mist_strength;
    out.optical_mist_scale = st.base_optical_mist_scale;
    out.optical_mist_warmth = st.base_optical_mist_warmth;
    out.spectral_glass_filter = st.base_spectral_glass_filter;
    out.spectral_custom_filter = st.spectral_custom_filter;
    out.dir_coupler_mode = st.dir_coupler_mode;
    out.spectral_emulsion_mode = st.spectral_emulsion_mode;
    out.spectral_enlarger_config = st.spectral_enlarger_config;
    out.halation_bounces = st.base_halation_bounces;
    out.halation_highlight_boost = st.base_halation_highlight_boost;
    out.halation_energy_conserving = st.base_halation_energy_conserving;
}

fn apply_s79_grading_fields(out: &mut FilmRecipe, doc: &PhotoEditDocument) {
    out.color_curves.clone_from(&doc.color_curves);
    out.gamut_warning_space = doc.gamut_warning_space;
    out.channel_isolation_mode = doc.channel_isolation_mode;
    out.dehaze_mode = doc.dehaze_mode;
    out.graduated_nd = doc.graduated_nd;
    out.local_contrast_mode = doc.local_contrast_mode;
    out.local_laplacian_config = doc.local_laplacian_config;
}

/// Compiles a 3-layer [`PhotoEditDocument`] into the flat [`FilmRecipe`] consumed by GPU/CPU
/// shaders and encoders. Pure CPU, zero GPU/IO calls (`< 5 µs`).
#[must_use]
pub fn compile_effective_recipe(doc: &PhotoEditDocument) -> FilmRecipe {
    let mut out = FilmRecipe::default();
    apply_negative_layer(&mut out, &doc.negative);
    apply_stock_color_and_hsl(&mut out, &doc.stock);
    apply_stock_emulsion_and_effects(&mut out, &doc.stock);
    apply_s79_grading_fields(&mut out, doc);
    for modifier in &doc.modifiers {
        if modifier.enabled {
            apply_modifier_in_place(&mut out, &modifier.sanitized());
        }
    }
    sanitize_recipe(out)
}

fn apply_scalar(target: &mut f32, strength: f32, mode: ModifierBlendMode) {
    match mode {
        ModifierBlendMode::RelativeDelta => *target += strength,
        ModifierBlendMode::Override => *target = strength,
        ModifierBlendMode::StripToZero => *target = 0.0,
    }
}

fn apply_lab_modifier_in_place(
    out: &mut FilmRecipe,
    payload: &RecipeModifierPayload,
    s: f32,
    mode: ModifierBlendMode,
) {
    let is_strip = mode == ModifierBlendMode::StripToZero;
    match payload {
        RecipeModifierPayload::PushPull { stops } => {
            let offsets = evaluate_push_pull_stop_offsets(*stops * s);
            out.exposure_compensation += offsets.exposure_ev;
            out.contrast += offsets.contrast;
            out.grain_amount += offsets.grain_amount;
            out.grain_roughness += offsets.grain_roughness;
            out.shadow_lift += offsets.shadow_lift;
        }
        RecipeModifierPayload::CrossProcess { mode: xp_mode } => {
            out.cross_process_mode = if is_strip {
                CrossProcessMode::None
            } else {
                *xp_mode
            };
        }
        RecipeModifierPayload::BleachBypass { mode: bb_mode } => {
            out.bleach_bypass_mode = if is_strip {
                BleachBypassMode::None
            } else {
                *bb_mode
            };
            apply_scalar(&mut out.bleach_bypass_intensity, s, mode);
        }
        RecipeModifierPayload::PaperToner { toner, balance } => {
            out.darkroom_toner = if is_strip {
                DarkroomToner::None
            } else {
                *toner
            };
            apply_scalar(&mut out.toner_intensity, s, mode);
            if !is_strip {
                out.toner_balance = *balance;
            }
        }
        RecipeModifierPayload::Solarization {
            mode: sol_mode,
            threshold,
        } => {
            out.solarization_mode = if is_strip {
                SolarizationMode::None
            } else {
                *sol_mode
            };
            apply_scalar(&mut out.solarization_intensity, s, mode);
            if !is_strip {
                out.solarization_threshold = *threshold;
            }
        }
        RecipeModifierPayload::LensFlare {
            anamorphic_streak,
            streak_tint,
            ghost_intensity,
            spectral_dispersion,
            aperture_blades,
        } => {
            apply_scalar(
                &mut out.flare_anamorphic_streak,
                *anamorphic_streak * s,
                mode,
            );
            apply_scalar(&mut out.flare_ghost_intensity, *ghost_intensity * s, mode);
            apply_scalar(
                &mut out.spectral_dispersion_amount,
                *spectral_dispersion * s,
                mode,
            );
            if !is_strip {
                out.flare_streak_tint = *streak_tint;
                out.aperture_blades = *aperture_blades;
            }
        }
        RecipeModifierPayload::Denoise { luma, chroma } => {
            apply_scalar(&mut out.denoise_luma, *luma * s, mode);
            apply_scalar(&mut out.denoise_chroma, *chroma * s, mode);
        }
        _ => {}
    }
}

fn apply_modifier_in_place(out: &mut FilmRecipe, modifier: &RecipeModifier) {
    let mode = modifier.blend_mode;
    let s = modifier.strength;
    let is_strip = mode == ModifierBlendMode::StripToZero;
    match &modifier.payload {
        RecipeModifierPayload::FilmGrain {
            gauge,
            roughness,
            color_correlation,
        } => {
            apply_scalar(&mut out.grain_amount, s, mode);
            if !is_strip {
                if *gauge != FilmFormatGauge::StockDefault {
                    out.film_format_gauge = *gauge;
                }
                out.grain_roughness = *roughness;
                out.grain_color_correlation = *color_correlation;
            }
        }
        RecipeModifierPayload::Halation {
            bounces,
            response_mode,
        } => {
            apply_scalar(&mut out.halation_amount, s, mode);
            if !is_strip {
                out.halation_bounces = *bounces;
                out.halation_energy_conserving = *response_mode;
            }
        }
        RecipeModifierPayload::OpticalMist {
            profile,
            scale,
            warmth,
        } => {
            apply_scalar(&mut out.optical_mist_strength, s, mode);
            if !is_strip {
                out.optical_mist_profile = *profile;
                out.optical_mist_scale = *scale;
                out.optical_mist_warmth = *warmth;
            }
        }
        RecipeModifierPayload::GlassDiffusion => apply_scalar(&mut out.diffusion_amount, s, mode),
        RecipeModifierPayload::SpectralGlass { filter } => {
            out.spectral_glass_filter = if is_strip {
                out.spectral_custom_filter = None;
                SpectralGlassFilter::None
            } else {
                *filter
            };
        }
        RecipeModifierPayload::MonoContrastGlass { filter } => {
            out.mono_contrast_filter = if is_strip {
                MonoContrastFilter::None
            } else {
                *filter
            };
        }
        RecipeModifierPayload::Infrared { mode: ir_mode } => {
            out.infrared_mode = if is_strip {
                InfraredMode::None
            } else {
                *ir_mode
            };
            apply_scalar(&mut out.infrared_intensity, s, mode);
        }
        RecipeModifierPayload::LightLeak => apply_scalar(&mut out.light_leak_intensity, s, mode),
        RecipeModifierPayload::Vignette => apply_scalar(&mut out.vignette_amount, s, mode),
        RecipeModifierPayload::Clarity => apply_scalar(&mut out.clarity, s, mode),
        RecipeModifierPayload::Dehaze => apply_scalar(&mut out.dehaze_amount, s, mode),
        RecipeModifierPayload::LensFlare { .. }
        | RecipeModifierPayload::Denoise { .. }
        | RecipeModifierPayload::PushPull { .. }
        | RecipeModifierPayload::CrossProcess { .. }
        | RecipeModifierPayload::BleachBypass { .. }
        | RecipeModifierPayload::PaperToner { .. }
        | RecipeModifierPayload::Solarization { .. } => {
            apply_lab_modifier_in_place(out, &modifier.payload, s, mode);
        }
        RecipeModifierPayload::CustomCubeLut { .. } | RecipeModifierPayload::PrintFrame { .. } => {}
    }
}

fn differs(a: f32, b: f32) -> bool {
    (a - b).abs() > FLOAT_MATCH_EPS
}

struct ModifierCollector {
    modifiers: Vec<RecipeModifier>,
    next_id: u64,
}

impl ModifierCollector {
    fn new() -> Self {
        Self {
            modifiers: Vec::new(),
            next_id: 1,
        }
    }

    fn push(
        &mut self,
        blend_mode: ModifierBlendMode,
        strength: f32,
        payload: RecipeModifierPayload,
    ) {
        let id = ModifierId::new(self.next_id);
        self.next_id += 1;
        self.modifiers.push(
            RecipeModifier {
                id,
                enabled: true,
                strength,
                blend_mode,
                payload,
            }
            .sanitized(),
        );
    }
}

fn strip_or_override(is_strip: bool) -> ModifierBlendMode {
    if is_strip {
        ModifierBlendMode::StripToZero
    } else {
        ModifierBlendMode::Override
    }
}

fn extract_texture_modifiers(
    r: &FilmRecipe,
    baseline: &FilmRecipe,
    stock: &mut FilmSimLook,
    out: &mut ModifierCollector,
) {
    let strip_grain = baseline.grain_amount > FLOAT_MATCH_EPS && r.grain_amount <= FLOAT_MATCH_EPS;
    if strip_grain
        || differs(r.grain_amount, baseline.grain_amount)
        || r.film_format_gauge != baseline.film_format_gauge
        || differs(r.grain_roughness, baseline.grain_roughness)
        || differs(r.grain_color_correlation, baseline.grain_color_correlation)
    {
        stock.base_grain_amount = baseline.grain_amount;
        stock.base_grain_roughness = baseline.grain_roughness;
        stock.base_grain_color_correlation = baseline.grain_color_correlation;
        stock.base_film_format_gauge = baseline.film_format_gauge;
        out.push(
            strip_or_override(strip_grain),
            if strip_grain { 0.0 } else { r.grain_amount },
            RecipeModifierPayload::FilmGrain {
                gauge: r.film_format_gauge,
                roughness: r.grain_roughness,
                color_correlation: r.grain_color_correlation,
            },
        );
    }
    let strip_hal =
        baseline.halation_amount > FLOAT_MATCH_EPS && r.halation_amount <= FLOAT_MATCH_EPS;
    if strip_hal
        || differs(r.halation_amount, baseline.halation_amount)
        || r.halation_bounces != baseline.halation_bounces
        || r.halation_energy_conserving != baseline.halation_energy_conserving
    {
        stock.base_halation_amount = baseline.halation_amount;
        stock.base_halation_bounces = baseline.halation_bounces;
        stock.base_halation_energy_conserving = baseline.halation_energy_conserving;
        out.push(
            strip_or_override(strip_hal),
            if strip_hal { 0.0 } else { r.halation_amount },
            RecipeModifierPayload::Halation {
                bounces: r.halation_bounces,
                response_mode: r.halation_energy_conserving,
            },
        );
    }
    if differs(r.optical_mist_strength, baseline.optical_mist_strength)
        || (r.optical_mist_strength > FLOAT_MATCH_EPS
            && (r.optical_mist_profile != baseline.optical_mist_profile
                || differs(r.optical_mist_scale, baseline.optical_mist_scale)
                || differs(r.optical_mist_warmth, baseline.optical_mist_warmth)))
    {
        stock.base_optical_mist_profile = baseline.optical_mist_profile;
        stock.base_optical_mist_strength = baseline.optical_mist_strength;
        stock.base_optical_mist_scale = baseline.optical_mist_scale;
        stock.base_optical_mist_warmth = baseline.optical_mist_warmth;
        let strip_mist = baseline.optical_mist_strength > FLOAT_MATCH_EPS
            && r.optical_mist_strength <= FLOAT_MATCH_EPS;
        out.push(
            strip_or_override(strip_mist),
            r.optical_mist_strength,
            RecipeModifierPayload::OpticalMist {
                profile: r.optical_mist_profile,
                scale: r.optical_mist_scale,
                warmth: r.optical_mist_warmth,
            },
        );
    }
}

fn extract_lens_and_optics_modifiers(
    r: &FilmRecipe,
    baseline: &FilmRecipe,
    stock: &mut FilmSimLook,
    out: &mut ModifierCollector,
) {
    if differs(r.diffusion_amount, baseline.diffusion_amount) {
        stock.base_diffusion_amount = baseline.diffusion_amount;
        out.push(
            strip_or_override(r.diffusion_amount <= FLOAT_MATCH_EPS),
            r.diffusion_amount,
            RecipeModifierPayload::GlassDiffusion,
        );
    }
    if r.spectral_glass_filter != baseline.spectral_glass_filter {
        stock.base_spectral_glass_filter = baseline.spectral_glass_filter;
        out.push(
            strip_or_override(r.spectral_glass_filter == SpectralGlassFilter::None),
            1.0,
            RecipeModifierPayload::SpectralGlass {
                filter: r.spectral_glass_filter,
            },
        );
    }
    if r.mono_contrast_filter != baseline.mono_contrast_filter {
        stock.base_mono_contrast_filter = baseline.mono_contrast_filter;
        out.push(
            strip_or_override(r.mono_contrast_filter == MonoContrastFilter::None),
            1.0,
            RecipeModifierPayload::MonoContrastGlass {
                filter: r.mono_contrast_filter,
            },
        );
    }
    if r.infrared_mode != baseline.infrared_mode
        || differs(r.infrared_intensity, baseline.infrared_intensity)
    {
        stock.base_infrared_mode = baseline.infrared_mode;
        stock.base_infrared_intensity = baseline.infrared_intensity;
        out.push(
            strip_or_override(r.infrared_mode == InfraredMode::None),
            r.infrared_intensity,
            RecipeModifierPayload::Infrared {
                mode: r.infrared_mode,
            },
        );
    }
    if differs(r.light_leak_intensity, baseline.light_leak_intensity) {
        stock.base_light_leak_intensity = baseline.light_leak_intensity;
        out.push(
            strip_or_override(r.light_leak_intensity <= FLOAT_MATCH_EPS),
            r.light_leak_intensity,
            RecipeModifierPayload::LightLeak,
        );
    }
    if differs(r.vignette_amount, baseline.vignette_amount) {
        stock.base_vignette_amount = baseline.vignette_amount;
        out.push(
            strip_or_override(r.vignette_amount <= FLOAT_MATCH_EPS),
            r.vignette_amount,
            RecipeModifierPayload::Vignette,
        );
    }
    if differs(r.flare_anamorphic_streak, baseline.flare_anamorphic_streak)
        || differs(r.flare_ghost_intensity, baseline.flare_ghost_intensity)
        || differs(
            r.spectral_dispersion_amount,
            baseline.spectral_dispersion_amount,
        )
        || r.flare_streak_tint != baseline.flare_streak_tint
        || r.aperture_blades != baseline.aperture_blades
    {
        stock.base_flare_anamorphic_streak = baseline.flare_anamorphic_streak;
        stock.base_flare_streak_tint = baseline.flare_streak_tint;
        stock.base_flare_ghost_intensity = baseline.flare_ghost_intensity;
        stock.base_spectral_dispersion_amount = baseline.spectral_dispersion_amount;
        stock.base_aperture_blades = baseline.aperture_blades;
        let is_zero = r.flare_anamorphic_streak <= FLOAT_MATCH_EPS
            && r.flare_ghost_intensity <= FLOAT_MATCH_EPS
            && r.spectral_dispersion_amount <= FLOAT_MATCH_EPS;
        out.push(
            strip_or_override(is_zero),
            1.0,
            RecipeModifierPayload::LensFlare {
                anamorphic_streak: r.flare_anamorphic_streak,
                streak_tint: r.flare_streak_tint,
                ghost_intensity: r.flare_ghost_intensity,
                spectral_dispersion: r.spectral_dispersion_amount,
                aperture_blades: r.aperture_blades,
            },
        );
    }
}

fn extract_detail_and_lab_modifiers(
    r: &FilmRecipe,
    baseline: &FilmRecipe,
    stock: &mut FilmSimLook,
    out: &mut ModifierCollector,
) {
    if differs(r.clarity, baseline.clarity) {
        stock.base_clarity = baseline.clarity;
        out.push(
            ModifierBlendMode::Override,
            r.clarity,
            RecipeModifierPayload::Clarity,
        );
    }
    if differs(r.dehaze_amount, baseline.dehaze_amount) {
        stock.base_dehaze_amount = baseline.dehaze_amount;
        out.push(
            ModifierBlendMode::Override,
            r.dehaze_amount,
            RecipeModifierPayload::Dehaze,
        );
    }
    if r.cross_process_mode != baseline.cross_process_mode {
        stock.base_cross_process_mode = baseline.cross_process_mode;
        out.push(
            strip_or_override(r.cross_process_mode == CrossProcessMode::None),
            1.0,
            RecipeModifierPayload::CrossProcess {
                mode: r.cross_process_mode,
            },
        );
    }
    if r.bleach_bypass_mode != baseline.bleach_bypass_mode
        || differs(r.bleach_bypass_intensity, baseline.bleach_bypass_intensity)
    {
        stock.base_bleach_bypass_mode = baseline.bleach_bypass_mode;
        stock.base_bleach_bypass_intensity = baseline.bleach_bypass_intensity;
        out.push(
            strip_or_override(r.bleach_bypass_mode == BleachBypassMode::None),
            r.bleach_bypass_intensity,
            RecipeModifierPayload::BleachBypass {
                mode: r.bleach_bypass_mode,
            },
        );
    }
    if r.darkroom_toner != baseline.darkroom_toner
        || differs(r.toner_intensity, baseline.toner_intensity)
        || differs(r.toner_balance, baseline.toner_balance)
    {
        stock.base_darkroom_toner = baseline.darkroom_toner;
        stock.base_toner_intensity = baseline.toner_intensity;
        stock.base_toner_balance = baseline.toner_balance;
        out.push(
            strip_or_override(r.darkroom_toner == DarkroomToner::None),
            r.toner_intensity,
            RecipeModifierPayload::PaperToner {
                toner: r.darkroom_toner,
                balance: r.toner_balance,
            },
        );
    }
    if r.solarization_mode != baseline.solarization_mode
        || differs(r.solarization_intensity, baseline.solarization_intensity)
        || differs(r.solarization_threshold, baseline.solarization_threshold)
    {
        stock.base_solarization_mode = baseline.solarization_mode;
        stock.base_solarization_intensity = baseline.solarization_intensity;
        stock.base_solarization_threshold = baseline.solarization_threshold;
        out.push(
            strip_or_override(r.solarization_mode == SolarizationMode::None),
            r.solarization_intensity,
            RecipeModifierPayload::Solarization {
                mode: r.solarization_mode,
                threshold: r.solarization_threshold,
            },
        );
    }
}

/// Losslessly decomposes any flat [`FilmRecipe`] (including legacy `filmic-recipe-v1` JSON or XMP)
/// into a 3-layer [`PhotoEditDocument`] such that `compile_effective_recipe(&decompose(r))` matches
/// `sanitize_recipe(r)` within `1e-5` across all parameters.
#[must_use]
pub fn decompose_legacy_recipe(raw: &FilmRecipe) -> PhotoEditDocument {
    let r = sanitize_recipe(raw.clone());
    let stock_id = r.film_stock.unwrap_or(FilmStockId::Standard);
    let baseline = sanitize_recipe(preset_for_stock(stock_id).recipe);
    let negative = NegativeDevelopState::from_recipe(&r);
    let mut stock = FilmSimLook::from_recipe(&r);
    let mut collector = ModifierCollector::new();
    extract_texture_modifiers(&r, &baseline, &mut stock, &mut collector);
    extract_lens_and_optics_modifiers(&r, &baseline, &mut stock, &mut collector);
    extract_detail_and_lab_modifiers(&r, &baseline, &mut stock, &mut collector);
    PhotoEditDocument::from_layers(negative, stock, collector.modifiers, collector.next_id)
        .with_s79_grading_from_recipe(&r)
}
