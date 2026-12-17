/*! ---
name: denoise_vst_atrous
description: "3-channel WB-adaptive Generalized Anscombe VST, orthonormal unit-variance Y0U0V0 5-scale B3-spline Edge-Avoiding A-Trous wavelets with separate Luma/Chroma BayesShrink, and exact unbiased Makitalo-Foi algebraic inverse VST"
params:
  - PASS_MODE = i32 := 0
test-matrix:
  - { PASS_MODE: 0 }
  - { PASS_MODE: 1 }
--- */

alias RgbaPixel = vec4<f32>;
alias PackedVstPixel = vec2<u32>;

const WG_WIDTH: u32 = 16u;
const WG_HEIGHT: u32 = 8u;
const OPAQUE_ALPHA: f32 = 1.0;
const VST_PACK_MAX: f32 = 1.0e30;
const VST_Y_SHIFT: u32 = 8u;
const VST_Y_ROUND: u32 = 0x80u;
const VST_UV_SHIFT: u32 = 12u;
const VST_UV_ROUND: u32 = 0x800u;
const VST_U_LO_SHIFT: u32 = 24u;
const VST_U_HI_SHIFT: u32 = 8u;
const VST_U_HI_MASK: u32 = 0xFFFu;
const VST_V_BITS_MASK: u32 = 0xFFFFF000u;
const FLAG_APPLY_REC2020: u32 = 1u;
const FLAG_FIRST_SCALE: u32 = 2u;
const FLAG_FINAL_SCALE: u32 = 4u;
const FIRST_SCALE_STEP_PX: i32 = 1;

const OPP_INV_SQRT3: f32 = 0.57735026;
const OPP_INV_SQRT2: f32 = 0.70710677;
const OPP_INV_SQRT6: f32 = 0.4082483;
const OPP_TWO_INV_SQRT6: f32 = 0.8164966;

const B3_W0: f32 = 0.375;
const B3_W1: f32 = 0.25;
const B3_W2: f32 = 0.0625;
const B3_CENTER_W: f32 = B3_W0 * B3_W0;
const VST_LOG2_E: f32 = 1.44269504089;
const VST_SHARED_MAX_STEP: i32 = 2;
const VST_SHARED_MAX_APRON: i32 = 4;
const VST_TILE_W: u32 = 24u;
const VST_TILE_H: u32 = 16u;
const WG_THREADS: u32 = WG_WIDTH * WG_HEIGHT;
const WEIGHT_FLOOR_EPS: f32 = 1e-8;

const VST_SQRT_1_5: f32 = 1.2247449;
const VST_INV_C1: f32 = 0.30618623;
const VST_INV_C2: f32 = 1.375;
const VST_INV_C3: f32 = 0.76546556;
const VST_INV_OFFSET_MF: f32 = 0.125;
const VST_ALG_OFFSET: f32 = 0.375;
const VST_INV_ASYMP_Z: f32 = 1.35;
const VST_INV_ZERO_FLOOR_Z: f32 = 1.1055257;
const VST_INV_QUAD_COEFF: f32 = 1.9088687;

struct WaveletDenoiseUniforms {
    // [width, height, step_px, flags (bit0=apply_rec2020, bit1=first_scale, bit2=final_scale)]
    dims_step_flags: vec4<u32>,
    // [inv_a_r, inv_a_g, inv_a_b, residual_var_rho]
    inv_a_and_rho: vec4<f32>,
    // [anscombe_off_r, anscombe_off_g, anscombe_off_b, inv_tau_edge_sq]
    anscombe_off_and_tau: vec4<f32>,
    // [a_tilde_r, a_tilde_g, a_tilde_b, chroma_edge_weight]
    a_tilde_and_cw: vec4<f32>,
    // [pedestal_r, pedestal_g, pedestal_b, thresh_y]
    pedestal_and_ty: vec4<f32>,
    // [thresh_uv, 0, 0, 0]
    thresh_uv_pad: vec4<f32>,
    // Optional fused cam_to_rec2020_d65 * ev_gain rows (xyz)
    cam_to_rec2020_row0: vec4<f32>,
    cam_to_rec2020_row1: vec4<f32>,
    cam_to_rec2020_row2: vec4<f32>,
}

