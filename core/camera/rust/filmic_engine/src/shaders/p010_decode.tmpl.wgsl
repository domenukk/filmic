/*! ---
name: p010_decode
description: "GPU 10-bit P010 YCbCr 4:2:0 bilinear chroma upsampling and ACEScct/HLG10/AppleLog decode to unbounded Linear Rec.2020 RGBA32F (full-frame or tiled)"
--- */

const WG_SIZE: u32 = 16u;
const P010_MSB_SHIFT: u32 = 6u;
const P010_BYTES_PER_SAMPLE: u32 = 2u;
const P010_BYTES_PER_CHROMA_PAIR: u32 = 4u;
const BYTE_MASK: u32 = 0xFFu;
const WORD16_MASK: u32 = 0xFFFFu;

const TRANSFER_ACESCCT_AP1: u32 = 1u;
const TRANSFER_HLG10_BT2020: u32 = 2u;
const TRANSFER_APPLE_LOG_BT2020: u32 = 3u;

const FLAG_FULL_RANGE: u32 = 1u;
const FLAG_BILINEAR_CHROMA: u32 = 2u;
const FLAG_ROTATE_90: u32 = 4u;
const FLAG_ROTATE_180: u32 = 8u;
const FLAG_CAMERA_HLG10_OOTF: u32 = 16u;
const FLAG_SWAP_UV: u32 = 32u;
const FLAG_REFRAME: u32 = 64u;
const PIXEL_CENTER_HALF: f32 = 0.5;
const ROTATION_FLAG_SHIFT: u32 = 2u;
const ROTATION_QUARTER_MASK: u32 = 3u;
const ROT_90_CW: u32 = 1u;
const ROT_180_CW: u32 = 2u;
const ROT_270_CW: u32 = 3u;

const MAX_10BIT_CODE_F32: f32 = 1023.0;
const VIDEO_RANGE_Y_OFFSET: f32 = 64.0;
const VIDEO_RANGE_Y_SCALE: f32 = 876.0;
const VIDEO_RANGE_C_OFFSET: f32 = 512.0;
const VIDEO_RANGE_C_SCALE: f32 = 896.0;

// ITU-R BT.2020 non-constant-luminance Y'CbCr -> R'G'B' coefficients & luma weights.
const BT2020_R_CR: f32 = 1.4746;
const BT2020_G_CB: f32 = 0.164553;
const BT2020_G_CR: f32 = 0.571353;
const BT2020_B_CB: f32 = 1.8814;
const BT2020_LUMA_R: f32 = 0.2627;
const BT2020_LUMA_G: f32 = 0.6780;
const BT2020_LUMA_B: f32 = 0.0593;
const HLG10_CAMERA_OOTF_EXPONENT: f32 = 0.2;
const CAMERA_HLG10_OOTF_MIDGREY_GAIN: f32 = 2.4616;

// Academy S-2016-001 ACEScct decode constants.
const ACESCCT_CUT_LOG: f32 = 0.15525114;
const ACESCCT_A: f32 = 10.540237;
const ACESCCT_B: f32 = 0.07290553;
const ACESCCT_SLOPE: f32 = 9.72;
const ACESCCT_OFFSET: f32 = 17.52;
const ACESCCT_MAX_LOG: f32 = 1.4679965;
const ACESCCT_TOE_MAX: f32 = 65504.0;

// Row-major AP1 (D60) -> ITU-R BT.2020 (D65) matrix (exact match with yuv-log).
const AP1_TO_REC2020_R0: f32 = 1.0258247;
const AP1_TO_REC2020_R1: f32 = -0.02005319;
const AP1_TO_REC2020_R2: f32 = -0.00577156;
const AP1_TO_REC2020_G0: f32 = -0.00223437;
const AP1_TO_REC2020_G1: f32 = 1.0045865;
const AP1_TO_REC2020_G2: f32 = -0.00235213;
const AP1_TO_REC2020_B0: f32 = -0.00501335;
const AP1_TO_REC2020_B1: f32 = -0.02529007;
const AP1_TO_REC2020_B2: f32 = 1.0303035;

