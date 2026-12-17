/*! ---
name: local_laplacian
description: "Clean-room Paris-Hasinoff-Kautz / Aubry Fast Local Laplacian Pyramid with K=8 streaming reference nodes, multi-band detail sliders, and halo-free shadow/highlight remapping"
params:
  - PASS_MODE = i32 := 0
test-matrix:
  - { PASS_MODE: 0 }
  - { PASS_MODE: 1 }
  - { PASS_MODE: 2 }
  - { PASS_MODE: 3 }
  - { PASS_MODE: 4 }
  - { PASS_MODE: 5 }
  - { PASS_MODE: 6 }
  - { PASS_MODE: 7 }
--- */

//!include "./include/transfer_curves.tmpl.wgsl"

const WG_WIDTH: u32 = 16u;
const WG_HEIGHT: u32 = 8u;
const WG_THREADS: u32 = WG_WIDTH * WG_HEIGHT;

const DS_TILE_W: u32 = 36u;
const DS_TILE_H: u32 = 20u;
const DS_TILE_ELEMS: u32 = DS_TILE_W * DS_TILE_H;
const DS_H_ELEMS: u32 = WG_WIDTH * DS_TILE_H;

const UP_COARSE_W: u32 = WG_WIDTH / 2u;
const UP_COARSE_H: u32 = WG_HEIGHT / 2u;
const UP_TILE_W: u32 = UP_COARSE_W + 2u;
const UP_TILE_H: u32 = UP_COARSE_H + 2u;
const UP_TILE_ELEMS: u32 = UP_TILE_W * UP_TILE_H;
const UP_H_ELEMS: u32 = WG_WIDTH * UP_TILE_H;

const BA_W0: f32 = 0.375;
const BA_W1: f32 = 0.25;
const BA_W2: f32 = 0.0625;
const UP_EVEN_SIDE: f32 = 0.125;
const UP_EVEN_CENTER: f32 = 0.75;
const UP_ODD_HALF: f32 = 0.5;

const LLAP_FLAG_NEG_SCAN: u32 = 1u;
const LLAP_FLAG_HAS_TONE: u32 = 2u;
const LLAP_LUMA_FLOOR: f32 = 0.00390625; // 1.0 / 256.0
const LLAP_INV_LUMA_FLOOR: f32 = 256.0;
const LLAP_LOG_RANGE: f32 = 8.0;
const LLAP_INV_LOG_RANGE: f32 = 0.125;
const LLAP_REF_NODES_MAX_F32: f32 = 7.0;
const LLAP_SHADOW_END: f32 = 0.72;
const LLAP_SHADOW_GAIN: f32 = 0.22;
const LLAP_HIGHLIGHT_START: f32 = 0.45;
const LLAP_HIGHLIGHT_GAIN: f32 = 0.20;
const LLAP_LUMA_RATIO_EPS: f32 = 1.0e-6;
const LLAP_MAX_GAIN_RATIO: f32 = 64.0;
const LLAP_MIN_G_OUT: f32 = -4.0;
const LLAP_MAX_G_OUT: f32 = 4.0;
const NEG_MIN_TRANS: f32 = 1.0e-4;
const NEG_INV_LN_10: f32 = 0.43429448;
const NEG_LN_10: f32 = 2.30258509;
const FINITE_EXP_MASK: u32 = 0x7F800000u;

struct LocalLaplacianUniforms {
    dims: vec4<u32>,
    flags: vec4<u32>,
    luma_and_band: vec4<f32>,
    remap_params: vec4<f32>,
    neg_dmin_and_offset: vec4<f32>,
    neg_curve_params: vec4<f32>,
    neg_extra_params: vec4<f32>,
}

var<push_constant> params: LocalLaplacianUniforms;

