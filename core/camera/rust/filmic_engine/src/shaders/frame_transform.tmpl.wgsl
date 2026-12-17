/*! ---
name: frame_transform
description: "Cross-platform GPU YUV420/BGRA/RGB crop-scale, format conversion, P010 decode, and video grading compute kernel (Vulkan & WebGPU)"
--- */

const WG_SIZE: u32 = 16u;

const OP_YUV420_TO_RGB: u32 = 0u;
const OP_BGRA_TO_RGB: u32 = 1u;
const OP_CROP_SCALE_BGRA: u32 = 2u;
const OP_CROP_SCALE_RGB: u32 = 3u;
const OP_VIDEO_GRADE_RGB: u32 = 4u;
const OP_SYNTHETIC_SCENE_RGB: u32 = 6u;
const OP_TEST_PATTERN_RGB: u32 = 7u;
const OP_UNPACK_ARGB_TO_RGB: u32 = 8u;
const OP_UNPACK_RGBA_TO_RGB: u32 = 9u;
const OP_RGB_TO_NV12: u32 = 10u;
const OP_RGB_TO_P010: u32 = 11u;
const OP_P010_TO_SRGB8: u32 = 12u;
const OP_AF_SALIENCY_GRID: u32 = 13u;

const LOG_TRANSFER_ACESCCT: u32 = 1u;
const LOG_TRANSFER_HLG10: u32 = 2u;
const LOG_TRANSFER_APPLE_LOG: u32 = 3u;

const ROT_MASK: u32 = 3u;
const ROT_90: u32 = 1u;
const ROT_180: u32 = 2u;
const ROT_270: u32 = 3u;
const FLAG_MIRROR_HORIZONTAL: u32 = 4u;
const FLAG_IS_HLG: u32 = 8u;
const FLAG_IS_ALREADY_LOG: u32 = 16u;
const FLAG_SWAP_CHROMA_UV: u32 = 32u;

const RGB_CHANNELS_U32: u32 = 3u;
const RGBA_CHANNELS_U32: u32 = 4u;
const PIXELS_PER_RGB_GROUP_U32: u32 = 4u;
const WORDS_PER_RGB_GROUP_U32: u32 = 3u;
const BYTE_MASK_U32: u32 = 0xFFu;
const WORD16_MASK_U32: u32 = 0xFFFFu;
const BYTE_SHIFT_8: u32 = 8u;
const BYTE_SHIFT_16: u32 = 16u;
const BYTE_SHIFT_24: u32 = 24u;
const WORD_BYTE_SHIFT: u32 = 2u;
const WORD_BYTE_MASK: u32 = 3u;
const BYTE_MAX_U32: u32 = 255u;
const BYTE_MAX_I32: i32 = 255;

const CHROMA_OFFSET: i32 = 128;
const YUV_FP_SHIFT: u32 = 16u;
const V_TO_R_FP: i32 = 89830;
const U_TO_G_FP: i32 = 22127;
const V_TO_G_FP: i32 = 45744;
const U_TO_B_FP: i32 = 113538;

const BILINEAR_FP_BITS: u32 = 8u;
const BILINEAR_FP_ONE: u32 = 256u;
const BILINEAR_FP_MASK: u32 = 255u;
const BILINEAR_WEIGHT_BITS: u32 = 16u;
const BILINEAR_WEIGHT_ROUND: u32 = 32768u;

const INV_BYTE_MAX_F32: f32 = 1.0 / 255.0;
const BYTE_MAX_F32: f32 = 255.0;
const MIDPOINT_HALF: f32 = 0.5;

const SYNTH_R_BASE: f32 = 44.0;
const SYNTH_R_SPAN: f32 = 180.0;
const SYNTH_G_BASE: f32 = 38.0;
const SYNTH_G_SPAN: f32 = 168.0;
const SYNTH_B_BASE: f32 = 32.0;
const SYNTH_B_U_WEIGHT: f32 = 0.5;
const SYNTH_B_SPAN: f32 = 150.0;

const PATTERN_BAR_COUNT: u32 = 8u;
const PATTERN_BAR_INDEX_MAX: u32 = 7u;
const PATTERN_LOW_CODE: u32 = 36u;
const PATTERN_HIGH_CODE: u32 = 220u;
const PATTERN_BIT_R: u32 = 4u;
const PATTERN_BIT_G: u32 = 2u;
const PATTERN_BIT_B: u32 = 1u;
const PATTERN_CHROMA_WEIGHT: u32 = 2u;
const PATTERN_LUMA_WEIGHT: u32 = 3u;
const PATTERN_MIX_DENOM: u32 = 5u;

// BT.709 encode weights (×256): limited range for SDR NV12, full range for P010 Log. Must match
// `native_video_bridge::yuv_encode` (CPU path) and the BT.709 stream tags.
const SDR8_Y_R_COEFF: i32 = 47;
const SDR8_Y_G_COEFF: i32 = 157;
const SDR8_Y_B_COEFF: i32 = 16;
const SDR8_U_R_COEFF: i32 = -26;
const SDR8_U_G_COEFF: i32 = -86;
const SDR8_U_B_COEFF: i32 = 112;
const SDR8_V_R_COEFF: i32 = 112;
const SDR8_V_G_COEFF: i32 = -102;
const SDR8_V_B_COEFF: i32 = -10;
const SDR8_ROUND_BIAS: i32 = 128;
const SDR8_LUMA_OFFSET: i32 = 16;
const SDR8_LUMA_MIN: i32 = 16;
const SDR8_LUMA_MAX: i32 = 235;
const SDR8_CHROMA_MIN: i32 = 16;
const SDR8_CHROMA_MAX: i32 = 240;

