/*! ---
name: preview_downsample
description: "Fused crop, dihedral TIFF orientation, IEC 61966-2-1 linear-light area-box downsample, and 1-LSB R2-TPDF dithering into packed 24-bit RGB8"
params:
  - RGB8_INPUT = bool := false
test-matrix:
  - { RGB8_INPUT: false }
  - { RGB8_INPUT: true }
--- */

//!include "./include/dither_tpdf.tmpl.wgsl"
//!include "./include/transfer_curves.tmpl.wgsl"

alias RgbaPixel = vec4<f32>;

const WG_SIZE: u32 = 16u;
const PIXELS_PER_GROUP: u32 = 4u;
const WORDS_PER_GROUP: u32 = 3u;
const RGB_CHANNELS_U32: u32 = 3u;
const WORD_BYTE_SHIFT: u32 = 2u;
const WORD_BYTE_MASK: u32 = 3u;
const BYTE_MASK: u32 = 0xFFu;
const SHIFT_8: u32 = 8u;
const SHIFT_16: u32 = 16u;
const SHIFT_24: u32 = 24u;
const U8_MAX_F32: f32 = 255.0;
const INV_U8_MAX_F32: f32 = 1.0 / 255.0;
const ROUND_HALF_F32: f32 = 0.5;
const MAX_BOX_SAMPLES_PER_AXIS: u32 = 64u;

const ORIENT_TOP_RIGHT: u32 = 2u;
const ORIENT_BOTTOM_RIGHT: u32 = 3u;
const ORIENT_BOTTOM_LEFT: u32 = 4u;
const ORIENT_LEFT_TOP: u32 = 5u;
const ORIENT_RIGHT_TOP: u32 = 6u;
const ORIENT_RIGHT_BOTTOM: u32 = 7u;
const ORIENT_LEFT_BOTTOM: u32 = 8u;

struct PreviewDownsamplePushConstants {
    src_width: u32,
    src_height: u32,
    crop_x: u32,
    crop_y: u32,
    crop_width: u32,
    crop_height: u32,
    dst_width: u32,
    dst_height: u32,
    orientation_tag: u32,
    group_count: u32,
    grid_stride_x: u32,
    reserved_pad: u32,
}

var<push_constant> pc: PreviewDownsamplePushConstants;

//!if RGB8_INPUT
@group(0) @binding(0) var<storage, read> src_words: array<u32>;
//!else
@group(0) @binding(0) var<storage, read> src_rgba: array<RgbaPixel>;
//!endif
@group(0) @binding(1) var<storage, read_write> dst_words: array<u32>;

fn clamp_unit_f32(c: f32) -> f32 {
    return iec_clamp_unit_f32(c);
}

fn quantize_channel(c: f32) -> u32 {
    let clamped = clamp_unit_f32(c);
    return u32(clamped * U8_MAX_F32 + ROUND_HALF_F32) & BYTE_MASK;
}

fn quantize_dithered_srgb(srgb_val: vec3<f32>, dx: u32, dy: u32) -> vec3<u32> {
    let dithered = apply_tpdf_dither_rgb(srgb_val, vec2<i32>(i32(dx), i32(dy)));
    return vec3<u32>(
        quantize_channel(dithered.r),
        quantize_channel(dithered.g),
        quantize_channel(dithered.b),
    );
}

