/*! ---
name: auto_ca
description: "Pre-demosaic Green-anchored radial polynomial lateral chromatic aberration correction on same-color 2x2 Bayer Catmull-Rom subgrids and 6x6 Fujifilm X-Trans Moving Least Squares"
--- */

struct AutoCaUniforms {
    // [tile_w, tile_h, packed_bayer_cfa, mode (0=Bayer, 1=XTrans)]
    dims_and_cfa: vec4<u32>,
    // [red_c1, red_c2, blue_c1, blue_c2]
    poly_coeffs: vec4<f32>,
    // [tile_x, tile_y, full_w, full_h]
    tile_origin_and_full_dims: vec4<u32>,
    // Packed 6x6 X-Trans CFA pattern [w0, w1, w2, 0] (zeroed in Bayer mode)
    xtrans_cfa: vec4<u32>,
}

const WG_WIDTH: u32 = 16u;
const WG_HEIGHT: u32 = 8u;
const CFA_RED: u32 = 0u;
const CFA_GREEN: u32 = 1u;
const MODE_XTRANS: u32 = 1u;
const XTRANS_PERIOD: u32 = 6u;
const XTRANS_MLS_RADIUS: i32 = 2;
const XTRANS_MLS_EPS: f32 = 0.08;
const XTRANS_MLS_REL_DET_EPS: f32 = 1.0e-3;
const XTRANS_MLS_EXACT_DIST2_EPS: f32 = 1.0e-8;
const XTRANS_MLS_WEIGHT_MIN: f32 = 1.0e-8;
const SENTINEL_POS_INF: f32 = 1.0e30;
const SENTINEL_NEG_INF: f32 = -1.0e30;
const MAX_CA_SHIFT_PX: f32 = 6.0;
const MIN_DIST_EPS: f32 = 1.0e-6;

@group(0) @binding(0) var<storage, read> input_cfa: array<f32>;
@group(0) @binding(1) var<storage, read_write> output_cfa: array<f32>;
@group(0) @binding(2) var<uniform> params: AutoCaUniforms;

fn select_scalar(false_val: f32, true_val: f32, cond: bool) -> f32 {
    if (cond) {
        return true_val;
    }
    return false_val;
}

fn select_u32(false_val: u32, true_val: u32, cond: bool) -> u32 {
    if (cond) {
        return true_val;
    }
    return false_val;
}

fn clamp_i32_to_u32(coord: i32, limit: u32) -> u32 {
    if (coord <= 0) {
        return 0u;
    }
    return min(u32(coord), limit - 1u);
}

fn xtrans_color_at(x: u32, y: u32) -> u32 {
    let idx = (y % XTRANS_PERIOD) * XTRANS_PERIOD + (x % XTRANS_PERIOD);
    if (idx < 16u) {
        return (params.xtrans_cfa.x >> (idx * 2u)) & 3u;
    } else if (idx < 32u) {
        return (params.xtrans_cfa.y >> ((idx - 16u) * 2u)) & 3u;
    }
    return (params.xtrans_cfa.z >> ((idx - 32u) * 2u)) & 3u;
}

fn catmull_rom_weights(t: f32) -> vec4<f32> {
    let t2 = t * t;
    let t3 = t2 * t;
    let w0 = -0.5 * t3 + t2 - 0.5 * t;
    let w1 = 1.5 * t3 - 2.5 * t2 + 1.0;
    let w2 = -1.5 * t3 + 2.0 * t2 + 0.5 * t;
    let w3 = 0.5 * t3 - 0.5 * t2;
    return vec4<f32>(w0, w1, w2, w3);
}

fn read_same_color_subgrid(
    qx: i32,
    qy: i32,
    sub_w: i32,
    sub_h: i32,
    rx: u32,
    ry: u32,
    tile_w: u32
) -> f32 {
    let cqx = u32(clamp(qx, 0, max(sub_w - 1, 0)));
    let cqy = u32(clamp(qy, 0, max(sub_h - 1, 0)));
    let sx = cqx * 2u + rx;
    let sy = cqy * 2u + ry;
    return input_cfa[sy * tile_w + sx];
}

