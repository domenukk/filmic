/*! ---
name: pregrade_optics
description: "Source-window / ROI coordinate mapping, pre-NLM optical warp + CA + Cauchy dispersion + log decode + lens shading evaluation, and post-optics shared-tile Opponent YCbCr NLM/bilateral + 3x3 Wiener denoise"
--- */

const IDENTITY_DESQUEEZE_EPSILON: f32 = 1.0001;
const DISTORTION_COEFF_EPSILON: f32 = 1e-6;
const SHARED_FAST_APRON_LIMIT: f32 = 2.0;
const SHARED_TILE_CLARITY_EPS: f32 = 1e-5;
const SHARED_TILE_OPTICS_EPS: f32 = 1e-4;
const DIR_RADIUS_MIN_PX: f32 = 0.20;
const DIR_RADIUS_MAX_PX: f32 = 8.0;
const DIR_UNIT_RADIUS_EPS: f32 = 1e-6;
const DIR_GAUSS_CORNER_WEIGHT: f32 = 0.0625;
const DIR_GAUSS_AXIAL_WEIGHT: f32 = 0.125;
const DIR_GAUSS_CENTER_WEIGHT: f32 = 0.25;

const NLM_PATCH_SAMPLES: f32 = 5.0;
const NLM_SEARCH_RADIUS: i32 = 2;
const NLM_PREVIEW_SEARCH_RADIUS: i32 = 1;
const NLM_CHROMA_BASE_SIGMA: f32 = 0.085;
const NLM_LUMA_BASE_SIGMA: f32 = 0.055;
const NLM_DARK_SIGMA_BOOST: f32 = 0.12;
const NLM_ISO_SIGMA_GAIN: f32 = 2.4;
const NLM_MIN_STRENGTH: f32 = 0.001;
const NLM_CHROMA_PATCH_COLOR_WEIGHT: f32 = 0.18;
const NLM_NEG_LOG2E: f32 = -1.44269504089;
const NLM_NEG_LOG2E_OVER_SAMPLES: f32 = NLM_NEG_LOG2E / NLM_PATCH_SAMPLES;
const NLM_SPATIAL_W1: f32 = 0.8824969;
const NLM_SPATIAL_W2: f32 = 0.7788008;
const NLM_SPATIAL_W4: f32 = 0.60653067;
const NLM_SPATIAL_W5: f32 = 0.53526145;
const NLM_SPATIAL_W8: f32 = 0.36787945;
const CHROMA_IMPULSE_CLAMP_GAIN: f32 = 1.5;
const CHROMA_SPIKE_LUMA_THRESH: f32 = 0.12;
const LUMA_OUTLIER_DAMPING_SCALE: f32 = 0.55;
const WIENER_NOISE_FACTOR: f32 = 1.5;
const INV_LUMA_G: f32 = 1.0 / 0.7152;

const FALLBACK_NOISE_A_ISO100: f32 = 1.8e-4;
const RAW_ADAPTIVE_CHROMA_NR_START_LOG2_ISO: f32 = 3.0;
const RAW_ADAPTIVE_CHROMA_NR_FULL_LOG2_ISO: f32 = 7.0;
const RAW_ADAPTIVE_CHROMA_NR_MAX_FLOOR: f32 = 0.19;
const RAW_ADAPTIVE_GRAIN_ATTEN_START_LOG2_ISO: f32 = 3.0;
const RAW_ADAPTIVE_GRAIN_ATTEN_FULL_LOG2_ISO: f32 = 7.0;
const RAW_ADAPTIVE_GRAIN_ATTEN_MAX: f32 = 0.65;

fn effective_noise_iso_norm() -> f32 {
    var safe_iso = 1.0;
    if (film_sim.iso_norm > 0.0) {
        safe_iso = film_sim.iso_norm;
    }
    var noise_equiv = 0.0;
    if (film_sim.noise_a > 0.0) {
        noise_equiv = film_sim.noise_a / FALLBACK_NOISE_A_ISO100;
    }
    return max(safe_iso, noise_equiv);
}

fn compute_raw_adaptive_chroma_nr_floor() -> f32 {
    if (active_is_raw() <= 0) {
        return 0.0;
    }
    let iso_equiv = effective_noise_iso_norm();
    if (iso_equiv <= 1.0) {
        return 0.0;
    }
    let t = smoothstep(
        RAW_ADAPTIVE_CHROMA_NR_START_LOG2_ISO,
        RAW_ADAPTIVE_CHROMA_NR_FULL_LOG2_ISO,
        log2(iso_equiv)
    );
    return t * RAW_ADAPTIVE_CHROMA_NR_MAX_FLOOR;
}

fn compute_raw_adaptive_grain_scale() -> f32 {
    if (active_is_raw() <= 0) {
        return 1.0;
    }
    let iso_equiv = effective_noise_iso_norm();
    if (iso_equiv <= 1.0) {
        return 1.0;
    }
    let t = smoothstep(
        RAW_ADAPTIVE_GRAIN_ATTEN_START_LOG2_ISO,
        RAW_ADAPTIVE_GRAIN_ATTEN_FULL_LOG2_ISO,
        log2(iso_equiv)
    );
    return 1.0 - t * RAW_ADAPTIVE_GRAIN_ATTEN_MAX;
}

fn effective_denoise_chroma() -> f32 {
    return max(pc_denoise_chroma(), compute_raw_adaptive_chroma_nr_floor());
}

var<workgroup> shared_pixels: array<array<RgbaPixel, SHARED_TILE_WIDTH>, SHARED_TILE_HEIGHT>;
var<workgroup> shared_ks_col1: vec3<f32>;
var<workgroup> shared_ks_col2: vec3<f32>;
var<workgroup> shared_ks_scale: f32;
var<workgroup> shared_bc_auto_crop_scale: f32;

fn get_global_coords(coords: vec2<i32>) -> vec2<i32> {
    return coords + vec2<i32>(i32(film_sim.tile_offset_x), i32(film_sim.tile_offset_y));
}

