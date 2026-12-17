/*! ---
name: locus_guard
description: "Overflow-safe, NaN-free C^1 constant-luminance out-of-spectral-locus guard for Linear Rec.2020 (D65) camera matrix outputs"
--- */

const REC2020_LUMA_WEIGHTS: vec3<f32> = vec3<f32>(0.2627002, 0.6779981, 0.0593017);
const LOCUS_NEG_ONSET_RATIO: f32 = 0.03;
const LOCUS_MAX_NEG_RATIO: f32 = 0.04;
const LOCUS_ENERGY_EPS: f32 = 1.0e-6;
const LOCUS_F32_EXP_INF_MASK: u32 = 0x7F800000u;
// Exact power-of-two downscale (`2^-4 = 0.0625`) keeps every intermediate coordinate and
// denominator `<= 4.26e37` for all finite `f32` inputs up to `±f32::MAX`, preventing GPU
// reciprocal subnormal flush-to-zero (`1 / x >= 2.35e-38 > 2 * f32::MIN_POSITIVE`).
const LOCUS_WORK_SCALE: f32 = 0.0625;
const LOCUS_INV_WORK_SCALE: f32 = 16.0;
const LOCUS_SCALED_ENERGY_EPS: f32 = LOCUS_WORK_SCALE * LOCUS_ENERGY_EPS;
const LOCUS_GUARD_RATIO_THRESHOLD: f32 = 1.0;

fn locus_is_finite_f32(v: f32) -> bool {
    return (bitcast<u32>(v) & LOCUS_F32_EXP_INF_MASK) != LOCUS_F32_EXP_INF_MASK;
}

fn guard_out_of_locus_rec2020(rgb: vec3<f32>) -> vec3<f32> {
    if (!locus_is_finite_f32(rgb.r) || !locus_is_finite_f32(rgb.g) || !locus_is_finite_f32(rgb.b)) {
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