const P010_WIDEN_LEFT_SHIFT: u32 = 2u;
const P010_WIDEN_RIGHT_SHIFT: u32 = 6u;
const P010_MSB_SHIFT: u32 = 6u;
const P010_Y_R_COEFF: i32 = 54;
const P010_Y_G_COEFF: i32 = 183;
const P010_Y_B_COEFF: i32 = 19;
const P010_U_R_COEFF: i32 = -29;
const P010_U_G_COEFF: i32 = -99;
const P010_U_B_COEFF: i32 = 128;
const P010_V_R_COEFF: i32 = 128;
const P010_V_G_COEFF: i32 = -116;
const P010_V_B_COEFF: i32 = -12;
const P010_CHROMA_BIAS: i32 = 512;
const P010_SAMPLE_MIN: i32 = 0;
const P010_SAMPLE_MAX: i32 = 1023;
const CHROMA_SUBSAMPLE_STEP: u32 = 2u;
const P010_BYTES_PER_SAMPLE_U32: u32 = 2u;
const MAX_10BIT_CODE_F32: f32 = 1023.0;
const VIDEO_RANGE_Y_OFFSET_10BIT: f32 = 64.0;
const VIDEO_RANGE_Y_SCALE_10BIT: f32 = 876.0;
const VIDEO_RANGE_C_OFFSET_10BIT: f32 = 512.0;
const VIDEO_RANGE_C_SCALE_10BIT: f32 = 896.0;
const BT2020_R_CR: f32 = 1.4746;
const BT2020_G_CB: f32 = 0.164553;
const BT2020_G_CR: f32 = 0.571353;
const BT2020_B_CB: f32 = 1.8814;

struct FrameTransformPushConstants {
    op_mode: u32,
    src_width: u32,
    src_height: u32,
    dst_width: u32,
    dst_height: u32,
    crop_x: u32,
    crop_w: u32,
    crop_y: u32,
    crop_h: u32,
    rot_and_flags: u32,
    y_row_stride: u32,
    y_pixel_stride: u32,
    u_offset: u32,
    u_row_stride: u32,
    u_pixel_stride: u32,
    v_offset: u32,
    v_row_stride: u32,
    v_pixel_stride: u32,
    y_max: u32,
    u_max: u32,
    v_max: u32,
    frame_seed: i32,
    exposure_ev: f32,
    contrast: f32,
    warmth: f32,
    tint: f32,
    saturation: f32,
    highlight_rolloff: f32,
    shadow_lift: f32,
    grain_amount: f32,
    total_items: u32,
    grid_stride_x: u32,
}

var<push_constant> pc: FrameTransformPushConstants;

@group(0) @binding(0) var<storage, read> src_words: array<u32>;
@group(0) @binding(1) var<storage, read_write> dst_words: array<u32>;

struct BilinearTap {
    idx0: u32,
    idx1: u32,
    frac: u32,
}

fn select_u32(false_val: u32, true_val: u32, cond: bool) -> u32 {
    if (cond) {
        return true_val;
    }
    return false_val;
}

fn select_bool(false_val: bool, true_val: bool, cond: bool) -> bool {
    if (cond) {
        return true_val;
    }
    return false_val;
}

fn read_raw_u8(byte_offset: u32) -> u32 {
    let word = src_words[byte_offset >> WORD_BYTE_SHIFT];
    let shift = (byte_offset & WORD_BYTE_MASK) * BYTE_SHIFT_8;
    return (word >> shift) & BYTE_MASK_U32;
}

fn map_axis_coord(i: u32, target_len: u32, src_len: u32, start: u32, span: u32, invert: bool) -> u32 {
    let max_src = select_u32(0u, src_len - 1u, src_len > 0u);
    let clamped_span = clamp(span, 1u, max(src_len, 1u));
    let clamped_start = min(start, max_src);
    let n = max(target_len, 1u);
    let mapped = select_u32(i, target_len - 1u - i, invert);
    let pos = clamped_start + (mapped * clamped_span) / n;
    return min(pos, max_src);
}

fn bilinear_tap(i: u32, target_len: u32, src_len: u32, start: u32, span: u32) -> BilinearTap {
    let max_src = select_u32(0u, src_len - 1u, src_len > 0u);
    let clamped_span = clamp(span, 1u, max(src_len, 1u));
    let clamped_start = min(start, max_src);
    let n = max(target_len, 1u);
    let prod = i * clamped_span;
    let q = prod / n;
    let r = prod % n;
    let pos_fp = clamped_start * BILINEAR_FP_ONE + q * BILINEAR_FP_ONE + (r * BILINEAR_FP_ONE) / n;
    let idx0 = min(pos_fp >> BILINEAR_FP_BITS, max_src);
    let idx1 = min(idx0 + 1u, max_src);
    let frac = pos_fp & BILINEAR_FP_MASK;
    return BilinearTap(idx0, idx1, frac);
}

//!include "./include/transfer_curves.tmpl.wgsl"
//!include "./include/grain_common.tmpl.wgsl"
//!include "./include/dither_tpdf.tmpl.wgsl"
//!include "./include/oklab_core.tmpl.wgsl"
//!include "./include/agx_tonemap.tmpl.wgsl"
//!include "./include/color_science.tmpl.wgsl"
//!include "./include/frame_transform_video_grade.tmpl.wgsl"

