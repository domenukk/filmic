/*! ---
name: blur_buffer
description: "Separable 7-tap Gaussian blur for float4 storage buffers using workgroup-tiled 1D strip shared memory"
--- */

alias RgbaPixel = vec4<f32>;
alias PackedHalfRgba = vec2<u32>;

const WG_SIZE: u32 = 16u;
const FP16_MAX_FINITE: f32 = 65504.0;
const PACKED_INPUT_FLAG_THRESH: f32 = 0.5;

@group(0) @binding(0) var<storage, read> input_pixels: array<PackedHalfRgba>;
@group(0) @binding(1) var<storage, read_write> output_pixels: array<PackedHalfRgba>;

fn pixel_index(c: vec2<i32>) -> u32 {
    return u32(c.y) * u32(pc.width) + u32(c.x);
}

fn pack_half_rgba(color: vec4<f32>) -> PackedHalfRgba {
    let clamped = clamp(color, vec4<f32>(-FP16_MAX_FINITE), vec4<f32>(FP16_MAX_FINITE));
    return vec2<u32>(pack2x16float(clamped.xy), pack2x16float(clamped.zw));
}

fn unpack_half_rgba(packed: PackedHalfRgba) -> vec4<f32> {
    return vec4<f32>(unpack2x16float(packed.x), unpack2x16float(packed.y));
}

fn get_pixel_color(c: vec2<i32>) -> RgbaPixel {
    let idx = pixel_index(c);
    if (pc.pad0 >= PACKED_INPUT_FLAG_THRESH) {
        return unpack_half_rgba(input_pixels[idx]);
    }
    let base = idx * 2u;
    let lo = input_pixels[base];
    let hi = input_pixels[base + 1u];
    return vec4<f32>(
        bitcast<f32>(lo.x),
        bitcast<f32>(lo.y),
        bitcast<f32>(hi.x),
        bitcast<f32>(hi.y)
    );
}

fn read_pixel(c: vec2<i32>) -> RgbaPixel {
    let dims = vec2<i32>(i32(pc.width), i32(pc.height));
    return get_pixel_color(clamp(c, vec2<i32>(0), dims - vec2<i32>(1)));
}

fn set_pixel_color(c: vec2<i32>, color: RgbaPixel) {
    output_pixels[pixel_index(c)] = pack_half_rgba(color);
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

    let coords = vec2<i32>(global_id.xy);
    let dims = vec2<i32>(i32(pc.width), i32(pc.height));
    if (coords.x >= dims.x || coords.y >= dims.y) {
        return;
    }

    let color = apply_blur_tiled(coords, local_id, direction, s, use_shared);
    set_pixel_color(coords, color);
}
