@group(0) @binding(0) var input_texture: texture_2d<f32>;
@group(0) @binding(1) var output_texture: texture_storage_2d<rgba8unorm, write>;

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let dims = textureDimensions(input_texture);
    let coords = vec2<i32>(global_id.xy);
    
    if (coords.x >= dims.x || coords.y >= dims.y) {
        return;
    }
    
    // Assume RGGB pattern
    // R G
    // G B
    
    let x = coords.x;
    let y = coords.y;
    
    var color = vec3<f32>(0.0, 0.0, 0.0);
    
    let is_even_x = (x % 2) == 0;
    let is_even_y = (y % 2) == 0;
    
    if (is_even_y && is_even_x) {
        // Red pixel
        let r = textureLoad(input_texture, coords, 0).r;
        
        // Interpolate Green
        let g_left = textureLoad(input_texture, coords + vec2<i32>(-1, 0), 0).r;
        let g_right = textureLoad(input_texture, coords + vec2<i32>(1, 0), 0).r;
        let g_top = textureLoad(input_texture, coords + vec2<i32>(0, -1), 0).r;
        let g_bottom = textureLoad(input_texture, coords + vec2<i32>(0, 1), 0).r;
        
        let h_grad = abs(g_left - g_right);
        let v_grad = abs(g_top - g_bottom);
        
        let g = select((g_top + g_bottom) / 2.0, (g_left + g_right) / 2.0, h_grad < v_grad);
        
        // Interpolate Blue
        let b_tl = textureLoad(input_texture, coords + vec2<i32>(-1, -1), 0).r;
        let b_tr = textureLoad(input_texture, coords + vec2<i32>(1, -1), 0).r;
        let b_bl = textureLoad(input_texture, coords + vec2<i32>(-1, 1), 0).r;
        let b_br = textureLoad(input_texture, coords + vec2<i32>(1, 1), 0).r;
        let b = (b_tl + b_tr + b_bl + b_br) / 4.0;
        
        color = vec3<f32>(r, g, b);
    } else if (!is_even_y && !is_even_x) {
        // Blue pixel
        let b = textureLoad(input_texture, coords, 0).r;
        
        // Interpolate Green
        let g_left = textureLoad(input_texture, coords + vec2<i32>(-1, 0), 0).r;
        let g_right = textureLoad(input_texture, coords + vec2<i32>(1, 0), 0).r;
        let g_top = textureLoad(input_texture, coords + vec2<i32>(0, -1), 0).r;
        let g_bottom = textureLoad(input_texture, coords + vec2<i32>(0, 1), 0).r;
        
        let h_grad = abs(g_left - g_right);
        let v_grad = abs(g_top - g_bottom);
        
        let g = select((g_top + g_bottom) / 2.0, (g_left + g_right) / 2.0, h_grad < v_grad);
        
        // Interpolate Red
        let r_tl = textureLoad(input_texture, coords + vec2<i32>(-1, -1), 0).r;
        let r_tr = textureLoad(input_texture, coords + vec2<i32>(1, -1), 0).r;
        let r_bl = textureLoad(input_texture, coords + vec2<i32>(-1, 1), 0).r;
        let r_br = textureLoad(input_texture, coords + vec2<i32>(1, 1), 0).r;
        let r = (r_tl + r_tr + r_bl + r_br) / 4.0;
        
        color = vec3<f32>(r, g, b);
    } else {
        // Green pixel
        let g = textureLoad(input_texture, coords, 0).r;
        
        var r = 0.0;
        var b = 0.0;
        
        if (is_even_y && !is_even_x) {
            // Green pixel on Red row (G1)
            r = (textureLoad(input_texture, coords + vec2<i32>(-1, 0), 0).r + textureLoad(input_texture, coords + vec2<i32>(1, 0), 0).r) / 2.0;
            b = (textureLoad(input_texture, coords + vec2<i32>(0, -1), 0).r + textureLoad(input_texture, coords + vec2<i32>(0, 1), 0).r) / 2.0;
        } else {
            // Green pixel on Blue row (G2)
            b = (textureLoad(input_texture, coords + vec2<i32>(-1, 0), 0).r + textureLoad(input_texture, coords + vec2<i32>(1, 0), 0).r) / 2.0;
            r = (textureLoad(input_texture, coords + vec2<i32>(0, -1), 0).r + textureLoad(input_texture, coords + vec2<i32>(0, 1), 0).r) / 2.0;
        }
        
        color = vec3<f32>(r, g, b);
    }
    
    textureStore(output_texture, coords, vec4<f32>(color, 1.0));
}
