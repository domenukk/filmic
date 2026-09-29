/*! ---
name: film_grade_image
description: "Full Filmic color science, NLM denoise, AgX/ACES/Reinhard tonemapping, 3D LUT, and film grain compute pipeline"
params:
  - PREVIEW = bool := false
  - SPECIALIZED = bool := false
  - SPEC_LOG_MODE = i32 := 0
  - SPEC_LUT_ENABLED = i32 := 0
  - SPEC_TONEMAP_MODE = i32 := 0
  - SPEC_IS_RAW = i32 := 1
  - BUFFER_MODE = bool := false
test-matrix:
  - { PREVIEW: false, SPECIALIZED: false, BUFFER_MODE: false }
  - { PREVIEW: true, SPECIALIZED: false, BUFFER_MODE: false }
  - { PREVIEW: false, SPECIALIZED: true, SPEC_LUT_ENABLED: 1, BUFFER_MODE: false }
  - { PREVIEW: false, SPECIALIZED: false, BUFFER_MODE: true }
  - { PREVIEW: true, SPECIALIZED: false, BUFFER_MODE: true }
--- */

//!include "./include/push_constants.tmpl.wgsl"
//!include "./include/grain_common.tmpl.wgsl"

alias RgbaPixel = vec4<f32>;

const WG_WIDTH: u32 = 16u;
const WG_HEIGHT: u32 = 8u;
const WG_THREADS: u32 = WG_WIDTH * WG_HEIGHT;
const SHARED_APRON: i32 = 3;
const SHARED_TILE_WIDTH: u32 = 22u;
const SHARED_TILE_HEIGHT: u32 = 14u;
const SHARED_TILE_ELEMENTS: u32 = SHARED_TILE_WIDTH * SHARED_TILE_HEIGHT;
const DEFAULT_LUT_DIM: u32 = 33u;
const BLUR_DOWNSAMPLE_FACTOR: i32 = 4;
const OPAQUE_ALPHA: f32 = 1.0;

//!if BUFFER_MODE
@group(0) @binding(0) var<storage, read> input_pixels: array<RgbaPixel>;
@group(0) @binding(1) var<storage, read_write> output_pixels: array<RgbaPixel>;
@group(0) @binding(2) var<storage, read> lut_pixels: array<RgbaPixel>;
@group(0) @binding(3) var<storage, read> blurred_pixels: array<RgbaPixel>;
//!else
@group(0) @binding(0) var input_tex: texture_2d<f32>;
@group(0) @binding(1) var output_tex: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var lut_tex: texture_3d<f32>;
@group(0) @binding(3) var lut_samp: sampler;
@group(0) @binding(4) var blurred_tex: texture_2d<f32>;
//!endif

struct FilmSimUniforms {
    color_matrix: mat4x4<f32>,
    saturation: f32,
};
//!if BUFFER_MODE
@group(0) @binding(4) var<uniform> film_sim: FilmSimUniforms;
//!else
@group(0) @binding(5) var<uniform> film_sim: FilmSimUniforms;

//!if PREVIEW
@group(0) @binding(6) var input_samp: sampler;
//!endif
//!endif

//!if SPECIALIZED
fn active_log_mode() -> i32 { return SPEC_LOG_MODE; }
fn active_lut_enabled() -> i32 { return SPEC_LUT_ENABLED; }
fn active_tonemap_mode() -> i32 { return SPEC_TONEMAP_MODE; }
fn active_is_raw() -> i32 { return SPEC_IS_RAW; }
//!else
fn active_log_mode() -> i32 { return pc_log_mode(); }
fn active_lut_enabled() -> i32 { return pc_lut_enabled(); }
fn active_tonemap_mode() -> i32 { return pc_tonemap_mode(); }
fn active_is_raw() -> i32 { return pc_is_raw(); }
//!endif


const LIGHT_LEAK_RED: f32 = 0.98;
const LIGHT_LEAK_GREEN: f32 = 0.31;

// === AgX Tone Mapping ===
const AGX_C6: f32 = 15.5;
const AGX_C5: f32 = -40.14;
const AGX_C4: f32 = 31.96;
const AGX_C3: f32 = -6.868;
const AGX_C2: f32 = 0.4298;
const AGX_C1: f32 = 0.1191;
const AGX_C0: f32 = -0.00232;
const AGX_MIN_EV: f32 = -12.47393;
const AGX_MAX_EV: f32 = 4.026069;
const AGX_EV_RANGE: f32 = AGX_MAX_EV - AGX_MIN_EV;
const AGX_MIN_VAL: f32 = 1e-10;

fn agx_default_contrast_approx(x: vec3<f32>) -> vec3<f32> {
    let x2 = x * x;
    let x4 = x2 * x2;
    return AGX_C6 * x4 * x2
           + AGX_C5 * x4 * x
           + AGX_C4 * x4
           + AGX_C3 * x2 * x
           + AGX_C2 * x2
           + AGX_C1 * x
           + AGX_C0;
}

fn agx_tonemap(val_in: vec3<f32>) -> vec3<f32> {
    var val = max(val_in, vec3<f32>(AGX_MIN_VAL));
    val = log2(val);
    val = (val - AGX_MIN_EV) / AGX_EV_RANGE;
    val = clamp(val, vec3<f32>(0.0), vec3<f32>(1.0));
    val = agx_default_contrast_approx(val);
    return val;
}

fn reinhard_tonemap(x: vec3<f32>) -> vec3<f32> {
    return x / (1.0 + x);
}

const ACES_A: f32 = 2.51;
const ACES_B: f32 = 0.03;
const ACES_C: f32 = 2.43;
const ACES_D: f32 = 0.59;
const ACES_E: f32 = 0.14;

fn aces_tonemap(x: vec3<f32>) -> vec3<f32> {
    return clamp((x * (ACES_A * x + ACES_B)) / (x * (ACES_C * x + ACES_D) + ACES_E), vec3<f32>(0.0), vec3<f32>(1.0));
}

const S_CURVE_NEUTRAL_MIDPOINT: f32 = 0.5;
const S_CURVE_EPSILON: f32 = 0.01;
const S_CURVE_MIN_DENOM: f32 = 0.001;

fn apply_s_curve_scalar(v: f32, k: f32) -> f32 {
    if (v < S_CURVE_NEUTRAL_MIDPOINT) {
        return S_CURVE_NEUTRAL_MIDPOINT * pow(max(2.0 * v, 1e-6), k);
    }
    return 1.0 - S_CURVE_NEUTRAL_MIDPOINT * pow(max(2.0 * (1.0 - v), 1e-6), k);
}

