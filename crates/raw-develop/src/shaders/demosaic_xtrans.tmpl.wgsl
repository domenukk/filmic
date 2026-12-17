/*! ---
name: demosaic_xtrans
description: "Single-dispatch workgroup-tiled Fujifilm X-Trans 6x6 CFA directional homogeneity-guided demosaicing with edge-aware 5x5 color-difference interpolation and 3x3 rank-order false-color suppression"
--- */

alias RgbaPixel = vec4<f32>;

const WG_WIDTH: u32 = 16u;
const WG_HEIGHT: u32 = 8u;
const WG_THREADS: u32 = WG_WIDTH * WG_HEIGHT;

// Total LDS = (36*28 + 28*20 + 22*14 + 18*10*3) * 4 B = 9,664 B (well inside WebGPU 16 KiB limit).
const HALO_RAW: i32 = 10;
const RAW_W: u32 = 36u;
const RAW_H: u32 = 28u;
const RAW_ELEMENTS: u32 = RAW_W * RAW_H;

const HALO_CFA: i32 = 6;
const CFA_W: u32 = 28u;
const CFA_H: u32 = 20u;
const CFA_ELEMENTS: u32 = CFA_W * CFA_H;

const HALO_GREEN: i32 = 3;
const GREEN_W: u32 = 22u;
const GREEN_H: u32 = 14u;
const GREEN_ELEMENTS: u32 = GREEN_W * GREEN_H;

const HALO_RGB: i32 = 1;
const RGB_W: u32 = 18u;
const RGB_H: u32 = 10u;
const RGB_ELEMENTS: u32 = RGB_W * RGB_H;

const OFF_RGB_R: u32 = 0u;
const OFF_RGB_G: u32 = RGB_ELEMENTS;
const OFF_RGB_B: u32 = RGB_ELEMENTS * 2u;

const CFA_RED: u32 = 0u;
const CFA_GREEN: u32 = 1u;
const CFA_BLUE: u32 = 2u;
const XTRANS_PERIOD: u32 = 6u;

const DIR_COST_EPS: f32 = 1e-5;
const WEIGHT_DENOM_EPS: f32 = 1e-6;
const CHROMA_EDGE_EPS: f32 = 1e-4;
const CENTER_LINE_WEIGHT: f32 = 2.0;
const SIDE_LINE_WEIGHT: f32 = 1.0;
const CARDINAL_STEP_SCALE: f32 = 1.0;
const DIAGONAL_STEP_SCALE: f32 = 0.5;
const INV_THREE: f32 = 1.0 / 3.0;
const OPAQUE_ALPHA: f32 = 1.0;

const LUMA_R: f32 = 0.2126;
const LUMA_G: f32 = 0.7152;
const LUMA_B: f32 = 0.0722;
const FC_EPS: f32 = 1e-5;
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

const XTRANS_MIN_HOT_DIM: u32 = 6u;
const XTRANS_PERIOD_I32: i32 = 6;
const HOT_SPIRAL_LEN: u32 = 48u;
const HOT_SPIRAL_OFFSETS: array<vec2<i32>, 48> = array<vec2<i32>, 48>(
    vec2<i32>(-1, 0), vec2<i32>(1, 0), vec2<i32>(0, -1), vec2<i32>(0, 1), vec2<i32>(-1, -1), vec2<i32>(1, -1),
    vec2<i32>(-1, 1), vec2<i32>(1, 1), vec2<i32>(-2, 0), vec2<i32>(2, 0), vec2<i32>(0, -2), vec2<i32>(0, 2),
    vec2<i32>(-2, -1), vec2<i32>(2, -1), vec2<i32>(-2, 1), vec2<i32>(2, 1), vec2<i32>(-1, -2), vec2<i32>(1, -2),
    vec2<i32>(-1, 2), vec2<i32>(1, 2), vec2<i32>(-2, -2), vec2<i32>(2, -2), vec2<i32>(-2, 2), vec2<i32>(2, 2),
    vec2<i32>(-3, 0), vec2<i32>(3, 0), vec2<i32>(0, -3), vec2<i32>(0, 3), vec2<i32>(-3, -1), vec2<i32>(3, -1),
    vec2<i32>(-3, 1), vec2<i32>(3, 1), vec2<i32>(-1, -3), vec2<i32>(1, -3), vec2<i32>(-1, 3), vec2<i32>(1, 3),
    vec2<i32>(-3, -2), vec2<i32>(3, -2), vec2<i32>(-3, 2), vec2<i32>(3, 2), vec2<i32>(-2, -3), vec2<i32>(2, -3),
    vec2<i32>(-2, 3), vec2<i32>(2, 3), vec2<i32>(-4, 0), vec2<i32>(4, 0), vec2<i32>(0, -4), vec2<i32>(0, 4),
);
const HOT_MIN_NOISE_VAR: f32 = 2.25e-8;
const HOT_MAD_TO_SIGMA: f32 = 1.4826022;
const HOT_K_SIGMA: f32 = 5.6;
const HOT_REL_MIN_MULT: f32 = 1.65;
const HOT_STAR_SPILL_FRAC: f32 = 0.25;
const HOT_STAR_MIN_SIGMA_MULT: f32 = 3.0;
const HOT_LINE_SPILL_FRAC: f32 = 0.50;
const HOT_INV_SIX: f32 = 0.16666667;
const HOT_MIN_STAR_HITS: u32 = 2u;
const HOT_NEG_INF: f32 = -1.0e30;