//!if PASS_MODE == 0
@group(0) @binding(0) var<storage, read> src_rgba: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> dst_g0: array<f32>;
@group(0) @binding(2) var<storage, read_write> dst_gbase0: array<f32>;
@group(0) @binding(3) var<storage, read_write> dst_graw: array<vec2<f32>>;
@group(0) @binding(4) var<storage, read_write> dst_lin: array<vec4<f32>>;
//!elif PASS_MODE == 1
@group(0) @binding(0) var<storage, read> src_f32: array<f32>;
@group(0) @binding(1) var<storage, read_write> dst_f32: array<f32>;
var<workgroup> shared_ds_f32: array<f32, DS_TILE_ELEMS>;
var<workgroup> shared_ds_hf32: array<f32, DS_H_ELEMS>;
//!elif PASS_MODE == 2
@group(0) @binding(0) var<storage, read> src_fine: array<f32>;
@group(0) @binding(1) var<storage, read> src_coarse: array<f32>;
@group(0) @binding(2) var<storage, read_write> dst_lap: array<f32>;
var<workgroup> shared_up_f32: array<f32, UP_TILE_ELEMS>;
var<workgroup> shared_up_hf32: array<f32, UP_H_ELEMS>;
//!elif PASS_MODE == 3
@group(0) @binding(0) var<storage, read> src_g0: array<f32>;
@group(0) @binding(1) var<storage, read_write> dst_rem0: array<vec2<f32>>;
//!elif PASS_MODE == 4
@group(0) @binding(0) var<storage, read> src_v2: array<vec2<f32>>;
@group(0) @binding(1) var<storage, read_write> dst_v2: array<vec2<f32>>;
var<workgroup> shared_ds_v2: array<vec2<f32>, DS_TILE_ELEMS>;
var<workgroup> shared_ds_hv2: array<vec2<f32>, DS_H_ELEMS>;
//!elif PASS_MODE == 5
@group(0) @binding(0) var<storage, read> src_g: array<f32>;
@group(0) @binding(1) var<storage, read> src_rem_fine: array<vec2<f32>>;
@group(0) @binding(2) var<storage, read> src_rem_coarse: array<vec2<f32>>;
@group(0) @binding(3) var<storage, read_write> l_out: array<f32>;
var<workgroup> shared_up_v2: array<vec2<f32>, UP_TILE_ELEMS>;
var<workgroup> shared_up_hv2: array<vec2<f32>, UP_H_ELEMS>;
//!elif PASS_MODE == 6
@group(0) @binding(0) var<storage, read> src_coarse: array<f32>;
@group(0) @binding(1) var<storage, read> src_lap: array<f32>;
@group(0) @binding(2) var<storage, read_write> dst_fine: array<f32>;
var<workgroup> shared_up_f32: array<f32, UP_TILE_ELEMS>;
var<workgroup> shared_up_hf32: array<f32, UP_H_ELEMS>;
//!else
@group(0) @binding(0) var<storage, read> src_lin: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read> src_graw: array<vec2<f32>>;
@group(0) @binding(2) var<storage, read> src_g0: array<f32>;
@group(0) @binding(3) var<storage, read> src_grec: array<f32>;
@group(0) @binding(4) var<storage, read_write> dst_rgba: array<vec4<f32>>;
//!endif

fn is_finite_f32(v: f32) -> bool {
    return (bitcast<u32>(v) & FINITE_EXP_MASK) != FINITE_EXP_MASK;
}

fn sanitize_finite_f32(v: f32, fallback: f32) -> f32 {
    if (is_finite_f32(v)) {
        return v;
    }
    return fallback;
}

fn sanitize_nonneg_f32(v: f32) -> f32 {
    if (is_finite_f32(v) && v > 0.0) {
        return v;
    }
    return 0.0;
}

fn clamp_idx(x: i32, y: i32, w: u32, h: u32) -> u32 {
    let mx = max(i32(w) - 1, 0);
    let my = max(i32(h) - 1, 0);
    return u32(clamp(y, 0, my)) * w + u32(clamp(x, 0, mx));
}

