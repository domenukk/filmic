/*! ---
name: guided_dehaze
description: "Clean-room Dark-Channel Patch-Min + He-Sun-Tang O(N) Guided-Filter Dehaze, Fog Synthesis, and Oriented Beer-Lambert Graduated ND Filter"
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

const FLAG_DOMAIN_MASK: u32 = 3u;
const FLAG_NEG_SCAN: u32 = 4u;
const FLAG_DEHAZE_ACTIVE: u32 = 8u;
const FLAG_GRAD_ND_ACTIVE: u32 = 16u;
const FLAG_AIRLIGHT_OVERRIDE: u32 = 32u;
const FLAG_GRAD_ND_HARD_EDGE: u32 = 64u;

const LUMA709_R: f32 = 0.2126729;
const LUMA709_G: f32 = 0.7151522;
const LUMA709_B: f32 = 0.0721750;
const AIRLIGHT_MIN_CH: f32 = 1.0e-3;
const AIRLIGHT_MAX_CH: f32 = 1.0e4;
const FOG_AIRLIGHT_FLOOR: f32 = 0.86;
const FOG_VEIL_GAIN: f32 = 0.45;
const FOG_LUMA_ATTEN: f32 = 0.45;
const SKY_GUARD_ATTEN: f32 = 0.45;
const SKY_GUARD_SPAN_EPS: f32 = 1.0e-6;
const GUIDE_LUMA_MAX: f32 = 4.0;
const MIN_GUIDED_EPS: f32 = 1.0e-7;
const MIN_TRANSMISSION_FLOOR: f32 = 1.0e-3;
const NEG_MIN_TRANS: f32 = 1.0e-4;
const NEG_INV_LN_10: f32 = 0.43429448;
const NEG_LN_10: f32 = 2.30258509;
const FINITE_EXP_MASK: u32 = 0x7F800000u;

const AIRLIGHT_HIST_BINS: u32 = 1024u;
const AIRLIGHT_LINEAR_BINS: u32 = 768u;
const AIRLIGHT_LOG_BINS: u32 = 256u;
const AIRLIGHT_LOG_MAX_INV: f32 = 1.0 / 13.28771238; // 1.0 / log2(1e4)
const AIRLIGHT_META_BASE: u32 = 1024u;
const AIRLIGHT_OUT_BASE: u32 = 1028u;
const AIRLIGHT_PARTIAL_BASE: u32 = 1032u;
const AIRLIGHT_TOTAL_WORDS: u32 = 3080u;
const AIRLIGHT_TOP_DIVISOR: u32 = 1000u;

struct GuidedDehazeUniforms {
    dims_and_flags: vec4<u32>,
    filter_radii: vec4<u32>,
    dehaze_params: vec4<f32>,
    sky_and_airlight: vec4<f32>,
    tile_and_full_dims: vec4<f32>,
    grad_nd_geom: vec4<f32>,
    grad_nd_absorb: vec4<f32>,
    neg_dmin_and_offset: vec4<f32>,
    neg_curve_params: vec4<f32>,
    neg_extra_params: vec4<f32>,
}

@group(0) @binding(0) var<storage, read> src_rgba: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read> aux_rgba: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> dst_rgba: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> scalar_buf: array<f32>;
@group(0) @binding(4) var<storage, read_write> airlight_buf: array<atomic<u32>>;
@group(0) @binding(5) var<uniform> params: GuidedDehazeUniforms;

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

fn sanitize_nonneg_vec3(v: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(sanitize_nonneg_f32(v.x), sanitize_nonneg_f32(v.y), sanitize_nonneg_f32(v.z));
}

fn luma709_lin(c: vec3<f32>) -> f32 {
    return LUMA709_R * c.r + LUMA709_G * c.g + LUMA709_B * c.b;
}

fn smoothstep_safe(e0: f32, e1: f32, x: f32) -> f32 {
    let span = max(e1 - e0, SKY_GUARD_SPAN_EPS);
    let t = clamp((sanitize_finite_f32(x, e0) - e0) / span, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn apply_neg_scan_linear(rgb_lin: vec3<f32>) -> vec3<f32> {
    if ((params.dims_and_flags.w & FLAG_NEG_SCAN) == 0u) {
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
    if ((params.dims_and_flags.w & FLAG_DOMAIN_MASK) == 1u) {
        return clamp(pos_lin, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    return pos_lin;
}

fn decode_domain_linear(raw: vec3<f32>) -> vec3<f32> {
    let finite = vec3<f32>(
        sanitize_finite_f32(raw.r, 0.0),
        sanitize_finite_f32(raw.g, 0.0),
        sanitize_finite_f32(raw.b, 0.0)
    );
    let dom = params.dims_and_flags.w & FLAG_DOMAIN_MASK;
    var lin = finite;
    if (dom == 1u) {
        lin = vec3<f32>(iec_eotf_ext_ch(finite.r), iec_eotf_ext_ch(finite.g), iec_eotf_ext_ch(finite.b));
    } else if (dom == 2u) {
        lin = max(exp2(max(finite, vec3<f32>(0.0))) - vec3<f32>(1.0), vec3<f32>(0.0));
    }
    return apply_neg_scan_linear(lin);
}

fn encode_domain_from_linear(lin: vec3<f32>) -> vec3<f32> {
    let dom = params.dims_and_flags.w & FLAG_DOMAIN_MASK;
    if (dom == 1u) {
        return vec3<f32>(iec_oetf_ext_ch(lin.r), iec_oetf_ext_ch(lin.g), iec_oetf_ext_ch(lin.b));
    }
    if (dom == 2u) {
        return log2(max(lin, vec3<f32>(0.0)) + vec3<f32>(1.0));
    }
    return lin;
}

fn load_resolved_airlight() -> vec3<f32> {
    if ((params.dims_and_flags.w & FLAG_AIRLIGHT_OVERRIDE) != 0u) {
        return clamp(params.sky_and_airlight.yzw, vec3<f32>(AIRLIGHT_MIN_CH), vec3<f32>(AIRLIGHT_MAX_CH));
    }
    let ar = bitcast<f32>(atomicLoad(&airlight_buf[AIRLIGHT_OUT_BASE]));
    let ag = bitcast<f32>(atomicLoad(&airlight_buf[AIRLIGHT_OUT_BASE + 1u]));
    let ab = bitcast<f32>(atomicLoad(&airlight_buf[AIRLIGHT_OUT_BASE + 2u]));
    return clamp(
        vec3<f32>(
            sanitize_finite_f32(ar, FOG_AIRLIGHT_FLOOR),
            sanitize_finite_f32(ag, FOG_AIRLIGHT_FLOOR),
            sanitize_finite_f32(ab, FOG_AIRLIGHT_FLOOR)
        ),
        vec3<f32>(AIRLIGHT_MIN_CH),
        vec3<f32>(AIRLIGHT_MAX_CH)
    );
}

//!if PASS_MODE == 2
var<workgroup> wg_hist: array<atomic<u32>, AIRLIGHT_HIST_BINS>;
var<workgroup> wg_strict: array<vec4<f32>, WG_THREADS>;
var<workgroup> wg_tie: array<vec4<f32>, WG_THREADS>;

fn dark_channel_to_bin(dc: f32) -> u32 {
    let c = sanitize_nonneg_f32(dc);
    if (c <= 1.0) {
        let b = u32(floor(c * f32(AIRLIGHT_LINEAR_BINS)));
        return min(b, AIRLIGHT_LINEAR_BINS - 1u);
    }
    let t = clamp(log2(min(c, AIRLIGHT_MAX_CH)) * AIRLIGHT_LOG_MAX_INV, 0.0, 1.0);
    let off = min(u32(floor(t * f32(AIRLIGHT_LOG_BINS - 1u))), AIRLIGHT_LOG_BINS - 1u);
    return AIRLIGHT_LINEAR_BINS + off;
}
//!endif

fn resolve_sub_grid(w: u32, h: u32) -> vec3<u32> {
    if (params.neg_extra_params.w >= 1.5) {
        let sw = max(u32(round(params.neg_extra_params.y)), 1u);
        let sh = max(u32(round(params.neg_extra_params.z)), 1u);
        let st = max(u32(round(params.neg_extra_params.w)), 1u);
        return vec3<u32>(sw, sh, st);
    }
    return vec3<u32>(w, h, 1u);
}

fn sample_sub_ab_bilinear(gx: u32, gy: u32, sw: u32, sh: u32, stride: u32) -> vec2<f32> {
    if (stride <= 1u) {
        return aux_rgba[gy * sw + gx].xy;
    }
    let inv_s = 1.0 / f32(stride);
    let max_x = sw - 1u;
    let max_y = sh - 1u;
    var ix0: u32 = 0u;
    var ix1: u32 = 0u;
    var fx: f32 = 0.0;
    if (max_x > 0u) {
        let pos_x = (f32(gx) + 0.5) * inv_s - 0.5;
        let clamped_x = clamp(pos_x, 0.0, f32(max_x));
        ix0 = min(u32(floor(clamped_x)), max_x);
        ix1 = min(ix0 + 1u, max_x);
        fx = clamp(clamped_x - f32(ix0), 0.0, 1.0);
    }
    var iy0: u32 = 0u;
    var iy1: u32 = 0u;
    var fy: f32 = 0.0;
    if (max_y > 0u) {
        let pos_y = (f32(gy) + 0.5) * inv_s - 0.5;
        let clamped_y = clamp(pos_y, 0.0, f32(max_y));
        iy0 = min(u32(floor(clamped_y)), max_y);
        iy1 = min(iy0 + 1u, max_y);
        fy = clamp(clamped_y - f32(iy0), 0.0, 1.0);
    }
    let ab00 = aux_rgba[iy0 * sw + ix0].xy;
    let ab10 = aux_rgba[iy0 * sw + ix1].xy;
    let ab01 = aux_rgba[iy1 * sw + ix0].xy;
    let ab11 = aux_rgba[iy1 * sw + ix1].xy;
    let top = ab00 + (ab10 - ab00) * fx;
    let bot = ab01 + (ab11 - ab01) * fx;
    return top + (bot - top) * fy;
}

@compute @workgroup_size(WG_WIDTH, WG_HEIGHT, 1)
fn main(
    @builtin(global_invocation_id) global_id: vec3<u32>,
    @builtin(local_invocation_id) local_id: vec3<u32>,
    @builtin(workgroup_id) workgroup_id: vec3<u32>
) {
    let w = params.dims_and_flags.x;
    let h = params.dims_and_flags.y;
    let sub = resolve_sub_grid(w, h);
    let sw = sub.x;
    let sh = sub.y;
    let stride = sub.z;
//!if PASS_MODE == 0
    if (global_id.x >= sw || global_id.y >= sh) {
        return;
    }
    let x0 = global_id.x * stride;
    let x1 = min(x0 + stride, w);
    let y0 = global_id.y * stride;
    let y1 = min(y0 + stride, h);
    var sum_rgb = vec3<f32>(0.0);
    var min_dc: f32 = AIRLIGHT_MAX_CH;
    var first = true;
    var cnt: u32 = 0u;
    for (var yy: u32 = y0; yy < y1; yy += 1u) {
        let row_off = yy * w;
        for (var xx: u32 = x0; xx < x1; xx += 1u) {
            let pos = sanitize_nonneg_vec3(decode_domain_linear(src_rgba[row_off + xx].rgb));
            let dc = min(pos.r, min(pos.g, pos.b));
            sum_rgb += pos;
            if (first || dc < min_dc) {
                min_dc = dc;
                first = false;
            }
            cnt += 1u;
        }
    }
    let avg_rgb = sum_rgb / f32(max(cnt, 1u));
    dst_rgba[global_id.y * sw + global_id.x] = vec4<f32>(avg_rgb, min_dc);
//!elif PASS_MODE == 1
    if (global_id.x >= sw || global_id.y >= sh) {
        return;
    }
    let axis = params.dims_and_flags.z;
    let rad = i32(params.filter_radii.x);
    let x = i32(global_id.x);
    let y = i32(global_id.y);
    if (axis == 0u) {
        let rx = min(rad, max(i32(sw) - 1, 0));
        let x0 = max(x - rx, 0);
        let x1 = min(x + rx, max(i32(sw) - 1, 0));
        let row_off = global_id.y * sw;
        var mv = src_rgba[row_off + u32(x0)].w;
        for (var xx: i32 = x0 + 1; xx <= x1; xx += 1) {
            mv = min(mv, src_rgba[row_off + u32(xx)].w);
        }
        scalar_buf[row_off + global_id.x] = mv;
    } else {
        let ry = min(rad, max(i32(sh) - 1, 0));
        let y0 = max(y - ry, 0);
        let y1 = min(y + ry, max(i32(sh) - 1, 0));
        var mv = scalar_buf[u32(y0) * sw + global_id.x];
        for (var yy: i32 = y0 + 1; yy <= y1; yy += 1) {
            mv = min(mv, scalar_buf[u32(yy) * sw + global_id.x]);
        }
        dst_rgba[global_id.y * sw + global_id.x] = vec4<f32>(0.0, 0.0, 0.0, mv);
    }
//!elif PASS_MODE == 2
    let submode = params.dims_and_flags.z;
    let tid = local_id.y * WG_WIDTH + local_id.x;
    let total = params.filter_radii.z;
    let num_wgs = params.filter_radii.w;

    if (submode == 0u) {
        let gidx = workgroup_id.x * WG_THREADS + tid;
        if (gidx < AIRLIGHT_TOTAL_WORDS) {
            atomicStore(&airlight_buf[gidx], 0u);
        }
        return;
    }

    if (submode == 1u) {
        for (var b: u32 = tid; b < AIRLIGHT_HIST_BINS; b += WG_THREADS) {
            atomicStore(&wg_hist[b], 0u);
        }
        workgroupBarrier();
        if (global_id.x < sw && global_id.y < sh) {
            let idx = global_id.y * sw + global_id.x;
            let bin = dark_channel_to_bin(src_rgba[idx].w);
            atomicAdd(&wg_hist[bin], 1u);
        }
        workgroupBarrier();
        for (var b: u32 = tid; b < AIRLIGHT_HIST_BINS; b += WG_THREADS) {
            let cnt = atomicLoad(&wg_hist[b]);
            if (cnt > 0u) {
                atomicAdd(&airlight_buf[b], cnt);
            }
        }
        return;
    }

    if (submode == 2u) {
        if (tid != 0u || workgroup_id.x != 0u) {
            return;
        }
        let top_count = max((total + AIRLIGHT_TOP_DIVISOR - 1u) / AIRLIGHT_TOP_DIVISOR, 1u);
        var acc: u32 = 0u;
        var thresh_bin: u32 = 0u;
        var strict_cnt: u32 = 0u;
        var tie_cnt: u32 = 0u;
        for (var rev: u32 = 0u; rev < AIRLIGHT_HIST_BINS; rev += 1u) {
            let b = (AIRLIGHT_HIST_BINS - 1u) - rev;
            let c = atomicLoad(&airlight_buf[b]);
            if (acc + c >= top_count) {
                thresh_bin = b;
                strict_cnt = acc;
                tie_cnt = c;
                break;
            }
            acc += c;
        }
        var needed_ties: u32 = 0u;
        if (top_count > strict_cnt) {
            needed_ties = top_count - strict_cnt;
        }
        atomicStore(&airlight_buf[AIRLIGHT_META_BASE], thresh_bin);
        atomicStore(&airlight_buf[AIRLIGHT_META_BASE + 1u], strict_cnt);
        atomicStore(&airlight_buf[AIRLIGHT_META_BASE + 2u], tie_cnt);
        atomicStore(&airlight_buf[AIRLIGHT_META_BASE + 3u], needed_ties);
        return;
    }

    if (submode == 3u) {
        let thresh_bin = atomicLoad(&airlight_buf[AIRLIGHT_META_BASE]);
        let stride = num_wgs * WG_THREADS;
        var s_acc = vec4<f32>(0.0);
        var t_acc = vec4<f32>(0.0);
        var idx = workgroup_id.x * WG_THREADS + tid;
        while (idx < total) {
            let bin = dark_channel_to_bin(src_rgba[idx].w);
            if (bin > thresh_bin) {
                s_acc += vec4<f32>(aux_rgba[idx].rgb, 1.0);
            } else if (bin == thresh_bin) {
                t_acc += vec4<f32>(aux_rgba[idx].rgb, 1.0);
            }
            idx += stride;
        }
        wg_strict[tid] = s_acc;
        wg_tie[tid] = t_acc;
        workgroupBarrier();
        for (var step: u32 = WG_THREADS / 2u; step > 0u; step = step >> 1u) {
            if (tid < step) {
                wg_strict[tid] += wg_strict[tid + step];
                wg_tie[tid] += wg_tie[tid + step];
            }
            workgroupBarrier();
        }
        if (tid == 0u) {
            let base = AIRLIGHT_PARTIAL_BASE + workgroup_id.x * 8u;
            let sv = wg_strict[0u];
            let tv = wg_tie[0u];
            atomicStore(&airlight_buf[base], bitcast<u32>(sv.x));
            atomicStore(&airlight_buf[base + 1u], bitcast<u32>(sv.y));
            atomicStore(&airlight_buf[base + 2u], bitcast<u32>(sv.z));
            atomicStore(&airlight_buf[base + 3u], bitcast<u32>(sv.w));
            atomicStore(&airlight_buf[base + 4u], bitcast<u32>(tv.x));
            atomicStore(&airlight_buf[base + 5u], bitcast<u32>(tv.y));
            atomicStore(&airlight_buf[base + 6u], bitcast<u32>(tv.z));
            atomicStore(&airlight_buf[base + 7u], bitcast<u32>(tv.w));
        }
        return;
    }

    if (tid != 0u || workgroup_id.x != 0u) {
        return;
    }
    let needed_ties = atomicLoad(&airlight_buf[AIRLIGHT_META_BASE + 3u]);
    var strict_sum = vec3<f32>(0.0);
    var strict_cnt_f: f32 = 0.0;
    var tie_sum = vec3<f32>(0.0);
    var tie_cnt_f: f32 = 0.0;
    for (var g: u32 = 0u; g < num_wgs; g += 1u) {
        let base = AIRLIGHT_PARTIAL_BASE + g * 8u;
        strict_sum += vec3<f32>(
            bitcast<f32>(atomicLoad(&airlight_buf[base])),
            bitcast<f32>(atomicLoad(&airlight_buf[base + 1u])),
            bitcast<f32>(atomicLoad(&airlight_buf[base + 2u]))
        );
        strict_cnt_f += bitcast<f32>(atomicLoad(&airlight_buf[base + 3u]));
        tie_sum += vec3<f32>(
            bitcast<f32>(atomicLoad(&airlight_buf[base + 4u])),
            bitcast<f32>(atomicLoad(&airlight_buf[base + 5u])),
            bitcast<f32>(atomicLoad(&airlight_buf[base + 6u]))
        );
        tie_cnt_f += bitcast<f32>(atomicLoad(&airlight_buf[base + 7u]));
    }
    let used_ties_f = min(f32(needed_ties), tie_cnt_f);
    let denom = max(strict_cnt_f + used_ties_f, 1.0);
    var tie_weight: f32 = 0.0;
    if (tie_cnt_f > 0.0 && used_ties_f > 0.0) {
        tie_weight = used_ties_f / tie_cnt_f;
    }
    var air = (strict_sum + tie_sum * tie_weight) / denom;
    air = clamp(
        vec3<f32>(
            sanitize_finite_f32(air.r, AIRLIGHT_MIN_CH),
            sanitize_finite_f32(air.g, AIRLIGHT_MIN_CH),
            sanitize_finite_f32(air.b, AIRLIGHT_MIN_CH)
        ),
        vec3<f32>(AIRLIGHT_MIN_CH),
        vec3<f32>(AIRLIGHT_MAX_CH)
    );
    if (params.dehaze_params.x < 0.0) {
        air = max(air, vec3<f32>(FOG_AIRLIGHT_FLOOR));
    }
    atomicStore(&airlight_buf[AIRLIGHT_OUT_BASE], bitcast<u32>(air.r));
    atomicStore(&airlight_buf[AIRLIGHT_OUT_BASE + 1u], bitcast<u32>(air.g));
    atomicStore(&airlight_buf[AIRLIGHT_OUT_BASE + 2u], bitcast<u32>(air.b));
    atomicStore(&airlight_buf[AIRLIGHT_OUT_BASE + 3u], 1u);
//!elif PASS_MODE == 3
    if (global_id.x >= sw || global_id.y >= sh) {
        return;
    }
    let air = load_resolved_airlight();
    let inv_air = vec3<f32>(1.0) / max(air, vec3<f32>(AIRLIGHT_MIN_CH));
    let inv_air_luma = 1.0 / max(luma709_lin(air), AIRLIGHT_MIN_CH);
    let x0 = global_id.x * stride;
    let x1 = min(x0 + stride, w);
    let y0 = global_id.y * stride;
    let y1 = min(y0 + stride, h);
    var min_dc: f32 = 0.0;
    var first = true;
    var sum_guide: f32 = 0.0;
    var cnt: u32 = 0u;
    for (var yy: u32 = y0; yy < y1; yy += 1u) {
        let row_off = yy * w;
        for (var xx: u32 = x0; xx < x1; xx += 1u) {
            let lin = sanitize_nonneg_vec3(decode_domain_linear(src_rgba[row_off + xx].rgb));
            let norm = lin * inv_air;
            let nmin = min(norm.r, min(norm.g, norm.b));
            if (first || nmin < min_dc) {
                min_dc = nmin;
                first = false;
            }
            sum_guide += clamp(luma709_lin(lin) * inv_air_luma, 0.0, GUIDE_LUMA_MAX);
            cnt += 1u;
        }
    }
    let guide_sub = sum_guide / f32(max(cnt, 1u));
    dst_rgba[global_id.y * sw + global_id.x] = vec4<f32>(guide_sub, 0.0, 0.0, min_dc);
//!elif PASS_MODE == 4
    if (global_id.x >= sw || global_id.y >= sh) {
        return;
    }
    let idx = global_id.y * sw + global_id.x;
    let guide = src_rgba[idx].x;
    let dark = clamp(aux_rgba[idx].w, 0.0, 1.0);
    let sky_start = params.dehaze_params.w;
    let sky_end = params.sky_and_airlight.x;
    var sky_guard: f32 = 1.0;
    if (sky_end > sky_start + SKY_GUARD_SPAN_EPS) {
        sky_guard = 1.0 - SKY_GUARD_ATTEN * smoothstep_safe(sky_start, sky_end, dark);
    }
    let min_t = clamp(params.dehaze_params.z, MIN_TRANSMISSION_FLOOR, 1.0);
    let trans = clamp(1.0 - params.dehaze_params.x * sky_guard * dark, min_t, 1.0);
    if (params.filter_radii.y == 0u) {
        dst_rgba[idx] = vec4<f32>(0.0, trans, 0.0, 0.0);
    } else {
        dst_rgba[idx] = vec4<f32>(guide, trans, guide * guide, guide * trans);
    }
//!elif PASS_MODE == 5
    if (global_id.x >= sw || global_id.y >= sh) {
        return;
    }
    let axis = params.dims_and_flags.z;
    let rad = i32(params.filter_radii.y);
    let x = i32(global_id.x);
    let y = i32(global_id.y);
    if (axis == 0u) {
        let rx = min(rad, max(i32(sw) - 1, 0));
        let x0 = max(x - rx, 0);
        let x1 = min(x + rx, max(i32(sw) - 1, 0));
        let row_off = global_id.y * sw;
        var sum = vec4<f32>(0.0);
        for (var xx: i32 = x0; xx <= x1; xx += 1) {
            sum += src_rgba[row_off + u32(xx)];
        }
        dst_rgba[row_off + global_id.x] = sum / f32(max(x1 - x0 + 1, 1));
    } else {
        let ry = min(rad, max(i32(sh) - 1, 0));
        let y0 = max(y - ry, 0);
        let y1 = min(y + ry, max(i32(sh) - 1, 0));
        var sum = vec4<f32>(0.0);
        for (var yy: i32 = y0; yy <= y1; yy += 1) {
            sum += src_rgba[u32(yy) * sw + global_id.x];
        }
        dst_rgba[global_id.y * sw + global_id.x] = sum / f32(max(y1 - y0 + 1, 1));
    }
//!elif PASS_MODE == 6
    if (global_id.x >= sw || global_id.y >= sh) {
        return;
    }
    let idx = global_id.y * sw + global_id.x;
    let stats = src_rgba[idx];
    let mean_i = stats.x;
    let mean_p = stats.y;
    let variance = max(stats.z - mean_i * mean_i, 0.0);
    let cov = stats.w - mean_i * mean_p;
    let eps = max(params.dehaze_params.y, MIN_GUIDED_EPS);
    let slope = sanitize_finite_f32(cov / (variance + eps), 0.0);
    let bias = sanitize_finite_f32(mean_p - slope * mean_i, mean_p);
    dst_rgba[idx] = vec4<f32>(slope, bias, 0.0, 0.0);
//!else
    if (global_id.x >= w || global_id.y >= h) {
        return;
    }
    let idx = global_id.y * w + global_id.x;
    let flags = params.dims_and_flags.w;
    let dehaze_active = (flags & FLAG_DEHAZE_ACTIVE) != 0u;
    let grad_active = (flags & FLAG_GRAD_ND_ACTIVE) != 0u;

    var lin = decode_domain_linear(src_rgba[idx].rgb);
    if (dehaze_active) {
        lin = sanitize_nonneg_vec3(lin);
        let air = load_resolved_airlight();
        let min_t = clamp(params.dehaze_params.z, MIN_TRANSMISSION_FLOOR, 1.0);
        let strength = params.dehaze_params.x;
        if (strength > 0.0) {
            let ab = sample_sub_ab_bilinear(global_id.x, global_id.y, sw, sh, stride);
            let inv_air_luma = 1.0 / max(luma709_lin(air), AIRLIGHT_MIN_CH);
            let guide = clamp(luma709_lin(lin) * inv_air_luma, 0.0, GUIDE_LUMA_MAX);
            let raw_t = ab.x * guide + ab.y;
            let t_safe = clamp(sanitize_finite_f32(raw_t, min_t), min_t, 1.0);
            let inv_t = 1.0 / t_safe;
            lin = sanitize_nonneg_vec3((lin - air) * inv_t + air);
        } else if (strength < 0.0) {
            let fog_str = clamp(-strength, 0.0, 1.0);
            let y_val = clamp(luma709_lin(lin), 0.0, 1.0);
            let fog_alpha = fog_str * FOG_VEIL_GAIN * (1.0 - FOG_LUMA_ATTEN * y_val);
            let trans = clamp(1.0 - fog_alpha, min_t, 1.0);
            let veil = 1.0 - trans;
            lin = lin + (air - min(lin, air)) * veil;
        }
    }

    if (grad_active) {
        let full_w = max(params.tile_and_full_dims.z, 1.0);
        let full_h = max(params.tile_and_full_dims.w, 1.0);
        let u = (f32(global_id.x) + params.tile_and_full_dims.x + 0.5) / full_w;
        let v = (f32(global_id.y) + params.tile_and_full_dims.y + 0.5) / full_h;
        let d = (u - params.grad_nd_geom.x) * params.grad_nd_geom.z
            + (params.grad_nd_geom.y - v) * params.grad_nd_geom.w;
        var weight: f32 = 0.0;
        if ((flags & FLAG_GRAD_ND_HARD_EDGE) != 0u) {
            if (d >= 0.0) {
                weight = 1.0;
            }
        } else {
            let hs = params.grad_nd_absorb.w;
            weight = smoothstep_safe(-hs, hs, d);
        }
        let trans_rgb = exp2(params.grad_nd_absorb.xyz * weight);
        lin = vec3<f32>(
            sanitize_finite_f32(lin.r, 0.0) * trans_rgb.r,
            sanitize_finite_f32(lin.g, 0.0) * trans_rgb.g,
            sanitize_finite_f32(lin.b, 0.0) * trans_rgb.b
        );
    }

    dst_rgba[idx] = vec4<f32>(encode_domain_from_linear(lin), 1.0);
//!endif
}
