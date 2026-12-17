/*! ---
name: lens_optics
description: "1:1 WGSL twin of color_science/lens_optics.rs: luminance-locked 3x3 moire suppression, edge/highlight-gated 5x5 axial purple/green LoCA defringe, energy-bounded Pro-Mist optical diffusion, and halo-free veiling-glare dehaze"
--- */

const LENS_OPTICS_EPS: f32 = 1.0e-4;
const MOIRE_OSC_ONSET: f32 = 0.025;
const MOIRE_OSC_FULL: f32 = 0.140;
const MOIRE_INV_LUMA_SIGMA: f32 = 1.0 / 0.16;
const MOIRE_NYQUIST_NULL_BLEND: f32 = 0.5;

const DEFRINGE_HIGHLIGHT_ONSET: f32 = 0.56;
const DEFRINGE_HIGHLIGHT_FULL: f32 = 0.84;
const DEFRINGE_EDGE_JUMP_ONSET: f32 = 0.12;
const DEFRINGE_EDGE_JUMP_FULL: f32 = 0.38;
const DEFRINGE_PURPLE_ONSET: f32 = 0.020;
const DEFRINGE_PURPLE_FULL: f32 = 0.120;
const DEFRINGE_GREEN_ONSET: f32 = 0.024;
const DEFRINGE_GREEN_FULL: f32 = 0.130;
const DEFRINGE_MAX_BLEND: f32 = 0.96;
const DEFRINGE_STRENGTH_GAIN: f32 = 1.15;

const DIFFUSION_MAX_SCATTER_FRACTION: f32 = 0.32;
const DIFFUSION_CORE_RADIUS_FACTOR: f32 = 1.40;
const DIFFUSION_CORE_MIN_PX: f32 = 0.30;
const DIFFUSION_CORE_MAX_PX: f32 = 4.0;
const DIFFUSION_CORE_TAP_CENTER: f32 = 0.1875;
const DIFFUSION_CORE_TAP_AXIAL: f32 = 0.15625;
const DIFFUSION_CORE_TAP_CORNER: f32 = 0.046875;
const DIFFUSION_CORE_WEIGHT_RGB: vec3<f32> = vec3<f32>(0.375, 0.4375, 0.53125);
const DIFFUSION_WIDE_WEIGHT_RGB: vec3<f32> = vec3<f32>(0.625, 0.5625, 0.46875);
const CCD_SPECULAR_BLOOM_SRGB_ONSET: f32 = 0.025;
const CCD_SPECULAR_BLOOM_SRGB_FULL: f32 = 0.080;
const CCD_SPECULAR_BLOOM_SRGB_GAIN: f32 = 2.60;
const CCD_SPECULAR_BLOOM_RAW_ONSET: f32 = 0.10;
const CCD_SPECULAR_BLOOM_RAW_FULL: f32 = 0.65;
const CCD_SPECULAR_BLOOM_RAW_GAIN: f32 = 0.45;
const DEHAZE_OMEGA: f32 = 0.44;
const DEHAZE_MIN_TRANSMISSION: f32 = 0.40;
const DEHAZE_VEIL_AIRLIGHT: f32 = 0.86;
const DEHAZE_VEIL_GAIN: f32 = 0.28;

const LIVE_OPTICS_FLAG_GRAD_ND_ACTIVE: u32 = 32u;
const LIVE_OPTICS_FLAG_GRAD_ND_HARD_EDGE: u32 = 64u;
const LIVE_OPTICS_FLAG_HAL_CONSERVING: u32 = 128u;
const LIVE_GRAD_ND_SMOOTH_EPS: f32 = 1.0e-6;
const LIVE_MIST_WIDE_RADIUS_PX: f32 = 5.5;
const LIVE_MIST_WIDE_MIN_PX: f32 = 1.5;
const LIVE_MIST_WIDE_MAX_PX: f32 = 48.0;
const LIVE_MIST_CENTER_BLUR_MIX: f32 = 0.45;
const LIVE_MIST_RING_BLUR_MIX: f32 = 0.55;
const LIVE_HAL_TRANS_R: f32 = 0.75;
const LIVE_HAL_TRANS_G: f32 = 0.22;
const LIVE_HAL_TRANS_B: f32 = 0.03;
const LIVE_HAL_THRESHOLD: f32 = 0.55;
const LIVE_HAL_KNEE: f32 = 0.35;
const LIVE_HAL_APPLY_GAIN: f32 = 0.72;
const LIVE_HAL_RING_MAX_PX: f32 = 64.0;

