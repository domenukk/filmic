/*! ---
name: darkroom_chemistry
description: "Sabattier solarization, ENR bleach bypass silver retention, infrared/Aerochrome false-color, Kodak DIR coupler interlayer edge inhibition, and Beer-Lambert Negadoctor negative-scan inversion"
--- */

// === Sabattier Solarization (Mackie Line Tone Reversal) ===
const SOLARIZATION_DRAMATIC_BOOST: f32 = 1.5;
const SABATTIER_MIN_THRESHOLD: f32 = 0.1;
const SABATTIER_MAX_THRESHOLD: f32 = 0.9;

fn apply_sabattier_scalar(v: f32, intensity: f32, threshold: f32) -> f32 {
    if (intensity <= 1e-4) {
        return clamp(v, 0.0, 1.0);
    }
    let x = clamp(v, 0.0, 1.0);
    let t = clamp(threshold, SABATTIER_MIN_THRESHOLD, SABATTIER_MAX_THRESHOLD);
    var reversed = x;
    if (x >= t) {
        let span = max(1.0 - t, SABATTIER_SPAN_MIN);
        let norm = (x - t) / span;
        reversed = t * (1.0 - norm * norm);
    }
    return clamp(mix(x, reversed, intensity), 0.0, 1.0);
}

fn apply_sabattier_solarization(color: vec3<f32>, mode: i32, intensity: f32, threshold: f32) -> vec3<f32> {
    if (mode == 0 || intensity <= 1e-4) {
        return color;
    }
    var eff_intensity = intensity;
    if (mode == 2) {
        eff_intensity = clamp(intensity * SOLARIZATION_DRAMATIC_BOOST, 0.0, 1.0);
    }
    return vec3<f32>(
        apply_sabattier_scalar(color.r, eff_intensity, threshold),
        apply_sabattier_scalar(color.g, eff_intensity, threshold),
        apply_sabattier_scalar(color.b, eff_intensity, threshold)
    );
}

// === Bleach Bypass (ENR Silver Retention Emulsion) ===
const BLEACH_BYPASS_BETA_SUBTLE: f32 = 0.25;
const BLEACH_BYPASS_BETA_MODERATE: f32 = 0.50;
const BLEACH_BYPASS_BETA_FULL: f32 = 1.00;
const BLEACH_BYPASS_DESAT_FACTOR: f32 = 0.45;
const BLEACH_BYPASS_OVERLAY_PIVOT: f32 = 0.50;
const BLEACH_BYPASS_OVERLAY_SCALE: f32 = 2.0;
const BLEACH_BYPASS_HIGHLIGHT_ROLLOFF_START: f32 = 0.70;
const BLEACH_BYPASS_HIGHLIGHT_COMPRESS_SCALE: f32 = 0.15;
const BLEACH_BYPASS_GRAIN_BOOST_SCALE: f32 = 0.65;
const BLEACH_BYPASS_ROUGHNESS_BOOST_SCALE: f32 = 0.35;
const BLEACH_BYPASS_GRAIN_MONO_COUPLING: f32 = 0.75;

fn overlay_scalar(c: f32, l: f32) -> f32 {
    if (l < BLEACH_BYPASS_OVERLAY_PIVOT) {
        return BLEACH_BYPASS_OVERLAY_SCALE * c * l;
    } else {
        return 1.0 - BLEACH_BYPASS_OVERLAY_SCALE * (1.0 - c) * (1.0 - l);
    }
}

