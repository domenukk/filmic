/*! ---
name: multiscale_pyramid
description: "Shared 5-octave (L0..L4) Burt-Adelson separable LDS B3-spline log2-luminance & red-transmission pyramid driving LUT-accelerated 9-band EIGF Tone Equalizer, Wiener-gated multiplicative Clarity/Texture, and isotropic 3-bounce scene-linear Halation"
params:
  - PASS_MODE = i32 := 0
test-matrix:
  - { PASS_MODE: 0 }
  - { PASS_MODE: 1 }
  - { PASS_MODE: 2 }
  - { PASS_MODE: 3 }
--- */

//!include "./include/transfer_curves.tmpl.wgsl"

alias RgbaPixel = vec4<f32>;
alias PackedHalfRgba = vec2<u32>;

const FP16_MAX_FINITE: f32 = 65504.0;

fn pack_half_rgba(v: vec4<f32>) -> PackedHalfRgba {
    let clamped = clamp(v, vec4<f32>(-FP16_MAX_FINITE), vec4<f32>(FP16_MAX_FINITE));
    return vec2<u32>(pack2x16float(clamped.xy), pack2x16float(clamped.zw));
}

fn unpack_half_rgba(p: PackedHalfRgba) -> vec4<f32> {
    return vec4<f32>(unpack2x16float(p.x), unpack2x16float(p.y));
}

fn pack_two_f32(a: f32, b: f32) -> PackedHalfRgba {
    return vec2<u32>(bitcast<u32>(a), bitcast<u32>(b));
}

fn unpack_two_f32(p: PackedHalfRgba) -> vec2<f32> {
    return vec2<f32>(bitcast<f32>(p.x), bitcast<f32>(p.y));
}

const WG_WIDTH: u32 = 16u;
const WG_HEIGHT: u32 = 8u;
const WG_THREADS: u32 = WG_WIDTH * WG_HEIGHT;

const L0_APRON: i32 = 2;
const L0_TILE_W: u32 = 20u;
const L0_TILE_H: u32 = 12u;
const L0_TILE_ELEMS: u32 = L0_TILE_W * L0_TILE_H;
const L0_H_ELEMS: u32 = WG_WIDTH * L0_TILE_H;

// PASS_MODE == 1 stride-2 5-tap B3 downsample tile: (16*2 + 4) x (8*2 + 4) = 36x20 (720 * 12B -> vec4 11.25 KiB + horiz 16*20*16B = 5 KiB; use flat 3x f32 or 12 KiB total).
// Storing vec3 as 3 scalar arrays or compact vec4: 36*20*12B = 8,640 B + 16*20*12B = 3,840 B = 12,480 B (< 16 KiB!).
const DS_TILE_W: u32 = 36u;
const DS_TILE_H: u32 = 20u;
const DS_TILE_ELEMS: u32 = DS_TILE_W * DS_TILE_H;
const DS_H_ELEMS: u32 = WG_WIDTH * DS_TILE_H;

const EXP_APRON: i32 = 1;
const EXP_TILE_W: u32 = 18u;
const EXP_TILE_H: u32 = 10u;
const EXP_TILE_ELEMS: u32 = EXP_TILE_W * EXP_TILE_H;

const B3_W0: f32 = 0.375;
const B3_W1: f32 = 0.25;
const B3_W2: f32 = 0.0625;

const TENT_W0: f32 = 0.5;
const TENT_W1: f32 = 0.25;

const LOG_LUMA_FLOOR: f32 = 0.00006103515625;
const LN2_SQ: f32 = 0.4804530139;
const EIGF_EPSILON: f32 = 0.020;
const TONE_EQ_ACTIVE_EPS: f32 = 1.0e-5;
const TONE_EQ_INV_EDGE_SIGMA_EV: f32 = 1.0 / 0.70;
const TONE_EQ_EDGE_WEIGHT_FLOOR: f32 = 1.0e-6;
const TONE_EQ_SHADOW_PIVOT_EV: f32 = 1.20;
const TONE_EQ_INV_SHADOW_SPAN_EV: f32 = 1.0 / 4.30;
const TONE_EQ_SHADOW_MAX_EV: f32 = 2.25;
const TONE_EQ_HIGHLIGHT_START_EV: f32 = -2.25;
const TONE_EQ_INV_HIGHLIGHT_SPAN_EV: f32 = 1.0 / 3.00;
const TONE_EQ_HIGHLIGHT_MAX_EV: f32 = 1.10;
const TONE_EQ_MAX_DELTA_EV: f32 = 3.0;
const TONE_EQ_CHROMA_LIFT_START_EV: f32 = 0.15;
const TONE_EQ_INV_CHROMA_LIFT_SPAN_EV: f32 = 1.0 / 1.35;
const TONE_EQ_CHROMA_SHADOW_START_EV: f32 = 4.20;
const TONE_EQ_INV_CHROMA_SHADOW_SPAN_EV: f32 = 1.0 / 3.80;
const TONE_EQ_SHADOW_CHROMA_MAX_DESAT: f32 = 0.28;

const HALATION_TRANS_R: f32 = 0.75;
const HALATION_TRANS_G: f32 = 0.22;
const HALATION_TRANS_B: f32 = 0.03;
const HALATION_KNEE_THRESHOLD: f32 = 0.55;
const HALATION_KNEE_SOFTNESS: f32 = 0.35;
const HALATION_APPLY_GAIN: f32 = 0.72;

const CLARITY_WIENER_K: f32 = 6.0;
const CLARITY_MIN_LUMA_FOR_LOG_VAR: f32 = 0.008;
const CLARITY_DETAIL_SIGMA_EV: f32 = 1.15;
const CLARITY_GAIN_SCALE: f32 = 0.85;