fn sample_blurred_linear_at(fcoords: vec2<f32>, is_linear_domain: bool) -> vec3<f32> {
    let s = sample_local_blurred_bilinear(fcoords);
    if (is_linear_domain) {
        return max(s, vec3<f32>(0.0));
    }
    return iec_eotf_vec(clamp(s, vec3<f32>(0.0), vec3<f32>(1.0)));
}

fn has_live_optical_mist() -> bool {
    let info = live_optics_flags_and_base();
    if (info.x == 0u) {
        return false;
    }
    return load_live_optics_word(info.y + 2u).x > LENS_OPTICS_EPS;
}

fn apply_live_graduated_nd(coords: vec2<i32>, color: vec3<f32>, is_raw_mode: i32) -> vec3<f32> {
    let info = live_optics_flags_and_base();
    if ((info.x & LIVE_OPTICS_FLAG_GRAD_ND_ACTIVE) == 0u) {
        return color;
    }
    let full_dims = get_full_frame_dims();
    let uv = (vec2<f32>(get_global_coords(coords)) + vec2<f32>(0.5)) / full_dims;
    let geom = load_live_optics_word(info.y);
    let absorb = load_live_optics_word(info.y + 1u);
    let d = (uv.x - geom.x) * geom.z + (geom.y - uv.y) * geom.w;
    var weight: f32 = 0.0;
    if ((info.x & LIVE_OPTICS_FLAG_GRAD_ND_HARD_EDGE) != 0u) {
        if (d >= 0.0) {
            weight = 1.0;
        }
    } else {
        let hs = max(absorb.w, 0.0);
        let t = clamp((d + hs) / max(2.0 * hs, LIVE_GRAD_ND_SMOOTH_EPS), 0.0, 1.0);
        weight = t * t * (3.0 - 2.0 * t);
    }
    if (weight <= 0.0) {
        return color;
    }
    let trans_rgb = exp2(absorb.xyz * weight);
    if (is_raw_mode > 0 || active_log_mode() == LOG_MODE_DECODE) {
        return max(color, vec3<f32>(0.0)) * trans_rgb;
    }
    return vec3<f32>(
        iec_oetf_ext_ch(iec_eotf_ext_ch(color.r) * trans_rgb.r),
        iec_oetf_ext_ch(iec_eotf_ext_ch(color.g) * trans_rgb.g),
        iec_oetf_ext_ch(iec_eotf_ext_ch(color.b) * trans_rgb.b)
    );
}

fn eval_live_halation_emission(lin_rgb: vec3<f32>) -> f32 {
    let e_trans = LIVE_HAL_TRANS_R * lin_rgb.r + LIVE_HAL_TRANS_G * lin_rgb.g + LIVE_HAL_TRANS_B * lin_rgb.b;
    let ex = max(e_trans - LIVE_HAL_THRESHOLD, 0.0);
    return (ex * ex) / (ex + LIVE_HAL_KNEE);
}

