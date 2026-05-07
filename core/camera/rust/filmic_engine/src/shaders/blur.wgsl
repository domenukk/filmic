@group(0) @binding(__BINDING_INPUT__) var input_texture: texture_2d<f32>;
@group(0) @binding(__BINDING_OUTPUT__) var output_texture: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(__BINDING_DIRECTION__) var<uniform> direction: vec2<i32>;

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let k0: f32 = 0.06136;
    let k1: f32 = 0.24477;
    let k2: f32 = 0.38774;
    let k3: f32 = 0.24477;
    let k4: f32 = 0.06136;

    let dims = textureDimensions(input_texture);
    let coords = vec2<i32>(global_id.xy);
    
    if (coords.x >= dims.x || coords.y >= dims.y) {
        return;
    }
    

    
    var color = vec4<f32>(0.0);
    let dims_i = vec2<i32>(dims);
    
    color = color + textureLoad(input_texture, clamp(coords + direction * -2, vec2<i32>(0), dims_i - vec2<i32>(1)), 0) * k0;
    color = color + textureLoad(input_texture, clamp(coords + direction * -1, vec2<i32>(0), dims_i - vec2<i32>(1)), 0) * k1;
    color = color + textureLoad(input_texture, clamp(coords + direction * 0, vec2<i32>(0), dims_i - vec2<i32>(1)), 0) * k2;
    color = color + textureLoad(input_texture, clamp(coords + direction * 1, vec2<i32>(0), dims_i - vec2<i32>(1)), 0) * k3;
    color = color + textureLoad(input_texture, clamp(coords + direction * 2, vec2<i32>(0), dims_i - vec2<i32>(1)), 0) * k4;
    
    textureStore(output_texture, coords, color);
}
