@group(0) @binding(0) var input_texture: texture_2d<f32>;
@group(0) @binding(1) var output_texture: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(2) var<uniform> direction: vec2<i32>; // (1, 0) for horizontal, (0, 1) for vertical

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let dims = textureDimensions(input_texture);
    let coords = vec2<i32>(global_id.xy);
    
    if (coords.x >= dims.x || coords.y >= dims.y) {
        return;
    }
    
    var kernel = array<f32, 5>(0.06136, 0.24477, 0.38774, 0.24477, 0.06136);
    
    var color = vec4<f32>(0.0);
    
    for (var i: i32 = -2; i <= 2; i = i + 1) {
        let offset = direction * i;
        let sample_coords = coords + offset;
        // Clamp to edge
        let clamped_coords = clamp(sample_coords, vec2<i32>(0), dims - vec2<i32>(1));
        color = color + textureLoad(input_texture, clamped_coords, 0) * kernel[i + 2];
    }
    
    textureStore(output_texture, coords, color);
}
