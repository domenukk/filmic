/*! ---
name: hlrecon_pyramid
description: "Multi-octave (up to 9-level, 2048+ px diameter) validity-weighted unclipped highlight chrominance pyramid with OpcodeList2 GainMap-aware clip thresholds, configurable desat/softness/white scaling, and cube-root opposed mosaic reconstruction for 2x2 Bayer and 3x3 Fujifilm X-Trans sensors"
params:
  - PASS_MODE = i32 := 0
test-matrix:
  - { PASS_MODE: 0 }
  - { PASS_MODE: 1 }
  - { PASS_MODE: 2 }
  - { PASS_MODE: 3 }
--- */

alias RgbaPixel = vec4<f32>;

const WG_WIDTH: u32 = 16u;
const WG_HEIGHT: u32 = 8u;

const BLOCK_BAYER: u32 = 2u;
const BLOCK_XTRANS: u32 = 3u;
const XTRANS_PERIOD: u32 = 6u;

const PYR_WEIGHT_EPS: f32 = 1.0e-6;
const WB_EPS: f32 = 1.0e-4;
const UNCLIP_MARGIN_SPAN: f32 = 0.08;
const SIG_PEAK_ONSET: f32 = 0.28;
const SIG_PEAK_SPAN: f32 = 0.22;
const SIG_MIN_ONSET: f32 = 0.02;
const SIG_MIN_SPAN: f32 = 0.06;

const CA_DESAT_RATIO_ONSET: f32 = 3.6;
const CA_DESAT_RATIO_FULL: f32 = 6.8;
const CA_DESAT_CONF_CUTOFF: f32 = 0.65;
const INV_THREE: f32 = 1.0 / 3.0;

const PYR_COARSE_CONF_DECAY: f32 = 0.94;
const PYR_APPLY_CONF_FULL: f32 = 0.03;
const PYR_FULL_CLIP_CHROMA_KEEP: f32 = 0.35;

const MIN_LOCAL_SUM: f32 = 1.0e-4;
const MIN_CHROMA_RATIO: f32 = 0.125;
const MAX_CHROMA_RATIO: f32 = 6.0;
const MAX_RECON_MULT: f32 = 3.0;
const ONE_THIRD: f32 = 1.0 / 3.0;

const BINOM5_W0: f32 = 0.0625;
const BINOM5_W1: f32 = 0.25;
const BINOM5_W2: f32 = 0.375;

struct HlreconPyramidUniforms {
    // [src_w, src_h, dst_w, dst_h]
    dims: vec4<u32>,
    // [cfa_w, cfa_h, block_size (2=Bayer, 3=XTrans), strip_y_offset]
    mosaic_dims: vec4<u32>,
    // Bayer: [packed_2x2_colors, 0, 0, 0]; X-Trans: [word0, word1, word2, 0]
    packed_cfa: vec4<u32>,
    // [wb_r, wb_g, wb_b, eff_clip_threshold_frac]
    wb_and_clip: vec4<f32>,
    // [desat_max_blend, smooth_onset_frac, smooth_span_frac, 0.0]
    tuning: vec4<f32>,
    // [map_points_v, map_points_h, top, left] (pts_v == 0 disables GainMap)
    gain_map_grid: vec4<u32>,
    // [origin_v, origin_h, inv_spacing_v, inv_spacing_h]
    gain_map_geom: vec4<f32>,
    // [bottom, right, full_height, full_width]
    gain_map_bounds: vec4<u32>,
}

@group(0) @binding(0) var<storage, read> cfa_in: array<f32>;
@group(0) @binding(1) var<storage, read_write> cfa_out: array<f32>;
@group(0) @binding(2) var<storage, read> pyr_src: array<RgbaPixel>;
@group(0) @binding(3) var<storage, read> pyr_aux: array<RgbaPixel>;
@group(0) @binding(4) var<storage, read_write> pyr_dst: array<RgbaPixel>;
@group(0) @binding(5) var<uniform> params: HlreconPyramidUniforms;
@group(0) @binding(6) var<storage, read> gain_map_planes: array<f32>;

fn smooth01(t: f32) -> f32 {
    let x = clamp(t, 0.0, 1.0);
    return x * x * (3.0 - 2.0 * x);
}

fn clamp_i32(v: i32, limit: u32) -> u32 {
    if (v <= 0) {
        return 0u;
    }
    let u = u32(v);
    let max_idx = limit - 1u;
    if (u > max_idx) {
        return max_idx;
    }
    return u;
}

