/*! ---
name: bayer_prepare_and_hlrecon
description: "3-pass scene-linear CFA 4-phase f32 normalization, OpcodeList2 GainMap, 4-cardinal same-color hot-pixel filter, and cube-root Opposed Highlight Reconstruction"
params:
  - PASS_STAGE = i32 := 0
  - GAIN_MAP_ENABLED = bool := false
test-matrix:
  - { PASS_STAGE: 0, GAIN_MAP_ENABLED: false }
  - { PASS_STAGE: 0, GAIN_MAP_ENABLED: true }
  - { PASS_STAGE: 1, GAIN_MAP_ENABLED: false }
  - { PASS_STAGE: 1, GAIN_MAP_ENABLED: true }
  - { PASS_STAGE: 2, GAIN_MAP_ENABLED: false }
  - { PASS_STAGE: 2, GAIN_MAP_ENABLED: true }
--- */

const WG_WIDTH: u32 = 16u;
const WG_HEIGHT: u32 = 8u;
const WG_THREADS: u32 = WG_WIDTH * WG_HEIGHT;
const P0_APRON_U32: u32 = 2u;
const P0_APRON_I32: i32 = 2;
const P0_TILE_W: u32 = WG_WIDTH + 2u * P0_APRON_U32;
const P0_TILE_H: u32 = WG_HEIGHT + 2u * P0_APRON_U32;
const P0_TILE_ELEMS: u32 = P0_TILE_W * P0_TILE_H;

const CFA_RED: u32 = 0u;
const CFA_GREEN: u32 = 1u;
const CFA_BLUE: u32 = 2u;

const MASK_CELL_SIZE_U32: u32 = 3u;
const HALO_DILATION_RADIUS: i32 = 3;
const HALO_DILATION_RADIUS_SQ: i32 = 9;
const HALO_MIN_SIGNAL_FRAC: f32 = 0.20;
const SMOOTH_ONSET_FRAC: f32 = 0.96;
const SMOOTH_SPAN_FRAC: f32 = 0.04;
const CHROMA_FIXED_SCALE: f32 = 1024.0;
const INV_CHROMA_FIXED_SCALE: f32 = 1.0 / 1024.0;
const CHROMA_SUM_CLAMP: f32 = 64.0;

const HOT_PIXEL_WB_EPSILON: f32 = 1e-4;
const HOT_PIXEL_MIN_NOISE_VAR: f32 = 2.25e-8;
const HOT_PIXEL_MAD_TO_SIGMA: f32 = 1.4826022;
const HOT_PIXEL_K_SIGMA: f32 = 5.6;
const HOT_PIXEL_REL_MIN_MULT: f32 = 1.65;
const HOT_PIXEL_MAX_TRIMMED_CLIP_FRAC: f32 = 0.65;
const HOT_PIXEL_STAR_SPILL_FRAC: f32 = 0.25;
const HOT_PIXEL_STAR_MIN_SIGMA_MULT: f32 = 3.0;
const HOT_PIXEL_LINE_SPILL_FRAC: f32 = 0.50;
const HOT_PIXEL_INV_SIX: f32 = 0.16666667;
const HOT_PIXEL_MIN_STAR_HITS: u32 = 2u;
const ONE_THIRD: f32 = 0.33333334;

const PROP_PROBE_COUNT: u32 = 30u;
const PROP_PROBE_OFFSETS: array<vec2<i32>, 30> = array<vec2<i32>, 30>(
    vec2<i32>(-2, 0), vec2<i32>(2, 0), vec2<i32>(0, -2), vec2<i32>(0, 2),
    vec2<i32>(-2, -2), vec2<i32>(2, -2), vec2<i32>(-2, 2), vec2<i32>(2, 2),
    vec2<i32>(-4, 0), vec2<i32>(4, 0), vec2<i32>(0, -4), vec2<i32>(0, 4),
    vec2<i32>(-4, -4), vec2<i32>(4, -4), vec2<i32>(-4, 4), vec2<i32>(4, 4),
    vec2<i32>(-8, 0), vec2<i32>(8, 0), vec2<i32>(-8, -4), vec2<i32>(8, -4),
    vec2<i32>(-8, 4), vec2<i32>(8, 4),
    vec2<i32>(-12, 0), vec2<i32>(12, 0), vec2<i32>(-16, 0), vec2<i32>(16, 0),
    vec2<i32>(-16, -4), vec2<i32>(16, -4), vec2<i32>(-16, 4), vec2<i32>(16, 4),
);
const PROP_UNCLIP_MARGIN_SPAN: f32 = 0.08;
const PROP_SIGNAL_FULL_SPAN: f32 = 0.15;
const PROP_MIN_CHANNEL_FLOOR: f32 = 0.04;
const PROP_MIN_CHANNEL_SPAN: f32 = 0.08;
const PROP_MIN_RATIO: f32 = 0.25;
const PROP_MAX_RATIO: f32 = 3.50;
const PROP_CONF_KNEE: f32 = 0.0015;
const PROP_MIN_LOCAL_SUM: f32 = 1.0e-4;
const PROP_MAX_RECON_MULT: f32 = 4.0;

