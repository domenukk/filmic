@group(0) @binding(__BINDING_INPUT__) var input_tex: texture_2d<f32>;
// #if PREVIEW
@group(0) @binding(__BINDING_INPUT_SAMP__) var input_samp: sampler;
// #endif
@group(0) @binding(__BINDING_OUTPUT__) var output_tex: texture_storage_2d<rgba16float, write>;
@group(0) @binding(__BINDING_LUT_TEX__) var lut_tex: texture_3d<f32>;
@group(0) @binding(__BINDING_LUT_SAMP__) var lut_samp: sampler;
@group(0) @binding(__BINDING_BLURRED__) var blurred_tex: texture_2d<f32>;

struct FilmSimUniforms {
    col0: vec4<f32>,
    col1: vec4<f32>,
    col2: vec4<f32>,
    col3: vec4<f32>,
    saturation: f32,
    pad1: f32,
    pad2: f32,
    pad3: f32,
};
@group(0) @binding(__BINDING_FILM_SIM_UNIFORMS__) var<uniform> film_sim: FilmSimUniforms;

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
    peaking_color: i32,
    zebra_stripes_enabled: i32,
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
    log_mode: i32,
    lut_enabled: i32,
    tonemap_mode: i32,
    is_raw: i32,
    black_level: f32,
    false_color_enabled: i32,
    waveform_enabled: i32,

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
};
var<push_constant> pc: PushConstants;

const LIGHT_LEAK_RED: f32 = 0.98;
const LIGHT_LEAK_GREEN: f32 = 0.31;

// === AgX Tone Mapping ===
fn agx_default_contrast_approx(x: vec3<f32>) -> vec3<f32> {
    let x2 = x * x;
    let x4 = x2 * x2;
    return 15.5 * x4 * x2
           - 40.14 * x4 * x
           + 31.96 * x4
           - 6.868 * x2 * x
           + 0.4298 * x2
           + 0.1191 * x
           - 0.00232;
}

fn agx_tonemap(val_in: vec3<f32>) -> vec3<f32> {
    let min_ev = -12.47393;
    let max_ev = 4.026069;
    var val = max(val_in, vec3<f32>(1e-10));
    val = log2(val);
    val = (val - min_ev) / (max_ev - min_ev);
    val = clamp(val, vec3<f32>(0.0), vec3<f32>(1.0));
    val = agx_default_contrast_approx(val);
    return val;
}

fn reinhard_tonemap(x: vec3<f32>) -> vec3<f32> {
    return x / (1.0 + x);
}

fn aces_tonemap(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

const LUMINANCE_COEFF: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);

fn get_luma(c: vec3<f32>) -> f32 {
    return dot(c, LUMINANCE_COEFF);
}

fn apply_s_curve(color: vec3<f32>, midpoint: f32) -> vec3<f32> {
    if (abs(midpoint - 0.5) <= 0.01) {
        return color;
    }
    
    let c = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    let k = midpoint / max(1.0 - midpoint, 0.001);
    
    let condition = c < vec3<f32>(0.5);
    
    let toe = 0.5 * pow(2.0 * c, vec3<f32>(k));
    let shoulder = 1.0 - 0.5 * pow(2.0 * (1.0 - c), vec3<f32>(k));
    
    return select(shoulder, toe, condition);
}

fn get_pixel_color(coords: vec2<i32>) -> vec3<f32> {
    return textureLoad(input_tex, coords, 0).rgb;
}

fn get_blurred_pixel_color(coords: vec2<i32>) -> vec3<f32> {
// #if PREVIEW
    let uv = (vec2<f32>(coords) + 0.5) / vec2<f32>(pc.width, pc.height);
    return textureSampleLevel(blurred_tex, input_samp, uv, 0.0).rgb;
// #endif
// #if CAPTURE
    return textureLoad(blurred_tex, coords, 0).rgb;
// #endif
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
    let leak_factor = pow(1.0 - uv.x, 2.0);
    var result = color;
    result.r += LIGHT_LEAK_RED * leak_factor * intensity;
    result.g += LIGHT_LEAK_GREEN * leak_factor * intensity;
    return result;
}

