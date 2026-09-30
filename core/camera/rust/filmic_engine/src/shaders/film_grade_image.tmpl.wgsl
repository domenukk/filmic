/*! ---
name: film_grade_image
description: "Full Filmic color science, NLM denoise, AgX/ACES/Reinhard tonemapping, 3D LUT, and film grain compute pipeline"
params:
  - PREVIEW = bool := false
  - SPECIALIZED = bool := false
  - SPEC_LOG_MODE = i32 := 0
  - SPEC_LUT_ENABLED = i32 := 0
  - SPEC_TONEMAP_MODE = i32 := 0
  - SPEC_IS_RAW = i32 := 1
  - BUFFER_MODE = bool := false
test-matrix:
  - { PREVIEW: false, SPECIALIZED: false, BUFFER_MODE: false }
  - { PREVIEW: true, SPECIALIZED: false, BUFFER_MODE: false }
  - { PREVIEW: false, SPECIALIZED: true, SPEC_LUT_ENABLED: 1, BUFFER_MODE: false }
  - { PREVIEW: false, SPECIALIZED: false, BUFFER_MODE: true }
  - { PREVIEW: true, SPECIALIZED: false, BUFFER_MODE: true }
--- */

//!include "./include/push_constants.tmpl.wgsl"
//!include "./include/grain_common.tmpl.wgsl"
//!include "./include/color_science.tmpl.wgsl"

alias RgbaPixel = vec4<f32>;

const WG_WIDTH: u32 = 16u;
const WG_HEIGHT: u32 = 8u;
const WG_THREADS: u32 = WG_WIDTH * WG_HEIGHT;
const SHARED_APRON: i32 = 3;
const SHARED_TILE_WIDTH: u32 = 22u;
const SHARED_TILE_HEIGHT: u32 = 14u;
const SHARED_TILE_ELEMENTS: u32 = SHARED_TILE_WIDTH * SHARED_TILE_HEIGHT;
const DEFAULT_LUT_DIM: u32 = 33u;
const OPAQUE_ALPHA: f32 = 1.0;

//!if BUFFER_MODE
@group(0) @binding(0) var<storage, read> input_pixels: array<RgbaPixel>;
@group(0) @binding(1) var<storage, read_write> output_pixels: array<RgbaPixel>;
@group(0) @binding(2) var<storage, read> lut_pixels: array<RgbaPixel>;
@group(0) @binding(3) var<storage, read> blurred_pixels: array<RgbaPixel>;
//!else
@group(0) @binding(0) var input_tex: texture_2d<f32>;
@group(0) @binding(1) var output_tex: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var lut_tex: texture_3d<f32>;
@group(0) @binding(3) var lut_samp: sampler;
@group(0) @binding(4) var blurred_tex: texture_2d<f32>;
//!endif

struct FilmSimUniforms {
    color_matrix: mat4x4<f32>,
    saturation: f32,
    tile_offset_x: f32,
    tile_offset_y: f32,
    packed_full_dims: u32,
};
//!if BUFFER_MODE
@group(0) @binding(4) var<uniform> film_sim: FilmSimUniforms;
//!else
@group(0) @binding(5) var<uniform> film_sim: FilmSimUniforms;

//!if PREVIEW
@group(0) @binding(6) var input_samp: sampler;
//!endif
//!endif

fn get_global_coords(coords: vec2<i32>) -> vec2<i32> {
    return coords + vec2<i32>(i32(film_sim.tile_offset_x), i32(film_sim.tile_offset_y));
}

fn get_full_frame_dims() -> vec2<f32> {
    if (film_sim.packed_full_dims != 0u) {
        let fw = f32(film_sim.packed_full_dims & 0xFFFFu);
        let fh = f32((film_sim.packed_full_dims >> 16u) & 0xFFFFu);
        return vec2<f32>(fw, fh);
    }
    return vec2<f32>(pc.width, pc.height);
}

//!if SPECIALIZED
fn active_log_mode() -> i32 { return SPEC_LOG_MODE; }
fn active_lut_enabled() -> i32 { return SPEC_LUT_ENABLED; }
fn active_tonemap_mode() -> i32 { return SPEC_TONEMAP_MODE; }
fn active_is_raw() -> i32 { return SPEC_IS_RAW; }
//!else
fn active_log_mode() -> i32 { return pc_log_mode(); }
fn active_lut_enabled() -> i32 { return pc_lut_enabled(); }
fn active_tonemap_mode() -> i32 { return pc_tonemap_mode(); }
fn active_is_raw() -> i32 { return pc_is_raw(); }
//!endif

