/*! ---
name: stage3_lens_warp
description: "Fused GPU Stage-3 DNG FixVignetteRadial, WarpRectilinear/WarpFisheye (Lanczos3), Camera-to-Rec.2020 matrix, crop, and TIFF orientation 1..=8 pass"
--- */

const PI_F32: f32 = 3.14159265;
const INV_THREE: f32 = 0.33333334;
const PI_OVER_THREE: f32 = 1.04719755;
const SQRT3_OVER_2: f32 = 0.86602540;
const LANCZOS_SNAP_EPS: f32 = 1.0e-5;
const MIN_VIGNETTE_GAIN: f32 = 0.05;
const MAX_VIGNETTE_GAIN: f32 = 16.0;
const REC2020_LUMA_WEIGHTS: vec3<f32> = vec3<f32>(0.2627002, 0.6779981, 0.0593017);
const LOCUS_NEG_ONSET_RATIO: f32 = 0.03;
const LOCUS_MAX_NEG_RATIO: f32 = 0.04;
const LOCUS_ENERGY_EPS: f32 = 1.0e-6;

const WARP_MODE_NONE: u32 = 0u;
const WARP_MODE_RECTILINEAR_1P: u32 = 1u;
const WARP_MODE_RECTILINEAR_3P: u32 = 2u;
const WARP_MODE_FISHEYE_1P: u32 = 3u;
const WARP_MODE_FISHEYE_3P: u32 = 4u;

struct Stage3LensWarpUniforms {
    // [src_w, src_h, out_w, out_h]
    dims: vec4<u32>,
    // [crop_x, crop_y, crop_w, crop_h]
    crop_rect: vec4<u32>,
    // [orientation_tag (1..=8), warp_mode, vignette_enabled, apply_matrix]
    flags: vec4<u32>,
    // [warp_xc, warp_yc, warp_m, inscribed_scale]
    warp_geom: vec4<f32>,
    // [vig_xc, vig_yc, inv_vig_m2, 0.0]
    vig_geom: vec4<f32>,
    // [vig_k0, vig_k1, vig_k2, vig_k3]
    vig_k0_k3: vec4<f32>,
    // [vig_k4, baseline_exposure_gain, 0.0, 0.0]
    vig_k4_gain: vec4<f32>,
    // Radial polynomial coefficients [kr0, kr1, kr2, kr3] per plane (0..2)
    warp_r0: vec4<f32>,
    warp_r1: vec4<f32>,
    warp_r2: vec4<f32>,
    // Tangential coefficients [kt0, kt1, 0.0, 0.0] per plane (0..2)
    warp_t0: vec4<f32>,
    warp_t1: vec4<f32>,
    warp_t2: vec4<f32>,
    // Camera-to-Rec.2020 (D65) 3x3 matrix rows (xyz)
    cam_to_rec2020_row0: vec4<f32>,
    cam_to_rec2020_row1: vec4<f32>,
    cam_to_rec2020_row2: vec4<f32>,
};

@group(0) @binding(0) var<storage, read> input_rgba: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> output_rgba: array<vec4<f32>>;
@group(0) @binding(2) var<uniform> params: Stage3LensWarpUniforms;

fn vignette_gain_at(ix: u32, iy: u32) -> f32 {
    if (params.flags.z == 0u) {
        return 1.0;
    }
    let dx = f32(ix) + 0.5 - params.vig_geom.x;
    let dy = f32(iy) + 0.5 - params.vig_geom.y;
    let r2 = (dx * dx + dy * dy) * params.vig_geom.z;
    let k = params.vig_k0_k3;
    let k4 = params.vig_k4_gain.x;
    let poly = 1.0 + r2 * (k.x + r2 * (k.y + r2 * (k.z + r2 * (k.w + r2 * k4))));
    return clamp(poly, MIN_VIGNETTE_GAIN, MAX_VIGNETTE_GAIN);
}

fn load_vignetted_rgb(ix: u32, iy: u32, src_w: u32) -> vec3<f32> {
    let rgb = input_rgba[iy * src_w + ix].rgb;
    if (params.flags.z == 0u) {
        return rgb;
    }
    return rgb * vignette_gain_at(ix, iy);
}

