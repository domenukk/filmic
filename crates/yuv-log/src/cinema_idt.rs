//! Clean-room cinema camera log Input Device Transforms (IDTs) — ARRI `LogC4` (`ARRI Wide Gamut 4`),
//! RED `Log3G10` (`REDWideGamutRGB`), `DaVinci` Intermediate (`DaVinci Wide Gamut`), and `FilmLight`
//! `T-Log` (`E-Gamut`) — plus cancellation-safe ITU-R BT.2100 PQ (SMPTE ST-2084) OETF/EOTF,
//! `PQ10` 10-bit code value helpers, and `wide::f32x8` SIMD kernels.

use std::f32::consts::{LN_10, LOG2_E, LOG10_E};

use serde::{Deserialize, Serialize};
use wide::f32x8;

use crate::log_curves::{
    AP1_TO_REC2020_MATRIX, CinemaLogCurve, MAX_10BIT_CODE_VALUE, REC2020_TO_AP1_MATRIX,
};

// ── ARRI LogC4 (ARRI LogC4 Specification Rev. 2022-09, ALEXA 35) ────────────────────────────────
const ARRI_LOGC4_A: f32 = 262_128.0 / 117.45;
const ARRI_LOGC4_B: f32 = 928.0 / 1_023.0;
const ARRI_LOGC4_C: f32 = 95.0 / 1_023.0;
const ARRI_LOGC4_S: f32 = 0.113_597_21;
const ARRI_LOGC4_T: f32 = -0.018_056_996;
const ARRI_LOGC4_LIN_OFFSET: f32 = 64.0;
const ARRI_LOGC4_LOG2_OFFSET: f32 = 6.0;
const ARRI_LOGC4_STOPS: f32 = 14.0;
const ARRI_LOGC4_INV_STOPS: f32 = 1.0 / ARRI_LOGC4_STOPS;
const ARRI_LOGC4_INV_A: f32 = 1.0 / ARRI_LOGC4_A;
const ARRI_LOGC4_INV_B: f32 = 1.0 / ARRI_LOGC4_B;
const ARRI_LOGC4_INV_S: f32 = 1.0 / ARRI_LOGC4_S;
const ARRI_LOGC4_MAX_EXP: f32 = 40.0;

// ── RED Log3G10 (RED IPP2 v2 Specification) ─────────────────────────────────────────────────────
const RED_LOG3G10_A: f32 = 0.224_282;
const RED_LOG3G10_B: f32 = 155.975_33;
const RED_LOG3G10_C: f32 = 0.01;
const RED_LOG3G10_G: f32 = 15.192_7;
const RED_LOG3G10_INV_A: f32 = 1.0 / RED_LOG3G10_A;
const RED_LOG3G10_INV_B: f32 = 1.0 / RED_LOG3G10_B;
const RED_LOG3G10_INV_G: f32 = 1.0 / RED_LOG3G10_G;
const RED_LOG3G10_MAX_LOG_EXP: f32 = 12.0;

// ── DaVinci Intermediate (Blackmagic Design Whitepaper, Nov 2020) ───────────────────────────────
const DAVINCI_INT_A: f32 = 0.007_5;
const DAVINCI_INT_B: f32 = 7.0;
const DAVINCI_INT_C: f32 = 0.073_292_48;
const DAVINCI_INT_M: f32 = 10.444_269;
const DAVINCI_INT_LIN_CUT: f32 = 0.002_624_09;
const DAVINCI_INT_LOG_CUT: f32 = 0.027_406_68;
const DAVINCI_INT_INV_C: f32 = 1.0 / DAVINCI_INT_C;
const DAVINCI_INT_INV_M: f32 = 1.0 / DAVINCI_INT_M;
const DAVINCI_INT_MAX_EXP: f32 = 40.0;

// ── FilmLight T-Log (Baselight / E-Gamut Specification, w = 128, g = 16, o = 0.075) ─────────────
const FILMLIGHT_TLOG_O: f32 = 0.075;
const FILMLIGHT_TLOG_A: f32 = 0.552_012_7;
const FILMLIGHT_TLOG_B: f32 = 0.092_329_03;
const FILMLIGHT_TLOG_C: f32 = 0.005_704_824_5;
const FILMLIGHT_TLOG_G: f32 = 16.184_376;
const FILMLIGHT_TLOG_INV_B: f32 = 1.0 / FILMLIGHT_TLOG_B;
const FILMLIGHT_TLOG_INV_G: f32 = 1.0 / FILMLIGHT_TLOG_G;
const FILMLIGHT_TLOG_MAX_EXP: f32 = 30.0;

// ── ITU-R BT.2100 PQ (SMPTE ST-2084) Exact Dyadic Constants ─────────────────────────────────────
/// ITU-R BT.2100 PQ absolute reference peak luminance (`10,000.0 cd/m²` = `1.0` normalized).
pub const PQ_REFERENCE_PEAK_NITS: f32 = 10_000.0;
/// ITU-R BT.2408 / ISO 22028-5 HDR reference diffuse white luminance (`203.0 cd/m²`).
pub const PQ_DIFFUSE_WHITE_NITS: f32 = 203.0;
/// SMPTE ST-2084 exponent `m1 = 2610 / 16384`.
pub const PQ_M1: f32 = 2_610.0 / 16_384.0;
/// SMPTE ST-2084 exponent `m2 = 2523 / 32`.
pub const PQ_M2: f32 = 2_523.0 / 32.0;
/// SMPTE ST-2084 constant `c1 = 3424 / 4096`.
pub const PQ_C1: f32 = 3_424.0 / 4_096.0;
/// SMPTE ST-2084 constant `c2 = 2413 / 128`.
pub const PQ_C2: f32 = 2_413.0 / 128.0;
/// SMPTE ST-2084 constant `c3 = 2392 / 128`.
pub const PQ_C3: f32 = 2_392.0 / 128.0;
const PQ_INV_M1: f32 = 16_384.0 / 2_610.0;
const PQ_INV_M2: f32 = 32.0 / 2_523.0;
/// Exact dyadic `1 - c1 = c2 - c3 = 21 / 128 = 0.1640625` used for cancellation-free PQ math.
const PQ_ONE_MINUS_C1: f32 = 1.0 - PQ_C1;
const PQ_INV_PEAK_NITS: f32 = 1.0 / PQ_REFERENCE_PEAK_NITS;