// #include "grain_common.wgsl"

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
        let t = v / 0.5;
        v = 0.5 * pow(t, 1.0 + toe * 2.0);
    }
    // Shoulder: compress highlights (value >= 0.5) — higher shoulder = softer highlights
    if (shoulder > 0.0 && v >= 0.5) {
        let t = (v - 0.5) / 0.5;
        v = 0.5 + 0.5 * (1.0 - pow(1.0 - t, 1.0 + shoulder * 2.0));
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
    if (mx == mn) {
        return vec3<f32>(0.0, 0.0, l);
    }
    let d = mx - mn;
    let s = select(d / (2.0 - mx - mn), d / (mx + mn), l < 0.5);
    var h = 0.0;
    if (mx == c.r) {
        h = (c.g - c.b) / d + select(0.0, 6.0, c.g < c.b);
    } else if (mx == c.g) {
        h = (c.b - c.r) / d + 2.0;
    } else {
        h = (c.r - c.g) / d + 4.0;
    }
    h *= 60.0;
    return vec3<f32>(h, s, l);
}

fn hsl_to_rgb(hsl: vec3<f32>) -> vec3<f32> {
    let h = hsl.x;
    let s = hsl.y;
    let l = hsl.z;
    if (s <= 0.0) {
        return vec3<f32>(l, l, l);
    }
    let q = select(l * (1.0 + s), l + s - l * s, l < 0.5);
    let p = 2.0 * l - q;
    let h_norm = h / 360.0;

    let tr = fract(h_norm + 1.0 / 3.0);
    let tg = fract(h_norm);
    let tb = fract(h_norm - 1.0 / 3.0);

    let r = select(select(p, q - (q - p) * (2.0 / 3.0 - tr) * 6.0, tr < 2.0 / 3.0), select(q, p + (q - p) * 6.0 * tr, tr < 1.0 / 6.0), tr < 0.5);
    let g = select(select(p, q - (q - p) * (2.0 / 3.0 - tg) * 6.0, tg < 2.0 / 3.0), select(q, p + (q - p) * 6.0 * tg, tg < 1.0 / 6.0), tg < 0.5);
    let b = select(select(p, q - (q - p) * (2.0 / 3.0 - tb) * 6.0, tb < 2.0 / 3.0), select(q, p + (q - p) * 6.0 * tb, tb < 1.0 / 6.0), tb < 0.5);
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

    hsl.y = clamp(hsl.y + sat_adj, 0.0, 1.0);
    hsl.z = clamp(hsl.z + lum_adj, 0.0, 1.0);
    return hsl_to_rgb(hsl);
}

// === Split Toning ===
fn apply_split_toning(color: vec3<f32>) -> vec3<f32> {
    if (pc.split_shadow_saturation <= 0.0 && pc.split_highlight_saturation <= 0.0) {
        return color;
    }
    let luma = get_luma(color);

    // Balance shifts the midpoint: negative = more shadow toning, positive = more highlight toning
    let midpoint = 0.5 + pc.split_balance * 0.5;
    let shadow_blend = smoothstep(midpoint, midpoint - 0.3, luma);
    let highlight_blend = smoothstep(midpoint, midpoint + 0.3, luma);

    var result = color;
    // Shadow tint
    if (pc.split_shadow_saturation > 0.0 && shadow_blend > 0.0) {
        let hue_rad = pc.split_shadow_hue * DEG_TO_RAD;
        let tint = vec3<f32>(
            0.5 + 0.5 * cos(hue_rad),
            0.5 + 0.5 * cos(hue_rad - 2.094),
            0.5 + 0.5 * cos(hue_rad + 2.094)
        );
        let strength = shadow_blend * pc.split_shadow_saturation;
        result = mix(result, tint * luma * 2.0, strength);
    }
    // Highlight tint
    if (pc.split_highlight_saturation > 0.0 && highlight_blend > 0.0) {
        let hue_rad = pc.split_highlight_hue * DEG_TO_RAD;
        let tint = vec3<f32>(
            0.5 + 0.5 * cos(hue_rad),
            0.5 + 0.5 * cos(hue_rad - 2.094),
            0.5 + 0.5 * cos(hue_rad + 2.094)
        );
        let strength = highlight_blend * pc.split_highlight_saturation;
        result = mix(result, tint * luma * 2.0, strength);
    }
    return result;
}

