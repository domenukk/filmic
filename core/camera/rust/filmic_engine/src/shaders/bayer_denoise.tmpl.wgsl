/*! ---
name: bayer_denoise
description: "Same-phase 5x5 (9x9 span) ISO-adaptive Poisson-Gaussian bilateral Bayer denoiser with Green-gradient edge guide"
--- */

const WG_WIDTH: u32 = 16u;
const WG_HEIGHT: u32 = 8u;
const WG_THREADS: u32 = WG_WIDTH * WG_HEIGHT;
const HALO_RADIUS: i32 = 5;
const BAYER_SEARCH_RADIUS: i32 = 4;
const BAYER_PHASE_STEP: i32 = 2;
const TILE_WIDTH: u32 = 26u;
const TILE_HEIGHT: u32 = 18u;
const TILE_ELEMENTS: u32 = TILE_WIDTH * TILE_HEIGHT;

const INV_TWO_SIGMA_S_SQ: f32 = 0.083333336; // 1.0 / (2.0 * 6.0) over sensor grid units
const NOISE_FALLBACK_A_ISO100: f32 = 1.8e-4;
const NOISE_FALLBACK_B_ISO100: f32 = 2.5e-6;
const BAYER_DENOISE_K_BASE: f32 = 1.10;
const BAYER_DENOISE_K_SLOPE: f32 = 2.80;
const BAYER_USER_SIGMA_SCALE: f32 = 0.018;
const MIN_SIGMA_R_SQ: f32 = 1e-6;
const GREEN_GUIDE_WEIGHT: f32 = 1.65;
const MID_SAME_PHASE_WEIGHT: f32 = 0.50;
const WEIGHT_EPSILON: f32 = 1e-5;

@group(0) @binding(0) var<storage, read> input_pixels: array<f32>;
@group(0) @binding(1) var<storage, read_write> output_pixels: array<f32>;
@group(0) @binding(2) var<uniform> film_sim: FilmSimUniforms;

//!include "./include/push_constants.tmpl.wgsl"
//!include "./include/bayer_common.tmpl.wgsl"

// 16x8 workgroup + 5-pixel halo on each side = 26x18 = 468 floats so +-4 taps can read +-1 cardinal guides safely.
var<workgroup> shared_bayer: array<array<f32, TILE_WIDTH>, TILE_HEIGHT>;

fn cardinal_guide_mean(tx: i32, ty: i32) -> f32 {
    return 0.25 * (
        shared_bayer[ty][tx - 1]
        + shared_bayer[ty][tx + 1]
        + shared_bayer[ty - 1][tx]
        + shared_bayer[ty + 1][tx]
    );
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

    // Strictly same-phase (+-2, 0), (0, +-2), (+-2, +-2) defective-photosite impulse clamp + local mean
    var min_ring = shared_bayer[ly - BAYER_PHASE_STEP][lx - BAYER_PHASE_STEP];
    var max_ring = min_ring;
    var sum_ring = 0.0;
    for (var dy: i32 = -BAYER_PHASE_STEP; dy <= BAYER_PHASE_STEP; dy += BAYER_PHASE_STEP) {
        for (var dx: i32 = -BAYER_PHASE_STEP; dx <= BAYER_PHASE_STEP; dx += BAYER_PHASE_STEP) {
            if (dx == 0 && dy == 0) {
                continue;
            }
            let neighbor_val = shared_bayer[ly + dy][lx + dx];
            min_ring = min(min_ring, neighbor_val);
            max_ring = max(max_ring, neighbor_val);
            sum_ring += neighbor_val;
        }
    }
    let mean_ring = sum_ring * 0.125;

    let denoise_c = pc_denoise_chroma();
    let denoise_l = pc_denoise_luma();
    let dpc_thresh = max(pc_dpc_threshold() * (1.0 - 0.85 * denoise_c), 0.004);
    if (center_val > max_ring + dpc_thresh || center_val < min_ring - dpc_thresh) {
        center_val = clamp(center_val, min_ring, max_ring);
    }

    // Heteroscedastic Poisson-Gaussian sensor noise variance: sigma_r^2(y) = k^2 * (a * max(y, 0) + b)
    let iso_ratio = clamp(pc_iso_ratio(), 0.25, 1024.0);
    var noise_a = NOISE_FALLBACK_A_ISO100 * iso_ratio;
    var noise_b = NOISE_FALLBACK_B_ISO100 * iso_ratio * iso_ratio;
    if (film_sim.noise_a > 0.0 || film_sim.noise_b > 0.0) {
        noise_a = film_sim.noise_a;
        noise_b = film_sim.noise_b;
    }
    let eff_denoise = clamp(max(denoise_l, denoise_c * 0.80), 0.0, 1.0);
    let k = eff_denoise * (BAYER_DENOISE_K_BASE + BAYER_DENOISE_K_SLOPE * eff_denoise);
    let y_est = max(0.5 * (center_val + mean_ring), 0.0);
    let user_floor = eff_denoise * BAYER_USER_SIGMA_SCALE;
    let sigma_r_sq = max(k * k * (noise_a * y_est + noise_b) + user_floor * user_floor, MIN_SIGMA_R_SQ);
    let inv_two_sigma_r_sq = 1.0 / (2.0 * sigma_r_sq);

    // Same-phase cardinal neighbor average: equals local Green on R/B sites so R/B never bleed across luma edges,
    // and equals 0.5*(R+B) on G sites (zero cross-channel bias on flat colored patches!).
    let center_guide = cardinal_guide_mean(lx, ly);

    var sum_val = 0.0;
    var sum_weight = 0.0;

    for (var dy: i32 = -BAYER_SEARCH_RADIUS; dy <= BAYER_SEARCH_RADIUS; dy += BAYER_PHASE_STEP) {
        for (var dx: i32 = -BAYER_SEARCH_RADIUS; dx <= BAYER_SEARCH_RADIUS; dx += BAYER_PHASE_STEP) {
            var val = shared_bayer[ly + dy][lx + dx];
            if (dx == 0 && dy == 0) {
                val = center_val;
            }

            let target_guide = cardinal_guide_mean(lx + dx, ly + dy);
            let guide_diff = target_guide - center_guide;
            let diff = val - center_val;

            // Only include midpoint difference when (dx/2, dy/2) is ALSO even (same Bayer color channel!).
            var mid_sq = 0.0;
            if (((dx % 4) == 0) && ((dy % 4) == 0) && (dx != 0 || dy != 0)) {
                let mid_same = shared_bayer[ly + (dy / 2)][lx + (dx / 2)];
                let mid_diff = mid_same - center_val;
                mid_sq = MID_SAME_PHASE_WEIGHT * mid_diff * mid_diff;
            }

            let dist_sq = f32(dx * dx + dy * dy);
            let range_sq = diff * diff + GREEN_GUIDE_WEIGHT * guide_diff * guide_diff + mid_sq;
            let w = exp(-dist_sq * INV_TWO_SIGMA_S_SQ - range_sq * inv_two_sigma_r_sq);

            sum_val += val * w;
            sum_weight += w;
        }
    }

    let out_idx = u32(coords.y) * u32(dims.x) + u32(coords.x);
    let denoised_val = sum_val / max(sum_weight, WEIGHT_EPSILON);
    let black_lvl = pc_black_level();
    let divisor = max(1.0 - black_lvl, 1e-5);
    output_pixels[out_idx] = denoised_val * divisor + black_lvl;
}