fn has_roi_source_window() -> bool {
    return film_sim.packed_src_dims != 0u;
}

fn get_src_origin() -> vec2<f32> {
    if (has_roi_source_window()) {
        return vec2<f32>(film_sim.src_origin_x, film_sim.src_origin_y);
    }
    return vec2<f32>(film_sim.tile_offset_x, film_sim.tile_offset_y);
}

fn get_full_frame_dims() -> vec2<f32> {
    if (film_sim.packed_full_dims != 0u) {
        let fw = f32(film_sim.packed_full_dims & 0xFFFFu);
        let fh = f32((film_sim.packed_full_dims >> 16u) & 0xFFFFu);
        return max(vec2<f32>(fw, fh), vec2<f32>(1.0, 1.0));
    }
    return max(vec2<f32>(pc.width, pc.height), vec2<f32>(1.0, 1.0));
}

fn active_spatial_scale() -> f32 {
    if (film_sim.spatial_scale > 0.0) {
        return clamp(film_sim.spatial_scale, 0.5, 16.0);
    }
    let full_dims = get_full_frame_dims();
    return clamp(max(full_dims.x, full_dims.y) / 1080.0, 0.5, 16.0);
}

fn sample_raw_source_bilinear(src_fcoords: vec2<f32>) -> vec3<f32> {
    let i = vec2<i32>(floor(src_fcoords));
    let f = fract(src_fcoords);
    let c00 = get_raw_source_pixel(i);
    let c10 = get_raw_source_pixel(i + vec2<i32>(1, 0));
    let c01 = get_raw_source_pixel(i + vec2<i32>(0, 1));
    let c11 = get_raw_source_pixel(i + vec2<i32>(1, 1));
    return mix(mix(c00, c10, f.x), mix(c01, c11, f.x), f.y);
}

fn get_pixel_color_bilinear(uv: vec2<f32>) -> vec3<f32> {
    let src_coords = uv * get_full_frame_dims() - get_src_origin() - vec2<f32>(0.5);
    return sample_raw_source_bilinear(src_coords);
}

const LANCZOS3_A_WGSL: f32 = 3.0;
const LANCZOS3_INV_A_WGSL: f32 = 1.0 / 3.0;
const LANCZOS3_SMALL_X_WGSL: f32 = 1.0e-5;
const RESAMPLE_WEIGHT_SUM_MIN: f32 = 1.0e-6;
const MITCHELL_INV_18_WGSL: f32 = 1.0 / 18.0;
const KEYSTONE_MIN_W_WGSL: f32 = 1.0e-6;
const KEYSTONE_MAX_ROLL_DEG_WGSL: f32 = 45.0;
const KEYSTONE_MAX_TILT_RAD_WGSL: f32 = 0.45;
const KEYSTONE_MIN_FRONTAL_DEPTH_WGSL: f32 = 0.10;
const KEYSTONE_SAFETY_MARGIN_WGSL: f32 = 0.999995;

fn lanczos3_tap_weight(x: f32) -> f32 {
    let ax = abs(x);
    if (ax < LANCZOS3_SMALL_X_WGSL) {
        return 1.0;
    }
    if (ax >= LANCZOS3_A_WGSL) {
        return 0.0;
    }
    let px = PI * x;
    let px_a = px * LANCZOS3_INV_A_WGSL;
    return (sin(px) * sin(px_a)) / (px * px_a);
}

fn mitchell_tap_weight(x: f32) -> f32 {
    let t = abs(x);
    if (t < 1.0) {
        let t2 = t * t;
        return (21.0 * t2 * t - 36.0 * t2 + 16.0) * MITCHELL_INV_18_WGSL;
    }
    if (t < 2.0) {
        let t2 = t * t;
        return (-7.0 * t2 * t + 36.0 * t2 - 60.0 * t + 32.0) * MITCHELL_INV_18_WGSL;
    }
    return 0.0;
}

fn sample_raw_source_lanczos3(src_fcoords: vec2<f32>) -> vec3<f32> {
    let base = vec2<i32>(floor(src_fcoords));
    let frac = src_fcoords - floor(src_fcoords);
    // Hoist 6 horizontal Lanczos3 weights once outside the ky loop (36 -> 6 weight evals, 6x fewer sin()).
    var wx_arr: array<f32, 6>;
    var sum_wx: f32 = 0.0;
    for (var i: i32 = 0; i < 6; i += 1) {
        let w = lanczos3_tap_weight(frac.x - f32(i - 2));
        wx_arr[i] = w;
        sum_wx += w;
    }
    let inv_wx = select_f32(0.0, 1.0 / sum_wx, abs(sum_wx) > RESAMPLE_WEIGHT_SUM_MIN);
    for (var i: i32 = 0; i < 6; i += 1) {
        wx_arr[i] *= inv_wx;
    }

    var acc = vec3<f32>(0.0);
    var sum_wy: f32 = 0.0;
    for (var ky: i32 = -2; ky <= 3; ky += 1) {
        let wy = lanczos3_tap_weight(frac.y - f32(ky));
        let row_acc = get_raw_source_pixel(base + vec2<i32>(-2, ky)) * wx_arr[0]
            + get_raw_source_pixel(base + vec2<i32>(-1, ky)) * wx_arr[1]
            + get_raw_source_pixel(base + vec2<i32>(0, ky)) * wx_arr[2]
            + get_raw_source_pixel(base + vec2<i32>(1, ky)) * wx_arr[3]
            + get_raw_source_pixel(base + vec2<i32>(2, ky)) * wx_arr[4]
            + get_raw_source_pixel(base + vec2<i32>(3, ky)) * wx_arr[5];
        acc += row_acc * wy;
        sum_wy += wy;
    }
    let inv_wy = select_f32(0.0, 1.0 / sum_wy, abs(sum_wy) > RESAMPLE_WEIGHT_SUM_MIN);
    return max(acc * inv_wy, vec3<f32>(0.0));
}

