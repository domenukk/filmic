/*! ---
name: lut_pchip
description: "Multi-colorspace (PostDisplay, SceneLinearRec2020, AcesCctAp1, AppleLogBt2020) 3D LUT encoding/decoding, tetrahedral sampling, and C^1 Fritsch-Carlson Monotone PCHIP Hermite interpolation"
--- */

const LUT_SPACE_POST_DISPLAY: u32 = 0u;
const LUT_SPACE_SCENE_REC2020: u32 = 1u;
const LUT_SPACE_ACESCCT_AP1: u32 = 2u;
const LUT_PCHIP_SLOPE_PROD_MIN: f32 = 1e-30;

const LUT_ACESCCT_CUT_LINEAR: f32 = 0.0078125;
const LUT_ACESCCT_CUT_LOG: f32 = 0.15525114;
const LUT_ACESCCT_A: f32 = 10.540237;
const LUT_ACESCCT_B: f32 = 0.07290553;
const LUT_ACESCCT_SLOPE: f32 = 9.72;
const LUT_ACESCCT_OFFSET: f32 = 17.52;
const LUT_ACESCCT_TOE_MAX: f32 = 65504.0;
const LUT_ACESCCT_MAX_LOG: f32 = 1.4679965;

const LUT_SRGB_TO_AP1_R0: vec3<f32> = vec3<f32>(0.6130974, 0.3395231, 0.0473795);
const LUT_SRGB_TO_AP1_R1: vec3<f32> = vec3<f32>(0.0701937, 0.9163539, 0.0134524);
const LUT_SRGB_TO_AP1_R2: vec3<f32> = vec3<f32>(0.0206156, 0.1095698, 0.8698146);

const LUT_AP1_TO_SRGB_R0: vec3<f32> = vec3<f32>(1.7050510, -0.6217921, -0.0832589);
const LUT_AP1_TO_SRGB_R1: vec3<f32> = vec3<f32>(-0.1302564, 1.1408048, -0.0105484);
const LUT_AP1_TO_SRGB_R2: vec3<f32> = vec3<f32>(-0.0240033, -0.1289690, 1.1529723);

const LUT_APPLE_LOG_R0: f32 = -0.05641088;
const LUT_APPLE_LOG_C: f32 = 47.287112;
const LUT_APPLE_LOG_BETA: f32 = 0.00964052;
const LUT_APPLE_LOG_GAMMA: f32 = 0.08550479;
const LUT_APPLE_LOG_DELTA: f32 = 0.69336945;
const LUT_APPLE_LOG_CUT_LOG: f32 = 0.2085284;
const LUT_APPLE_LOG_CUT_LIN: f32 = 0.00999571;

fn lut_aces_cct_encode_vec(ap1: vec3<f32>) -> vec3<f32> {
    var out = vec3<f32>(0.0);
    for (var ch: i32 = 0; ch < 3; ch += 1) {
        let x = ap1[ch];
        if (x <= LUT_ACESCCT_CUT_LINEAR) {
            out[ch] = LUT_ACESCCT_A * x + LUT_ACESCCT_B;
        } else {
            out[ch] = (log2(min(x, LUT_ACESCCT_TOE_MAX)) + LUT_ACESCCT_SLOPE) / LUT_ACESCCT_OFFSET;
        }
    }
    return out;
}

fn lut_aces_cct_decode_vec(cct: vec3<f32>) -> vec3<f32> {
    var out = vec3<f32>(0.0);
    for (var ch: i32 = 0; ch < 3; ch += 1) {
        let c = cct[ch];
        if (c <= LUT_ACESCCT_CUT_LOG) {
            out[ch] = (c - LUT_ACESCCT_B) / LUT_ACESCCT_A;
        } else if (c < LUT_ACESCCT_MAX_LOG) {
            out[ch] = exp2(c * LUT_ACESCCT_OFFSET - LUT_ACESCCT_SLOPE);
        } else {
            out[ch] = LUT_ACESCCT_TOE_MAX;
        }
    }
    return out;
}

