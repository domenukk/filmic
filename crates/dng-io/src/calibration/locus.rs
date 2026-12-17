//! Li et al. (2017) CIE `CAT16` chromatic adaptation, smooth CIE Planckian/Daylight locus
//! `Temperature`/`Tint` mapping, and `user_wb_cat16_rec2020_matrix` construction.

use super::{
    CAT16_M, CAT16_M_INV, CIE_D65_WHITE_XYZ, IDENTITY_MAT3, REC2020_TO_XYZ_D65, XYZ_D65_TO_REC2020,
    mat3_mul, mat3_vec3,
};

const CIE_LOCUS_MIN_KELVIN: f32 = 1_667.0;
const CIE_LOCUS_MAX_KELVIN: f32 = 25_000.0;
const USER_WB_NEUTRAL_KELVIN: f32 = 5_500.0;
const USER_WB_NEUTRAL_TINT: f32 = 0.0;
const CIE_UV_TINT_DIVISOR: f32 = 100.0;
const CIE_UV_TINT_FULL_SCALE_DUV: f32 = 0.05;
const USER_WB_TEMP_EPSILON_K: f32 = 0.5;
const USER_WB_TINT_EPSILON: f32 = 1.0e-4;
const LOCUS_BLEND_START_K: f32 = 4_000.0;
const LOCUS_BLEND_END_K: f32 = 5_000.0;
const LOCUS_TANGENT_DELTA_K: f32 = 25.0;

/// Li et al. (2017) CIE `CAT16` full (`D = 1`) adaptation matrix from `src_white_xyz` to `dst_white_xyz`.
#[must_use]
pub fn cat16_adaptation_xyz_matrix(
    src_white_xyz: [f32; 3],
    dst_white_xyz: [f32; 3],
) -> [[f32; 3]; 3] {
    let l_src = mat3_vec3(&CAT16_M, src_white_xyz);
    let l_dst = mat3_vec3(&CAT16_M, dst_white_xyz);
    let gains = std::array::from_fn::<f32, 3, _>(|i| {
        if l_src[i].abs() > 1.0e-6 {
            (l_dst[i] / l_src[i]).clamp(0.1, 10.0)
        } else {
            1.0
        }
    });
    let scaled: [[f32; 3]; 3] =
        std::array::from_fn(|r| std::array::from_fn(|c| gains[r] * CAT16_M[r][c]));
    mat3_mul(&CAT16_M_INV, &scaled)
}

fn planckian_xy(t_k: f32) -> [f32; 2] {
    let t = t_k.clamp(CIE_LOCUS_MIN_KELVIN, CIE_LOCUS_MAX_KELVIN);
    let inv = 1.0e3 / t;
    let inv2 = inv * inv;
    let inv3 = inv2 * inv;
    let x = if t <= 4_000.0 {
        -0.266_123_9 * inv3 - 0.234_358_9 * inv2 + 0.877_695_6 * inv + 0.179_91
    } else {
        -3.025_847 * inv3 + 2.107_037_9 * inv2 + 0.222_634_7 * inv + 0.240_39
    };
    let x2 = x * x;
    let x3 = x2 * x;
    let y = if t <= 2_222.0 {
        -1.106_381_4 * x3 - 1.348_110_2 * x2 + 2.185_558_3 * x - 0.202_196_83
    } else if t <= 4_000.0 {
        -0.954_947_6 * x3 - 1.374_185_9 * x2 + 2.091_37 * x - 0.167_488_67
    } else {
        3.081_758 * x3 - 5.873_387 * x2 + 3.751_129_9 * x - 0.370_014_83
    };
    [x, y]
}

fn daylight_xy(t_k: f32) -> [f32; 2] {
    let t = t_k.clamp(4_000.0, CIE_LOCUS_MAX_KELVIN);
    let inv = 1.0e3 / t;
    let inv2 = inv * inv;
    let inv3 = inv2 * inv;
    let x = if t <= 7_000.0 {
        -4.607_0 * inv3 + 2.967_8 * inv2 + 0.099_11 * inv + 0.244_063
    } else {
        -2.006_4 * inv3 + 1.901_8 * inv2 + 0.247_48 * inv + 0.237_040
    };
    [x, -3.000 * x * x + 2.870 * x - 0.275]
}

fn locus_xy_smooth(t_k: f32) -> [f32; 2] {
    let kelvin = t_k.clamp(CIE_LOCUS_MIN_KELVIN, CIE_LOCUS_MAX_KELVIN);
    if kelvin <= LOCUS_BLEND_START_K {
        planckian_xy(kelvin)
    } else if kelvin >= LOCUS_BLEND_END_K {
        daylight_xy(kelvin)
    } else {
        let frac = (kelvin - LOCUS_BLEND_START_K) / (LOCUS_BLEND_END_K - LOCUS_BLEND_START_K);
        let weight = frac * frac * (3.0 - 2.0 * frac);
        let planck = planckian_xy(kelvin);
        let daylight = daylight_xy(kelvin);
        [
            planck[0] + (daylight[0] - planck[0]) * weight,
            planck[1] + (daylight[1] - planck[1]) * weight,
        ]
    }
}

fn xy_to_cie1960_uv([x, y]: [f32; 2]) -> [f32; 2] {
    let denom = (-2.0 * x + 12.0 * y + 3.0).max(1.0e-5);
    [4.0 * x / denom, 6.0 * y / denom]
}

