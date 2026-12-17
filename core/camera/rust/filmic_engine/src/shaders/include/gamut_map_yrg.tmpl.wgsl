/*! ---
name: gamut_map_yrg
description: "Wide-gamut Linear Rec.2020 C^1 achromatic-distance gamut compression, Rec.2020 AgX / LUT helpers, and closed-form Kirk 2019 CIE 2006 LMS Yrg constant-luminance constant-hue ray-plane gamut mapping"
--- */

const GAMUT_COMPRESS_THRESHOLD: f32 = 0.815;
const GAMUT_COMPRESS_HEADROOM: f32 = 0.185;
const GAMUT_COMPRESS_ACHROMATIC_FLOOR: f32 = 1e-6;

const REC2020_LUMA_WEIGHTS: vec3<f32> = vec3<f32>(0.2627002, 0.6779981, 0.0593017);

const REC2020_TO_SRGB_R0: vec3<f32> = vec3<f32>(1.6604910, -0.5876411, -0.0728499);
const REC2020_TO_SRGB_R1: vec3<f32> = vec3<f32>(-0.1245505, 1.1328999, -0.0083494);
const REC2020_TO_SRGB_R2: vec3<f32> = vec3<f32>(-0.0181508, -0.1005789, 1.1187297);

const SRGB_TO_REC2020_R0: vec3<f32> = vec3<f32>(0.6274039, 0.3292830, 0.0433131);
const SRGB_TO_REC2020_R1: vec3<f32> = vec3<f32>(0.0690973, 0.9195404, 0.0113623);
const SRGB_TO_REC2020_R2: vec3<f32> = vec3<f32>(0.0163914, 0.0880133, 0.8955953);

const REC2020_TO_P3_R0: vec3<f32> = vec3<f32>(1.3435783, -0.2821797, -0.0613986);
const REC2020_TO_P3_R1: vec3<f32> = vec3<f32>(-0.0652975, 1.0757879, -0.0104905);
const REC2020_TO_P3_R2: vec3<f32> = vec3<f32>(0.0028218, -0.0195985, 1.0167767);

// Kirk 2019 CIE 170-1:2006 2-degree cone fundamentals from Linear Rec.2020 (D65), Y(white)=1.0
const REC2020_TO_LMS2006_R0: vec3<f32> = vec3<f32>(0.3683461, 0.5854697, 0.0580960);
const REC2020_TO_LMS2006_R1: vec3<f32> = vec3<f32>(0.0544962, 0.7024890, 0.1096824);
const REC2020_TO_LMS2006_R2: vec3<f32> = vec3<f32>(0.0201157, -0.0251673, 0.5667965);

const LMS2006_TO_REC2020_R0: vec3<f32> = vec3<f32>(3.0843636, -2.5641258, 0.1800476);
const LMS2006_TO_REC2020_R1: vec3<f32> = vec3<f32>(-0.2206512, 1.5971430, -0.2864512);
const LMS2006_TO_REC2020_R2: vec3<f32> = vec3<f32>(-0.1192621, 0.1619188, 1.7451924);

const YRG_WEIGHT_L: f32 = 0.68990272;
const YRG_WEIGHT_M: f32 = 0.34832189;
const YRG_R_COEFFS: vec3<f32> = vec3<f32>(1.0671, -0.6873, 0.02062);
const YRG_G_COEFFS: vec3<f32> = vec3<f32>(-0.0362, 1.7182, -0.05155);
const YRG_L_FROM_RG: vec2<f32> = vec2<f32>(0.9500108, 0.3800154);
const YRG_M_FROM_RG: vec2<f32> = vec2<f32>(0.0200154, 0.5900108);
const YRG_D65_WHITE_RG: vec2<f32> = vec2<f32>(0.2190159, 0.5436484);
const YRG_SDR_WHITE_Y: f32 = 1.0;
const YRG_CONE_EPSILON: f32 = 1e-7;
const YRG_RAY_EPSILON: f32 = 1e-7;