fn sample_same_color_catmull_rom(
    sqx_full: f32,
    sqy_full: f32,
    tile_qx: i32,
    tile_qy: i32,
    sub_w: i32,
    sub_h: i32,
    rx: u32,
    ry: u32,
    tile_w: u32
) -> f32 {
    let bqx = floor(sqx_full);
    let bqy = floor(sqy_full);
    let iqx = i32(bqx) - tile_qx;
    let iqy = i32(bqy) - tile_qy;
    let wx = catmull_rom_weights(sqx_full - bqx);
    let wy = catmull_rom_weights(sqy_full - bqy);

    let c00 = read_same_color_subgrid(iqx, iqy, sub_w, sub_h, rx, ry, tile_w);
    let c10 = read_same_color_subgrid(iqx + 1, iqy, sub_w, sub_h, rx, ry, tile_w);
    let c01 = read_same_color_subgrid(iqx, iqy + 1, sub_w, sub_h, rx, ry, tile_w);
    let c11 = read_same_color_subgrid(iqx + 1, iqy + 1, sub_w, sub_h, rx, ry, tile_w);
    let min_quad = min(min(c00, c10), min(c01, c11));
    let max_quad = max(max(c00, c10), max(c01, c11));

    var acc: f32 = 0.0;
    for (var ky: i32 = 0; ky < 4; ky += 1) {
        let sy = iqy + ky - 1;
        let p0 = read_same_color_subgrid(iqx - 1, sy, sub_w, sub_h, rx, ry, tile_w);
        let p1 = read_same_color_subgrid(iqx, sy, sub_w, sub_h, rx, ry, tile_w);
        let p2 = read_same_color_subgrid(iqx + 1, sy, sub_w, sub_h, rx, ry, tile_w);
        let p3 = read_same_color_subgrid(iqx + 2, sy, sub_w, sub_h, rx, ry, tile_w);
        let row_val = p0 * wx.x + p1 * wx.y + p2 * wx.z + p3 * wx.w;
        acc += row_val * wy[ky];
    }
    return clamp(acc, min_quad, max_quad);
}

fn sample_xtrans_same_color_mls(
    u_local: f32,
    v_local: f32,
    target_color: u32,
    tile_w: u32,
    tile_h: u32
) -> f32 {
    let uc = clamp(u_local, 0.0, f32(tile_w - 1u));
    let vc = clamp(v_local, 0.0, f32(tile_h - 1u));
    let ix0 = i32(floor(uc + 0.5));
    let iy0 = i32(floor(vc + 0.5));
    var m00: f32 = 0.0;
    var m01: f32 = 0.0;
    var m02: f32 = 0.0;
    var m11: f32 = 0.0;
    var m12: f32 = 0.0;
    var m22: f32 = 0.0;
    var b0: f32 = 0.0;
    var b1: f32 = 0.0;
    var b2: f32 = 0.0;
    var lo: f32 = SENTINEL_POS_INF;
    var hi: f32 = SENTINEL_NEG_INF;
    for (var dy: i32 = -XTRANS_MLS_RADIUS; dy <= XTRANS_MLS_RADIUS; dy += 1) {
        let ny = clamp_i32_to_u32(iy0 + dy, tile_h);
        let ry = f32(ny) - vc;
        for (var dx: i32 = -XTRANS_MLS_RADIUS; dx <= XTRANS_MLS_RADIUS; dx += 1) {
            let nx = clamp_i32_to_u32(ix0 + dx, tile_w);
            if (xtrans_color_at(nx, ny) != target_color) {
                continue;
            }
            let rx = f32(nx) - uc;
            let val = input_cfa[ny * tile_w + nx];
            let d2 = rx * rx + ry * ry;
            if (d2 <= XTRANS_MLS_EXACT_DIST2_EPS) {
                return val;
            }
            lo = min(lo, val);
            hi = max(hi, val);
            let wt = 1.0 / (d2 + XTRANS_MLS_EPS);
            m00 += wt;
            m01 += wt * rx;
            m02 += wt * ry;
            m11 += wt * rx * rx;
            m12 += wt * rx * ry;
            m22 += wt * ry * ry;
            b0 += wt * val;
            b1 += wt * rx * val;
            b2 += wt * ry * val;
        }
    }
    if (m00 <= XTRANS_MLS_WEIGHT_MIN) {
        return 0.0;
    }
    let c00 = m11 * m22 - m12 * m12;
    let c01 = m12 * m02 - m01 * m22;
    let c02 = m01 * m12 - m11 * m02;
    let det = m00 * c00 + m01 * c01 + m02 * c02;
    let det_floor = XTRANS_MLS_REL_DET_EPS * max(m00 * m11 * m22, XTRANS_MLS_WEIGHT_MIN);
    var est: f32 = b0 / m00;
    if (det > det_floor) {
        est = (b0 * c00 + b1 * c01 + b2 * c02) / det;
    }
    return clamp(est, lo, hi);
}