// === Dithering ===
// Triangular-PDF dither to eliminate 8-bit banding in smooth gradients.
const DITHER_SCALE: f32 = 0.00196078431; // 0.5 / 255.0

fn apply_dither(color: vec3<f32>, coords: vec2<i32>) -> vec3<f32> {
    // Two uniform random values -> triangular distribution via subtraction
    let r1 = random(coords, pc.time);
    let r2 = random(coords + vec2<i32>(7, 13), pc.time);
    let tri_noise = (r1 - r2) * DITHER_SCALE;
    return color + vec3<f32>(tri_noise);
}

fn apply_saturation(color: vec3<f32>, saturation: f32) -> vec3<f32> {
    if (abs(saturation - 1.0) <= 0.01) {
        return color;
    }
    let luma = get_luma(color);
    return vec3<f32>(luma) + (color - vec3<f32>(luma)) * saturation;
}

fn apply_vignette(color: vec3<f32>, uv: vec2<f32>, amount: f32) -> vec3<f32> {
    if (amount <= 0.0) {
        return color;
    }
    let dist = distance(uv, vec2<f32>(0.5));
    return color * (1.0 - amount * smoothstep(0.4, 0.8, dist));
}

// Reads a pixel from shared workgroup memory using the local coordinate offset within the shared tile.
fn shared_pixel_color(local_coords: vec2<i32>, offset: vec2<i32>) -> vec3<f32> {
    return shared_pixels[local_coords.y + offset.y][local_coords.x + offset.x].rgb;
}

fn apply_cas_sharpening(coords: vec2<i32>, color: vec3<f32>, sharpening: f32, size: vec2<i32>) -> vec3<f32> {
    if (sharpening <= 0.0) {
        return color;
    }
    // Use shared memory instead of textureLoad for the 4 cardinal neighbors.
    // The shared tile has a 3-pixel apron, so ±1 offsets are always valid.
    let local_coords = vec2<i32>(coords.x % 16, coords.y % 8) + 3;
    let a = shared_pixel_color(local_coords, vec2<i32>(0, -1));
    let b = shared_pixel_color(local_coords, vec2<i32>(-1, 0));
    let d = shared_pixel_color(local_coords, vec2<i32>(1, 0));
    let e = shared_pixel_color(local_coords, vec2<i32>(0, 1));
    let mn = min(min(a, b), min(d, e));
    let mx = max(max(a, b), max(d, e));
    let amp = clamp(min(mn, 1.0 - mx) / max(mx - mn, vec3<f32>(1e-5)), vec3<f32>(0.0), vec3<f32>(1.0));
    let w = sqrt(amp) * (-0.125 * sharpening);
    return (color + (a + b + d + e) * w) / (1.0 + 4.0 * w);
}