fn lanczos3_weights_6(frac: f32) -> array<f32, 6> {
    let f = clamp(frac, 0.0, 1.0);
    var w: array<f32, 6>;
    if (f < LANCZOS_SNAP_EPS) {
        w[0] = 0.0; w[1] = 0.0; w[2] = 1.0; w[3] = 0.0; w[4] = 0.0; w[5] = 0.0;
        return w;
    }
    if (f > 1.0 - LANCZOS_SNAP_EPS) {
        w[0] = 0.0; w[1] = 0.0; w[2] = 0.0; w[3] = 1.0; w[4] = 0.0; w[5] = 0.0;
        return w;
    }
    // Exact trigonometric reduction of Lanczos-3: `sin(pi * (f + k)) = (-1)^k * sin(pi * f)`
    // cancels uniformly across all 6 taps on normalization, leaving 1 `sin` + 1 `cos` total
    // (12x fewer trig ops than 12 scalar `sin` evaluations).
    let t = PI_OVER_THREE * f;
    let s = sin(t);
    let c = cos(t);
    let r3c = SQRT3_OVER_2 * c;
    let half_s = 0.5 * s;
    let a = r3c - half_s;
    let b = r3c + half_s;
    let d0 = f + 2.0;
    let d1 = f + 1.0;
    let d2 = f;
    let d3 = 1.0 - f;
    let d4 = 2.0 - f;
    let d5 = 3.0 - f;
    w[0] = a / (d0 * d0);
    w[1] = -b / (d1 * d1);
    w[2] = s / (d2 * d2);
    w[3] = a / (d3 * d3);
    w[4] = -b / (d4 * d4);
    w[5] = s / (d5 * d5);
    let sum = w[0] + w[1] + w[2] + w[3] + w[4] + w[5];
    var inv = 0.0;
    if (abs(sum) > 1.0e-6) {
        inv = 1.0 / sum;
    }
    w[0] = w[0] * inv;
    w[1] = w[1] * inv;
    w[2] = w[2] * inv;
    w[3] = w[3] * inv;
    w[4] = w[4] * inv;
    w[5] = w[5] * inv;
    return w;
}

fn sample_lanczos3_rgb(fx: f32, fy: f32, src_w: u32, src_h: u32) -> vec3<f32> {
    let hi_x = i32(src_w) - 1;
    let hi_y = i32(src_h) - 1;
    let cx = clamp(fx, 0.0, f32(hi_x));
    let cy = clamp(fy, 0.0, f32(hi_y));
    let floor_x = floor(cx);
    let floor_y = floor(cy);
    let ix = i32(floor_x);
    let iy = i32(floor_y);
    let wx = lanczos3_weights_6(cx - floor_x);
    let wy = lanczos3_weights_6(cy - floor_y);

    let c0 = u32(clamp(ix - 2, 0, hi_x));
    let c1 = u32(clamp(ix - 1, 0, hi_x));
    let c2 = u32(clamp(ix, 0, hi_x));
    let c3 = u32(clamp(ix + 1, 0, hi_x));
    let c4 = u32(clamp(ix + 2, 0, hi_x));
    let c5 = u32(clamp(ix + 3, 0, hi_x));

    var acc = vec3<f32>(0.0);
    if (params.flags.z == 0u) {
        for (var ky = 0; ky < 6; ky = ky + 1) {
            let row_base = u32(clamp(iy + ky - 2, 0, hi_y)) * src_w;
            let row_acc = input_rgba[row_base + c0].rgb * wx[0]
                + input_rgba[row_base + c1].rgb * wx[1]
                + input_rgba[row_base + c2].rgb * wx[2]
                + input_rgba[row_base + c3].rgb * wx[3]
                + input_rgba[row_base + c4].rgb * wx[4]
                + input_rgba[row_base + c5].rgb * wx[5];
            acc = acc + row_acc * wy[ky];
        }
    } else {
        for (var ky = 0; ky < 6; ky = ky + 1) {
            let row = u32(clamp(iy + ky - 2, 0, hi_y));
            let row_acc = load_vignetted_rgb(c0, row, src_w) * wx[0]
                + load_vignetted_rgb(c1, row, src_w) * wx[1]
                + load_vignetted_rgb(c2, row, src_w) * wx[2]
                + load_vignetted_rgb(c3, row, src_w) * wx[3]
                + load_vignetted_rgb(c4, row, src_w) * wx[4]
                + load_vignetted_rgb(c5, row, src_w) * wx[5];
            acc = acc + row_acc * wy[ky];
        }
    }
    return acc;
}

fn eval_warp_rectilinear(x: f32, y: f32, r_c: vec4<f32>, t_c: vec4<f32>) -> vec2<f32> {
    let xc = params.warp_geom.x;
    let yc = params.warp_geom.y;
    let m = params.warp_geom.z;
    let scale = params.warp_geom.w;
    let inv_m = scale / m;
    let dx = (x - xc) * inv_m;
    let dy = (y - yc) * inv_m;
    let dx2 = dx * dx;
    let dy2 = dy * dy;
    let r2 = dx2 + dy2;
    let f_rad = r_c.x + r2 * (r_c.y + r2 * (r_c.z + r2 * r_c.w));
    let two_xy = 2.0 * dx * dy;
    let hw = f_rad * dx + t_c.x * two_xy + t_c.y * (r2 + 2.0 * dx2);
    let vw = f_rad * dy + t_c.y * two_xy + t_c.x * (r2 + 2.0 * dy2);
    return vec2<f32>(xc + m * hw - 0.5, yc + m * vw - 0.5);
}

