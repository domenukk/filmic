/*! ---
name: agx_tonemap
description: "Parametric hyperbolic-power Sobotka AgX with opponent negative-luma rescue, energy-conserving hue-preserving Sigmoid (mode 3), ACES, and Reinhard tonemappers"
--- */

const AGX_MIN_EV_REL: f32 = -10.0;
const AGX_MAX_EV_REL: f32 = 6.5;
const AGX_EV_SPAN: f32 = AGX_MAX_EV_REL - AGX_MIN_EV_REL;
const AGX_PIVOT_EV: f32 = -2.4739312;
const AGX_PIVOT_X: f32 = -AGX_MIN_EV_REL / AGX_EV_SPAN;
const AGX_PIVOT_Y: f32 = 0.50;
const AGX_SLOPE: f32 = 2.45;
const AGX_TOE_POWER: f32 = 1.65;
const AGX_INV_TOE_POWER: f32 = 1.0 / AGX_TOE_POWER;
const AGX_TOE_ASYMPTOTE: f32 = 0.558133552;
const AGX_SHOULDER_POWER: f32 = 3.10;
const AGX_INV_SHOULDER_POWER: f32 = 1.0 / AGX_SHOULDER_POWER;
const AGX_MIN_LOG_INPUT: f32 = 1.0e-12;
const AGX_WORK_GAMMA: f32 = 2.2;
const AGX_INV_WORK_GAMMA: f32 = 1.0 / 2.2;

const OPPONENT_RESCUE_PEAK_FLOOR: f32 = 0.05;
const OPPONENT_RESCUE_MARGIN: f32 = 1.02;
const OPPONENT_RESCUE_EPS: f32 = 1.0e-10;

// Sobotka AgX Inset matrix (row-major, exact unit row sums 1.0000000 so neutrals are strictly invariant).
const AGX_INSET_R: vec3<f32> = vec3<f32>(0.8423642, 0.0784229, 0.0792129);
const AGX_INSET_G: vec3<f32> = vec3<f32>(0.0423298, 0.8785011, 0.0791691);
const AGX_INSET_B: vec3<f32> = vec3<f32>(0.0423777, 0.0784373, 0.8791850);

// Exact inverse Sobotka AgX Outset matrix (row-major, exact unit row sums 1.0000000).
const AGX_OUTSET_R: vec3<f32> = vec3<f32>(1.1970422, -0.0980005, -0.0990417);
const AGX_OUTSET_G: vec3<f32> = vec3<f32>(-0.0529055, 1.1518641, -0.0989586);
const AGX_OUTSET_B: vec3<f32> = vec3<f32>(-0.0529805, -0.0980230, 1.1510035);

const AGX_RGB_ROLLOFF_START: f32 = 0.72;
const AGX_RGB_ROLLOFF_FULL: f32 = 1.28;
const HIGHLIGHT_GAMUT_DESAT_SLOPE: f32 = 0.5;

const SIGMOID_CONTRAST: f32 = 1.45;
const SIGMOID_PIVOT_DENOM: f32 = 0.090137859;
const SIGMOID_CHROMA_EPS: f32 = 1.0e-7;
const SIGMOID_DESAT_LINEAR: f32 = 0.40;
const SIGMOID_DESAT_QUAD: f32 = 1.00;
const SIGMOID_DESAT_MAX_PEAK: f32 = 1.0e8;

const ACES_A: f32 = 2.51;
const ACES_B: f32 = 0.03;
const ACES_C: f32 = 2.43;
const ACES_D: f32 = 0.59;
const ACES_E: f32 = 0.14;

fn agx_inset_mul(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(dot(AGX_INSET_R, c), dot(AGX_INSET_G, c), dot(AGX_INSET_B, c));
}

fn agx_outset_mul(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(dot(AGX_OUTSET_R, c), dot(AGX_OUTSET_G, c), dot(AGX_OUTSET_B, c));
}

fn rescue_opponent_negative_luma_wgsl(c: vec3<f32>, luma_w: vec3<f32>) -> vec3<f32> {
    let min_ch = min(min(c.r, c.g), c.b);
    if (min_ch >= 0.0) {
        return c;
    }
    let peak = max(max(c.r, c.g), c.b);
    let y_raw = dot(luma_w, c);
    if (peak <= OPPONENT_RESCUE_EPS && y_raw <= OPPONENT_RESCUE_EPS) {
        return vec3<f32>(0.0);
    }
    let y_pos = max(y_raw, max(peak * OPPONENT_RESCUE_PEAK_FLOOR, OPPONENT_RESCUE_EPS));
    let alpha = y_pos / (y_pos + OPPONENT_RESCUE_MARGIN * (-min_ch));
    return max(vec3<f32>(y_pos) + (c - vec3<f32>(y_pos)) * alpha, vec3<f32>(0.0));
}