/// Narrow/limited studio 10-bit PQ black level (`64` per ITU-R BT.2100 Table 9).
pub const PQ10_LIMITED_BLACK: u16 = 64;
/// Narrow/limited studio 10-bit PQ peak level (`940` per ITU-R BT.2100 Table 9).
pub const PQ10_LIMITED_PEAK: u16 = 940;
const PQ10_LIMITED_SPAN_F32: f32 = 876.0;
const PQ10_FULL_MAX_F32: f32 = 1_023.0;
const SIMD_LANES: usize = 8;

/// Row-major `3×3` matrix from linear `ARRI Wide Gamut 4 (D65)` to `Linear Rec.2020 (D65)`.
pub const ARRI_WIDE_GAMUT_4_TO_REC2020_MATRIX: [[f32; 3]; 3] = [
    [1.119_469, -0.055_195_6, -0.064_273_4],
    [-0.058_484_5, 1.176_734_9, -0.118_250_5],
    [0.001_547_4, -0.031_135_3, 1.029_587_9],
];

/// Row-major `3×3` matrix from `Linear Rec.2020 (D65)` to linear `ARRI Wide Gamut 4 (D65)`.
pub const REC2020_TO_ARRI_WIDE_GAMUT_4_MATRIX: [[f32; 3]; 3] = [
    [0.895_475, 0.043_614_6, 0.060_910_5],
    [0.044_505_7, 0.854_567_1, 0.100_927_3],
    [0.0, 0.025_777, 0.974_223],
];

/// Row-major `3×3` matrix from linear `REDWideGamutRGB (D65)` to `Linear Rec.2020 (D65)`.
pub const RED_WIDE_GAMUT_RGB_TO_REC2020_MATRIX: [[f32; 3]; 3] = [
    [1.180_430_9, -0.094_039_6, -0.086_391_3],
    [-0.028_017_3, 1.311_442, -0.283_424_7],
    [-0.074_359_5, -0.362_077_6, 1.436_437_1],
];

/// Row-major `3×3` matrix from `Linear Rec.2020 (D65)` to linear `REDWideGamutRGB (D65)`.
pub const REC2020_TO_RED_WIDE_GAMUT_RGB_MATRIX: [[f32; 3]; 3] = [
    [0.853_263_1, 0.079_694_7, 0.067_042_2],
    [0.029_375_1, 0.809_195_1, 0.161_429_7],
    [0.051_575, 0.208_096_5, 0.740_328_5],
];

/// Row-major `3×3` matrix from linear `DaVinci Wide Gamut (D65)` to `Linear Rec.2020 (D65)`.
pub const DAVINCI_WIDE_GAMUT_TO_REC2020_MATRIX: [[f32; 3]; 3] = [
    [1.130_302_2, -0.020_392_9, -0.109_909_3],
    [-0.025_547_1, 1.310_849_3, -0.285_302_3],
    [-0.092_598_6, -0.164_653, 1.257_251_6],
];

/// Row-major `3×3` matrix from `Linear Rec.2020 (D65)` to linear `DaVinci Wide Gamut (D65)`.
pub const REC2020_TO_DAVINCI_WIDE_GAMUT_MATRIX: [[f32; 3]; 3] = [
    [0.892_112_1, 0.024_369_2, 0.083_518_7],
    [0.032_616_6, 0.786_137_5, 0.181_245_9],
    [0.069_977_1, 0.104_749_5, 0.825_273_5],
];

/// Row-major `3×3` matrix from linear `FilmLight E-Gamut (D65)` to `Linear Rec.2020 (D65)`.
pub const FILMLIGHT_E_GAMUT_TO_REC2020_MATRIX: [[f32; 3]; 3] = [
    [1.137_580_8, 0.008_350_4, -0.145_931_2],
    [-0.019_087_5, 1.215_335_2, -0.196_247_8],
    [-0.097_311_1, -0.100_873_2, 1.198_184_4],
];

/// Row-major `3×3` matrix from `Linear Rec.2020 (D65)` to linear `FilmLight E-Gamut (D65)`.
pub const REC2020_TO_FILMLIGHT_E_GAMUT_MATRIX: [[f32; 3]; 3] = [
    [0.888_404_1, 0.002_916_3, 0.108_679_6],
    [0.025_956_6, 0.834_243_4, 0.139_800_1],
    [0.074_337_4, 0.070_470_5, 0.855_192_1],
];

/// Row-major `3×3` matrix from linear `Sony S-Gamut3.Cine (D65)` to `Linear Rec.2020 (D65)`.
pub const SONY_SGAMUT3_CINE_TO_REC2020_MATRIX: [[f32; 3]; 3] = [
    [0.960_046_3, 0.119_533, -0.079_579_3],
    [-0.052_239_5, 1.264_305_7, -0.212_066_3],
    [-0.028_840_5, -0.059_521_0, 1.088_361_5],
];

/// Row-major `3×3` matrix from `Linear Rec.2020 (D65)` to linear `Sony S-Gamut3.Cine (D65)`.
pub const REC2020_TO_SONY_SGAMUT3_CINE_MATRIX: [[f32; 3]; 3] = [
    [1.038_144_1, -0.095_452_7, 0.057_308_6],
    [0.047_948_9, 0.793_861_8, 0.158_189_2],
    [0.030_132_1, 0.040_885_8, 0.928_982_2],
];