//!if RGB8_INPUT
const SRGB8_TO_LINEAR: array<f32, 256> = array<f32, 256>(
    0.00000000, 0.00030353, 0.00060705, 0.00091058, 0.00121411, 0.00151763, 0.00182116, 0.00212469,
    0.00242822, 0.00273174, 0.00303527, 0.00334654, 0.00367651, 0.00402472, 0.00439144, 0.00477695,
    0.00518152, 0.00560539, 0.00604883, 0.00651209, 0.00699541, 0.00749903, 0.00802319, 0.00856813,
    0.00913406, 0.00972122, 0.01032982, 0.01096009, 0.01161224, 0.01228649, 0.01298303, 0.01370208,
    0.01444384, 0.01520852, 0.01599629, 0.01680738, 0.01764196, 0.01850022, 0.01938236, 0.02028856,
    0.02121901, 0.02217389, 0.02315337, 0.02415763, 0.02518686, 0.02624122, 0.02732089, 0.02842604,
    0.02955684, 0.03071344, 0.03189603, 0.03310477, 0.03433981, 0.03560131, 0.03688945, 0.03820437,
    0.03954624, 0.04091520, 0.04231141, 0.04373503, 0.04518620, 0.04666509, 0.04817183, 0.04970657,
    0.05126946, 0.05286065, 0.05448028, 0.05612849, 0.05780544, 0.05951124, 0.06124606, 0.06301002,
    0.06480327, 0.06662595, 0.06847817, 0.07036010, 0.07227185, 0.07421357, 0.07618539, 0.07818743,
    0.08021983, 0.08228271, 0.08437622, 0.08650047, 0.08865559, 0.09084172, 0.09305897, 0.09530747,
    0.09758735, 0.09989873, 0.10224174, 0.10461649, 0.10702311, 0.10946172, 0.11193243, 0.11443538,
    0.11697067, 0.11953843, 0.12213878, 0.12477182, 0.12743768, 0.13013647, 0.13286832, 0.13563333,
    0.13843162, 0.14126329, 0.14412847, 0.14702727, 0.14995979, 0.15292616, 0.15592647, 0.15896083,
    0.16202939, 0.16513219, 0.16826940, 0.17144111, 0.17464741, 0.17788842, 0.18116425, 0.18447499,
    0.18782078, 0.19120169, 0.19461784, 0.19806932, 0.20155625, 0.20507874, 0.20863687, 0.21223076,
    0.21586053, 0.21952623, 0.22322798, 0.22696590, 0.23074007, 0.23455061, 0.23839760, 0.24228115,
    0.24620135, 0.25015831, 0.25415212, 0.25818288, 0.26225069, 0.26635563, 0.27049783, 0.27467734,
    0.27889431, 0.28314877, 0.28744087, 0.29177067, 0.29613829, 0.30054381, 0.30498734, 0.30946895,
    0.31398875, 0.31854680, 0.32314324, 0.32777813, 0.33245155, 0.33716366, 0.34191445, 0.34670410,
    0.35153264, 0.35640016, 0.36130682, 0.36625263, 0.37123770, 0.37626216, 0.38132605, 0.38642946,
    0.39157251, 0.39675525, 0.40197781, 0.40724024, 0.41254264, 0.41788509, 0.42326769, 0.42869052,
    0.43415368, 0.43965721, 0.44520122, 0.45078582, 0.45641103, 0.46207702, 0.46778381, 0.47353151,
    0.47932020, 0.48514995, 0.49102089, 0.49693301, 0.50288647, 0.50888133, 0.51491767, 0.52099562,
    0.52711517, 0.53327644, 0.53947949, 0.54572451, 0.55201143, 0.55834043, 0.56471151, 0.57112485,
    0.57758045, 0.58407843, 0.59061885, 0.59720182, 0.60382736, 0.61049557, 0.61720657, 0.62396044,
    0.63075715, 0.63759691, 0.64447969, 0.65140563, 0.65837485, 0.66538733, 0.67244315, 0.67954248,
    0.68668532, 0.69387180, 0.70110190, 0.70837581, 0.71569353, 0.72305512, 0.73046076, 0.73791045,
    0.74540424, 0.75294220, 0.76052451, 0.76815116, 0.77582222, 0.78353781, 0.79129797, 0.79910272,
    0.80695230, 0.81484658, 0.82278574, 0.83076990, 0.83879900, 0.84687322, 0.85499263, 0.86315721,
    0.87136710, 0.87962240, 0.88792312, 0.89626938, 0.90466118, 0.91309863, 0.92158186, 0.93011087,
    0.93868572, 0.94730651, 0.95597333, 0.96468627, 0.97344530, 0.98225057, 0.99110210, 1.00000000,
);