struct DemosaicXTransUniforms {
    // [width, height, false_color_enabled, hot_pixel_enabled]
    dims_and_flags: vec4<u32>,
    // Packed 36x2-bit X-Trans pattern [word0, word1, word2, _pad]
    packed_cfa: vec4<u32>,
    // [noise_a, noise_b, hot_noise_a, hot_noise_b]
    noise_params: vec4<f32>,
}

@group(0) @binding(0) var<storage, read> input_cfa: array<f32>;
@group(0) @binding(1) var<storage, read_write> output_rgba: array<RgbaPixel>;
@group(0) @binding(2) var<uniform> params: DemosaicXTransUniforms;

var<workgroup> shared_raw: array<f32, RAW_ELEMENTS>;
var<workgroup> shared_cfa: array<f32, CFA_ELEMENTS>;
var<workgroup> shared_green: array<f32, GREEN_ELEMENTS>;
var<workgroup> shared_rgb: array<f32, RGB_ELEMENTS * 3u>;

fn clamp_coord(c: i32, limit: i32) -> i32 {
    if (c < 0) {
        return 0;
    }
    let last = limit - 1;
    if (c > last) {
        return last;
    }
    return c;
}

fn xtrans_color_at(cx: i32, cy: i32) -> u32 {
    let rx = u32(cx) % XTRANS_PERIOD;
    let ry = u32(cy) % XTRANS_PERIOD;
    let idx = ry * XTRANS_PERIOD + rx;
    if (idx < 16u) {
        return (params.packed_cfa.x >> (idx * 2u)) & 3u;
    } else if (idx < 32u) {
        return (params.packed_cfa.y >> ((idx - 16u) * 2u)) & 3u;
    } else {
        return (params.packed_cfa.z >> ((idx - 32u) * 2u)) & 3u;
    }
}

fn load_raw_cfa(gx: i32, gy: i32) -> f32 {
    let w_i32 = i32(params.dims_and_flags.x);
    let h_i32 = i32(params.dims_and_flags.y);
    let ux = u32(clamp_coord(gx, w_i32));
    let uy = u32(clamp_coord(gy, h_i32));
    let idx = uy * params.dims_and_flags.x + ux;
    let safe_idx = min(idx, max(arrayLength(&input_cfa), 1u) - 1u);
    return input_cfa[safe_idx];
}

fn raw_lds_at(origin: vec2<i32>, cx: i32, cy: i32) -> f32 {
    let rx = u32(cx - (origin.x - HALO_RAW));
    let ry = u32(cy - (origin.y - HALO_RAW));
    return shared_raw[ry * RAW_W + rx];
}

fn clamp_xtrans_phase(c: i32, limit: i32) -> i32 {
    var wrapped = c;
    if (c < 0) {
        wrapped = min(c + XTRANS_PERIOD_I32, limit - 1);
    } else if (c >= limit) {
        wrapped = max(c - XTRANS_PERIOD_I32, 0);
    }
    return clamp_coord(wrapped, limit);
}

fn cfa_lds_at(origin: vec2<i32>, cx: i32, cy: i32) -> f32 {
    let tx = u32(cx - (origin.x - HALO_CFA));
    let ty = u32(cy - (origin.y - HALO_CFA));
    return shared_cfa[ty * CFA_W + tx];
}