fn lut_apple_log_encode_vec(lin: vec3<f32>) -> vec3<f32> {
    var out = vec3<f32>(0.0);
    for (var ch: i32 = 0; ch < 3; ch += 1) {
        let r = lin[ch];
        if (r > LUT_APPLE_LOG_R0) {
            if (r < LUT_APPLE_LOG_CUT_LIN) {
                let d = r - LUT_APPLE_LOG_R0;
                out[ch] = clamp(LUT_APPLE_LOG_C * d * d, 0.0, 1.0);
            } else {
                out[ch] = clamp(LUT_APPLE_LOG_GAMMA * log2(r + LUT_APPLE_LOG_BETA) + LUT_APPLE_LOG_DELTA, 0.0, 1.0);
            }
        }
    }
    return out;
}

fn lut_apple_log_decode_vec(enc: vec3<f32>) -> vec3<f32> {
    var out = vec3<f32>(0.0);
    for (var ch: i32 = 0; ch < 3; ch += 1) {
        let p = clamp(enc[ch], 0.0, 1.0);
        if (p <= LUT_APPLE_LOG_CUT_LOG) {
            out[ch] = max(sqrt(p / LUT_APPLE_LOG_C) + LUT_APPLE_LOG_R0, 0.0);
        } else {
            out[ch] = max(exp2((p - LUT_APPLE_LOG_DELTA) / LUT_APPLE_LOG_GAMMA) - LUT_APPLE_LOG_BETA, 0.0);
        }
    }
    return out;
}

fn sample_tetrahedral_lut(base: vec3<i32>, fract_c: vec3<f32>, max_idx: vec3<i32>) -> vec3<f32> {
    let v000 = load_lut_texel(clamp(base, vec3<i32>(0), max_idx));
    var c1 = vec3<i32>(0); var c2 = vec3<i32>(0);
    var w = vec4<f32>(0.0);
    if (fract_c.x > fract_c.y) {
        if (fract_c.y > fract_c.z) {
            c1 = vec3<i32>(1, 0, 0); c2 = vec3<i32>(1, 1, 0);
            w = vec4<f32>(1.0 - fract_c.x, fract_c.x - fract_c.y, fract_c.y - fract_c.z, fract_c.z);
        } else if (fract_c.x > fract_c.z) {
            c1 = vec3<i32>(1, 0, 0); c2 = vec3<i32>(1, 0, 1);
            w = vec4<f32>(1.0 - fract_c.x, fract_c.x - fract_c.z, fract_c.z - fract_c.y, fract_c.y);
        } else {
            c1 = vec3<i32>(0, 0, 1); c2 = vec3<i32>(1, 0, 1);
            w = vec4<f32>(1.0 - fract_c.z, fract_c.z - fract_c.x, fract_c.x - fract_c.y, fract_c.y);
        }
    } else {
        if (fract_c.z > fract_c.y) {
            c1 = vec3<i32>(0, 0, 1); c2 = vec3<i32>(0, 1, 1);
            w = vec4<f32>(1.0 - fract_c.z, fract_c.z - fract_c.y, fract_c.y - fract_c.x, fract_c.x);
        } else if (fract_c.z > fract_c.x) {
            c1 = vec3<i32>(0, 1, 0); c2 = vec3<i32>(0, 1, 1);
            w = vec4<f32>(1.0 - fract_c.y, fract_c.y - fract_c.z, fract_c.z - fract_c.x, fract_c.x);
        } else {
            c1 = vec3<i32>(0, 1, 0); c2 = vec3<i32>(1, 1, 0);
            w = vec4<f32>(1.0 - fract_c.y, fract_c.y - fract_c.x, fract_c.x - fract_c.z, fract_c.z);
        }
    }
    let v1 = load_lut_texel(clamp(base + c1, vec3<i32>(0), max_idx));
    let v2 = load_lut_texel(clamp(base + c2, vec3<i32>(0), max_idx));
    let v3 = load_lut_texel(clamp(base + vec3<i32>(1, 1, 1), vec3<i32>(0), max_idx));
    return w.x * v000 + w.y * v1 + w.z * v2 + w.w * v3;
}

fn fc_slope_scalar_wgsl(dl: f32, dr: f32) -> f32 {
    let prod = dl * dr;
    if (prod <= LUT_PCHIP_SLOPE_PROD_MIN) { return 0.0; }
    return (2.0 * prod) / (dl + dr);
}

const PCHIP_TAPS: u32 = 4u;