fn linear_rec2020_to_srgb_vec(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(dot(REC2020_TO_SRGB_R0, c), dot(REC2020_TO_SRGB_R1, c), dot(REC2020_TO_SRGB_R2, c));
}

fn linear_srgb_to_rec2020_vec(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(dot(SRGB_TO_REC2020_R0, c), dot(SRGB_TO_REC2020_R1, c), dot(SRGB_TO_REC2020_R2, c));
}

fn linear_rec2020_to_p3_vec(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(dot(REC2020_TO_P3_R0, c), dot(REC2020_TO_P3_R1, c), dot(REC2020_TO_P3_R2, c));
}

const GAMUT_COMPRESS_PRESCALE: f32 = 0.0625;
// Above `d >= 1e12`, `GAMUT_COMPRESS_HEADROOM / excess <= 1.85e-13 << 2^-24` so in `f32`,
// `1.0 + headroom / excess == 1.0` and `a * (1.0 - d_comp) == 0.0` identically. Checking
// `s_diff * GAMUT_COMPRESS_INV_SATURATE_D >= s_a` before dividing prevents `+Inf` overflow and
// subnormal FTZ across all finite `f32` inputs up to `±f32::MAX`.
const GAMUT_COMPRESS_INV_SATURATE_D: f32 = 1.0e-12;
const GAMUT_F32_EXP_INF_BITS: u32 = 0x7F800000u;
const GAMUT_F32_NEG_INF_BITS: u32 = 0xFF800000u;
const GAMUT_F32_ABS_MASK: u32 = 0x7FFFFFFFu;

fn gamut_is_nan_f32(v: f32) -> bool {
    return (bitcast<u32>(v) & GAMUT_F32_ABS_MASK) > GAMUT_F32_EXP_INF_BITS;
}

fn gamut_is_pos_inf_f32(v: f32) -> bool {
    return bitcast<u32>(v) == GAMUT_F32_EXP_INF_BITS;
}

fn gamut_is_neg_inf_f32(v: f32) -> bool {
    return bitcast<u32>(v) == GAMUT_F32_NEG_INF_BITS;
}

fn gamut_sanitize_nan_f32(v: f32) -> f32 {
    if (gamut_is_nan_f32(v)) {
        return 0.0;
    }
    return v;
}

fn compress_achromatic_dist_ch(orig: f32, s_a: f32, a: f32) -> f32 {
    if (gamut_is_neg_inf_f32(orig)) {
        return 0.0;
    }
    let s_diff = s_a - orig * GAMUT_COMPRESS_PRESCALE;
    if (s_diff * GAMUT_COMPRESS_INV_SATURATE_D >= s_a) {
        return 0.0;
    }
    let d = s_diff / s_a;
    if (d <= GAMUT_COMPRESS_THRESHOLD) {
        return orig;
    }
    let excess = d - GAMUT_COMPRESS_THRESHOLD;
    let d_comp = GAMUT_COMPRESS_THRESHOLD + GAMUT_COMPRESS_HEADROOM / (1.0 + GAMUT_COMPRESS_HEADROOM / excess);
    return a * (1.0 - d_comp);
}