fn green_lds_at(origin: vec2<i32>, cx: i32, cy: i32) -> f32 {
    let sx = u32(cx - (origin.x - HALO_GREEN));
    let sy = u32(cy - (origin.y - HALO_GREEN));
    return shared_green[sy * GREEN_W + sx];
}

fn eval_direction_green_and_cost(
    origin: vec2<i32>,
    cx: i32,
    cy: i32,
    ux: i32,
    uy: i32,
    px: i32,
    py: i32,
    step_scale: f32,
) -> vec2<f32> {
    let w_i32 = i32(params.dims_and_flags.x);
    let h_i32 = i32(params.dims_and_flags.y);

    let xm2 = clamp_coord(cx - 2 * ux, w_i32);
    let ym2 = clamp_coord(cy - 2 * uy, h_i32);
    let xm1 = clamp_coord(cx - ux, w_i32);
    let ym1 = clamp_coord(cy - uy, h_i32);
    let xp1 = clamp_coord(cx + ux, w_i32);
    let yp1 = clamp_coord(cy + uy, h_i32);
    let xp2 = clamp_coord(cx + 2 * ux, w_i32);
    let yp2 = clamp_coord(cy + 2 * uy, h_i32);

    let g_m2 = xtrans_color_at(xm2, ym2) == CFA_GREEN;
    let g_m1 = xtrans_color_at(xm1, ym1) == CFA_GREEN;
    let g_p1 = xtrans_color_at(xp1, yp1) == CFA_GREEN;
    let g_p2 = xtrans_color_at(xp2, yp2) == CFA_GREEN;

    let vm2 = cfa_lds_at(origin, xm2, ym2);
    let vm1 = cfa_lds_at(origin, xm1, ym1);
    let vp1 = cfa_lds_at(origin, xp1, yp1);
    let vp2 = cfa_lds_at(origin, xp2, yp2);

    var g_cand = 0.0;
    if (g_m1 && g_p1) {
        g_cand = 0.5 * (vm1 + vp1);
    } else if (g_m1 && g_p2) {
        g_cand = (2.0 * vm1 + vp2) * INV_THREE;
    } else if (g_m2 && g_p1) {
        g_cand = (vm2 + 2.0 * vp1) * INV_THREE;
    } else {
        var num = 0.0;
        var den = 0.0;
        if (g_m2) {
            num += 0.5 * vm2;
            den += 0.5;
        }
        if (g_m1) {
            num += vm1;
            den += 1.0;
        }
        if (g_p1) {
            num += vp1;
            den += 1.0;
        }
        if (g_p2) {
            num += 0.5 * vp2;
            den += 0.5;
        }
        g_cand = num / max(den, WEIGHT_DENOM_EPS);
    }

    var energy = 0.0;
    var pair_w = 0.0;
    for (var k: i32 = -1; k <= 1; k += 1) {
        var line_w = SIDE_LINE_WEIGHT;
        if (k == 0) {
            line_w = CENTER_LINE_WEIGHT;
        }
        let bx = cx + k * px;
        let by = cy + k * py;
        var vals: array<f32, 5>;
        var cols: array<u32, 5>;
        for (var s: i32 = -2; s <= 2; s += 1) {
            let nx = clamp_coord(bx + s * ux, w_i32);
            let ny = clamp_coord(by + s * uy, h_i32);
            let slot = u32(s + 2);
            vals[slot] = cfa_lds_at(origin, nx, ny);
            cols[slot] = xtrans_color_at(nx, ny);
        }
        for (var i = 0u; i < 5u; i += 1u) {
            let j_end = min(5u, i + 4u);
            for (var j = i + 1u; j < j_end; j += 1u) {
                if (cols[i] == cols[j]) {
                    let ds = f32(j - i);
                    let diff = (vals[i] - vals[j]) / ds;
                    let pw = (line_w * step_scale) / ds;
                    energy += pw * diff * diff;
                    pair_w += pw;
                }
            }
        }
    }
    let cost = energy / max(pair_w, WEIGHT_DENOM_EPS);
    return vec2<f32>(g_cand, cost);
}

