/*! ---
name: demosaic
description: "Malvar-He-Cutler (2004) 5x5 gradient-corrected Bayer demosaicing with DPC, GIC, and workgroup shared memory tile"
params:
  - BUFFER_MODE = bool := false
test-matrix:
  - { BUFFER_MODE: false }
  - { BUFFER_MODE: true }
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
const MHC_SCALE: f32 = 0.125;
const MHC_OVERSHOOT_LIMIT: f32 = 0.04;
const GIC_NEIGHBOR_WEIGHT: f32 = 0.25;
const GIC_BLEND_FACTOR: f32 = 0.25;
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
    for (var dy: i32 = -HALO_RADIUS; dy <= HALO_RADIUS; dy++) {
        for (var dx: i32 = -HALO_RADIUS; dx <= HALO_RADIUS; dx++) {
            n[idx] = shared_bayer[ly + dy][lx + dx];
            idx++;
        }
    }
    return n;
}

// MHC kernel for G at R/B location (5×5)
fn mhc_green_at_rb(n: array<f32, NEIGHBORHOOD_SIZE>) -> f32 {
    let raw_g = (
        -n[2]
        + 2.0 * n[7]
        - n[10] + 2.0 * n[11] + 4.0 * n[CENTER_IDX] + 2.0 * n[13] - n[14]
        + 2.0 * n[17]
        - n[22]
    ) * MHC_SCALE;
    let g_min = min(min(n[7], n[11]), min(n[13], n[17])) - MHC_OVERSHOOT_LIMIT;
    let g_max = max(max(n[7], n[11]), max(n[13], n[17])) + MHC_OVERSHOOT_LIMIT;
    return clamp(raw_g, g_min, g_max);
}

// MHC kernel for R at G in R row, B column (or B at G in B row, R column)
fn mhc_rb_at_green_same_row(n: array<f32, NEIGHBORHOOD_SIZE>) -> f32 {
    let raw_rb = (
        0.5 * n[2]
        - n[6] - n[8]
        - n[10] + 4.0 * n[11] + 5.0 * n[CENTER_IDX] + 4.0 * n[13] - n[14]
        - n[16] - n[18]
        + 0.5 * n[22]
    ) * MHC_SCALE;
    let rb_min = min(n[11], n[13]) - MHC_OVERSHOOT_LIMIT;
    let rb_max = max(n[11], n[13]) + MHC_OVERSHOOT_LIMIT;
    return clamp(raw_rb, rb_min, rb_max);
}

// MHC kernel for R at G in B row, R column (or B at G in R row, B column)
fn mhc_rb_at_green_same_col(n: array<f32, NEIGHBORHOOD_SIZE>) -> f32 {
    let raw_rb = (
        -n[2]
        - n[6] + 4.0 * n[7] - n[8]
        + 0.5 * n[10] + 5.0 * n[CENTER_IDX] + 0.5 * n[14]
        - n[16] + 4.0 * n[17] - n[18]
        - n[22]
    ) * MHC_SCALE;
    let rb_min = min(n[7], n[17]) - MHC_OVERSHOOT_LIMIT;
    let rb_max = max(n[7], n[17]) + MHC_OVERSHOOT_LIMIT;
    return clamp(raw_rb, rb_min, rb_max);
}

// MHC kernel for R at B location (or B at R location)
fn mhc_rb_at_opposite(n: array<f32, NEIGHBORHOOD_SIZE>) -> f32 {
    let raw_rb = (
        -1.5 * n[2]
        + 2.0 * n[6] + 2.0 * n[8]
        - 1.5 * n[10] + 6.0 * n[CENTER_IDX] - 1.5 * n[14]
        + 2.0 * n[16] + 2.0 * n[18]
        - 1.5 * n[22]
    ) * MHC_SCALE;
    let rb_min = min(min(n[6], n[8]), min(n[16], n[18])) - MHC_OVERSHOOT_LIMIT;
    let rb_max = max(max(n[6], n[8]), max(n[16], n[18])) + MHC_OVERSHOOT_LIMIT;
    return clamp(raw_rb, rb_min, rb_max);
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
        shared_bayer[ty][tx] = clamped_bayer_load(load_coords, dims);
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

    // 1. Defective Pixel Correction (DPC) on center pixel
    let center = n[CENTER_IDX];
    var max_n = -1.0;
    var min_n = 2.0;
    let sc_n = array<f32, DPC_NEIGHBORS>(n[0], n[2], n[4], n[10], n[14], n[20], n[22], n[24]);
    for (var i = 0u; i < DPC_NEIGHBORS; i++) {
        let v = sc_n[i];
        max_n = max(max_n, v);
        min_n = min(min_n, v);
    }
    if (center > max_n + pc.dpc_threshold || center < min_n - pc.dpc_threshold) {
        n[CENTER_IDX] = clamp(center, min_n, max_n);
    }

    // 2. Green Imbalance Correction (GIC)
    if (is_even_y != is_even_x) {
        let other_g_avg = (n[6] + n[8] + n[16] + n[18]) * GIC_NEIGHBOR_WEIGHT;
        let same_g_avg = (n[2] + n[10] + n[14] + n[22]) * GIC_NEIGHBOR_WEIGHT;
        if (abs(same_g_avg - other_g_avg) < pc.gic_threshold) {
            n[CENTER_IDX] = mix(n[CENTER_IDX], other_g_avg, GIC_BLEND_FACTOR);
        }
    }

    var color = vec3<f32>(0.0, 0.0, 0.0);

    if (is_even_y && is_even_x) {
        let r = n[CENTER_IDX];
        let g = mhc_green_at_rb(n);
        let b = mhc_rb_at_opposite(n);
        color = vec3<f32>(r, g, b);
    } else if (!is_even_y && !is_even_x) {
        let b = n[CENTER_IDX];
        let g = mhc_green_at_rb(n);
        let r = mhc_rb_at_opposite(n);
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

    color = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    let pixel = RgbaPixel(color, OPAQUE_ALPHA);
//!if BUFFER_MODE
    output_pixels[u32(coords.y) * u32(pc.width) + u32(coords.x)] = pixel;
//!else
    textureStore(output_tex, coords, pixel);
//!endif
}