fn apply_bleach_bypass(color: vec3<f32>, mode: i32, intensity: f32) -> vec3<f32> {
    if (mode == 0 || intensity <= 1e-4) {
        return color;
    }
    var base_beta = BLEACH_BYPASS_BETA_MODERATE;
    if (mode == 1) { base_beta = BLEACH_BYPASS_BETA_SUBTLE; }
    else if (mode == 2) { base_beta = BLEACH_BYPASS_BETA_MODERATE; }
    else if (mode == 3) { base_beta = BLEACH_BYPASS_BETA_FULL; }
    let beta = clamp(base_beta * intensity, 0.0, 1.0);
    if (beta <= 1e-4) {
        return color;
    }

    let c = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    let luma = dot(c, vec3<f32>(LUMA_R, LUMA_G, LUMA_B));

    let ov = vec3<f32>(
        overlay_scalar(c.r, luma),
        overlay_scalar(c.g, luma),
        overlay_scalar(c.b, luma)
    );
    let mix_ov = mix(c, ov, beta);

    let desat = 1.0 - BLEACH_BYPASS_DESAT_FACTOR * beta;
    let luma_v = vec3<f32>(luma);
    let desat_c = luma_v + (mix_ov - luma_v) * desat;

    let roll = smoothstep(vec3<f32>(BLEACH_BYPASS_HIGHLIGHT_ROLLOFF_START), vec3<f32>(1.0), desat_c);
    let out_c = desat_c * (vec3<f32>(1.0) - roll * (BLEACH_BYPASS_HIGHLIGHT_COMPRESS_SCALE * beta));

    return clamp(out_c, vec3<f32>(0.0), vec3<f32>(1.0));
}

// === Infrared & Aerochrome False-Color Emulsion ===
const NIR_WEIGHT_R: f32 = 0.40;
const NIR_WEIGHT_G: f32 = 1.40;
const NIR_WEIGHT_B: f32 = -0.80;

const AERO_R_NIR: f32 = 0.85;
const AERO_R_VIS: f32 = 0.15;
const AERO_G_R: f32 = 0.70;
const AERO_G_G: f32 = 0.30;
const AERO_B_G: f32 = 0.25;
const AERO_B_B: f32 = 0.35;

const WOOD_W_R: f32 = 0.35;
const WOOD_W_G: f32 = 1.35;
const WOOD_W_B: f32 = -0.70;
const WOOD_GAMMA: f32 = 1.35;

const SUPER_R_NIR: f32 = 0.90;
const SUPER_R_VIS: f32 = 0.25;
const SUPER_R_B_ATTEN: f32 = 0.15;
const SUPER_G_NIR: f32 = 0.60;
const SUPER_G_VIS: f32 = 0.40;
const SUPER_B_GAIN: f32 = 1.10;
const SUPER_B_LEAK: f32 = 0.10;

fn estimate_nir_reflectance_wgsl(c: vec3<f32>) -> f32 {
    return clamp(dot(c, vec3<f32>(NIR_WEIGHT_R, NIR_WEIGHT_G, NIR_WEIGHT_B)), 0.0, 1.0);
}

fn apply_infrared_emulsion(color: vec3<f32>, mode: i32, intensity: f32) -> vec3<f32> {
    if (mode == 0 || intensity <= 1e-4) {
        return color;
    }
    let c = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    let nir = estimate_nir_reflectance_wgsl(c);

    var ir_c = c;
    if (mode == 1) {
        let out_r = clamp(AERO_R_NIR * nir + AERO_R_VIS * c.r, 0.0, 1.0);
        let out_g = clamp(AERO_G_R * c.r + AERO_G_G * c.g, 0.0, 1.0);
        let out_b = clamp(AERO_B_G * c.g + AERO_B_B * c.b, 0.0, 1.0);
        ir_c = vec3<f32>(out_r, out_g, out_b);
    } else if (mode == 2) {
        let l_wood = clamp(dot(c, vec3<f32>(WOOD_W_R, WOOD_W_G, WOOD_W_B)), 0.0, 1.0);
        let val = clamp(pow(max(l_wood, 1e-6), WOOD_GAMMA), 0.0, 1.0);
        ir_c = vec3<f32>(val);
    } else if (mode == 3) {
        let out_r = clamp(SUPER_R_NIR * nir + SUPER_R_VIS * c.r - SUPER_R_B_ATTEN * c.b, 0.0, 1.0);
        let out_g = clamp(SUPER_G_NIR * nir + SUPER_G_VIS * c.g, 0.0, 1.0);
        let out_b = clamp(SUPER_B_GAIN * c.b - SUPER_B_LEAK * c.g, 0.0, 1.0);
        ir_c = vec3<f32>(out_r, out_g, out_b);
    }

    return clamp(mix(c, ir_c, clamp(intensity, 0.0, 1.0)), vec3<f32>(0.0), vec3<f32>(1.0));
}

