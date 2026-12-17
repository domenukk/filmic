//! Academy S-2016-001 `ACEScct`, S-2014-003 `ACEScc`, `Apple Log`, IEC 61966-2-1 `sRGB`, and
//! `sRGB` / `Rec.2020` / `CIE XYZ D50` / `ACES AP1` color transforms for 3D LUT spaces.

/// Linear AP1 cut point (`2^-7 = 0.0078125`) where the `ACEScct` toe joins the logarithmic curve.
pub const ACESCCT_CUT_LINEAR: f32 = 0.007_812_5;
/// Encoded `ACEScct` value at [`ACESCCT_CUT_LINEAR`] (`(log2(2^-7) + 9.72) / 17.52`).
pub const ACESCCT_CUT_LOG: f32 = 0.155_251_14;
/// Linear toe slope `A` in `ACEScct(x) = A * x + B` for `x <= ACESCCT_CUT_LINEAR`.
pub const ACESCCT_A: f32 = 10.540_237;
/// Linear toe offset `B` in `ACEScct(x) = A * x + B` for `x <= ACESCCT_CUT_LINEAR`.
pub const ACESCCT_B: f32 = 0.072_905_53;
/// Additive `log2` exposure shift (`9.72`) in Academy S-2016-001 `ACEScct`.
pub const ACESCCT_SLOPE: f32 = 9.72;
/// Total `log2` stop divisor (`17.52`) in Academy S-2016-001 `ACEScct`.
pub const ACESCCT_OFFSET: f32 = 17.52;
/// Upper linear clamp (`65504.0`, IEEE 754 `f16::MAX`) specified by Academy S-2016-001.
pub const ACESCCT_TOE_MAX: f32 = 65_504.0;
/// Upper encoded `ACEScct` value `(log2(65504.0) + 9.72) / 17.52`.
pub const ACESCCT_MAX_LOG: f32 = 1.467_996_5;
/// Upper encoded `ACEScc` value (matches [`ACESCCT_MAX_LOG`]).
pub const ACESCC_MAX_LOG: f32 = ACESCCT_MAX_LOG;

/// Linear AP1 cut point (`2^-15`) where the `ACEScc` toe transitions to pure logarithmic encoding.
pub const ACESCC_CUT_LINEAR: f32 = 0.000_030_517_578;
/// Encoded `ACEScc` value at [`ACESCC_CUT_LINEAR`] (`(-15 + 9.72) / 17.52`).
pub const ACESCC_CUT_LOG: f32 = -0.301_369_87;
/// Encoded `ACEScc` value at `x <= 0` (`(-16 + 9.72) / 17.52`).
pub const ACESCC_MIN_LOG: f32 = -0.358_447_5;
/// Additive linear floor (`2^-16`) in the `ACEScc` toe segment.
pub const ACESCC_MIN_LINEAR: f32 = 0.000_015_258_789;
/// Forward scale factor (`0.5`) applied to linear AP1 in the `ACEScc` toe.
pub const ACESCC_TOE_SCALE: f32 = 0.5;
/// Inverse scale factor (`2.0`) applied when decoding the `ACEScc` toe.
pub const ACESCC_TOE_INV_SCALE: f32 = 2.0;

/// Row-major `3×3` matrix from linear `sRGB / Rec.709 (D65)` to `CIE XYZ (D50)` (Bradford).
pub const SRGB_LINEAR_TO_XYZ_D50_MATRIX: [f32; 9] = [
    0.436_074_7,
    0.385_064_9,
    0.143_080_4,
    0.222_504_5,
    0.716_878_6,
    0.060_616_9,
    0.013_932_2,
    0.097_104_5,
    0.714_173_3,
];

/// Row-major `3×3` matrix from `CIE XYZ (D50)` to `ACES AP1 (D60)`.
pub const XYZ_D50_TO_AP1_MATRIX: [f32; 9] = [
    1.592_453_2,
    -0.351_571_9,
    -0.222_856_4,
    -0.675_953_6,
    1.639_289_4,
    0.015_121_5,
    0.019_941_9,
    -0.022_561_6,
    1.215_851_9,
];