@compute @workgroup_size(WG_WIDTH, WG_HEIGHT, 1)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let width = params.dims_and_cfa.x;
    let height = params.dims_and_cfa.y;
    let x = global_id.x;
    let y = global_id.y;
    if (x >= width || y >= height) {
        return;
    }

    let idx = y * width + x;
    let is_xtrans = params.dims_and_cfa.w == MODE_XTRANS;
    var color: u32 = CFA_GREEN;
    let rx = x & 1u;
    let ry = y & 1u;
    if (is_xtrans) {
        color = xtrans_color_at(x, y);
    } else {
        let slot = (ry << 1u) | rx;
        color = (params.dims_and_cfa.z >> (slot * 2u)) & 3u;
    }
    if (color == CFA_GREEN) {
        output_cfa[idx] = input_cfa[idx];
        return;
    }

    let is_red = color == CFA_RED;
    let c1 = select_scalar(params.poly_coeffs.z, params.poly_coeffs.x, is_red);
    let c2 = select_scalar(params.poly_coeffs.w, params.poly_coeffs.y, is_red);
    if (c1 == 0.0 && c2 == 0.0) {
        output_cfa[idx] = input_cfa[idx];
        return;
    }

    let tile_x = params.tile_origin_and_full_dims.x;
    let tile_y = params.tile_origin_and_full_dims.y;
    let full_w = select_u32(
        width,
        params.tile_origin_and_full_dims.z,
        params.tile_origin_and_full_dims.z > 0u,
    );
    let full_h = select_u32(
        height,
        params.tile_origin_and_full_dims.w,
        params.tile_origin_and_full_dims.w > 0u,
    );
    let gx = tile_x + x;
    let gy = tile_y + y;
    let cx = 0.5 * f32(full_w) - 0.5;
    let cy = 0.5 * f32(full_h) - 0.5;
    let inv_r_max_sq = 1.0 / max(cx * cx + cy * cy, 1.0);
    let dx = f32(gx) - cx;
    let dy = f32(gy) - cy;
    let dist_sq = dx * dx + dy * dy;
    let r2 = dist_sq * inv_r_max_sq;
    var delta = c1 * r2 + c2 * r2 * r2;

    let dist_px = sqrt(dist_sq);
    if (dist_px * abs(delta) > MAX_CA_SHIFT_PX) {
        let max_d = MAX_CA_SHIFT_PX / max(dist_px, MIN_DIST_EPS);
        delta = clamp(delta, -max_d, max_d);
    }

    let u_p = f32(gx) + dx * delta;
    let v_p = f32(gy) + dy * delta;
    if (is_xtrans) {
        output_cfa[idx] = sample_xtrans_same_color_mls(
            u_p - f32(tile_x),
            v_p - f32(tile_y),
            color,
            width,
            height,
        );
        return;
    }

    let sqx_full = 0.5 * (u_p - f32(rx));
    let sqy_full = 0.5 * (v_p - f32(ry));
    let sub_w = i32(width >> 1u);
    let sub_h = i32(height >> 1u);
    let tile_qx = i32(tile_x >> 1u);
    let tile_qy = i32(tile_y >> 1u);
    output_cfa[idx] = sample_same_color_catmull_rom(
        sqx_full,
        sqy_full,
        tile_qx,
        tile_qy,
        sub_w,
        sub_h,
        rx,
        ry,
        width,
    );
}
