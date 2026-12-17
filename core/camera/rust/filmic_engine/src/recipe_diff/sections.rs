//! Categorized section comparison helpers for recipe diffing.

use super::{FLOAT_DIFF_EPSILON, ParameterDelta, ParameterDifference};
use crate::{
    color_science::working_space::OutputColorSpace,
    presets::FilmStockId,
    recipe::FilmRecipe,
    recipe_summary::{log_mode_label, tonemap_mode_label},
};

const CAT_METADATA: &str = "Metadata";
const CAT_WHITE_BALANCE: &str = "White Balance";
pub(super) const CAT_TONE_CONTRAST: &str = "Tone & Contrast";
pub(super) const CAT_COLOR_SCIENCE: &str = "Color Science";
pub(super) const CAT_TONE_CURVES: &str = "Tone Curves";
const CAT_HSL: &str = "8-Band HSL";
pub(super) const CAT_SPLIT_TONING: &str = "Split Toning";
pub(super) const CAT_GRAIN_OPTICS: &str = "Grain & Optics";
pub(super) const CAT_SENSOR_DENOISE: &str = "Sensor & Denoise";
pub(super) const CAT_MONITORING: &str = "Monitoring Aids";
pub(super) const CAT_CHEMICAL_TONING: &str = "Chemical Toning";
pub(super) const CAT_SOLARIZATION: &str = "Sabattier Solarization";
pub(super) const CAT_SENSITOMETRY: &str = "Zone Sensitometry";
pub(super) const CAT_BLEACH_BYPASS: &str = "Bleach Bypass";
pub(super) const CAT_INFRARED: &str = "Infrared Emulsion";

const PARAM_HSL_HUE_RED: &str = "HSL Hue Red (°)";
const PARAM_HSL_HUE_ORANGE: &str = "HSL Hue Orange (°)";
const PARAM_HSL_HUE_YELLOW: &str = "HSL Hue Yellow (°)";
const PARAM_HSL_HUE_GREEN: &str = "HSL Hue Green (°)";
const PARAM_HSL_HUE_AQUA: &str = "HSL Hue Aqua (°)";
const PARAM_HSL_HUE_BLUE: &str = "HSL Hue Blue (°)";
const PARAM_HSL_HUE_PURPLE: &str = "HSL Hue Purple (°)";
const PARAM_HSL_HUE_MAGENTA: &str = "HSL Hue Magenta (°)";

macro_rules! compare_f32 {
    ($a:expr, $b:expr, $field:ident, $name:expr, $cat:expr, $diffs:expr, $unchanged:expr) => {
        if ($a.$field - $b.$field).abs() <= FLOAT_DIFF_EPSILON {
            *$unchanged += 1;
        } else {
            $diffs.push(ParameterDifference {
                parameter_name: $name.to_string(),
                category: $cat.to_string(),
                delta: ParameterDelta::Float {
                    old: $a.$field,
                    new: $b.$field,
                    delta: $b.$field - $a.$field,
                },
            });
        }
    };
}

macro_rules! compare_percent {
    ($a:expr, $b:expr, $field:ident, $name:expr, $cat:expr, $diffs:expr, $unchanged:expr) => {
        if ($a.$field - $b.$field).abs() <= FLOAT_DIFF_EPSILON {
            *$unchanged += 1;
        } else {
            $diffs.push(ParameterDifference {
                parameter_name: $name.to_string(),
                category: $cat.to_string(),
                delta: ParameterDelta::Percent {
                    old: $a.$field * $crate::constants::PERCENT_SCALE,
                    new: $b.$field * $crate::constants::PERCENT_SCALE,
                    delta: ($b.$field - $a.$field) * $crate::constants::PERCENT_SCALE,
                },
            });
        }
    };
}

macro_rules! compare_bool {
    ($a:expr, $b:expr, $field:ident, $name:expr, $cat:expr, $diffs:expr, $unchanged:expr) => {
        if $a.$field == $b.$field {
            *$unchanged += 1;
        } else {
            $diffs.push(ParameterDifference {
                parameter_name: $name.to_string(),
                category: $cat.to_string(),
                delta: ParameterDelta::Bool {
                    old: $a.$field,
                    new: $b.$field,
                },
            });
        }
    };
}

macro_rules! compare_enum {
    (
        $a:expr,
        $b:expr,
        $field:ident,
        $name:expr,
        $cat:expr,
        $label_fn:expr,
        $diffs:expr,
        $unchanged:expr
    ) => {
        if $a.$field == $b.$field {
            *$unchanged += 1;
        } else {
            $diffs.push(ParameterDifference {
                parameter_name: $name.to_string(),
                category: $cat.to_string(),
                delta: ParameterDelta::Enum {
                    old: $label_fn($a.$field).to_string(),
                    new: $label_fn($b.$field).to_string(),
                },
            });
        }
    };
}

