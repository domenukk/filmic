/*! ---
name: capture_deconv_rl
description: "Clip-safe, mCoV noise-gated 4-iteration multiplicative Richardson-Lucy optical PSF capture deconvolution in linear camera RGB"
params:
  - PASS_STAGE = i32 := 0
test-matrix:
  - { PASS_STAGE: 0 }
  - { PASS_STAGE: 1 }
  - { PASS_STAGE: 2 }
--- */

alias RgbaPixel = vec4<f32>;

const WG_WIDTH: u32 = 16u;
const WG_HEIGHT: u32 = 8u;
const WG_THREADS: u32 = WG_WIDTH * WG_HEIGHT;

const HALO_P0: i32 = 8;
const P0_W: u32 = 32u;
const P0_H: u32 = 24u;
const P0_ELEMENTS: u32 = P0_W * P0_H;

const HALO_RL: i32 = 6;
const RL_W: u32 = 28u;
const RL_H: u32 = 20u;
const RL_ELEMENTS: u32 = RL_W * RL_H;
const RL_MID_W: u32 = 22u;
const RL_MID_H: u32 = 14u;
const RL_TMP_ELEMENTS: u32 = RL_MID_W * RL_H;
const RL_MID_ELEMENTS: u32 = RL_MID_W * RL_MID_H;
const RL_ADJ_H_ELEMENTS: u32 = WG_WIDTH * RL_MID_H;

const CAM_LUMA_R: f32 = 0.25;
const CAM_LUMA_G: f32 = 0.50;
const CAM_LUMA_B: f32 = 0.25;

const CLIP_ZERO_DIST_SQ: f32 = 36.0;
const CLIP_FEATHER_DIST_SQ: f32 = 64.0;
const CLIP_ZERO_DIST: f32 = 6.0;
const CLIP_INV_SPAN: f32 = 0.5;

const INV_25: f32 = 1.0 / 25.0;
const CAM_LUMA_NOISE_FACTOR: f32 = 0.65;
const MCOV_NOISE_FLOOR_MULT: f32 = 2.2;
const MCOV_NOISE_SPAN_MULT: f32 = 3.5;
const MCOV_REL_MU_FLOOR: f32 = 0.008;
const MIN_VAR_EPS: f32 = 1e-9;

const RL_DENOM_EPS: f32 = 1e-4;
const LUMA_RATIO_EPS: f32 = 1e-5;
const MAX_GAIN_DELTA_POS: f32 = 1.0;
const MAX_GAIN_DELTA_NEG: f32 = -0.5;

struct CaptureDeconvUniforms {
    // [width, height, apply_rec2020_transform, unused]
    dims_and_flags: vec4<u32>,
    // [strength, clip_threshold, noise_a, noise_b]
    strength_clip_noise: vec4<f32>,
    // Normalized 1D separable Gaussian PSF taps [w0, w1, w2, w3] for |d| = 0, 1, 2, 3
    psf_weights: vec4<f32>,
    // Optional fused cam_to_rec2020_d65 * ev_gain rows (xyz)
    cam_to_rec2020_row0: vec4<f32>,
    cam_to_rec2020_row1: vec4<f32>,
    cam_to_rec2020_row2: vec4<f32>,
}

@group(0) @binding(0) var<storage, read> input_rgba: array<RgbaPixel>;
@group(0) @binding(1) var<storage, read_write> y_obs_buf: array<f32>;
@group(0) @binding(2) var<storage, read_write> mask_buf: array<f32>;
@group(0) @binding(3) var<storage, read_write> y_src_buf: array<f32>;
@group(0) @binding(4) var<storage, read_write> y_dst_buf: array<f32>;
@group(0) @binding(5) var<storage, read_write> output_rgba: array<RgbaPixel>;
@group(0) @binding(6) var<uniform> params: CaptureDeconvUniforms;

//!if PASS_STAGE == 0
const P0_SEP_CLIP_ELEMENTS: u32 = WG_WIDTH * P0_H;
const CLIP_DIST_SENTINEL_SQ: f32 = 100.0;
var<workgroup> shared_y0: array<array<f32, P0_W>, P0_H>;
var<workgroup> shared_max_c: array<array<f32, P0_W>, P0_H>;
var<workgroup> shared_clip_dx_sq: array<array<f32, WG_WIDTH>, P0_H>;
var<workgroup> shared_any_clipped: atomic<u32>;
//!endif