// ITU-R BT.2100 / BT.2408 HLG10 constants (75% HLG = 1.0 diffuse white).
const HLG_A: f32 = 0.17883277;
const HLG_B: f32 = 0.28466892;
const HLG_C: f32 = 0.5599107;
const HLG_CUT: f32 = 0.5;
const HLG_LOW_DIVISOR: f32 = 3.0;
const HLG_LINEAR_SCALE: f32 = 0.083333336;
const HLG_BT2408_DIFFUSE_WHITE_SCALE: f32 = 3.7741175;

// Apple Log (BT.2020) inverse transfer constants.
const APPLE_LOG_R0: f32 = -0.05641088;
const APPLE_LOG_C: f32 = 47.287112;
const APPLE_LOG_BETA: f32 = 0.00964052;
const APPLE_LOG_GAMMA: f32 = 0.08550479;
const APPLE_LOG_DELTA: f32 = 0.69336945;
const APPLE_LOG_CUT_LOG: f32 = 0.2085284;

struct P010DecodeUniforms {
    full_width: u32,
    full_height: u32,
    tile_x: u32,
    tile_y: u32,
    tile_width: u32,
    tile_height: u32,
    y_stride_bytes: u32,
    uv_stride_bytes: u32,
    y_max_byte: u32,
    uv_max_byte: u32,
    transfer_kind: u32,
    flags: u32,
    reframe_x0: f32,
    reframe_y0: f32,
    reframe_inv_zoom: f32,
    reframe_pad: f32,
}

var<push_constant> pc: P010DecodeUniforms;

@group(0) @binding(0) var<storage, read> y_words: array<u32>;
@group(0) @binding(1) var<storage, read> uv_words: array<u32>;
@group(0) @binding(2) var<storage, read_write> out_pixels: array<vec4<f32>>;

// Padded 16x17 workgroup transpose tile eliminates shared-memory bank conflicts and turns
// 90°/270° portrait rotation into 100% coalesced sensor loads and coalesced upright stores.
var<workgroup> smem_transpose: array<array<vec4<f32>, 17>, 16>;

fn read_y_u10(byte_off: u32) -> u32 {
    let clamped = min(byte_off, pc.y_max_byte);
    let word = y_words[clamped >> 2u];
    let rem = clamped & 3u;
    if (rem <= 2u) {
        return ((word >> (rem * 8u)) & WORD16_MASK) >> P010_MSB_SHIFT;
    }
    let lo = (word >> 24u) & BYTE_MASK;
    let hi_word = y_words[min(clamped + 1u, pc.y_max_byte) >> 2u];
    let hi = hi_word & BYTE_MASK;
    return ((lo | (hi << 8u)) & WORD16_MASK) >> P010_MSB_SHIFT;
}

fn read_uv_u10(byte_off: u32) -> u32 {
    let clamped = min(byte_off, pc.uv_max_byte);
    let word = uv_words[clamped >> 2u];
    let rem = clamped & 3u;
    if (rem <= 2u) {
        return ((word >> (rem * 8u)) & WORD16_MASK) >> P010_MSB_SHIFT;
    }
    let lo = (word >> 24u) & BYTE_MASK;
    let hi_word = uv_words[min(clamped + 1u, pc.uv_max_byte) >> 2u];
    let hi = hi_word & BYTE_MASK;
    return ((lo | (hi << 8u)) & WORD16_MASK) >> P010_MSB_SHIFT;
}

fn sample_uv_pair(cx: u32, cy: u32) -> vec2<f32> {
    let base = cy * pc.uv_stride_bytes + cx * P010_BYTES_PER_CHROMA_PAIR;
    let c0 = f32(read_uv_u10(base));
    let c1 = f32(read_uv_u10(base + P010_BYTES_PER_SAMPLE));
    if ((pc.flags & FLAG_SWAP_UV) != 0u) {
        return vec2<f32>(c1, c0);
    }
    return vec2<f32>(c0, c1);
}