fn cie1960_uv_to_xy([u, v]: [f32; 2]) -> [f32; 2] {
    let denom = (2.0 * u - 8.0 * v + 4.0).max(1.0e-5);
    [
        (3.0 * u / denom).clamp(0.12, 0.70),
        (2.0 * v / denom).clamp(0.12, 0.65),
    ]
}

/// Evaluates CIE 1931 `(x, y)` chromaticity along the smooth CIE Planckian/Daylight locus at
/// `kelvin`, shifted perpendicular in CIE 1960 `(u, v)` space by `tint` (`[-100, +100]`).
#[must_use]
pub fn cie_illuminant_xy_from_temp_and_tint(kelvin: f32, tint: f32) -> [f32; 2] {
    let eff_k = if kelvin <= 1.0 || !kelvin.is_finite() {
        USER_WB_NEUTRAL_KELVIN
    } else {
        kelvin.clamp(CIE_LOCUS_MIN_KELVIN, CIE_LOCUS_MAX_KELVIN)
    };
    let uv0 = xy_to_cie1960_uv(locus_xy_smooth(eff_k));
    if !tint.is_finite() || tint.abs() <= USER_WB_TINT_EPSILON {
        return cie1960_uv_to_xy(uv0);
    }
    let uv_lo = xy_to_cie1960_uv(locus_xy_smooth(
        (eff_k - LOCUS_TANGENT_DELTA_K).max(CIE_LOCUS_MIN_KELVIN),
    ));
    let uv_hi = xy_to_cie1960_uv(locus_xy_smooth(
        (eff_k + LOCUS_TANGENT_DELTA_K).min(CIE_LOCUS_MAX_KELVIN),
    ));
    let du = uv_hi[0] - uv_lo[0];
    let dv = uv_hi[1] - uv_lo[1];
    let len = du.hypot(dv).max(1.0e-7);
    let (mut nu, mut nv) = (-dv / len, du / len);
    if nv < 0.0 {
        nu = -nu;
        nv = -nv;
    }
    let duv = (tint / CIE_UV_TINT_DIVISOR).clamp(-1.0, 1.0) * CIE_UV_TINT_FULL_SCALE_DUV;
    cie1960_uv_to_xy([uv0[0] + duv * nu, uv0[1] + duv * nv])
}

#[inline]
pub(super) fn xy_to_unit_y_xyz([x, y]: [f32; 2]) -> [f32; 3] {
    let safe_y = y.max(1.0e-4);
    [x / safe_y, 1.0, (1.0 - x - y).max(0.0) / safe_y]
}

/// Computes the `3×3` `Linear Rec.2020 (D65)` CIE `CAT16` chromatic adaptation matrix for creative
/// `(temperature, tint)` relative to neutral `(5500 K, 0.0)`.
#[must_use]
pub fn user_wb_cat16_rec2020_matrix(temperature: f32, tint: f32) -> [[f32; 3]; 3] {
    let eff_t = if temperature <= 1.0 || !temperature.is_finite() {
        USER_WB_NEUTRAL_KELVIN
    } else {
        temperature
    };
    let eff_tint = if tint.is_finite() {
        tint
    } else {
        USER_WB_NEUTRAL_TINT
    };
    if (eff_t - USER_WB_NEUTRAL_KELVIN).abs() <= USER_WB_TEMP_EPSILON_K
        && (eff_tint - USER_WB_NEUTRAL_TINT).abs() <= USER_WB_TINT_EPSILON
    {
        return IDENTITY_MAT3;
    }
    let xyz_ref = xy_to_unit_y_xyz(cie_illuminant_xy_from_temp_and_tint(
        USER_WB_NEUTRAL_KELVIN,
        USER_WB_NEUTRAL_TINT,
    ));
    let xyz_user = xy_to_unit_y_xyz(cie_illuminant_xy_from_temp_and_tint(eff_t, eff_tint));
    let l_ref = mat3_vec3(&CAT16_M, xyz_ref);
    let l_user = mat3_vec3(&CAT16_M, xyz_user);
    let l_d65 = mat3_vec3(&CAT16_M, CIE_D65_WHITE_XYZ);
    let l_src = std::array::from_fn::<f32, 3, _>(|i| l_d65[i] * (l_user[i] / l_ref[i].max(1.0e-6)));
    let adapt = cat16_adaptation_xyz_matrix(mat3_vec3(&CAT16_M_INV, l_src), CIE_D65_WHITE_XYZ);
    mat3_mul(&mat3_mul(&XYZ_D65_TO_REC2020, &adapt), &REC2020_TO_XYZ_D65)
}

/// Fuses [`user_wb_cat16_rec2020_matrix`] into the upper-left `3×3` block of a row-major `4×4` matrix.
#[must_use]
pub fn fuse_user_wb_cat16_into_color_matrix_4x4(
    base_cm: [f32; 16],
    temperature: f32,
    tint: f32,
) -> [f32; 16] {
    let wb = user_wb_cat16_rec2020_matrix(temperature, tint);
    if wb == IDENTITY_MAT3 {
        return base_cm;
    }
    let m = mat3_mul(
        &[
            [base_cm[0], base_cm[1], base_cm[2]],
            [base_cm[4], base_cm[5], base_cm[6]],
            [base_cm[8], base_cm[9], base_cm[10]],
        ],
        &wb,
    );
    [
        m[0][0],
        m[0][1],
        m[0][2],
        base_cm[3],
        m[1][0],
        m[1][1],
        m[1][2],
        base_cm[7],
        m[2][0],
        m[2][1],
        m[2][2],
        base_cm[11],
        base_cm[12],
        base_cm[13],
        base_cm[14],
        base_cm[15],
    ]
}
