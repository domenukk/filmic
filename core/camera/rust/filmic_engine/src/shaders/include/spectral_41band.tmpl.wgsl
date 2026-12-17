/*! ---
name: spectral_41band
description: "Cached 41-band (380..=780 nm, 10 nm step) Beer-Lambert spectral negative, 3400 K tungsten-halogen enlarger, RA-4/fiber print paper, and CIE D65 viewing cascade via Rust SSoT stage LUTs (zero descriptor churn, zero register spill)"
--- */

const S41_FLAG_BIT: u32 = 64u;
const S41_LOCUS_LUMA_FLOOR: f32 = 0.04;
const S41_LOCUS_SAFETY: f32 = 0.998;
const S41_LOCUS_INV_POWER: f32 = 1.0 / 6.0;
const S41_DET_EPS: f32 = 1.0e-12;

const S41_HEADER_LEN: u32 = 1u;
const S41_SIMPLEX_STEPS: u32 = 64u;
const S41_SIMPLEX_STEPS_F: f32 = 64.0;
const S41_SIMPLEX_ROW_BIAS: u32 = 131u;
const S41_SIMPLEX_LEN: u32 = 2145u;
const S41_STAGE_DIM: u32 = 25u;
const S41_STAGE_DIM_MAX: u32 = 24u;
const S41_STAGE_DIM_MAX_F: f32 = 24.0;
const S41_STAGE_LUT_LEN: u32 = 15625u;
const S41_NEG_ONLY_VEC4S: u32 = 2146u;
const S41_FULL_VEC4S: u32 = 33396u;
const S41_ENL_MIN_D: f32 = -0.20;
const S41_ENL_INV_SPAN: f32 = 1.0 / 4.40;
const S41_MAX_LOG_E_EXP_ARG: f32 = 40.0;

fn fs_spectral_41band() -> bool {
    return (film_sim.lut_interp_mode & S41_FLAG_BIT) != 0u;
}

fn s41_soft_compress_to_cone(rgb: vec3<f32>) -> vec3<f32> {
    let min_ch = min(min(rgb.r, rgb.g), rgb.b);
    if (min_ch >= 0.0) {
        return rgb;
    }
    let peak = max(max(rgb.r, rgb.g), rgb.b);
    if (peak <= S41_DET_EPS) {
        return vec3<f32>(0.0);
    }
    let raw_luma = dot(REC2020_LUMA_WEIGHTS, rgb);
    let anchor = max(raw_luma, max(peak * S41_LOCUS_LUMA_FLOOR, S41_DET_EPS));
    let excursion = max((anchor - min_ch) / anchor, 1.0);
    let inv_exc = 1.0 / excursion;
    let inv2 = inv_exc * inv_exc;
    let inv6 = inv2 * inv2 * inv2;
    let compressed = S41_LOCUS_SAFETY / pow(1.0 + inv6, S41_LOCUS_INV_POWER);
    let scale = compressed * inv_exc;
    return max(vec3<f32>(anchor) + scale * (rgb - vec3<f32>(anchor)), vec3<f32>(0.0));
}

fn s41_simplex_index(ix: u32, iy: u32) -> u32 {
    return ((iy * (S41_SIMPLEX_ROW_BIAS - iy)) >> 1u) + ix;
}