fn eval_warp_fisheye(x: f32, y: f32, r_c: vec4<f32>) -> vec2<f32> {
    let xc = params.warp_geom.x;
    let yc = params.warp_geom.y;
    let m = params.warp_geom.z;
    let dx = (x - xc) / m;
    let dy = (y - yc) / m;
    let r = sqrt(dx * dx + dy * dy);
    if (r <= 1.0e-6) {
        return vec2<f32>(xc - 0.5, yc - 0.5);
    }
    let th = atan(r);
    let th2 = th * th;
    let f = th * (r_c.x + th2 * (r_c.y + th2 * (r_c.z + th2 * r_c.w)));
    let s = (f / r) * m;
    return vec2<f32>(xc + dx * s - 0.5, yc + dy * s - 0.5);
}

fn map_cropped_stored_to_display(
    sx: u32,
    sy: u32,
    crop_w: u32,
    crop_h: u32,
    orient: u32,
) -> vec2<u32> {
    let last_x = crop_w - 1u;
    let last_y = crop_h - 1u;
    if (orient == 2u) {
        return vec2<u32>(last_x - sx, sy);
    }
    if (orient == 3u) {
        return vec2<u32>(last_x - sx, last_y - sy);
    }
    if (orient == 4u) {
        return vec2<u32>(sx, last_y - sy);
    }
    if (orient == 5u) {
        return vec2<u32>(sy, sx);
    }
    if (orient == 6u) {
        return vec2<u32>(last_y - sy, sx);
    }
    if (orient == 7u) {
        return vec2<u32>(last_y - sy, last_x - sx);
    }
    if (orient == 8u) {
        return vec2<u32>(sy, last_x - sx);
    }
    return vec2<u32>(sx, sy);
}

const F32_EXP_INF_MASK: u32 = 0x7F800000u;
// Exact power-of-two downscale (`2^-4 = 0.0625`) keeps every intermediate coordinate and
// denominator `<= 4.26e37` for all finite `f32` inputs up to `±f32::MAX`, preventing GPU
// reciprocal subnormal flush-to-zero (`1 / x >= 2.35e-38 > 2 * f32::MIN_POSITIVE`).
const LOCUS_WORK_SCALE: f32 = 0.0625;
const LOCUS_INV_WORK_SCALE: f32 = 16.0;
const LOCUS_SCALED_ENERGY_EPS: f32 = LOCUS_WORK_SCALE * LOCUS_ENERGY_EPS;
const LOCUS_GUARD_RATIO_THRESHOLD: f32 = 1.0;

fn is_finite_f32(v: f32) -> bool {
    return (bitcast<u32>(v) & F32_EXP_INF_MASK) != F32_EXP_INF_MASK;
}

