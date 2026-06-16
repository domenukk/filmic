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

fn clamped_load(c: vec2<i32>, dims: vec2<i32>) -> f32 {
    let clamped_c = clamp(c, vec2<i32>(0), dims - vec2<i32>(1));
    let index = u32(clamped_c.y) * u32(dims.x) + u32(clamped_c.x);
    let safe_index = min(index, arrayLength(&input_pixels) - 1u);
    let val = input_pixels[safe_index];
    let divisor = select(1.0 - pc.black_level, 1.0, pc.black_level >= 1.0);
    return clamp((val - pc.black_level) / divisor, 0.0, 1.0);
}

// Malvar-He-Cutler Demosaicing (Microsoft Research, 2004)
// Uses 5×5 gradient-corrected linear interpolation with cross-channel correlation.
// Produces sharper edges and less color fringing than simple bilinear or gradient-adaptive.

// Helper: load a 5×5 neighborhood centered on coords
fn load_neighborhood(coords: vec2<i32>, dims: vec2<i32>) -> array<f32, 25> {
    var n: array<f32, 25>;
    var idx = 0u;
    for (var dy: i32 = -2; dy <= 2; dy++) {
        for (var dx: i32 = -2; dx <= 2; dx++) {
            n[idx] = clamped_load(coords + vec2<i32>(dx, dy), dims);
            idx++;
        }
    }
    return n;
}

// MHC kernel for G at R/B location (5×5)
// Coefficients: [ 0  0 -1  0  0]
//               [ 0  0  2  0  0]
//               [-1  2  4  2 -1]
//               [ 0  0  2  0  0]
//               [ 0  0 -1  0  0]  / 8
fn mhc_green_at_rb(n: array<f32, 25>) -> f32 {
    return (
        -n[2]                     // (0, -2)
        + 2.0 * n[7]             // (0, -1)
        - n[10] + 2.0 * n[11] + 4.0 * n[12] + 2.0 * n[13] - n[14]  // row 0
        + 2.0 * n[17]            // (0, +1)
        - n[22]                   // (0, +2)
    ) / 8.0;
}

// MHC kernel for R at G in R row, B column (or B at G in B row, R column)
// Coefficients: [ 0  0  0.5  0  0]
//               [ 0 -1  0   -1  0]
//               [-1  4  5    4 -1]
//               [ 0 -1  0   -1  0]
//               [ 0  0  0.5  0  0]  / 8
fn mhc_rb_at_green_same_row(n: array<f32, 25>) -> f32 {
    return (
        0.5 * n[2]
        - n[6] - n[8]
        - n[10] + 4.0 * n[11] + 5.0 * n[12] + 4.0 * n[13] - n[14]
        - n[16] - n[18]
        + 0.5 * n[22]
    ) / 8.0;
}

// MHC kernel for R at G in B row, R column (or B at G in R row, B column)
// Coefficients: [ 0  0 -1  0  0]
//               [ 0 -1  4 -1  0]
//               [ 0.5 0 5  0  0.5]
//               [ 0 -1  4 -1  0]
//               [ 0  0 -1  0  0]  / 8
fn mhc_rb_at_green_same_col(n: array<f32, 25>) -> f32 {
    return (
        -n[2]
        - n[6] + 4.0 * n[7] - n[8]
        + 0.5 * n[10] + 5.0 * n[12] + 0.5 * n[14]
        - n[16] + 4.0 * n[17] - n[18]
        - n[22]
    ) / 8.0;
}

// MHC kernel for R at B location (or B at R location)
// Coefficients: [ 0  0 -1.5  0   0  ]
//               [ 0  2  0    2   0  ]
//               [-1.5 0 6    0  -1.5]
//               [ 0  2  0    2   0  ]
//               [ 0  0 -1.5  0   0  ]  / 8
fn mhc_rb_at_opposite(n: array<f32, 25>) -> f32 {
    return (
        -1.5 * n[2]
        + 2.0 * n[6] + 2.0 * n[8]
        - 1.5 * n[10] + 6.0 * n[12] - 1.5 * n[14]
        + 2.0 * n[16] + 2.0 * n[18]
        - 1.5 * n[22]
    ) / 8.0;
}

// Workgroup size: 16×8 = 128 threads.
// Matches Bayer 2×2 pattern alignment (even dimensions in both axes).
// 128 threads keeps register pressure manageable for the 5×5 MHC kernel
// neighborhood while maintaining good Adreno/Mali occupancy.
@compute @workgroup_size(16, 8)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let dims = vec2<i32>(i32(pc.width), i32(pc.height));
    let coords = vec2<i32>(global_id.xy);
    
    if (coords.x >= dims.x || coords.y >= dims.y) {
        return;
    }
    
    // RGGB Bayer pattern:
    // R G R G ...
    // G B G B ...
    
    let x = coords.x;
    let y = coords.y;
    let is_even_x = (x % 2) == 0;
    let is_even_y = (y % 2) == 0;
    
    // Load the 5×5 neighborhood for MHC kernels
    var n = load_neighborhood(coords, dims);
    
    // 1. Black Level Subtraction is already handled in clamped_load
    
    // 2. Defective Pixel Correction (DPC) on center pixel
    let center = n[12];
    var max_n = -1.0;
    var min_n = 2.0;
    var sc_n = array<f32, 8>(n[0], n[2], n[4], n[10], n[14], n[20], n[22], n[24]);
    for (var i = 0u; i < 8u; i++) {
        let v = sc_n[i];
        max_n = max(max_n, v);
        min_n = min(min_n, v);
    }
    if (center > max_n + pc.dpc_threshold || center < min_n - pc.dpc_threshold) {
        n[12] = clamp(center, min_n, max_n);
    }
    
    // 3. Green Imbalance Correction (GIC)
    if (is_even_y != is_even_x) { // Center is Green
        let other_g_avg = (n[6] + n[8] + n[16] + n[18]) * 0.25;
        let same_g_avg = (n[2] + n[10] + n[14] + n[22]) * 0.25;
        if (abs(same_g_avg - other_g_avg) < pc.gic_threshold) {
            n[12] = mix(n[12], other_g_avg, 0.25);
        }
    }
    
    var color = vec3<f32>(0.0, 0.0, 0.0);
    
    if (is_even_y && is_even_x) {
        // Red pixel — known R, interpolate G and B
        let r = n[12]; // center pixel
        let g = mhc_green_at_rb(n);
        let b = mhc_rb_at_opposite(n);
        color = vec3<f32>(r, g, b);
    } else if (!is_even_y && !is_even_x) {
        // Blue pixel — known B, interpolate R and G
        let b = n[12]; // center pixel
        let g = mhc_green_at_rb(n);
        let r = mhc_rb_at_opposite(n);
        color = vec3<f32>(r, g, b);
    } else if (is_even_y && !is_even_x) {
        // Green pixel on Red row — known G, interpolate R and B
        let g = n[12]; // center pixel
        let r = mhc_rb_at_green_same_row(n);  // R is in the same row
        let b = mhc_rb_at_green_same_col(n);  // B is in the same column
        color = vec3<f32>(r, g, b);
    } else {
        // Green pixel on Blue row — known G, interpolate R and B
        let g = n[12]; // center pixel
        let b = mhc_rb_at_green_same_row(n);  // B is in the same row
        let r = mhc_rb_at_green_same_col(n);  // R is in the same column
        color = vec3<f32>(r, g, b);
    }
    
    // Clamp to valid range (MHC can produce slight negatives)
    color = max(color, vec3<f32>(0.0));
    
    textureStore(output_tex, coords, vec4<f32>(color, 1.0));
}