fn reconstruct_xtrans_green(origin: vec2<i32>, cx: i32, cy: i32) -> f32 {
    if (xtrans_color_at(cx, cy) == CFA_GREEN) {
        return cfa_lds_at(origin, cx, cy);
    }
    let d_h = eval_direction_green_and_cost(origin, cx, cy, 1, 0, 0, 1, CARDINAL_STEP_SCALE);
    let d_v = eval_direction_green_and_cost(origin, cx, cy, 0, 1, 1, 0, CARDINAL_STEP_SCALE);
    let d_p = eval_direction_green_and_cost(origin, cx, cy, 1, 1, -1, 1, DIAGONAL_STEP_SCALE);
    let d_q = eval_direction_green_and_cost(origin, cx, cy, 1, -1, 1, 1, DIAGONAL_STEP_SCALE);

    let inv_h = 1.0 / (DIR_COST_EPS + d_h.y);
    let inv_v = 1.0 / (DIR_COST_EPS + d_v.y);
    let inv_p = 1.0 / (DIR_COST_EPS + d_p.y);
    let inv_q = 1.0 / (DIR_COST_EPS + d_q.y);

    let w_h = inv_h * inv_h;
    let w_v = inv_v * inv_v;
    let w_p = inv_p * inv_p;
    let w_q = inv_q * inv_q;

    let g_sum = w_h * d_h.x + w_v * d_v.x + w_p * d_p.x + w_q * d_q.x;
    let w_sum = w_h + w_v + w_p + w_q;
    return g_sum / max(w_sum, WEIGHT_DENOM_EPS);
}

fn reconstruct_xtrans_rgb(origin: vec2<i32>, cx: i32, cy: i32) -> vec3<f32> {
    let w_i32 = i32(params.dims_and_flags.x);
    let h_i32 = i32(params.dims_and_flags.y);
    let g0 = green_lds_at(origin, cx, cy);
    let c0 = xtrans_color_at(cx, cy);
    let raw0 = cfa_lds_at(origin, cx, cy);

    var sum_dr = 0.0;
    var wt_dr = 0.0;
    var sum_db = 0.0;
    var wt_db = 0.0;
    for (var dy: i32 = -2; dy <= 2; dy += 1) {
        for (var dx: i32 = -2; dx <= 2; dx += 1) {
            if (dx == 0 && dy == 0) {
                continue;
            }
            let nx = clamp_coord(cx + dx, w_i32);
            let ny = clamp_coord(cy + dy, h_i32);
            let ch = xtrans_color_at(nx, ny);
            if (ch == CFA_GREEN) {
                continue;
            }
            let d2 = f32(dx * dx + dy * dy);
            let gq = green_lds_at(origin, nx, ny);
            let cd = cfa_lds_at(origin, nx, ny) - gq;
            let wt = 1.0 / (d2 * (CHROMA_EDGE_EPS + abs(g0 - gq)));
            if (ch == CFA_RED) {
                sum_dr += wt * cd;
                wt_dr += wt;
            } else {
                sum_db += wt * cd;
                wt_db += wt;
            }
        }
    }

    var r = max(g0, 0.0);
    if (c0 == CFA_RED) {
        r = raw0;
    } else if (wt_dr > WEIGHT_DENOM_EPS) {
        r = max(g0 + sum_dr / wt_dr, 0.0);
    }

    var b = max(g0, 0.0);
    if (c0 == CFA_BLUE) {
        b = raw0;
    } else if (wt_db > WEIGHT_DENOM_EPS) {
        b = max(g0 + sum_db / wt_db, 0.0);
    }

    return vec3<f32>(r, g0, b);
}

fn cs_pair(a: f32, b: f32) -> vec2<f32> {
    return vec2<f32>(min(a, b), max(a, b));
}

