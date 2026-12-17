/*! ---
name: optical_flares
description: "Lateral chromatic aberration, Cauchy spectral dispersion, anamorphic streak flare, iris ghosts, and polygonal aperture starburst"
--- */

const CA_SHIFT_SCALE: f32 = 0.01;

fn apply_chromatic_aberration_correction(distorted_uv: vec2<f32>, color: vec3<f32>) -> vec3<f32> {
    let ca_amount = pc_chromatic_aberration_amount();
    if (ca_amount <= 0.0) {
        return color;
    }
    let center = vec2<f32>(0.5, 0.5);
    let offset = distorted_uv - center;
    let dist = length(offset);

    let shift = ca_amount * dist * CA_SHIFT_SCALE;
    let uv_r = distorted_uv + offset * shift;
    let uv_b = distorted_uv - offset * shift;

    let r = get_pixel_color_bilinear(uv_r).r;
    let b = get_pixel_color_bilinear(uv_b).b;

    return vec3<f32>(r, color.g, b);
}

// --- Lens Flare, Anamorphic Streak & Spectral Optics ---
const CAUCHY_DISPERSION_SCALE: f32 = 0.025;
const ANAMORPHIC_LUMA_THRESH: f32 = 0.65;
const ANAMORPHIC_GAIN: f32 = 1.50;
const GHOST_LUMA_THRESH: f32 = 0.70;
const GHOST_GAIN_SCALE: f32 = 1.80;
const GHOST_OFFSET_0: f32 = -0.80;
const GHOST_OFFSET_1: f32 = -0.40;
const GHOST_OFFSET_2: f32 = 0.30;
const GHOST_OFFSET_3: f32 = 0.70;
const GHOST_OFFSET_4: f32 = 1.20;
const GHOST_WEIGHT_0: f32 = 0.18;
const GHOST_WEIGHT_1: f32 = 0.24;
const GHOST_WEIGHT_2: f32 = 0.12;
const GHOST_WEIGHT_3: f32 = 0.28;
const GHOST_WEIGHT_4: f32 = 0.15;

const STARBURST_LUMA_THRESH: f32 = 0.75;
const STARBURST_REACH: f32 = 0.040;
const STARBURST_STEP_1: f32 = 0.33;
const STARBURST_STEP_2: f32 = 0.66;
const STARBURST_STEP_3: f32 = 1.00;
const STARBURST_WEIGHT_1: f32 = 0.50;
const STARBURST_WEIGHT_2: f32 = 0.30;
const STARBURST_WEIGHT_3: f32 = 0.20;
const STARBURST_BASE_GAIN: f32 = 0.85;
const STARBURST_GREEN_SCALE: f32 = 0.95;
const STARBURST_BLUE_SCALE: f32 = 0.85;

const COATING_TINT_VINTAGE_AMBER: vec3<f32> = vec3<f32>(1.00, 0.68, 0.22);
const COATING_TINT_MAGENTA_PRISM: vec3<f32> = vec3<f32>(0.95, 0.25, 0.85);
const COATING_TINT_NEUTRAL_SILVER: vec3<f32> = vec3<f32>(0.90, 0.92, 0.95);
const COATING_TINT_COOKE_CYAN: vec3<f32> = vec3<f32>(0.25, 0.65, 1.00);
const GHOST_TINT_DEFAULT: vec3<f32> = vec3<f32>(0.45, 0.75, 1.00);

const CAUCHY_SHIFT_R: f32 = -1.000;
const CAUCHY_SHIFT_A: f32 = -0.450;
const CAUCHY_SHIFT_C: f32 = 0.650;
const CAUCHY_SHIFT_B: f32 = 1.738;
const CAUCHY_BLEND_R0: f32 = 0.70;
const CAUCHY_BLEND_R1: f32 = 0.30;
const CAUCHY_BLEND_G0: f32 = 0.35;
const CAUCHY_BLEND_G1: f32 = 0.50;
const CAUCHY_BLEND_G2: f32 = 0.15;
const CAUCHY_BLEND_B0: f32 = 0.30;
const CAUCHY_BLEND_B1: f32 = 0.70;

const STREAK_OFFSET_0: vec2<f32> = vec2<f32>(0.008, 0.0);
const STREAK_OFFSET_1: vec2<f32> = vec2<f32>(0.022, 0.0);
const STREAK_OFFSET_2: vec2<f32> = vec2<f32>(0.055, 0.0);
const STREAK_OFFSET_3: vec2<f32> = vec2<f32>(0.120, 0.0);
const STREAK_WEIGHT_0: f32 = 0.38;
const STREAK_WEIGHT_1: f32 = 0.28;
const STREAK_WEIGHT_2: f32 = 0.20;
const STREAK_WEIGHT_3: f32 = 0.14;
const STREAK_WEIGHT_BLUR: f32 = 0.25;

