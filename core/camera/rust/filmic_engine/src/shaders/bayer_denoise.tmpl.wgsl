/*! ---
name: bayer_denoise
description: "Same-phase 5x5 (9x9 span) bilateral Bayer denoiser with hot/dead impulse clamping and cooperative workgroup shared memory tile"
--- */

const WG_WIDTH: u32 = 16u;
const WG_HEIGHT: u32 = 8u;
const WG_THREADS: u32 = WG_WIDTH * WG_HEIGHT;
const HALO_RADIUS: i32 = 4;
const BAYER_PHASE_STEP: i32 = 2;
const TILE_WIDTH: u32 = 24u;
const TILE_HEIGHT: u32 = 16u;
const TILE_ELEMENTS: u32 = TILE_WIDTH * TILE_HEIGHT;
const INV_TWO_SIGMA_S_SQ: f32 = 0.125; // 1.0 / (2.0 * 2.0 * 2.0)
const MIN_SIGMA_R: f32 = 0.01;
const WEIGHT_EPSILON: f32 = 1e-5;
const DPC_RING_NEIGHBORS: u32 = 8u;

@group(0) @binding(0) var<storage, read> input_pixels: array<f32>;
@group(0) @binding(1) var<storage, read_write> output_pixels: array<f32>;

//!include "./include/push_constants.tmpl.wgsl"
//!include "./include/bayer_common.tmpl.wgsl"

// 16x8 workgroup + 4-pixel halo on each side = 24x16 = 384 floats in workgroup shared memory.
var<workgroup> shared_bayer: array<array<f32, TILE_WIDTH>, TILE_HEIGHT>;

@compute @workgroup_size(WG_WIDTH, WG_HEIGHT)
fn main(
    @builtin(global_invocation_id) global_id: vec3<u32>,
    @builtin(local_invocation_id) local_id: vec3<u32>,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
) {
    let dims = vec2<i32>(i32(pc.width), i32(pc.height));
    let group_origin = vec2<i32>(i32(workgroup_id.x * WG_WIDTH), i32(workgroup_id.y * WG_HEIGHT));
    let local_idx = local_id.y * WG_WIDTH + local_id.x;

    // Cooperatively load 24x16 tile (384 floats) across 128 threads (3 loads per thread)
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

    let lx = i32(local_id.x) + HALO_RADIUS;
    let ly = i32(local_id.y) + HALO_RADIUS;
    var center_val = shared_bayer[ly][lx];

    // Pre-bilateral defective pixel impulse clamp across the 8 immediate same-phase (±2, ±2)
    // Bayer neighbors so a hot/dead sensor sample does not drive bilateral range weights to zero.
    let ring = array<f32, DPC_RING_NEIGHBORS>(
        shared_bayer[ly - BAYER_PHASE_STEP][lx - BAYER_PHASE_STEP],
        shared_bayer[ly - BAYER_PHASE_STEP][lx],
        shared_bayer[ly - BAYER_PHASE_STEP][lx + BAYER_PHASE_STEP],
        shared_bayer[ly][lx - BAYER_PHASE_STEP],
        shared_bayer[ly][lx + BAYER_PHASE_STEP],
        shared_bayer[ly + BAYER_PHASE_STEP][lx - BAYER_PHASE_STEP],
        shared_bayer[ly + BAYER_PHASE_STEP][lx],
        shared_bayer[ly + BAYER_PHASE_STEP][lx + BAYER_PHASE_STEP],
    );
    var min_ring = ring[0];
    var max_ring = ring[0];
    for (var i = 1u; i < DPC_RING_NEIGHBORS; i++) {
        min_ring = min(min_ring, ring[i]);
        max_ring = max(max_ring, ring[i]);
    }
    if (center_val > max_ring + pc.dpc_threshold || center_val < min_ring - pc.dpc_threshold) {
        center_val = clamp(center_val, min_ring, max_ring);
    }

    // Precompute reciprocal range variance outside the 5x5 loop
    let sigma_r = max(pc.denoise_luma, MIN_SIGMA_R);
    let inv_two_sigma_r_sq = 1.0 / (2.0 * sigma_r * sigma_r);

    var sum_val = 0.0;
    var sum_weight = 0.0;

    // 5x5 neighborhood of the SAME Bayer color channel (step 2 spans a 9x9 sensor window)
    for (var dy: i32 = -HALO_RADIUS; dy <= HALO_RADIUS; dy += BAYER_PHASE_STEP) {
        for (var dx: i32 = -HALO_RADIUS; dx <= HALO_RADIUS; dx += BAYER_PHASE_STEP) {
            var val = shared_bayer[ly + dy][lx + dx];
            if (dx == 0 && dy == 0) {
                val = center_val;
            }

            let dist_sq = f32(dx * dx + dy * dy);
            let diff = val - center_val;
            let w = exp(-dist_sq * INV_TWO_SIGMA_S_SQ - (diff * diff) * inv_two_sigma_r_sq);

            sum_val += val * w;
            sum_weight += w;
        }
    }

    let out_idx = u32(coords.y) * u32(dims.x) + u32(coords.x);
    let denoised_val = sum_val / max(sum_weight, WEIGHT_EPSILON);
    let divisor = max(1.0 - pc.black_level, 1e-5);
    output_pixels[out_idx] = denoised_val * divisor + pc.black_level;
}