const SUB_MODE_OPTICAL_MIST: u32 = 1u;
const MODE_BIT_HAL_ENERGY_CONSERVING: u32 = 1u;
const MODE_BIT_NEG_SCAN: u32 = 2u;
const PYR_NEG_MIN_TRANS: f32 = 1.0e-4;
const PYR_NEG_INV_LN_10: f32 = 0.43429448;
const PYR_NEG_LN_10: f32 = 2.30258509;

// Precomputed 33-entry (32-interval, 0.25 EV step over [-8.0, 0.0]) exact 9-band Gaussian EIGF
// response table replacing 9 exp() calls per pixel (max interpolation error <= 6.1e-4 EV).
const EIGF_LUT_INTERVALS_F32: f32 = 32.0;
const EIGF_LUT_STEP_INV: f32 = 4.0;
const EIGF_LUT_MAX_IDX: u32 = 31u;
const EIGF_LUT: array<f32, 33> = array<f32, 33>(
    1.2671235, 1.2464482, 1.2215642, 1.1920918, 1.1578083, 1.1186894, 1.0749156, 1.0268399,
    0.9749274, 0.9196897, 0.8616350, 0.8012430, 0.7389636, 0.6752311, 0.6104843, 0.5451843,
    0.4798205, 0.4148969, 0.3508965, 0.2882291, 0.2271805, 0.1678837, 0.1103362, 0.0544669,
    0.0002409, -0.0522339, -0.1026399, -0.1504572, -0.1950485, -0.2357929, -0.2722175, -0.3040827,
    -0.3314016,
);

struct MultiscalePyramidUniforms {
    // [src_w, src_h, dst_w, dst_h]
    dims: vec4<u32>,
    // [domain_mode (0=lin, 1=srgb_oetf, 2=log2), is_top_seed, sub_mode (0=luma_hal, 1=rgb_mist), mode_bits]
    flags: vec4<u32>,
    // [luma_r, luma_g, luma_b, eigf_blend_w]
    luma_and_eigf: vec4<f32>,
    // [hal_bounce_w, detail_band_w, top_hal_seed_w, ltm_strength]
    weights_and_ltm: vec4<f32>,
    // [clarity, halation_amount, noise_a, noise_b]
    grade_and_noise: vec4<f32>,
    // [hal_tint_r, hal_tint_g, hal_tint_b, halation_exposure_gain]
    halation_tint: vec4<f32>,
    // [tone_eq_shadows, tone_eq_highlights, inv_edge_sigma_ev, unused]
    tone_eq_controls: vec4<f32>,
    // [mist_cur_w_r, mist_cur_w_g, mist_cur_w_b, mist_scatter_fraction]
    mist_cur_weights: vec4<f32>,
    // [mist_top_w_r, mist_top_w_g, mist_top_w_b, unused]
    mist_top_weights: vec4<f32>,
    // [neg_dmin_r, neg_dmin_g, neg_dmin_b, neg_density_offset]
    neg_dmin_and_offset: vec4<f32>,
    // [neg_d_max, neg_paper_gamma, neg_print_exposure, neg_paper_toe]
    neg_curve_params: vec4<f32>,
    // [neg_paper_shoulder, 0, 0, 0]
    neg_extra_params: vec4<f32>,
}

//!if PASS_MODE == 0 || PASS_MODE == 3
@group(0) @binding(0) var<storage, read> src_a: array<RgbaPixel>;
//!else
@group(0) @binding(0) var<storage, read> src_a: array<PackedHalfRgba>;
//!endif
@group(0) @binding(1) var<storage, read> src_b: array<PackedHalfRgba>;
@group(0) @binding(2) var<storage, read> src_c: array<PackedHalfRgba>;
//!if PASS_MODE == 3
@group(0) @binding(3) var<storage, read_write> dst_a: array<RgbaPixel>;
//!else
@group(0) @binding(3) var<storage, read_write> dst_a: array<PackedHalfRgba>;
//!endif
@group(0) @binding(4) var<storage, read_write> dst_b: array<PackedHalfRgba>;
@group(0) @binding(5) var<uniform> params: MultiscalePyramidUniforms;

fn tent_weight(k: i32) -> f32 {
    if (k == 0) {
        return TENT_W0;
    }
    return TENT_W1;
}

fn clamp_idx(x: i32, y: i32, w: u32, h: u32) -> u32 {
    let mx = max(i32(w) - 1, 0);
    let my = max(i32(h) - 1, 0);
    return u32(clamp(y, 0, my)) * w + u32(clamp(x, 0, mx));
}