// Smooth C^1 achromatic-distance out-of-gamut compression in Linear Rec.2020 (D65).
// Preserves exact 0-ULP identity for all interior colors (`d <= 0.815`), handles `NaN`/`±Inf`
// via bit-exact IEEE-754 masks without driver-dependent `max(NaN, x)`, and applies `2^-4`
// prescaling + `H / (1 + H / excess)` to avoid overflow and GPU FTZ up to `±f32::MAX`.
fn compress_out_of_gamut_rec2020(c: vec3<f32>) -> vec3<f32> {
    let san = vec3<f32>(
        gamut_sanitize_nan_f32(c.r),
        gamut_sanitize_nan_f32(c.g),
        gamut_sanitize_nan_f32(c.b),
    );
    let inf_r = gamut_is_pos_inf_f32(san.r);
    let inf_g = gamut_is_pos_inf_f32(san.g);
    let inf_b = gamut_is_pos_inf_f32(san.b);
    if (inf_r || inf_g || inf_b) {
        var out_inf = vec3<f32>(0.0);
        if (inf_r) {
            out_inf.r = san.r;
        }
        if (inf_g) {
            out_inf.g = san.g;
        }
        if (inf_b) {
            out_inf.b = san.b;
        }
        return out_inf;
    }
    let peak = max(max(san.r, san.g), san.b);
    if (peak <= 0.0) {
        return vec3<f32>(0.0);
    }
    let a = max(peak, GAMUT_COMPRESS_ACHROMATIC_FLOOR);
    let s_a = a * GAMUT_COMPRESS_PRESCALE;
    return vec3<f32>(
        compress_achromatic_dist_ch(san.r, s_a, a),
        compress_achromatic_dist_ch(san.g, s_a, a),
        compress_achromatic_dist_ch(san.b, s_a, a),
    );
}

// Clean-room ITU-R BT.2020 (D65) AgX Inset matrix derived from BT.2020 primaries
// R=(0.708, 0.292), G=(0.170, 0.797), B=(0.131, 0.046), D65=(0.3127, 0.3290) with radial insets
// (0.22, 0.16, 0.20) and Abney-compensating outer primary rotations (-2.5°, +1.5°, +2.5°).
// Exact unit row sums (1.0000000) guarantee strict D65 achromatic invariance.
const AGX_REC2020_INSET_R: vec3<f32> = vec3<f32>(0.8804664, 0.0616319, 0.0579017);
const AGX_REC2020_INSET_G: vec3<f32> = vec3<f32>(0.0826628, 0.8128834, 0.1044538);
const AGX_REC2020_INSET_B: vec3<f32> = vec3<f32>(0.0505420, 0.0339630, 0.9154950);

// Exact analytical inverse Rec.2020 AgX Outset matrix (exact unit row sums 1.0000000).
const AGX_REC2020_OUTSET_R: vec3<f32> = vec3<f32>(1.1472944, -0.0843570, -0.0629374);
const AGX_REC2020_OUTSET_G: vec3<f32> = vec3<f32>(-0.1090503, 1.2440993, -0.1350490);
const AGX_REC2020_OUTSET_B: vec3<f32> = vec3<f32>(-0.0592935, -0.0414964, 1.1007899);

const AGX_REC2020_PEAK_EPS: f32 = 1.0e-7;
const AGX_REC2020_INSET_SCALE: f32 = 0.5;
const AGX_REC2020_ATTEN_STRENGTH: f32 = 0.55;
const AGX_REC2020_ATTEN_LO: f32 = 0.62;
const AGX_REC2020_ATTEN_HI: f32 = 0.96;
const AGX_REC2020_HI_ROLLOFF_LO: f32 = 0.35;
const AGX_REC2020_HI_ROLLOFF_HI: f32 = 2.20;
const AGX_REC2020_RATIO_BLEND: f32 = 0.55;

fn agx_rec2020_inset_mul(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        dot(AGX_REC2020_INSET_R, c),
        dot(AGX_REC2020_INSET_G, c),
        dot(AGX_REC2020_INSET_B, c),
    );
}

fn agx_rec2020_outset_mul(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        dot(AGX_REC2020_OUTSET_R, c),
        dot(AGX_REC2020_OUTSET_G, c),
        dot(AGX_REC2020_OUTSET_B, c),
    );
}