struct BayerPrepareHlreconUniforms {
    // [width, height, mask_w, packed_cfa_colors]
    dims_and_cfa: vec4<u32>,
    // [mask_h, packed_u16_row_stride, hot_pixel_enabled, hlrecon_enabled]
    mask_and_flags: vec4<u32>,
    // 4-phase sensor black levels [slot0, slot1, slot2, slot3]
    black_levels: vec4<f32>,
    // 4-phase 1.0 / max(white - black, 1.0) [slot0, slot1, slot2, slot3]
    inv_spans: vec4<f32>,
    // 4-phase AsShotNeutral WB gains [slot0, slot1, slot2, slot3]
    wb_gains: vec4<f32>,
    // [kappa_r, kappa_g, kappa_b, clip_threshold_frac (0.987)]
    kappa_and_clip: vec4<f32>,
    // [wb_r, wb_g, wb_b, unused]
    channel_wb: vec4<f32>,
    // [map_points_v, map_points_h, top, left]
    gain_map_grid: vec4<u32>,
    // [origin_v, origin_h, inv_spacing_v, inv_spacing_h]
    gain_map_geom: vec4<f32>,
    // [bottom, right, full_height, full_width]
    gain_map_bounds: vec4<u32>,
    // [strip_y, reduce_my_start, reduce_my_end, 0]
    strip_params: vec4<u32>,
    // [noise_a, noise_b, 0.0, 0.0]
    noise_params: vec4<f32>,
}

@group(0) @binding(0) var<storage, read> input_packed_u16: array<u32>;
@group(0) @binding(1) var<storage, read_write> prepared_cfa: array<f32>;
@group(0) @binding(2) var<storage, read_write> clip_mask: array<atomic<u32>>;
@group(0) @binding(3) var<storage, read_write> chroma_stats: array<atomic<i32>>;
@group(0) @binding(4) var<storage, read_write> output_cfa: array<f32>;
@group(0) @binding(5) var<uniform> params: BayerPrepareHlreconUniforms;
@group(0) @binding(6) var<storage, read> gain_map_planes: array<f32>;

//!if PASS_STAGE == 0
var<workgroup> shared_norm_tile: array<array<f32, P0_TILE_W>, P0_TILE_H>;
var<workgroup> shared_tau_tile: array<array<f32, WG_WIDTH>, WG_HEIGHT>;
//!endif

fn slot_of(px: u32, py: u32) -> u32 {
    return ((py & 1u) << 1u) | (px & 1u);
}

fn slot_color(slot_idx: u32) -> u32 {
    return (params.dims_and_cfa.w >> (slot_idx * 2u)) & 3u;
}

fn read_raw_u16(px: u32, py: u32) -> u32 {
    let row_stride = params.mask_and_flags.y;
    let word = input_packed_u16[py * row_stride + (px >> 1u)];
    if ((px & 1u) == 0u) {
        return word & 0xFFFFu;
    }
    return (word >> 16u) & 0xFFFFu;
}

//!if GAIN_MAP_ENABLED
fn sample_gain_map(plane_idx: u32, px: u32, py: u32) -> f32 {
    let pts_v = params.gain_map_grid.x;
    let pts_h = params.gain_map_grid.y;
    let top = params.gain_map_grid.z;
    let left = params.gain_map_grid.w;
    let bottom = params.gain_map_bounds.x;
    let right = params.gain_map_bounds.y;
    let full_h = max(f32(params.gain_map_bounds.z), 1.0);
    let full_w = max(f32(params.gain_map_bounds.w), 1.0);
    let gy_px = params.strip_params.x + py;

    if (pts_v == 0u || pts_h == 0u || gy_px < top || gy_px >= bottom || px < left || px >= right) {
        return 1.0;
    }

    let rel_v = (f32(gy_px) + 0.5) / full_h;
    let rel_h = (f32(px) + 0.5) / full_w;
    let max_gy = f32(max(pts_v, 1u) - 1u);
    let max_gx = f32(max(pts_h, 1u) - 1u);

    let gy = clamp((rel_v - params.gain_map_geom.x) * params.gain_map_geom.z, 0.0, max_gy);
    let gx = clamp((rel_h - params.gain_map_geom.y) * params.gain_map_geom.w, 0.0, max_gx);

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

    return mix(mix(g00, g01, fx), mix(g10, g11, fx), fy);
}
//!else
fn sample_gain_map(_plane_idx: u32, _px: u32, _py: u32) -> f32 {
    return 1.0;
}
//!endif

