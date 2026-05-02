@group(0) @binding(0)
var<storage, read_write> pixels: array<f32>;

// Config offsets injected as compilation uniforms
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
}

var<push_constant> pc: PushConstants;

// Deterministic Pseudo-Random Noise Generator for GPU
fn random(st: vec2<f32>) -> f32 {
    return fract(sin(dot(st.xy, vec2<f32>(12.9898, 78.233))) * 43758.5453123) * 2.0 - 1.0;
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let index = global_id.x * 4u;
    
    // Bounds check protects our GPU memory
    if (index + 3u >= arrayLength(&pixels)) {
        return;
    }

    var r = pixels[index];
    var g = pixels[index + 1u];
    var b = pixels[index + 2u];
    
    // Coordinates
    let x = f32(global_id.x % u32(pc.width));
    let y = f32(global_id.x / u32(pc.width));
    let cx = pc.width / 2.0;
    let cy = pc.height / 2.0;

    // 1. Shadows / Highlights (Curve Mapping)
    let luminance = 0.299 * r + 0.587 * g + 0.114 * b;
    if (luminance < 0.2) { 
        let lift = pc.shadow_lift * (0.2 - luminance);
        r = r + lift; g = g + lift; b = b + lift;
    } else if (luminance > 0.8) {
        let rolloff = pc.highlight_rolloff * (luminance - 0.8);
        r = r - rolloff; g = g - rolloff; b = b - rolloff;
    }

    // 2. Continuous Bezier Tone Curve (LUT evaluation on GPU is just inline math)
    if (abs(pc.curves_midpoint - 0.5) > 0.01) {
        let curve = pc.curves_midpoint * 2.0;
        r = pow(r, 1.0 / curve);
        g = pow(g, 1.0 / curve);
        b = pow(b, 1.0 / curve);
    }

    // 3. Vignetting Falloff Masking
    if (pc.vignette_amount > 0.0) {
        let dist = length(vec2<f32>(x - cx, y - cy));
        let max_dist = length(vec2<f32>(cx, cy));
        let falloff = clamp(dist / max_dist, 0.0, 1.0);
        let mask = 1.0 - (falloff * falloff * pc.vignette_amount);
        r = r * mask; g = g * mask; b = b * mask;
    }
    
    // 4. Simulated ISO Film Grain Overlay
    if (pc.grain_amount > 0.0) {
        let noise = random(vec2<f32>(x, y));
        let grain = noise * 0.15 * pc.grain_amount; // Scaled for normalized space
        r = r + grain; g = g + grain; b = b + grain;
    }
    
    // 5. Nostalgic Light Leaks (Anamorphic Edge Emulation)
    if (pc.light_leak_intensity > 0.0) {
        let leak_factor = pow(1.0 - (x / pc.width), 2.0);
        r = r + (0.98 * leak_factor * pc.light_leak_intensity);
        g = g + (0.31 * leak_factor * pc.light_leak_intensity);
    }
    
    // Write back securely out to VRAM
    pixels[index] = clamp(r, 0.0, 1.0);
    pixels[index + 1u] = clamp(g, 0.0, 1.0);
    pixels[index + 2u] = clamp(b, 0.0, 1.0);
}
