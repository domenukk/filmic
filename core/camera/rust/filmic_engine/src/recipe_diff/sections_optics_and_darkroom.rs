//! Split toning, optics, perspective keystone, sensor calibration, monitoring, and darkroom
//! sensitometry comparison helpers for recipe diffing.

use super::{
    FLOAT_DIFF_EPSILON, ParameterDelta, ParameterDifference,
    sections::{
        CAT_BLEACH_BYPASS, CAT_CHEMICAL_TONING, CAT_GRAIN_OPTICS, CAT_INFRARED, CAT_MONITORING,
        CAT_SENSITOMETRY, CAT_SENSOR_DENOISE, CAT_SOLARIZATION, CAT_SPLIT_TONING,
    },
};
use crate::{
    color_science::{
        bleach_bypass::BleachBypassMode, cross_processing::CrossProcessMode,
        infrared::InfraredMode, solarization::SolarizationMode, toning::DarkroomToner,
    },
    optics::types::{
        AnamorphicCoating, AnamorphicDesqueeze, ApertureBladeCount, FramingAspectRatio,
        FramingMaskOpacity,
    },
    presets::FilmFormatGauge,
    recipe::FilmRecipe,
    recipe_summary::{input_type_label, on_off_label, peaking_color_label},
};

const PARAM_FILM_FORMAT_GAUGE: &str = "Film Format Gauge";
const PARAM_HORIZON_ROLL_DEG: &str = "Horizon Roll (°)";
const PARAM_KEYSTONE_PITCH: &str = "Keystone Pitch";
const PARAM_KEYSTONE_YAW: &str = "Keystone Yaw";
const PARAM_CAPTURE_SHARPENING: &str = "Capture Sharpening (%)";
const PARAM_DIR_COUPLER_STRENGTH: &str = "DIR Coupler Strength (%)";
const PARAM_NEGATIVE_SCAN_INVERSION: &str = "Negative Scan Inversion";

pub(super) fn diff_split_toning_and_optics(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    diff_split_toning(a, b, diffs, unchanged);
    diff_grain_and_texture(a, b, diffs, unchanged);
    diff_lens_and_geometry(a, b, diffs, unchanged);
}

fn diff_split_toning(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    compare_f32!(
        a,
        b,
        split_shadow_hue,
        "Split Shadow Hue (°)",
        CAT_SPLIT_TONING,
        diffs,
        unchanged
    );
    compare_percent!(
        a,
        b,
        split_shadow_saturation,
        "Split Shadow Sat (%)",
        CAT_SPLIT_TONING,
        diffs,
        unchanged
    );
    compare_f32!(
        a,
        b,
        split_highlight_hue,
        "Split Highlight Hue (°)",
        CAT_SPLIT_TONING,
        diffs,
        unchanged
    );
    compare_percent!(
        a,
        b,
        split_highlight_saturation,
        "Split Highlight Sat (%)",
        CAT_SPLIT_TONING,
        diffs,
        unchanged
    );
    compare_f32!(
        a,
        b,
        split_balance,
        "Split Balance",
        CAT_SPLIT_TONING,
        diffs,
        unchanged
    );
    compare_percent!(
        a,
        b,
        stock_intensity,
        "Stock Strength (%)",
        CAT_SPLIT_TONING,
        diffs,
        unchanged
    );
    diff_advanced_color_and_retouch(a, b, diffs, unchanged);
}

