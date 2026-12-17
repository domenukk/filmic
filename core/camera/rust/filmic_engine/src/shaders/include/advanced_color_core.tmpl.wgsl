/*! ---
name: advanced_color_core
description: "Shared OKab 3-way color balance wheels and targeted OKLCH point-color slice math used by advanced_color_apply and texture-mode film_grade_image"
--- */

const ADV_COLOR_HEADER_VEC4S: u32 = 3u;
const ADV_COLOR_SLICE_VEC4S: u32 = 3u;
const ADV_FLAG_THREE_WAY: u32 = 1u;
const ADV_FLAG_ANY_ISOLATE: u32 = 2u;
const ADV_FLAG_DISPLAY_P3: u32 = 4u;

const ADV_PI: f32 = 3.14159265;
const ADV_FULL_CIRCLE_DEG: f32 = 360.0;
const ADV_HALF_CIRCLE_DEG: f32 = 180.0;
const ADV_DEG_TO_RAD: f32 = 3.14159265 / 180.0;
const ADV_RAD_TO_DEG: f32 = 180.0 / 3.14159265;

const ADV_BLACK_ANCHOR_START: f32 = 0.015;
const ADV_BLACK_ANCHOR_END: f32 = 0.14;
const ADV_WHITE_ANCHOR_START: f32 = 0.84;
const ADV_WHITE_ANCHOR_END: f32 = 0.99;

const ADV_SLICE_NEUTRAL_CHROMA_THRESHOLD: f32 = 0.025;
const ADV_SLICE_NEUTRAL_GATE_LOW: f32 = 0.008;
const ADV_SLICE_NEUTRAL_CHROMA_RATIO: f32 = 0.45;
const ADV_SLICE_LIGHTNESS_BASE_FLOOR: f32 = 0.35;
const ADV_SLICE_LIGHTNESS_SIGMA_INV_SQ: f32 = 1.0 / (0.42 * 0.42);
const ADV_SLICE_UNIFORMITY_HUE_GAIN: f32 = 0.75;
const ADV_SLICE_UNIFORMITY_CHROMA_GAIN: f32 = 0.50;
const ADV_SLICE_LIGHTNESS_SCALE: f32 = 0.22;
const ADV_ISOLATE_OUTSIDE_LUMA_FLOOR: f32 = 0.72;
const ADV_CHROMA_EPS: f32 = 0.00001;
const ADV_ACTIVITY_EPS: f32 = 0.0001;
const ADV_SMOOTHSTEP_EPS: f32 = 0.000001;
const ADV_F32_EXP_MASK_U: u32 = 0x7F800000u;

const ADV_P3_TO_SRGB_R0: vec3<f32> = vec3<f32>(1.2249402, -0.22494018, 0.0);
const ADV_P3_TO_SRGB_R1: vec3<f32> = vec3<f32>(-0.042056955, 1.042057, 0.0);
const ADV_P3_TO_SRGB_R2: vec3<f32> = vec3<f32>(-0.019637555, -0.07863604, 1.0982736);

struct AdvancedColorGpuParams {
    width: u32,
    height: u32,
    slice_count: u32,
    flags: u32,
    midpoint: f32,
    shadow_luma: f32,
    midtone_luma: f32,
    highlight_luma: f32,
    midtone_dir_a: f32,
    midtone_dir_b: f32,
    midtone_chroma_amp: f32,
    pad0: f32,
}

struct AdvancedColorSliceGpu {
    target_hue_deg: f32,
    target_chroma: f32,
    target_lightness: f32,
    smoothness_deg: f32,
    hue_shift_deg: f32,
    saturation_delta: f32,
    lightness_delta: f32,
    uniformity: f32,
    isolate_flag: u32,
    pad0: u32,
    pad1: u32,
    pad2: u32,
}

fn adv_sanitize_nonneg_finite(v: f32) -> f32 {
    if ((bitcast<u32>(v) & ADV_F32_EXP_MASK_U) == ADV_F32_EXP_MASK_U || v <= 0.0) {
        return 0.0;
    }
    return v;
}