fn eval_mapped_src_coords(x: u32, y: u32) -> vec2<u32> {
    let rot_code = pc.rot_and_flags & ROT_MASK;
    let mirror = (pc.rot_and_flags & FLAG_MIRROR_HORIZONTAL) != 0u;
    let transposed = (rot_code == ROT_90) || (rot_code == ROT_270);
    let x_src_len = select_u32(pc.src_width, pc.src_height, transposed);
    let y_src_len = select_u32(pc.src_height, pc.src_width, transposed);
    let x_invert = select_bool(mirror, !mirror, (rot_code == ROT_90) || (rot_code == ROT_180));
    let y_invert = (rot_code == ROT_180) || (rot_code == ROT_270);
    let mapped_x = map_axis_coord(x, pc.dst_width, x_src_len, pc.crop_x, pc.crop_w, x_invert);
    let mapped_y = map_axis_coord(y, pc.dst_height, y_src_len, pc.crop_y, pc.crop_h, y_invert);
    let sx = select_u32(mapped_x, mapped_y, transposed);
    let sy = select_u32(mapped_y, mapped_x, transposed);
    return vec2<u32>(sx, sy);
}

fn eval_crop_scale_rgb(p_idx: u32, x: u32, y: u32) -> vec3<u32> {
    if (pc.crop_x == 0u && pc.crop_y == 0u && pc.crop_w == pc.src_width && pc.crop_h == pc.src_height && pc.src_width == pc.dst_width && pc.src_height == pc.dst_height) {
        let base = p_idx * RGB_CHANNELS_U32;
        return vec3<u32>(read_raw_u8(base), read_raw_u8(base + 1u), read_raw_u8(base + 2u));
    }
    let tap_x = bilinear_tap(x, pc.dst_width, pc.src_width, pc.crop_x, pc.crop_w);
    let tap_y = bilinear_tap(y, pc.dst_height, pc.src_height, pc.crop_y, pc.crop_h);
    let inv_fx = BILINEAR_FP_ONE - tap_x.frac;
    let inv_fy = BILINEAR_FP_ONE - tap_y.frac;
    let w00 = inv_fx * inv_fy;
    let w10 = tap_x.frac * inv_fy;
    let w01 = inv_fx * tap_y.frac;
    let w11 = tap_x.frac * tap_y.frac;
    let src_row_bytes = pc.src_width * RGB_CHANNELS_U32;
    let row0 = tap_y.idx0 * src_row_bytes;
    let row1 = tap_y.idx1 * src_row_bytes;
    let o0 = tap_x.idx0 * RGB_CHANNELS_U32;
    let o1 = tap_x.idx1 * RGB_CHANNELS_U32;
    var out_rgb = vec3<u32>(0u, 0u, 0u);
    for (var c: u32 = 0u; c < RGB_CHANNELS_U32; c = c + 1u) {
        let sum = read_raw_u8(row0 + o0 + c) * w00
            + read_raw_u8(row0 + o1 + c) * w10
            + read_raw_u8(row1 + o0 + c) * w01
            + read_raw_u8(row1 + o1 + c) * w11
            + BILINEAR_WEIGHT_ROUND;
        out_rgb[c] = (sum >> BILINEAR_WEIGHT_BITS) & BYTE_MASK_U32;
    }
    return out_rgb;
}

