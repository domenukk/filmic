/*! ---
name: grain_common
description: "Shared luminance weights, angular constants, monochrome contrast filters, 0-ULP PCG32/Wellons integer PRNG, and 4-sample Irwin-Hall Hermite lattice noise"
--- */

const LUMA_R: f32 = 0.2126;
const LUMA_G: f32 = 0.7152;
const LUMA_B: f32 = 0.0722;
const LUMINANCE_COEFF: vec3<f32> = vec3<f32>(LUMA_R, LUMA_G, LUMA_B);

const PI: f32 = 3.14159265359;
const DEG_TO_RAD: f32 = 0.01745329252;
const FULL_CIRCLE_DEG: f32 = 360.0;

const MONO_FILTER_NONE: i32 = 0;
const MONO_FILTER_YELLOW: i32 = 1;
const MONO_FILTER_ORANGE: i32 = 2;
const MONO_FILTER_RED: i32 = 3;
const MONO_FILTER_GREEN: i32 = 4;

const MONO_WEIGHTS_NONE: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);
const MONO_WEIGHTS_YELLOW: vec3<f32> = vec3<f32>(0.2341899, 0.7263927, 0.0394174);
const MONO_WEIGHTS_ORANGE: vec3<f32> = vec3<f32>(0.434059, 0.553116, 0.012825);
const MONO_WEIGHTS_RED: vec3<f32> = vec3<f32>(0.6103858, 0.3761317, 0.0134825);
const MONO_WEIGHTS_GREEN: vec3<f32> = vec3<f32>(0.0693607, 0.8698495, 0.0607898);

const PCG_PRIME_X: u32 = 1597334677u;
const PCG_PRIME_Y: u32 = 3812015801u;
const PCG_STATE_MUL: u32 = 747796405u;
const PCG_STATE_INC: u32 = 2891336453u;
const WELLONS_MIX_A: u32 = 0x7feb352du;
const WELLONS_MIX_B: u32 = 0x846ca68bu;
const INV_24BIT_FLOAT: f32 = 1.0 / 16777216.0;
const IRWIN_HALL_4_SCALE: f32 = 1.7320508;
const MAX_SCALED_SEED_F32: f32 = 2147483520.0;

const IH_SALT_0: u32 = 0xa341316cu;
const IH_SALT_1: u32 = 0xc8013ea4u;
const IH_SALT_2: u32 = 0xad90777du;
const IH_SALT_3: u32 = 0x7e95761eu;
const PREVIEW_IH_BYTE_MASK: u32 = 0xFFu;
const PREVIEW_IH_MEAN: f32 = 510.0;
// Exact 1 / sqrt(4 * (256^2 - 1) / 12) = 1 / sqrt(21845) for 4 packed 8-bit uniforms.
const PREVIEW_IH_INV_STD: f32 = 0.006765875;

fn select_f32(false_val: f32, true_val: f32, cond: bool) -> f32 {
    if (cond) {
        return true_val;
    } else {
        return false_val;
    }
}

fn get_luma(c: vec3<f32>) -> f32 {
    return dot(c, LUMINANCE_COEFF);
}

fn mono_contrast_filter_weights(filter_id: i32) -> vec3<f32> {
    if (filter_id == MONO_FILTER_YELLOW) {
        return MONO_WEIGHTS_YELLOW;
    }
    if (filter_id == MONO_FILTER_ORANGE) {
        return MONO_WEIGHTS_ORANGE;
    }
    if (filter_id == MONO_FILTER_RED) {
        return MONO_WEIGHTS_RED;
    }
    if (filter_id == MONO_FILTER_GREEN) {
        return MONO_WEIGHTS_GREEN;
    }
    return MONO_WEIGHTS_NONE;
}

fn apply_mono_contrast_luma(color: vec3<f32>, filter_id: i32) -> f32 {
    return dot(color, mono_contrast_filter_weights(filter_id));
}

fn pcg_hash_u32(input: u32) -> u32 {
    var s = input * PCG_STATE_MUL + PCG_STATE_INC;
    s = s ^ (s >> 16u);
    s = s * WELLONS_MIX_A;
    s = s ^ (s >> 15u);
    s = s * WELLONS_MIX_B;
    return s ^ (s >> 16u);
}

fn u32_to_unit_f32_exact(h: u32) -> f32 {
    return f32(h >> 8u) * INV_24BIT_FLOAT;
}

fn grain_time_to_seed_u32(time_sec: f32) -> u32 {
    let scaled = clamp(time_sec * 1000.0, -MAX_SCALED_SEED_F32, MAX_SCALED_SEED_F32);
    return bitcast<u32>(i32(round(scaled)));
}

fn hash_lattice_2d_u32(coords: vec2<i32>, seed_u32: u32) -> u32 {
    let ux = bitcast<u32>(coords.x) * PCG_PRIME_X;
    let uy = bitcast<u32>(coords.y) * PCG_PRIME_Y;
    return pcg_hash_u32(ux ^ uy ^ seed_u32);
}

fn irwin_hall_normal_u32(coords: vec2<i32>, seed_u32: u32) -> f32 {
    let base = hash_lattice_2d_u32(coords, seed_u32);
    let u0 = u32_to_unit_f32_exact(pcg_hash_u32(base ^ IH_SALT_0));
    let u1 = u32_to_unit_f32_exact(pcg_hash_u32(base ^ IH_SALT_1));
    let u2 = u32_to_unit_f32_exact(pcg_hash_u32(base ^ IH_SALT_2));
    let u3 = u32_to_unit_f32_exact(pcg_hash_u32(base ^ IH_SALT_3));
    return ((u0 + u1) + (u2 + u3) - 2.0) * IRWIN_HALL_4_SCALE;
}

fn sample_smooth_gaussian_u32(pos: vec2<f32>, seed_u32: u32) -> f32 {
    let base = vec2<i32>(floor(pos));
    let frac = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), pos - floor(pos));
    let n00 = irwin_hall_normal_u32(base, seed_u32);
    let n10 = irwin_hall_normal_u32(base + vec2<i32>(1, 0), seed_u32);
    let n01 = irwin_hall_normal_u32(base + vec2<i32>(0, 1), seed_u32);
    let n11 = irwin_hall_normal_u32(base + vec2<i32>(1, 1), seed_u32);
    return mix(mix(n00, n10, frac.x), mix(n01, n11, frac.x), frac.y);
}

fn preview_irwin_hall_normal_u32(coords: vec2<i32>, seed_u32: u32) -> f32 {
    let h = hash_lattice_2d_u32(coords, seed_u32);
    let sum_bytes = f32(h & PREVIEW_IH_BYTE_MASK)
        + f32((h >> 8u) & PREVIEW_IH_BYTE_MASK)
        + f32((h >> 16u) & PREVIEW_IH_BYTE_MASK)
        + f32(h >> 24u);
    return (sum_bytes - PREVIEW_IH_MEAN) * PREVIEW_IH_INV_STD;
}

fn sample_smooth_gaussian_preview_u32(pos: vec2<f32>, seed_u32: u32) -> f32 {
    let base = vec2<i32>(floor(pos));
    let frac = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), pos - floor(pos));
    let n00 = preview_irwin_hall_normal_u32(base, seed_u32);
    let n10 = preview_irwin_hall_normal_u32(base + vec2<i32>(1, 0), seed_u32);
    let n01 = preview_irwin_hall_normal_u32(base + vec2<i32>(0, 1), seed_u32);
    let n11 = preview_irwin_hall_normal_u32(base + vec2<i32>(1, 1), seed_u32);
    return mix(mix(n00, n10, frac.x), mix(n01, n11, frac.x), frac.y);
}
