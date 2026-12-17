//! Multi-line structured formatting and summary generation for [`FilmRecipe`].

use crate::{
    constants::PERCENT_SCALE,
    recipe::{FilmRecipe, FocusPeakingColor, RecipeInputDomain, SensorLogMode, TonemapMode},
};

const LABEL_ON: &str = "On";
const LABEL_OFF: &str = "Off";

/// Human-readable `"On"` / `"Off"` toggle label for boolean recipe stages.
#[must_use]
pub const fn on_off_label(enabled: bool) -> &'static str {
    if enabled { LABEL_ON } else { LABEL_OFF }
}

/// Human-readable label for [`FilmRecipe::tonemap_mode`].
#[must_use]
pub const fn tonemap_mode_label(mode: TonemapMode) -> &'static str {
    mode.label()
}

/// Human-readable label for [`FilmRecipe::log_mode`].
#[must_use]
pub const fn log_mode_label(mode: SensorLogMode) -> &'static str {
    mode.label()
}

/// Human-readable label for [`FilmRecipe::peaking_color`].
#[must_use]
pub const fn peaking_color_label(color: FocusPeakingColor) -> &'static str {
    color.label()
}

/// Human-readable label for [`FilmRecipe::is_raw`].
#[must_use]
pub const fn input_type_label(domain: RecipeInputDomain) -> &'static str {
    domain.label()
}

const NANOS_PER_SEC_U64: u64 = 1_000_000_000;
const TENTHS_SEC_DIVISOR_U64: u64 = 100_000_000;
const NANOS_PER_MS_U64: u64 = 1_000_000;
const NANOS_PER_US_U64: u64 = 1_000;
const MIN_SHUTTER_DENOM: u64 = 2;
const MAX_SHUTTER_DENOM: u64 = 64_000;
const SHUTTER_FRACTION_TOLERANCE_PERCENT: u64 = 5;
const TENTHS_LIMIT: u64 = 10;
const HUNDREDTH_SCALE: f32 = 100.0;
const THOUSANDTH_FRACTION_THRESHOLD: f32 = 0.05;

fn format_float_2_or_3(val: f32) -> String {
    if (val * HUNDREDTH_SCALE).fract().abs() > THOUSANDTH_FRACTION_THRESHOLD {
        format!("{val:.3}")
    } else {
        format!("{val:.2}")
    }
}

fn format_unit_with_tenths(exposure_ns: u64, unit_ns: u64, suffix: &str) -> String {
    let whole = exposure_ns / unit_ns;
    let tenths_divisor = unit_ns / TENTHS_LIMIT;
    let tenths = ((exposure_ns % unit_ns) + tenths_divisor / 2) / tenths_divisor;
    if tenths == 0 {
        format!("{whole}{suffix}")
    } else if tenths >= TENTHS_LIMIT {
        format!("{}{suffix}", whole.saturating_add(1))
    } else {
        format!("{whole}.{tenths}{suffix}")
    }
}

/// Formats an exposure duration in nanoseconds into standard photographic shutter speed notation.
///
/// Examples:
/// - `15_625` ns -> `"1/64000s"`
/// - `16_666_666` ns -> `"1/60s"`
/// - `8_000_000` ns -> `"1/125s"`
/// - `8_333_333` ns -> `"1/120s"`
/// - `500_000_000` ns -> `"1/2s"`
/// - `1_000_000_000` ns -> `"1s"`
/// - `16_700_000` ns -> `"16.7ms"`
/// - `500` ns -> `"500ns"`
#[must_use]
pub fn format_exposure_time(exposure_ns: u64) -> String {
    if exposure_ns == 0 || exposure_ns > (i64::MAX as u64) {
        return "0s".to_string();
    }
    if exposure_ns >= NANOS_PER_SEC_U64 {
        return format_unit_with_tenths(exposure_ns, NANOS_PER_SEC_U64, "s");
    }

    // Try standard shutter fractional speeds (e.g., 1/2s .. 1/64000s)
    let rounded_denom = (NANOS_PER_SEC_U64 + exposure_ns / 2) / exposure_ns;
    if (MIN_SHUTTER_DENOM..=MAX_SHUTTER_DENOM).contains(&rounded_denom) {
        let expected_ns = NANOS_PER_SEC_U64 / rounded_denom;
        let diff_ns = exposure_ns.abs_diff(expected_ns);
        // Accept if within tolerance percent
        if diff_ns.saturating_mul(100)
            <= exposure_ns.saturating_mul(SHUTTER_FRACTION_TOLERANCE_PERCENT)
        {
            return format!("1/{rounded_denom}s");
        }
    }

    if exposure_ns >= TENTHS_SEC_DIVISOR_U64 {
        return format_unit_with_tenths(exposure_ns, NANOS_PER_SEC_U64, "s");
    }
    if exposure_ns >= NANOS_PER_MS_U64 {
        return format_unit_with_tenths(exposure_ns, NANOS_PER_MS_U64, "ms");
    }
    if exposure_ns >= NANOS_PER_US_U64 {
        return format_unit_with_tenths(exposure_ns, NANOS_PER_US_U64, "µs");
    }
    format!("{exposure_ns}ns")
}

