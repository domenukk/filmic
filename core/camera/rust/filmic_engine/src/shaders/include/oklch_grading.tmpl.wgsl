/*! ---
name: oklch_grading
description: "Perceptual OKLab/OKLCH 8-band C^1 selective color (Hue/Sat/Lum), Helmholtz-Kohlrausch brightness compensation, output-gamut-aware sRGB/Display P3 ray projection, Color Chrome, and OKLab split-toning"
--- */

const SATURATION_EPSILON: f32 = 0.01;
const SUBTRACTIVE_DENSITY_STRENGTH: f32 = 0.06;
const SUBTRACTIVE_MIN_ATTENUATION: f32 = 0.72;

const OKLCH_HK_SCALE: f32 = 0.24;
const OKLCH_HK_EXP: f32 = 1.3365;
const OKLCH_HUE_SHIFT_CHROMA_EPS: f32 = 0.020;

const OKLAB_RAD_TO_DEG: f32 = 180.0 / PI;
const OKLAB_SKIN_WEIGHT_EPSILON: f32 = 1e-5;

// Inclusive physiological melanin-hemoglobin OKLCH skin-tone manifold (MST 1-10 + rosy/olive/bronze)
const OKLCH_SKIN_HUE_LOW_MIN_DEG: f32 = 10.0;
const OKLCH_SKIN_HUE_LOW_FULL_DEG: f32 = 31.0;
const OKLCH_SKIN_HUE_HIGH_FULL_DEG: f32 = 85.0;
const OKLCH_SKIN_HUE_HIGH_MAX_DEG: f32 = 112.0;
const OKLCH_SKIN_CHROMA_MIN: f32 = 0.0042;
const OKLCH_SKIN_CHROMA_LOW_FULL: f32 = 0.0078;
const OKLCH_SKIN_CHROMA_HIGH_FULL_CAP: f32 = 0.082;
const OKLCH_SKIN_CHROMA_MAX_CAP: f32 = 0.138;
const OKLCH_SKIN_SAT_LUMA_FLOOR: f32 = 0.42;
const OKLCH_SKIN_SAT_HIGH_FULL_WARM: f32 = 0.145;
const OKLCH_SKIN_SAT_HIGH_FULL_GOLD: f32 = 0.130;
const OKLCH_SKIN_SAT_MAX_WARM: f32 = 0.205;
const OKLCH_SKIN_SAT_MAX_GOLD: f32 = 0.165;
const OKLCH_SKIN_GOLD_TAPER_START_DEG: f32 = 54.0;
const OKLCH_SKIN_GOLD_TAPER_END_DEG: f32 = 65.0;
const OKLCH_SKIN_LUMA_MIN: f32 = 0.12;
const OKLCH_SKIN_LUMA_LOW_FULL: f32 = 0.19;
const OKLCH_SKIN_LUMA_HIGH_FULL: f32 = 0.975;
const OKLCH_SKIN_LUMA_MAX: f32 = 0.996;
const OKLCH_SKIN_SAT_BOOST_ATTENUATION: f32 = 0.68;
const OKLCH_SKIN_CHROMA_GUARD_STRENGTH: f32 = 0.16;
const OKLCH_SKIN_CHROMA_GUARD_MAX_BOOST: f32 = 0.30;
const OKLCH_SKIN_CHROMA_KNEE: f32 = 0.068;
const OKLCH_SKIN_EXCESS_COMPRESS: f32 = 0.36;
const OKLCH_SKIN_HSL_SAT_ATTENUATION: f32 = 0.78;
const OKLCH_SKIN_RED_HUE_GUARD_EDGE_DEG: f32 = 29.0;
const OKLCH_SKIN_RED_HUE_TARGET_DEG: f32 = 31.0;
const OKLCH_SKIN_RED_HUE_GUARD_STRENGTH: f32 = 0.30;

// End-to-end bilateral portrait skin fidelity (C^1 soft-knee compression prevents orange blowout & pink/blue casts)
const SKIN_FIDELITY_MAX_CHROMA_RATIO: f32 = 1.05;
const SKIN_FIDELITY_CHROMA_HEADROOM: f32 = 0.0014;
const SKIN_FIDELITY_MIN_CHROMA_RATIO: f32 = 0.93;
const SKIN_FIDELITY_CHROMA_KNEE: f32 = 0.006;
const SKIN_FIDELITY_EXCESS_COMPRESS: f32 = 0.74;
const SKIN_FIDELITY_DRAIN_RESTORE: f32 = 0.74;
const SKIN_FIDELITY_WARM_DEADBAND_DEG: f32 = 2.4;
const SKIN_FIDELITY_COOL_DEADBAND_DEG: f32 = 1.8;
const SKIN_FIDELITY_HUE_KNEE_DEG: f32 = 1.5;
const SKIN_FIDELITY_WARM_HUE_DAMP: f32 = 0.72;
const SKIN_FIDELITY_COOL_HUE_DAMP: f32 = 0.76;
const HALF_CIRCLE_DEG: f32 = 180.0;

// 8-band OKLCH selective color centers: [24, 56, 96, 142, 195, 255, 302, 344] deg.
const OKLCH_HUE_REDS: f32 = 24.0;
const OKLCH_KNOT_1: f32 = 32.0;
const OKLCH_KNOT_2: f32 = 72.0;
const OKLCH_KNOT_3: f32 = 118.0;
const OKLCH_KNOT_4: f32 = 171.0;
const OKLCH_KNOT_5: f32 = 231.0;
const OKLCH_KNOT_6: f32 = 278.0;
const OKLCH_KNOT_7: f32 = 320.0;

