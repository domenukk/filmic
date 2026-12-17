/*! ---
name: passthrough
description: "Linear RGB float buffer to rgba16float storage texture passthrough"
params:
  - BUFFER_MODE = bool := false
test-matrix:
  - { BUFFER_MODE: false }
  - { BUFFER_MODE: true }
--- */

alias RgbaPixel = vec4<f32>;

const WG_SIZE: u32 = 16u;
const OPAQUE_ALPHA: f32 = 1.0;

@group(0) @binding(0) var<storage, read> input_pixels: array<RgbaPixel>;
//!if BUFFER_MODE
@group(0) @binding(1) var<storage, read_write> output_pixels: array<RgbaPixel>;
//!else
@group(0) @binding(1) var output_tex: texture_storage_2d<rgba16float, write>;
//!endif

//!include "./include/push_constants.tmpl.wgsl"

@compute @workgroup_size(WG_SIZE, WG_SIZE)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let dims = vec2<i32>(i32(pc.width), i32(pc.height));
    let coords = vec2<i32>(global_id.xy);

    if (coords.x >= dims.x || coords.y >= dims.y) {
        return;
    }

    let index = u32(coords.y) * u32(pc.width) + u32(coords.x);
    let pixel = RgbaPixel(input_pixels[index].rgb, OPAQUE_ALPHA);

//!if BUFFER_MODE
    output_pixels[index] = pixel;
//!else
    textureStore(output_tex, coords, pixel);
//!endif
}
