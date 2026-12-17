/*! ---
name: push_constants
description: "Shared 128-byte PushConstants struct, FilmSimUniforms UBO, and unpack helpers for Filmic shaders"
--- */

struct PushConstants {
    width: f32,
    height: f32,
    time: f32,
    grain_seed: f32,
    packed_flags: u32,
    exposure_compensation: f32,
    grain_amount: f32,
    packed_wb: u32,
    packed_sat_contrast: u32,
    packed_black_midpoint: u32,
    packed_vignette_light_leak: u32,
    packed_hdr_peaking: u32,
    packed_shadow_highlight: u32,
    packed_clarity_sharpening: u32,
    packed_denoise: u32,
    packed_halation_ca: u32,
    packed_grain_shape: u32,
    packed_lens_distortion: u32,
    packed_sensor_flare: u32,
    packed_lens_shading_rg: u32,
    packed_lens_shading_b_ltm: u32,
    packed_curves_rg: u32,
    packed_curves_b_split_sat: u32,
    packed_split_hues_bal: u32,
    packed_hsl_sat_0: u32,
    packed_hsl_sat_1: u32,
    packed_hsl_lum_0: u32,
    packed_hsl_lum_1: u32,
    packed_emulsion_params: u32,
    packed_solarization_params: u32,
    packed_toner_params: u32,
    packed_hd_curve_params: u32,
}

// 256-byte (16 x 16B) FilmSimUniforms UBO shared across GPU and CPU pipelines.
struct FilmSimUniforms {
    // `FilmRecipe::color_matrix` is row-major (`out.r = m[0]*r + m[1]*g + m[2]*b + m[3]`), so
    // each WGSL column of this mat4x4 holds one recipe row (`vec4 * color_matrix`).
    color_matrix: mat4x4<f32>,
    saturation: f32,
    tile_offset_x: f32,
    tile_offset_y: f32,
    packed_full_dims: u32,
    noise_a: f32,
    noise_b: f32,
    iso_norm: f32,
    luma_detail_preserve: f32,
    agx_inset_strength: f32,
    color_chrome_strength: f32,
    color_chrome_blue: f32,
    spectral_narrowband_packed: u32,
    spatial_scale: f32,
    eberhard_acutance: f32,
    halation_tint_r: f32,
    halation_tint_g: f32,
    halation_tint_b: f32,
    output_color_space: f32,
    working_space_mode: f32,
    cat16_wb_fused: f32,
    src_origin_x: f32,
    src_origin_y: f32,
    packed_src_dims: u32,
    lut_dim: u32,
    hsl_hue_shifts_packed: vec4<u32>,
    keystone_params: vec4<f32>,
    lut_color_space: u32,
    lut_interp_mode: u32,
    film_gauge_mm: f32,
    dir_coupler_strength: f32,
    neg_dmin_r: f32,
    neg_dmin_g: f32,
    neg_dmin_b: f32,
    neg_enabled: u32,
    neg_density_offset: f32,
    neg_d_max: f32,
    neg_paper_gamma: f32,
    neg_print_exposure: f32,
    neg_paper_toe: f32,
    neg_paper_shoulder: f32,
    grain_seed_u32: u32,
    grain_seed_override: u32,
}

var<push_constant> pc: PushConstants;

const FLAG_MASK_1BIT: u32 = 1u;
const FLAG_MASK_2BIT: u32 = 3u;
const FLAG_MASK_3BIT: u32 = 7u;
const FLAG_MASK_4BIT: u32 = 15u;

const FLAG_SHIFT_ZEBRA: u32 = 2u;
const FLAG_SHIFT_LOG_MODE: u32 = 3u;
const FLAG_SHIFT_LUT_ENABLED: u32 = 5u;
const FLAG_SHIFT_TONEMAP_MODE: u32 = 6u;
const FLAG_SHIFT_IS_RAW: u32 = 8u;
const FLAG_SHIFT_FALSE_COLOR: u32 = 9u;
const FLAG_SHIFT_MONO_FILTER: u32 = 11u;
const FLAG_SHIFT_APERTURE_BLADES: u32 = 14u;
const FLAG_SHIFT_FLARE_TINT: u32 = 18u;
const FLAG_SHIFT_DESQUEEZE: u32 = 20u;
const FLAG_SHIFT_FRAMING_MASK: u32 = 23u;
const FLAG_SHIFT_MASK_MODE: u32 = 27u;
const FLAG_SHIFT_CHEMICAL_TONER: u32 = 29u;

const PC_PEAKING_SENSITIVITY_MASK: u32 = 0x3FFu;
const PC_PEAKING_SENSITIVITY_SCALE: f32 = 1000.0;
const HDR_PEAKING_GAMUT_SHIFT: u32 = 26u;
const HDR_PEAKING_ISOLATION_SHIFT: u32 = 29u;