fn apply_s_curve(color: vec3<f32>, midpoint: f32) -> vec3<f32> {
    if (abs(midpoint - S_CURVE_NEUTRAL_MIDPOINT) <= S_CURVE_EPSILON) {
        return color;
    }

    let c = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    let k = midpoint / max(1.0 - midpoint, S_CURVE_MIN_DENOM);
    return vec3<f32>(
        apply_s_curve_scalar(c.r, k),
        apply_s_curve_scalar(c.g, k),
        apply_s_curve_scalar(c.b, k)
    );
}

fn get_pixel_color(coords: vec2<i32>) -> vec3<f32> {
//!if BUFFER_MODE
    let max_c = vec2<i32>(i32(pc.width) - 1, i32(pc.height) - 1);
    let c = clamp(coords, vec2<i32>(0), max_c);
    return input_pixels[u32(c.y) * u32(pc.width) + u32(c.x)].rgb;
//!else
    return textureLoad(input_tex, coords, 0).rgb;
//!endif
}

fn get_blurred_pixel_color(coords: vec2<i32>) -> vec3<f32> {
//!if BUFFER_MODE
    let bw = max(1, i32(pc.width) / BLUR_DOWNSAMPLE_FACTOR);
    let bh = max(1, i32(pc.height) / BLUR_DOWNSAMPLE_FACTOR);
    let bc = clamp(coords / BLUR_DOWNSAMPLE_FACTOR, vec2<i32>(0), vec2<i32>(bw - 1, bh - 1));
    return blurred_pixels[u32(bc.y) * u32(bw) + u32(bc.x)].rgb;
//!elif PREVIEW
    let uv = (vec2<f32>(coords) + 0.5) / vec2<f32>(pc.width, pc.height);
    return textureSampleLevel(blurred_tex, input_samp, uv, 0.0).rgb;
//!else
    return textureLoad(blurred_tex, coords, 0).rgb;
//!endif
}

fn get_pixel_color_bilinear(uv: vec2<f32>) -> vec3<f32> {
    let coords = uv * vec2<f32>(pc.width, pc.height) - 0.5;
    let f = fract(coords);
    let i = vec2<i32>(floor(coords));

    let max_coords = vec2<i32>(i32(pc.width - 1.0), i32(pc.height - 1.0));
    let c00 = get_pixel_color(clamp(i, vec2<i32>(0, 0), max_coords));
    let c10 = get_pixel_color(clamp(i + vec2<i32>(1, 0), vec2<i32>(0, 0), max_coords));
    let c01 = get_pixel_color(clamp(i + vec2<i32>(0, 1), vec2<i32>(0, 0), max_coords));
    let c11 = get_pixel_color(clamp(i + vec2<i32>(1, 1), vec2<i32>(0, 0), max_coords));

    let c0 = mix(c00, c10, f.x);
    let c1 = mix(c01, c11, f.x);
    return mix(c0, c1, f.y);
}

fn apply_lens_distortion(uv: vec2<f32>, amount: f32) -> vec2<f32> {
    if (amount == 0.0) {
        return uv;
    }
    let cc = uv - 0.5;
    let dist = dot(cc, cc);
    return uv + cc * (dist * amount);
}

fn apply_lens_shading_correction(uv: vec2<f32>, color: vec3<f32>) -> vec3<f32> {
    // Procedural Per-channel gain map to correct vignetting and color shading
    let dist = distance(uv, vec2<f32>(0.5));
    let r2 = dist * dist;
    let gain_r = 1.0 + pc.lens_shading_r * r2;
    let gain_g = 1.0 + pc.lens_shading_g * r2;
    let gain_b = 1.0 + pc.lens_shading_b * r2;
    return color * vec3<f32>(gain_r, gain_g, gain_b);
}

// Radial per-channel UV offset for proper chromatic aberration correction.
// R shifts outward and B shifts inward relative to G, simulating lateral CA.
const CA_SHIFT_SCALE: f32 = 0.01;

fn apply_chromatic_aberration_correction(coords: vec2<i32>, color: vec3<f32>, center_luma: f32) -> vec3<f32> {
    if (pc.chromatic_aberration_amount <= 0.0) {
        return color;
    }
    let uv = (vec2<f32>(coords) + 0.5) / vec2<f32>(pc.width, pc.height);
    let center = vec2<f32>(0.5, 0.5);
    let offset = uv - center;
    let dist = length(offset);

    let shift = pc.chromatic_aberration_amount * dist * CA_SHIFT_SCALE;
    let uv_r = uv + offset * shift;
    let uv_b = uv - offset * shift;

    let r = get_pixel_color_bilinear(uv_r).r;
    let b = get_pixel_color_bilinear(uv_b).b;

    return vec3<f32>(r, color.g, b);
}

fn apply_light_leak(color: vec3<f32>, uv: vec2<f32>, intensity: f32) -> vec3<f32> {
    if (intensity <= 0.0) {
        return color;
    }
    let one_minus_u = max(1.0 - uv.x, 0.0);
    let leak_factor = one_minus_u * one_minus_u;
    var result = color;
    result.r += LIGHT_LEAK_RED * leak_factor * intensity;
    result.g += LIGHT_LEAK_GREEN * leak_factor * intensity;
    return result;
}

// === Per-Channel Tone Curves ===
// Applies independent toe (shadow compression) and shoulder (highlight rolloff)
// per R/G/B channel. When both toe and shoulder are 0 for a channel, it is a no-op.
fn apply_channel_curve(value: f32, toe: f32, shoulder: f32) -> f32 {
    if (toe == 0.0 && shoulder == 0.0) {
        return value;
    }
    var v = clamp(value, 0.0, 1.0);
    // Toe: compress shadows (value < 0.5) — higher toe = darker shadows
    if (toe > 0.0 && v < 0.5) {
        let t = max(v / 0.5, 1e-6);
        v = 0.5 * pow(t, 1.0 + toe * 2.0);
    }
    // Shoulder: compress highlights (value >= 0.5) — higher shoulder = softer highlights
    if (shoulder > 0.0 && v >= 0.5) {
        let t = clamp((v - 0.5) / 0.5, 0.0, 1.0);
        v = 0.5 + 0.5 * (1.0 - pow(max(1.0 - t, 1e-6), 1.0 + shoulder * 2.0));
    }
    return v;
}

fn apply_per_channel_curves(color: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        apply_channel_curve(color.r, pc.curves_toe_r, pc.curves_shoulder_r),
        apply_channel_curve(color.g, pc.curves_toe_g, pc.curves_shoulder_g),
        apply_channel_curve(color.b, pc.curves_toe_b, pc.curves_shoulder_b)
    );
}

// === HSL Selective Color ===
const PI: f32 = 3.14159265359;
const DEG_TO_RAD: f32 = 0.01745329252;
const HSL_TRANSITION_WIDTH: f32 = 30.0;