/// Row-major `3×3` matrix from linear `Panasonic V-Gamut (D65)` to `Linear Rec.2020 (D65)`.
pub const PANASONIC_VGAMUT_TO_REC2020_MATRIX: [[f32; 3]; 3] = [
    [1.076_353_1, -0.013_144_8, -0.063_208_4],
    [-0.031_861_8, 1.151_052_7, -0.119_190_8],
    [-0.007_932_0, -0.034_803_1, 1.042_735_2],
];

/// Row-major `3×3` matrix from `Linear Rec.2020 (D65)` to linear `Panasonic V-Gamut (D65)`.
pub const REC2020_TO_PANASONIC_VGAMUT_MATRIX: [[f32; 3]; 3] = [
    [0.929_855, 0.012_365_8, 0.057_779_3],
    [0.026_563_2, 0.872_136_2, 0.101_300_6],
    [0.007_959_9, 0.029_203_2, 0.962_836_9],
];

/// Row-major `3×3` matrix from linear `ARRI Wide Gamut 3 (D65)` to `Linear Rec.2020 (D65)`.
pub const ARRI_WIDE_GAMUT_3_TO_REC2020_MATRIX: [[f32; 3]; 3] = [
    [0.990_688_1, 0.092_539_7, -0.083_227_8],
    [0.046_632_2, 1.187_527, -0.234_159_1],
    [0.001_403_6, -0.094_602_0, 1.093_198_4],
];

/// Row-major `3×3` matrix from `Linear Rec.2020 (D65)` to linear `ARRI Wide Gamut 3 (D65)`.
pub const REC2020_TO_ARRI_WIDE_GAMUT_3_MATRIX: [[f32; 3]; 3] = [
    [1.012_798, -0.074_044_6, 0.061_246_6],
    [-0.040_722_2, 0.859_681_8, 0.181_040_4],
    [-0.004_824_3, 0.074_489_3, 0.930_335_1],
];

/// Row-major `3×3` matrix from linear `Display P3 (D65)` to `Linear Rec.2020 (D65)`.
pub const DISPLAY_P3_TO_REC2020_MATRIX: [[f32; 3]; 3] = [
    [0.753_833, 0.198_597_4, 0.047_569_6],
    [0.045_743_8, 0.941_777_2, 0.012_478_9],
    [-0.001_210_3, 0.017_601_7, 0.983_608_6],
];

/// Row-major `3×3` matrix from `Linear Rec.2020 (D65)` to linear `Display P3 (D65)`.
pub const REC2020_TO_DISPLAY_P3_MATRIX: [[f32; 3]; 3] = [
    [1.343_578_3, -0.282_179_7, -0.061_398_6],
    [-0.065_297_5, 1.075_787_9, -0.010_490_5],
    [0.002_821_8, -0.019_598_5, 1.016_776_7],
];

/// Row-major `3×3` matrix from linear `sRGB / BT.709 (D65)` to `Linear Rec.2020 (D65)`.
pub const SRGB_TO_REC2020_MATRIX: [[f32; 3]; 3] = [
    [0.627_403_9, 0.329_283_04, 0.043_313_07],
    [0.069_097_29, 0.919_540_4, 0.011_362_32],
    [0.016_391_44, 0.088_013_31, 0.895_595_25],
];

/// Row-major `3×3` matrix from `Linear Rec.2020 (D65)` to linear `sRGB / BT.709 (D65)`.
pub const REC2020_TO_SRGB_MATRIX: [[f32; 3]; 3] = [
    [1.660_491, -0.587_641_1, -0.072_849_86],
    [-0.124_550_47, 1.132_899_9, -0.008_349_42],
    [-0.018_150_76, -0.100_578_9, 1.118_729_7],
];

const IDENTITY_MATRIX: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// Cinema and mastering wide-gamut primary sets with exact `3×3` transforms to/from
/// `Linear Rec.2020 (D65)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CinemaColorGamut {
    /// ITU-R BT.2020 / BT.2100 (`D65`, identity; also Fujifilm standard `F-Gamut`).
    Rec2020,
    /// Sony `S-Gamut3.Cine` (`D65`, paired with `S-Log3`).
    SonySGamut3Cine,
    /// Panasonic `V-Gamut` (`D65`, paired with `V-Log`).
    PanasonicVGamut,
    /// ARRI Wide Gamut 3 (`D65`, ALEXA Classic / Mini / `LogC3`).
    ArriWideGamut3,
    /// ARRI Wide Gamut 4 (`D65`, ALEXA 35 / REVEAL / `LogC4`).
    ArriWideGamut4,
    /// `REDWideGamutRGB` (`D65`, IPP2).
    RedWideGamutRgb,
    /// Blackmagic `DaVinci` Wide Gamut (`D65`).
    DaVinciWideGamut,
    /// `FilmLight` `E-Gamut` (`D65`, Baselight / T-CAM).
    FilmLightEGamut,
    /// Academy `ACEScg` / `ACEScct` `AP1` (`D60`, Bradford-adapted to `D65`).
    AcesAp1,
    /// Apple / SMPTE EG 432-1 `Display P3` (`D65`).
    DisplayP3,
    /// IEC 61966-2-1 `sRGB` / ITU-R BT.709 (`D65`).
    Srgb,
}

