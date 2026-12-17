/*! ---
name: gainmap_iso
description: "Shoulder-gated ISO 21496-1 8-bit gain-map synthesis kernel (4 packed gray8 bytes per u32 word)"
--- */

const PIXELS_PER_WORD: u32 = 4u;
const WORDS_PER_RGB_QUAD: u32 = 3u;
const BYTE_MASK: u32 = 0xFFu;
const INV_255: f32 = 1.0 / 255.0;
const SRGB_CUT: f32 = 0.04045;
const SRGB_SLOPE: f32 = 1.0 / 12.92;
const SRGB_OFFSET: f32 = 0.055;
const SRGB_SCALE: f32 = 1.0 / 1.055;
const SRGB_GAMMA: f32 = 2.4;

struct GainMapPushConstants {
    src_width: u32,
    src_height: u32,
    dst_width: u32,
    dst_height: u32,
    step: u32,
    word_count: u32,
    luma_r: f32,
    luma_g: f32,
    luma_b: f32,
    onset_linear: f32,
    inv_span: f32,
    peak_mix: f32,
}

var<push_constant> pc: GainMapPushConstants;

@group(0) @binding(0) var<storage, read> src_rgb_words: array<u32>;
@group(0) @binding(1) var<storage, read_write> dst_gray_words: array<u32>;

fn srgb_byte_to_linear(b: u32) -> f32 {
    let v = f32(b) * INV_255;
    if (v <= SRGB_CUT) {
        return v * SRGB_SLOPE;
    }
    return pow((v + SRGB_OFFSET) * SRGB_SCALE, SRGB_GAMMA);
}

fn load_rgb_byte(byte_idx: u32) -> u32 {
    let word = src_rgb_words[byte_idx >> 2u];
    let shift = (byte_idx & 3u) * 8u;
    return (word >> shift) & BYTE_MASK;
}

fn smootherstep01(x: f32) -> f32 {
    let t = clamp(x, 0.0, 1.0);
    return t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
}

fn eval_gain_byte(gx: u32, gy: u32) -> u32 {
    let x0 = gx * pc.step;
    let y0 = gy * pc.step;
    let x1 = min(x0 + pc.step, pc.src_width);
    let y1 = min(y0 + pc.step, pc.src_height);
    var sum_y: f32 = 0.0;
    var sum_peak: f32 = 0.0;
    var count: u32 = 0u;
    for (var py: u32 = y0; py < y1; py += 1u) {
        for (var px: u32 = x0; px < x1; px += 1u) {
            let base = (py * pc.src_width + px) * WORDS_PER_RGB_QUAD;
            let rl = srgb_byte_to_linear(load_rgb_byte(base));
            let gl = srgb_byte_to_linear(load_rgb_byte(base + 1u));
            let bl = srgb_byte_to_linear(load_rgb_byte(base + 2u));
            sum_y += pc.luma_r * rl + pc.luma_g * gl + pc.luma_b * bl;
            sum_peak += max(rl, max(gl, bl));
            count += 1u;
        }
    }
    let inv_n = 1.0 / f32(max(count, 1u));
    let eff_y = (1.0 - pc.peak_mix) * (sum_y * inv_n) + pc.peak_mix * (sum_peak * inv_n);
    if (eff_y <= pc.onset_linear) {
        return 0u;
    }
    let ramp = smootherstep01((eff_y - pc.onset_linear) * pc.inv_span);
    return u32(clamp(ramp, 0.0, 1.0) * 255.0 + 0.5) & BYTE_MASK;
}

@compute @workgroup_size(64, 1, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let word_idx = gid.x;
    if (word_idx >= pc.word_count || pc.dst_width == 0u || pc.dst_height == 0u) {
        return;
    }
    let total_px = pc.dst_width * pc.dst_height;
    let base_px = word_idx * PIXELS_PER_WORD;
    var packed: u32 = 0u;
    for (var k: u32 = 0u; k < PIXELS_PER_WORD; k += 1u) {
        let idx = base_px + k;
        if (idx < total_px) {
            let gx = idx % pc.dst_width;
            let gy = idx / pc.dst_width;
            packed |= eval_gain_byte(gx, gy) << (k * 8u);
        }
    }
    dst_gray_words[word_idx] = packed;
}