const LENS_DISTORTION_SCALE: f32 = 8192.0;
const WB_TEMP_SCALE: f32 = 4.0;
const WB_TINT_SCALE: f32 = 256.0;
const SPLIT_HUE_MAX_Q12: f32 = 4095.0;
const SPLIT_HUE_FULL_CIRCLE: f32 = 360.0;
const ISO_EV_PACK_SCALE: f32 = 12.0;

fn unpack_i16_low(packed: u32, scale: f32) -> f32 {
    return f32(bitcast<i32>(packed << 16u) >> 16u) / scale;
}

fn unpack_i16_high(packed: u32, scale: f32) -> f32 {
    return f32(bitcast<i32>(packed) >> 16u) / scale;
}

fn unpack_i8_at(packed: u32, shift_left: u32) -> f32 {
    let raw = bitcast<i32>(packed << shift_left) >> 24u;
    return clamp(f32(raw) / 127.0, -1.0, 1.0);
}

fn pc_exposure_compensation() -> f32 { return pc.exposure_compensation; }
fn pc_peaking_color() -> i32 { return i32(pc.packed_flags & FLAG_MASK_2BIT); }
fn pc_zebra_stripes_enabled() -> i32 { return i32((pc.packed_flags >> FLAG_SHIFT_ZEBRA) & FLAG_MASK_1BIT); }
fn pc_log_mode() -> i32 { return i32((pc.packed_flags >> FLAG_SHIFT_LOG_MODE) & FLAG_MASK_2BIT); }
fn pc_lut_enabled() -> i32 { return i32((pc.packed_flags >> FLAG_SHIFT_LUT_ENABLED) & FLAG_MASK_1BIT); }
fn pc_tonemap_mode() -> i32 { return i32((pc.packed_flags >> FLAG_SHIFT_TONEMAP_MODE) & FLAG_MASK_2BIT); }
fn pc_is_raw() -> i32 { return i32((pc.packed_flags >> FLAG_SHIFT_IS_RAW) & FLAG_MASK_1BIT); }
fn pc_false_color_enabled() -> i32 { return i32((pc.packed_flags >> FLAG_SHIFT_FALSE_COLOR) & FLAG_MASK_1BIT); }
fn pc_mono_contrast_filter() -> i32 { return i32((pc.packed_flags >> FLAG_SHIFT_MONO_FILTER) & FLAG_MASK_3BIT); }
fn pc_aperture_blades() -> i32 { return i32((pc.packed_flags >> FLAG_SHIFT_APERTURE_BLADES) & FLAG_MASK_4BIT); }
fn pc_flare_streak_tint() -> i32 { return i32((pc.packed_flags >> FLAG_SHIFT_FLARE_TINT) & FLAG_MASK_2BIT); }
fn pc_desqueeze_ratio() -> i32 { return i32((pc.packed_flags >> FLAG_SHIFT_DESQUEEZE) & FLAG_MASK_3BIT); }
fn pc_framing_mask() -> i32 { return i32((pc.packed_flags >> FLAG_SHIFT_FRAMING_MASK) & FLAG_MASK_4BIT); }
fn pc_framing_mask_mode() -> i32 { return i32((pc.packed_flags >> FLAG_SHIFT_MASK_MODE) & FLAG_MASK_2BIT); }
fn pc_chemical_toner() -> i32 { return i32((pc.packed_flags >> FLAG_SHIFT_CHEMICAL_TONER) & FLAG_MASK_3BIT); }