fn smoothstep_clamped(e0: f32, e1: f32, x: f32) -> f32 {
    let t = clamp((x - e0) / (e1 - e0), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn eval_tone_shift(u: f32) -> f32 {
    let s_w = 1.0 - smoothstep_clamped(0.0, LLAP_SHADOW_END, u);
    let h_w = smoothstep_clamped(LLAP_HIGHLIGHT_START, 1.0, u);
    return params.remap_params.z * LLAP_SHADOW_GAIN * s_w
        - params.remap_params.w * LLAP_HIGHLIGHT_GAIN * h_w;
}

//!if PASS_MODE == 0
fn apply_llap_neg_scan(rgb_lin: vec3<f32>) -> vec3<f32> {
    if ((params.flags.y & LLAP_FLAG_NEG_SCAN) == 0u) {
        return rgb_lin;
    }
    let d_max = max(params.neg_curve_params.x, 0.05);
    let gamma = clamp(params.neg_curve_params.y, 0.1, 8.0);
    let exposure = max(params.neg_curve_params.z, 1.0e-4);
    let toe = clamp(params.neg_curve_params.w, 0.0, 1.0);
    let shoulder = clamp(params.neg_extra_params.x, 0.0, 2.0);
    let r_black = exposure * exp(NEG_LN_10 * (-gamma * d_max));
    let black_sub = r_black * (1.0 - toe);
    let inv_toe_span = 1.0 / max(1.0 - black_sub, 1.0e-4);
    let dmin = max(params.neg_dmin_and_offset.xyz, vec3<f32>(NEG_MIN_TRANS));
    let t_norm = clamp(max(rgb_lin, vec3<f32>(0.0)) / dmin, vec3<f32>(NEG_MIN_TRANS), vec3<f32>(1.0));
    let d_neg = max(-log(t_norm) * NEG_INV_LN_10 - vec3<f32>(params.neg_dmin_and_offset.w), vec3<f32>(0.0));
    let r_raw = exposure * exp(NEG_LN_10 * gamma * (d_neg - vec3<f32>(d_max)));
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

fn decode_to_linear_llap(raw: vec3<f32>) -> vec3<f32> {
    let finite = vec3<f32>(
        sanitize_finite_f32(raw.r, 0.0),
        sanitize_finite_f32(raw.g, 0.0),
        sanitize_finite_f32(raw.b, 0.0)
    );
    var lin = finite;
    if (params.flags.x == 1u) {
        lin = vec3<f32>(iec_eotf_ext_ch(finite.r), iec_eotf_ext_ch(finite.g), iec_eotf_ext_ch(finite.b));
    } else if (params.flags.x == 2u) {
        lin = max(exp2(max(finite, vec3<f32>(0.0))) - vec3<f32>(1.0), vec3<f32>(0.0));
    }
    return apply_llap_neg_scan(lin);
}
//!endif

//!if PASS_MODE == 2 || PASS_MODE == 6
fn stage_and_upsample_f32(workgroup_id: vec3<u32>, local_id: vec3<u32>, cw: u32, ch: u32) -> f32 {
    let tid = local_id.y * WG_WIDTH + local_id.x;
    let cx_origin = i32(workgroup_id.x * UP_COARSE_W) - 1;
    let cy_origin = i32(workgroup_id.y * UP_COARSE_H) - 1;
    if (tid < UP_TILE_ELEMS) {
        let ty = tid / UP_TILE_W;
        let tx = tid % UP_TILE_W;
        shared_up_f32[tid] = src_coarse[clamp_idx(cx_origin + i32(tx), cy_origin + i32(ty), cw, ch)];
    }
    workgroupBarrier();
    if (tid < UP_H_ELEMS) {
        let ty = tid / WG_WIDTH;
        let lx = tid % WG_WIDTH;
        let c_idx = ty * UP_TILE_W + (lx / 2u) + 1u;
        if ((lx & 1u) == 0u) {
            shared_up_hf32[tid] = UP_EVEN_SIDE * (shared_up_f32[c_idx - 1u] + shared_up_f32[c_idx + 1u])
                + UP_EVEN_CENTER * shared_up_f32[c_idx];
        } else {
            shared_up_hf32[tid] = UP_ODD_HALF * (shared_up_f32[c_idx] + shared_up_f32[c_idx + 1u]);
        }
    }
    workgroupBarrier();
    let lx = local_id.x;
    let ly = local_id.y;
    let ry = (ly / 2u) + 1u;
    if ((ly & 1u) == 0u) {
        return UP_EVEN_SIDE * (shared_up_hf32[(ry - 1u) * WG_WIDTH + lx] + shared_up_hf32[(ry + 1u) * WG_WIDTH + lx])
            + UP_EVEN_CENTER * shared_up_hf32[ry * WG_WIDTH + lx];
    }
    return UP_ODD_HALF * (shared_up_hf32[ry * WG_WIDTH + lx] + shared_up_hf32[(ry + 1u) * WG_WIDTH + lx]);
}
//!endif

//!if PASS_MODE == 5
fn stage_and_upsample_vec2(workgroup_id: vec3<u32>, local_id: vec3<u32>, cw: u32, ch: u32) -> vec2<f32> {
    let tid = local_id.y * WG_WIDTH + local_id.x;
    let cx_origin = i32(workgroup_id.x * UP_COARSE_W) - 1;
    let cy_origin = i32(workgroup_id.y * UP_COARSE_H) - 1;
    if (tid < UP_TILE_ELEMS) {
        let ty = tid / UP_TILE_W;
        let tx = tid % UP_TILE_W;
        shared_up_v2[tid] = src_rem_coarse[clamp_idx(cx_origin + i32(tx), cy_origin + i32(ty), cw, ch)];
    }
    workgroupBarrier();
    if (tid < UP_H_ELEMS) {
        let ty = tid / WG_WIDTH;
        let lx = tid % WG_WIDTH;
        let c_idx = ty * UP_TILE_W + (lx / 2u) + 1u;
        if ((lx & 1u) == 0u) {
            shared_up_hv2[tid] = UP_EVEN_SIDE * (shared_up_v2[c_idx - 1u] + shared_up_v2[c_idx + 1u])
                + UP_EVEN_CENTER * shared_up_v2[c_idx];
        } else {
            shared_up_hv2[tid] = UP_ODD_HALF * (shared_up_v2[c_idx] + shared_up_v2[c_idx + 1u]);
        }
    }
    workgroupBarrier();
    let lx = local_id.x;
    let ly = local_id.y;
    let ry = (ly / 2u) + 1u;
    if ((ly & 1u) == 0u) {
        return UP_EVEN_SIDE * (shared_up_hv2[(ry - 1u) * WG_WIDTH + lx] + shared_up_hv2[(ry + 1u) * WG_WIDTH + lx])
            + UP_EVEN_CENTER * shared_up_hv2[ry * WG_WIDTH + lx];
    }
    return UP_ODD_HALF * (shared_up_hv2[ry * WG_WIDTH + lx] + shared_up_hv2[(ry + 1u) * WG_WIDTH + lx]);
}
//!endif

@compute @workgroup_size(WG_WIDTH, WG_HEIGHT, 1)
fn main(
    @builtin(global_invocation_id) global_id: vec3<u32>,
    @builtin(local_invocation_id) local_id: vec3<u32>,
    @builtin(workgroup_id) workgroup_id: vec3<u32>
) {
//!if PASS_MODE == 0
    if (global_id.x >= params.dims.z || global_id.y >= params.dims.w) {
        return;
    }
    let idx = global_id.y * params.dims.z + global_id.x;
    let lin = decode_to_linear_llap(src_rgba[idx].rgb);
    let pos = vec3<f32>(sanitize_nonneg_f32(lin.r), sanitize_nonneg_f32(lin.g), sanitize_nonneg_f32(lin.b));
    let y_val = sanitize_nonneg_f32(dot(params.luma_and_band.xyz, pos));
    let g_raw = log2(max(y_val, LLAP_LUMA_FLOOR) * LLAP_INV_LUMA_FLOOR) * LLAP_INV_LOG_RANGE;
    let g_clamped = clamp(g_raw, 0.0, 1.0);
    dst_g0[idx] = g_clamped;
    if ((params.flags.y & LLAP_FLAG_HAS_TONE) != 0u) {
        dst_gbase0[idx] = g_clamped + eval_tone_shift(g_clamped);
    }
    dst_graw[idx] = vec2<f32>(g_raw, y_val);
    dst_lin[idx] = vec4<f32>(pos, 1.0);
//!elif PASS_MODE == 1
    let src_origin_x = i32(workgroup_id.x * WG_WIDTH * 2u) - 2;
    let src_origin_y = i32(workgroup_id.y * WG_HEIGHT * 2u) - 2;
    let tid = local_id.y * WG_WIDTH + local_id.x;
    for (var i: u32 = tid; i < DS_TILE_ELEMS; i += WG_THREADS) {
        let ty = i / DS_TILE_W;
        let tx = i % DS_TILE_W;
        shared_ds_f32[i] = src_f32[clamp_idx(src_origin_x + i32(tx), src_origin_y + i32(ty), params.dims.x, params.dims.y)];
    }
    workgroupBarrier();
    for (var i: u32 = tid; i < DS_H_ELEMS; i += WG_THREADS) {
        let ty = i / WG_WIDTH;
        let lx = i % WG_WIDTH;
        let base = ty * DS_TILE_W + lx * 2u + 2u;
        shared_ds_hf32[i] = BA_W2 * (shared_ds_f32[base - 2u] + shared_ds_f32[base + 2u])
            + BA_W1 * (shared_ds_f32[base - 1u] + shared_ds_f32[base + 1u])
            + BA_W0 * shared_ds_f32[base];
    }
    workgroupBarrier();
    if (global_id.x >= params.dims.z || global_id.y >= params.dims.w) {
        return;
    }
    let lx = local_id.x;
    let cy = local_id.y * 2u + 2u;
    let v = BA_W2 * (shared_ds_hf32[(cy - 2u) * WG_WIDTH + lx] + shared_ds_hf32[(cy + 2u) * WG_WIDTH + lx])
        + BA_W1 * (shared_ds_hf32[(cy - 1u) * WG_WIDTH + lx] + shared_ds_hf32[(cy + 1u) * WG_WIDTH + lx])
        + BA_W0 * shared_ds_hf32[cy * WG_WIDTH + lx];
    dst_f32[global_id.y * params.dims.z + global_id.x] = v;
//!elif PASS_MODE == 2
    let up = stage_and_upsample_f32(workgroup_id, local_id, params.dims.x, params.dims.y);
    if (global_id.x >= params.dims.z || global_id.y >= params.dims.w) {
        return;
    }
    let idx = global_id.y * params.dims.z + global_id.x;
    dst_lap[idx] = src_fine[idx] - up;
//!elif PASS_MODE == 3
    if (global_id.x >= params.dims.z || global_id.y >= params.dims.w) {
        return;
    }
    let idx = global_id.y * params.dims.z + global_id.x;
    let g = src_g0[idx];
    let gk = params.remap_params.x;
    let d = g - gk;
    let e = exp(-(d * d) * params.remap_params.y);
    var ton: f32 = 0.0;
    if ((params.flags.y & LLAP_FLAG_HAS_TONE) != 0u) {
        ton = (eval_tone_shift(g) - eval_tone_shift(gk)) * (1.0 - e);
    }
    dst_rem0[idx] = vec2<f32>(d * e, ton);
//!elif PASS_MODE == 4
    let src_origin_x = i32(workgroup_id.x * WG_WIDTH * 2u) - 2;
    let src_origin_y = i32(workgroup_id.y * WG_HEIGHT * 2u) - 2;
    let tid = local_id.y * WG_WIDTH + local_id.x;
    for (var i: u32 = tid; i < DS_TILE_ELEMS; i += WG_THREADS) {
        let ty = i / DS_TILE_W;
        let tx = i % DS_TILE_W;
        shared_ds_v2[i] = src_v2[clamp_idx(src_origin_x + i32(tx), src_origin_y + i32(ty), params.dims.x, params.dims.y)];
    }
    workgroupBarrier();
    for (var i: u32 = tid; i < DS_H_ELEMS; i += WG_THREADS) {
        let ty = i / WG_WIDTH;
        let lx = i % WG_WIDTH;
        let base = ty * DS_TILE_W + lx * 2u + 2u;
        shared_ds_hv2[i] = BA_W2 * (shared_ds_v2[base - 2u] + shared_ds_v2[base + 2u])
            + BA_W1 * (shared_ds_v2[base - 1u] + shared_ds_v2[base + 1u])
            + BA_W0 * shared_ds_v2[base];
    }
    workgroupBarrier();
    if (global_id.x >= params.dims.z || global_id.y >= params.dims.w) {
        return;
    }
    let lx = local_id.x;
    let cy = local_id.y * 2u + 2u;
    let v = BA_W2 * (shared_ds_hv2[(cy - 2u) * WG_WIDTH + lx] + shared_ds_hv2[(cy + 2u) * WG_WIDTH + lx])
        + BA_W1 * (shared_ds_hv2[(cy - 1u) * WG_WIDTH + lx] + shared_ds_hv2[(cy + 1u) * WG_WIDTH + lx])
        + BA_W0 * shared_ds_hv2[cy * WG_WIDTH + lx];
    dst_v2[global_id.y * params.dims.z + global_id.x] = v;
//!elif PASS_MODE == 5
    let up = stage_and_upsample_vec2(workgroup_id, local_id, params.dims.x, params.dims.y);
    if (global_id.x >= params.dims.z || global_id.y >= params.dims.w) {
        return;
    }
    let idx = global_id.y * params.dims.z + global_id.x;
    let pos = clamp(src_g[idx] * LLAP_REF_NODES_MAX_F32, 0.0, LLAP_REF_NODES_MAX_F32);
    let wk = max(0.0, 1.0 - abs(pos - f32(params.flags.z)));
    if (wk <= 0.0) {
        return;
    }
    let diff = src_rem_fine[idx] - up;
    var delta = params.luma_and_band.w * diff.x;
    if ((params.flags.y & LLAP_FLAG_HAS_TONE) != 0u) {
        delta += diff.y;
    }
    l_out[idx] = l_out[idx] + wk * delta;
//!elif PASS_MODE == 6
    let up = stage_and_upsample_f32(workgroup_id, local_id, params.dims.x, params.dims.y);
    if (global_id.x >= params.dims.z || global_id.y >= params.dims.w) {
        return;
    }
    let idx = global_id.y * params.dims.z + global_id.x;
    dst_fine[idx] = up + src_lap[idx];
//!else
    if (global_id.x >= params.dims.z || global_id.y >= params.dims.w) {
        return;
    }
    let idx = global_id.y * params.dims.z + global_id.x;
    let graw_y = src_graw[idx];
    let g0 = src_g0[idx];
    let grec = src_grec[idx];
    let g_out = clamp(graw_y.x + (grec - g0), LLAP_MIN_G_OUT, LLAP_MAX_G_OUT);
    let y_out = LLAP_LUMA_FLOOR * exp2(g_out * LLAP_LOG_RANGE);
    let y_in = graw_y.y;
    let lin = src_lin[idx].rgb;
    var scaled = lin;
    if (y_in > LLAP_LUMA_RATIO_EPS && is_finite_f32(y_out)) {
        let ratio = clamp(y_out / y_in, 0.0, LLAP_MAX_GAIN_RATIO);
        scaled = lin * ratio;
    }
    var out_rgb = scaled;
    if (params.flags.x == 1u) {
        out_rgb = vec3<f32>(iec_oetf_ext_ch(scaled.r), iec_oetf_ext_ch(scaled.g), iec_oetf_ext_ch(scaled.b));
    } else if (params.flags.x == 2u) {
        out_rgb = log2(max(scaled, vec3<f32>(0.0)) + vec3<f32>(1.0));
    }
    dst_rgba[idx] = vec4<f32>(out_rgb, 1.0);
//!endif
}
