@group(0) @binding(__BINDING_INPUT__) var input_texture: texture_2d<f32>;
@group(0) @binding(__BINDING_LUT_TEX__) var lut_texture: texture_3d<f32>;
@group(0) @binding(__BINDING_OUTPUT__) var output_texture: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(__BINDING_LUT_SAMP__) var lut_sampler: sampler;

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let dims = textureDimensions(input_texture);
    let coords = vec2<i32>(global_id.xy);
    
    if (coords.x >= dims.x || coords.y >= dims.y) {
        return;
    }
    
    let color = textureLoad(input_texture, coords, 0);
    
    // Hardcoded Forward Matrix (Identity for now)
    let forward_matrix = mat3x3<f32>(
        vec3<f32>(1.0, 0.0, 0.0),
        vec3<f32>(0.0, 1.0, 0.0),
        vec3<f32>(0.0, 0.0, 1.0)
    );
    
    let linear_color = forward_matrix * color.rgb;
    
    let lut_coords = linear_color;
    let lut_color = textureSampleLevel(lut_texture, lut_sampler, lut_coords, 0.0);
    
    textureStore(output_texture, coords, vec4<f32>(lut_color.rgb, color.a));
}
