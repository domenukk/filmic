@group(0) @binding(__BINDING_INPUT_PIXELS__) var<storage, read> input_pixels: array<f32>;
@group(0) @binding(__BINDING_OUTPUT_PIXELS__) var<storage, read_write> output_pixels: array<f32>;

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

    curves_toe_r: f32,
    curves_toe_g: f32,
    curves_toe_b: f32,
    curves_shoulder_r: f32,
    curves_shoulder_g: f32,
    curves_shoulder_b: f32,

    hsl_sat_reds: f32,
    hsl_sat_oranges: f32,
    hsl_sat_yellows: f32,
    hsl_sat_greens: f32,
    hsl_sat_cyans: f32,
    hsl_sat_blues: f32,
    hsl_sat_purples: f32,
    hsl_sat_magentas: f32,

    hsl_lum_reds: f32,
    hsl_lum_oranges: f32,
    hsl_lum_yellows: f32,
    hsl_lum_greens: f32,
    hsl_lum_cyans: f32,
    hsl_lum_blues: f32,
    hsl_lum_purples: f32,
    hsl_lum_magentas: f32,

    split_shadow_hue: f32,
    split_shadow_saturation: f32,
    split_highlight_hue: f32,
    split_highlight_saturation: f32,
    split_balance: f32,

    dpc_threshold: f32,
    gic_threshold: f32,
    lens_shading_r: f32,
    lens_shading_g: f32,
    lens_shading_b: f32,
    local_tonemap_strength: f32,
};
var<push_constant> pc: PushConstants;

fn load_pixel(c: vec2<i32>, dims: vec2<i32>) -> f32 {
    let clamped_c = clamp(c, vec2<i32>(0), dims - vec2<i32>(1));
    let index = u32(clamped_c.y) * u32(dims.x) + u32(clamped_c.x);
    let safe_index = min(index, arrayLength(&input_pixels) - 1u);
    let val = input_pixels[safe_index];
    let divisor = select(1.0 - pc.black_level, 1.0, pc.black_level >= 1.0);
    return clamp((val - pc.black_level) / divisor, 0.0, 1.0);
}

// Workgroup size: 16×8 = 128 threads.
// Matches Bayer 2×2 pattern alignment. 128 threads is optimal for Adreno/Mali
// occupancy while keeping register pressure low for the 9×9 bilateral filter.
@compute @workgroup_size(16, 8)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let dims = vec2<i32>(i32(pc.width), i32(pc.height));
    let coords = vec2<i32>(global_id.xy);

    if (coords.x >= dims.x || coords.y >= dims.y) {
        return;
    }

    let center_val = load_pixel(coords, dims);
    
    // Spatial sigma (fixed) and Range sigma from push constants
    let sigma_s = 2.0;
    let sigma_r = max(pc.denoise_luma, 0.01);

    var sum_val = 0.0;
    var sum_weight = 0.0;

    // A 5x5 neighborhood of the SAME Bayer color channel (step 2 spans a 9x9 sensor window)
    for (var dy: i32 = -4; dy <= 4; dy += 2) {
        for (var dx: i32 = -4; dx <= 4; dx += 2) {
            let neighbor_coords = coords + vec2<i32>(dx, dy);
            let val = load_pixel(neighbor_coords, dims);

            let dist_sq = f32(dx * dx + dy * dy);
            let spatial_weight = exp(-dist_sq / (2.0 * sigma_s * sigma_s));

            let diff = val - center_val;
            let range_weight = exp(-(diff * diff) / (2.0 * sigma_r * sigma_r));

            let w = spatial_weight * range_weight;
            sum_val += val * w;
            sum_weight += w;
        }
    }

    let out_idx = u32(coords.y) * u32(dims.x) + u32(coords.x);
    let denoised_val = sum_val / max(sum_weight, 1e-5);
    let divisor = select(1.0 - pc.black_level, 1.0, pc.black_level >= 1.0);
    output_pixels[out_idx] = denoised_val * divisor + pc.black_level;
}
