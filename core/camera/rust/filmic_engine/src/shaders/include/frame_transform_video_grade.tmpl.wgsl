/*! ---
name: frame_transform_video_grade
description: "Unified GPU video Log/P010 transfer curves and OP_VIDEO_GRADE_RGB grading built on shared color_science, agx_tonemap, and grain_common modules"
--- */

const ACESCCT_CUT_LOG: f32 = 0.15525114;
const ACESCCT_A: f32 = 10.540237;
const ACESCCT_B: f32 = 0.07290553;
const ACESCCT_SLOPE: f32 = 9.72;
const ACESCCT_OFFSET: f32 = 17.52;
const ACESCCT_MAX_LOG: f32 = 1.4679965;
const ACESCCT_TOE_MAX: f32 = 65504.0;

const HLG_A: f32 = 0.17883277;
const HLG_B: f32 = 0.28466892;
const HLG_C: f32 = 0.5599107;
const HLG_CUT: f32 = 0.5;
const HLG_LOW_DIVISOR: f32 = 3.0;
const HLG_LINEAR_SCALE: f32 = 0.083333336;

const AP1_TO_SRGB_R0: f32 = 1.705051;
const AP1_TO_SRGB_R1: f32 = -0.62179214;
const AP1_TO_SRGB_R2: f32 = -0.083258875;
const AP1_TO_SRGB_G0: f32 = -0.13025641;
const AP1_TO_SRGB_G1: f32 = 1.1408048;
const AP1_TO_SRGB_G2: f32 = -0.010548368;
const AP1_TO_SRGB_B0: f32 = -0.024003357;
const AP1_TO_SRGB_B1: f32 = -0.12896897;
const AP1_TO_SRGB_B2: f32 = 1.1529723;

const APPLE_LOG_R0: f32 = -0.05641088;
const APPLE_LOG_C: f32 = 47.287112;
const APPLE_LOG_BETA: f32 = 0.00964052;
const APPLE_LOG_GAMMA: f32 = 0.08550479;
const APPLE_LOG_DELTA: f32 = 0.69336945;
const APPLE_LOG_CUT_LOG: f32 = 0.2085284;

const BT2020_TO_SRGB_R0: f32 = 1.660491;
const BT2020_TO_SRGB_R1: f32 = -0.5876411;
const BT2020_TO_SRGB_R2: f32 = -0.07284986;
const BT2020_TO_SRGB_G0: f32 = -0.12455047;
const BT2020_TO_SRGB_G1: f32 = 1.1328999;
const BT2020_TO_SRGB_G2: f32 = -0.00834942;
const BT2020_TO_SRGB_B0: f32 = -0.01815076;
const BT2020_TO_SRGB_B1: f32 = -0.1005789;
const BT2020_TO_SRGB_B2: f32 = 1.1187297;

const WARMTH_CHANNEL_GAIN_SCALE: f32 = 0.18;
const TINT_GREEN_GAIN_SCALE: f32 = 0.12;
const MIN_WB_CHANNEL_GAIN: f32 = 0.1;
const GRAIN_PARABOLIC_SCALE: f32 = 4.0;
const GRAIN_AMPLITUDE_SCALE: f32 = 0.035;
const GRAIN_DYE_DISPERSION_R: f32 = 1.02;
const GRAIN_DYE_DISPERSION_G: f32 = 1.00;
const GRAIN_DYE_DISPERSION_B: f32 = 0.98;
const GRAIN_VIDEO_FINE_FREQ: f32 = 0.85;
const GRAIN_VIDEO_COARSE_FREQ: f32 = 0.45;
const GRAIN_VIDEO_FINE_WEIGHT: f32 = 0.65;
const GRAIN_VIDEO_COARSE_WEIGHT: f32 = 0.35;
const GRAIN_VIDEO_HERMITE_VAR_COMP: f32 = 1.3461538;
const GRAIN_VIDEO_FINE_SALT: u32 = 0x9E3779B9u;

// Adapter accessors satisfying shared `color_science.tmpl.wgsl` entrypoints on `FrameTransformPushConstants`.
fn pc_lens_shading_r() -> f32 { return 0.0; }
fn pc_lens_shading_g() -> f32 { return 0.0; }
fn pc_lens_shading_b() -> f32 { return 0.0; }
fn pc_curves_toe_r() -> f32 { return 0.0; }
fn pc_curves_shoulder_r() -> f32 { return 0.0; }
fn pc_curves_toe_g() -> f32 { return 0.0; }
fn pc_curves_shoulder_g() -> f32 { return 0.0; }
fn pc_curves_toe_b() -> f32 { return 0.0; }
fn pc_curves_shoulder_b() -> f32 { return 0.0; }
fn pc_mono_contrast_filter() -> i32 { return 0; }
fn pc_shadow_lift() -> f32 { return pc.shadow_lift; }
fn pc_highlight_rolloff() -> f32 { return pc.highlight_rolloff; }
fn pc_contrast() -> f32 { return pc.contrast; }