fn get_pixel_color(coords: vec2<i32>) -> vec3<f32> {
//!if BUFFER_MODE
    let max_c = vec2<i32>(i32(pc.width) - 1, i32(pc.height) - 1);
    let c = clamp(coords, vec2<i32>(0), max_c);
    return input_pixels[u32(c.y) * u32(pc.width) + u32(c.x)].rgb;
//!else
    return textureLoad(input_tex, coords, 0).rgb;
//!endif
}

fn get_blurred_pixel_color(coords: vec2<i32>) -> vec3<f32> {
//!if BUFFER_MODE
    let max_c = vec2<i32>(i32(pc.width) - 1, i32(pc.height) - 1);
    let bc = clamp(coords, vec2<i32>(0), max_c);
    return blurred_pixels[u32(bc.y) * u32(pc.width) + u32(bc.x)].rgb;
//!elif PREVIEW
    let uv = (vec2<f32>(coords) + 0.5) / vec2<f32>(pc.width, pc.height);
    return textureSampleLevel(blurred_tex, input_samp, uv, 0.0).rgb;
//!else
    return textureLoad(blurred_tex, coords, 0).rgb;
//!endif
}

fn get_pixel_color_bilinear(uv: vec2<f32>) -> vec3<f32> {
    let coords = uv * get_full_frame_dims() - vec2<f32>(film_sim.tile_offset_x, film_sim.tile_offset_y) - 0.5;
    let f = fract(coords);
    let i = vec2<i32>(floor(coords));

    let max_coords = vec2<i32>(i32(pc.width - 1.0), i32(pc.height - 1.0));
    let c00 = get_pixel_color(clamp(i, vec2<i32>(0, 0), max_coords));
    let c10 = get_pixel_color(clamp(i + vec2<i32>(1, 0), vec2<i32>(0, 0), max_coords));
    let c01 = get_pixel_color(clamp(i + vec2<i32>(0, 1), vec2<i32>(0, 0), max_coords));
    let c11 = get_pixel_color(clamp(i + vec2<i32>(1, 1), vec2<i32>(0, 0), max_coords));

    let c0 = mix(c00, c10, f.x);
    let c1 = mix(c01, c11, f.x);
    return mix(c0, c1, f.y);
}

const CA_SHIFT_SCALE: f32 = 0.01;

fn apply_chromatic_aberration_correction(coords: vec2<i32>, color: vec3<f32>, center_luma: f32) -> vec3<f32> {
    if (pc.chromatic_aberration_amount <= 0.0) {
        return color;
    }
    let uv = (vec2<f32>(get_global_coords(coords)) + 0.5) / get_full_frame_dims();
    let center = vec2<f32>(0.5, 0.5);
    let offset = uv - center;
    let dist = length(offset);

    let shift = pc.chromatic_aberration_amount * dist * CA_SHIFT_SCALE;
    let uv_r = uv + offset * shift;
    let uv_b = uv - offset * shift;

    let r = get_pixel_color_bilinear(uv_r).r;
    let b = get_pixel_color_bilinear(uv_b).b;

    return vec3<f32>(r, color.g, b);
}

fn shared_pixel_color(local_coords: vec2<i32>, offset: vec2<i32>) -> vec3<f32> {
    return shared_pixels[local_coords.y + offset.y][local_coords.x + offset.x].rgb;
}

const CAS_MIN_CONTRAST: f32 = 1e-5;
const CAS_WEIGHT_SCALE: f32 = -0.125;
const CAS_NEIGHBOR_COUNT: f32 = 4.0;

fn apply_cas_sharpening(coords: vec2<i32>, color: vec3<f32>, sharpening: f32, size: vec2<i32>) -> vec3<f32> {
    if (sharpening <= 0.0) {
        return color;
    }
    let local_coords = vec2<i32>(coords.x % i32(WG_WIDTH), coords.y % i32(WG_HEIGHT)) + SHARED_APRON;
    let a = shared_pixel_color(local_coords, vec2<i32>(0, -1));
    let b = shared_pixel_color(local_coords, vec2<i32>(-1, 0));
    let d = shared_pixel_color(local_coords, vec2<i32>(1, 0));
    let e = shared_pixel_color(local_coords, vec2<i32>(0, 1));
    let mn = min(min(a, b), min(d, e));
    let mx = max(max(a, b), max(d, e));
    let amp = clamp(min(mn, 1.0 - mx) / max(mx - mn, vec3<f32>(CAS_MIN_CONTRAST)), vec3<f32>(0.0), vec3<f32>(1.0));
    let w = sqrt(amp) * (CAS_WEIGHT_SCALE * sharpening);
    return (color + (a + b + d + e) * w) / (1.0 + CAS_NEIGHBOR_COUNT * w);
}