// === Kodak DIR Coupler Interlayer Edge Inhibition & Beer-Lambert Negadoctor Inversion ===
const CHEM_MIN_TRANSMITTANCE: f32 = 1e-4;
const CHEM_INV_LN_10: f32 = 0.43429448;
const CHEM_LN_10: f32 = 2.30258509;
const DIR_DELTA_EPS: f32 = 1e-7;
const DIR_MAX_DENSITY_DELTA: f32 = 0.35;
const DIR_FULL_DENSITY_COUPLING: f32 = 0.55;
const DIR_MATRIX_ROW_SUM: f32 = 0.15;

const DIR_ROW_0: vec3<f32> = vec3<f32>(0.600, -0.320, -0.130);
const DIR_ROW_1: vec3<f32> = vec3<f32>(-0.225, 0.600, -0.225);
const DIR_ROW_2: vec3<f32> = vec3<f32>(-0.130, -0.320, 0.600);
const DIR_ASYM_ROW_0: vec3<f32> = vec3<f32>(0.620, -0.360, -0.110);
const DIR_ASYM_ROW_1: vec3<f32> = vec3<f32>(-0.190, 0.620, -0.280);
const DIR_ASYM_ROW_2: vec3<f32> = vec3<f32>(-0.100, -0.370, 0.620);
const DIR_HIGH_EXP_QUAD_COEFF: f32 = 0.22;
const DIR_SLIDE_D_MAX: f32 = 2.80;

fn invert_dir_neutral_density_wgsl(y: f32, alpha: f32) -> f32 {
    if (y <= 0.0 || alpha <= DIR_DELTA_EPS) {
        return y;
    }
    let m = DIR_MAX_DENSITY_DELTA;
    let b = m * (1.0 + alpha) - alpha * y;
    let disc = sqrt(max(b * b + 4.0 * alpha * m * y, 0.0));
    if (b >= 0.0) {
        return (2.0 * m * y) / max(b + disc, DIR_DELTA_EPS);
    }
    return (-b + disc) / (2.0 * alpha);
}

fn invert_dir_high_exp_neutral_wgsl(y: f32, alpha: f32) -> f32 {
    if (y <= 0.0 || alpha <= DIR_DELTA_EPS) {
        return y;
    }
    let m = DIR_MAX_DENSITY_DELTA;
    let q = DIR_HIGH_EXP_QUAD_COEFF;
    var d = max(invert_dir_neutral_density_wgsl(y, alpha), 0.0);
    for (var it: u32 = 0u; it < 5u; it = it + 1u) {
        let u = d + q * d * d;
        let au = alpha * u;
        let denom = m + au;
        let fwd = d + (m * au) / denom;
        let df_dd = 1.0 + (alpha * m * m * (1.0 + 2.0 * q * d)) / (denom * denom);
        d = max(d - (fwd - y) / max(df_dd, 1.0), 0.0);
    }
    return d;
}

fn invert_dir_slide_neutral_wgsl(y: f32, alpha: f32) -> f32 {
    if (alpha <= DIR_DELTA_EPS || y >= DIR_SLIDE_D_MAX) {
        return y;
    }
    let w = max(DIR_SLIDE_D_MAX - y, 0.0);
    let c = invert_dir_neutral_density_wgsl(w, alpha);
    return max(DIR_SLIDE_D_MAX - c, 0.0);
}

