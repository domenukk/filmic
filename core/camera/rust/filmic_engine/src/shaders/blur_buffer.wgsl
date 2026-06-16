@group(0) @binding(__BINDING_INPUT__) var<storage, read> input_pixels: array<f32>;
@group(0) @binding(__BINDING_OUTPUT__) var<storage, read_write> output_pixels: array<f32>;

struct PushConstants {
    width: f32,
    height: f32,
    direction_x: i32,
    direction_y: i32,
};
var<push_constant> pc: PushConstants;

fn get_pixel_color(c: vec2<i32>) -> vec4<f32> {
    let index = (u32(c.y) * u32(pc.width) + u32(c.x)) * 4u;
    return vec4<f32>(input_pixels[index], input_pixels[index + 1u], input_pixels[index + 2u], input_pixels[index + 3u]);
}

fn read_pixel(c: vec2<i32>) -> vec4<f32> {
    let dims = vec2<i32>(i32(pc.width), i32(pc.height));
    return get_pixel_color(clamp(c, vec2<i32>(0), dims - vec2<i32>(1)));
}

fn set_pixel_color(c: vec2<i32>, color: vec4<f32>) {
    let index = (u32(c.y) * u32(pc.width) + u32(c.x)) * 4u;
    output_pixels[index] = color.r;
    output_pixels[index + 1u] = color.g;
    output_pixels[index + 2u] = color.b;
    output_pixels[index + 3u] = color.a;
}

// #include "blur_common.wgsl"

// Workgroup size: 16×16 = 256 threads.
// Square tiles maximize cache locality for the separable Gaussian blur.
// 256 threads fits mobile GPU wavefront sizes (Adreno: 64, Mali: 16).
@compute @workgroup_size(16, 16)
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