@group(0) @binding(0) var<storage, read> input_rgba: array<RgbaPixel>;
@group(0) @binding(1) var<storage, read_write> ping_buf: array<PackedVstPixel>;
@group(0) @binding(2) var<storage, read_write> pong_buf: array<PackedVstPixel>;
@group(0) @binding(3) var<storage, read_write> accum_buf: array<RgbaPixel>;
@group(0) @binding(4) var<storage, read_write> output_rgba: array<RgbaPixel>;
@group(0) @binding(5) var<uniform> params: WaveletDenoiseUniforms;

// Packs Y0 (24-bit float: 1s+8e+15m) + U0 (20-bit float: 1s+8e+11m) + V0 (20-bit float: 1s+8e+11m)
// into 64 bits (8 B/px) using pure u32 bit operations (WebGPU baseline compatible, full f32 range).
fn pack_vst(v: vec3<f32>) -> PackedVstPixel {
    let vc = clamp(v, vec3<f32>(-VST_PACK_MAX), vec3<f32>(VST_PACK_MAX));
    let y24 = (bitcast<u32>(vc.x) + VST_Y_ROUND) >> VST_Y_SHIFT;
    let u20 = (bitcast<u32>(vc.y) + VST_UV_ROUND) >> VST_UV_SHIFT;
    let v20 = (bitcast<u32>(vc.z) + VST_UV_ROUND) >> VST_UV_SHIFT;
    let w0 = y24 | (u20 << VST_U_LO_SHIFT);
    let w1 = (u20 >> VST_U_HI_SHIFT) | (v20 << VST_UV_SHIFT);
    return PackedVstPixel(w0, w1);
}

//!if PASS_MODE != 0
fn unpack_vst(packed: PackedVstPixel) -> vec3<f32> {
    let y_bits = packed.x << VST_Y_SHIFT;
    let u20 = (packed.x >> VST_U_LO_SHIFT) | ((packed.y & VST_U_HI_MASK) << VST_U_HI_SHIFT);
    let u_bits = u20 << VST_UV_SHIFT;
    let v_bits = packed.y & VST_V_BITS_MASK;
    return vec3<f32>(bitcast<f32>(y_bits), bitcast<f32>(u_bits), bitcast<f32>(v_bits));
}

fn invert_makitalo_foi_mf(z: f32) -> f32 {
    if (z <= VST_INV_ZERO_FLOOR_Z) {
        return 0.0;
    }
    if (z <= VST_INV_ASYMP_Z) {
        let dz = z - VST_INV_ZERO_FLOOR_Z;
        return VST_INV_QUAD_COEFF * dz * dz;
    }
    let iz = 1.0 / z;
    let iz2 = iz * iz;
    let iz3 = iz2 * iz;
    return 0.25 * z * z + VST_INV_C1 * iz - VST_INV_C2 * iz2 + VST_INV_C3 * iz3 - VST_INV_OFFSET_MF;
}

fn invert_vst_channel(z: f32, rho: f32) -> f32 {
    let d_mf = invert_makitalo_foi_mf(z);
    let d_alg = max(0.25 * z * z - VST_ALG_OFFSET, 0.0);
    return (1.0 - rho) * d_mf + rho * d_alg;
}

//!include "./include/locus_guard.tmpl.wgsl"

fn inverse_vst_to_rgb(c_hat: vec3<f32>) -> vec3<f32> {
    let zr = OPP_INV_SQRT3 * c_hat.x + OPP_INV_SQRT2 * c_hat.y + OPP_INV_SQRT6 * c_hat.z;
    let zg = OPP_INV_SQRT3 * c_hat.x - OPP_TWO_INV_SQRT6 * c_hat.z;
    let zb = OPP_INV_SQRT3 * c_hat.x - OPP_INV_SQRT2 * c_hat.y + OPP_INV_SQRT6 * c_hat.z;

    let rho = params.inv_a_and_rho.w;
    let d_est = vec3<f32>(
        invert_vst_channel(zr, rho),
        invert_vst_channel(zg, rho),
        invert_vst_channel(zb, rho),
    );
    let a_tilde = params.a_tilde_and_cw.xyz;
    let pedestal = params.pedestal_and_ty.xyz;
    var rgb = a_tilde * (d_est - pedestal);

    if ((params.dims_step_flags.w & FLAG_APPLY_REC2020) != 0u) {
        let r0 = params.cam_to_rec2020_row0.xyz;
        let r1 = params.cam_to_rec2020_row1.xyz;
        let r2 = params.cam_to_rec2020_row2.xyz;
        rgb = guard_out_of_locus_rec2020(vec3<f32>(dot(r0, rgb), dot(r1, rgb), dot(r2, rgb)));
    }
    return rgb;
}
//!endif