const OKLCH_NEUTRAL_CHROMA_FLOOR: f32 = 0.008;
const OKLCH_NEUTRAL_CHROMA_FULL: f32 = 0.048;
const OKLCH_SELECTIVE_EPSILON: f32 = 1e-4;
const OKLCH_HUE_SHIFT_EPS_DEG: f32 = 1e-3;
const OKLCH_SAT_POS_GAIN: f32 = 0.92;
const OKLCH_SAT_NEG_GAIN: f32 = 1.00;
const OKLCH_LUM_GAIN: f32 = 0.30;
const MAX_HUE_SHIFT_DEG: f32 = 180.0;

const COLOR_CHROME_CHROMA_NORM: f32 = 3.5;
const COLOR_CHROME_YELLOW_CENTER_DEG: f32 = 95.0;
const COLOR_CHROME_YELLOW_HALF_WIDTH_DEG: f32 = 34.0;
const COLOR_CHROME_BLUE_CENTER_DEG: f32 = 248.0;
const COLOR_CHROME_BLUE_HALF_WIDTH_DEG: f32 = 58.0;
const COLOR_CHROME_ABSORPTION_EXP_SCALE: f32 = 0.42;
const COLOR_CHROME_CHROMA_RETENTION_EXP: f32 = 0.20;

const SPLIT_OKLAB_MIDPOINT: f32 = 0.50;
const SPLIT_OKLAB_BALANCE_SCALE: f32 = 0.35;
const SPLIT_OKLAB_TRANSITION_SPAN: f32 = 0.28;
const SPLIT_OKLAB_BLACK_FLOOR: f32 = 0.08;
const SPLIT_OKLAB_BLACK_FULL: f32 = 0.24;
const SPLIT_OKLAB_SHADOW_CONE_REF_LUMA: f32 = 0.45;
const SPLIT_OKLAB_WHITE_TAPER_START: f32 = 0.78;
const SPLIT_OKLAB_WHITE_TAPER_END: f32 = 0.94;
const SPLIT_OKLAB_CHROMA_SCALE: f32 = 0.18;
const SPLIT_SKIN_ATTENUATION: f32 = 0.85;
const SPLIT_WHEEL_PHASE_OFFSET: f32 = 2.09439510239;
const SPLIT_WHEEL_PROBE_AMP: f32 = 0.20;

var<workgroup> shared_split_sh_dir: vec2<f32>;
var<workgroup> shared_split_hi_dir: vec2<f32>;

fn oklch_hk_compensate_lightness(l: f32, c_before: f32, c_after: f32) -> f32 {
    if (abs(c_before - c_after) <= 1e-7) {
        return l;
    }
    let num = 1.0 + OKLCH_HK_SCALE * pow(max(c_before, 0.0), OKLCH_HK_EXP);
    let den = 1.0 + OKLCH_HK_SCALE * pow(max(c_after, 0.0), OKLCH_HK_EXP);
    return clamp(l * (num / den), 0.0, 1.0);
}

fn hue_distance(a: f32, b: f32) -> f32 {
    let d = abs(a - b);
    return min(d, FULL_CIRCLE_DEG - d);
}

fn oklch_raised_cosine_weight(hue_deg: f32, center_deg: f32, half_width_deg: f32) -> f32 {
    let d = hue_distance(hue_deg, center_deg);
    if (d >= half_width_deg) {
        return 0.0;
    }
    return 0.5 * (1.0 + cos(PI * (d / half_width_deg)));
}

fn working_color_to_oklab(rgb: vec3<f32>) -> vec3<f32> {
    if (film_sim.working_space_mode >= 0.5) {
        let lin_2020 = vec3<f32>(
            srgb_channel_to_linear_oklab(clamp(rgb.r, 0.0, 1.0)),
            srgb_channel_to_linear_oklab(clamp(rgb.g, 0.0, 1.0)),
            srgb_channel_to_linear_oklab(clamp(rgb.b, 0.0, 1.0))
        );
        let lin_srgb = vec3<f32>(
            dot(OKLAB_REC2020_TO_SRGB_R0, lin_2020),
            dot(OKLAB_REC2020_TO_SRGB_R1, lin_2020),
            dot(OKLAB_REC2020_TO_SRGB_R2, lin_2020)
        );
        return linear_srgb_to_oklab(lin_srgb);
    }
    return srgb_to_oklab(rgb);
}

fn gamut_safe_oklab_to_working_rgb(lab_in: vec3<f32>) -> vec3<f32> {
    var lin_out = project_oklab_to_linear_target(lab_in, film_sim.output_color_space);
    if (film_sim.working_space_mode >= 0.5) {
        if (film_sim.output_color_space >= 0.5) {
            lin_out = vec3<f32>(
                dot(OKLAB_P3_TO_REC2020_R0, lin_out),
                dot(OKLAB_P3_TO_REC2020_R1, lin_out),
                dot(OKLAB_P3_TO_REC2020_R2, lin_out)
            );
        } else {
            lin_out = vec3<f32>(
                dot(OKLAB_SRGB_TO_REC2020_R0, lin_out),
                dot(OKLAB_SRGB_TO_REC2020_R1, lin_out),
                dot(OKLAB_SRGB_TO_REC2020_R2, lin_out)
            );
        }
    }
    return linear_vec_to_srgb_oklab(lin_out);
}

fn oklab_hue_deg(lab: vec3<f32>) -> f32 {
    var hue_deg = atan2(lab.z, lab.y) * OKLAB_RAD_TO_DEG;
    if (hue_deg < 0.0) {
        hue_deg += FULL_CIRCLE_DEG;
    }
    return hue_deg;
}

fn oklch_signed_hue_delta_deg(h_from: f32, h_to: f32) -> f32 {
    let raw = h_to - h_from + HALF_CIRCLE_DEG;
    return fract(raw / FULL_CIRCLE_DEG) * FULL_CIRCLE_DEG - HALF_CIRCLE_DEG;
}

