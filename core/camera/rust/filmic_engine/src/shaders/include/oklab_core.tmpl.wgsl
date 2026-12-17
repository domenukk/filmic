/*! ---
name: oklab_core
description: "Self-contained OKLab <-> sRGB / Display P3 conversions and gamut-safe ray projection shared by film_grade_image and frame_transform"
--- */

const OKLAB_CBRT_EXP: f32 = 1.0 / 3.0;
const GAMUT_IN_BOUNDS_TOL: f32 = 1e-5;
const GAMUT_OUT_MIN_LIN: f32 = 0.0008;
const GAMUT_OUT_CHROMA_SOFT_PAD: f32 = 0.010;
const GAMUT_RAY_BISECT_ITERS: u32 = 16u;

const OKLAB_SRGB_TO_P3_R0: vec3<f32> = vec3<f32>(0.8224620, 0.1775380, 0.0);
const OKLAB_SRGB_TO_P3_R1: vec3<f32> = vec3<f32>(0.0331942, 0.9668058, 0.0);
const OKLAB_SRGB_TO_P3_R2: vec3<f32> = vec3<f32>(0.0170826, 0.0723974, 0.9105200);

const OKLAB_P3_TO_REC2020_R0: vec3<f32> = vec3<f32>(0.7538330, 0.1985974, 0.0475696);
const OKLAB_P3_TO_REC2020_R1: vec3<f32> = vec3<f32>(0.0457438, 0.9417772, 0.0124789);
const OKLAB_P3_TO_REC2020_R2: vec3<f32> = vec3<f32>(-0.0012103, 0.0176017, 0.9836086);

const OKLAB_REC2020_TO_SRGB_R0: vec3<f32> = vec3<f32>(1.6604910, -0.5876411, -0.0728499);
const OKLAB_REC2020_TO_SRGB_R1: vec3<f32> = vec3<f32>(-0.1245505, 1.1328999, -0.0083494);
const OKLAB_REC2020_TO_SRGB_R2: vec3<f32> = vec3<f32>(-0.0181508, -0.1005789, 1.1187297);

const OKLAB_SRGB_TO_REC2020_R0: vec3<f32> = vec3<f32>(0.6274039, 0.3292830, 0.0433131);
const OKLAB_SRGB_TO_REC2020_R1: vec3<f32> = vec3<f32>(0.0690973, 0.9195404, 0.0113623);
const OKLAB_SRGB_TO_REC2020_R2: vec3<f32> = vec3<f32>(0.0163914, 0.0880133, 0.8955953);

fn srgb_channel_to_linear_oklab(c: f32) -> f32 {
    return iec_eotf_channel(c);
}

fn linear_channel_to_srgb_oklab(c: f32) -> f32 {
    return iec_oetf_channel(c);
}

fn linear_srgb_to_oklab(lin_srgb: vec3<f32>) -> vec3<f32> {
    let l = max(0.4122214708 * lin_srgb.r + 0.5363325363 * lin_srgb.g + 0.0514459929 * lin_srgb.b, 0.0);
    let m = max(0.2119034982 * lin_srgb.r + 0.6806995451 * lin_srgb.g + 0.1073969566 * lin_srgb.b, 0.0);
    let s = max(0.0883024619 * lin_srgb.r + 0.2817188376 * lin_srgb.g + 0.6299787005 * lin_srgb.b, 0.0);

    let l_ = pow(l, OKLAB_CBRT_EXP);
    let m_ = pow(m, OKLAB_CBRT_EXP);
    let s_ = pow(s, OKLAB_CBRT_EXP);

    return vec3<f32>(
        0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_,
        1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_,
        0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_
    );
}

fn srgb_to_oklab(rgb: vec3<f32>) -> vec3<f32> {
    let r = srgb_channel_to_linear_oklab(clamp(rgb.r, 0.0, 1.0));
    let g = srgb_channel_to_linear_oklab(clamp(rgb.g, 0.0, 1.0));
    let b = srgb_channel_to_linear_oklab(clamp(rgb.b, 0.0, 1.0));
    return linear_srgb_to_oklab(vec3<f32>(r, g, b));
}