/// Row-major `3×3` matrix from linear `sRGB / Rec.709 (D65)` to `ACES AP1 (D60)`.
pub const SRGB_LINEAR_TO_AP1_MATRIX: [f32; 9] = [
    0.613_097_4,
    0.339_523_1,
    0.047_379_5,
    0.070_193_7,
    0.916_353_9,
    0.013_452_4,
    0.020_615_6,
    0.109_569_8,
    0.869_814_6,
];

/// Row-major `3×3` matrix from `ACES AP1 (D60)` to linear `sRGB / Rec.709 (D65)`.
pub const AP1_TO_SRGB_LINEAR_MATRIX: [f32; 9] = [
    1.705_051,
    -0.621_792_1,
    -0.083_258_9,
    -0.130_256_4,
    1.140_804_8,
    -0.010_548_4,
    -0.024_003_3,
    -0.128_969,
    1.152_972_3,
];

const SRGB_TO_REC2020: [f32; 9] = [
    0.627_403_9,
    0.329_283_04,
    0.043_313_07,
    0.069_097_29,
    0.919_540_4,
    0.011_362_32,
    0.016_391_44,
    0.088_013_31,
    0.895_595_25,
];

const REC2020_TO_SRGB: [f32; 9] = [
    1.660_491,
    -0.587_641_1,
    -0.072_849_86,
    -0.124_550_47,
    1.132_899_9,
    -0.008_349_42,
    -0.018_150_76,
    -0.100_578_9,
    1.118_729_7,
];

const APPLE_LOG_R0: f32 = -0.056_410_88;
const APPLE_LOG_C: f32 = 47.287_112;
const APPLE_LOG_BETA: f32 = 0.009_640_52;
const APPLE_LOG_GAMMA: f32 = 0.085_504_79;
const APPLE_LOG_DELTA: f32 = 0.693_369_45;
const APPLE_LOG_CUT_LOG: f32 = 0.208_528_4;
const APPLE_LOG_CUT_LINEAR: f32 = 0.009_995_71;

const SRGB_LINEAR_CUT: f32 = 0.003_130_8;
const SRGB_LINEAR_SLOPE: f32 = 12.92;
const SRGB_GAMMA_SCALE: f32 = 1.055;
const SRGB_GAMMA_OFFSET: f32 = 0.055;
const SRGB_INV_GAMMA: f32 = 1.0 / 2.4;
const SRGB_EOTF_CUT: f32 = 0.040_45;
const SRGB_EOTF_GAMMA: f32 = 2.4;

#[inline]
const fn mul_mat3_vec3(m: &[f32; 9], v: [f32; 3]) -> [f32; 3] {
    [
        m[0] * v[0] + m[1] * v[1] + m[2] * v[2],
        m[3] * v[0] + m[4] * v[1] + m[5] * v[2],
        m[6] * v[0] + m[7] * v[1] + m[8] * v[2],
    ]
}

/// Encodes one linear `[0.0, 1.0]` channel with the IEC 61966-2-1 piecewise `sRGB` OETF.
#[inline]
#[must_use]
pub fn iec_61966_2_1_oetf(linear: f32) -> f32 {
    if !linear.is_finite() {
        return 0.0;
    }
    let c = linear.clamp(0.0, 1.0);
    if c <= SRGB_LINEAR_CUT {
        (c * SRGB_LINEAR_SLOPE).clamp(0.0, 1.0)
    } else {
        (SRGB_GAMMA_SCALE * c.powf(SRGB_INV_GAMMA) - SRGB_GAMMA_OFFSET).clamp(0.0, 1.0)
    }
}

/// Decodes one IEC 61966-2-1 nonlinear `[0.0, 1.0]` channel to linear light.
#[inline]
#[must_use]
pub fn iec_61966_2_1_eotf(encoded: f32) -> f32 {
    if !encoded.is_finite() {
        return 0.0;
    }
    let c = encoded.clamp(0.0, 1.0);
    if c <= SRGB_EOTF_CUT {
        c / SRGB_LINEAR_SLOPE
    } else {
        ((c + SRGB_GAMMA_OFFSET) / SRGB_GAMMA_SCALE).powf(SRGB_EOTF_GAMMA)
    }
}

