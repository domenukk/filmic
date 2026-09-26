/*! ---
name: isolated_color_test
description: "Parameterized isolated color-science unit test compute kernel (0 = sRGB-to-linear, 1 = halation blending, 2 = HSL saturation shift)"
params:
  - MODE = u32
test-matrix:
  - { MODE: 0 }
  - { MODE: 1 }
  - { MODE: 2 }
--- */

@group(0) @binding(0) var<storage, read_write> data: array<f32>;

//!if MODE == 0
const SRGB_LINEAR_THRESHOLD: f32 = 0.04045;
const SRGB_LINEAR_DIVISOR: f32 = 12.92;
const SRGB_OFFSET: f32 = 0.055;
const SRGB_SCALE: f32 = 1.055;
const SRGB_GAMMA: f32 = 2.4;
const NUM_TEST_ELEMENTS: u32 = 4u;

fn srgb_to_linear(c: f32) -> f32 {
    if (c <= SRGB_LINEAR_THRESHOLD) {
        return c / SRGB_LINEAR_DIVISOR;
    } else {
        return pow((c + SRGB_OFFSET) / SRGB_SCALE, SRGB_GAMMA);
    }
}
//!endif

//!if MODE == 1
const HALATION_LUMA_THRESHOLD: f32 = 0.6;
const HALATION_BLOOM_SCALE: f32 = 0.7;
const HALATION_GREEN_RATIO: f32 = 0.25;
const TEST_BLURRED_LUMA: f32 = 0.9;
const TEST_HALATION_AMOUNT: f32 = 1.0;

fn apply_halation(color: vec3<f32>, blurred_luma: f32, amount: f32) -> vec3<f32> {
    if (amount <= 0.0) {
        return color;
    }
    if (blurred_luma > HALATION_LUMA_THRESHOLD) {
        let bloom = (blurred_luma - HALATION_LUMA_THRESHOLD) * amount * HALATION_BLOOM_SCALE;
        return vec3<f32>(color.r + bloom, color.g + bloom * HALATION_GREEN_RATIO, color.b);
    }
    return color;
}
//!endif

//!if MODE == 2
const LUMINANCE_COEFF: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);
const TEST_SATURATION: f32 = 2.0;

fn apply_saturation(color: vec3<f32>, saturation: f32) -> vec3<f32> {
    let luma = dot(color, LUMINANCE_COEFF);
    return vec3<f32>(luma) + (color - vec3<f32>(luma)) * saturation;
}
//!endif

@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
//!if MODE == 0
    let idx = global_id.x;
    if (idx >= NUM_TEST_ELEMENTS) { return; }
    data[idx] = srgb_to_linear(data[idx]);
//!endif
//!if MODE == 1
    if (global_id.x > 0u) { return; }
    let c = vec3<f32>(data[0], data[1], data[2]);
    let halation = apply_halation(c, TEST_BLURRED_LUMA, TEST_HALATION_AMOUNT);
    data[0] = halation.r;
    data[1] = halation.g;
    data[2] = halation.b;
//!endif
//!if MODE == 2
    if (global_id.x > 0u) { return; }
    let c = vec3<f32>(data[0], data[1], data[2]);
    let sat = apply_saturation(c, TEST_SATURATION);
    data[0] = sat.r;
    data[1] = sat.g;
    data[2] = sat.b;
//!endif
}