fn oklab_to_linear_srgb_raw(lab: vec3<f32>) -> vec3<f32> {
    let l_ = lab.x + 0.3963377774 * lab.y + 0.2158037573 * lab.z;
    let m_ = lab.x - 0.1055613458 * lab.y - 0.0638541728 * lab.z;
    let s_ = lab.x - 0.0894841775 * lab.y - 1.2914855480 * lab.z;

    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;

    return vec3<f32>(
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s
    );
}

fn oklab_to_linear_target_raw(lab: vec3<f32>, output_color_space: f32) -> vec3<f32> {
    let lin_srgb = oklab_to_linear_srgb_raw(lab);
    if (output_color_space >= 0.5) {
        return vec3<f32>(
            dot(OKLAB_SRGB_TO_P3_R0, lin_srgb),
            dot(OKLAB_SRGB_TO_P3_R1, lin_srgb),
            dot(OKLAB_SRGB_TO_P3_R2, lin_srgb)
        );
    }
    return lin_srgb;
}

fn project_oklab_to_linear_target(lab_in: vec3<f32>, output_color_space: f32) -> vec3<f32> {
    let l_clamped = clamp(lab_in.x, 0.0, 1.0);
    if (l_clamped <= 1e-5) {
        return vec3<f32>(0.0);
    }
    if (l_clamped >= 0.99999) {
        return vec3<f32>(1.0);
    }
    let a = lab_in.y;
    let b = lab_in.z;
    let gray = clamp(l_clamped * l_clamped * l_clamped, 0.0, 1.0);
    let chroma = length(vec2<f32>(a, b));
    let min_floor = min(GAMUT_OUT_MIN_LIN, gray * 0.5) - GAMUT_IN_BOUNDS_TOL;
    let max_ceil = max(1.0 - GAMUT_OUT_CHROMA_SOFT_PAD * smoothstep(0.015, 0.08, chroma), gray) + GAMUT_IN_BOUNDS_TOL;
    let lin0 = oklab_to_linear_target_raw(vec3<f32>(l_clamped, a, b), output_color_space);
    let min_ch0 = min(min(lin0.r, lin0.g), lin0.b);
    let max_ch0 = max(max(lin0.r, lin0.g), lin0.b);
    if (min_ch0 >= min_floor && max_ch0 <= max_ceil) {
        return clamp(lin0, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    var lo = 0.0;
    var hi = 1.0;
    var best = oklab_to_linear_target_raw(vec3<f32>(l_clamped, 0.0, 0.0), output_color_space);
    for (var iter: u32 = 0u; iter < GAMUT_RAY_BISECT_ITERS; iter += 1u) {
        let mid = 0.5 * (lo + hi);
        let cand = oklab_to_linear_target_raw(vec3<f32>(l_clamped, mid * a, mid * b), output_color_space);
        let min_ch = min(min(cand.r, cand.g), cand.b);
        let max_ch = max(max(cand.r, cand.g), cand.b);
        if (min_ch >= min_floor && max_ch <= max_ceil) {
            lo = mid;
            best = cand;
        } else {
            hi = mid;
        }
    }
    return clamp(best, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn linear_vec_to_srgb_oklab(lin: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        linear_channel_to_srgb_oklab(lin.r),
        linear_channel_to_srgb_oklab(lin.g),
        linear_channel_to_srgb_oklab(lin.b)
    );
}

fn gamut_safe_oklab_to_output_rgb(lab_in: vec3<f32>, output_color_space: f32) -> vec3<f32> {
    return linear_vec_to_srgb_oklab(project_oklab_to_linear_target(lab_in, output_color_space));
}

fn gamut_safe_oklab_to_srgb(lab_in: vec3<f32>) -> vec3<f32> {
    return gamut_safe_oklab_to_output_rgb(lab_in, 0.0);
}
