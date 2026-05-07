@group(0) @binding(__BINDING_INPUT__) var<storage, read> input_pixels: array<f32>;
@group(0) @binding(__BINDING_OUTPUT__) var<storage, read_write> output_pixels: array<f32>;

struct PushConstants {
    width: f32,
    height: f32,
    direction_x: i32,
    direction_y: i32,
};
var<push_constant> pc: PushConstants;

const k0: f32 = 0.06136;
const k1: f32 = 0.24477;
const k2: f32 = 0.38774;
const k3: f32 = 0.24477;
const k4: f32 = 0.06136;

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let coords = vec2<i32>(global_id.xy);
    let dims = vec2<i32>(i32(pc.width), i32(pc.height));
    
    if (coords.x >= dims.x || coords.y >= dims.y) {
        return;
    }
    

    
    var color = vec4<f32>(0.0);
    let direction = vec2<i32>(pc.direction_x, pc.direction_y);
    
    color = color + get_pixel_color(clamp(coords + direction * -2, vec2<i32>(0), dims - vec2<i32>(1))) * k0;
    color = color + get_pixel_color(clamp(coords + direction * -1, vec2<i32>(0), dims - vec2<i32>(1))) * k1;
    color = color + get_pixel_color(clamp(coords + direction * 0, vec2<i32>(0), dims - vec2<i32>(1))) * k2;
    color = color + get_pixel_color(clamp(coords + direction * 1, vec2<i32>(0), dims - vec2<i32>(1))) * k3;
    color = color + get_pixel_color(clamp(coords + direction * 2, vec2<i32>(0), dims - vec2<i32>(1))) * k4;
    
    set_pixel_color(coords, color);
}

fn get_pixel_color(c: vec2<i32>) -> vec4<f32> {
    let index = (u32(c.y) * u32(pc.width) + u32(c.x)) * 4u;
    return vec4<f32>(input_pixels[index], input_pixels[index + 1u], input_pixels[index + 2u], input_pixels[index + 3u]);
}

fn set_pixel_color(c: vec2<i32>, color: vec4<f32>) {
    let index = (u32(c.y) * u32(pc.width) + u32(c.x)) * 4u;
    output_pixels[index] = color.r;
    output_pixels[index + 1u] = color.g;
    output_pixels[index + 2u] = color.b;
    output_pixels[index + 3u] = color.a;
}
