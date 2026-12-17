/*! ---
name: denoise_mosaic
description: "Clean-room pre-demosaic Poisson-Gaussian edge-avoiding a-trous mosaic wavelet denoiser for both 2x2 Bayer (4 phase planes) and 6x6 Fujifilm X-Trans (3x3 superblocks)"
params:
  - PASS_MODE = i32 := 0
test-matrix:
  - { PASS_MODE: 0 }
  - { PASS_MODE: 1 }
  - { PASS_MODE: 2 }
--- */

alias Superblock = vec4<f32>;

const WG_WIDTH: u32 = 16u;
const WG_HEIGHT: u32 = 8u;

const BLOCK_BAYER: u32 = 2u;
const BLOCK_XTRANS: u32 = 3u;
const XTRANS_PERIOD: u32 = 6u;

const FLAG_FIRST_SCALE: u32 = 1u;
const FLAG_FINAL_SCALE: u32 = 2u;
const FLAG_CLAMP_BOUNDS: u32 = 4u;

const MIN_NOISE_VAR: f32 = 1.0e-9;
const WEIGHT_FLOOR: f32 = 1.0e-8;
const XTRANS_INTRA_GAIN: f32 = 1.45;
const XTRANS_RED_COUNT: f32 = 2.0;
const XTRANS_GREEN_COUNT: f32 = 5.0;
const XTRANS_BLUE_COUNT: f32 = 2.0;

const SPATIAL_CENTER_W: f32 = 0.5;
const SPATIAL_SIDE_W: f32 = 0.25;

struct MosaicDenoiseUniforms {
    // [width, height, sb_w, sb_h]
    dims: vec4<u32>,
    // [block_size (2=Bayer, 3=XTrans), step_px, flags, 0]
    mode_step_flags: vec4<u32>,
    // Packed CFA pattern words: Bayer=[packed_2x2, 0, 0, 0], X-Trans=[w0, w1, w2, 0]
    packed_cfa: vec4<u32>,
    // Per-slot Poisson shot-noise slope a
    noise_a: vec4<f32>,
    // Per-slot Gaussian read-noise variance b
    noise_b: vec4<f32>,
    // [strength, scale_gain, inv_edge_tau_sq, detail_slope]
    params: vec4<f32>,
    // Per-slot lower clamp bound
    phase_min: vec4<f32>,
    // Per-slot upper clamp bound
    phase_max: vec4<f32>,
}

@group(0) @binding(0) var<storage, read> cfa_in: array<f32>;
@group(0) @binding(1) var<storage, read_write> cfa_out: array<f32>;
@group(0) @binding(2) var<storage, read_write> sb_orig: array<Superblock>;
@group(0) @binding(3) var<storage, read_write> sb_src: array<Superblock>;
@group(0) @binding(4) var<storage, read_write> sb_dst: array<Superblock>;
@group(0) @binding(5) var<storage, read_write> sb_accum: array<Superblock>;
@group(0) @binding(6) var<uniform> u: MosaicDenoiseUniforms;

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

fn lane4(v: vec4<f32>, ch: u32) -> f32 {
    if (ch == 0u) {
        return v.x;
    }
    if (ch == 1u) {
        return v.y;
    }
    if (ch == 2u) {
        return v.z;
    }
    return v.w;
}

fn xtrans_color_at(x: u32, y: u32) -> u32 {
    let idx = (y % XTRANS_PERIOD) * XTRANS_PERIOD + (x % XTRANS_PERIOD);
    if (idx < 16u) {
        return (u.packed_cfa.x >> (idx * 2u)) & 3u;
    } else if (idx < 32u) {
        return (u.packed_cfa.y >> ((idx - 16u) * 2u)) & 3u;
    }
    return (u.packed_cfa.z >> ((idx - 32u) * 2u)) & 3u;
}

fn spatial_tap_w(offset: i32) -> f32 {
    if (offset == 0) {
        return SPATIAL_CENTER_W;
    }
    return SPATIAL_SIDE_W;
}