// Wide-gamut scene-referred AgX view transform in Rec.2020 preserving unclipped P3/Rec.2020
// midtone chroma while rolling off bright speculars (> 1.0) smoothly without hue twist.
fn agx_tonemap_rec2020(val_in: vec3<f32>, inset_strength: f32) -> vec3<f32> {
    let pos = rescue_opponent_negative_luma_wgsl(val_in, REC2020_LUMA_WEIGHTS);
    let peak = max(max(pos.r, pos.g), pos.b);
    if (peak <= AGX_REC2020_PEAK_EPS) {
        return vec3<f32>(0.0);
    }
    let s = clamp(inset_strength, 0.0, 1.0) * AGX_REC2020_INSET_SCALE;
    let c_in = mix(pos, agx_rec2020_inset_mul(pos), s);
    let curved = agx_core_sigmoid(c_in);
    let lin_d = pow(max(curved, vec3<f32>(AGX_MIN_LOG_INPUT)), vec3<f32>(AGX_WORK_GAMMA));
    let peak_d = max(max(curved.r, curved.g), curved.b);
    let atten = 1.0 - AGX_REC2020_ATTEN_STRENGTH * smoothstep(AGX_REC2020_ATTEN_LO, AGX_REC2020_ATTEN_HI, peak_d);
    let out_lin = max(mix(lin_d, agx_rec2020_outset_mul(lin_d), s * atten), vec3<f32>(0.0));

    let peak_curved = agx_hyperbolic_scalar(peak);
    let peak_lin_d = pow(max(peak_curved, AGX_MIN_LOG_INPUT), AGX_WORK_GAMMA);
    let ratio_lin = pos * (peak_lin_d / max(peak, AGX_REC2020_PEAK_EPS));
    let hi_rolloff = smoothstep(AGX_REC2020_HI_ROLLOFF_LO, AGX_REC2020_HI_ROLLOFF_HI, peak);
    let mid_lin = mix(out_lin, ratio_lin, AGX_REC2020_RATIO_BLEND);
    var blended_lin = mix(mid_lin, out_lin, hi_rolloff);
    let max_b = max(max(blended_lin.r, blended_lin.g), blended_lin.b);
    if (max_b > 1.0) {
        let yb = min(dot(REC2020_LUMA_WEIGHTS, blended_lin), 1.0);
        blended_lin = mix(vec3<f32>(yb), blended_lin, 1.0 / max_b);
    }
    return iec_oetf_vec(clamp(blended_lin, vec3<f32>(0.0), vec3<f32>(1.0)));
}

fn reinhard_tonemap_rec2020(val_in: vec3<f32>) -> vec3<f32> {
    return reinhard_tonemap_with_luma(val_in, REC2020_LUMA_WEIGHTS);
}

fn sigmoid_tonemap_rec2020(val_in: vec3<f32>) -> vec3<f32> {
    return sigmoid_tonemap_with_luma_wgsl(val_in, REC2020_LUMA_WEIGHTS);
}

fn rec2020_to_lms_2006(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        dot(REC2020_TO_LMS2006_R0, c),
        dot(REC2020_TO_LMS2006_R1, c),
        dot(REC2020_TO_LMS2006_R2, c),
    );
}

fn lms_2006_to_rec2020(lms: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        dot(LMS2006_TO_REC2020_R0, lms),
        dot(LMS2006_TO_REC2020_R1, lms),
        dot(LMS2006_TO_REC2020_R2, lms),
    );
}

fn lms_2006_to_yrg(lms: vec3<f32>) -> vec3<f32> {
    let y = max(YRG_WEIGHT_L * lms.x + YRG_WEIGHT_M * lms.y, 0.0);
    let sum = lms.x + lms.y + lms.z;
    if (sum <= YRG_CONE_EPSILON || y <= 0.0) {
        return vec3<f32>(0.0, YRG_D65_WHITE_RG.x, YRG_D65_WHITE_RG.y);
    }
    let inv_s = 1.0 / sum;
    let l = lms.x * inv_s;
    let m = lms.y * inv_s;
    let r = YRG_R_COEFFS.x * l + YRG_R_COEFFS.y * m + YRG_R_COEFFS.z;
    let g = YRG_G_COEFFS.x * l + YRG_G_COEFFS.y * m + YRG_G_COEFFS.z;
    return vec3<f32>(y, r, g);
}

