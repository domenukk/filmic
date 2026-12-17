/*! ---
name: grain_emulsion
description: "Physical multi-gauge (Super8..Large4x5) 3-layer CMY dye-density Selwyn emulsion grain in optical density space"
--- */

const GRAIN_HERMITE_UNIT_VAR_COMP: f32 = 1.3461538;
const GRAIN_DEFAULT_GAUGE_MM: f32 = 36.0;
const GRAIN_MIN_GAUGE_MM: f32 = 2.0;
const GRAIN_MAX_GAUGE_MM: f32 = 300.0;

// Asymmetric Selwyn optical-density envelope W(L) = K * L^1.10 * (1 - L)^1.80, peaking at L ~ 0.38.
const GRAIN_SELWYN_EXP_SHADOW: f32 = 1.10;
const GRAIN_SELWYN_EXP_HIGHLIGHT: f32 = 1.80;
const GRAIN_SELWYN_PEAK_NORM: f32 = 6.84905;

// 3 spatial octaves (cells per mm across physical film gate, mirroring `constants::GRAIN_OCTAVE_FREQ_*`) + Nyquist anti-aliasing.
const GRAIN_OCTAVE_FREQ_0: f32 = 64.0;
const GRAIN_OCTAVE_FREQ_1: f32 = 28.0;
const GRAIN_OCTAVE_FREQ_2: f32 = 8.5;
const GRAIN_NYQUIST_SAFETY: f32 = 0.85;
const GRAIN_AA_START_RATIO: f32 = 0.55;
const GRAIN_AA_END_RATIO: f32 = 1.15;
const GRAIN_COARSE_AA_FLOOR: f32 = 0.35;
const GRAIN_AA_RENORM_BLEND: f32 = 0.85;
const GRAIN_AA_MAX_RENORM_BOOST: f32 = 4.8;
const GRAIN_COARSE_WEIGHT_BASE: f32 = 0.14;
const GRAIN_COARSE_WEIGHT_SLOPE: f32 = 0.32;

const GRAIN_ROUGH_FREQ_BASE: f32 = 0.72;
const GRAIN_ROUGH_FREQ_SLOPE: f32 = 0.55;
const GRAIN_CLUMP_SCALE: f32 = 0.55;
const GRAIN_CLUMP_MIN: f32 = 0.05;
const GRAIN_CLUMP_MAX: f32 = 0.75;

// 3-layer chromogenic C/M/Y dye-cloud pitches: C(R) = 1.00x, M(G) = 1.176x (finer), Y(B) = 0.80x (coarser).
const GRAIN_LAYER_FREQ_C: f32 = 1.00;
const GRAIN_LAYER_FREQ_M: f32 = 1.1764706;
const GRAIN_LAYER_FREQ_Y: f32 = 0.80;

const GRAIN_SALT_OCT1_U32: u32 = 0x9e3779b9u;
const GRAIN_SALT_OCT2_U32: u32 = 0x85ebca6bu;
const GRAIN_SALT_LAYER_C_U32: u32 = 0xc2b2ae35u;
const GRAIN_SALT_LAYER_M_U32: u32 = 0x27d4eb2fu;
const GRAIN_SALT_LAYER_Y_U32: u32 = 0x165667b1u;

const GRAIN_LINEAR_PORTION: f32 = 0.60;
const GRAIN_QUADRATIC_PORTION: f32 = 0.40;
const GRAIN_DENSITY_SCALE: f32 = 0.20;
const GRAIN_TOE_FOG_BASE: f32 = 0.04;
const GRAIN_MONO_CORR_THRESH: f32 = 0.9999;
const GRAIN_NEG_LOG2_E: f32 = -1.44269504089;

