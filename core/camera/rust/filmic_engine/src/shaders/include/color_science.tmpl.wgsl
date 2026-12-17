/*! ---
name: color_science
description: "Shared Filmic S-curve, C^1 per-channel curves, H&D zone curves, lens distortion, framing masks, vignette, light leak, chemical toners, cross-processing, and dithering"
--- */

const LIGHT_LEAK_RED: f32 = 0.98;
const LIGHT_LEAK_GREEN: f32 = 0.31;

const S_CURVE_NEUTRAL_MIDPOINT: f32 = 0.5;
const S_CURVE_EPSILON: f32 = 0.01;
const S_CURVE_MIN_DENOM: f32 = 0.001;
const S_CURVE_POW_FLOOR: f32 = 1e-6;
const S_CURVE_MIDPOINT_MIN: f32 = 0.05;
const S_CURVE_MIDPOINT_MAX: f32 = 0.95;

fn apply_s_curve_scalar(v: f32, k: f32) -> f32 {
    if (v < S_CURVE_NEUTRAL_MIDPOINT) {
        return S_CURVE_NEUTRAL_MIDPOINT * pow(max(2.0 * v, S_CURVE_POW_FLOOR), k);
    }
    return 1.0 - S_CURVE_NEUTRAL_MIDPOINT * pow(max(2.0 * (1.0 - v), S_CURVE_POW_FLOOR), k);
}

fn apply_s_curve(color: vec3<f32>, midpoint: f32) -> vec3<f32> {
    if (abs(midpoint - S_CURVE_NEUTRAL_MIDPOINT) <= S_CURVE_EPSILON) {
        return color;
    }

    let c = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    let m = clamp(midpoint, S_CURVE_MIDPOINT_MIN, S_CURVE_MIDPOINT_MAX);
    let k = m / max(1.0 - m, S_CURVE_MIN_DENOM);
    return vec3<f32>(
        apply_s_curve_scalar(c.r, k),
        apply_s_curve_scalar(c.g, k),
        apply_s_curve_scalar(c.b, k)
    );
}

const ASPECT_RATIO_MIN: f32 = 1e-4;
const HD_GAMMA_CLAMP_MIN: f32 = 0.05;
const HD_GAMMA_CLAMP_MAX: f32 = 20.0;
const SABATTIER_SPAN_MIN: f32 = 1e-4;

const BROWN_CONRADY_K2_EPSILON: f32 = 1e-6;

fn brown_conrady_exceeds_unit(s: f32, k: vec2<f32>, r2_x: f32, r2_c: f32) -> bool {
    let s2 = s * s;
    let r2_a = s2 * r2_x;
    let r2_b = s2 * 0.25;
    let r2_d = s2 * r2_c;
    let ma = abs(s * (1.0 + k.x * r2_a + k.y * r2_a * r2_a));
    let mb = abs(s * (1.0 + k.x * r2_b + k.y * r2_b * r2_b));
    let md = abs(s * (1.0 + k.x * r2_d + k.y * r2_d * r2_d));
    var max_m = max(max(ma, mb), md);
    if (abs(k.y) > BROWN_CONRADY_K2_EPSILON) {
        let r2_ext = -k.x / (2.0 * k.y);
        let r2_min = min(r2_a, r2_b);
        if (r2_ext > r2_min && r2_ext < r2_d) {
            let m_ext = abs(s * (1.0 + k.x * r2_ext + k.y * r2_ext * r2_ext));
            max_m = max(max_m, m_ext);
        }
    }
    return max_m > 1.0;
}

