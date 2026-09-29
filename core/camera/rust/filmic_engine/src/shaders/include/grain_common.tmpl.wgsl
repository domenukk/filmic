/*! ---
name: grain_common
description: "Shared luminance, PCG PRNG, Box-Muller Gaussian noise, and silver-halide film grain"
--- */

const LUMINANCE_COEFF: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);
const PCG_PRIME_X: u32 = 1597334677u;
const PCG_PRIME_Y: u32 = 3812015801u;
const PCG_MUL_1: u32 = 0xed5ad4bbu;
const PCG_MUL_2: u32 = 0xac4c1b51u;
const PCG_MUL_3: u32 = 0x31848babu;
const PCG_NORM_DIVISOR: f32 = f32(0xffffffffu);
const BOX_MULLER_MIN_U1: f32 = 1e-6;
const TWO_PI: f32 = 6.28318530718;
const GRAIN_MIDTONE_CENTER: f32 = 0.35;
const GRAIN_MIDTONE_SHARPNESS: f32 = 3.5;
const GRAIN_SHADOW_FLOOR: f32 = 0.15;
const GRAIN_SHADOW_CUTOFF: f32 = 0.15;
const GRAIN_BLUE_CHANNEL_OFFSET: vec2<i32> = vec2<i32>(10, 10);
const INV_SQRT_THREE: f32 = 0.57735027;
const GRAIN_COARSE_ENERGY_COMP: f32 = 1.35;
const GRAIN_AMPLITUDE_SCALE: f32 = 0.42;
const GRAIN_LINEAR_PORTION: f32 = 0.35;
const GRAIN_QUADRATIC_PORTION: f32 = 0.65;

fn get_luma(c: vec3<f32>) -> f32 {
    return dot(c, LUMINANCE_COEFF);
}

fn random(coords: vec2<i32>, time: f32) -> f32 {
    // Use prime multipliers to prevent diagonal coordinate correlation patterns (cross-hatching)
    var u = u32(coords.x) * PCG_PRIME_X ^ u32(coords.y) * PCG_PRIME_Y ^ bitcast<u32>(time);
    u = u * PCG_MUL_1;
    u = u ^ (u >> 11u);
    u = u * PCG_MUL_2;
    u = u ^ (u >> 15u);
    u = u * PCG_MUL_3;
    u = u ^ (u >> 14u);
    return f32(u) / PCG_NORM_DIVISOR;
}

fn gaussian_noise(coords: vec2<i32>, time: f32) -> vec2<f32> {
    let u1 = max(random(coords, time), BOX_MULLER_MIN_U1);
    let u2 = random(coords + vec2<i32>(1, 1), time);
    let r = sqrt(-2.0 * log(u1));
    let theta = TWO_PI * u2;
    return vec2<f32>(r * cos(theta), r * sin(theta));
}

// Improved film grain response curve based on real silver halide behavior:
// - Grain is strongest in midtones (density ~0.5)
// - Present in shadows (unexposed film base has some grain)
// - Absent in pure highlights (fully exposed, no grain structure visible)
// - Asymmetric: shadows have more grain than equivalent highlights
fn grain_luma_curve(luma: f32) -> f32 {
    let x = luma - GRAIN_MIDTONE_CENTER;
    let midtone_grain = exp(-x * x * GRAIN_MIDTONE_SHARPNESS);
    let shadow_floor = GRAIN_SHADOW_FLOOR * (1.0 - smoothstep(0.0, GRAIN_SHADOW_CUTOFF, luma));
    return midtone_grain + shadow_floor;
}

fn sample_smooth_gaussian(pos: vec2<f32>, time: f32) -> vec2<f32> {
    let base = vec2<i32>(floor(pos));
    let frac = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), fract(pos));
    let n00 = gaussian_noise(base, time);
    let n10 = gaussian_noise(base + vec2<i32>(1, 0), time);
    let n01 = gaussian_noise(base + vec2<i32>(0, 1), time);
    let n11 = gaussian_noise(base + vec2<i32>(1, 1), time);
    return mix(mix(n00, n10, frac.x), mix(n01, n11, frac.x), frac.y);
}

fn apply_film_grain(
    color: vec3<f32>,
    coords: vec2<i32>,
    amount: f32,
    roughness: f32,
    color_correlation: f32,
    time: f32
) -> vec3<f32> {
    if (amount <= 0.0) {
        return color;
    }
    let luma = get_luma(color);

    let fine_rg = gaussian_noise(coords, time);
    let fine_b = gaussian_noise(coords + GRAIN_BLUE_CHANNEL_OFFSET, time).x;
    let clump_scale = clamp(1.0 / (1.0 + roughness * 1.35), 0.22, 1.0);
    let coarse_pos = vec2<f32>(coords) * clump_scale;
    let coarse_rg = sample_smooth_gaussian(coarse_pos, time) * GRAIN_COARSE_ENERGY_COMP;
    let coarse_b =
        sample_smooth_gaussian(coarse_pos + vec2<f32>(GRAIN_BLUE_CHANNEL_OFFSET), time).x
        * GRAIN_COARSE_ENERGY_COMP;

    let clump_mix = clamp(roughness * 0.55, 0.0, 0.88);
    let noise_r = mix(fine_rg.x, coarse_rg.x, clump_mix);
    let noise_g = mix(fine_rg.y, coarse_rg.y, clump_mix);
    let noise_b = mix(fine_b, coarse_b, clump_mix);

    let luma_scale = grain_luma_curve(luma);
    let shared_noise = (noise_r + noise_g + noise_b) * INV_SQRT_THREE;
    let independent = vec3<f32>(noise_r, noise_g, noise_b);
    let final_noise = mix(independent, vec3<f32>(shared_noise), vec3<f32>(color_correlation));
    let effective_amount =
        amount * (GRAIN_LINEAR_PORTION + GRAIN_QUADRATIC_PORTION * clamp(amount, 0.0, 1.0));
    let grain = final_noise * (effective_amount * luma_scale * GRAIN_AMPLITUDE_SCALE);

    return clamp(color + grain, vec3<f32>(0.0), vec3<f32>(1.0));
}