fn eval_rgb_pixel(p_idx: u32, x: u32, y: u32) -> vec3<u32> {
    if (pc.op_mode == OP_YUV420_TO_RGB) {
        let src_xy = eval_mapped_src_coords(x, y);
        let sx = src_xy.x;
        let sy = src_xy.y;
        let yi = min(sy * pc.y_row_stride + sx * pc.y_pixel_stride, pc.y_max);
        let cxs = sx >> 1u;
        let cys = sy >> 1u;
        let ui = min(cys * pc.u_row_stride + cxs * pc.u_pixel_stride, pc.u_max);
        let vi = min(cys * pc.v_row_stride + cxs * pc.v_pixel_stride, pc.v_max);
        let yv = i32(read_raw_u8(yi));
        let uv = i32(read_raw_u8(pc.u_offset + ui)) - CHROMA_OFFSET;
        let vv = i32(read_raw_u8(pc.v_offset + vi)) - CHROMA_OFFSET;
        let r = u32(clamp(yv + ((V_TO_R_FP * vv) >> YUV_FP_SHIFT), 0, BYTE_MAX_I32));
        let g = u32(clamp(yv - ((U_TO_G_FP * uv + V_TO_G_FP * vv) >> YUV_FP_SHIFT), 0, BYTE_MAX_I32));
        let b = u32(clamp(yv + ((U_TO_B_FP * uv) >> YUV_FP_SHIFT), 0, BYTE_MAX_I32));
        return vec3<u32>(r, g, b);
    }

    if (pc.op_mode == OP_BGRA_TO_RGB) {
        let src_xy = eval_mapped_src_coords(x, y);
        let idx = src_xy.y * pc.y_row_stride + src_xy.x * RGBA_CHANNELS_U32;
        let b = read_raw_u8(min(idx, pc.y_max));
        let g = read_raw_u8(min(idx + 1u, pc.y_max));
        let r = read_raw_u8(min(idx + 2u, pc.y_max));
        return vec3<u32>(r, g, b);
    }

    if (pc.op_mode == OP_CROP_SCALE_RGB) {
        return eval_crop_scale_rgb(p_idx, x, y);
    }

    if (pc.op_mode == OP_VIDEO_GRADE_RGB) {
        return eval_video_grade_rgb(p_idx, x, y);
    }

    if (pc.op_mode == OP_SYNTHETIC_SCENE_RGB) {
        let w_denom = f32(max(select_u32(0u, pc.dst_width - 1u, pc.dst_width > 0u), 1u));
        let h_denom = f32(max(select_u32(0u, pc.dst_height - 1u, pc.dst_height > 0u), 1u));
        let u = f32(x) / w_denom;
        let v = f32(y) / h_denom;
        let r = u32(clamp(round(SYNTH_R_BASE + u * SYNTH_R_SPAN), 0.0, BYTE_MAX_F32));
        let g = u32(clamp(round(SYNTH_G_BASE + v * SYNTH_G_SPAN), 0.0, BYTE_MAX_F32));
        let b = u32(clamp(round(SYNTH_B_BASE + (1.0 - u * SYNTH_B_U_WEIGHT) * SYNTH_B_SPAN), 0.0, BYTE_MAX_F32));
        return vec3<u32>(r, g, b);
    }

    if (pc.op_mode == OP_TEST_PATTERN_RGB) {
        let safe_w = max(pc.dst_width, 1u);
        let safe_h = max(pc.dst_height, 1u);
        let denom_h = max(select_u32(0u, safe_h - 1u, safe_h > 0u), 1u);
        let luma_ramp = (y * BYTE_MAX_U32) / denom_h;
        let bar_index = min((x * PATTERN_BAR_COUNT) / safe_w, PATTERN_BAR_INDEX_MAX);
        let bar_bits = PATTERN_BAR_INDEX_MAX - bar_index;
        let bar_r = select_u32(PATTERN_LOW_CODE, PATTERN_HIGH_CODE, (bar_bits & PATTERN_BIT_R) != 0u);
        let bar_g = select_u32(PATTERN_LOW_CODE, PATTERN_HIGH_CODE, (bar_bits & PATTERN_BIT_G) != 0u);
        let bar_b = select_u32(PATTERN_LOW_CODE, PATTERN_HIGH_CODE, (bar_bits & PATTERN_BIT_B) != 0u);
        let r = min((bar_r * PATTERN_CHROMA_WEIGHT + luma_ramp * PATTERN_LUMA_WEIGHT) / PATTERN_MIX_DENOM, BYTE_MAX_U32);
        let g = min((bar_g * PATTERN_CHROMA_WEIGHT + luma_ramp * PATTERN_LUMA_WEIGHT) / PATTERN_MIX_DENOM, BYTE_MAX_U32);
        let b = min((bar_b * PATTERN_CHROMA_WEIGHT + luma_ramp * PATTERN_LUMA_WEIGHT) / PATTERN_MIX_DENOM, BYTE_MAX_U32);
        return vec3<u32>(r, g, b);
    }

    if (pc.op_mode == OP_UNPACK_ARGB_TO_RGB) {
        let word = src_words[min(p_idx, pc.y_max)];
        return vec3<u32>((word >> BYTE_SHIFT_16) & BYTE_MASK_U32, (word >> BYTE_SHIFT_8) & BYTE_MASK_U32, word & BYTE_MASK_U32);
    }

    if (pc.op_mode == OP_P010_TO_SRGB8) {
        return eval_p010_to_srgb8(x, y);
    }

    // OP_UNPACK_RGBA_TO_RGB
    let word = src_words[min(p_idx, pc.y_max)];
    return vec3<u32>(word & BYTE_MASK_U32, (word >> BYTE_SHIFT_8) & BYTE_MASK_U32, (word >> BYTE_SHIFT_16) & BYTE_MASK_U32);
}

fn eval_bgra_pixel(x: u32, y: u32) -> u32 {
    if (pc.crop_x == 0u && pc.crop_y == 0u && pc.crop_w == pc.src_width && pc.crop_h == pc.src_height && pc.src_width == pc.dst_width && pc.src_height == pc.dst_height) {
        let base = y * pc.y_row_stride + x * RGBA_CHANNELS_U32;
        let b = read_raw_u8(min(base, pc.y_max));
        let g = read_raw_u8(min(base + 1u, pc.y_max));
        let r = read_raw_u8(min(base + 2u, pc.y_max));
        let a = read_raw_u8(min(base + 3u, pc.y_max));
        return b | (g << BYTE_SHIFT_8) | (r << BYTE_SHIFT_16) | (a << BYTE_SHIFT_24);
    }
    let tap_x = bilinear_tap(x, pc.dst_width, pc.src_width, pc.crop_x, pc.crop_w);
    let tap_y = bilinear_tap(y, pc.dst_height, pc.src_height, pc.crop_y, pc.crop_h);
    let inv_fx = BILINEAR_FP_ONE - tap_x.frac;
    let inv_fy = BILINEAR_FP_ONE - tap_y.frac;
    let w00 = inv_fx * inv_fy;
    let w10 = tap_x.frac * inv_fy;
    let w01 = inv_fx * tap_y.frac;
    let w11 = tap_x.frac * tap_y.frac;
    let row0 = tap_y.idx0 * pc.y_row_stride;
    let row1 = tap_y.idx1 * pc.y_row_stride;
    let o0 = tap_x.idx0 * RGBA_CHANNELS_U32;
    let o1 = tap_x.idx1 * RGBA_CHANNELS_U32;
    var packed: u32 = 0u;
    for (var c: u32 = 0u; c < RGBA_CHANNELS_U32; c = c + 1u) {
        let sum = read_raw_u8(min(row0 + o0 + c, pc.y_max)) * w00
            + read_raw_u8(min(row0 + o1 + c, pc.y_max)) * w10
            + read_raw_u8(min(row1 + o0 + c, pc.y_max)) * w01
            + read_raw_u8(min(row1 + o1 + c, pc.y_max)) * w11
            + BILINEAR_WEIGHT_ROUND;
        let ch = (sum >> BILINEAR_WEIGHT_BITS) & BYTE_MASK_U32;
        packed = packed | (ch << (c * BYTE_SHIFT_8));
    }
    return packed;
}