impl CinemaColorGamut {
    /// Returns the row-major `3×3` matrix mapping linear RGB in this gamut to `Linear Rec.2020 (D65)`.
    #[must_use]
    pub const fn to_linear_rec2020_matrix(self) -> &'static [[f32; 3]; 3] {
        match self {
            Self::Rec2020 => &IDENTITY_MATRIX,
            Self::SonySGamut3Cine => &SONY_SGAMUT3_CINE_TO_REC2020_MATRIX,
            Self::PanasonicVGamut => &PANASONIC_VGAMUT_TO_REC2020_MATRIX,
            Self::ArriWideGamut3 => &ARRI_WIDE_GAMUT_3_TO_REC2020_MATRIX,
            Self::ArriWideGamut4 => &ARRI_WIDE_GAMUT_4_TO_REC2020_MATRIX,
            Self::RedWideGamutRgb => &RED_WIDE_GAMUT_RGB_TO_REC2020_MATRIX,
            Self::DaVinciWideGamut => &DAVINCI_WIDE_GAMUT_TO_REC2020_MATRIX,
            Self::FilmLightEGamut => &FILMLIGHT_E_GAMUT_TO_REC2020_MATRIX,
            Self::AcesAp1 => &AP1_TO_REC2020_MATRIX,
            Self::DisplayP3 => &DISPLAY_P3_TO_REC2020_MATRIX,
            Self::Srgb => &SRGB_TO_REC2020_MATRIX,
        }
    }

    /// Returns the row-major `3×3` matrix mapping `Linear Rec.2020 (D65)` into this gamut.
    #[must_use]
    pub const fn from_linear_rec2020_matrix(self) -> &'static [[f32; 3]; 3] {
        match self {
            Self::Rec2020 => &IDENTITY_MATRIX,
            Self::SonySGamut3Cine => &REC2020_TO_SONY_SGAMUT3_CINE_MATRIX,
            Self::PanasonicVGamut => &REC2020_TO_PANASONIC_VGAMUT_MATRIX,
            Self::ArriWideGamut3 => &REC2020_TO_ARRI_WIDE_GAMUT_3_MATRIX,
            Self::ArriWideGamut4 => &REC2020_TO_ARRI_WIDE_GAMUT_4_MATRIX,
            Self::RedWideGamutRgb => &REC2020_TO_RED_WIDE_GAMUT_RGB_MATRIX,
            Self::DaVinciWideGamut => &REC2020_TO_DAVINCI_WIDE_GAMUT_MATRIX,
            Self::FilmLightEGamut => &REC2020_TO_FILMLIGHT_E_GAMUT_MATRIX,
            Self::AcesAp1 => &REC2020_TO_AP1_MATRIX,
            Self::DisplayP3 => &REC2020_TO_DISPLAY_P3_MATRIX,
            Self::Srgb => &REC2020_TO_SRGB_MATRIX,
        }
    }

    /// Transforms one linear RGB triplet in this gamut into `Linear Rec.2020 (D65)`.
    #[inline]
    #[must_use]
    pub const fn to_linear_rec2020(self, rgb: [f32; 3]) -> [f32; 3] {
        mul_mat3_scalar(self.to_linear_rec2020_matrix(), rgb)
    }

    /// Transforms one `Linear Rec.2020 (D65)` triplet into this gamut.
    #[inline]
    #[must_use]
    pub const fn from_linear_rec2020(self, rec2020: [f32; 3]) -> [f32; 3] {
        mul_mat3_scalar(self.from_linear_rec2020_matrix(), rec2020)
    }

    /// Transforms 8 SIMD lanes of linear RGB in this gamut into `Linear Rec.2020 (D65)`.
    #[inline]
    #[must_use]
    pub fn to_linear_rec2020_simd(self, rgb: [f32x8; 3]) -> [f32x8; 3] {
        mul_mat3_simd(self.to_linear_rec2020_matrix(), rgb)
    }

    /// Transforms 8 SIMD lanes of `Linear Rec.2020 (D65)` into this gamut.
    #[inline]
    #[must_use]
    pub fn from_linear_rec2020_simd(self, rec2020: [f32x8; 3]) -> [f32x8; 3] {
        mul_mat3_simd(self.from_linear_rec2020_matrix(), rec2020)
    }
}

/// 10-bit PQ signal quantization range (`Full` `0..=1023` or `Limited` studio `64..=940`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Pq10Range {
    /// Full 10-bit unsigned range `0..=1023`.
    #[default]
    Full,
    /// ITU-R BT.2100 Table 9 narrow/studio legal range `64..=940`.
    Limited,
}