fn sort8(v_in: array<f32, 8>) -> array<f32, 8> {
    var v = v_in;
    var p = cs_pair(v[0], v[1]); v[0] = p.x; v[1] = p.y;
    p = cs_pair(v[2], v[3]); v[2] = p.x; v[3] = p.y;
    p = cs_pair(v[4], v[5]); v[4] = p.x; v[5] = p.y;
    p = cs_pair(v[6], v[7]); v[6] = p.x; v[7] = p.y;
    p = cs_pair(v[0], v[2]); v[0] = p.x; v[2] = p.y;
    p = cs_pair(v[1], v[3]); v[1] = p.x; v[3] = p.y;
    p = cs_pair(v[4], v[6]); v[4] = p.x; v[6] = p.y;
    p = cs_pair(v[5], v[7]); v[5] = p.x; v[7] = p.y;
    p = cs_pair(v[1], v[2]); v[1] = p.x; v[2] = p.y;
    p = cs_pair(v[5], v[6]); v[5] = p.x; v[6] = p.y;
    p = cs_pair(v[0], v[4]); v[0] = p.x; v[4] = p.y;
    p = cs_pair(v[1], v[5]); v[1] = p.x; v[5] = p.y;
    p = cs_pair(v[2], v[6]); v[2] = p.x; v[6] = p.y;
    p = cs_pair(v[3], v[7]); v[3] = p.x; v[7] = p.y;
    p = cs_pair(v[2], v[4]); v[2] = p.x; v[4] = p.y;
    p = cs_pair(v[3], v[5]); v[3] = p.x; v[5] = p.y;
    p = cs_pair(v[1], v[2]); v[1] = p.x; v[2] = p.y;
    p = cs_pair(v[3], v[4]); v[3] = p.x; v[4] = p.y;
    p = cs_pair(v[5], v[6]); v[5] = p.x; v[6] = p.y;
    return v;
}