// Hue centers in degrees for the 8 ranges
const HUE_REDS: f32 = 0.0;
const HUE_ORANGES: f32 = 30.0;
const HUE_YELLOWS: f32 = 60.0;
const HUE_GREENS: f32 = 120.0;
const HUE_CYANS: f32 = 180.0;
const HUE_BLUES: f32 = 240.0;
const HUE_PURPLES: f32 = 270.0;
const HUE_MAGENTAS: f32 = 300.0;

fn hue_distance(a: f32, b: f32) -> f32 {
    let d = abs(a - b);
    return min(d, 360.0 - d);
}

fn rgb_to_hsl(c: vec3<f32>) -> vec3<f32> {
    let mx = max(max(c.r, c.g), c.b);
    let mn = min(min(c.r, c.g), c.b);
    let l = (mx + mn) * 0.5;
    let d = mx - mn;
    if (d <= 1e-5) {
        return vec3<f32>(0.0, 0.0, l);
    }
    var s = d / max(2.0 - mx - mn, 1e-5);
    if (l < 0.5) {
        s = d / max(mx + mn, 1e-5);
    }
    var h = 0.0;
    if (mx == c.r) {
        h = (c.g - c.b) / d;
        if (c.g < c.b) {
            h += 6.0;
        }
    } else if (mx == c.g) {
        h = (c.b - c.r) / d + 2.0;
    } else {
        h = (c.r - c.g) / d + 4.0;
    }
    h *= 60.0;
    return vec3<f32>(h, s, l);
}

fn hue_to_rgb(p: f32, q: f32, t_in: f32) -> f32 {
    let t = fract(t_in + 1.0);
    if (t < 1.0 / 6.0) {
        return p + (q - p) * 6.0 * t;
    }
    if (t < 0.5) {
        return q;
    }
    if (t < 2.0 / 3.0) {
        return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
    }
    return p;
}

fn hsl_to_rgb(hsl: vec3<f32>) -> vec3<f32> {
    let h = hsl.x;
    let s = hsl.y;
    let l = hsl.z;
    if (s <= 0.0) {
        return vec3<f32>(l, l, l);
    }
    var q = l + s - l * s;
    if (l < 0.5) {
        q = l * (1.0 + s);
    }
    let p = 2.0 * l - q;
    let h_norm = clamp(h / 360.0, 0.0, 1.0);

    let r = hue_to_rgb(p, q, h_norm + 1.0 / 3.0);
    let g = hue_to_rgb(p, q, h_norm);
    let b = hue_to_rgb(p, q, h_norm + 2.0 / 3.0);
    return vec3<f32>(r, g, b);
}

fn get_hue_weight(hue: f32, center: f32) -> f32 {
    let d = hue_distance(hue, center);
    return clamp(1.0 - d / HSL_TRANSITION_WIDTH, 0.0, 1.0);
}

fn apply_hsl_selective_color(color: vec3<f32>) -> vec3<f32> {
    var hsl = rgb_to_hsl(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)));
    let h = hsl.x;

    // Accumulate weighted saturation and luminance adjustments
    var sat_adj = 0.0;
    var lum_adj = 0.0;
    var total_w = 0.0;

    let w0 = get_hue_weight(h, HUE_REDS);      sat_adj += w0 * pc.hsl_sat_reds;      lum_adj += w0 * pc.hsl_lum_reds;      total_w += w0;
    let w1 = get_hue_weight(h, HUE_ORANGES);   sat_adj += w1 * pc.hsl_sat_oranges;   lum_adj += w1 * pc.hsl_lum_oranges;   total_w += w1;
    let w2 = get_hue_weight(h, HUE_YELLOWS);   sat_adj += w2 * pc.hsl_sat_yellows;   lum_adj += w2 * pc.hsl_lum_yellows;   total_w += w2;
    let w3 = get_hue_weight(h, HUE_GREENS);    sat_adj += w3 * pc.hsl_sat_greens;    lum_adj += w3 * pc.hsl_lum_greens;    total_w += w3;
    let w4 = get_hue_weight(h, HUE_CYANS);     sat_adj += w4 * pc.hsl_sat_cyans;     lum_adj += w4 * pc.hsl_lum_cyans;     total_w += w4;
    let w5 = get_hue_weight(h, HUE_BLUES);     sat_adj += w5 * pc.hsl_sat_blues;     lum_adj += w5 * pc.hsl_lum_blues;     total_w += w5;
    let w6 = get_hue_weight(h, HUE_PURPLES);   sat_adj += w6 * pc.hsl_sat_purples;   lum_adj += w6 * pc.hsl_lum_purples;   total_w += w6;
    let w7 = get_hue_weight(h, HUE_MAGENTAS);  sat_adj += w7 * pc.hsl_sat_magentas;  lum_adj += w7 * pc.hsl_lum_magentas;  total_w += w7;

    if (total_w <= 0.0) {
        return color;
    }
    sat_adj /= total_w;
    lum_adj /= total_w;

    if (abs(sat_adj) < 0.001 && abs(lum_adj) < 0.001) {
        return color;
    }

    let chroma_mask = smoothstep(0.0, 0.15, hsl.y);
    hsl.y = clamp(hsl.y + sat_adj * chroma_mask, 0.0, 1.0);
    hsl.z = clamp(hsl.z + lum_adj * chroma_mask, 0.0, 1.0);
    return hsl_to_rgb(hsl);
}

// === Split Toning ===
const SPLIT_TONE_BLEND_WIDTH: f32 = 0.3;
const SPLIT_TONE_PHASE_OFFSET: f32 = 2.09439510239; // 2*pi/3 (120 degrees)
const SPLIT_TONE_LUMA_SCALE: f32 = 2.0;

fn apply_split_toning(color: vec3<f32>) -> vec3<f32> {
    if (pc.split_shadow_saturation <= 0.0 && pc.split_highlight_saturation <= 0.0) {
        return color;
    }
    let luma = get_luma(color);

    // Balance shifts the midpoint: negative = more shadow toning, positive = more highlight toning
    let midpoint = 0.5 + pc.split_balance * 0.5;
    let shadow_blend = smoothstep(midpoint, midpoint - SPLIT_TONE_BLEND_WIDTH, luma);
    let highlight_blend = smoothstep(midpoint, midpoint + SPLIT_TONE_BLEND_WIDTH, luma);

    var result = color;
    // Shadow tint
    if (pc.split_shadow_saturation > 0.0 && shadow_blend > 0.0) {
        let hue_rad = pc.split_shadow_hue * DEG_TO_RAD;
        let tint = vec3<f32>(
            0.5 + 0.5 * cos(hue_rad),
            0.5 + 0.5 * cos(hue_rad - SPLIT_TONE_PHASE_OFFSET),
            0.5 + 0.5 * cos(hue_rad + SPLIT_TONE_PHASE_OFFSET)
        );
        let strength = shadow_blend * pc.split_shadow_saturation;
        result = mix(result, tint * luma * SPLIT_TONE_LUMA_SCALE, strength);
    }
    // Highlight tint
    if (pc.split_highlight_saturation > 0.0 && highlight_blend > 0.0) {
        let hue_rad = pc.split_highlight_hue * DEG_TO_RAD;
        let tint = vec3<f32>(
            0.5 + 0.5 * cos(hue_rad),
            0.5 + 0.5 * cos(hue_rad - SPLIT_TONE_PHASE_OFFSET),
            0.5 + 0.5 * cos(hue_rad + SPLIT_TONE_PHASE_OFFSET)
        );
        let strength = highlight_blend * pc.split_highlight_saturation;
        result = mix(result, tint * luma * SPLIT_TONE_LUMA_SCALE, strength);
    }
    return result;
}

