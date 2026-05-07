@group(0) @binding(__BINDING_INPUT__) var<storage, read> input_pixels: array<f32>;
@group(0) @binding(__BINDING_OUTPUT__) var<storage, read_write> output_pixels: array<f32>;
@group(0) @binding(__BINDING_LUT_TEX__) var lut_tex: texture_3d<f32>;
@group(0) @binding(__BINDING_LUT_SAMP__) var lut_samp: sampler;
@group(0) @binding(__BINDING_BLURRED__) var<storage, read> blurred_pixels: array<f32>;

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
    transform_matrix: mat4x4<f32>,
};
var<push_constant> pc: PushConstants;

const LIGHT_LEAK_RED: f32 = 0.98;
const LIGHT_LEAK_GREEN: f32 = 0.31;
const GRAIN_SCALE: f32 = 0.156;
const NOISE_PRIME_1: u32 = 137u;
const NOISE_PRIME_2: u32 = 149u;
const NOISE_DIVISOR: f32 = 127.5;

fn ACESFilm(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

const LUMINANCE_COEFF: vec3<f32> = vec3<f32>(0.299, 0.587, 0.114);

fn get_luma(c: vec3<f32>) -> f32 {
    return dot(c, LUMINANCE_COEFF);
}

fn apply_s_curve(color: vec3<f32>, midpoint: f32) -> vec3<f32> {
    if (abs(midpoint - 0.5) <= 0.01) {
        return color;
    }
    
    let k = midpoint / max(1.0 - midpoint, 0.001);
    
    let condition = color < vec3<f32>(0.5);
    
    let toe = 0.5 * pow(2.0 * color, vec3<f32>(k));
    let shoulder = 1.0 - 0.5 * pow(2.0 * (1.0 - color), vec3<f32>(k));
    
    return select(shoulder, toe, condition);
}

fn get_pixel_color(coords: vec2<i32>) -> vec3<f32> {
    let index = (u32(coords.y) * u32(pc.width) + u32(coords.x)) * 4u;
    return vec3<f32>(input_pixels[index], input_pixels[index + 1u], input_pixels[index + 2u]);
}

fn get_blurred_pixel_color(coords: vec2<i32>) -> vec3<f32> {
    let index = (u32(coords.y) * u32(pc.width) + u32(coords.x)) * 4u;
    return vec3<f32>(blurred_pixels[index], blurred_pixels[index + 1u], blurred_pixels[index + 2u]);
}

fn get_pixel_color_bilinear(uv: vec2<f32>) -> vec3<f32> {
    let coords = uv * vec2<f32>(pc.width, pc.height) - 0.5;
    let f = fract(coords);
    let i = vec2<i32>(floor(coords));
    
    let max_coords = vec2<i32>(i32(pc.width) - 1, i32(pc.height) - 1);
    let c00 = get_pixel_color(clamp(i, vec2<i32>(0, 0), max_coords));
    let c10 = get_pixel_color(clamp(i + vec2<i32>(1, 0), vec2<i32>(0, 0), max_coords));
    let c01 = get_pixel_color(clamp(i + vec2<i32>(0, 1), vec2<i32>(0, 0), max_coords));
    let c11 = get_pixel_color(clamp(i + vec2<i32>(1, 1), vec2<i32>(0, 0), max_coords));
    
    let c0 = mix(c00, c10, f.x);
    let c1 = mix(c01, c11, f.x);
    return mix(c0, c1, f.y);
}

fn apply_lens_distortion(uv: vec2<f32>, amount: f32) -> vec2<f32> {
    if (amount == 0.0) {
        return uv;
    }
    let cc = uv - 0.5;
    let dist = dot(cc, cc);
    return uv + cc * (dist * amount);
}

fn apply_light_leak(color: vec3<f32>, uv: vec2<f32>, intensity: f32) -> vec3<f32> {
    if (intensity <= 0.0) {
        return color;
    }
    let leak_factor = pow(1.0 - uv.x, 2.0);
    var result = color;
    result.r += LIGHT_LEAK_RED * leak_factor * intensity;
    result.g += LIGHT_LEAK_GREEN * leak_factor * intensity;
    return result;
}

fn apply_chromatic_aberration(uv: vec2<f32>, amount: f32) -> vec3<f32> {
    if (amount <= 0.0) {
        return get_pixel_color_bilinear(uv);
    }
    let cc = uv - 0.5;
    let shift = cc * amount * 0.01;
    
    let uv_r = uv + shift;
    let uv_b = uv - shift;
    
    let color_r = get_pixel_color_bilinear(uv_r).r;
    let color_g = get_pixel_color_bilinear(uv).g;
    let color_b = get_pixel_color_bilinear(uv_b).b;
    
    return vec3<f32>(color_r, color_g, color_b);
}

fn random(st: vec2<f32>) -> f32 {
    return fract(sin(dot(st.xy, vec2<f32>(12.9898, 78.233))) * 43758.5453123);
}

fn gaussian_noise(uv: vec2<f32>) -> vec2<f32> {
    let u1 = max(random(uv), 1e-6); // Avoid log(0)
    let u2 = random(uv + vec2<f32>(1.0, 1.0));
    let r = sqrt(-2.0 * log(u1));
    let theta = 2.0 * 3.14159265359 * u2;
    return vec2<f32>(r * cos(theta), r * sin(theta));
}

fn grain_luma_curve(luma: f32) -> f32 {
    let x = luma - 0.5;
    return exp(-x * x * 4.0);
}

fn apply_film_grain(color: vec3<f32>, coords: vec2<i32>, amount: f32) -> vec3<f32> {
    if (amount <= 0.0) {
        return color;
    }
    let luma = get_luma(color);
    
    let uv = vec2<f32>(coords) / vec2<f32>(pc.width, pc.height);
    let noise_uv = uv * pc.grain_roughness + vec2<f32>(pc.time);
    let g_noise = gaussian_noise(noise_uv);
    
    let luma_scale = grain_luma_curve(luma);
    
    let noise_r = g_noise.x;
    let noise_g = g_noise.y;
    let noise_b = gaussian_noise(noise_uv + vec2<f32>(0.5, 0.5)).x;
    
    let shared_noise = (noise_r + noise_g + noise_b) / 3.0;
    
    let final_noise_r = mix(noise_r, shared_noise, pc.grain_color_correlation);
    let final_noise_g = mix(noise_g, shared_noise, pc.grain_color_correlation);
    let final_noise_b = mix(noise_b, shared_noise, pc.grain_color_correlation);
    
    let grain = vec3<f32>(final_noise_r, final_noise_g, final_noise_b) * amount * luma_scale;
    return clamp(color + grain, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn apply_saturation(color: vec3<f32>, saturation: f32) -> vec3<f32> {
    if (abs(saturation - 1.0) <= 0.01) {
        return color;
    }
    let luma = get_luma(color);
    return vec3<f32>(luma) + (color - vec3<f32>(luma)) * saturation;
}

fn apply_vignette(color: vec3<f32>, uv: vec2<f32>, amount: f32) -> vec3<f32> {
    if (amount <= 0.0) {
        return color;
    }
    let dist = distance(uv, vec2<f32>(0.5));
    return color * (1.0 - amount * smoothstep(0.4, 0.8, dist));
}

fn apply_lut(color: vec3<f32>) -> vec3<f32> {
    let lut_size = textureDimensions(lut_tex);
    if (lut_size.x > 1u) {
        return textureSampleLevel(lut_tex, lut_samp, color, 0.0).rgb;
    }
    return color;
}

fn apply_zebra_stripes(color: vec3<f32>, coords: vec2<i32>, time: f32, enabled: i32) -> vec3<f32> {
    if (enabled <= 0) {
        return color;
    }
    let luma = get_luma(color);
    if (luma > 0.95) {
        let stripe = fract((f32(coords.x) + f32(coords.y) + time * 50.0) / 20.0);
        if (stripe > 0.5) {
            return vec3<f32>(1.0, 0.0, 0.0);
        }
    }
    return color;
}

fn process_pixel(coords: vec2<i32>) -> vec4<f32> {
    let size = vec2<i32>(i32(pc.width), i32(pc.height));
    let uv = (vec2<f32>(coords) + 0.5) / vec2<f32>(pc.width, pc.height);
    let distorted_uv = apply_lens_distortion(uv, pc.lens_distortion_amount);
    var center_color = apply_chromatic_aberration(distorted_uv, pc.chromatic_aberration_amount);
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
        
        for (var dy: i32 = (-1); dy <= 1; dy++) {
            for (var dx: i32 = (-1); dx <= 1; dx++) {
                let n_coords = clamp(coords + vec2<i32>(dx, dy), vec2<i32>(0, 0), size - vec2<i32>(1, 1));
                let n_color = get_pixel_color(n_coords);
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
        
        if (pc.halation_amount > 0.0) {
            let blurred_color = get_blurred_pixel_color(coords);
            let blur_luma = get_luma(blurred_color);
            if (blur_luma > 0.6) {
                let bloom = (blur_luma - 0.6) * pc.halation_amount * 0.7;
                center_color.r += bloom;
                center_color.g += bloom * 0.25; // Warm tint
            }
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
    
    // S-Curve
    color = apply_s_curve(color, pc.curves_midpoint);
    
    // ACES
    color = ACESFilm(color);
    
    color = apply_saturation(color, pc.saturation);
    color = apply_vignette(color, uv, pc.vignette_amount);
    color = apply_light_leak(color, uv, pc.light_leak_intensity);
    color = apply_film_grain(color, coords, pc.grain_amount);
    color = apply_lut(color);
    
    color = apply_zebra_stripes(color, coords, pc.time, pc.zebra_stripes_enabled);
    
    // Focus peaking
    if (pc.peaking_sensitivity > 0.0) {
        let coordsL = clamp(coords + vec2<i32>(-1, 0), vec2<i32>(0, 0), size - vec2<i32>(1, 1));
        let coordsR = clamp(coords + vec2<i32>(1, 0), vec2<i32>(0, 0), size - vec2<i32>(1, 1));
        let coordsU = clamp(coords + vec2<i32>(0, -1), vec2<i32>(0, 0), size - vec2<i32>(1, 1));
        let coordsD = clamp(coords + vec2<i32>(0, 1), vec2<i32>(0, 0), size - vec2<i32>(1, 1));
        
        let lumaL = get_luma(get_pixel_color(coordsL));
        let lumaR = get_luma(get_pixel_color(coordsR));
        let lumaU = get_luma(get_pixel_color(coordsU));
        let lumaD = get_luma(get_pixel_color(coordsD));
        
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

    return vec4<f32>(color, 1.0);
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let coords = vec2<i32>(global_id.xy);
    let size = vec2<i32>(i32(pc.width), i32(pc.height));
    
    if (coords.x >= size.x || coords.y >= size.y) {
        return;
    }
    
    let color = process_pixel(coords);
    let index = (global_id.y * u32(pc.width) + global_id.x) * 4u;
    
    output_pixels[index] = color.r;
    output_pixels[index + 1u] = color.g;
    output_pixels[index + 2u] = color.b;
    output_pixels[index + 3u] = color.a;
}