fn apply_pyramid_neg_scan_linear(rgb_lin: vec3<f32>) -> vec3<f32> {
    if ((params.flags.w & MODE_BIT_NEG_SCAN) == 0u) {
        return rgb_lin;
    }
    let d_max = max(params.neg_curve_params.x, 0.05);
    let gamma = clamp(params.neg_curve_params.y, 0.1, 8.0);
    let exposure = max(params.neg_curve_params.z, 1.0e-4);
    let toe = clamp(params.neg_curve_params.w, 0.0, 1.0);
    let shoulder = clamp(params.neg_extra_params.x, 0.0, 2.0);
    let r_black = exposure * exp(PYR_NEG_LN_10 * (-gamma * d_max));
    let black_sub = r_black * (1.0 - toe);
    let inv_toe_span = 1.0 / max(1.0 - black_sub, 1.0e-4);
    let dmin = max(params.neg_dmin_and_offset.xyz, vec3<f32>(PYR_NEG_MIN_TRANS));
    let t_norm = clamp(max(rgb_lin, vec3<f32>(0.0)) / dmin, vec3<f32>(PYR_NEG_MIN_TRANS), vec3<f32>(1.0));
    let d_neg = max(-log(t_norm) * PYR_NEG_INV_LN_10 - vec3<f32>(params.neg_dmin_and_offset.w), vec3<f32>(0.0));
    let r_raw = exposure * exp(PYR_NEG_LN_10 * gamma * (d_neg - vec3<f32>(d_max)));
    let r_toe = max(r_raw - vec3<f32>(black_sub), vec3<f32>(0.0)) * inv_toe_span;
    var pos_lin = max(r_toe, vec3<f32>(0.0));
    if (shoulder > 1.0e-6) {
        pos_lin = max(((1.0 + shoulder) * r_toe) / (vec3<f32>(1.0) + shoulder * r_toe), vec3<f32>(0.0));
    }
    if (params.flags.x == 1u) {
        return clamp(pos_lin, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    return pos_lin;
}

fn decode_to_linear(rgb: vec3<f32>, domain_mode: u32) -> vec3<f32> {
    var lin = rgb;
    if (domain_mode == 1u) {
        lin = vec3<f32>(iec_eotf_ext_ch(rgb.r), iec_eotf_ext_ch(rgb.g), iec_eotf_ext_ch(rgb.b));
    } else if (domain_mode == 2u) {
        lin = max(exp2(max(rgb, vec3<f32>(0.0))) - vec3<f32>(1.0), vec3<f32>(0.0));
    }
    return apply_pyramid_neg_scan_linear(lin);
}

fn encode_from_linear(lin: vec3<f32>, domain_mode: u32) -> vec3<f32> {
    if (domain_mode == 1u) {
        return vec3<f32>(iec_oetf_ext_ch(lin.r), iec_oetf_ext_ch(lin.g), iec_oetf_ext_ch(lin.b));
    }
    if (domain_mode == 2u) {
        return log2(max(lin, vec3<f32>(0.0)) + vec3<f32>(1.0));
    }
    return lin;
}

// Complement-form EIGF coefficients (c, b) = (1 - a, (1 - a) * mu) computed directly from
// non-negative local variance so `pack2x16float` preserves full 11-bit significand precision
// both on flat shadows (var -> 0, c = 1) and at sharp specular edges (var >> eps, c -> 0) without
// `m2 - mu^2` or `1 - a` catastrophic cancellation. Evaluates `a * l + b = l + (b - c * l)`.
fn eigf_cb_from_mean_var(mu: f32, variance: f32) -> vec2<f32> {
    let safe_var = max(variance, 0.0);
    let one_minus_a = EIGF_EPSILON / (safe_var + EIGF_EPSILON);
    return vec2<f32>(one_minus_a, one_minus_a * mu);
}

//!if PASS_MODE == 0
var<workgroup> shared_l0: array<array<vec4<f32>, L0_TILE_W>, L0_TILE_H>;
var<workgroup> shared_l0_h: array<array<vec3<f32>, WG_WIDTH>, L0_TILE_H>;

const HAL_BOOST_FLOOR: f32 = 0.36;
const HAL_BOOST_RATE: f32 = 2.40;
const HAL_BOOST_SCALE: f32 = 0.95;
const HAL_BOOST_MAX_DX: f32 = 1.50;

fn apply_pre_halation_boost_ch(v: f32, boost: f32) -> f32 {
    if (v <= HAL_BOOST_FLOOR) {
        return v;
    }
    let dx = clamp(v - HAL_BOOST_FLOOR, 0.0, HAL_BOOST_MAX_DX);
    let adx = HAL_BOOST_RATE * dx;
    return v + max(boost * HAL_BOOST_SCALE * (exp(adx) - adx - 1.0), 0.0);
}

fn apply_pre_halation_highlight_boost_wgsl(pos: vec3<f32>, raw_boost: f32) -> vec3<f32> {
    let b = clamp(raw_boost, 0.0, 1.0);
    if (b <= 0.0) {
        return pos;
    }
    return vec3<f32>(
        apply_pre_halation_boost_ch(pos.r, b),
        apply_pre_halation_boost_ch(pos.g, b),
        apply_pre_halation_boost_ch(pos.b, b)
    );
}

fn eval_l0_sample(px_coords: vec2<i32>) -> vec4<f32> {
    let idx = clamp_idx(px_coords.x, px_coords.y, params.dims.x, params.dims.y);
    let lin = decode_to_linear(src_a[idx].rgb, params.flags.x);
    let pos = max(lin, vec3<f32>(0.0));
    let y_lin = dot(params.luma_and_eigf.xyz, pos);
    let l_val = log2(max(y_lin, LOG_LUMA_FLOOR));
    var hal_gain = 1.0;
    if (params.halation_tint.w > 1.0e-4) {
        hal_gain = params.halation_tint.w;
    }
    let hal_pos = apply_pre_halation_highlight_boost_wgsl(pos, params.neg_extra_params.y);
    let e_trans = (HALATION_TRANS_R * hal_pos.r + HALATION_TRANS_G * hal_pos.g + HALATION_TRANS_B * hal_pos.b) * hal_gain;
    let ex = max(e_trans - HALATION_KNEE_THRESHOLD, 0.0);
    let h_val = ((ex * ex) / (ex + HALATION_KNEE_SOFTNESS)) / hal_gain;
    return vec4<f32>(l_val, 0.0, h_val, y_lin);
}

fn l0_shifted_moments(ty: u32, tx: u32, l_anchor: f32) -> vec3<f32> {
    let sample = shared_l0[ty][tx];
    let dl = sample.x - l_anchor;
    return vec3<f32>(dl, dl * dl, sample.z);
}
//!endif

//!if PASS_MODE == 1
var<workgroup> shared_ds_x: array<f32, DS_TILE_ELEMS>;
var<workgroup> shared_ds_y: array<f32, DS_TILE_ELEMS>;
var<workgroup> shared_ds_z: array<f32, DS_TILE_ELEMS>;
var<workgroup> shared_ds_hx: array<f32, DS_H_ELEMS>;
var<workgroup> shared_ds_hy: array<f32, DS_H_ELEMS>;
var<workgroup> shared_ds_hz: array<f32, DS_H_ELEMS>;

fn ds_shifted_m2(idx: u32, mu_anchor: f32) -> f32 {
    let dl = shared_ds_x[idx] - mu_anchor;
    return shared_ds_y[idx] + dl * dl;
}
//!endif

//!if PASS_MODE == 2
var<workgroup> shared_exp: array<array<vec4<f32>, EXP_TILE_W>, EXP_TILE_H>;
var<workgroup> shared_coarse_l: array<array<f32, EXP_TILE_W>, EXP_TILE_H>;

fn edge_stop_weight(dl: f32, inv_sigma_r: f32) -> f32 {
    let d = dl * inv_sigma_r;
    let inv = 1.0 / (1.0 + d * d);
    return inv * inv;
}

fn read_coarse_state(cx: i32, cy: i32) -> vec4<f32> {
    let raw = unpack_half_rgba(src_a[clamp_idx(cx, cy, params.dims.x, params.dims.y)]);
    if (params.flags.y == 1u) {
        let cb = eigf_cb_from_mean_var(raw.x, raw.y);
        return vec4<f32>(cb.x, cb.y, raw.z * params.weights_and_ltm.z, 0.0);
    }
    return raw;
}

fn sample_coarse_expand_edge_aware(fx: f32, fy: f32, l_ref: f32, inv_sigma_r: f32) -> vec4<f32> {
    let bx = floor(fx);
    let by = floor(fy);
    let ix = i32(bx);
    let iy = i32(by);
    let tx = fx - bx;
    let ty = fy - by;
    let wx0 = 1.0 - tx;
    let wy0 = 1.0 - ty;
    let c00 = read_coarse_state(ix, iy);
    let c10 = read_coarse_state(ix + 1, iy);
    let c01 = read_coarse_state(ix, iy + 1);
    let c11 = read_coarse_state(ix + 1, iy + 1);

    let w00 = (wx0 * wy0) * edge_stop_weight(c00.y - c00.x * l_ref, inv_sigma_r);
    let w10 = (tx * wy0) * edge_stop_weight(c10.y - c10.x * l_ref, inv_sigma_r);
    let w01 = (wx0 * ty) * edge_stop_weight(c01.y - c01.x * l_ref, inv_sigma_r);
    let w11 = (tx * ty) * edge_stop_weight(c11.y - c11.x * l_ref, inv_sigma_r);
    let w_sum = w00 + w10 + w01 + w11;
    var cb_up = vec2<f32>(0.0, 0.0);
    if (w_sum > TONE_EQ_EDGE_WEIGHT_FLOOR) {
        cb_up = (c00.xy * w00 + c10.xy * w10 + c01.xy * w01 + c11.xy * w11) / w_sum;
    }
    let zw_up = mix(mix(c00.zw, c10.zw, tx), mix(c01.zw, c11.zw, tx), ty);
    return vec4<f32>(cb_up.x, cb_up.y, zw_up.x, zw_up.y);
}

fn sample_coarse_luma_bilinear(fx: f32, fy: f32) -> f32 {
    let bx = floor(fx);
    let by = floor(fy);
    let ix = i32(bx);
    let iy = i32(by);
    let tx = fx - bx;
    let ty = fy - by;
    let w = params.dims.x;
    let h = params.dims.y;
    if (params.flags.y == 1u) {
        let a00 = unpack2x16float(src_a[clamp_idx(ix, iy, w, h)].x).x;
        let a10 = unpack2x16float(src_a[clamp_idx(ix + 1, iy, w, h)].x).x;
        let a01 = unpack2x16float(src_a[clamp_idx(ix, iy + 1, w, h)].x).x;
        let a11 = unpack2x16float(src_a[clamp_idx(ix + 1, iy + 1, w, h)].x).x;
        return mix(mix(a00, a10, tx), mix(a01, a11, tx), ty);
    }
    let l00 = unpack2x16float(src_c[clamp_idx(ix, iy, w, h)].x).x;
    let l10 = unpack2x16float(src_c[clamp_idx(ix + 1, iy, w, h)].x).x;
    let l01 = unpack2x16float(src_c[clamp_idx(ix, iy + 1, w, h)].x).x;
    let l11 = unpack2x16float(src_c[clamp_idx(ix + 1, iy + 1, w, h)].x).x;
    return mix(mix(l00, l10, tx), mix(l01, l11, tx), ty);
}
//!endif

//!if PASS_MODE == 3
fn smoothstep01(x: f32) -> f32 {
    let t = clamp(x, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn evaluate_9band_eigf_ev(l_base: f32, strength: f32) -> f32 {
    let l = clamp(l_base, -8.0, 0.0);
    let pos = clamp((l + 8.0) * EIGF_LUT_STEP_INV, 0.0, EIGF_LUT_INTERVALS_F32);
    let idx = min(u32(floor(pos)), EIGF_LUT_MAX_IDX);
    let frac = pos - f32(idx);
    return strength * mix(EIGF_LUT[idx], EIGF_LUT[idx + 1u], frac);
}

fn evaluate_tone_eq_ev(l_base: f32, ltm_strength: f32, shadows: f32, highlights: f32) -> f32 {
    var delta_ev = 0.0;
    if (ltm_strength > 0.0) {
        delta_ev += evaluate_9band_eigf_ev(l_base, ltm_strength);
    }
    if (abs(shadows) > TONE_EQ_ACTIVE_EPS) {
        let u_sh = (-l_base - TONE_EQ_SHADOW_PIVOT_EV) * TONE_EQ_INV_SHADOW_SPAN_EV;
        delta_ev += shadows * TONE_EQ_SHADOW_MAX_EV * smoothstep01(u_sh);
    }
    if (highlights > TONE_EQ_ACTIVE_EPS) {
        let u_hi = (l_base - TONE_EQ_HIGHLIGHT_START_EV) * TONE_EQ_INV_HIGHLIGHT_SPAN_EV;
        delta_ev -= highlights * TONE_EQ_HIGHLIGHT_MAX_EV * smoothstep01(u_hi);
    }
    return clamp(delta_ev, -TONE_EQ_MAX_DELTA_EV, TONE_EQ_MAX_DELTA_EV);
}
//!endif

@compute @workgroup_size(WG_WIDTH, WG_HEIGHT, 1)
fn main(
    @builtin(global_invocation_id) global_id: vec3<u32>,
    @builtin(local_invocation_id) local_id: vec3<u32>,
    @builtin(workgroup_id) workgroup_id: vec3<u32>
) {
//!if PASS_MODE == 0
    let origin = vec2<i32>(i32(workgroup_id.x * WG_WIDTH) - L0_APRON, i32(workgroup_id.y * WG_HEIGHT) - L0_APRON);
    let tid = local_id.y * WG_WIDTH + local_id.x;
    if (params.flags.z == SUB_MODE_OPTICAL_MIST) {
        for (var i: u32 = tid; i < L0_TILE_ELEMS; i += WG_THREADS) {
            let ty = i / L0_TILE_W;
            let tx = i % L0_TILE_W;
            let tc = origin + vec2<i32>(i32(tx), i32(ty));
            let s_idx = clamp_idx(tc.x, tc.y, params.dims.x, params.dims.y);
            let pos = apply_pre_halation_highlight_boost_wgsl(
                max(decode_to_linear(src_a[s_idx].rgb, params.flags.x), vec3<f32>(0.0)),
                params.neg_extra_params.y
            );
            shared_l0[ty][tx] = vec4<f32>(pos, 0.0);
        }
        workgroupBarrier();
        for (var i: u32 = tid; i < L0_H_ELEMS; i += WG_THREADS) {
            let ty = i / WG_WIDTH;
            let lx_h = i % WG_WIDTH;
            let cx = lx_h + u32(L0_APRON);
            shared_l0_h[ty][lx_h] = B3_W2 * (shared_l0[ty][cx - 2u].xyz + shared_l0[ty][cx + 2u].xyz)
                + B3_W1 * (shared_l0[ty][cx - 1u].xyz + shared_l0[ty][cx + 1u].xyz)
                + B3_W0 * shared_l0[ty][cx].xyz;
        }
        workgroupBarrier();
        if (global_id.x >= params.dims.z || global_id.y >= params.dims.w) {
            return;
        }
        let lx_m = local_id.x;
        let ly_m = local_id.y + u32(L0_APRON);
        let sm_rgb = B3_W2 * (shared_l0_h[ly_m - 2u][lx_m] + shared_l0_h[ly_m + 2u][lx_m])
            + B3_W1 * (shared_l0_h[ly_m - 1u][lx_m] + shared_l0_h[ly_m + 1u][lx_m])
            + B3_W0 * shared_l0_h[ly_m][lx_m];
        let m_base = (global_id.y * params.dims.z + global_id.x) * 2u;
        dst_b[m_base] = pack_two_f32(sm_rgb.r, sm_rgb.g);
        dst_b[m_base + 1u] = pack_two_f32(sm_rgb.b, 0.0);
        return;
    }
    for (var i: u32 = tid; i < L0_TILE_ELEMS; i += WG_THREADS) {
        let ty = i / L0_TILE_W;
        let tx = i % L0_TILE_W;
        shared_l0[ty][tx] = eval_l0_sample(origin + vec2<i32>(i32(tx), i32(ty)));
    }
    workgroupBarrier();

    // Separable horizontal 5-tap B3-spline on 16x12 anchored at l_anchor (Welford/Chan total variance).
    let l_anchor = shared_l0[0u][0u].x;
    for (var i: u32 = tid; i < L0_H_ELEMS; i += WG_THREADS) {
        let ty = i / WG_WIDTH;
        let lx = i % WG_WIDTH;
        let cx = lx + u32(L0_APRON);
        shared_l0_h[ty][lx] = B3_W2 * (l0_shifted_moments(ty, cx - 2u, l_anchor) + l0_shifted_moments(ty, cx + 2u, l_anchor))
            + B3_W1 * (l0_shifted_moments(ty, cx - 1u, l_anchor) + l0_shifted_moments(ty, cx + 1u, l_anchor))
            + B3_W0 * l0_shifted_moments(ty, cx, l_anchor);
    }
    workgroupBarrier();

    if (global_id.x >= params.dims.z || global_id.y >= params.dims.w) {
        return;
    }
    let lx = local_id.x;
    let ly = local_id.y + u32(L0_APRON);
    let center = shared_l0[ly][lx + u32(L0_APRON)];
    let acc = B3_W2 * (shared_l0_h[ly - 2u][lx] + shared_l0_h[ly + 2u][lx])
        + B3_W1 * (shared_l0_h[ly - 1u][lx] + shared_l0_h[ly + 1u][lx])
        + B3_W0 * shared_l0_h[ly][lx];
    let out_mu = l_anchor + acc.x;
    let out_var = max(acc.y - acc.x * acc.x, 0.0);
    let out_idx = global_id.y * params.dims.z + global_id.x;
    dst_a[out_idx] = pack_two_f32(center.x, center.w);
    dst_b[out_idx] = pack_half_rgba(vec4<f32>(out_mu, out_var, acc.z, center.x));
//!elif PASS_MODE == 1
    // Cooperative 36x20 LDS tile + separable 5+5 B3-spline downsample preserving exact total variance.
    let src_origin_x = i32(workgroup_id.x * WG_WIDTH * 2u) - 2;
    let src_origin_y = i32(workgroup_id.y * WG_HEIGHT * 2u) - 2;
    let tid = local_id.y * WG_WIDTH + local_id.x;
    if (params.flags.z == SUB_MODE_OPTICAL_MIST) {
        for (var i: u32 = tid; i < DS_TILE_ELEMS; i += WG_THREADS) {
            let ty = i / DS_TILE_W;
            let tx = i % DS_TILE_W;
            let s_base = clamp_idx(src_origin_x + i32(tx), src_origin_y + i32(ty), params.dims.x, params.dims.y) * 2u;
            let rg = unpack_two_f32(src_a[s_base]);
            let bz = unpack_two_f32(src_a[s_base + 1u]);
            shared_ds_x[i] = rg.x;
            shared_ds_y[i] = rg.y;
            shared_ds_z[i] = bz.x;
        }
        workgroupBarrier();
        for (var i: u32 = tid; i < DS_H_ELEMS; i += WG_THREADS) {
            let ty = i / WG_WIDTH;
            let lx_h = i % WG_WIDTH;
            let base = ty * DS_TILE_W + lx_h * 2u + 2u;
            shared_ds_hx[i] = B3_W2 * (shared_ds_x[base - 2u] + shared_ds_x[base + 2u])
                + B3_W1 * (shared_ds_x[base - 1u] + shared_ds_x[base + 1u])
                + B3_W0 * shared_ds_x[base];
            shared_ds_hy[i] = B3_W2 * (shared_ds_y[base - 2u] + shared_ds_y[base + 2u])
                + B3_W1 * (shared_ds_y[base - 1u] + shared_ds_y[base + 1u])
                + B3_W0 * shared_ds_y[base];
            shared_ds_hz[i] = B3_W2 * (shared_ds_z[base - 2u] + shared_ds_z[base + 2u])
                + B3_W1 * (shared_ds_z[base - 1u] + shared_ds_z[base + 1u])
                + B3_W0 * shared_ds_z[base];
        }
        workgroupBarrier();
        if (global_id.x >= params.dims.z || global_id.y >= params.dims.w) {
            return;
        }
        let lx_m = local_id.x;
        let cy_m = local_id.y * 2u + 2u;
        let m2 = (cy_m - 2u) * WG_WIDTH + lx_m;
        let m1 = (cy_m - 1u) * WG_WIDTH + lx_m;
        let m0 = cy_m * WG_WIDTH + lx_m;
        let p1 = (cy_m + 1u) * WG_WIDTH + lx_m;
        let p2 = (cy_m + 2u) * WG_WIDTH + lx_m;
        let out_r = B3_W2 * (shared_ds_hx[m2] + shared_ds_hx[p2]) + B3_W1 * (shared_ds_hx[m1] + shared_ds_hx[p1]) + B3_W0 * shared_ds_hx[m0];
        let out_g = B3_W2 * (shared_ds_hy[m2] + shared_ds_hy[p2]) + B3_W1 * (shared_ds_hy[m1] + shared_ds_hy[p1]) + B3_W0 * shared_ds_hy[m0];
        let out_b = B3_W2 * (shared_ds_hz[m2] + shared_ds_hz[p2]) + B3_W1 * (shared_ds_hz[m1] + shared_ds_hz[p1]) + B3_W0 * shared_ds_hz[m0];
        let d_base = (global_id.y * params.dims.z + global_id.x) * 2u;
        dst_a[d_base] = pack_two_f32(out_r, out_g);
        dst_a[d_base + 1u] = pack_two_f32(out_b, 0.0);
        return;
    }
    for (var i: u32 = tid; i < DS_TILE_ELEMS; i += WG_THREADS) {
        let ty = i / DS_TILE_W;
        let tx = i % DS_TILE_W;
        let s = unpack_half_rgba(src_a[clamp_idx(src_origin_x + i32(tx), src_origin_y + i32(ty), params.dims.x, params.dims.y)]).xyz;
        shared_ds_x[i] = s.x;
        shared_ds_y[i] = max(s.y, 0.0);
        shared_ds_z[i] = s.z;
    }
    workgroupBarrier();

    let mu_anchor = shared_ds_x[0u];
    for (var i: u32 = tid; i < DS_H_ELEMS; i += WG_THREADS) {
        let ty = i / WG_WIDTH;
        let lx = i % WG_WIDTH;
        let base = ty * DS_TILE_W + lx * 2u + 2u;
        shared_ds_hx[i] = B3_W2 * (shared_ds_x[base - 2u] + shared_ds_x[base + 2u])
            + B3_W1 * (shared_ds_x[base - 1u] + shared_ds_x[base + 1u])
            + B3_W0 * shared_ds_x[base] - mu_anchor;
        shared_ds_hy[i] = B3_W2 * (ds_shifted_m2(base - 2u, mu_anchor) + ds_shifted_m2(base + 2u, mu_anchor))
            + B3_W1 * (ds_shifted_m2(base - 1u, mu_anchor) + ds_shifted_m2(base + 1u, mu_anchor))
            + B3_W0 * ds_shifted_m2(base, mu_anchor);
        shared_ds_hz[i] = B3_W2 * (shared_ds_z[base - 2u] + shared_ds_z[base + 2u])
            + B3_W1 * (shared_ds_z[base - 1u] + shared_ds_z[base + 1u])
            + B3_W0 * shared_ds_z[base];
    }
    workgroupBarrier();

    if (global_id.x >= params.dims.z || global_id.y >= params.dims.w) {
        return;
    }
    let lx = local_id.x;
    let cy = local_id.y * 2u + 2u;
    let i_m2 = (cy - 2u) * WG_WIDTH + lx;
    let i_m1 = (cy - 1u) * WG_WIDTH + lx;
    let i_0 = cy * WG_WIDTH + lx;
    let i_p1 = (cy + 1u) * WG_WIDTH + lx;
    let i_p2 = (cy + 2u) * WG_WIDTH + lx;
    let ad = B3_W2 * (shared_ds_hx[i_m2] + shared_ds_hx[i_p2])
        + B3_W1 * (shared_ds_hx[i_m1] + shared_ds_hx[i_p1])
        + B3_W0 * shared_ds_hx[i_0];
    let am2 = B3_W2 * (shared_ds_hy[i_m2] + shared_ds_hy[i_p2])
        + B3_W1 * (shared_ds_hy[i_m1] + shared_ds_hy[i_p1])
        + B3_W0 * shared_ds_hy[i_0];
    let az = B3_W2 * (shared_ds_hz[i_m2] + shared_ds_hz[i_p2])
        + B3_W1 * (shared_ds_hz[i_m1] + shared_ds_hz[i_p1])
        + B3_W0 * shared_ds_hz[i_0];
    let out_mu = mu_anchor + ad;
    let out_var = max(am2 - ad * ad, 0.0);
    dst_a[global_id.y * params.dims.z + global_id.x] = pack_half_rgba(vec4<f32>(out_mu, out_var, az, out_mu));
//!elif PASS_MODE == 2
    let origin = vec2<i32>(i32(workgroup_id.x * WG_WIDTH) - EXP_APRON, i32(workgroup_id.y * WG_HEIGHT) - EXP_APRON);
    let max_dx = max(i32(params.dims.z) - 1, 0);
    let max_dy = max(i32(params.dims.w) - 1, 0);
    let tid = local_id.y * WG_WIDTH + local_id.x;
    if (params.flags.z == SUB_MODE_OPTICAL_MIST) {
        var top_scale = vec3<f32>(1.0);
        if (params.flags.y == 1u) {
            top_scale = params.mist_top_weights.xyz;
        }
        let cw = params.dims.x;
        let ch = params.dims.y;
        for (var i: u32 = tid; i < EXP_TILE_ELEMS; i += WG_THREADS) {
            let ty = i / EXP_TILE_W;
            let tx = i % EXP_TILE_W;
            let cx = clamp(origin.x + i32(tx), 0, max_dx);
            let cy = clamp(origin.y + i32(ty), 0, max_dy);
            let fx = f32(cx) * 0.5 - 0.25;
            let fy = f32(cy) * 0.5 - 0.25;
            let bx = floor(fx);
            let by = floor(fy);
            let ix = i32(bx);
            let iy = i32(by);
            let i00 = clamp_idx(ix, iy, cw, ch) * 2u;
            let i10 = clamp_idx(ix + 1, iy, cw, ch) * 2u;
            let i01 = clamp_idx(ix, iy + 1, cw, ch) * 2u;
            let i11 = clamp_idx(ix + 1, iy + 1, cw, ch) * 2u;
            let c00 = vec3<f32>(unpack_two_f32(src_a[i00]), unpack_two_f32(src_a[i00 + 1u]).x);
            let c10 = vec3<f32>(unpack_two_f32(src_a[i10]), unpack_two_f32(src_a[i10 + 1u]).x);
            let c01 = vec3<f32>(unpack_two_f32(src_a[i01]), unpack_two_f32(src_a[i01 + 1u]).x);
            let c11 = vec3<f32>(unpack_two_f32(src_a[i11]), unpack_two_f32(src_a[i11 + 1u]).x);
            let up_rgb = mix(mix(c00, c10, fx - bx), mix(c01, c11, fx - bx), fy - by) * top_scale;
            shared_exp[ty][tx] = vec4<f32>(up_rgb, 0.0);
        }
        workgroupBarrier();
        if (global_id.x >= params.dims.z || global_id.y >= params.dims.w) {
            return;
        }
        let lx_m = i32(local_id.x) + EXP_APRON;
        let ly_m = i32(local_id.y) + EXP_APRON;
        var sm_rgb = vec3<f32>(0.0);
        for (var ky: i32 = -1; ky <= 1; ky += 1) {
            let wy = tent_weight(ky);
            for (var kx: i32 = -1; kx <= 1; kx += 1) {
                sm_rgb += shared_exp[u32(ly_m + ky)][u32(lx_m + kx)].xyz * (wy * tent_weight(kx));
            }
        }
        let m_idx = (global_id.y * params.dims.z + global_id.x) * 2u;
        let cur_rgb = vec3<f32>(unpack_two_f32(src_b[m_idx]), unpack_two_f32(src_b[m_idx + 1u]).x);
        let acc_rgb = sm_rgb + cur_rgb * params.mist_cur_weights.xyz;
        dst_a[m_idx] = pack_two_f32(acc_rgb.r, acc_rgb.g);
        dst_a[m_idx + 1u] = pack_two_f32(acc_rgb.b, 0.0);
        return;
    }
    var inv_sigma_r = TONE_EQ_INV_EDGE_SIGMA_EV;
    if (params.tone_eq_controls.z > 0.0) {
        inv_sigma_r = params.tone_eq_controls.z;
    }
    for (var i: u32 = tid; i < EXP_TILE_ELEMS; i += WG_THREADS) {
        let ty = i / EXP_TILE_W;
        let tx = i % EXP_TILE_W;
        let cx = clamp(origin.x + i32(tx), 0, max_dx);
        let cy = clamp(origin.y + i32(ty), 0, max_dy);
        let fx = f32(cx) * 0.5;
        let fy = f32(cy) * 0.5;
        let l_ref_tile = unpack2x16float(src_b[u32(cy) * params.dims.z + u32(cx)].y).y;
        shared_exp[ty][tx] = sample_coarse_expand_edge_aware(fx, fy, l_ref_tile, inv_sigma_r);
        shared_coarse_l[ty][tx] = sample_coarse_luma_bilinear(fx, fy);
    }
    workgroupBarrier();

    if (global_id.x >= params.dims.z || global_id.y >= params.dims.w) {
        return;
    }
    let out_idx = global_id.y * params.dims.z + global_id.x;
    let cur = unpack_half_rgba(src_b[out_idx]);
    let l_ref = cur.w;
    let lx = i32(local_id.x) + EXP_APRON;
    let ly = i32(local_id.y) + EXP_APRON;
    var cb_acc = vec2<f32>(0.0);
    var cb_w_sum = 0.0;
    var sm_h = 0.0;
    var sm_d = 0.0;
    var sm_l = 0.0;
    for (var ky: i32 = -1; ky <= 1; ky += 1) {
        let wy = tent_weight(ky);
        for (var kx: i32 = -1; kx <= 1; kx += 1) {
            let w = wy * tent_weight(kx);
            let nb = shared_exp[u32(ly + ky)][u32(lx + kx)];
            let w_cb = w * edge_stop_weight(nb.y - nb.x * l_ref, inv_sigma_r);
            cb_acc += nb.xy * w_cb;
            cb_w_sum += w_cb;
            sm_h += nb.z * w;
            sm_d += nb.w * w;
            sm_l += shared_coarse_l[u32(ly + ky)][u32(lx + kx)] * w;
        }
    }
    var sm_cb = vec2<f32>(0.0, 0.0);
    if (cb_w_sum > TONE_EQ_EDGE_WEIGHT_FLOOR) {
        sm_cb = cb_acc / cb_w_sum;
    }
    let cur_cb = eigf_cb_from_mean_var(cur.x, cur.y);
    let eff_eigf_w = params.luma_and_eigf.w * edge_stop_weight(cur_cb.y - cur_cb.x * l_ref, inv_sigma_r);
    let out_cb = mix(sm_cb, cur_cb, eff_eigf_w);
    let out_hal = sm_h + cur.z * params.weights_and_ltm.x;
    let out_det = sm_d + (cur.x - sm_l) * params.weights_and_ltm.y;
    dst_a[out_idx] = pack_half_rgba(vec4<f32>(out_cb.x, out_cb.y, out_hal, out_det));
//!else
    if (global_id.x >= params.dims.z || global_id.y >= params.dims.w) {
        return;
    }
    let idx = global_id.y * params.dims.z + global_id.x;
    let src_px = src_a[idx];
    var c_lin = decode_to_linear(src_px.rgb, params.flags.x);
    if (params.flags.z == SUB_MODE_OPTICAL_MIST) {
        let p_s = clamp(params.mist_cur_weights.w, 0.0, 1.0);
        let m_idx = idx * 2u;
        let scat = max(
            vec3<f32>(unpack_two_f32(src_c[m_idx]), unpack_two_f32(src_c[m_idx + 1u]).x),
            vec3<f32>(0.0)
        );
        let misted = max((1.0 - p_s) * max(c_lin, vec3<f32>(0.0)) + p_s * scat, vec3<f32>(0.0));
        dst_a[idx] = vec4<f32>(encode_from_linear(misted, params.flags.x), src_px.a);
        return;
    }
    let raw_info = unpack_two_f32(src_b[idx]);
    let exp0 = unpack_half_rgba(src_c[idx]);

    let ltm_strength = params.weights_and_ltm.w;
    let teq_shadows = params.tone_eq_controls.x;
    let teq_highlights = params.tone_eq_controls.y;
    if (ltm_strength > 0.0 || abs(teq_shadows) > TONE_EQ_ACTIVE_EPS || teq_highlights > TONE_EQ_ACTIVE_EPS) {
        let l_raw = raw_info.x;
        let l_base = l_raw + (exp0.y - exp0.x * l_raw);
        let delta_ev = evaluate_tone_eq_ev(l_base, ltm_strength, teq_shadows, teq_highlights);
        c_lin *= exp2(delta_ev);
        let s_lift = smoothstep01((delta_ev - TONE_EQ_CHROMA_LIFT_START_EV) * TONE_EQ_INV_CHROMA_LIFT_SPAN_EV);
        let s_deep = smoothstep01((-l_base - TONE_EQ_CHROMA_SHADOW_START_EV) * TONE_EQ_INV_CHROMA_SHADOW_SPAN_EV);
        let desat = TONE_EQ_SHADOW_CHROMA_MAX_DESAT * s_lift * s_deep;
        let y_out = dot(params.luma_and_eigf.xyz, c_lin);
        c_lin = c_lin + (vec3<f32>(y_out) - c_lin) * desat;
    }

    let clarity = params.grade_and_noise.x;
    if (abs(clarity) > 1.0e-5) {
        let dl = exp0.w;
        let y_safe = max(raw_info.y, CLARITY_MIN_LUMA_FOR_LOG_VAR);
        let var_y = max(params.grade_and_noise.z * max(raw_info.y, 1.0e-4) + params.grade_and_noise.w, 1.0e-10);
        let var_log = var_y / (LN2_SQ * y_safe * y_safe);
        var w_wiener = 1.0;
        if (clarity > 0.0) {
            let dl_sq = dl * dl;
            w_wiener = dl_sq / (dl_sq + CLARITY_WIENER_K * var_log);
        }
        let range_guard = exp(-(dl * dl) / (2.0 * CLARITY_DETAIL_SIGMA_EV * CLARITY_DETAIL_SIGMA_EV));
        let clarity_ev = clarity * CLARITY_GAIN_SCALE * w_wiener * dl * range_guard;
        c_lin *= exp2(clarity_ev);
    }

    let hal_amt = params.grade_and_noise.y;
    if (hal_amt > 0.0) {
        if ((params.flags.w & MODE_BIT_HAL_ENERGY_CONSERVING) != 0u) {
            let h_pos = max(exp0.z, 0.0);
            let hs_vec = max(params.halation_tint.xyz, vec3<f32>(0.0)) * (hal_amt * HALATION_APPLY_GAIN);
            c_lin = max((c_lin + hs_vec * vec3<f32>(h_pos)) / (vec3<f32>(1.0) + hs_vec), vec3<f32>(0.0));
        } else if (exp0.z > 0.0) {
            let scatter = params.halation_tint.xyz * (exp0.z * hal_amt * HALATION_APPLY_GAIN);
            c_lin = max(c_lin + scatter, vec3<f32>(0.0));
        }
    }

    dst_a[idx] = vec4<f32>(encode_from_linear(c_lin, params.flags.x), src_px.a);
//!endif
}