#[inline]
const fn mul_mat3_scalar(m: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

#[inline]
fn mul_mat3_simd(m: &[[f32; 3]; 3], [r, g, b]: [f32x8; 3]) -> [f32x8; 3] {
    [
        f32x8::splat(m[0][0]) * r + f32x8::splat(m[0][1]) * g + f32x8::splat(m[0][2]) * b,
        f32x8::splat(m[1][0]) * r + f32x8::splat(m[1][1]) * g + f32x8::splat(m[1][2]) * b,
        f32x8::splat(m[2][0]) * r + f32x8::splat(m[2][1]) * g + f32x8::splat(m[2][2]) * b,
    ]
}

#[inline]
fn sanitize_simd_with_mask(v: f32x8) -> (f32x8, f32x8) {
    let arr = v.to_array();
    let clean = f32x8::from(arr.map(|x| if x.is_finite() { x } else { 0.0 }));
    let mask = f32x8::from(arr.map(|x| {
        if x.is_finite() {
            f32::from_bits(u32::MAX)
        } else {
            0.0
        }
    }));
    (clean, mask)
}

// ── ARRI LogC4 ──────────────────────────────────────────────────────────────────────────────────

/// Encodes one scene-linear sample (`0.18` grey -> `~0.2784`, `0.0` -> `95/1023`) to ARRI `LogC4`.
#[inline]
#[must_use]
pub fn encode_arri_logc4(linear: f32) -> f32 {
    if !linear.is_finite() {
        return 0.0;
    }
    if linear >= ARRI_LOGC4_T {
        ((ARRI_LOGC4_A * linear + ARRI_LOGC4_LIN_OFFSET).log2() - ARRI_LOGC4_LOG2_OFFSET)
            * ARRI_LOGC4_INV_STOPS
            * ARRI_LOGC4_B
            + ARRI_LOGC4_C
    } else {
        (linear - ARRI_LOGC4_T) * ARRI_LOGC4_INV_S
    }
}

/// Decodes one ARRI `LogC4` signal back to scene-linear light.
#[inline]
#[must_use]
pub fn decode_arri_logc4(code: f32) -> f32 {
    if !code.is_finite() {
        return 0.0;
    }
    if code >= 0.0 {
        let exp = (ARRI_LOGC4_STOPS * ((code - ARRI_LOGC4_C) * ARRI_LOGC4_INV_B)
            + ARRI_LOGC4_LOG2_OFFSET)
            .min(ARRI_LOGC4_MAX_EXP);
        (exp.exp2() - ARRI_LOGC4_LIN_OFFSET) * ARRI_LOGC4_INV_A
    } else {
        code * ARRI_LOGC4_S + ARRI_LOGC4_T
    }
}

/// Encodes 8 scene-linear lanes into ARRI `LogC4` using `wide::f32x8` SIMD.
#[inline]
#[must_use]
pub fn encode_arri_logc4_simd(linear: f32x8) -> f32x8 {
    let (x, finite) = sanitize_simd_with_mask(linear);
    let t = f32x8::splat(ARRI_LOGC4_T);
    let above = x.simd_ge(t);
    let safe_arg = above
        .bitselect(
            f32x8::splat(ARRI_LOGC4_A) * x + f32x8::splat(ARRI_LOGC4_LIN_OFFSET),
            f32x8::ONE,
        )
        .max(f32x8::splat(1.0e-12));
    let log_branch = (safe_arg.ln() * f32x8::splat(LOG2_E) - f32x8::splat(ARRI_LOGC4_LOG2_OFFSET))
        * f32x8::splat(ARRI_LOGC4_INV_STOPS * ARRI_LOGC4_B)
        + f32x8::splat(ARRI_LOGC4_C);
    let lin_branch = (x - t) * f32x8::splat(ARRI_LOGC4_INV_S);
    finite.bitselect(above.bitselect(log_branch, lin_branch), f32x8::ZERO)
}

/// Decodes 8 ARRI `LogC4` lanes into scene-linear light using `wide::f32x8` SIMD.
#[inline]
#[must_use]
pub fn decode_arri_logc4_simd(code: f32x8) -> f32x8 {
    let (y, finite) = sanitize_simd_with_mask(code);
    let above = y.simd_ge(f32x8::ZERO);
    let exp = ((y - f32x8::splat(ARRI_LOGC4_C))
        * f32x8::splat(ARRI_LOGC4_STOPS * ARRI_LOGC4_INV_B)
        + f32x8::splat(ARRI_LOGC4_LOG2_OFFSET))
    .min(f32x8::splat(ARRI_LOGC4_MAX_EXP));
    let log_branch =
        (exp.exp2() - f32x8::splat(ARRI_LOGC4_LIN_OFFSET)) * f32x8::splat(ARRI_LOGC4_INV_A);
    let lin_branch = y * f32x8::splat(ARRI_LOGC4_S) + f32x8::splat(ARRI_LOGC4_T);
    finite.bitselect(above.bitselect(log_branch, lin_branch), f32x8::ZERO)
}

// ── RED Log3G10 ─────────────────────────────────────────────────────────────────────────────────

/// Encodes one scene-linear sample (`0.18` grey -> `1/3`) into RED `Log3G10` (IPP2 v2).
#[inline]
#[must_use]
pub fn encode_red_log3g10(linear: f32) -> f32 {
    if !linear.is_finite() {
        return 0.0;
    }
    let x = linear + RED_LOG3G10_C;
    if x < 0.0 {
        x * RED_LOG3G10_G
    } else {
        RED_LOG3G10_A * (x * RED_LOG3G10_B + 1.0).log10()
    }
}

/// Decodes one RED `Log3G10` signal back to scene-linear light.
#[inline]
#[must_use]
pub fn decode_red_log3g10(code: f32) -> f32 {
    if !code.is_finite() {
        return 0.0;
    }
    if code < 0.0 {
        code * RED_LOG3G10_INV_G - RED_LOG3G10_C
    } else {
        let exp = (code * RED_LOG3G10_INV_A).min(RED_LOG3G10_MAX_LOG_EXP);
        (10.0_f32.powf(exp) - 1.0) * RED_LOG3G10_INV_B - RED_LOG3G10_C
    }
}

/// Encodes 8 scene-linear lanes into RED `Log3G10` using `wide::f32x8` SIMD.
#[inline]
#[must_use]
pub fn encode_red_log3g10_simd(linear: f32x8) -> f32x8 {
    let (clean, finite) = sanitize_simd_with_mask(linear);
    let x = clean + f32x8::splat(RED_LOG3G10_C);
    let non_neg = x.simd_ge(f32x8::ZERO);
    let safe_x = non_neg.bitselect(x, f32x8::ZERO);
    let log_branch =
        f32x8::splat(RED_LOG3G10_A * LOG10_E) * (safe_x * f32x8::splat(RED_LOG3G10_B)).ln_1p();
    let lin_branch = x * f32x8::splat(RED_LOG3G10_G);
    finite.bitselect(non_neg.bitselect(log_branch, lin_branch), f32x8::ZERO)
}

/// Decodes 8 RED `Log3G10` lanes into scene-linear light using `wide::f32x8` SIMD.
#[inline]
#[must_use]
pub fn decode_red_log3g10_simd(code: f32x8) -> f32x8 {
    let (y, finite) = sanitize_simd_with_mask(code);
    let non_neg = y.simd_ge(f32x8::ZERO);
    let exp = (y * f32x8::splat(RED_LOG3G10_INV_A)).min(f32x8::splat(RED_LOG3G10_MAX_LOG_EXP));
    let log_branch = (exp * f32x8::splat(LN_10)).exp_m1() * f32x8::splat(RED_LOG3G10_INV_B)
        - f32x8::splat(RED_LOG3G10_C);
    let lin_branch = y * f32x8::splat(RED_LOG3G10_INV_G) - f32x8::splat(RED_LOG3G10_C);
    finite.bitselect(non_neg.bitselect(log_branch, lin_branch), f32x8::ZERO)
}

// ── DaVinci Intermediate ────────────────────────────────────────────────────────────────────────

/// Encodes one scene-linear sample (`0.18` grey -> `~0.336043`) into Blackmagic `DaVinci`
/// Intermediate.
#[inline]
#[must_use]
pub fn encode_davinci_intermediate(linear: f32) -> f32 {
    if !linear.is_finite() {
        return 0.0;
    }
    if linear <= DAVINCI_INT_LIN_CUT {
        linear * DAVINCI_INT_M
    } else {
        ((linear + DAVINCI_INT_A).log2() + DAVINCI_INT_B) * DAVINCI_INT_C
    }
}

/// Decodes one `DaVinci` Intermediate signal back to scene-linear light.
#[inline]
#[must_use]
pub fn decode_davinci_intermediate(code: f32) -> f32 {
    if !code.is_finite() {
        return 0.0;
    }
    if code <= DAVINCI_INT_LOG_CUT {
        code * DAVINCI_INT_INV_M
    } else {
        let exp = (code * DAVINCI_INT_INV_C - DAVINCI_INT_B).min(DAVINCI_INT_MAX_EXP);
        exp.exp2() - DAVINCI_INT_A
    }
}

/// Encodes 8 scene-linear lanes into `DaVinci` Intermediate using `wide::f32x8` SIMD.
#[inline]
#[must_use]
pub fn encode_davinci_intermediate_simd(linear: f32x8) -> f32x8 {
    let (x, finite) = sanitize_simd_with_mask(linear);
    let above = x.simd_gt(f32x8::splat(DAVINCI_INT_LIN_CUT));
    let safe_arg = above
        .bitselect(x + f32x8::splat(DAVINCI_INT_A), f32x8::ONE)
        .max(f32x8::splat(1.0e-12));
    let log_branch = (safe_arg.ln() * f32x8::splat(LOG2_E) + f32x8::splat(DAVINCI_INT_B))
        * f32x8::splat(DAVINCI_INT_C);
    let lin_branch = x * f32x8::splat(DAVINCI_INT_M);
    finite.bitselect(above.bitselect(log_branch, lin_branch), f32x8::ZERO)
}

/// Decodes 8 `DaVinci` Intermediate lanes into scene-linear light using `wide::f32x8` SIMD.
#[inline]
#[must_use]
pub fn decode_davinci_intermediate_simd(code: f32x8) -> f32x8 {
    let (y, finite) = sanitize_simd_with_mask(code);
    let above = y.simd_gt(f32x8::splat(DAVINCI_INT_LOG_CUT));
    let exp = (y * f32x8::splat(DAVINCI_INT_INV_C) - f32x8::splat(DAVINCI_INT_B))
        .min(f32x8::splat(DAVINCI_INT_MAX_EXP));
    let log_branch = exp.exp2() - f32x8::splat(DAVINCI_INT_A);
    let lin_branch = y * f32x8::splat(DAVINCI_INT_INV_M);
    finite.bitselect(above.bitselect(log_branch, lin_branch), f32x8::ZERO)
}

// ── FilmLight T-Log ─────────────────────────────────────────────────────────────────────────────

/// Encodes one scene-linear sample (`0.18` grey -> `~0.396568`, `0.0` -> `0.075`, `128.0` -> `1.0`)
/// into `FilmLight` `T-Log`.
#[inline]
#[must_use]
pub fn encode_filmlight_tlog(linear: f32) -> f32 {
    if !linear.is_finite() {
        return 0.0;
    }
    if linear < 0.0 {
        FILMLIGHT_TLOG_G * linear + FILMLIGHT_TLOG_O
    } else {
        FILMLIGHT_TLOG_A + FILMLIGHT_TLOG_B * (linear + FILMLIGHT_TLOG_C).ln()
    }
}

/// Decodes one `FilmLight` `T-Log` signal back to scene-linear light.
#[inline]
#[must_use]
pub fn decode_filmlight_tlog(code: f32) -> f32 {
    if !code.is_finite() {
        return 0.0;
    }
    if code < FILMLIGHT_TLOG_O {
        (code - FILMLIGHT_TLOG_O) * FILMLIGHT_TLOG_INV_G
    } else {
        let exp = ((code - FILMLIGHT_TLOG_A) * FILMLIGHT_TLOG_INV_B).min(FILMLIGHT_TLOG_MAX_EXP);
        exp.exp() - FILMLIGHT_TLOG_C
    }
}

/// Encodes 8 scene-linear lanes into `FilmLight` `T-Log` using `wide::f32x8` SIMD.
#[inline]
#[must_use]
pub fn encode_filmlight_tlog_simd(linear: f32x8) -> f32x8 {
    let (x, finite) = sanitize_simd_with_mask(linear);
    let non_neg = x.simd_ge(f32x8::ZERO);
    let safe_arg = non_neg
        .bitselect(x + f32x8::splat(FILMLIGHT_TLOG_C), f32x8::ONE)
        .max(f32x8::splat(1.0e-12));
    let log_branch =
        f32x8::splat(FILMLIGHT_TLOG_A) + f32x8::splat(FILMLIGHT_TLOG_B) * safe_arg.ln();
    let lin_branch = f32x8::splat(FILMLIGHT_TLOG_G) * x + f32x8::splat(FILMLIGHT_TLOG_O);
    finite.bitselect(non_neg.bitselect(log_branch, lin_branch), f32x8::ZERO)
}

/// Decodes 8 `FilmLight` `T-Log` lanes into scene-linear light using `wide::f32x8` SIMD.
#[inline]
#[must_use]
pub fn decode_filmlight_tlog_simd(code: f32x8) -> f32x8 {
    let (y, finite) = sanitize_simd_with_mask(code);
    let non_neg = y.simd_ge(f32x8::splat(FILMLIGHT_TLOG_O));
    let exp = ((y - f32x8::splat(FILMLIGHT_TLOG_A)) * f32x8::splat(FILMLIGHT_TLOG_INV_B))
        .min(f32x8::splat(FILMLIGHT_TLOG_MAX_EXP));
    let log_branch = exp.exp() - f32x8::splat(FILMLIGHT_TLOG_C);
    let lin_branch = (y - f32x8::splat(FILMLIGHT_TLOG_O)) * f32x8::splat(FILMLIGHT_TLOG_INV_G);
    finite.bitselect(non_neg.bitselect(log_branch, lin_branch), f32x8::ZERO)
}

// ── ITU-R BT.2100 PQ (SMPTE ST-2084) Cancellation-Safe OETF & EOTF ──────────────────────────────

/// Cancellation-safe ITU-R BT.2100 PQ (SMPTE ST-2084) inverse-EOTF / OETF mapping normalized
/// display luminance `linear_norm = L / 10,000 cd/m²` in `[0.0, 1.0]` to PQ signal `E' in [0.0, 1.0]`.
#[inline]
#[must_use]
pub fn pq_st2084_oetf(linear_norm: f32) -> f32 {
    if !linear_norm.is_finite() || linear_norm <= 0.0 {
        return 0.0;
    }
    let y = linear_norm.min(1.0);
    let ym = y.powf(PQ_M1);
    // Exact algebraic identity: (c1 + c2*ym)/(1 + c3*ym) == 1 - (1 - c1)*(1 - ym)/(1 + c3*ym),
    // guaranteeing exact 1.0 at y = 1.0 with zero near-peak subtraction cancellation.
    let ratio = 1.0 - (PQ_ONE_MINUS_C1 * (1.0 - ym)) / (1.0 + PQ_C3 * ym);
    ratio.powf(PQ_M2).clamp(0.0, 1.0)
}

/// Cancellation-safe ITU-R BT.2100 PQ (SMPTE ST-2084) EOTF mapping PQ signal `E' in [0.0, 1.0]`
/// to normalized display luminance `L / 10,000 cd/m²` in `[0.0, 1.0]`.
#[inline]
#[must_use]
pub fn pq_st2084_eotf(signal: f32) -> f32 {
    if !signal.is_finite() || signal <= 0.0 {
        return 0.0;
    }
    let e = signal.min(1.0);
    let ep = e.powf(PQ_INV_M2);
    let num = (ep - PQ_C1).max(0.0);
    // Exact identity: c2 - c3*ep == (1 - c1) + c3*(1 - ep) (sum of strictly non-negative terms).
    let den = PQ_ONE_MINUS_C1 + PQ_C3 * (1.0 - ep);
    (num / den).powf(PQ_INV_M1).clamp(0.0, 1.0)
}

/// Encodes absolute luminance in `cd/m²` (`[0.0, 10_000.0]`) to PQ signal `E' in [0.0, 1.0]`.
#[inline]
#[must_use]
pub fn pq_st2084_oetf_nits(nits: f32) -> f32 {
    pq_st2084_oetf(nits * PQ_INV_PEAK_NITS)
}

/// Decodes PQ signal `E' in [0.0, 1.0]` to absolute luminance in `cd/m²` (`[0.0, 10_000.0]`).
#[inline]
#[must_use]
pub fn pq_st2084_eotf_nits(signal: f32) -> f32 {
    pq_st2084_eotf(signal) * PQ_REFERENCE_PEAK_NITS
}

/// Cancellation-safe 8-lane `wide::f32x8` SIMD SMPTE ST-2084 PQ OETF (`1.0` = `10,000 cd/m²`).
#[inline]
#[must_use]
pub fn pq_st2084_oetf_simd(linear_norm: f32x8) -> f32x8 {
    let (clean, finite) = sanitize_simd_with_mask(linear_norm);
    let y = clean.max(f32x8::ZERO).min(f32x8::ONE);
    let pos = y.simd_gt(f32x8::ZERO);
    let safe_y = pos.bitselect(y, f32x8::ONE);
    let ym = safe_y.powf_simd(f32x8::splat(PQ_M1));
    let ratio = f32x8::ONE
        - (f32x8::splat(PQ_ONE_MINUS_C1) * (f32x8::ONE - ym))
            / (f32x8::ONE + f32x8::splat(PQ_C3) * ym);
    finite
        .bitselect(
            pos.bitselect(ratio.powf_simd(f32x8::splat(PQ_M2)), f32x8::ZERO),
            f32x8::ZERO,
        )
        .max(f32x8::ZERO)
        .min(f32x8::ONE)
}

/// Cancellation-safe 8-lane `wide::f32x8` SIMD SMPTE ST-2084 PQ EOTF (`1.0` = `10,000 cd/m²`).
#[inline]
#[must_use]
pub fn pq_st2084_eotf_simd(signal: f32x8) -> f32x8 {
    let (clean, finite) = sanitize_simd_with_mask(signal);
    let e = clean.max(f32x8::ZERO).min(f32x8::ONE);
    let pos = e.simd_gt(f32x8::ZERO);
    let safe_e = pos.bitselect(e, f32x8::ONE);
    let ep = safe_e.powf_simd(f32x8::splat(PQ_INV_M2));
    let num = (ep - f32x8::splat(PQ_C1)).max(f32x8::ZERO);
    let den = f32x8::splat(PQ_ONE_MINUS_C1) + f32x8::splat(PQ_C3) * (f32x8::ONE - ep);
    finite
        .bitselect(
            pos.bitselect((num / den).powf_simd(f32x8::splat(PQ_INV_M1)), f32x8::ZERO),
            f32x8::ZERO,
        )
        .max(f32x8::ZERO)
        .min(f32x8::ONE)
}

/// Encodes normalized luminance (`1.0` = `10,000 cd/m²`) to a 10-bit `PQ10` code value
/// (`0..=1023` for [`Pq10Range::Full`] or `64..=940` for [`Pq10Range::Limited`]).
#[inline]
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 1023.0] rounded PQ10 code fits strictly in u16"
)]
pub fn pq_st2084_encode_10bit(linear_norm: f32, range: Pq10Range) -> u16 {
    let sig = pq_st2084_oetf(linear_norm);
    match range {
        Pq10Range::Full => ((sig * PQ10_FULL_MAX_F32).round() as u16).min(MAX_10BIT_CODE_VALUE),
        Pq10Range::Limited => (f32::from(PQ10_LIMITED_BLACK) + sig * PQ10_LIMITED_SPAN_F32)
            .round()
            .clamp(f32::from(PQ10_LIMITED_BLACK), f32::from(PQ10_LIMITED_PEAK))
            as u16,
    }
}