// === Dithering ===
// Triangular-PDF dither to eliminate 8-bit banding in smooth gradients.
const DITHER_SCALE: f32 = 0.00196078431; // 0.5 / 255.0
const DITHER_OFFSET: vec2<i32> = vec2<i32>(7, 13);

fn apply_dither(color: vec3<f32>, coords: vec2<i32>) -> vec3<f32> {
    // Two uniform random values -> triangular distribution via subtraction
    let r1 = random(coords, pc.time);
    let r2 = random(coords + DITHER_OFFSET, pc.time);
    let tri_noise = (r1 - r2) * DITHER_SCALE;
    return color + vec3<f32>(tri_noise);
}

const SATURATION_EPSILON: f32 = 0.01;

fn apply_saturation(color: vec3<f32>, saturation: f32) -> vec3<f32> {
    if (abs(saturation - 1.0) <= SATURATION_EPSILON) {
        return color;
    }
    let luma = get_luma(color);
    return vec3<f32>(luma) + (color - vec3<f32>(luma)) * saturation;
}

const VIGNETTE_INNER_RADIUS: f32 = 0.4;
const VIGNETTE_OUTER_RADIUS: f32 = 0.8;

fn apply_vignette(color: vec3<f32>, uv: vec2<f32>, amount: f32) -> vec3<f32> {
    if (amount <= 0.0) {
        return color;
    }
    let dist = distance(uv, vec2<f32>(0.5));
    return color * (1.0 - amount * smoothstep(VIGNETTE_INNER_RADIUS, VIGNETTE_OUTER_RADIUS, dist));
}

// Reads a pixel from shared workgroup memory using the local coordinate offset within the shared tile.
fn shared_pixel_color(local_coords: vec2<i32>, offset: vec2<i32>) -> vec3<f32> {
    return shared_pixels[local_coords.y + offset.y][local_coords.x + offset.x].rgb;
}

const CAS_MIN_CONTRAST: f32 = 1e-5;
const CAS_WEIGHT_SCALE: f32 = -0.125;
const CAS_NEIGHBOR_COUNT: f32 = 4.0;

fn apply_cas_sharpening(coords: vec2<i32>, color: vec3<f32>, sharpening: f32, size: vec2<i32>) -> vec3<f32> {
    if (sharpening <= 0.0) {
        return color;
    }
    // Use shared memory instead of textureLoad for the 4 cardinal neighbors.
    // The shared tile has a 3-pixel apron, so ±1 offsets are always valid.
    let local_coords = vec2<i32>(coords.x % i32(WG_WIDTH), coords.y % i32(WG_HEIGHT)) + SHARED_APRON;
    let a = shared_pixel_color(local_coords, vec2<i32>(0, -1));
    let b = shared_pixel_color(local_coords, vec2<i32>(-1, 0));
    let d = shared_pixel_color(local_coords, vec2<i32>(1, 0));
    let e = shared_pixel_color(local_coords, vec2<i32>(0, 1));
    let mn = min(min(a, b), min(d, e));
    let mx = max(max(a, b), max(d, e));
    let amp = clamp(min(mn, 1.0 - mx) / max(mx - mn, vec3<f32>(CAS_MIN_CONTRAST)), vec3<f32>(0.0), vec3<f32>(1.0));
    let w = sqrt(amp) * (CAS_WEIGHT_SCALE * sharpening);
    return (color + (a + b + d + e) * w) / (1.0 + CAS_NEIGHBOR_COUNT * w);
}

fn get_lut_dims() -> vec3<i32> {
//!if BUFFER_MODE
    return vec3<i32>(i32(DEFAULT_LUT_DIM), i32(DEFAULT_LUT_DIM), i32(DEFAULT_LUT_DIM));
//!else
    return vec3<i32>(textureDimensions(lut_tex, 0));
//!endif
}

fn load_lut_texel(c: vec3<i32>) -> vec3<f32> {
//!if BUFFER_MODE
    let idx = (u32(c.z) * DEFAULT_LUT_DIM + u32(c.y)) * DEFAULT_LUT_DIM + u32(c.x);
    return lut_pixels[idx].rgb;
//!else
    return textureLoad(lut_tex, c, 0).rgb;
//!endif
}

fn get_input_dims() -> vec2<i32> {
//!if BUFFER_MODE
    return vec2<i32>(i32(pc.width), i32(pc.height));
//!else
    let tex_dims = textureDimensions(input_tex);
    return vec2<i32>(min(i32(pc.width), i32(tex_dims.x)), min(i32(pc.height), i32(tex_dims.y)));
//!endif
}

