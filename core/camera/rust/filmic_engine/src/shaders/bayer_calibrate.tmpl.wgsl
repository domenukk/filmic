/*! ---
name: bayer_calibrate
description: "Fused DNG OpcodeList2 GainMap lens-shading, per-channel black/white normalization, AsShotNeutral WB, clipped-channel highlight reconstruction, Camera-to-sRGB 3x3 matrix, and chrominance-preserving highlight shoulder"
params:
  - GAIN_MAP_ENABLED = bool := false
test-matrix:
  - { GAIN_MAP_ENABLED: false }
  - { GAIN_MAP_ENABLED: true }
--- */

//!include "./include/transfer_curves.tmpl.wgsl"

const U16_MAX_F32: f32 = 65535.0;
const HIGHLIGHT_SHOULDER_START: f32 = 0.80;
const HIGHLIGHT_SHOULDER_SPAN: f32 = 0.20;
const SENSOR_CHANNEL_CLIP_START: f32 = 0.82;
const SENSOR_CHANNEL_CLIP_SPAN: f32 = 0.14;
const SENSOR_CLIP_DESAT_START: f32 = 0.90;
const SENSOR_CLIP_DESAT_SPAN: f32 = 0.10;
const RATIO_SHOULDER_MAX: f32 = 0.95;
const RATIO_SHOULDER_ROLLOFF_SPAN: f32 = 0.65;

// CFA cell color codes: 0 = Red, 1 = Green, 2 = Blue
const CFA_RED: u32 = 0u;
const CFA_GREEN: u32 = 1u;
const CFA_BLUE: u32 = 2u;

struct BayerCalibUniforms {
    // [quad_width, quad_height, row_stride_u32, packed_cfa_colors]
    // packed_cfa_colors packs the 4 quad slot colors (2 bits each):
    // bits 0..1 = slot0 (top-left), bits 2..3 = slot1 (top-right),
    // bits 4..5 = slot2 (bottom-left), bits 6..7 = slot3 (bottom-right).
    dims_and_cfa: vec4<u32>,
    black_levels: vec4<f32>,
    inv_spans: vec4<f32>,
    wb_gains: vec4<f32>,
    // xyz = row0 of cam_to_srgb, w = ev_gain
    cam_to_srgb_row0: vec4<f32>,
    // xyz = row1 of cam_to_srgb, w = apply_matrix (1.0 = matrix + sRGB, 0.0 = linear WB only)
    cam_to_srgb_row1: vec4<f32>,
    // xyz = row2 of cam_to_srgb, w = unused
    cam_to_srgb_row2: vec4<f32>,
    // [map_points_v, map_points_h, top, left]
    gain_map_grid: vec4<u32>,
    // [origin_v, origin_h, inv_spacing_v, inv_spacing_h]
    gain_map_geom: vec4<f32>,
    // [bottom, right, full_height, full_width]
    gain_map_bounds: vec4<u32>,
};

@group(0) @binding(0) var<storage, read> input_packed_u16: array<u32>;
@group(0) @binding(1) var<storage, read_write> output_packed_u16: array<u32>;
@group(0) @binding(2) var<uniform> calib: BayerCalibUniforms;
@group(0) @binding(3) var<storage, read> gain_map_planes: array<f32>;

fn slot_color(slot_idx: u32) -> u32 {
    return (calib.dims_and_cfa.w >> (slot_idx * 2u)) & 3u;
}

fn linear_to_srgb(linear: f32) -> f32 {
    return iec_oetf_channel(linear);
}

fn soft_shoulder_scalar(linear: f32) -> f32 {
    let x = max(linear, 0.0);
    if (x <= HIGHLIGHT_SHOULDER_START) {
        return x;
    }
    let excess = x - HIGHLIGHT_SHOULDER_START;
    return HIGHLIGHT_SHOULDER_START + HIGHLIGHT_SHOULDER_SPAN * (excess / (HIGHLIGHT_SHOULDER_SPAN + excess));
}

fn apply_chrominance_preserving_shoulder(rgb: vec3<f32>) -> vec3<f32> {
    let pos = max(rgb, vec3<f32>(0.0));
    let peak = max(max(pos.r, pos.g), pos.b);
    if (peak <= HIGHLIGHT_SHOULDER_START) {
        return pos;
    }
    let mapped_peak = soft_shoulder_scalar(peak);
    let scale = mapped_peak / max(peak, 1e-6);
    let ratio_rgb = pos * scale;
    if (peak <= RATIO_SHOULDER_MAX) {
        return ratio_rgb;
    }
    let neutral_rgb = vec3<f32>(mapped_peak);
    let t = clamp((peak - RATIO_SHOULDER_MAX) / RATIO_SHOULDER_ROLLOFF_SPAN, 0.0, 1.0);
    let rolloff_blend = t * t * (3.0 - 2.0 * t);
    return mix(ratio_rgb, neutral_rgb, rolloff_blend);
}

