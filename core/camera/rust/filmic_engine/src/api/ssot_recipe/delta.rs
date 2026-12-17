//! Exhaustive [`FilmRecipe`] transition label generator (`describe_recipe_edit_delta`).
//!
//! NOTE: Never declare module-level `const` items inside `src/api/**`.

use crate::{
    color_science::{
        bleach_bypass::BleachBypassMode, cross_processing::CrossProcessMode,
        solarization::SolarizationMode, toning::DarkroomToner, working_space::OutputColorSpace,
    },
    presets::FilmFormatGauge,
    recipe::{FilmRecipe, MonoContrastFilter, SensorLogMode, TonemapMode},
};

pub(super) const fn edit_delta_epsilon() -> f32 {
    1e-3
}
const fn ev_sign_epsilon() -> f32 {
    0.005
}
const fn temp_delta_epsilon_k() -> f32 {
    1.0
}
const fn tint_and_hue_delta_epsilon() -> f32 {
    0.5
}
const fn horizon_delta_epsilon_deg() -> f32 {
    0.05
}
const fn percent_scale_f32() -> f32 {
    100.0
}
const fn tenths_scale_f32() -> f32 {
    10.0
}
const fn nanos_per_second_f64() -> f64 {
    1_000_000_000.0
}

pub(super) fn f32_changed(prev: f32, next: f32, eps: f32) -> bool {
    (next - prev).abs() > eps
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped percentage value fits cleanly in i32"
)]
pub(super) fn to_percent(value: f32) -> i32 {
    (value * percent_scale_f32())
        .clamp(-100_000.0, 100_000.0)
        .round() as i32
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped rounded angle/kelvin/tint value fits cleanly in i32"
)]
fn to_rounded_i32(value: f32) -> i32 {
    value.clamp(-100_000.0, 100_000.0).round() as i32
}

pub(super) fn format_signed_percent(value: f32) -> String {
    let pct = to_percent(value);
    if pct > 0 {
        format!("+{pct}%")
    } else {
        format!("{pct}%")
    }
}

fn format_signed_int(value: i32) -> String {
    if value > 0 {
        format!("+{value}")
    } else {
        value.to_string()
    }
}

fn format_signed_degrees(angle: f32) -> String {
    let deg = to_rounded_i32(angle);
    if deg > 0 {
        format!("+{deg}°")
    } else {
        format!("{deg}°")
    }
}

fn format_signed_tenths_degrees(angle: f32) -> String {
    let rounded = (angle * tenths_scale_f32()).round() / tenths_scale_f32();
    let clean = if rounded == 0.0 { 0.0 } else { rounded };
    if clean > 0.0 {
        format!("+{clean:.1}°")
    } else {
        format!("{clean:.1}°")
    }
}

pub(super) fn format_signed_ev_label(prefix: &str, value: f32) -> String {
    let sign = if value > ev_sign_epsilon() {
        "+"
    } else if value < -ev_sign_epsilon() {
        "-"
    } else {
        "±"
    };
    format!("{prefix} {sign}{:.1} EV", value.abs())
}

#[expect(
    clippy::cast_precision_loss,
    reason = "exposure duration in ns converted to seconds for display formatting"
)]
fn format_shutter_ns(exposure_time_ns: u64) -> String {
    if exposure_time_ns == 0 {
        return "Auto".to_string();
    }
    let seconds = (exposure_time_ns as f64) / nanos_per_second_f64();
    if seconds >= 0.95 {
        format!("{seconds:.0}\"")
    } else {
        let denom = (1.0 / seconds).round().max(1.0);
        format!("1/{denom:.0}")
    }
}

const fn tonemap_mode_label(mode: TonemapMode) -> &'static str {
    match mode {
        TonemapMode::AgX => "AgX",
        TonemapMode::Aces => "ACES Filmic",
        TonemapMode::Reinhard => "Reinhard",
        TonemapMode::Sigmoid => "Sigmoid",
    }
}

const fn log_mode_label(mode: SensorLogMode) -> &'static str {
    match mode {
        SensorLogMode::LinearScene => "Linear",
        SensorLogMode::FilmicLog2 => "Studio Log 2",
        SensorLogMode::AcesCct => "ACEScct",
    }
}

