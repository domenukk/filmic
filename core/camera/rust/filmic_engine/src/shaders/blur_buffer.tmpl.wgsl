/*! ---
name: blur_buffer
description: "Separable 5-tap Gaussian blur for float4 storage buffers using symmetric FMA tap pairing"
--- */

alias RgbaPixel = vec4<f32>;

const WG_SIZE: u32 = 16u;

@group(0) @binding(0) var<storage, read> input_pixels: array<RgbaPixel>;
@group(0) @binding(1) var<storage, read_write> output_pixels: array<RgbaPixel>;

fn pixel_index(c: vec2<i32>) -> u32 {
    return u32(c.y) * u32(pc.width) + u32(c.x);
}

fn get_pixel_color(c: vec2<i32>) -> RgbaPixel {
    return input_pixels[pixel_index(c)];
}

fn read_pixel(c: vec2<i32>) -> RgbaPixel {
    let dims = vec2<i32>(i32(pc.width), i32(pc.height));
    return get_pixel_color(clamp(c, vec2<i32>(0), dims - vec2<i32>(1)));
}

fn set_pixel_color(c: vec2<i32>, color: RgbaPixel) {
    output_pixels[pixel_index(c)] = color;
}

//!include "./include/blur_common.tmpl.wgsl"

@compute @workgroup_size(WG_SIZE, WG_SIZE)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let coords = vec2<i32>(global_id.xy);
    let dims = vec2<i32>(i32(pc.width), i32(pc.height));

    if (coords.x >= dims.x || coords.y >= dims.y) {
        return;
    }

    let direction = vec2<i32>(pc.direction_x, pc.direction_y);
    let color = apply_blur(coords, direction);

    set_pixel_color(coords, color);
}
