//! Recipe diffing and parameter comparison engine for `.filmic` recipe documents.

mod format;
#[macro_use]
mod sections;
mod sections_optics_and_darkroom;
mod sections_s79;

use serde::{Deserialize, Serialize};

use crate::recipe::{FilmRecipe, MonitoringOverlays};

pub(crate) const FLOAT_DIFF_EPSILON: f32 = 1e-4;

/// Total number of individual parameter fields compared by [`compute_recipe_diff`] (151 fields:
/// all 148 non-overlay fields of [`FilmRecipe`] plus the 3 flattened [`MonitoringOverlays`] flags).
pub const TOTAL_RECIPE_PARAMETERS: usize = 151;

/// Compile-time exhaustiveness guard: fails compilation whenever a field is added to or renamed on
/// [`FilmRecipe`] or [`MonitoringOverlays`] until `recipe_diff` and [`TOTAL_RECIPE_PARAMETERS`] are
/// updated in lockstep.
fn assert_recipe_diff_tracks_all_fields(recipe: &FilmRecipe) {
    macro_rules! verify_exhaustive {
        (
            fields: [ $($field:ident),* $(,)? ],
            overlays: [ $($ov:ident),* $(,)? ],
        ) => {
            let FilmRecipe {
                $($field: _,)*
                overlays: MonitoringOverlays { $($ov: _,)* },
            } = recipe;
        };
    }

    verify_exhaustive!(
        fields: [
            smart_awb, temperature, tint, smart_exposure, shadow_lift, highlight_rolloff,
            saturation, contrast, clarity, sharpening, denoise_chroma, denoise_luma,
            face_priority_weight, vignette_amount, hdr_intensity, curves_midpoint,
            light_leak_intensity, halation_amount, grain_amount, grain_roughness,
            grain_color_correlation, chromatic_aberration_amount, lens_distortion_amount, iso,
            exposure_time_ns, exposure_compensation, film_stock, color_matrix, name, author,
            description, peaking_sensitivity, peaking_color, curves_toe_r, curves_toe_g,
            curves_toe_b, curves_shoulder_r, curves_shoulder_g, curves_shoulder_b, hsl_sat_reds,
            hsl_sat_oranges, hsl_sat_yellows, hsl_sat_greens, hsl_sat_cyans, hsl_sat_blues,
            hsl_sat_purples, hsl_sat_magentas, hsl_lum_reds, hsl_lum_oranges, hsl_lum_yellows,
            hsl_lum_greens, hsl_lum_cyans, hsl_lum_blues, hsl_lum_purples, hsl_lum_magentas,
            split_shadow_hue, split_shadow_saturation, split_highlight_hue,
            split_highlight_saturation, split_balance, time, log_mode, tonemap_mode, black_level,
            is_raw, color_space, dpc_threshold, gic_threshold, lens_shading_r, lens_shading_g,
            lens_shading_b, local_tonemap_strength, mono_contrast_filter, flare_anamorphic_streak,
            flare_streak_tint, flare_ghost_intensity, spectral_dispersion_amount, aperture_blades,
            lens_distortion_k2, desqueeze_ratio, framing_mask, framing_mask_mode, darkroom_toner,
            toner_intensity, toner_balance, hd_gamma, hd_toe, hd_shoulder, cross_process_mode,
            solarization_mode, solarization_intensity, solarization_threshold, bleach_bypass_mode,
            bleach_bypass_intensity, infrared_mode, infrared_intensity, hsl_hue_red,
            hsl_hue_orange, hsl_hue_yellow, hsl_hue_green, hsl_hue_aqua, hsl_hue_blue,
            hsl_hue_purple, hsl_hue_magenta, film_format_gauge, capture_sharpening,
            dir_coupler_strength, negative_scan_inversion, horizon_roll_deg, keystone_pitch,
            keystone_yaw, default_exposure_ev, awb_shift_kelvin, awb_shift_tint, defringe_amount,
            moire_suppression, diffusion_amount, dehaze_amount, hdr_headroom, lens_correction,
            stock_intensity, color_balance_three_way, color_slices, spot_heals, local_layers,
            optical_mist_profile, optical_mist_strength, optical_mist_scale, optical_mist_warmth,
            spectral_glass_filter, spectral_custom_filter, negative_scan_config, dir_coupler_mode,
            spectral_emulsion_mode, spectral_enlarger_config, halation_bounces,
            halation_energy_conserving, halation_highlight_boost, color_curves, gamut_warning_space, channel_isolation_mode,
            dehaze_mode, graduated_nd, local_contrast_mode, local_laplacian_config,
            highlight_reconstruct, vignette_midpoint, vignette_feather,
        ],
        overlays: [zebra_stripes_enabled, false_color_enabled, waveform_enabled],
    );
}