fn get_coating_tint(tint_idx: i32) -> vec3<f32> {
    if (tint_idx == 1) {
        return COATING_TINT_VINTAGE_AMBER;
    } else if (tint_idx == 2) {
        return COATING_TINT_MAGENTA_PRISM;
    } else if (tint_idx == 3) {
        return COATING_TINT_NEUTRAL_SILVER;
    }
    return COATING_TINT_COOKE_CYAN;
}

fn apply_spectral_dispersion(distorted_uv: vec2<f32>, color: vec3<f32>) -> vec3<f32> {
    let dispersion = pc_spectral_dispersion();
    if (dispersion <= 0.0) {
        return color;
    }
    let offset = distorted_uv - vec2<f32>(0.5, 0.5);
    let dist_sq = dot(offset, offset);
    let shift_base = dispersion * CAUCHY_DISPERSION_SCALE * dist_sq;

    let uv_r = distorted_uv + offset * (shift_base * CAUCHY_SHIFT_R);
    let uv_a = distorted_uv + offset * (shift_base * CAUCHY_SHIFT_A);
    let uv_c = distorted_uv + offset * (shift_base * CAUCHY_SHIFT_C);
    let uv_b = distorted_uv + offset * (shift_base * CAUCHY_SHIFT_B);

    let sample_r = get_pixel_color_bilinear(uv_r);
    let sample_a = get_pixel_color_bilinear(uv_a);
    let sample_g = color;
    let sample_c = get_pixel_color_bilinear(uv_c);
    let sample_b = get_pixel_color_bilinear(uv_b);

    let r_out = sample_r.r * CAUCHY_BLEND_R0 + sample_a.r * CAUCHY_BLEND_R1;
    let g_out = sample_a.g * CAUCHY_BLEND_G0 + sample_g.g * CAUCHY_BLEND_G1 + sample_c.g * CAUCHY_BLEND_G2;
    let b_out = sample_c.b * CAUCHY_BLEND_B0 + sample_b.b * CAUCHY_BLEND_B1;

    return vec3<f32>(r_out, g_out, b_out);
}

fn apply_anamorphic_streak(coords: vec2<i32>, color: vec3<f32>) -> vec3<f32> {
    let streak_amount = pc_flare_anamorphic_streak();
    if (streak_amount <= 0.0) {
        return color;
    }
    let blurred_color = get_blurred_pixel_color(coords);
    let b_luma = get_luma(blurred_color);
    let b_excess = max(b_luma - ANAMORPHIC_LUMA_THRESH, 0.0);

    let full_dims = get_full_frame_dims();
    let uv = (vec2<f32>(get_global_coords(coords)) + vec2<f32>(0.5)) / full_dims;

    let l0_pos = get_pixel_color_bilinear(uv + STREAK_OFFSET_0);
    let l0_neg = get_pixel_color_bilinear(uv - STREAK_OFFSET_0);
    let l1_pos = get_pixel_color_bilinear(uv + STREAK_OFFSET_1);
    let l1_neg = get_pixel_color_bilinear(uv - STREAK_OFFSET_1);
    let l2_pos = get_pixel_color_bilinear(uv + STREAK_OFFSET_2);
    let l2_neg = get_pixel_color_bilinear(uv - STREAK_OFFSET_2);
    let l3_pos = get_pixel_color_bilinear(uv + STREAK_OFFSET_3);
    let l3_neg = get_pixel_color_bilinear(uv - STREAK_OFFSET_3);

    let e0 = (max(get_luma(l0_pos) - ANAMORPHIC_LUMA_THRESH, 0.0) + max(get_luma(l0_neg) - ANAMORPHIC_LUMA_THRESH, 0.0)) * 0.5;
    let e1 = (max(get_luma(l1_pos) - ANAMORPHIC_LUMA_THRESH, 0.0) + max(get_luma(l1_neg) - ANAMORPHIC_LUMA_THRESH, 0.0)) * 0.5;
    let e2 = (max(get_luma(l2_pos) - ANAMORPHIC_LUMA_THRESH, 0.0) + max(get_luma(l2_neg) - ANAMORPHIC_LUMA_THRESH, 0.0)) * 0.5;
    let e3 = (max(get_luma(l3_pos) - ANAMORPHIC_LUMA_THRESH, 0.0) + max(get_luma(l3_neg) - ANAMORPHIC_LUMA_THRESH, 0.0)) * 0.5;

    let streak_energy = e0 * STREAK_WEIGHT_0 + e1 * STREAK_WEIGHT_1 + e2 * STREAK_WEIGHT_2 + e3 * STREAK_WEIGHT_3 + b_excess * STREAK_WEIGHT_BLUR;
    if (streak_energy > 0.0) {
        let tint = get_coating_tint(pc_flare_streak_tint());
        let flare = streak_energy * streak_amount * ANAMORPHIC_GAIN * tint;
        return color + flare;
    }
    return color;
}

