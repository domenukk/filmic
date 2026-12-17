/*! ---
name: demosaic_neural
description: "Clean-room compact perceptual residual kernel-prediction joint demosaic+denoise network (FNNET v1) for both 2x2 Bayer and 6x6 Fujifilm X-Trans mosaics"
params:
  - PASS_MODE = i32 := 0
test-matrix:
  - { PASS_MODE: 0 }
  - { PASS_MODE: 1 }
  - { PASS_MODE: 2 }
--- */

alias Vec4F = vec4<f32>;

const WG_WIDTH: u32 = 16u;
const WG_HEIGHT: u32 = 8u;

const BLOCK_BAYER: u32 = 2u;
const BLOCK_XTRANS: u32 = 3u;
const XTRANS_PERIOD: u32 = 6u;

const CFA_RED: u32 = 0u;
const CFA_GREEN: u32 = 1u;
const CFA_BLUE: u32 = 2u;

const PU_PEDESTAL: f32 = 1.0e-3;
const PU_SQRT_PEDESTAL: f32 = 0.031622776;
const DIR_EPS: f32 = 1.0e-4;
const CHROMA_EDGE_EPS: f32 = 1.0e-3;
const WEIGHT_EPS: f32 = 1.0e-6;
const MIN_NOISE_VAR: f32 = 1.0e-9;
const LEAKY_SLOPE: f32 = 0.1;
const RESIDUAL_SCALE: f32 = 0.18;
const KPN_EDGE_TAU_SQ: f32 = 5.5;
const KPN_CHROMA_EDGE_W: f32 = 0.35;
const KPN_WIDE_BLEND_GAIN: f32 = 7.5;
const KPN_WIDE_MAX_BLEND: f32 = 0.65;
const KPN_MIN_SIGMA_U: f32 = 1.0e-4;
const LOGIT_MIN_CLAMP: f32 = -20.0;
const OPAQUE_ALPHA: f32 = 1.0;

// Weight buffer offsets for FNNET v1 (8 hidden channels, 3x3 conv1 & conv2, 1x1 12-head):
// conv1_w: [0..576], conv1_b: [576..584]
// conv2_w: [584..1160], conv2_b: [1160..1168]
// head_w:  [1168..1264], head_b: [1264..1276]
const OFF_CONV1_W: u32 = 0u;
const OFF_CONV1_B: u32 = 576u;
const OFF_CONV2_W: u32 = 584u;
const OFF_CONV2_B: u32 = 1160u;
const OFF_HEAD_W: u32 = 1168u;
const OFF_HEAD_B: u32 = 1264u;

struct DemosaicNeuralUniforms {
    // [width, height, block_size (2=Bayer, 3=XTrans), 0]
    dims_and_mode: vec4<u32>,
    // Bayer: [packed_2x2, 0, 0, 0]; X-Trans: [w0, w1, w2, 0]
    packed_cfa: vec4<u32>,
    // [noise_a, noise_b, denoise_strength, 0.0]
    noise_and_strength: vec4<f32>,
}

@group(0) @binding(0) var<storage, read> cfa_in: array<f32>;
@group(0) @binding(1) var<storage, read> weights: array<f32>;
@group(0) @binding(2) var<storage, read_write> feat0: array<Vec4F>;
@group(0) @binding(3) var<storage, read_write> feat1: array<Vec4F>;
@group(0) @binding(4) var<storage, read_write> output_rgba: array<Vec4F>;
@group(0) @binding(5) var<uniform> u: DemosaicNeuralUniforms;

fn clamp_i32(v: i32, limit: u32) -> u32 {
    if (v <= 0) {
        return 0u;
    }
    let uv = u32(v);
    let hi = limit - 1u;
    if (uv > hi) {
        return hi;
    }
    return uv;
}

fn pu_fwd(x: f32) -> f32 {
    return sqrt(max(x, 0.0) + PU_PEDESTAL) - PU_SQRT_PEDESTAL;
}