/// Decodes a 10-bit `PQ10` code value back to normalized luminance (`1.0` = `10,000 cd/m²`).
#[inline]
#[must_use]
pub fn pq_st2084_decode_10bit(code: u16, range: Pq10Range) -> f32 {
    let sig = match range {
        Pq10Range::Full => f32::from(code.min(MAX_10BIT_CODE_VALUE)) / PQ10_FULL_MAX_F32,
        Pq10Range::Limited => ((f32::from(code) - f32::from(PQ10_LIMITED_BLACK))
            / PQ10_LIMITED_SPAN_F32)
            .clamp(0.0, 1.0),
    };
    pq_st2084_eotf(sig)
}

// ── SIMD Plane-Level Cinema Log IDT Helpers ─────────────────────────────────────────────────────

/// Decodes a plane of normalized cinema log RGB pixels in `(curve, gamut)` directly into
/// `Linear Rec.2020 (D65)` using `wide::f32x8` SIMD.
#[must_use]
pub fn decode_cinema_log_plane_to_linear_rec2020_simd(
    log_rgb: &[[f32; 3]],
    curve: CinemaLogCurve,
    gamut: CinemaColorGamut,
) -> Vec<[f32; 3]> {
    let mut out = vec![[0.0_f32; 3]; log_rgb.len()];
    let (sb, sr) = log_rgb.as_chunks::<SIMD_LANES>();
    let (db, dr) = out.as_chunks_mut::<SIMD_LANES>();
    for (d_blk, s_blk) in db.iter_mut().zip(sb) {
        let r = curve.decode_simd(f32x8::from(s_blk.map(|p| p[0])));
        let g = curve.decode_simd(f32x8::from(s_blk.map(|p| p[1])));
        let b = curve.decode_simd(f32x8::from(s_blk.map(|p| p[2])));
        let [rr, rg, rb] = gamut.to_linear_rec2020_simd([r, g, b]);
        let (ra, ga, ba) = (rr.to_array(), rg.to_array(), rb.to_array());
        *d_blk = std::array::from_fn(|l| [ra[l], ga[l], ba[l]]);
    }
    for (d, &s) in dr.iter_mut().zip(sr) {
        *d = gamut.to_linear_rec2020([curve.decode(s[0]), curve.decode(s[1]), curve.decode(s[2])]);
    }
    out
}

