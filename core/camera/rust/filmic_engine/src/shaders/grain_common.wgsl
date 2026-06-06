fn random(coords: vec2<i32>, time: f32) -> f32 {
    // Use prime multipliers to prevent diagonal coordinate correlation patterns (cross-hatching)
    var u = u32(coords.x) * 1597334677u ^ u32(coords.y) * 3812015801u ^ bitcast<u32>(time);
    u = u * 0xed5ad4bbu;
    u = u ^ (u >> 11);
    u = u * 0xac4c1b51u;
    u = u ^ (u >> 15);
    u = u * 0x31848babu;
    u = u ^ (u >> 14);
    return f32(u) / f32(0xffffffffu);
}

fn gaussian_noise(coords: vec2<i32>, time: f32) -> vec2<f32> {
    let u1 = max(random(coords, time), 1e-6); // Avoid log(0)
    let u2 = random(coords + vec2<i32>(1, 1), time);
    let r = sqrt(-2.0 * log(u1));
    let theta = 2.0 * 3.14159265359 * u2;
    return vec2<f32>(r * cos(theta), r * sin(theta));
}

// Improved film grain response curve based on real silver halide behavior:
// - Grain is strongest in midtones (density ~0.5)
// - Present in shadows (unexposed film base has some grain)
// - Absent in pure highlights (fully exposed, no grain structure visible)
// - Asymmetric: shadows have more grain than equivalent highlights
fn grain_luma_curve(luma: f32) -> f32 {
    // Shifted Gaussian centered at 0.35 (more shadow-weighted, like real film)
    let x = luma - 0.35;
    let midtone_grain = exp(-x * x * 3.5);
    // Add subtle shadow floor (real film has base fog grain)
    let shadow_floor = 0.15 * (1.0 - smoothstep(0.0, 0.15, luma));
    return midtone_grain + shadow_floor;
}

fn apply_film_grain(color: vec3<f32>, coords: vec2<i32>, amount: f32, roughness: f32, color_correlation: f32, time: f32) -> vec3<f32> {
    if (amount <= 0.0) {
        return color;
    }
    // Note: get_luma must be defined in the file that includes this!
    let luma = get_luma(color);
    
    let scaled_coords = vec2<i32>(vec2<f32>(coords) * roughness);
    let g_noise = gaussian_noise(scaled_coords, time);
    
    let luma_scale = grain_luma_curve(luma);
    
    let noise_r = g_noise.x;
    let noise_g = g_noise.y;
    let noise_b = gaussian_noise(scaled_coords + vec2<i32>(10, 10), time).x;
    
    // Shared noise component for monochromatic grain (high correlation = more film-like)
    let shared_noise = (noise_r + noise_g + noise_b) / 3.0;
    
    let final_noise_r = mix(noise_r, shared_noise, color_correlation);
    let final_noise_g = mix(noise_g, shared_noise, color_correlation);
    let final_noise_b = mix(noise_b, shared_noise, color_correlation);
    
    let grain = vec3<f32>(final_noise_r, final_noise_g, final_noise_b) * amount * luma_scale;
    
    return clamp(color + grain, vec3<f32>(0.0), vec3<f32>(1.0));
}
