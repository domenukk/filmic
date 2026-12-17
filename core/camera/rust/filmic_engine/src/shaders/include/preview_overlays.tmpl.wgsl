/*! ---
name: preview_overlays
description: "Live viewfinder false color, highlight zebra stripes, and pre-grain dual-scale bokeh-rejecting Sobel focus peaking"
--- */

const FALSE_COLOR_CRUSH_MAX: f32 = 0.12;
const FALSE_COLOR_SHADOW_MAX: f32 = 0.24;
const FALSE_COLOR_MIDTONE_CENTER: f32 = 0.48;
const FALSE_COLOR_MIDTONE_HALF_WIDTH: f32 = 0.06;
const FALSE_COLOR_SKIN_MIN: f32 = 0.64;
const FALSE_COLOR_SKIN_MAX: f32 = 0.74;
const FALSE_COLOR_SHOULDER_MAX: f32 = 0.84;
const FALSE_COLOR_HIGHLIGHT_MIN: f32 = 0.84;
const FALSE_COLOR_CRUSH_RGB: vec3<f32> = vec3<f32>(0.431, 0.118, 0.706);
const FALSE_COLOR_SHADOW_RGB: vec3<f32> = vec3<f32>(0.078, 0.353, 0.863);
const FALSE_COLOR_MIDTONE_RGB: vec3<f32> = vec3<f32>(0.118, 0.745, 0.275);
const FALSE_COLOR_SKIN_RGB: vec3<f32> = vec3<f32>(0.922, 0.569, 0.235);
const FALSE_COLOR_SHOULDER_RGB: vec3<f32> = vec3<f32>(0.941, 0.863, 0.157);
const FALSE_COLOR_HIGHLIGHT_RGB: vec3<f32> = vec3<f32>(0.922, 0.137, 0.137);

const ZEBRA_LUMA_THRESHOLD: f32 = 0.95;
const ZEBRA_TIME_SPEED: f32 = 50.0;
const ZEBRA_STRIPE_PERIOD: f32 = 20.0;
const ZEBRA_DUTY_CYCLE: f32 = 0.5;
const ZEBRA_COLOR: vec3<f32> = vec3<f32>(1.0, 0.125, 0.125);

const PEAKING_SENSITIVITY_SCALE: f32 = 0.78;
const PEAKING_MIN_SPAN: f32 = 0.08;
const PEAKING_MAX_OPACITY: f32 = 0.72;
const PEAKING_PREGRAIN_NOISE_FLOOR: f32 = 0.035;
const PEAKING_PREGRAIN_EDGE_GAIN: f32 = 2.40;
const PEAKING_BOKEH_REJECT_ALPHA: f32 = 0.65;
const PEAKING_COLOR_RED: i32 = 0;
const PEAKING_COLOR_GREEN: i32 = 1;
const PEAKING_COLOR_BLUE: i32 = 2;
const PEAKING_COLOR_YELLOW_RGB: vec3<f32> = vec3<f32>(1.0, 0.863, 0.157);
const PEAKING_COLOR_RED_RGB: vec3<f32> = vec3<f32>(1.0, 0.157, 0.157);
const PEAKING_COLOR_GREEN_RGB: vec3<f32> = vec3<f32>(0.157, 1.0, 0.314);
const PEAKING_COLOR_BLUE_RGB: vec3<f32> = vec3<f32>(0.235, 0.627, 1.0);

const GAMUT_WARN_SPACE_OFF: i32 = 0;
const GAMUT_WARN_SPACE_REC709: i32 = 1;
const GAMUT_WARN_SPACE_DISPLAY_P3: i32 = 2;
const GAMUT_WARN_SPACE_REC2020: i32 = 3;
const GAMUT_WARN_SPACE_SPECTRAL_LOCUS: i32 = 4;