fn eval_live_halation_color(
    coords: vec2<i32>,
    color: vec3<f32>,
    hal_amount: f32,
    tint: vec3<f32>,
    is_raw_mode: i32,
) -> vec3<f32> {
    let is_lin = is_raw_mode > 0 || active_log_mode() == LOG_MODE_DECODE;
    let fcoords = vec2<f32>(coords);
    let info = live_optics_flags_and_base();
    var hal_w = vec4<f32>(0.0);
    if (info.x != 0u) {
        hal_w = load_live_optics_word(info.y + 4u);
    }
    let has_custom = (hal_w.x + hal_w.y + hal_w.z) > LENS_OPTICS_EPS;
    if (!has_custom) {
        let bl = max(sample_local_blurred_bilinear(fcoords), vec3<f32>(0.0));
        let scatter = tint * (eval_live_halation_emission(bl) * hal_amount * LIVE_HAL_APPLY_GAIN);
        if (is_raw_mode > 0) {
            return max(color + scatter, vec3<f32>(0.0));
        }
        let lin_c = iec_eotf_vec(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)));
        return iec_oetf_vec(clamp(lin_c + scatter, vec3<f32>(0.0), vec3<f32>(1.0)));
    }
    var center_lin = max(color, vec3<f32>(0.0));
    if (!is_lin) {
        center_lin = iec_eotf_vec(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)));
    }
    let bl_lin = sample_blurred_linear_at(fcoords, is_lin);
    var h_scalar = hal_w.y * eval_live_halation_emission(bl_lin);
    if (hal_w.x > 0.0) {
        h_scalar += hal_w.x * eval_live_halation_emission(center_lin);
    }
    if (hal_w.z > LENS_OPTICS_EPS) {
        let r = clamp(hal_w.w * active_spatial_scale(), 1.0, LIVE_HAL_RING_MAX_PX);
        let ring_h = 0.25 * (
            eval_live_halation_emission(sample_blurred_linear_at(fcoords + vec2<f32>(r, 0.0), is_lin))
            + eval_live_halation_emission(sample_blurred_linear_at(fcoords + vec2<f32>(-r, 0.0), is_lin))
            + eval_live_halation_emission(sample_blurred_linear_at(fcoords + vec2<f32>(0.0, r), is_lin))
            + eval_live_halation_emission(sample_blurred_linear_at(fcoords + vec2<f32>(0.0, -r), is_lin))
        );
        h_scalar += hal_w.z * ring_h;
    }
    let base_gain = hal_amount * LIVE_HAL_APPLY_GAIN;
    var out_lin = center_lin;
    if ((info.x & LIVE_OPTICS_FLAG_HAL_CONSERVING) != 0u) {
        let hs = max(tint * base_gain, vec3<f32>(0.0));
        out_lin = max((center_lin + hs * h_scalar) / (vec3<f32>(1.0) + hs), vec3<f32>(0.0));
    } else {
        out_lin = max(center_lin + tint * (h_scalar * base_gain), vec3<f32>(0.0));
    }
    if (is_lin) {
        return out_lin;
    }
    return iec_oetf_vec(clamp(out_lin, vec3<f32>(0.0), vec3<f32>(1.0)));
}

fn moire_peak_1d(c: f32, a: f32, b: f32) -> f32 {
    let da = c - a;
    let db = c - b;
    if (da * db > 0.0) {
        return min(abs(da), abs(db));
    }
    return 0.0;
}

fn apply_shared_moire_suppression(local_coords: vec2<i32>, center: vec3<f32>) -> vec3<f32> {
    let amount = fs_moire_suppression();
    if (amount <= LENS_OPTICS_EPS) {
        return center;
    }
    let lx = local_coords.x;
    let ly = local_coords.y;
    let yc = get_luma(center);
    let c_cb = center.b - yc;
    let c_cr = center.r - yc;

    let n = shared_to_ycbcr_opponent(shared_pixels[ly - 1][lx]);
    let s = shared_to_ycbcr_opponent(shared_pixels[ly + 1][lx]);
    let w = shared_to_ycbcr_opponent(shared_pixels[ly][lx - 1]);
    let e = shared_to_ycbcr_opponent(shared_pixels[ly][lx + 1]);

    let osc_h = max(moire_peak_1d(c_cr, w.z, e.z), moire_peak_1d(c_cb, w.y, e.y));
    let osc_v = max(moire_peak_1d(c_cr, n.z, s.z), moire_peak_1d(c_cb, n.y, s.y));
    let alias_gate = smoothstep(MOIRE_OSC_ONSET, MOIRE_OSC_FULL, max(osc_h, osc_v));
    if (alias_gate <= LENS_OPTICS_EPS) {
        return center;
    }

    var sum_cbcr = vec2<f32>(0.0);
    var sum_w = 0.0;
    for (var dy: i32 = -1; dy <= 1; dy += 1) {
        for (var dx: i32 = -1; dx <= 1; dx += 1) {
            if (dx == 0 && dy == 0) {
                continue;
            }
            let nb = shared_to_ycbcr_opponent(shared_pixels[ly + dy][lx + dx]);
            let d = (nb.x - yc) * MOIRE_INV_LUMA_SIGMA;
            let wt = exp(-0.5 * d * d);
            sum_cbcr += nb.yz * wt;
            sum_w += wt;
        }
    }
    if (sum_w <= 1.0e-5) {
        return center;
    }
    let blend = clamp(amount * alias_gate, 0.0, 1.0) * MOIRE_NYQUIST_NULL_BLEND;
    let out_cbcr = mix(vec2<f32>(c_cb, c_cr), sum_cbcr / sum_w, blend);
    return ycbcr_opponent_to_rgb(yc, out_cbcr.x, out_cbcr.y);
}

const DEFRINGE_NEG_CHANNEL_TOL: f32 = -1.0e-4;