fn decode_aces_cct_scalar(cct: f32) -> f32 {
    if (cct <= ACESCCT_CUT_LOG) {
        return (cct - ACESCCT_B) / ACESCCT_A;
    }
    if (cct < ACESCCT_MAX_LOG) {
        return exp2(cct * ACESCCT_OFFSET - ACESCCT_SLOPE);
    }
    return ACESCCT_TOE_MAX;
}

fn decode_hlg_inv_oetf_scalar(hlg: f32) -> f32 {
    let e = clamp(hlg, 0.0, 1.0);
    if (e <= HLG_CUT) {
        return (e * e) / HLG_LOW_DIVISOR;
    }
    return (exp((e - HLG_C) / HLG_A) + HLG_B) * HLG_LINEAR_SCALE;
}

fn decode_hlg_bt2408_vec(rgb_log: vec3<f32>, apply_camera_ootf: bool) -> vec3<f32> {
    let norm = vec3<f32>(
        max(decode_hlg_inv_oetf_scalar(rgb_log.x), 0.0),
        max(decode_hlg_inv_oetf_scalar(rgb_log.y), 0.0),
        max(decode_hlg_inv_oetf_scalar(rgb_log.z), 0.0),
    );
    if (apply_camera_ootf) {
        let ys = BT2020_LUMA_R * norm.x + BT2020_LUMA_G * norm.y + BT2020_LUMA_B * norm.z;
        if (ys > 0.0) {
            let gain = exp2(HLG10_CAMERA_OOTF_EXPONENT * log2(ys)) * CAMERA_HLG10_OOTF_MIDGREY_GAIN;
            return norm * gain;
        }
        return vec3<f32>(0.0, 0.0, 0.0);
    }
    return norm * HLG_BT2408_DIFFUSE_WHITE_SCALE;
}

fn decode_apple_log_scalar(p_in: f32) -> f32 {
    let p = clamp(p_in, 0.0, 1.0);
    if (p <= APPLE_LOG_CUT_LOG) {
        return max(sqrt(p / APPLE_LOG_C) + APPLE_LOG_R0, 0.0);
    }
    return max(exp2((p - APPLE_LOG_DELTA) / APPLE_LOG_GAMMA) - APPLE_LOG_BETA, 0.0);
}

fn ap1_to_rec2020(ap1: vec3<f32>) -> vec3<f32> {
    let r = AP1_TO_REC2020_R0 * ap1.x + AP1_TO_REC2020_R1 * ap1.y + AP1_TO_REC2020_R2 * ap1.z;
    let g = AP1_TO_REC2020_G0 * ap1.x + AP1_TO_REC2020_G1 * ap1.y + AP1_TO_REC2020_G2 * ap1.z;
    let b = AP1_TO_REC2020_B0 * ap1.x + AP1_TO_REC2020_B1 * ap1.y + AP1_TO_REC2020_B2 * ap1.z;
    return vec3<f32>(r, g, b);
}