impl FilmRecipe {
    fn summary_header_and_exposure(&self) -> String {
        let author_str = if self.author.trim().is_empty() {
            "Unknown"
        } else {
            self.author.trim()
        };
        let explanation = self.explanation();
        let desc_line = if explanation.is_empty() {
            String::new()
        } else {
            format!("Explanation: {explanation}\n")
        };
        let exp_str = format_exposure_time(self.exposure_time_ns);
        format!(
            "Recipe: {}\n\
             Author: {author_str}\n\
             Stock: {}\n\
             {desc_line}\
             ─ White Balance & Exposure ─\n\
               Temperature: {:.0}K | Tint: {:.1} | Smart AWB: {} | AWB Shift: {:+.0}K / {:+.1}\n\
               ISO: {} | Exposure Time: {exp_str} | Exp Comp: {:.2} EV | Default EV: {:+.2} EV | Smart AE: {}",
            self.name,
            self.film_stock
                .map_or("Custom", crate::presets::FilmStockId::display_name),
            self.temperature,
            self.tint,
            self.smart_awb,
            self.awb_shift_kelvin,
            self.awb_shift_tint,
            self.iso,
            self.exposure_compensation,
            self.default_exposure_ev,
            self.smart_exposure,
        )
    }

    fn summary_tone_and_color(&self) -> String {
        let midpoint_str = format_float_2_or_3(self.curves_midpoint);
        format!(
            "─ Tone & Contrast ─\n\
               Contrast: {:.2}× | Midpoint Pivot: {midpoint_str} | Shadows: {:.2} | Highlights: {:.2} | HDR: {:.2}\n\
               Curves RGB Toe: [{:.2}, {:.2}, {:.2}] | Shoulder: [{:.2}, {:.2}, {:.2}]\n\
               Tonemap Mode: {} | Local Tonemap: {:.0}%\n\
             ─ Color & Split Toning ─\n\
               Saturation: {:.2}× | Mono Filter: {} | Color Space: {} | Log Mode: {}\n\
               Split Shadows: {:.0}° (Sat: {:.0}%) | Split Highlights: {:.0}° (Sat: {:.0}%) | Balance: {:.2}",
            self.contrast,
            self.shadow_lift,
            self.highlight_rolloff,
            self.hdr_intensity,
            self.curves_toe_r,
            self.curves_toe_g,
            self.curves_toe_b,
            self.curves_shoulder_r,
            self.curves_shoulder_g,
            self.curves_shoulder_b,
            tonemap_mode_label(self.tonemap_mode),
            self.local_tonemap_strength * PERCENT_SCALE,
            self.saturation,
            self.mono_contrast_filter.label(),
            self.color_space.canonical_label(),
            log_mode_label(self.log_mode),
            self.split_shadow_hue,
            self.split_shadow_saturation * PERCENT_SCALE,
            self.split_highlight_hue,
            self.split_highlight_saturation * PERCENT_SCALE,
            self.split_balance,
        )
    }

    fn summary_optics_and_darkroom(&self) -> String {
        format!(
            "─ Grain, Halation & Optics ─\n\
               Grain: {:.0}% (Roughness: {:.2}, Correlation: {:.0}%, Format: {})\n\
               Halation: {:.0}% | Diffusion: {:.0}% | Light Leak: {:.0}% | Vignette: {:.0}%\n\
               Auto Lens: {} | Defringe: {:.0}% | Moiré: {:.0}% | Dehaze: {:+.2} | Headroom: +{:.2} EV\n\
               Aberration: {:.3} | Distortion: [{:.2}, {:.2}] | Clarity: {:.2} | Sharpening: {:.2}\n\
               Horizon Roll: {:+.1}° | Keystone: [Pitch: {:+.2}, Yaw: {:+.2}]\n\
               Flare Streak: {:.0}% ({}) | Ghosts: {:.0}% | Dispersion: {:.0}%\n\
               Aperture: {} | Desqueeze: {}\n\
               Framing: {} ({})\n\
             ─ Chemical Darkroom, Emulsion & Sensitometry ─\n\
               Toner: {} (Intensity: {:.0}%, Balance: {:.2})\n\
               H&D Zone Curve: Gamma {:.2} | Toe: {:.2} | Shoulder: {:.2}\n\
               Cross-Processing: {} | Sabattier Solarization: {} (Int: {:.0}%, Thresh: {:.2})\n\
               Bleach Bypass: {} ({:.0}%) | Infrared Emulsion: {} ({:.0}%)\n\
               DIR Coupler: {:.0}% | Negative Scan: {}",
            self.grain_amount * PERCENT_SCALE,
            self.grain_roughness,
            self.grain_color_correlation * PERCENT_SCALE,
            self.film_format_gauge.label(),
            self.halation_amount * PERCENT_SCALE,
            self.diffusion_amount * PERCENT_SCALE,
            self.light_leak_intensity * PERCENT_SCALE,
            self.vignette_amount * PERCENT_SCALE,
            self.lens_correction.label(),
            self.defringe_amount * PERCENT_SCALE,
            self.moire_suppression * PERCENT_SCALE,
            self.dehaze_amount,
            self.hdr_headroom,
            self.chromatic_aberration_amount,
            self.lens_distortion_amount,
            self.lens_distortion_k2,
            self.clarity,
            self.sharpening,
            self.horizon_roll_deg,
            self.keystone_pitch,
            self.keystone_yaw,
            self.flare_anamorphic_streak * PERCENT_SCALE,
            self.flare_streak_tint.label(),
            self.flare_ghost_intensity * PERCENT_SCALE,
            self.spectral_dispersion_amount * PERCENT_SCALE,
            self.aperture_blades.label(),
            self.desqueeze_ratio.label(),
            self.framing_mask.label(),
            self.framing_mask_mode.label(),
            self.darkroom_toner.label(),
            self.toner_intensity * PERCENT_SCALE,
            self.toner_balance,
            self.hd_gamma,
            self.hd_toe,
            self.hd_shoulder,
            self.cross_process_mode.label(),
            self.solarization_mode.label(),
            self.solarization_intensity * PERCENT_SCALE,
            self.solarization_threshold,
            self.bleach_bypass_mode.label(),
            self.bleach_bypass_intensity * PERCENT_SCALE,
            self.infrared_mode.label(),
            self.infrared_intensity * PERCENT_SCALE,
            self.dir_coupler_strength * PERCENT_SCALE,
            on_off_label(self.negative_scan_inversion),
        )
    }

