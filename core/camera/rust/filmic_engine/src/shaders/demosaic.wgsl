@group(0) @binding(__BINDING_INPUT__) var<storage, read> input_pixels: array<f32>;
@group(0) @binding(__BINDING_OUTPUT__) var<storage, read_write> output_pixels: array<f32>;

struct PushConstants {
    curves_midpoint: f32,
    vignette_amount: f32,
    grain_amount: f32,
    light_leak_intensity: f32,
    hdr_intensity: f32,
    shadow_lift: f32,
    highlight_rolloff: f32,
    width: f32,
    height: f32,
    peaking_sensitivity: f32,
    peaking_color: i32,
    zebra_stripes_enabled: i32,
    time: f32,
    exposure_compensation: f32,
    temperature: f32,
    tint: f32,
    saturation: f32,
    contrast: f32,
    clarity: f32,
    sharpening: f32,
    denoise_chroma: f32,
    denoise_luma: f32,
    halation_amount: f32,
    transform_matrix: mat4x4<f32>,
};
var<push_constant> pc: PushConstants;

fn clamped_load(c: vec2<i32>, dims: vec2<i32>) -> f32 {
    let clamped_c = clamp(c, vec2<i32>(0), dims - vec2<i32>(1));
    let index = u32(clamped_c.y) * u32(dims.x) + u32(clamped_c.x);
    return input_pixels[index];
}

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let dims = vec2<i32>(i32(pc.width), i32(pc.height));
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
    
    let output_idx = (global_id.y * u32(pc.width) + global_id.x) * 4u;
    
    if (is_even_y && is_even_x) {
        // Red pixel
        let r = clamped_load(coords, dims);
        
        // Interpolate Green
        let g_left = clamped_load(coords + vec2<i32>(-1, 0), dims);
        let g_right = clamped_load(coords + vec2<i32>(1, 0), dims);
        let g_top = clamped_load(coords + vec2<i32>(0, -1), dims);
        let g_bottom = clamped_load(coords + vec2<i32>(0, 1), dims);
        
        let h_grad = abs(g_left - g_right);
        let v_grad = abs(g_top - g_bottom);
        
        let g = select((g_top + g_bottom) / 2.0, (g_left + g_right) / 2.0, h_grad < v_grad);
        
        // Interpolate Blue
        let b_tl = clamped_load(coords + vec2<i32>(-1, -1), dims);
        let b_tr = clamped_load(coords + vec2<i32>(1, -1), dims);
        let b_bl = clamped_load(coords + vec2<i32>(-1, 1), dims);
        let b_br = clamped_load(coords + vec2<i32>(1, 1), dims);
        let b = (b_tl + b_tr + b_bl + b_br) / 4.0;
        
        color = vec3<f32>(r, g, b);
    } else if (!is_even_y && !is_even_x) {
        // Blue pixel
        let b = clamped_load(coords, dims);
        
        // Interpolate Green
        let g_left = clamped_load(coords + vec2<i32>(-1, 0), dims);
        let g_right = clamped_load(coords + vec2<i32>(1, 0), dims);
        let g_top = clamped_load(coords + vec2<i32>(0, -1), dims);
        let g_bottom = clamped_load(coords + vec2<i32>(0, 1), dims);
        
        let h_grad = abs(g_left - g_right);
        let v_grad = abs(g_top - g_bottom);
        
        let g = select((g_top + g_bottom) / 2.0, (g_left + g_right) / 2.0, h_grad < v_grad);
        
        // Interpolate Red
        let r_tl = clamped_load(coords + vec2<i32>(-1, -1), dims);
        let r_tr = clamped_load(coords + vec2<i32>(1, -1), dims);
        let r_bl = clamped_load(coords + vec2<i32>(-1, 1), dims);
        let r_br = clamped_load(coords + vec2<i32>(1, 1), dims);
        let r = (r_tl + r_tr + r_bl + r_br) / 4.0;
        
        color = vec3<f32>(r, g, b);
    } else {
        // Green pixel
        let g = clamped_load(coords, dims);
        
        var r = 0.0;
        var b = 0.0;
        
        if (is_even_y && !is_even_x) {
            // Green pixel on Red row (G1)
            r = (clamped_load(coords + vec2<i32>(-1, 0), dims) + clamped_load(coords + vec2<i32>(1, 0), dims)) / 2.0;
            b = (clamped_load(coords + vec2<i32>(0, -1), dims) + clamped_load(coords + vec2<i32>(0, 1), dims)) / 2.0;
        } else {
            // Green pixel on Blue row (G2)
            b = (clamped_load(coords + vec2<i32>(-1, 0), dims) + clamped_load(coords + vec2<i32>(1, 0), dims)) / 2.0;
            r = (clamped_load(coords + vec2<i32>(0, -1), dims) + clamped_load(coords + vec2<i32>(0, 1), dims)) / 2.0;
        }
        
        color = vec3<f32>(r, g, b);
    }
    
    output_pixels[output_idx] = color.r;
    output_pixels[output_idx + 1u] = color.g;
    output_pixels[output_idx + 2u] = color.b;
    output_pixels[output_idx + 3u] = 1.0;
}