const CHANNEL_ISO_OFF: i32 = 0;
const CHANNEL_ISO_RED: i32 = 1;
const CHANNEL_ISO_GREEN: i32 = 2;
const CHANNEL_ISO_BLUE: i32 = 3;
const CHANNEL_ISO_LUMINANCE: i32 = 4;

const GAMUT_WARN_EPS: f32 = 1.0e-4;
const SPECTRAL_LOCUS_TOL: f32 = 1.0e-4;
const XYZ_SUM_MIN_EPS: f32 = 1.0e-6;
const GAMUT_WARN_CHECKER_SHIFT: u32 = 3u;
const GAMUT_WARN_CHECKER_A_RGB: vec3<f32> = vec3<f32>(1.0, 0.0, 0.85);
const GAMUT_WARN_CHECKER_B_RGB: vec3<f32> = vec3<f32>(0.0, 0.95, 1.0);
const CIE_LOCUS_VERTEX_COUNT: u32 = 17u;
const OVERLAY_F32_EXP_MASK_U: u32 = 0x7F800000u;

const SRGB_TO_XYZ_R0: vec3<f32> = vec3<f32>(0.4124564, 0.3575761, 0.1804375);
const SRGB_TO_XYZ_R1: vec3<f32> = vec3<f32>(0.2126729, 0.7151522, 0.0721750);
const SRGB_TO_XYZ_R2: vec3<f32> = vec3<f32>(0.0193339, 0.1191920, 0.9503041);

const REC2020_TO_XYZ_R0: vec3<f32> = vec3<f32>(0.6369580, 0.1446169, 0.1688810);
const REC2020_TO_XYZ_R1: vec3<f32> = vec3<f32>(0.2627002, 0.6779981, 0.0593017);
const REC2020_TO_XYZ_R2: vec3<f32> = vec3<f32>(0.0000000, 0.0280727, 1.0609851);

const CIE_1931_LOCUS_VERTS: array<vec2<f32>, 17> = array<vec2<f32>, 17>(
    vec2<f32>(0.17411, 0.00496),
    vec2<f32>(0.15664, 0.01771),
    vec2<f32>(0.13100, 0.04600),
    vec2<f32>(0.10960, 0.08684),
    vec2<f32>(0.07825, 0.17165),
    vec2<f32>(0.04540, 0.29500),
    vec2<f32>(0.00817, 0.53842),
    vec2<f32>(0.00386, 0.65482),
    vec2<f32>(0.01387, 0.75019),
    vec2<f32>(0.03885, 0.81202),
    vec2<f32>(0.07430, 0.83380),
    vec2<f32>(0.17000, 0.79710),
    vec2<f32>(0.22962, 0.75433),
    vec2<f32>(0.30160, 0.69231),
    vec2<f32>(0.44406, 0.55472),
    vec2<f32>(0.54479, 0.45443),
    vec2<f32>(0.73469, 0.26531),
);

fn overlay_is_non_finite_f32(v: f32) -> bool {
    return (bitcast<u32>(v) & OVERLAY_F32_EXP_MASK_U) == OVERLAY_F32_EXP_MASK_U;
}

fn overlay_has_non_finite_vec3(v: vec3<f32>) -> bool {
    return overlay_is_non_finite_f32(v.x)
        || overlay_is_non_finite_f32(v.y)
        || overlay_is_non_finite_f32(v.z);
}

fn iec_eotf_signed_ch(enc: f32) -> f32 {
    if (enc < 0.0) {
        return -iec_eotf_ext_ch(-enc);
    }
    return iec_eotf_ext_ch(enc);
}

fn iec_eotf_signed_vec(enc: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        iec_eotf_signed_ch(enc.r),
        iec_eotf_signed_ch(enc.g),
        iec_eotf_signed_ch(enc.b),
    );
}

