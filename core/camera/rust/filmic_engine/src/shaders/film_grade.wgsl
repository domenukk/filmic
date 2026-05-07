@group(0) @binding(__BINDING_INPUT__)
var<storage, read_write> pixels: array<f32>;

// Config offsets injected as compilation uniforms
const curves_midpoint: f32 = 0.5;
const vignette_amount: f32 = 0.5;
const grain_amount: f32 = 0.2;
const light_leak_intensity: f32 = 0.0;
const hdr_intensity: f32 = 0.0;
const shadow_lift: f32 = 0.0;
const highlight_rolloff: f32 = 0.0;

const width: f32 = 800.0;
const height: f32 = 600.0;

const LUMINANCE_COEFF: vec3<f32> = vec3<f32>(0.299, 0.587, 0.114);
const PRNG_A: vec2<f32> = vec2<f32>(12.9898, 78.233);
const PRNG_B: f32 = 43758.5453123;

// Deterministic Pseudo-Random Noise Generator for GPU
fn random(st: vec2<f32>) -> f32 {
    return fract(sin(dot(st.xy, PRNG_A)) * PRNG_B) * 2.0 - 1.0;
}

fn apply_hdr(color: vec3<f32>, intensity: f32) -> vec3<f32> {
    if (intensity <= 0.0) {
        return color;
    }
    let luminance = dot(color, LUMINANCE_COEFF);
    let mid_gray = 0.5;
    let diff = luminance - mid_gray;
    let compressed = mid_gray + (diff / (1.0 + abs(diff) * 2.55)) * (1.0 - intensity * 0.5);
    let ratio = compressed / max(luminance, 0.001);
    return color * ratio;
}

fn apply_aces(color: vec3<f32>, lift: f32, rolloff: f32) -> vec3<f32> {
    let luminance = dot(color, LUMINANCE_COEFF);
    var x_param = luminance;
    if (lift > 0.0) {
        x_param = x_param + lift * pow(1.0 - luminance, 3.0);
    }
    if (rolloff > 0.0) {
        x_param = x_param * (1.0 - rolloff * pow(luminance, 3.0));
    }

    let aces_a = 2.51;
    let aces_b = 0.03;
    let aces_c = 2.43;
    let aces_d = 0.59;
    let aces_e = 0.14;
    let aces = clamp((x_param * (aces_a * x_param + aces_b)) / (x_param * (aces_c * x_param + aces_d) + aces_e), 0.0, 1.0);

    let ratio = select(aces / luminance, 1.0, luminance <= 0.0);
    return color * ratio;
}

fn apply_bezier_curve(color: vec3<f32>, midpoint: f32) -> vec3<f32> {
    if (abs(midpoint - 0.5) <= 0.01) {
        return color;
    }
    
    let k = midpoint / max(1.0 - midpoint, 0.001);
    
    let condition = color < vec3<f32>(0.5);
    
    let toe = 0.5 * pow(2.0 * color, vec3<f32>(k));
    let shoulder = 1.0 - 0.5 * pow(2.0 * (1.0 - color), vec3<f32>(k));
    
    return select(shoulder, toe, condition);
}

fn apply_vignette(color: vec3<f32>, coords: vec2<f32>, amount: f32) -> vec3<f32> {
    if (amount <= 0.0) {
        return color;
    }
    let cx = width / 2.0;
    let cy = height / 2.0;
    let dist = length(coords - vec2<f32>(cx, cy));
    let max_dist = length(vec2<f32>(cx, cy));
    let falloff = clamp(dist / max_dist, 0.0, 1.0);
    let mask = 1.0 - (falloff * falloff * amount);
    return color * mask;
}

fn apply_grain(color: vec3<f32>, coords: vec2<f32>, amount: f32) -> vec3<f32> {
    if (amount <= 0.0) {
        return color;
    }
    let luminance = dot(color, LUMINANCE_COEFF);
    let noise = random(coords);
    
    // Bell curve for grain visibility (max at 0.5 luminance)
    let grain_scale = max(0.0, 1.0 - 4.0 * (luminance - 0.5) * (luminance - 0.5));
    
    let grain = noise * 0.15 * amount * grain_scale;
    return color + vec3<f32>(grain);
}

fn apply_light_leak(color: vec3<f32>, coords: vec2<f32>, intensity: f32) -> vec3<f32> {
    if (intensity <= 0.0) {
        return color;
    }
    let leak_factor = pow(1.0 - (coords.x / width), 2.0);
    return color + vec3<f32>(0.98 * leak_factor * intensity, 0.31 * leak_factor * intensity, 0.0);
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let index = global_id.x * 4u;
    
    // Bounds check protects our GPU memory
    if (index + 3u >= arrayLength(&pixels)) {
        return;
    }

    var color = vec3<f32>(pixels[index], pixels[index + 1u], pixels[index + 2u]);
    
    let x = f32(global_id.x % u32(width));
    let y = f32(global_id.x / u32(width));
    let coords = vec2<f32>(x, y);

    // Apply effects in order
    color = apply_hdr(color, hdr_intensity);
    color = apply_aces(color, shadow_lift, highlight_rolloff);
    color = apply_bezier_curve(color, curves_midpoint);
    color = apply_vignette(color, coords, vignette_amount);
    color = apply_grain(color, coords, grain_amount);
    color = apply_light_leak(color, coords, light_leak_intensity);
    
    // Write back securely out to VRAM
    pixels[index] = clamp(color.r, 0.0, 1.0);
    pixels[index + 1u] = clamp(color.g, 0.0, 1.0);
    pixels[index + 2u] = clamp(color.b, 0.0, 1.0);
}