fn pu_inv(v: f32) -> f32 {
    let s = max(v + PU_SQRT_PEDESTAL, 0.0);
    return max(s * s - PU_PEDESTAL, 0.0);
}

fn leaky_relu(x: f32) -> f32 {
    if (x >= 0.0) {
        return x;
    }
    return x * LEAKY_SLOPE;
}

fn cfa_color_at(x: u32, y: u32) -> u32 {
    if (u.dims_and_mode.z == BLOCK_XTRANS) {
        let idx = (y % XTRANS_PERIOD) * XTRANS_PERIOD + (x % XTRANS_PERIOD);
        if (idx < 16u) {
            return (u.packed_cfa.x >> (idx * 2u)) & 3u;
        } else if (idx < 32u) {
            return (u.packed_cfa.y >> ((idx - 16u) * 2u)) & 3u;
        }
        return (u.packed_cfa.z >> ((idx - 32u) * 2u)) & 3u;
    }
    let slot = ((y & 1u) << 1u) | (x & 1u);
    return (u.packed_cfa.x >> (slot * 2u)) & 3u;
}

fn local_green_3x3(cx: i32, cy: i32) -> f32 {
    let w = u.dims_and_mode.x;
    let h = u.dims_and_mode.y;
    let ux = clamp_i32(cx, w);
    let uy = clamp_i32(cy, h);
    if (cfa_color_at(ux, uy) == CFA_GREEN) {
        return pu_fwd(cfa_in[uy * w + ux]);
    }
    var g_sum: f32 = 0.0;
    var w_sum: f32 = 0.0;
    for (var dy: i32 = -1; dy <= 1; dy = dy + 1) {
        let ny = clamp_i32(cy + dy, h);
        for (var dx: i32 = -1; dx <= 1; dx = dx + 1) {
            if (dx == 0 && dy == 0) {
                continue;
            }
            let nx = clamp_i32(cx + dx, w);
            if (cfa_color_at(nx, ny) == CFA_GREEN) {
                let d2 = f32(dx * dx + dy * dy);
                let wt = 1.0 / d2;
                g_sum = g_sum + pu_fwd(cfa_in[ny * w + nx]) * wt;
                w_sum = w_sum + wt;
            }
        }
    }
    return g_sum / max(w_sum, WEIGHT_EPS);
}

fn eval_axis_green_and_cost(cx: i32, cy: i32, ux: i32, uy: i32) -> vec2<f32> {
    let w = u.dims_and_mode.x;
    let h = u.dims_and_mode.y;
    var vals: array<f32, 5>;
    var cols: array<u32, 5>;
    for (var k: i32 = -2; k <= 2; k = k + 1) {
        let nx = clamp_i32(cx + k * ux, w);
        let ny = clamp_i32(cy + k * uy, h);
        let slot = u32(k + 2);
        vals[slot] = pu_fwd(cfa_in[ny * w + nx]);
        cols[slot] = cfa_color_at(nx, ny);
    }
    var g_num: f32 = 0.0;
    var g_den: f32 = 0.0;
    if (cols[1] == CFA_GREEN) {
        g_num = g_num + vals[1];
        g_den = g_den + 1.0;
    }
    if (cols[3] == CFA_GREEN) {
        g_num = g_num + vals[3];
        g_den = g_den + 1.0;
    }
    if (cols[0] == CFA_GREEN) {
        g_num = g_num + 0.5 * vals[0];
        g_den = g_den + 0.5;
    }
    if (cols[4] == CFA_GREEN) {
        g_num = g_num + 0.5 * vals[4];
        g_den = g_den + 0.5;
    }
    var g_cand: f32 = vals[2];
    if (g_den > WEIGHT_EPS) {
        g_cand = g_num / g_den;
    }
    var energy: f32 = 0.0;
    var pair_w: f32 = 0.0;
    for (var i: u32 = 0u; i < 5u; i = i + 1u) {
        for (var j: u32 = i + 1u; j < 5u; j = j + 1u) {
            if (cols[i] == cols[j]) {
                let ds = f32(j - i);
                let diff = (vals[i] - vals[j]) / ds;
                let pw = 1.0 / ds;
                energy = energy + pw * diff * diff;
                pair_w = pair_w + pw;
            }
        }
    }
    let cost = energy / max(pair_w, WEIGHT_EPS);
    return vec2<f32>(g_cand, cost);
}