fn apply_lut(color_in: vec3<f32>) -> vec3<f32> {
    if (active_lut_enabled() > 0) {
        // Tetrahedral LUT Interpolation
        let c = clamp(color_in, vec3<f32>(0.0), vec3<f32>(1.0));
        let dims = vec3<f32>(get_lut_dims());
        let scale = dims - vec3<f32>(1.0);
        let scaled_c = c * scale;

        let base = vec3<i32>(floor(scaled_c));
        let fract_c = fract(scaled_c);

        let max_idx = vec3<i32>(dims) - vec3<i32>(1);
        let base_c = clamp(base, vec3<i32>(0), max_idx);

        let v000 = load_lut_texel(base_c);

        var c1 = vec3<i32>(0);
        var c2 = vec3<i32>(0);
        var c3 = vec3<i32>(0);

        if (fract_c.x > fract_c.y) {
            if (fract_c.y > fract_c.z) {
                c1 = vec3<i32>(1, 0, 0); c2 = vec3<i32>(1, 1, 0); c3 = vec3<i32>(1, 1, 1);
            } else if (fract_c.x > fract_c.z) {
                c1 = vec3<i32>(1, 0, 0); c2 = vec3<i32>(1, 0, 1); c3 = vec3<i32>(1, 1, 1);
            } else {
                c1 = vec3<i32>(0, 0, 1); c2 = vec3<i32>(1, 0, 1); c3 = vec3<i32>(1, 1, 1);
            }
        } else {
            if (fract_c.z > fract_c.y) {
                c1 = vec3<i32>(0, 0, 1); c2 = vec3<i32>(0, 1, 1); c3 = vec3<i32>(1, 1, 1);
            } else if (fract_c.z > fract_c.x) {
                c1 = vec3<i32>(0, 1, 0); c2 = vec3<i32>(0, 1, 1); c3 = vec3<i32>(1, 1, 1);
            } else {
                c1 = vec3<i32>(0, 1, 0); c2 = vec3<i32>(1, 1, 0); c3 = vec3<i32>(1, 1, 1);
            }
        }

        let v1 = load_lut_texel(clamp(base + c1, vec3<i32>(0), max_idx));
        let v2 = load_lut_texel(clamp(base + c2, vec3<i32>(0), max_idx));
        let v3 = load_lut_texel(clamp(base + c3, vec3<i32>(0), max_idx));

        var result = vec3<f32>(0.0);
        if (fract_c.x > fract_c.y) {
            if (fract_c.y > fract_c.z) {
                result = (1.0 - fract_c.x) * v000 + (fract_c.x - fract_c.y) * v1 + (fract_c.y - fract_c.z) * v2 + fract_c.z * v3;
            } else if (fract_c.x > fract_c.z) {
                result = (1.0 - fract_c.x) * v000 + (fract_c.x - fract_c.z) * v1 + (fract_c.z - fract_c.y) * v2 + fract_c.y * v3;
            } else {
                result = (1.0 - fract_c.z) * v000 + (fract_c.z - fract_c.x) * v1 + (fract_c.x - fract_c.y) * v2 + fract_c.y * v3;
            }
        } else {
            if (fract_c.z > fract_c.y) {
                result = (1.0 - fract_c.z) * v000 + (fract_c.z - fract_c.y) * v1 + (fract_c.y - fract_c.x) * v2 + fract_c.x * v3;
            } else if (fract_c.z > fract_c.x) {
                result = (1.0 - fract_c.y) * v000 + (fract_c.y - fract_c.z) * v1 + (fract_c.z - fract_c.x) * v2 + fract_c.x * v3;
            } else {
                result = (1.0 - fract_c.y) * v000 + (fract_c.y - fract_c.x) * v1 + (fract_c.x - fract_c.z) * v2 + fract_c.z * v3;
            }
        }
        return result;
    }
    return color_in;
}

fn apply_log_curve(c: vec3<f32>) -> vec3<f32> {
    return log2(c + vec3<f32>(1.0));
}

fn invert_log_curve(c: vec3<f32>) -> vec3<f32> {
    return pow(vec3<f32>(2.0), c) - vec3<f32>(1.0);
}

// --- NLM-Inspired Patch-Based Denoise ---
// Compares 3×3 patches in a 5×5 search window for superior texture retention.
// Luma-adaptive sigma provides stronger smoothing in dark areas.
const NLM_PATCH_SAMPLES: f32 = 5.0;
const NLM_SEARCH_RADIUS: i32 = 2; // 5x5 search window
const NLM_BASE_SIGMA: f32 = 20.0;
const NLM_DARK_SIGMA_BOOST: f32 = 40.0;
const NLM_MIN_STRENGTH: f32 = 0.001;
const NLM_SPATIAL_DENOM: f32 = 8.0; // 2 * sigma_spatial^2 for sigma_spatial = 2.0

var<workgroup> shared_pixels: array<array<RgbaPixel, SHARED_TILE_WIDTH>, SHARED_TILE_HEIGHT>;

fn compute_patch_distance(local_coords: vec2<i32>, offset: vec2<i32>, use_color: bool) -> f32 {
    let c0 = shared_pixels[local_coords.y][local_coords.x].rgb;
    let c0_off = shared_pixels[local_coords.y + offset.y][local_coords.x + offset.x].rgb;

    let c1 = shared_pixels[local_coords.y - 1][local_coords.x].rgb;
    let c1_off = shared_pixels[local_coords.y + offset.y - 1][local_coords.x + offset.x].rgb;

    let c2 = shared_pixels[local_coords.y + 1][local_coords.x].rgb;
    let c2_off = shared_pixels[local_coords.y + offset.y + 1][local_coords.x + offset.x].rgb;

    let c3 = shared_pixels[local_coords.y][local_coords.x - 1].rgb;
    let c3_off = shared_pixels[local_coords.y + offset.y][local_coords.x + offset.x - 1].rgb;

    let c4 = shared_pixels[local_coords.y][local_coords.x + 1].rgb;
    let c4_off = shared_pixels[local_coords.y + offset.y][local_coords.x + offset.x + 1].rgb;

    if (use_color) {
        let d0 = c0 - c0_off;
        let d1 = c1 - c1_off;
        let d2 = c2 - c2_off;
        let d3 = c3 - c3_off;
        let d4 = c4 - c4_off;
        return (dot(d0, d0) + dot(d1, d1) + dot(d2, d2) + dot(d3, d3) + dot(d4, d4)) / NLM_PATCH_SAMPLES;
    } else {
        let l0 = get_luma(c0) - get_luma(c0_off);
        let l1 = get_luma(c1) - get_luma(c1_off);
        let l2 = get_luma(c2) - get_luma(c2_off);
        let l3 = get_luma(c3) - get_luma(c3_off);
        let l4 = get_luma(c4) - get_luma(c4_off);
        return (l0*l0 + l1*l1 + l2*l2 + l3*l3 + l4*l4) / NLM_PATCH_SAMPLES;
    }
}

