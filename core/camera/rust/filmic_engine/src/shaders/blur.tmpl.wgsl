/*! ---
name: blur
description: "Separable 5-tap Gaussian blur for storage textures using symmetric FMA tap pairing"
--- */

const WG_SIZE: u32 = 16u;

@group(0) @binding(0) var input_texture: texture_2d<f32>;
@group(0) @binding(1) var output_texture: texture_storage_2d<rgba16float, write>;

fn read_pixel(c: vec2<i32>) -> vec4<f32> {
    let dims = vec2<i32>(textureDimensions(input_texture));
    return textureLoad(input_texture, clamp(c, vec2<i32>(0), dims - vec2<i32>(1)), 0);
}

//!include "./include/blur_common.tmpl.wgsl"

// Workgroup size: 16×16 = 256 threads.
// Square tiles maximize cache locality for the separable Gaussian blur.
@compute @workgroup_size(WG_SIZE, WG_SIZE)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let dims = textureDimensions(input_texture);

    if (global_id.x >= dims.x || global_id.y >= dims.y) {
        return;
    }

    let coords = vec2<i32>(global_id.xy);
    let direction = vec2<i32>(pc.direction_x, pc.direction_y);
    let color = apply_blur(coords, direction);

    textureStore(output_texture, coords, color);
}