fn eval_fringe_score(rgb: vec3<f32>) -> f32 {
    if (min(rgb.r, min(rgb.g, rgb.b)) < DEFRINGE_NEG_CHANNEL_TOL) {
        return 0.0;
    }
    let pos = max(rgb, vec3<f32>(0.0));
    let purple = min(pos.r, pos.b) - pos.g;
    let green = pos.g - max(pos.r, pos.b);
    return max(
        smoothstep(DEFRINGE_PURPLE_ONSET, DEFRINGE_PURPLE_FULL, purple),
        smoothstep(DEFRINGE_GREEN_ONSET, DEFRINGE_GREEN_FULL, green)
    );
}

fn accumulate_defringe_tap(
    tap: RgbaPixel,
    max_y: ptr<function, f32>,
    clean_cbcr: ptr<function, vec2<f32>>,
    clean_w: ptr<function, f32>
) {
    let ny = tap.a;
    *max_y = max(*max_y, ny);
    let nf = eval_fringe_score(tap.rgb);
    let unclipped = 1.0 - smoothstep(0.78, 0.96, ny);
    let wt = (1.0 - nf) * unclipped;
    if (wt > 0.05) {
        *clean_cbcr += vec2<f32>(tap.b - ny, tap.r - ny) * wt;
        *clean_w += wt;
    }
}

fn apply_shared_axial_defringe(local_coords: vec2<i32>, center: vec3<f32>) -> vec3<f32> {
    let amount = fs_defringe_amount();
    if (amount <= LENS_OPTICS_EPS) {
        return center;
    }
    let f_gate = eval_fringe_score(center);
    if (f_gate <= LENS_OPTICS_EPS) {
        return center;
    }
    let lx = local_coords.x;
    let ly = local_coords.y;
    let yc = get_luma(center);
    var max_y = yc;
    var clean_cbcr = vec2<f32>(0.0);
    var clean_w = 0.0;
    for (var dy: i32 = -1; dy <= 1; dy += 1) {
        for (var dx: i32 = -1; dx <= 1; dx += 1) {
            if (dx == 0 && dy == 0) {
                continue;
            }
            accumulate_defringe_tap(shared_pixels[ly + dy][lx + dx], &max_y, &clean_cbcr, &clean_w);
        }
    }
    accumulate_defringe_tap(shared_pixels[ly - 2][lx], &max_y, &clean_cbcr, &clean_w);
    accumulate_defringe_tap(shared_pixels[ly + 2][lx], &max_y, &clean_cbcr, &clean_w);
    accumulate_defringe_tap(shared_pixels[ly][lx - 2], &max_y, &clean_cbcr, &clean_w);
    accumulate_defringe_tap(shared_pixels[ly][lx + 2], &max_y, &clean_cbcr, &clean_w);

    let hi_gate = smoothstep(DEFRINGE_HIGHLIGHT_ONSET, DEFRINGE_HIGHLIGHT_FULL, max_y);
    let edge_gate = smoothstep(DEFRINGE_EDGE_JUMP_ONSET, DEFRINGE_EDGE_JUMP_FULL, max_y - yc);
    let blend = clamp(amount * f_gate * hi_gate * edge_gate * DEFRINGE_STRENGTH_GAIN, 0.0, DEFRINGE_MAX_BLEND);
    if (blend <= LENS_OPTICS_EPS) {
        return center;
    }
    var ref_cbcr = vec2<f32>(0.0);
    if (clean_w > 0.25) {
        let s = clamp((clean_w - 0.25) * 0.5, 0.0, 0.65) / clean_w;
        ref_cbcr = clean_cbcr * s;
    }
    let out_cbcr = mix(vec2<f32>(center.b - yc, center.r - yc), ref_cbcr, blend);
    return ycbcr_opponent_to_rgb(yc, out_cbcr.x, out_cbcr.y);
}

fn compute_diffusion_core_radius_px() -> f32 {
    return clamp(
        DIFFUSION_CORE_RADIUS_FACTOR * active_spatial_scale() * (GRAIN_DEFAULT_GAUGE_MM / active_film_gauge_mm()),
        DIFFUSION_CORE_MIN_PX,
        DIFFUSION_CORE_MAX_PX
    );
}