fn diff_advanced_color_and_retouch(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    if a.color_balance_three_way == b.color_balance_three_way {
        *unchanged += 1;
    } else {
        diffs.push(ParameterDifference {
            parameter_name: "Color Balance (3-Way)".to_string(),
            category: CAT_SPLIT_TONING.to_string(),
            delta: ParameterDelta::Text {
                old: format!(
                    "S:{:+.2} M:{:.0}°/{:.0}%/{:+.2} H:{:+.2}",
                    a.color_balance_three_way.shadow_luma,
                    a.color_balance_three_way.midtone_hue_deg,
                    a.color_balance_three_way.midtone_saturation * 100.0,
                    a.color_balance_three_way.midtone_luma,
                    a.color_balance_three_way.highlight_luma,
                ),
                new: format!(
                    "S:{:+.2} M:{:.0}°/{:.0}%/{:+.2} H:{:+.2}",
                    b.color_balance_three_way.shadow_luma,
                    b.color_balance_three_way.midtone_hue_deg,
                    b.color_balance_three_way.midtone_saturation * 100.0,
                    b.color_balance_three_way.midtone_luma,
                    b.color_balance_three_way.highlight_luma,
                ),
            },
        });
    }
    if a.color_slices == b.color_slices {
        *unchanged += 1;
    } else {
        diffs.push(ParameterDifference {
            parameter_name: "Targeted Color Slices".to_string(),
            category: CAT_SPLIT_TONING.to_string(),
            delta: ParameterDelta::Text {
                old: format!("{} slice(s)", a.color_slices.len()),
                new: format!("{} slice(s)", b.color_slices.len()),
            },
        });
    }
    if a.spot_heals == b.spot_heals {
        *unchanged += 1;
    } else {
        diffs.push(ParameterDifference {
            parameter_name: "Object Removal Strokes".to_string(),
            category: CAT_GRAIN_OPTICS.to_string(),
            delta: ParameterDelta::Text {
                old: format!("{} stroke(s)", a.spot_heals.len()),
                new: format!("{} stroke(s)", b.spot_heals.len()),
            },
        });
    }
    if a.local_layers == b.local_layers {
        *unchanged += 1;
    } else {
        diffs.push(ParameterDifference {
            parameter_name: "Local Adjustment Layers".to_string(),
            category: CAT_SPLIT_TONING.to_string(),
            delta: ParameterDelta::Text {
                old: format!("{} layer(s)", a.local_layers.len()),
                new: format!("{} layer(s)", b.local_layers.len()),
            },
        });
    }
}

fn diff_grain_and_texture(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    compare_percent!(
        a,
        b,
        grain_amount,
        "Grain Amount (%)",
        CAT_GRAIN_OPTICS,
        diffs,
        unchanged
    );
    compare_f32!(
        a,
        b,
        grain_roughness,
        "Grain Roughness",
        CAT_GRAIN_OPTICS,
        diffs,
        unchanged
    );
    compare_enum!(
        a,
        b,
        film_format_gauge,
        PARAM_FILM_FORMAT_GAUGE,
        CAT_GRAIN_OPTICS,
        FilmFormatGauge::label,
        diffs,
        unchanged
    );
    compare_percent_group!(
        a,
        b,
        CAT_GRAIN_OPTICS,
        diffs,
        unchanged,
        (grain_color_correlation, "Grain Color Correlation (%)"),
        (halation_amount, "Halation Amount (%)"),
        (diffusion_amount, "Optical Diffusion (%)"),
        (defringe_amount, "Defringe Amount (%)"),
        (moire_suppression, "Moiré Suppression (%)"),
        (vignette_amount, "Vignette Amount (%)"),
        (vignette_midpoint, "Vignette Midpoint (%)"),
        (vignette_feather, "Vignette Feather (%)"),
        (light_leak_intensity, "Light Leak Intensity (%)"),
    );
    compare_enum!(
        a,
        b,
        lens_correction,
        "Lens Correction",
        CAT_GRAIN_OPTICS,
        crate::recipe::LensCorrectionMode::label,
        diffs,
        unchanged
    );
    compare_f32_group!(
        a,
        b,
        CAT_GRAIN_OPTICS,
        diffs,
        unchanged,
        (dehaze_amount, "Dehaze"),
        (hdr_headroom, "Highlight Headroom (EV)"),
        (clarity, "Clarity"),
        (sharpening, "Sharpening"),
    );
}

fn diff_lens_and_geometry(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    diff_lens_distortion_and_framing(a, b, diffs, unchanged);
    diff_perspective_and_keystone(a, b, diffs, unchanged);
    diff_anamorphic_and_flares(a, b, diffs, unchanged);
}

fn diff_lens_distortion_and_framing(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    compare_f32_group!(
        a,
        b,
        CAT_GRAIN_OPTICS,
        diffs,
        unchanged,
        (chromatic_aberration_amount, "Chromatic Aberration"),
        (lens_distortion_amount, "Lens Distortion"),
        (lens_distortion_k2, "Lens Distortion K2"),
    );
    compare_enum!(
        a,
        b,
        desqueeze_ratio,
        "Anamorphic Desqueeze",
        CAT_GRAIN_OPTICS,
        AnamorphicDesqueeze::label,
        diffs,
        unchanged
    );
    compare_enum!(
        a,
        b,
        framing_mask,
        "Framing Aspect Ratio",
        CAT_GRAIN_OPTICS,
        FramingAspectRatio::label,
        diffs,
        unchanged
    );
    compare_enum!(
        a,
        b,
        framing_mask_mode,
        "Framing Mask Mode",
        CAT_GRAIN_OPTICS,
        FramingMaskOpacity::label,
        diffs,
        unchanged
    );
}