fn oklch_skin_protection_weight(lab: vec3<f32>) -> f32 {
    let chroma = length(vec2<f32>(lab.y, lab.z));
    if (chroma <= OKLCH_SKIN_CHROMA_MIN || chroma >= OKLCH_SKIN_CHROMA_MAX_CAP) {
        return 0.0;
    }
    if (lab.x <= OKLCH_SKIN_LUMA_MIN || lab.x >= OKLCH_SKIN_LUMA_MAX) {
        return 0.0;
    }
    let hue_deg = oklab_hue_deg(lab);
    if (hue_deg <= OKLCH_SKIN_HUE_LOW_MIN_DEG || hue_deg >= OKLCH_SKIN_HUE_HIGH_MAX_DEG) {
        return 0.0;
    }
    let gold_t = smoothstep(OKLCH_SKIN_GOLD_TAPER_START_DEG, OKLCH_SKIN_GOLD_TAPER_END_DEG, hue_deg);
    let l_eff = max(lab.x, OKLCH_SKIN_SAT_LUMA_FLOOR);
    let s_high_full = mix(OKLCH_SKIN_SAT_HIGH_FULL_WARM, OKLCH_SKIN_SAT_HIGH_FULL_GOLD, gold_t);
    let s_max = mix(OKLCH_SKIN_SAT_MAX_WARM, OKLCH_SKIN_SAT_MAX_GOLD, gold_t);
    let c_high_full = min(OKLCH_SKIN_CHROMA_HIGH_FULL_CAP, l_eff * s_high_full);
    let c_max = min(OKLCH_SKIN_CHROMA_MAX_CAP, l_eff * s_max);
    if (chroma >= c_max) {
        return 0.0;
    }
    let h_win = smoothstep(OKLCH_SKIN_HUE_LOW_MIN_DEG, OKLCH_SKIN_HUE_LOW_FULL_DEG, hue_deg)
        * (1.0 - smoothstep(OKLCH_SKIN_HUE_HIGH_FULL_DEG, OKLCH_SKIN_HUE_HIGH_MAX_DEG, hue_deg));
    let c_win = smoothstep(OKLCH_SKIN_CHROMA_MIN, OKLCH_SKIN_CHROMA_LOW_FULL, chroma)
        * (1.0 - smoothstep(c_high_full, c_max, chroma));
    let l_win = smoothstep(OKLCH_SKIN_LUMA_MIN, OKLCH_SKIN_LUMA_LOW_FULL, lab.x)
        * (1.0 - smoothstep(OKLCH_SKIN_LUMA_HIGH_FULL, OKLCH_SKIN_LUMA_MAX, lab.x));
    return h_win * c_win * l_win;
}

fn apply_oklch_skin_protection(lab_pre: vec3<f32>, saturated: vec3<f32>, saturation: f32) -> vec3<f32> {
    if (saturation <= 1.0 + SATURATION_EPSILON) {
        return saturated;
    }
    if (saturated.r <= saturated.b) {
        return saturated;
    }
    let lab_sat = working_color_to_oklab(saturated);
    let skin_w = oklch_skin_protection_weight(lab_sat);
    if (skin_w <= OKLAB_SKIN_WEIGHT_EPSILON) {
        return saturated;
    }
    let c_pre = length(vec2<f32>(lab_pre.y, lab_pre.z));
    let c_sat = length(vec2<f32>(lab_sat.y, lab_sat.z));
    let boost = min(saturation - 1.0, OKLCH_SKIN_CHROMA_GUARD_MAX_BOOST);
    let excess_c = max(c_sat - c_pre, 0.0);
    var target_c = c_sat - excess_c * (skin_w * OKLCH_SKIN_SAT_BOOST_ATTENUATION);
    target_c *= 1.0 - skin_w * boost * OKLCH_SKIN_CHROMA_GUARD_STRENGTH;
    let above_knee = max(target_c - OKLCH_SKIN_CHROMA_KNEE, 0.0);
    target_c -= above_knee * (skin_w * OKLCH_SKIN_EXCESS_COMPRESS);

    let hue_deg = oklab_hue_deg(lab_sat);
    var target_hue_deg = hue_deg;
    if (hue_deg < OKLCH_SKIN_RED_HUE_GUARD_EDGE_DEG) {
        let red_t = 1.0 - smoothstep(OKLCH_SKIN_HUE_LOW_MIN_DEG, OKLCH_SKIN_RED_HUE_GUARD_EDGE_DEG, hue_deg);
        target_hue_deg = hue_deg + (OKLCH_SKIN_RED_HUE_TARGET_DEG - hue_deg) * (red_t * skin_w * OKLCH_SKIN_RED_HUE_GUARD_STRENGTH);
    }
    let target_rad = target_hue_deg * DEG_TO_RAD;
    let protected_lab = vec3<f32>(lab_sat.x, target_c * cos(target_rad), target_c * sin(target_rad));
    return clamp(gamut_safe_oklab_to_working_rgb(protected_lab), vec3<f32>(0.0), vec3<f32>(1.0));
}

const HSL_HUE_PACK_SCALE: f32 = 128.0;
const SKIN_RGB_ACHROMATIC_SPAN_MAX: f32 = 0.004;