macro_rules! compare_u32 {
    ($a:expr, $b:expr, $field:ident, $name:expr, $cat:expr, $diffs:expr, $unchanged:expr) => {
        if $a.$field == $b.$field {
            *$unchanged += 1;
        } else {
            $diffs.push(ParameterDifference {
                parameter_name: $name.to_string(),
                category: $cat.to_string(),
                delta: ParameterDelta::Uint32 {
                    old: $a.$field,
                    new: $b.$field,
                },
            });
        }
    };
}

macro_rules! compare_text {
    ($a:expr, $b:expr, $field:ident, $name:expr, $cat:expr, $diffs:expr, $unchanged:expr) => {
        if $a.$field == $b.$field {
            *$unchanged += 1;
        } else {
            $diffs.push(ParameterDifference {
                parameter_name: $name.to_string(),
                category: $cat.to_string(),
                delta: ParameterDelta::Text {
                    old: $a.$field.clone(),
                    new: $b.$field.clone(),
                },
            });
        }
    };
}

macro_rules! compare_f32_group {
    ($a:expr, $b:expr, $cat:expr, $diffs:expr, $unchanged:expr, $( ($field:ident, $name:expr) ),* $(,)?) => {
        $(
            compare_f32!($a, $b, $field, $name, $cat, $diffs, $unchanged);
        )*
    };
}

macro_rules! compare_percent_group {
    ($a:expr, $b:expr, $cat:expr, $diffs:expr, $unchanged:expr, $( ($field:ident, $name:expr) ),* $(,)?) => {
        $(
            compare_percent!($a, $b, $field, $name, $cat, $diffs, $unchanged);
        )*
    };
}

macro_rules! compare_bool_group {
    ($a:expr, $b:expr, $cat:expr, $diffs:expr, $unchanged:expr, $( ($field:ident, $name:expr) ),* $(,)?) => {
        $(
            compare_bool!($a, $b, $field, $name, $cat, $diffs, $unchanged);
        )*
    };
}

macro_rules! compare_text_group {
    ($a:expr, $b:expr, $cat:expr, $diffs:expr, $unchanged:expr, $( ($field:ident, $name:expr) ),* $(,)?) => {
        $(
            compare_text!($a, $b, $field, $name, $cat, $diffs, $unchanged);
        )*
    };
}

pub(super) fn diff_metadata(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    compare_text_group!(
        a,
        b,
        CAT_METADATA,
        diffs,
        unchanged,
        (name, "Name"),
        (author, "Author"),
        (description, "Description"),
    );
    compare_enum!(
        a,
        b,
        film_stock,
        "Film Stock",
        CAT_METADATA,
        |stock: Option<FilmStockId>| stock.map_or("Custom", FilmStockId::display_name),
        diffs,
        unchanged
    );
    compare_f32!(
        a,
        b,
        time,
        "Animation Time (s)",
        CAT_METADATA,
        diffs,
        unchanged
    );
}

pub(super) fn diff_white_balance_and_tone(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    compare_bool!(
        a,
        b,
        smart_awb,
        "Smart AWB",
        CAT_WHITE_BALANCE,
        diffs,
        unchanged
    );
    compare_f32_group!(
        a,
        b,
        CAT_WHITE_BALANCE,
        diffs,
        unchanged,
        (temperature, "Temperature (K)"),
        (tint, "Tint"),
        (awb_shift_kelvin, "AWB Warmth Shift (K)"),
        (awb_shift_tint, "AWB Tint Shift"),
    );

    compare_bool!(
        a,
        b,
        smart_exposure,
        "Smart Exposure",
        CAT_TONE_CONTRAST,
        diffs,
        unchanged
    );
    compare_f32_group!(
        a,
        b,
        CAT_TONE_CONTRAST,
        diffs,
        unchanged,
        (default_exposure_ev, "Default Exposure Offset (EV)"),
        (exposure_compensation, "Exposure Comp (EV)"),
        (contrast, "Contrast (×)"),
        (shadow_lift, "Shadow Lift"),
        (highlight_rolloff, "Highlight Rolloff"),
        (hdr_intensity, "HDR Intensity"),
        (curves_midpoint, "Curves Midpoint"),
    );
    compare_enum!(
        a,
        b,
        tonemap_mode,
        "Tonemap Mode",
        CAT_TONE_CONTRAST,
        tonemap_mode_label,
        diffs,
        unchanged
    );
    compare_enum!(
        a,
        b,
        log_mode,
        "Log Mode",
        CAT_TONE_CONTRAST,
        log_mode_label,
        diffs,
        unchanged
    );
    compare_f32!(
        a,
        b,
        black_level,
        "Black Level",
        CAT_TONE_CONTRAST,
        diffs,
        unchanged
    );
}