fn diff_perspective_and_keystone(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    compare_f32_group!(
        a,
        b,
        CAT_GRAIN_OPTICS,
        diffs,
        unchanged,
        (horizon_roll_deg, PARAM_HORIZON_ROLL_DEG),
        (keystone_pitch, PARAM_KEYSTONE_PITCH),
        (keystone_yaw, PARAM_KEYSTONE_YAW),
    );
}

fn diff_anamorphic_and_flares(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    compare_percent!(
        a,
        b,
        flare_anamorphic_streak,
        "Flare Streak (%)",
        CAT_GRAIN_OPTICS,
        diffs,
        unchanged
    );
    compare_enum!(
        a,
        b,
        flare_streak_tint,
        "Flare Streak Tint",
        CAT_GRAIN_OPTICS,
        AnamorphicCoating::label,
        diffs,
        unchanged
    );
    compare_percent!(
        a,
        b,
        flare_ghost_intensity,
        "Flare Ghosts (%)",
        CAT_GRAIN_OPTICS,
        diffs,
        unchanged
    );
    compare_percent!(
        a,
        b,
        spectral_dispersion_amount,
        "Spectral Dispersion (%)",
        CAT_GRAIN_OPTICS,
        diffs,
        unchanged
    );
    compare_enum!(
        a,
        b,
        aperture_blades,
        "Aperture Blades",
        CAT_GRAIN_OPTICS,
        ApertureBladeCount::label,
        diffs,
        unchanged
    );
}

pub(super) fn diff_sensor_and_monitoring(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    diff_sensor(a, b, diffs, unchanged);
    diff_monitoring(a, b, diffs, unchanged);
}

fn diff_sensor(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    compare_f32_group!(
        a,
        b,
        CAT_SENSOR_DENOISE,
        diffs,
        unchanged,
        (denoise_chroma, "Denoise Chroma"),
        (denoise_luma, "Denoise Luma"),
    );
    compare_u32!(a, b, iso, "ISO", CAT_SENSOR_DENOISE, diffs, unchanged);
    if a.exposure_time_ns == b.exposure_time_ns {
        *unchanged += 1;
    } else {
        diffs.push(ParameterDifference {
            parameter_name: "Exposure Time".to_string(),
            category: CAT_SENSOR_DENOISE.to_string(),
            delta: ParameterDelta::Text {
                old: crate::recipe_summary::format_exposure_time(a.exposure_time_ns),
                new: crate::recipe_summary::format_exposure_time(b.exposure_time_ns),
            },
        });
    }
    compare_enum!(
        a,
        b,
        is_raw,
        "Input Type (RAW/RGB)",
        CAT_SENSOR_DENOISE,
        input_type_label,
        diffs,
        unchanged
    );
    compare_f32_group!(
        a,
        b,
        CAT_SENSOR_DENOISE,
        diffs,
        unchanged,
        (face_priority_weight, "Face Priority Weight"),
        (dpc_threshold, "DPC Threshold"),
        (gic_threshold, "GIC Threshold"),
        (lens_shading_r, "Lens Shading Red"),
        (lens_shading_g, "Lens Shading Green"),
        (lens_shading_b, "Lens Shading Blue"),
    );
    compare_percent_group!(
        a,
        b,
        CAT_SENSOR_DENOISE,
        diffs,
        unchanged,
        (capture_sharpening, PARAM_CAPTURE_SHARPENING),
        (local_tonemap_strength, "Local Tonemap Strength (%)"),
    );
    diff_highlight_reconstruct(a, b, diffs, unchanged);
}

fn format_highlight_reconstruct(cfg: crate::recipe::HighlightReconstructConfig) -> String {
    let clean = cfg.sanitized();
    if clean.mode == crate::recipe::HighlightReconstructMode::Off {
        return clean.mode.label().to_string();
    }
    format!(
        "{} (clip {:.2}×, desat {:.2}×, soft {:.2}×)",
        clean.mode.label(),
        clean.white_level_scale,
        clean.desat_strength,
        clean.softness,
    )
}