fn apply_lut(color_in: vec3<f32>) -> vec3<f32> {
    if (pc.lut_enabled > 0) {
        // Tetrahedral LUT Interpolation
        let c = clamp(color_in, vec3<f32>(0.0), vec3<f32>(1.0));
        let dims = vec3<f32>(textureDimensions(lut_tex, 0));
        let scale = dims - vec3<f32>(1.0);
        let scaled_c = c * scale;
        
        let base = vec3<i32>(floor(scaled_c));
        let fract_c = fract(scaled_c);
        
        let max_idx = vec3<i32>(dims) - vec3<i32>(1);
        let base_c = clamp(base, vec3<i32>(0), max_idx);
        
        let v000 = textureLoad(lut_tex, base_c, 0).rgb;
        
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
        
        let v1 = textureLoad(lut_tex, clamp(base + c1, vec3<i32>(0), max_idx), 0).rgb;
        let v2 = textureLoad(lut_tex, clamp(base + c2, vec3<i32>(0), max_idx), 0).rgb;
        let v3 = textureLoad(lut_tex, clamp(base + c3, vec3<i32>(0), max_idx), 0).rgb;
        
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

var<workgroup> shared_pixels: array<array<vec4<f32>, 22>, 14>;

fn compute_patch_distance(local_coords: vec2<i32>, offset: vec2<i32>, use_color: bool) -> f32 {
    // Fast 5-tap cross patch comparison (center + 4 cardinal neighbors).
    // Provides excellent structural NLM texture preservation while keeping AST/SPIR-V complexity
    // perfectly linear to ensure flawless compilation on host CPU Vulkan emulators (llvmpipe) and mobile GPUs.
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
        return (dot(d0, d0) + dot(d1, d1) + dot(d2, d2) + dot(d3, d3) + dot(d4, d4)) / 5.0;
    } else {
        let l0 = get_luma(c0) - get_luma(c0_off);
        let l1 = get_luma(c1) - get_luma(c1_off);
        let l2 = get_luma(c2) - get_luma(c2_off);
        let l3 = get_luma(c3) - get_luma(c3_off);
        let l4 = get_luma(c4) - get_luma(c4_off);
        return (l0*l0 + l1*l1 + l2*l2 + l3*l3 + l4*l4) / 5.0;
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
    let base_sigma_c = (20.0 + 40.0 * (1.0 - luma_norm)) * max(0.001, pc.denoise_chroma);
    let h2_c = 2.0 * base_sigma_c * base_sigma_c;
    let base_sigma_l = (20.0 + 40.0 * (1.0 - luma_norm)) * max(0.001, pc.denoise_luma);
    let h2_l = 2.0 * base_sigma_l * base_sigma_l;

    var sum_color = vec3<f32>(0.0);
    var weight_color = 0.0;
    var sum_luma = 0.0;
    var weight_luma = 0.0;

    let local_coords = vec2<i32>(coords.x % 16, coords.y % 8) + 3;
    let search_r = 2; // 5×5 search window

    for (var dy: i32 = -search_r; dy <= search_r; dy++) {
        for (var dx: i32 = -search_r; dx <= search_r; dx++) {
            let offset = vec2<i32>(dx, dy);
            let n_color = shared_pixels[local_coords.y + dy][local_coords.x + dx].rgb;
            let n_luma = get_luma(n_color);

            // Spatial weight (Gaussian falloff with distance)
            let dist2 = f32(dx * dx + dy * dy);
            let spatial_w = exp(-dist2 / 8.0); // sigma_spatial ~ 2.0

            if (do_chroma) {
                // Patch-based color distance for chroma denoise
                let patch_dist = compute_patch_distance(local_coords, offset, true);
                let w = spatial_w * exp(-patch_dist / h2_c);
                sum_color += n_color * w;
                weight_color += w;
            }

            if (do_luma) {
                // Patch-based luma distance for luma denoise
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
fn apply_clarity(coords: vec2<i32>, color: vec3<f32>, center_luma: f32, size: vec2<i32>) -> vec3<f32> {
    if (pc.clarity <= 0.0) {
        return color;
    }
    // Compute local average luminance from 3×3 neighborhood using shared memory.
    // The shared tile has a 3-pixel apron, so ±1 offsets are always valid.
    let local_coords = vec2<i32>(coords.x % 16, coords.y % 8) + 3;
    var blur_luma = 0.0;
    var total_w = 0.0;
    for (var dy: i32 = -1; dy <= 1; dy++) {
        for (var dx: i32 = -1; dx <= 1; dx++) {
            let n = shared_pixel_color(local_coords, vec2<i32>(dx, dy));
            let spatial_w = exp(-f32(dx * dx + dy * dy) / 2.0);
            blur_luma += get_luma(n) * spatial_w;
            total_w += spatial_w;
        }
    }
    blur_luma /= total_w;
    let detail = center_luma - blur_luma;
    return color + vec3<f32>(pc.clarity * detail);
}

// --- Halation (warm bloom from highlights) ---
fn apply_halation(coords: vec2<i32>, color: vec3<f32>) -> vec3<f32> {
    if (pc.halation_amount <= 0.0) {
        return color;
    }
    let blurred_color = get_blurred_pixel_color(coords);
    let b_luma = get_luma(blurred_color);
    if (b_luma > 0.6) {
        let bloom = (b_luma - 0.6) * pc.halation_amount * 0.7;
        return vec3<f32>(color.r + bloom, color.g + bloom * 0.25, color.b);
    }
    return color;
}

fn apply_basic_adjustments(color_in: vec3<f32>) -> vec3<f32> {
    var color = color_in;
    
    // EV Comp
    if (abs(pc.exposure_compensation) > 0.01) {
        color *= pow(2.0, pc.exposure_compensation);
    }
    
    // AWB
    let offset_factor = pc.temperature / 5500.0;
    let tint_factor = pc.tint / 100.0;
    let awb_r = clamp(1.0 / offset_factor, 0.5, 2.0);
    let awb_g = clamp(1.0 - tint_factor, 0.5, 2.0);
    let awb_b = clamp(offset_factor, 0.5, 2.0);
    color *= vec3<f32>(awb_r, awb_g, awb_b);
    
    // Shadows & Highlights
    color = color + pc.shadow_lift * (1.0 - color);
    color = mix(color, vec3<f32>(1.0), pc.highlight_rolloff * smoothstep(vec3<f32>(0.8), vec3<f32>(1.0), color));
    
    // Contrast
    if (abs(pc.contrast - 1.0) > 0.01) {
        color = (color - 0.5) * pc.contrast + 0.5;
    }
    
    return color;
}

fn apply_local_tonemapping(coords: vec2<i32>, color: vec3<f32>, center_luma: f32) -> vec3<f32> {
    // Fast bilateral filter for local base layer
    var sum_luma = 0.0;
    var sum_w = 0.0;
    let local_coords = vec2<i32>(coords.x % 16, coords.y % 8) + 3;
    let sigma_s2 = 4.0;
    let sigma_r2 = 0.1;
    
    for (var dy: i32 = -2; dy <= 2; dy++) {
        for (var dx: i32 = -2; dx <= 2; dx++) {
            let n_color = shared_pixels[local_coords.y + dy][local_coords.x + dx].rgb;
            let n_luma = get_luma(n_color);
            let dist_s = f32(dx * dx + dy * dy);
            let dist_r = n_luma - center_luma;
            let w = exp(-dist_s / (2.0 * sigma_s2) - (dist_r * dist_r) / (2.0 * sigma_r2));
            sum_luma += n_luma * w;
            sum_w += w;
        }
    }
    let base_luma = sum_luma / max(sum_w, 1e-5);
    
    // Compress base layer (HDR scene handling)
    let compressed_base = base_luma / (1.0 + base_luma);
    let detail = center_luma / max(base_luma, 1e-5);
    let local_mapped_luma = compressed_base * detail;
    
    let tonemapped_color = color * (local_mapped_luma / max(center_luma, 1e-5));
    return mix(color, tonemapped_color, pc.local_tonemap_strength);
}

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
    if (pc.tonemap_mode == 1) {
        color = aces_tonemap(color);
    } else if (pc.tonemap_mode == 2) {
        color = reinhard_tonemap(color);
    } else {
        color = agx_tonemap(color);
    }
    
    return color;
}

// #if PREVIEW
fn apply_preview_overlays(color_in: vec3<f32>, coords: vec2<i32>, size: vec2<i32>) -> vec3<f32> {
    var color = color_in;
    // False Color exposure mapping
    if (pc.false_color_enabled > 0) {
        let luma = get_luma(color);
        if (luma < 0.1) {
            color = vec3<f32>(0.0, 0.2, 0.8); // Blue for crushed shadows
        } else if (luma > 0.9) {
            color = vec3<f32>(0.9, 0.1, 0.1); // Red for clipping highlights
        } else if (abs(luma - 0.5) < 0.05) {
            color = vec3<f32>(0.1, 0.8, 0.1); // Green for neutral midtones
        } else if (luma > 0.7 && luma < 0.8) {
            color = vec3<f32>(0.9, 0.9, 0.1); // Yellow for highlight skin tones
        } else {
            color = vec3<f32>(luma); // Monochrome gradient
        }
        return color;
    }

    // Waveform display
    if (pc.waveform_enabled > 0) {
        let uv = (vec2<f32>(coords) + 0.5) / vec2<f32>(size);
        if (uv.y > 0.8) {
            let luma = get_luma(color);
            let target_y = 1.0 - luma * 0.2;
            if (abs(uv.y - target_y) < 0.01) {
                color = vec3<f32>(0.0, 1.0, 0.0);
            }
        }
    }

    // Zebra stripes
    if (pc.zebra_stripes_enabled > 0) {
        let luma = get_luma(color);
        if (luma > 0.95) {
            let stripe = fract((f32(coords.x) + f32(coords.y) + pc.time * 50.0) / 20.0);
            if (stripe > 0.5) {
                color = vec3<f32>(1.0, 0.0, 0.0);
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
        
        if (edge > (1.0 - pc.peaking_sensitivity * 0.9)) {
            if (pc.peaking_color == 0) {
                color = vec3<f32>(1.0, 0.0, 0.0);
            } else if (pc.peaking_color == 1) {
                color = vec3<f32>(0.0, 1.0, 0.0);
            } else {
                color = vec3<f32>(1.0, 1.0, 1.0);
            }
        }
    }
    return color;
}
// #endif

fn process_pixel(coords: vec2<i32>) -> vec4<f32> {
    let tex_dims = textureDimensions(input_tex);
    let size = vec2<i32>(min(i32(pc.width), i32(tex_dims.x)), min(i32(pc.height), i32(tex_dims.y)));
    let uv = (vec2<f32>(coords) + 0.5) / vec2<f32>(pc.width, pc.height);
    var center_color = vec3<f32>(0.0);
    var center_luma = 0.0;
    
    if (pc.is_raw > 0) {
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
        if (pc.log_mode == 2) {
            center_color = invert_log_curve(center_color);
        }
        center_luma = get_luma(center_color);
    }
    
    var color = center_color;
    
    if (pc.is_raw > 0) {
        let mat = mat4x4<f32>(film_sim.col0, film_sim.col1, film_sim.col2, film_sim.col3);
        color = (mat * vec4<f32>(color, 1.0)).rgb;
        
        // Sample LUT post-transform against linear pixels
        if (pc.lut_enabled > 0) {
            color = textureSampleLevel(lut_tex, lut_samp, clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)), 0.0).rgb;
        }
    }

    if (pc.log_mode == 1) {
        return vec4<f32>(apply_log_curve(color), 1.0);
    }
    color = apply_basic_adjustments(color);
    
    if (pc.is_raw > 0) {
        let current_luma = get_luma(color);
        color = apply_capture_effects(color, coords, current_luma);
    }

    color = apply_per_channel_curves(color);
    color = apply_hsl_selective_color(color);
    color = apply_saturation(color, pc.saturation);
    color = apply_vignette(color, uv, pc.vignette_amount);
    color = apply_split_toning(color);
    color = apply_light_leak(color, uv, pc.light_leak_intensity);
    color = apply_film_grain(color, coords, pc.grain_amount, pc.grain_roughness, pc.grain_color_correlation, pc.time);
    
    if (pc.is_raw == 0) {
        color = apply_lut(color);
    }
    
// #if PREVIEW
    color = apply_preview_overlays(color, coords, size);
// #endif

    return vec4<f32>(color, 1.0);
}

// Workgroup size: 16×8 = 128 threads.
// Uses shared memory tile of 22×14 (workgroup + 3-pixel apron) for NLM denoise,
// clarity, and CAS sharpening. 128 threads balances shared memory usage (4,928 bytes)
// against occupancy on Adreno/Mali mobile GPUs.
@compute @workgroup_size(16, 8, 1)
fn main(
    @builtin(global_invocation_id) global_id: vec3<u32>,
    @builtin(local_invocation_id) local_id: vec3<u32>,
    @builtin(workgroup_id) workgroup_id: vec3<u32>
) {
    let coords = vec2<i32>(global_id.xy);
    let tex_dims = textureDimensions(input_tex);
    let size = vec2<i32>(min(i32(pc.width), i32(tex_dims.x)), min(i32(pc.height), i32(tex_dims.y)));
    let max_c = size - vec2<i32>(1);
    
    let group_origin = vec2<i32>(i32(workgroup_id.x) * 16, i32(workgroup_id.y) * 8);
    let local_idx = local_id.y * 16u + local_id.x;
    
    for (var i: u32 = local_idx; i < 308u; i += 128u) {
        let y = i / 22u;
        let x = i % 22u;
        let load_coords = group_origin + vec2<i32>(i32(x) - 3, i32(y) - 3);
        shared_pixels[y][x] = textureLoad(input_tex, clamp(load_coords, vec2<i32>(0), max_c), 0);
    }
    workgroupBarrier();
    
    if (coords.x >= size.x || coords.y >= size.y) {
        return;
    }
    
    var color = process_pixel(coords);
    color = vec4<f32>(apply_dither(color.rgb, coords), color.a);
    textureStore(output_tex, coords, color);
}
