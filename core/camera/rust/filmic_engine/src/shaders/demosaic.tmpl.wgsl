/*! ---
name: demosaic
description: "Malvar-He-Cutler (2004) 5x5 gradient-corrected Bayer demosaicing with DPC, GIC, and workgroup shared memory tile"
params:
  - BUFFER_MODE = bool := false
  - SCENE_LINEAR = bool := false
test-matrix:
  - { BUFFER_MODE: false, SCENE_LINEAR: false }
  - { BUFFER_MODE: true, SCENE_LINEAR: false }
  - { BUFFER_MODE: true, SCENE_LINEAR: true }
--- */

alias RgbaPixel = vec4<f32>;

const WG_WIDTH: u32 = 16u;
const WG_HEIGHT: u32 = 8u;
const WG_THREADS: u32 = WG_WIDTH * WG_HEIGHT;
const HALO_RADIUS: i32 = 2;
const TILE_WIDTH: u32 = 20u;
const TILE_HEIGHT: u32 = 12u;
const TILE_ELEMENTS: u32 = TILE_WIDTH * TILE_HEIGHT;
const NEIGHBORHOOD_SIZE: u32 = 25u;
const CENTER_IDX: u32 = 12u;
const DPC_NEIGHBORS: u32 = 8u;
const GRAD_EPSILON: f32 = 1e-5;
const GIC_NEIGHBOR_WEIGHT: f32 = 0.25;
const GIC_BLEND_FACTOR: f32 = 0.25;
const GIC_MAX_FLAT_VARIATION: f32 = 0.004;
const DEMOSAIC_HIGHLIGHT_RECON_MAX_START: f32 = 0.94;
const DEMOSAIC_HIGHLIGHT_RECON_MIN_START: f32 = 0.78;
const OPAQUE_ALPHA: f32 = 1.0;

@group(0) @binding(0) var<storage, read> input_pixels: array<f32>;
//!if BUFFER_MODE
@group(0) @binding(1) var<storage, read_write> output_pixels: array<RgbaPixel>;
//!else
@group(0) @binding(1) var output_tex: texture_storage_2d<rgba16float, write>;
//!endif

//!include "./include/push_constants.tmpl.wgsl"
//!include "./include/bayer_common.tmpl.wgsl"

// 16x8 workgroup + 2-pixel halo on each side = 20x12 = 240 floats in workgroup shared memory.
var<workgroup> shared_bayer: array<array<f32, TILE_WIDTH>, TILE_HEIGHT>;

// Helper: load a 5×5 neighborhood from workgroup shared memory centered on (lx, ly)
fn load_neighborhood_shared(lx: i32, ly: i32) -> array<f32, NEIGHBORHOOD_SIZE> {
    var n: array<f32, NEIGHBORHOOD_SIZE>;
    var idx = 0u;
    for (var dy: i32 = -HALO_RADIUS; dy <= HALO_RADIUS; dy += 1) {
        for (var dx: i32 = -HALO_RADIUS; dx <= HALO_RADIUS; dx += 1) {
            n[idx] = shared_bayer[ly + dy][lx + dx];
            idx += 1u;
        }
    }
    return n;
}

// Directional Hamilton-Adams / MHC kernel for G at R/B location (5×5)
fn mhc_green_at_rb(n: array<f32, NEIGHBORHOOD_SIZE>) -> f32 {
    let center = n[CENTER_IDX];
    let g_h_base = 0.5 * (n[11] + n[13]);
    let g_h_hf = 0.25 * (2.0 * center - n[10] - n[14]);
    let g_h = clamp(
        g_h_base + g_h_hf,
        min(min(n[11], n[13]), center),
        max(max(n[11], n[13]), center),
    );

    let g_v_base = 0.5 * (n[7] + n[17]);
    let g_v_hf = 0.25 * (2.0 * center - n[2] - n[22]);
    let g_v = clamp(
        g_v_base + g_v_hf,
        min(min(n[7], n[17]), center),
        max(max(n[7], n[17]), center),
    );

    let grad_h = abs(n[11] - n[13]) + abs(2.0 * center - n[10] - n[14]);
    let grad_v = abs(n[7] - n[17]) + abs(2.0 * center - n[2] - n[22]);
    let w_h = 1.0 / (grad_h * grad_h + GRAD_EPSILON);
    let w_v = 1.0 / (grad_v * grad_v + GRAD_EPSILON);
    return (w_h * g_h + w_v * g_v) / (w_h + w_v);
}

// Directionally-weighted MHC kernel for R at G in R row, B column (or B at G in B row, R column)
fn mhc_rb_at_green_same_row(n: array<f32, NEIGHBORHOOD_SIZE>) -> f32 {
    let center = n[CENTER_IDX];
    let base_rb = 0.5 * (n[11] + n[13]);
    let grad_h = abs(n[11] - n[13]) + abs(2.0 * center - n[10] - n[14]);
    let grad_v = abs(n[7] - n[17]) + abs(2.0 * center - n[2] - n[22]);
    let w_h = 1.0 / (grad_h * grad_h + GRAD_EPSILON);
    let w_v = 1.0 / (grad_v * grad_v + GRAD_EPSILON);
    let hf_1d = 0.125 * (2.0 * center - n[10] - n[14]);
    let hf_diag = center - 0.25 * (n[6] + n[8] + n[16] + n[18]);
    let hf_rb = (w_h * hf_1d + w_v * hf_diag) / (w_h + w_v);
    let raw_rb = base_rb + hf_rb;
    let rb_min = min(min(n[11], n[13]), center);
    let rb_max = max(max(n[11], n[13]), center);
    return clamp(raw_rb, rb_min, rb_max);
}