fn diff_highlight_reconstruct(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    let ca = a.highlight_reconstruct.sanitized();
    let cb = b.highlight_reconstruct.sanitized();
    let same = ca.mode == cb.mode
        && (ca.white_level_scale - cb.white_level_scale).abs() <= FLOAT_DIFF_EPSILON
        && (ca.desat_strength - cb.desat_strength).abs() <= FLOAT_DIFF_EPSILON
        && (ca.softness - cb.softness).abs() <= FLOAT_DIFF_EPSILON;
    if same {
        *unchanged += 1;
    } else {
        diffs.push(ParameterDifference {
            parameter_name: "Highlight Reconstruction".to_string(),
            category: CAT_SENSOR_DENOISE.to_string(),
            delta: ParameterDelta::Text {
                old: format_highlight_reconstruct(ca),
                new: format_highlight_reconstruct(cb),
            },
        });
    }
}

fn diff_monitoring(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    compare_percent!(
        a,
        b,
        peaking_sensitivity,
        "Peaking Sensitivity (%)",
        CAT_MONITORING,
        diffs,
        unchanged
    );
    compare_enum!(
        a,
        b,
        peaking_color,
        "Peaking Color",
        CAT_MONITORING,
        peaking_color_label,
        diffs,
        unchanged
    );
    compare_bool_group!(
        &a.overlays,
        &b.overlays,
        CAT_MONITORING,
        diffs,
        unchanged,
        (zebra_stripes_enabled, "Zebra Stripes"),
        (false_color_enabled, "False Color"),
        (waveform_enabled, "Waveform"),
    );
}

pub(super) fn diff_darkroom_and_density(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    diff_toning_and_solarization(a, b, diffs, unchanged);
    diff_sensitometry_and_emulsion(a, b, diffs, unchanged);
}

fn diff_toning_and_solarization(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    compare_enum!(
        a,
        b,
        darkroom_toner,
        "Darkroom Toner",
        CAT_CHEMICAL_TONING,
        DarkroomToner::label,
        diffs,
        unchanged
    );
    compare_percent!(
        a,
        b,
        toner_intensity,
        "Toner Intensity (%)",
        CAT_CHEMICAL_TONING,
        diffs,
        unchanged
    );
    compare_f32!(
        a,
        b,
        toner_balance,
        "Toner Balance",
        CAT_CHEMICAL_TONING,
        diffs,
        unchanged
    );
    compare_enum!(
        a,
        b,
        cross_process_mode,
        "Cross Process Mode",
        CAT_CHEMICAL_TONING,
        CrossProcessMode::label,
        diffs,
        unchanged
    );
    compare_percent!(
        a,
        b,
        dir_coupler_strength,
        PARAM_DIR_COUPLER_STRENGTH,
        CAT_CHEMICAL_TONING,
        diffs,
        unchanged
    );
    compare_enum!(
        a,
        b,
        negative_scan_inversion,
        PARAM_NEGATIVE_SCAN_INVERSION,
        CAT_CHEMICAL_TONING,
        on_off_label,
        diffs,
        unchanged
    );
    compare_enum!(
        a,
        b,
        solarization_mode,
        "Solarization Mode",
        CAT_SOLARIZATION,
        SolarizationMode::label,
        diffs,
        unchanged
    );
    compare_percent!(
        a,
        b,
        solarization_intensity,
        "Solarization Intensity (%)",
        CAT_SOLARIZATION,
        diffs,
        unchanged
    );
    compare_f32!(
        a,
        b,
        solarization_threshold,
        "Solarization Threshold",
        CAT_SOLARIZATION,
        diffs,
        unchanged
    );
}

fn diff_sensitometry_and_emulsion(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    compare_f32_group!(
        a,
        b,
        CAT_SENSITOMETRY,
        diffs,
        unchanged,
        (hd_gamma, "H&D Gamma"),
        (hd_toe, "H&D Toe"),
        (hd_shoulder, "H&D Shoulder"),
    );
    compare_enum!(
        a,
        b,
        bleach_bypass_mode,
        "Bleach Bypass Mode",
        CAT_BLEACH_BYPASS,
        BleachBypassMode::label,
        diffs,
        unchanged
    );
    compare_percent!(
        a,
        b,
        bleach_bypass_intensity,
        "Bleach Bypass Intensity (%)",
        CAT_BLEACH_BYPASS,
        diffs,
        unchanged
    );
    compare_enum!(
        a,
        b,
        infrared_mode,
        "Infrared Mode",
        CAT_INFRARED,
        InfraredMode::label,
        diffs,
        unchanged
    );
    compare_percent!(
        a,
        b,
        infrared_intensity,
        "Infrared Intensity (%)",
        CAT_INFRARED,
        diffs,
        unchanged
    );
}
