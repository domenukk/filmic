fn random(coords: vec2<i32>, time: f32) -> f32 {
    var u = u32(coords.x) ^ u32(coords.y) ^ bitcast<u32>(time);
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

fn grain_luma_curve(luma: f32) -> f32 {
    let x = luma - 0.5;
    return exp(-x * x * 4.0);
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
    
    let shared_noise = (noise_r + noise_g + noise_b) / 3.0;
    
    let final_noise_r = mix(noise_r, shared_noise, color_correlation);
    let final_noise_g = mix(noise_g, shared_noise, color_correlation);
    let final_noise_b = mix(noise_b, shared_noise, color_correlation);
    
    let grain = vec3<f32>(final_noise_r, final_noise_g, final_noise_b) * amount * luma_scale;
    
    return clamp(color + grain, vec3<f32>(0.0), vec3<f32>(1.0));
}