const COMPACT_CCD_SENSOR_FLAG_BIT: u32 = 4u;
const CCD_SHOT_NOISE_FREQ_PER_MM: f32 = 38.0;
const CCD_SHOT_NOISE_NYQUIST_RATIO: f32 = 0.90;
const CCD_SHOT_NOISE_SHADOW_FLOOR: f32 = 0.02;
const CCD_SHOT_NOISE_SHADOW_FULL: f32 = 0.14;
const CCD_SHOT_NOISE_HIGHLIGHT_EXP: f32 = 1.35;
const CCD_SHOT_NOISE_SIGMA_SCALE: f32 = 0.26;
const CCD_SHOT_NOISE_CHROMA_RATIO: f32 = 0.65;

fn active_is_compact_ccd_sensor() -> bool {
    return (film_sim.grain_seed_override & COMPACT_CCD_SENSOR_FLAG_BIT) != 0u;
}

fn ccd_shot_noise_weight(luma: f32) -> f32 {
    let l = clamp(luma, 0.0, 1.0);
    if (l <= 1e-6 || l >= 0.999999) {
        return 0.0;
    }
    let shadow_onset = smoothstep(CCD_SHOT_NOISE_SHADOW_FLOOR, CCD_SHOT_NOISE_SHADOW_FULL, l);
    let highlight_fade = pow(max(1.0 - l, 0.0), CCD_SHOT_NOISE_HIGHLIGHT_EXP);
    return clamp(shadow_onset * highlight_fade, 0.0, 1.0);
}

fn grain_luma_curve(luma: f32) -> f32 {
    let l = clamp(luma, 0.0, 1.0);
    if (l <= 1e-6 || l >= 0.999999) {
        return 0.0;
    }
    return clamp(
        GRAIN_SELWYN_PEAK_NORM * pow(l, GRAIN_SELWYN_EXP_SHADOW) * pow(1.0 - l, GRAIN_SELWYN_EXP_HIGHLIGHT),
        0.0,
        1.0
    );
}

fn per_layer_cmy_selwyn_weights(color: vec3<f32>, rho: f32) -> vec3<f32> {
    let w_luma = grain_luma_curve(get_luma(color));
    if (rho >= GRAIN_MONO_CORR_THRESH) {
        return vec3<f32>(w_luma);
    }
    let w_cmy = vec3<f32>(
        grain_luma_curve(color.r),
        grain_luma_curve(color.g),
        grain_luma_curve(color.b)
    );
    return mix(w_cmy, vec3<f32>(w_luma), rho * rho);
}

fn active_film_gauge_mm() -> f32 {
    if (film_sim.film_gauge_mm > 0.0) {
        return clamp(film_sim.film_gauge_mm, GRAIN_MIN_GAUGE_MM, GRAIN_MAX_GAUGE_MM);
    }
    return GRAIN_DEFAULT_GAUGE_MM;
}

fn active_grain_seed_u32(fallback_time: f32) -> u32 {
    if ((film_sim.grain_seed_override & 1u) != 0u) {
        return film_sim.grain_seed_u32;
    }
    return grain_time_to_seed_u32(fallback_time);
}

struct GrainLayerParams {
    f0: f32,
    f1: f32,
    f2: f32,
    w0: f32,
    w1: f32,
    w2: f32,
    scale: f32,
}

fn prepare_grain_layer_params(
    layer_freq_mul: f32,
    inv_rough_denom: f32,
    aa_lo: f32,
    aa_hi: f32,
    base_w: vec3<f32>
) -> GrainLayerParams {
    let freq_scale = layer_freq_mul * inv_rough_denom;
    let f0 = GRAIN_OCTAVE_FREQ_0 * freq_scale;
    let f1 = GRAIN_OCTAVE_FREQ_1 * freq_scale;
    let f2 = GRAIN_OCTAVE_FREQ_2 * freq_scale;
    let aa0 = 1.0 - smoothstep(aa_lo, aa_hi, f0);
    let aa1 = 1.0 - smoothstep(aa_lo, aa_hi, f1);
    let aa2 = max(1.0 - smoothstep(aa_lo, aa_hi, f2), GRAIN_COARSE_AA_FLOOR);
    let w0 = base_w.x * aa0;
    let w1 = base_w.y * aa1;
    let w2 = base_w.z * aa2;
    let inv_raw = inverseSqrt(max(dot(base_w, base_w), 1.0e-10));
    let inv_aa = inverseSqrt(max(w0 * w0 + w1 * w1 + w2 * w2, 1.0e-10));
    let inv_norm = min(mix(inv_raw, inv_aa, GRAIN_AA_RENORM_BLEND), inv_raw * GRAIN_AA_MAX_RENORM_BOOST);
    let scale = inv_norm * GRAIN_HERMITE_UNIT_VAR_COMP;
    return GrainLayerParams(f0, f1, f2, w0, w1, w2, scale);
}

