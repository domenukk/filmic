/*! ---
name: film_grade_image
description: "Full Filmic color science, ISO-adaptive YCbCr NLM+Wiener denoise, resolution-independent halation/clarity/LTM/Eberhard acutance, Sobotka AgX, OKLCH grading, 3D LUT, and 3-layer dye-cloud grain"
params:
  - PREVIEW = bool := false
  - SPECIALIZED = bool := false
  - SPEC_LOG_MODE = i32 := 0
  - SPEC_LUT_ENABLED = i32 := 0
  - SPEC_TONEMAP_MODE = i32 := 0
  - SPEC_IS_RAW = i32 := 1
  - BUFFER_MODE = bool := false
  - SPEC_LUT_FILTER_MODE = i32 := 0
test-matrix:
  - { PREVIEW: false, SPECIALIZED: false, BUFFER_MODE: false }
  - { PREVIEW: true, SPECIALIZED: false, BUFFER_MODE: false }
  - { PREVIEW: false, SPECIALIZED: true, SPEC_LUT_ENABLED: 1, BUFFER_MODE: false }
  - { PREVIEW: false, SPECIALIZED: false, BUFFER_MODE: true }
  - { PREVIEW: true, SPECIALIZED: false, BUFFER_MODE: true }
  - { PREVIEW: true, SPECIALIZED: true, SPEC_LOG_MODE: 0, SPEC_LUT_ENABLED: 0, SPEC_TONEMAP_MODE: 0, SPEC_IS_RAW: 0, BUFFER_MODE: false }
  - { PREVIEW: true, SPECIALIZED: true, SPEC_LOG_MODE: 0, SPEC_LUT_ENABLED: 1, SPEC_TONEMAP_MODE: 0, SPEC_IS_RAW: 0, BUFFER_MODE: false }
  - { PREVIEW: true, SPECIALIZED: true, SPEC_LOG_MODE: 0, SPEC_LUT_ENABLED: 0, SPEC_TONEMAP_MODE: 3, SPEC_IS_RAW: 0, BUFFER_MODE: false }
  - { PREVIEW: true, SPECIALIZED: true, SPEC_LOG_MODE: 0, SPEC_LUT_ENABLED: 1, SPEC_TONEMAP_MODE: 3, SPEC_IS_RAW: 0, BUFFER_MODE: false }
  - { PREVIEW: false, SPECIALIZED: true, SPEC_LOG_MODE: 0, SPEC_LUT_ENABLED: 0, SPEC_TONEMAP_MODE: 0, SPEC_IS_RAW: 0, BUFFER_MODE: true }
  - { PREVIEW: false, SPECIALIZED: true, SPEC_LOG_MODE: 0, SPEC_LUT_ENABLED: 1, SPEC_TONEMAP_MODE: 0, SPEC_IS_RAW: 0, BUFFER_MODE: true }
  - { PREVIEW: false, SPECIALIZED: true, SPEC_LOG_MODE: 0, SPEC_LUT_ENABLED: 0, SPEC_TONEMAP_MODE: 0, SPEC_IS_RAW: 1, BUFFER_MODE: true }
  - { PREVIEW: false, SPECIALIZED: true, SPEC_LOG_MODE: 0, SPEC_LUT_ENABLED: 1, SPEC_TONEMAP_MODE: 0, SPEC_IS_RAW: 1, BUFFER_MODE: true }
  - { PREVIEW: false, SPECIALIZED: true, SPEC_LOG_MODE: 0, SPEC_LUT_ENABLED: 0, SPEC_TONEMAP_MODE: 3, SPEC_IS_RAW: 1, BUFFER_MODE: true }
  - { PREVIEW: false, SPECIALIZED: true, SPEC_LOG_MODE: 0, SPEC_LUT_ENABLED: 1, SPEC_TONEMAP_MODE: 3, SPEC_IS_RAW: 1, BUFFER_MODE: true }
  - { PREVIEW: true, SPECIALIZED: true, SPEC_LOG_MODE: 0, SPEC_LUT_ENABLED: 0, SPEC_TONEMAP_MODE: 0, SPEC_IS_RAW: 0, BUFFER_MODE: false, SPEC_LUT_FILTER_MODE: 1 }
  - { PREVIEW: true, SPECIALIZED: true, SPEC_LOG_MODE: 0, SPEC_LUT_ENABLED: 1, SPEC_TONEMAP_MODE: 0, SPEC_IS_RAW: 0, BUFFER_MODE: false, SPEC_LUT_FILTER_MODE: 1 }
--- */

//!include "./include/push_constants.tmpl.wgsl"
//!include "./include/transfer_curves.tmpl.wgsl"
//!include "./include/grain_common.tmpl.wgsl"
//!include "./include/grain_emulsion.tmpl.wgsl"
//!include "./include/oklab_core.tmpl.wgsl"
//!include "./include/oklch_grading.tmpl.wgsl"
//!include "./include/agx_tonemap.tmpl.wgsl"
//!include "./include/gamut_map_yrg.tmpl.wgsl"
//!include "./include/dither_tpdf.tmpl.wgsl"
//!include "./include/color_science.tmpl.wgsl"
//!include "./include/darkroom_chemistry.tmpl.wgsl"
//!include "./include/spectral_41band.tmpl.wgsl"
//!include "./include/color_curves.tmpl.wgsl"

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

const TONEMAP_MODE_ACES: i32 = 1;
const TONEMAP_MODE_REINHARD: i32 = 2;
const TONEMAP_MODE_SIGMOID: i32 = 3;
const LOG_MODE_ENCODE: i32 = 1;
const LOG_MODE_DECODE: i32 = 2;

var<workgroup> shared_ev_gain: f32;
var<workgroup> shared_awb_gain: vec3<f32>;
var<workgroup> shared_awb_luma: f32;
//!if PREVIEW
var<workgroup> shared_grain_params: PreviewGrainWorkgroupParams;
//!else
var<workgroup> shared_grain_params: GrainWorkgroupParams;
//!endif

//!if BUFFER_MODE
@group(0) @binding(0) var<storage, read> input_pixels: array<RgbaPixel>;
@group(0) @binding(1) var<storage, read_write> output_pixels: array<RgbaPixel>;
@group(0) @binding(2) var<storage, read> lut_pixels: array<RgbaPixel>;
@group(0) @binding(3) var<storage, read> blurred_pixels: array<vec2<u32>>;
@group(0) @binding(4) var<uniform> film_sim: FilmSimUniforms;
//!else
@group(0) @binding(0) var input_tex: texture_2d<f32>;
@group(0) @binding(1) var output_tex: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var lut_tex: texture_3d<f32>;
@group(0) @binding(3) var lut_samp: sampler;
@group(0) @binding(4) var blurred_tex: texture_2d<f32>;
@group(0) @binding(5) var<uniform> film_sim: FilmSimUniforms;
//!if PREVIEW
@group(0) @binding(6) var input_samp: sampler;
@group(0) @binding(7) var<storage, read> adv_color_words: array<vec4<f32>>;
//!else
@group(0) @binding(6) var<storage, read> adv_color_words: array<vec4<f32>>;
//!endif
//!endif