const fn color_space_label(space: OutputColorSpace) -> &'static str {
    space.canonical_label()
}

const fn darkroom_toner_label(toner: DarkroomToner) -> &'static str {
    match toner {
        DarkroomToner::None => "None (Neutral Silver)",
        DarkroomToner::Selenium => "Selenium (Ag₂Se)",
        DarkroomToner::Sepia => "Sepia Sulfide (Ag₂S)",
        DarkroomToner::Cyanotype => "Cyanotype Prussian Blue",
        DarkroomToner::PlatinumPalladium => "Platinum / Palladium (Pt/Pd)",
        DarkroomToner::GoldChloride => "Gold Chloride (AuCl₃)",
    }
}

const fn cross_process_label(mode: CrossProcessMode) -> &'static str {
    match mode {
        CrossProcessMode::None => "Standard Processing",
        CrossProcessMode::E6InC41 => "E-6 in C-41 (Slide in Color Neg)",
        CrossProcessMode::C41InE6 => "C-41 in E-6 (Color Neg in Slide)",
        CrossProcessMode::ColorChrome => "Color Chrome (Sub-Surface Dye)",
        CrossProcessMode::ColorChromeBlue => "Color Chrome FX Blue (Sky Depth)",
        CrossProcessMode::LumaSkinPro => CrossProcessMode::LumaSkinPro.label(),
    }
}

const fn bleach_bypass_label(mode: BleachBypassMode) -> &'static str {
    match mode {
        BleachBypassMode::None => "None (Standard Bleach)",
        BleachBypassMode::Subtle25 => "Subtle 25% (ENR Silver)",
        BleachBypassMode::Moderate50 => "Moderate 50% (Silver Matte)",
        BleachBypassMode::Full100 => "Full 100% Bleach Bypass",
    }
}

const fn solarization_label(mode: SolarizationMode) -> &'static str {
    match mode {
        SolarizationMode::None => "Disabled",
        SolarizationMode::Subtle => "Subtle Sabattier",
        SolarizationMode::Dramatic => "Dramatic Sabattier",
    }
}

const fn mono_filter_dart_name(filter: MonoContrastFilter) -> &'static str {
    match filter {
        MonoContrastFilter::None => "none",
        MonoContrastFilter::Yellow => "yellow",
        MonoContrastFilter::Orange => "orange",
        MonoContrastFilter::Red => "red",
        MonoContrastFilter::Green => "green",
    }
}

const fn film_format_gauge_label(gauge: FilmFormatGauge) -> &'static str {
    gauge.label()
}

fn describe_primary_tone_and_color(prev: &FilmRecipe, next: &FilmRecipe) -> Option<String> {
    let eps = edit_delta_epsilon();
    if f32_changed(prev.exposure_compensation, next.exposure_compensation, eps) {
        return Some(format_signed_ev_label(
            "Exposure",
            next.exposure_compensation,
        ));
    }
    if f32_changed(prev.contrast, next.contrast, eps) {
        return Some(format!("Contrast {:.2}×", next.contrast));
    }
    if f32_changed(prev.highlight_rolloff, next.highlight_rolloff, eps) {
        return Some(format!(
            "Highlights {}%",
            to_percent(next.highlight_rolloff)
        ));
    }
    if f32_changed(prev.shadow_lift, next.shadow_lift, eps) {
        return Some(format!("Shadows {}%", to_percent(next.shadow_lift)));
    }
    if f32_changed(prev.curves_midpoint, next.curves_midpoint, eps) {
        return Some(format!("Pivot {:.2}", next.curves_midpoint));
    }
    if f32_changed(
        prev.local_tonemap_strength,
        next.local_tonemap_strength,
        eps,
    ) {
        return Some(format!(
            "Local Microcontrast {}%",
            to_percent(next.local_tonemap_strength)
        ));
    }
    if f32_changed(prev.hdr_intensity, next.hdr_intensity, eps) {
        return Some(format!("HDR {}%", to_percent(next.hdr_intensity)));
    }
    if (next.temperature - prev.temperature).abs() >= temp_delta_epsilon_k() {
        return Some(format!("Temp {}K", to_rounded_i32(next.temperature)));
    }
    if (next.tint - prev.tint).abs() >= tint_and_hue_delta_epsilon() {
        return Some(format!(
            "Tint {}",
            format_signed_int(to_rounded_i32(next.tint))
        ));
    }
    if f32_changed(prev.saturation, next.saturation, eps) {
        return Some(format!("Master Sat {:.2}×", next.saturation));
    }
    if next.tonemap_mode != prev.tonemap_mode {
        return Some(format!(
            "Tonemap · {}",
            tonemap_mode_label(next.tonemap_mode)
        ));
    }
    if next.log_mode != prev.log_mode {
        return Some(format!("Profile · {}", log_mode_label(next.log_mode)));
    }
    if next.color_space != prev.color_space {
        return Some(format!("Gamut · {}", color_space_label(next.color_space)));
    }
    None
}