fn compute_brown_conrady_auto_crop_scale(k: vec2<f32>, aspect: f32, auto_crop: bool) -> f32 {
    if (!auto_crop || (k.x == 0.0 && k.y == 0.0)) {
        return 1.0;
    }
    let asp = max(aspect, ASPECT_RATIO_MIN);
    let r2_x = 0.25 * asp * asp;
    let r2_c = r2_x + 0.25;
    if (!brown_conrady_exceeds_unit(1.0, k, r2_x, r2_c)) {
        return 1.0;
    }
    var lo: f32 = 0.55;
    var hi: f32 = 1.0;
    for (var i: i32 = 0; i < 8; i += 1) {
        let mid = 0.5 * (lo + hi);
        if (brown_conrady_exceeds_unit(mid, k, r2_x, r2_c)) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    return clamp(lo * 0.9995, 0.55, 1.0);
}

fn apply_brown_conrady_distortion_with_crop_scale(uv: vec2<f32>, k: vec2<f32>, aspect: f32, sc: f32) -> vec2<f32> {
    if (k.x == 0.0 && k.y == 0.0) {
        return uv;
    }
    var eff_uv = uv;
    if (sc < 1.0) {
        eff_uv = vec2<f32>(0.5) + (uv - vec2<f32>(0.5)) * sc;
    }
    return apply_brown_conrady_distortion(eff_uv, k, aspect);
}

fn apply_brown_conrady_distortion(uv: vec2<f32>, k: vec2<f32>, aspect: f32) -> vec2<f32> {
    if (k.x == 0.0 && k.y == 0.0) {
        return uv;
    }
    let asp = max(aspect, ASPECT_RATIO_MIN);
    let x = (uv.x - 0.5) * asp;
    let y = uv.y - 0.5;

    let r2 = x * x + y * y;
    let r4 = r2 * r2;
    let d_rad = 1.0 + k.x * r2 + k.y * r4;

    let u_dist = 0.5 + (x * d_rad) / asp;
    let v_dist = 0.5 + y * d_rad;

    return vec2<f32>(u_dist, v_dist);
}

const DESQUEEZE_1_25: f32 = 1.25;
const DESQUEEZE_1_33: f32 = 1.3333333;
const DESQUEEZE_1_50: f32 = 1.5;
const DESQUEEZE_1_60: f32 = 1.6;
const DESQUEEZE_1_80: f32 = 1.8;
const DESQUEEZE_2_00: f32 = 2.0;
const DESQUEEZE_1_00: f32 = 1.0;

const ASPECT_16_9: f32 = 1.7777778;
const ASPECT_1_85: f32 = 1.85;
const ASPECT_2_35: f32 = 2.35;
const ASPECT_2_39: f32 = 2.39;
const ASPECT_2_76: f32 = 2.76;
const ASPECT_1_66: f32 = 1.6666666;
const ASPECT_1_375: f32 = 1.375;
const ASPECT_1_1: f32 = 1.0;
const ASPECT_4_5: f32 = 0.8;
const ASPECT_65_24: f32 = 2.7083333;
const ASPECT_3_2: f32 = 1.5;
const ASPECT_4_3: f32 = 1.3333334;
const ASPECT_DISABLED: f32 = 0.0;
const SCOPE_FORMAT_MIN_ASPECT: f32 = 2.0;

const MASK_ALPHA_MATTE_75: f32 = 0.75;
const MASK_ALPHA_MATTE_50: f32 = 0.50;
const MASK_ALPHA_LINES_ONLY: f32 = 0.00;
const MASK_ALPHA_SOLID: f32 = 1.00;

fn get_desqueeze_factor(code: i32) -> f32 {
    switch (code) {
        case 1: { return DESQUEEZE_1_25; }
        case 2: { return DESQUEEZE_1_33; }
        case 3: { return DESQUEEZE_1_50; }
        case 4: { return DESQUEEZE_1_60; }
        case 5: { return DESQUEEZE_1_80; }
        case 6: { return DESQUEEZE_2_00; }
        default: { return DESQUEEZE_1_00; }
    }
}

fn get_mask_target_aspect(code: i32) -> f32 {
    switch (code) {
        case 1: { return ASPECT_16_9; }
        case 2: { return ASPECT_1_85; }
        case 3: { return ASPECT_2_35; }
        case 4: { return ASPECT_2_39; }
        case 5: { return ASPECT_2_76; }
        case 6: { return ASPECT_1_66; }
        case 7: { return ASPECT_1_375; }
        case 8: { return ASPECT_1_1; }
        case 9: { return ASPECT_4_5; }
        case 10: { return ASPECT_65_24; }
        case 11: { return ASPECT_3_2; }
        case 12: { return ASPECT_4_3; }
        default: { return ASPECT_DISABLED; }
    }
}

fn get_mask_opacity_alpha(mode: i32) -> f32 {
    switch (mode) {
        case 1: { return MASK_ALPHA_MATTE_75; }
        case 2: { return MASK_ALPHA_MATTE_50; }
        case 3: { return MASK_ALPHA_LINES_ONLY; }
        default: { return MASK_ALPHA_SOLID; }
    }
}

fn evaluate_framing_mask_shader(uv: vec2<f32>, img_aspect: f32, mask_code: i32, mode_code: i32) -> f32 {
    if (mask_code <= 0 || mode_code == 3) {
        return 1.0;
    }
    let raw_target = get_mask_target_aspect(mask_code);
    if (raw_target <= 0.0) {
        return 1.0;
    }
    let current_aspect = max(img_aspect, ASPECT_RATIO_MIN);
    let long_short = select_f32(raw_target, 1.0 / raw_target, raw_target < 1.0);
    let target_aspect = select_f32(
        1.0 / long_short,
        long_short,
        current_aspect >= 1.0 || long_short >= SCOPE_FORMAT_MIN_ASPECT,
    );
    var in_frame = true;
    if (target_aspect > current_aspect) {
        let visible_height = clamp(current_aspect / target_aspect, 0.0, 1.0);
        let half_h = visible_height * 0.5;
        let y_min = 0.5 - half_h;
        let y_max = 0.5 + half_h;
        if (uv.y < y_min || uv.y > y_max) {
            in_frame = false;
        }
    } else if (target_aspect < current_aspect) {
        let visible_width = clamp(target_aspect / current_aspect, 0.0, 1.0);
        let half_w = visible_width * 0.5;
        let x_min = 0.5 - half_w;
        let x_max = 0.5 + half_w;
        if (uv.x < x_min || uv.x > x_max) {
            in_frame = false;
        }
    }

    if (in_frame) {
        return 1.0;
    }
    let alpha = get_mask_opacity_alpha(mode_code);
    return clamp(1.0 - alpha, 0.0, 1.0);
}

fn aspect_normalized_half_diag_r2(uv: vec2<f32>, aspect: f32) -> f32 {
    let asp = max(aspect, ASPECT_RATIO_MIN);
    let dx = (uv.x - 0.5) * asp;
    let dy = uv.y - 0.5;
    return (dx * dx + dy * dy) / (0.25 * (asp * asp + 1.0));
}

fn apply_lens_shading_correction(uv: vec2<f32>, aspect: f32, color: vec3<f32>) -> vec3<f32> {
    let ls_r = pc_lens_shading_r();
    let ls_g = pc_lens_shading_g();
    let ls_b = pc_lens_shading_b();
    if (ls_r == 0.0 && ls_g == 0.0 && ls_b == 0.0) {
        return color;
    }
    let r2 = aspect_normalized_half_diag_r2(uv, aspect);
    return color * (vec3<f32>(1.0) + vec3<f32>(ls_r, ls_g, ls_b) * r2);
}

fn apply_light_leak(color: vec3<f32>, uv: vec2<f32>, intensity: f32) -> vec3<f32> {
    if (intensity <= 0.0) {
        return color;
    }
    let one_minus_u = max(1.0 - uv.x, 0.0);
    let leak_factor = one_minus_u * one_minus_u;
    var result = color;
    result.r = clamp(result.r + LIGHT_LEAK_RED * leak_factor * intensity, 0.0, 1.0);
    result.g = clamp(result.g + LIGHT_LEAK_GREEN * leak_factor * intensity, 0.0, 1.0);
    return result;
}

// === C^1-Continuous Per-Channel Tone Curves across 0.5 ===
// Cubic Hermite basis anchored at f(0)=0, f(0.5)=0.5, f(1)=1 with f'(0.5^-) == f'(0.5^+) == 1.0
// and strictly monotonic positive derivative for all toe, shoulder in [-1, 1].
const CHANNEL_CURVE_HERMITE_STRENGTH: f32 = 0.90;

fn apply_channel_curve(value: f32, toe: f32, shoulder: f32) -> f32 {
    let v = clamp(value, 0.0, 1.0);
    if (toe == 0.0 && shoulder == 0.0) {
        return v;
    }
    if (v < S_CURVE_NEUTRAL_MIDPOINT) {
        let u = v * 2.0;
        let one_m_u = 1.0 - u;
        let k_toe = clamp(toe, -1.0, 1.0) * CHANNEL_CURVE_HERMITE_STRENGTH;
        return clamp(S_CURVE_NEUTRAL_MIDPOINT * (u - k_toe * u * one_m_u * one_m_u), 0.0, S_CURVE_NEUTRAL_MIDPOINT);
    }
    let u = (v - S_CURVE_NEUTRAL_MIDPOINT) * 2.0;
    let k_sh = clamp(shoulder, -1.0, 1.0) * CHANNEL_CURVE_HERMITE_STRENGTH;
    return clamp(S_CURVE_NEUTRAL_MIDPOINT + S_CURVE_NEUTRAL_MIDPOINT * (u + k_sh * u * u * (1.0 - u)), S_CURVE_NEUTRAL_MIDPOINT, 1.0);
}

fn apply_per_channel_curves(color: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        apply_channel_curve(color.r, pc_curves_toe_r(), pc_curves_shoulder_r()),
        apply_channel_curve(color.g, pc_curves_toe_g(), pc_curves_shoulder_g()),
        apply_channel_curve(color.b, pc_curves_toe_b(), pc_curves_shoulder_b())
    );
}