fn sample_yuv_encode_rgb(dx: u32, dy: u32) -> vec3<i32> {
    let sy = min(pc.crop_y + (dy * pc.crop_h) / max(pc.dst_height, 1u), pc.src_height - 1u);
    let sx = min(pc.crop_x + (dx * pc.crop_w) / max(pc.dst_width, 1u), pc.src_width - 1u);
    let base = (sy * pc.src_width + sx) * RGB_CHANNELS_U32;
    let r = i32(read_raw_u8(min(base, pc.y_max)));
    let g = i32(read_raw_u8(min(base + 1u, pc.y_max)));
    let b = i32(read_raw_u8(min(base + 2u, pc.y_max)));
    return vec3<i32>(r, g, b);
}

fn sdr8_luma_at(dx: u32, dy: u32) -> u32 {
    let c = sample_yuv_encode_rgb(dx, dy);
    let y = clamp(
        ((SDR8_Y_R_COEFF * c.r + SDR8_Y_G_COEFF * c.g + SDR8_Y_B_COEFF * c.b + SDR8_ROUND_BIAS) >> BYTE_SHIFT_8)
            + SDR8_LUMA_OFFSET,
        SDR8_LUMA_MIN,
        SDR8_LUMA_MAX,
    );
    return u32(y) & BYTE_MASK_U32;
}

fn sample_yuv_encode_rgb_2x2_avg(x0: u32, y0: u32) -> vec3<i32> {
    let x1 = min(x0 + 1u, max(pc.dst_width, 1u) - 1u);
    let y1 = min(y0 + 1u, max(pc.dst_height, 1u) - 1u);
    let s = sample_yuv_encode_rgb(x0, y0)
        + sample_yuv_encode_rgb(x1, y0)
        + sample_yuv_encode_rgb(x0, y1)
        + sample_yuv_encode_rgb(x1, y1);
    return (s + vec3<i32>(2, 2, 2)) >> vec3<u32>(2u, 2u, 2u);
}

fn sdr8_chroma_pair(uv_idx: u32) -> u32 {
    let uv_cols = max((pc.dst_width + 1u) / CHROMA_SUBSAMPLE_STEP, 1u);
    let uv_col = uv_idx % uv_cols;
    let uv_y = uv_idx / uv_cols;
    let c = sample_yuv_encode_rgb_2x2_avg(uv_col * CHROMA_SUBSAMPLE_STEP, uv_y * CHROMA_SUBSAMPLE_STEP);
    let u = u32(clamp(
        ((SDR8_U_R_COEFF * c.r + SDR8_U_G_COEFF * c.g + SDR8_U_B_COEFF * c.b + SDR8_ROUND_BIAS) >> BYTE_SHIFT_8)
            + CHROMA_OFFSET,
        SDR8_CHROMA_MIN,
        SDR8_CHROMA_MAX,
    )) & BYTE_MASK_U32;
    let v = u32(clamp(
        ((SDR8_V_R_COEFF * c.r + SDR8_V_G_COEFF * c.g + SDR8_V_B_COEFF * c.b + SDR8_ROUND_BIAS) >> BYTE_SHIFT_8)
            + CHROMA_OFFSET,
        SDR8_CHROMA_MIN,
        SDR8_CHROMA_MAX,
    )) & BYTE_MASK_U32;
    if ((pc.rot_and_flags & FLAG_SWAP_CHROMA_UV) != 0u) {
        return v | (u << BYTE_SHIFT_8);
    }
    return u | (v << BYTE_SHIFT_8);
}

fn widen_10bit(c: vec3<i32>) -> vec3<i32> {
    return vec3<i32>(
        (c.r << P010_WIDEN_LEFT_SHIFT) | (c.r >> P010_WIDEN_RIGHT_SHIFT),
        (c.g << P010_WIDEN_LEFT_SHIFT) | (c.g >> P010_WIDEN_RIGHT_SHIFT),
        (c.b << P010_WIDEN_LEFT_SHIFT) | (c.b >> P010_WIDEN_RIGHT_SHIFT)
    );
}

fn p010_luma_at(dx: u32, dy: u32) -> u32 {
    let c10 = widen_10bit(sample_yuv_encode_rgb(dx, dy));
    let y10 = clamp(
        (P010_Y_R_COEFF * c10.r + P010_Y_G_COEFF * c10.g + P010_Y_B_COEFF * c10.b + SDR8_ROUND_BIAS) >> BYTE_SHIFT_8,
        P010_SAMPLE_MIN,
        P010_SAMPLE_MAX,
    );
    return (u32(y10) << P010_MSB_SHIFT) & WORD16_MASK_U32;
}