fn is_xy_inside_cie1931_spectral_locus(xy: vec2<f32>) -> bool {
    if (overlay_is_non_finite_f32(xy.x) || overlay_is_non_finite_f32(xy.y)) {
        return false;
    }
    for (var i: u32 = 0u; i < CIE_LOCUS_VERTEX_COUNT; i += 1u) {
        let v0 = CIE_1931_LOCUS_VERTS[i];
        let v1 = CIE_1931_LOCUS_VERTS[(i + 1u) % CIE_LOCUS_VERTEX_COUNT];
        let cross = (v1.x - v0.x) * (xy.y - v0.y) - (v1.y - v0.y) * (xy.x - v0.x);
        if (cross > SPECTRAL_LOCUS_TOL) {
            return false;
        }
    }
    return true;
}

fn target_gamut_linear_rgb(lin_rgb: vec3<f32>, is_rec2020: bool, space: i32) -> vec3<f32> {
    if (space == GAMUT_WARN_SPACE_REC709) {
        if (is_rec2020) {
            return linear_rec2020_to_srgb_vec(lin_rgb);
        }
        return lin_rgb;
    } else if (space == GAMUT_WARN_SPACE_DISPLAY_P3) {
        if (is_rec2020) {
            return linear_rec2020_to_p3_vec(lin_rgb);
        }
        return vec3<f32>(
            dot(OKLAB_SRGB_TO_P3_R0, lin_rgb),
            dot(OKLAB_SRGB_TO_P3_R1, lin_rgb),
            dot(OKLAB_SRGB_TO_P3_R2, lin_rgb),
        );
    } else if (space == GAMUT_WARN_SPACE_REC2020) {
        if (is_rec2020) {
            return lin_rgb;
        }
        return linear_srgb_to_rec2020_vec(lin_rgb);
    } else if (space == GAMUT_WARN_SPACE_SPECTRAL_LOCUS) {
        if (is_rec2020) {
            return vec3<f32>(
                dot(REC2020_TO_XYZ_R0, lin_rgb),
                dot(REC2020_TO_XYZ_R1, lin_rgb),
                dot(REC2020_TO_XYZ_R2, lin_rgb),
            );
        }
        return vec3<f32>(
            dot(SRGB_TO_XYZ_R0, lin_rgb),
            dot(SRGB_TO_XYZ_R1, lin_rgb),
            dot(SRGB_TO_XYZ_R2, lin_rgb),
        );
    }
    return lin_rgb;
}

fn is_linear_working_rgb_out_of_gamut(lin_rgb: vec3<f32>, is_rec2020: bool, space: i32) -> bool {
    if (space == GAMUT_WARN_SPACE_OFF) {
        return false;
    }
    if (overlay_has_non_finite_vec3(lin_rgb)) {
        return true;
    }
    if (space == GAMUT_WARN_SPACE_SPECTRAL_LOCUS) {
        let xyz = target_gamut_linear_rgb(lin_rgb, is_rec2020, GAMUT_WARN_SPACE_SPECTRAL_LOCUS);
        if (overlay_has_non_finite_vec3(xyz)) {
            return true;
        }
        if (xyz.x < -GAMUT_WARN_EPS || xyz.y < -GAMUT_WARN_EPS || xyz.z < -GAMUT_WARN_EPS) {
            return true;
        }
        let sum = xyz.x + xyz.y + xyz.z;
        if (overlay_is_non_finite_f32(sum)) {
            return true;
        }
        if (sum <= XYZ_SUM_MIN_EPS) {
            return false;
        }
        return !is_xy_inside_cie1931_spectral_locus(vec2<f32>(xyz.x / sum, xyz.y / sum));
    }
    let gamut_rgb = target_gamut_linear_rgb(lin_rgb, is_rec2020, space);
    if (overlay_has_non_finite_vec3(gamut_rgb)) {
        return true;
    }
    let min_c = min(min(gamut_rgb.r, gamut_rgb.g), gamut_rgb.b);
    let max_c = max(max(gamut_rgb.r, gamut_rgb.g), gamut_rgb.b);
    return min_c < -GAMUT_WARN_EPS || max_c > 1.0 + GAMUT_WARN_EPS;
}