fn describe_grain_and_split_toning(prev: &FilmRecipe, next: &FilmRecipe) -> Option<String> {
    let eps = edit_delta_epsilon();
    if f32_changed(prev.grain_amount, next.grain_amount, eps) {
        return Some(format!("Grain Strength {}%", to_percent(next.grain_amount)));
    }
    if f32_changed(prev.grain_roughness, next.grain_roughness, eps) {
        return Some(format!("Grain Size {:.2}", next.grain_roughness));
    }
    if f32_changed(
        prev.grain_color_correlation,
        next.grain_color_correlation,
        eps,
    ) {
        return Some(format!(
            "Dye Correlation {}%",
            to_percent(next.grain_color_correlation)
        ));
    }
    if f32_changed(prev.vignette_amount, next.vignette_amount, eps) {
        return Some(format!("Vignette {}%", to_percent(next.vignette_amount)));
    }
    if f32_changed(prev.vignette_midpoint, next.vignette_midpoint, eps) {
        return Some(format!(
            "Vignette Midpoint {}%",
            to_percent(next.vignette_midpoint)
        ));
    }
    if f32_changed(prev.vignette_feather, next.vignette_feather, eps) {
        return Some(format!(
            "Vignette Feather {}%",
            to_percent(next.vignette_feather)
        ));
    }
    if f32_changed(prev.halation_amount, next.halation_amount, eps) {
        return Some(format!("Halation {}%", to_percent(next.halation_amount)));
    }
    if f32_changed(prev.clarity, next.clarity, eps) {
        return Some(format!("Clarity {}", format_signed_percent(next.clarity)));
    }
    if f32_changed(prev.sharpening, next.sharpening, eps) {
        return Some(format!("Sharpening {:.2}", next.sharpening));
    }
    if (next.split_shadow_hue - prev.split_shadow_hue).abs() >= tint_and_hue_delta_epsilon() {
        return Some(format!(
            "Shadow Hue {}°",
            to_rounded_i32(next.split_shadow_hue)
        ));
    }
    if f32_changed(
        prev.split_shadow_saturation,
        next.split_shadow_saturation,
        eps,
    ) {
        return Some(format!(
            "Shadow Sat {}%",
            to_percent(next.split_shadow_saturation)
        ));
    }
    if (next.split_highlight_hue - prev.split_highlight_hue).abs() >= tint_and_hue_delta_epsilon() {
        return Some(format!(
            "Highlight Hue {}°",
            to_rounded_i32(next.split_highlight_hue)
        ));
    }
    if f32_changed(
        prev.split_highlight_saturation,
        next.split_highlight_saturation,
        eps,
    ) {
        return Some(format!(
            "Highlight Sat {}%",
            to_percent(next.split_highlight_saturation)
        ));
    }
    if f32_changed(prev.split_balance, next.split_balance, eps) {
        return Some(format!(
            "Split Balance {}",
            format_signed_percent(next.split_balance)
        ));
    }
    None
}