fn apply_dir_coupler_density_mode(
    rgb: vec3<f32>,
    blurred_rgb: vec3<f32>,
    strength: f32,
    mode_code: u32
) -> vec3<f32> {
    let s = clamp(strength, 0.0, 2.0);
    if (s <= 1e-6) {
        return rgb;
    }
    let d_cur = -log(max(rgb, vec3<f32>(CHEM_MIN_TRANSMITTANCE))) * CHEM_INV_LN_10;
    let d_bar = -log(max(blurred_rgb, vec3<f32>(CHEM_MIN_TRANSMITTANCE))) * CHEM_INV_LN_10;
    if (mode_code == 0u) {
        let diff = d_cur - d_bar;
        if (abs(diff.x) <= DIR_DELTA_EPS && abs(diff.y) <= DIR_DELTA_EPS && abs(diff.z) <= DIR_DELTA_EPS) {
            return rgb;
        }
        let raw_delta = s * vec3<f32>(
            dot(DIR_ROW_0, diff),
            dot(DIR_ROW_1, diff),
            dot(DIR_ROW_2, diff)
        );
        let eff_delta = (DIR_MAX_DENSITY_DELTA * raw_delta)
            / (vec3<f32>(DIR_MAX_DENSITY_DELTA) + abs(raw_delta));
        return max(max(rgb, vec3<f32>(0.0)) * exp(-CHEM_LN_10 * eff_delta), vec3<f32>(0.0));
    }
    let alpha = s * DIR_FULL_DENSITY_COUPLING * DIR_MATRIX_ROW_SUM;
    let d_pos = max(d_bar, vec3<f32>(0.0));
    if (mode_code == 1u) {
        let drive = (d_cur - d_bar) + DIR_FULL_DENSITY_COUPLING * d_pos;
        let raw_full = s * vec3<f32>(
            dot(DIR_ROW_0, drive),
            dot(DIR_ROW_1, drive),
            dot(DIR_ROW_2, drive)
        );
        let eff_full = (DIR_MAX_DENSITY_DELTA * raw_full)
            / (vec3<f32>(DIR_MAX_DENSITY_DELTA) + abs(raw_full));
        let d_shifted = d_cur + eff_full;
        let d_warped = vec3<f32>(
            invert_dir_neutral_density_wgsl(d_shifted.x, alpha),
            invert_dir_neutral_density_wgsl(d_shifted.y, alpha),
            invert_dir_neutral_density_wgsl(d_shifted.z, alpha)
        );
        return max(max(rgb, vec3<f32>(0.0)) * exp(-CHEM_LN_10 * (d_warped - d_cur)), vec3<f32>(0.0));
    }
    if (mode_code == 2u) {
        let drive = (d_cur - d_bar) + DIR_FULL_DENSITY_COUPLING * (d_pos + DIR_HIGH_EXP_QUAD_COEFF * d_pos * d_pos);
        let raw_asym = s * vec3<f32>(
            dot(DIR_ASYM_ROW_0, drive),
            dot(DIR_ASYM_ROW_1, drive),
            dot(DIR_ASYM_ROW_2, drive)
        );
        let eff_asym = (DIR_MAX_DENSITY_DELTA * raw_asym)
            / (vec3<f32>(DIR_MAX_DENSITY_DELTA) + abs(raw_asym));
        let d_shifted = d_cur + eff_asym;
        let d_warped = vec3<f32>(
            invert_dir_high_exp_neutral_wgsl(d_shifted.x, alpha),
            invert_dir_high_exp_neutral_wgsl(d_shifted.y, alpha),
            invert_dir_high_exp_neutral_wgsl(d_shifted.z, alpha)
        );
        return max(max(rgb, vec3<f32>(0.0)) * exp(-CHEM_LN_10 * (d_warped - d_cur)), vec3<f32>(0.0));
    }
    let d_comp = max(vec3<f32>(DIR_SLIDE_D_MAX) - d_pos, vec3<f32>(0.0));
    let drive_slide = (d_cur - d_bar) - DIR_FULL_DENSITY_COUPLING * d_comp;
    let raw_slide = s * vec3<f32>(
        dot(DIR_ASYM_ROW_0, drive_slide),
        dot(DIR_ASYM_ROW_1, drive_slide),
        dot(DIR_ASYM_ROW_2, drive_slide)
    );
    let eff_slide = (DIR_MAX_DENSITY_DELTA * raw_slide)
        / (vec3<f32>(DIR_MAX_DENSITY_DELTA) + abs(raw_slide));
    let d_shifted = d_cur + eff_slide;
    let d_warped = vec3<f32>(
        invert_dir_slide_neutral_wgsl(d_shifted.x, alpha),
        invert_dir_slide_neutral_wgsl(d_shifted.y, alpha),
        invert_dir_slide_neutral_wgsl(d_shifted.z, alpha)
    );
    return max(max(rgb, vec3<f32>(0.0)) * exp(-CHEM_LN_10 * (d_warped - d_cur)), vec3<f32>(0.0));
}

