struct GrainSettings {
    intensity: f32,
    roughness: f32,
    color_correlation: f32,
};

@group(0) @binding(__BINDING_SETTINGS__) var<uniform> settings: GrainSettings;
@group(0) @binding(__BINDING_TIME__) var<uniform> time: f32;
@group(0) @binding(__BINDING_INPUT__) var input_texture: texture_2d<f32>;
@group(0) @binding(__BINDING_OUTPUT__) var output_texture: texture_storage_2d<rgba8unorm, write>;

// Pseudo-random function
fn random(st: vec2<f32>) -> f32 {
    return fract(sin(dot(st.xy, vec2<f32>(12.9898, 78.233))) * 43758.5453123);
}

// Box-Muller transform to get Gaussian noise
fn gaussian_noise(uv: vec2<f32>) -> vec2<f32> {
    let u1 = max(random(uv), 1e-6); // Avoid log(0)
    let u2 = random(uv + vec2<f32>(1.0, 1.0));
    let r = sqrt(-2.0 * log(u1));
    let theta = 2.0 * 3.14159265359 * u2;
    return vec2<f32>(r * cos(theta), r * sin(theta));
}

// Calculate luminance
fn get_luma(c: vec3<f32>) -> f32 {
    return 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
}

// Curve for grain intensity based on luminance (peaks in midtones)
fn grain_luma_curve(luma: f32) -> f32 {
    // A bell curve peaking at 0.5
    let x = luma - 0.5;
    return exp(-x * x * 4.0);
}

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let dims = textureDimensions(input_texture);
    let coords = vec2<i32>(global_id.xy);
    
    if (coords.x >= dims.x || coords.y >= dims.y) {
        return;
    }
    
    let color = textureLoad(input_texture, coords, 0);
    let luma = get_luma(color.rgb);
    
    // Generate noise
    let uv = vec2<f32>(coords) / vec2<f32>(dims);
    let noise_uv = uv * settings.roughness + vec2<f32>(time);
    let g_noise = gaussian_noise(noise_uv);
    
    // Filmic grain response
    let luma_scale = grain_luma_curve(luma);
    
    // Color grain
    let noise_r = g_noise.x;
    let noise_g = g_noise.y;
    let noise_b = gaussian_noise(noise_uv + vec2<f32>(0.5, 0.5)).x;
    
    // Correlate noise channels based on setting
    let shared_noise = (noise_r + noise_g + noise_b) / 3.0;
    
    let final_noise_r = mix(noise_r, shared_noise, settings.color_correlation);
    let final_noise_g = mix(noise_g, shared_noise, settings.color_correlation);
    let final_noise_b = mix(noise_b, shared_noise, settings.color_correlation);
    
    let grain = vec3<f32>(final_noise_r, final_noise_g, final_noise_b) * settings.intensity * luma_scale;
    
    let final_color = vec4<f32>(clamp(color.rgb + grain, vec3<f32>(0.0), vec3<f32>(1.0)), color.a);
    
    textureStore(output_texture, coords, final_color);
}
