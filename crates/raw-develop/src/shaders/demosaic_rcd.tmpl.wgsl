/*! ---
name: demosaic_rcd
description: "Single-dispatch workgroup-tiled Ratio Corrected Demosaicing (RCD) with LDS-staged DPC/GIC, High-ISO Dual Wiener LMMSE, and 3x3 Scharr detail blend across all 4 BayerCfa layouts"
params:
  - DUAL_LMMSE = bool := false
test-matrix:
  - { DUAL_LMMSE: false }
  - { DUAL_LMMSE: true }
--- */

alias RgbaPixel = vec4<f32>;

const WG_WIDTH: u32 = 16u;
const WG_HEIGHT: u32 = 8u;
const WG_THREADS: u32 = WG_WIDTH * WG_HEIGHT;

const HALO_RAW: i32 = 10;
const RAW_W: u32 = 36u;
const RAW_H: u32 = 28u;
const RAW_ELEMENTS: u32 = RAW_W * RAW_H;

// Bank-conflict-free stride 33 for 32x24 DPC staging tile (33 * 24 = 792 floats = 3,168 B).
const HALO_DPC: i32 = 8;
const DPC_W: u32 = 32u;
const DPC_STRIDE: u32 = 33u;
const DPC_H: u32 = 24u;
const DPC_ELEMENTS: u32 = DPC_W * DPC_H;
const DPC_LDS_LEN: u32 = DPC_STRIDE * DPC_H;

const HALO_CFA: i32 = 6;
const CFA_W: u32 = 28u;
const CFA_H: u32 = 20u;
const CFA_ELEMENTS: u32 = CFA_W * CFA_H;

const STAT_W: u32 = 22u;
const STAT_H: u32 = 14u;
const STAT_ELEMENTS: u32 = STAT_W * STAT_H;

const VH_W: u32 = 20u;
const VH_H: u32 = 12u;
const VH_ELEMENTS: u32 = VH_W * VH_H;

const PQ_W: u32 = 18u;
const PQ_H: u32 = 10u;
const PQ_ELEMENTS: u32 = PQ_W * PQ_H;

// Reused offsets inside `shared_dpc` after Stage 1 completes (240 + 240 + 180 = 660 <= 792).
const OFF_VH_DIR: u32 = 0u;
const OFF_GREEN: u32 = VH_ELEMENTS;
const OFF_PQ_DIR: u32 = VH_ELEMENTS * 2u;

// Reused offsets inside `shared_scratch` after Stage 2D completes (180 * 3 = 540 <= 1008).
const OFF_RCD_R: u32 = 0u;
const OFF_RCD_G: u32 = PQ_ELEMENTS;
const OFF_RCD_B: u32 = PQ_ELEMENTS * 2u;

const CFA_RED: u32 = 0u;
const CFA_GREEN: u32 = 1u;
const CFA_BLUE: u32 = 2u;

const DPC_NEIGHBORS: u32 = 8u;
const DPC_OUTER_CROSS_WEIGHT: f32 = 0.125;
const GIC_NEIGHBOR_WEIGHT: f32 = 0.25;
const GIC_BLEND_FACTOR: f32 = 0.25;
const GIC_MAX_FLAT_VARIATION: f32 = 0.004;

const RCD_EPS: f32 = 1e-5;
const OPAQUE_ALPHA: f32 = 1.0;

const LUMA_R: f32 = 0.2126;
const LUMA_G: f32 = 0.7152;
const LUMA_B: f32 = 0.0722;
const INV_NINE: f32 = 1.0 / 9.0;
const INV_SIXTEEN: f32 = 1.0 / 16.0;
const RCD_DUAL_LUMA_NOISE_SCALE: f32 = 0.75;
const RCD_WIENER_LUMA_VAR_MULT: f32 = 1.5;
const RCD_WIENER_CHROMA_VAR_MULT: f32 = 2.5;
const HF_LAP_SCALE: f32 = 0.35;

const FC_DEADBAND_LO: f32 = 0.04;
const FC_DEADBAND_HI: f32 = 0.10;
const FC_NOISE_LO_MULT: f32 = 2.0;
const FC_NOISE_HI_MULT: f32 = 3.8;
const FC_MID_CH_LO: f32 = 0.08;
const FC_MID_CH_HI: f32 = 0.20;
const SPEC_PEAK_LO: f32 = 0.75;
const SPEC_PEAK_HI: f32 = 1.05;
const SPEC_LUMA_FLOOR_LO: f32 = 0.30;
const SPEC_LUMA_FLOOR_HI: f32 = 0.50;
const SPEC_LUMA_SPIKE_LO: f32 = 0.12;
const SPEC_LUMA_SPIKE_HI: f32 = 0.35;
const SPEC_REL_CHROMA_LO: f32 = 0.10;
const SPEC_REL_CHROMA_HI: f32 = 0.28;
const SPEC_ACHROMATIC_LO: f32 = 0.95;
const SPEC_ACHROMATIC_HI: f32 = 1.25;
const CLIP_SPEC_MIN_LO: f32 = 0.95;
const CLIP_SPEC_MIN_HI: f32 = 1.25;
const CLIP_SPEC_PEAK_LO: f32 = 1.10;
const CLIP_SPEC_PEAK_HI: f32 = 1.35;