/// Maps unbounded scene-linear `sRGB` into `[0.0, 1.0]` display `sRGB` via `x / (1 + x)` + OETF.
#[inline]
#[must_use]
pub fn scene_linear_to_display_srgb(linear: f32) -> f32 {
    if !linear.is_finite() {
        return 0.0;
    }
    let clamped = linear.max(0.0);
    iec_61966_2_1_oetf(clamped / (1.0 + clamped))
}

/// Converts linear `sRGB (D65)` into linear `ITU-R BT.2020 (D65)`.
#[inline]
#[must_use]
pub const fn linear_srgb_to_rec2020(srgb: [f32; 3]) -> [f32; 3] {
    mul_mat3_vec3(&SRGB_TO_REC2020, srgb)
}

/// Converts linear `ITU-R BT.2020 (D65)` into linear `sRGB (D65)`.
#[inline]
#[must_use]
pub const fn linear_rec2020_to_srgb(rec2020: [f32; 3]) -> [f32; 3] {
    mul_mat3_vec3(&REC2020_TO_SRGB, rec2020)
}

/// Converts white-balanced linear camera RGB into linear `ACES AP1` using a row-major `ForwardMatrix`.
#[inline]
#[must_use]
pub const fn camera_to_ap1(camera_rgb: [f32; 3], forward_matrix_xyz_d50: &[f32; 9]) -> [f32; 3] {
    let xyz_d50 = mul_mat3_vec3(forward_matrix_xyz_d50, camera_rgb);
    mul_mat3_vec3(&XYZ_D50_TO_AP1_MATRIX, xyz_d50)
}

/// Converts linear `sRGB / Rec.709 (D65)` into linear `ACES AP1 (D60)`.
#[inline]
#[must_use]
pub const fn srgb_linear_to_ap1(srgb_linear: [f32; 3]) -> [f32; 3] {
    mul_mat3_vec3(&SRGB_LINEAR_TO_AP1_MATRIX, srgb_linear)
}

/// Converts linear `ACES AP1 (D60)` into linear `sRGB / Rec.709 (D65)`.
#[inline]
#[must_use]
pub const fn ap1_to_srgb_linear(ap1_rgb: [f32; 3]) -> [f32; 3] {
    mul_mat3_vec3(&AP1_TO_SRGB_LINEAR_MATRIX, ap1_rgb)
}

/// Encodes one linear `ACES AP1` channel into Academy S-2016-001 `ACEScct`.
#[must_use]
pub fn aces_cct_encode(linear_ap1: f32) -> f32 {
    if !linear_ap1.is_finite() {
        return if linear_ap1.is_sign_positive() && linear_ap1.is_infinite() {
            ACESCCT_MAX_LOG
        } else {
            ACESCCT_B
        };
    }
    if linear_ap1 <= ACESCCT_CUT_LINEAR {
        ACESCCT_A * linear_ap1 + ACESCCT_B
    } else {
        (linear_ap1.min(ACESCCT_TOE_MAX).log2() + ACESCCT_SLOPE) / ACESCCT_OFFSET
    }
}

/// Decodes one Academy S-2016-001 `ACEScct` value back to linear `ACES AP1`.
#[must_use]
pub fn aces_cct_decode(cct: f32) -> f32 {
    if !cct.is_finite() {
        return 0.0;
    }
    if cct <= ACESCCT_CUT_LOG {
        (cct - ACESCCT_B) / ACESCCT_A
    } else if cct < ACESCCT_MAX_LOG {
        2.0_f32.powf(cct * ACESCCT_OFFSET - ACESCCT_SLOPE)
    } else {
        ACESCCT_TOE_MAX
    }
}

/// Encodes a linear `ACES AP1` RGB triple into `ACEScct`.
#[must_use]
pub fn aces_cct_encode_rgb(rgb_ap1: [f32; 3]) -> [f32; 3] {
    rgb_ap1.map(aces_cct_encode)
}