fn get_lut_dims() -> vec3<i32> {
//!if BUFFER_MODE
    return vec3<i32>(i32(DEFAULT_LUT_DIM), i32(DEFAULT_LUT_DIM), i32(DEFAULT_LUT_DIM));
//!else
    return vec3<i32>(textureDimensions(lut_tex, 0));
//!endif
}

fn load_lut_texel(c: vec3<i32>) -> vec3<f32> {
//!if BUFFER_MODE
    let idx = (u32(c.z) * DEFAULT_LUT_DIM + u32(c.y)) * DEFAULT_LUT_DIM + u32(c.x);
    return lut_pixels[idx].rgb;
//!else
    return textureLoad(lut_tex, c, 0).rgb;
//!endif
}

fn get_input_dims() -> vec2<i32> {
//!if BUFFER_MODE
    return vec2<i32>(i32(pc.width), i32(pc.height));
//!else
    let tex_dims = textureDimensions(input_tex);
    return vec2<i32>(min(i32(pc.width), i32(tex_dims.x)), min(i32(pc.height), i32(tex_dims.y)));
//!endif
}

fn apply_lut(color_in: vec3<f32>) -> vec3<f32> {
    if (active_lut_enabled() > 0) {
        let c = clamp(color_in, vec3<f32>(0.0), vec3<f32>(1.0));
        let dims = vec3<f32>(get_lut_dims());
        let scale = dims - vec3<f32>(1.0);
        let scaled_c = c * scale;

        let base = vec3<i32>(floor(scaled_c));
        let fract_c = fract(scaled_c);

        let max_idx = vec3<i32>(dims) - vec3<i32>(1);
        let base_c = clamp(base, vec3<i32>(0), max_idx);

        let v000 = load_lut_texel(base_c);

        var c1 = vec3<i32>(0);
        var c2 = vec3<i32>(0);
        var c3 = vec3<i32>(0);

        if (fract_c.x > fract_c.y) {
            if (fract_c.y > fract_c.z) {
                c1 = vec3<i32>(1, 0, 0); c2 = vec3<i32>(1, 1, 0); c3 = vec3<i32>(1, 1, 1);
            } else if (fract_c.x > fract_c.z) {
                c1 = vec3<i32>(1, 0, 0); c2 = vec3<i32>(1, 0, 1); c3 = vec3<i32>(1, 1, 1);
            } else {
                c1 = vec3<i32>(0, 0, 1); c2 = vec3<i32>(1, 0, 1); c3 = vec3<i32>(1, 1, 1);
            }
        } else {
            if (fract_c.z > fract_c.y) {
                c1 = vec3<i32>(0, 0, 1); c2 = vec3<i32>(0, 1, 1); c3 = vec3<i32>(1, 1, 1);
            } else if (fract_c.z > fract_c.x) {
                c1 = vec3<i32>(0, 1, 0); c2 = vec3<i32>(0, 1, 1); c3 = vec3<i32>(1, 1, 1);
            } else {
                c1 = vec3<i32>(0, 1, 0); c2 = vec3<i32>(1, 1, 0); c3 = vec3<i32>(1, 1, 1);
            }
        }

        let v1 = load_lut_texel(clamp(base + c1, vec3<i32>(0), max_idx));
        let v2 = load_lut_texel(clamp(base + c2, vec3<i32>(0), max_idx));
        let v3 = load_lut_texel(clamp(base + c3, vec3<i32>(0), max_idx));

        var result = vec3<f32>(0.0);
        if (fract_c.x > fract_c.y) {
            if (fract_c.y > fract_c.z) {
                result = (1.0 - fract_c.x) * v000 + (fract_c.x - fract_c.y) * v1 + (fract_c.y - fract_c.z) * v2 + fract_c.z * v3;
            } else if (fract_c.x > fract_c.z) {
                result = (1.0 - fract_c.x) * v000 + (fract_c.x - fract_c.z) * v1 + (fract_c.z - fract_c.y) * v2 + fract_c.y * v3;
            } else {
                result = (1.0 - fract_c.z) * v000 + (fract_c.z - fract_c.x) * v1 + (fract_c.x - fract_c.y) * v2 + fract_c.y * v3;
            }
        } else {
            if (fract_c.z > fract_c.y) {
                result = (1.0 - fract_c.z) * v000 + (fract_c.z - fract_c.y) * v1 + (fract_c.y - fract_c.x) * v2 + fract_c.x * v3;
            } else if (fract_c.z > fract_c.x) {
                result = (1.0 - fract_c.y) * v000 + (fract_c.y - fract_c.z) * v1 + (fract_c.z - fract_c.x) * v2 + fract_c.x * v3;
            } else {
                result = (1.0 - fract_c.y) * v000 + (fract_c.y - fract_c.x) * v1 + (fract_c.x - fract_c.z) * v2 + fract_c.z * v3;
            }
        }
        return result;
    }
    return color_in;
}

