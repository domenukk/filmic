/*! ---
name: blur_common
description: "Shared separable 5-tap Gaussian blur push constants, weights, and symmetric FMA kernel"
--- */

struct PushConstants {
    width: f32,
    height: f32,
    direction_x: i32,
    direction_y: i32,
}

var<push_constant> pc: PushConstants;

const K_OUTER: f32 = 0.06136;
const K_INNER: f32 = 0.24477;
const K_CENTER: f32 = 0.38774;

fn apply_blur(coords: vec2<i32>, direction: vec2<i32>) -> vec4<f32> {
    let d2 = direction * 2;
    let outer = (read_pixel(coords - d2) + read_pixel(coords + d2)) * K_OUTER;
    let inner = (read_pixel(coords - direction) + read_pixel(coords + direction)) * K_INNER;
    let center = read_pixel(coords) * K_CENTER;
    return outer + inner + center;
}