fn has_optical_character_change(prev: &FilmRecipe, next: &FilmRecipe, eps: f32) -> bool {
    f32_changed(
        prev.lens_distortion_amount,
        next.lens_distortion_amount,
        eps,
    ) || f32_changed(prev.lens_distortion_k2, next.lens_distortion_k2, eps)
        || f32_changed(
            prev.chromatic_aberration_amount,
            next.chromatic_aberration_amount,
            eps,
        )
        || f32_changed(
            prev.flare_anamorphic_streak,
            next.flare_anamorphic_streak,
            eps,
        )
        || next.flare_streak_tint != prev.flare_streak_tint
        || f32_changed(prev.flare_ghost_intensity, next.flare_ghost_intensity, eps)
        || f32_changed(
            prev.spectral_dispersion_amount,
            next.spectral_dispersion_amount,
            eps,
        )
        || next.aperture_blades != prev.aperture_blades
        || f32_changed(prev.light_leak_intensity, next.light_leak_intensity, eps)
}

fn describe_darkroom_and_optics(prev: &FilmRecipe, next: &FilmRecipe) -> Option<String> {
    let eps = edit_delta_epsilon();
    if next.darkroom_toner != prev.darkroom_toner {
        return Some(format!(
            "Toner · {}",
            darkroom_toner_label(next.darkroom_toner)
        ));
    }
    if f32_changed(prev.toner_intensity, next.toner_intensity, eps) {
        return Some(format!(
            "Toner Intensity {}%",
            to_percent(next.toner_intensity)
        ));
    }
    if f32_changed(prev.toner_balance, next.toner_balance, eps) {
        return Some(format!(
            "Toner Balance {}",
            format_signed_percent(next.toner_balance)
        ));
    }
    if next.cross_process_mode != prev.cross_process_mode {
        return Some(format!(
            "Chemistry · {}",
            cross_process_label(next.cross_process_mode)
        ));
    }
    if next.bleach_bypass_mode != prev.bleach_bypass_mode
        || f32_changed(
            prev.bleach_bypass_intensity,
            next.bleach_bypass_intensity,
            eps,
        )
    {
        return Some(format!(
            "Bleach Bypass · {}",
            bleach_bypass_label(next.bleach_bypass_mode)
        ));
    }
    if next.solarization_mode != prev.solarization_mode
        || f32_changed(
            prev.solarization_intensity,
            next.solarization_intensity,
            eps,
        )
        || f32_changed(
            prev.solarization_threshold,
            next.solarization_threshold,
            eps,
        )
    {
        return Some(format!(
            "Solarization · {}",
            solarization_label(next.solarization_mode)
        ));
    }
    if next.framing_mask != prev.framing_mask {
        return Some(format!("Aspect · {}", next.framing_mask.short_label()));
    }
    if next.desqueeze_ratio != prev.desqueeze_ratio {
        return Some(format!(
            "Anamorphic · {}",
            next.desqueeze_ratio.short_label()
        ));
    }
    if next.mono_contrast_filter != prev.mono_contrast_filter {
        return Some(format!(
            "Contrast Filter · {}",
            mono_filter_dart_name(next.mono_contrast_filter)
        ));
    }
    if next.infrared_mode != prev.infrared_mode
        || f32_changed(prev.infrared_intensity, next.infrared_intensity, eps)
    {
        return Some(format!("IR Wood {}%", to_percent(next.infrared_intensity)));
    }
    if has_optical_character_change(prev, next, eps) {
        return Some("Optical Character".to_string());
    }
    None
}

fn describe_format_coupler_and_geometry(prev: &FilmRecipe, next: &FilmRecipe) -> Option<String> {
    let eps = edit_delta_epsilon();
    if next.film_format_gauge != prev.film_format_gauge {
        return Some(format!(
            "Film Format · {}",
            film_format_gauge_label(next.film_format_gauge)
        ));
    }
    if f32_changed(prev.dir_coupler_strength, next.dir_coupler_strength, eps) {
        return Some(format!(
            "Edge Acutance {}%",
            to_percent(next.dir_coupler_strength)
        ));
    }
    if next.negative_scan_inversion != prev.negative_scan_inversion {
        let status = if next.negative_scan_inversion {
            "On"
        } else {
            "Off"
        };
        return Some(format!("Negative Scan {status}"));
    }
    if f32_changed(
        prev.horizon_roll_deg,
        next.horizon_roll_deg,
        horizon_delta_epsilon_deg(),
    ) {
        return Some(format!(
            "Horizon {}",
            format_signed_tenths_degrees(next.horizon_roll_deg)
        ));
    }
    if f32_changed(prev.keystone_pitch, next.keystone_pitch, eps) {
        return Some(format!(
            "Vertical Tilt {}",
            format_signed_percent(next.keystone_pitch)
        ));
    }
    if f32_changed(prev.keystone_yaw, next.keystone_yaw, eps) {
        return Some(format!(
            "Horizontal Tilt {}",
            format_signed_percent(next.keystone_yaw)
        ));
    }
    if f32_changed(prev.capture_sharpening, next.capture_sharpening, eps) {
        return Some(format!(
            "Capture Detail {}%",
            to_percent(next.capture_sharpening)
        ));
    }
    None
}

