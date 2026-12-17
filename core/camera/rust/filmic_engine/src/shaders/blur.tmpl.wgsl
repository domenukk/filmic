/*! ---
name: blur
description: "Separable 7-tap Gaussian blur for storage textures using workgroup-tiled 1D strip shared memory with optional half-resolution box downsample"
--- */

const WG_SIZE: u32 = 16u;

@group(0) @binding(0) var input_texture: texture_2d<f32>;
@group(0) @binding(1) var output_texture: texture_storage_2d<rgba16float, write>;

fn read_pixel(c: vec2<i32>) -> vec4<f32> {
    let in_dims = vec2<i32>(textureDimensions(input_texture));
    let out_dims = vec2<i32>(textureDimensions(output_texture));
    let max_in = max(in_dims - vec2<i32>(1), vec2<i32>(0));
    if (out_dims.x < in_dims.x || out_dims.y < in_dims.y) {
        let sx = (c.x * in_dims.x) / max(out_dims.x, 1);
        let sy = (c.y * in_dims.y) / max(out_dims.y, 1);
        let p00 = textureLoad(input_texture, clamp(vec2<i32>(sx, sy), vec2<i32>(0), max_in), 0);
        let p10 = textureLoad(input_texture, clamp(vec2<i32>(sx + 1, sy), vec2<i32>(0), max_in), 0);
        let p01 = textureLoad(input_texture, clamp(vec2<i32>(sx, sy + 1), vec2<i32>(0), max_in), 0);
        let p11 = textureLoad(input_texture, clamp(vec2<i32>(sx + 1, sy + 1), vec2<i32>(0), max_in), 0);
        return 0.25 * (p00 + p10 + p01 + p11);
    }
    return textureLoad(input_texture, clamp(c, vec2<i32>(0), max_in), 0);
}

//!include "./include/blur_common.tmpl.wgsl"

@compute @workgroup_size(WG_SIZE, WG_SIZE)
fn main(
    @builtin(global_invocation_id) global_id: vec3<u32>,
    @builtin(local_invocation_id) local_id: vec3<u32>,
    @builtin(workgroup_id) workgroup_id: vec3<u32>
) {
    let direction = vec2<i32>(pc.direction_x, pc.direction_y);
    let s = resolved_blur_scale();
    let use_shared = can_use_shared_blur_strip(s, direction);
    if (use_shared) {
        populate_shared_blur_strip(workgroup_id, local_id, direction);
        workgroupBarrier();
    }

    let dims = textureDimensions(output_texture);
    if (global_id.x >= dims.x || global_id.y >= dims.y) {
        return;
    }

    let coords = vec2<i32>(global_id.xy);
    let color = apply_blur_tiled(coords, local_id, direction, s, use_shared);
    textureStore(output_texture, coords, color);
}