fn s41_sample_neg_simplex(simp_base: u32, linear_rgb: vec3<f32>) -> vec3<f32> {
    let pos = s41_soft_compress_to_cone(linear_rgb);
    let sum = pos.r + pos.g + pos.b;
    if (sum <= S41_DET_EPS) {
        return vec3<f32>(0.0);
    }
    let r = clamp(pos.r / sum, 0.0, 1.0);
    let g = clamp(pos.g / sum, 0.0, 1.0 - r);
    let sx = r * S41_SIMPLEX_STEPS_F;
    let sy = g * S41_SIMPLEX_STEPS_F;
    let ix = min(u32(floor(sx)), S41_SIMPLEX_STEPS);
    var iy = min(u32(floor(sy)), S41_SIMPLEX_STEPS);
    if (ix + iy >= S41_SIMPLEX_STEPS) {
        iy = S41_SIMPLEX_STEPS - ix;
        return load_spectral_41band_word(simp_base + s41_simplex_index(ix, iy)).rgb * sum;
    }
    let fx = sx - f32(ix);
    let fy = sy - f32(iy);
    let v10 = load_spectral_41band_word(simp_base + s41_simplex_index(ix + 1u, iy)).rgb;
    let v01 = load_spectral_41band_word(simp_base + s41_simplex_index(ix, iy + 1u)).rgb;
    if (fx + fy <= 1.0) {
        let v00 = load_spectral_41band_word(simp_base + s41_simplex_index(ix, iy)).rgb;
        return ((1.0 - fx - fy) * v00 + fx * v10 + fy * v01) * sum;
    }
    if (ix + iy + 2u <= S41_SIMPLEX_STEPS) {
        let v11 = load_spectral_41band_word(simp_base + s41_simplex_index(ix + 1u, iy + 1u)).rgb;
        return ((fx + fy - 1.0) * v11 + (1.0 - fy) * v10 + (1.0 - fx) * v01) * sum;
    }
    let t = clamp(fy / max(fx + fy, S41_DET_EPS), 0.0, 1.0);
    return mix(v10, v01, t) * sum;
}

fn s41_stage_node(lut_base: u32, x: u32, y: u32, z: u32) -> vec3<f32> {
    return load_spectral_41band_word(lut_base + (z * S41_STAGE_DIM + y) * S41_STAGE_DIM + x).rgb;
}

fn s41_sample_stage_lut_tetra(lut_base: u32, coord: vec3<f32>) -> vec3<f32> {
    let clamped = clamp(coord, vec3<f32>(0.0), vec3<f32>(1.0));
    let scaled = clamped * S41_STAGE_DIM_MAX_F;
    let p0 = min(vec3<u32>(floor(scaled)), vec3<u32>(S41_STAGE_DIM_MAX));
    let p1 = min(p0 + vec3<u32>(1u), vec3<u32>(S41_STAGE_DIM_MAX));
    let f = scaled - vec3<f32>(p0);
    let c000 = s41_stage_node(lut_base, p0.x, p0.y, p0.z);
    let c111 = s41_stage_node(lut_base, p1.x, p1.y, p1.z);
    if (f.x >= f.y) {
        if (f.y >= f.z) {
            let c100 = s41_stage_node(lut_base, p1.x, p0.y, p0.z);
            let c110 = s41_stage_node(lut_base, p1.x, p1.y, p0.z);
            return c000 + f.x * (c100 - c000) + f.y * (c110 - c100) + f.z * (c111 - c110);
        }
        if (f.x >= f.z) {
            let c100 = s41_stage_node(lut_base, p1.x, p0.y, p0.z);
            let c101 = s41_stage_node(lut_base, p1.x, p0.y, p1.z);
            return c000 + f.x * (c100 - c000) + f.z * (c101 - c100) + f.y * (c111 - c101);
        }
        let c001 = s41_stage_node(lut_base, p0.x, p0.y, p1.z);
        let c101 = s41_stage_node(lut_base, p1.x, p0.y, p1.z);
        return c000 + f.z * (c001 - c000) + f.x * (c101 - c001) + f.y * (c111 - c101);
    }
    if (f.z > f.y) {
        let c001 = s41_stage_node(lut_base, p0.x, p0.y, p1.z);
        let c011 = s41_stage_node(lut_base, p0.x, p1.y, p1.z);
        return c000 + f.z * (c001 - c000) + f.y * (c011 - c001) + f.x * (c111 - c011);
    }
    if (f.z > f.x) {
        let c010 = s41_stage_node(lut_base, p0.x, p1.y, p0.z);
        let c011 = s41_stage_node(lut_base, p0.x, p1.y, p1.z);
        return c000 + f.y * (c010 - c000) + f.z * (c011 - c010) + f.x * (c111 - c011);
    }
    let c010 = s41_stage_node(lut_base, p0.x, p1.y, p0.z);
    let c110 = s41_stage_node(lut_base, p1.x, p1.y, p0.z);
    return c000 + f.y * (c010 - c000) + f.x * (c110 - c010) + f.z * (c111 - c110);
}

