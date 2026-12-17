/*! ---
name: burst_align_merge
description: "Clean-room GPU burst tile-flow correlation, same-color Catmull-Rom CFA warp, and Poisson-Gaussian Wiener ghost-rejected + HDR merge for both 2x2 Bayer and 6x6 Fujifilm X-Trans mosaics"
params:
  - PASS_MODE = i32 := 0
test-matrix:
  - { PASS_MODE: 0 }
  - { PASS_MODE: 1 }
  - { PASS_MODE: 2 }
  - { PASS_MODE: 3 }
  - { PASS_MODE: 4 }
--- */

alias WarpedSample = vec4<f32>;

const WG_WIDTH: u32 = 16u;
const WG_HEIGHT: u32 = 8u;

const BLOCK_BAYER: u32 = 2u;
const BLOCK_XTRANS: u32 = 3u;
const XTRANS_PERIOD: u32 = 6u;
const CFA_GREEN: u32 = 1u;

const FLAG_IS_HDR: u32 = 1u;
const FLAG_IS_REF: u32 = 2u;
const FLAG_IS_DARKEST: u32 = 4u;
const FLAG_IDENTITY_WARP: u32 = 8u;

const TILE_FLOW_SEARCH_RAD: i32 = 2;
const TILE_FLOW_MAX_RESIDUAL: f32 = 8.0;
const TILE_FLOW_IMPROVE_RATIO: f32 = 0.90;
const TILE_FLOW_MIN_VAR: f32 = 1.0e-6;

const WIENER_K: f32 = 4.5;
const WIENER_POINT_WEIGHT: f32 = 0.20;
const WIENER_EPS: f32 = 1.0e-7;
const HDR_CLIP_ONSET: f32 = 0.88;
const HDR_CLIP_HARD: f32 = 0.96;
const HDR_DARKEST_MIN_HI: f32 = 1.0e-4;
const XTRANS_CR_SCALE_RB: f32 = 2.0;
const XTRANS_CR_SCALE_G: f32 = 1.5;
const INV_NINE: f32 = 1.0 / 9.0;
const QUAD_INV_AREA: f32 = 0.25;
const SENTINEL_POS_INF: f32 = 1.0e30;
const SENTINEL_NEG_INF: f32 = -1.0e30;
const EXACT_SAMPLE_EPS: f32 = 1.0e-4;
const XTRANS_FALLBACK_IDW_EPS: f32 = 0.05;
const XTRANS_CATMULL_MIN_DEN: f32 = 0.25;
const FALLBACK_POS_DEN_EPS: f32 = 1.0e-6;
const PARABOLIC_DENOM_EPS: f32 = 1.0e-6;
const PARABOLIC_MAX_OFFSET: f32 = 0.5;
const SMOOTHSTEP_THREE: f32 = 3.0;
const SMOOTHSTEP_TWO: f32 = 2.0;

struct BurstGpuUniforms {
    // [width, height, block_size (2=Bayer, 3=XTrans), flags]
    dims: vec4<u32>,
    // [l0_w, l0_h, grid_cols, grid_rows]
    flow_dims: vec4<u32>,
    // [tile_quad_dim, superblock_dim, stride_quads, half_quads]
    flow_meta: vec4<u32>,
    // Bayer=[packed_2x2, 0, 0, 0]; X-Trans=[w0, w1, w2, 0]
    packed_cfa: vec4<u32>,
    // [h0, h1, h2, gain]
    h_row0: vec4<f32>,
    // [h3, h4, h5, eff_gain]
    h_row1: vec4<f32>,
    // [h6, h7, h8, 0.0]
    h_row2: vec4<f32>,
    // Per-channel [R, G, B, 0] reference noise_a
    ref_noise_a: vec4<f32>,
    // Per-channel [R, G, B, 0] reference noise_b
    ref_noise_b: vec4<f32>,
    // Per-channel [R, G, B, 0] frame noise_a
    frm_noise_a: vec4<f32>,
    // Per-channel [R, G, B, 0] frame noise_b
    frm_noise_b: vec4<f32>,
    // Per-channel [R, G, B, 0] reference WB ceiling (>= 1.0)
    ref_wb: vec4<f32>,
    // Per-channel [R, G, B, 0] frame WB ceiling (>= 1.0)
    frm_wb: vec4<f32>,
}