const VIGNETTE_COS4_K1: f32 = 1.25;
const VIGNETTE_COS4_K2: f32 = 1.25;
const VIGNETTE_DEFAULT_SHAPE: f32 = 0.5;
const VIGNETTE_SHAPE_EPS: f32 = 1.0e-4;
const VIGNETTE_MIDPOINT_SCALE_EXP: f32 = 1.6;
const VIGNETTE_FEATHER_POW_EXP: f32 = 1.4;
const VIGNETTE_BASE_RADIAL_POW: f32 = 2.0;

const CCD_HIGHLIGHT_KNEE_START: f32 = 0.55;
const CCD_HIGHLIGHT_KNEE_SPAN: f32 = 1.0 - CCD_HIGHLIGHT_KNEE_START;
const CCD_HIGHLIGHT_KNEE_STRENGTH: f32 = 0.24;

fn compute_optical_vignette_cos4_gain_shaped(
    uv: vec2<f32>,
    aspect: f32,
    amount: f32,
    midpoint: f32,
    feather: f32,
) -> f32 {
    let v = clamp(amount, 0.0, 1.0);
    if (v <= 0.0) {
        return 1.0;
    }
    let r2 = aspect_normalized_half_diag_r2(uv, aspect);
    let k = VIGNETTE_COS4_K1 * v + VIGNETTE_COS4_K2 * v * v;
    let m = clamp(midpoint, 0.0, 1.0);
    let f = clamp(feather, 0.0, 1.0);
    var r_eff_sq = r2;
    if (abs(m - VIGNETTE_DEFAULT_SHAPE) > VIGNETTE_SHAPE_EPS
        || abs(f - VIGNETTE_DEFAULT_SHAPE) > VIGNETTE_SHAPE_EPS)
    {
        let r = sqrt(max(r2, 0.0));
        let mid_scale = pow(2.0, (VIGNETTE_DEFAULT_SHAPE - m) * VIGNETTE_MIDPOINT_SCALE_EXP);
        let feather_pow = VIGNETTE_BASE_RADIAL_POW
            * pow(2.0, (VIGNETTE_DEFAULT_SHAPE - f) * VIGNETTE_FEATHER_POW_EXP);
        let r_scaled = max(r * mid_scale, 0.0);
        if (r_scaled > 0.0) {
            r_eff_sq = pow(r_scaled, feather_pow);
        } else {
            r_eff_sq = 0.0;
        }
    }
    let cos_sq = 1.0 / (1.0 + k * r_eff_sq);
    return cos_sq * cos_sq;
}

fn compute_optical_vignette_cos4_gain(uv: vec2<f32>, aspect: f32, amount: f32) -> f32 {
    return compute_optical_vignette_cos4_gain_shaped(
        uv,
        aspect,
        amount,
        VIGNETTE_DEFAULT_SHAPE,
        VIGNETTE_DEFAULT_SHAPE,
    );
}

fn apply_ccd_highlight_knee_scalar(v: f32) -> f32 {
    let x = clamp(v, 0.0, 1.0);
    if (x <= CCD_HIGHLIGHT_KNEE_START) {
        return x;
    }
    let t = (x - CCD_HIGHLIGHT_KNEE_START) / CCD_HIGHLIGHT_KNEE_SPAN;
    let lifted = t + CCD_HIGHLIGHT_KNEE_STRENGTH * t * t * (1.0 - t);
    return clamp(CCD_HIGHLIGHT_KNEE_START + CCD_HIGHLIGHT_KNEE_SPAN * lifted, 0.0, 1.0);
}

fn apply_ccd_highlight_knee_vec(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        apply_ccd_highlight_knee_scalar(c.r),
        apply_ccd_highlight_knee_scalar(c.g),
        apply_ccd_highlight_knee_scalar(c.b)
    );
}

const EV_EPSILON: f32 = 0.01;
const CONTRAST_EPSILON: f32 = 0.01;
const AWB_REFERENCE_TEMP: f32 = 5500.0;
const AWB_TINT_DIVISOR: f32 = 100.0;
const AWB_TEMP_GAIN_EXPONENT: f32 = 0.22;
const AWB_TINT_GREEN_SCALE: f32 = 0.32;
const AWB_TINT_RB_COMP_SCALE: f32 = 0.10;
const AWB_MIN_GAIN: f32 = 0.5;
const AWB_MAX_GAIN: f32 = 2.0;
const AWB_HIGHLIGHT_TAPER_MIN_START: f32 = 0.72;
const AWB_HIGHLIGHT_TAPER_MAX_START: f32 = 0.85;
const AWB_HIGHLIGHT_TAPER_STRENGTH: f32 = 0.85;
const HIGHLIGHT_ROLLOFF_START: f32 = 0.8;

fn compute_ev_gain(exp_ev: f32) -> f32 {
    if (abs(exp_ev) > EV_EPSILON) {
        return exp2(exp_ev);
    }
    return 1.0;
}