fn is_post_matrix_linear_rgb_out_of_gamut(
    lin_rgb: vec3<f32>,
    is_rec2020: bool,
    is_raw_mode: i32,
    space: i32,
) -> bool {
    if (space == GAMUT_WARN_SPACE_OFF) {
        return false;
    }
    if (overlay_has_non_finite_vec3(lin_rgb)) {
        return true;
    }
    if (space == GAMUT_WARN_SPACE_SPECTRAL_LOCUS) {
        return is_linear_working_rgb_out_of_gamut(lin_rgb, is_rec2020, GAMUT_WARN_SPACE_SPECTRAL_LOCUS);
    }
    let gamut_rgb = target_gamut_linear_rgb(lin_rgb, is_rec2020, space);
    if (overlay_has_non_finite_vec3(gamut_rgb)) {
        return true;
    }
    let min_c = min(min(gamut_rgb.r, gamut_rgb.g), gamut_rgb.b);
    if (min_c < -GAMUT_WARN_EPS) {
        return true;
    }
    if (is_raw_mode <= 0) {
        let max_c = max(max(gamut_rgb.r, gamut_rgb.g), gamut_rgb.b);
        return max_c > 1.0 + GAMUT_WARN_EPS;
    }
    return false;
}

fn evaluate_gamut_warning_checkerboard(global_coords: vec2<i32>) -> vec3<f32> {
    let px = u32(max(global_coords.x, 0));
    let py = u32(max(global_coords.y, 0));
    let checker = (((px >> GAMUT_WARN_CHECKER_SHIFT) ^ (py >> GAMUT_WARN_CHECKER_SHIFT)) & 1u) != 0u;
    if (checker) {
        return GAMUT_WARN_CHECKER_A_RGB;
    }
    return GAMUT_WARN_CHECKER_B_RGB;
}

fn evaluate_channel_isolation(color: vec3<f32>, mode: i32, use_rec2020_luma: bool) -> vec3<f32> {
    if (mode == CHANNEL_ISO_RED) {
        return vec3<f32>(color.r);
    } else if (mode == CHANNEL_ISO_GREEN) {
        return vec3<f32>(color.g);
    } else if (mode == CHANNEL_ISO_BLUE) {
        return vec3<f32>(color.b);
    } else if (mode == CHANNEL_ISO_LUMINANCE) {
        var weights = vec3<f32>(LUMA_R, LUMA_G, LUMA_B);
        if (use_rec2020_luma) {
            weights = REC2020_LUMA_WEIGHTS;
        }
        let y = clamp(dot(color, weights), 0.0, 1.0);
        return vec3<f32>(y);
    }
    return color;
}

fn eval_post_matrix_gamut_warning_preview(color: vec3<f32>, is_raw_mode: i32, log_m: i32) -> bool {
    let gamut_space = pc_gamut_warning_space();
    if (gamut_space == GAMUT_WARN_SPACE_OFF) {
        return false;
    }
    if (overlay_has_non_finite_vec3(color)) {
        return true;
    }
    let is_display_encoded = is_raw_mode <= 0 && log_m != LOG_MODE_DECODE;
    let is_rec2020_space = film_sim.working_space_mode >= 0.5;
    let is_rec2020_mono = is_raw_mode > 0 || is_rec2020_space;
    var base = color;
    if (is_display_encoded) {
        base = apply_display_referred_exposure(color, shared_ev_gain);
    }
    base = apply_narrowband_spectral_stage(base, is_display_encoded, is_rec2020_space);
    let c = apply_linear_adjustments_precomputed_for_space(
        base,
        film_sim.cat16_wb_fused >= 0.5,
        !is_display_encoded,
        shared_ev_gain,
        shared_awb_gain,
        shared_awb_luma,
        is_rec2020_mono,
    );
    var mat_c = c;
    if (pc_mono_contrast_filter() == MONO_FILTER_NONE) {
        mat_c = (vec4<f32>(c, OPAQUE_ALPHA) * film_sim.color_matrix).rgb;
    }
    if (overlay_has_non_finite_vec3(mat_c)) {
        return true;
    }
    var lin = mat_c;
    if (is_display_encoded) {
        lin = iec_eotf_signed_vec(mat_c);
    }
    return is_post_matrix_linear_rgb_out_of_gamut(lin, is_rec2020_space, is_raw_mode, gamut_space);
}

