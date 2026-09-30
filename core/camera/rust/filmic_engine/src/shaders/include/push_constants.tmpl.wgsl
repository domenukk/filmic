/*! ---
name: push_constants
description: "Shared PushConstants struct and push_constant variable for Filmic shaders"
--- */

struct PushConstants {
    curves_midpoint: f32,
    vignette_amount: f32,
    grain_amount: f32,
    light_leak_intensity: f32,
    hdr_intensity: f32,
    shadow_lift: f32,
    highlight_rolloff: f32,
    width: f32,
    height: f32,
    peaking_sensitivity: f32,
    packed_flags: u32,
    time: f32,
    exposure_compensation: f32,
    temperature: f32,
    tint: f32,
    saturation: f32,
    contrast: f32,
    clarity: f32,
    sharpening: f32,
    denoise_chroma: f32,
    denoise_luma: f32,
    halation_amount: f32,
    grain_roughness: f32,
    grain_color_correlation: f32,
    chromatic_aberration_amount: f32,
    lens_distortion_amount: f32,
    black_level: f32,

    // Per-channel tone curves
    curves_toe_r: f32,
    curves_toe_g: f32,
    curves_toe_b: f32,
    curves_shoulder_r: f32,
    curves_shoulder_g: f32,
    curves_shoulder_b: f32,

    // HSL selective color — saturation adjustments
    hsl_sat_reds: f32,
    hsl_sat_oranges: f32,
    hsl_sat_yellows: f32,
    hsl_sat_greens: f32,
    hsl_sat_cyans: f32,
    hsl_sat_blues: f32,
    hsl_sat_purples: f32,
    hsl_sat_magentas: f32,

    // HSL selective color — luminance adjustments
    hsl_lum_reds: f32,
    hsl_lum_oranges: f32,
    hsl_lum_yellows: f32,
    hsl_lum_greens: f32,
    hsl_lum_cyans: f32,
    hsl_lum_blues: f32,
    hsl_lum_purples: f32,
    hsl_lum_magentas: f32,

    // Split toning
    split_shadow_hue: f32,
    split_shadow_saturation: f32,
    split_highlight_hue: f32,
    split_highlight_saturation: f32,
    split_balance: f32,

    dpc_threshold: f32,
    gic_threshold: f32,
    lens_shading_r: f32,
    lens_shading_g: f32,
    lens_shading_b: f32,
    local_tonemap_strength: f32,
    grain_seed: f32,
}

var<push_constant> pc: PushConstants;

const FLAG_MASK_1BIT: u32 = 1u;
const FLAG_MASK_2BIT: u32 = 3u;
const FLAG_SHIFT_ZEBRA: u32 = 2u;
const FLAG_SHIFT_LOG_MODE: u32 = 3u;
const FLAG_SHIFT_LUT_ENABLED: u32 = 5u;
const FLAG_SHIFT_TONEMAP_MODE: u32 = 6u;
const FLAG_SHIFT_IS_RAW: u32 = 8u;
const FLAG_SHIFT_FALSE_COLOR: u32 = 9u;
const FLAG_SHIFT_WAVEFORM: u32 = 10u;

fn pc_peaking_color() -> i32 { return i32(pc.packed_flags & FLAG_MASK_2BIT); }
fn pc_zebra_stripes_enabled() -> i32 { return i32((pc.packed_flags >> FLAG_SHIFT_ZEBRA) & FLAG_MASK_1BIT); }
fn pc_log_mode() -> i32 { return i32((pc.packed_flags >> FLAG_SHIFT_LOG_MODE) & FLAG_MASK_2BIT); }
fn pc_lut_enabled() -> i32 { return i32((pc.packed_flags >> FLAG_SHIFT_LUT_ENABLED) & FLAG_MASK_1BIT); }
fn pc_tonemap_mode() -> i32 { return i32((pc.packed_flags >> FLAG_SHIFT_TONEMAP_MODE) & FLAG_MASK_2BIT); }
fn pc_is_raw() -> i32 { return i32((pc.packed_flags >> FLAG_SHIFT_IS_RAW) & FLAG_MASK_1BIT); }
fn pc_false_color_enabled() -> i32 { return i32((pc.packed_flags >> FLAG_SHIFT_FALSE_COLOR) & FLAG_MASK_1BIT); }
fn pc_waveform_enabled() -> i32 { return i32((pc.packed_flags >> FLAG_SHIFT_WAVEFORM) & FLAG_MASK_1BIT); }