// --- NLM-Inspired Patch-Based Denoise ---
const NLM_PATCH_SAMPLES: f32 = 5.0;
const NLM_SEARCH_RADIUS: i32 = 2;
const NLM_BASE_SIGMA: f32 = 20.0;
const NLM_DARK_SIGMA_BOOST: f32 = 40.0;
const NLM_MIN_STRENGTH: f32 = 0.001;
const NLM_SPATIAL_DENOM: f32 = 8.0;

var<workgroup> shared_pixels: array<array<RgbaPixel, SHARED_TILE_WIDTH>, SHARED_TILE_HEIGHT>;

fn compute_patch_distance(local_coords: vec2<i32>, offset: vec2<i32>, use_color: bool) -> f32 {
    let c0 = shared_pixels[local_coords.y][local_coords.x].rgb;
    let c0_off = shared_pixels[local_coords.y + offset.y][local_coords.x + offset.x].rgb;
    let c1 = shared_pixels[local_coords.y - 1][local_coords.x].rgb;
    let c1_off = shared_pixels[local_coords.y + offset.y - 1][local_coords.x + offset.x].rgb;
    let c2 = shared_pixels[local_coords.y + 1][local_coords.x].rgb;
    let c2_off = shared_pixels[local_coords.y + offset.y + 1][local_coords.x + offset.x].rgb;
    let c3 = shared_pixels[local_coords.y][local_coords.x - 1].rgb;
    let c3_off = shared_pixels[local_coords.y + offset.y][local_coords.x + offset.x - 1].rgb;
    let c4 = shared_pixels[local_coords.y][local_coords.x + 1].rgb;
    let c4_off = shared_pixels[local_coords.y + offset.y][local_coords.x + offset.x + 1].rgb;

    if (use_color) {
        let d0 = c0 - c0_off;
        let d1 = c1 - c1_off;
        let d2 = c2 - c2_off;
        let d3 = c3 - c3_off;
        let d4 = c4 - c4_off;
        return (dot(d0, d0) + dot(d1, d1) + dot(d2, d2) + dot(d3, d3) + dot(d4, d4)) / NLM_PATCH_SAMPLES;
    } else {
        let l0 = get_luma(c0) - get_luma(c0_off);
        let l1 = get_luma(c1) - get_luma(c1_off);
        let l2 = get_luma(c2) - get_luma(c2_off);
        let l3 = get_luma(c3) - get_luma(c3_off);
        let l4 = get_luma(c4) - get_luma(c4_off);
        return (l0 * l0 + l1 * l1 + l2 * l2 + l3 * l3 + l4 * l4) / NLM_PATCH_SAMPLES;
    }
}

fn apply_nlm_denoise(coords: vec2<i32>, center_color: vec3<f32>, center_luma: f32, size: vec2<i32>) -> vec3<f32> {
    var result = center_color;
    let do_chroma = pc.denoise_chroma > 0.0;
    let do_luma = pc.denoise_luma > 0.0;

    if (!do_chroma && !do_luma) {
        return result;
    }

    let luma_norm = clamp(center_luma, 0.0, 1.0);
    let base_sigma_c = (NLM_BASE_SIGMA + NLM_DARK_SIGMA_BOOST * (1.0 - luma_norm)) * max(NLM_MIN_STRENGTH, pc.denoise_chroma);
    let h2_c = 2.0 * base_sigma_c * base_sigma_c;
    let base_sigma_l = (NLM_BASE_SIGMA + NLM_DARK_SIGMA_BOOST * (1.0 - luma_norm)) * max(NLM_MIN_STRENGTH, pc.denoise_luma);
    let h2_l = 2.0 * base_sigma_l * base_sigma_l;

    var sum_color = vec3<f32>(0.0);
    var weight_color = 0.0;
    var sum_luma = 0.0;
    var weight_luma = 0.0;

    let local_coords = vec2<i32>(coords.x % i32(WG_WIDTH), coords.y % i32(WG_HEIGHT)) + SHARED_APRON;

    for (var dy: i32 = -NLM_SEARCH_RADIUS; dy <= NLM_SEARCH_RADIUS; dy++) {
        for (var dx: i32 = -NLM_SEARCH_RADIUS; dx <= NLM_SEARCH_RADIUS; dx++) {
            let offset = vec2<i32>(dx, dy);
            let n_color = shared_pixels[local_coords.y + dy][local_coords.x + dx].rgb;
            let n_luma = get_luma(n_color);

            let dist2 = f32(dx * dx + dy * dy);
            let spatial_w = exp(-dist2 / NLM_SPATIAL_DENOM);

            if (do_chroma) {
                let patch_dist = compute_patch_distance(local_coords, offset, true);
                let w = spatial_w * exp(-patch_dist / h2_c);
                sum_color += n_color * w;
                weight_color += w;
            }

            if (do_luma) {
                let patch_dist = compute_patch_distance(local_coords, offset, false);
                let w = spatial_w * exp(-patch_dist / h2_l);
                sum_luma += n_luma * w;
                weight_luma += w;
            }
        }
    }

    if (do_chroma && weight_color > 0.0) {
        let smooth_color = sum_color / weight_color;
        let smooth_luma = get_luma(smooth_color);
        result = smooth_color + vec3<f32>(center_luma - smooth_luma);
    }

    if (do_luma && weight_luma > 0.0) {
        let smooth_luma = sum_luma / weight_luma;
        let current_luma = get_luma(result);
        if (current_luma > 0.0) {
            result *= (smooth_luma / current_luma);
        } else {
            result = vec3<f32>(smooth_luma);
        }
    }

    return result;
}