struct DemosaicRcdUniforms {
    // [width, height, packed_cfa_colors, dual_lmmse_enabled]
    dims_and_cfa: vec4<u32>,
    // [black_level, dpc_threshold, gic_threshold, pedestal]
    sensor_params: vec4<f32>,
    // [noise_a, noise_b, scharr_t0_mult, scharr_t1_mult]
    noise_and_dual: vec4<f32>,
}

@group(0) @binding(0) var<storage, read> input_cfa: array<f32>;
@group(0) @binding(1) var<storage, read_write> output_rgba: array<RgbaPixel>;
@group(0) @binding(2) var<uniform> params: DemosaicRcdUniforms;

// Total LDS <= 9.2 KiB across both standard and DUAL_LMMSE modes (well within WebGPU 16 KiB):
// - Stage 1: shared_scratch holds 36x28 raw CFA, shared_dpc holds 32x24 (stride 33) DPC CFA -> shared_cfa (28x20)
// - Stage 2: shared_scratch holds stat_a[0..308] & stat_b[308..616]; shared_dpc holds vh_dir/green/pq_dir.
// - Stage 4: shared_scratch holds 18x10 RCD R/G/B planes [0..180], [180..360], [360..540].
var<workgroup> shared_cfa: array<array<f32, CFA_W>, CFA_H>;
var<workgroup> shared_scratch: array<f32, RAW_ELEMENTS>;
var<workgroup> shared_dpc: array<f32, DPC_LDS_LEN>;

fn sqr(v: f32) -> f32 {
    return v * v;
}

fn slot_of_signed(gx: i32, gy: i32) -> u32 {
    return u32(((gy & 1) << 1) | (gx & 1));
}

fn slot_color(slot_idx: u32) -> u32 {
    return (params.dims_and_cfa.z >> (slot_idx * 2u)) & 3u;
}

fn stat_a_at(ay: i32, ax: i32) -> f32 {
    return shared_scratch[u32(ay) * STAT_W + u32(ax)];
}

fn stat_b_at(ay: i32, ax: i32) -> f32 {
    return shared_scratch[STAT_ELEMENTS + u32(ay) * STAT_W + u32(ax)];
}

fn vh_dir_at(sy: i32, sx: i32) -> f32 {
    return shared_dpc[OFF_VH_DIR + u32(sy) * VH_W + u32(sx)];
}

fn green_at(sy: i32, sx: i32) -> f32 {
    return shared_dpc[OFF_GREEN + u32(sy) * VH_W + u32(sx)];
}

fn pq_dir_at(qy: i32, qx: i32) -> f32 {
    return shared_dpc[OFF_PQ_DIR + u32(qy) * PQ_W + u32(qx)];
}

fn raw_lds_at(rx: i32, ry: i32) -> f32 {
    return shared_scratch[u32(ry) * RAW_W + u32(rx)];
}

fn dpc_lds_at(dx: i32, dy: i32) -> f32 {
    return shared_dpc[u32(dy) * DPC_STRIDE + u32(dx)];
}

fn rcd_r_at(qy: i32, qx: i32) -> f32 {
    return shared_scratch[OFF_RCD_R + u32(qy) * PQ_W + u32(qx)];
}

fn rcd_g_at(qy: i32, qx: i32) -> f32 {
    return shared_scratch[OFF_RCD_G + u32(qy) * PQ_W + u32(qx)];
}

fn rcd_b_at(qy: i32, qx: i32) -> f32 {
    return shared_scratch[OFF_RCD_B + u32(qy) * PQ_W + u32(qx)];
}

fn cs_pair(a: f32, b: f32) -> vec2<f32> {
    return vec2<f32>(min(a, b), max(a, b));
}

fn sort9(v_in: array<f32, 9>) -> array<f32, 9> {
    var v = v_in;
    var p = cs_pair(v[0], v[1]); v[0] = p.x; v[1] = p.y;
    p = cs_pair(v[3], v[4]); v[3] = p.x; v[4] = p.y;
    p = cs_pair(v[6], v[7]); v[6] = p.x; v[7] = p.y;
    p = cs_pair(v[1], v[2]); v[1] = p.x; v[2] = p.y;
    p = cs_pair(v[4], v[5]); v[4] = p.x; v[5] = p.y;
    p = cs_pair(v[7], v[8]); v[7] = p.x; v[8] = p.y;
    p = cs_pair(v[0], v[1]); v[0] = p.x; v[1] = p.y;
    p = cs_pair(v[3], v[4]); v[3] = p.x; v[4] = p.y;
    p = cs_pair(v[6], v[7]); v[6] = p.x; v[7] = p.y;
    p = cs_pair(v[0], v[3]); v[0] = p.x; v[3] = p.y;
    p = cs_pair(v[3], v[6]); v[3] = p.x; v[6] = p.y;
    p = cs_pair(v[0], v[3]); v[0] = p.x; v[3] = p.y;
    p = cs_pair(v[1], v[4]); v[1] = p.x; v[4] = p.y;
    p = cs_pair(v[4], v[7]); v[4] = p.x; v[7] = p.y;
    p = cs_pair(v[1], v[4]); v[1] = p.x; v[4] = p.y;
    p = cs_pair(v[2], v[5]); v[2] = p.x; v[5] = p.y;
    p = cs_pair(v[5], v[8]); v[5] = p.x; v[8] = p.y;
    p = cs_pair(v[2], v[5]); v[2] = p.x; v[5] = p.y;
    p = cs_pair(v[1], v[3]); v[1] = p.x; v[3] = p.y;
    p = cs_pair(v[5], v[7]); v[5] = p.x; v[7] = p.y;
    p = cs_pair(v[2], v[6]); v[2] = p.x; v[6] = p.y;
    p = cs_pair(v[4], v[6]); v[4] = p.x; v[6] = p.y;
    p = cs_pair(v[2], v[4]); v[2] = p.x; v[4] = p.y;
    p = cs_pair(v[2], v[3]); v[2] = p.x; v[3] = p.y;
    p = cs_pair(v[5], v[6]); v[5] = p.x; v[6] = p.y;
    return v;
}