fn eval_pre_stage7_gamut_warning_preview(color: vec3<f32>, already_oob: bool) -> bool {
    if (already_oob) {
        return true;
    }
    let gamut_space = pc_gamut_warning_space();
    if (gamut_space == GAMUT_WARN_SPACE_OFF) {
        return false;
    }
    if (overlay_has_non_finite_vec3(color)) {
        return true;
    }
    return is_linear_working_rgb_out_of_gamut(
        iec_eotf_signed_vec(color),
        film_sim.working_space_mode >= 0.5,
        gamut_space,
    );
}

fn evaluate_false_color(color: vec3<f32>) -> vec3<f32> {
    let luma = get_luma(color);
    if (luma < FALSE_COLOR_CRUSH_MAX) {
        return FALSE_COLOR_CRUSH_RGB;
    } else if (luma < FALSE_COLOR_SHADOW_MAX) {
        return FALSE_COLOR_SHADOW_RGB;
    } else if (abs(luma - FALSE_COLOR_MIDTONE_CENTER) < FALSE_COLOR_MIDTONE_HALF_WIDTH) {
        return FALSE_COLOR_MIDTONE_RGB;
    } else if (luma >= FALSE_COLOR_SKIN_MIN && luma <= FALSE_COLOR_SKIN_MAX) {
        return FALSE_COLOR_SKIN_RGB;
    } else if (luma > FALSE_COLOR_SKIN_MAX && luma <= FALSE_COLOR_SHOULDER_MAX) {
        return FALSE_COLOR_SHOULDER_RGB;
    } else if (luma > FALSE_COLOR_HIGHLIGHT_MIN) {
        return FALSE_COLOR_HIGHLIGHT_RGB;
    }
    return vec3<f32>(luma);
}

fn smoothed_pre_grain_luma_cross(cx: i32, cy: i32, raw_sqrt: bool) -> f32 {
    // Reuse precomputed scalar luminance stored in shared_pixels.a (3x less LDS bandwidth, 0-ULP exact).
    let y = clamp(
        0.50 * shared_pixels[cy][cx].a
            + 0.125 * (
                shared_pixels[cy - 1][cx].a
                + shared_pixels[cy + 1][cx].a
                + shared_pixels[cy][cx - 1].a
                + shared_pixels[cy][cx + 1].a
            ),
        0.0,
        1.0,
    );
    return select_f32(y, sqrt(y), raw_sqrt);
}