fn srgb_to_scene_linear(srgb: f32) -> f32 {
    return iec_eotf_channel(srgb);
}

fn linear_to_srgb_display_scalar(lin: f32) -> f32 {
    return iec_oetf_channel(lin);
}

fn linear_to_srgb_display_vec(lin: vec3<f32>) -> vec3<f32> {
    return iec_oetf_vec(lin);
}

fn decode_aces_cct(cct: f32) -> f32 {
    if (cct <= ACESCCT_CUT_LOG) { return max((cct - ACESCCT_B) / ACESCCT_A, 0.0); }
    if (cct < ACESCCT_MAX_LOG) { return exp2(cct * ACESCCT_OFFSET - ACESCCT_SLOPE); }
    return ACESCCT_TOE_MAX;
}

fn decode_aces_cct_unclamped(cct: f32) -> f32 {
    if (cct <= ACESCCT_CUT_LOG) { return (cct - ACESCCT_B) / ACESCCT_A; }
    if (cct < ACESCCT_MAX_LOG) { return exp2(cct * ACESCCT_OFFSET - ACESCCT_SLOPE); }
    return ACESCCT_TOE_MAX;
}

fn decode_hlg(hlg: f32) -> f32 {
    let clamped = clamp(hlg, 0.0, 1.0);
    if (clamped <= HLG_CUT) { return (clamped * clamped) / HLG_LOW_DIVISOR; }
    return (exp((clamped - HLG_C) / HLG_A) + HLG_B) * HLG_LINEAR_SCALE;
}

fn decode_apple_log(log_val: f32) -> f32 {
    let p = clamp(log_val, 0.0, 1.0);
    if (p <= APPLE_LOG_CUT_LOG) { return max(sqrt(p / APPLE_LOG_C) + APPLE_LOG_R0, 0.0); }
    return max(exp2((p - APPLE_LOG_DELTA) / APPLE_LOG_GAMMA) - APPLE_LOG_BETA, 0.0);
}

fn bt2020_linear_to_srgb_linear(rgb: vec3<f32>) -> vec3<f32> {
    let r = BT2020_TO_SRGB_R0 * rgb.r + BT2020_TO_SRGB_R1 * rgb.g + BT2020_TO_SRGB_R2 * rgb.b;
    let g = BT2020_TO_SRGB_G0 * rgb.r + BT2020_TO_SRGB_G1 * rgb.g + BT2020_TO_SRGB_G2 * rgb.b;
    let b = BT2020_TO_SRGB_B0 * rgb.r + BT2020_TO_SRGB_B1 * rgb.g + BT2020_TO_SRGB_B2 * rgb.b;
    return vec3<f32>(r, g, b);
}

fn ap1_to_srgb_linear(ap1: vec3<f32>) -> vec3<f32> {
    let r = AP1_TO_SRGB_R0 * ap1.r + AP1_TO_SRGB_R1 * ap1.g + AP1_TO_SRGB_R2 * ap1.b;
    let g = AP1_TO_SRGB_G0 * ap1.r + AP1_TO_SRGB_G1 * ap1.g + AP1_TO_SRGB_G2 * ap1.b;
    let b = AP1_TO_SRGB_B0 * ap1.r + AP1_TO_SRGB_B1 * ap1.g + AP1_TO_SRGB_B2 * ap1.b;
    return vec3<f32>(r, g, b);
}

fn quantize_u8(norm: f32) -> u32 {
    return u32(clamp(clamp(norm, 0.0, 1.0) * BYTE_MAX_F32 + MIDPOINT_HALF, 0.0, BYTE_MAX_F32));
}

fn read_p010_u10(byte_offset: u32, max_byte: u32) -> u32 {
    let lo = read_raw_u8(min(byte_offset, max_byte));
    let hi = read_raw_u8(min(byte_offset + 1u, max_byte));
    return ((lo | (hi << BYTE_SHIFT_8)) >> P010_MSB_SHIFT) & WORD16_MASK_U32;
}

fn scene_linear_to_display_srgb_u8(linear_val: f32) -> u32 {
    let pos = max(linear_val, 0.0);
    let compressed = clamp(pos / (1.0 + pos), 0.0, 1.0);
    return quantize_u8(linear_to_srgb_display_scalar(compressed));
}