//!if GAIN_MAP_ENABLED
fn sample_gain_map(plane_idx: u32, px: u32, py: u32) -> f32 {
    let pts_v = calib.gain_map_grid.x;
    let pts_h = calib.gain_map_grid.y;
    let top = calib.gain_map_grid.z;
    let left = calib.gain_map_grid.w;
    let bottom = calib.gain_map_bounds.x;
    let right = calib.gain_map_bounds.y;
    let full_h = max(f32(calib.gain_map_bounds.z), 1.0);
    let full_w = max(f32(calib.gain_map_bounds.w), 1.0);

    if (pts_v == 0u || pts_h == 0u || py < top || py >= bottom || px < left || px >= right) {
        return 1.0;
    }

    let rel_v = (f32(py) + 0.5) / full_h;
    let rel_h = (f32(px) + 0.5) / full_w;
    let max_gy = f32(max(pts_v, 1u) - 1u);
    let max_gx = f32(max(pts_h, 1u) - 1u);

    let gy = clamp((rel_v - calib.gain_map_geom.x) * calib.gain_map_geom.z, 0.0, max_gy);
    let gx = clamp((rel_h - calib.gain_map_geom.y) * calib.gain_map_geom.w, 0.0, max_gx);

    let y0 = u32(floor(gy));
    let x0 = u32(floor(gx));
    let y1 = min(y0 + 1u, max(pts_v, 1u) - 1u);
    let x1 = min(x0 + 1u, max(pts_h, 1u) - 1u);
    let fy = gy - f32(y0);
    let fx = gx - f32(x0);

    let plane_stride = pts_v * pts_h;
    let plane_base = plane_idx * plane_stride;
    let g00 = gain_map_planes[plane_base + y0 * pts_h + x0];
    let g01 = gain_map_planes[plane_base + y0 * pts_h + x1];
    let g10 = gain_map_planes[plane_base + y1 * pts_h + x0];
    let g11 = gain_map_planes[plane_base + y1 * pts_h + x1];

    let top_interp = mix(g00, g01, fx);
    let bot_interp = mix(g10, g11, fx);
    return mix(top_interp, bot_interp, fy);
}
//!endif

fn unpack_and_normalize_site(raw_u16: u32, slot_idx: u32, px: u32, py: u32) -> vec2<f32> {
    let black = calib.black_levels[slot_idx];
    let inv_span = calib.inv_spans[slot_idx];
    let wb = calib.wb_gains[slot_idx];
    var val = f32(raw_u16) - black;
//!if GAIN_MAP_ENABLED
    val *= sample_gain_map(slot_idx, px, py);
//!endif
    let norm = clamp(val * inv_span, 0.0, 1.0);
    return vec2<f32>(norm, norm * wb);
}

fn eval_cam_to_srgb_rgb(r_in: f32, g_in: f32, b_in: f32) -> vec3<f32> {
    let ev_gain = calib.cam_to_srgb_row0.w;
    let m0 = calib.cam_to_srgb_row0.xyz;
    let m1 = calib.cam_to_srgb_row1.xyz;
    let m2 = calib.cam_to_srgb_row2.xyz;
    let rgb_in = vec3<f32>(r_in, g_in, b_in);
    let lin = vec3<f32>(
        dot(m0, rgb_in) * ev_gain,
        dot(m1, rgb_in) * ev_gain,
        dot(m2, rgb_in) * ev_gain,
    );
    if (abs(ev_gain - 1.0) > 1e-3 || lin.r > 1.0 || lin.g > 1.0 || lin.b > 1.0) {
        return apply_chrominance_preserving_shoulder(lin);
    }
    return lin;
}

fn quantize_u16(norm_val: f32) -> u32 {
    return u32(clamp(round(clamp(norm_val, 0.0, 1.0) * U16_MAX_F32), 0.0, U16_MAX_F32));
}

fn quantize_u16_wb_floor(norm_val: f32) -> u32 {
    return u32(clamp(floor(clamp(norm_val, 0.0, 1.0) * U16_MAX_F32 + 1e-3), 0.0, U16_MAX_F32));
}