// --- Clarity (local contrast enhancement via blur) ---
const CLARITY_RADIUS: i32 = 1;
const CLARITY_SPATIAL_DENOM: f32 = 2.0;

fn apply_clarity(coords: vec2<i32>, color: vec3<f32>, center_luma: f32, size: vec2<i32>) -> vec3<f32> {
    if (pc.clarity <= 0.0) {
        return color;
    }
    let local_coords = vec2<i32>(coords.x % i32(WG_WIDTH), coords.y % i32(WG_HEIGHT)) + SHARED_APRON;
    var blur_luma = 0.0;
    var total_w = 0.0;
    for (var dy: i32 = -CLARITY_RADIUS; dy <= CLARITY_RADIUS; dy++) {
        for (var dx: i32 = -CLARITY_RADIUS; dx <= CLARITY_RADIUS; dx++) {
            let n = shared_pixel_color(local_coords, vec2<i32>(dx, dy));
            let spatial_w = exp(-f32(dx * dx + dy * dy) / CLARITY_SPATIAL_DENOM);
            blur_luma += get_luma(n) * spatial_w;
            total_w += spatial_w;
        }
    }
    blur_luma /= total_w;
    let detail = center_luma - blur_luma;
    return color + vec3<f32>(pc.clarity * detail);
}

// --- Halation (warm bloom from highlights) ---
const HALATION_LUMA_THRESHOLD: f32 = 0.6;
const HALATION_STRENGTH_SCALE: f32 = 0.7;
const HALATION_GREEN_RATIO: f32 = 0.25;
const HALATION_RADIUS: i32 = 2;

fn apply_halation(coords: vec2<i32>, color: vec3<f32>) -> vec3<f32> {
    if (pc.halation_amount <= 0.0) {
        return color;
    }
    let blurred_color = get_blurred_pixel_color(coords);
    let b_excess = max(get_luma(blurred_color) - HALATION_LUMA_THRESHOLD, 0.0);

    let local_coords = vec2<i32>(coords.x % i32(WG_WIDTH), coords.y % i32(WG_HEIGHT)) + SHARED_APRON;
    var sum_excess = 0.0;
    var total_w = 0.0;
    for (var dy: i32 = -HALATION_RADIUS; dy <= HALATION_RADIUS; dy++) {
        for (var dx: i32 = -HALATION_RADIUS; dx <= HALATION_RADIUS; dx++) {
            let n_luma = get_luma(shared_pixel_color(local_coords, vec2<i32>(dx, dy)));
            let excess = max(n_luma - HALATION_LUMA_THRESHOLD, 0.0);
            let spatial_w = exp(-f32(dx * dx + dy * dy) / CLARITY_SPATIAL_DENOM);
            sum_excess += excess * spatial_w;
            total_w += spatial_w;
        }
    }
    let local_excess = sum_excess / total_w;
    let highlight_excess = max(b_excess, local_excess);
    if (highlight_excess > 0.0) {
        let bloom = highlight_excess * pc.halation_amount * HALATION_STRENGTH_SCALE;
        return vec3<f32>(color.r + bloom, color.g + bloom * HALATION_GREEN_RATIO, color.b);
    }
    return color;
}

const LOCAL_TM_RADIUS: i32 = 2;
const LOCAL_TM_SIGMA_S2: f32 = 4.0;
const LOCAL_TM_SIGMA_R2: f32 = 0.1;
const LOCAL_TM_INV_TWO_SIGMA_S2: f32 = 1.0 / (2.0 * LOCAL_TM_SIGMA_S2);
const LOCAL_TM_INV_TWO_SIGMA_R2: f32 = 1.0 / (2.0 * LOCAL_TM_SIGMA_R2);
const LOCAL_TM_EPSILON: f32 = 1e-5;

