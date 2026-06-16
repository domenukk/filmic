@group(0) @binding(__BINDING_INPUT__) var<storage, read> input_pixels: array<f32>;
@group(0) @binding(__BINDING_OUTPUT__) var output_tex: texture_storage_2d<rgba16float, write>;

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
    grain_roughness: f32,
    grain_color_correlation: f32,
    chromatic_aberration_amount: f32,
    lens_distortion_amount: f32,
    log_mode: i32,
    lut_enabled: i32,
    tonemap_mode: i32,
    is_raw: i32,
    black_level: f32,
    false_color_enabled: i32,
    waveform_enabled: i32,
};
var<push_constant> pc: PushConstants;

// Workgroup size: 16×16 = 256 threads.
// Simple data copy with no shared memory or neighborhood access.
// 256 threads maximizes throughput for this bandwidth-bound operation.
@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let dims = vec2<i32>(i32(pc.width), i32(pc.height));
    let coords = vec2<i32>(global_id.xy);
    
    if (coords.x >= dims.x || coords.y >= dims.y) {
        return;
    }
    
    let index = (u32(coords.y) * u32(pc.width) + u32(coords.x)) * 4u;
    let r = input_pixels[index];
    let g = input_pixels[index + 1u];
    let b = input_pixels[index + 2u];
    
    textureStore(output_tex, coords, vec4<f32>(r, g, b, 1.0));
}