fn sample_p010_uv_f32(cx: u32, cy: u32, uv_abs_max: u32) -> vec2<f32> {
    let uvi = min(cy * pc.u_row_stride + cx * RGBA_CHANNELS_U32, pc.u_max);
    let cb = read_p010_u10(pc.u_offset + uvi, uv_abs_max);
    let cr = read_p010_u10(pc.u_offset + min(uvi + P010_BYTES_PER_SAMPLE_U32, pc.u_max), uv_abs_max);
    return vec2<f32>(f32(cb), f32(cr));
}

fn eval_p010_to_srgb8(x: u32, y: u32) -> vec3<u32> {
    let yi = min(y * pc.y_row_stride + x * P010_BYTES_PER_SAMPLE_U32, pc.y_max);
    let uv_abs_max = pc.u_offset + pc.u_max;
    let luma = read_p010_u10(yi, pc.y_max);
    // Bilinear 4:2:0 chroma upsampling eliminating 2x2 blocky stair-stepping on saturated edges.
    let uv_w = max((pc.dst_width + 1u) >> 1u, 1u);
    let uv_h = max((pc.dst_height + 1u) >> 1u, 1u);
    let cx0 = min(x >> 1u, uv_w - 1u);
    let cy0 = min(y >> 1u, uv_h - 1u);
    let cx1 = min(cx0 + 1u, uv_w - 1u);
    let cy1 = min(cy0 + 1u, uv_h - 1u);
    let fx = select_f32(0.0, 0.5, (x & 1u) != 0u);
    let fy = select_f32(0.0, 0.5, (y & 1u) != 0u);
    let c00 = sample_p010_uv_f32(cx0, cy0, uv_abs_max);
    let c10 = sample_p010_uv_f32(cx1, cy0, uv_abs_max);
    let c01 = sample_p010_uv_f32(cx0, cy1, uv_abs_max);
    let c11 = sample_p010_uv_f32(cx1, cy1, uv_abs_max);
    let uv_interp = mix(mix(c00, c10, fx), mix(c01, c11, fx), fy);
    let luma_norm = (f32(luma) - VIDEO_RANGE_Y_OFFSET_10BIT) / VIDEO_RANGE_Y_SCALE_10BIT;
    let cb_norm = (uv_interp.x - VIDEO_RANGE_C_OFFSET_10BIT) / VIDEO_RANGE_C_SCALE_10BIT;
    let cr_norm = (uv_interp.y - VIDEO_RANGE_C_OFFSET_10BIT) / VIDEO_RANGE_C_SCALE_10BIT;
    let r_norm = clamp(round((luma_norm + BT2020_R_CR * cr_norm) * MAX_10BIT_CODE_F32), 0.0, MAX_10BIT_CODE_F32) / MAX_10BIT_CODE_F32;
    let g_norm = clamp(round((luma_norm - BT2020_G_CB * cb_norm - BT2020_G_CR * cr_norm) * MAX_10BIT_CODE_F32), 0.0, MAX_10BIT_CODE_F32) / MAX_10BIT_CODE_F32;
    let b_norm = clamp(round((luma_norm + BT2020_B_CB * cb_norm) * MAX_10BIT_CODE_F32), 0.0, MAX_10BIT_CODE_F32) / MAX_10BIT_CODE_F32;
    var srgb_lin = vec3<f32>(0.0, 0.0, 0.0);
    if (pc.rot_and_flags == LOG_TRANSFER_ACESCCT) {
        srgb_lin = ap1_to_srgb_linear(vec3<f32>(decode_aces_cct_unclamped(r_norm), decode_aces_cct_unclamped(g_norm), decode_aces_cct_unclamped(b_norm)));
    } else if (pc.rot_and_flags == LOG_TRANSFER_HLG10) {
        srgb_lin = bt2020_linear_to_srgb_linear(vec3<f32>(decode_hlg(r_norm), decode_hlg(g_norm), decode_hlg(b_norm)));
    } else {
        srgb_lin = bt2020_linear_to_srgb_linear(vec3<f32>(decode_apple_log(r_norm), decode_apple_log(g_norm), decode_apple_log(b_norm)));
    }
    return vec3<u32>(scene_linear_to_display_srgb_u8(srgb_lin.r), scene_linear_to_display_srgb_u8(srgb_lin.g), scene_linear_to_display_srgb_u8(srgb_lin.b));
}