fn apply_negative_scan_inversion_linear(rgb_lin: vec3<f32>) -> vec3<f32> {
    if ((film_sim.neg_enabled & 1u) == 0u) {
        return rgb_lin;
    }
    let d_max = max(film_sim.neg_d_max, 0.05);
    let gamma = clamp(film_sim.neg_paper_gamma, 0.1, 8.0);
    let exposure = max(film_sim.neg_print_exposure, 1e-4);
    let toe = clamp(film_sim.neg_paper_toe, 0.0, 1.0);
    let shoulder = clamp(film_sim.neg_paper_shoulder, 0.0, 2.0);

    let r_black = exposure * exp(CHEM_LN_10 * (-gamma * d_max));
    let black_sub = r_black * (1.0 - toe);
    let inv_toe_span = 1.0 / max(1.0 - black_sub, 1e-4);

    let dmin = max(vec3<f32>(film_sim.neg_dmin_r, film_sim.neg_dmin_g, film_sim.neg_dmin_b), vec3<f32>(CHEM_MIN_TRANSMITTANCE));
    let t_norm = clamp(max(rgb_lin, vec3<f32>(0.0)) / dmin, vec3<f32>(CHEM_MIN_TRANSMITTANCE), vec3<f32>(1.0));
    let d_neg = max(-log(t_norm) * CHEM_INV_LN_10 - vec3<f32>(film_sim.neg_density_offset), vec3<f32>(0.0));
    let r_raw = exposure * exp(CHEM_LN_10 * gamma * (d_neg - vec3<f32>(d_max)));
    let r_toe = max(r_raw - vec3<f32>(black_sub), vec3<f32>(0.0)) * inv_toe_span;
    if (shoulder <= 1e-6) {
        return max(r_toe, vec3<f32>(0.0));
    }
    return max(((1.0 + shoulder) * r_toe) / (vec3<f32>(1.0) + shoulder * r_toe), vec3<f32>(0.0));
}

// === Clean-Room Analytical Negative -> 3400 K Enlarger CMY Dichroic -> Print Paper Cascade ===
const SPEC_EMUL_FLOOR: f32 = 1.0e-5;
const SPEC_NEG_MID_GRAY: f32 = 0.18;
const SPEC_PRINT_EV_LIMIT: f32 = 4.0;
const SPEC_SCAN_SHOULDER_K: f32 = (1.0 - 0.18) / 0.18;
const SPEC_DYE_CROSS_R: vec3<f32> = vec3<f32>(0.90, 0.07, 0.03);
const SPEC_DYE_CROSS_G: vec3<f32> = vec3<f32>(0.10, 0.84, 0.06);
const SPEC_DYE_CROSS_B: vec3<f32> = vec3<f32>(0.04, 0.14, 0.82);

fn eval_neg_sens_wgsl(pos: vec3<f32>, neg_profile: u32) -> vec3<f32> {
    if (neg_profile == 1u) {
        return vec3<f32>(
            dot(vec3<f32>(0.85, 0.12, 0.03), pos),
            dot(vec3<f32>(0.08, 0.84, 0.08), pos),
            dot(vec3<f32>(0.02, 0.10, 0.88), pos)
        );
    }
    if (neg_profile == 2u) {
        return vec3<f32>(
            dot(vec3<f32>(0.92, 0.07, 0.01), pos),
            dot(vec3<f32>(0.05, 0.90, 0.05), pos),
            dot(vec3<f32>(0.01, 0.06, 0.93), pos)
        );
    }
    if (neg_profile == 3u) {
        return vec3<f32>(
            dot(vec3<f32>(0.86, 0.11, 0.03), pos),
            dot(vec3<f32>(0.06, 0.85, 0.09), pos),
            dot(vec3<f32>(0.01, 0.07, 0.92), pos)
        );
    }
    return vec3<f32>(
        dot(vec3<f32>(0.88, 0.10, 0.02), pos),
        dot(vec3<f32>(0.07, 0.86, 0.07), pos),
        dot(vec3<f32>(0.01, 0.09, 0.90), pos)
    );
}