fn sample_diffusion_core_3x3(coords: vec2<i32>, local_coords: vec2<i32>, r_core: f32) -> vec3<f32> {
    let ctr = shared_pixels[local_coords.y][local_coords.x].rgb;
    let corners = sample_local_offset_bilinear(coords, vec2<f32>(-r_core, -r_core))
        + sample_local_offset_bilinear(coords, vec2<f32>(r_core, -r_core))
        + sample_local_offset_bilinear(coords, vec2<f32>(-r_core, r_core))
        + sample_local_offset_bilinear(coords, vec2<f32>(r_core, r_core));
    let edges = sample_local_offset_bilinear(coords, vec2<f32>(0.0, -r_core))
        + sample_local_offset_bilinear(coords, vec2<f32>(-r_core, 0.0))
        + sample_local_offset_bilinear(coords, vec2<f32>(r_core, 0.0))
        + sample_local_offset_bilinear(coords, vec2<f32>(0.0, r_core));
    return DIFFUSION_CORE_TAP_CORNER * corners
        + DIFFUSION_CORE_TAP_AXIAL * edges
        + DIFFUSION_CORE_TAP_CENTER * ctr;
}

fn apply_optical_diffusion_and_dehaze(
    coords: vec2<i32>,
    local_coords: vec2<i32>,
    color_in: vec3<f32>,
    is_raw_mode: i32
) -> vec3<f32> {
    let color = apply_live_graduated_nd(coords, color_in, is_raw_mode);
    let diff_amt = fs_diffusion_amount();
    let dehaze_amt = fs_dehaze_amount();
    let opt_info = live_optics_flags_and_base();
    var mist_core_w = vec4<f32>(0.0);
    if (opt_info.x != 0u) {
        mist_core_w = load_live_optics_word(opt_info.y + 2u);
    }
    let mist_p = mist_core_w.x;
    if (diff_amt <= LENS_OPTICS_EPS && abs(dehaze_amt) <= LENS_OPTICS_EPS && mist_p <= LENS_OPTICS_EPS) {
        return color;
    }
    let is_lin = is_raw_mode > 0 || active_log_mode() == LOG_MODE_DECODE;
    let fcoords = vec2<f32>(coords);
    let bl_sample = sample_local_blurred_bilinear(fcoords);
    var lin = vec3<f32>(0.0);
    var bl_lin = vec3<f32>(0.0);
    if (is_lin) {
        lin = max(color, vec3<f32>(0.0));
        bl_lin = max(bl_sample, vec3<f32>(0.0));
    } else {
        lin = iec_eotf_vec(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)));
        bl_lin = iec_eotf_vec(clamp(bl_sample, vec3<f32>(0.0), vec3<f32>(1.0)));
    }

    if (abs(dehaze_amt) > LENS_OPTICS_EPS) {
        if (dehaze_amt > 0.0) {
            let dark_ch = clamp(min(bl_lin.r, min(bl_lin.g, bl_lin.b)), 0.0, 0.92);
            let sky_guard = 1.0 - 0.55 * smoothstep(0.55, 0.92, dark_ch);
            let veil = DEHAZE_OMEGA * dehaze_amt * dark_ch * sky_guard;
            let inv_trans = 1.0 / max(1.0 - veil, DEHAZE_MIN_TRANSMISSION);
            let sub = lin - vec3<f32>(veil) * smoothstep(vec3<f32>(0.01), vec3<f32>(0.12), lin);
            lin = max(max(sub, vec3<f32>(0.0)) * inv_trans, vec3<f32>(0.0));
        } else {
            let y = clamp(get_luma(lin), 0.0, 1.0);
            let fog = (-dehaze_amt) * DEHAZE_VEIL_GAIN * (1.0 - 0.45 * y);
            let air = vec3<f32>(DEHAZE_VEIL_AIRLIGHT);
            lin = lin + (air - min(lin, air)) * fog;
        }
    }

    if (mist_p > LENS_OPTICS_EPS) {
        let mist_wide_w = load_live_optics_word(opt_info.y + 3u);
        let gauge_scale = active_spatial_scale() * (GRAIN_DEFAULT_GAUGE_MM / active_film_gauge_mm());
        let r_core = clamp(
            DIFFUSION_CORE_RADIUS_FACTOR * mist_wide_w.w * gauge_scale,
            DIFFUSION_CORE_MIN_PX,
            SHARED_FAST_APRON_LIMIT
        );
        let core_sample = sample_diffusion_core_3x3(coords, local_coords, r_core);
        var core_lin = max(core_sample, vec3<f32>(0.0));
        if (!is_lin) {
            core_lin = iec_eotf_vec(clamp(core_sample, vec3<f32>(0.0), vec3<f32>(1.0)));
        }
        let r_wide = clamp(
            LIVE_MIST_WIDE_RADIUS_PX * mist_wide_w.w * gauge_scale,
            LIVE_MIST_WIDE_MIN_PX,
            LIVE_MIST_WIDE_MAX_PX
        );
        let ring_lin = 0.25 * (
            sample_blurred_linear_at(fcoords + vec2<f32>(r_wide, 0.0), is_lin)
            + sample_blurred_linear_at(fcoords + vec2<f32>(-r_wide, 0.0), is_lin)
            + sample_blurred_linear_at(fcoords + vec2<f32>(0.0, r_wide), is_lin)
            + sample_blurred_linear_at(fcoords + vec2<f32>(0.0, -r_wide), is_lin)
        );
        let wide_lin = LIVE_MIST_CENTER_BLUR_MIX * bl_lin + LIVE_MIST_RING_BLUR_MIX * ring_lin;
        let p_m = clamp(mist_p, 0.0, 1.0);
        let mist_scat = mist_core_w.yzw * core_lin + mist_wide_w.xyz * wide_lin;
        lin = max((1.0 - p_m) * lin + p_m * mist_scat, vec3<f32>(0.0));
    }

    if (diff_amt > LENS_OPTICS_EPS && !active_is_compact_ccd_sensor()) {
        let r_core = compute_diffusion_core_radius_px();
        let fine_sample = sample_diffusion_core_3x3(coords, local_coords, r_core);
        var fine_lin = vec3<f32>(0.0);
        if (is_lin) {
            fine_lin = max(fine_sample, vec3<f32>(0.0));
        } else {
            fine_lin = iec_eotf_vec(clamp(fine_sample, vec3<f32>(0.0), vec3<f32>(1.0)));
        }
        let p_s = clamp(diff_amt, 0.0, 1.0) * DIFFUSION_MAX_SCATTER_FRACTION;
        let scattered = DIFFUSION_CORE_WEIGHT_RGB * fine_lin + DIFFUSION_WIDE_WEIGHT_RGB * bl_lin;
        lin = max((1.0 - p_s) * lin + p_s * scattered, vec3<f32>(0.0));
    }

    if (is_lin) {
        return lin;
    }
    return iec_oetf_vec(clamp(lin, vec3<f32>(0.0), vec3<f32>(1.0)));
}

