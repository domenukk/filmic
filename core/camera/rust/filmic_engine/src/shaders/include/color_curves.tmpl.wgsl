/*! ---
name: color_curves
description: "Baked 512xvec4 Fritsch-Carlson PCHIP tone curves, OKLab C/Y & C/C chroma curves, and 3x3 L-guided OKLab (a, b) pre-smoothing filter (S79.5b-1)"
--- */

const COLOR_CURVES_TONE_ACTIVE_BIT: u32 = 2u;
const COLOR_CURVES_CHROMA_ACTIVE_BIT: u32 = 4u;
const GUIDED_OKLAB_SMOOTH_SHIFT: u32 = 3u;
const GUIDED_OKLAB_SMOOTH_MASK: u32 = 0x1Fu;
const GUIDED_OKLAB_SMOOTH_MAX_Q: u32 = 20u;
const GUIDED_OKLAB_SMOOTH_INV_STEPS: f32 = 1.0 / 20.0;
const GUIDED_OKLAB_ACTIVE_EPS: f32 = 1.0e-4;
const GUIDED_OKLAB_EPS_VAR: f32 = 1.0e-4;
const GUIDED_OKLAB_INV_NINE: f32 = 1.0 / 9.0;

const COLOR_CURVES_LUT_SIZE_U: u32 = 256u;
const COLOR_CURVES_LUT_MAX_IDX_U: u32 = 255u;
const COLOR_CURVES_LUT_MAX_IDX_F: f32 = 255.0;
const COLOR_CURVES_CHROMA_OFFSET_U: u32 = 256u;
const PACKED_COLOR_CURVES_LUT_LEN_U: u32 = 512u;
const CHROMA_BY_CHROMA_MAX_C_WGSL: f32 = 0.40;
const CHROMA_CURVE_SCALE_MAX: f32 = 4.0;
const COLOR_CURVES_F32_EXP_MASK_U: u32 = 0x7F800000u;

fn sanitize_finite_curve_f32(v: f32) -> f32 {
    if ((bitcast<u32>(v) & COLOR_CURVES_F32_EXP_MASK_U) == COLOR_CURVES_F32_EXP_MASK_U) {
        return 0.0;
    }
    return v;
}

fn fs_has_tone_curves_lut() -> bool {
    return (film_sim.neg_enabled & COLOR_CURVES_TONE_ACTIVE_BIT) != 0u;
}

fn fs_has_chroma_curves_lut() -> bool {
    return (film_sim.neg_enabled & COLOR_CURVES_CHROMA_ACTIVE_BIT) != 0u;
}

fn fs_guided_oklab_chroma_smooth() -> f32 {
    let q = min((film_sim.neg_enabled >> GUIDED_OKLAB_SMOOTH_SHIFT) & GUIDED_OKLAB_SMOOTH_MASK, GUIDED_OKLAB_SMOOTH_MAX_Q);
    return f32(q) * GUIDED_OKLAB_SMOOTH_INV_STEPS;
}

fn has_active_chroma_curves_in_shader() -> bool {
    return fs_has_chroma_curves_lut() && has_valid_color_curves_tail(color_curves_lut_base_offset());
}

fn needs_guided_oklab_chroma_smooth() -> bool {
    return fs_guided_oklab_chroma_smooth() > GUIDED_OKLAB_ACTIVE_EPS
        && (has_any_hsl_adjustment() || has_active_chroma_curves_in_shader());
}

fn sample_color_curves_lut_ch(base_offset: u32, x_unit: f32, ch: u32) -> f32 {
    let safe_x = sanitize_finite_curve_f32(x_unit);
    let u = clamp(safe_x, 0.0, 1.0) * COLOR_CURVES_LUT_MAX_IDX_F;
    let idx0 = min(u32(floor(u)), COLOR_CURVES_LUT_MAX_IDX_U);
    let idx1 = min(idx0 + 1u, COLOR_CURVES_LUT_MAX_IDX_U);
    let frac = u - f32(idx0);
    let p0 = load_color_curves_entry(base_offset + idx0);
    let p1 = load_color_curves_entry(base_offset + idx1);
    if (ch == 0u) {
        return mix(p0.r, p1.r, frac);
    } else if (ch == 1u) {
        return mix(p0.g, p1.g, frac);
    } else if (ch == 2u) {
        return mix(p0.b, p1.b, frac);
    }
    return mix(p0.a, p1.a, frac);
}

fn apply_freeform_tone_curves(color: vec3<f32>) -> vec3<f32> {
    if (!fs_has_tone_curves_lut()) {
        return color;
    }
    let base = color_curves_lut_base_offset();
    if (!has_valid_color_curves_tail(base)) {
        return color;
    }
    let mr = sample_color_curves_lut_ch(base, color.r, 0u);
    let mg = sample_color_curves_lut_ch(base, color.g, 0u);
    let mb = sample_color_curves_lut_ch(base, color.b, 0u);
    return vec3<f32>(
        sample_color_curves_lut_ch(base, mr, 1u),
        sample_color_curves_lut_ch(base, mg, 2u),
        sample_color_curves_lut_ch(base, mb, 3u),
    );
}

