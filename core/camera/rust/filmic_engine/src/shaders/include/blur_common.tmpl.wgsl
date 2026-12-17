/*! ---
name: blur_common
description: "Shared resolution-independent separable Gaussian blur push constants and workgroup-tiled 1D strip bilinear kernel"
--- */

struct PushConstants {
    width: f32,
    height: f32,
    direction_x: i32,
    direction_y: i32,
    spatial_scale: f32,
    pad0: f32,
    pad1: f32,
    pad2: f32,
}

var<push_constant> pc: PushConstants;

const BLUR_MIN_SCALE: f32 = 0.5;
const BLUR_MAX_SCALE: f32 = 16.0;
const BLUR_SHARED_MAX_SCALE: f32 = 2.0;
const BLUR_SHARED_APRON: i32 = 10;
const BLUR_SHARED_LINE_LEN: u32 = 36u;

// 7-tap separable Gaussian weights (0, +-1.0s, +-2.2s, +-3.8s) summing to 1.000000.
const K_W0: f32 = 0.282095;
const K_W1: f32 = 0.221841;
const K_W2: f32 = 0.104618;
const K_W3: f32 = 0.0324935;

const TAP_STEP_1: f32 = 1.0;
const TAP_STEP_2: f32 = 2.2;
const TAP_STEP_3: f32 = 3.8;

var<workgroup> shared_blur_strip: array<array<vec4<f32>, BLUR_SHARED_LINE_LEN>, WG_SIZE>;

fn resolved_blur_scale() -> f32 {
    var scale = pc.spatial_scale;
    if (scale <= 0.0) {
        scale = max(pc.width, pc.height) / 1080.0;
    }
    return clamp(scale, BLUR_MIN_SCALE, BLUR_MAX_SCALE);
}

fn can_use_shared_blur_strip(s: f32, direction: vec2<i32>) -> bool {
    let axis_aligned = (direction.x != 0 && direction.y == 0) || (direction.x == 0 && direction.y != 0);
    return axis_aligned && s <= BLUR_SHARED_MAX_SCALE;
}

fn populate_shared_blur_strip(workgroup_id: vec3<u32>, local_id: vec3<u32>, direction: vec2<i32>) {
    if (direction.x != 0) {
        let line = local_id.y;
        let row_y = i32(workgroup_id.y * WG_SIZE + local_id.y);
        let origin_x = i32(workgroup_id.x * WG_SIZE) - BLUR_SHARED_APRON;
        for (var slot: u32 = local_id.x; slot < BLUR_SHARED_LINE_LEN; slot += WG_SIZE) {
            shared_blur_strip[line][slot] = read_pixel(vec2<i32>(origin_x + i32(slot), row_y));
        }
    } else {
        let line = local_id.x;
        let col_x = i32(workgroup_id.x * WG_SIZE + local_id.x);
        let origin_y = i32(workgroup_id.y * WG_SIZE) - BLUR_SHARED_APRON;
        for (var slot: u32 = local_id.y; slot < BLUR_SHARED_LINE_LEN; slot += WG_SIZE) {
            shared_blur_strip[line][slot] = read_pixel(vec2<i32>(col_x, origin_y + i32(slot)));
        }
    }
}

fn sample_axis_linear(coords: vec2<i32>, dir: vec2<i32>, dist: f32) -> vec4<f32> {
    let base_step = i32(floor(dist));
    let frac = dist - floor(dist);
    let c0 = read_pixel(coords + dir * base_step);
    if (frac <= 1e-5) {
        return c0;
    }
    let c1 = read_pixel(coords + dir * (base_step + 1));
    return mix(c0, c1, frac);
}

fn sample_shared_strip_linear(line: u32, center_slot: i32, axis_sign: i32, dist: f32) -> vec4<f32> {
    let signed_dist = dist * f32(axis_sign);
    let base_step = i32(floor(signed_dist));
    let frac = signed_dist - floor(signed_dist);
    let idx0 = u32(clamp(center_slot + base_step, 0, i32(BLUR_SHARED_LINE_LEN) - 1));
    let c0 = shared_blur_strip[line][idx0];
    if (frac <= 1e-5) {
        return c0;
    }
    let idx1 = u32(clamp(center_slot + base_step + 1, 0, i32(BLUR_SHARED_LINE_LEN) - 1));
    return mix(c0, shared_blur_strip[line][idx1], frac);
}

fn apply_blur_tiled(coords: vec2<i32>, local_id: vec3<u32>, direction: vec2<i32>, s: f32, use_shared: bool) -> vec4<f32> {
    let d1 = TAP_STEP_1 * s;
    let d2 = TAP_STEP_2 * s;
    let d3 = TAP_STEP_3 * s;

    if (use_shared) {
        var line = local_id.y;
        var center_slot = i32(local_id.x) + BLUR_SHARED_APRON;
        var axis_sign = direction.x;
        if (direction.x == 0) {
            line = local_id.x;
            center_slot = i32(local_id.y) + BLUR_SHARED_APRON;
            axis_sign = direction.y;
        }
        let center = shared_blur_strip[line][u32(center_slot)] * K_W0;
        let t1 = (sample_shared_strip_linear(line, center_slot, axis_sign, d1)
            + sample_shared_strip_linear(line, center_slot, axis_sign, -d1)) * K_W1;
        let t2 = (sample_shared_strip_linear(line, center_slot, axis_sign, d2)
            + sample_shared_strip_linear(line, center_slot, axis_sign, -d2)) * K_W2;
        let t3 = (sample_shared_strip_linear(line, center_slot, axis_sign, d3)
            + sample_shared_strip_linear(line, center_slot, axis_sign, -d3)) * K_W3;
        return center + t1 + t2 + t3;
    }

    let center = read_pixel(coords) * K_W0;
    let t1 = (sample_axis_linear(coords, direction, d1) + sample_axis_linear(coords, direction, -d1)) * K_W1;
    let t2 = (sample_axis_linear(coords, direction, d2) + sample_axis_linear(coords, direction, -d2)) * K_W2;
    let t3 = (sample_axis_linear(coords, direction, d3) + sample_axis_linear(coords, direction, -d3)) * K_W3;
    return center + t1 + t2 + t3;
}