//!if PASS_MODE == 1
var<workgroup> shared_vst: array<array<PackedVstPixel, VST_TILE_W>, VST_TILE_H>;

fn clamp_coord_xy(gx: i32, gy: i32) -> u32 {
    let max_x = max(i32(params.dims_step_flags.x) - 1, 0);
    let max_y = max(i32(params.dims_step_flags.y) - 1, 0);
    let ux = u32(clamp(gx, 0, max_x));
    let uy = u32(clamp(gy, 0, max_y));
    return uy * params.dims_step_flags.x + ux;
}

fn b3_spline_tap(k: i32) -> f32 {
    let ak = abs(k);
    if (ak == 0) {
        return B3_W0;
    }
    if (ak == 1) {
        return B3_W1;
    }
    return B3_W2;
}

fn soft_shrink(val: f32, thresh: f32) -> f32 {
    let mag = max(abs(val) - thresh, 0.0);
    if (val >= 0.0) {
        return mag;
    }
    return -mag;
}

fn load_shared_vst_tile(workgroup_id: vec3<u32>, local_id: vec3<u32>, step: i32) {
    let apron = 2 * step;
    let tile_w = WG_WIDTH + u32(2 * apron);
    let tile_h = WG_HEIGHT + u32(2 * apron);
    let tile_elems = tile_w * tile_h;
    let origin_x = i32(workgroup_id.x * WG_WIDTH) - apron;
    let origin_y = i32(workgroup_id.y * WG_HEIGHT) - apron;
    let local_idx = local_id.y * WG_WIDTH + local_id.x;
    for (var i = local_idx; i < tile_elems; i += WG_THREADS) {
        let ty = i / tile_w;
        let tx = i % tile_w;
        shared_vst[ty][tx] = ping_buf[clamp_coord_xy(origin_x + i32(tx), origin_y + i32(ty))];
    }
}

fn commit_atrous_output(
    idx: u32,
    center: vec3<f32>,
    sum_c: vec3<f32>,
    sum_w: f32,
    is_first: bool,
    is_final: bool,
) {
    let c_next = sum_c / max(sum_w, WEIGHT_FLOOR_EPS);
    var c_next_eff = c_next;
    if (!is_final) {
        let packed_next = pack_vst(c_next);
        pong_buf[idx] = packed_next;
        c_next_eff = unpack_vst(packed_next);
    }
    let detail = center - c_next_eff;
    let ty = params.pedestal_and_ty.w;
    let tuv = params.thresh_uv_pad.x;
    let d_hat = vec3<f32>(
        soft_shrink(detail.x, ty),
        soft_shrink(detail.y, tuv),
        soft_shrink(detail.z, tuv),
    );
    if (is_final) {
        var c_hat = c_next + d_hat;
        if (!is_first) {
            c_hat += accum_buf[idx].xyz;
        }
        output_rgba[idx] = RgbaPixel(inverse_vst_to_rgb(c_hat), OPAQUE_ALPHA);
    } else if (is_first) {
        accum_buf[idx] = RgbaPixel(d_hat, OPAQUE_ALPHA);
    } else {
        accum_buf[idx] = RgbaPixel(accum_buf[idx].xyz + d_hat, OPAQUE_ALPHA);
    }
}

fn eval_atrous_shared(
    local_id: vec3<u32>,
    idx: u32,
    step: i32,
    is_first: bool,
    is_final: bool,
) {
    let apron = 2 * step;
    let lx = i32(local_id.x) + apron;
    let ly = i32(local_id.y) + apron;
    let neg_tau_log2 = -params.anscombe_off_and_tau.w * VST_LOG2_E;
    let cw = params.a_tilde_and_cw.w;
    let center = unpack_vst(shared_vst[ly][lx]);
    var sum_c = center * B3_CENTER_W;
    var sum_w = B3_CENTER_W;
    for (var ky: i32 = -2; ky <= 2; ky += 1) {
        let wy = b3_spline_tap(ky);
        let sy = ly + ky * step;
        for (var kx: i32 = -2; kx <= 2; kx += 1) {
            if (kx == 0 && ky == 0) {
                continue;
            }
            let wx = b3_spline_tap(kx);
            let q = unpack_vst(shared_vst[sy][lx + kx * step]);
            let d = q - center;
            let dist_sq = d.x * d.x + cw * (d.y * d.y + d.z * d.z);
            let w = (wy * wx) * exp2(dist_sq * neg_tau_log2);
            sum_c += q * w;
            sum_w += w;
        }
    }
    commit_atrous_output(idx, center, sum_c, sum_w, is_first, is_final);
}