fn yrg_to_lms_2006(yrg: vec3<f32>) -> vec3<f32> {
    if (yrg.x <= 0.0) {
        return vec3<f32>(0.0);
    }
    let drg = vec2<f32>(yrg.y - YRG_R_COEFFS.z, yrg.z - YRG_G_COEFFS.z);
    let l = dot(YRG_L_FROM_RG, drg);
    let m = dot(YRG_M_FROM_RG, drg);
    let denom = YRG_WEIGHT_L * l + YRG_WEIGHT_M * m;
    if (denom <= YRG_CONE_EPSILON) {
        return vec3<f32>(0.0);
    }
    let total = yrg.x / denom;
    let s = 1.0 - l - m;
    return vec3<f32>(l * total, m * total, s * total);
}

fn ray_plane_bound_ch(d: f32, y: f32, y_white: f32) -> f32 {
    if (d < -YRG_RAY_EPSILON) {
        return y / (-d);
    }
    if (d > YRG_RAY_EPSILON) {
        return (y_white - y) / d;
    }
    return 1.0e9;
}

const YRG_CUSP_KNEE_START: f32 = 0.96;
const YRG_CUSP_KNEE_HEADROOM: f32 = 1.0 - YRG_CUSP_KNEE_START;

fn yrg_soft_knee_ray_scale(lambda_bound: f32) -> f32 {
    if (lambda_bound <= 0.0) {
        return 0.0;
    }
    let ratio = 1.0 / lambda_bound;
    if (ratio <= YRG_CUSP_KNEE_START) {
        return 1.0;
    }
    let excess = ratio - YRG_CUSP_KNEE_START;
    let mapped_ratio = YRG_CUSP_KNEE_START + (YRG_CUSP_KNEE_HEADROOM * excess) / (YRG_CUSP_KNEE_HEADROOM + excess);
    return clamp(mapped_ratio / ratio, 0.0, min(lambda_bound, 1.0));
}

// Closed-form Kirk 2019 CIE 2006 LMS Yrg constant-luminance, constant-hue analytical ray-plane
// gamut mapping with C^1 soft-knee cusp compression from Linear Rec.2020 (D65) to
// OutputColorSpace::{Srgb (0), DisplayP3 (1)} + IEC OETF.
fn gamut_map_and_encode_rec2020_yrg(rec2020_in: vec3<f32>, output_space_code: f32) -> vec3<f32> {
    let y_white = YRG_SDR_WHITE_Y;
    let yrg = lms_2006_to_yrg(rec2020_to_lms_2006(rec2020_in));
    let y = clamp(yrg.x, 0.0, y_white);
    if (y <= 0.0) {
        return vec3<f32>(0.0);
    }
    if (y >= y_white) {
        return vec3<f32>(1.0);
    }
    var rec2020_at_y = rec2020_in;
    if (abs(yrg.x - y) > YRG_CONE_EPSILON) {
        rec2020_at_y = lms_2006_to_rec2020(yrg_to_lms_2006(vec3<f32>(y, yrg.y, yrg.z)));
    }
    var c_target = linear_rec2020_to_srgb_vec(rec2020_at_y);
    if (output_space_code >= 0.5) {
        c_target = linear_rec2020_to_p3_vec(rec2020_at_y);
    }
    let d = c_target - vec3<f32>(y);
    let b0 = ray_plane_bound_ch(d.r, y, y_white);
    let b1 = ray_plane_bound_ch(d.g, y, y_white);
    let b2 = ray_plane_bound_ch(d.b, y, y_white);
    let lam = yrg_soft_knee_ray_scale(min(b0, min(b1, b2)));
    let mapped_lin = clamp(vec3<f32>(y) + d * lam, vec3<f32>(0.0), vec3<f32>(y_white));
    return iec_oetf_vec(mapped_lin);
}
