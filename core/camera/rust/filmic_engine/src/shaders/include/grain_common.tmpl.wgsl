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
const GRAIN_PARABOLIC_PEAK_FACTOR: f32 = 4.0;
const GRAIN_COARSE_ENERGY_COMP: f32 = 1.35;
const GRAIN_AMPLITUDE_SCALE: f32 = 0.42;
const GRAIN_LINEAR_PORTION: f32 = 0.35;
const GRAIN_QUADRATIC_PORTION: f32 = 0.65;
const GRAIN_ROUGHNESS_SCALE: f32 = 1.35;
const GRAIN_MIN_CLUMP_SCALE: f32 = 0.22;
const GRAIN_CLUMP_MIX_FACTOR: f32 = 0.55;
const GRAIN_MAX_CLUMP_MIX: f32 = 0.88;
const GRAIN_DYE_DISPERSION_RED: f32 = 1.02;
const GRAIN_DYE_DISPERSION_GREEN: f32 = 1.00;
const GRAIN_DYE_DISPERSION_BLUE: f32 = 0.98;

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

// Authentic silver-halide parabolic tonal distribution curve: W(L) = 4 * L * (1 - L).
// Concentrates crystal clumping in midtones (peak at L = 0.5, W(0.5) = 1.0)
// with smooth natural quadratic roll-off in shadows and highlights.
fn grain_luma_curve(luma: f32) -> f32 {
    let l = clamp(luma, 0.0, 1.0);
    return GRAIN_PARABOLIC_PEAK_FACTOR * l * (1.0 - l);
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

    // Authentic monochromatic silver-halide crystal density:
    // Physical metallic silver crystals attenuate light monochromatically.
    let fine_noise = gaussian_noise(coords, time).x;
    let clump_scale = clamp(1.0 / (1.0 + roughness * GRAIN_ROUGHNESS_SCALE), GRAIN_MIN_CLUMP_SCALE, 1.0);
    let coarse_pos = vec2<f32>(coords) * clump_scale;
    let coarse_noise = sample_smooth_gaussian(coarse_pos, time).x * GRAIN_COARSE_ENERGY_COMP;

    let clump_mix = clamp(roughness * GRAIN_CLUMP_MIX_FACTOR, 0.0, GRAIN_MAX_CLUMP_MIX);
    let mono_noise = mix(fine_noise, coarse_noise, clump_mix);

    let luma_scale = grain_luma_curve(luma);

    // Subtle organic warm dye cloud dispersion without independent green noise:
    // Red layer is gently warmed, green is pure monochromatic, blue is slightly cooled.
    let warm_dispersion = vec3<f32>(
        mono_noise * GRAIN_DYE_DISPERSION_RED,
        mono_noise * GRAIN_DYE_DISPERSION_GREEN,
        mono_noise * GRAIN_DYE_DISPERSION_BLUE
    );
    let clamped_correlation = clamp(color_correlation, 0.0, 1.0);
    let final_noise = mix(warm_dispersion, vec3<f32>(mono_noise), clamped_correlation);

    let effective_amount =
        amount * (GRAIN_LINEAR_PORTION + GRAIN_QUADRATIC_PORTION * clamp(amount, 0.0, 1.0));
    let grain = final_noise * (effective_amount * luma_scale * GRAIN_AMPLITUDE_SCALE);

    return clamp(color + grain, vec3<f32>(0.0), vec3<f32>(1.0));
}