fn read_src_u8(byte_offset: u32) -> u32 {
    let word = src_words[byte_offset >> WORD_BYTE_SHIFT];
    let shift = (byte_offset & WORD_BYTE_MASK) * SHIFT_8;
    return (word >> shift) & BYTE_MASK;
}

fn read_src_rgb8(pixel_index: u32) -> vec3<u32> {
    let base = pixel_index * RGB_CHANNELS_U32;
    return vec3<u32>(
        read_src_u8(base),
        read_src_u8(base + 1u),
        read_src_u8(base + 2u),
    );
}
//!else
fn clamp_unit_rgb(px: RgbaPixel) -> vec3<f32> {
    return vec3<f32>(
        clamp_unit_f32(px.r),
        clamp_unit_f32(px.g),
        clamp_unit_f32(px.b),
    );
}
//!endif

fn upright_dims(crop_w: u32, crop_h: u32, orientation_tag: u32) -> vec2<u32> {
    if (orientation_tag >= ORIENT_LEFT_TOP && orientation_tag <= ORIENT_LEFT_BOTTOM) {
        return vec2<u32>(crop_h, crop_w);
    }
    return vec2<u32>(crop_w, crop_h);
}

fn stored_coord_in_crop(
    ux: u32,
    uy: u32,
    crop_w: u32,
    crop_h: u32,
    orientation_tag: u32,
) -> vec2<u32> {
    let last_x = crop_w - 1u;
    let last_y = crop_h - 1u;
    if (orientation_tag == ORIENT_TOP_RIGHT) {
        return vec2<u32>(last_x - ux, uy);
    }
    if (orientation_tag == ORIENT_BOTTOM_RIGHT) {
        return vec2<u32>(last_x - ux, last_y - uy);
    }
    if (orientation_tag == ORIENT_BOTTOM_LEFT) {
        return vec2<u32>(ux, last_y - uy);
    }
    if (orientation_tag == ORIENT_LEFT_TOP) {
        return vec2<u32>(uy, ux);
    }
    if (orientation_tag == ORIENT_RIGHT_TOP) {
        return vec2<u32>(uy, last_y - ux);
    }
    if (orientation_tag == ORIENT_RIGHT_BOTTOM) {
        return vec2<u32>(last_x - uy, last_y - ux);
    }
    if (orientation_tag == ORIENT_LEFT_BOTTOM) {
        return vec2<u32>(last_x - uy, ux);
    }
    return vec2<u32>(ux, uy);
}

fn mul_div_floor(a: u32, b: u32, d: u32) -> u32 {
    let q = b / d;
    let r = b % d;
    return a * q + (a * r) / d;
}

fn mul_div_ceil(a: u32, b: u32, d: u32) -> u32 {
    let q = b / d;
    let r = b % d;
    return a * q + (a * r + (d - 1u)) / d;
}