pub(super) fn diff_color_and_curves(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    compare_f32!(
        a,
        b,
        saturation,
        "Saturation (×)",
        CAT_COLOR_SCIENCE,
        diffs,
        unchanged
    );
    compare_enum!(
        a,
        b,
        color_space,
        "Color Space",
        CAT_COLOR_SCIENCE,
        OutputColorSpace::canonical_label,
        diffs,
        unchanged
    );
    compare_enum!(
        a,
        b,
        mono_contrast_filter,
        "Mono Filter",
        CAT_COLOR_SCIENCE,
        |f: crate::recipe::MonoContrastFilter| f.label(),
        diffs,
        unchanged
    );

    let mat_a = a.color_matrix_array();
    let mat_b = b.color_matrix_array();
    let matrix_diff_count = mat_a
        .iter()
        .zip(mat_b.iter())
        .filter(|(x, y)| (*x - *y).abs() > FLOAT_DIFF_EPSILON)
        .count();
    if matrix_diff_count == 0 {
        *unchanged += 1;
    } else {
        diffs.push(ParameterDifference {
            parameter_name: "Color Matrix".to_string(),
            category: CAT_COLOR_SCIENCE.to_string(),
            delta: ParameterDelta::Matrix {
                changed_elements: matrix_diff_count,
            },
        });
    }

    compare_f32_group!(
        a,
        b,
        CAT_TONE_CURVES,
        diffs,
        unchanged,
        (curves_toe_r, "Curves Toe Red"),
        (curves_toe_g, "Curves Toe Green"),
        (curves_toe_b, "Curves Toe Blue"),
        (curves_shoulder_r, "Curves Shoulder Red"),
        (curves_shoulder_g, "Curves Shoulder Green"),
        (curves_shoulder_b, "Curves Shoulder Blue"),
    );
}

pub(super) fn diff_hsl(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    diff_hsl_hue(a, b, diffs, unchanged);
    diff_hsl_saturation(a, b, diffs, unchanged);
    diff_hsl_luminance(a, b, diffs, unchanged);
}

fn diff_hsl_hue(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    compare_f32_group!(
        a,
        b,
        CAT_HSL,
        diffs,
        unchanged,
        (hsl_hue_red, PARAM_HSL_HUE_RED),
        (hsl_hue_orange, PARAM_HSL_HUE_ORANGE),
        (hsl_hue_yellow, PARAM_HSL_HUE_YELLOW),
        (hsl_hue_green, PARAM_HSL_HUE_GREEN),
        (hsl_hue_aqua, PARAM_HSL_HUE_AQUA),
        (hsl_hue_blue, PARAM_HSL_HUE_BLUE),
        (hsl_hue_purple, PARAM_HSL_HUE_PURPLE),
        (hsl_hue_magenta, PARAM_HSL_HUE_MAGENTA),
    );
}

fn diff_hsl_saturation(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    compare_f32_group!(
        a,
        b,
        CAT_HSL,
        diffs,
        unchanged,
        (hsl_sat_reds, "HSL Sat Red"),
        (hsl_sat_oranges, "HSL Sat Orange"),
        (hsl_sat_yellows, "HSL Sat Yellow"),
        (hsl_sat_greens, "HSL Sat Green"),
        (hsl_sat_cyans, "HSL Sat Cyan"),
        (hsl_sat_blues, "HSL Sat Blue"),
        (hsl_sat_purples, "HSL Sat Purple"),
        (hsl_sat_magentas, "HSL Sat Magenta"),
    );
}

fn diff_hsl_luminance(
    a: &FilmRecipe,
    b: &FilmRecipe,
    diffs: &mut Vec<ParameterDifference>,
    unchanged: &mut usize,
) {
    compare_f32_group!(
        a,
        b,
        CAT_HSL,
        diffs,
        unchanged,
        (hsl_lum_reds, "HSL Lum Red"),
        (hsl_lum_oranges, "HSL Lum Orange"),
        (hsl_lum_yellows, "HSL Lum Yellow"),
        (hsl_lum_greens, "HSL Lum Green"),
        (hsl_lum_cyans, "HSL Lum Cyan"),
        (hsl_lum_blues, "HSL Lum Blue"),
        (hsl_lum_purples, "HSL Lum Purple"),
        (hsl_lum_magentas, "HSL Lum Magenta"),
    );
}