#[derive(Clone, Copy)]
struct HslBandDelta {
    label: &'static str,
    prev_hue: f32,
    next_hue: f32,
    prev_sat: f32,
    next_sat: f32,
    prev_lum: f32,
    next_lum: f32,
}

fn describe_hsl_bands(prev: &FilmRecipe, next: &FilmRecipe) -> Option<String> {
    let eps = edit_delta_epsilon();
    let bands = [
        HslBandDelta {
            label: "Red",
            prev_hue: prev.hsl_hue_red,
            next_hue: next.hsl_hue_red,
            prev_sat: prev.hsl_sat_reds,
            next_sat: next.hsl_sat_reds,
            prev_lum: prev.hsl_lum_reds,
            next_lum: next.hsl_lum_reds,
        },
        HslBandDelta {
            label: "Orange",
            prev_hue: prev.hsl_hue_orange,
            next_hue: next.hsl_hue_orange,
            prev_sat: prev.hsl_sat_oranges,
            next_sat: next.hsl_sat_oranges,
            prev_lum: prev.hsl_lum_oranges,
            next_lum: next.hsl_lum_oranges,
        },
        HslBandDelta {
            label: "Yellow",
            prev_hue: prev.hsl_hue_yellow,
            next_hue: next.hsl_hue_yellow,
            prev_sat: prev.hsl_sat_yellows,
            next_sat: next.hsl_sat_yellows,
            prev_lum: prev.hsl_lum_yellows,
            next_lum: next.hsl_lum_yellows,
        },
        HslBandDelta {
            label: "Green",
            prev_hue: prev.hsl_hue_green,
            next_hue: next.hsl_hue_green,
            prev_sat: prev.hsl_sat_greens,
            next_sat: next.hsl_sat_greens,
            prev_lum: prev.hsl_lum_greens,
            next_lum: next.hsl_lum_greens,
        },
        HslBandDelta {
            label: "Cyan",
            prev_hue: prev.hsl_hue_aqua,
            next_hue: next.hsl_hue_aqua,
            prev_sat: prev.hsl_sat_cyans,
            next_sat: next.hsl_sat_cyans,
            prev_lum: prev.hsl_lum_cyans,
            next_lum: next.hsl_lum_cyans,
        },
        HslBandDelta {
            label: "Blue",
            prev_hue: prev.hsl_hue_blue,
            next_hue: next.hsl_hue_blue,
            prev_sat: prev.hsl_sat_blues,
            next_sat: next.hsl_sat_blues,
            prev_lum: prev.hsl_lum_blues,
            next_lum: next.hsl_lum_blues,
        },
        HslBandDelta {
            label: "Purple",
            prev_hue: prev.hsl_hue_purple,
            next_hue: next.hsl_hue_purple,
            prev_sat: prev.hsl_sat_purples,
            next_sat: next.hsl_sat_purples,
            prev_lum: prev.hsl_lum_purples,
            next_lum: next.hsl_lum_purples,
        },
        HslBandDelta {
            label: "Magenta",
            prev_hue: prev.hsl_hue_magenta,
            next_hue: next.hsl_hue_magenta,
            prev_sat: prev.hsl_sat_magentas,
            next_sat: next.hsl_sat_magentas,
            prev_lum: prev.hsl_lum_magentas,
            next_lum: next.hsl_lum_magentas,
        },
    ];
    for b in bands {
        if (b.next_hue - b.prev_hue).abs() >= tint_and_hue_delta_epsilon() {
            return Some(format!(
                "{} Hue {}",
                b.label,
                format_signed_degrees(b.next_hue)
            ));
        }
        if f32_changed(b.prev_sat, b.next_sat, eps) {
            return Some(format!(
                "{} Sat {}",
                b.label,
                format_signed_percent(b.next_sat)
            ));
        }
        if f32_changed(b.prev_lum, b.next_lum, eps) {
            return Some(format!(
                "{} Lum {}",
                b.label,
                format_signed_percent(b.next_lum)
            ));
        }
    }
    None
}