fn compute_heuristic_awb_gains(temp_k: f32, tint: f32) -> vec3<f32> {
    let temp_ratio = clamp(temp_k / AWB_REFERENCE_TEMP, AWB_MIN_GAIN, AWB_MAX_GAIN);
    let warm_gain = pow(temp_ratio, AWB_TEMP_GAIN_EXPONENT);
    let tint_norm = clamp(tint / AWB_TINT_DIVISOR, -1.0, 1.0);
    let rb_tint = 1.0 + AWB_TINT_RB_COMP_SCALE * tint_norm;
    let awb_r = clamp(warm_gain * rb_tint, AWB_MIN_GAIN, AWB_MAX_GAIN);
    let awb_g = clamp(1.0 - AWB_TINT_GREEN_SCALE * tint_norm, AWB_MIN_GAIN, AWB_MAX_GAIN);
    let awb_b = clamp((1.0 / warm_gain) * rb_tint, AWB_MIN_GAIN, AWB_MAX_GAIN);
    return vec3<f32>(awb_r, awb_g, awb_b);
}

const MONO_WEIGHTS_REC2020_NONE: vec3<f32> = vec3<f32>(0.2627002, 0.6779981, 0.0593017);
const MONO_WEIGHTS_REC2020_YELLOW: vec3<f32> = vec3<f32>(0.2977497, 0.6812854, 0.0209649);
const MONO_WEIGHTS_REC2020_ORANGE: vec3<f32> = vec3<f32>(0.6377102, 0.3622898, 0.0);
const MONO_WEIGHTS_REC2020_RED: vec3<f32> = vec3<f32>(0.9360334, 0.0639666, 0.0);
const MONO_WEIGHTS_REC2020_GREEN: vec3<f32> = vec3<f32>(0.0057665, 0.938548, 0.0556856);

fn mono_contrast_filter_weights_rec2020(filter_id: i32) -> vec3<f32> {
    if (filter_id == MONO_FILTER_YELLOW) {
        return MONO_WEIGHTS_REC2020_YELLOW;
    }
    if (filter_id == MONO_FILTER_ORANGE) {
        return MONO_WEIGHTS_REC2020_ORANGE;
    }
    if (filter_id == MONO_FILTER_RED) {
        return MONO_WEIGHTS_REC2020_RED;
    }
    if (filter_id == MONO_FILTER_GREEN) {
        return MONO_WEIGHTS_REC2020_GREEN;
    }
    return MONO_WEIGHTS_REC2020_NONE;
}

fn apply_mono_contrast_luma_for_space(color: vec3<f32>, filter_id: i32, is_rec2020: bool) -> f32 {
    if (is_rec2020) {
        return dot(color, mono_contrast_filter_weights_rec2020(filter_id));
    }
    return apply_mono_contrast_luma(color, filter_id);
}

fn apply_linear_adjustments_precomputed_for_space(
    color_in: vec3<f32>,
    skip_heuristic_wb: bool,
    apply_linear_ev: bool,
    ev_gain: f32,
    awb: vec3<f32>,
    awb_luma: f32,
    is_rec2020_mono: bool
) -> vec3<f32> {
    var color = color_in;
    let min_in = min(min(color_in.r, color_in.g), color_in.b);
    let max_in = max(max(color_in.r, color_in.g), color_in.b);

    if (apply_linear_ev) {
        color *= ev_gain;
    }

    if (!skip_heuristic_wb) {
        let hi_t = smoothstep(AWB_HIGHLIGHT_TAPER_MIN_START, 1.0, min_in)
            * smoothstep(AWB_HIGHLIGHT_TAPER_MAX_START, 1.0, max_in)
            * AWB_HIGHLIGHT_TAPER_STRENGTH;
        color *= mix(awb, vec3<f32>(awb_luma), hi_t);
    }

    let mono_filter = pc_mono_contrast_filter();
    if (mono_filter != MONO_FILTER_NONE) {
        let mono_luma = max(apply_mono_contrast_luma_for_space(color, mono_filter, is_rec2020_mono), 0.0);
        color = vec3<f32>(mono_luma);
    }

    return color;
}

const CONTRAST_BLACK_ANCHOR_KNEE: f32 = 0.25;
const CONTRAST_WHITE_ANCHOR_KNEE: f32 = 0.25;
const SHADOW_LIFT_BLACK_ANCHOR_TAU: f32 = 0.06;

fn apply_black_anchored_shadow_lift_vec(color: vec3<f32>, shadow_lift: f32) -> vec3<f32> {
    let s = clamp(shadow_lift, -1.0, 1.0);
    if (abs(s) <= 1e-6) {
        return color;
    }
    let xc = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    let one_m_x = vec3<f32>(1.0) - xc;
    let w = one_m_x * one_m_x;
    if (s >= 0.0) {
        return color + (xc / (xc + vec3<f32>(SHADOW_LIFT_BLACK_ANCHOR_TAU))) * w * s;
    }
    return color + xc * w * s;
}

fn apply_contrast_pivot_ch(ch: f32, contrast_val: f32, c4_minus_1: f32) -> f32 {
    if (ch <= 0.0 || ch >= 1.0) {
        return ch;
    }
    let d = ch - S_CURVE_NEUTRAL_MIDPOINT;
    let u = 2.0 * abs(d);
    let u2 = u * u;
    let curved = (contrast_val * u) * inverseSqrt(sqrt(1.0 + c4_minus_1 * u2 * u2));
    return clamp(S_CURVE_NEUTRAL_MIDPOINT + sign(d) * S_CURVE_NEUTRAL_MIDPOINT * curved, 0.0, 1.0);
}