fn cfa_color_at(x: u32, y: u32) -> u32 {
    if (params.mosaic_dims.z == BLOCK_XTRANS) {
        let idx = (y % XTRANS_PERIOD) * XTRANS_PERIOD + (x % XTRANS_PERIOD);
        let word_idx = idx / 16u;
        let shift = (idx % 16u) * 2u;
        var word = params.packed_cfa.x;
        if (word_idx == 1u) {
            word = params.packed_cfa.y;
        } else if (word_idx == 2u) {
            word = params.packed_cfa.z;
        }
        return (word >> shift) & 3u;
    }
    let slot = ((y & 1u) << 1u) | (x & 1u);
    return (params.packed_cfa.x >> (slot * 2u)) & 3u;
}

fn sample_gain_map(plane_idx: u32, px: u32, py: u32) -> f32 {
    let pts_v = params.gain_map_grid.x;
    let pts_h = params.gain_map_grid.y;
    if (pts_v == 0u || pts_h == 0u) {
        return 1.0;
    }
    let top = params.gain_map_grid.z;
    let left = params.gain_map_grid.w;
    let bottom = params.gain_map_bounds.x;
    let right = params.gain_map_bounds.y;
    let gy_px = params.mosaic_dims.w + py;
    if (gy_px < top || gy_px >= bottom || px < left || px >= right) {
        return 1.0;
    }
    let full_h = max(f32(params.gain_map_bounds.z), 1.0);
    let full_w = max(f32(params.gain_map_bounds.w), 1.0);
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

fn site_gain_at(px: u32, py: u32) -> f32 {
    if (params.gain_map_grid.x == 0u || params.gain_map_grid.y == 0u) {
        return 1.0;
    }
    if (params.mosaic_dims.z == BLOCK_XTRANS) {
        return sample_gain_map(0u, px, py);
    }
    let gy_px = params.mosaic_dims.w + py;
    let slot = ((gy_px & 1u) << 1u) | (px & 1u);
    return sample_gain_map(slot, px, py);
}

fn channel_gain_at(ch: u32, px: u32, py: u32) -> f32 {
    if (params.gain_map_grid.x == 0u || params.gain_map_grid.y == 0u) {
        return 1.0;
    }
    if (params.mosaic_dims.z == BLOCK_XTRANS) {
        return sample_gain_map(0u, px, py);
    }
    var rep_slot = 0u;
    for (var s = 0u; s < 4u; s = s + 1u) {
        if (((params.packed_cfa.x >> (s * 2u)) & 3u) == ch) {
            rep_slot = s;
            break;
        }
    }
    let full_row_bit = ((rep_slot >> 1u) ^ (params.mosaic_dims.w & 1u)) & 1u;
    let full_slot = (full_row_bit << 1u) | (rep_slot & 1u);
    return sample_gain_map(full_slot, px, py);
}

fn wb_for_channel(ch: u32) -> f32 {
    if (ch == 0u) {
        return params.wb_and_clip.x;
    }
    if (ch == 1u) {
        return params.wb_and_clip.y;
    }
    return params.wb_and_clip.z;
}

fn vec3_lane(v: vec3<f32>, ch: u32) -> f32 {
    if (ch == 0u) {
        return v.x;
    }
    if (ch == 1u) {
        return v.y;
    }
    return v.z;
}

fn binom5_weight(offset: i32) -> f32 {
    let a = abs(offset);
    if (a == 0) {
        return BINOM5_W2;
    }
    if (a == 1) {
        return BINOM5_W1;
    }
    return BINOM5_W0;
}

fn desaturate_boundary_fringe(rgb: vec3<f32>, unclip_conf: f32) -> vec3<f32> {
    let desat_max = params.tuning.x;
    if (desat_max <= 0.0 || unclip_conf >= CA_DESAT_CONF_CUTOFF) {
        return rgb;
    }
    let hi = max(rgb.x, max(rgb.y, rgb.z));
    let lo = max(min(rgb.x, min(rgb.y, rgb.z)), PYR_WEIGHT_EPS);
    let ratio = hi / lo;
    if (ratio <= CA_DESAT_RATIO_ONSET) {
        return rgb;
    }
    let rim = 1.0 - unclip_conf / CA_DESAT_CONF_CUTOFF;
    let excess = smooth01((ratio - CA_DESAT_RATIO_ONSET) / (CA_DESAT_RATIO_FULL - CA_DESAT_RATIO_ONSET));
    let blend = desat_max * rim * excess;
    let avg = (rgb.x + rgb.y + rgb.z) * INV_THREE;
    return rgb + (vec3<f32>(avg) - rgb) * blend;
}

fn sample_pyr_premul_bilinear(fx: f32, fy: f32, sw: u32, sh: u32) -> RgbaPixel {
    let max_x = f32(sw - 1u);
    let max_y = f32(sh - 1u);
    let cx = clamp(fx, 0.0, max_x);
    let cy = clamp(fy, 0.0, max_y);
    let x0 = u32(floor(cx));
    let y0 = u32(floor(cy));
    let x1 = min(x0 + 1u, sw - 1u);
    let y1 = min(y0 + 1u, sh - 1u);
    let tx = cx - f32(x0);
    let ty = cy - f32(y0);

    let p00 = pyr_src[y0 * sw + x0];
    let p10 = pyr_src[y0 * sw + x1];
    let p01 = pyr_src[y1 * sw + x0];
    let p11 = pyr_src[y1 * sw + x1];

    let q00 = RgbaPixel(p00.xyz * p00.w, p00.w);
    let q10 = RgbaPixel(p10.xyz * p10.w, p10.w);
    let q01 = RgbaPixel(p01.xyz * p01.w, p01.w);
    let q11 = RgbaPixel(p11.xyz * p11.w, p11.w);

    let top = q00 + (q10 - q00) * tx;
    let bot = q01 + (q11 - q01) * tx;
    return top + (bot - top) * ty;
}

fn eval_local_opposed(px: u32, py: u32, center_ch: u32) -> RgbaPixel {
    let w = params.mosaic_dims.x;
    let h = params.mosaic_dims.y;
    var radius: i32 = 1;
    if (params.mosaic_dims.z == BLOCK_XTRANS) {
        radius = 2;
    }
    var sums = vec3<f32>(0.0);
    var cnts = vec3<f32>(0.0);
    let cx = i32(px);
    let cy = i32(py);
    for (var dy: i32 = -2; dy <= 2; dy = dy + 1) {
        if (abs(dy) > radius) {
            continue;
        }
        let ny = clamp_i32(cy + dy, h);
        for (var dx: i32 = -2; dx <= 2; dx = dx + 1) {
            if (abs(dx) > radius || (dx == 0 && dy == 0)) {
                continue;
            }
            let nx = clamp_i32(cx + dx, w);
            let ch = cfa_color_at(nx, ny);
            let v = max(cfa_in[ny * w + nx], 0.0);
            if (ch == 0u) {
                sums.x = sums.x + v;
                cnts.x = cnts.x + 1.0;
            } else if (ch == 1u) {
                sums.y = sums.y + v;
                cnts.y = cnts.y + 1.0;
            } else {
                sums.z = sums.z + v;
                cnts.z = cnts.z + 1.0;
            }
        }
    }
    let clip_frac = params.wb_and_clip.w;
    var sum_cb: f32 = 0.0;
    var unc_cb: f32 = 0.0;
    var max_o: f32 = 0.0;
    var unc_n: u32 = 0u;
    var clip_n: u32 = 0u;
    var unclip_mask: u32 = 0u;
    var unclip_sum: f32 = 0.0;
    for (var ch: u32 = 0u; ch < 3u; ch = ch + 1u) {
        if (ch == center_ch) {
            continue;
        }
        let mean_c = max(vec3_lane(sums, ch) / max(vec3_lane(cnts, ch), 1.0), 0.0);
        let root = pow(mean_c, ONE_THIRD);
        sum_cb = sum_cb + root;
        max_o = max(max_o, mean_c);
        let tau = clip_frac * wb_for_channel(ch) * channel_gain_at(ch, px, py);
        if (mean_c >= tau) {
            clip_n = clip_n + 1u;
        } else {
            unc_cb = unc_cb + root;
            unc_n = unc_n + 1u;
            unclip_mask = unclip_mask | (1u << ch);
            unclip_sum = unclip_sum + mean_c;
        }
    }
    let half_cb = 0.5 * sum_cb;
    let base_ref = half_cb * half_cb * half_cb;
    var eff = base_ref;
    if (clip_n == 1u && unc_n > 0u) {
        eff = max(base_ref, unc_cb * unc_cb * unc_cb);
    } else if (clip_n >= 2u) {
        eff = max(base_ref, max_o);
    }
    return RgbaPixel(eff, unclip_sum, f32(unclip_mask), 0.0);
}

@compute @workgroup_size(WG_WIDTH, WG_HEIGHT, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    //!if PASS_MODE == 0
    let dst_w = params.dims.z;
    let dst_h = params.dims.w;
    if (gid.x >= dst_w || gid.y >= dst_h) {
        return;
    }
    let cfa_w = params.mosaic_dims.x;
    let cfa_h = params.mosaic_dims.y;
    let blk = params.mosaic_dims.z;
    let x0 = min(gid.x * blk, cfa_w - 1u);
    let y0 = min(gid.y * blk, cfa_h - 1u);
    let clip_frac = params.wb_and_clip.w;
    let min_wb = max(min(params.wb_and_clip.x, min(params.wb_and_clip.y, params.wb_and_clip.z)), WB_EPS);

    var sums = vec3<f32>(0.0);
    var cnts = vec3<f32>(0.0);
    var conf: f32 = 1.0;
    for (var sy: u32 = 0u; sy < 3u; sy = sy + 1u) {
        if (sy >= blk) {
            continue;
        }
        let y = min(y0 + sy, cfa_h - 1u);
        for (var sx: u32 = 0u; sx < 3u; sx = sx + 1u) {
            if (sx >= blk) {
                continue;
            }
            let x = min(x0 + sx, cfa_w - 1u);
            let ch = cfa_color_at(x, y);
            let sv = cfa_in[y * cfa_w + x];
            let gain = max(site_gain_at(x, y), WB_EPS);
            let tau = clip_frac * wb_for_channel(ch) * gain;
            let span = max(UNCLIP_MARGIN_SPAN * tau, PYR_WEIGHT_EPS);
            let site_conf = clamp((tau - sv) / span, 0.0, 1.0);
            conf = min(conf, site_conf);
            let pos = max(sv, 0.0);
            if (ch == 0u) {
                sums.x = sums.x + pos;
                cnts.x = cnts.x + 1.0;
            } else if (ch == 1u) {
                sums.y = sums.y + pos;
                cnts.y = cnts.y + 1.0;
            } else {
                sums.z = sums.z + pos;
                cnts.z = cnts.z + 1.0;
            }
        }
    }
    let out_idx = gid.y * dst_w + gid.x;
    if (conf <= 0.0 || cnts.x <= 0.0 || cnts.y <= 0.0 || cnts.z <= 0.0) {
        pyr_dst[out_idx] = RgbaPixel(0.0);
        return;
    }
    let raw_rgb = sums / cnts;
    let peak = max(raw_rgb.x, max(raw_rgb.y, raw_rgb.z));
    let low = min(raw_rgb.x, min(raw_rgb.y, raw_rgb.z));
    let sig_peak = smooth01((peak - SIG_PEAK_ONSET * min_wb) / (SIG_PEAK_SPAN * min_wb));
    let sig_min = smooth01((low - SIG_MIN_ONSET * min_wb) / (SIG_MIN_SPAN * min_wb));
    let wt = conf * sig_peak * sig_min;
    if (wt <= PYR_WEIGHT_EPS) {
        pyr_dst[out_idx] = RgbaPixel(0.0);
        return;
    }
    let clean_rgb = desaturate_boundary_fringe(raw_rgb, conf);
    pyr_dst[out_idx] = RgbaPixel(clean_rgb, wt);
    //!elif PASS_MODE == 1
    let src_w = params.dims.x;
    let src_h = params.dims.y;
    let dst_w = params.dims.z;
    let dst_h = params.dims.w;
    if (gid.x >= dst_w || gid.y >= dst_h) {
        return;
    }
    let cx = i32(gid.x * 2u);
    let cy = i32(gid.y * 2u);
    var rgb_acc = vec3<f32>(0.0);
    var w_acc: f32 = 0.0;
    for (var dy: i32 = -2; dy <= 2; dy = dy + 1) {
        let wy = binom5_weight(dy);
        let sy = clamp_i32(cy + dy, src_h);
        for (var dx: i32 = -2; dx <= 2; dx = dx + 1) {
            let bw = wy * binom5_weight(dx);
            let sx = clamp_i32(cx + dx, src_w);
            let tap = pyr_src[sy * src_w + sx];
            let tw = bw * tap.w;
            rgb_acc = rgb_acc + tap.xyz * tw;
            w_acc = w_acc + tw;
        }
    }
    let out_idx = gid.y * dst_w + gid.x;
    if (w_acc <= PYR_WEIGHT_EPS) {
        pyr_dst[out_idx] = RgbaPixel(0.0);
        return;
    }
    let w_clamped = clamp(w_acc, 0.0, 1.0);
    let w_comp = 1.0 - w_clamped;
    let w_pull = 1.0 - w_comp * w_comp;
    pyr_dst[out_idx] = RgbaPixel(rgb_acc / w_acc, w_pull);
    //!elif PASS_MODE == 2
    let src_w = params.dims.x;
    let src_h = params.dims.y;
    let dst_w = params.dims.z;
    let dst_h = params.dims.w;
    if (gid.x >= dst_w || gid.y >= dst_h) {
        return;
    }
    let out_idx = gid.y * dst_w + gid.x;
    let fine = pyr_aux[out_idx];
    let fx = (f32(gid.x) + 0.5) * 0.5 - 0.5;
    let fy = (f32(gid.y) + 0.5) * 0.5 - 0.5;
    let up_premul = sample_pyr_premul_bilinear(fx, fy, src_w, src_h);
    if (up_premul.w <= PYR_WEIGHT_EPS) {
        pyr_dst[out_idx] = fine;
        return;
    }
    let c_up = up_premul.xyz / up_premul.w;
    let w_up = up_premul.w * PYR_COARSE_CONF_DECAY;
    if (fine.w <= PYR_WEIGHT_EPS) {
        pyr_dst[out_idx] = RgbaPixel(c_up, w_up);
        return;
    }
    let om = 1.0 - clamp(fine.w, 0.0, 1.0);
    let om2 = om * om;
    let om4 = om2 * om2;
    let alpha = 1.0 - om4 * om4;
    let blended = c_up + (fine.xyz - c_up) * alpha;
    pyr_dst[out_idx] = RgbaPixel(blended, max(fine.w, w_up));
    //!else
    let cfa_w = params.mosaic_dims.x;
    let cfa_h = params.mosaic_dims.y;
    if (gid.x >= cfa_w || gid.y >= cfa_h) {
        return;
    }
    let idx = gid.y * cfa_w + gid.x;
    let val = cfa_in[idx];
    let ch = cfa_color_at(gid.x, gid.y);
    let tau = params.wb_and_clip.w * wb_for_channel(ch) * max(site_gain_at(gid.x, gid.y), WB_EPS);
    let onset = params.tuning.y * tau;
    if (val < onset) {
        cfa_out[idx] = val;
        return;
    }
    let l0_w = params.dims.x;
    let l0_h = params.dims.y;
    let inv_blk = 1.0 / f32(params.mosaic_dims.z);
    let bx = (f32(gid.x) + 0.5) * inv_blk - 0.5;
    let by = (f32(gid.y) + 0.5) * inv_blk - 0.5;
    let premul = sample_pyr_premul_bilinear(bx, by, l0_w, l0_h);

    let opp = eval_local_opposed(gid.x, gid.y, ch);
    let opp_ref = opp.x;
    let unclip_sum = opp.y;
    let unclip_mask = u32(opp.z + 0.5);

    var recon = opp_ref;
    if (premul.w > PYR_WEIGHT_EPS) {
        let c_pyr = premul.xyz / premul.w;
        let pyr_alpha = smooth01(premul.w / PYR_APPLY_CONF_FULL);
        if (unclip_mask != 0u && unclip_sum > MIN_LOCAL_SUM) {
            var s_pyr: f32 = 0.0;
            for (var k: u32 = 0u; k < 3u; k = k + 1u) {
                if ((unclip_mask & (1u << k)) != 0u) {
                    s_pyr = s_pyr + vec3_lane(c_pyr, k);
                }
            }
            if (s_pyr > MIN_LOCAL_SUM) {
                let ratio = clamp(vec3_lane(c_pyr, ch) / s_pyr, MIN_CHROMA_RATIO, MAX_CHROMA_RATIO);
                let cap = MAX_RECON_MULT * max(tau, unclip_sum);
                let guided = min(unclip_sum * ratio, cap);
                recon = opp_ref + (guided - opp_ref) * pyr_alpha;
            }
        } else {
            let peak_local = max(val, opp_ref);
            let max_pyr = max(max(c_pyr.x, max(c_pyr.y, c_pyr.z)), PYR_WEIGHT_EPS);
            let rel_tint = clamp(vec3_lane(c_pyr, ch) / max_pyr, 0.5, 1.0);
            let tint = 1.0 + (rel_tint - 1.0) * (PYR_FULL_CLIP_CHROMA_KEEP * pyr_alpha);
            recon = peak_local * tint;
        }
    }
    let goal_val = max(val, recon);
    let blend_t = clamp((val - onset) / max(params.tuning.z * tau, PYR_WEIGHT_EPS), 0.0, 1.0);
    cfa_out[idx] = val + (goal_val - val) * blend_t;
    //!endif
}