fn agx_hyperbolic_scalar(linear: f32) -> f32 {
    if (linear <= 0.0) {
        return 0.0;
    }
    let ev_rel = log2(max(linear, AGX_MIN_LOG_INPUT)) - AGX_PIVOT_EV;
    if (ev_rel <= AGX_MIN_EV_REL) {
        return 0.0;
    }
    let u = (ev_rel - AGX_MIN_EV_REL) / AGX_EV_SPAN;
    if (u < AGX_PIVOT_X) {
        let z = max(AGX_SLOPE * (AGX_PIVOT_X - u), 1.0e-12);
        let curved = z / pow(1.0 + pow(z / AGX_TOE_ASYMPTOTE, AGX_TOE_POWER), AGX_INV_TOE_POWER);
        return clamp(AGX_PIVOT_Y - curved, 0.0, 1.0);
    }
    let asymp = 1.0 - AGX_PIVOT_Y;
    let z = max(AGX_SLOPE * (u - AGX_PIVOT_X), 0.0);
    if (z <= 1.0e-12) {
        return AGX_PIVOT_Y;
    }
    let curved = z / pow(1.0 + pow(z / asymp, AGX_SHOULDER_POWER), AGX_INV_SHOULDER_POWER);
    return clamp(AGX_PIVOT_Y + curved, 0.0, 1.0);
}

fn agx_core_sigmoid(val_in: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        agx_hyperbolic_scalar(val_in.r),
        agx_hyperbolic_scalar(val_in.g),
        agx_hyperbolic_scalar(val_in.b)
    );
}

fn agx_tonemap_with_inset(val_in: vec3<f32>, inset_strength: f32) -> vec3<f32> {
    let pos = rescue_opponent_negative_luma_wgsl(val_in, vec3<f32>(LUMA_R, LUMA_G, LUMA_B));
    let s = clamp(inset_strength, 0.0, 1.0);
    if (s <= 1e-5) {
        return agx_core_sigmoid(pos);
    }
    let peak_in = max(max(pos.r, pos.g), pos.b);
    let min_in = min(min(pos.r, pos.g), pos.b);
    if (peak_in - min_in <= 1e-7) {
        return agx_core_sigmoid(pos);
    }

    let c_inset = mix(pos, agx_inset_mul(pos), s);
    let curved = agx_core_sigmoid(c_inset);
    let lin_curved = pow(max(curved, vec3<f32>(1.0e-12)), vec3<f32>(AGX_WORK_GAMMA));

    let peak_d = max(max(curved.r, curved.g), curved.b);
    let shoulder_atten = 1.0 - 0.55 * smoothstep(0.62, 0.96, peak_d);
    var outset_lin = max(mix(lin_curved, agx_outset_mul(lin_curved), s * shoulder_atten), vec3<f32>(0.0));
    let max_out = max(max(outset_lin.r, outset_lin.g), outset_lin.b);
    if (max_out > 1.0) {
        let y_out = min(get_luma(outset_lin), 1.0);
        outset_lin = mix(vec3<f32>(y_out), outset_lin, 1.0 / max_out);
    }
    let outset_srgb = clamp(pow(max(outset_lin, vec3<f32>(1.0e-12)), vec3<f32>(AGX_INV_WORK_GAMMA)), vec3<f32>(0.0), vec3<f32>(1.0));

    // Direct linear -> OKLab skips 6 pow() OETF->EOTF roundtrip calls per pixel.
    let ref_unit_lin = clamp(pos / max(peak_in, 1e-6), vec3<f32>(0.0), vec3<f32>(1.0));
    let lab_ref = linear_srgb_to_oklab(ref_unit_lin);
    let lab_out = srgb_to_oklab(outset_srgb);
    let c_ref = length(vec2<f32>(lab_ref.y, lab_ref.z));
    let c_out = length(vec2<f32>(lab_out.y, lab_out.z));
    if (c_ref > 1e-5 && c_out > 1e-5) {
        let dir_ref = vec2<f32>(lab_ref.y, lab_ref.z) / c_ref;
        let dir_out = vec2<f32>(lab_out.y, lab_out.z) / c_out;
        let align_w = s * smoothstep(0.18, 0.85, peak_in);
        let blended_dir = normalize(mix(dir_out, dir_ref, align_w));
        return gamut_safe_oklab_to_srgb(vec3<f32>(lab_out.x, blended_dir.x * c_out, blended_dir.y * c_out));
    }
    return outset_srgb;
}