//!if PASS_STAGE == 1
var<workgroup> shared_y: array<array<f32, RL_W>, RL_H>;
var<workgroup> shared_tmp_h: array<array<f32, RL_MID_W>, RL_H>;
var<workgroup> shared_ratio: array<array<f32, RL_MID_W>, RL_MID_H>;
//!endif

fn clamp_coord_xy(gx: i32, gy: i32) -> u32 {
    let max_x = max(i32(params.dims_and_flags.x) - 1, 0);
    let max_y = max(i32(params.dims_and_flags.y) - 1, 0);
    let ux = u32(clamp(gx, 0, max_x));
    let uy = u32(clamp(gy, 0, max_y));
    return uy * params.dims_and_flags.x + ux;
}

//!if PASS_STAGE == 0
fn compute_dilated_unclipped_weight_separable(lx: u32, ty0: i32) -> f32 {
    var min_dist_sq = CLIP_DIST_SENTINEL_SQ;
    for (var dy: i32 = -HALO_P0; dy <= HALO_P0; dy += 1) {
        let d2 = f32(dy * dy) + shared_clip_dx_sq[u32(ty0 + dy)][lx];
        min_dist_sq = min(min_dist_sq, d2);
    }
    if (min_dist_sq <= CLIP_ZERO_DIST_SQ) {
        return 0.0;
    }
    if (min_dist_sq >= CLIP_FEATHER_DIST_SQ) {
        return 1.0;
    }
    let t = clamp((sqrt(min_dist_sq) - CLIP_ZERO_DIST) * CLIP_INV_SPAN, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn compute_mcov_noise_gate(tx0: i32, ty0: i32) -> f32 {
    var mu = 0.0;
    for (var dy: i32 = -2; dy <= 2; dy += 1) {
        for (var dx: i32 = -2; dx <= 2; dx += 1) {
            mu += shared_y0[ty0 + dy][tx0 + dx];
        }
    }
    mu *= INV_25;

    var v_obs = 0.0;
    for (var dy: i32 = -2; dy <= 2; dy += 1) {
        for (var dx: i32 = -2; dx <= 2; dx += 1) {
            let diff = shared_y0[ty0 + dy][tx0 + dx] - mu;
            v_obs += diff * diff;
        }
    }
    v_obs *= INV_25;

    let sigma_n_sq = CAM_LUMA_NOISE_FACTOR
        * (params.strength_clip_noise.z * max(mu, 0.0) + params.strength_clip_noise.w);
    let floor_v = MCOV_NOISE_FLOOR_MULT * sigma_n_sq;
    let rel_mu = MCOV_REL_MU_FLOOR * mu;
    let rel_v = rel_mu * rel_mu + MIN_VAR_EPS;
    let span_v = max(MCOV_NOISE_SPAN_MULT * sigma_n_sq + rel_v, MIN_VAR_EPS);
    let t = clamp((v_obs - (floor_v + 0.25 * rel_v)) / span_v, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}
//!endif

//!if PASS_STAGE == 1
fn convolve_7tap(m3: f32, m2: f32, m1: f32, p0: f32, p1: f32, p2: f32, p3: f32) -> f32 {
    let w = params.psf_weights;
    return w.x * p0 + w.y * (m1 + p1) + w.z * (m2 + p2) + w.w * (m3 + p3);
}
//!endif

//!if PASS_STAGE == 2
//!include "./include/locus_guard.tmpl.wgsl"
//!endif

@compute @workgroup_size(WG_WIDTH, WG_HEIGHT, 1)
fn main(
    @builtin(global_invocation_id) global_id: vec3<u32>,
    @builtin(local_invocation_id) local_id: vec3<u32>,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
) {
//!if PASS_STAGE == 0
    if (global_id.x == 0u && global_id.y == 0u) {
        let _touch_dst = y_dst_buf[0];
        let _touch_out = output_rgba[0];
    }
    let origin = vec2<i32>(i32(workgroup_id.x * WG_WIDTH), i32(workgroup_id.y * WG_HEIGHT));
    let local_idx = local_id.y * WG_WIDTH + local_id.x;
    if (local_idx == 0u) {
        atomicStore(&shared_any_clipped, 0u);
    }
    workgroupBarrier();

    let clip_tau = params.strength_clip_noise.y;
    var thread_saw_clip = false;
    for (var i = local_idx; i < P0_ELEMENTS; i += WG_THREADS) {
        let ty = i / P0_W;
        let tx = i % P0_W;
        let px_idx = clamp_coord_xy(origin.x + i32(tx) - HALO_P0, origin.y + i32(ty) - HALO_P0);
        let c = input_rgba[px_idx].rgb;
        let max_c = max(max(c.r, c.g), c.b);
        shared_y0[ty][tx] = max(CAM_LUMA_R * c.r + CAM_LUMA_G * c.g + CAM_LUMA_B * c.b, 0.0);
        shared_max_c[ty][tx] = max_c;
        if (max_c >= clip_tau) {
            thread_saw_clip = true;
        }
    }
    if (thread_saw_clip) {
        atomicStore(&shared_any_clipped, 1u);
    }
    workgroupBarrier();

    let any_clipped = atomicLoad(&shared_any_clipped) != 0u;
    if (any_clipped) {
        // Separable Pass 1 (horizontal): exact min dx^2 per (ty, lx) over 17 taps vs 289 2D taps.
        for (var i = local_idx; i < P0_SEP_CLIP_ELEMENTS; i += WG_THREADS) {
            let ty = i / WG_WIDTH;
            let lx = i % WG_WIDTH;
            let cx = i32(lx) + HALO_P0;
            var best_dx_sq = CLIP_DIST_SENTINEL_SQ;
            for (var dx: i32 = -HALO_P0; dx <= HALO_P0; dx += 1) {
                if (shared_max_c[ty][u32(cx + dx)] >= clip_tau) {
                    best_dx_sq = min(best_dx_sq, f32(dx * dx));
                }
            }
            shared_clip_dx_sq[ty][lx] = best_dx_sq;
        }
        workgroupBarrier();
    }

    if (global_id.x >= params.dims_and_flags.x || global_id.y >= params.dims_and_flags.y) {
        return;
    }
    let tx0 = i32(local_id.x) + HALO_P0;
    let ty0 = i32(local_id.y) + HALO_P0;
    let out_idx = global_id.y * params.dims_and_flags.x + global_id.x;
    let y0 = shared_y0[ty0][tx0];
    y_obs_buf[out_idx] = y0;
    y_src_buf[out_idx] = y0;

    let strength = clamp(params.strength_clip_noise.x, 0.0, 1.0);
    if (strength <= 0.0) {
        mask_buf[out_idx] = 0.0;
        return;
    }
    let mcov_w = compute_mcov_noise_gate(tx0, ty0);
    if (mcov_w <= 0.0) {
        mask_buf[out_idx] = 0.0;
        return;
    }
    var clip_w = 1.0;
    if (any_clipped) {
        clip_w = compute_dilated_unclipped_weight_separable(local_id.x, ty0);
    }
    mask_buf[out_idx] = strength * clip_w * mcov_w;

//!elif PASS_STAGE == 1
    if (global_id.x == 0u && global_id.y == 0u) {
        let _touch_in = input_rgba[0];
        let _touch_mask = mask_buf[0];
        let _touch_out = output_rgba[0];
    }
    let origin = vec2<i32>(i32(workgroup_id.x * WG_WIDTH), i32(workgroup_id.y * WG_HEIGHT));
    let local_idx = local_id.y * WG_WIDTH + local_id.x;

    for (var i = local_idx; i < RL_ELEMENTS; i += WG_THREADS) {
        let ty = i / RL_W;
        let tx = i % RL_W;
        let src_idx = clamp_coord_xy(origin.x + i32(tx) - HALO_RL, origin.y + i32(ty) - HALO_RL);
        shared_y[ty][tx] = y_src_buf[src_idx];
    }
    workgroupBarrier();

    // Forward horizontal 7-tap Gaussian blur (22x20).
    for (var i = local_idx; i < RL_TMP_ELEMENTS; i += WG_THREADS) {
        let ty = i32(i / RL_MID_W);
        let ax = i32(i % RL_MID_W);
        let cx = ax + 3;
        shared_tmp_h[ty][ax] = convolve_7tap(
            shared_y[ty][cx - 3],
            shared_y[ty][cx - 2],
            shared_y[ty][cx - 1],
            shared_y[ty][cx],
            shared_y[ty][cx + 1],
            shared_y[ty][cx + 2],
            shared_y[ty][cx + 3],
        );
    }
    workgroupBarrier();

    // Forward vertical 7-tap Gaussian blur + Y_obs / max(G * Y, 1e-4) ratio (22x14).
    let max_x = max(i32(params.dims_and_flags.x) - 1, 0);
    let max_y = max(i32(params.dims_and_flags.y) - 1, 0);
    for (var i = local_idx; i < RL_MID_ELEMENTS; i += WG_THREADS) {
        let ay = i32(i / RL_MID_W);
        let ax = i32(i % RL_MID_W);
        let cgx = clamp(origin.x + ax - 3, 0, max_x);
        let cgy = clamp(origin.y + ay - 3, 0, max_y);
        let cax = cgx - origin.x + 3;
        let cy = cgy - origin.y + 6;
        let fwd = convolve_7tap(
            shared_tmp_h[cy - 3][cax],
            shared_tmp_h[cy - 2][cax],
            shared_tmp_h[cy - 1][cax],
            shared_tmp_h[cy][cax],
            shared_tmp_h[cy + 1][cax],
            shared_tmp_h[cy + 2][cax],
            shared_tmp_h[cy + 3][cax],
        );
        let obs_idx = u32(cgy) * params.dims_and_flags.x + u32(cgx);
        shared_ratio[ay][ax] = y_obs_buf[obs_idx] / max(fwd, RL_DENOM_EPS);
    }
    workgroupBarrier();

    // Adjoint horizontal 7-tap Gaussian blur (16x14 stored in shared_tmp_h).
    for (var i = local_idx; i < RL_ADJ_H_ELEMENTS; i += WG_THREADS) {
        let ay = i32(i / WG_WIDTH);
        let lx = i32(i % WG_WIDTH);
        let ax = lx + 3;
        shared_tmp_h[ay][lx] = convolve_7tap(
            shared_ratio[ay][ax - 3],
            shared_ratio[ay][ax - 2],
            shared_ratio[ay][ax - 1],
            shared_ratio[ay][ax],
            shared_ratio[ay][ax + 1],
            shared_ratio[ay][ax + 2],
            shared_ratio[ay][ax + 3],
        );
    }
    workgroupBarrier();

    if (global_id.x >= params.dims_and_flags.x || global_id.y >= params.dims_and_flags.y) {
        return;
    }
    let lx = i32(local_id.x);
    let ly = i32(local_id.y);
    let ay = ly + 3;
    let corr = convolve_7tap(
        shared_tmp_h[ay - 3][lx],
        shared_tmp_h[ay - 2][lx],
        shared_tmp_h[ay - 1][lx],
        shared_tmp_h[ay][lx],
        shared_tmp_h[ay + 1][lx],
        shared_tmp_h[ay + 2][lx],
        shared_tmp_h[ay + 3][lx],
    );
    let out_idx = global_id.y * params.dims_and_flags.x + global_id.x;
    y_dst_buf[out_idx] = shared_y[ly + HALO_RL][lx + HALO_RL] * corr;

//!else
    let _unused_local = local_id.x + workgroup_id.x;
    if (global_id.x == 0u && global_id.y == 0u) {
        let _touch_dst = y_dst_buf[0] + f32(_unused_local) * 0.0;
    }
    if (global_id.x >= params.dims_and_flags.x || global_id.y >= params.dims_and_flags.y) {
        return;
    }
    let idx = global_id.y * params.dims_and_flags.x + global_id.x;
    let c_rgba = input_rgba[idx];
    var rgb = c_rgba.rgb;
    if (params.strength_clip_noise.x > 0.0) {
        let y0 = y_obs_buf[idx];
        let y4 = y_src_buf[idx];
        let mask = mask_buf[idx];
        let raw_delta = clamp(
            (y4 / max(y0, LUMA_RATIO_EPS)) - 1.0,
            MAX_GAIN_DELTA_NEG,
            MAX_GAIN_DELTA_POS,
        );
        rgb = rgb * (1.0 + mask * raw_delta);
    }
    if (params.dims_and_flags.z != 0u) {
        let r0 = params.cam_to_rec2020_row0.xyz;
        let r1 = params.cam_to_rec2020_row1.xyz;
        let r2 = params.cam_to_rec2020_row2.xyz;
        rgb = guard_out_of_locus_rec2020(vec3<f32>(dot(r0, rgb), dot(r1, rgb), dot(r2, rgb)));
    }
    output_rgba[idx] = RgbaPixel(rgb, c_rgba.a);
//!endif
}