fn evaluate_calibrated_quad_u16(
    sites_norm: array<f32, 4>,
    sites_wb: array<f32, 4>,
) -> vec4<u32> {
    var raw_r = 0.0;
    var raw_g_max = 0.0;
    var raw_b = 0.0;
    var r_wb = 0.0;
    var g_wb_sum = 0.0;
    var b_wb = 0.0;
    var max_raw = 0.0;

    for (var i = 0u; i < 4u; i += 1u) {
        let rn = sites_norm[i];
        let wb_v = sites_wb[i];
        max_raw = max(max_raw, rn);
        let c_code = slot_color(i);
        if (c_code == CFA_RED) {
            raw_r = rn;
            r_wb = wb_v;
        } else if (c_code == CFA_GREEN) {
            raw_g_max = max(raw_g_max, rn);
            g_wb_sum += wb_v;
        } else {
            raw_b = rn;
            b_wb = wb_v;
        }
    }
    let g_wb_avg = 0.5 * g_wb_sum;

    let b_clip = clamp((raw_b - SENSOR_CHANNEL_CLIP_START) / SENSOR_CHANNEL_CLIP_SPAN, 0.0, 1.0);
    let r_clip = clamp((raw_r - SENSOR_CHANNEL_CLIP_START) / SENSOR_CHANNEL_CLIP_SPAN, 0.0, 1.0);
    let g_clip = clamp((raw_g_max - SENSOR_CHANNEL_CLIP_START) / SENSOR_CHANNEL_CLIP_SPAN, 0.0, 1.0);

    var b_eff = b_wb;
    if (raw_b >= raw_r && b_clip > 0.0) {
        b_eff = b_wb + (max(b_wb, r_wb) - b_wb) * b_clip;
    }
    var r_eff = r_wb;
    if (raw_r >= raw_b && r_clip > 0.0) {
        r_eff = r_wb + (max(r_wb, b_wb) - r_wb) * r_clip;
    }
    let g_target = max(g_wb_avg, max(r_eff, b_eff));
    let g_boost = max(g_target - g_wb_avg, 0.0) * g_clip;
    let g_eff_avg = g_wb_avg + g_boost;

    let clip_blend = clamp((max_raw - SENSOR_CLIP_DESAT_START) / SENSOR_CLIP_DESAT_SPAN, 0.0, 1.0);
    let neutral_peak = max(max(r_eff, g_eff_avg), b_eff);
    let r_in = r_eff + (neutral_peak - r_eff) * clip_blend;
    let b_in = b_eff + (neutral_peak - b_eff) * clip_blend;
    let g_avg_in = g_eff_avg + (neutral_peak - g_eff_avg) * clip_blend;

    let avg_rgb = eval_cam_to_srgb_rgb(r_in, g_avg_in, b_in);
    let r_u16 = quantize_u16(linear_to_srgb(avg_rgb.r));
    let b_u16 = quantize_u16(linear_to_srgb(avg_rgb.b));

    var out_u16 = array<u32, 4>(0u, 0u, 0u, 0u);
    for (var j = 0u; j < 4u; j += 1u) {
        let sc = slot_color(j);
        if (sc == CFA_RED) {
            out_u16[j] = r_u16;
        } else if (sc == CFA_BLUE) {
            out_u16[j] = b_u16;
        } else {
            let g_site_eff = sites_wb[j] + g_boost;
            let g_site_in = g_site_eff + (neutral_peak - g_site_eff) * clip_blend;
            let g_rgb = eval_cam_to_srgb_rgb(r_in, g_site_in, b_in);
            out_u16[j] = quantize_u16(linear_to_srgb(g_rgb.g));
        }
    }
    return vec4<u32>(out_u16[0], out_u16[1], out_u16[2], out_u16[3]);
}

@compute @workgroup_size(16, 8)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let qx = global_id.x;
    let qy = global_id.y;
    let quad_w = calib.dims_and_cfa.x;
    let quad_h = calib.dims_and_cfa.y;
    if (qx >= quad_w || qy >= quad_h) {
        return;
    }

    let stride_u32 = calib.dims_and_cfa.z;
    let row0_idx = (qy * 2u) * stride_u32 + qx;
    let row1_idx = (qy * 2u + 1u) * stride_u32 + qx;

    let packed_row0 = input_packed_u16[row0_idx];
    let packed_row1 = input_packed_u16[row1_idx];

    let raw0 = packed_row0 & 0xFFFFu;
    let raw1 = (packed_row0 >> 16u) & 0xFFFFu;
    let raw2 = packed_row1 & 0xFFFFu;
    let raw3 = (packed_row1 >> 16u) & 0xFFFFu;

    let px0 = qx * 2u;
    let py0 = qy * 2u;
    let s0 = unpack_and_normalize_site(raw0, 0u, px0, py0);
    let s1 = unpack_and_normalize_site(raw1, 1u, px0 + 1u, py0);
    let s2 = unpack_and_normalize_site(raw2, 2u, px0, py0 + 1u);
    let s3 = unpack_and_normalize_site(raw3, 3u, px0 + 1u, py0 + 1u);

    if (calib.cam_to_srgb_row1.w < 0.5) {
        let q0 = quantize_u16_wb_floor(s0.y);
        let q1 = quantize_u16_wb_floor(s1.y);
        let q2 = quantize_u16_wb_floor(s2.y);
        let q3 = quantize_u16_wb_floor(s3.y);
        output_packed_u16[row0_idx] = q0 | (q1 << 16u);
        output_packed_u16[row1_idx] = q2 | (q3 << 16u);
        return;
    }

    let sites_norm = array<f32, 4>(s0.x, s1.x, s2.x, s3.x);
    let sites_wb = array<f32, 4>(s0.y, s1.y, s2.y, s3.y);
    let out_u16 = evaluate_calibrated_quad_u16(sites_norm, sites_wb);

    output_packed_u16[row0_idx] = out_u16.x | (out_u16.y << 16u);
    output_packed_u16[row1_idx] = out_u16.z | (out_u16.w << 16u);
}