fn adv_smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = edge1 - edge0;
    if (abs(span) <= ADV_SMOOTHSTEP_EPS) {
        if (x >= edge1) {
            return 1.0;
        }
        return 0.0;
    }
    let t = clamp((x - edge0) / span, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn adv_rem_euclid_360(deg: f32) -> f32 {
    return deg - floor(deg / ADV_FULL_CIRCLE_DEG) * ADV_FULL_CIRCLE_DEG;
}

fn adv_signed_hue_delta_deg(from_deg: f32, to_deg: f32) -> f32 {
    return adv_rem_euclid_360(to_deg - from_deg + ADV_HALF_CIRCLE_DEG) - ADV_HALF_CIRCLE_DEG;
}

fn apply_three_way_balance_wgsl(lab_in: vec3<f32>, p: AdvancedColorGpuParams) -> vec3<f32> {
    let l = clamp(lab_in.x, 0.0, 1.0);
    let black_anchor = adv_smoothstep(ADV_BLACK_ANCHOR_START, ADV_BLACK_ANCHOR_END, l);
    let white_anchor = 1.0 - adv_smoothstep(ADV_WHITE_ANCHOR_START, ADV_WHITE_ANCHOR_END, l);
    let mid = p.midpoint;

    let w_sh = black_anchor * (1.0 - adv_smoothstep(max(mid - 0.30, 0.02), min(mid + 0.08, 0.96), l));
    let w_mid = clamp(adv_smoothstep(0.05, mid, l) * (1.0 - adv_smoothstep(mid, 0.95, l)) * 4.0, 0.0, 1.0);
    let w_hi = white_anchor * adv_smoothstep(max(mid - 0.08, 0.04), min(mid + 0.30, 0.98), l);

    var a = lab_in.y;
    var b = lab_in.z;
    if (p.midtone_chroma_amp > ADV_ACTIVITY_EPS) {
        let chroma_shift = p.midtone_chroma_amp * w_mid;
        a = a + p.midtone_dir_a * chroma_shift;
        b = b + p.midtone_dir_b * chroma_shift;
    }
    let dl = w_sh * p.shadow_luma + w_mid * p.midtone_luma + w_hi * p.highlight_luma;
    return vec3<f32>(clamp(l + dl, 0.0, 1.0), a, b);
}

fn apply_targeted_slices_wgsl(lab_in: vec3<f32>, count: u32, any_isolate: bool) -> vec3<f32> {
    var l = clamp(lab_in.x, 0.0, 1.0);
    var chroma = length(vec2<f32>(lab_in.y, lab_in.z));
    var hue_deg = 0.0;
    if (chroma > ADV_CHROMA_EPS) {
        hue_deg = adv_rem_euclid_360(atan2(lab_in.z, lab_in.y) * ADV_RAD_TO_DEG);
    }
    var max_isolate_weight = 0.0;
    var modified = false;

    for (var i: u32 = 0u; i < count; i = i + 1u) {
        let sl = adv_color_load_slice(i);
        let d_hue = abs(adv_signed_hue_delta_deg(sl.target_hue_deg, hue_deg));
        if (d_hue >= sl.smoothness_deg) {
            continue;
        }
        let w_hue = 0.5 * (1.0 + cos(ADV_PI * d_hue / sl.smoothness_deg));
        var w_chroma = 1.0;
        if (sl.target_chroma > ADV_SLICE_NEUTRAL_CHROMA_THRESHOLD) {
            let hi = max(sl.target_chroma * ADV_SLICE_NEUTRAL_CHROMA_RATIO, ADV_SLICE_NEUTRAL_CHROMA_THRESHOLD);
            w_chroma = adv_smoothstep(ADV_SLICE_NEUTRAL_GATE_LOW, hi, chroma);
        }
        let dl_ref = l - sl.target_lightness;
        let w_luma = ADV_SLICE_LIGHTNESS_BASE_FLOOR
            + (1.0 - ADV_SLICE_LIGHTNESS_BASE_FLOOR) * exp(-dl_ref * dl_ref * ADV_SLICE_LIGHTNESS_SIGMA_INV_SQ);
        let weight = clamp(w_hue * w_chroma * w_luma, 0.0, 1.0);
        if (weight <= ADV_ACTIVITY_EPS) {
            continue;
        }
        if (sl.isolate_flag != 0u) {
            max_isolate_weight = max(max_isolate_weight, weight);
        }
        if (sl.uniformity > ADV_ACTIVITY_EPS) {
            let hue_pull = adv_signed_hue_delta_deg(hue_deg, sl.target_hue_deg);
            hue_deg = adv_rem_euclid_360(hue_deg + hue_pull * weight * sl.uniformity * ADV_SLICE_UNIFORMITY_HUE_GAIN);
            chroma = chroma + (sl.target_chroma - chroma) * weight * sl.uniformity * ADV_SLICE_UNIFORMITY_CHROMA_GAIN;
            modified = true;
        }
        if (abs(sl.hue_shift_deg) > ADV_ACTIVITY_EPS) {
            hue_deg = adv_rem_euclid_360(hue_deg + weight * sl.hue_shift_deg);
            modified = true;
        }
        if (abs(sl.saturation_delta) > ADV_ACTIVITY_EPS) {
            chroma = max(chroma * max(1.0 + weight * sl.saturation_delta, 0.0), 0.0);
            modified = true;
        }
        if (abs(sl.lightness_delta) > ADV_ACTIVITY_EPS) {
            l = clamp(l + weight * sl.lightness_delta * ADV_SLICE_LIGHTNESS_SCALE, 0.0, 1.0);
            modified = true;
        }
    }

    if (!modified && !any_isolate) {
        return vec3<f32>(l, lab_in.y, lab_in.z);
    }
    if (any_isolate) {
        chroma = chroma * max_isolate_weight;
        l = l * (ADV_ISOLATE_OUTSIDE_LUMA_FLOOR + (1.0 - ADV_ISOLATE_OUTSIDE_LUMA_FLOOR) * max_isolate_weight);
    }
    let hue_rad = hue_deg * ADV_DEG_TO_RAD;
    return vec3<f32>(l, chroma * cos(hue_rad), chroma * sin(hue_rad));
}

fn eval_advanced_color_rgb(orig_rgb: vec3<f32>, p: AdvancedColorGpuParams) -> vec3<f32> {
    let do_three_way = (p.flags & ADV_FLAG_THREE_WAY) != 0u;
    let count = min(p.slice_count, adv_color_slice_capacity());
    if (!do_three_way && count == 0u) {
        return orig_rgb;
    }
    let r_raw = iec_eotf_ext_ch(adv_sanitize_nonneg_finite(orig_rgb.r));
    let g_raw = iec_eotf_ext_ch(adv_sanitize_nonneg_finite(orig_rgb.g));
    let b_raw = iec_eotf_ext_ch(adv_sanitize_nonneg_finite(orig_rgb.b));
    let hdr_scale = max(max(max(r_raw, g_raw), b_raw), 1.0);
    let inv_scale = 1.0 / hdr_scale;
    let lin_in = vec3<f32>(r_raw * inv_scale, g_raw * inv_scale, b_raw * inv_scale);
    let is_p3 = (p.flags & ADV_FLAG_DISPLAY_P3) != 0u;
    var lin_srgb = lin_in;
    if (is_p3) {
        lin_srgb = vec3<f32>(
            dot(ADV_P3_TO_SRGB_R0, lin_in),
            dot(ADV_P3_TO_SRGB_R1, lin_in),
            dot(ADV_P3_TO_SRGB_R2, lin_in)
        );
    }
    var lab = linear_srgb_to_oklab(lin_srgb);
    if (do_three_way) {
        lab = apply_three_way_balance_wgsl(lab, p);
    }
    if (count > 0u) {
        let any_iso = (p.flags & ADV_FLAG_ANY_ISOLATE) != 0u;
        lab = apply_targeted_slices_wgsl(lab, count, any_iso);
    }
    var out_space_code = 0.0;
    if (is_p3) {
        out_space_code = 1.0;
    }
    var out_rgb = gamut_safe_oklab_to_output_rgb(lab, out_space_code);
    if (hdr_scale > 1.0) {
        out_rgb = vec3<f32>(
            iec_oetf_ext_ch(iec_eotf_channel(out_rgb.r) * hdr_scale),
            iec_oetf_ext_ch(iec_eotf_channel(out_rgb.g) * hdr_scale),
            iec_oetf_ext_ch(iec_eotf_channel(out_rgb.b) * hdr_scale)
        );
    }
    return out_rgb;
}