fn apply_contrast_pivot(color: vec3<f32>, contrast_val: f32) -> vec3<f32> {
    if (contrast_val > 1.0 + CONTRAST_EPSILON) {
        let c2 = contrast_val * contrast_val;
        let c4_minus_1 = c2 * c2 - 1.0;
        return vec3<f32>(
            apply_contrast_pivot_ch(color.r, contrast_val, c4_minus_1),
            apply_contrast_pivot_ch(color.g, contrast_val, c4_minus_1),
            apply_contrast_pivot_ch(color.b, contrast_val, c4_minus_1),
        );
    }
    let linear = (color - vec3<f32>(S_CURVE_NEUTRAL_MIDPOINT)) * contrast_val + vec3<f32>(S_CURVE_NEUTRAL_MIDPOINT);
    if (contrast_val < 1.0) {
        let clamped = max(color, vec3<f32>(0.0));
        let black_anchor = smoothstep(vec3<f32>(0.0), vec3<f32>(CONTRAST_BLACK_ANCHOR_KNEE), clamped);
        let white_anchor = smoothstep(vec3<f32>(0.0), vec3<f32>(CONTRAST_WHITE_ANCHOR_KNEE), max(vec3<f32>(1.0) - clamped, vec3<f32>(0.0)));
        return mix(clamped, linear, black_anchor * white_anchor);
    }
    return linear;
}

fn apply_display_adjustments(color_in: vec3<f32>) -> vec3<f32> {
    var color = apply_black_anchored_shadow_lift_vec(color_in, pc_shadow_lift());
    color = mix(color, vec3<f32>(1.0), pc_highlight_rolloff() * smoothstep(vec3<f32>(HIGHLIGHT_ROLLOFF_START), vec3<f32>(1.0), color));

    let contrast_val = pc_contrast();
    if (abs(contrast_val - 1.0) > CONTRAST_EPSILON) {
        color = apply_contrast_pivot(color, contrast_val);
    }
    return color;
}

fn apply_log_curve(c: vec3<f32>) -> vec3<f32> {
    return log2(max(c, vec3<f32>(0.0)) + vec3<f32>(1.0));
}

fn invert_log_curve(c: vec3<f32>) -> vec3<f32> {
    return max(pow(vec3<f32>(2.0), c) - vec3<f32>(1.0), vec3<f32>(0.0));
}

// === Chemical Darkroom Toners & Ansel Adams Sensitometry ===
const TONER_NONE: i32 = 0;
const TONER_SELENIUM: i32 = 1;
const TONER_SEPIA: i32 = 2;
const TONER_CYANOTYPE: i32 = 3;
const TONER_PLAT_PALL: i32 = 4;
const TONER_GOLD: i32 = 5;

const TONER_BLEND_HALF_WIDTH: f32 = 0.35;
const TONER_LUMA_EPSILON: f32 = 1e-5;

const SELENIUM_SHADOW: vec3<f32> = vec3<f32>(0.16, 0.09, 0.15);
const SELENIUM_MID: vec3<f32> = vec3<f32>(0.48, 0.48, 0.51);
const SELENIUM_HIGH: vec3<f32> = vec3<f32>(0.99, 0.99, 0.98);

const SEPIA_SHADOW: vec3<f32> = vec3<f32>(0.22, 0.12, 0.05);
const SEPIA_MID: vec3<f32> = vec3<f32>(0.58, 0.44, 0.28);
const SEPIA_HIGH: vec3<f32> = vec3<f32>(0.96, 0.92, 0.82);

const CYANOTYPE_SHADOW: vec3<f32> = vec3<f32>(0.03, 0.11, 0.27);
const CYANOTYPE_MID: vec3<f32> = vec3<f32>(0.15, 0.44, 0.68);
const CYANOTYPE_HIGH: vec3<f32> = vec3<f32>(0.88, 0.94, 0.98);

const PLAT_PALL_SHADOW: vec3<f32> = vec3<f32>(0.14, 0.13, 0.12);
const PLAT_PALL_MID: vec3<f32> = vec3<f32>(0.52, 0.50, 0.46);
const PLAT_PALL_HIGH: vec3<f32> = vec3<f32>(0.96, 0.94, 0.89);

const GOLD_SHADOW: vec3<f32> = vec3<f32>(0.10, 0.13, 0.23);
const GOLD_MID: vec3<f32> = vec3<f32>(0.58, 0.50, 0.40);
const GOLD_HIGH: vec3<f32> = vec3<f32>(0.98, 0.95, 0.86);

const TONER_PIVOT_DEFAULT: f32 = 0.50;
const TONER_PIVOT_MODULATION_SCALE: f32 = 0.30;
const MIN_TONER_PIVOT: f32 = 0.10;
const MAX_TONER_PIVOT: f32 = 0.90;

fn evaluate_chemical_tint(luma: f32, s_rgb: vec3<f32>, m_rgb: vec3<f32>, h_rgb: vec3<f32>, pivot: f32) -> vec3<f32> {
    let p = clamp(pivot, MIN_TONER_PIVOT, MAX_TONER_PIVOT);
    let w_s = 1.0 - smoothstep(max(p - TONER_BLEND_HALF_WIDTH, 0.0), p, luma);
    let w_h = smoothstep(p, min(p + TONER_BLEND_HALF_WIDTH, 1.0), luma);
    let w_m = max(1.0 - w_s - w_h, 0.0);

    let base_tint = w_s * s_rgb + w_m * m_rgb + w_h * h_rgb;
    let tint_luma = max(dot(base_tint, vec3<f32>(LUMA_R, LUMA_G, LUMA_B)), TONER_LUMA_EPSILON);
    return base_tint * (luma / tint_luma);
}

fn apply_chemical_darkroom_toning(color: vec3<f32>, toner_type: i32, intensity: f32, balance: f32) -> vec3<f32> {
    if (toner_type == TONER_NONE || intensity <= 1e-4) {
        return color;
    }
    var s_rgb = vec3<f32>(0.0);
    var m_rgb = vec3<f32>(0.0);
    var h_rgb = vec3<f32>(0.0);

    if (toner_type == TONER_SELENIUM) {
        s_rgb = SELENIUM_SHADOW; m_rgb = SELENIUM_MID; h_rgb = SELENIUM_HIGH;
    } else if (toner_type == TONER_SEPIA) {
        s_rgb = SEPIA_SHADOW; m_rgb = SEPIA_MID; h_rgb = SEPIA_HIGH;
    } else if (toner_type == TONER_CYANOTYPE) {
        s_rgb = CYANOTYPE_SHADOW; m_rgb = CYANOTYPE_MID; h_rgb = CYANOTYPE_HIGH;
    } else if (toner_type == TONER_PLAT_PALL) {
        s_rgb = PLAT_PALL_SHADOW; m_rgb = PLAT_PALL_MID; h_rgb = PLAT_PALL_HIGH;
    } else if (toner_type == TONER_GOLD) {
        s_rgb = GOLD_SHADOW; m_rgb = GOLD_MID; h_rgb = GOLD_HIGH;
    } else {
        return color;
    }

    let luma = dot(color, vec3<f32>(LUMA_R, LUMA_G, LUMA_B));
    let pivot = TONER_PIVOT_DEFAULT + balance * TONER_PIVOT_MODULATION_SCALE;
    let toned_rgb = evaluate_chemical_tint(luma, s_rgb, m_rgb, h_rgb, pivot);
    return clamp(mix(color, toned_rgb, clamp(intensity, 0.0, 1.0)), vec3<f32>(0.0), vec3<f32>(1.0));
}