fn sample_raw_source_mitchell(src_fcoords: vec2<f32>) -> vec3<f32> {
    let base = vec2<i32>(floor(src_fcoords));
    let frac = src_fcoords - floor(src_fcoords);
    // Hoist 4 horizontal Mitchell-Netravali weights once outside the ky loop (16 -> 4 weight evals).
    var wx_arr: array<f32, 4>;
    var sum_wx: f32 = 0.0;
    for (var i: i32 = 0; i < 4; i += 1) {
        let w = mitchell_tap_weight(frac.x - f32(i - 1));
        wx_arr[i] = w;
        sum_wx += w;
    }
    let inv_wx = select_f32(0.0, 1.0 / sum_wx, abs(sum_wx) > RESAMPLE_WEIGHT_SUM_MIN);
    for (var i: i32 = 0; i < 4; i += 1) {
        wx_arr[i] *= inv_wx;
    }

    var acc = vec3<f32>(0.0);
    var sum_wy: f32 = 0.0;
    for (var ky: i32 = -1; ky <= 2; ky += 1) {
        let wy = mitchell_tap_weight(frac.y - f32(ky));
        let row_acc = get_raw_source_pixel(base + vec2<i32>(-1, ky)) * wx_arr[0]
            + get_raw_source_pixel(base + vec2<i32>(0, ky)) * wx_arr[1]
            + get_raw_source_pixel(base + vec2<i32>(1, ky)) * wx_arr[2]
            + get_raw_source_pixel(base + vec2<i32>(2, ky)) * wx_arr[3];
        acc += row_acc * wy;
        sum_wy += wy;
    }
    let inv_wy = select_f32(0.0, 1.0 / sum_wy, abs(sum_wy) > RESAMPLE_WEIGHT_SUM_MIN);
    return max(acc * inv_wy, vec3<f32>(0.0));
}

fn sample_primary_warped_source(uv: vec2<f32>) -> vec3<f32> {
    let src_coords = uv * get_full_frame_dims() - get_src_origin() - vec2<f32>(0.5);
    if (is_preview_warp_mode()) {
        return sample_raw_source_mitchell(src_coords);
    }
    return sample_raw_source_lanczos3(src_coords);
}

fn has_keystone_homography() -> bool {
    return film_sim.keystone_params.w >= 0.25;
}

fn init_workgroup_keystone_uniforms(local_idx: u32) {
    if (local_idx != 0u) {
        return;
    }
    let full_dims = get_full_frame_dims();
    let asp = max(full_dims.x / max(full_dims.y, 1.0), ASPECT_RATIO_MIN);
    let rz = clamp(film_sim.keystone_params.x, -KEYSTONE_MAX_ROLL_DEG_WGSL, KEYSTONE_MAX_ROLL_DEG_WGSL) * DEG_TO_RAD;
    let rx = clamp(film_sim.keystone_params.y, -1.0, 1.0) * KEYSTONE_MAX_TILT_RAD_WGSL;
    let ry = clamp(film_sim.keystone_params.z, -1.0, 1.0) * KEYSTONE_MAX_TILT_RAD_WGSL;
    let sz = sin(rz); let cz = cos(rz);
    let sx = sin(rx); let cx = cos(rx);
    let sy = sin(ry); let cy = cos(ry);
    let col1 = vec3<f32>(cz * cy - sz * sx * sy, sz * cy + cz * sx * sy, -cx * sy);
    let col2 = vec3<f32>(-sz * cx, cz * cx, sx);

    var scale = 1.0;
    if (film_sim.keystone_params.w < 0.75) {
        let hw = 0.5 * asp;
        let hh = 0.5;
        var s_max = 1.0;
        for (var ci: i32 = 0; ci < 4; ci += 1) {
            let xc = select_f32(-hw, hw, (ci & 1) != 0);
            let yc = select_f32(-hh, hh, (ci & 2) != 0);
            let a = col1.x * xc + col2.x * yc;
            let b = col1.y * xc + col2.y * yc;
            let d = col1.z * xc + col2.z * yc;
            if (d < 0.0) {
                s_max = min(s_max, (1.0 - KEYSTONE_MIN_FRONTAL_DEPTH_WGSL) / (-d));
            }
            let dx_den = abs(a) - hw * d;
            if (dx_den > KEYSTONE_MIN_W_WGSL) {
                s_max = min(s_max, hw / dx_den);
            }
            let dy_den = abs(b) - hh * d;
            if (dy_den > KEYSTONE_MIN_W_WGSL) {
                s_max = min(s_max, hh / dy_den);
            }
        }
        scale = clamp(s_max * KEYSTONE_SAFETY_MARGIN_WGSL, 0.05, 1.0);
    }
    shared_ks_col1 = col1;
    shared_ks_col2 = col2;
    shared_ks_scale = scale;
}

fn apply_keystone_homography_uv(uv: vec2<f32>, aspect_ratio: f32) -> vec2<f32> {
    if (!has_keystone_homography()) {
        return uv;
    }
    let asp = max(aspect_ratio, ASPECT_RATIO_MIN);
    let col1 = shared_ks_col1;
    let col2 = shared_ks_col2;
    let scale = shared_ks_scale;

    let xm = (uv.x - 0.5) * asp * scale;
    let ym = (uv.y - 0.5) * scale;
    let xs = col1.x * xm + col2.x * ym;
    let ys = col1.y * xm + col2.y * ym;
    let zs = 1.0 + col1.z * xm + col2.z * ym;
    let safe_zs = select_f32(min(zs, -KEYSTONE_MIN_W_WGSL), max(zs, KEYSTONE_MIN_W_WGSL), zs >= 0.0);
    let inv_zs = 1.0 / safe_zs;
    return vec2<f32>(0.5 + (xs * inv_zs) / asp, 0.5 + ys * inv_zs);
}

fn has_geometric_uv_warp() -> bool {
    let desqueeze_factor = get_desqueeze_factor(pc_desqueeze_ratio());
    let k = pc_lens_distortion();
    return has_keystone_homography()
        || desqueeze_factor > IDENTITY_DESQUEEZE_EPSILON
        || abs(k.x) > DISTORTION_COEFF_EPSILON
        || abs(k.y) > DISTORTION_COEFF_EPSILON;
}

