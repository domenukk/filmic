@group(0) @binding(__BINDING_INPUT__) var input_texture: texture_2d<f32>;
@group(0) @binding(__BINDING_OUTPUT__) var output_texture: texture_storage_2d<rgba16float, write>;

struct PushConstants {
    width: f32,
    height: f32,
    direction_x: i32,
    direction_y: i32,
};
var<push_constant> pc: PushConstants;

fn read_pixel(c: vec2<i32>) -> vec4<f32> {
    let dims = vec2<i32>(textureDimensions(input_texture));
    return textureLoad(input_texture, clamp(c, vec2<i32>(0), dims - vec2<i32>(1)), 0);
}

// #include "blur_common.wgsl"

// Workgroup size: 16×16 = 256 threads.
// Square tiles maximize cache locality for the separable Gaussian blur.
// 256 threads fits mobile GPU wavefront sizes (Adreno: 64, Mali: 16).
@compute @workgroup_size(16, 16)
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