fn decode_sensor_p010_pixel(fx_u: u32, fy_u: u32) -> vec4<f32> {
    let y10 = f32(read_y_u10(fy_u * pc.y_stride_bytes + fx_u * P010_BYTES_PER_SAMPLE));

    let uv_w = max((pc.full_width + 1u) >> 1u, 1u);
    let uv_h = max((pc.full_height + 1u) >> 1u, 1u);
    let cx0 = min(fx_u >> 1u, uv_w - 1u);
    let cy0 = min(fy_u >> 1u, uv_h - 1u);
    var uv10 = sample_uv_pair(cx0, cy0);
    if ((pc.flags & FLAG_BILINEAR_CHROMA) != 0u) {
        let cx1 = min(cx0 + 1u, uv_w - 1u);
        let cy1 = min(cy0 + 1u, uv_h - 1u);
        var wx: f32 = 0.0;
        if ((fx_u & 1u) != 0u) {
            wx = 0.5;
        }
        var wy: f32 = 0.0;
        if ((fy_u & 1u) != 0u) {
            wy = 0.5;
        }
        let c10 = sample_uv_pair(cx1, cy0);
        let c01 = sample_uv_pair(cx0, cy1);
        let c11 = sample_uv_pair(cx1, cy1);
        uv10 = mix(mix(uv10, c10, wx), mix(c01, c11, wx), wy);
    }

    var y_norm: f32 = 0.0;
    var cb_norm: f32 = 0.0;
    var cr_norm: f32 = 0.0;
    if ((pc.flags & FLAG_FULL_RANGE) != 0u) {
        y_norm = y10 / MAX_10BIT_CODE_F32;
        cb_norm = (uv10.x - VIDEO_RANGE_C_OFFSET) / MAX_10BIT_CODE_F32;
        cr_norm = (uv10.y - VIDEO_RANGE_C_OFFSET) / MAX_10BIT_CODE_F32;
    } else {
        y_norm = (y10 - VIDEO_RANGE_Y_OFFSET) / VIDEO_RANGE_Y_SCALE;
        cb_norm = (uv10.x - VIDEO_RANGE_C_OFFSET) / VIDEO_RANGE_C_SCALE;
        cr_norm = (uv10.y - VIDEO_RANGE_C_OFFSET) / VIDEO_RANGE_C_SCALE;
    }

    let r_log = clamp(y_norm + BT2020_R_CR * cr_norm, 0.0, 1.0);
    let g_log = clamp(y_norm - BT2020_G_CB * cb_norm - BT2020_G_CR * cr_norm, 0.0, 1.0);
    let b_log = clamp(y_norm + BT2020_B_CB * cb_norm, 0.0, 1.0);

    var rec2020 = vec3<f32>(0.0, 0.0, 0.0);
    if (pc.transfer_kind == TRANSFER_ACESCCT_AP1) {
        let ap1 = vec3<f32>(
            decode_aces_cct_scalar(r_log),
            decode_aces_cct_scalar(g_log),
            decode_aces_cct_scalar(b_log),
        );
        rec2020 = ap1_to_rec2020(ap1);
    } else if (pc.transfer_kind == TRANSFER_HLG10_BT2020) {
        rec2020 = decode_hlg_bt2408_vec(
            vec3<f32>(r_log, g_log, b_log),
            (pc.flags & FLAG_CAMERA_HLG10_OOTF) != 0u,
        );
    } else {
        rec2020 = vec3<f32>(
            decode_apple_log_scalar(r_log),
            decode_apple_log_scalar(g_log),
            decode_apple_log_scalar(b_log),
        );
    }

    return vec4<f32>(rec2020, 1.0);
}

fn decode_upright_p010_pixel(ux: u32, uy: u32, max_x: u32, max_y: u32, rot_q: u32) -> vec4<f32> {
    var sx: u32 = 0u;
    var sy: u32 = 0u;
    if (rot_q == ROT_90_CW) {
        sx = min(uy, max_x);
        sy = max_y - min(ux, max_y);
    } else if (rot_q == ROT_180_CW) {
        sx = max_x - min(ux, max_x);
        sy = max_y - min(uy, max_y);
    } else if (rot_q == ROT_270_CW) {
        sx = max_x - min(uy, max_x);
        sy = min(ux, max_y);
    } else {
        sx = min(ux, max_x);
        sy = min(uy, max_y);
    }
    return decode_sensor_p010_pixel(sx, sy);
}

