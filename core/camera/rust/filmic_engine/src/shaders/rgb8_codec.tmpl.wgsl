/*! ---
name: rgb8_codec
description: "Packed 24-bit RGB8 (3 u32 words per 4 pixels) <-> RGBA32F GPU storage buffer codec with deterministic 1-LSB 3-channel R2-TPDF dithering"
--- */

//!include "./include/dither_tpdf.tmpl.wgsl"

alias RgbaPixel = vec4<f32>;

const WG_SIZE: u32 = 16u;
const PIXELS_PER_GROUP: u32 = 4u;
const WORDS_PER_GROUP: u32 = 3u;
const BYTE_MASK: u32 = 0xFFu;
const SHIFT_8: u32 = 8u;
const SHIFT_16: u32 = 16u;
const SHIFT_24: u32 = 24u;
const U8_MAX_F32: f32 = 255.0;
const INV_U8_MAX_F32: f32 = 1.0 / 255.0;
const ROUND_HALF_F32: f32 = 0.5;
const OPAQUE_ALPHA: f32 = 1.0;
const MODE_UNPACK: u32 = 0u;
const MODE_PACK_DITHERED: u32 = 2u;

struct Rgb8CodecPushConstants {
    pixel_count: u32,
    group_count: u32,
    grid_stride_x: u32,
    mode: u32,
    frame_width: u32,
    tile_offset_x: u32,
    tile_offset_y: u32,
    reserved_pad: u32,
}

var<push_constant> pc: Rgb8CodecPushConstants;

@group(0) @binding(0) var<storage, read_write> packed_words: array<u32>;
@group(0) @binding(1) var<storage, read_write> rgba_pixels: array<RgbaPixel>;

fn unpack_rgb8(r: u32, g: u32, b: u32) -> RgbaPixel {
    return RgbaPixel(
        f32(r) * INV_U8_MAX_F32,
        f32(g) * INV_U8_MAX_F32,
        f32(b) * INV_U8_MAX_F32,
        OPAQUE_ALPHA,
    );
}

fn quantize_channel(c: f32) -> u32 {
    var clamped = 0.0;
    if (c >= 0.0) {
        clamped = min(c, 1.0);
    }
    return u32(clamped * U8_MAX_F32 + ROUND_HALF_F32) & BYTE_MASK;
}

fn quantize_rgb8_for_pixel(px_idx: u32, px: RgbaPixel) -> vec3<u32> {
    var rgb = vec3<f32>(px.r, px.g, px.b);
    if (pc.mode == MODE_PACK_DITHERED) {
        let safe_w = max(pc.frame_width, 1u);
        let gx = i32(pc.tile_offset_x + (px_idx % safe_w));
        let gy = i32(pc.tile_offset_y + (px_idx / safe_w));
        rgb = apply_tpdf_dither_rgb(rgb, vec2<i32>(gx, gy));
    }
    return vec3<u32>(
        quantize_channel(rgb.r),
        quantize_channel(rgb.g),
        quantize_channel(rgb.b),
    );
}

@compute @workgroup_size(WG_SIZE, WG_SIZE)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let group_idx = global_id.y * pc.grid_stride_x + global_id.x;
    if (group_idx >= pc.group_count || pc.pixel_count == 0u) {
        return;
    }

    let word_base = group_idx * WORDS_PER_GROUP;
    let px_base = group_idx * PIXELS_PER_GROUP;

    if (pc.mode == MODE_UNPACK) {
        let w0 = packed_words[word_base];
        let w1 = packed_words[word_base + 1u];
        let w2 = packed_words[word_base + 2u];

        rgba_pixels[px_base] = unpack_rgb8(
            w0 & BYTE_MASK,
            (w0 >> SHIFT_8) & BYTE_MASK,
            (w0 >> SHIFT_16) & BYTE_MASK,
        );
        if (px_base + 1u < pc.pixel_count) {
            rgba_pixels[px_base + 1u] = unpack_rgb8(
                (w0 >> SHIFT_24) & BYTE_MASK,
                w1 & BYTE_MASK,
                (w1 >> SHIFT_8) & BYTE_MASK,
            );
        }
        if (px_base + 2u < pc.pixel_count) {
            rgba_pixels[px_base + 2u] = unpack_rgb8(
                (w1 >> SHIFT_16) & BYTE_MASK,
                (w1 >> SHIFT_24) & BYTE_MASK,
                w2 & BYTE_MASK,
            );
        }
        if (px_base + 3u < pc.pixel_count) {
            rgba_pixels[px_base + 3u] = unpack_rgb8(
                (w2 >> SHIFT_8) & BYTE_MASK,
                (w2 >> SHIFT_16) & BYTE_MASK,
                (w2 >> SHIFT_24) & BYTE_MASK,
            );
        }
        return;
    }

    let max_px = pc.pixel_count - 1u;
    let i0 = min(px_base, max_px);
    let i1 = min(px_base + 1u, max_px);
    let i2 = min(px_base + 2u, max_px);
    let i3 = min(px_base + 3u, max_px);
    let c0 = quantize_rgb8_for_pixel(i0, rgba_pixels[i0]);
    let c1 = quantize_rgb8_for_pixel(i1, rgba_pixels[i1]);
    let c2 = quantize_rgb8_for_pixel(i2, rgba_pixels[i2]);
    let c3 = quantize_rgb8_for_pixel(i3, rgba_pixels[i3]);

    packed_words[word_base] =
        c0.r | (c0.g << SHIFT_8) | (c0.b << SHIFT_16) | (c1.r << SHIFT_24);
    packed_words[word_base + 1u] =
        c1.g | (c1.b << SHIFT_8) | (c2.r << SHIFT_16) | (c2.g << SHIFT_24);
    packed_words[word_base + 2u] =
        c2.b | (c3.r << SHIFT_8) | (c3.g << SHIFT_16) | (c3.b << SHIFT_24);
}