const HD_NEUTRAL_GAMMA: f32 = 1.0;
const HD_MIN_DENOM: f32 = 1e-4;
const HD_TOE_POWER_SCALE: f32 = 2.0;
const HD_SHOULDER_POWER_SCALE: f32 = 2.0;
const HD_MIDPOINT_CLAMP_MIN: f32 = 0.05;
const HD_MIDPOINT_CLAMP_MAX: f32 = 0.95;
const HD_EXHAUSTION_COUPLING: f32 = 0.45;
const HD_EXHAUSTION_MAX: f32 = 8.0;

fn eval_exhaustion_zone_curve_scalar(v: f32, midpoint: f32, gamma: f32, exhaustion: f32) -> f32 {
    let x = clamp(v, 0.0, 1.0);
    let m = clamp(midpoint, HD_MIDPOINT_CLAMP_MIN, HD_MIDPOINT_CLAMP_MAX);
    let g = clamp(gamma, HD_GAMMA_CLAMP_MIN, HD_GAMMA_CLAMP_MAX);
    let eta = clamp(exhaustion, 0.0, HD_EXHAUSTION_MAX);
    if (eta <= 0.0 && abs(g - HD_NEUTRAL_GAMMA) <= 1e-3) {
        return x;
    }
    if (x <= 0.0) {
        return 0.0;
    }
    if (x >= 1.0) {
        return 1.0;
    }
    var exp_num = g;
    var exp_den = g;
    if (eta > 0.0 && x > m) {
        let g_hi = max(g / (1.0 + HD_EXHAUSTION_COUPLING * eta), HD_GAMMA_CLAMP_MIN);
        exp_num = (g - m * g_hi) / max(1.0 - m, HD_MIN_DENOM);
        exp_den = g_hi;
    }
    let a = m * pow(x / m, exp_num);
    let b = (1.0 - m) * pow((1.0 - x) / (1.0 - m), exp_den);
    return clamp(a / max(a + b, HD_MIN_DENOM), 0.0, 1.0);
}

fn apply_hd_zone_curve_scalar(v: f32, gamma: f32, toe: f32, shoulder: f32, midpoint: f32) -> f32 {
    var x = clamp(v, 0.0, 1.0);
    let m = clamp(midpoint, HD_MIDPOINT_CLAMP_MIN, HD_MIDPOINT_CLAMP_MAX);

    if (toe > 0.0 && x < m) {
        let t = clamp(x / m, 0.0, 1.0);
        let one_minus_t = 1.0 - t;
        let denom = 1.0 + toe * HD_TOE_POWER_SCALE * one_minus_t * one_minus_t;
        x = m * (t / denom);
    } else if (toe < 0.0 && x < m) {
        let norm_shadow = 1.0 - x / m;
        let shadow_weight = norm_shadow * norm_shadow;
        x = clamp(x - toe * shadow_weight * x, 0.0, m);
    }

    if (abs(gamma - HD_NEUTRAL_GAMMA) > 1e-3 && gamma > 1e-4) {
        var exh: f32 = 0.0;
        if (gamma > HD_NEUTRAL_GAMMA && shoulder > 0.0) {
            exh = (gamma - HD_NEUTRAL_GAMMA) * shoulder;
        }
        x = eval_exhaustion_zone_curve_scalar(x, m, gamma, exh);
    }

    if (shoulder > 0.0 && x >= m) {
        let t = clamp((x - m) / max(1.0 - m, HD_MIN_DENOM), 0.0, 1.0);
        let denom = 1.0 + shoulder * HD_SHOULDER_POWER_SCALE * t * t;
        x = m + (1.0 - m) * (1.0 - (1.0 - t) / denom);
    } else if (shoulder < 0.0 && x >= m) {
        let norm_high = (x - m) / max(1.0 - m, HD_MIN_DENOM);
        let highlight_weight = norm_high * norm_high;
        x = clamp(x + shoulder * highlight_weight * (1.0 - x), m, 1.0);
    }

    return clamp(x, 0.0, 1.0);
}

