/*! ---
name: ca_defringe
description: "Clean-room 4-level RGB Gaussian-pyramid edge-aware wide-halo chromatic aberration defringer preserving green luminance sharpness"
params:
  - PASS_MODE = i32 := 0
test-matrix:
  - { PASS_MODE: 0 }
  - { PASS_MODE: 1 }
  - { PASS_MODE: 2 }
  - { PASS_MODE: 3 }
--- */

alias RgbaPixel = vec4<f32>;

const WG_WIDTH: u32 = 16u;
const WG_HEIGHT: u32 = 8u;

const WEIGHT_EPS: f32 = 1.0e-6;
const COARSE_DECAY: f32 = 0.96;
const CONF_RAMP: f32 = 0.05;
const EDGE_DILATE_GAIN: f32 = 3.0;
const CHROMA_GRAD_WEIGHT: f32 = 1.5;
const COARSE_EDGE_CONF_DAMP: f32 = 0.85;
const OPAQUE_ALPHA: f32 = 1.0;

const BINOM5_W0: f32 = 0.0625;
const BINOM5_W1: f32 = 0.25;
const BINOM5_W2: f32 = 0.375;

struct CaDefringeUniforms {
    // [src_w, src_h, dst_w, dst_h]
    dims: vec4<u32>,
    // [full_w, full_h, 0, 0]
    full_dims: vec4<u32>,
    // [amount, edge_threshold, inv_edge_thresh_sq, 0.0]
    params: vec4<f32>,
}

@group(0) @binding(0) var<storage, read> rgb_in: array<RgbaPixel>;
@group(0) @binding(1) var<storage, read_write> rgb_out: array<RgbaPixel>;
@group(0) @binding(2) var<storage, read> pyr_src: array<RgbaPixel>;
@group(0) @binding(3) var<storage, read> pyr_aux: array<RgbaPixel>;
@group(0) @binding(4) var<storage, read_write> pyr_dst: array<RgbaPixel>;
@group(0) @binding(5) var<uniform> u: CaDefringeUniforms;

fn smooth01(t: f32) -> f32 {
    let x = clamp(t, 0.0, 1.0);
    return x * x * (3.0 - 2.0 * x);
}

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

fn binom5_weight(offset: i32) -> f32 {
    let a = abs(offset);
    if (a == 0) {
        return BINOM5_W2;
    }
    if (a == 1) {
        return BINOM5_W1;
    }
    return BINOM5_W0;
}

fn sample_pyr_premul_bilinear(fx: f32, fy: f32, sw: u32, sh: u32) -> RgbaPixel {
    let max_x = f32(sw - 1u);
    let max_y = f32(sh - 1u);
    let cx = clamp(fx, 0.0, max_x);
    let cy = clamp(fy, 0.0, max_y);
    let x0 = u32(floor(cx));
    let y0 = u32(floor(cy));
    let x1 = min(x0 + 1u, sw - 1u);
    let y1 = min(y0 + 1u, sh - 1u);
    let tx = cx - f32(x0);
    let ty = cy - f32(y0);

    let p00 = pyr_src[y0 * sw + x0];
    let p10 = pyr_src[y0 * sw + x1];
    let p01 = pyr_src[y1 * sw + x0];
    let p11 = pyr_src[y1 * sw + x1];

    // Premultiply chroma (x=rg, y=bg) by unfringed confidence w; interpolate edge halo z linearly.
    let q00 = RgbaPixel(p00.x * p00.w, p00.y * p00.w, p00.z, p00.w);
    let q10 = RgbaPixel(p10.x * p10.w, p10.y * p10.w, p10.z, p10.w);
    let q01 = RgbaPixel(p01.x * p01.w, p01.y * p01.w, p01.z, p01.w);
    let q11 = RgbaPixel(p11.x * p11.w, p11.y * p11.w, p11.z, p11.w);

    let top = q00 + (q10 - q00) * tx;
    let bot = q01 + (q11 - q01) * tx;
    return top + (bot - top) * ty;
}