fn read_feat_pair(buf_idx: u32, is_feat1: bool) -> array<f32, 8> {
    var lo = Vec4F(0.0);
    var hi = Vec4F(0.0);
    if (is_feat1) {
        lo = feat1[buf_idx * 2u];
        hi = feat1[buf_idx * 2u + 1u];
    } else {
        lo = feat0[buf_idx * 2u];
        hi = feat0[buf_idx * 2u + 1u];
    }
    return array<f32, 8>(lo.x, lo.y, lo.z, lo.w, hi.x, hi.y, hi.z, hi.w);
}

fn eval_kpn_ring(cx: i32, cy: i32, step: i32, c_rgb: vec3<f32>, k_w: array<f32, 9>, inv_edge_denom: f32, use_edge: bool) -> vec3<f32> {
    let w = u.dims_and_mode.x;
    let h = u.dims_and_mode.y;
    var sum_rgb = vec3<f32>(0.0);
    var sum_w: f32 = 0.0;
    var tap: u32 = 0u;
    for (var dy: i32 = -1; dy <= 1; dy = dy + 1) {
        let ny = clamp_i32(cy + dy * step, h);
        for (var dx: i32 = -1; dx <= 1; dx = dx + 1) {
            let nx = clamp_i32(cx + dx * step, w);
            let q = feat0[(ny * w + nx) * 2u].xyz;
            var wt = k_w[tap];
            if (use_edge && !(dx == 0 && dy == 0)) {
                let dr = q.x - c_rgb.x;
                let dg = q.y - c_rgb.y;
                let db = q.z - c_rgb.z;
                let cr = dr - dg;
                let cb = db - dg;
                let d2 = dg * dg + KPN_CHROMA_EDGE_W * (cr * cr + cb * cb);
                wt = wt * exp(-0.5 * d2 * inv_edge_denom);
            }
            sum_rgb = sum_rgb + q * wt;
            sum_w = sum_w + wt;
            tap = tap + 1u;
        }
    }
    return sum_rgb / max(sum_w, WEIGHT_EPS);
}