fn warp_output_uv(uv: vec2<f32>, aspect_ratio: f32) -> vec2<f32> {
    let hom_uv = apply_keystone_homography_uv(uv, aspect_ratio);
    let desqueeze_factor = get_desqueeze_factor(pc_desqueeze_ratio());
    let desqueezed_uv = vec2<f32>(0.5 + (hom_uv.x - 0.5) / desqueeze_factor, hom_uv.y);
    return apply_brown_conrady_distortion_with_crop_scale(
        desqueezed_uv,
        pc_lens_distortion(),
        aspect_ratio,
        shared_bc_auto_crop_scale
    );
}

fn sample_local_blurred_bilinear(out_fcoords: vec2<f32>) -> vec3<f32> {
    let full_dims = get_full_frame_dims();
    let aspect_ratio = full_dims.x / max(full_dims.y, 1.0);
    let tile_off = vec2<f32>(film_sim.tile_offset_x, film_sim.tile_offset_y);
    let global_fcoords = out_fcoords + tile_off;
    let uv = (global_fcoords + vec2<f32>(0.5)) / full_dims;
    let distorted_uv = warp_output_uv(uv, aspect_ratio);
    var src_fcoords = out_fcoords + tile_off - get_src_origin();
    if (has_geometric_uv_warp()) {
        src_fcoords = distorted_uv * full_dims - get_src_origin() - vec2<f32>(0.5);
    }
    var blurred = sample_raw_blurred_bilinear(src_fcoords);
    if (active_is_raw() == 0 && active_log_mode() == LOG_MODE_DECODE) {
        blurred = invert_log_curve(blurred);
    }
    let shaded_blur = apply_lens_shading_correction(distorted_uv, aspect_ratio, blurred);
    return apply_negative_scan_stage(shaded_blur, active_is_raw());
}

fn get_blurred_pixel_color(coords: vec2<i32>) -> vec3<f32> {
    return sample_local_blurred_bilinear(vec2<f32>(coords));
}