@compute @workgroup_size(WG_WIDTH, WG_HEIGHT, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    //!if PASS_MODE == 0
    let w = u.full_dims.x;
    let h = u.full_dims.y;
    if (gid.x >= w || gid.y >= h) {
        return;
    }
    let idx = gid.y * w + gid.x;
    let px = rgb_in[idx];
    let cx = i32(gid.x);
    let cy = i32(gid.y);
    let pl = rgb_in[gid.y * w + clamp_i32(cx - 1, w)];
    let pr = rgb_in[gid.y * w + clamp_i32(cx + 1, w)];
    let pu = rgb_in[clamp_i32(cy - 1, h) * w + gid.x];
    let pd = rgb_in[clamp_i32(cy + 1, h) * w + gid.x];
    let gx = 0.5 * (pr.y - pl.y);
    let gy = 0.5 * (pd.y - pu.y);
    let rgx = 0.5 * ((pr.x - pr.y) - (pl.x - pl.y));
    let rgy = 0.5 * ((pd.x - pd.y) - (pu.x - pu.y));
    let bgx = 0.5 * ((pr.z - pr.y) - (pl.z - pl.y));
    let bgy = 0.5 * ((pd.z - pd.y) - (pu.z - pu.y));
    let grad_g2 = gx * gx + gy * gy;
    let grad_c2 = rgx * rgx + rgy * rgy + bgx * bgx + bgy * bgy;
    let w_clean = exp(-(grad_g2 + CHROMA_GRAD_WEIGHT * grad_c2) * u.params.z);
    let edge_val = 1.0 - exp(-grad_g2 * u.params.z);
    pyr_dst[idx] = RgbaPixel(px.x - px.y, px.z - px.y, edge_val, w_clean);
    //!elif PASS_MODE == 1
    let src_w = u.dims.x;
    let src_h = u.dims.y;
    let dst_w = u.dims.z;
    let dst_h = u.dims.w;
    if (gid.x >= dst_w || gid.y >= dst_h) {
        return;
    }
    let cx = i32(gid.x * 2u);
    let cy = i32(gid.y * 2u);
    var rg_acc: f32 = 0.0;
    var bg_acc: f32 = 0.0;
    var edge_acc: f32 = 0.0;
    var w_acc: f32 = 0.0;
    for (var dy: i32 = -2; dy <= 2; dy = dy + 1) {
        let wy = binom5_weight(dy);
        let sy = clamp_i32(cy + dy, src_h);
        for (var dx: i32 = -2; dx <= 2; dx = dx + 1) {
            let bw = wy * binom5_weight(dx);
            let sx = clamp_i32(cx + dx, src_w);
            let tap = pyr_src[sy * src_w + sx];
            let tw = bw * tap.w;
            rg_acc = rg_acc + tap.x * tw;
            bg_acc = bg_acc + tap.y * tw;
            edge_acc = edge_acc + tap.z * bw;
            w_acc = w_acc + tw;
        }
    }
    let out_idx = gid.y * dst_w + gid.x;
    let edge_clamped = clamp(edge_acc * EDGE_DILATE_GAIN, 0.0, 1.0);
    if (w_acc <= WEIGHT_EPS) {
        pyr_dst[out_idx] = RgbaPixel(0.0, 0.0, edge_clamped, 0.0);
        return;
    }
    let damp = 1.0 - edge_clamped;
    let rg_out = (rg_acc / w_acc) * damp;
    let bg_out = (bg_acc / w_acc) * damp;
    let w_clamped = clamp(w_acc, 0.0, 1.0);
    let w_comp = 1.0 - w_clamped;
    let w_pull = (1.0 - w_comp * w_comp) * (1.0 - COARSE_EDGE_CONF_DAMP * edge_clamped);
    pyr_dst[out_idx] = RgbaPixel(rg_out, bg_out, edge_clamped, w_pull);
    //!elif PASS_MODE == 2
    let src_w = u.dims.x;
    let src_h = u.dims.y;
    let dst_w = u.dims.z;
    let dst_h = u.dims.w;
    if (gid.x >= dst_w || gid.y >= dst_h) {
        return;
    }
    let out_idx = gid.y * dst_w + gid.x;
    let fine = pyr_aux[out_idx];
    let fx = (f32(gid.x) + 0.5) * 0.5 - 0.5;
    let fy = (f32(gid.y) + 0.5) * 0.5 - 0.5;
    let up = sample_pyr_premul_bilinear(fx, fy, src_w, src_h);
    let halo_edge = max(fine.z, clamp(up.z, 0.0, 1.0) * COARSE_DECAY);
    if (up.w <= WEIGHT_EPS) {
        pyr_dst[out_idx] = RgbaPixel(fine.x, fine.y, halo_edge, fine.w);
        return;
    }
    let rg_up = up.x / up.w;
    let bg_up = up.y / up.w;
    let w_up = up.w * COARSE_DECAY;
    let pull = clamp(halo_edge, 0.0, 1.0) * smooth01(up.w / CONF_RAMP);
    let rg_rec = fine.x + (rg_up - fine.x) * pull;
    let bg_rec = fine.y + (bg_up - fine.y) * pull;
    pyr_dst[out_idx] = RgbaPixel(rg_rec, bg_rec, halo_edge, max(fine.w, w_up));
    //!else
    let w = u.full_dims.x;
    let h = u.full_dims.y;
    if (gid.x >= w || gid.y >= h) {
        return;
    }
    let idx = gid.y * w + gid.x;
    let orig = rgb_in[idx];
    let assembled = pyr_src[idx];
    let rg0 = orig.x - orig.y;
    let bg0 = orig.z - orig.y;
    let blend = clamp(u.params.x * clamp(assembled.z, 0.0, 1.0), 0.0, 1.0);
    let rg_new = rg0 + (assembled.x - rg0) * blend;
    let bg_new = bg0 + (assembled.y - bg0) * blend;
    rgb_out[idx] = RgbaPixel(orig.y + rg_new, orig.y, orig.y + bg_new, OPAQUE_ALPHA);
    //!endif
}