fn apply_hd_zone_curve_rgb(rgb: vec3<f32>, gamma: f32, toe: f32, shoulder: f32, midpoint: f32) -> vec3<f32> {
    if (abs(gamma - HD_NEUTRAL_GAMMA) <= 1e-3 && abs(toe) <= 1e-5 && abs(shoulder) <= 1e-5) {
        return clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    return vec3<f32>(
        apply_hd_zone_curve_scalar(rgb.r, gamma, toe, shoulder, midpoint),
        apply_hd_zone_curve_scalar(rgb.g, gamma, toe, shoulder, midpoint),
        apply_hd_zone_curve_scalar(rgb.b, gamma, toe, shoulder, midpoint)
    );
}

// === Cross-Processing (X-Pro) & Portrait Luma/Skin Uniformity ===
const E6_C41_GAMMA: vec3<f32> = vec3<f32>(1.35, 1.10, 1.60);
const E6_C41_GAIN: vec3<f32> = vec3<f32>(1.15, 1.25, 0.85);
const E6_C41_SAT_BOOST: f32 = 1.30;

const C41_E6_GAMMA: vec3<f32> = vec3<f32>(0.85, 0.95, 0.75);
const C41_E6_GAIN: vec3<f32> = vec3<f32>(1.20, 1.05, 0.90);
const C41_E6_SAT_SCALE: f32 = 0.85;

const COLOR_CHROME_DENSITY_STRENGTH: f32 = 0.28;
const COLOR_CHROME_BASE_WEIGHT: f32 = 0.35;
const COLOR_CHROME_PEAK_WEIGHT: f32 = 0.65;
const COLOR_CHROME_MIN_DENSITY: f32 = 0.68;
const COLOR_CHROME_SAT_BOOST: f32 = 1.12;
const COLOR_CHROME_BLUE_G_RATIO: f32 = 0.65;
const COLOR_CHROME_BLUE_SPAN: f32 = 0.35;
const COLOR_CHROME_BLUE_DENSITY_STRENGTH: f32 = 0.26;
const COLOR_CHROME_BLUE_SAT_BOOST: f32 = 1.18;

const C1_LUMA_SCURVE_AMOUNT: f32 = 0.16;
const C1_SKIN_EDGE_RAMP: f32 = 0.08;
const C1_SKIN_CHROMA_MIN: f32 = 0.06;
const C1_SKIN_CHROMA_LO: f32 = 0.18;
const C1_SKIN_CHROMA_HI: f32 = 0.55;
const C1_SKIN_CHROMA_MAX: f32 = 0.72;
const C1_SKIN_LUMA_MIN: f32 = 0.08;
const C1_SKIN_LUMA_LO: f32 = 0.22;
const C1_SKIN_LUMA_HI: f32 = 0.78;
const C1_SKIN_LUMA_MAX: f32 = 0.95;
const C1_SKIN_GREEN_TARGET_RATIO: f32 = 0.72;
const C1_SKIN_BLUE_TARGET_RATIO: f32 = 0.54;
const C1_SKIN_UNIFORMITY_BLEND: f32 = 0.18;
const C1_HIGHLIGHT_DESAT_START: f32 = 0.75;
const C1_HIGHLIGHT_DESAT_STRENGTH: f32 = 0.14;

fn apply_color_chrome_wgsl(c: vec3<f32>, include_fx_blue: bool) -> vec3<f32> {
    let max_c = max(max(c.r, c.g), c.b);
    let min_c = min(min(c.r, c.g), c.b);
    let chroma = max_c - min_c;
    if (chroma <= 1e-5) {
        return c;
    }
    var density = clamp(
        1.0 - COLOR_CHROME_DENSITY_STRENGTH * chroma * chroma * (COLOR_CHROME_BASE_WEIGHT + COLOR_CHROME_PEAK_WEIGHT * max_c),
        COLOR_CHROME_MIN_DENSITY,
        1.0
    );
    var sat_boost = COLOR_CHROME_SAT_BOOST;
    if (include_fx_blue) {
        let blue_excess = clamp((c.b - max(c.r, c.g * COLOR_CHROME_BLUE_G_RATIO)) / COLOR_CHROME_BLUE_SPAN, 0.0, 1.0);
        if (blue_excess > 0.0) {
            let blue_density = clamp(
                1.0 - COLOR_CHROME_BLUE_DENSITY_STRENGTH * blue_excess * chroma * (COLOR_CHROME_BASE_WEIGHT + COLOR_CHROME_PEAK_WEIGHT * c.b),
                COLOR_CHROME_MIN_DENSITY,
                1.0
            );
            density *= blue_density;
            sat_boost += (COLOR_CHROME_BLUE_SAT_BOOST - COLOR_CHROME_SAT_BOOST) * blue_excess;
        }
    }
    let d_rgb = c * density;
    let luma = dot(d_rgb, vec3<f32>(LUMA_R, LUMA_G, LUMA_B));
    let luma_v = vec3<f32>(luma);
    return clamp(luma_v + (d_rgb - luma_v) * sat_boost, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn apply_c1_luma_skin_uniformity_wgsl(c_in: vec3<f32>) -> vec3<f32> {
    var c = clamp(c_in, vec3<f32>(0.0), vec3<f32>(1.0));
    let luma = clamp(dot(c, vec3<f32>(LUMA_R, LUMA_G, LUMA_B)), 0.0, 1.0);
    let scale = 1.0 - C1_LUMA_SCURVE_AMOUNT * (1.0 - luma) * (1.0 - 2.0 * luma);
    let curved_luma = clamp(luma * scale, 0.0, 1.0);
    c = clamp(c * scale, vec3<f32>(0.0), vec3<f32>(1.0));

    let rg_weight = smoothstep(0.0, C1_SKIN_EDGE_RAMP, c.r - c.g);
    let gb_weight = smoothstep(0.0, C1_SKIN_EDGE_RAMP, c.g - c.b);
    let rel_chroma = (c.r - c.b) / max(c.r, 1.0e-4);
    let chroma_weight = smoothstep(C1_SKIN_CHROMA_MIN, C1_SKIN_CHROMA_LO, rel_chroma)
        * (1.0 - smoothstep(C1_SKIN_CHROMA_HI, C1_SKIN_CHROMA_MAX, rel_chroma));
    let luma_weight = smoothstep(C1_SKIN_LUMA_MIN, C1_SKIN_LUMA_LO, curved_luma)
        * (1.0 - smoothstep(C1_SKIN_LUMA_HI, C1_SKIN_LUMA_MAX, curved_luma));
    let skin_mask = rg_weight * gb_weight * chroma_weight * luma_weight;
    if (skin_mask > 0.0) {
        let target_g = clamp(c.r * C1_SKIN_GREEN_TARGET_RATIO, c.b, c.r);
        let target_b = clamp(c.r * C1_SKIN_BLUE_TARGET_RATIO, 0.0, c.g);
        let blend = skin_mask * C1_SKIN_UNIFORMITY_BLEND;
        c.g += (target_g - c.g) * blend;
        c.b += (target_b - c.b) * blend;
    }
    if (curved_luma > C1_HIGHLIGHT_DESAT_START) {
        let t = clamp((curved_luma - C1_HIGHLIGHT_DESAT_START) / (1.0 - C1_HIGHLIGHT_DESAT_START), 0.0, 1.0);
        let desat = 1.0 - C1_HIGHLIGHT_DESAT_STRENGTH * t * t;
        let luma_v = vec3<f32>(curved_luma);
        c = luma_v + (c - luma_v) * desat;
    }
    return clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
}

const CROSS_PROCESS_NONE: i32 = 0;
const CROSS_PROCESS_E6_IN_C41: i32 = 1;
const CROSS_PROCESS_C41_IN_E6: i32 = 2;
const CROSS_PROCESS_COLOR_CHROME: i32 = 3;
const CROSS_PROCESS_COLOR_CHROME_BLUE: i32 = 4;
const CROSS_PROCESS_LUMA_SKIN_PRO: i32 = 5;

fn apply_cross_processing(color: vec3<f32>, mode: i32) -> vec3<f32> {
    if (mode == CROSS_PROCESS_NONE) {
        return color;
    }
    let clean = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    let c = max(clean, vec3<f32>(1e-6));
    if (mode == CROSS_PROCESS_E6_IN_C41) {
        let graded = clamp(pow(c, E6_C41_GAMMA) * E6_C41_GAIN, vec3<f32>(0.0), vec3<f32>(1.0));
        let luma = dot(graded, vec3<f32>(LUMA_R, LUMA_G, LUMA_B));
        let luma_v = vec3<f32>(luma);
        return clamp(luma_v + (graded - luma_v) * E6_C41_SAT_BOOST, vec3<f32>(0.0), vec3<f32>(1.0));
    } else if (mode == CROSS_PROCESS_C41_IN_E6) {
        let graded = clamp(pow(c, C41_E6_GAMMA) * C41_E6_GAIN, vec3<f32>(0.0), vec3<f32>(1.0));
        let luma = dot(graded, vec3<f32>(LUMA_R, LUMA_G, LUMA_B));
        let luma_v = vec3<f32>(luma);
        return clamp(luma_v + (graded - luma_v) * C41_E6_SAT_SCALE, vec3<f32>(0.0), vec3<f32>(1.0));
    } else if (mode == CROSS_PROCESS_COLOR_CHROME) {
        return apply_color_chrome_wgsl(clean, false);
    } else if (mode == CROSS_PROCESS_COLOR_CHROME_BLUE) {
        return apply_color_chrome_wgsl(clean, true);
    } else if (mode == CROSS_PROCESS_LUMA_SKIN_PRO) {
        return apply_c1_luma_skin_uniformity_wgsl(clean);
    }
    return color;
}

// === Non-Linear Narrowband 589 nm Sodium-Vapor & Custom Optical Glass Rejection (S79.4) ===
const SODIUM_589_REC2020_CHROMA: vec3<f32> = vec3<f32>(0.71761876, 0.28238127, 0.0);
const SODIUM_CHROMA_INV_VAR_WGSL: f32 = 55.0;
const SODIUM_PURITY_ONSET_WGSL: f32 = 0.72;
const SODIUM_INV_PURITY_SPAN_WGSL: f32 = 1.0 / 0.24;
const SODIUM_NOTCH_ATTEN_WGSL: f32 = 0.62;
const SODIUM_SUM_EPS_WGSL: f32 = 1.0e-6;

fn apply_narrowband_sodium_notch_rec2020_wgsl(rgb: vec3<f32>, strength: f32) -> vec3<f32> {
    let s = clamp(strength, 0.0, 1.0);
    if (s <= 0.0) {
        return rgb;
    }
    let pos = max(rgb, vec3<f32>(0.0));
    let peak = max(max(pos.r, pos.g), pos.b);
    let low = min(min(pos.r, pos.g), pos.b);
    if (peak <= SODIUM_SUM_EPS_WGSL) {
        return rgb;
    }
    let purity = 1.0 - low / peak;
    if (purity <= SODIUM_PURITY_ONSET_WGSL) {
        return rgb;
    }
    let sum = max(pos.r + pos.g + pos.b, SODIUM_SUM_EPS_WGSL);
    let d = pos / sum - SODIUM_589_REC2020_CHROMA;
    let d2 = dot(d, d);
    let p_t = clamp((purity - SODIUM_PURITY_ONSET_WGSL) * SODIUM_INV_PURITY_SPAN_WGSL, 0.0, 1.0);
    let p_gate = p_t * p_t * (3.0 - 2.0 * p_t);
    let notch = s * SODIUM_NOTCH_ATTEN_WGSL * p_gate * exp(-SODIUM_CHROMA_INV_VAR_WGSL * d2);
    if (notch <= SODIUM_SUM_EPS_WGSL) {
        return rgb;
    }
    let atten_rg = 1.0 - notch;
    return vec3<f32>(rgb.r * atten_rg, rgb.g * atten_rg, rgb.b);
}

fn apply_narrowband_custom_filter_rec2020_wgsl(
    rgb: vec3<f32>,
    target_chroma: vec3<f32>,
    inv_var: f32,
    strength: f32,
    is_bandpass: bool
) -> vec3<f32> {
    let s = clamp(strength, 0.0, 1.0);
    if (s <= 0.0) {
        return rgb;
    }
    let pos = max(rgb, vec3<f32>(0.0));
    let peak = max(max(pos.r, pos.g), pos.b);
    let low = min(min(pos.r, pos.g), pos.b);
    if (peak <= SODIUM_SUM_EPS_WGSL) {
        return rgb;
    }
    let purity = 1.0 - low / peak;
    if (purity <= SODIUM_PURITY_ONSET_WGSL) {
        return rgb;
    }
    let sum = max(pos.r + pos.g + pos.b, SODIUM_SUM_EPS_WGSL);
    let d = pos / sum - target_chroma;
    let d2 = dot(d, d);
    let p_t = clamp((purity - SODIUM_PURITY_ONSET_WGSL) * SODIUM_INV_PURITY_SPAN_WGSL, 0.0, 1.0);
    let p_gate = p_t * p_t * (3.0 - 2.0 * p_t);
    let match_w = exp(-max(inv_var, 1.0) * d2);
    var reject_w = match_w;
    if (is_bandpass) {
        reject_w = 1.0 - match_w;
    }
    let atten = s * SODIUM_NOTCH_ATTEN_WGSL * p_gate * reject_w;
    if (atten <= SODIUM_SUM_EPS_WGSL) {
        return rgb;
    }
    return rgb * (1.0 - atten);
}