fn hermite_basis(t: f32) -> vec4<f32> {
    let t2 = t * t;
    let t3 = t2 * t;
    return vec4<f32>(
        2.0 * t3 - 3.0 * t2 + 1.0,
        t3 - 2.0 * t2 + t,
        -2.0 * t3 + 3.0 * t2,
        t3 - t2
    );
}

fn pchip_1d_vec3_basis(
    p0: vec3<f32>,
    p1: vec3<f32>,
    p2: vec3<f32>,
    p3: vec3<f32>,
    h: vec4<f32>,
    at_lo: bool,
    at_hi: bool
) -> vec3<f32> {
    let d0 = p2 - p1;
    var dm1 = p1 - p0;
    var d1 = p3 - p2;
    if (at_lo) { dm1 = d0; }
    if (at_hi) { d1 = d0; }
    let m0 = vec3<f32>(fc_slope_scalar_wgsl(dm1.x, d0.x), fc_slope_scalar_wgsl(dm1.y, d0.y), fc_slope_scalar_wgsl(dm1.z, d0.z));
    let m1 = vec3<f32>(fc_slope_scalar_wgsl(d0.x, d1.x), fc_slope_scalar_wgsl(d0.y, d1.y), fc_slope_scalar_wgsl(d0.z, d1.z));
    return h.x * p1 + h.y * m0 + h.z * p2 + h.w * m1;
}