fn sigmoid_scalar_wgsl(linear: f32) -> f32 {
    if (linear <= 0.0) {
        return 0.0;
    }
    let xc = pow(linear, SIGMOID_CONTRAST);
    return clamp(xc / (xc + SIGMOID_PIVOT_DENOM), 0.0, 1.0);
}

fn sigmoid_tonemap_with_luma_wgsl(val_in: vec3<f32>, _luma_w: vec3<f32>) -> vec3<f32> {
    let c = max(val_in, vec3<f32>(0.0));
    let p = vec3<f32>(sigmoid_scalar_wgsl(c.r), sigmoid_scalar_wgsl(c.g), sigmoid_scalar_wgsl(c.b));
    let c_max = max(max(c.r, c.g), c.b);
    let c_min = min(min(c.r, c.g), c.b);
    let span = c_max - c_min;
    if (span <= SIGMOID_CHROMA_EPS) {
        return p;
    }
    let p_max = max(max(p.r, p.g), p.b);
    if (c_max > SIGMOID_DESAT_MAX_PEAK) {
        return vec3<f32>(p_max);
    }
    let p_min = min(min(p.r, p.g), p.b);
    let atten = 1.0 / (1.0 + SIGMOID_DESAT_LINEAR * c_max + SIGMOID_DESAT_QUAD * c_max * c_max);
    let chroma_scale = ((p_max - p_min) / span) * atten;
    return clamp(vec3<f32>(p_max) - (vec3<f32>(c_max) - c) * chroma_scale, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn sigmoid_tonemap(val_in: vec3<f32>) -> vec3<f32> {
    return sigmoid_tonemap_with_luma_wgsl(val_in, vec3<f32>(LUMA_R, LUMA_G, LUMA_B));
}

// Gentle highlight-only (> 0.72) AgX inset + gamut compression for display-referred (is_raw == 0) RGB inputs.
fn apply_highlight_gamut_compression_agx(c: vec3<f32>, inset_strength: f32) -> vec3<f32> {
    let pos = rescue_opponent_negative_luma_wgsl(c, vec3<f32>(LUMA_R, LUMA_G, LUMA_B));
    let peak = max(max(pos.r, pos.g), pos.b);
    if (peak <= AGX_RGB_ROLLOFF_START) {
        return pos;
    }
    let s = clamp(inset_strength, 0.0, 1.0);
    let hi_t = smoothstep(AGX_RGB_ROLLOFF_START, AGX_RGB_ROLLOFF_FULL, peak) * s;
    let inset_pos = mix(pos, agx_inset_mul(pos), hi_t * 0.45);
    let adj_peak = max(max(inset_pos.r, inset_pos.g), inset_pos.b);
    if (adj_peak <= 1.0) {
        return inset_pos;
    }
    let ratio_rgb = inset_pos / adj_peak;
    let excess = adj_peak - 1.0;
    let desat_t = excess / (HIGHLIGHT_GAMUT_DESAT_SLOPE + excess);
    return mix(ratio_rgb, vec3<f32>(1.0), desat_t);
}

// Extended luminance-preserving Reinhard white point (`L_w = 4.0` linear = +2 EV above diffuse white,
// mapping `L_w -> 1.0` monotonically while preserving exact RGB hue ratios in midtones/highlights).
const REINHARD_EXTENDED_WHITE_POINT: f32 = 4.0;
const REINHARD_INV_WHITE_POINT_SQ: f32 = 1.0 / (REINHARD_EXTENDED_WHITE_POINT * REINHARD_EXTENDED_WHITE_POINT);
const REINHARD_LUMA_EPS: f32 = 1.0e-7;
const REINHARD_HUGE_SCALE_THRESHOLD: f32 = 1.0e18;
// Exact power-of-two downscale (`2^-16`) applied before dividing by `max_c > 1e18` so
// `1.0 / (max_c * 2^-16) >= 1.92e-34 >> f32::MIN_POSITIVE` never flushes to zero under GPU FTZ.
const REINHARD_HUGE_PRESCALE: f32 = 1.0 / 65536.0;
const REINHARD_F32_SIGN_MASK: u32 = 0x80000000u;
const REINHARD_F32_EXP_INF_BITS: u32 = 0x7F800000u;

fn reinhard_is_pos_inf_f32(v: f32) -> bool {
    return bitcast<u32>(v) == REINHARD_F32_EXP_INF_BITS;
}

// Bit-exact IEEE-754 sanitization: maps `NaN`, `-Inf`, and values `<= 0.0` to `0.0` while
// preserving positive finite floats and `+Inf` without relying on fast-math FP comparisons.
fn reinhard_sanitize_pos_channel(v: f32) -> f32 {
    let bits = bitcast<u32>(v);
    if ((bits & REINHARD_F32_SIGN_MASK) != 0u || bits > REINHARD_F32_EXP_INF_BITS || bits == 0u) {
        return 0.0;
    }
    return v;
}

fn reinhard_extended_scalar(luma: f32) -> f32 {
    let l = reinhard_sanitize_pos_channel(luma);
    if (l <= 0.0) {
        return 0.0;
    }
    if (reinhard_is_pos_inf_f32(l) || l >= REINHARD_EXTENDED_WHITE_POINT) {
        return 1.0;
    }
    return clamp((l * (1.0 + l * REINHARD_INV_WHITE_POINT_SQ)) / (1.0 + l), 0.0, 1.0);
}

fn reinhard_tonemap_with_luma(x_in: vec3<f32>, luma_w: vec3<f32>) -> vec3<f32> {
    let pos = vec3<f32>(
        reinhard_sanitize_pos_channel(x_in.r),
        reinhard_sanitize_pos_channel(x_in.g),
        reinhard_sanitize_pos_channel(x_in.b),
    );
    let inf_r = reinhard_is_pos_inf_f32(pos.r);
    let inf_g = reinhard_is_pos_inf_f32(pos.g);
    let inf_b = reinhard_is_pos_inf_f32(pos.b);
    if (inf_r || inf_g || inf_b) {
        var out_inf = vec3<f32>(0.0);
        if (inf_r) {
            out_inf.r = 1.0;
        }
        if (inf_g) {
            out_inf.g = 1.0;
        }
        if (inf_b) {
            out_inf.b = 1.0;
        }
        return out_inf;
    }
    let max_c = max(max(pos.r, pos.g), pos.b);
    if (max_c > REINHARD_HUGE_SCALE_THRESHOLD) {
        let s_pos = pos * REINHARD_HUGE_PRESCALE;
        let s_max = max_c * REINHARD_HUGE_PRESCALE;
        let rn = s_pos / s_max;
        let ln = dot(rn, luma_w);
        if (ln <= REINHARD_LUMA_EPS) {
            return vec3<f32>(0.0);
        }
        return clamp(rn / ln, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    let l_in = dot(pos, luma_w);
    if (l_in <= REINHARD_LUMA_EPS) {
        return vec3<f32>(0.0);
    }
    let l_out = reinhard_extended_scalar(l_in);
    let scaled = pos * (l_out / l_in);
    let peak_scaled = max(max(scaled.r, scaled.g), scaled.b);
    if (peak_scaled <= 1.0) {
        return clamp(scaled, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    let keep = clamp((1.0 - l_out) / max(peak_scaled - l_out, REINHARD_LUMA_EPS), 0.0, 1.0);
    return clamp(vec3<f32>(l_out) + (scaled - vec3<f32>(l_out)) * keep, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn reinhard_tonemap(x_in: vec3<f32>) -> vec3<f32> {
    return reinhard_tonemap_with_luma(x_in, vec3<f32>(LUMA_R, LUMA_G, LUMA_B));
}

fn aces_tonemap(x_in: vec3<f32>) -> vec3<f32> {
    let x = max(x_in, vec3<f32>(0.0));
    let num = x * (x * ACES_A + vec3<f32>(ACES_B));
    let den = x * (x * ACES_C + vec3<f32>(ACES_D)) + vec3<f32>(ACES_E);
    return clamp(num / den, vec3<f32>(0.0), vec3<f32>(1.0));
}