fn apply_local_tonemapping(coords: vec2<i32>, color: vec3<f32>, center_luma: f32) -> vec3<f32> {
    var sum_luma = 0.0;
    var sum_w = 0.0;
    let local_coords = vec2<i32>(coords.x % i32(WG_WIDTH), coords.y % i32(WG_HEIGHT)) + SHARED_APRON;

    for (var dy: i32 = -LOCAL_TM_RADIUS; dy <= LOCAL_TM_RADIUS; dy++) {
        for (var dx: i32 = -LOCAL_TM_RADIUS; dx <= LOCAL_TM_RADIUS; dx++) {
            let n_color = shared_pixels[local_coords.y + dy][local_coords.x + dx].rgb;
            let n_luma = get_luma(n_color);
            let dist_s = f32(dx * dx + dy * dy);
            let dist_r = n_luma - center_luma;
            let w = exp(-dist_s * LOCAL_TM_INV_TWO_SIGMA_S2 - (dist_r * dist_r) * LOCAL_TM_INV_TWO_SIGMA_R2);
            sum_luma += n_luma * w;
            sum_w += w;
        }
    }
    let base_luma = sum_luma / max(sum_w, LOCAL_TM_EPSILON);

    let compressed_base = base_luma / (1.0 + base_luma);
    let detail = center_luma / max(base_luma, LOCAL_TM_EPSILON);
    let local_mapped_luma = compressed_base * detail;

    let tonemapped_color = color * (local_mapped_luma / max(center_luma, LOCAL_TM_EPSILON));
    return mix(color, tonemapped_color, pc.local_tonemap_strength);
}

const TONEMAP_MODE_ACES: i32 = 1;
const TONEMAP_MODE_REINHARD: i32 = 2;
const LOG_MODE_ENCODE: i32 = 1;
const LOG_MODE_DECODE: i32 = 2;

fn apply_capture_effects(color_in: vec3<f32>, coords: vec2<i32>, center_luma: f32) -> vec3<f32> {
    var color = color_in;
    let hdr_contrast = 1.0 + pc.hdr_intensity;
    color = (color - 0.5) * hdr_contrast + 0.5;

    color = apply_local_tonemapping(coords, color, center_luma);

//!if SPECIALIZED
//!if SPEC_TONEMAP_MODE == 1
    color = aces_tonemap(color);
//!elif SPEC_TONEMAP_MODE == 2
    color = reinhard_tonemap(color);
//!else
    color = agx_tonemap(color);
//!endif
//!else
    let tm = active_tonemap_mode();
    if (tm == TONEMAP_MODE_ACES) {
        color = aces_tonemap(color);
    } else if (tm == TONEMAP_MODE_REINHARD) {
        color = reinhard_tonemap(color);
    } else {
        color = agx_tonemap(color);
    }
//!endif

    color = apply_s_curve(color, pc.curves_midpoint);

    return color;
}

//!if PREVIEW
const FALSE_COLOR_CRUSH_MAX: f32 = 0.12;
const FALSE_COLOR_SHADOW_MAX: f32 = 0.24;
const FALSE_COLOR_MIDTONE_CENTER: f32 = 0.48;
const FALSE_COLOR_MIDTONE_HALF_WIDTH: f32 = 0.06;
const FALSE_COLOR_SKIN_MIN: f32 = 0.64;
const FALSE_COLOR_SKIN_MAX: f32 = 0.74;
const FALSE_COLOR_SHOULDER_MAX: f32 = 0.84;
const FALSE_COLOR_HIGHLIGHT_MIN: f32 = 0.84;
const FALSE_COLOR_CRUSH_RGB: vec3<f32> = vec3<f32>(0.431, 0.118, 0.706);
const FALSE_COLOR_SHADOW_RGB: vec3<f32> = vec3<f32>(0.078, 0.353, 0.863);
const FALSE_COLOR_MIDTONE_RGB: vec3<f32> = vec3<f32>(0.118, 0.745, 0.275);
const FALSE_COLOR_SKIN_RGB: vec3<f32> = vec3<f32>(0.922, 0.569, 0.235);
const FALSE_COLOR_SHOULDER_RGB: vec3<f32> = vec3<f32>(0.941, 0.863, 0.157);
const FALSE_COLOR_HIGHLIGHT_RGB: vec3<f32> = vec3<f32>(0.922, 0.137, 0.137);

const WAVEFORM_TOP_Y: f32 = 0.8;
const WAVEFORM_HEIGHT_FRAC: f32 = 0.2;
const WAVEFORM_LINE_THICKNESS: f32 = 0.01;
const WAVEFORM_COLOR: vec3<f32> = vec3<f32>(0.0, 1.0, 0.0);