fn eval_neg_sublayer_hd_wgsl(h: f32, dev_exhaustion: f32, neg_profile: u32) -> f32 {
    var w = vec3<f32>(0.30, 0.45, 0.25);
    var h0 = vec3<f32>(-1.35, -0.55, 0.25);
    var sl = vec3<f32>(2.40, 2.75, 2.20);
    var d_max = 2.05;
    var knee = 1.15;
    if (neg_profile == 1u) {
        w = vec3<f32>(0.34, 0.42, 0.24);
        h0 = vec3<f32>(-1.48, -0.60, 0.34);
        sl = vec3<f32>(2.05, 2.30, 1.85);
        d_max = 1.92;
        knee = 1.05;
    } else if (neg_profile == 2u) {
        w = vec3<f32>(0.28, 0.47, 0.25);
        h0 = vec3<f32>(-1.28, -0.52, 0.20);
        sl = vec3<f32>(2.65, 3.05, 2.45);
        d_max = 2.20;
        knee = 1.28;
    } else if (neg_profile == 3u) {
        w = vec3<f32>(0.32, 0.43, 0.25);
        h0 = vec3<f32>(-1.52, -0.58, 0.38);
        sl = vec3<f32>(2.15, 2.45, 1.95);
        d_max = 2.00;
        knee = 1.10;
    }
    let lh = log(max(h, SPEC_EMUL_FLOOR)) * CHEM_INV_LN_10;
    let z = clamp(-sl * (vec3<f32>(lh) - h0), vec3<f32>(-20.0), vec3<f32>(20.0));
    let d_sum = dot(w, vec3<f32>(1.0) / (vec3<f32>(1.0) + exp(z)));
    let d_raw = d_max * d_sum;
    let eta = clamp(dev_exhaustion, 0.0, 1.0);
    return d_raw / (1.0 + eta * max(d_raw - knee, 0.0));
}

fn eval_paper_density_wgsl(e_paper: f32, paper_profile: u32, paper_contrast: f32) -> f32 {
    let c = clamp(paper_contrast, 0.50, 2.00);
    let scaled_le = c * (log(max(e_paper, SPEC_EMUL_FLOOR)) * CHEM_INV_LN_10);
    if (paper_profile == 1u) {
        let z0 = clamp(-2.55 * (scaled_le + 0.12), -20.0, 20.0);
        let z1 = clamp(-3.10 * (scaled_le - 0.22), -20.0, 20.0);
        return 2.12 * (0.56 / (1.0 + exp(z0)) + 0.44 / (1.0 + exp(z1)));
    }
    if (paper_profile == 2u) {
        let z0 = clamp(-3.45 * (scaled_le + 0.08), -20.0, 20.0);
        let z1 = clamp(-4.15 * (scaled_le - 0.16), -20.0, 20.0);
        return 2.55 * (0.46 / (1.0 + exp(z0)) + 0.54 / (1.0 + exp(z1)));
    }
    if (paper_profile == 3u) {
        let z0 = clamp(-2.80 * (scaled_le + 0.10), -20.0, 20.0);
        let z1 = clamp(-3.35 * (scaled_le - 0.18), -20.0, 20.0);
        return 2.16 * (0.52 / (1.0 + exp(z0)) + 0.48 / (1.0 + exp(z1)));
    }
    let z = clamp((-2.85 * 2.35 * 0.5) * (scaled_le - 0.02), -20.0, 20.0);
    return 2.25 / (1.0 + exp(z));
}