@compute @workgroup_size(WG_WIDTH, WG_HEIGHT, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let w = u.dims_and_mode.x;
    let h = u.dims_and_mode.y;
    if (gid.x >= w || gid.y >= h) {
        return;
    }
    let idx = gid.y * w + gid.x;
    let cx = i32(gid.x);
    let cy = i32(gid.y);

    //!if PASS_MODE == 0
    let c0 = cfa_color_at(gid.x, gid.y);
    let raw_u0 = pu_fwd(cfa_in[idx]);

    let dh = eval_axis_green_and_cost(cx, cy, 1, 0);
    let dv = eval_axis_green_and_cost(cx, cy, 0, 1);
    let dd1 = eval_axis_green_and_cost(cx, cy, 1, 1);
    let dd2 = eval_axis_green_and_cost(cx, cy, 1, -1);

    var g_base: f32 = raw_u0;
    if (c0 != CFA_GREEN) {
        let wh = 1.0 / (dh.y + DIR_EPS);
        let wv = 1.0 / (dv.y + DIR_EPS);
        let wd1 = 1.0 / (dd1.y + DIR_EPS);
        let wd2 = 1.0 / (dd2.y + DIR_EPS);
        let g_num = wh * dh.x + wv * dv.x + wd1 * dd1.x + wd2 * dd2.x;
        let g_den = wh + wv + wd1 + wd2;
        g_base = g_num / max(g_den, WEIGHT_EPS);
    }

    var r_num: f32 = 0.0;
    var r_den: f32 = 0.0;
    var b_num: f32 = 0.0;
    var b_den: f32 = 0.0;
    for (var dy: i32 = -2; dy <= 2; dy = dy + 1) {
        let ny = clamp_i32(cy + dy, h);
        for (var dx: i32 = -2; dx <= 2; dx = dx + 1) {
            if (dx == 0 && dy == 0) {
                continue;
            }
            let nx = clamp_i32(cx + dx, w);
            let ch = cfa_color_at(nx, ny);
            if (ch == CFA_GREEN) {
                continue;
            }
            let gn = local_green_3x3(i32(nx), i32(ny));
            let cd = pu_fwd(cfa_in[ny * w + nx]) - gn;
            let d2 = f32(dx * dx + dy * dy);
            let wt = 1.0 / (d2 * (CHROMA_EDGE_EPS + abs(gn - g_base)));
            if (ch == CFA_RED) {
                r_num = r_num + wt * cd;
                r_den = r_den + wt;
            } else {
                b_num = b_num + wt * cd;
                b_den = b_den + wt;
            }
        }
    }
    var r_base: f32 = raw_u0;
    if (c0 != CFA_RED) {
        r_base = max(g_base + r_num / max(r_den, WEIGHT_EPS), 0.0);
    }
    var b_base: f32 = raw_u0;
    if (c0 != CFA_BLUE) {
        b_base = max(g_base + b_num / max(b_den, WEIGHT_EPS), 0.0);
    }

    let dir_hv = (dv.y - dh.y) / (dv.y + dh.y + DIR_EPS);
    let dir_diag = (dd2.y - dd1.y) / (dd2.y + dd1.y + DIR_EPS);
    let min_cost = min(min(dh.y, dv.y), min(dd1.y, dd2.y));
    let edge_mag = sqrt(max(min_cost, 0.0));
    let chroma_spread = abs(r_base - g_base) + abs(b_base - g_base);

    let luma_lin = pu_inv(g_base);
    let noise_var = max(u.noise_and_strength.x * luma_lin + u.noise_and_strength.y, MIN_NOISE_VAR);
    let sigma_lin = sqrt(noise_var);
    let sigma_u = u.noise_and_strength.z * sigma_lin / (2.0 * sqrt(luma_lin + PU_PEDESTAL));

    feat0[idx * 2u] = Vec4F(r_base, g_base, b_base, dir_hv);
    feat0[idx * 2u + 1u] = Vec4F(dir_diag, edge_mag, chroma_spread, sigma_u);
    //!elif PASS_MODE == 1
    var acc: array<f32, 8>;
    for (var oc: u32 = 0u; oc < 8u; oc = oc + 1u) {
        acc[oc] = weights[OFF_CONV1_B + oc];
    }
    var k_idx: u32 = 0u;
    for (var dy: i32 = -1; dy <= 1; dy = dy + 1) {
        let ny = clamp_i32(cy + dy, h);
        for (var dx: i32 = -1; dx <= 1; dx = dx + 1) {
            let nx = clamp_i32(cx + dx, w);
            let f = read_feat_pair(ny * w + nx, false);
            let k_base = OFF_CONV1_W + k_idx * 64u;
            for (var ic: u32 = 0u; ic < 8u; ic = ic + 1u) {
                let xv = f[ic];
                let w_off = k_base + ic * 8u;
                for (var oc: u32 = 0u; oc < 8u; oc = oc + 1u) {
                    acc[oc] = acc[oc] + xv * weights[w_off + oc];
                }
            }
            k_idx = k_idx + 1u;
        }
    }
    feat1[idx * 2u] = Vec4F(
        leaky_relu(acc[0]),
        leaky_relu(acc[1]),
        leaky_relu(acc[2]),
        leaky_relu(acc[3]),
    );
    feat1[idx * 2u + 1u] = Vec4F(
        leaky_relu(acc[4]),
        leaky_relu(acc[5]),
        leaky_relu(acc[6]),
        leaky_relu(acc[7]),
    );
    //!else
    let h1_center = read_feat_pair(idx, true);
    var acc2: array<f32, 8>;
    for (var oc: u32 = 0u; oc < 8u; oc = oc + 1u) {
        acc2[oc] = weights[OFF_CONV2_B + oc];
    }
    var k_idx: u32 = 0u;
    for (var dy: i32 = -1; dy <= 1; dy = dy + 1) {
        let ny = clamp_i32(cy + dy, h);
        for (var dx: i32 = -1; dx <= 1; dx = dx + 1) {
            let nx = clamp_i32(cx + dx, w);
            let f = read_feat_pair(ny * w + nx, true);
            let k_base = OFF_CONV2_W + k_idx * 64u;
            for (var ic: u32 = 0u; ic < 8u; ic = ic + 1u) {
                let xv = f[ic];
                let w_off = k_base + ic * 8u;
                for (var oc: u32 = 0u; oc < 8u; oc = oc + 1u) {
                    acc2[oc] = acc2[oc] + xv * weights[w_off + oc];
                }
            }
            k_idx = k_idx + 1u;
        }
    }
    var h2: array<f32, 8>;
    for (var c: u32 = 0u; c < 8u; c = c + 1u) {
        h2[c] = leaky_relu(acc2[c]) + h1_center[c];
    }

    var head: array<f32, 12>;
    for (var ho: u32 = 0u; ho < 12u; ho = ho + 1u) {
        var s = weights[OFF_HEAD_B + ho];
        for (var ic: u32 = 0u; ic < 8u; ic = ic + 1u) {
            s = s + h2[ic] * weights[OFF_HEAD_W + ic * 12u + ho];
        }
        head[ho] = s;
    }

    var max_logit = head[0];
    for (var m: u32 = 1u; m < 9u; m = m + 1u) {
        max_logit = max(max_logit, head[m]);
    }
    var k_w: array<f32, 9>;
    for (var m: u32 = 0u; m < 9u; m = m + 1u) {
        k_w[m] = exp(clamp(head[m] - max_logit, LOGIT_MIN_CLAMP, 0.0));
    }

    let c_lo = feat0[idx * 2u];
    let c_hi = feat0[idx * 2u + 1u];
    let c_rgb = c_lo.xyz;
    let sigma_u = max(c_hi.w, 0.0);
    let use_edge = sigma_u > 0.0;
    let sigma_eff = max(sigma_u, KPN_MIN_SIGMA_U);
    let inv_edge_denom = 1.0 / (KPN_EDGE_TAU_SQ * sigma_eff * sigma_eff);

    let kpn_near = eval_kpn_ring(cx, cy, 1, c_rgb, k_w, inv_edge_denom, use_edge);
    var kpn_rgb = kpn_near;
    if (use_edge) {
        let kpn_wide = eval_kpn_ring(cx, cy, 2, c_rgb, k_w, inv_edge_denom, true);
        let wide_alpha = clamp(sigma_u * KPN_WIDE_BLEND_GAIN, 0.0, KPN_WIDE_MAX_BLEND);
        kpn_rgb = kpn_near + (kpn_wide - kpn_near) * wide_alpha;
    }

    let res = vec3<f32>(tanh(head[9]), tanh(head[10]), tanh(head[11])) * RESIDUAL_SCALE;
    let u_rgb = max(kpn_rgb + res, vec3<f32>(0.0));
    let out_rgb = vec3<f32>(pu_inv(u_rgb.x), pu_inv(u_rgb.y), pu_inv(u_rgb.z));
    output_rgba[idx] = Vec4F(out_rgb, OPAQUE_ALPHA);
    //!endif
}
