@group(0) @binding(0) var<uniform> time: f32;
@group(0) @binding(1) var input_texture: texture_2d<f32>;
@group(0) @binding(2) var output_texture: texture_storage_2d<rgba8unorm, write>;

fn random(st: vec2<f32>) -> f32 {
    return fract(sin(dot(st.xy, vec2<f32>(12.9898, 78.233))) * 43758.5453123);
}

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let dims = textureDimensions(input_texture);
    let coords = vec2<i32>(global_id.xy);
    
    if (coords.x >= dims.x || coords.y >= dims.y) {
        return;
    }
    
    let color = textureLoad(input_texture, coords, 0);
    let noise = random(vec2<f32>(coords) + time);
    let grain_amount = 0.05;
    let final_color = color + vec4<f32>(noise * grain_amount);
    
    textureStore(output_texture, coords, final_color);
}