fn apply_nlm_denoise(coords: vec2<i32>, center_color: vec3<f32>, center_luma: f32, size: vec2<i32>) -> vec3<f32> {
    var result = center_color;
    let do_chroma = pc.denoise_chroma > 0.0;
    let do_luma = pc.denoise_luma > 0.0;

    if (!do_chroma && !do_luma) {
        return result;
    }

    // Luma-adaptive filter strength: stronger in dark areas
    let luma_norm = clamp(center_luma, 0.0, 1.0);
    let base_sigma_c = (NLM_BASE_SIGMA + NLM_DARK_SIGMA_BOOST * (1.0 - luma_norm)) * max(NLM_MIN_STRENGTH, pc.denoise_chroma);
    let h2_c = 2.0 * base_sigma_c * base_sigma_c;
    let base_sigma_l = (NLM_BASE_SIGMA + NLM_DARK_SIGMA_BOOST * (1.0 - luma_norm)) * max(NLM_MIN_STRENGTH, pc.denoise_luma);
    let h2_l = 2.0 * base_sigma_l * base_sigma_l;

    var sum_color = vec3<f32>(0.0);
    var weight_color = 0.0;
    var sum_luma = 0.0;
    var weight_luma = 0.0;

    let local_coords = vec2<i32>(coords.x % i32(WG_WIDTH), coords.y % i32(WG_HEIGHT)) + SHARED_APRON;

    for (var dy: i32 = -NLM_SEARCH_RADIUS; dy <= NLM_SEARCH_RADIUS; dy++) {
        for (var dx: i32 = -NLM_SEARCH_RADIUS; dx <= NLM_SEARCH_RADIUS; dx++) {
            let offset = vec2<i32>(dx, dy);
            let n_color = shared_pixels[local_coords.y + dy][local_coords.x + dx].rgb;
            let n_luma = get_luma(n_color);

            // Spatial weight (Gaussian falloff with distance)
            let dist2 = f32(dx * dx + dy * dy);
            let spatial_w = exp(-dist2 / NLM_SPATIAL_DENOM);

            if (do_chroma) {
                let patch_dist = compute_patch_distance(local_coords, offset, true);
                let w = spatial_w * exp(-patch_dist / h2_c);
                sum_color += n_color * w;
                weight_color += w;
            }

            if (do_luma) {
                let patch_dist = compute_patch_distance(local_coords, offset, false);
                let w = spatial_w * exp(-patch_dist / h2_l);
                sum_luma += n_luma * w;
                weight_luma += w;
            }
        }
    }

    // Apply chroma denoise: smooth color while preserving original luminance
    if (do_chroma && weight_color > 0.0) {
        let smooth_color = sum_color / weight_color;
        let smooth_luma = get_luma(smooth_color);
        result = smooth_color + vec3<f32>(center_luma - smooth_luma);
    }

    // Apply luma denoise: smooth luminance while preserving chromaticity
    if (do_luma && weight_luma > 0.0) {
        let smooth_luma = sum_luma / weight_luma;
        let current_luma = get_luma(result);
        if (current_luma > 0.0) {
            result *= (smooth_luma / current_luma);
        } else {
            result = vec3<f32>(smooth_luma);
        }
    }

    return result;
}

// --- Clarity (local contrast enhancement via blur) ---
const CLARITY_RADIUS: i32 = 1;
const CLARITY_SPATIAL_DENOM: f32 = 2.0;

fn apply_clarity(coords: vec2<i32>, color: vec3<f32>, center_luma: f32, size: vec2<i32>) -> vec3<f32> {
    if (pc.clarity <= 0.0) {
        return color;
    }
    let local_coords = vec2<i32>(coords.x % i32(WG_WIDTH), coords.y % i32(WG_HEIGHT)) + SHARED_APRON;
    var blur_luma = 0.0;
    var total_w = 0.0;
    for (var dy: i32 = -CLARITY_RADIUS; dy <= CLARITY_RADIUS; dy++) {
        for (var dx: i32 = -CLARITY_RADIUS; dx <= CLARITY_RADIUS; dx++) {
            let n = shared_pixel_color(local_coords, vec2<i32>(dx, dy));
            let spatial_w = exp(-f32(dx * dx + dy * dy) / CLARITY_SPATIAL_DENOM);
            blur_luma += get_luma(n) * spatial_w;
            total_w += spatial_w;
        }
    }
    blur_luma /= total_w;
    let detail = center_luma - blur_luma;
    return color + vec3<f32>(pc.clarity * detail);
}

// --- Halation (warm bloom from highlights) ---
const HALATION_LUMA_THRESHOLD: f32 = 0.6;
const HALATION_STRENGTH_SCALE: f32 = 0.7;
const HALATION_GREEN_RATIO: f32 = 0.25;

fn apply_halation(coords: vec2<i32>, color: vec3<f32>) -> vec3<f32> {
    if (pc.halation_amount <= 0.0) {
        return color;
    }
    let blurred_color = get_blurred_pixel_color(coords);
    let b_luma = get_luma(blurred_color);
    if (b_luma > HALATION_LUMA_THRESHOLD) {
        let bloom = (b_luma - HALATION_LUMA_THRESHOLD) * pc.halation_amount * HALATION_STRENGTH_SCALE;
        return vec3<f32>(color.r + bloom, color.g + bloom * HALATION_GREEN_RATIO, color.b);
    }
    return color;
}

const EV_EPSILON: f32 = 0.01;
const CONTRAST_EPSILON: f32 = 0.01;
const AWB_REFERENCE_TEMP: f32 = 5500.0;
const AWB_TINT_DIVISOR: f32 = 100.0;
const AWB_MIN_GAIN: f32 = 0.5;
const AWB_MAX_GAIN: f32 = 2.0;
const HIGHLIGHT_ROLLOFF_START: f32 = 0.8;

fn apply_basic_adjustments(color_in: vec3<f32>) -> vec3<f32> {
    var color = color_in;

    // EV Comp
    if (abs(pc.exposure_compensation) > EV_EPSILON) {
        color *= pow(2.0, pc.exposure_compensation);
    }

    // AWB
    let offset_factor = pc.temperature / AWB_REFERENCE_TEMP;
    let tint_factor = pc.tint / AWB_TINT_DIVISOR;
    let awb_r = clamp(1.0 / offset_factor, AWB_MIN_GAIN, AWB_MAX_GAIN);
    let awb_g = clamp(1.0 - tint_factor, AWB_MIN_GAIN, AWB_MAX_GAIN);
    let awb_b = clamp(offset_factor, AWB_MIN_GAIN, AWB_MAX_GAIN);
    color *= vec3<f32>(awb_r, awb_g, awb_b);

    // Shadows & Highlights
    color = color + pc.shadow_lift * (1.0 - color);
    color = mix(color, vec3<f32>(1.0), pc.highlight_rolloff * smoothstep(vec3<f32>(HIGHLIGHT_ROLLOFF_START), vec3<f32>(1.0), color));

    // Contrast
    if (abs(pc.contrast - 1.0) > CONTRAST_EPSILON) {
        color = (color - 0.5) * pc.contrast + 0.5;
    }

    return color;
}

const LOCAL_TM_RADIUS: i32 = 2;
const LOCAL_TM_SIGMA_S2: f32 = 4.0;
const LOCAL_TM_SIGMA_R2: f32 = 0.1;
const LOCAL_TM_INV_TWO_SIGMA_S2: f32 = 1.0 / (2.0 * LOCAL_TM_SIGMA_S2);
const LOCAL_TM_INV_TWO_SIGMA_R2: f32 = 1.0 / (2.0 * LOCAL_TM_SIGMA_R2);
const LOCAL_TM_EPSILON: f32 = 1e-5;