@compute @workgroup_size(WG_SIZE, WG_SIZE)
fn main(
    @builtin(global_invocation_id) global_id: vec3<u32>,
    @builtin(local_invocation_id) local_id: vec3<u32>,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
) {
    let lx = global_id.x;
    let ly = global_id.y;
    let max_x = max(pc.full_width, 1u) - 1u;
    let max_y = max(pc.full_height, 1u) - 1u;
    let rot_q = (pc.flags >> ROTATION_FLAG_SHIFT) & ROTATION_QUARTER_MASK;

    if ((pc.flags & FLAG_REFRAME) != 0u) {
        if (lx >= pc.tile_width || ly >= pc.tile_height) {
            return;
        }
        var max_ux: u32 = max_x;
        var max_uy: u32 = max_y;
        if (rot_q == ROT_90_CW || rot_q == ROT_270_CW) {
            max_ux = max_y;
            max_uy = max_x;
        }
        let ox = pc.tile_x + lx;
        let oy = pc.tile_y + ly;
        let half_px = vec2<f32>(PIXEL_CENTER_HALF, PIXEL_CENTER_HALF);
        let src_uv = clamp(
            vec2<f32>(pc.reframe_x0, pc.reframe_y0)
                + (vec2<f32>(f32(ox), f32(oy)) + half_px) * pc.reframe_inv_zoom
                - half_px,
            vec2<f32>(0.0, 0.0),
            vec2<f32>(f32(max_ux), f32(max_uy)),
        );
        let base_uv = floor(src_uv);
        let frac = src_uv - base_uv;
        let ux0 = min(u32(base_uv.x), max_ux);
        let uy0 = min(u32(base_uv.y), max_uy);
        let ux1 = min(ux0 + 1u, max_ux);
        let uy1 = min(uy0 + 1u, max_uy);
        let p00 = decode_upright_p010_pixel(ux0, uy0, max_x, max_y, rot_q);
        let p10 = decode_upright_p010_pixel(ux1, uy0, max_x, max_y, rot_q);
        let p01 = decode_upright_p010_pixel(ux0, uy1, max_x, max_y, rot_q);
        let p11 = decode_upright_p010_pixel(ux1, uy1, max_x, max_y, rot_q);
        let top = mix(p00.xyz, p10.xyz, frac.x);
        let bot = mix(p01.xyz, p11.xyz, frac.x);
        out_pixels[ly * pc.tile_width + lx] = vec4<f32>(mix(top, bot, frac.y), 1.0);
        return;
    }

    if (rot_q == ROT_90_CW || rot_q == ROT_270_CW) {
        let tx = local_id.x;
        let ty = local_id.y;
        let wg_ox = pc.tile_x + workgroup_id.x * WG_SIZE;
        let wg_oy = pc.tile_y + workgroup_id.y * WG_SIZE;
        var sx: u32 = 0u;
        var sy: u32 = 0u;
        if (rot_q == ROT_90_CW) {
            sx = min(wg_oy + tx, max_x);
            sy = max_y - min(wg_ox + ty, max_y);
        } else {
            sx = max_x - min(wg_oy + tx, max_x);
            sy = min(wg_ox + ty, max_y);
        }
        smem_transpose[ty][tx] = decode_sensor_p010_pixel(sx, sy);
        workgroupBarrier();
        if (lx < pc.tile_width && ly < pc.tile_height) {
            out_pixels[ly * pc.tile_width + lx] = smem_transpose[tx][ty];
        }
        return;
    }

    if (lx >= pc.tile_width || ly >= pc.tile_height) {
        return;
    }
    let ox = pc.tile_x + lx;
    let oy = pc.tile_y + ly;
    var fx_u: u32 = min(ox, max_x);
    var fy_u: u32 = min(oy, max_y);
    if (rot_q == ROT_180_CW) {
        fx_u = max_x - fx_u;
        fy_u = max_y - fy_u;
    }
    out_pixels[ly * pc.tile_width + lx] = decode_sensor_p010_pixel(fx_u, fy_u);
}