fn apply_spectral_41band_cascade_wgsl(
    linear_rgb: vec3<f32>,
    filter_cmy: vec3<f32>,
    preflash_lin: f32,
    print_exposure_ev: f32,
    dev_exhaustion: f32,
    neg_profile: u32,
    paper_profile: u32,
    paper_contrast: f32,
    print_glare: f32,
) -> vec3<f32> {
    let tail = spectral_41band_tail_base_and_len();
    var needed = S41_FULL_VEC4S;
    if (paper_profile == 4u) {
        needed = S41_NEG_ONLY_VEC4S;
    }
    if (tail.y < needed) {
        return clamp(linear_rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    }

    let base = tail.x;
    let h_neg = s41_sample_neg_simplex(base + S41_HEADER_LEN, linear_rgb);
    let d_mid = eval_neg_sublayer_hd_wgsl(SPEC_NEG_MID_GRAY, dev_exhaustion, neg_profile);
    let d_total = vec3<f32>(
        eval_neg_sublayer_hd_wgsl(h_neg.r, dev_exhaustion, neg_profile) + filter_cmy.r,
        eval_neg_sublayer_hd_wgsl(h_neg.g, dev_exhaustion, neg_profile) + filter_cmy.g,
        eval_neg_sublayer_hd_wgsl(h_neg.b, dev_exhaustion, neg_profile) + filter_cmy.b,
    );
    let print_gain = exp2(clamp(print_exposure_ev, -SPEC_PRINT_EV_LIMIT, SPEC_PRINT_EV_LIMIT));
    if (paper_profile == 4u) {
        let c = clamp(paper_contrast, 0.50, 2.00);
        let inv_trans = exp(CHEM_LN_10 * clamp(vec3<f32>(d_mid) - d_total, vec3<f32>(-8.0), vec3<f32>(8.0)));
        let base_scan = max(inv_trans, vec3<f32>(SPEC_EMUL_FLOOR)) * max(print_gain, SPEC_EMUL_FLOOR);
        let rel = pow(base_scan, vec3<f32>(c));
        return clamp(rel / (rel + vec3<f32>(SPEC_SCAN_SHOULDER_K)), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    let header = load_spectral_41band_word(base);
    let inv_d_max = 1.0 / max(header.x, SPEC_EMUL_FLOOR);
    let log_e_mid = header.yzw;
    let enl_base = base + S41_HEADER_LEN + S41_SIMPLEX_LEN;
    let scan_base = enl_base + S41_STAGE_LUT_LEN;
    let enl_coord = (d_total - vec3<f32>(S41_ENL_MIN_D)) * S41_ENL_INV_SPAN;
    let log_e_raw = s41_sample_stage_lut_tetra(enl_base, enl_coord);
    let delta_log = clamp(CHEM_LN_10 * (log_e_raw - log_e_mid), vec3<f32>(-S41_MAX_LOG_E_EXP_ARG), vec3<f32>(S41_MAX_LOG_E_EXP_ARG));
    let flash = max(preflash_lin, 0.0);
    let e_cal = exp(delta_log) * print_gain + vec3<f32>(flash);
    let paper_coord = vec3<f32>(
        eval_paper_density_wgsl(e_cal.r, paper_profile, paper_contrast),
        eval_paper_density_wgsl(e_cal.g, paper_profile, paper_contrast),
        eval_paper_density_wgsl(e_cal.b, paper_profile, paper_contrast),
    ) * inv_d_max;
    let raw_rec2020 = clamp(s41_sample_stage_lut_tetra(scan_base, paper_coord), vec3<f32>(0.0), vec3<f32>(1.0));
    var base_tint = vec3<f32>(1.0);
    if (paper_profile == 1u) {
        base_tint = vec3<f32>(1.0, 0.996, 0.988);
    } else if (paper_profile == 3u) {
        base_tint = vec3<f32>(1.0, 0.982, 0.948);
    }
    let tinted = clamp(raw_rec2020 * base_tint, vec3<f32>(0.0), vec3<f32>(1.0));
    let g = clamp(print_glare, 0.0, 0.06);
    if (g <= 0.0) {
        return tinted;
    }
    return clamp(tinted + vec3<f32>(g) * (base_tint - tinted), vec3<f32>(0.0), vec3<f32>(1.0));
}