fn p010_chroma_pair(uv_idx: u32) -> u32 {
    let uv_cols = max((pc.dst_width + 1u) / CHROMA_SUBSAMPLE_STEP, 1u);
    let uv_col = uv_idx % uv_cols;
    let uv_y = uv_idx / uv_cols;
    let c10 = widen_10bit(sample_yuv_encode_rgb_2x2_avg(uv_col * CHROMA_SUBSAMPLE_STEP, uv_y * CHROMA_SUBSAMPLE_STEP));
    let u10 = (u32(clamp(
        ((P010_U_R_COEFF * c10.r + P010_U_G_COEFF * c10.g + P010_U_B_COEFF * c10.b + SDR8_ROUND_BIAS) >> BYTE_SHIFT_8)
            + P010_CHROMA_BIAS,
        P010_SAMPLE_MIN,
        P010_SAMPLE_MAX,
    )) << P010_MSB_SHIFT) & WORD16_MASK_U32;
    let v10 = (u32(clamp(
        ((P010_V_R_COEFF * c10.r + P010_V_G_COEFF * c10.g + P010_V_B_COEFF * c10.b + SDR8_ROUND_BIAS) >> BYTE_SHIFT_8)
            + P010_CHROMA_BIAS,
        P010_SAMPLE_MIN,
        P010_SAMPLE_MAX,
    )) << P010_MSB_SHIFT) & WORD16_MASK_U32;
    if ((pc.rot_and_flags & FLAG_SWAP_CHROMA_UV) != 0u) {
        return v10 | (u10 << BYTE_SHIFT_16);
    }
    return u10 | (v10 << BYTE_SHIFT_16);
}

const AF_FACE_GRID_COLS: u32 = 16u;
const AF_FACE_GRID_ROWS: u32 = 12u;
const AF_FACE_GRID_CELLS: u32 = 192u;
const AF_OBJ_SEARCH_STEPS: u32 = 13u;
const AF_OBJ_STEP_DIVISOR: f32 = 12.0;
const AF_OBJ_NORM_SPAN: f32 = 2.0;
const AF_OBJ_SEARCH_RADIUS: f32 = 0.10;
const AF_OBJ_COORD_MIN: f32 = 0.04;
const AF_OBJ_COORD_MAX: f32 = 0.96;
const AF_SOBEL_GAIN: f32 = 2.2;
const AF_SKIN_LUMA_R: f32 = 0.299;
const AF_SKIN_LUMA_G: f32 = 0.587;
const AF_SKIN_LUMA_B: f32 = 0.114;
const AF_SKIN_LUMA_MIN: f32 = 0.12;
const AF_SKIN_LUMA_MAX: f32 = 0.94;
const AF_CB_BIAS: f32 = 128.0;
const AF_CB_R: f32 = 43.0;
const AF_CB_G: f32 = 84.7;
const AF_CB_B: f32 = 127.7;
const AF_CR_R: f32 = 127.7;
const AF_CR_G: f32 = 106.9;
const AF_CR_B: f32 = 20.8;
const AF_CB_TARGET: f32 = 108.0;
const AF_CB_SPREAD: f32 = 28.0;
const AF_CR_TARGET: f32 = 152.0;
const AF_CR_SPREAD: f32 = 26.0;
const AF_CHROMA_DELTA_MAX: f32 = 2.0;
const AF_SKIN_BLUE_RATIO_MIN: f32 = 0.85;
const AF_SKIN_WARMTH_HIGH: f32 = 1.0;
const AF_SKIN_WARMTH_LOW: f32 = 0.45;
const AF_FACE_BASE_WEIGHT: f32 = 0.55;
const AF_FACE_EDGE_WEIGHT: f32 = 0.45;
const AF_OBJ_COLOR_DIST_GAIN: f32 = 1.55;
const AF_OBJ_COLOR_SIM_MIN: f32 = 0.03;
const AF_OBJ_RADIAL_FALLOFF_GAIN: f32 = 0.72;
const AF_OBJ_RADIAL_FALLOFF_MIN: f32 = 0.06;
const AF_OBJ_EDGE_BASE: f32 = 0.30;
const AF_OBJ_EDGE_WEIGHT: f32 = 0.70;
const AF_WORDS_PER_CELL: u32 = 2u;
const AF_MIN_BORDER_COORD: u32 = 1u;
const AF_BORDER_MARGIN: u32 = 2u;
const AF_MIN_BORDER_DIM: u32 = 3u;

fn af_sample_rgb_at(px: u32, py: u32) -> vec3<f32> {
    let safe_w = max(pc.src_width, 1u);
    let base = (py * safe_w + px) * RGB_CHANNELS_U32;
    let r = f32(read_raw_u8(min(base, pc.y_max))) * INV_BYTE_MAX_F32;
    let g = f32(read_raw_u8(min(base + 1u, pc.y_max))) * INV_BYTE_MAX_F32;
    let b = f32(read_raw_u8(min(base + 2u, pc.y_max))) * INV_BYTE_MAX_F32;
    return vec3<f32>(r, g, b);
}

fn af_luma_at(px: u32, py: u32) -> f32 {
    let rgb = af_sample_rgb_at(px, py);
    return LUMA_R * rgb.r + LUMA_G * rgb.g + LUMA_B * rgb.b;
}