@group(0) @binding(0) var<storage, read> ref_cfa: array<f32>;
@group(0) @binding(1) var<storage, read> tgt_cfa: array<f32>;
@group(0) @binding(2) var<storage, read> ref_l0: array<f32>;
@group(0) @binding(3) var<storage, read> tgt_l0: array<f32>;
@group(0) @binding(4) var<storage, read_write> tile_flow: array<vec2<f32>>;
@group(0) @binding(5) var<storage, read_write> warped_buf: array<WarpedSample>;
@group(0) @binding(6) var<storage, read_write> wsum_buf: array<f32>;
@group(0) @binding(7) var<storage, read_write> wtot_buf: array<f32>;
@group(0) @binding(8) var<storage, read_write> out_cfa: array<f32>;
@group(0) @binding(9) var<uniform> u: BurstGpuUniforms;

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

fn lane3(v: vec4<f32>, ch: u32) -> f32 {
    if (ch == 0u) {
        return v.x;
    }
    if (ch == 1u) {
        return v.y;
    }
    return v.z;
}

fn cfa_color_at(x: u32, y: u32) -> u32 {
    if (u.dims.z == BLOCK_XTRANS) {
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

fn project_homography(x: f32, y: f32) -> vec2<f32> {
    let d = u.h_row2.x * x + u.h_row2.y * y + u.h_row2.z;
    if (abs(d) < 1.0e-9) {
        return vec2<f32>(x, y);
    }
    let inv = 1.0 / d;
    return vec2<f32>(
        (u.h_row0.x * x + u.h_row0.y * y + u.h_row0.z) * inv,
        (u.h_row1.x * x + u.h_row1.y * y + u.h_row1.z) * inv,
    );
}

fn sample_l0_clamped(is_tgt: bool, x: i32, y: i32) -> f32 {
    let w = u.flow_dims.x;
    let h = u.flow_dims.y;
    let cx = clamp_i32(x, w);
    let cy = clamp_i32(y, h);
    if (is_tgt) {
        return tgt_l0[cy * w + cx];
    }
    return ref_l0[cy * w + cx];
}

fn sample_l0_bilinear(is_tgt: bool, fx: f32, fy: f32) -> f32 {
    let w = u.flow_dims.x;
    let h = u.flow_dims.y;
    let cx = clamp(fx, 0.0, f32(w - 1u));
    let cy = clamp(fy, 0.0, f32(h - 1u));
    let x0 = i32(floor(cx));
    let y0 = i32(floor(cy));
    let wx = cx - floor(cx);
    let wy = cy - floor(cy);
    let t0 = sample_l0_clamped(is_tgt, x0, y0);
    let t1 = sample_l0_clamped(is_tgt, x0 + 1, y0);
    let b0 = sample_l0_clamped(is_tgt, x0, y0 + 1);
    let b1 = sample_l0_clamped(is_tgt, x0 + 1, y0 + 1);
    let top = t0 + (t1 - t0) * wx;
    let bot = b0 + (b1 - b0) * wx;
    return top + (bot - top) * wy;
}

fn sample_tile_flow_bilinear(x_cfa: f32, y_cfa: f32) -> vec2<f32> {
    let gc = u.flow_dims.z;
    let gr = u.flow_dims.w;
    if (gc == 0u || gr == 0u) {
        return vec2<f32>(0.0, 0.0);
    }
    let sb = max(u.flow_meta.y, 1u);
    let half = u.flow_meta.x / 2u;
    let step = f32(max(half, 1u) * sb);
    let first = f32(half * sb);
    let gx = clamp((x_cfa - first) / step, 0.0, f32(gc - 1u));
    let gy = clamp((y_cfa - first) / step, 0.0, f32(gr - 1u));
    let c0 = min(u32(floor(gx)), gc - 1u);
    let r0 = min(u32(floor(gy)), gr - 1u);
    let c1 = min(c0 + 1u, gc - 1u);
    let r1 = min(r0 + 1u, gr - 1u);
    let wx = gx - f32(c0);
    let wy = gy - f32(r0);
    let p00 = tile_flow[r0 * gc + c0];
    let p10 = tile_flow[r0 * gc + c1];
    let p01 = tile_flow[r1 * gc + c0];
    let p11 = tile_flow[r1 * gc + c1];
    let top = p00 + (p10 - p00) * wx;
    let bot = p01 + (p11 - p01) * wx;
    return top + (bot - top) * wy;
}

fn catmull4(t: f32) -> vec4<f32> {
    let t2 = t * t;
    let t3 = t2 * t;
    return vec4<f32>(
        -0.5 * t + t2 - 0.5 * t3,
        1.0 - 2.5 * t2 + 1.5 * t3,
        0.5 * t + 2.0 * t2 - 1.5 * t3,
        -0.5 * t2 + 0.5 * t3,
    );
}

fn catmull_kernel_1d(s_abs: f32) -> f32 {
    if (s_abs < 1.0) {
        return 1.5 * s_abs * s_abs * s_abs - 2.5 * s_abs * s_abs + 1.0;
    }
    if (s_abs < 2.0) {
        return -0.5 * s_abs * s_abs * s_abs + 2.5 * s_abs * s_abs - 4.0 * s_abs + 2.0;
    }
    return 0.0;
}

fn sample_bayer_catmull(wx: f32, wy: f32, ox: u32, oy: u32, w: u32, h: u32) -> vec2<f32> {
    let cx = w >> 1u;
    let cy = h >> 1u;
    let gx = clamp((wx - f32(ox)) * 0.5, 0.0, f32(cx - 1u));
    let gy = clamp((wy - f32(oy)) * 0.5, 0.0, f32(cy - 1u));
    let u0 = min(i32(floor(gx)), i32(cx - 1u));
    let v0 = min(i32(floor(gy)), i32(cy - 1u));
    let fx = clamp(gx - f32(u0), 0.0, 1.0);
    let fy = clamp(gy - f32(v0), 0.0, 1.0);
    let wvx = catmull4(fx);
    let wvy = catmull4(fy);

    var val: f32 = 0.0;
    var lo: f32 = SENTINEL_POS_INF;
    var hi: f32 = SENTINEL_NEG_INF;
    for (var iv: i32 = 0; iv < 4; iv = iv + 1) {
        let cv = clamp_i32(v0 + iv - 1, cy);
        let ro = (2u * cv + oy) * w;
        var racc: f32 = 0.0;
        for (var iu: i32 = 0; iu < 4; iu = iu + 1) {
            let cu = clamp_i32(u0 + iu - 1, cx);
            let s = tgt_cfa[ro + 2u * cu + ox];
            racc = racc + wvx[iu] * s;
            if (iv >= 1 && iv <= 2 && iu >= 1 && iu <= 2) {
                lo = min(lo, s);
                hi = max(hi, s);
            }
        }
        val = val + wvy[iv] * racc;
    }
    return vec2<f32>(clamp(val, lo, hi), hi);
}

fn sample_xtrans_catmull(wx: f32, wy: f32, ch: u32, w: u32, h: u32) -> vec2<f32> {
    let uc = clamp(wx, 0.0, f32(w - 1u));
    let vc = clamp(wy, 0.0, f32(h - 1u));
    let ix0 = i32(floor(uc + 0.5));
    let iy0 = i32(floor(vc + 0.5));
    var scale = XTRANS_CR_SCALE_RB;
    var rad: i32 = 3;
    if (ch == CFA_GREEN) {
        scale = XTRANS_CR_SCALE_G;
        rad = 2;
    }
    let inv_scale = 1.0 / scale;
    var num: f32 = 0.0;
    var den: f32 = 0.0;
    var pos_num: f32 = 0.0;
    var pos_den: f32 = 0.0;
    var lo_in: f32 = SENTINEL_POS_INF;
    var hi_in: f32 = SENTINEL_NEG_INF;
    var lo_all: f32 = SENTINEL_POS_INF;
    var hi_all: f32 = SENTINEL_NEG_INF;
    var has_inner = false;
    for (var dy: i32 = -3; dy <= 3; dy = dy + 1) {
        if (abs(dy) > rad) {
            continue;
        }
        let ny = clamp_i32(iy0 + dy, h);
        let ry = abs(f32(ny) - vc);
        let wy_k = catmull_kernel_1d(ry * inv_scale);
        for (var dx: i32 = -3; dx <= 3; dx = dx + 1) {
            if (abs(dx) > rad) {
                continue;
            }
            let nx = clamp_i32(ix0 + dx, w);
            if (cfa_color_at(nx, ny) != ch) {
                continue;
            }
            let rx = abs(f32(nx) - uc);
            let s = tgt_cfa[ny * w + nx];
            if (rx <= EXACT_SAMPLE_EPS && ry <= EXACT_SAMPLE_EPS) {
                return vec2<f32>(s, s);
            }
            lo_all = min(lo_all, s);
            hi_all = max(hi_all, s);
            if (rx <= scale && ry <= scale) {
                lo_in = min(lo_in, s);
                hi_in = max(hi_in, s);
                has_inner = true;
            }
            let wt = catmull_kernel_1d(rx * inv_scale) * wy_k;
            num = num + wt * s;
            den = den + wt;
            let pw = 1.0 / (rx * rx + ry * ry + XTRANS_FALLBACK_IDW_EPS);
            pos_num = pos_num + pw * s;
            pos_den = pos_den + pw;
        }
    }
    var lo = lo_all;
    var hi = hi_all;
    if (has_inner) {
        lo = lo_in;
        hi = hi_in;
    }
    var est = 0.0;
    if (den > XTRANS_CATMULL_MIN_DEN) {
        est = num / den;
    } else if (pos_den > FALLBACK_POS_DEN_EPS) {
        est = pos_num / pos_den;
    }
    return vec2<f32>(clamp(est, lo, hi), hi);
}

fn wiener_weight(delta_sq: f32, sigma_sq: f32) -> f32 {
    let r = max(delta_sq, 0.0) / (WIENER_K * max(sigma_sq, 0.0) + WIENER_EPS);
    return 1.0 / (1.0 + r * r);
}

fn block_reliability(use_ref: bool, x: u32, y: u32, w: u32, h: u32) -> f32 {
    let blk = u.dims.z;
    if (w < blk || h < blk) {
        return 1.0;
    }
    let bx = min((x / blk) * blk, w - blk);
    let by = min((y / blk) * blk, h - blk);
    var r_max: f32 = 0.0;
    for (var dy: u32 = 0u; dy < 3u; dy = dy + 1u) {
        if (dy >= blk) {
            continue;
        }
        for (var dx: u32 = 0u; dx < 3u; dx = dx + 1u) {
            if (dx >= blk) {
                continue;
            }
            let px = bx + dx;
            let py = by + dy;
            let ch = cfa_color_at(px, py);
            var sample_v: f32 = 0.0;
            var wb_v: f32 = 1.0;
            if (use_ref) {
                sample_v = ref_cfa[py * w + px];
                wb_v = max(lane3(u.ref_wb, ch), 1.0);
            } else {
                sample_v = warped_buf[py * w + px].y;
                wb_v = max(lane3(u.frm_wb, ch), 1.0);
            }
            r_max = max(r_max, sample_v / wb_v);
        }
    }
    if (r_max <= HDR_CLIP_ONSET) {
        return 1.0;
    }
    if (r_max >= HDR_CLIP_HARD) {
        return 0.0;
    }
    let t = (r_max - HDR_CLIP_ONSET) / (HDR_CLIP_HARD - HDR_CLIP_ONSET);
    return 1.0 - t * t * (SMOOTHSTEP_THREE - SMOOTHSTEP_TWO * t);
}

fn clamp_bayer_phase(c: u32, step: i32, lim: u32) -> u32 {
    if (lim <= 2u) {
        return min(c, lim - 1u);
    }
    let p = c & 1u;
    let shifted = i32(c) + 2 * step;
    if (shifted < 0) {
        return p;
    }
    let hi = ((lim - 1u - p) & (~1u)) + p;
    return min(u32(shifted), hi);
}

fn same_color_diff_sq_gpu(x: u32, y: u32, gain: f32, w: u32, h: u32) -> f32 {
    let blk = u.dims.z;
    if (blk == BLOCK_BAYER) {
        var sum: f32 = 0.0;
        for (var dv: i32 = -1; dv <= 1; dv = dv + 1) {
            let ny = clamp_bayer_phase(y, dv, h);
            for (var du: i32 = -1; du <= 1; du = du + 1) {
                let nx = clamp_bayer_phase(x, du, w);
                let idx = ny * w + nx;
                sum = sum + (warped_buf[idx].x * gain - ref_cfa[idx]);
            }
        }
        let mean = sum * INV_NINE;
        if (w < 2u || h < 2u) {
            let d = warped_buf[y * w + x].x * gain - ref_cfa[y * w + x];
            return max(mean * mean, WIENER_POINT_WEIGHT * d * d);
        }
        let bx = min(x & (~1u), w - 2u);
        let by = min(y & (~1u), h - 2u);
        var qmse: f32 = 0.0;
        for (var dy: u32 = 0u; dy < 2u; dy = dy + 1u) {
            for (var dx: u32 = 0u; dx < 2u; dx = dx + 1u) {
                let i = (by + dy) * w + (bx + dx);
                let d = warped_buf[i].x * gain - ref_cfa[i];
                qmse = qmse + d * d;
            }
        }
        return max(mean * mean, WIENER_POINT_WEIGHT * QUAD_INV_AREA * qmse);
    }
    let ch = cfa_color_at(x, y);
    let cx = i32(x);
    let cy = i32(y);
    var sum: f32 = 0.0;
    var cnt: f32 = 0.0;
    for (var dy: i32 = -3; dy <= 3; dy = dy + 1) {
        let ny = clamp_i32(cy + dy, h);
        for (var dx: i32 = -3; dx <= 3; dx = dx + 1) {
            let nx = clamp_i32(cx + dx, w);
            if (cfa_color_at(nx, ny) == ch) {
                let i = ny * w + nx;
                sum = sum + (warped_buf[i].x * gain - ref_cfa[i]);
                cnt = cnt + 1.0;
            }
        }
    }
    let mean = sum / max(cnt, 1.0);
    if (w < BLOCK_XTRANS || h < BLOCK_XTRANS) {
        let d = warped_buf[y * w + x].x * gain - ref_cfa[y * w + x];
        return max(mean * mean, WIENER_POINT_WEIGHT * d * d);
    }
    let bx = min((x / BLOCK_XTRANS) * BLOCK_XTRANS, w - BLOCK_XTRANS);
    let by = min((y / BLOCK_XTRANS) * BLOCK_XTRANS, h - BLOCK_XTRANS);
    var sbmse: f32 = 0.0;
    for (var dy: u32 = 0u; dy < BLOCK_XTRANS; dy = dy + 1u) {
        for (var dx: u32 = 0u; dx < BLOCK_XTRANS; dx = dx + 1u) {
            let i = (by + dy) * w + (bx + dx);
            let d = warped_buf[i].x * gain - ref_cfa[i];
            sbmse = sbmse + d * d;
        }
    }
    return max(mean * mean, WIENER_POINT_WEIGHT * INV_NINE * sbmse);
}

fn parabolic_offset(c_neg: f32, c_zero: f32, c_pos: f32) -> f32 {
    let d = 2.0 * (c_neg - 2.0 * c_zero + c_pos);
    if (d <= PARABOLIC_DENOM_EPS) {
        return 0.0;
    }
    return clamp((c_neg - c_pos) / d, -PARABOLIC_MAX_OFFSET, PARABOLIC_MAX_OFFSET);
}

fn median9(vals_in: array<f32, 9>) -> f32 {
    var v = vals_in;
    for (var i: u32 = 1u; i < 9u; i = i + 1u) {
        let key = v[i];
        var j: i32 = i32(i) - 1;
        while (j >= 0 && v[u32(j)] > key) {
            v[u32(j + 1)] = v[u32(j)];
            j = j - 1;
        }
        v[u32(j + 1)] = key;
    }
    return v[4u];
}

@compute @workgroup_size(WG_WIDTH, WG_HEIGHT, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    //!if PASS_MODE == 0
    let gc = u.flow_dims.z;
    let gr = u.flow_dims.w;
    if (gid.x >= gc || gid.y >= gr) {
        return;
    }
    let l0_w = u.flow_dims.x;
    let l0_h = u.flow_dims.y;
    let tdim = i32(u.flow_meta.x);
    let sb = f32(max(u.flow_meta.y, 1u));
    let inv_sb = 1.0 / sb;
    let stride = u.flow_meta.z;
    let half_u = u.flow_meta.w;
    let half = i32(half_u);
    let cx0 = i32(min(gid.x * stride + half_u, l0_w - half_u));
    let cy0 = i32(min(gid.y * stride + half_u, l0_h - half_u));

    let xc = sb * f32(cx0);
    let yc = sb * f32(cy0);
    let proj = project_homography(xc, yc);
    let bc0 = (proj.x - xc) * inv_sb;
    let br0 = (proj.y - yc) * inv_sb;
    let gx0 = i32(floor(f32(cx0) + bc0 + 0.5));
    let gy0 = i32(floor(f32(cy0) + br0 + 0.5));

    var sum_v: f32 = 0.0;
    var sum_q: f32 = 0.0;
    let n_taps = f32(tdim * tdim);
    for (var ry: i32 = 0; ry < tdim; ry = ry + 1) {
        for (var rx: i32 = 0; rx < tdim; rx = rx + 1) {
            let rv = sample_l0_clamped(false, cx0 - half + rx, cy0 - half + ry);
            sum_v = sum_v + rv;
            sum_q = sum_q + rv * rv;
        }
    }
    let mn = sum_v / max(n_taps, 1.0);
    let variance = max(sum_q / max(n_taps, 1.0) - mn * mn, 0.0);
    let out_idx = gid.y * gc + gid.x;
    if (variance < TILE_FLOW_MIN_VAR) {
        warped_buf[out_idx] = WarpedSample(0.0, 0.0, 0.0, 0.0);
        tile_flow[out_idx] = vec2<f32>(0.0, 0.0);
        return;
    }

    var best_sad: f32 = SENTINEL_POS_INF;
    var win_x: i32 = gx0;
    var win_y: i32 = gy0;
    for (var dy: i32 = -TILE_FLOW_SEARCH_RAD; dy <= TILE_FLOW_SEARCH_RAD; dy = dy + 1) {
        for (var dx: i32 = -TILE_FLOW_SEARCH_RAD; dx <= TILE_FLOW_SEARCH_RAD; dx = dx + 1) {
            let tx = gx0 + dx;
            let ty = gy0 + dy;
            var sad: f32 = 0.0;
            for (var ry: i32 = 0; ry < tdim; ry = ry + 1) {
                for (var rx: i32 = 0; rx < tdim; rx = rx + 1) {
                    let rv = sample_l0_clamped(false, cx0 - half + rx, cy0 - half + ry);
                    let tv = sample_l0_clamped(true, tx - half + rx, ty - half + ry);
                    sad = sad + abs(rv - tv);
                }
            }
            if (sad < best_sad) {
                best_sad = sad;
                win_x = tx;
                win_y = ty;
            }
        }
    }
    var ssd_c: f32 = 0.0;
    var ssd_l: f32 = 0.0;
    var ssd_r: f32 = 0.0;
    var ssd_u: f32 = 0.0;
    var ssd_d: f32 = 0.0;
    for (var ry: i32 = 0; ry < tdim; ry = ry + 1) {
        for (var rx: i32 = 0; rx < tdim; rx = rx + 1) {
            let rv = sample_l0_clamped(false, cx0 - half + rx, cy0 - half + ry);
            let dc = rv - sample_l0_clamped(true, win_x - half + rx, win_y - half + ry);
            let dl = rv - sample_l0_clamped(true, win_x - half + rx - 1, win_y - half + ry);
            let dr = rv - sample_l0_clamped(true, win_x - half + rx + 1, win_y - half + ry);
            let du = rv - sample_l0_clamped(true, win_x - half + rx, win_y - half + ry - 1);
            let dd = rv - sample_l0_clamped(true, win_x - half + rx, win_y - half + ry + 1);
            ssd_c = ssd_c + dc * dc;
            ssd_l = ssd_l + dl * dl;
            ssd_r = ssd_r + dr * dr;
            ssd_u = ssd_u + du * du;
            ssd_d = ssd_d + dd * dd;
        }
    }
    let sx = parabolic_offset(ssd_l, ssd_c, ssd_r);
    let sy = parabolic_offset(ssd_u, ssd_c, ssd_d);
    let cc = clamp(sb * ((f32(win_x - cx0) + sx) - bc0), -TILE_FLOW_MAX_RESIDUAL, TILE_FLOW_MAX_RESIDUAL);
    let cr = clamp(sb * ((f32(win_y - cy0) + sy) - br0), -TILE_FLOW_MAX_RESIDUAL, TILE_FLOW_MAX_RESIDUAL);

    var sad_cand: f32 = 0.0;
    var sad_zero: f32 = 0.0;
    for (var ry: i32 = 0; ry < tdim; ry = ry + 1) {
        for (var rx: i32 = 0; rx < tdim; rx = rx + 1) {
            let qx = cx0 - half + rx;
            let qy = cy0 - half + ry;
            let rv = sample_l0_clamped(false, qx, qy);
            let p = project_homography(sb * f32(qx), sb * f32(qy));
            sad_cand = sad_cand + abs(rv - sample_l0_bilinear(true, (p.x + cc) * inv_sb, (p.y + cr) * inv_sb));
            sad_zero = sad_zero + abs(rv - sample_l0_bilinear(true, p.x * inv_sb, p.y * inv_sb));
        }
    }
    if (sad_cand < TILE_FLOW_IMPROVE_RATIO * sad_zero) {
        warped_buf[out_idx] = WarpedSample(cc, cr, 0.0, 0.0);
        tile_flow[out_idx] = vec2<f32>(cc, cr);
    } else {
        warped_buf[out_idx] = WarpedSample(0.0, 0.0, 0.0, 0.0);
        tile_flow[out_idx] = vec2<f32>(0.0, 0.0);
    }
    //!elif PASS_MODE == 1
    let w = u.dims.x;
    let h = u.dims.y;
    if (gid.x >= w || gid.y >= h) {
        return;
    }
    let idx = gid.y * w + gid.x;
    let is_id = (u.dims.w & FLAG_IDENTITY_WARP) != 0u;
    if (is_id || w < u.dims.z || h < u.dims.z) {
        let v = tgt_cfa[idx];
        warped_buf[idx] = WarpedSample(v, v, 1.0, 0.0);
        return;
    }
    let xf = f32(gid.x);
    let yf = f32(gid.y);
    let proj = project_homography(xf, yf);
    let res = sample_tile_flow_bilinear(xf, yf);
    let wx = proj.x + res.x;
    let wy = proj.y + res.y;
    if (wx < -0.5 || wx > f32(w) - 0.5 || wy < -0.5 || wy > f32(h) - 0.5) {
        warped_buf[idx] = WarpedSample(0.0, 0.0, 0.0, 0.0);
        return;
    }
    var res_pair = vec2<f32>(0.0, 0.0);
    if (u.dims.z == BLOCK_BAYER) {
        res_pair = sample_bayer_catmull(wx, wy, gid.x & 1u, gid.y & 1u, w, h);
    } else {
        let ch = cfa_color_at(gid.x, gid.y);
        res_pair = sample_xtrans_catmull(wx, wy, ch, w, h);
    }
    warped_buf[idx] = WarpedSample(res_pair.x, res_pair.y, 1.0, 0.0);
    //!elif PASS_MODE == 2
    let w = u.dims.x;
    let h = u.dims.y;
    if (gid.x >= w || gid.y >= h) {
        return;
    }
    let idx = gid.y * w + gid.x;
    let ws = warped_buf[idx];
    if (ws.z < 0.5) {
        return;
    }
    let flags = u.dims.w;
    let is_hdr = (flags & FLAG_IS_HDR) != 0u;
    let is_ref = (flags & FLAG_IS_REF) != 0u;
    let is_darkest = (flags & FLAG_IS_DARKEST) != 0u;
    let gain = u.h_row0.w;
    let eff_gain = u.h_row1.w;
    let ch = cfa_color_at(gid.x, gid.y);
    let ref_v = ref_cfa[idx];
    let r_na = lane3(u.ref_noise_a, ch);
    let r_nb = lane3(u.ref_noise_b, ch);

    var wt: f32 = 0.0;
    if (!is_hdr) {
        if (is_ref) {
            wt = 1.0;
        } else {
            let dsq = same_color_diff_sq_gpu(gid.x, gid.y, 1.0, w, h);
            wt = wiener_weight(dsq, r_na * max(ref_v, 0.0) + r_nb);
        }
    } else {
        var hi = block_reliability(is_ref, gid.x, gid.y, w, h);
        if (is_darkest) {
            hi = max(hi, HDR_DARKEST_MIN_HI);
        }
        if (hi > 0.0) {
            let f_na = lane3(u.frm_noise_a, ch);
            let f_nb = lane3(u.frm_noise_b, ch);
            let g2 = gain * gain;
            let vm = g2 * (f_na * max(ws.x, 0.0) + f_nb) + WIENER_EPS;
            var wg: f32 = 1.0;
            if (!is_ref) {
                let hr = block_reliability(true, gid.x, gid.y, w, h);
                if (hr > 0.0) {
                    let dsq = same_color_diff_sq_gpu(gid.x, gid.y, gain, w, h);
                    let vr = r_na * max(ref_v, 0.0) + r_nb;
                    wg = 1.0 - hr * (1.0 - wiener_weight(dsq, vr + vm));
                }
            }
            wt = (hi * wg) / vm;
        }
    }
    if (wt > 0.0) {
        wsum_buf[idx] = wsum_buf[idx] + wt * ws.x * eff_gain;
        wtot_buf[idx] = wtot_buf[idx] + wt;
    }
    //!elif PASS_MODE == 3
    let w = u.dims.x;
    let h = u.dims.y;
    if (gid.x >= w || gid.y >= h) {
        return;
    }
    let idx = gid.y * w + gid.x;
    let wt = wtot_buf[idx];
    if (wt > 0.0) {
        out_cfa[idx] = wsum_buf[idx] / wt;
    } else {
        out_cfa[idx] = ref_cfa[idx];
    }
    //!else
    let gc = u.flow_dims.z;
    let gr = u.flow_dims.w;
    if (gid.x >= gc || gid.y >= gr) {
        return;
    }
    let out_idx = gid.y * gc + gid.x;
    if (gc <= 2u || gr <= 2u) {
        tile_flow[out_idx] = warped_buf[out_idx].xy;
        return;
    }
    var dx_win: array<f32, 9>;
    var dy_win: array<f32, 9>;
    var k: u32 = 0u;
    for (var dr: i32 = -1; dr <= 1; dr = dr + 1) {
        let nr = clamp_i32(i32(gid.y) + dr, gr);
        for (var dc: i32 = -1; dc <= 1; dc = dc + 1) {
            let nc = clamp_i32(i32(gid.x) + dc, gc);
            let sample = warped_buf[nr * gc + nc];
            dx_win[k] = sample.x;
            dy_win[k] = sample.y;
            k = k + 1u;
        }
    }
    tile_flow[out_idx] = vec2<f32>(median9(dx_win), median9(dy_win));
    //!endif
}