fn eval_grain_3octave_u32(u_mm: vec2<f32>, lp: GrainLayerParams, seed_u32: u32) -> f32 {
    var acc = 0.0;
    if (lp.w0 > 1e-4) {
        acc += lp.w0 * sample_smooth_gaussian_u32(u_mm * lp.f0, seed_u32);
    }
    if (lp.w1 > 1e-4) {
        acc += lp.w1 * sample_smooth_gaussian_u32(u_mm * lp.f1, seed_u32 ^ GRAIN_SALT_OCT1_U32);
    }
    acc += lp.w2 * sample_smooth_gaussian_u32(u_mm * lp.f2, seed_u32 ^ GRAIN_SALT_OCT2_U32);
    return acc * lp.scale;
}

struct GrainWorkgroupParams {
    amount: f32,
    effective_density_scale: f32,
    rho: f32,
    base_scale: f32,
    indep_scale: f32,
    u_mm_scale: f32,
    ccd_freq: f32,
    seed_u32: u32,
    lp_c: GrainLayerParams,
    lp_m: GrainLayerParams,
    lp_y: GrainLayerParams,
}

fn empty_grain_workgroup_params() -> GrainWorkgroupParams {
    let z = GrainLayerParams(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    return GrainWorkgroupParams(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0u, z, z, z);
}

fn prepare_grain_workgroup_params(
    full_dims: vec2<f32>,
    amount: f32,
    roughness: f32,
    color_correlation: f32,
    time: f32
) -> GrainWorkgroupParams {
    if (amount <= 0.0) {
        return empty_grain_workgroup_params();
    }
    let rho = clamp(color_correlation, 0.0, 1.0);
    let max_dim = max(max(full_dims.x, full_dims.y), 1.0);
    let gauge_mm = active_film_gauge_mm();
    let seed_u32 = active_grain_seed_u32(time);
    let safe_rough = clamp(roughness, 0.0, 2.0);
    let inv_rough_denom = 1.0 / (GRAIN_ROUGH_FREQ_BASE + GRAIN_ROUGH_FREQ_SLOPE * safe_rough);
    let f_cutoff = (max_dim / gauge_mm) * GRAIN_NYQUIST_SAFETY;
    let aa_lo = f_cutoff * GRAIN_AA_START_RATIO;
    let aa_hi = max(f_cutoff * GRAIN_AA_END_RATIO, aa_lo + 1e-4);
    let clump = clamp(safe_rough * GRAIN_CLUMP_SCALE, GRAIN_CLUMP_MIN, GRAIN_CLUMP_MAX);
    let base_w = vec3<f32>(
        1.0 - 0.55 * clump,
        0.65 + 0.20 * clump,
        GRAIN_COARSE_WEIGHT_BASE + GRAIN_COARSE_WEIGHT_SLOPE * clump
    );
    let lp_c = prepare_grain_layer_params(GRAIN_LAYER_FREQ_C, inv_rough_denom, aa_lo, aa_hi, base_w);
    var lp_m = lp_c;
    var lp_y = lp_c;
    var base_scale = 1.0;
    var indep_scale = 0.0;
    if (rho < GRAIN_MONO_CORR_THRESH) {
        lp_m = prepare_grain_layer_params(GRAIN_LAYER_FREQ_M, inv_rough_denom, aa_lo, aa_hi, base_w);
        lp_y = prepare_grain_layer_params(GRAIN_LAYER_FREQ_Y, inv_rough_denom, aa_lo, aa_hi, base_w);
        base_scale = sqrt(rho);
        indep_scale = sqrt(max(1.0 - rho, 0.0));
    }
    let effective_amount = amount * (GRAIN_LINEAR_PORTION + GRAIN_QUADRATIC_PORTION * clamp(amount, 0.0, 1.0));
    var ccd_freq = 0.0;
    var eff_scale = effective_amount * GRAIN_DENSITY_SCALE;
    if (active_is_compact_ccd_sensor()) {
        ccd_freq = max(min(CCD_SHOT_NOISE_FREQ_PER_MM, f_cutoff * CCD_SHOT_NOISE_NYQUIST_RATIO), 1.0);
        eff_scale = effective_amount * CCD_SHOT_NOISE_SIGMA_SCALE;
    }
    return GrainWorkgroupParams(
        amount,
        eff_scale,
        rho,
        base_scale,
        indep_scale,
        gauge_mm / max_dim,
        ccd_freq,
        seed_u32,
        lp_c,
        lp_m,
        lp_y,
    );
}

fn apply_film_grain(
    color: vec3<f32>,
    coords: vec2<i32>,
    gp: GrainWorkgroupParams
) -> vec3<f32> {
    if (gp.amount <= 0.0) {
        return color;
    }
    if (gp.ccd_freq > 0.0) {
        let w_ccd = ccd_shot_noise_weight(get_luma(color));
        if (w_ccd <= 1e-6) {
            return color;
        }
        let u_ccd = (vec2<f32>(coords) + vec2<f32>(0.5)) * (gp.u_mm_scale * gp.ccd_freq);
        let g_luma = sample_smooth_gaussian_u32(u_ccd, gp.seed_u32) * GRAIN_HERMITE_UNIT_VAR_COMP;
        var g_rgb = vec3<f32>(g_luma);
        if (gp.rho < GRAIN_MONO_CORR_THRESH) {
            let g_r = sample_smooth_gaussian_u32(u_ccd, gp.seed_u32 ^ GRAIN_SALT_LAYER_C_U32) * GRAIN_HERMITE_UNIT_VAR_COMP;
            let g_g = sample_smooth_gaussian_u32(u_ccd, gp.seed_u32 ^ GRAIN_SALT_LAYER_M_U32) * GRAIN_HERMITE_UNIT_VAR_COMP;
            let g_b = sample_smooth_gaussian_u32(u_ccd, gp.seed_u32 ^ GRAIN_SALT_LAYER_Y_U32) * GRAIN_HERMITE_UNIT_VAR_COMP;
            g_rgb = vec3<f32>(gp.base_scale * g_luma) + (gp.indep_scale * CCD_SHOT_NOISE_CHROMA_RATIO) * vec3<f32>(g_r, g_g, g_b);
        }
        return clamp(color + g_rgb * (gp.effective_density_scale * w_ccd), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    let w_layers = per_layer_cmy_selwyn_weights(color, gp.rho);
    if (max(max(w_layers.x, w_layers.y), w_layers.z) <= 1e-6) {
        return color;
    }
    let u_mm = (vec2<f32>(coords) + vec2<f32>(0.5)) * gp.u_mm_scale;
    let g_base = eval_grain_3octave_u32(u_mm, gp.lp_c, gp.seed_u32);
    var g_rgb = vec3<f32>(g_base);
    if (gp.rho < GRAIN_MONO_CORR_THRESH) {
        let g_r = eval_grain_3octave_u32(u_mm, gp.lp_c, gp.seed_u32 ^ GRAIN_SALT_LAYER_C_U32);
        let g_g = eval_grain_3octave_u32(u_mm, gp.lp_m, gp.seed_u32 ^ GRAIN_SALT_LAYER_M_U32);
        let g_b = eval_grain_3octave_u32(u_mm, gp.lp_y, gp.seed_u32 ^ GRAIN_SALT_LAYER_Y_U32);
        g_rgb = vec3<f32>(gp.base_scale * g_base) + gp.indep_scale * vec3<f32>(g_r, g_g, g_b);
    }

    let sigma_d = gp.effective_density_scale * w_layers;
    let drift = 0.5 * sigma_d * sigma_d;
    let delta_d = g_rgb * sigma_d + drift;
    let fog = vec3<f32>(GRAIN_TOE_FOG_BASE);
    let modulated = (color + fog) * exp2(delta_d * GRAIN_NEG_LOG2_E) - fog;
    return clamp(modulated, vec3<f32>(0.0), vec3<f32>(1.0));
}

// Rational-free polynomial fit to 6.84905 * L^1.10 * (1 - L)^1.80 (max |err| < 0.025, 0 pow calls).
const GRAIN_PREVIEW_SELWYN_C0: f32 = 5.55;
const GRAIN_PREVIEW_SELWYN_C1: f32 = 3.25;

fn grain_luma_curve_preview(luma: f32) -> f32 {
    let l = clamp(luma, 0.0, 1.0);
    let om = 1.0 - l;
    return clamp(l * om * om * (GRAIN_PREVIEW_SELWYN_C0 + GRAIN_PREVIEW_SELWYN_C1 * l), 0.0, 1.0);
}

fn per_layer_cmy_selwyn_weights_preview(color: vec3<f32>, rho: f32) -> vec3<f32> {
    let w_luma = grain_luma_curve_preview(get_luma(color));
    if (rho >= GRAIN_MONO_CORR_THRESH) {
        return vec3<f32>(w_luma);
    }
    let w_cmy = vec3<f32>(
        grain_luma_curve_preview(color.r),
        grain_luma_curve_preview(color.g),
        grain_luma_curve_preview(color.b)
    );
    return mix(w_cmy, vec3<f32>(w_luma), rho * rho);
}

struct PreviewGrainLayerParams {
    f0: f32,
    f1: f32,
    w0: f32,
    w1: f32,
    scale: f32,
}

fn prepare_grain_layer_params_preview(
    layer_freq_mul: f32,
    inv_rough_denom: f32,
    aa_lo: f32,
    aa_hi: f32,
    base_w: vec2<f32>
) -> PreviewGrainLayerParams {
    let freq_scale = layer_freq_mul * inv_rough_denom;
    let f0 = GRAIN_OCTAVE_FREQ_1 * freq_scale;
    let f1 = GRAIN_OCTAVE_FREQ_2 * freq_scale;
    let aa0 = 1.0 - smoothstep(aa_lo, aa_hi, f0);
    let aa1 = max(1.0 - smoothstep(aa_lo, aa_hi, f1), GRAIN_COARSE_AA_FLOOR);
    let w0 = base_w.x * aa0;
    let w1 = base_w.y * aa1;
    let inv_raw = inverseSqrt(max(dot(base_w, base_w), 1.0e-10));
    let inv_aa = inverseSqrt(max(w0 * w0 + w1 * w1, 1.0e-10));
    let inv_norm = min(mix(inv_raw, inv_aa, GRAIN_AA_RENORM_BLEND), inv_raw * GRAIN_AA_MAX_RENORM_BOOST);
    let scale = inv_norm * GRAIN_HERMITE_UNIT_VAR_COMP;
    return PreviewGrainLayerParams(f0, f1, w0, w1, scale);
}

fn eval_grain_2octave_preview_u32(u_mm: vec2<f32>, lp: PreviewGrainLayerParams, seed_u32: u32) -> f32 {
    var acc = 0.0;
    if (lp.w0 > 1e-4) {
        acc += lp.w0 * sample_smooth_gaussian_preview_u32(u_mm * lp.f0, seed_u32);
    }
    acc += lp.w1 * sample_smooth_gaussian_preview_u32(u_mm * lp.f1, seed_u32 ^ GRAIN_SALT_OCT1_U32);
    return acc * lp.scale;
}

struct PreviewGrainWorkgroupParams {
    amount: f32,
    effective_density_scale: f32,
    rho: f32,
    base_scale: f32,
    indep_scale: f32,
    u_mm_scale: f32,
    ccd_freq: f32,
    seed_u32: u32,
    lp_c: PreviewGrainLayerParams,
    lp_m: PreviewGrainLayerParams,
    lp_y: PreviewGrainLayerParams,
}

fn empty_preview_grain_workgroup_params() -> PreviewGrainWorkgroupParams {
    let z = PreviewGrainLayerParams(0.0, 0.0, 0.0, 0.0, 0.0);
    return PreviewGrainWorkgroupParams(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0u, z, z, z);
}

fn prepare_preview_grain_workgroup_params(
    full_dims: vec2<f32>,
    amount: f32,
    roughness: f32,
    color_correlation: f32,
    time: f32
) -> PreviewGrainWorkgroupParams {
    if (amount <= 0.0) {
        return empty_preview_grain_workgroup_params();
    }
    let rho = clamp(color_correlation, 0.0, 1.0);
    let max_dim = max(max(full_dims.x, full_dims.y), 1.0);
    let gauge_mm = active_film_gauge_mm();
    let seed_u32 = active_grain_seed_u32(time);
    let safe_rough = clamp(roughness, 0.0, 2.0);
    let inv_rough_denom = 1.0 / (GRAIN_ROUGH_FREQ_BASE + GRAIN_ROUGH_FREQ_SLOPE * safe_rough);
    let f_cutoff = (max_dim / gauge_mm) * GRAIN_NYQUIST_SAFETY;
    let aa_lo = f_cutoff * GRAIN_AA_START_RATIO;
    let aa_hi = max(f_cutoff * GRAIN_AA_END_RATIO, aa_lo + 1e-4);
    let clump = clamp(safe_rough * GRAIN_CLUMP_SCALE, GRAIN_CLUMP_MIN, GRAIN_CLUMP_MAX);
    let base_w = vec2<f32>(1.0 - 0.55 * clump, 0.65 + 0.26 * clump);
    let lp_c = prepare_grain_layer_params_preview(GRAIN_LAYER_FREQ_C, inv_rough_denom, aa_lo, aa_hi, base_w);
    var lp_m = lp_c;
    var lp_y = lp_c;
    var base_scale = 1.0;
    var indep_scale = 0.0;
    if (rho < GRAIN_MONO_CORR_THRESH) {
        lp_m = prepare_grain_layer_params_preview(GRAIN_LAYER_FREQ_M, inv_rough_denom, aa_lo, aa_hi, base_w);
        lp_y = prepare_grain_layer_params_preview(GRAIN_LAYER_FREQ_Y, inv_rough_denom, aa_lo, aa_hi, base_w);
        base_scale = sqrt(rho);
        indep_scale = sqrt(max(1.0 - rho, 0.0));
    }
    let effective_amount = amount * (GRAIN_LINEAR_PORTION + GRAIN_QUADRATIC_PORTION * clamp(amount, 0.0, 1.0));
    var ccd_freq = 0.0;
    var eff_scale = effective_amount * GRAIN_DENSITY_SCALE;
    if (active_is_compact_ccd_sensor()) {
        ccd_freq = max(min(CCD_SHOT_NOISE_FREQ_PER_MM, f_cutoff * CCD_SHOT_NOISE_NYQUIST_RATIO), 1.0);
        eff_scale = effective_amount * CCD_SHOT_NOISE_SIGMA_SCALE;
    }
    return PreviewGrainWorkgroupParams(
        amount,
        eff_scale,
        rho,
        base_scale,
        indep_scale,
        gauge_mm / max_dim,
        ccd_freq,
        seed_u32,
        lp_c,
        lp_m,
        lp_y,
    );
}

fn apply_film_grain_preview(
    color: vec3<f32>,
    coords: vec2<i32>,
    gp: PreviewGrainWorkgroupParams
) -> vec3<f32> {
    if (gp.amount <= 0.0) {
        return color;
    }
    if (gp.ccd_freq > 0.0) {
        let w_ccd = ccd_shot_noise_weight(get_luma(color));
        if (w_ccd <= 1e-6) {
            return color;
        }
        let u_ccd = (vec2<f32>(coords) + vec2<f32>(0.5)) * (gp.u_mm_scale * gp.ccd_freq);
        let g_luma = sample_smooth_gaussian_preview_u32(u_ccd, gp.seed_u32) * GRAIN_HERMITE_UNIT_VAR_COMP;
        var g_rgb = vec3<f32>(g_luma);
        if (gp.rho < GRAIN_MONO_CORR_THRESH) {
            let g_r = sample_smooth_gaussian_preview_u32(u_ccd, gp.seed_u32 ^ GRAIN_SALT_LAYER_C_U32) * GRAIN_HERMITE_UNIT_VAR_COMP;
            let g_g = sample_smooth_gaussian_preview_u32(u_ccd, gp.seed_u32 ^ GRAIN_SALT_LAYER_M_U32) * GRAIN_HERMITE_UNIT_VAR_COMP;
            let g_b = sample_smooth_gaussian_preview_u32(u_ccd, gp.seed_u32 ^ GRAIN_SALT_LAYER_Y_U32) * GRAIN_HERMITE_UNIT_VAR_COMP;
            g_rgb = vec3<f32>(gp.base_scale * g_luma) + (gp.indep_scale * CCD_SHOT_NOISE_CHROMA_RATIO) * vec3<f32>(g_r, g_g, g_b);
        }
        return clamp(color + g_rgb * (gp.effective_density_scale * w_ccd), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    let w_layers = per_layer_cmy_selwyn_weights_preview(color, gp.rho);
    if (max(max(w_layers.x, w_layers.y), w_layers.z) <= 1e-6) {
        return color;
    }
    let u_mm = (vec2<f32>(coords) + vec2<f32>(0.5)) * gp.u_mm_scale;
    let g_base = eval_grain_2octave_preview_u32(u_mm, gp.lp_c, gp.seed_u32);
    var g_rgb = vec3<f32>(g_base);
    if (gp.rho < GRAIN_MONO_CORR_THRESH) {
        let g_r = eval_grain_2octave_preview_u32(u_mm, gp.lp_c, gp.seed_u32 ^ GRAIN_SALT_LAYER_C_U32);
        let g_g = eval_grain_2octave_preview_u32(u_mm, gp.lp_m, gp.seed_u32 ^ GRAIN_SALT_LAYER_M_U32);
        let g_b = eval_grain_2octave_preview_u32(u_mm, gp.lp_y, gp.seed_u32 ^ GRAIN_SALT_LAYER_Y_U32);
        g_rgb = vec3<f32>(gp.base_scale * g_base) + gp.indep_scale * vec3<f32>(g_r, g_g, g_b);
    }

    let sigma_d = gp.effective_density_scale * w_layers;
    let drift = 0.5 * sigma_d * sigma_d;
    let delta_d = g_rgb * sigma_d + drift;
    let fog = vec3<f32>(GRAIN_TOE_FOG_BASE);
    let modulated = (color + fog) * exp2(delta_d * GRAIN_NEG_LOG2_E) - fog;
    return clamp(modulated, vec3<f32>(0.0), vec3<f32>(1.0));
}