/// Delta representation for a single parameter difference between two recipes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ParameterDelta {
    /// Floating-point value change with computed delta (`new - old`).
    Float { old: f32, new: f32, delta: f32 },
    /// Percentage value change in `[0.0, 100.0]%` with computed delta in percentage points (`(new - old) * 100.0`).
    Percent { old: f32, new: f32, delta: f32 },
    /// Unsigned integer (32-bit) value change.
    Uint32 { old: u32, new: u32 },
    /// Boolean flag change.
    Bool { old: bool, new: bool },
    /// Text / string field change.
    Text { old: String, new: String },
    /// Enumeration variant change.
    Enum { old: String, new: String },
    /// 4×4 Affine color matrix change.
    Matrix { changed_elements: usize },
}

/// A single parameter difference categorized by functional section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParameterDifference {
    /// Human-readable parameter name.
    pub parameter_name: String,
    /// Categorical grouping (e.g. `"White Balance"`, `"Tone & Contrast"`).
    pub category: String,
    /// Detailed delta payload.
    pub delta: ParameterDelta,
}

/// Structured diff result between two [`FilmRecipe`] instances.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecipeDiff {
    /// Base recipe name.
    pub recipe_a_name: String,
    /// Target recipe name.
    pub recipe_b_name: String,
    /// List of parameter differences.
    pub differences: Vec<ParameterDifference>,
    /// Number of parameters that are identical.
    pub unchanged_count: usize,
}

/// Compares two [`FilmRecipe`] instances across all parameters and returns a [`RecipeDiff`].
#[must_use]
pub fn compute_recipe_diff(a: &FilmRecipe, b: &FilmRecipe) -> RecipeDiff {
    assert_recipe_diff_tracks_all_fields(a);
    let mut differences = Vec::new();
    let mut unchanged_count = 0usize;

    sections::diff_metadata(a, b, &mut differences, &mut unchanged_count);
    sections::diff_white_balance_and_tone(a, b, &mut differences, &mut unchanged_count);
    sections::diff_color_and_curves(a, b, &mut differences, &mut unchanged_count);
    sections::diff_hsl(a, b, &mut differences, &mut unchanged_count);
    sections_optics_and_darkroom::diff_split_toning_and_optics(
        a,
        b,
        &mut differences,
        &mut unchanged_count,
    );
    sections_optics_and_darkroom::diff_sensor_and_monitoring(
        a,
        b,
        &mut differences,
        &mut unchanged_count,
    );
    sections_optics_and_darkroom::diff_darkroom_and_density(
        a,
        b,
        &mut differences,
        &mut unchanged_count,
    );
    sections_s79::diff_wave_s79_extensions(a, b, &mut differences, &mut unchanged_count);
    debug_assert_eq!(
        differences.len() + unchanged_count,
        TOTAL_RECIPE_PARAMETERS,
        "compute_recipe_diff field accounting drifted from TOTAL_RECIPE_PARAMETERS"
    );

    RecipeDiff {
        recipe_a_name: display_recipe_name(&a.name, "Recipe A"),
        recipe_b_name: display_recipe_name(&b.name, "Recipe B"),
        differences,
        unchanged_count,
    }
}

fn display_recipe_name(name: &str, fallback: &str) -> String {
    if name.is_empty() {
        fallback.to_string()
    } else {
        name.to_string()
    }
}

#[cfg(test)]
mod tests;