// Directionally-weighted MHC kernel for R at G in B row, R column (or B at G in R row, B column)
fn mhc_rb_at_green_same_col(n: array<f32, NEIGHBORHOOD_SIZE>) -> f32 {
    let center = n[CENTER_IDX];
    let base_rb = 0.5 * (n[7] + n[17]);
    let grad_h = abs(n[11] - n[13]) + abs(2.0 * center - n[10] - n[14]);
    let grad_v = abs(n[7] - n[17]) + abs(2.0 * center - n[2] - n[22]);
    let w_h = 1.0 / (grad_h * grad_h + GRAD_EPSILON);
    let w_v = 1.0 / (grad_v * grad_v + GRAD_EPSILON);
    let hf_diag = center - 0.25 * (n[6] + n[8] + n[16] + n[18]);
    let hf_1d = 0.125 * (2.0 * center - n[2] - n[22]);
    let hf_rb = (w_h * hf_diag + w_v * hf_1d) / (w_h + w_v);
    let raw_rb = base_rb + hf_rb;
    let rb_min = min(min(n[7], n[17]), center);
    let rb_max = max(max(n[7], n[17]), center);
    return clamp(raw_rb, rb_min, rb_max);
}

// Directionally-consistent kernel for R at B location (or B at R location)
fn mhc_rb_at_opposite(n: array<f32, NEIGHBORHOOD_SIZE>, g_center: f32) -> f32 {
    let center = n[CENTER_IDX];
    let base_rb = 0.25 * (n[6] + n[8] + n[16] + n[18]);
    let hf_rb = 2.0 * g_center - 0.5 * (n[7] + n[11] + n[13] + n[17]);
    let raw_rb = base_rb + hf_rb;
    let rb_min = min(min(min(n[6], n[8]), min(n[16], n[18])), min(g_center, center));
    let rb_max = max(max(max(n[6], n[8]), max(n[16], n[18])), max(g_center, center));
    return clamp(raw_rb, rb_min, rb_max);
}

// 1. Defective Pixel Correction (DPC) on center pixel strictly across the 8 same-color
// (±2, 0), (0, ±2), and (±2, ±2) CFA neighbors so single-photosite hot/dead impulses are
// suppressed without eroding 1-pixel saturated red/blue speculars against opposite-color green.
fn apply_dpc_5x5(n: array<f32, NEIGHBORHOOD_SIZE>, dpc_thresh: f32) -> f32 {
    let center = n[CENTER_IDX];
    if (dpc_thresh <= 0.0) {
        return center;
    }
    let sc_n = array<f32, DPC_NEIGHBORS>(
        n[0], n[2], n[4], n[10], n[14], n[20], n[22], n[24],
    );
    var max_n = sc_n[0];
    var min_n = sc_n[0];
    for (var i = 1u; i < DPC_NEIGHBORS; i += 1u) {
        let v = sc_n[i];
        max_n = max(max_n, v);
        min_n = min(min_n, v);
    }
    if (center > max_n + dpc_thresh || center < min_n - dpc_thresh) {
        return clamp(center, min_n, max_n);
    }
    return center;
}

// 2. Green Imbalance Correction (GIC) in locally flat regions only.
// A genuine G1-vs-G2 imbalance has near-zero spatial variation within G1 itself
// (same_g_max - same_g_min) and within G2 itself (other_g_max - other_g_min).
fn apply_gic_5x5(n: array<f32, NEIGHBORHOOD_SIZE>, gic_thresh: f32, is_even_y: bool, is_even_x: bool) -> f32 {
    let center = n[CENTER_IDX];
    if (is_even_y != is_even_x) {
        let other_g_min = min(min(n[6], n[8]), min(n[16], n[18]));
        let other_g_max = max(max(n[6], n[8]), max(n[16], n[18]));
        let same_g_min = min(min(n[2], n[10]), min(n[14], n[22]));
        let same_g_max = max(max(n[2], n[10]), max(n[14], n[22]));
        let other_g_avg = (n[6] + n[8] + n[16] + n[18]) * GIC_NEIGHBOR_WEIGHT;
        let same_g_avg = (n[2] + n[10] + n[14] + n[22]) * GIC_NEIGHBOR_WEIGHT;
        let flat_limit = min(gic_thresh, GIC_MAX_FLAT_VARIATION);
        if ((other_g_max - other_g_min) < flat_limit
            && (same_g_max - same_g_min) < flat_limit
            && abs(center - same_g_avg) < flat_limit
            && abs(center - other_g_avg) < gic_thresh) {
            return mix(center, other_g_avg, GIC_BLEND_FACTOR);
        }
    }
    return center;
}