fn describe_sensor_and_curves(prev: &FilmRecipe, next: &FilmRecipe) -> Option<String> {
    let eps = edit_delta_epsilon();
    if next.iso != prev.iso {
        return Some(format!("ISO {}", next.iso));
    }
    if f32_changed(prev.denoise_chroma, next.denoise_chroma, eps) {
        return Some(format!("Chroma NR {}%", to_percent(next.denoise_chroma)));
    }
    if f32_changed(prev.denoise_luma, next.denoise_luma, eps) {
        return Some(format!("Luma NR {}%", to_percent(next.denoise_luma)));
    }
    if f32_changed(prev.black_level, next.black_level, eps) {
        return Some(format!("Black Level {:.3}", next.black_level));
    }
    if f32_changed(prev.dpc_threshold, next.dpc_threshold, eps)
        || f32_changed(prev.gic_threshold, next.gic_threshold, eps)
        || f32_changed(prev.lens_shading_r, next.lens_shading_r, eps)
        || f32_changed(prev.lens_shading_g, next.lens_shading_g, eps)
        || f32_changed(prev.lens_shading_b, next.lens_shading_b, eps)
        || f32_changed(prev.face_priority_weight, next.face_priority_weight, eps)
    {
        return Some("RAW Sensor Calibration".to_string());
    }
    if f32_changed(prev.hd_gamma, next.hd_gamma, eps)
        || f32_changed(prev.hd_toe, next.hd_toe, eps)
        || f32_changed(prev.hd_shoulder, next.hd_shoulder, eps)
        || f32_changed(prev.curves_toe_r, next.curves_toe_r, eps)
        || f32_changed(prev.curves_toe_g, next.curves_toe_g, eps)
        || f32_changed(prev.curves_toe_b, next.curves_toe_b, eps)
        || f32_changed(prev.curves_shoulder_r, next.curves_shoulder_r, eps)
        || f32_changed(prev.curves_shoulder_g, next.curves_shoulder_g, eps)
        || f32_changed(prev.curves_shoulder_b, next.curves_shoulder_b, eps)
    {
        return Some("Sensitometry H&D Curve".to_string());
    }
    None
}