fn eval_intended_hsl_hue_shift_deg(h_ref: f32, c_ref: f32) -> f32 {
    let hp = film_sim.hsl_hue_shifts_packed;
    if (c_ref <= OKLCH_NEUTRAL_CHROMA_FLOOR || (hp.x | hp.y | hp.z | hp.w) == 0u) {
        return 0.0;
    }
    let h_rel = fract((h_ref - OKLCH_HUE_REDS) / FULL_CIRCLE_DEG) * FULL_CIRCLE_DEG;
    let hs0 = vec4<f32>(
        unpack_i16_low(hp.x, HSL_HUE_PACK_SCALE),
        unpack_i16_high(hp.x, HSL_HUE_PACK_SCALE),
        unpack_i16_low(hp.y, HSL_HUE_PACK_SCALE),
        unpack_i16_high(hp.y, HSL_HUE_PACK_SCALE)
    );
    let hs1 = vec4<f32>(
        unpack_i16_low(hp.z, HSL_HUE_PACK_SCALE),
        unpack_i16_high(hp.z, HSL_HUE_PACK_SCALE),
        unpack_i16_low(hp.w, HSL_HUE_PACK_SCALE),
        unpack_i16_high(hp.w, HSL_HUE_PACK_SCALE)
    );
    var h0 = 0.0; var h1 = 0.0; var t = 0.0;
    if (h_rel < OKLCH_KNOT_1) {
        t = h_rel / OKLCH_KNOT_1; h0 = hs0.x; h1 = hs0.y;
    } else if (h_rel < OKLCH_KNOT_2) {
        t = (h_rel - OKLCH_KNOT_1) / (OKLCH_KNOT_2 - OKLCH_KNOT_1); h0 = hs0.y; h1 = hs0.z;
    } else if (h_rel < OKLCH_KNOT_3) {
        t = (h_rel - OKLCH_KNOT_2) / (OKLCH_KNOT_3 - OKLCH_KNOT_2); h0 = hs0.z; h1 = hs0.w;
    } else if (h_rel < OKLCH_KNOT_4) {
        t = (h_rel - OKLCH_KNOT_3) / (OKLCH_KNOT_4 - OKLCH_KNOT_3); h0 = hs0.w; h1 = hs1.x;
    } else if (h_rel < OKLCH_KNOT_5) {
        t = (h_rel - OKLCH_KNOT_4) / (OKLCH_KNOT_5 - OKLCH_KNOT_4); h0 = hs1.x; h1 = hs1.y;
    } else if (h_rel < OKLCH_KNOT_6) {
        t = (h_rel - OKLCH_KNOT_5) / (OKLCH_KNOT_6 - OKLCH_KNOT_5); h0 = hs1.y; h1 = hs1.z;
    } else if (h_rel < OKLCH_KNOT_7) {
        t = (h_rel - OKLCH_KNOT_6) / (OKLCH_KNOT_7 - OKLCH_KNOT_6); h0 = hs1.z; h1 = hs1.w;
    } else {
        t = (h_rel - OKLCH_KNOT_7) / (FULL_CIRCLE_DEG - OKLCH_KNOT_7); h0 = hs1.w; h1 = hs0.x;
    }
    let ch0 = clamp(h0, -MAX_HUE_SHIFT_DEG, MAX_HUE_SHIFT_DEG);
    let ch1 = clamp(h1, -MAX_HUE_SHIFT_DEG, MAX_HUE_SHIFT_DEG);
    let w0 = 0.5 * (1.0 + cos(PI * clamp(t, 0.0, 1.0)));
    let hue_adj_deg = w0 * ch0 + (1.0 - w0) * ch1;
    if (abs(hue_adj_deg) < OKLCH_HUE_SHIFT_EPS_DEG) {
        return 0.0;
    }
    let c_sq = c_ref * c_ref;
    let eps_sq = OKLCH_HUE_SHIFT_CHROMA_EPS * OKLCH_HUE_SHIFT_CHROMA_EPS;
    return hue_adj_deg * (c_sq / (c_sq + eps_sq));
}