fn sample_curves_lut_c_by_y(oklab_l: f32) -> f32 {
    let base = color_curves_lut_base_offset();
    if (!has_valid_color_curves_tail(base)) {
        return 1.0;
    }
    return sample_color_curves_lut_ch(base + COLOR_CURVES_CHROMA_OFFSET_U, oklab_l, 0u);
}

fn sample_curves_lut_c_by_c(oklab_c: f32) -> f32 {
    let base = color_curves_lut_base_offset();
    if (!has_valid_color_curves_tail(base)) {
        return 1.0;
    }
    return sample_color_curves_lut_ch(
        base + COLOR_CURVES_CHROMA_OFFSET_U,
        oklab_c / CHROMA_BY_CHROMA_MAX_C_WGSL,
        1u,
    );
}

fn guided_tile_sample_to_oklab(
    raw_rgb: vec3<f32>,
    uv: vec2<f32>,
    aspect_ratio: f32,
    is_raw_mode: i32,
) -> vec3<f32> {
    let mapped = apply_linear_and_matrix(raw_rgb, is_raw_mode, active_log_mode());
    var unused_skin = vec3<f32>(0.0);
    let graded = apply_pre_oklab_tone_and_darkroom_tail(
        mapped,
        uv,
        aspect_ratio,
        is_raw_mode,
        &unused_skin,
    );
    return working_color_to_oklab(clamp(graded, vec3<f32>(0.0), vec3<f32>(1.0)));
}

// Clean-room He-Sun-Tang (2013) 3x3 L-guided OKLab (a, b) local linear model evaluated at the
// center pixel's graded OKLab L (`center_luma`), computed directly from the pre-spatial
// workgroup `shared_pixels` tile in zero extra GPU passes.
fn compute_guided_oklab_ab_3x3(
    coords: vec2<i32>,
    aspect_ratio: f32,
    is_raw_mode: i32,
    center_luma: f32,
) -> vec2<f32> {
    let lx = (coords.x % i32(WG_WIDTH)) + SHARED_APRON;
    let ly = (coords.y % i32(WG_HEIGHT)) + SHARED_APRON;
    let out_dims = get_output_dims();
    let max_out = max(out_dims - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let full_dims = get_full_frame_dims();

    var sum_l: f32 = 0.0;
    var sum_a: f32 = 0.0;
    var sum_b: f32 = 0.0;
    var sum_ll: f32 = 0.0;
    var sum_la: f32 = 0.0;
    var sum_lb: f32 = 0.0;

    for (var dy: i32 = -1; dy <= 1; dy += 1) {
        for (var dx: i32 = -1; dx <= 1; dx += 1) {
            let n_out = clamp(coords + vec2<i32>(dx, dy), vec2<i32>(0, 0), max_out);
            let n_uv = (vec2<f32>(get_global_coords(n_out)) + vec2<f32>(0.5)) / full_dims;
            let raw_lab = guided_tile_sample_to_oklab(
                shared_pixels[ly + dy][lx + dx].rgb,
                n_uv,
                aspect_ratio,
                is_raw_mode,
            );
            let n_l = sanitize_finite_curve_f32(raw_lab.x);
            let n_a = sanitize_finite_curve_f32(raw_lab.y);
            let n_b = sanitize_finite_curve_f32(raw_lab.z);
            sum_l += n_l;
            sum_a += n_a;
            sum_b += n_b;
            sum_ll += n_l * n_l;
            sum_la += n_l * n_a;
            sum_lb += n_l * n_b;
        }
    }

    let mean_l = sum_l * GUIDED_OKLAB_INV_NINE;
    let mean_a = sum_a * GUIDED_OKLAB_INV_NINE;
    let mean_b = sum_b * GUIDED_OKLAB_INV_NINE;
    let var_l = max(sum_ll * GUIDED_OKLAB_INV_NINE - mean_l * mean_l, 0.0);
    let cov_la = sum_la * GUIDED_OKLAB_INV_NINE - mean_l * mean_a;
    let cov_lb = sum_lb * GUIDED_OKLAB_INV_NINE - mean_l * mean_b;
    let inv_denom = 1.0 / (var_l + GUIDED_OKLAB_EPS_VAR);
    let slope_a = cov_la * inv_denom;
    let slope_b = cov_lb * inv_denom;
    var safe_l = center_luma;
    if ((bitcast<u32>(center_luma) & COLOR_CURVES_F32_EXP_MASK_U) == COLOR_CURVES_F32_EXP_MASK_U) {
        safe_l = mean_l;
    }
    let dl = safe_l - mean_l;
    return vec2<f32>(mean_a + slope_a * dl, mean_b + slope_b * dl);
}