fn eval_atrous_global(
    gx: i32,
    gy: i32,
    idx: u32,
    step: i32,
    is_first: bool,
    is_final: bool,
) {
    let neg_tau_log2 = -params.anscombe_off_and_tau.w * VST_LOG2_E;
    let cw = params.a_tilde_and_cw.w;
    let center = unpack_vst(ping_buf[idx]);
    var sum_c = center * B3_CENTER_W;
    var sum_w = B3_CENTER_W;
    for (var ky: i32 = -2; ky <= 2; ky += 1) {
        let wy = b3_spline_tap(ky);
        let sy = gy + ky * step;
        for (var kx: i32 = -2; kx <= 2; kx += 1) {
            if (kx == 0 && ky == 0) {
                continue;
            }
            let wx = b3_spline_tap(kx);
            let q = unpack_vst(ping_buf[clamp_coord_xy(gx + kx * step, sy)]);
            let d = q - center;
            let dist_sq = d.x * d.x + cw * (d.y * d.y + d.z * d.z);
            let w = (wy * wx) * exp2(dist_sq * neg_tau_log2);
            sum_c += q * w;
            sum_w += w;
        }
    }
    commit_atrous_output(idx, center, sum_c, sum_w, is_first, is_final);
}
//!endif

@compute @workgroup_size(WG_WIDTH, WG_HEIGHT, 1)
fn main(
    @builtin(global_invocation_id) global_id: vec3<u32>,
    @builtin(local_invocation_id) local_id: vec3<u32>,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
) {
//!if PASS_MODE == 0
    if (global_id.x == 0u && global_id.y == 0u) {
        let _keep = arrayLength(&pong_buf) + arrayLength(&accum_buf) + arrayLength(&output_rgba);
    }
    if (global_id.x >= params.dims_step_flags.x || global_id.y >= params.dims_step_flags.y) {
        return;
    }
    let idx = global_id.y * params.dims_step_flags.x + global_id.x;
    let c_in = input_rgba[idx];
    let inv_a = params.inv_a_and_rho.xyz;
    let off = params.anscombe_off_and_tau.xyz;
    let u = max(vec3<f32>(0.0), c_in.rgb * inv_a + off);
    let z = 2.0 * sqrt(u);
    let y0 = OPP_INV_SQRT3 * (z.x + z.y + z.z);
    let u0 = OPP_INV_SQRT2 * (z.x - z.z);
    let v0 = OPP_INV_SQRT6 * (z.x + z.z) - OPP_TWO_INV_SQRT6 * z.y;
    ping_buf[idx] = pack_vst(vec3<f32>(y0, u0, v0));

//!else
    if (global_id.x == 0u && global_id.y == 0u) {
        let _keep = arrayLength(&input_rgba);
    }
    let step = i32(params.dims_step_flags.z);
    let use_shared = step >= 1 && step <= VST_SHARED_MAX_STEP;
    if (use_shared) {
        load_shared_vst_tile(workgroup_id, local_id, step);
        workgroupBarrier();
    }
    if (global_id.x >= params.dims_step_flags.x || global_id.y >= params.dims_step_flags.y) {
        return;
    }
    let idx = global_id.y * params.dims_step_flags.x + global_id.x;
    let flags = params.dims_step_flags.w;
    let is_first = ((flags & FLAG_FIRST_SCALE) != 0u) || (step == FIRST_SCALE_STEP_PX);
    let is_final = (flags & FLAG_FINAL_SCALE) != 0u;
    if (use_shared) {
        eval_atrous_shared(local_id, idx, step, is_first, is_final);
    } else {
        eval_atrous_global(i32(global_id.x), i32(global_id.y), idx, step, is_first, is_final);
    }
//!endif
}