fn soft_shrink_with_slope(detail: f32, thresh: f32, slope: f32) -> f32 {
    let mag = max(abs(detail) - thresh, 0.0);
    var shrunk: f32 = -mag;
    if (detail >= 0.0) {
        shrunk = mag;
    }
    return shrunk + slope * (detail - shrunk);
}

@compute @workgroup_size(WG_WIDTH, WG_HEIGHT, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    //!if PASS_MODE == 0
    let sb_w = u.dims.z;
    let sb_h = u.dims.w;
    if (gid.x >= sb_w || gid.y >= sb_h) {
        return;
    }
    let cfa_w = u.dims.x;
    let cfa_h = u.dims.y;
    let blk = u.mode_step_flags.x;
    let out_idx = gid.y * sb_w + gid.x;

    var packed = Superblock(0.0);
    if (blk == BLOCK_BAYER) {
        let x0 = min(gid.x * 2u, cfa_w - 1u);
        let x1 = min(x0 + 1u, cfa_w - 1u);
        let y0 = min(gid.y * 2u, cfa_h - 1u);
        let y1 = min(y0 + 1u, cfa_h - 1u);
        packed = Superblock(
            cfa_in[y0 * cfa_w + x0],
            cfa_in[y0 * cfa_w + x1],
            cfa_in[y1 * cfa_w + x0],
            cfa_in[y1 * cfa_w + x1],
        );
    } else {
        let x0 = min(gid.x * BLOCK_XTRANS, cfa_w - 1u);
        let y0 = min(gid.y * BLOCK_XTRANS, cfa_h - 1u);
        var sums = vec3<f32>(0.0);
        var cnts = vec3<f32>(0.0);
        for (var sy: u32 = 0u; sy < BLOCK_XTRANS; sy = sy + 1u) {
            let y = min(y0 + sy, cfa_h - 1u);
            for (var sx: u32 = 0u; sx < BLOCK_XTRANS; sx = sx + 1u) {
                let x = min(x0 + sx, cfa_w - 1u);
                let ch = xtrans_color_at(x, y);
                let v = cfa_in[y * cfa_w + x];
                if (ch == 0u) {
                    sums.x = sums.x + v;
                    cnts.x = cnts.x + 1.0;
                } else if (ch == 1u) {
                    sums.y = sums.y + v;
                    cnts.y = cnts.y + 1.0;
                } else {
                    sums.z = sums.z + v;
                    cnts.z = cnts.z + 1.0;
                }
            }
        }
        packed = Superblock(
            sums.x / max(cnts.x, 1.0),
            sums.y / max(cnts.y, 1.0),
            sums.z / max(cnts.z, 1.0),
            0.0,
        );
    }
    sb_orig[out_idx] = packed;
    sb_src[out_idx] = packed;
    //!elif PASS_MODE == 1
    let sb_w = u.dims.z;
    let sb_h = u.dims.w;
    if (gid.x >= sb_w || gid.y >= sb_h) {
        return;
    }
    let idx = gid.y * sb_w + gid.x;
    let blk = u.mode_step_flags.x;
    let step = i32(u.mode_step_flags.y);
    let flags = u.mode_step_flags.z;
    let is_first = (flags & FLAG_FIRST_SCALE) != 0u;
    let is_final = (flags & FLAG_FINAL_SCALE) != 0u;

    let center = sb_src[idx];
    let mu = max(center, Superblock(0.0));
    var var_div = Superblock(1.0, 1.0, 1.0, 1.0);
    var ch_norm: f32 = 0.25;
    if (blk == BLOCK_XTRANS) {
        var_div = Superblock(XTRANS_RED_COUNT, XTRANS_GREEN_COUNT, XTRANS_BLUE_COUNT, 1.0);
        ch_norm = 1.0 / 3.0;
    }
    let raw_var = (u.noise_a * mu + u.noise_b) / var_div;
    let safe_var = max(raw_var, Superblock(MIN_NOISE_VAR));
    let inv_var = Superblock(1.0) / safe_var;
    let sigma = sqrt(safe_var);

    let inv_tau_sq = u.params.z;
    let cx = i32(gid.x);
    let cy = i32(gid.y);
    var sum_v = Superblock(0.0);
    var sum_w: f32 = 0.0;
    for (var ky: i32 = -1; ky <= 1; ky = ky + 1) {
        let wy = spatial_tap_w(ky);
        let sy = clamp_i32(cy + ky * step, sb_h);
        for (var kx: i32 = -1; kx <= 1; kx = kx + 1) {
            let ws = wy * spatial_tap_w(kx);
            let sx = clamp_i32(cx + kx * step, sb_w);
            let q = sb_src[sy * sb_w + sx];
            let d = q - center;
            var d2 = d.x * d.x * inv_var.x + d.y * d.y * inv_var.y + d.z * d.z * inv_var.z;
            if (blk == BLOCK_BAYER) {
                d2 = d2 + d.w * d.w * inv_var.w;
            }
            let wt = ws * exp(-0.5 * d2 * ch_norm * inv_tau_sq);
            sum_v = sum_v + q * wt;
            sum_w = sum_w + wt;
        }
    }
    let c_next = sum_v / max(sum_w, WEIGHT_FLOOR);
    let detail = center - c_next;
    let scale_mul = u.params.x * u.params.y;
    let slope = u.params.w;
    let d_hat = Superblock(
        soft_shrink_with_slope(detail.x, scale_mul * sigma.x, slope),
        soft_shrink_with_slope(detail.y, scale_mul * sigma.y, slope),
        soft_shrink_with_slope(detail.z, scale_mul * sigma.z, slope),
        soft_shrink_with_slope(detail.w, scale_mul * sigma.w, slope),
    );
    var acc_new = d_hat;
    if (!is_first) {
        acc_new = sb_accum[idx] + d_hat;
    }
    if (is_final) {
        sb_dst[idx] = c_next + acc_new;
    } else {
        sb_dst[idx] = c_next;
        sb_accum[idx] = acc_new;
    }
    //!else
    let cfa_w = u.dims.x;
    let cfa_h = u.dims.y;
    if (gid.x >= cfa_w || gid.y >= cfa_h) {
        return;
    }
    let sb_w = u.dims.z;
    let blk = u.mode_step_flags.x;
    let clamp_bounds = (u.mode_step_flags.z & FLAG_CLAMP_BOUNDS) != 0u;
    let px_idx = gid.y * cfa_w + gid.x;

    var val: f32 = cfa_in[px_idx];
    var bound_slot: u32 = 0u;
    if (blk == BLOCK_BAYER) {
        let bx = gid.x >> 1u;
        let by = gid.y >> 1u;
        bound_slot = ((gid.y & 1u) << 1u) | (gid.x & 1u);
        val = lane4(sb_src[by * sb_w + bx], bound_slot);
    } else {
        let bx = gid.x / BLOCK_XTRANS;
        let by = gid.y / BLOCK_XTRANS;
        let sb_idx = by * sb_w + bx;
        bound_slot = xtrans_color_at(gid.x, gid.y);
        let sb_hat_c = lane4(sb_src[sb_idx], bound_slot);
        let sb_org_c = lane4(sb_orig[sb_idx], bound_slot);
        let r_intra = cfa_in[px_idx] - sb_org_c;
        let a_c = lane4(u.noise_a, bound_slot);
        let b_c = lane4(u.noise_b, bound_slot);
        let sigma_site = sqrt(max(a_c * max(sb_hat_c, 0.0) + b_c, MIN_NOISE_VAR));
        let t_intra = u.params.x * XTRANS_INTRA_GAIN * sigma_site;
        let r_out = soft_shrink_with_slope(r_intra, t_intra, u.params.w);
        val = sb_hat_c + r_out;
    }
    if (clamp_bounds) {
        val = clamp(val, lane4(u.phase_min, bound_slot), lane4(u.phase_max, bound_slot));
    }
    cfa_out[px_idx] = val;
    //!endif
}