fn sample_pchip_lut_unit(c: vec3<f32>, max_idx: vec3<i32>) -> vec3<f32> {
    let max_cell = max(max_idx - vec3<i32>(1), vec3<i32>(0));
    let scaled = c * vec3<f32>(max(max_idx, vec3<i32>(1)));
    let base = clamp(vec3<i32>(floor(scaled)), vec3<i32>(0), max_cell);
    let t = clamp(scaled - vec3<f32>(base), vec3<f32>(0.0), vec3<f32>(1.0));
    let hx = hermite_basis(t.x);
    let hy = hermite_basis(t.y);
    let hz = hermite_basis(t.z);
    let at_lo_x = base.x <= 0;
    let at_hi_x = base.x >= max_cell.x;
    let at_lo_y = base.y <= 0;
    let at_hi_y = base.y >= max_cell.y;
    let x0 = clamp(base.x - 1, 0, max_idx.x);
    let x1 = clamp(base.x, 0, max_idx.x);
    let x2 = clamp(base.x + 1, 0, max_idx.x);
    let x3 = clamp(base.x + 2, 0, max_idx.x);

    var vz0 = vec3<f32>(0.0); var vz1 = vec3<f32>(0.0);
    var vz2 = vec3<f32>(0.0); var vz3 = vec3<f32>(0.0);
    for (var kz: u32 = 0u; kz < PCHIP_TAPS; kz += 1u) {
        let zi = clamp(base.z + i32(kz) - 1, 0, max_idx.z);
        var vy0 = vec3<f32>(0.0); var vy1 = vec3<f32>(0.0);
        var vy2 = vec3<f32>(0.0); var vy3 = vec3<f32>(0.0);
        for (var ky: u32 = 0u; ky < PCHIP_TAPS; ky += 1u) {
            let yi = clamp(base.y + i32(ky) - 1, 0, max_idx.y);
            let q0 = load_lut_texel(vec3<i32>(x0, yi, zi));
            let q1 = load_lut_texel(vec3<i32>(x1, yi, zi));
            let q2 = load_lut_texel(vec3<i32>(x2, yi, zi));
            let q3 = load_lut_texel(vec3<i32>(x3, yi, zi));
            let vx = pchip_1d_vec3_basis(q0, q1, q2, q3, hx, at_lo_x, at_hi_x);
            if (ky == 0u) { vy0 = vx; } else if (ky == 1u) { vy1 = vx; } else if (ky == 2u) { vy2 = vx; } else { vy3 = vx; }
        }
        let vy = pchip_1d_vec3_basis(vy0, vy1, vy2, vy3, hy, at_lo_y, at_hi_y);
        if (kz == 0u) { vz0 = vy; } else if (kz == 1u) { vz1 = vy; } else if (kz == 2u) { vz2 = vy; } else { vz3 = vy; }
    }
    return clamp(pchip_1d_vec3_basis(vz0, vz1, vz2, vz3, hz, base.z <= 0, base.z >= max_cell.z), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn sample_lut_unit(c_in: vec3<f32>, allow_pchip: bool) -> vec3<f32> {
    let c = clamp(c_in, vec3<f32>(0.0), vec3<f32>(1.0));
    let dims = get_lut_dims();
    let max_idx = max(dims - vec3<i32>(1), vec3<i32>(0));
    if (allow_pchip && (film_sim.lut_interp_mode & 0x1u) != 0u) {
        return sample_pchip_lut_unit(c, max_idx);
    }
    return sample_lut_unit_base(c, dims, max_idx);
}

fn evaluate_lut_in_configured_space(color_in: vec3<f32>, allow_pchip: bool) -> vec3<f32> {
    let space = film_sim.lut_color_space & 0x3u;
    let is_rec2020 = film_sim.working_space_mode >= 0.5;
    var lin_2020 = vec3<f32>(0.0); var lin_srgb = vec3<f32>(0.0); var clamped_srgb = vec3<f32>(0.0);
    var lut_coord = color_in;

    if (space == LUT_SPACE_POST_DISPLAY) {
        if (is_rec2020) {
            lin_2020 = iec_eotf_vec(color_in);
            clamped_srgb = clamp(linear_rec2020_to_srgb_vec(lin_2020), vec3<f32>(0.0), vec3<f32>(1.0));
            lut_coord = iec_oetf_vec(clamped_srgb);
        }
    } else {
        lin_2020 = iec_eotf_vec(color_in);
        if (is_rec2020) { lin_srgb = linear_rec2020_to_srgb_vec(lin_2020); }
        else { lin_srgb = lin_2020; lin_2020 = linear_srgb_to_rec2020_vec(lin_srgb); }
        if (space == LUT_SPACE_SCENE_REC2020) {
            lut_coord = clamp(lin_2020, vec3<f32>(0.0), vec3<f32>(1.0));
        } else if (space == LUT_SPACE_ACESCCT_AP1) {
            let ap1 = max(vec3<f32>(dot(LUT_SRGB_TO_AP1_R0, lin_srgb), dot(LUT_SRGB_TO_AP1_R1, lin_srgb), dot(LUT_SRGB_TO_AP1_R2, lin_srgb)), vec3<f32>(0.0));
            lut_coord = lut_aces_cct_encode_vec(ap1);
        } else {
            lut_coord = lut_apple_log_encode_vec(lin_2020);
        }
    }

    let sampled = sample_lut_unit(lut_coord, allow_pchip);
    if (space == LUT_SPACE_POST_DISPLAY) {
        if (is_rec2020) {
            let delta_2020 = linear_srgb_to_rec2020_vec(iec_eotf_vec(sampled) - clamped_srgb);
            return iec_oetf_vec(clamp(max(lin_2020 + delta_2020, vec3<f32>(0.0)), vec3<f32>(0.0), vec3<f32>(1.0)));
        }
        return sampled;
    }

    var out_lin_2020 = sampled; var out_lin_srgb = sampled;
    if (space == LUT_SPACE_SCENE_REC2020) {
        out_lin_srgb = linear_rec2020_to_srgb_vec(out_lin_2020);
    } else if (space == LUT_SPACE_ACESCCT_AP1) {
        let ap1_out = lut_aces_cct_decode_vec(sampled);
        out_lin_srgb = vec3<f32>(dot(LUT_AP1_TO_SRGB_R0, ap1_out), dot(LUT_AP1_TO_SRGB_R1, ap1_out), dot(LUT_AP1_TO_SRGB_R2, ap1_out));
        out_lin_2020 = linear_srgb_to_rec2020_vec(out_lin_srgb);
    } else {
        out_lin_2020 = lut_apple_log_decode_vec(sampled);
        out_lin_srgb = linear_rec2020_to_srgb_vec(out_lin_2020);
    }
    if (is_rec2020) { return iec_oetf_vec(clamp(out_lin_2020, vec3<f32>(0.0), vec3<f32>(1.0))); }
    return iec_oetf_vec(clamp(out_lin_srgb, vec3<f32>(0.0), vec3<f32>(1.0)));
}