/// Decodes an `ACEScct` RGB triple back to linear `ACES AP1`.
#[must_use]
pub fn aces_cct_decode_rgb(cct_rgb: [f32; 3]) -> [f32; 3] {
    cct_rgb.map(aces_cct_decode)
}

/// Encodes one linear `ACES AP1` channel into Academy S-2014-003 `ACEScc`.
#[must_use]
pub fn aces_cc_encode(linear_ap1: f32) -> f32 {
    if !linear_ap1.is_finite() {
        return if linear_ap1.is_sign_positive() && linear_ap1.is_infinite() {
            ACESCC_MAX_LOG
        } else {
            ACESCC_MIN_LOG
        };
    }
    if linear_ap1 <= 0.0 {
        ACESCC_MIN_LOG
    } else if linear_ap1 < ACESCC_CUT_LINEAR {
        ((ACESCC_MIN_LINEAR + linear_ap1 * ACESCC_TOE_SCALE).log2() + ACESCCT_SLOPE)
            / ACESCCT_OFFSET
    } else {
        (linear_ap1.min(ACESCCT_TOE_MAX).log2() + ACESCCT_SLOPE) / ACESCCT_OFFSET
    }
}

/// Decodes one Academy S-2014-003 `ACEScc` value back to linear `ACES AP1`.
#[must_use]
pub fn aces_cc_decode(cc: f32) -> f32 {
    if !cc.is_finite() {
        return 0.0;
    }
    if cc <= ACESCC_MIN_LOG {
        0.0
    } else if cc < ACESCC_CUT_LOG {
        (2.0_f32.powf(cc * ACESCCT_OFFSET - ACESCCT_SLOPE) - ACESCC_MIN_LINEAR)
            * ACESCC_TOE_INV_SCALE
    } else if cc < ACESCC_MAX_LOG {
        2.0_f32.powf(cc * ACESCCT_OFFSET - ACESCCT_SLOPE)
    } else {
        ACESCCT_TOE_MAX
    }
}

/// Encodes a linear `ACES AP1` RGB triple into `ACEScc`.
#[must_use]
pub fn aces_cc_encode_rgb(rgb_ap1: [f32; 3]) -> [f32; 3] {
    rgb_ap1.map(aces_cc_encode)
}

/// Decodes an `ACEScc` RGB triple back to linear `ACES AP1`.
#[must_use]
pub fn aces_cc_decode_rgb(cc_rgb: [f32; 3]) -> [f32; 3] {
    cc_rgb.map(aces_cc_decode)
}

/// Encodes one linear `ITU-R BT.2020 (D65)` channel into `Apple Log` `[0.0, 1.0]`.
#[inline]
#[must_use]
pub fn apple_log_encode(r_bt2020: f32) -> f32 {
    if !r_bt2020.is_finite() || r_bt2020 <= APPLE_LOG_R0 {
        return 0.0;
    }
    if r_bt2020 < APPLE_LOG_CUT_LINEAR {
        let diff = r_bt2020 - APPLE_LOG_R0;
        (APPLE_LOG_C * diff * diff).clamp(0.0, 1.0)
    } else {
        (APPLE_LOG_GAMMA * (r_bt2020 + APPLE_LOG_BETA).log2() + APPLE_LOG_DELTA).clamp(0.0, 1.0)
    }
}

/// Decodes one `Apple Log` `[0.0, 1.0]` channel back to linear `ITU-R BT.2020 (D65)`.
#[inline]
#[must_use]
pub fn apple_log_decode(log_val: f32) -> f32 {
    if !log_val.is_finite() {
        return 0.0;
    }
    let p = log_val.clamp(0.0, 1.0);
    if p <= APPLE_LOG_CUT_LOG {
        ((p / APPLE_LOG_C).sqrt() + APPLE_LOG_R0).max(0.0)
    } else {
        (2.0_f32.powf((p - APPLE_LOG_DELTA) / APPLE_LOG_GAMMA) - APPLE_LOG_BETA).max(0.0)
    }
}