fn filter_xtrans_hot_pixel(origin: vec2<i32>, cx: i32, cy: i32) -> f32 {
    let val = raw_lds_at(origin, cx, cy);
    if (params.dims_and_flags.w == 0u
        || params.dims_and_flags.x < XTRANS_MIN_HOT_DIM
        || params.dims_and_flags.y < XTRANS_MIN_HOT_DIM) {
        return val;
    }
    let w_i32 = i32(params.dims_and_flags.x);
    let h_i32 = i32(params.dims_and_flags.y);
    let c0 = xtrans_color_at(cx, cy);

    var same8 = array<f32, 8>(val, val, val, val, val, val, val, val);
    var cnt = 0u;
    for (var k = 0u; k < HOT_SPIRAL_LEN; k += 1u) {
        let off = HOT_SPIRAL_OFFSETS[k];
        let nx = clamp_xtrans_phase(cx + off.x, w_i32);
        let ny = clamp_xtrans_phase(cy + off.y, h_i32);
        if (xtrans_color_at(nx, ny) == c0) {
            same8[cnt] = raw_lds_at(origin, nx, ny);
            cnt += 1u;
            if (cnt == 8u) {
                break;
            }
        }
    }
    let s = sort8(same8);
    let mu_hat = (s[0] + s[1] + s[2] + s[3] + s[4] + s[5]) * HOT_INV_SIX;
    let s_hat = (abs(s[0] - mu_hat)
        + abs(s[1] - mu_hat)
        + abs(s[2] - mu_hat)
        + abs(s[3] - mu_hat)
        + abs(s[4] - mu_hat)
        + abs(s[5] - mu_hat)) * HOT_INV_SIX;
    let sigma_n = sqrt(max(params.noise_params.z * max(mu_hat, 0.0) + params.noise_params.w, HOT_MIN_NOISE_VAR));
    let sigma_eff = max(sigma_n, HOT_MAD_TO_SIGMA * s_hat);
    let excess = val - mu_hat;
    let raw_scale = bitcast<f32>(params.packed_cfa.w);
    var dpc_scale = 1.0;
    if (raw_scale > 0.0) {
        dpc_scale = raw_scale;
    }
    let rel_min_mult = 1.0 + (HOT_REL_MIN_MULT - 1.0) * dpc_scale;
    if (!(excess > (HOT_K_SIGMA * dpc_scale) * sigma_eff
        && val > max(mu_hat, 0.0) * rel_min_mult)) {
        return val;
    }

    var bg_sum = array<f32, 3>(0.0, 0.0, 0.0);
    var bg_top1 = array<f32, 3>(HOT_NEG_INF, HOT_NEG_INF, HOT_NEG_INF);
    var bg_top2 = array<f32, 3>(HOT_NEG_INF, HOT_NEG_INF, HOT_NEG_INF);
    var bg_cnt = array<u32, 3>(0u, 0u, 0u);
    for (var dy: i32 = -3; dy <= 3; dy += 1) {
        for (var dx: i32 = -3; dx <= 3; dx += 1) {
            if (max(abs(dx), abs(dy)) < 2) {
                continue;
            }
            let nx = clamp_xtrans_phase(cx + dx, w_i32);
            let ny = clamp_xtrans_phase(cy + dy, h_i32);
            let ch = xtrans_color_at(nx, ny);
            let v = raw_lds_at(origin, nx, ny);
            bg_sum[ch] += v;
            bg_cnt[ch] += 1u;
            if (v >= bg_top1[ch]) {
                bg_top2[ch] = bg_top1[ch];
                bg_top1[ch] = v;
            } else if (v > bg_top2[ch]) {
                bg_top2[ch] = v;
            }
        }
    }
    var bg_ch = array<f32, 3>(mu_hat, mu_hat, mu_hat);
    for (var c = 0u; c < 3u; c += 1u) {
        if (bg_cnt[c] > 2u) {
            bg_ch[c] = (bg_sum[c] - bg_top1[c] - bg_top2[c]) / f32(bg_cnt[c] - 2u);
        } else if (bg_cnt[c] > 0u) {
            bg_ch[c] = bg_sum[c] / f32(bg_cnt[c]);
        }
    }

    let min_spill = HOT_STAR_MIN_SIGMA_MULT * sigma_n;
    var cross_hits = 0u;
    for (var dy: i32 = -1; dy <= 1; dy += 1) {
        for (var dx: i32 = -1; dx <= 1; dx += 1) {
            if (dx == 0 && dy == 0) {
                continue;
            }
            let nx = clamp_coord(cx + dx, w_i32);
            let ny = clamp_coord(cy + dy, h_i32);
            let ch = xtrans_color_at(nx, ny);
            if (ch != c0) {
                let spill = raw_lds_at(origin, nx, ny) - bg_ch[ch];
                if (spill >= HOT_STAR_SPILL_FRAC * excess && spill > min_spill) {
                    cross_hits += 1u;
                }
            }
        }
    }
    if (cross_hits >= HOT_MIN_STAR_HITS) {
        return val;
    }
    let line_thresh = HOT_LINE_SPILL_FRAC * excess;
    let dirs = array<vec2<i32>, 4>(vec2<i32>(1, 0), vec2<i32>(0, 1), vec2<i32>(1, 1), vec2<i32>(1, -1));
    for (var d = 0u; d < 4u; d += 1u) {
        let u = dirs[d];
        let x1 = clamp_coord(cx - u.x, w_i32);
        let y1 = clamp_coord(cy - u.y, h_i32);
        let x2 = clamp_coord(cx + u.x, w_i32);
        let y2 = clamp_coord(cy + u.y, h_i32);
        let sp1 = raw_lds_at(origin, x1, y1) - bg_ch[xtrans_color_at(x1, y1)];
        let sp2 = raw_lds_at(origin, x2, y2) - bg_ch[xtrans_color_at(x2, y2)];
        if (sp1 >= line_thresh && sp2 >= line_thresh && sp1 > min_spill && sp2 > min_spill) {
            return val;
        }
    }
    return 0.5 * (s[2] + s[3]);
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
    let span = max(edge1 - edge0, FC_EPS);
    let t = clamp((x - edge0) / span, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn suppress_false_color_3x3(qx: i32, qy: i32) -> vec3<f32> {
    let center_idx = u32(qy) * RGB_W + u32(qx);
    let rgb0 = vec3<f32>(
        shared_rgb[OFF_RGB_R + center_idx],
        shared_rgb[OFF_RGB_G + center_idx],
        shared_rgb[OFF_RGB_B + center_idx],
    );
    if (params.dims_and_flags.z == 0u) {
        return rgb0;
    }

    var y_n: array<f32, 9>;
    var dr_n: array<f32, 9>;
    var db_n: array<f32, 9>;
    var k = 0u;
    for (var dy: i32 = -1; dy <= 1; dy += 1) {
        for (var dx: i32 = -1; dx <= 1; dx += 1) {
            let idx = u32(qy + dy) * RGB_W + u32(qx + dx);
            let r_i = shared_rgb[OFF_RGB_R + idx];
            let g_i = shared_rgb[OFF_RGB_G + idx];
            let b_i = shared_rgb[OFF_RGB_B + idx];
            y_n[k] = LUMA_R * r_i + LUMA_G * g_i + LUMA_B * b_i;
            dr_n[k] = r_i - g_i;
            db_n[k] = b_i - g_i;
            k += 1u;
        }
    }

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
    let sigma_c = sqrt(max(params.noise_params.x * max(y0, 0.0) + params.noise_params.y, 0.0));
    let dead_lo = max(FC_DEADBAND_LO, FC_NOISE_LO_MULT * sigma_c);
    let dead_hi = max(FC_DEADBAND_HI, FC_NOISE_HI_MULT * sigma_c);
    let g_mid = smoothstep_f32(FC_MID_CH_LO, FC_MID_CH_HI, mid_ch);
    let w_fc = smoothstep_f32(dead_lo, dead_hi, excess) * g_mid;
    let dr_fc = mix(dr0, clamped_dr, w_fc);
    let db_fc = mix(db0, clamped_db, w_fc);

    let luma_spike = y0 - med_y;
    let chroma_from_med = max(abs(dr_fc - med_dr), abs(db_fc - med_db));
    let rel_chroma = chroma_from_med / max(peak, FC_EPS);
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

@compute @workgroup_size(WG_WIDTH, WG_HEIGHT, 1)
fn main(
    @builtin(global_invocation_id) global_id: vec3<u32>,
    @builtin(local_invocation_id) local_id: vec3<u32>,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
) {
    let origin = vec2<i32>(i32(workgroup_id.x * WG_WIDTH), i32(workgroup_id.y * WG_HEIGHT));
    let local_idx = local_id.y * WG_WIDTH + local_id.x;
    let w_i32 = i32(params.dims_and_flags.x);
    let h_i32 = i32(params.dims_and_flags.y);

    // Stage 0: Cooperative load of 36x28 raw CFA tile into shared_raw.
    for (var i = local_idx; i < RAW_ELEMENTS; i += WG_THREADS) {
        let ry = i32(i / RAW_W);
        let rx = i32(i % RAW_W);
        shared_raw[i] = load_raw_cfa(origin.x + rx - HALO_RAW, origin.y + ry - HALO_RAW);
    }
    workgroupBarrier();

    // Stage 1: Noise-profiled top-2 trimmed hot-pixel filter on 28x20 shared_cfa tile.
    for (var i = local_idx; i < CFA_ELEMENTS; i += WG_THREADS) {
        let ty = i32(i / CFA_W);
        let tx = i32(i % CFA_W);
        let cx = clamp_coord(origin.x + tx - HALO_CFA, w_i32);
        let cy = clamp_coord(origin.y + ty - HALO_CFA, h_i32);
        shared_cfa[i] = filter_xtrans_hot_pixel(origin, cx, cy);
    }
    workgroupBarrier();

    // Stage 2: Directional homogeneity-guided Green interpolation on 22x14 tile.
    for (var i = local_idx; i < GREEN_ELEMENTS; i += WG_THREADS) {
        let sy = i32(i / GREEN_W);
        let sx = i32(i % GREEN_W);
        let cx = clamp_coord(origin.x + sx - HALO_GREEN, w_i32);
        let cy = clamp_coord(origin.y + sy - HALO_GREEN, h_i32);
        shared_green[i] = reconstruct_xtrans_green(origin, cx, cy);
    }
    workgroupBarrier();

    // Stage 3: Edge-aware 5x5 color-difference (R-G, B-G) interpolation on 18x10 tile.
    for (var i = local_idx; i < RGB_ELEMENTS; i += WG_THREADS) {
        let qy = i32(i / RGB_W);
        let qx = i32(i % RGB_W);
        let cx = clamp_coord(origin.x + qx - HALO_RGB, w_i32);
        let cy = clamp_coord(origin.y + qy - HALO_RGB, h_i32);
        let rgb = reconstruct_xtrans_rgb(origin, cx, cy);
        shared_rgb[OFF_RGB_R + i] = rgb.r;
        shared_rgb[OFF_RGB_G + i] = rgb.g;
        shared_rgb[OFF_RGB_B + i] = rgb.b;
    }
    workgroupBarrier();

    let px = global_id.x;
    let py = global_id.y;
    if (px >= params.dims_and_flags.x || py >= params.dims_and_flags.y) {
        return;
    }
    let final_rgb = suppress_false_color_3x3(i32(local_id.x) + HALO_RGB, i32(local_id.y) + HALO_RGB);
    output_rgba[py * params.dims_and_flags.x + px] = RgbaPixel(final_rgb, OPAQUE_ALPHA);
}