fn eval_pre_nlm_post_optics_pixel(out_coords: vec2<i32>) -> vec3<f32> {
    let out_dims = get_output_dims();
    let max_out = max(out_dims - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let clamped_out = clamp(out_coords, vec2<i32>(0, 0), max_out);
    let global_coords = get_global_coords(clamped_out);
    let full_dims = get_full_frame_dims();
    let aspect_ratio = full_dims.x / max(full_dims.y, 1.0);
    let uv = (vec2<f32>(global_coords) + vec2<f32>(0.5)) / full_dims;
    let distorted_uv = warp_output_uv(uv, aspect_ratio);

    var px = vec3<f32>(0.0);
    if (has_geometric_uv_warp()) {
        px = sample_primary_warped_source(distorted_uv);
    } else {
        let src_origin_i = vec2<i32>(i32(get_src_origin().x), i32(get_src_origin().y));
        px = get_raw_source_pixel(global_coords - src_origin_i);
    }
    px = apply_chromatic_aberration_correction(distorted_uv, px);
    px = apply_spectral_dispersion(distorted_uv, px);
    if (active_is_raw() == 0 && active_log_mode() == LOG_MODE_DECODE) {
        px = invert_log_curve(px);
    }
    let shaded = apply_lens_shading_correction(distorted_uv, aspect_ratio, px);
    return apply_negative_scan_stage(shaded, active_is_raw());
}

fn eval_fast_post_optics_neighbor(out_fcoords: vec2<f32>) -> vec3<f32> {
    let full_dims = get_full_frame_dims();
    let max_global = max(full_dims - vec2<f32>(1.0), vec2<f32>(0.0));
    let tile_off = vec2<f32>(film_sim.tile_offset_x, film_sim.tile_offset_y);
    let global_fcoords = clamp(out_fcoords + tile_off, vec2<f32>(0.0), max_global);
    let aspect_ratio = full_dims.x / max(full_dims.y, 1.0);
    let uv = (global_fcoords + vec2<f32>(0.5)) / full_dims;
    let distorted_uv = warp_output_uv(uv, aspect_ratio);
    var src_fcoords = global_fcoords - get_src_origin();
    if (has_geometric_uv_warp()) {
        src_fcoords = distorted_uv * full_dims - get_src_origin() - vec2<f32>(0.5);
    }
    var px = sample_raw_source_bilinear(src_fcoords);
    if (active_is_raw() == 0 && active_log_mode() == LOG_MODE_DECODE) {
        px = invert_log_curve(px);
    }
    let shaded = apply_lens_shading_correction(distorted_uv, aspect_ratio, px);
    return apply_negative_scan_stage(shaded, active_is_raw());
}

fn sample_local_offset_bilinear(center_coords: vec2<i32>, offset: vec2<f32>) -> vec3<f32> {
    if (abs(offset.x) <= SHARED_FAST_APRON_LIMIT && abs(offset.y) <= SHARED_FAST_APRON_LIMIT) {
        let local_center = vec2<i32>(center_coords.x % i32(WG_WIDTH), center_coords.y % i32(WG_HEIGHT))
            + vec2<i32>(SHARED_APRON);
        let local_f = vec2<f32>(local_center) + offset;
        let i = vec2<i32>(floor(local_f));
        let f = fract(local_f);
        let c00 = shared_pixels[i.y][i.x].rgb;
        let c10 = shared_pixels[i.y][i.x + 1].rgb;
        let c01 = shared_pixels[i.y + 1][i.x].rgb;
        let c11 = shared_pixels[i.y + 1][i.x + 1].rgb;
        return mix(mix(c00, c10, f.x), mix(c01, c11, f.x), f.y);
    }
    return eval_fast_post_optics_neighbor(vec2<f32>(center_coords) + offset);
}

fn needs_shared_workgroup_tile_base() -> bool {
    return effective_denoise_chroma() > 0.0
        || pc_denoise_luma() > 0.0
        || pc_sharpening() > 0.0
        || film_sim.eberhard_acutance > 0.0
        || film_sim.dir_coupler_strength > 0.0
        || fs_moire_suppression() > SHARED_TILE_OPTICS_EPS
        || fs_defringe_amount() > SHARED_TILE_OPTICS_EPS
        || (!active_is_compact_ccd_sensor() && fs_diffusion_amount() > SHARED_TILE_OPTICS_EPS);
}

fn shared_gaussian_3x3(local_coords: vec2<i32>) -> vec3<f32> {
    let lx = local_coords.x;
    let ly = local_coords.y;
    let corners = shared_pixels[ly - 1][lx - 1].rgb
        + shared_pixels[ly - 1][lx + 1].rgb
        + shared_pixels[ly + 1][lx - 1].rgb
        + shared_pixels[ly + 1][lx + 1].rgb;
    let edges = shared_pixels[ly - 1][lx].rgb
        + shared_pixels[ly][lx - 1].rgb
        + shared_pixels[ly][lx + 1].rgb
        + shared_pixels[ly + 1][lx].rgb;
    return DIR_GAUSS_CORNER_WEIGHT * corners
        + DIR_GAUSS_AXIAL_WEIGHT * edges
        + DIR_GAUSS_CENTER_WEIGHT * shared_pixels[ly][lx].rgb;
}

fn compute_dir_coupler_radius_px() -> f32 {
    return clamp(
        active_spatial_scale() * (GRAIN_DEFAULT_GAUGE_MM / active_film_gauge_mm()),
        DIR_RADIUS_MIN_PX,
        DIR_RADIUS_MAX_PX
    );
}

fn sample_dir_gaussian_3x3(coords: vec2<i32>, local_coords: vec2<i32>, r_dir: f32) -> vec3<f32> {
    if (abs(r_dir - 1.0) <= DIR_UNIT_RADIUS_EPS) {
        return shared_gaussian_3x3(local_coords);
    }
    let ctr = shared_pixels[local_coords.y][local_coords.x].rgb;
    let corners = sample_local_offset_bilinear(coords, vec2<f32>(-r_dir, -r_dir))
        + sample_local_offset_bilinear(coords, vec2<f32>(r_dir, -r_dir))
        + sample_local_offset_bilinear(coords, vec2<f32>(-r_dir, r_dir))
        + sample_local_offset_bilinear(coords, vec2<f32>(r_dir, r_dir));
    let edges = sample_local_offset_bilinear(coords, vec2<f32>(0.0, -r_dir))
        + sample_local_offset_bilinear(coords, vec2<f32>(-r_dir, 0.0))
        + sample_local_offset_bilinear(coords, vec2<f32>(r_dir, 0.0))
        + sample_local_offset_bilinear(coords, vec2<f32>(0.0, r_dir));
    return DIR_GAUSS_CORNER_WEIGHT * corners + DIR_GAUSS_AXIAL_WEIGHT * edges + DIR_GAUSS_CENTER_WEIGHT * ctr;
}

fn shared_to_ycbcr_opponent(s: RgbaPixel) -> vec3<f32> {
    let y = s.a;
    return vec3<f32>(y, s.b - y, s.r - y);
}

fn nlm_spatial_weight(d2: i32) -> f32 {
    switch (d2) {
        case 1: { return NLM_SPATIAL_W1; }
        case 2: { return NLM_SPATIAL_W2; }
        case 4: { return NLM_SPATIAL_W4; }
        case 5: { return NLM_SPATIAL_W5; }
        default: { return NLM_SPATIAL_W8; }
    }
}

fn ycbcr_opponent_to_rgb(y: f32, cb: f32, cr: f32) -> vec3<f32> {
    let r = max(y + cr, 0.0);
    let b = max(y + cb, 0.0);
    let g = max(y - (LUMA_R * cr + LUMA_B * cb) * INV_LUMA_G, 0.0);
    return vec3<f32>(r, g, b);
}

struct NeighborRingStats {
    min_ycbcr: vec3<f32>,
    max_ycbcr: vec3<f32>,
    var_luma_3x3: f32,
}

struct DenoiseAccum {
    sum_cbcr: vec2<f32>,
    weight_color: f32,
    sum_luma: f32,
    weight_luma: f32,
}

fn compute_neighbor_ring_stats(local_coords: vec2<i32>, center_y: f32) -> NeighborRingStats {
    let first = shared_to_ycbcr_opponent(shared_pixels[local_coords.y - 1][local_coords.x - 1]);
    var mn = first;
    var mx = first;
    var sum_y = center_y;
    var sum_y2 = center_y * center_y;
    for (var dy: i32 = -1; dy <= 1; dy += 1) {
        for (var dx: i32 = -1; dx <= 1; dx += 1) {
            if (dx == 0 && dy == 0) {
                continue;
            }
            let n = shared_to_ycbcr_opponent(shared_pixels[local_coords.y + dy][local_coords.x + dx]);
            mn = min(mn, n);
            mx = max(mx, n);
            sum_y += n.x;
            sum_y2 += n.x * n.x;
        }
    }
    let mean_y = sum_y * (1.0 / 9.0);
    let var_y = max(sum_y2 * (1.0 / 9.0) - mean_y * mean_y, 0.0);
    return NeighborRingStats(mn, mx, var_y);
}

const LIGHT_CHROMA_DENOISE_BILATERAL_THRESHOLD: f32 = 0.15;
const LIGHT_CHROMA_DENOISE_LUMA_EPS: f32 = 1.0e-4;

fn accumulate_bilateral_3x3_tap(
    q: vec3<f32>,
    spatial_w: f32,
    center_ycbcr: vec3<f32>,
    min_cbcr: vec2<f32>,
    max_cbcr: vec2<f32>,
    do_chroma: bool,
    do_luma: bool,
    neg_scale_c: f32,
    neg_scale_l: f32,
    accum: ptr<function, DenoiseAccum>,
) {
    let d_y = center_ycbcr.x - q.x;
    let luma_sq = d_y * d_y;
    if (do_chroma) {
        let d_cb = center_ycbcr.y - q.y;
        let d_cr = center_ycbcr.z - q.z;
        let dist_c = luma_sq + NLM_CHROMA_PATCH_COLOR_WEIGHT * (d_cb * d_cb + d_cr * d_cr);
        let wc = spatial_w * exp2(dist_c * neg_scale_c);
        let sample_cbcr = clamp(q.yz, min_cbcr, max_cbcr);
        (*accum).sum_cbcr += sample_cbcr * wc;
        (*accum).weight_color += wc;
    }
    if (do_luma) {
        let wl = spatial_w * exp2(luma_sq * neg_scale_l);
        (*accum).sum_luma += q.x * wl;
        (*accum).weight_luma += wl;
    }
}

fn eval_bilateral_3x3_opponent_denoise(
    local_coords: vec2<i32>,
    center_ycbcr: vec3<f32>,
    center_luma: f32,
    denoise_c: f32,
    denoise_l: f32,
    do_chroma: bool,
    do_luma: bool,
) -> vec3<f32> {
    let lx = local_coords.x;
    let ly = local_coords.y;
    // Fused single-pass 3x3 ring stats + 8-neighbor direct Opponent YCbCr bilateral fast path:
    // loads the NLM_PREVIEW_SEARCH_RADIUS == 1 ring once (8 shared loads total vs 132 in 5x5 NLM).
    let r = NLM_PREVIEW_SEARCH_RADIUS;
    let n_tl = shared_to_ycbcr_opponent(shared_pixels[ly - r][lx - r]);
    let n_tc = shared_to_ycbcr_opponent(shared_pixels[ly - r][lx]);
    let n_tr = shared_to_ycbcr_opponent(shared_pixels[ly - r][lx + r]);
    let n_ml = shared_to_ycbcr_opponent(shared_pixels[ly][lx - r]);
    let n_mr = shared_to_ycbcr_opponent(shared_pixels[ly][lx + r]);
    let n_bl = shared_to_ycbcr_opponent(shared_pixels[ly + r][lx - r]);
    let n_bc = shared_to_ycbcr_opponent(shared_pixels[ly + r][lx]);
    let n_br = shared_to_ycbcr_opponent(shared_pixels[ly + r][lx + r]);

    let mn_a = min(min(n_tl, n_tc), min(n_tr, n_ml));
    let mn_b = min(min(n_mr, n_bl), min(n_bc, n_br));
    let min_ycbcr = min(mn_a, mn_b);
    let mx_a = max(max(n_tl, n_tc), max(n_tr, n_ml));
    let mx_b = max(max(n_mr, n_bl), max(n_bc, n_br));
    let max_ycbcr = max(mx_a, mx_b);
    let sum_y = center_luma + n_tl.x + n_tc.x + n_tr.x + n_ml.x + n_mr.x + n_bl.x + n_bc.x + n_br.x;
    let sum_y2 = center_luma * center_luma
        + n_tl.x * n_tl.x + n_tc.x * n_tc.x + n_tr.x * n_tr.x + n_ml.x * n_ml.x
        + n_mr.x * n_mr.x + n_bl.x * n_bl.x + n_bc.x * n_bc.x + n_br.x * n_br.x;
    let mean_y = sum_y * (1.0 / 9.0);
    let var_luma_3x3 = max(sum_y2 * (1.0 / 9.0) - mean_y * mean_y, 0.0);

    let clamped_cbcr = clamp(center_ycbcr.yz, min_ycbcr.yz, max_ycbcr.yz);
    let impulse_t = clamp(denoise_c * CHROMA_IMPULSE_CLAMP_GAIN, 0.0, 1.0);
    let despike_cbcr = mix(center_ycbcr.yz, clamped_cbcr, impulse_t);
    let chroma_spike = max(abs(center_ycbcr.y - clamped_cbcr.x), abs(center_ycbcr.z - clamped_cbcr.y));
    let clamped_y = clamp(center_luma, min_ycbcr.x, max_ycbcr.x);
    let spike_luma_t = clamp((chroma_spike - CHROMA_SPIKE_LUMA_THRESH) * 4.0, 0.0, 1.0) * impulse_t;
    let luma_outlier_t = max(spike_luma_t, denoise_l * LUMA_OUTLIER_DAMPING_SCALE * 0.5);
    let despike_y = mix(center_luma, clamped_y, luma_outlier_t);

    let luma_norm = clamp(despike_y, 0.0, 1.0);
    let var_noise = max(film_sim.noise_a * max(luma_norm, 0.02) + film_sim.noise_b, 1e-6);
    let sigma_noise = sqrt(var_noise);
    let sigma_c = (NLM_CHROMA_BASE_SIGMA + NLM_DARK_SIGMA_BOOST * (1.0 - luma_norm) + NLM_ISO_SIGMA_GAIN * sigma_noise)
        * max(NLM_MIN_STRENGTH, denoise_c);
    let sigma_l = (NLM_LUMA_BASE_SIGMA + 0.5 * NLM_DARK_SIGMA_BOOST * (1.0 - luma_norm) + NLM_ISO_SIGMA_GAIN * sigma_noise)
        * max(NLM_MIN_STRENGTH, denoise_l);
    let neg_scale_c = NLM_NEG_LOG2E / (2.0 * sigma_c * sigma_c);
    let neg_scale_l = NLM_NEG_LOG2E / (2.0 * sigma_l * sigma_l);

    var accum = DenoiseAccum(despike_cbcr, 1.0, despike_y, 1.0);
    accumulate_bilateral_3x3_tap(n_tl, NLM_SPATIAL_W2, center_ycbcr, min_ycbcr.yz, max_ycbcr.yz, do_chroma, do_luma, neg_scale_c, neg_scale_l, &accum);
    accumulate_bilateral_3x3_tap(n_tc, NLM_SPATIAL_W1, center_ycbcr, min_ycbcr.yz, max_ycbcr.yz, do_chroma, do_luma, neg_scale_c, neg_scale_l, &accum);
    accumulate_bilateral_3x3_tap(n_tr, NLM_SPATIAL_W2, center_ycbcr, min_ycbcr.yz, max_ycbcr.yz, do_chroma, do_luma, neg_scale_c, neg_scale_l, &accum);
    accumulate_bilateral_3x3_tap(n_ml, NLM_SPATIAL_W1, center_ycbcr, min_ycbcr.yz, max_ycbcr.yz, do_chroma, do_luma, neg_scale_c, neg_scale_l, &accum);
    accumulate_bilateral_3x3_tap(n_mr, NLM_SPATIAL_W1, center_ycbcr, min_ycbcr.yz, max_ycbcr.yz, do_chroma, do_luma, neg_scale_c, neg_scale_l, &accum);
    accumulate_bilateral_3x3_tap(n_bl, NLM_SPATIAL_W2, center_ycbcr, min_ycbcr.yz, max_ycbcr.yz, do_chroma, do_luma, neg_scale_c, neg_scale_l, &accum);
    accumulate_bilateral_3x3_tap(n_bc, NLM_SPATIAL_W1, center_ycbcr, min_ycbcr.yz, max_ycbcr.yz, do_chroma, do_luma, neg_scale_c, neg_scale_l, &accum);
    accumulate_bilateral_3x3_tap(n_br, NLM_SPATIAL_W2, center_ycbcr, min_ycbcr.yz, max_ycbcr.yz, do_chroma, do_luma, neg_scale_c, neg_scale_l, &accum);

    var out_y = despike_y;
    var out_cbcr = center_ycbcr.yz;
    if (do_chroma && accum.weight_color > 0.0) {
        let smooth_cbcr = accum.sum_cbcr / accum.weight_color;
        out_cbcr = mix(despike_cbcr, smooth_cbcr, clamp(denoise_c, 0.0, 1.0));
    }
    if (do_luma && accum.weight_luma > 0.0) {
        let smooth_luma = accum.sum_luma / accum.weight_luma;
        let detail_keep = clamp((var_luma_3x3 - WIENER_NOISE_FACTOR * var_noise) / max(var_luma_3x3, 1e-6), 0.0, 1.0);
        let preserve = clamp(film_sim.luma_detail_preserve, 0.0, 1.0);
        let nlm_y = mix(despike_y, smooth_luma, clamp(denoise_l, 0.0, 1.0));
        out_y = mix(nlm_y, despike_y, preserve * detail_keep);
    }
    return ycbcr_opponent_to_rgb(out_y, out_cbcr.x, out_cbcr.y);
}

fn apply_nlm_denoise(coords: vec2<i32>, center_color: vec3<f32>, center_luma: f32) -> vec3<f32> {
    let denoise_c = effective_denoise_chroma();
    let denoise_l = pc_denoise_luma();
    let do_chroma = denoise_c > 0.0;
    let do_luma = denoise_l > 0.0;
    if (!do_chroma && !do_luma) {
        return center_color;
    }

    let local_coords = vec2<i32>(coords.x % i32(WG_WIDTH), coords.y % i32(WG_HEIGHT)) + vec2<i32>(SHARED_APRON);
    return eval_active_opponent_denoise(local_coords, center_color, center_luma, denoise_c, denoise_l, do_chroma, do_luma);
}

//!include "./lens_optics.tmpl.wgsl"

fn load_shared_post_optics_tile(workgroup_id: vec3<u32>, local_id: vec3<u32>) {
    let group_origin = vec2<i32>(i32(workgroup_id.x * WG_WIDTH), i32(workgroup_id.y * WG_HEIGHT));
    let local_idx = local_id.y * WG_WIDTH + local_id.x;

    for (var i: u32 = local_idx; i < SHARED_TILE_ELEMENTS; i += WG_THREADS) {
        let y = i / SHARED_TILE_WIDTH;
        let x = i % SHARED_TILE_WIDTH;
        let tile_coords = group_origin + vec2<i32>(i32(x) - SHARED_APRON, i32(y) - SHARED_APRON);
        let px = eval_pre_nlm_post_optics_pixel(tile_coords);
        shared_pixels[y][x] = RgbaPixel(px, get_luma(px));
    }
}

// --- Noise-Cored, Halo-Clamped Eberhard Micro-Acutance + CAS ---
const CAS_MIN_CONTRAST: f32 = 1e-5;
const CAS_WEIGHT_SCALE: f32 = -0.125;
const CAS_NEIGHBOR_COUNT: f32 = 4.0;
const CAS_DENOM_MIN: f32 = 1e-4;
const CAS_MAX_SHARPENING: f32 = 1.0;
const CAS_MIN_SPATIAL_SCALE: f32 = 0.5;
const CAS_SUBPIXEL_SCALE_CAP: f32 = 1.0;
const EBERHARD_SURROUND_WEIGHT: f32 = 0.25;
const EBERHARD_NOISE_LUMA_FLOOR: f32 = 0.02;
const EBERHARD_NOISE_VAR_FLOOR: f32 = 1e-6;
const EBERHARD_NOISE_CORE_MULT: f32 = 1.5;
const EBERHARD_HALO_OVERSHOOT: f32 = 0.06;
const EBERHARD_DARK_REL_UNDERSHOOT: f32 = 0.08;
const SPEC_RING_HI_ONSET: f32 = 0.45;
const SPEC_RING_HI_FULL: f32 = 0.80;
const SPEC_RING_DARK_FULL: f32 = 0.18;
const SPEC_RING_DARK_CUTOFF: f32 = 0.36;
const SPEC_RING_DARK_FLOOR: f32 = 0.015;
const SPEC_RING_RATIO_ONSET: f32 = 1.80;
const SPEC_RING_RATIO_FULL: f32 = 4.00;

fn compute_specular_undershoot_damping(y_0: f32, y_sur: f32, y_max: f32) -> f32 {
    if (y_0 >= y_sur || y_max <= SPEC_RING_HI_ONSET || y_0 >= SPEC_RING_DARK_CUTOFF) {
        return 1.0;
    }
    let g_hi = smoothstep(SPEC_RING_HI_ONSET, SPEC_RING_HI_FULL, y_max);
    let g_dark = 1.0 - smoothstep(SPEC_RING_DARK_FULL, SPEC_RING_DARK_CUTOFF, y_0);
    let r_spec = (y_max - y_0) / max(y_0, SPEC_RING_DARK_FLOOR);
    let g_ratio = smoothstep(SPEC_RING_RATIO_ONSET, SPEC_RING_RATIO_FULL, r_spec);
    return clamp(1.0 - g_hi * g_dark * g_ratio, 0.0, 1.0);
}

fn apply_cas_and_eberhard_acutance(coords: vec2<i32>, color: vec3<f32>, sharpening: f32, acutance: f32) -> vec3<f32> {
    if (sharpening <= 0.0 && acutance <= 0.0) {
        return color;
    }
    let s = active_spatial_scale();
    let a = sample_local_offset_bilinear(coords, vec2<f32>(0.0, -s));
    let b = sample_local_offset_bilinear(coords, vec2<f32>(-s, 0.0));
    let d = sample_local_offset_bilinear(coords, vec2<f32>(s, 0.0));
    let e = sample_local_offset_bilinear(coords, vec2<f32>(0.0, s));
    let y_0 = get_luma(color);
    let y_a = get_luma(a);
    let y_b = get_luma(b);
    let y_d = get_luma(d);
    let y_e = get_luma(e);
    let y_sur = EBERHARD_SURROUND_WEIGHT * (y_a + y_b + y_d + y_e);
    let y_tap_max = max(max(max(y_a, y_b), max(y_d, y_e)), y_0);
    let inv_subpx = 1.0 / clamp(s, CAS_MIN_SPATIAL_SCALE, CAS_SUBPIXEL_SCALE_CAP);
    let y_peak = y_0 + max(y_tap_max - y_0, 0.0) * inv_subpx;
    let dark_damp = compute_specular_undershoot_damping(y_0, y_sur, y_peak);
    var out_c = color;

    if (sharpening > 0.0) {
        let safe_sharp = clamp(sharpening, 0.0, CAS_MAX_SHARPENING) * dark_damp;
        let mn = min(min(min(a, b), min(d, e)), out_c);
        let mx = max(max(max(a, b), max(d, e)), out_c);
        let amp = clamp(min(mn, vec3<f32>(1.0) - mx) / max(mx - mn, vec3<f32>(CAS_MIN_CONTRAST)), vec3<f32>(0.0), vec3<f32>(1.0));
        let w = sqrt(amp) * (CAS_WEIGHT_SCALE * safe_sharp);
        let denom = max(vec3<f32>(1.0) + CAS_NEIGHBOR_COUNT * w, vec3<f32>(CAS_DENOM_MIN));
        out_c = max((out_c + (a + b + d + e) * w) / denom, vec3<f32>(0.0));
    }

    if (acutance > 0.0) {
        let y_c = get_luma(out_c);
        let hf = y_c - y_sur;
        let sigma_n = sqrt(max(film_sim.noise_a * max(y_c, EBERHARD_NOISE_LUMA_FLOOR) + film_sim.noise_b, EBERHARD_NOISE_VAR_FLOOR));
        let cored_mag = max(abs(hf) - EBERHARD_NOISE_CORE_MULT * sigma_n, 0.0);
        let cored_hf = select_f32(-cored_mag * dark_damp, cored_mag, hf >= 0.0);

        let y_min = min(min(min(y_a, y_b), min(y_d, y_e)), y_c);
        let y_max = max(max(max(y_a, y_b), max(y_d, y_e)), y_c);
        let span = y_max - y_min;
        let max_drop = min(
            EBERHARD_HALO_OVERSHOOT * span,
            EBERHARD_DARK_REL_UNDERSHOOT * max(y_min, 0.0)
        );
        let lo = max(y_min - max_drop, 0.0);
        let hi = max(y_max + EBERHARD_HALO_OVERSHOOT * span, lo);
        let target_y = clamp(y_c + cored_hf * clamp(acutance, 0.0, 1.0), lo, hi);
        out_c = max(out_c + vec3<f32>(target_y - y_c), vec3<f32>(0.0));
    }
    return out_c;
}

fn apply_pregrade_optics_stage(coords: vec2<i32>, is_raw_mode: i32) -> vec3<f32> {
    var center_color = vec3<f32>(0.0);
    var center_luma = 0.0;
    let local_coords = vec2<i32>(coords.x % i32(WG_WIDTH), coords.y % i32(WG_HEIGHT)) + vec2<i32>(SHARED_APRON);
    if (needs_shared_workgroup_tile()) {
        let cached = shared_pixels[local_coords.y][local_coords.x];
        center_color = cached.rgb;
        center_luma = cached.a;
    } else {
        center_color = eval_pre_nlm_post_optics_pixel(coords);
        center_luma = get_luma(center_color);
    }

    center_color = apply_nlm_denoise(coords, center_color, center_luma);
    center_color = apply_shared_moire_suppression(local_coords, center_color);
    center_color = apply_shared_axial_defringe(local_coords, center_color);
    if (film_sim.dir_coupler_strength > 0.0) {
        let r_dir = compute_dir_coupler_radius_px();
        center_color = apply_dir_coupler_density_mode(
            center_color,
            sample_dir_gaussian_3x3(coords, local_coords, r_dir),
            film_sim.dir_coupler_strength,
            fs_dir_coupler_mode_code()
        );
    }
    center_color = apply_optical_diffusion_and_dehaze(coords, local_coords, center_color, is_raw_mode);
    center_color = apply_clarity(coords, center_color, get_luma(center_color));
    center_color = apply_halation(coords, center_color, is_raw_mode);
    center_color = apply_anamorphic_streak(coords, center_color);
    center_color = apply_iris_ghosts_and_starburst(coords, center_color);
    center_color = apply_cas_and_eberhard_acutance(coords, center_color, pc_sharpening(), film_sim.eberhard_acutance);
    center_color = apply_ccd_specular_bloom(coords, center_color, is_raw_mode);
    return center_color;
}