// Optical finishing fields packed losslessly into upper halfwords of 256-byte FilmSimUniforms:
const HALFWORD_UNIT_SCALE: f32 = 65535.0;
const DEHAZE_PACK_SCALE: f32 = 16384.0;
fn fs_defringe_amount() -> f32 { return f32((film_sim.lut_color_space >> 16u) & 0xFFFFu) / HALFWORD_UNIT_SCALE; }
fn fs_moire_suppression() -> f32 { return f32((film_sim.lut_interp_mode >> 16u) & 0xFFFFu) / HALFWORD_UNIT_SCALE; }
fn fs_diffusion_amount() -> f32 { return f32((film_sim.neg_enabled >> 16u) & 0xFFFFu) / HALFWORD_UNIT_SCALE; }
fn fs_dehaze_amount() -> f32 {
    let raw = bitcast<i32>(film_sim.grain_seed_override) >> 16u;
    return clamp(f32(raw) / DEHAZE_PACK_SCALE, -0.5, 1.0);
}
fn fs_auto_lens_correction() -> bool { return (film_sim.grain_seed_override & 2u) != 0u; }
fn fs_spectral_emulsion_cascade() -> bool { return (film_sim.grain_seed_override & 16u) != 0u; }
fn fs_sodium_notch_active() -> bool { return (film_sim.grain_seed_override & 32u) != 0u; }
fn fs_custom_narrowband_active() -> bool { return (film_sim.grain_seed_override & 64u) != 0u; }
fn fs_custom_is_bandpass() -> bool { return (film_sim.grain_seed_override & 128u) != 0u; }
fn fs_narrowband_strength() -> f32 {
    return f32((film_sim.grain_seed_override >> 8u) & 0xFFu) / 255.0;
}
fn fs_narrowband_inv_var() -> f32 {
    return f32((film_sim.neg_enabled >> 8u) & 0xFFu) * 2.0;
}
fn fs_narrowband_target_chroma() -> vec3<f32> {
    let p = film_sim.spectral_narrowband_packed;
    let tr = f32(p & 0xFFFFu) / HALFWORD_UNIT_SCALE;
    let tg = f32((p >> 16u) & 0xFFFFu) / HALFWORD_UNIT_SCALE;
    return vec3<f32>(tr, tg, max(1.0 - tr - tg, 0.0));
}

