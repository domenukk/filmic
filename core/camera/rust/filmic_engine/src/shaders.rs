// #![cfg(target_os = "android")]
use naga::{
    back::spv,
    front::wgsl,
    valid::{Capabilities, ValidationFlags, Validator},
};

pub fn compile_wgsl_to_spirv(source: &str) -> Result<Vec<u32>, Box<dyn std::error::Error>> {
    let module = wgsl::parse_str(source)?;

    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::empty());
    let info = validator.validate(&module)?;

    let mut flags = spv::WriterFlags::empty();
    flags.insert(spv::WriterFlags::DEBUG);
    let options = spv::Options {
        flags,
        ..Default::default()
    };

    let spv = spv::write_vec(&module, &info, &options, None)?;
    Ok(spv)
}

pub const GRAIN_SHADER_WGSL: &str = r#"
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
"#;

pub const LUT_SHADER_WGSL: &str = r#"
@group(0) @binding(0) var input_texture: texture_2d<f32>;
@group(0) @binding(1) var lut_texture: texture_3d<f32>;
@group(0) @binding(2) var output_texture: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(3) var lut_sampler: sampler;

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
"#;

pub const DEMOSAIC_SHADER_WGSL: &str = r#"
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
"#;

pub const BLUR_SHADER_WGSL: &str = r#"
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
"#;