fn sample_output_rgb8(px_idx: u32, upright: vec2<u32>) -> vec3<u32> {
    let dx = px_idx % pc.dst_width;
    let dy = px_idx / pc.dst_width;
    let max_sx = pc.src_width - 1u;
    let max_sy = pc.src_height - 1u;

    if (pc.dst_width == upright.x && pc.dst_height == upright.y) {
        let local_xy = stored_coord_in_crop(
            dx,
            dy,
            pc.crop_width,
            pc.crop_height,
            pc.orientation_tag,
        );
        let sx = min(pc.crop_x + local_xy.x, max_sx);
        let sy = min(pc.crop_y + local_xy.y, max_sy);
        let src_idx = sy * pc.src_width + sx;
//!if RGB8_INPUT
        return read_src_rgb8(src_idx);
//!else
        return quantize_dithered_srgb(clamp_unit_rgb(src_rgba[src_idx]), dx, dy);
//!endif
    }

    var ux0 = dx;
    var ux1 = dx + 1u;
    if (pc.dst_width != upright.x) {
        ux0 = min(mul_div_floor(dx, upright.x, pc.dst_width), upright.x - 1u);
        ux1 = max(min(mul_div_ceil(dx + 1u, upright.x, pc.dst_width), upright.x), ux0 + 1u);
    }

    var uy0 = dy;
    var uy1 = dy + 1u;
    if (pc.dst_height != upright.y) {
        uy0 = min(mul_div_floor(dy, upright.y, pc.dst_height), upright.y - 1u);
        uy1 = max(min(mul_div_ceil(dy + 1u, upright.y, pc.dst_height), upright.y), uy0 + 1u);
    }

    let span_x = ux1 - ux0;
    let span_y = uy1 - uy0;
    let step_x = (span_x + (MAX_BOX_SAMPLES_PER_AXIS - 1u)) / MAX_BOX_SAMPLES_PER_AXIS;
    let step_y = (span_y + (MAX_BOX_SAMPLES_PER_AXIS - 1u)) / MAX_BOX_SAMPLES_PER_AXIS;

    var sample_count: u32 = 0u;
    var sum_lin = vec3<f32>(0.0, 0.0, 0.0);
    var uy = uy0;
    loop {
        if (uy >= uy1) {
            break;
        }
        var row_lin = vec3<f32>(0.0, 0.0, 0.0);
        var ux = ux0;
        loop {
            if (ux >= ux1) {
                break;
            }
            let local_xy = stored_coord_in_crop(
                ux,
                uy,
                pc.crop_width,
                pc.crop_height,
                pc.orientation_tag,
            );
            let sx = min(pc.crop_x + local_xy.x, max_sx);
            let sy = min(pc.crop_y + local_xy.y, max_sy);
            let src_idx = sy * pc.src_width + sx;
//!if RGB8_INPUT
            let rgb_u8 = read_src_rgb8(src_idx);
            row_lin = row_lin + vec3<f32>(
                SRGB8_TO_LINEAR[rgb_u8.r],
                SRGB8_TO_LINEAR[rgb_u8.g],
                SRGB8_TO_LINEAR[rgb_u8.b],
            );
//!else
            let srgb_px = clamp_unit_rgb(src_rgba[src_idx]);
            row_lin = row_lin + iec_eotf_vec(srgb_px);
//!endif
            sample_count = sample_count + 1u;
            ux = ux + step_x;
        }
        sum_lin = sum_lin + row_lin;
        uy = uy + step_y;
    }

    let inv_count = 1.0 / f32(max(sample_count, 1u));
    let srgb_avg = iec_oetf_vec(sum_lin * inv_count);
    return quantize_dithered_srgb(srgb_avg, dx, dy);
}

@compute @workgroup_size(WG_SIZE, WG_SIZE)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let group_idx = global_id.y * pc.grid_stride_x + global_id.x;
    let total_dst_pixels = pc.dst_width * pc.dst_height;
    if (
        group_idx >= pc.group_count ||
        total_dst_pixels == 0u ||
        pc.src_width == 0u ||
        pc.src_height == 0u ||
        pc.crop_width == 0u ||
        pc.crop_height == 0u
    ) {
        return;
    }

    let upright = upright_dims(pc.crop_width, pc.crop_height, pc.orientation_tag);
    let max_px = total_dst_pixels - 1u;
    let px_base = group_idx * PIXELS_PER_GROUP;
    let word_base = group_idx * WORDS_PER_GROUP;

    let c0 = sample_output_rgb8(min(px_base, max_px), upright);
    let c1 = sample_output_rgb8(min(px_base + 1u, max_px), upright);
    let c2 = sample_output_rgb8(min(px_base + 2u, max_px), upright);
    let c3 = sample_output_rgb8(min(px_base + 3u, max_px), upright);

    dst_words[word_base] =
        c0.r | (c0.g << SHIFT_8) | (c0.b << SHIFT_16) | (c1.r << SHIFT_24);
    dst_words[word_base + 1u] =
        c1.g | (c1.b << SHIFT_8) | (c2.r << SHIFT_16) | (c2.g << SHIFT_24);
    dst_words[word_base + 2u] =
        c2.b | (c3.r << SHIFT_8) | (c3.g << SHIFT_16) | (c3.b << SHIFT_24);
}
