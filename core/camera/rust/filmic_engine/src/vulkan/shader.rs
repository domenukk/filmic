pub const WGSL_SOURCE: &str = r#"
@group(0) @binding(0) var input_tex: texture_2d<f32>;
@group(0) @binding(1) var output_tex: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(2) var lut_tex: texture_3d<f32>;
@group(0) @binding(3) var lut_samp: sampler;
@group(0) @binding(4) var input_samp: sampler;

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

fn ACESFilm(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn get_luma(c: vec3<f32>) -> f32 {
    return 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let coords = vec2<i32>(global_id.xy);
    let size = textureDimensions(input_tex);
    if (coords.x >= size.x || coords.y >= size.y) {
        return;
    }
    
    let uv = vec2<f32>(coords) / vec2<f32>(f32(size.x), f32(size.y));
    let transformed_uv = pc.transform_matrix * vec4<f32>(uv, 0.0, 1.0);
    
    var center_color = textureSampleLevel(input_tex, input_samp, transformed_uv.xy, 0.0).rgb;
    let center_luma = get_luma(center_color);
    
    // 3x3 Spatial Pass
    var blur_luma = 0.0;
    var sum_color_c = vec3<f32>(0.0);
    var weight_c = 0.0;
    var sum_luma_l = 0.0;
    var weight_l = 0.0;
    
    let do_spatial = pc.clarity > 0.0 || pc.sharpening > 0.0 || pc.denoise_chroma > 0.0 || pc.denoise_luma > 0.0 || pc.halation_amount > 0.0;
    
    if (do_spatial) {
        let sigma_c = max(0.001, 20.0 * pc.denoise_chroma);
        let sigma2_c = 2.0 * sigma_c * sigma_c;
        let sigma_l = max(0.001, 20.0 * pc.denoise_luma);
        let sigma2_l = 2.0 * sigma_l * sigma_l;
        
        for (var dy: i32 = -1; dy <= 1; dy++) {
            for (var dx: i32 = -1; dx <= 1; dx++) {
                let n_coords = clamp(coords + vec2<i32>(dx, dy), vec2<i32>(0), vec2<i32>(size) - vec2<i32>(1));
                let n_uv = vec2<f32>(n_coords) / vec2<f32>(f32(size.x), f32(size.y));
                let n_color = textureSampleLevel(input_tex, input_samp, n_uv, 0.0).rgb;
                let n_luma = get_luma(n_color);
                
                let dist2 = f32(dx * dx + dy * dy);
                let spatial_w = exp(-dist2 / 2.0);
                
                blur_luma += n_luma * spatial_w;
                
                let luma_diff = center_luma - n_luma;
                if (pc.denoise_chroma > 0.0) {
                    let w = spatial_w * exp(-(luma_diff * luma_diff) / sigma2_c);
                    sum_color_c += n_color * w;
                    weight_c += w;
                }
                if (pc.denoise_luma > 0.0) {
                    let w = spatial_w * exp(-(luma_diff * luma_diff) / sigma2_l);
                    sum_luma_l += n_luma * w;
                    weight_l += w;
                }
            }
        }
        blur_luma /= 4.89; // Normalize 3x3 gaussian weight sum
        
        if (pc.denoise_chroma > 0.0) {
            let smooth_color = sum_color_c / weight_c;
            let smooth_luma = get_luma(smooth_color);
            center_color = smooth_color + vec3<f32>(center_luma - smooth_luma);
        }
        if (pc.denoise_luma > 0.0) {
            let smooth_luma = sum_luma_l / weight_l;
            let current_luma = get_luma(center_color);
            if (current_luma > 0.0) {
                center_color *= (smooth_luma / current_luma);
            } else {
                center_color = vec3<f32>(smooth_luma);
            }
        }
        
        let detail = center_luma - blur_luma;
        let amount = pc.clarity + pc.sharpening;
        if (amount > 0.0) {
            center_color += vec3<f32>(amount * detail);
        }
        
        if (pc.halation_amount > 0.0 && blur_luma > 0.6) {
            let bloom = (blur_luma - 0.6) * pc.halation_amount * 0.7;
            center_color.r += bloom;
            center_color.g += bloom * 0.25; // Warm tint
        }
    }
    
    var color = center_color;
    
    // EV Comp
    if (abs(pc.exposure_compensation) > 0.01) {
        color *= pow(2.0, pc.exposure_compensation);
    }
    
    // AWB
    let offset_factor = pc.temperature / 5500.0;
    let tint_factor = pc.tint / 100.0;
    let awb_r = clamp(1.0 / offset_factor, 0.5, 2.0);
    let awb_g = clamp(1.0 - tint_factor, 0.5, 2.0);
    let awb_b = clamp(offset_factor, 0.5, 2.0);
    color *= vec3<f32>(awb_r, awb_g, awb_b);
    
    // Shadows & Highlights
    color = color + pc.shadow_lift * (1.0 - color);
    color = mix(color, vec3<f32>(1.0), pc.highlight_rolloff * smoothstep(0.8, 1.0, color));
    
    // Contrast
    if (abs(pc.contrast - 1.0) > 0.01) {
        color = (color - 0.5) * pc.contrast + 0.5;
    }
    
    // HDR Intensity (ACES base scale)
    let hdr_contrast = 1.0 + pc.hdr_intensity;
    color = (color - 0.5) * hdr_contrast + 0.5;
    
    // ACES
    color = ACESFilm(color);
    
    // Saturation
    if (abs(pc.saturation - 1.0) > 0.01) {
        let luma = get_luma(color);
        color = vec3<f32>(luma) + (color - vec3<f32>(luma)) * pc.saturation;
    }

    // Vignette
    let dist = distance(uv, vec2<f32>(0.5));
    color = color * (1.0 - pc.vignette_amount * smoothstep(0.4, 0.8, dist));
    
    // Light Leaks
    if (pc.light_leak_intensity > 0.0) {
        let leak_factor = pow(1.0 - uv.x, 2.0);
        color.r += 0.98 * leak_factor * pc.light_leak_intensity;
        color.g += 0.31 * leak_factor * pc.light_leak_intensity;
    }

    // Film Grain
    if (pc.grain_amount > 0.0) {
        let noise = (f32((u32(coords.x) * 137u + u32(coords.y) * 149u) % 255u) / 127.5) - 1.0;
        let grain = noise * 0.156 * pc.grain_amount;
        color += vec3<f32>(grain);
    }
    
    // 3D LUT
    let lut_size = textureDimensions(lut_tex);
    if (lut_size.x > 1u) {
        color = textureSampleLevel(lut_tex, lut_samp, color, 0.0).rgb;
    }
    
    // Zebra stripes
    if (pc.zebra_stripes_enabled > 0) {
        let luma = get_luma(color);
        if (luma > 0.95) {
            let stripe = fract((f32(coords.x) + f32(coords.y) + pc.time * 50.0) / 20.0);
            if (stripe > 0.5) {
                color = vec3<f32>(1.0, 0.0, 0.0);
            }
        }
    }
    
    // Focus peaking
    if (pc.peaking_sensitivity > 0.0) {
        let coordsL = clamp(coords + vec2<i32>(-1, 0), vec2<i32>(0), vec2<i32>(size) - vec2<i32>(1));
        let coordsR = clamp(coords + vec2<i32>(1, 0), vec2<i32>(0), vec2<i32>(size) - vec2<i32>(1));
        let coordsU = clamp(coords + vec2<i32>(0, -1), vec2<i32>(0), vec2<i32>(size) - vec2<i32>(1));
        let coordsD = clamp(coords + vec2<i32>(0, 1), vec2<i32>(0), vec2<i32>(size) - vec2<i32>(1));
        
        let lumaL = get_luma(textureSampleLevel(input_tex, input_samp, vec2<f32>(coordsL) / vec2<f32>(f32(size.x), f32(size.y)), 0.0).rgb);
        let lumaR = get_luma(textureSampleLevel(input_tex, input_samp, vec2<f32>(coordsR) / vec2<f32>(f32(size.x), f32(size.y)), 0.0).rgb);
        let lumaU = get_luma(textureSampleLevel(input_tex, input_samp, vec2<f32>(coordsU) / vec2<f32>(f32(size.x), f32(size.y)), 0.0).rgb);
        let lumaD = get_luma(textureSampleLevel(input_tex, input_samp, vec2<f32>(coordsD) / vec2<f32>(f32(size.x), f32(size.y)), 0.0).rgb);
        let edgeX = lumaL - lumaR;
        let edgeY = lumaU - lumaD;
        let edge = sqrt(edgeX * edgeX + edgeY * edgeY);
        
        if (edge > (1.0 - pc.peaking_sensitivity * 0.9)) {
            if (pc.peaking_color == 0) {
                color = vec3<f32>(1.0, 0.0, 0.0);
            } else if (pc.peaking_color == 1) {
                color = vec3<f32>(0.0, 1.0, 0.0);
            } else {
                color = vec3<f32>(1.0, 1.0, 1.0);
            }
        }
    }

    textureStore(output_tex, coords, vec4<f32>(color.r, color.g, color.b, 1.0));
}
"#;