fn tonemap_video_display_rolloff(lin_in: vec3<f32>, rolloff: f32) -> vec3<f32> {
    let r = max(rolloff, 0.0);
    var compressed = clamp(lin_in, vec3<f32>(0.0), vec3<f32>(1.0));
    if (r > 0.0) {
        compressed = clamp((lin_in * (1.0 + r)) / (vec3<f32>(1.0) + lin_in * r), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    return linear_to_srgb_display_vec(compressed);
}

fn eval_video_grade_rgb(p_idx: u32, x: u32, y: u32) -> vec3<u32> {
    let base = p_idx * RGB_CHANNELS_U32;
    let r_norm = f32(read_raw_u8(base)) * INV_BYTE_MAX_F32;
    let g_norm = f32(read_raw_u8(base + 1u)) * INV_BYTE_MAX_F32;
    let b_norm = f32(read_raw_u8(base + 2u)) * INV_BYTE_MAX_F32;
    let is_hlg = (pc.rot_and_flags & FLAG_IS_HLG) != 0u;
    let is_already_log = (pc.rot_and_flags & FLAG_IS_ALREADY_LOG) != 0u;
    var base_srgb_lin = vec3<f32>(0.0, 0.0, 0.0);
    if (is_already_log) {
        var log_lin = vec3<f32>(0.0, 0.0, 0.0);
        if (is_hlg) {
            log_lin = vec3<f32>(decode_hlg(r_norm), decode_hlg(g_norm), decode_hlg(b_norm));
        } else {
            log_lin = vec3<f32>(decode_aces_cct(r_norm), decode_aces_cct(g_norm), decode_aces_cct(b_norm));
        }
        base_srgb_lin = ap1_to_srgb_linear(log_lin);
    } else {
        base_srgb_lin = vec3<f32>(
            srgb_to_scene_linear(r_norm),
            srgb_to_scene_linear(g_norm),
            srgb_to_scene_linear(b_norm),
        );
    }

    let exposure_gain = exp2(pc.exposure_ev);
    let wb_gains = vec3<f32>(
        max(1.0 + pc.warmth * WARMTH_CHANNEL_GAIN_SCALE, MIN_WB_CHANNEL_GAIN),
        max(1.0 - pc.tint * TINT_GREEN_GAIN_SCALE, MIN_WB_CHANNEL_GAIN),
        max(1.0 - pc.warmth * WARMTH_CHANNEL_GAIN_SCALE, MIN_WB_CHANNEL_GAIN),
    );
    let srgb_lin = max(base_srgb_lin * exposure_gain * wb_gains, vec3<f32>(0.0));
    let luma_lin = get_luma(srgb_lin);
    let sat = max(vec3<f32>(luma_lin) + (srgb_lin - vec3<f32>(luma_lin)) * pc.saturation, vec3<f32>(0.0));

    var color = tonemap_video_display_rolloff(sat, pc.highlight_rolloff);

    // Shared still-pipeline display adjustments: black-anchored shadow_lift + contrast pivot.
    color = clamp(apply_black_anchored_shadow_lift_vec(color, pc.shadow_lift), vec3<f32>(0.0), vec3<f32>(1.0));
    if (abs(pc.contrast - 1.0) > CONTRAST_EPSILON) {
        color = clamp(apply_contrast_pivot(color, pc.contrast), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    if (pc.grain_amount > 0.0) {
        let luma_disp = clamp(get_luma(color), 0.0, 1.0);
        let parabolic_w = GRAIN_PARABOLIC_SCALE * luma_disp * (1.0 - luma_disp);
        let seed_u32 = bitcast<u32>(pc.frame_seed);
        let xy = vec2<f32>(f32(x), f32(y));
        let n_fine = sample_smooth_gaussian_preview_u32(xy * GRAIN_VIDEO_FINE_FREQ, seed_u32 ^ GRAIN_VIDEO_FINE_SALT);
        let n_coarse = sample_smooth_gaussian_preview_u32(xy * GRAIN_VIDEO_COARSE_FREQ, seed_u32);
        let organic_norm = (GRAIN_VIDEO_FINE_WEIGHT * n_fine + GRAIN_VIDEO_COARSE_WEIGHT * n_coarse) * GRAIN_VIDEO_HERMITE_VAR_COMP;
        let mono_noise = organic_norm * pc.grain_amount * GRAIN_AMPLITUDE_SCALE * parabolic_w;
        color = clamp(
            color + vec3<f32>(mono_noise * GRAIN_DYE_DISPERSION_R, mono_noise * GRAIN_DYE_DISPERSION_G, mono_noise * GRAIN_DYE_DISPERSION_B),
            vec3<f32>(0.0),
            vec3<f32>(1.0)
        );
    }
    return vec3<u32>(quantize_u8(color.r), quantize_u8(color.g), quantize_u8(color.b));
}