fn eval_print_view_and_tint_wgsl(d_paper: vec3<f32>, paper_profile: u32, print_glare: f32) -> vec3<f32> {
    var d_view = vec3<f32>(
        dot(vec3<f32>(0.93, 0.05, 0.02), d_paper),
        dot(vec3<f32>(0.06, 0.90, 0.04), d_paper),
        dot(vec3<f32>(0.02, 0.09, 0.89), d_paper)
    );
    var base_tint = vec3<f32>(1.0);
    if (paper_profile == 1u) {
        d_view = vec3<f32>(
            dot(vec3<f32>(0.91, 0.06, 0.03), d_paper),
            dot(vec3<f32>(0.07, 0.88, 0.05), d_paper),
            dot(vec3<f32>(0.03, 0.10, 0.87), d_paper)
        );
        base_tint = vec3<f32>(1.0, 0.996, 0.988);
    } else if (paper_profile == 2u) {
        d_view = vec3<f32>(
            dot(vec3<f32>(0.95, 0.04, 0.01), d_paper),
            dot(vec3<f32>(0.04, 0.93, 0.03), d_paper),
            dot(vec3<f32>(0.01, 0.07, 0.92), d_paper)
        );
    } else if (paper_profile == 3u) {
        d_view = vec3<f32>(
            dot(vec3<f32>(0.92, 0.06, 0.02), d_paper),
            dot(vec3<f32>(0.06, 0.89, 0.05), d_paper),
            dot(vec3<f32>(0.02, 0.11, 0.87), d_paper)
        );
        base_tint = vec3<f32>(1.0, 0.982, 0.948);
    }
    let tinted = clamp(exp(-CHEM_LN_10 * d_view) * base_tint, vec3<f32>(0.0), vec3<f32>(1.0));
    let g = clamp(print_glare, 0.0, 0.06);
    if (g <= 0.0) {
        return tinted;
    }
    return clamp((1.0 - g) * tinted + vec3<f32>(g), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn apply_spectral_emulsion_cascade_wgsl(
    linear_rgb: vec3<f32>,
    filter_cmy: vec3<f32>,
    preflash_lin: f32,
    print_exposure_ev: f32,
    dev_exhaustion: f32,
    neg_profile: u32,
    paper_profile: u32,
    paper_contrast: f32,
    print_glare: f32
) -> vec3<f32> {
    let pos = max(linear_rgb, vec3<f32>(0.0));
    let h_neg = eval_neg_sens_wgsl(pos, neg_profile);
    let d_mid = eval_neg_sublayer_hd_wgsl(SPEC_NEG_MID_GRAY, dev_exhaustion, neg_profile);
    let d_neg = vec3<f32>(
        eval_neg_sublayer_hd_wgsl(h_neg.x, dev_exhaustion, neg_profile) + filter_cmy.x,
        eval_neg_sublayer_hd_wgsl(h_neg.y, dev_exhaustion, neg_profile) + filter_cmy.y,
        eval_neg_sublayer_hd_wgsl(h_neg.z, dev_exhaustion, neg_profile) + filter_cmy.z
    );
    let d_eff = vec3<f32>(
        dot(SPEC_DYE_CROSS_R, d_neg) - d_mid,
        dot(SPEC_DYE_CROSS_G, d_neg) - d_mid,
        dot(SPEC_DYE_CROSS_B, d_neg) - d_mid
    );
    let print_gain = exp2(clamp(print_exposure_ev, -SPEC_PRINT_EV_LIMIT, SPEC_PRINT_EV_LIMIT));
    if (paper_profile == 4u) {
        let c = clamp(paper_contrast, 0.50, 2.00);
        let inv_trans = exp(clamp(-CHEM_LN_10 * d_eff, vec3<f32>(-18.0), vec3<f32>(18.0)));
        let base = max(inv_trans * max(print_gain, SPEC_EMUL_FLOOR), vec3<f32>(SPEC_EMUL_FLOOR));
        let rel = pow(base, vec3<f32>(c));
        return clamp(rel / (rel + vec3<f32>(SPEC_SCAN_SHOULDER_K)), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    let e_paper = print_gain * exp(-CHEM_LN_10 * d_eff) + vec3<f32>(max(preflash_lin, 0.0));
    let d_paper = vec3<f32>(
        eval_paper_density_wgsl(e_paper.x, paper_profile, paper_contrast),
        eval_paper_density_wgsl(e_paper.y, paper_profile, paper_contrast),
        eval_paper_density_wgsl(e_paper.z, paper_profile, paper_contrast)
    );
    return eval_print_view_and_tint_wgsl(d_paper, paper_profile, print_glare);
}

const ENLARGER_BYTE_MASK: u32 = 0xFFu;
const ENLARGER_CMY_MAX_Q: u32 = 200u;
const ENLARGER_CMY_STEP: f32 = 0.01;
const ENLARGER_PREFLASH_MIN_EV: f32 = -15.5;
const ENLARGER_PREFLASH_STEP_EV: f32 = 0.0625;
const ENLARGER_PREFLASH_MAX_Q: u32 = 248u;
const ENLARGER_PRINT_EV_MIN: f32 = -4.0;
const ENLARGER_PRINT_EV_MAX_Q: u32 = 240u;
const ENLARGER_PRINT_EV_STEP: f32 = 8.0 / 240.0;
const ENLARGER_EXH_MAX_Q: u32 = 250u;
const ENLARGER_EXH_STEP: f32 = 1.0 / 250.0;

fn fs_dir_coupler_mode_code() -> u32 {
    let ext = (film_sim.lut_color_space >> 14u) & 0x3u;
    if (ext != 0u) {
        return ext;
    }
    if ((film_sim.grain_seed_override & 8u) != 0u) {
        return 1u;
    }
    return 0u;
}
fn fs_enlarger_neg_profile() -> u32 { return (film_sim.lut_color_space >> 2u) & 0x3u; }
fn fs_enlarger_paper_profile() -> u32 { return min((film_sim.lut_color_space >> 4u) & 0x7u, 4u); }
fn fs_enlarger_paper_contrast() -> f32 {
    let raw = (film_sim.lut_color_space >> 7u) & 0x7Fu;
    if (raw == 0u) { return 1.0; }
    return 0.50 + f32(min(raw - 1u, 120u)) * 0.0125;
}
fn fs_enlarger_print_glare() -> f32 {
    return f32(min((film_sim.lut_interp_mode >> 1u) & 0x1Fu, 30u)) * 0.002;
}
fn fs_enlarger_cmy() -> vec3<f32> {
    let p = film_sim.lut_dim;
    return vec3<f32>(
        f32(min((p >> 8u) & ENLARGER_BYTE_MASK, ENLARGER_CMY_MAX_Q)) * ENLARGER_CMY_STEP,
        f32(min((p >> 16u) & ENLARGER_BYTE_MASK, ENLARGER_CMY_MAX_Q)) * ENLARGER_CMY_STEP,
        f32(min((p >> 24u) & ENLARGER_BYTE_MASK, ENLARGER_CMY_MAX_Q)) * ENLARGER_CMY_STEP
    );
}
fn fs_enlarger_preflash_lin() -> f32 {
    let q = bitcast<u32>(film_sim.saturation) & ENLARGER_BYTE_MASK;
    if (q == 0u) { return 0.0; }
    return exp2(ENLARGER_PREFLASH_MIN_EV + f32(min(q, ENLARGER_PREFLASH_MAX_Q)) * ENLARGER_PREFLASH_STEP_EV);
}
fn fs_enlarger_print_exposure_ev() -> f32 {
    let q = (bitcast<u32>(film_sim.saturation) >> 8u) & ENLARGER_BYTE_MASK;
    return ENLARGER_PRINT_EV_MIN + f32(min(q, ENLARGER_PRINT_EV_MAX_Q)) * ENLARGER_PRINT_EV_STEP;
}
fn fs_enlarger_developer_exhaustion() -> f32 {
    let q = (bitcast<u32>(film_sim.saturation) >> 16u) & ENLARGER_BYTE_MASK;
    return f32(min(q, ENLARGER_EXH_MAX_Q)) * ENLARGER_EXH_STEP;
}

fn apply_spectral_emulsion_from_uniforms_wgsl(linear_rgb: vec3<f32>) -> vec3<f32> {
    if (fs_spectral_41band()) {
        return apply_spectral_41band_cascade_wgsl(
            linear_rgb,
            fs_enlarger_cmy(),
            fs_enlarger_preflash_lin(),
            fs_enlarger_print_exposure_ev(),
            fs_enlarger_developer_exhaustion(),
            fs_enlarger_neg_profile(),
            fs_enlarger_paper_profile(),
            fs_enlarger_paper_contrast(),
            fs_enlarger_print_glare()
        );
    }
    return apply_spectral_emulsion_cascade_wgsl(
        linear_rgb,
        fs_enlarger_cmy(),
        fs_enlarger_preflash_lin(),
        fs_enlarger_print_exposure_ev(),
        fs_enlarger_developer_exhaustion(),
        fs_enlarger_neg_profile(),
        fs_enlarger_paper_profile(),
        fs_enlarger_paper_contrast(),
        fs_enlarger_print_glare()
    );
}