fn apply_ccd_specular_bloom(coords: vec2<i32>, color: vec3<f32>, is_raw_mode: i32) -> vec3<f32> {
    if (!active_is_compact_ccd_sensor()) {
        return color;
    }
    let diff_amt = fs_diffusion_amount();
    if (diff_amt <= LENS_OPTICS_EPS) {
        return color;
    }
    let bl_sample = sample_local_blurred_bilinear(vec2<f32>(coords));
    var lin = vec3<f32>(0.0);
    var bl_lin = vec3<f32>(0.0);
    if (is_raw_mode > 0) {
        lin = max(color, vec3<f32>(0.0));
        bl_lin = max(bl_sample, vec3<f32>(0.0));
    } else {
        lin = iec_eotf_vec(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)));
        bl_lin = iec_eotf_vec(clamp(bl_sample, vec3<f32>(0.0), vec3<f32>(1.0)));
    }
    let excess = max(bl_lin - lin, vec3<f32>(0.0));
    let excess_y = get_luma(excess);
    var bloom_onset = CCD_SPECULAR_BLOOM_SRGB_ONSET;
    var bloom_full = CCD_SPECULAR_BLOOM_SRGB_FULL;
    var bloom_gain = CCD_SPECULAR_BLOOM_SRGB_GAIN;
    if (is_raw_mode > 0) {
        bloom_onset = CCD_SPECULAR_BLOOM_RAW_ONSET;
        bloom_full = CCD_SPECULAR_BLOOM_RAW_FULL;
        bloom_gain = CCD_SPECULAR_BLOOM_RAW_GAIN;
    }
    let bloom_w = smoothstep(bloom_onset, bloom_full, excess_y)
        * clamp(diff_amt, 0.0, 1.0)
        * bloom_gain;
    let out_lin = max(lin + (excess * bloom_w) / (vec3<f32>(1.0) + lin), vec3<f32>(0.0));
    if (is_raw_mode > 0) {
        return out_lin;
    }
    return iec_oetf_vec(clamp(out_lin, vec3<f32>(0.0), vec3<f32>(1.0)));
}