    fn summary_hsl_and_sensor(&self) -> String {
        format!(
            "─ HSL Selective Color ─\n\
               Hue Shift:  [R:{:+.1}°, O:{:+.1}°, Y:{:+.1}°, G:{:+.1}°, A:{:+.1}°, B:{:+.1}°, P:{:+.1}°, M:{:+.1}°]\n\
               Saturation: [R:{:.2}, O:{:.2}, Y:{:.2}, G:{:.2}, C:{:.2}, B:{:.2}, P:{:.2}, M:{:.2}]\n\
               Luminance:  [R:{:.2}, O:{:.2}, Y:{:.2}, G:{:.2}, C:{:.2}, B:{:.2}, P:{:.2}, M:{:.2}]\n\
             ─ Sensor Calibration & Denoise ─\n\
               Black Level: {:.3} | Hot Pixel DPC: {:.2} | Green Balance: {:.2} | Capture Sharpening: {:.0}%\n\
               Denoise Luma: {:.2} | Denoise Chroma: {:.2} | Face Weight: {:.2}\n\
               Lens Shading: [{:.2}, {:.2}, {:.2}]",
            self.hsl_hue_red,
            self.hsl_hue_orange,
            self.hsl_hue_yellow,
            self.hsl_hue_green,
            self.hsl_hue_aqua,
            self.hsl_hue_blue,
            self.hsl_hue_purple,
            self.hsl_hue_magenta,
            self.hsl_sat_reds,
            self.hsl_sat_oranges,
            self.hsl_sat_yellows,
            self.hsl_sat_greens,
            self.hsl_sat_cyans,
            self.hsl_sat_blues,
            self.hsl_sat_purples,
            self.hsl_sat_magentas,
            self.hsl_lum_reds,
            self.hsl_lum_oranges,
            self.hsl_lum_yellows,
            self.hsl_lum_greens,
            self.hsl_lum_cyans,
            self.hsl_lum_blues,
            self.hsl_lum_purples,
            self.hsl_lum_magentas,
            self.black_level,
            self.dpc_threshold,
            self.gic_threshold,
            self.capture_sharpening * PERCENT_SCALE,
            self.denoise_luma,
            self.denoise_chroma,
            self.face_priority_weight,
            self.lens_shading_r,
            self.lens_shading_g,
            self.lens_shading_b,
        )
    }

    fn summary_monitoring_and_input(&self) -> String {
        let is_raw_label = input_type_label(self.is_raw);
        let peaking_label = peaking_color_label(self.peaking_color);
        format!(
            "─ Monitoring Aids & Input Pipeline ─\n\
               Input Type: {is_raw_label} | Time: {:.2}s\n\
               Focus Peaking: {:.0}% ({peaking_label}) | Zebras: {} | False Color: {}\n\
               Waveform Monitor: {}",
            self.time,
            self.peaking_sensitivity * PERCENT_SCALE,
            self.overlays.zebra_stripes_enabled,
            self.overlays.false_color_enabled,
            self.overlays.waveform_enabled,
        )
    }

    /// Returns a structured multi-line human-readable summary of the recipe parameters.
    #[must_use]
    pub fn parameter_summary(&self) -> String {
        format!(
            "{}\n{}\n{}\n{}\n{}",
            self.summary_header_and_exposure(),
            self.summary_tone_and_color(),
            self.summary_optics_and_darkroom(),
            self.summary_hsl_and_sensor(),
            self.summary_monitoring_and_input()
        )
    }
}

#[cfg(test)]
mod tests;