fn apply_negative_scan_stage(color_in: vec3<f32>, is_raw_mode: i32) -> vec3<f32> {
    if ((film_sim.neg_enabled & 1u) == 0u) {
        return color_in;
    }
    if (is_raw_mode > 0) {
        return apply_negative_scan_inversion_linear(color_in);
    }
    let inv_lin = apply_negative_scan_inversion_linear(iec_eotf_vec(color_in));
    return iec_oetf_vec(clamp(inv_lin, vec3<f32>(0.0), vec3<f32>(1.0)));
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

fn get_output_dims() -> vec2<i32> {
//!if BUFFER_MODE
    return vec2<i32>(i32(pc.width), i32(pc.height));
//!else
    let out_dims = textureDimensions(output_tex);
    return vec2<i32>(min(i32(pc.width), i32(out_dims.x)), min(i32(pc.height), i32(out_dims.y)));
//!endif
}

fn get_src_dims() -> vec2<i32> {
//!if BUFFER_MODE
    if (film_sim.packed_src_dims != 0u) {
        let sw = i32(film_sim.packed_src_dims & 0xFFFFu);
        let sh = i32((film_sim.packed_src_dims >> 16u) & 0xFFFFu);
        return max(vec2<i32>(sw, sh), vec2<i32>(1, 1));
    }
    return vec2<i32>(i32(pc.width), i32(pc.height));
//!else
    let tex_dims = textureDimensions(input_tex);
    if (film_sim.packed_src_dims != 0u) {
        let sw = i32(film_sim.packed_src_dims & 0xFFFFu);
        let sh = i32((film_sim.packed_src_dims >> 16u) & 0xFFFFu);
        return vec2<i32>(min(sw, i32(tex_dims.x)), min(sh, i32(tex_dims.y)));
    }
    return vec2<i32>(min(i32(pc.width), i32(tex_dims.x)), min(i32(pc.height), i32(tex_dims.y)));
//!endif
}

fn get_raw_source_pixel(src_coords: vec2<i32>) -> vec3<f32> {
    let sdims = get_src_dims();
    let max_c = max(sdims - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let c = clamp(src_coords, vec2<i32>(0), max_c);
//!if BUFFER_MODE
    return input_pixels[u32(c.y) * u32(sdims.x) + u32(c.x)].rgb;
//!else
    return textureLoad(input_tex, c, 0).rgb;
//!endif
}

fn get_raw_blurred_pixel(src_coords: vec2<i32>) -> vec3<f32> {
    let sdims = get_src_dims();
    let max_c = max(sdims - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let bc = clamp(src_coords, vec2<i32>(0), max_c);
//!if BUFFER_MODE
    let packed = blurred_pixels[u32(bc.y) * u32(sdims.x) + u32(bc.x)];
    let rg = unpack2x16float(packed.x);
    let ba = unpack2x16float(packed.y);
    return vec3<f32>(rg.x, rg.y, ba.x);
//!elif PREVIEW
    let uv = (vec2<f32>(bc) + vec2<f32>(0.5)) / max(vec2<f32>(sdims), vec2<f32>(1.0, 1.0));
    return textureSampleLevel(blurred_tex, input_samp, uv, 0.0).rgb;
//!else
    return textureLoad(blurred_tex, bc, 0).rgb;
//!endif
}

fn sample_raw_blurred_bilinear(src_fcoords: vec2<f32>) -> vec3<f32> {
//!if PREVIEW && !BUFFER_MODE
    let sdims = max(vec2<f32>(get_src_dims()), vec2<f32>(1.0, 1.0));
    let clamped = clamp(src_fcoords, vec2<f32>(0.0), max(sdims - vec2<f32>(1.0), vec2<f32>(0.0)));
    let uv = (clamped + vec2<f32>(0.5)) / sdims;
    return textureSampleLevel(blurred_tex, input_samp, uv, 0.0).rgb;
//!else
    let i = vec2<i32>(floor(src_fcoords));
    let f = fract(src_fcoords);
    let c00 = get_raw_blurred_pixel(i);
    let c10 = get_raw_blurred_pixel(i + vec2<i32>(1, 0));
    let c01 = get_raw_blurred_pixel(i + vec2<i32>(0, 1));
    let c11 = get_raw_blurred_pixel(i + vec2<i32>(1, 1));
    return mix(mix(c00, c10, f.x), mix(c01, c11, f.x), f.y);
//!endif
}

//!if PREVIEW
fn is_preview_warp_mode() -> bool { return true; }
//!else
fn is_preview_warp_mode() -> bool { return false; }
//!endif

//!include "./include/optical_flares.tmpl.wgsl"
//!include "./include/pregrade_optics.tmpl.wgsl"

fn eval_active_opponent_denoise(
    local_coords: vec2<i32>,
    center_color: vec3<f32>,
    center_luma: f32,
    denoise_c: f32,
    denoise_l: f32,
    do_chroma: bool,
    do_luma: bool,
) -> vec3<f32> {
    let lx = local_coords.x;
    let ly = local_coords.y;
    let center_ycbcr = vec3<f32>(center_luma, center_color.b - center_luma, center_color.r - center_luma);

//!if PREVIEW
    return eval_bilateral_3x3_opponent_denoise(
        local_coords,
        center_ycbcr,
        center_luma,
        denoise_c,
        denoise_l,
        do_chroma,
        do_luma,
    );
//!else
    if (denoise_l <= LIGHT_CHROMA_DENOISE_LUMA_EPS
        && denoise_c > 0.0
        && denoise_c <= LIGHT_CHROMA_DENOISE_BILATERAL_THRESHOLD + LIGHT_CHROMA_DENOISE_LUMA_EPS)
    {
        return eval_bilateral_3x3_opponent_denoise(
            local_coords,
            center_ycbcr,
            center_luma,
            denoise_c,
            denoise_l,
            do_chroma,
            do_luma,
        );
    }

    let stats = compute_neighbor_ring_stats(local_coords, center_luma);
    let var_luma_3x3 = stats.var_luma_3x3;
    let clamped_cbcr = clamp(center_ycbcr.yz, stats.min_ycbcr.yz, stats.max_ycbcr.yz);
    let impulse_t = clamp(denoise_c * CHROMA_IMPULSE_CLAMP_GAIN, 0.0, 1.0);
    let despike_cbcr = mix(center_ycbcr.yz, clamped_cbcr, impulse_t);
    let chroma_spike = max(abs(center_ycbcr.y - clamped_cbcr.x), abs(center_ycbcr.z - clamped_cbcr.y));
    let clamped_y = clamp(center_luma, stats.min_ycbcr.x, stats.max_ycbcr.x);
    let spike_luma_t = clamp((chroma_spike - CHROMA_SPIKE_LUMA_THRESH) * 4.0, 0.0, 1.0) * impulse_t;
    let luma_outlier_t = max(spike_luma_t, denoise_l * LUMA_OUTLIER_DAMPING_SCALE * 0.5);
    let despike_y = mix(center_luma, clamped_y, luma_outlier_t);

    let luma_norm = clamp(despike_y, 0.0, 1.0);
    let var_noise = max(film_sim.noise_a * max(luma_norm, 0.02) + film_sim.noise_b, 1e-6);
    let sigma_noise = sqrt(var_noise);
    let sigma_c = (NLM_CHROMA_BASE_SIGMA + NLM_DARK_SIGMA_BOOST * (1.0 - luma_norm) + NLM_ISO_SIGMA_GAIN * sigma_noise)
        * max(NLM_MIN_STRENGTH, denoise_c);
    let sigma_l = (NLM_LUMA_BASE_SIGMA + 0.5 * NLM_DARK_SIGMA_BOOST * (1.0 - luma_norm) + NLM_ISO_SIGMA_GAIN * sigma_noise)
        * max(NLM_MIN_STRENGTH, denoise_l);
    let neg_scale_c = NLM_NEG_LOG2E_OVER_SAMPLES / (2.0 * sigma_c * sigma_c);
    let neg_scale_l = NLM_NEG_LOG2E_OVER_SAMPLES / (2.0 * sigma_l * sigma_l);

    let p1 = shared_to_ycbcr_opponent(shared_pixels[ly - 1][lx]);
    let p2 = shared_to_ycbcr_opponent(shared_pixels[ly + 1][lx]);
    let p3 = shared_to_ycbcr_opponent(shared_pixels[ly][lx - 1]);
    let p4 = shared_to_ycbcr_opponent(shared_pixels[ly][lx + 1]);

    var sum_cbcr = despike_cbcr;
    var weight_color = 1.0;
    var sum_luma = despike_y;
    var weight_luma = 1.0;

    for (var dy: i32 = -NLM_SEARCH_RADIUS; dy <= NLM_SEARCH_RADIUS; dy += 1) {
        let ny = ly + dy;
        let dy2 = dy * dy;
        for (var dx: i32 = -NLM_SEARCH_RADIUS; dx <= NLM_SEARCH_RADIUS; dx += 1) {
            if (dx == 0 && dy == 0) {
                continue;
            }
            let nx = lx + dx;
            let q0 = shared_pixels[ny][nx];
            let s1 = shared_pixels[ny - 1][nx];
            let s2 = shared_pixels[ny + 1][nx];
            let s3 = shared_pixels[ny][nx - 1];
            let s4 = shared_pixels[ny][nx + 1];

            let d0_y = center_luma - q0.a;
            let d1_y = p1.x - s1.a;
            let d2_y = p2.x - s2.a;
            let d3_y = p3.x - s3.a;
            let d4_y = p4.x - s4.a;
            let luma_dist_sum = d0_y * d0_y + d1_y * d1_y + d2_y * d2_y + d3_y * d3_y + d4_y * d4_y;
            let spatial_w = nlm_spatial_weight(dx * dx + dy2);

            if (do_chroma) {
                let d1_cb = p1.y - (s1.b - s1.a);
                let d1_cr = p1.z - (s1.r - s1.a);
                let d2_cb = p2.y - (s2.b - s2.a);
                let d2_cr = p2.z - (s2.r - s2.a);
                let d3_cb = p3.y - (s3.b - s3.a);
                let d3_cr = p3.z - (s3.r - s3.a);
                let d4_cb = p4.y - (s4.b - s4.a);
                let d4_cr = p4.z - (s4.r - s4.a);
                let chroma_sq = d1_cb * d1_cb + d1_cr * d1_cr
                    + d2_cb * d2_cb + d2_cr * d2_cr
                    + d3_cb * d3_cb + d3_cr * d3_cr
                    + d4_cb * d4_cb + d4_cr * d4_cr;
                let dist_c = luma_dist_sum + NLM_CHROMA_PATCH_COLOR_WEIGHT * chroma_sq;
                let wc = spatial_w * exp2(dist_c * neg_scale_c);
                let sample_cbcr = clamp(vec2<f32>(q0.b - q0.a, q0.r - q0.a), stats.min_ycbcr.yz, stats.max_ycbcr.yz);
                sum_cbcr += sample_cbcr * wc;
                weight_color += wc;
            }
            if (do_luma) {
                let wl = spatial_w * exp2(luma_dist_sum * neg_scale_l);
                sum_luma += q0.a * wl;
                weight_luma += wl;
            }
        }
    }
    let accum = DenoiseAccum(sum_cbcr, weight_color, sum_luma, weight_luma);

    var out_y = despike_y;
    var out_cbcr = center_ycbcr.yz;
    if (do_chroma && accum.weight_color > 0.0) {
        let smooth_cbcr = accum.sum_cbcr / accum.weight_color;
        out_cbcr = mix(despike_cbcr, smooth_cbcr, clamp(denoise_c, 0.0, 1.0));
    }
    if (do_luma && accum.weight_luma > 0.0) {
        let smooth_luma = accum.sum_luma / accum.weight_luma;
        let detail_keep = clamp((var_luma_3x3 - WIENER_NOISE_FACTOR * var_noise) / max(var_luma_3x3, 1e-6), 0.0, 1.0);
        let preserve = clamp(film_sim.luma_detail_preserve, 0.0, 1.0);
        let nlm_y = mix(despike_y, smooth_luma, clamp(denoise_l, 0.0, 1.0));
        out_y = mix(nlm_y, despike_y, preserve * detail_keep);
    }
    return ycbcr_opponent_to_rgb(out_y, out_cbcr.x, out_cbcr.y);
//!endif
}

fn active_lut_dim_u32() -> u32 {
    let dim = film_sim.lut_dim & ENLARGER_BYTE_MASK;
    if (dim >= 2u && dim <= 128u) {
        return dim;
    }
    return DEFAULT_LUT_DIM;
}

fn get_lut_dims() -> vec3<i32> {
//!if BUFFER_MODE
    let d = i32(active_lut_dim_u32());
    return vec3<i32>(d, d, d);
//!else
    return vec3<i32>(textureDimensions(lut_tex, 0));
//!endif
}

fn load_lut_texel(c: vec3<i32>) -> vec3<f32> {
//!if BUFFER_MODE
    let d = active_lut_dim_u32();
    let idx = (u32(c.z) * d + u32(c.y)) * d + u32(c.x);
    return lut_pixels[idx].rgb;
//!else
    return textureLoad(lut_tex, c, 0).rgb;
//!endif
}

fn color_curves_lut_base_offset() -> u32 {
//!if BUFFER_MODE
    if (active_lut_enabled() > 0) {
        let d = active_lut_dim_u32();
        return d * d * d;
    }
    return 0u;
//!else
    let word_len = arrayLength(&adv_color_words);
    if (word_len < ADV_COLOR_HEADER_VEC4S) { return word_len; }
    let h0 = adv_color_words[0u];
    let slice_count = bitcast<u32>(h0.z);
    if (slice_count > (word_len - ADV_COLOR_HEADER_VEC4S) / ADV_COLOR_SLICE_VEC4S) {
        return word_len;
    }
    var opt_w: u32 = 0u;
    if ((bitcast<u32>(h0.w) & ADV_FLAG_LIVE_OPTICS_TAIL) != 0u) { opt_w = ADV_LIVE_OPTICS_VEC4S; }
    return ADV_COLOR_HEADER_VEC4S + slice_count * ADV_COLOR_SLICE_VEC4S + opt_w;
//!endif
}

fn has_valid_color_curves_tail(base: u32) -> bool {
//!if BUFFER_MODE
    let total = arrayLength(&lut_pixels);
    if (base > total) { return false; }
    let rem = total - base;
    return rem == PACKED_COLOR_CURVES_LUT_LEN_U
        || rem == PACKED_COLOR_CURVES_LUT_LEN_U + S41_NEG_ONLY_VEC4S
        || rem == PACKED_COLOR_CURVES_LUT_LEN_U + S41_FULL_VEC4S;
//!else
    let word_len = arrayLength(&adv_color_words);
    if (word_len < ADV_COLOR_HEADER_VEC4S || base > word_len) { return false; }
    return (bitcast<u32>(adv_color_words[0u].w) & ADV_FLAG_COLOR_CURVES_TAIL) != 0u
        && (word_len - base) >= PACKED_COLOR_CURVES_LUT_LEN_U;
//!endif
}

fn load_color_curves_entry(idx: u32) -> RgbaPixel {
//!if BUFFER_MODE
    return lut_pixels[idx];
//!else
    return adv_color_words[idx];
//!endif
}

fn spectral_41band_tail_base_and_len() -> vec2<u32> {
    let curves_base = color_curves_lut_base_offset();
    var base = curves_base;
    if (has_valid_color_curves_tail(curves_base)) { base += PACKED_COLOR_CURVES_LUT_LEN_U; }
//!if BUFFER_MODE
    let total = arrayLength(&lut_pixels);
    if (base > total) { return vec2<u32>(0u, 0u); }
    return vec2<u32>(base, total - base);
//!else
    let total = arrayLength(&adv_color_words);
    if (total < ADV_COLOR_HEADER_VEC4S || base > total) { return vec2<u32>(0u, 0u); }
    let flags = bitcast<u32>(adv_color_words[0u].w);
    if ((flags & ADV_FLAG_SPECTRAL_41BAND_TAIL) == 0u) { return vec2<u32>(0u, 0u); }
    return vec2<u32>(base, total - base);
//!endif
}

fn load_spectral_41band_word(idx: u32) -> RgbaPixel {
//!if BUFFER_MODE
    return lut_pixels[idx];
//!else
    return adv_color_words[idx];
//!endif
}

fn live_optics_flags_and_base() -> vec2<u32> {
//!if BUFFER_MODE
    return vec2<u32>(0u, 0u);
//!else
    let word_len = arrayLength(&adv_color_words);
    let min_len = ADV_COLOR_HEADER_VEC4S + ADV_LIVE_OPTICS_VEC4S;
    if (word_len < min_len) { return vec2<u32>(0u, 0u); }
    let h0 = adv_color_words[0u];
    let flags = bitcast<u32>(h0.w);
    let slice_count = bitcast<u32>(h0.z);
    if ((flags & ADV_FLAG_LIVE_OPTICS_TAIL) == 0u || slice_count > (word_len - min_len) / ADV_COLOR_SLICE_VEC4S) {
        return vec2<u32>(0u, 0u);
    }
    return vec2<u32>(flags, ADV_COLOR_HEADER_VEC4S + slice_count * ADV_COLOR_SLICE_VEC4S);
//!endif
}

fn load_live_optics_word(idx: u32) -> RgbaPixel {
//!if BUFFER_MODE
    return RgbaPixel(f32(idx) * 0.0);
//!else
    return adv_color_words[idx];
//!endif
}

//!include "./include/lut_pchip.tmpl.wgsl"

fn sample_lut_unit_base(c: vec3<f32>, dims: vec3<i32>, max_idx: vec3<i32>) -> vec3<f32> {
//!if PREVIEW && !BUFFER_MODE && SPEC_LUT_FILTER_MODE == 1
    let dims_f = max(vec3<f32>(dims), vec3<f32>(2.0 + f32(max_idx.x) * 0.0));
    let uv = (c * (dims_f - vec3<f32>(1.0)) + vec3<f32>(0.5)) / dims_f;
    return clamp(textureSampleLevel(lut_tex, lut_samp, uv, 0.0).rgb, vec3<f32>(0.0), vec3<f32>(1.0));
//!else
    let scaled_c = c * max(vec3<f32>(dims) - vec3<f32>(1.0), vec3<f32>(1.0));
    return clamp(sample_tetrahedral_lut(vec3<i32>(floor(scaled_c)), fract(scaled_c), max_idx), vec3<f32>(0.0), vec3<f32>(1.0));
//!endif
}

fn apply_lut(color_in: vec3<f32>) -> vec3<f32> {
//!if SPECIALIZED && SPEC_LUT_ENABLED == 0
    return color_in;
//!elif PREVIEW
    if (active_lut_enabled() <= 0) {
        return color_in;
    }
    return evaluate_lut_in_configured_space(color_in, false);
//!else
    if (active_lut_enabled() <= 0) {
        return color_in;
    }
    return evaluate_lut_in_configured_space(color_in, true);
//!endif
}

const HDR_CONTRAST_SCALE: f32 = 0.25;
const HDR_INTENSITY_EPSILON: f32 = 1e-6;

//!if PREVIEW
fn needs_preview_peaking_shared_tile() -> bool {
    return pc_peaking_sensitivity() > 0.0 && pc_false_color_enabled() <= 0;
}
//!else
fn needs_preview_peaking_shared_tile() -> bool {
    return false;
}
//!endif

//!if BUFFER_MODE
fn needs_shared_workgroup_tile() -> bool {
    return needs_shared_workgroup_tile_base()
        || needs_preview_peaking_shared_tile()
        || needs_guided_oklab_chroma_smooth();
}

fn apply_clarity(coords: vec2<i32>, color: vec3<f32>, center_luma: f32) -> vec3<f32> {
    let unused = f32(coords.x + coords.y) * 0.0 + center_luma * 0.0;
    return color + vec3<f32>(unused);
}

fn apply_halation(coords: vec2<i32>, color: vec3<f32>, is_raw_mode: i32) -> vec3<f32> {
    let unused = f32(coords.x + coords.y + is_raw_mode) * 0.0;
    return color + vec3<f32>(unused);
}

fn apply_local_tonemapping(coords: vec2<i32>, color: vec3<f32>) -> vec3<f32> {
    let unused = f32(coords.x + coords.y) * 0.0;
    return color + vec3<f32>(unused);
}
//!else
fn needs_shared_workgroup_tile() -> bool {
    return needs_shared_workgroup_tile_base()
        || needs_preview_peaking_shared_tile()
        || needs_guided_oklab_chroma_smooth()
        || has_live_optical_mist()
        || abs(pc_clarity()) > SHARED_TILE_CLARITY_EPS
        || pc_halation_amount() > 0.0
        || pc_local_tonemap_strength() > 0.0;
}

fn apply_clarity(coords: vec2<i32>, color: vec3<f32>, center_luma: f32) -> vec3<f32> {
    let clarity_val = pc_clarity();
    if (abs(clarity_val) <= 1.0e-5) {
        return color;
    }
    let s = active_spatial_scale();
    let sur = 0.25 * (
        sample_local_offset_bilinear(coords, vec2<f32>(s, 0.0))
        + sample_local_offset_bilinear(coords, vec2<f32>(-s, 0.0))
        + sample_local_offset_bilinear(coords, vec2<f32>(0.0, s))
        + sample_local_offset_bilinear(coords, vec2<f32>(0.0, -s))
    );
    let dl = log2(max(center_luma, 1.0e-4)) - log2(max(get_luma(sur), 1.0e-4));
    // Single-cycle SFU exp2 equivalent of exp(-0.5 * (dl / 1.15)^2).
    const CLARITY_GAUSS_LOG2_SCALE: f32 = -0.54544236;
    let range_guard = exp2(CLARITY_GAUSS_LOG2_SCALE * dl * dl);
    return max(color * exp2(clarity_val * 0.85 * dl * range_guard), vec3<f32>(0.0));
}

fn halation_tint_vec() -> vec3<f32> {
    let t = vec3<f32>(film_sim.halation_tint_r, film_sim.halation_tint_g, film_sim.halation_tint_b);
    if (t.r <= 0.0 && t.g <= 0.0 && t.b <= 0.0) {
        return vec3<f32>(1.0, 0.26, 0.04);
    }
    return t;
}

fn apply_halation(coords: vec2<i32>, color: vec3<f32>, is_raw_mode: i32) -> vec3<f32> {
    let hal_amount = pc_halation_amount();
    if (hal_amount <= 0.0) {
        return color;
    }
    return eval_live_halation_color(coords, color, hal_amount, halation_tint_vec(), is_raw_mode);
}

const PREVIEW_LTM_LUMA_FLOOR: f32 = 1.0e-4;
const PREVIEW_LTM_INV_SIGMA_EV: f32 = 1.0 / 0.70;
const PREVIEW_LTM_MAX_GAIN_SCALE: f32 = 1.35;
const PREVIEW_LTM_SHOULDER_SCALE: f32 = 0.35;

fn apply_local_tonemapping(coords: vec2<i32>, color: vec3<f32>) -> vec3<f32> {
    let ltm_strength = pc_local_tonemap_strength();
    if (ltm_strength <= 0.0) {
        return color;
    }
    let cur_y = max(get_luma(color), PREVIEW_LTM_LUMA_FLOOR);
    let bl_y = max(get_luma(sample_local_blurred_bilinear(vec2<f32>(coords))), PREVIEW_LTM_LUMA_FLOOR);
    let dl = (log2(bl_y) - log2(cur_y)) * PREVIEW_LTM_INV_SIGMA_EV;
    let inv = 1.0 / (1.0 + dl * dl);
    let edge_w = inv * inv;
    let guide_y = exp2(mix(log2(cur_y), log2(bl_y), edge_w));
    let gain = ((guide_y * PREVIEW_LTM_MAX_GAIN_SCALE) / (1.0 + PREVIEW_LTM_SHOULDER_SCALE * guide_y)) / guide_y;
    return mix(color, color * gain, ltm_strength);
}
//!endif

fn apply_agx_for_working_space(color: vec3<f32>) -> vec3<f32> {
    if (film_sim.working_space_mode >= 0.5 && film_sim.working_space_mode < 1.5) {
        return agx_tonemap_rec2020(color, film_sim.agx_inset_strength);
    }
    return agx_tonemap_with_inset(color, film_sim.agx_inset_strength);
}

fn apply_reinhard_for_working_space(color: vec3<f32>) -> vec3<f32> {
    if (film_sim.working_space_mode >= 0.5) {
        return reinhard_tonemap_rec2020(color);
    }
    return reinhard_tonemap(color);
}

fn apply_sigmoid_for_working_space(color: vec3<f32>) -> vec3<f32> {
    if (film_sim.working_space_mode >= 0.5) {
        return sigmoid_tonemap_rec2020(color);
    }
    return sigmoid_tonemap(color);
}

fn apply_tonemap_mode(color: vec3<f32>) -> vec3<f32> {
//!if SPECIALIZED
//!if SPEC_TONEMAP_MODE == 1
    return aces_tonemap(color);
//!elif SPEC_TONEMAP_MODE == 2
    return apply_reinhard_for_working_space(color);
//!elif SPEC_TONEMAP_MODE == 3
    return apply_sigmoid_for_working_space(color);
//!else
    return apply_agx_for_working_space(color);
//!endif
//!else
    let tm = active_tonemap_mode();
    if (tm == TONEMAP_MODE_ACES) {
        return aces_tonemap(color);
    } else if (tm == TONEMAP_MODE_REINHARD) {
        return apply_reinhard_for_working_space(color);
    } else if (tm == TONEMAP_MODE_SIGMOID) {
        return apply_sigmoid_for_working_space(color);
    }
    return apply_agx_for_working_space(color);
//!endif
}

//!if PREVIEW
//!include "./include/preview_overlays.tmpl.wgsl"
//!endif

fn apply_linear_gain_display_encoded(color: vec3<f32>, lin_gain: f32) -> vec3<f32> {
    return vec3<f32>(
        iec_oetf_ext_ch(iec_eotf_ext_ch(color.r) * lin_gain),
        iec_oetf_ext_ch(iec_eotf_ext_ch(color.g) * lin_gain),
        iec_oetf_ext_ch(iec_eotf_ext_ch(color.b) * lin_gain)
    );
}

fn apply_display_referred_exposure(color: vec3<f32>, ev_gain: f32) -> vec3<f32> {
    if (abs(pc_exposure_compensation()) <= EV_EPSILON) {
        return color;
    }
    return apply_linear_gain_display_encoded(color, ev_gain);
}

fn apply_narrowband_spectral_stage(
    color_in: vec3<f32>,
    is_display_encoded: bool,
    is_rec2020_space: bool
) -> vec3<f32> {
    let do_sodium = fs_sodium_notch_active();
    let do_custom = fs_custom_narrowband_active();
    if (!do_sodium && !do_custom) {
        return color_in;
    }
    var lin = color_in;
    if (is_display_encoded) {
        lin = vec3<f32>(iec_eotf_ext_ch(lin.r), iec_eotf_ext_ch(lin.g), iec_eotf_ext_ch(lin.b));
    }
    var r2020 = lin;
    if (!is_rec2020_space) {
        r2020 = linear_srgb_to_rec2020_vec(lin);
    }
    if (do_custom) {
        r2020 = apply_narrowband_custom_filter_rec2020_wgsl(
            r2020,
            fs_narrowband_target_chroma(),
            fs_narrowband_inv_var(),
            fs_narrowband_strength(),
            fs_custom_is_bandpass()
        );
    } else {
        r2020 = apply_narrowband_sodium_notch_rec2020_wgsl(r2020, fs_narrowband_strength());
    }
    var out_lin = r2020;
    if (!is_rec2020_space) {
        out_lin = max(linear_rec2020_to_srgb_vec(r2020), vec3<f32>(0.0));
    }
    if (is_display_encoded) {
        return vec3<f32>(
            iec_oetf_ext_ch(out_lin.r),
            iec_oetf_ext_ch(out_lin.g),
            iec_oetf_ext_ch(out_lin.b)
        );
    }
    return out_lin;
}

fn apply_linear_and_matrix(color: vec3<f32>, is_raw_mode: i32, log_m: i32) -> vec3<f32> {
    let is_display_encoded = is_raw_mode <= 0 && log_m != LOG_MODE_DECODE;
    let is_rec2020_space = film_sim.working_space_mode >= 0.5;
    let is_rec2020_mono = is_raw_mode > 0 || is_rec2020_space;
    let ev_gain = shared_ev_gain;
    var base = color;
    if (is_display_encoded) {
        base = apply_display_referred_exposure(color, ev_gain);
    }
    base = apply_narrowband_spectral_stage(base, is_display_encoded, is_rec2020_space);
    var c = apply_linear_adjustments_precomputed_for_space(
        base,
        film_sim.cat16_wb_fused >= 0.5,
        !is_display_encoded,
        ev_gain,
        shared_awb_gain,
        shared_awb_luma,
        is_rec2020_mono
    );
    if (pc_mono_contrast_filter() == MONO_FILTER_NONE) {
        let mat_c = (vec4<f32>(c, OPAQUE_ALPHA) * film_sim.color_matrix).rgb;
        if (is_rec2020_space) {
            c = compress_out_of_gamut_rec2020(mat_c);
        } else {
            c = max(mat_c, vec3<f32>(0.0));
        }
        if (pc_saturation() <= SATURATION_EPSILON) {
            let mono_luma = max(apply_mono_contrast_luma_for_space(c, MONO_FILTER_NONE, is_rec2020_mono), 0.0);
            c = vec3<f32>(mono_luma);
        }
    }
    return c;
}

fn fs_vignette_midpoint() -> f32 {
    let raw = (film_sim.lut_interp_mode >> 7u) & 0x1Fu;
    if (raw == 0u) {
        return 0.5;
    }
    return f32(min(raw - 1u, 20u)) * 0.05;
}

fn fs_vignette_feather() -> f32 {
    let raw = (film_sim.lut_interp_mode >> 12u) & 0x0Fu;
    if (raw == 0u) {
        return 0.5;
    }
    return f32(min(raw - 1u, 10u)) * 0.10;
}

fn apply_pre_oklab_tone_and_darkroom_tail(
    lin_color_in: vec3<f32>,
    uv: vec2<f32>,
    aspect_ratio: f32,
    is_raw_mode: i32,
    skin_ref_out: ptr<function, vec3<f32>>,
) -> vec3<f32> {
    var color = lin_color_in;
    let vig_amt = pc_vignette_amount();
    if (vig_amt > 0.0) {
        let vig_lin = compute_optical_vignette_cos4_gain_shaped(
            uv,
            aspect_ratio,
            vig_amt,
            fs_vignette_midpoint(),
            fs_vignette_feather(),
        );
        if (is_raw_mode > 0 || active_log_mode() == LOG_MODE_DECODE) {
            color *= vig_lin;
        } else {
            color = apply_linear_gain_display_encoded(color, vig_lin);
        }
    }
    let midpoint = pc_curves_midpoint();
    let use_spectral_cascade = fs_spectral_emulsion_cascade();
    if (is_raw_mode > 0) {
        var tm_raw = vec3<f32>(0.0);
        if (use_spectral_cascade) {
            let print_lin = apply_spectral_emulsion_from_uniforms_wgsl(color);
            tm_raw = iec_oetf_vec(print_lin);
        } else {
            tm_raw = apply_tonemap_mode(color);
        }
        *skin_ref_out = clamp(tm_raw, vec3<f32>(0.0), vec3<f32>(1.0));
//!if BUFFER_MODE
        // Scene-linear RAW shadow/highlight recovery is applied pre-tonemap by the
        // edge-preserving multi-scale pyramid Tone Equalizer; only display contrast remains here.
        var disp_raw = tm_raw;
        let contrast_raw = pc_contrast();
        if (abs(contrast_raw - 1.0) > CONTRAST_EPSILON) {
            disp_raw = apply_contrast_pivot(disp_raw, contrast_raw);
        }
//!else
        let disp_raw = apply_display_adjustments(tm_raw);
//!endif
        let hdr_contrast = 1.0 + pc_hdr_intensity() * HDR_CONTRAST_SCALE;
        color = apply_contrast_pivot(disp_raw, hdr_contrast);
    } else {
        var mapped_color = vec3<f32>(0.0);
        if (use_spectral_cascade) {
            var scene_est = color;
            if (active_log_mode() != LOG_MODE_DECODE) {
                scene_est = vec3<f32>(
                    iec_eotf_ext_ch(color.r),
                    iec_eotf_ext_ch(color.g),
                    iec_eotf_ext_ch(color.b)
                );
            }
            let print_lin = apply_spectral_emulsion_from_uniforms_wgsl(scene_est);
            mapped_color = iec_oetf_vec(print_lin);
        } else if (active_tonemap_mode() == 0) {
            mapped_color = apply_highlight_gamut_compression_agx(color, film_sim.agx_inset_strength);
        } else {
            mapped_color = apply_tonemap_mode(color);
        }
        *skin_ref_out = clamp(mapped_color, vec3<f32>(0.0), vec3<f32>(1.0));
        color = clamp(apply_display_adjustments(mapped_color), vec3<f32>(0.0), vec3<f32>(1.0));
        let hdr_int = pc_hdr_intensity();
        if (abs(hdr_int) > HDR_INTENSITY_EPSILON) {
            let hdr_contrast = 1.0 + hdr_int * HDR_CONTRAST_SCALE;
            color = clamp(apply_contrast_pivot(color, hdr_contrast), vec3<f32>(0.0), vec3<f32>(1.0));
        }
    }
    color = apply_s_curve(color, midpoint);
    if (active_is_compact_ccd_sensor()) {
        color = apply_ccd_highlight_knee_vec(color);
    }
    color = apply_infrared_emulsion(color, pc_infrared_mode(), pc_infrared_intensity());
    color = apply_per_channel_curves(color);
    color = apply_hd_zone_curve_rgb(color, pc_hd_gamma(), pc_hd_toe(), pc_hd_shoulder(), midpoint);
    color = apply_freeform_tone_curves(color);
    color = apply_cross_processing(color, pc_cross_process_mode());
    color = apply_sabattier_solarization(color, pc_solarization_mode(), pc_solarization_intensity(), pc_solarization_threshold());
    return apply_bleach_bypass(color, pc_bleach_bypass_mode(), pc_bleach_bypass_intensity());
}

fn apply_color_grading_stage(
    center_color: vec3<f32>,
    coords: vec2<i32>,
    uv: vec2<f32>,
    aspect_ratio: f32,
    is_raw_mode: i32
) -> vec4<f32> {
    var color = center_color;
    var out_of_gamut_flag: f32 = 0.0;
    if (is_raw_mode <= 0) {
//!if PREVIEW
        if (eval_post_matrix_gamut_warning_preview(color, is_raw_mode, active_log_mode())) {
            out_of_gamut_flag = 1.0;
        }
//!endif
        color = apply_linear_and_matrix(color, is_raw_mode, active_log_mode());
    }
    if (pc_local_tonemap_strength() > 0.0) {
        color = apply_local_tonemapping(coords, color);
    }
    var skin_ref_color = vec3<f32>(0.0);
    color = apply_pre_oklab_tone_and_darkroom_tail(color, uv, aspect_ratio, is_raw_mode, &skin_ref_color);
    color = apply_chained_oklab_grading(color, coords, aspect_ratio, is_raw_mode);
    let leak_amt = pc_light_leak_intensity();
    color = apply_light_leak(color, uv, leak_amt);
    color = apply_lut(color);
    if (leak_amt <= 1.0e-4) {
        color = apply_portrait_skin_fidelity(skin_ref_color, color);
    }
//!if PREVIEW
    out_of_gamut_flag = select_f32(0.0, 1.0, eval_pre_stage7_gamut_warning_preview(color, out_of_gamut_flag >= 0.5));
//!endif
    if (film_sim.working_space_mode >= 0.5 || film_sim.output_color_space >= 0.5) {
        var lin_rec2020 = iec_eotf_vec(color);
        if (film_sim.working_space_mode < 0.5) {
            lin_rec2020 = linear_srgb_to_rec2020_vec(lin_rec2020);
        }
        color = gamut_map_and_encode_rec2020_yrg(lin_rec2020, film_sim.output_color_space);
    }
    return vec4<f32>(color, out_of_gamut_flag);
}

fn init_workgroup_frame_constants(local_idx: u32) {
    if (local_idx != 0u) {
        return;
    }
    let full_dims = get_full_frame_dims();
    let aspect_ratio = full_dims.x / max(full_dims.y, 1.0);
    shared_bc_auto_crop_scale = compute_brown_conrady_auto_crop_scale(
        pc_lens_distortion(),
        aspect_ratio,
        fs_auto_lens_correction()
    );
    shared_ev_gain = compute_ev_gain(pc_exposure_compensation());
    if (film_sim.cat16_wb_fused < 0.5) {
        let awb = compute_heuristic_awb_gains(pc_temperature(), pc_tint());
        shared_awb_gain = awb;
        shared_awb_luma = dot(awb, vec3<f32>(LUMA_R, LUMA_G, LUMA_B));
    } else {
        shared_awb_gain = vec3<f32>(1.0);
        shared_awb_luma = 1.0;
    }

    var eff_grain_amount = pc.grain_amount * compute_raw_adaptive_grain_scale();
    var eff_grain_roughness = pc_grain_roughness();
    var eff_grain_corr = pc_grain_color_correlation();
    if (pc_saturation() <= SATURATION_EPSILON || pc_mono_contrast_filter() != MONO_FILTER_NONE) {
        eff_grain_corr = 1.0;
    }
    let bb_mode = pc_bleach_bypass_mode();
    let bb_intensity = pc_bleach_bypass_intensity();
    if (bb_mode > 0 && bb_intensity > 1e-4) {
        var base_beta = BLEACH_BYPASS_BETA_MODERATE;
        if (bb_mode == 1) { base_beta = BLEACH_BYPASS_BETA_SUBTLE; }
        else if (bb_mode == 2) { base_beta = BLEACH_BYPASS_BETA_MODERATE; }
        else if (bb_mode == 3) { base_beta = BLEACH_BYPASS_BETA_FULL; }
        let bb_beta = clamp(base_beta * bb_intensity, 0.0, 1.0);
        if (bb_beta > 1e-4) {
            eff_grain_amount *= (1.0 + BLEACH_BYPASS_GRAIN_BOOST_SCALE * bb_beta);
            eff_grain_roughness *= (1.0 + BLEACH_BYPASS_ROUGHNESS_BOOST_SCALE * bb_beta);
            let clamped_corr = clamp(eff_grain_corr, 0.0, 1.0);
            eff_grain_corr = clamp(
                clamped_corr + (1.0 - clamped_corr) * BLEACH_BYPASS_GRAIN_MONO_COUPLING * bb_beta,
                0.0,
                1.0
            );
        }
    }
    var grain_seed_param = pc.time;
    if (abs(pc.grain_seed) > 1e-6) {
        grain_seed_param = pc.grain_seed;
    }
//!if PREVIEW
    shared_grain_params = prepare_preview_grain_workgroup_params(
        full_dims,
        eff_grain_amount,
        eff_grain_roughness,
        eff_grain_corr,
        grain_seed_param
    );
//!else
    shared_grain_params = prepare_grain_workgroup_params(
        full_dims,
        eff_grain_amount,
        eff_grain_roughness,
        eff_grain_corr,
        grain_seed_param
    );
//!endif
}

//!if !BUFFER_MODE
//!include "./include/advanced_color_core.tmpl.wgsl"

const ADV_BASE_FLAGS_MASK: u32 = 7u;
const ADV_FLAG_COLOR_CURVES_TAIL: u32 = 8u;
const ADV_FLAG_LIVE_OPTICS_TAIL: u32 = 16u;
const ADV_FLAG_SPECTRAL_41BAND_TAIL: u32 = 256u;
const ADV_FLAG_SPECTRAL_41BAND_NEG_ONLY: u32 = 512u;
const ADV_LIVE_OPTICS_VEC4S: u32 = 5u;

fn adv_color_slice_capacity() -> u32 {
    let word_len = arrayLength(&adv_color_words);
    if (word_len <= ADV_COLOR_HEADER_VEC4S) {
        return 0u;
    }
    let flags = bitcast<u32>(adv_color_words[0u].w);
    var header_and_tail: u32 = ADV_COLOR_HEADER_VEC4S;
    if ((flags & ADV_FLAG_LIVE_OPTICS_TAIL) != 0u) { header_and_tail += ADV_LIVE_OPTICS_VEC4S; }
    if ((flags & ADV_FLAG_COLOR_CURVES_TAIL) != 0u) { header_and_tail += PACKED_COLOR_CURVES_LUT_LEN_U; }
    if ((flags & ADV_FLAG_SPECTRAL_41BAND_TAIL) != 0u) {
        if ((flags & ADV_FLAG_SPECTRAL_41BAND_NEG_ONLY) != 0u) {
            header_and_tail += S41_NEG_ONLY_VEC4S;
        } else {
            header_and_tail += S41_FULL_VEC4S;
        }
    }
    if (word_len <= header_and_tail) {
        return 0u;
    }
    return (word_len - header_and_tail) / ADV_COLOR_SLICE_VEC4S;
}

fn adv_color_load_slice(idx: u32) -> AdvancedColorSliceGpu {
    let base = ADV_COLOR_HEADER_VEC4S + idx * ADV_COLOR_SLICE_VEC4S;
    let w0 = adv_color_words[base];
    let w1 = adv_color_words[base + 1u];
    let w2 = adv_color_words[base + 2u];
    return AdvancedColorSliceGpu(
        w0.x, w0.y, w0.z, w0.w,
        w1.x, w1.y, w1.z, w1.w,
        bitcast<u32>(w2.x), bitcast<u32>(w2.y), bitcast<u32>(w2.z), bitcast<u32>(w2.w),
    );
}

fn eval_advanced_color_from_words(color_in: vec3<f32>) -> vec3<f32> {
    if (arrayLength(&adv_color_words) < ADV_COLOR_HEADER_VEC4S) {
        return color_in;
    }
    let h0 = adv_color_words[0u];
    let slice_count = bitcast<u32>(h0.z);
    let adv_flags = bitcast<u32>(h0.w) & ADV_BASE_FLAGS_MASK;
    if ((adv_flags == 0u) && (slice_count == 0u)) {
        return color_in;
    }
    let h1 = adv_color_words[1u];
    let h2 = adv_color_words[2u];
    let p = AdvancedColorGpuParams(
        bitcast<u32>(h0.x), bitcast<u32>(h0.y), slice_count, adv_flags,
        h1.x, h1.y, h1.z, h1.w,
        h2.x, h2.y, h2.z, h2.w,
    );
    return eval_advanced_color_rgb(color_in, p);
}
//!endif

fn apply_creative_emulsion_effects(
    color: vec3<f32>,
    coords: vec2<i32>,
    global_coords: vec2<i32>,
    uv: vec2<f32>,
    aspect_ratio: f32,
    out_of_gamut: bool,
    is_raw_mode: i32
) -> vec3<f32> {
//!if PREVIEW
    let pre_grain_color = color;
    // Evaluate dual-scale bokeh-rejecting focus peaking BEFORE applying film grain.
    let pre_grain_peaking = evaluate_pre_grain_focus_peaking_blend(coords);
//!endif

    var out_color = color;
    if (shared_grain_params.amount > 0.0) {
//!if PREVIEW
        out_color = apply_film_grain_preview(out_color, global_coords, shared_grain_params);
//!else
        out_color = apply_film_grain(out_color, global_coords, shared_grain_params);
//!endif
    }

    let mask_attenuation = evaluate_framing_mask_shader(uv, aspect_ratio, pc_framing_mask(), pc_framing_mask_mode());
    out_color *= mask_attenuation;

//!if !BUFFER_MODE
    out_color = eval_advanced_color_from_words(out_color);
//!endif

//!if PREVIEW
    var overlay_pre_grain = out_color;
    if (shared_grain_params.amount > 0.0 && (pc_false_color_enabled() > 0 || pc_zebra_stripes_enabled() > 0)) {
        overlay_pre_grain = pre_grain_color * mask_attenuation;
//!if !BUFFER_MODE
        overlay_pre_grain = eval_advanced_color_from_words(overlay_pre_grain);
//!endif
    }
    let masked_peaking = pre_grain_peaking * select_f32(0.0, 1.0, mask_attenuation >= 0.5);
    out_color = apply_preview_overlays(out_color, overlay_pre_grain, masked_peaking, coords, global_coords, out_of_gamut && mask_attenuation >= 0.5, is_raw_mode);
//!endif

    return out_color;
}

fn process_pixel(coords: vec2<i32>) -> RgbaPixel {
    let global_coords = get_global_coords(coords);
    let full_dims = get_full_frame_dims();
    let aspect_ratio = full_dims.x / max(full_dims.y, 1.0);
    let uv = (vec2<f32>(global_coords) + vec2<f32>(0.5)) / full_dims;
    let is_raw_mode = active_is_raw();
    let log_m = active_log_mode();

    // Note: `apply_negative_scan_stage` executes BEFORE all spatial/pregrade optics (and inside
    // `multiscale_pyramid` when active) so halation, mist, clarity, and DIR react to positive light.
    var color = apply_pregrade_optics_stage(coords, is_raw_mode);
    var raw_oob = false;
    if (is_raw_mode > 0) {
//!if PREVIEW
        raw_oob = eval_post_matrix_gamut_warning_preview(color, is_raw_mode, log_m);
//!endif
        color = apply_linear_and_matrix(color, is_raw_mode, log_m);
    }
    if (log_m == LOG_MODE_ENCODE) {
        return RgbaPixel(apply_log_curve(color), OPAQUE_ALPHA);
    }
    let graded = apply_color_grading_stage(color, coords, uv, aspect_ratio, is_raw_mode);
    let final_color = apply_creative_emulsion_effects(graded.rgb, coords, global_coords, uv, aspect_ratio, raw_oob || graded.a >= 0.5, is_raw_mode);
    return RgbaPixel(final_color, OPAQUE_ALPHA);
}

@compute @workgroup_size(WG_WIDTH, WG_HEIGHT, 1)
fn main(
    @builtin(global_invocation_id) global_id: vec3<u32>,
    @builtin(local_invocation_id) local_id: vec3<u32>,
    @builtin(workgroup_id) workgroup_id: vec3<u32>
) {
    let coords = vec2<i32>(global_id.xy);
    let size = get_output_dims();
    let local_idx = local_id.y * WG_WIDTH + local_id.x;

    let need_ks = has_keystone_homography();
    let need_split = pc_split_shadow_saturation() > 0.0 || pc_split_highlight_saturation() > 0.0;
    init_workgroup_frame_constants(local_idx);
    if (need_ks) {
        init_workgroup_keystone_uniforms(local_idx);
    }
    if (need_split) {
        init_workgroup_split_tone_uniforms(local_idx);
    }
    workgroupBarrier();

    if (needs_shared_workgroup_tile()) {
        load_shared_post_optics_tile(workgroup_id, local_id);
        workgroupBarrier();
    }

    if (coords.x >= size.x || coords.y >= size.y) {
        return;
    }

    var color = process_pixel(coords);
//!if BUFFER_MODE
    output_pixels[u32(coords.y) * u32(size.x) + u32(coords.x)] = color;
//!else
    color = RgbaPixel(apply_tpdf_dither_rgb(color.rgb, get_global_coords(coords)), color.a);
    textureStore(output_tex, coords, color);
//!endif
}
