/*! ---
name: color_science
description: "Shared Filmic tone mapping (AgX/ACES/Reinhard), S-curve, per-channel curves, 8-band HSL mixer, subtractive dye saturation, split toning, vignette, light leak, and dithering"
--- */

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
const AGX_MIN_EV: f32 = -6.5;
const AGX_MAX_EV: f32 = 0.85;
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

fn apply_lens_distortion(uv: vec2<f32>, amount: f32) -> vec2<f32> {
    if (amount == 0.0) {
        return uv;
    }
    let cc = uv - 0.5;
    let dist = dot(cc, cc);
    return uv + cc * (dist * amount);
}

fn apply_lens_shading_correction(uv: vec2<f32>, color: vec3<f32>) -> vec3<f32> {
    let dist = distance(uv, vec2<f32>(0.5));
    let r2 = dist * dist;
    let gain_r = 1.0 + pc.lens_shading_r * r2;
    let gain_g = 1.0 + pc.lens_shading_g * r2;
    let gain_b = 1.0 + pc.lens_shading_b * r2;
    return color * vec3<f32>(gain_r, gain_g, gain_b);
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
fn apply_channel_curve(value: f32, toe: f32, shoulder: f32) -> f32 {
    if (toe == 0.0 && shoulder == 0.0) {
        return value;
    }
    var v = clamp(value, 0.0, 1.0);
    if (toe > 0.0 && v < 0.5) {
        let t = max(v / 0.5, 1e-6);
        v = 0.5 * pow(t, 1.0 + toe * 2.0);
    }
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
const SPLIT_TONE_PHASE_OFFSET: f32 = 2.09439510239;
const SPLIT_TONE_LUMA_SCALE: f32 = 2.0;

fn apply_split_toning(color: vec3<f32>) -> vec3<f32> {
    if (pc.split_shadow_saturation <= 0.0 && pc.split_highlight_saturation <= 0.0) {
        return color;
    }
    let luma = get_luma(color);

    let midpoint = 0.5 + pc.split_balance * 0.5;
    let shadow_blend = smoothstep(midpoint, midpoint - SPLIT_TONE_BLEND_WIDTH, luma);
    let highlight_blend = smoothstep(midpoint, midpoint + SPLIT_TONE_BLEND_WIDTH, luma);

    var result = color;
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
const DITHER_SCALE: f32 = 0.00196078431;
const DITHER_OFFSET: vec2<i32> = vec2<i32>(7, 13);

fn apply_dither(color: vec3<f32>, coords: vec2<i32>) -> vec3<f32> {
    let r1 = random(coords, pc.time);
    let r2 = random(coords + DITHER_OFFSET, pc.time);
    let tri_noise = (r1 - r2) * DITHER_SCALE;
    return color + vec3<f32>(tri_noise);
}

// === Black & White Contrast Filters (S9) ===
const FLAG_MASK_3BIT: u32 = 7u;
const FLAG_SHIFT_MONO_FILTER: u32 = 11u;

const MONO_FILTER_NONE: i32 = 0;
const MONO_FILTER_YELLOW: i32 = 1;
const MONO_FILTER_ORANGE: i32 = 2;
const MONO_FILTER_RED: i32 = 3;
const MONO_FILTER_GREEN: i32 = 4;

const MONO_WEIGHTS_NONE: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);
const MONO_WEIGHTS_YELLOW: vec3<f32> = vec3<f32>(0.34, 0.58, 0.08);
const MONO_WEIGHTS_ORANGE: vec3<f32> = vec3<f32>(0.48, 0.47, 0.05);
const MONO_WEIGHTS_RED: vec3<f32> = vec3<f32>(0.72, 0.26, 0.02);
const MONO_WEIGHTS_GREEN: vec3<f32> = vec3<f32>(0.16, 0.76, 0.08);

fn pc_mono_contrast_filter() -> i32 {
    return i32((pc.packed_flags >> FLAG_SHIFT_MONO_FILTER) & FLAG_MASK_3BIT);
}

fn mono_contrast_filter_weights(filter_id: i32) -> vec3<f32> {
    if (filter_id == MONO_FILTER_YELLOW) {
        return MONO_WEIGHTS_YELLOW;
    }
    if (filter_id == MONO_FILTER_ORANGE) {
        return MONO_WEIGHTS_ORANGE;
    }
    if (filter_id == MONO_FILTER_RED) {
        return MONO_WEIGHTS_RED;
    }
    if (filter_id == MONO_FILTER_GREEN) {
        return MONO_WEIGHTS_GREEN;
    }
    return MONO_WEIGHTS_NONE;
}

fn apply_mono_contrast_luma(color: vec3<f32>, filter_id: i32) -> f32 {
    return dot(color, mono_contrast_filter_weights(filter_id));
}

// === Saturation & Subtractive CMY Film Dye Density ===
const SATURATION_EPSILON: f32 = 0.01;
const SUBTRACTIVE_DENSITY_STRENGTH: f32 = 0.14;
const SUBTRACTIVE_MIN_ATTENUATION: f32 = 0.72;

fn apply_saturation(color: vec3<f32>, saturation: f32) -> vec3<f32> {
    var saturated = color;
    if (abs(saturation - 1.0) > SATURATION_EPSILON) {
        let luma = apply_mono_contrast_luma(color, pc_mono_contrast_filter());
        saturated = vec3<f32>(luma) + (color - vec3<f32>(luma)) * saturation;
    }
    if (saturation > 1.0 + SATURATION_EPSILON) {
        let c = clamp(saturated, vec3<f32>(0.0), vec3<f32>(1.0));
        let chroma = max(max(c.r, c.g), c.b) - min(min(c.r, c.g), c.b);
        let boost = saturation - 1.0;
        let density = clamp(1.0 - SUBTRACTIVE_DENSITY_STRENGTH * chroma * chroma * boost, SUBTRACTIVE_MIN_ATTENUATION, 1.0);
        saturated *= density;
    }
    return saturated;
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

const EV_EPSILON: f32 = 0.01;
const CONTRAST_EPSILON: f32 = 0.01;
const AWB_REFERENCE_TEMP: f32 = 5500.0;
const AWB_TINT_DIVISOR: f32 = 100.0;
const AWB_MIN_GAIN: f32 = 0.5;
const AWB_MAX_GAIN: f32 = 2.0;
const HIGHLIGHT_ROLLOFF_START: f32 = 0.8;

fn apply_basic_adjustments(color_in: vec3<f32>) -> vec3<f32> {
    var color = color_in;

    if (abs(pc.exposure_compensation) > EV_EPSILON) {
        color *= pow(2.0, pc.exposure_compensation);
    }

    let offset_factor = pc.temperature / AWB_REFERENCE_TEMP;
    let tint_factor = pc.tint / AWB_TINT_DIVISOR;
    let awb_r = clamp(1.0 / offset_factor, AWB_MIN_GAIN, AWB_MAX_GAIN);
    let awb_g = clamp(1.0 - tint_factor, AWB_MIN_GAIN, AWB_MAX_GAIN);
    let awb_b = clamp(offset_factor, AWB_MIN_GAIN, AWB_MAX_GAIN);
    color *= vec3<f32>(awb_r, awb_g, awb_b);

    let mono_filter = pc_mono_contrast_filter();
    if (pc.saturation <= SATURATION_EPSILON || mono_filter != MONO_FILTER_NONE) {
        let mono_luma = apply_mono_contrast_luma(color, mono_filter);
        color = vec3<f32>(mono_luma);
    }

    color = color + pc.shadow_lift * (1.0 - color);
    color = mix(color, vec3<f32>(1.0), pc.highlight_rolloff * smoothstep(vec3<f32>(HIGHLIGHT_ROLLOFF_START), vec3<f32>(1.0), color));

    if (abs(pc.contrast - 1.0) > CONTRAST_EPSILON) {
        color = (color - 0.5) * pc.contrast + 0.5;
    }

    return color;
}

fn apply_log_curve(c: vec3<f32>) -> vec3<f32> {
    return log2(c + vec3<f32>(1.0));
}

fn invert_log_curve(c: vec3<f32>) -> vec3<f32> {
    return pow(vec3<f32>(2.0), c) - vec3<f32>(1.0);
}