const ZEBRA_LUMA_THRESHOLD: f32 = 0.93;
const ZEBRA_TIME_SPEED: f32 = 50.0;
const ZEBRA_STRIPE_PERIOD: f32 = 20.0;
const ZEBRA_DUTY_CYCLE: f32 = 0.5;
const ZEBRA_COLOR: vec3<f32> = vec3<f32>(1.0, 0.125, 0.125);

const PEAKING_SENSITIVITY_SCALE: f32 = 0.9;
const PEAKING_COLOR_RED: i32 = 0;
const PEAKING_COLOR_GREEN: i32 = 1;
const PEAKING_COLOR_BLUE: i32 = 2;

fn apply_preview_overlays(color_in: vec3<f32>, coords: vec2<i32>, size: vec2<i32>) -> vec3<f32> {
    var color = color_in;
    if (pc_false_color_enabled() > 0) {
        let luma = get_luma(color);
        if (luma < FALSE_COLOR_CRUSH_MAX) {
            color = FALSE_COLOR_CRUSH_RGB;
        } else if (luma < FALSE_COLOR_SHADOW_MAX) {
            color = FALSE_COLOR_SHADOW_RGB;
        } else if (abs(luma - FALSE_COLOR_MIDTONE_CENTER) < FALSE_COLOR_MIDTONE_HALF_WIDTH) {
            color = FALSE_COLOR_MIDTONE_RGB;
        } else if (luma >= FALSE_COLOR_SKIN_MIN && luma <= FALSE_COLOR_SKIN_MAX) {
            color = FALSE_COLOR_SKIN_RGB;
        } else if (luma > FALSE_COLOR_SKIN_MAX && luma <= FALSE_COLOR_SHOULDER_MAX) {
            color = FALSE_COLOR_SHOULDER_RGB;
        } else if (luma > FALSE_COLOR_HIGHLIGHT_MIN) {
            color = FALSE_COLOR_HIGHLIGHT_RGB;
        } else {
            color = vec3<f32>(luma);
        }
        return color;
    }

    if (pc_waveform_enabled() > 0) {
        let uv = (vec2<f32>(coords) + 0.5) / vec2<f32>(size);
        if (uv.y > WAVEFORM_TOP_Y) {
            let luma = get_luma(color);
            let target_y = 1.0 - luma * WAVEFORM_HEIGHT_FRAC;
            if (abs(uv.y - target_y) < WAVEFORM_LINE_THICKNESS) {
                color = WAVEFORM_COLOR;
            }
        }
    }

    if (pc_zebra_stripes_enabled() > 0) {
        let luma = get_luma(color);
        if (luma > ZEBRA_LUMA_THRESHOLD) {
            let stripe = fract((f32(coords.x) + f32(coords.y) + pc.time * ZEBRA_TIME_SPEED) / ZEBRA_STRIPE_PERIOD);
            if (stripe > ZEBRA_DUTY_CYCLE) {
                color = ZEBRA_COLOR;
            }
        }
    }

    if (pc.peaking_sensitivity > 0.0) {
        let coordsL = clamp(coords + vec2<i32>(-1, 0), vec2<i32>(0), size - vec2<i32>(1));
        let coordsR = clamp(coords + vec2<i32>(1, 0), vec2<i32>(0), size - vec2<i32>(1));
        let coordsU = clamp(coords + vec2<i32>(0, -1), vec2<i32>(0), size - vec2<i32>(1));
        let coordsD = clamp(coords + vec2<i32>(0, 1), vec2<i32>(0), size - vec2<i32>(1));

        let lumaL = get_luma(get_pixel_color(coordsL));
        let lumaR = get_luma(get_pixel_color(coordsR));
        let lumaU = get_luma(get_pixel_color(coordsU));
        let lumaD = get_luma(get_pixel_color(coordsD));

        let edgeX = lumaL - lumaR;
        let edgeY = lumaU - lumaD;
        let edge = sqrt(edgeX * edgeX + edgeY * edgeY);

        if (edge > (1.0 - pc.peaking_sensitivity * PEAKING_SENSITIVITY_SCALE)) {
            let pk_color = pc_peaking_color();
            if (pk_color == PEAKING_COLOR_RED) {
                color = vec3<f32>(1.0, 0.157, 0.157);
            } else if (pk_color == PEAKING_COLOR_GREEN) {
                color = vec3<f32>(0.157, 1.0, 0.314);
            } else if (pk_color == PEAKING_COLOR_BLUE) {
                color = vec3<f32>(0.235, 0.627, 1.0);
            } else {
                color = vec3<f32>(1.0, 0.863, 0.157);
            }
        }
    }
    return color;
}
//!endif