fn compute_iris_ghosts(offset: vec2<f32>, ghosts: f32) -> vec3<f32> {
    let ghost_tint = GHOST_TINT_DEFAULT;
    let g0 = get_pixel_color_bilinear(vec2<f32>(0.5, 0.5) - offset * GHOST_OFFSET_0);
    let g1 = get_pixel_color_bilinear(vec2<f32>(0.5, 0.5) - offset * GHOST_OFFSET_1);
    let g2 = get_pixel_color_bilinear(vec2<f32>(0.5, 0.5) - offset * GHOST_OFFSET_2);
    let g3 = get_pixel_color_bilinear(vec2<f32>(0.5, 0.5) - offset * GHOST_OFFSET_3);
    let g4 = get_pixel_color_bilinear(vec2<f32>(0.5, 0.5) - offset * GHOST_OFFSET_4);

    let e0 = max(get_luma(g0) - GHOST_LUMA_THRESH, 0.0) * GHOST_WEIGHT_0;
    let e1 = max(get_luma(g1) - GHOST_LUMA_THRESH, 0.0) * GHOST_WEIGHT_1;
    let e2 = max(get_luma(g2) - GHOST_LUMA_THRESH, 0.0) * GHOST_WEIGHT_2;
    let e3 = max(get_luma(g3) - GHOST_LUMA_THRESH, 0.0) * GHOST_WEIGHT_3;
    let e4 = max(get_luma(g4) - GHOST_LUMA_THRESH, 0.0) * GHOST_WEIGHT_4;

    let total_ghost = (e0 + e1 + e2 + e3 + e4) * ghosts * GHOST_GAIN_SCALE;
    return total_ghost * ghost_tint;
}

fn compute_aperture_starburst(uv: vec2<f32>, blades: i32) -> vec3<f32> {
    var ray_count = 0u;
    if (blades == 5) { ray_count = 10u; }
    else if (blades == 6) { ray_count = 6u; }
    else if (blades == 7) { ray_count = 14u; }
    else if (blades == 8) { ray_count = 8u; }
    else if (blades == 9) { ray_count = 18u; }

    if (ray_count == 0u) {
        return vec3<f32>(0.0);
    }

    let angle_step = PI / f32(ray_count);
    var starburst_energy = 0.0;

    for (var r: u32 = 0u; r < ray_count; r += 1u) {
        let angle = f32(r) * angle_step;
        let dir = vec2<f32>(cos(angle), sin(angle)) * STARBURST_REACH;

        let s1_fwd = get_pixel_color_bilinear(uv + dir * STARBURST_STEP_1);
        let s1_bwd = get_pixel_color_bilinear(uv - dir * STARBURST_STEP_1);
        let s2_fwd = get_pixel_color_bilinear(uv + dir * STARBURST_STEP_2);
        let s2_bwd = get_pixel_color_bilinear(uv - dir * STARBURST_STEP_2);
        let s3_fwd = get_pixel_color_bilinear(uv + dir * STARBURST_STEP_3);
        let s3_bwd = get_pixel_color_bilinear(uv - dir * STARBURST_STEP_3);

        let e1 = (max(get_luma(s1_fwd) - STARBURST_LUMA_THRESH, 0.0) + max(get_luma(s1_bwd) - STARBURST_LUMA_THRESH, 0.0)) * STARBURST_WEIGHT_1;
        let e2 = (max(get_luma(s2_fwd) - STARBURST_LUMA_THRESH, 0.0) + max(get_luma(s2_bwd) - STARBURST_LUMA_THRESH, 0.0)) * STARBURST_WEIGHT_2;
        let e3 = (max(get_luma(s3_fwd) - STARBURST_LUMA_THRESH, 0.0) + max(get_luma(s3_bwd) - STARBURST_LUMA_THRESH, 0.0)) * STARBURST_WEIGHT_3;

        starburst_energy += (e1 + e2 + e3);
    }

    let gain = STARBURST_BASE_GAIN / sqrt(f32(ray_count));
    return vec3<f32>(starburst_energy * gain, starburst_energy * gain * STARBURST_GREEN_SCALE, starburst_energy * gain * STARBURST_BLUE_SCALE);
}

fn apply_iris_ghosts_and_starburst(coords: vec2<i32>, color: vec3<f32>) -> vec3<f32> {
    let blades = pc_aperture_blades();
    let ghosts = pc_flare_ghost_intensity();
    if (ghosts <= 0.0 && blades == 0) {
        return color;
    }

    let full_dims = get_full_frame_dims();
    let uv = (vec2<f32>(get_global_coords(coords)) + vec2<f32>(0.5)) / full_dims;
    let offset = uv - vec2<f32>(0.5, 0.5);
    var flare_add = vec3<f32>(0.0);

    if (ghosts > 0.0) {
        flare_add += compute_iris_ghosts(offset, ghosts);
    }

    if (blades > 0) {
        flare_add += compute_aperture_starburst(uv, blades);
    }

    return color + flare_add;
}