fn describe_extended_finishing_and_meta(prev: &FilmRecipe, next: &FilmRecipe) -> Option<String> {
    let eps = edit_delta_epsilon();
    if f32_changed(prev.defringe_amount, next.defringe_amount, eps) {
        return Some(format!("Defringe {}%", to_percent(next.defringe_amount)));
    }
    if f32_changed(prev.moire_suppression, next.moire_suppression, eps) {
        return Some(format!("Moiré {}%", to_percent(next.moire_suppression)));
    }
    if f32_changed(prev.diffusion_amount, next.diffusion_amount, eps) {
        return Some(format!("Diffusion {}%", to_percent(next.diffusion_amount)));
    }
    if f32_changed(prev.dehaze_amount, next.dehaze_amount, eps) {
        return Some(format!(
            "Dehaze {}",
            format_signed_percent(next.dehaze_amount)
        ));
    }
    if f32_changed(prev.hdr_headroom, next.hdr_headroom, eps) {
        return Some(format!("HDR Headroom +{:.1} EV", next.hdr_headroom));
    }
    if next.lens_correction != prev.lens_correction {
        return Some(format!(
            "Lens Correction · {}",
            next.lens_correction.label()
        ));
    }
    if (next.awb_shift_kelvin - prev.awb_shift_kelvin).abs() >= temp_delta_epsilon_k() {
        return Some(format!(
            "AWB Shift {}K",
            format_signed_int(to_rounded_i32(next.awb_shift_kelvin))
        ));
    }
    if (next.awb_shift_tint - prev.awb_shift_tint).abs() >= tint_and_hue_delta_epsilon() {
        return Some(format!(
            "AWB Tint {}",
            format_signed_int(to_rounded_i32(next.awb_shift_tint))
        ));
    }
    if f32_changed(prev.default_exposure_ev, next.default_exposure_ev, eps) {
        return Some(format_signed_ev_label(
            "Default EV",
            next.default_exposure_ev,
        ));
    }
    if next.smart_awb != prev.smart_awb {
        return Some(format!(
            "AWB · {}",
            if next.smart_awb { "Auto" } else { "Manual" }
        ));
    }
    if next.smart_exposure != prev.smart_exposure {
        return Some(format!(
            "Exposure · {}",
            if next.smart_exposure {
                "Auto"
            } else {
                "Manual"
            }
        ));
    }
    if next.framing_mask_mode != prev.framing_mask_mode {
        return Some(format!("Mask Opacity · {}", next.framing_mask_mode.label()));
    }
    if next.exposure_time_ns != prev.exposure_time_ns {
        return Some(format!(
            "Shutter {}",
            format_shutter_ns(next.exposure_time_ns)
        ));
    }
    let prev_m = prev.color_matrix_array();
    let next_m = next.color_matrix_array();
    if prev_m
        .iter()
        .zip(next_m.iter())
        .any(|(&a, &b)| f32_changed(a, b, eps))
    {
        return Some("Color Matrix".to_string());
    }
    if let Some(ext_label) = describe_grading_extension_delta(prev, next, eps) {
        return Some(ext_label);
    }
    if next.name != prev.name && !next.name.is_empty() {
        return Some(format!("Recipe · {}", next.name));
    }
    if next.film_stock != prev.film_stock {
        return Some(format!(
            "Stock · {}",
            next.film_stock
                .map_or("Custom", crate::presets::FilmStockId::display_name)
        ));
    }
    if next.description != prev.description || next.author != prev.author {
        return Some("Recipe Metadata".to_string());
    }
    None
}

fn describe_grading_extension_delta(
    prev: &FilmRecipe,
    next: &FilmRecipe,
    eps: f32,
) -> Option<String> {
    if f32_changed(prev.stock_intensity, next.stock_intensity, eps) {
        return Some(format!(
            "Stock Strength {}%",
            to_percent(next.stock_intensity)
        ));
    }
    if next.color_balance_three_way != prev.color_balance_three_way {
        return Some("Color Balance Wheels".to_string());
    }
    if next.color_slices != prev.color_slices {
        let count = next.color_slices.len();
        return Some(if count == 0 {
            "Clear Color Slices".to_string()
        } else {
            format!("Color Editor ({count})")
        });
    }
    if next.spot_heals != prev.spot_heals {
        let count = next.spot_heals.len();
        return Some(if count == 0 {
            "Clear Spot Removals".to_string()
        } else {
            format!("Object Removal ({count})")
        });
    }
    if next.local_layers != prev.local_layers {
        let count = next.local_layers.len();
        return Some(if count == 0 {
            "Clear Local Masks".to_string()
        } else {
            format!("Local Masks ({count})")
        });
    }
    None
}

pub(super) fn describe_recipe_edit_delta_impl(previous: &FilmRecipe, next: &FilmRecipe) -> String {
    if let Some(label) = describe_primary_tone_and_color(previous, next)
        .or_else(|| describe_grain_and_split_toning(previous, next))
        .or_else(|| describe_darkroom_and_optics(previous, next))
        .or_else(|| describe_format_coupler_and_geometry(previous, next))
        .or_else(|| describe_hsl_bands(previous, next))
        .or_else(|| describe_sensor_and_curves(previous, next))
        .or_else(|| super::delta_s79::describe_s79_grading_delta(previous, next))
        .or_else(|| describe_extended_finishing_and_meta(previous, next))
    {
        return label;
    }
    let fallback_name = if next.name.is_empty() {
        "Recipe"
    } else {
        next.name.as_str()
    };
    format!("Adjust {fallback_name}")
}