fn af_local_sobel_gradient(px: u32, py: u32) -> f32 {
    let gx = af_luma_at(px + 1u, py) - af_luma_at(px - 1u, py);
    let gy = af_luma_at(px, py + 1u) - af_luma_at(px, py - 1u);
    return clamp(sqrt(gx * gx + gy * gy) * AF_SOBEL_GAIN, 0.0, 1.0);
}

fn af_skin_portrait_likelihood(px: u32, py: u32) -> f32 {
    let rgb = af_sample_rgb_at(px, py);
    let luma = AF_SKIN_LUMA_R * rgb.r + AF_SKIN_LUMA_G * rgb.g + AF_SKIN_LUMA_B * rgb.b;
    if (luma < AF_SKIN_LUMA_MIN || luma > AF_SKIN_LUMA_MAX) {
        return 0.0;
    }
    let cb = AF_CB_BIAS - AF_CB_R * rgb.r - AF_CB_G * rgb.g + AF_CB_B * rgb.b;
    let cr = AF_CB_BIAS + AF_CR_R * rgb.r - AF_CR_G * rgb.g - AF_CR_B * rgb.b;
    let blue_chroma_delta = clamp(abs(cb - AF_CB_TARGET) / AF_CB_SPREAD, 0.0, AF_CHROMA_DELTA_MAX);
    let red_chroma_delta = clamp(abs(cr - AF_CR_TARGET) / AF_CR_SPREAD, 0.0, AF_CHROMA_DELTA_MAX);
    var warmth_bonus = AF_SKIN_WARMTH_LOW;
    if (rgb.r > rgb.g && rgb.g >= rgb.b * AF_SKIN_BLUE_RATIO_MIN) {
        warmth_bonus = AF_SKIN_WARMTH_HIGH;
    }
    let chroma_mid = (blue_chroma_delta + red_chroma_delta) * MIDPOINT_HALF;
    return clamp(clamp(1.0 - chroma_mid, 0.0, 1.0) * warmth_bonus, 0.0, 1.0);
}

fn eval_af_saliency_cell(item_idx: u32) -> vec2<f32> {
    let safe_w = max(pc.src_width, AF_MIN_BORDER_DIM);
    let safe_h = max(pc.src_height, AF_MIN_BORDER_DIM);
    let max_inner_x = safe_w - AF_BORDER_MARGIN;
    let max_inner_y = safe_h - AF_BORDER_MARGIN;
    if (item_idx < AF_FACE_GRID_CELLS) {
        let gx = item_idx % AF_FACE_GRID_COLS;
        let gy = item_idx / AF_FACE_GRID_COLS;
        let nx = (f32(gx) + MIDPOINT_HALF) / f32(AF_FACE_GRID_COLS);
        let ny = (f32(gy) + MIDPOINT_HALF) / f32(AF_FACE_GRID_ROWS);
        let px = clamp(u32(nx * f32(safe_w)), AF_MIN_BORDER_COORD, max_inner_x);
        let py = clamp(u32(ny * f32(safe_h)), AF_MIN_BORDER_COORD, max_inner_y);
        let skin = af_skin_portrait_likelihood(px, py);
        let edge = af_local_sobel_gradient(px, py);
        let base_score = skin * (AF_FACE_BASE_WEIGHT + AF_FACE_EDGE_WEIGHT * edge);
        return vec2<f32>(base_score, edge);
    }
    let obj_idx = item_idx - AF_FACE_GRID_CELLS;
    let sx = obj_idx % AF_OBJ_SEARCH_STEPS;
    let sy = obj_idx / AF_OBJ_SEARCH_STEPS;
    let ref_x = pc.exposure_ev;
    let ref_y = pc.contrast;
    let anchor_x = pc.warmth;
    let anchor_y = pc.tint;
    let max_w_idx = safe_w - 1u;
    let max_h_idx = safe_h - 1u;
    let anchor_px = min(u32(round(clamp(anchor_x, 0.0, 1.0) * f32(max_w_idx))), max_w_idx);
    let anchor_py = min(u32(round(clamp(anchor_y, 0.0, 1.0) * f32(max_h_idx))), max_h_idx);
    let target_rgb = af_sample_rgb_at(anchor_px, anchor_py);
    let tx = (f32(sx) / AF_OBJ_STEP_DIVISOR) * AF_OBJ_NORM_SPAN - 1.0;
    let ty = (f32(sy) / AF_OBJ_STEP_DIVISOR) * AF_OBJ_NORM_SPAN - 1.0;
    let nx = clamp(ref_x + tx * AF_OBJ_SEARCH_RADIUS, AF_OBJ_COORD_MIN, AF_OBJ_COORD_MAX);
    let ny = clamp(ref_y + ty * AF_OBJ_SEARCH_RADIUS, AF_OBJ_COORD_MIN, AF_OBJ_COORD_MAX);
    let px = clamp(u32(nx * f32(safe_w)), AF_MIN_BORDER_COORD, max_inner_x);
    let py = clamp(u32(ny * f32(safe_h)), AF_MIN_BORDER_COORD, max_inner_y);
    let cand_rgb = af_sample_rgb_at(px, py);
    let diff = cand_rgb - target_rgb;
    let color_dist = sqrt(dot(diff, diff));
    let color_sim = clamp(1.0 - color_dist * AF_OBJ_COLOR_DIST_GAIN, AF_OBJ_COLOR_SIM_MIN, 1.0);
    let edge = af_local_sobel_gradient(px, py);
    let spatial_prior = clamp(1.0 - AF_OBJ_RADIAL_FALLOFF_GAIN * sqrt(tx * tx + ty * ty), AF_OBJ_RADIAL_FALLOFF_MIN, 1.0);
    let weight = (AF_OBJ_EDGE_BASE + AF_OBJ_EDGE_WEIGHT * edge) * color_sim * spatial_prior;
    return vec2<f32>(weight, edge);
}