fn normalize_raw_site_and_tau(px: u32, py: u32) -> vec2<f32> {
    let slot = slot_of(px, py);
    let raw_u16 = read_raw_u16(px, py);
    let black = params.black_levels[slot];
    let inv_span = params.inv_spans[slot];
    let wb = params.wb_gains[slot];
    let gain = sample_gain_map(slot, px, py);
    let gain_wb = gain * wb;
    let norm = (f32(raw_u16) - black) * inv_span * gain_wb;
    let tau = params.kappa_and_clip.w * gain_wb;
    return vec2<f32>(norm, tau);
}

fn site_clip_tau(px: u32, py: u32) -> f32 {
    let slot = slot_of(px, py);
    return params.kappa_and_clip.w * params.wb_gains[slot] * sample_gain_map(slot, px, py);
}

fn channel_clip_tau(color_ch: u32, px: u32, py: u32) -> f32 {
    let wb = params.channel_wb[color_ch];
    var rep_slot = 0u;
    for (var s = 0u; s < 4u; s += 1u) {
        if (slot_color(s) == color_ch) {
            rep_slot = s;
            break;
        }
    }
    return params.kappa_and_clip.w * wb * sample_gain_map(rep_slot, px, py);
}

fn clamp_same_phase(coord: i32, limit: i32) -> u32 {
    if (limit <= 1) {
        return 0u;
    }
    if (coord < 0) {
        return u32(min(coord + 2, limit - 1));
    }
    if (coord >= limit) {
        let shifted = coord - 2;
        if (shifted >= 0 && shifted < limit) {
            return u32(shifted);
        }
        return u32(limit - 1);
    }
    return u32(coord);
}

struct OpposedRef {
    ref_val: f32,
    any_opp_clipped: bool,
    unclip_mask: u32,
    unclip_sum: f32,
}