fn apply_portrait_skin_fidelity_core(
    ref_rgb: vec3<f32>,
    graded_rgb: vec3<f32>,
    saturation: f32
) -> vec3<f32> {
    let clamped_ref = clamp(ref_rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    // Exact necessary precondition for h in (10 deg, 112 deg) and C > 0.0042 in sRGB & Rec.2020:
    // eliminates full Oklab pow/cbrt/atan2 on all cool, cyan, blue, purple, green, and neutral pixels.
    let ref_max = max(max(clamped_ref.r, clamped_ref.g), clamped_ref.b);
    let ref_min = min(min(clamped_ref.r, clamped_ref.g), clamped_ref.b);
    if (clamped_ref.r <= clamped_ref.b || (ref_max - ref_min) <= SKIN_RGB_ACHROMATIC_SPAN_MAX) {
        return graded_rgb;
    }
    let lab_ref = working_color_to_oklab(clamped_ref);
    let skin_w = oklch_skin_protection_weight(lab_ref);
    if (skin_w <= OKLAB_SKIN_WEIGHT_EPSILON) {
        return graded_rgb;
    }
    let clamped_out = clamp(graded_rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let lab_out = working_color_to_oklab(clamped_out);
    let c_ref = length(vec2<f32>(lab_ref.y, lab_ref.z));
    let c_out = length(vec2<f32>(lab_out.y, lab_out.z));
    let sat_floor_scale = clamp(saturation, 0.0, 1.0);
    let c_max = c_ref * SKIN_FIDELITY_MAX_CHROMA_RATIO + SKIN_FIDELITY_CHROMA_HEADROOM;
    let c_min = c_ref * sat_floor_scale * SKIN_FIDELITY_MIN_CHROMA_RATIO;
    var target_c = c_out;
    if (c_out > c_max) {
        let ex_c = c_out - c_max;
        let smooth_ex_c = (ex_c * ex_c) / (ex_c + SKIN_FIDELITY_CHROMA_KNEE);
        target_c = c_out - smooth_ex_c * (skin_w * SKIN_FIDELITY_EXCESS_COMPRESS);
    } else if (c_out < c_min) {
        let def_c = c_min - c_out;
        let smooth_def_c = (def_c * def_c) / (def_c + SKIN_FIDELITY_CHROMA_KNEE);
        target_c = c_out + smooth_def_c * (skin_w * SKIN_FIDELITY_DRAIN_RESTORE);
    }

    let h_ref = oklab_hue_deg(lab_ref);
    let h_expected = h_ref + eval_intended_hsl_hue_shift_deg(h_ref, c_ref);
    let h_out = select_f32(h_expected, oklab_hue_deg(lab_out), c_out > 1.0e-5);
    let dh = oklch_signed_hue_delta_deg(h_expected, h_out);
    var guarded_dh = dh;
    if (dh > SKIN_FIDELITY_WARM_DEADBAND_DEG) {
        let ex_h = dh - SKIN_FIDELITY_WARM_DEADBAND_DEG;
        let smooth_ex_h = (ex_h * ex_h) / (ex_h + SKIN_FIDELITY_HUE_KNEE_DEG);
        guarded_dh = dh - smooth_ex_h * (skin_w * SKIN_FIDELITY_WARM_HUE_DAMP);
    } else if (dh < -SKIN_FIDELITY_COOL_DEADBAND_DEG) {
        let ex_h = -SKIN_FIDELITY_COOL_DEADBAND_DEG - dh;
        let smooth_ex_h = (ex_h * ex_h) / (ex_h + SKIN_FIDELITY_HUE_KNEE_DEG);
        guarded_dh = dh + smooth_ex_h * (skin_w * SKIN_FIDELITY_COOL_HUE_DAMP);
    }
    if (abs(target_c - c_out) <= 1.0e-6 && abs(guarded_dh - dh) <= 1.0e-4) {
        return graded_rgb;
    }
    let target_l = oklch_hk_compensate_lightness(lab_out.x, c_out, target_c);
    let target_rad = (h_expected + guarded_dh) * DEG_TO_RAD;
    let out_lab = vec3<f32>(target_l, target_c * cos(target_rad), target_c * sin(target_rad));
    return clamp(gamut_safe_oklab_to_working_rgb(out_lab), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn apply_portrait_skin_fidelity(ref_rgb: vec3<f32>, graded_rgb: vec3<f32>) -> vec3<f32> {
    let sat = pc_saturation();
    if (sat <= SATURATION_EPSILON
        || pc_mono_contrast_filter() != MONO_FILTER_NONE
        || pc_infrared_mode() != 0
        || pc_cross_process_mode() == CROSS_PROCESS_E6_IN_C41
        || pc_cross_process_mode() == CROSS_PROCESS_C41_IN_E6
        || pc_solarization_mode() != 0
        || (pc_chemical_toner() != TONER_NONE && pc_toner_intensity() > 1.0e-4)
        || (pc_bleach_bypass_mode() != 0 && pc_bleach_bypass_intensity() > 1.0e-4)) {
        return graded_rgb;
    }
    return apply_portrait_skin_fidelity_core(ref_rgb, graded_rgb, sat);
}

fn eval_oklch_band_triple(hue_deg: f32) -> vec3<f32> {
    let h_rel = fract((hue_deg - OKLCH_HUE_REDS) / FULL_CIRCLE_DEG) * FULL_CIRCLE_DEG;
    let hp = film_sim.hsl_hue_shifts_packed;
    let hs0 = vec4<f32>(
        unpack_i16_low(hp.x, HSL_HUE_PACK_SCALE),
        unpack_i16_high(hp.x, HSL_HUE_PACK_SCALE),
        unpack_i16_low(hp.y, HSL_HUE_PACK_SCALE),
        unpack_i16_high(hp.y, HSL_HUE_PACK_SCALE)
    );
    let hs1 = vec4<f32>(
        unpack_i16_low(hp.z, HSL_HUE_PACK_SCALE),
        unpack_i16_high(hp.z, HSL_HUE_PACK_SCALE),
        unpack_i16_low(hp.w, HSL_HUE_PACK_SCALE),
        unpack_i16_high(hp.w, HSL_HUE_PACK_SCALE)
    );
    var s0 = 0.0; var l0 = 0.0; var h0 = 0.0;
    var s1 = 0.0; var l1 = 0.0; var h1 = 0.0;
    var t = 0.0;
    if (h_rel < OKLCH_KNOT_1) {
        t = h_rel / OKLCH_KNOT_1;
        s0 = pc_hsl_sat_reds(); l0 = pc_hsl_lum_reds(); h0 = hs0.x;
        s1 = pc_hsl_sat_oranges(); l1 = pc_hsl_lum_oranges(); h1 = hs0.y;
    } else if (h_rel < OKLCH_KNOT_2) {
        t = (h_rel - OKLCH_KNOT_1) / (OKLCH_KNOT_2 - OKLCH_KNOT_1);
        s0 = pc_hsl_sat_oranges(); l0 = pc_hsl_lum_oranges(); h0 = hs0.y;
        s1 = pc_hsl_sat_yellows(); l1 = pc_hsl_lum_yellows(); h1 = hs0.z;
    } else if (h_rel < OKLCH_KNOT_3) {
        t = (h_rel - OKLCH_KNOT_2) / (OKLCH_KNOT_3 - OKLCH_KNOT_2);
        s0 = pc_hsl_sat_yellows(); l0 = pc_hsl_lum_yellows(); h0 = hs0.z;
        s1 = pc_hsl_sat_greens(); l1 = pc_hsl_lum_greens(); h1 = hs0.w;
    } else if (h_rel < OKLCH_KNOT_4) {
        t = (h_rel - OKLCH_KNOT_3) / (OKLCH_KNOT_4 - OKLCH_KNOT_3);
        s0 = pc_hsl_sat_greens(); l0 = pc_hsl_lum_greens(); h0 = hs0.w;
        s1 = pc_hsl_sat_cyans(); l1 = pc_hsl_lum_cyans(); h1 = hs1.x;
    } else if (h_rel < OKLCH_KNOT_5) {
        t = (h_rel - OKLCH_KNOT_4) / (OKLCH_KNOT_5 - OKLCH_KNOT_4);
        s0 = pc_hsl_sat_cyans(); l0 = pc_hsl_lum_cyans(); h0 = hs1.x;
        s1 = pc_hsl_sat_blues(); l1 = pc_hsl_lum_blues(); h1 = hs1.y;
    } else if (h_rel < OKLCH_KNOT_6) {
        t = (h_rel - OKLCH_KNOT_5) / (OKLCH_KNOT_6 - OKLCH_KNOT_5);
        s0 = pc_hsl_sat_blues(); l0 = pc_hsl_lum_blues(); h0 = hs1.y;
        s1 = pc_hsl_sat_purples(); l1 = pc_hsl_lum_purples(); h1 = hs1.z;
    } else if (h_rel < OKLCH_KNOT_7) {
        t = (h_rel - OKLCH_KNOT_6) / (OKLCH_KNOT_7 - OKLCH_KNOT_6);
        s0 = pc_hsl_sat_purples(); l0 = pc_hsl_lum_purples(); h0 = hs1.z;
        s1 = pc_hsl_sat_magentas(); l1 = pc_hsl_lum_magentas(); h1 = hs1.w;
    } else {
        t = (h_rel - OKLCH_KNOT_7) / (FULL_CIRCLE_DEG - OKLCH_KNOT_7);
        s0 = pc_hsl_sat_magentas(); l0 = pc_hsl_lum_magentas(); h0 = hs1.w;
        s1 = pc_hsl_sat_reds(); l1 = pc_hsl_lum_reds(); h1 = hs0.x;
    }
    let ch0 = clamp(h0, -MAX_HUE_SHIFT_DEG, MAX_HUE_SHIFT_DEG);
    let ch1 = clamp(h1, -MAX_HUE_SHIFT_DEG, MAX_HUE_SHIFT_DEG);
    let w0 = 0.5 * (1.0 + cos(PI * clamp(t, 0.0, 1.0)));
    let w1 = 1.0 - w0;
    return vec3<f32>(w0 * s0 + w1 * s1, w0 * l0 + w1 * l1, w0 * ch0 + w1 * ch1);
}

fn has_any_hsl_adjustment() -> bool {
    let hp = film_sim.hsl_hue_shifts_packed;
    if ((hp.x | hp.y | hp.z | hp.w) != 0u) {
        return true;
    }
    let max_sat = max(
        max(max(abs(pc_hsl_sat_reds()), abs(pc_hsl_sat_oranges())), max(abs(pc_hsl_sat_yellows()), abs(pc_hsl_sat_greens()))),
        max(max(abs(pc_hsl_sat_cyans()), abs(pc_hsl_sat_blues())), max(abs(pc_hsl_sat_purples()), abs(pc_hsl_sat_magentas()))),
    );
    if (max_sat >= OKLCH_SELECTIVE_EPSILON) {
        return true;
    }
    let max_lum = max(
        max(max(abs(pc_hsl_lum_reds()), abs(pc_hsl_lum_oranges())), max(abs(pc_hsl_lum_yellows()), abs(pc_hsl_lum_greens()))),
        max(max(abs(pc_hsl_lum_cyans()), abs(pc_hsl_lum_blues())), max(abs(pc_hsl_lum_purples()), abs(pc_hsl_lum_magentas()))),
    );
    return max_lum >= OKLCH_SELECTIVE_EPSILON;
}

fn split_hue_unit_oklab_dir(hue_deg: f32) -> vec2<f32> {
    let rad = hue_deg * DEG_TO_RAD;
    let probe = vec3<f32>(
        0.5 + SPLIT_WHEEL_PROBE_AMP * cos(rad),
        0.5 + SPLIT_WHEEL_PROBE_AMP * cos(rad - SPLIT_WHEEL_PHASE_OFFSET),
        0.5 + SPLIT_WHEEL_PROBE_AMP * cos(rad + SPLIT_WHEEL_PHASE_OFFSET)
    );
    let lab = srgb_to_oklab(probe);
    let len = max(length(vec2<f32>(lab.y, lab.z)), 1e-6);
    return vec2<f32>(lab.y / len, lab.z / len);
}

fn init_workgroup_split_tone_uniforms(local_idx: u32) {
    if (local_idx != 0u) {
        return;
    }
    if (pc_split_shadow_saturation() > 0.0) {
        shared_split_sh_dir = split_hue_unit_oklab_dir(pc_split_shadow_hue());
    }
    if (pc_split_highlight_saturation() > 0.0) {
        shared_split_hi_dir = split_hue_unit_oklab_dir(pc_split_highlight_hue());
    }
}

fn apply_subtractive_color_chrome_lab(lab: vec3<f32>, cc_strength: f32, cc_blue: f32) -> vec3<f32> {
    if (cc_strength <= 1e-5 && cc_blue <= 1e-5) {
        return lab;
    }
    let chroma = length(vec2<f32>(lab.y, lab.z));
    if (chroma <= OKLCH_NEUTRAL_CHROMA_FLOOR) {
        return lab;
    }
    let hue_deg = oklab_hue_deg(lab);
    let skin_w = oklch_skin_protection_weight(lab);
    let yellow_w = oklch_raised_cosine_weight(hue_deg, COLOR_CHROME_YELLOW_CENTER_DEG, COLOR_CHROME_YELLOW_HALF_WIDTH_DEG);
    let shadow_gate = smoothstep(0.08, 0.42, lab.x);
    let w_dye = clamp((1.0 - 0.88 * skin_w) * (1.0 - 0.88 * yellow_w) * shadow_gate, 0.0, 1.0);

    let c_norm = chroma * COLOR_CHROME_CHROMA_NORM;
    let blue_win = oklch_raised_cosine_weight(hue_deg, COLOR_CHROME_BLUE_CENTER_DEG, COLOR_CHROME_BLUE_HALF_WIDTH_DEG);
    let b_excess = max(-lab.z * COLOR_CHROME_CHROMA_NORM, 0.0) * blue_win * shadow_gate;

    let scale = exp(-max(cc_strength, 0.0) * c_norm * c_norm * w_dye)
        * exp(-max(cc_blue, 0.0) * b_excess * b_excess);
    let clamped_s = clamp(scale, 0.35, 1.0);
    let l_scale = pow(clamped_s, COLOR_CHROME_ABSORPTION_EXP_SCALE);
    let c_scale = pow(clamped_s, COLOR_CHROME_CHROMA_RETENTION_EXP);
    return vec3<f32>(lab.x * l_scale, lab.y * c_scale, lab.z * c_scale);
}

fn apply_split_toning_lab(lab: vec3<f32>, sh_sat: f32, hi_sat: f32) -> vec3<f32> {
    let l = lab.x;
    if (l <= SPLIT_OKLAB_BLACK_FLOOR || l >= 0.9995) {
        return lab;
    }
    let skin_guard = 1.0 - SPLIT_SKIN_ATTENUATION * oklch_skin_protection_weight(lab);
    let midpoint = clamp(SPLIT_OKLAB_MIDPOINT + pc_split_balance() * SPLIT_OKLAB_BALANCE_SCALE, 0.15, 0.85);
    let black_anchor = smoothstep(SPLIT_OKLAB_BLACK_FLOOR, SPLIT_OKLAB_BLACK_FULL, l);
    let shadow_cone = clamp(l / SPLIT_OKLAB_SHADOW_CONE_REF_LUMA, 0.0, 1.0);
    let white_anchor = 1.0 - smoothstep(SPLIT_OKLAB_WHITE_TAPER_START, SPLIT_OKLAB_WHITE_TAPER_END, l);

    let shadow_w = black_anchor * shadow_cone * (1.0 - smoothstep(max(midpoint - SPLIT_OKLAB_TRANSITION_SPAN, 0.02), min(midpoint + 0.04, 0.95), l)) * skin_guard;
    let highlight_w = white_anchor * smoothstep(max(midpoint - 0.04, 0.05), min(midpoint + SPLIT_OKLAB_TRANSITION_SPAN, 0.92), l) * skin_guard;

    var da = 0.0;
    var db = 0.0;
    if (sh_sat > 0.0 && shadow_w > 0.0) {
        let dir = shared_split_sh_dir;
        let amp = clamp(sh_sat * shadow_w, 0.0, 1.0) * SPLIT_OKLAB_CHROMA_SCALE;
        da += dir.x * amp;
        db += dir.y * amp;
    }
    if (hi_sat > 0.0 && highlight_w > 0.0) {
        let dir = shared_split_hi_dir;
        let amp = clamp(hi_sat * highlight_w, 0.0, 1.0) * SPLIT_OKLAB_CHROMA_SCALE;
        da += dir.x * amp;
        db += dir.y * amp;
    }
    return vec3<f32>(l, lab.y + da, lab.z + db);
}

fn apply_split_toning(color: vec3<f32>) -> vec3<f32> {
    let sh_sat = pc_split_shadow_saturation();
    let hi_sat = pc_split_highlight_saturation();
    if (sh_sat <= 0.0 && hi_sat <= 0.0) {
        return color;
    }
    let clamped = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    let lab = working_color_to_oklab(clamped);
    let l = lab.x;
    if (l <= SPLIT_OKLAB_BLACK_FLOOR || l >= 0.9995) {
        return color;
    }
    let out_lab = apply_split_toning_lab(lab, sh_sat, hi_sat);
    return clamp(gamut_safe_oklab_to_working_rgb(out_lab), vec3<f32>(0.0), vec3<f32>(1.0));
}

// Chained OKLab grading: combines optional 3x3 L-guided OKLab (a, b) pre-smoothing,
// HSL Selective Color, C/Y & C/C chroma curves, Color Chrome (+ Split Toning when sat==1
// and no chemical toner is active) inside a single OKLab->working_rgb projection.
fn apply_chained_oklab_grading(
    color_in: vec3<f32>,
    coords: vec2<i32>,
    aspect_ratio: f32,
    is_raw_mode: i32,
) -> vec3<f32> {
    let has_hsl = has_any_hsl_adjustment();
    let has_chroma_curves = has_active_chroma_curves_in_shader();
    let guide_strength = fs_guided_oklab_chroma_smooth();
    let has_guided = guide_strength > GUIDED_OKLAB_ACTIVE_EPS && (has_hsl || has_chroma_curves);
    let cc_s = film_sim.color_chrome_strength;
    let cc_b = film_sim.color_chrome_blue;
    let has_cc = cc_s > 1e-5 || cc_b > 1e-5;
    let sat = pc_saturation();
    let has_sat = abs(sat - 1.0) > SATURATION_EPSILON;
    let has_toner = pc_chemical_toner() != TONER_NONE && pc_toner_intensity() > 1.0e-4;
    let sh_sat = pc_split_shadow_saturation();
    let hi_sat = pc_split_highlight_saturation();
    let has_split = sh_sat > 0.0 || hi_sat > 0.0;
    let chain_split = has_split && !has_sat && !has_toner;

    var color = color_in;
    if (has_hsl || has_chroma_curves || has_cc || chain_split) {
        let clamped = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
        let span = max(max(clamped.r, clamped.g), clamped.b) - min(min(clamped.r, clamped.g), clamped.b);
        if (span > SKIN_RGB_ACHROMATIC_SPAN_MAX || chain_split) {
            var lab = working_color_to_oklab(clamped);
            var modified = false;
            if (has_guided && span > SKIN_RGB_ACHROMATIC_SPAN_MAX) {
                let guided_ab = compute_guided_oklab_ab_3x3(coords, aspect_ratio, is_raw_mode, lab.x);
                lab = vec3<f32>(
                    lab.x,
                    mix(lab.y, guided_ab.x, guide_strength),
                    mix(lab.z, guided_ab.y, guide_strength),
                );
                modified = true;
            }
            if (has_hsl && span > SKIN_RGB_ACHROMATIC_SPAN_MAX) {
                let chroma = length(vec2<f32>(lab.y, lab.z));
                if (chroma > OKLCH_NEUTRAL_CHROMA_FLOOR) {
                    let adj = eval_oklch_band_triple(oklab_hue_deg(lab));
                    let sat_adj = adj.x;
                    let lum_adj = adj.y;
                    let hue_adj_deg = adj.z;
                    if (abs(sat_adj) >= OKLCH_SELECTIVE_EPSILON || abs(lum_adj) >= OKLCH_SELECTIVE_EPSILON || abs(hue_adj_deg) >= OKLCH_HUE_SHIFT_EPS_DEG) {
                        let neutral_taper = smoothstep(OKLCH_NEUTRAL_CHROMA_FLOOR, OKLCH_NEUTRAL_CHROMA_FULL, chroma);
                        let skin_w = oklch_skin_protection_weight(lab);
                        let skin_sat_guard = select_f32(1.0, 1.0 - OKLCH_SKIN_HSL_SAT_ATTENUATION * skin_w, sat_adj > 0.0);
                        let skin_lum_guard = 1.0 - 0.50 * skin_w;
                        let sat_gain = select_f32(OKLCH_SAT_NEG_GAIN, OKLCH_SAT_POS_GAIN * skin_sat_guard, sat_adj >= 0.0);
                        let c_scale = max(1.0 + sat_adj * sat_gain * neutral_taper, 0.0);
                        let l_hk = oklch_hk_compensate_lightness(lab.x, chroma, chroma * c_scale);
                        let l_envelope = 4.0 * l_hk * (1.0 - l_hk);
                        let new_l = clamp(l_hk + lum_adj * OKLCH_LUM_GAIN * neutral_taper * skin_lum_guard * l_envelope, 0.0, 1.0);
                        var na = lab.y * c_scale;
                        var nb = lab.z * c_scale;
                        if (abs(hue_adj_deg) >= OKLCH_HUE_SHIFT_EPS_DEG) {
                            let c_sq = chroma * chroma;
                            let eps_sq = OKLCH_HUE_SHIFT_CHROMA_EPS * OKLCH_HUE_SHIFT_CHROMA_EPS;
                            let hue_taper = c_sq / (c_sq + eps_sq);
                            let d_rad = (hue_adj_deg * hue_taper) * DEG_TO_RAD;
                            let cr = cos(d_rad);
                            let sr = sin(d_rad);
                            let ra = na * cr - nb * sr;
                            let rb = na * sr + nb * cr;
                            na = ra;
                            nb = rb;
                        }
                        lab = vec3<f32>(new_l, na, nb);
                        modified = true;
                    }
                }
            }
            if (has_chroma_curves && span > SKIN_RGB_ACHROMATIC_SPAN_MAX) {
                let chroma_cc = length(vec2<f32>(lab.y, lab.z));
                if (chroma_cc > OKLCH_NEUTRAL_CHROMA_FLOOR) {
                    let cy_mult = sample_curves_lut_c_by_y(lab.x);
                    let cc_mult = sample_curves_lut_c_by_c(chroma_cc);
                    let c_curve_scale = clamp(cy_mult * cc_mult, 0.0, CHROMA_CURVE_SCALE_MAX);
                    if (abs(c_curve_scale - 1.0) > OKLCH_SELECTIVE_EPSILON) {
                        lab = vec3<f32>(lab.x, lab.y * c_curve_scale, lab.z * c_curve_scale);
                        modified = true;
                    }
                }
            }
            if (has_cc) {
                let cc_lab = apply_subtractive_color_chrome_lab(lab, cc_s, cc_b);
                if (cc_lab.x != lab.x || cc_lab.y != lab.y || cc_lab.z != lab.z) {
                    lab = cc_lab;
                    modified = true;
                }
            }
            if (chain_split && lab.x > SPLIT_OKLAB_BLACK_FLOOR && lab.x < 0.9995) {
                lab = apply_split_toning_lab(lab, sh_sat, hi_sat);
                modified = true;
            }
            if (modified) {
                color = clamp(gamut_safe_oklab_to_working_rgb(lab), vec3<f32>(0.0), vec3<f32>(1.0));
            }
        }
    }
    if (has_sat) {
        color = apply_saturation(color, sat);
    }
    if (has_toner) {
        color = apply_chemical_darkroom_toning(color, pc_chemical_toner(), pc_toner_intensity(), pc_toner_balance());
    }
    if (has_split && !chain_split) {
        color = apply_split_toning(color);
    }
    return color;
}

fn apply_saturation(color: vec3<f32>, saturation: f32) -> vec3<f32> {
    let base = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    if (abs(saturation - 1.0) <= SATURATION_EPSILON) {
        return base;
    }
    let is_rec2020 = film_sim.working_space_mode >= 0.5;
    if (saturation <= SATURATION_EPSILON) {
        let luma = apply_mono_contrast_luma_for_space(base, pc_mono_contrast_filter(), is_rec2020);
        return clamp(vec3<f32>(luma), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    let luma = apply_mono_contrast_luma_for_space(base, pc_mono_contrast_filter(), is_rec2020);
    let raw_sat = vec3<f32>(luma) + (base - vec3<f32>(luma)) * saturation;
    var saturated = clamp(raw_sat, vec3<f32>(0.0), vec3<f32>(1.0));
    if (saturation > 1.0 + SATURATION_EPSILON) {
        let lab_raw = working_color_to_oklab(base);
        let c_before = length(vec2<f32>(lab_raw.y, lab_raw.z));
        let c_scale = 1.0 + (saturation - 1.0) * 0.88;
        let l_hk = oklch_hk_compensate_lightness(lab_raw.x, c_before, c_before * c_scale);
        saturated = gamut_safe_oklab_to_working_rgb(vec3<f32>(l_hk, lab_raw.y * c_scale, lab_raw.z * c_scale));
        let chroma = max(max(saturated.r, saturated.g), saturated.b) - min(min(saturated.r, saturated.g), saturated.b);
        let boost = saturation - 1.0;
        let density = clamp(1.0 - SUBTRACTIVE_DENSITY_STRENGTH * chroma * chroma * boost, SUBTRACTIVE_MIN_ATTENUATION, 1.0);
        saturated *= density;
        saturated = apply_oklch_skin_protection(lab_raw, saturated, saturation);
    }
    return saturated;
}