@compute @workgroup_size(WG_SIZE, WG_SIZE)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let item_idx = global_id.y * pc.grid_stride_x + global_id.x;
    if (item_idx >= pc.total_items) {
        return;
    }

    if (pc.op_mode == OP_AF_SALIENCY_GRID) {
        let cell = eval_af_saliency_cell(item_idx);
        let dst_base = item_idx * AF_WORDS_PER_CELL;
        dst_words[dst_base] = bitcast<u32>(cell.x);
        dst_words[dst_base + 1u] = bitcast<u32>(cell.y);
        return;
    }

    if (pc.op_mode == OP_CROP_SCALE_BGRA) {
        let x = item_idx % pc.dst_width;
        let y = item_idx / pc.dst_width;
        dst_words[item_idx] = eval_bgra_pixel(x, y);
        return;
    }

    if (pc.op_mode == OP_RGB_TO_NV12) {
        if (item_idx < pc.u_offset) {
            let p0 = item_idx * PIXELS_PER_RGB_GROUP_U32;
            let p1 = p0 + 1u;
            let p2 = p0 + 2u;
            let p3 = p0 + 3u;
            let y0 = sdr8_luma_at(p0 % pc.dst_width, p0 / pc.dst_width);
            let y1 = sdr8_luma_at(p1 % pc.dst_width, p1 / pc.dst_width);
            let y2 = sdr8_luma_at(p2 % pc.dst_width, p2 / pc.dst_width);
            let y3 = sdr8_luma_at(p3 % pc.dst_width, p3 / pc.dst_width);
            dst_words[item_idx] = y0 | (y1 << BYTE_SHIFT_8) | (y2 << BYTE_SHIFT_16) | (y3 << BYTE_SHIFT_24);
        } else {
            let pair0 = (item_idx - pc.u_offset) * CHROMA_SUBSAMPLE_STEP;
            let uv0 = sdr8_chroma_pair(pair0);
            let uv1 = sdr8_chroma_pair(pair0 + 1u);
            dst_words[item_idx] = uv0 | (uv1 << BYTE_SHIFT_16);
        }
        return;
    }

    if (pc.op_mode == OP_RGB_TO_P010) {
        if (item_idx < pc.u_offset) {
            let p0 = item_idx * CHROMA_SUBSAMPLE_STEP;
            let p1 = p0 + 1u;
            let y0 = p010_luma_at(p0 % pc.dst_width, p0 / pc.dst_width);
            let y1 = p010_luma_at(p1 % pc.dst_width, p1 / pc.dst_width);
            dst_words[item_idx] = y0 | (y1 << BYTE_SHIFT_16);
        } else {
            let pair = item_idx - pc.u_offset;
            dst_words[item_idx] = p010_chroma_pair(pair);
        }
        return;
    }

    let total_pixels = max(pc.dst_width * pc.dst_height, 1u);
    let max_pixel = total_pixels - 1u;
    let p0 = min(item_idx * PIXELS_PER_RGB_GROUP_U32, max_pixel);
    let p1 = min(item_idx * PIXELS_PER_RGB_GROUP_U32 + 1u, max_pixel);
    let p2 = min(item_idx * PIXELS_PER_RGB_GROUP_U32 + 2u, max_pixel);
    let p3 = min(item_idx * PIXELS_PER_RGB_GROUP_U32 + 3u, max_pixel);

    let c0 = eval_rgb_pixel(p0, p0 % pc.dst_width, p0 / pc.dst_width);
    let c1 = eval_rgb_pixel(p1, p1 % pc.dst_width, p1 / pc.dst_width);
    let c2 = eval_rgb_pixel(p2, p2 % pc.dst_width, p2 / pc.dst_width);
    let c3 = eval_rgb_pixel(p3, p3 % pc.dst_width, p3 / pc.dst_width);

    let out_base = item_idx * WORDS_PER_RGB_GROUP_U32;
    dst_words[out_base] = (c0.r & BYTE_MASK_U32) | ((c0.g & BYTE_MASK_U32) << BYTE_SHIFT_8) | ((c0.b & BYTE_MASK_U32) << BYTE_SHIFT_16) | ((c1.r & BYTE_MASK_U32) << BYTE_SHIFT_24);
    dst_words[out_base + 1u] = (c1.g & BYTE_MASK_U32) | ((c1.b & BYTE_MASK_U32) << BYTE_SHIFT_8) | ((c2.r & BYTE_MASK_U32) << BYTE_SHIFT_16) | ((c2.g & BYTE_MASK_U32) << BYTE_SHIFT_24);
    dst_words[out_base + 2u] = (c2.b & BYTE_MASK_U32) | ((c3.r & BYTE_MASK_U32) << BYTE_SHIFT_8) | ((c3.g & BYTE_MASK_U32) << BYTE_SHIFT_16) | ((c3.b & BYTE_MASK_U32) << BYTE_SHIFT_24);
}