fn evaluate_pre_grain_focus_peaking_blend(coords: vec2<i32>) -> f32 {
    let sens = clamp(pc_peaking_sensitivity(), 0.0, 1.0);
    if (sens <= 0.0 || pc_false_color_enabled() > 0) {
        return 0.0;
    }
    let lx = (coords.x % i32(WG_WIDTH)) + SHARED_APRON;
    let ly = (coords.y % i32(WG_HEIGHT)) + SHARED_APRON;
    let raw_sqrt = active_is_raw() > 0;
    // Dynamic upper bound [2, 64] (runtime 2) prevents Mesa NIR loop unrolling across specialized variants.
    let max_step = clamp(i32(sens * 0.0001) + 2, 2, 64);
    var g_step1: f32 = 0.0;
    var g_step2: f32 = 0.0;
    for (var s: i32 = 1; s <= max_step; s += 1) {
        let tl = smoothed_pre_grain_luma_cross(lx - s, ly - s, raw_sqrt);
        let tc = smoothed_pre_grain_luma_cross(lx, ly - s, raw_sqrt);
        let tr = smoothed_pre_grain_luma_cross(lx + s, ly - s, raw_sqrt);
        let ml = smoothed_pre_grain_luma_cross(lx - s, ly, raw_sqrt);
        let mr = smoothed_pre_grain_luma_cross(lx + s, ly, raw_sqrt);
        let bl = smoothed_pre_grain_luma_cross(lx - s, ly + s, raw_sqrt);
        let bc = smoothed_pre_grain_luma_cross(lx, ly + s, raw_sqrt);
        let br = smoothed_pre_grain_luma_cross(lx + s, ly + s, raw_sqrt);
        let gx = ((tr + 2.0 * mr + br) - (tl + 2.0 * ml + bl)) * 0.25;
        let gy = ((bl + 2.0 * bc + br) - (tl + 2.0 * tc + tr)) * 0.25;
        let mag = sqrt(gx * gx + gy * gy);
        if (s == 1) {
            g_step1 = mag;
            if (g_step1 <= PEAKING_PREGRAIN_NOISE_FLOOR) {
                return 0.0;
            }
        } else {
            g_step2 = mag;
        }
    }
    if (g_step1 < PEAKING_BOKEH_REJECT_ALPHA * g_step2) {
        return 0.0;
    }
    let cored_edge = clamp(
        (g_step1 - PEAKING_PREGRAIN_NOISE_FLOOR) * PEAKING_PREGRAIN_EDGE_GAIN,
        0.0,
        1.0,
    );
    let threshold = 1.0 - sens * PEAKING_SENSITIVITY_SCALE;
    if (cored_edge <= threshold) {
        return 0.0;
    }
    let excess = clamp((cored_edge - threshold) / max(1.0 - threshold, PEAKING_MIN_SPAN), 0.0, 1.0);
    return excess * PEAKING_MAX_OPACITY;
}

fn resolve_peaking_highlight_rgb() -> vec3<f32> {
    let pk_color = pc_peaking_color();
    if (pk_color == PEAKING_COLOR_RED) {
        return PEAKING_COLOR_RED_RGB;
    } else if (pk_color == PEAKING_COLOR_GREEN) {
        return PEAKING_COLOR_GREEN_RGB;
    } else if (pk_color == PEAKING_COLOR_BLUE) {
        return PEAKING_COLOR_BLUE_RGB;
    }
    return PEAKING_COLOR_YELLOW_RGB;
}

fn apply_preview_overlays(
    color_in: vec3<f32>,
    pre_grain_color: vec3<f32>,
    pre_grain_peaking_blend: f32,
    coords: vec2<i32>,
    global_coords: vec2<i32>,
    out_of_gamut: bool,
    is_raw_mode: i32,
) -> vec3<f32> {
    if (pc_false_color_enabled() > 0) {
        return evaluate_false_color(pre_grain_color);
    }

    var color = color_in;
    let iso_mode = pc_channel_isolation_mode();
    if (iso_mode != CHANNEL_ISO_OFF) {
        let use_rec2020_luma = is_raw_mode > 0 || film_sim.working_space_mode >= 0.5;
        color = evaluate_channel_isolation(color, iso_mode, use_rec2020_luma);
    }

    if (out_of_gamut) {
        color = evaluate_gamut_warning_checkerboard(global_coords);
    }

    if (pc_zebra_stripes_enabled() > 0) {
        let luma = get_luma(pre_grain_color);
        if (luma > ZEBRA_LUMA_THRESHOLD) {
            let stripe = fract((f32(coords.x) + f32(coords.y) + pc.time * ZEBRA_TIME_SPEED) / ZEBRA_STRIPE_PERIOD);
            if (stripe > ZEBRA_DUTY_CYCLE) {
                color = ZEBRA_COLOR;
            }
        }
    }

    if (pre_grain_peaking_blend > 0.0) {
        color = mix(color, resolve_peaking_highlight_rgb(), clamp(pre_grain_peaking_blend, 0.0, 1.0));
    }
    return color;
}