fn pc_temperature() -> f32 { return f32(pc.packed_wb & 0xFFFFu) / WB_TEMP_SCALE; }
fn pc_tint() -> f32 { return unpack_i16_high(pc.packed_wb, WB_TINT_SCALE); }
fn pc_saturation() -> f32 { return unpack_i16_low(pc.packed_sat_contrast, LENS_DISTORTION_SCALE); }
fn pc_contrast() -> f32 { return unpack_i16_high(pc.packed_sat_contrast, LENS_DISTORTION_SCALE); }
fn pc_black_level() -> f32 { return unpack_i16_low(pc.packed_black_midpoint, LENS_DISTORTION_SCALE); }
fn pc_curves_midpoint() -> f32 { return unpack_i16_high(pc.packed_black_midpoint, LENS_DISTORTION_SCALE); }
fn pc_vignette_amount() -> f32 { return unpack_i16_low(pc.packed_vignette_light_leak, LENS_DISTORTION_SCALE); }
fn pc_light_leak_intensity() -> f32 { return unpack_i16_high(pc.packed_vignette_light_leak, LENS_DISTORTION_SCALE); }
fn pc_hdr_intensity() -> f32 { return unpack_i16_low(pc.packed_hdr_peaking, LENS_DISTORTION_SCALE); }
fn pc_peaking_sensitivity() -> f32 {
    return clamp(f32((pc.packed_hdr_peaking >> 16u) & PC_PEAKING_SENSITIVITY_MASK) / PC_PEAKING_SENSITIVITY_SCALE, 0.0, 1.0);
}
fn pc_gamut_warning_space() -> i32 { return i32((pc.packed_hdr_peaking >> HDR_PEAKING_GAMUT_SHIFT) & FLAG_MASK_3BIT); }
fn pc_channel_isolation_mode() -> i32 { return i32((pc.packed_hdr_peaking >> HDR_PEAKING_ISOLATION_SHIFT) & FLAG_MASK_3BIT); }
fn pc_shadow_lift() -> f32 { return unpack_i16_low(pc.packed_shadow_highlight, LENS_DISTORTION_SCALE); }
fn pc_highlight_rolloff() -> f32 { return unpack_i16_high(pc.packed_shadow_highlight, LENS_DISTORTION_SCALE); }
fn pc_clarity() -> f32 { return unpack_i16_low(pc.packed_clarity_sharpening, LENS_DISTORTION_SCALE); }
fn pc_sharpening() -> f32 { return unpack_i16_high(pc.packed_clarity_sharpening, LENS_DISTORTION_SCALE); }
fn pc_denoise_chroma() -> f32 { return unpack_i16_low(pc.packed_denoise, LENS_DISTORTION_SCALE); }
fn pc_denoise_luma() -> f32 { return unpack_i16_high(pc.packed_denoise, LENS_DISTORTION_SCALE); }
fn pc_halation_amount() -> f32 { return unpack_i16_low(pc.packed_halation_ca, LENS_DISTORTION_SCALE); }
fn pc_chromatic_aberration_amount() -> f32 { return unpack_i16_high(pc.packed_halation_ca, LENS_DISTORTION_SCALE); }
fn pc_grain_roughness() -> f32 { return unpack_i16_low(pc.packed_grain_shape, LENS_DISTORTION_SCALE); }
fn pc_grain_color_correlation() -> f32 { return unpack_i16_high(pc.packed_grain_shape, LENS_DISTORTION_SCALE); }

fn pc_lens_distortion() -> vec2<f32> {
    return vec2<f32>(
        unpack_i16_low(pc.packed_lens_distortion, LENS_DISTORTION_SCALE),
        unpack_i16_high(pc.packed_lens_distortion, LENS_DISTORTION_SCALE)
    );
}

fn pc_lens_shading_r() -> f32 { return unpack_i16_low(pc.packed_lens_shading_rg, LENS_DISTORTION_SCALE); }
fn pc_lens_shading_g() -> f32 { return unpack_i16_high(pc.packed_lens_shading_rg, LENS_DISTORTION_SCALE); }
fn pc_lens_shading_b() -> f32 { return unpack_i16_low(pc.packed_lens_shading_b_ltm, LENS_DISTORTION_SCALE); }
fn pc_local_tonemap_strength() -> f32 { return unpack_i16_high(pc.packed_lens_shading_b_ltm, LENS_DISTORTION_SCALE); }

fn pc_curves_toe_r() -> f32 { return unpack_i8_at(pc.packed_curves_rg, 24u); }
fn pc_curves_shoulder_r() -> f32 { return unpack_i8_at(pc.packed_curves_rg, 16u); }
fn pc_curves_toe_g() -> f32 { return unpack_i8_at(pc.packed_curves_rg, 8u); }
fn pc_curves_shoulder_g() -> f32 { return unpack_i8_at(pc.packed_curves_rg, 0u); }
fn pc_curves_toe_b() -> f32 { return unpack_i8_at(pc.packed_curves_b_split_sat, 24u); }
fn pc_curves_shoulder_b() -> f32 { return unpack_i8_at(pc.packed_curves_b_split_sat, 16u); }
fn pc_split_shadow_saturation() -> f32 { return f32((pc.packed_curves_b_split_sat >> 16u) & 0xFFu) / 255.0; }
fn pc_split_highlight_saturation() -> f32 { return f32((pc.packed_curves_b_split_sat >> 24u) & 0xFFu) / 255.0; }
fn pc_split_shadow_hue() -> f32 { return f32(pc.packed_split_hues_bal & 0xFFFu) * (SPLIT_HUE_FULL_CIRCLE / SPLIT_HUE_MAX_Q12); }
fn pc_split_highlight_hue() -> f32 { return f32((pc.packed_split_hues_bal >> 12u) & 0xFFFu) * (SPLIT_HUE_FULL_CIRCLE / SPLIT_HUE_MAX_Q12); }
fn pc_split_balance() -> f32 { return unpack_i8_at(pc.packed_split_hues_bal, 0u); }