fn process_pixel(coords: vec2<i32>) -> RgbaPixel {
    let size = get_input_dims();
    let global_coords = get_global_coords(coords);
    let uv = (vec2<f32>(global_coords) + 0.5) / get_full_frame_dims();
    var center_color = vec3<f32>(0.0);
    var center_luma = 0.0;
    let is_raw_mode = active_is_raw();
    let log_m = active_log_mode();

    if (is_raw_mode > 0) {
        let distorted_uv = apply_lens_distortion(uv, pc.lens_distortion_amount);
        center_color = get_pixel_color_bilinear(distorted_uv);
        center_color = apply_lens_shading_correction(distorted_uv, center_color);
        center_luma = get_luma(center_color);
        center_color = apply_chromatic_aberration_correction(coords, center_color, center_luma);
    } else {
        center_color = get_pixel_color(coords);
        if (log_m == LOG_MODE_DECODE) {
            center_color = invert_log_curve(center_color);
        }
        center_luma = get_luma(center_color);
    }

    center_color = apply_nlm_denoise(coords, center_color, center_luma, size);
    center_color = apply_clarity(coords, center_color, center_luma, size);
    center_color = apply_halation(coords, center_color);
    center_color = apply_cas_sharpening(coords, center_color, pc.sharpening, size);

    var color = center_color;

    if (is_raw_mode > 0 && pc.saturation > SATURATION_EPSILON && pc_mono_contrast_filter() == MONO_FILTER_NONE) {
        color = (film_sim.color_matrix * vec4<f32>(color, OPAQUE_ALPHA)).rgb;
    }

    if (log_m == LOG_MODE_ENCODE) {
        return RgbaPixel(apply_log_curve(color), OPAQUE_ALPHA);
    }
    color = apply_basic_adjustments(color);

    if (is_raw_mode > 0) {
        let current_luma = get_luma(color);
        color = apply_capture_effects(color, coords, current_luma);
        color = apply_lut(color);
    } else {
        color = apply_s_curve(color, pc.curves_midpoint);
    }

    color = apply_per_channel_curves(color);
    color = apply_hsl_selective_color(color);
    color = apply_saturation(color, pc.saturation);
    color = apply_vignette(color, uv, pc.vignette_amount);
    color = apply_split_toning(color);
    color = apply_light_leak(color, uv, pc.light_leak_intensity);
    let grain_seed_param = select(pc.time, pc.grain_seed, pc.grain_seed != 0.0);
    color = apply_film_grain(color, global_coords, pc.grain_amount, pc.grain_roughness, pc.grain_color_correlation, grain_seed_param);

    if (is_raw_mode == 0) {
        color = apply_lut(color);
    }

//!if PREVIEW
    color = apply_preview_overlays(color, coords, size);
//!endif

    return RgbaPixel(color, OPAQUE_ALPHA);
}

@compute @workgroup_size(WG_WIDTH, WG_HEIGHT, 1)
fn main(
    @builtin(global_invocation_id) global_id: vec3<u32>,
    @builtin(local_invocation_id) local_id: vec3<u32>,
    @builtin(workgroup_id) workgroup_id: vec3<u32>
) {
    let coords = vec2<i32>(global_id.xy);
    let size = get_input_dims();
    let max_c = size - vec2<i32>(1);

    let group_origin = vec2<i32>(i32(workgroup_id.x * WG_WIDTH), i32(workgroup_id.y * WG_HEIGHT));
    let local_idx = local_id.y * WG_WIDTH + local_id.x;

    for (var i: u32 = local_idx; i < SHARED_TILE_ELEMENTS; i += WG_THREADS) {
        let y = i / SHARED_TILE_WIDTH;
        let x = i % SHARED_TILE_WIDTH;
        let load_coords = clamp(group_origin + vec2<i32>(i32(x) - SHARED_APRON, i32(y) - SHARED_APRON), vec2<i32>(0), max_c);
//!if BUFFER_MODE
        shared_pixels[y][x] = input_pixels[u32(load_coords.y) * u32(pc.width) + u32(load_coords.x)];
//!else
        shared_pixels[y][x] = textureLoad(input_tex, load_coords, 0);
//!endif
    }
    workgroupBarrier();

    if (coords.x >= size.x || coords.y >= size.y) {
        return;
    }

    var color = process_pixel(coords);
    color = RgbaPixel(apply_dither(color.rgb, get_global_coords(coords)), color.a);
//!if BUFFER_MODE
    output_pixels[u32(coords.y) * u32(pc.width) + u32(coords.x)] = color;
//!else
    textureStore(output_tex, coords, color);
//!endif
}