fn apply_local_tonemapping(coords: vec2<i32>, color: vec3<f32>, center_luma: f32) -> vec3<f32> {
    var sum_luma = 0.0;
    var sum_w = 0.0;
    let local_coords = vec2<i32>(coords.x % i32(WG_WIDTH), coords.y % i32(WG_HEIGHT)) + SHARED_APRON;

    for (var dy: i32 = -LOCAL_TM_RADIUS; dy <= LOCAL_TM_RADIUS; dy++) {
        for (var dx: i32 = -LOCAL_TM_RADIUS; dx <= LOCAL_TM_RADIUS; dx++) {
            let n_color = shared_pixels[local_coords.y + dy][local_coords.x + dx].rgb;
            let n_luma = get_luma(n_color);
            let dist_s = f32(dx * dx + dy * dy);
            let dist_r = n_luma - center_luma;
            let w = exp(-dist_s * LOCAL_TM_INV_TWO_SIGMA_S2 - (dist_r * dist_r) * LOCAL_TM_INV_TWO_SIGMA_R2);
            sum_luma += n_luma * w;
            sum_w += w;
        }
    }
    let base_luma = sum_luma / max(sum_w, LOCAL_TM_EPSILON);

    // Compress base layer (HDR scene handling)
    let compressed_base = base_luma / (1.0 + base_luma);
    let detail = center_luma / max(base_luma, LOCAL_TM_EPSILON);
    let local_mapped_luma = compressed_base * detail;

    let tonemapped_color = color * (local_mapped_luma / max(center_luma, LOCAL_TM_EPSILON));
    return mix(color, tonemapped_color, pc.local_tonemap_strength);
}

const TONEMAP_MODE_ACES: i32 = 1;
const TONEMAP_MODE_REINHARD: i32 = 2;
const LOG_MODE_ENCODE: i32 = 1;
const LOG_MODE_DECODE: i32 = 2;

fn apply_capture_effects(color_in: vec3<f32>, coords: vec2<i32>, center_luma: f32) -> vec3<f32> {
    var color = color_in;
    // HDR Intensity (ACES base scale) — only for raw/linear input
    let hdr_contrast = 1.0 + pc.hdr_intensity;
    color = (color - 0.5) * hdr_contrast + 0.5;

    // S-Curve
    color = apply_s_curve(color, pc.curves_midpoint);

    // Local Tonemapping
    color = apply_local_tonemapping(coords, color, center_luma);

    // Tonemapping — designed for linear HDR data
//!if SPECIALIZED
//!if SPEC_TONEMAP_MODE == 1
    color = aces_tonemap(color);
//!elif SPEC_TONEMAP_MODE == 2
    color = reinhard_tonemap(color);
//!else
    color = agx_tonemap(color);
//!endif
//!else
    let tm = active_tonemap_mode();
    if (tm == TONEMAP_MODE_ACES) {
        color = aces_tonemap(color);
    } else if (tm == TONEMAP_MODE_REINHARD) {
        color = reinhard_tonemap(color);
    } else {
        color = agx_tonemap(color);
    }
//!endif

    return color;
}

//!if PREVIEW
const FALSE_COLOR_SHADOW_MAX: f32 = 0.1;
const FALSE_COLOR_HIGHLIGHT_MIN: f32 = 0.9;
const FALSE_COLOR_MIDTONE_CENTER: f32 = 0.5;
const FALSE_COLOR_MIDTONE_HALF_WIDTH: f32 = 0.05;
const FALSE_COLOR_SKIN_MIN: f32 = 0.7;
const FALSE_COLOR_SKIN_MAX: f32 = 0.8;
const FALSE_COLOR_SHADOW_RGB: vec3<f32> = vec3<f32>(0.0, 0.2, 0.8);
const FALSE_COLOR_HIGHLIGHT_RGB: vec3<f32> = vec3<f32>(0.9, 0.1, 0.1);
const FALSE_COLOR_MIDTONE_RGB: vec3<f32> = vec3<f32>(0.1, 0.8, 0.1);
const FALSE_COLOR_SKIN_RGB: vec3<f32> = vec3<f32>(0.9, 0.9, 0.1);

const WAVEFORM_TOP_Y: f32 = 0.8;
const WAVEFORM_HEIGHT_FRAC: f32 = 0.2;
const WAVEFORM_LINE_THICKNESS: f32 = 0.01;
const WAVEFORM_COLOR: vec3<f32> = vec3<f32>(0.0, 1.0, 0.0);

const ZEBRA_LUMA_THRESHOLD: f32 = 0.95;
const ZEBRA_TIME_SPEED: f32 = 50.0;
const ZEBRA_STRIPE_PERIOD: f32 = 20.0;
const ZEBRA_DUTY_CYCLE: f32 = 0.5;
const ZEBRA_COLOR: vec3<f32> = vec3<f32>(1.0, 0.0, 0.0);

const PEAKING_SENSITIVITY_SCALE: f32 = 0.9;
const PEAKING_COLOR_RED: i32 = 0;
const PEAKING_COLOR_GREEN: i32 = 1;