fn pc_hsl_sat_reds() -> f32 { return unpack_i8_at(pc.packed_hsl_sat_0, 24u); }
fn pc_hsl_sat_oranges() -> f32 { return unpack_i8_at(pc.packed_hsl_sat_0, 16u); }
fn pc_hsl_sat_yellows() -> f32 { return unpack_i8_at(pc.packed_hsl_sat_0, 8u); }
fn pc_hsl_sat_greens() -> f32 { return unpack_i8_at(pc.packed_hsl_sat_0, 0u); }
fn pc_hsl_sat_cyans() -> f32 { return unpack_i8_at(pc.packed_hsl_sat_1, 24u); }
fn pc_hsl_sat_blues() -> f32 { return unpack_i8_at(pc.packed_hsl_sat_1, 16u); }
fn pc_hsl_sat_purples() -> f32 { return unpack_i8_at(pc.packed_hsl_sat_1, 8u); }
fn pc_hsl_sat_magentas() -> f32 { return unpack_i8_at(pc.packed_hsl_sat_1, 0u); }

fn pc_hsl_lum_reds() -> f32 { return unpack_i8_at(pc.packed_hsl_lum_0, 24u); }
fn pc_hsl_lum_oranges() -> f32 { return unpack_i8_at(pc.packed_hsl_lum_0, 16u); }
fn pc_hsl_lum_yellows() -> f32 { return unpack_i8_at(pc.packed_hsl_lum_0, 8u); }
fn pc_hsl_lum_greens() -> f32 { return unpack_i8_at(pc.packed_hsl_lum_0, 0u); }
fn pc_hsl_lum_cyans() -> f32 { return unpack_i8_at(pc.packed_hsl_lum_1, 24u); }
fn pc_hsl_lum_blues() -> f32 { return unpack_i8_at(pc.packed_hsl_lum_1, 16u); }
fn pc_hsl_lum_purples() -> f32 { return unpack_i8_at(pc.packed_hsl_lum_1, 8u); }
fn pc_hsl_lum_magentas() -> f32 { return unpack_i8_at(pc.packed_hsl_lum_1, 0u); }

fn pc_dpc_threshold() -> f32 { return f32(pc.packed_sensor_flare & 0xFFu) / 255.0; }
fn pc_gic_threshold() -> f32 { return f32((pc.packed_sensor_flare >> 8u) & 0xFFu) / 255.0; }
fn pc_flare_anamorphic_streak() -> f32 { return f32((pc.packed_sensor_flare >> 16u) & 0xFFu) / 255.0; }
fn pc_flare_ghost_intensity() -> f32 { return f32((pc.packed_sensor_flare >> 24u) & 0xFFu) / 255.0; }

fn pc_bleach_bypass_mode() -> i32 { return i32(pc.packed_emulsion_params & 0xFu); }
fn pc_bleach_bypass_intensity() -> f32 { return f32((pc.packed_emulsion_params >> 4u) & 0xFFu) / 255.0; }
fn pc_infrared_mode() -> i32 { return i32((pc.packed_emulsion_params >> 12u) & 0xFu); }
fn pc_infrared_intensity() -> f32 { return f32((pc.packed_emulsion_params >> 16u) & 0xFFu) / 255.0; }
fn pc_iso_ratio() -> f32 {
    let raw_ev = bitcast<i32>(pc.packed_emulsion_params) >> 24u;
    return exp2(f32(raw_ev) / ISO_EV_PACK_SCALE);
}

fn pc_toner_intensity() -> f32 { return f32(pc.packed_toner_params & 0xFFFFu) / 65535.0; }
fn pc_toner_balance() -> f32 {
    let raw = bitcast<i32>(pc.packed_toner_params) >> 16u;
    return clamp(f32(raw) / 32767.0, -1.0, 1.0);
}
fn pc_hd_gamma() -> f32 { return f32(pc.packed_hd_curve_params & 0xFFFFu) / 8192.0; }
fn pc_hd_toe() -> f32 { return unpack_i8_at(pc.packed_hd_curve_params, 8u); }
fn pc_hd_shoulder() -> f32 { return unpack_i8_at(pc.packed_hd_curve_params, 0u); }
fn pc_cross_process_mode() -> i32 { return i32(pc.packed_solarization_params & 0xFu); }
fn pc_solarization_mode() -> i32 { return i32((pc.packed_solarization_params >> 4u) & 0xFu); }
fn pc_solarization_intensity() -> f32 { return f32((pc.packed_solarization_params >> 8u) & 0xFFu) / 255.0; }
fn pc_solarization_threshold() -> f32 { return f32((pc.packed_solarization_params >> 16u) & 0xFFu) / 255.0; }
fn pc_spectral_dispersion() -> f32 { return f32((pc.packed_solarization_params >> 24u) & 0xFFu) / 255.0; }