// 3. Highlight clipped-channel reconstruction: when a bright sky or specular highlight
// drives the strongest Bayer channel past DEMOSAIC_HIGHLIGHT_RECON_MAX_START while all
// three channels are in the highlight zone (> DEMOSAIC_HIGHLIGHT_RECON_MIN_START), smoothly
// reconstruct the lagging channels toward the unclipped peak to prevent pink/magenta casts.
fn reconstruct_clipped_highlights(c: vec3<f32>) -> vec3<f32> {
    let max_c = max(max(c.r, c.g), c.b);
    let min_c = min(min(c.r, c.g), c.b);
    if (max_c <= DEMOSAIC_HIGHLIGHT_RECON_MAX_START || min_c <= DEMOSAIC_HIGHLIGHT_RECON_MIN_START) {
        return c;
    }
    let t_max = clamp(
        (max_c - DEMOSAIC_HIGHLIGHT_RECON_MAX_START) / (1.0 - DEMOSAIC_HIGHLIGHT_RECON_MAX_START),
        0.0,
        1.0,
    );
    let t_min = clamp(
        (min_c - DEMOSAIC_HIGHLIGHT_RECON_MIN_START) / (1.0 - DEMOSAIC_HIGHLIGHT_RECON_MIN_START),
        0.0,
        1.0,
    );
    let blend = t_max * t_min;
    let smooth_blend = blend * blend * (3.0 - 2.0 * blend);
    return mix(c, vec3<f32>(max_c), smooth_blend);
}

@compute @workgroup_size(WG_WIDTH, WG_HEIGHT)
fn main(
    @builtin(global_invocation_id) global_id: vec3<u32>,
    @builtin(local_invocation_id) local_id: vec3<u32>,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
) {
    let dims = vec2<i32>(i32(pc.width), i32(pc.height));
    let group_origin = vec2<i32>(i32(workgroup_id.x * WG_WIDTH), i32(workgroup_id.y * WG_HEIGHT));
    let local_idx = local_id.y * WG_WIDTH + local_id.x;

    // Cooperatively load 20x12 tile (240 floats) across 128 threads (<2 loads per thread vs 25 per thread)
    for (var i: u32 = local_idx; i < TILE_ELEMENTS; i += WG_THREADS) {
        let ty = i / TILE_WIDTH;
        let tx = i % TILE_WIDTH;
        let load_coords = group_origin + vec2<i32>(i32(tx) - HALO_RADIUS, i32(ty) - HALO_RADIUS);
//!if SCENE_LINEAR
        shared_bayer[ty][tx] = scene_linear_bayer_load(load_coords, dims);
//!else
        shared_bayer[ty][tx] = clamped_bayer_load(load_coords, dims);
//!endif
    }
    workgroupBarrier();

    let coords = vec2<i32>(global_id.xy);
    if (coords.x >= dims.x || coords.y >= dims.y) {
        return;
    }

    let x = coords.x;
    let y = coords.y;
    let is_even_x = (x % 2) == 0;
    let is_even_y = (y % 2) == 0;

    let lx = i32(local_id.x) + HALO_RADIUS;
    let ly = i32(local_id.y) + HALO_RADIUS;

    // Load the 5×5 neighborhood from workgroup shared memory
    var n = load_neighborhood_shared(lx, ly);

    // 1. Defective Pixel Correction (DPC) across the 8 same-color ±2 CFA neighbors
    n[CENTER_IDX] = apply_dpc_5x5(n, pc_dpc_threshold());

    // 2. Green Imbalance Correction (GIC)
    n[CENTER_IDX] = apply_gic_5x5(n, pc_gic_threshold(), is_even_y, is_even_x);

    var color = vec3<f32>(0.0, 0.0, 0.0);

    if (is_even_y && is_even_x) {
        let r = n[CENTER_IDX];
        let g = mhc_green_at_rb(n);
        let b = mhc_rb_at_opposite(n, g);
        color = vec3<f32>(r, g, b);
    } else if (!is_even_y && !is_even_x) {
        let b = n[CENTER_IDX];
        let g = mhc_green_at_rb(n);
        let r = mhc_rb_at_opposite(n, g);
        color = vec3<f32>(r, g, b);
    } else if (is_even_y && !is_even_x) {
        let g = n[CENTER_IDX];
        let r = mhc_rb_at_green_same_row(n);
        let b = mhc_rb_at_green_same_col(n);
        color = vec3<f32>(r, g, b);
    } else {
        let g = n[CENTER_IDX];
        let b = mhc_rb_at_green_same_row(n);
        let r = mhc_rb_at_green_same_col(n);
        color = vec3<f32>(r, g, b);
    }

//!if !SCENE_LINEAR
    color = reconstruct_clipped_highlights(color);
    color = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
//!endif
    let pixel = RgbaPixel(color, OPAQUE_ALPHA);
//!if BUFFER_MODE
    output_pixels[u32(coords.y) * u32(pc.width) + u32(coords.x)] = pixel;
//!else
    textureStore(output_tex, coords, pixel);
//!endif
}