/// Encodes a plane of `Linear Rec.2020 (D65)` pixels into normalized cinema log RGB in
/// `(curve, gamut)` using `wide::f32x8` SIMD.
#[must_use]
pub fn encode_linear_rec2020_plane_to_cinema_log_simd(
    linear_rec2020: &[[f32; 3]],
    curve: CinemaLogCurve,
    gamut: CinemaColorGamut,
) -> Vec<[f32; 3]> {
    let mut out = vec![[0.0_f32; 3]; linear_rec2020.len()];
    let (sb, sr) = linear_rec2020.as_chunks::<SIMD_LANES>();
    let (db, dr) = out.as_chunks_mut::<SIMD_LANES>();
    for (d_blk, s_blk) in db.iter_mut().zip(sb) {
        let r = f32x8::from(s_blk.map(|p| p[0]));
        let g = f32x8::from(s_blk.map(|p| p[1]));
        let b = f32x8::from(s_blk.map(|p| p[2]));
        let [gr, gg, gb] = gamut.from_linear_rec2020_simd([r, g, b]);
        let er = curve.encode_simd(gr).to_array();
        let eg = curve.encode_simd(gg).to_array();
        let eb = curve.encode_simd(gb).to_array();
        *d_blk = std::array::from_fn(|l| [er[l], eg[l], eb[l]]);
    }
    for (d, &s) in dr.iter_mut().zip(sr) {
        let g_lin = gamut.from_linear_rec2020(s);
        *d = [
            curve.encode(g_lin[0]),
            curve.encode(g_lin[1]),
            curve.encode(g_lin[2]),
        ];
    }
    out
}