fn smoothstep_f32(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = max(edge1 - edge0, RCD_EPS);
    let t = clamp((x - edge0) / span, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

// Even-step CFA-phase-preserving mirror clamping at sensor boundaries.
fn mirror_cfa_coord(coord: i32, limit: i32) -> u32 {
    if (limit <= 1) {
        return 0u;
    }
    if (limit == 2) {
        return u32(coord & 1);
    }
    var c = coord;
    if (c < 0) {
        c = -c;
    }
    let max_idx = limit - 1;
    if (c > max_idx) {
        c = 2 * max_idx - c;
    }
    if (c < 0) {
        c = c & 1;
    }
    if (c > max_idx) {
        let p = c & 1;
        if ((max_idx & 1) == p) {
            c = max_idx;
        } else {
            c = max_idx - 1;
        }
    }
    return u32(c);
}

fn load_raw_cfa(gx: i32, gy: i32) -> f32 {
    let w_i32 = i32(params.dims_and_cfa.x);
    let h_i32 = i32(params.dims_and_cfa.y);
    let ux = mirror_cfa_coord(gx, w_i32);
    let uy = mirror_cfa_coord(gy, h_i32);
    let idx = uy * params.dims_and_cfa.x + ux;
    let safe_idx = min(idx, max(arrayLength(&input_cfa), 1u) - 1u);
    return input_cfa[safe_idx] - params.sensor_params.x;
}

fn eval_dpc_from_raw_lds(rx: i32, ry: i32, dpc_t: f32) -> f32 {
    let center = raw_lds_at(rx, ry);
    if (dpc_t <= 0.0) {
        return center;
    }
    let sc_n = array<f32, DPC_NEIGHBORS>(
        raw_lds_at(rx - 2, ry - 2),
        raw_lds_at(rx, ry - 2),
        raw_lds_at(rx + 2, ry - 2),
        raw_lds_at(rx - 2, ry),
        raw_lds_at(rx + 2, ry),
        raw_lds_at(rx - 2, ry + 2),
        raw_lds_at(rx, ry + 2),
        raw_lds_at(rx + 2, ry + 2),
    );
    var max_n = sc_n[0];
    var min_n = sc_n[0];
    for (var i = 1u; i < DPC_NEIGHBORS; i += 1u) {
        let v = sc_n[i];
        max_n = max(max_n, v);
        min_n = min(min_n, v);
    }
    if (center < min_n - dpc_t) {
        return clamp(center, min_n, max_n);
    }
    if (center > max_n + dpc_t) {
        let cross_hi = max(
            max(raw_lds_at(rx - 1, ry), raw_lds_at(rx + 1, ry)),
            max(raw_lds_at(rx, ry - 1), raw_lds_at(rx, ry + 1)),
        );
        let outer_cross_avg = DPC_OUTER_CROSS_WEIGHT * (
            raw_lds_at(rx - 2, ry - 1) + raw_lds_at(rx + 2, ry - 1)
            + raw_lds_at(rx - 2, ry + 1) + raw_lds_at(rx + 2, ry + 1)
            + raw_lds_at(rx - 1, ry - 2) + raw_lds_at(rx + 1, ry - 2)
            + raw_lds_at(rx - 1, ry + 2) + raw_lds_at(rx + 1, ry + 2)
        );
        let is_optical_pinpoint = cross_hi > max_n + dpc_t && (cross_hi - outer_cross_avg) > dpc_t;
        if (!is_optical_pinpoint) {
            return clamp(center, min_n, max_n);
        }
    }
    return center;
}

const GIC_DEFAULT_THRESHOLD: f32 = 0.1;
const GIC_MAX_BLEND_FACTOR: f32 = 0.5;

fn gic_blend_for_threshold(gic_t: f32) -> f32 {
    if (gic_t <= GIC_DEFAULT_THRESHOLD) {
        return GIC_BLEND_FACTOR * (gic_t / GIC_DEFAULT_THRESHOLD);
    }
    let t = clamp((gic_t - GIC_DEFAULT_THRESHOLD) / (1.0 - GIC_DEFAULT_THRESHOLD), 0.0, 1.0);
    return GIC_BLEND_FACTOR + (GIC_MAX_BLEND_FACTOR - GIC_BLEND_FACTOR) * t;
}

fn eval_gic_from_dpc_lds(dx: i32, dy: i32, gx: i32, gy: i32, gic_t: f32) -> f32 {
    let center = dpc_lds_at(dx, dy);
    if (gic_t <= 0.0 || slot_color(slot_of_signed(gx, gy)) != CFA_GREEN) {
        return center;
    }
    let g0 = dpc_lds_at(dx - 1, dy - 1);
    let g1 = dpc_lds_at(dx + 1, dy - 1);
    let g2 = dpc_lds_at(dx - 1, dy + 1);
    let g3 = dpc_lds_at(dx + 1, dy + 1);
    let s0 = dpc_lds_at(dx, dy - 2);
    let s1 = dpc_lds_at(dx - 2, dy);
    let s2 = dpc_lds_at(dx + 2, dy);
    let s3 = dpc_lds_at(dx, dy + 2);

    let other_min = min(min(g0, g1), min(g2, g3));
    let other_max = max(max(g0, g1), max(g2, g3));
    let same_min = min(min(s0, s1), min(s2, s3));
    let same_max = max(max(s0, s1), max(s2, s3));
    let other_avg = (g0 + g1 + g2 + g3) * GIC_NEIGHBOR_WEIGHT;
    let same_avg = (s0 + s1 + s2 + s3) * GIC_NEIGHBOR_WEIGHT;
    let flat_lim = min(gic_t, GIC_MAX_FLAT_VARIATION);
    if ((other_max - other_min) < flat_lim
        && (same_max - same_min) < flat_lim
        && abs(center - same_avg) < flat_lim
        && abs(center - other_avg) < gic_t) {
        return center + gic_blend_for_threshold(gic_t) * (other_avg - center);
    }
    return center;
}

// 7-tap color-difference fluctuation energy along unit step (ux, uy).
fn eval_axis_fluctuation(cx: i32, cy: i32, ux: i32, uy: i32) -> f32 {
    let m3 = shared_cfa[cy - 3 * uy][cx - 3 * ux];
    let m2 = shared_cfa[cy - 2 * uy][cx - 2 * ux];
    let m1 = shared_cfa[cy - uy][cx - ux];
    let p0 = shared_cfa[cy][cx];
    let p1 = shared_cfa[cy + uy][cx + ux];
    let p2 = shared_cfa[cy + 2 * uy][cx + 2 * ux];
    let p3 = shared_cfa[cy + 3 * uy][cx + 3 * ux];

    let diff1 = m1 - p1;
    let lap2 = m2 - 2.0 * p0 + p2;
    let hpf4 = m3 - 2.0 * m2 - m1 + 4.0 * p0 - p1 - 2.0 * p2 + p3;
    return sqr(diff1) + 0.5 * sqr(lap2) + 0.25 * sqr(hpf4);
}

fn one_sided_ratio_green(c0: f32, cm1: f32, cm2: f32, ped: f32) -> f32 {
    let c0_p = max(c0, 0.0);
    let cm1_p = max(cm1, 0.0);
    let cm2_p = max(cm2, 0.0);
    let cm1_n = min(cm1, 0.0);
    let l0 = 0.5 * (c0_p + cm1_p);
    let l1 = 0.5 * (cm2_p + cm1_p);
    let ratio = (2.0 * (l0 + ped)) / (2.0 * ped + RCD_EPS + l0 + l1);
    return cm1_p * ratio + cm1_n;
}

fn reconstruct_green_at_site(sx: i32, sy: i32, gx: i32, gy: i32) -> f32 {
    let cx = sx + 4;
    let cy = sy + 4;
    let c0 = shared_cfa[cy][cx];
    if (slot_color(slot_of_signed(gx, gy)) == CFA_GREEN) {
        return c0;
    }
    let ped = params.sensor_params.w;

    let cw1 = shared_cfa[cy][cx - 1];
    let cw2 = shared_cfa[cy][cx - 2];
    let cw3 = shared_cfa[cy][cx - 3];
    let ce1 = shared_cfa[cy][cx + 1];
    let ce2 = shared_cfa[cy][cx + 2];
    let ce3 = shared_cfa[cy][cx + 3];
    let g_w = one_sided_ratio_green(c0, cw1, cw2, ped);
    let g_e = one_sided_ratio_green(c0, ce1, ce2, ped);
    let grad_w = sqr(c0 - cw2) + sqr(cw1 - cw3);
    let grad_e = sqr(c0 - ce2) + sqr(ce1 - ce3);
    let e_w = (grad_w + 0.5 * RCD_EPS) / (grad_w + grad_e + RCD_EPS);
    let g_h = clamp(mix(g_w, g_e, e_w), min(cw1, ce1), max(cw1, ce1));

    let cn1 = shared_cfa[cy - 1][cx];
    let cn2 = shared_cfa[cy - 2][cx];
    let cn3 = shared_cfa[cy - 3][cx];
    let cs1 = shared_cfa[cy + 1][cx];
    let cs2 = shared_cfa[cy + 2][cx];
    let cs3 = shared_cfa[cy + 3][cx];
    let g_n = one_sided_ratio_green(c0, cn1, cn2, ped);
    let g_s = one_sided_ratio_green(c0, cs1, cs2, ped);
    let grad_n = sqr(c0 - cn2) + sqr(cn1 - cn3);
    let grad_s = sqr(c0 - cs2) + sqr(cs1 - cs3);
    let s_w = (grad_n + 0.5 * RCD_EPS) / (grad_n + grad_s + RCD_EPS);
    let g_v = clamp(mix(g_n, g_s, s_w), min(cn1, cs1), max(cn1, cs1));

    let vh = vh_dir_at(sy, sx);
    return mix(g_v, g_h, vh);
}

fn reconstruct_rcd_rgb(qx: i32, qy: i32, gx: i32, gy: i32) -> vec3<f32> {
    let sx = qx + 1;
    let sy = qy + 1;
    let cx = qx + 5;
    let cy = qy + 5;

    let c0 = shared_cfa[cy][cx];
    let g0 = green_at(sy, sx);
    let center_c = slot_color(slot_of_signed(gx, gy));

    if (center_c == CFA_RED || center_c == CFA_BLUE) {
        let c_nw = shared_cfa[cy - 1][cx - 1];
        let c_se = shared_cfa[cy + 1][cx + 1];
        let c_ne = shared_cfa[cy - 1][cx + 1];
        let c_sw = shared_cfa[cy + 1][cx - 1];
        let d_nw = c_nw - green_at(sy - 1, sx - 1);
        let d_se = c_se - green_at(sy + 1, sx + 1);
        let d_ne = c_ne - green_at(sy - 1, sx + 1);
        let d_sw = c_sw - green_at(sy + 1, sx - 1);

        let cost_nw = sqr(c0 - shared_cfa[cy - 2][cx - 2]);
        let cost_se = sqr(c0 - shared_cfa[cy + 2][cx + 2]);
        let se_w = (cost_nw + 0.5 * RCD_EPS) / (cost_nw + cost_se + RCD_EPS);
        let d_p = mix(d_nw, d_se, se_w);

        let cost_ne = sqr(c0 - shared_cfa[cy - 2][cx + 2]);
        let cost_sw = sqr(c0 - shared_cfa[cy + 2][cx - 2]);
        let sw_w = (cost_ne + 0.5 * RCD_EPS) / (cost_ne + cost_sw + RCD_EPS);
        let d_q = mix(d_ne, d_sw, sw_w);

        let opp_min = min(min(min(c_nw, c_se), min(c_ne, c_sw)), g0);
        let opp_max = max(max(max(c_nw, c_se), max(c_ne, c_sw)), g0);
        let opp = clamp(g0 + mix(d_p, d_q, pq_dir_at(qy, qx)), opp_min, opp_max);
        if (center_c == CFA_RED) {
            return vec3<f32>(c0, g0, opp);
        }
        return vec3<f32>(opp, g0, c0);
    }

    let c_w = shared_cfa[cy][cx - 1];
    let c_e = shared_cfa[cy][cx + 1];
    let d_w = c_w - green_at(sy, sx - 1);
    let d_e = c_e - green_at(sy, sx + 1);
    let cost_w = sqr(c0 - shared_cfa[cy][cx - 2]) / (0.25 + vh_dir_at(sy, sx - 1));
    let cost_e = sqr(c0 - shared_cfa[cy][cx + 2]) / (0.25 + vh_dir_at(sy, sx + 1));
    let e_w = (cost_w + 0.5 * RCD_EPS) / (cost_w + cost_e + RCD_EPS);
    let ch_horiz = clamp(g0 + mix(d_w, d_e, e_w), min(min(c_w, c_e), g0), max(max(c_w, c_e), g0));

    let c_n = shared_cfa[cy - 1][cx];
    let c_s = shared_cfa[cy + 1][cx];
    let d_n = c_n - green_at(sy - 1, sx);
    let d_s = c_s - green_at(sy + 1, sx);
    let cost_n = sqr(c0 - shared_cfa[cy - 2][cx]) / (1.25 - vh_dir_at(sy - 1, sx));
    let cost_s = sqr(c0 - shared_cfa[cy + 2][cx]) / (1.25 - vh_dir_at(sy + 1, sx));
    let s_w = (cost_n + 0.5 * RCD_EPS) / (cost_n + cost_s + RCD_EPS);
    let ch_vert = clamp(g0 + mix(d_n, d_s, s_w), min(min(c_n, c_s), g0), max(max(c_n, c_s), g0));

    if (slot_color(slot_of_signed(gx + 1, gy)) == CFA_RED) {
        return vec3<f32>(ch_horiz, g0, ch_vert);
    }
    return vec3<f32>(ch_vert, g0, ch_horiz);
}

fn suppress_false_color_from_window(
    rgb0: vec3<f32>,
    y_n: array<f32, 9>,
    dr_n: array<f32, 9>,
    db_n: array<f32, 9>,
) -> vec3<f32> {
    let sr = sort9(dr_n);
    let sb = sort9(db_n);
    let sy = sort9(y_n);
    let med_dr = sr[4];
    let med_db = sb[4];
    let med_y = sy[4];
    let y0 = y_n[4];
    let dr0 = dr_n[4];
    let db0 = db_n[4];

    let peak = max(rgb0.r, max(rgb0.g, rgb0.b));
    let min_ch = min(rgb0.r, min(rgb0.g, rgb0.b));
    let mid_ch = (rgb0.r + rgb0.g + rgb0.b) - peak - min_ch;

    let clamped_dr = clamp(dr0, sr[2], sr[6]);
    let clamped_db = clamp(db0, sb[2], sb[6]);
    let excess = max(abs(dr0 - clamped_dr), abs(db0 - clamped_db));
    let sigma_c = sqrt(max(params.noise_and_dual.x * max(y0, 0.0) + params.noise_and_dual.y, 0.0));
    let dead_lo = max(FC_DEADBAND_LO, FC_NOISE_LO_MULT * sigma_c);
    let dead_hi = max(FC_DEADBAND_HI, FC_NOISE_HI_MULT * sigma_c);
    let g_mid = smoothstep_f32(FC_MID_CH_LO, FC_MID_CH_HI, mid_ch);
    let w_fc = smoothstep_f32(dead_lo, dead_hi, excess) * g_mid;
    let dr_fc = mix(dr0, clamped_dr, w_fc);
    let db_fc = mix(db0, clamped_db, w_fc);

    let luma_spike = y0 - med_y;
    let chroma_from_med = max(abs(dr_fc - med_dr), abs(db_fc - med_db));
    let rel_chroma = chroma_from_med / max(peak, RCD_EPS);
    let g_peak = smoothstep_f32(SPEC_PEAK_LO, SPEC_PEAK_HI, peak);
    let g_luma = smoothstep_f32(SPEC_LUMA_FLOOR_LO, SPEC_LUMA_FLOOR_HI, y0)
        * smoothstep_f32(SPEC_LUMA_SPIKE_LO, SPEC_LUMA_SPIKE_HI, luma_spike);
    let g_chroma = smoothstep_f32(SPEC_REL_CHROMA_LO, SPEC_REL_CHROMA_HI, rel_chroma);
    let w_spec = g_peak * g_luma * g_chroma;
    let achromatic_mix = smoothstep_f32(SPEC_ACHROMATIC_LO, SPEC_ACHROMATIC_HI, peak);
    let keep_med = 1.0 - achromatic_mix;
    let target_dr = med_dr * keep_med;
    let target_db = med_db * keep_med;
    let dr_spec = mix(dr_fc, target_dr, w_spec);
    let db_spec = mix(db_fc, target_db, w_spec);

    let w_clip = smoothstep_f32(CLIP_SPEC_MIN_LO, CLIP_SPEC_MIN_HI, min_ch)
        * smoothstep_f32(CLIP_SPEC_PEAK_LO, CLIP_SPEC_PEAK_HI, peak);
    let keep_clip = 1.0 - w_clip;
    let dr_out = dr_spec * keep_clip;
    let db_out = db_spec * keep_clip;

    let d_dr = dr_out - dr0;
    let d_db = db_out - db0;
    let dg = -(LUMA_R * d_dr + LUMA_B * d_db);
    return vec3<f32>(rgb0.r + dg + d_dr, rgb0.g + dg, rgb0.b + dg + d_db);
}

fn suppress_false_color_and_specular_3x3(qx: i32, qy: i32) -> vec3<f32> {
    var y_n: array<f32, 9>;
    var dr_n: array<f32, 9>;
    var db_n: array<f32, 9>;
    var k = 0u;
    for (var dy: i32 = -1; dy <= 1; dy += 1) {
        for (var dx: i32 = -1; dx <= 1; dx += 1) {
            let r_i = rcd_r_at(qy + dy, qx + dx);
            let g_i = rcd_g_at(qy + dy, qx + dx);
            let b_i = rcd_b_at(qy + dy, qx + dx);
            y_n[k] = LUMA_R * r_i + LUMA_G * g_i + LUMA_B * b_i;
            dr_n[k] = r_i - g_i;
            db_n[k] = b_i - g_i;
            k += 1u;
        }
    }
    let rgb0 = vec3<f32>(rcd_r_at(qy, qx), rcd_g_at(qy, qx), rcd_b_at(qy, qx));
    return suppress_false_color_from_window(rgb0, y_n, dr_n, db_n);
}

//!if DUAL_LMMSE
fn blend_dual_wiener_lmmse(qx: i32, qy: i32) -> vec3<f32> {
    var y_n: array<f32, 9>;
    var g_n: array<f32, 9>;
    var dr_n: array<f32, 9>;
    var db_n: array<f32, 9>;
    var mean_y = 0.0;
    var mean_g = 0.0;
    var mean_dr = 0.0;
    var mean_db = 0.0;

    var k = 0u;
    for (var dy: i32 = -1; dy <= 1; dy += 1) {
        for (var dx: i32 = -1; dx <= 1; dx += 1) {
            let r_i = rcd_r_at(qy + dy, qx + dx);
            let g_i = rcd_g_at(qy + dy, qx + dx);
            let b_i = rcd_b_at(qy + dy, qx + dx);
            let y_i = LUMA_R * r_i + LUMA_G * g_i + LUMA_B * b_i;
            let dr_i = r_i - g_i;
            let db_i = b_i - g_i;
            y_n[k] = y_i;
            g_n[k] = g_i;
            dr_n[k] = dr_i;
            db_n[k] = db_i;
            mean_y += y_i;
            mean_g += g_i;
            mean_dr += dr_i;
            mean_db += db_i;
            k += 1u;
        }
    }
    let rgb0 = vec3<f32>(rcd_r_at(qy, qx), rcd_g_at(qy, qx), rcd_b_at(qy, qx));
    let rgb_rcd = suppress_false_color_from_window(rgb0, y_n, dr_n, db_n);
    if (params.dims_and_cfa.w == 0u) {
        return rgb_rcd;
    }

    mean_y *= INV_NINE;
    mean_g *= INV_NINE;
    mean_dr *= INV_NINE;
    mean_db *= INV_NINE;

    var var_g = 0.0;
    var var_dr = 0.0;
    var var_db = 0.0;
    for (var i = 0u; i < 9u; i += 1u) {
        var_g += sqr(g_n[i] - mean_g);
        var_dr += sqr(dr_n[i] - mean_dr);
        var_db += sqr(db_n[i] - mean_db);
    }
    var_g *= INV_NINE;
    var_dr *= INV_NINE;
    var_db *= INV_NINE;

    let sigma_cfa_sq = max(params.noise_and_dual.x * max(mean_y, 0.0) + params.noise_and_dual.y, 1e-8);
    let nv_g = RCD_WIENER_LUMA_VAR_MULT * sigma_cfa_sq;
    let nv_c = RCD_WIENER_CHROMA_VAR_MULT * sigma_cfa_sq;

    let sig_g = max(var_g - nv_g, 0.0);
    let sig_dr = max(var_dr - nv_c, 0.0);
    let sig_db = max(var_db - nv_c, 0.0);

    let g_lmmse = mean_g + (sig_g / (sig_g + nv_g + RCD_EPS)) * (g_n[4] - mean_g);
    let dr_lmmse = mean_dr + (sig_dr / (sig_dr + nv_c + RCD_EPS)) * (dr_n[4] - mean_dr);
    let db_lmmse = mean_db + (sig_db / (sig_db + nv_c + RCD_EPS)) * (db_n[4] - mean_db);
    let rgb_lmmse = vec3<f32>(g_lmmse + dr_lmmse, g_lmmse, g_lmmse + db_lmmse);

    let gx_s = (3.0 * (y_n[2] - y_n[0]) + 10.0 * (y_n[5] - y_n[3]) + 3.0 * (y_n[8] - y_n[6])) * INV_SIXTEEN;
    let gy_s = (3.0 * (y_n[6] - y_n[0]) + 10.0 * (y_n[7] - y_n[1]) + 3.0 * (y_n[8] - y_n[2])) * INV_SIXTEEN;
    let grad_scharr = sqrt(gx_s * gx_s + gy_s * gy_s);
    let hf_lap = HF_LAP_SCALE * max(abs(2.0 * y_n[4] - y_n[3] - y_n[5]), abs(2.0 * y_n[4] - y_n[1] - y_n[7]));
    let detail_energy = max(grad_scharr, hf_lap);

    let sigma_luma = RCD_DUAL_LUMA_NOISE_SCALE * sqrt(sigma_cfa_sq);
    let t0 = params.noise_and_dual.z * sigma_luma;
    let t1 = params.noise_and_dual.w * sigma_luma;
    let t = clamp((detail_energy - t0) / max(t1 - t0, RCD_EPS), 0.0, 1.0);
    let detail_mask = t * t * (3.0 - 2.0 * t);
    return mix(rgb_lmmse, rgb_rcd, detail_mask);
}
//!endif

@compute @workgroup_size(WG_WIDTH, WG_HEIGHT, 1)
fn main(
    @builtin(global_invocation_id) global_id: vec3<u32>,
    @builtin(local_invocation_id) local_id: vec3<u32>,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
) {
    let group_origin = vec2<i32>(i32(workgroup_id.x * WG_WIDTH), i32(workgroup_id.y * WG_HEIGHT));
    let local_idx = local_id.y * WG_WIDTH + local_id.x;
    let dpc_t = params.sensor_params.y;
    let gic_t = params.sensor_params.z;

    // Stage 1: Cooperative LDS-staged CFA load with DPC + GIC (1 global load per raw pixel vs 81!).
    if (dpc_t <= 0.0 && gic_t <= 0.0) {
        for (var i = local_idx; i < CFA_ELEMENTS; i += WG_THREADS) {
            let ty = i / CFA_W;
            let tx = i % CFA_W;
            shared_cfa[ty][tx] = load_raw_cfa(
                group_origin.x + i32(tx) - HALO_CFA,
                group_origin.y + i32(ty) - HALO_CFA,
            );
        }
        workgroupBarrier();
    } else {
        // Stage 1a: Load 36x28 raw CFA tile once into shared_scratch.
        for (var i = local_idx; i < RAW_ELEMENTS; i += WG_THREADS) {
            let ry = i / RAW_W;
            let rx = i % RAW_W;
            shared_scratch[i] = load_raw_cfa(
                group_origin.x + i32(rx) - HALO_RAW,
                group_origin.y + i32(ry) - HALO_RAW,
            );
        }
        workgroupBarrier();

        // Stage 1b: Evaluate 32x24 DPC from shared_scratch -> shared_dpc (bank-conflict-free stride 33).
        for (var i = local_idx; i < DPC_ELEMENTS; i += WG_THREADS) {
            let dy = i / DPC_W;
            let dx = i % DPC_W;
            shared_dpc[dy * DPC_STRIDE + dx] = eval_dpc_from_raw_lds(i32(dx) + 2, i32(dy) + 2, dpc_t);
        }
        workgroupBarrier();

        // Stage 1c: Evaluate 28x20 GIC from shared_dpc -> shared_cfa.
        for (var i = local_idx; i < CFA_ELEMENTS; i += WG_THREADS) {
            let ty = i / CFA_W;
            let tx = i % CFA_W;
            let gx = group_origin.x + i32(tx) - HALO_CFA;
            let gy = group_origin.y + i32(ty) - HALO_CFA;
            shared_cfa[ty][tx] = eval_gic_from_dpc_lds(i32(tx) + 2, i32(ty) + 2, gx, gy, gic_t);
        }
        workgroupBarrier();
    }

    // Stage 2A: Raw V & H 7-tap fluctuation energy on 22x14 tile (stored in shared_scratch).
    for (var i = local_idx; i < STAT_ELEMENTS; i += WG_THREADS) {
        let ay = i32(i / STAT_W);
        let ax = i32(i % STAT_W);
        let cx = ax + 3;
        let cy = ay + 3;
        shared_scratch[i] = eval_axis_fluctuation(cx, cy, 0, 1);
        shared_scratch[STAT_ELEMENTS + i] = eval_axis_fluctuation(cx, cy, 1, 0);
    }
    workgroupBarrier();

    // Stage 2B: Locally smoothed VH_Dir on 20x12 tile (stored in shared_dpc[OFF_VH_DIR..]).
    for (var i = local_idx; i < VH_ELEMENTS; i += WG_THREADS) {
        let sy = i32(i / VH_W);
        let sx = i32(i % VH_W);
        let ax = sx + 1;
        let ay = sy + 1;
        let v_s = 0.5 * stat_a_at(ay, ax)
            + 0.125 * (stat_a_at(ay - 1, ax) + stat_a_at(ay + 1, ax)
                + stat_a_at(ay, ax - 1) + stat_a_at(ay, ax + 1));
        let h_s = 0.5 * stat_b_at(ay, ax)
            + 0.125 * (stat_b_at(ay - 1, ax) + stat_b_at(ay + 1, ax)
                + stat_b_at(ay, ax - 1) + stat_b_at(ay, ax + 1));
        shared_dpc[OFF_VH_DIR + i] = (v_s + 0.5 * RCD_EPS) / (v_s + h_s + RCD_EPS);
    }
    workgroupBarrier();

    // Stage 2C: Raw P (NW-SE) & Q (NE-SW) 7-tap fluctuation energy on 22x14 tile + Green on 20x12.
    for (var i = local_idx; i < STAT_ELEMENTS; i += WG_THREADS) {
        let ay = i32(i / STAT_W);
        let ax = i32(i % STAT_W);
        let cx = ax + 3;
        let cy = ay + 3;
        shared_scratch[i] = eval_axis_fluctuation(cx, cy, 1, 1);
        shared_scratch[STAT_ELEMENTS + i] = eval_axis_fluctuation(cx, cy, 1, -1);
    }
    for (var i = local_idx; i < VH_ELEMENTS; i += WG_THREADS) {
        let sy = i32(i / VH_W);
        let sx = i32(i % VH_W);
        let gx = group_origin.x + sx - 2;
        let gy = group_origin.y + sy - 2;
        shared_dpc[OFF_GREEN + i] = reconstruct_green_at_site(sx, sy, gx, gy);
    }
    workgroupBarrier();

    // Stage 2D: Smoothed PQ_Dir on 18x10 tile (stored in shared_dpc[OFF_PQ_DIR..]).
    for (var i = local_idx; i < PQ_ELEMENTS; i += WG_THREADS) {
        let qy = i32(i / PQ_W);
        let qx = i32(i % PQ_W);
        let ax = qx + 2;
        let ay = qy + 2;
        let p_s = 0.5 * stat_a_at(ay, ax)
            + 0.125 * (stat_a_at(ay - 1, ax - 1) + stat_a_at(ay - 1, ax + 1)
                + stat_a_at(ay + 1, ax - 1) + stat_a_at(ay + 1, ax + 1));
        let q_s = 0.5 * stat_b_at(ay, ax)
            + 0.125 * (stat_b_at(ay - 1, ax - 1) + stat_b_at(ay - 1, ax + 1)
                + stat_b_at(ay + 1, ax - 1) + stat_b_at(ay + 1, ax + 1));
        shared_dpc[OFF_PQ_DIR + i] = (p_s + 0.5 * RCD_EPS) / (p_s + q_s + RCD_EPS);
    }
    workgroupBarrier();

    // Stage 4: Reconstruct RCD RGB on 18x10 tile (1-px apron around 16x8 output) into reused shared_scratch.
    for (var i = local_idx; i < PQ_ELEMENTS; i += WG_THREADS) {
        let qy = i32(i / PQ_W);
        let qx = i32(i % PQ_W);
        let gx = group_origin.x + qx - 1;
        let gy = group_origin.y + qy - 1;
        let rgb = reconstruct_rcd_rgb(qx, qy, gx, gy);
        shared_scratch[OFF_RCD_R + i] = rgb.r;
        shared_scratch[OFF_RCD_G + i] = rgb.g;
        shared_scratch[OFF_RCD_B + i] = rgb.b;
    }
    workgroupBarrier();

    let px = global_id.x;
    let py = global_id.y;
    if (px >= params.dims_and_cfa.x || py >= params.dims_and_cfa.y) {
        return;
    }
//!if DUAL_LMMSE
    let final_rgb = blend_dual_wiener_lmmse(i32(local_id.x) + 1, i32(local_id.y) + 1);
//!else
    let final_rgb = suppress_false_color_and_specular_3x3(i32(local_id.x) + 1, i32(local_id.y) + 1);
//!endif
    output_rgba[py * params.dims_and_cfa.x + px] = RgbaPixel(final_rgb, OPAQUE_ALPHA);
}