fn smoothstep01(x: f32) -> f32 {
    let t = clamp(x, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn evaluate_opposed_3x3(px: u32, py: u32, center_color: u32) -> OpposedRef {
    let w_i32 = i32(params.dims_and_cfa.x);
    let h_i32 = i32(params.dims_and_cfa.y);
    let max_x = max(w_i32 - 1, 0);
    let max_y = max(h_i32 - 1, 0);

    var sums = array<f32, 3>(0.0, 0.0, 0.0);
    var counts = array<f32, 3>(0.0, 0.0, 0.0);

    for (var dy: i32 = -1; dy <= 1; dy += 1) {
        let ny = u32(clamp(i32(py) + dy, 0, max_y));
        for (var dx: i32 = -1; dx <= 1; dx += 1) {
            let nx = u32(clamp(i32(px) + dx, 0, max_x));
            let sc = slot_color(slot_of(nx, ny));
            sums[sc] += prepared_cfa[ny * params.dims_and_cfa.x + nx];
            counts[sc] += 1.0;
        }
    }

    var sum_cbrt = 0.0;
    var unclip_sum_cbrt = 0.0;
    var unclip_count = 0.0;
    var max_opp = 0.0;
    var opp_clipped_count = 0u;
    var unclip_mask = 0u;
    var unclip_sum = 0.0;

    for (var k = 0u; k < 3u; k += 1u) {
        if (k == center_color) {
            continue;
        }
        let mean_k = max(sums[k] / max(counts[k], 1.0), 0.0);
        let scaled_k = params.kappa_and_clip[k] * mean_k;
        let root_k = pow(scaled_k, ONE_THIRD);
        sum_cbrt += root_k;
        max_opp = max(max_opp, scaled_k);
        let tau_k = channel_clip_tau(k, px, py);
        if (mean_k >= tau_k) {
            opp_clipped_count += 1u;
        } else {
            unclip_sum_cbrt += root_k;
            unclip_count += 1.0;
            unclip_mask |= (1u << k);
            unclip_sum += mean_k;
        }
    }

    let base_root = 0.5 * sum_cbrt;
    let base_ref = base_root * base_root * base_root;
    var eff_ref = base_ref;
    if (opp_clipped_count == 1u && unclip_count > 0.0) {
        let unclip_ref = unclip_sum_cbrt * unclip_sum_cbrt * unclip_sum_cbrt;
        eff_ref = max(base_ref, unclip_ref);
    } else if (opp_clipped_count >= 2u) {
        eff_ref = max(base_ref, max_opp);
    }
    return OpposedRef(
        eff_ref,
        opp_clipped_count > 0u,
        unclip_mask,
        unclip_sum,
    );
}

fn eval_multiscale_guided_chroma(
    px: u32,
    py: u32,
    center_color: u32,
    opp: OpposedRef,
    tau_center: f32,
) -> vec2<f32> {
    let width = params.dims_and_cfa.x;
    let height = params.dims_and_cfa.y;
    if (opp.unclip_mask == 0u || opp.unclip_sum <= PROP_MIN_LOCAL_SUM || width < 2u || height < 2u) {
        return vec2<f32>(0.0, 0.0);
    }
    let w_i32 = i32(width);
    let h_i32 = i32(height);
    let min_wb = max(
        min(params.channel_wb.x, min(params.channel_wb.y, params.channel_wb.z)),
        HOT_PIXEL_WB_EPSILON,
    );
    let sig_peak_lo = HALO_MIN_SIGNAL_FRAC * min_wb;
    let sig_peak_span = PROP_SIGNAL_FULL_SPAN * min_wb;
    let sig_min_lo = PROP_MIN_CHANNEL_FLOOR * min_wb;
    let sig_min_span = PROP_MIN_CHANNEL_SPAN * min_wb;

    var w_sum = 0.0;
    var ratio_sum = 0.0;
    for (var i = 0u; i < PROP_PROBE_COUNT; i += 1u) {
        let off = PROP_PROBE_OFFSETS[i];
        let qx_i = i32(px) + off.x;
        let qy_i = i32(py) + off.y;
        if (qx_i < 0 || qx_i >= w_i32 || qy_i < 0 || qy_i >= h_i32) {
            continue;
        }
        let bx = min(u32(qx_i) & (~1u), width - 2u);
        let by = min(u32(qy_i) & (~1u), height - 2u);
        var q_rgb = array<f32, 3>(0.0, 0.0, 0.0);
        var q_cnt = array<f32, 3>(0.0, 0.0, 0.0);
        var conf = 1.0;
        for (var sy = 0u; sy < 2u; sy += 1u) {
            let y = by + sy;
            for (var sx = 0u; sx < 2u; sx += 1u) {
                let x = bx + sx;
                let sl = slot_of(x, y);
                let ch = slot_color(sl);
                let sv = prepared_cfa[y * width + x];
                let gain = max(sample_gain_map(sl, x, y), HOT_PIXEL_WB_EPSILON);
                let stau = params.kappa_and_clip.w * params.wb_gains[sl] * gain;
                let span = max(PROP_UNCLIP_MARGIN_SPAN * stau, 1.0e-6);
                let c_site = clamp((stau - sv) / span, 0.0, 1.0);
                conf = min(conf, c_site);
                q_rgb[ch] += max(sv / gain, 0.0);
                q_cnt[ch] += 1.0;
            }
        }
        if (conf <= 0.0) {
            continue;
        }
        let qr = q_rgb[0] / max(q_cnt[0], 1.0);
        let qg = q_rgb[1] / max(q_cnt[1], 1.0);
        let qb = q_rgb[2] / max(q_cnt[2], 1.0);
        q_rgb[0] = qr;
        q_rgb[1] = qg;
        q_rgb[2] = qb;
        let q_peak = max(qr, max(qg, qb));
        let q_min = min(qr, min(qg, qb));
        let sig_conf = smoothstep01((q_peak - sig_peak_lo) / sig_peak_span)
            * smoothstep01((q_min - sig_min_lo) / sig_min_span);
        if (sig_conf <= 0.0) {
            continue;
        }
        var s_q = 0.0;
        for (var ch = 0u; ch < 3u; ch += 1u) {
            if ((opp.unclip_mask & (1u << ch)) != 0u) {
                s_q += q_rgb[ch];
            }
        }
        if (s_q <= PROP_MIN_LOCAL_SUM) {
            continue;
        }
        let ratio = clamp(q_rgb[center_color] / s_q, PROP_MIN_RATIO, PROP_MAX_RATIO);
        let dist_sq = f32(off.x * off.x + off.y * off.y);
        let wt = (conf * sig_conf) / dist_sq;
        w_sum += wt;
        ratio_sum += wt * ratio;
    }
    if (w_sum <= 0.0) {
        return vec2<f32>(0.0, 0.0);
    }
    let alpha = w_sum / (w_sum + PROP_CONF_KNEE);
    let raw_prop = opp.unclip_sum * (ratio_sum / w_sum);
    let cap = PROP_MAX_RECON_MULT * max(tau_center, opp.unclip_sum);
    return vec2<f32>(min(raw_prop, cap), alpha);
}

//!if PASS_STAGE == 0
fn cs_pair_p0(a: f32, b: f32) -> vec2<f32> {
    return vec2<f32>(min(a, b), max(a, b));
}

fn sort8_p0(v_in: array<f32, 8>) -> array<f32, 8> {
    var v = v_in;
    var p = cs_pair_p0(v[0], v[1]); v[0] = p.x; v[1] = p.y;
    p = cs_pair_p0(v[2], v[3]); v[2] = p.x; v[3] = p.y;
    p = cs_pair_p0(v[4], v[5]); v[4] = p.x; v[5] = p.y;
    p = cs_pair_p0(v[6], v[7]); v[6] = p.x; v[7] = p.y;
    p = cs_pair_p0(v[0], v[2]); v[0] = p.x; v[2] = p.y;
    p = cs_pair_p0(v[1], v[3]); v[1] = p.x; v[3] = p.y;
    p = cs_pair_p0(v[4], v[6]); v[4] = p.x; v[6] = p.y;
    p = cs_pair_p0(v[5], v[7]); v[5] = p.x; v[7] = p.y;
    p = cs_pair_p0(v[1], v[2]); v[1] = p.x; v[2] = p.y;
    p = cs_pair_p0(v[5], v[6]); v[5] = p.x; v[6] = p.y;
    p = cs_pair_p0(v[0], v[4]); v[0] = p.x; v[4] = p.y;
    p = cs_pair_p0(v[1], v[5]); v[1] = p.x; v[5] = p.y;
    p = cs_pair_p0(v[2], v[6]); v[2] = p.x; v[6] = p.y;
    p = cs_pair_p0(v[3], v[7]); v[3] = p.x; v[7] = p.y;
    p = cs_pair_p0(v[2], v[4]); v[2] = p.x; v[4] = p.y;
    p = cs_pair_p0(v[3], v[5]); v[3] = p.x; v[5] = p.y;
    p = cs_pair_p0(v[1], v[2]); v[1] = p.x; v[2] = p.y;
    p = cs_pair_p0(v[3], v[4]); v[3] = p.x; v[4] = p.y;
    p = cs_pair_p0(v[5], v[6]); v[5] = p.x; v[6] = p.y;
    return v;
}

fn trimmed_low2_mean4_p0(a: f32, b: f32, c: f32, d: f32) -> f32 {
    var q0 = a;
    var q1 = b;
    var q2 = c;
    var q3 = d;
    var p = cs_pair_p0(q0, q1); q0 = p.x; q1 = p.y;
    p = cs_pair_p0(q2, q3); q2 = p.x; q3 = p.y;
    p = cs_pair_p0(q0, q2); q0 = p.x; q2 = p.y;
    p = cs_pair_p0(q1, q3); q1 = p.x; q3 = p.y;
    p = cs_pair_p0(q1, q2); q1 = p.x;
    return 0.5 * (q0 + q1);
}

fn filter_bayer_hot_pixel_p0(px: u32, py: u32, lx: u32, ly: u32, val: f32, tau: f32) -> f32 {
    let cx = lx + P0_APRON_U32;
    let cy = ly + P0_APRON_U32;
    let s = sort8_p0(array<f32, 8>(
        shared_norm_tile[cy - 2u][cx - 2u],
        shared_norm_tile[cy - 2u][cx],
        shared_norm_tile[cy - 2u][cx + 2u],
        shared_norm_tile[cy][cx - 2u],
        shared_norm_tile[cy][cx + 2u],
        shared_norm_tile[cy + 2u][cx - 2u],
        shared_norm_tile[cy + 2u][cx],
        shared_norm_tile[cy + 2u][cx + 2u],
    ));
    let mu_hat = (s[0] + s[1] + s[2] + s[3] + s[4] + s[5]) * HOT_PIXEL_INV_SIX;
    let s_hat = (abs(s[0] - mu_hat)
        + abs(s[1] - mu_hat)
        + abs(s[2] - mu_hat)
        + abs(s[3] - mu_hat)
        + abs(s[4] - mu_hat)
        + abs(s[5] - mu_hat)) * HOT_PIXEL_INV_SIX;

    let clip_frac = max(params.kappa_and_clip.w, HOT_PIXEL_WB_EPSILON);
    let gain_wb = max(tau / clip_frac, HOT_PIXEL_WB_EPSILON);
    let raw_mu = max(mu_hat / gain_wb, 0.0);
    let sigma_raw = sqrt(max(params.noise_params.x * raw_mu + params.noise_params.y, HOT_PIXEL_MIN_NOISE_VAR));
    let sigma_n = gain_wb * sigma_raw;
    let sigma_eff = max(sigma_n, HOT_PIXEL_MAD_TO_SIGMA * s_hat);
    let excess = val - mu_hat;
    var dpc_scale = 1.0;
    if (params.noise_params.z > 0.0) {
        dpc_scale = params.noise_params.z;
    }
    let rel_min_mult = 1.0 + (HOT_PIXEL_REL_MIN_MULT - 1.0) * dpc_scale;
    if (!(mu_hat < HOT_PIXEL_MAX_TRIMMED_CLIP_FRAC * tau
        && excess > (HOT_PIXEL_K_SIGMA * dpc_scale) * sigma_eff
        && val > max(mu_hat, 0.0) * rel_min_mult)) {
        return val;
    }

    let bg_h = trimmed_low2_mean4_p0(
        shared_norm_tile[cy - 2u][cx - 1u],
        shared_norm_tile[cy - 2u][cx + 1u],
        shared_norm_tile[cy + 2u][cx - 1u],
        shared_norm_tile[cy + 2u][cx + 1u],
    );
    let bg_v = trimmed_low2_mean4_p0(
        shared_norm_tile[cy - 1u][cx - 2u],
        shared_norm_tile[cy - 1u][cx + 2u],
        shared_norm_tile[cy + 1u][cx - 2u],
        shared_norm_tile[cy + 1u][cx + 2u],
    );
    let slot_c = slot_of(px, py);
    let slot_h = slot_of(px ^ 1u, py);
    let slot_v = slot_of(px, py ^ 1u);
    let slot_d = slot_of(px ^ 1u, py ^ 1u);
    let wb_c = max(params.wb_gains[slot_c], HOT_PIXEL_WB_EPSILON);
    let wb_h = max(params.wb_gains[slot_h], HOT_PIXEL_WB_EPSILON);
    let wb_v = max(params.wb_gains[slot_v], HOT_PIXEL_WB_EPSILON);
    let wb_d = max(params.wb_gains[slot_d], HOT_PIXEL_WB_EPSILON);
    let scale_h = gain_wb * (wb_h / wb_c);
    let scale_v = gain_wb * (wb_v / wb_c);
    let scale_d = gain_wb * (wb_d / wb_c);
    let raw_excess = excess / gain_wb;
    let min_raw_spill = HOT_PIXEL_STAR_MIN_SIGMA_MULT * sigma_raw;

    var cross_hits = 0u;
    let c_vals = array<f32, 4>(
        shared_norm_tile[cy][cx - 1u],
        shared_norm_tile[cy][cx + 1u],
        shared_norm_tile[cy - 1u][cx],
        shared_norm_tile[cy + 1u][cx],
    );
    let c_bgs = array<f32, 4>(bg_h, bg_h, bg_v, bg_v);
    let c_scales = array<f32, 4>(scale_h, scale_h, scale_v, scale_v);
    for (var k = 0u; k < 4u; k += 1u) {
        let sp_wb = c_vals[k] - c_bgs[k];
        let sp_raw = sp_wb / c_scales[k];
        if ((sp_wb >= HOT_PIXEL_STAR_SPILL_FRAC * excess || sp_raw >= HOT_PIXEL_STAR_SPILL_FRAC * raw_excess)
            && sp_raw > min_raw_spill) {
            cross_hits += 1u;
        }
    }

    let same_diag = slot_color(slot_d) == slot_color(slot_c);
    var bg_d = mu_hat;
    if (!same_diag) {
        bg_d = 0.5 * (bg_h / scale_h + bg_v / scale_v) * scale_d;
        let d_vals = array<f32, 4>(
            shared_norm_tile[cy - 1u][cx - 1u],
            shared_norm_tile[cy - 1u][cx + 1u],
            shared_norm_tile[cy + 1u][cx - 1u],
            shared_norm_tile[cy + 1u][cx + 1u],
        );
        for (var k = 0u; k < 4u; k += 1u) {
            let sp_wb = d_vals[k] - bg_d;
            let sp_raw = sp_wb / scale_d;
            if ((sp_wb >= HOT_PIXEL_STAR_SPILL_FRAC * excess || sp_raw >= HOT_PIXEL_STAR_SPILL_FRAC * raw_excess)
                && sp_raw > min_raw_spill) {
                cross_hits += 1u;
            }
        }
    }
    let sp_nw = (shared_norm_tile[cy - 1u][cx - 1u] - bg_d) / scale_d;
    let sp_se = (shared_norm_tile[cy + 1u][cx + 1u] - bg_d) / scale_d;
    let sp_ne = (shared_norm_tile[cy - 1u][cx + 1u] - bg_d) / scale_d;
    let sp_sw = (shared_norm_tile[cy + 1u][cx - 1u] - bg_d) / scale_d;
    let line_thresh = HOT_PIXEL_LINE_SPILL_FRAC * raw_excess;
    let diag_line = (sp_nw >= line_thresh && sp_se >= line_thresh && sp_nw > min_raw_spill && sp_se > min_raw_spill)
        || (sp_ne >= line_thresh && sp_sw >= line_thresh && sp_ne > min_raw_spill && sp_sw > min_raw_spill);
    if (cross_hits >= HOT_PIXEL_MIN_STAR_HITS || diag_line) {
        return val;
    }
    return 0.5 * (s[2] + s[3]);
}

fn run_pass0_prepare_and_mask(
    global_id: vec3<u32>,
    local_id: vec3<u32>,
    workgroup_id: vec3<u32>,
) {
    let width = params.dims_and_cfa.x;
    let height = params.dims_and_cfa.y;
    let use_hot_pixel_tile = params.mask_and_flags.z != 0u && width >= 5u && height >= 5u;

    if (use_hot_pixel_tile) {
        let origin_x = i32(workgroup_id.x * WG_WIDTH);
        let origin_y = i32(workgroup_id.y * WG_HEIGHT);
        let w_i32 = i32(width);
        let h_i32 = i32(height);
        let local_idx = local_id.y * WG_WIDTH + local_id.x;
        for (var i: u32 = local_idx; i < P0_TILE_ELEMS; i += WG_THREADS) {
            let ty = i / P0_TILE_W;
            let tx = i % P0_TILE_W;
            let sx = clamp_same_phase(origin_x + i32(tx) - P0_APRON_I32, w_i32);
            let sy = clamp_same_phase(origin_y + i32(ty) - P0_APRON_I32, h_i32);
            let norm_and_tau = normalize_raw_site_and_tau(sx, sy);
            shared_norm_tile[ty][tx] = norm_and_tau.x;
            if (tx >= P0_APRON_U32
                && tx < WG_WIDTH + P0_APRON_U32
                && ty >= P0_APRON_U32
                && ty < WG_HEIGHT + P0_APRON_U32) {
                shared_tau_tile[ty - P0_APRON_U32][tx - P0_APRON_U32] = norm_and_tau.y;
            }
        }
        workgroupBarrier();
    }

    let px = global_id.x;
    let py = global_id.y;
    if (px >= width || py >= height) {
        return;
    }

    var val = 0.0;
    var tau = 0.0;
    if (use_hot_pixel_tile) {
        let lx = local_id.x;
        let ly = local_id.y;
        let raw_val = shared_norm_tile[ly + P0_APRON_U32][lx + P0_APRON_U32];
        tau = shared_tau_tile[ly][lx];
        val = filter_bayer_hot_pixel_p0(px, py, lx, ly, raw_val, tau);
    } else {
        let norm_and_tau = normalize_raw_site_and_tau(px, py);
        val = norm_and_tau.x;
        tau = norm_and_tau.y;
    }

    prepared_cfa[py * width + px] = val;

    if (params.mask_and_flags.w != 0u && val >= tau) {
        let c = slot_color(slot_of(px, py));
        let mask_w = params.dims_and_cfa.z;
        let cell_idx = (py / MASK_CELL_SIZE_U32) * mask_w + (px / MASK_CELL_SIZE_U32);
        atomicOr(&clip_mask[cell_idx], 1u << c);
    }
}
//!endif

fn run_pass1_opposed_reduce(mx: u32, my: u32) {
    let mask_w = params.dims_and_cfa.z;
    let mask_h = params.mask_and_flags.x;
    let reduce_end = min(params.strip_params.z, mask_h);
    if (params.mask_and_flags.w == 0u
        || mx >= mask_w
        || my < params.strip_params.y
        || my >= reduce_end) {
        return;
    }

    let center_mask = atomicLoad(&clip_mask[my * mask_w + mx]);
    if (center_mask != 0u) {
        return;
    }

    var near_clipped = false;
    let mw_i32 = i32(mask_w);
    let mh_i32 = i32(mask_h);
    for (var dy: i32 = -HALO_DILATION_RADIUS; dy <= HALO_DILATION_RADIUS; dy += 1) {
        let ny = i32(my) + dy;
        if (ny < 0 || ny >= mh_i32) {
            continue;
        }
        for (var dx: i32 = -HALO_DILATION_RADIUS; dx <= HALO_DILATION_RADIUS; dx += 1) {
            if (dx * dx + dy * dy > HALO_DILATION_RADIUS_SQ) {
                continue;
            }
            let nx = i32(mx) + dx;
            if (nx < 0 || nx >= mw_i32) {
                continue;
            }
            if (atomicLoad(&clip_mask[u32(ny) * mask_w + u32(nx)]) != 0u) {
                near_clipped = true;
                break;
            }
        }
        if (near_clipped) {
            break;
        }
    }
    if (!near_clipped) {
        return;
    }

    let width = params.dims_and_cfa.x;
    let height = params.dims_and_cfa.y;
    let x_start = mx * MASK_CELL_SIZE_U32;
    let y_start = my * MASK_CELL_SIZE_U32;
    let x_end = min(x_start + MASK_CELL_SIZE_U32, width);
    let y_end = min(y_start + MASK_CELL_SIZE_U32, height);

    var local_diff = array<f32, 3>(0.0, 0.0, 0.0);
    var local_cnt = array<i32, 3>(0, 0, 0);

    for (var py = y_start; py < y_end; py += 1u) {
        for (var px = x_start; px < x_end; px += 1u) {
            let val = prepared_cfa[py * width + px];
            let tau = site_clip_tau(px, py);
            if (val <= HALO_MIN_SIGNAL_FRAC * tau || val >= tau) {
                continue;
            }
            let c = slot_color(slot_of(px, py));
            let opp = evaluate_opposed_3x3(px, py, c);
            if (opp.any_opp_clipped) {
                continue;
            }
            local_diff[c] += (val - opp.ref_val);
            local_cnt[c] += 1;
        }
    }

    for (var ch = 0u; ch < 3u; ch += 1u) {
        if (local_cnt[ch] > 0) {
            let q_diff = i32(round(clamp(local_diff[ch], -CHROMA_SUM_CLAMP, CHROMA_SUM_CLAMP) * CHROMA_FIXED_SCALE));
            atomicAdd(&chroma_stats[ch], q_diff);
            atomicAdd(&chroma_stats[3u + ch], local_cnt[ch]);
        }
    }
}

fn run_pass2_opposed_apply(px: u32, py: u32) {
    let width = params.dims_and_cfa.x;
    let height = params.dims_and_cfa.y;
    if (px >= width || py >= height) {
        return;
    }

    let idx = py * width + px;
    let val = prepared_cfa[idx];
    if (params.mask_and_flags.w == 0u) {
        output_cfa[idx] = val;
        return;
    }

    let tau = site_clip_tau(px, py);
    let onset = SMOOTH_ONSET_FRAC * tau;
    if (val <= onset) {
        output_cfa[idx] = val;
        return;
    }

    let c = slot_color(slot_of(px, py));
    let cnt = atomicLoad(&chroma_stats[3u + c]);
    var delta_c = 0.0;
    if (cnt > 0) {
        let sum_q = atomicLoad(&chroma_stats[c]);
        delta_c = (f32(sum_q) * INV_CHROMA_FIXED_SCALE) / f32(cnt);
    }

    let opp = evaluate_opposed_3x3(px, py, c);
    let opposed_recon = opp.ref_val + delta_c;
    let prop = eval_multiscale_guided_chroma(px, py, c, opp, tau);
    let guided_target = mix(opposed_recon, prop.x, prop.y);
    let recon_full = max(val, guided_target);
    let t = clamp((val - onset) / max(SMOOTH_SPAN_FRAC * tau, 1e-6), 0.0, 1.0);
    let blend = t * t * (3.0 - 2.0 * t);
    output_cfa[idx] = mix(val, recon_full, blend);
}

@compute @workgroup_size(WG_WIDTH, WG_HEIGHT, 1)
fn main(
    @builtin(global_invocation_id) global_id: vec3<u32>,
    @builtin(local_invocation_id) local_id: vec3<u32>,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
) {
//!if PASS_STAGE == 0
    if (global_id.x == 0u && global_id.y == 0u) {
        let _touch_stats = atomicLoad(&chroma_stats[0]);
        let _touch_out = output_cfa[0];
    }
    run_pass0_prepare_and_mask(global_id, local_id, workgroup_id);
//!elif PASS_STAGE == 1
    if (global_id.x == 0u && global_id.y == 0u) {
        let _touch_in = input_packed_u16[0];
        let _touch_out = output_cfa[0];
        let _touch_gm = gain_map_planes[0];
    }
    run_pass1_opposed_reduce(global_id.x, global_id.y);
//!else
    if (global_id.x == 0u && global_id.y == 0u) {
        let _touch_in = input_packed_u16[0];
        let _touch_mask = atomicLoad(&clip_mask[0]);
    }
    run_pass2_opposed_apply(global_id.x, global_id.y);
//!endif
}