fn guard_out_of_locus_rec2020(rgb: vec3<f32>) -> vec3<f32> {
    if (!is_finite_f32(rgb.r) || !is_finite_f32(rgb.g) || !is_finite_f32(rgb.b)) {
        return vec3<f32>(0.0);
    }
    let min_c = min(min(rgb.r, rgb.g), rgb.b);
    if (min_c >= 0.0) {
        return rgb;
    }
    let peak = max(max(rgb.r, rgb.g), rgb.b);
    if (peak <= LOCUS_ENERGY_EPS) {
        return vec3<f32>(0.0);
    }
    let s_rgb = LOCUS_WORK_SCALE * rgb;
    let s_min = LOCUS_WORK_SCALE * min_c;
    let s_peak = LOCUS_WORK_SCALE * peak;
    let s_y_raw = dot(REC2020_LUMA_WEIGHTS, s_rgb);
    let s_y_anchor = max(s_y_raw, REC2020_LUMA_WEIGHTS.b * s_peak);
    let s_ref_e = max(s_peak, s_y_anchor);
    let s_neg_mag = -s_min;
    let s_onset_e = LOCUS_NEG_ONSET_RATIO * s_ref_e;
    if (s_neg_mag <= s_onset_e) {
        return rgb;
    }
    // Overflow-free & FTZ-safe C^1 Langmuir compression in 2^-4-scaled energy units.
    let s_excess_e = s_neg_mag - s_onset_e;
    let s_cap_e = LOCUS_MAX_NEG_RATIO * s_ref_e;
    let s_allowed_neg = s_onset_e + s_cap_e / (1.0 + s_cap_e / s_excess_e);
    let s_denom = max(s_y_anchor - s_min, LOCUS_SCALED_ENERGY_EPS);
    let s_target = min(s_y_anchor + s_allowed_neg, s_denom);
    var s_clamped: vec3<f32>;
    if (s_target >= LOCUS_GUARD_RATIO_THRESHOLD) {
        // `s_target >= 1` and `s_denom <= 4.26e37` keep `s_ratio >= 2.35e-38 > 2 * f32::MIN_POSITIVE`
        // (zero FTZ underflow) while `s_ratio <= 1` prevents Metal fast-math overflow.
        let s_ratio = s_target / s_denom;
        s_clamped = vec3<f32>(s_y_anchor) + (s_rgb - vec3<f32>(s_y_anchor)) * s_ratio;
    } else {
        // `s_target < 1` keeps every intermediate strictly `< 4.26e37` even under Metal fast-math
        // reassociation while avoiding FTZ collapse of `s_target / s_denom`.
        s_clamped = vec3<f32>(s_y_anchor) + ((s_rgb - vec3<f32>(s_y_anchor)) / s_denom) * s_target;
    }
    return LOCUS_INV_WORK_SCALE * s_clamped;
}

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let src_w = params.dims.x;
    let src_h = params.dims.y;
    let out_w = params.dims.z;
    let crop_w = params.crop_rect.z;
    let crop_h = params.crop_rect.w;
    if (gid.x >= crop_w || gid.y >= crop_h) {
        return;
    }

    let orient = params.flags.x;
    let warp_mode = params.flags.y;
    let px = params.crop_rect.x + gid.x;
    let py = params.crop_rect.y + gid.y;
    let x_center = f32(px) + 0.5;
    let y_center = f32(py) + 0.5;

    var rgb = vec3<f32>(0.0);
    if (warp_mode == WARP_MODE_NONE) {
        rgb = load_vignetted_rgb(px, py, src_w);
    } else if (warp_mode == WARP_MODE_RECTILINEAR_1P) {
        let uv = eval_warp_rectilinear(x_center, y_center, params.warp_r0, params.warp_t0);
        rgb = sample_lanczos3_rgb(uv.x, uv.y, src_w, src_h);
    } else if (warp_mode == WARP_MODE_RECTILINEAR_3P) {
        let uv_r = eval_warp_rectilinear(x_center, y_center, params.warp_r0, params.warp_t0);
        let uv_g = eval_warp_rectilinear(x_center, y_center, params.warp_r1, params.warp_t1);
        let uv_b = eval_warp_rectilinear(x_center, y_center, params.warp_r2, params.warp_t2);
        rgb = vec3<f32>(
            sample_lanczos3_rgb(uv_r.x, uv_r.y, src_w, src_h).r,
            sample_lanczos3_rgb(uv_g.x, uv_g.y, src_w, src_h).g,
            sample_lanczos3_rgb(uv_b.x, uv_b.y, src_w, src_h).b,
        );
    } else if (warp_mode == WARP_MODE_FISHEYE_1P) {
        let uv = eval_warp_fisheye(x_center, y_center, params.warp_r0);
        rgb = sample_lanczos3_rgb(uv.x, uv.y, src_w, src_h);
    } else if (warp_mode == WARP_MODE_FISHEYE_3P) {
        let uv_r = eval_warp_fisheye(x_center, y_center, params.warp_r0);
        let uv_g = eval_warp_fisheye(x_center, y_center, params.warp_r1);
        let uv_b = eval_warp_fisheye(x_center, y_center, params.warp_r2);
        rgb = vec3<f32>(
            sample_lanczos3_rgb(uv_r.x, uv_r.y, src_w, src_h).r,
            sample_lanczos3_rgb(uv_g.x, uv_g.y, src_w, src_h).g,
            sample_lanczos3_rgb(uv_b.x, uv_b.y, src_w, src_h).b,
        );
    }

    if (params.flags.w != 0u) {
        let gain = params.vig_k4_gain.y;
        rgb = vec3<f32>(
            dot(params.cam_to_rec2020_row0.xyz, rgb),
            dot(params.cam_to_rec2020_row1.xyz, rgb),
            dot(params.cam_to_rec2020_row2.xyz, rgb),
        ) * gain;
        rgb = guard_out_of_locus_rec2020(rgb);
    }

    let dst = map_cropped_stored_to_display(gid.x, gid.y, crop_w, crop_h, orient);
    output_rgba[dst.y * out_w + dst.x] = vec4<f32>(rgb, 1.0);
}