fn apply_preview_overlays(color_in: vec3<f32>, coords: vec2<i32>, size: vec2<i32>) -> vec3<f32> {
    var color = color_in;
    // False Color exposure mapping
    if (pc_false_color_enabled() > 0) {
        let luma = get_luma(color);
        if (luma < FALSE_COLOR_SHADOW_MAX) {
            color = FALSE_COLOR_SHADOW_RGB; // Blue for crushed shadows
        } else if (luma > FALSE_COLOR_HIGHLIGHT_MIN) {
            color = FALSE_COLOR_HIGHLIGHT_RGB; // Red for clipping highlights
        } else if (abs(luma - FALSE_COLOR_MIDTONE_CENTER) < FALSE_COLOR_MIDTONE_HALF_WIDTH) {
            color = FALSE_COLOR_MIDTONE_RGB; // Green for neutral midtones
        } else if (luma > FALSE_COLOR_SKIN_MIN && luma < FALSE_COLOR_SKIN_MAX) {
            color = FALSE_COLOR_SKIN_RGB; // Yellow for highlight skin tones
        } else {
            color = vec3<f32>(luma); // Monochrome gradient
        }
        return color;
    }

    // Waveform display
    if (pc_waveform_enabled() > 0) {
        let uv = (vec2<f32>(coords) + 0.5) / vec2<f32>(size);
        if (uv.y > WAVEFORM_TOP_Y) {
            let luma = get_luma(color);
            let target_y = 1.0 - luma * WAVEFORM_HEIGHT_FRAC;
            if (abs(uv.y - target_y) < WAVEFORM_LINE_THICKNESS) {
                color = WAVEFORM_COLOR;
            }
        }
    }

    // Zebra stripes
    if (pc_zebra_stripes_enabled() > 0) {
        let luma = get_luma(color);
        if (luma > ZEBRA_LUMA_THRESHOLD) {
            let stripe = fract((f32(coords.x) + f32(coords.y) + pc.time * ZEBRA_TIME_SPEED) / ZEBRA_STRIPE_PERIOD);
            if (stripe > ZEBRA_DUTY_CYCLE) {
                color = ZEBRA_COLOR;
            }
        }
    }

    // Focus peaking
    if (pc.peaking_sensitivity > 0.0) {
        let coordsL = clamp(coords + vec2<i32>(-1, 0), vec2<i32>(0), size - vec2<i32>(1));
        let coordsR = clamp(coords + vec2<i32>(1, 0), vec2<i32>(0), size - vec2<i32>(1));
        let coordsU = clamp(coords + vec2<i32>(0, -1), vec2<i32>(0), size - vec2<i32>(1));
        let coordsD = clamp(coords + vec2<i32>(0, 1), vec2<i32>(0), size - vec2<i32>(1));

        let lumaL = get_luma(get_pixel_color(coordsL));
        let lumaR = get_luma(get_pixel_color(coordsR));
        let lumaU = get_luma(get_pixel_color(coordsU));
        let lumaD = get_luma(get_pixel_color(coordsD));

        let edgeX = lumaL - lumaR;
        let edgeY = lumaU - lumaD;
        let edge = sqrt(edgeX * edgeX + edgeY * edgeY);

        if (edge > (1.0 - pc.peaking_sensitivity * PEAKING_SENSITIVITY_SCALE)) {
            let pk_color = pc_peaking_color();
            if (pk_color == PEAKING_COLOR_RED) {
                color = vec3<f32>(1.0, 0.0, 0.0);
            } else if (pk_color == PEAKING_COLOR_GREEN) {
                color = vec3<f32>(0.0, 1.0, 0.0);
            } else {
                color = vec3<f32>(1.0, 1.0, 1.0);
            }
        }
    }
    return color;
}
//!endif

fn process_pixel(coords: vec2<i32>) -> RgbaPixel {
    let size = get_input_dims();
    let uv = (vec2<f32>(coords) + 0.5) / vec2<f32>(pc.width, pc.height);
    var center_color = vec3<f32>(0.0);
    var center_luma = 0.0;
    let is_raw_mode = active_is_raw();
    let log_m = active_log_mode();

    if (is_raw_mode > 0) {
        let distorted_uv = apply_lens_distortion(uv, pc.lens_distortion_amount);
        center_color = get_pixel_color_bilinear(distorted_uv);
        center_color = apply_lens_shading_correction(distorted_uv, center_color);
        center_luma = get_luma(center_color);

        center_color = apply_chromatic_aberration_correction(coords, center_color, center_luma);
        center_color = apply_nlm_denoise(coords, center_color, center_luma, size);
        center_color = apply_clarity(coords, center_color, center_luma, size);
        center_color = apply_halation(coords, center_color);
        center_color = apply_cas_sharpening(coords, center_color, pc.sharpening, size);
    } else {
        center_color = get_pixel_color(coords);
        if (log_m == LOG_MODE_DECODE) {
            center_color = invert_log_curve(center_color);
        }
        center_luma = get_luma(center_color);
    }

    var color = center_color;

    if (is_raw_mode > 0) {
        color = (film_sim.color_matrix * vec4<f32>(color, OPAQUE_ALPHA)).rgb;
    }

    if (log_m == LOG_MODE_ENCODE) {
        return RgbaPixel(apply_log_curve(color), OPAQUE_ALPHA);
    }
    color = apply_basic_adjustments(color);

    if (is_raw_mode > 0) {
        let current_luma = get_luma(color);
        color = apply_capture_effects(color, coords, current_luma);

        // Sample 3D LUT in post-tonemapped [0.0, 1.0] display space
        if (active_lut_enabled() > 0) {
//!if BUFFER_MODE
            color = apply_lut(color);
//!else
            color = textureSampleLevel(lut_tex, lut_samp, clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)), 0.0).rgb;
//!endif
        }
    }

    color = apply_per_channel_curves(color);
    color = apply_hsl_selective_color(color);
    color = apply_saturation(color, pc.saturation);
    color = apply_vignette(color, uv, pc.vignette_amount);
    color = apply_split_toning(color);
    color = apply_light_leak(color, uv, pc.light_leak_intensity);
    color = apply_film_grain(color, coords, pc.grain_amount, pc.grain_roughness, pc.grain_color_correlation, pc.time);

    if (is_raw_mode == 0) {
        color = apply_lut(color);
    }

//!if PREVIEW
    color = apply_preview_overlays(color, coords, size);
//!endif

    return RgbaPixel(color, OPAQUE_ALPHA);
}

// Workgroup size: 16×8 = 128 threads.
// Uses shared memory tile of 22×14 (workgroup + 3-pixel apron) for NLM denoise,
// clarity, and CAS sharpening. 128 threads balances shared memory usage (4,928 bytes)
// against occupancy on Adreno/Mali mobile GPUs.
@compute @workgroup_size(WG_WIDTH, WG_HEIGHT, 1)
fn main(
    @builtin(global_invocation_id) global_id: vec3<u32>,
    @builtin(local_invocation_id) local_id: vec3<u32>,
    @builtin(workgroup_id) workgroup_id: vec3<u32>
) {
    let coords = vec2<i32>(global_id.xy);
    let size = get_input_dims();
    let max_c = size - vec2<i32>(1);

    let group_origin = vec2<i32>(i32(workgroup_id.x * WG_WIDTH), i32(workgroup_id.y * WG_HEIGHT));
    let local_idx = local_id.y * WG_WIDTH + local_id.x;

    for (var i: u32 = local_idx; i < SHARED_TILE_ELEMENTS; i += WG_THREADS) {
        let y = i / SHARED_TILE_WIDTH;
        let x = i % SHARED_TILE_WIDTH;
        let load_coords = clamp(group_origin + vec2<i32>(i32(x) - SHARED_APRON, i32(y) - SHARED_APRON), vec2<i32>(0), max_c);
//!if BUFFER_MODE
        shared_pixels[y][x] = input_pixels[u32(load_coords.y) * u32(pc.width) + u32(load_coords.x)];
//!else
        shared_pixels[y][x] = textureLoad(input_tex, load_coords, 0);
//!endif
    }
    workgroupBarrier();

    if (coords.x >= size.x || coords.y >= size.y) {
        return;
    }

    var color = process_pixel(coords);
    color = RgbaPixel(apply_dither(color.rgb, coords), color.a);
//!if BUFFER_MODE
    output_pixels[u32(coords.y) * u32(pc.width) + u32(coords.x)] = color;
//!else
    textureStore(output_tex, coords, color);
//!endif
}
