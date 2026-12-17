//! 10-bit Log transfer curves (`ACEScct AP1`, `HLG10 BT.2020`, `Apple Log BT.2020`, `S-Log3`,
//! `F-Log2`, `V-Log`, `ARRI LogC3`), ISO BMFF `colr` (`nclx`) atom generation, bit-exact 8-bit
//! display rolloff quantization, and `wide::f32x8` SIMD + Rayon 10-bit Log frame decoders.

use std::sync::OnceLock;

use cube_lut::{
    AP1_TO_SRGB_LINEAR_MATRIX, aces_cct_decode, aces_cct_encode_rgb, ap1_to_srgb_linear,
    iec_61966_2_1_oetf, srgb_linear_to_ap1,
};
use serde::{Deserialize, Serialize};
use wide::f32x8;

use crate::{
    YuvLogError,
    cinema_idt::{
        CinemaColorGamut, decode_arri_logc4, decode_arri_logc4_simd, decode_davinci_intermediate,
        decode_davinci_intermediate_simd, decode_filmlight_tlog, decode_filmlight_tlog_simd,
        decode_red_log3g10, decode_red_log3g10_simd, encode_arri_logc4, encode_arri_logc4_simd,
        encode_davinci_intermediate, encode_davinci_intermediate_simd, encode_filmlight_tlog,
        encode_filmlight_tlog_simd, encode_red_log3g10, encode_red_log3g10_simd,
    },
};

/// Minimum bit depth permitted for Log video recording (`10`-bit).
pub const MIN_LOG_VIDEO_BIT_DEPTH: u8 = 10;
/// Maximum 10-bit unsigned sample value (`1023`).
pub const MAX_10BIT_CODE_VALUE: u16 = 1023;
/// Number of entries in a 10-bit inverse log lookup table (`1024`).
pub const LOG_10BIT_LUT_LEN: usize = (MAX_10BIT_CODE_VALUE as usize) + 1;
/// Precomputed 1024-entry inverse transfer lookup table for a [`LogTransferKind`].
pub type LogDecodeLut = [f32; LOG_10BIT_LUT_LEN];
/// Byte length of an ISO BMFF `colr` (`nclx`) box (`19`).
pub const MP4_COLR_NCLX_BOX_LEN: usize = 19;
/// ISO BMFF `colr` (`nclx`) 19-byte atom payload.
pub type Mp4ColrBox = [u8; MP4_COLR_NCLX_BOX_LEN];
/// ITU-R BT.2408 HLG scale anchoring `75%` HLG signal to `1.0` scene diffuse white (`3.7741175`).
pub const HLG_BT2408_DIFFUSE_WHITE_SCALE: f32 = 3.774_117_5;
/// `RGBA32F` float components per lattice entry of a Log-to-display preview cube (`4`).
pub const LOG_DISPLAY_CUBE_CHANNELS: usize = 4;
/// Smallest supported edge dimension of a Log-to-display preview cube (`2`).
pub const MIN_LOG_DISPLAY_CUBE_EDGE: usize = 2;
/// Largest supported edge dimension of a Log-to-display preview cube (`65`).
pub const MAX_LOG_DISPLAY_CUBE_EDGE: usize = 65;

/// Row-major `3×3` matrix transforming linear `ACES AP1 (D60)` to linear `ITU-R BT.2020 (D65)`.
pub const AP1_TO_REC2020_MATRIX: [[f32; 3]; 3] = [
    [1.025_824_7, -0.020_053_19, -0.005_771_56],
    [-0.002_234_37, 1.004_586_5, -0.002_352_13],
    [-0.005_013_35, -0.025_290_07, 1.030_303_5],
];

/// Row-major `3×3` matrix transforming linear `ITU-R BT.2020 (D65)` to linear `ACES AP1 (D60)`.
pub const REC2020_TO_AP1_MATRIX: [[f32; 3]; 3] = [
    [0.974_895, 0.019_599_11, 0.005_505_9],
    [0.002_179_56, 0.995_535_4, 0.002_285_04],
    [0.004_797_24, 0.024_532_02, 0.970_670_76],
];

const BT2020_LINEAR_TO_SRGB_MATRIX: [f32; 9] = [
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

const MAX_10BIT_VALUE_F32: f32 = 1023.0;
const RGB_CHANNELS: usize = 3;
const LOG_SIMD_LANES: usize = 8;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PARALLEL_LOG_BLOCKS: usize = 8_192;

const NCLX_UNSPECIFIED_CODE: u16 = 2;
const NCLX_BT2020_PRIMARIES: u16 = 9;
const NCLX_BT2100_HLG_TRANSFER: u16 = 18;
const NCLX_BT2020_NCL_MATRIX: u16 = 9;
const NCLX_LIMITED_RANGE_FLAG: u8 = 0x00;
const NCLX_FULL_RANGE_FLAG: u8 = 0x80;

/// ITU-R BT.2100 reference HLG mastering peak luminance (`1000.0 cd/m²`).
pub const HLG_REFERENCE_PEAK_NITS: f32 = 1_000.0;
const HLG_MIN_PEAK_NITS: f32 = 100.0;
const HLG_MAX_PEAK_NITS: f32 = 10_000.0;
const HLG_SYSTEM_GAMMA_AT_1000_NITS: f32 = 1.2;
const HLG_SYSTEM_GAMMA_LOG10_SLOPE: f32 = 0.42;
const BT2020_LUMA_WEIGHTS: [f32; RGB_CHANNELS] = {
    let (kr, kb) = crate::p010_codec::YuvColorMatrix::Bt2020.kr_kb();
    [kr, 1.0 - kr - kb, kb]
};
const HLG_DIFFUSE_WHITE_SIGNAL: f32 = 0.75;

pub(crate) const HLG_A: f32 = 0.178_832_77;
pub(crate) const HLG_B: f32 = 0.284_668_92;
pub(crate) const HLG_C: f32 = 0.559_910_7;
const HLG_CUT: f32 = 0.5;
pub(crate) const HLG_LOW_DIVISOR: f32 = 3.0;
pub(crate) const HLG_LINEAR_SCALE: f32 = 1.0 / 12.0;
pub(crate) const HLG_HIGH_SCALE: f32 = 12.0;
pub(crate) const HLG_LOG_EPS: f32 = 1.0e-6;

const APPLE_LOG_R0: f32 = -0.056_410_88;
const APPLE_LOG_C: f32 = 47.287_112;
const APPLE_LOG_BETA: f32 = 0.009_640_52;
const APPLE_LOG_GAMMA: f32 = 0.085_504_79;
const APPLE_LOG_DELTA: f32 = 0.693_369_45;
const APPLE_LOG_CUT_LINEAR: f32 = 0.01;
const APPLE_LOG_CUT_LOG: f32 = 0.208_528_4;

const SRGB8_ROLLED_BINS: usize = 4096;
const SRGB8_ROLLED_MAX_BIN: usize = SRGB8_ROLLED_BINS - 1;
const SRGB8_ROLLED_BINS_F32: f32 = 4096.0;
const SRGB8_LEVELS: usize = 256;

/// 10-bit Log recording transfer curve paired with its canonical wide-gamut primaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LogTransferKind {
    /// Academy S-2016-001 `ACEScct` transfer with `ACES AP1 (D60)` primaries.
    AcesCctAp1,
    /// ITU-R BT.2100 / BT.2408 Hybrid Log-Gamma (`HLG10`) with `ITU-R BT.2020 (D65)` primaries.
    Hlg10Bt2020,
    /// `Apple Log` transfer with `ITU-R BT.2020 (D65)` primaries.
    AppleLogBt2020,
}

/// Industry-standard single-channel cinema camera log and HDR transfer functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CinemaLogCurve {
    /// Academy S-2016-001 `ACEScct`.
    AcesCct,
    /// ITU-R BT.2100 / BT.2408 Hybrid Log-Gamma (`75%` = `1.0` diffuse white).
    HlgBt2408,
    /// Apple Log (`BT.2020`).
    AppleLog,
    /// Sony `S-Log3` (`18%` grey at `420/1023`).
    SonySLog3,
    /// Fujifilm `F-Log2` (`18%` grey at `~0.391`).
    FujiFLog2,
    /// Panasonic `V-Log` (`18%` grey at `~0.423`).
    PanasonicVLog,
    /// ARRI `LogC3` (`EI 800`, `18%` grey at `~0.391`).
    ArriLogC3,
    /// ARRI `LogC4` (`ALEXA 35`, `18%` grey at `~0.2784`, paired with `ARRI Wide Gamut 4`).
    ArriLogC4,
    /// RED `Log3G10` (`IPP2`, `18%` grey at `1/3`, paired with `REDWideGamutRGB`).
    RedLog3G10,
    /// Blackmagic `DaVinci Intermediate` (`18%` grey at `~0.3360`, paired with `DaVinci Wide Gamut`).
    DaVinciIntermediate,
    /// `FilmLight` `T-Log` (`18%` grey at `~0.3966`, paired with `E-Gamut`).
    FilmLightTLog,
}

impl CinemaLogCurve {
    /// Returns the canonical native [`CinemaColorGamut`] paired with this transfer curve.
    #[must_use]
    pub const fn native_gamut(self) -> CinemaColorGamut {
        match self {
            Self::AcesCct => CinemaColorGamut::AcesAp1,
            // Standard Fujifilm F-Log2 pairs with F-Gamut, which shares ITU-R BT.2020 primaries.
            Self::HlgBt2408 | Self::AppleLog | Self::FujiFLog2 => CinemaColorGamut::Rec2020,
            Self::SonySLog3 => CinemaColorGamut::SonySGamut3Cine,
            Self::PanasonicVLog => CinemaColorGamut::PanasonicVGamut,
            Self::ArriLogC3 => CinemaColorGamut::ArriWideGamut3,
            Self::ArriLogC4 => CinemaColorGamut::ArriWideGamut4,
            Self::RedLog3G10 => CinemaColorGamut::RedWideGamutRgb,
            Self::DaVinciIntermediate => CinemaColorGamut::DaVinciWideGamut,
            Self::FilmLightTLog => CinemaColorGamut::FilmLightEGamut,
        }
    }

    /// Encodes a non-negative scene-linear reflectance/radiance sample into `[0.0, 1.0]` log code.
    #[must_use]
    pub fn encode(self, linear: f32) -> f32 {
        if !linear.is_finite() {
            return 0.0;
        }
        let x = linear.max(0.0);
        match self {
            Self::AcesCct => cube_lut::aces_cct_encode(x),
            Self::HlgBt2408 => encode_hlg_bt2408(x),
            Self::AppleLog => encode_apple_log_channel(x),
            Self::SonySLog3 => {
                if x >= 0.011_25 {
                    (420.0 + ((x + 0.01) / (0.18 + 0.01)).log10() * 261.5) / 1023.0
                } else {
                    (x * (171.210_3 - 95.0) / 0.011_25 + 95.0) / 1023.0
                }
            }
            Self::FujiFLog2 => {
                if x >= 0.000_889 {
                    0.245_281 * (5.555_556 * x + 0.064_829).log10() + 0.384_316
                } else {
                    8.799_461 * x + 0.092_864
                }
            }
            Self::PanasonicVLog => {
                if x >= 0.01 {
                    0.241_514 * (x + 0.008_73).log10() + 0.598_206
                } else {
                    5.6 * x + 0.125
                }
            }
            Self::ArriLogC3 => {
                if x > 0.010_591 {
                    0.247_19 * (5.555_556 * x + 0.052_272).log10() + 0.385_537
                } else {
                    5.367_655 * x + 0.092_809
                }
            }
            Self::ArriLogC4 => encode_arri_logc4(x),
            Self::RedLog3G10 => encode_red_log3g10(x),
            Self::DaVinciIntermediate => encode_davinci_intermediate(x),
            Self::FilmLightTLog => encode_filmlight_tlog(x),
        }
    }

    /// Decodes a normalized log code back to non-negative scene-linear reflectance/radiance.
    #[must_use]
    pub fn decode(self, code: f32) -> f32 {
        if !code.is_finite() {
            return 0.0;
        }
        match self {
            Self::AcesCct => aces_cct_decode(code).max(0.0),
            Self::HlgBt2408 => decode_hlg_bt2408(code),
            Self::AppleLog => decode_apple_log_channel(code),
            Self::SonySLog3 => {
                let cv = code * 1023.0;
                if cv >= 171.210_3 {
                    (10.0_f32.powf((cv - 420.0) / 261.5) * (0.18 + 0.01) - 0.01).max(0.0)
                } else {
                    ((cv - 95.0) * 0.011_25 / (171.210_3 - 95.0)).max(0.0)
                }
            }
            Self::FujiFLog2 => {
                if code >= 0.100_686_68 {
                    ((10.0_f32.powf((code - 0.384_316) / 0.245_281) - 0.064_829) / 5.555_556)
                        .max(0.0)
                } else {
                    ((code - 0.092_864) / 8.799_461).max(0.0)
                }
            }
            Self::PanasonicVLog => {
                if code >= 0.181 {
                    (10.0_f32.powf((code - 0.598_206) / 0.241_514) - 0.008_73).max(0.0)
                } else {
                    ((code - 0.125) / 5.6).max(0.0)
                }
            }
            Self::ArriLogC3 => {
                if code > 0.149_658_2 {
                    ((10.0_f32.powf((code - 0.385_537) / 0.247_19) - 0.052_272) / 5.555_556)
                        .max(0.0)
                } else {
                    ((code - 0.092_809) / 5.367_655).max(0.0)
                }
            }
            Self::ArriLogC4 => decode_arri_logc4(code).max(0.0),
            Self::RedLog3G10 => decode_red_log3g10(code).max(0.0),
            Self::DaVinciIntermediate => decode_davinci_intermediate(code).max(0.0),
            Self::FilmLightTLog => decode_filmlight_tlog(code).max(0.0),
        }
    }

    /// Encodes 8 non-negative scene-linear lanes into log codes using `wide::f32x8` SIMD.
    #[must_use]
    pub fn encode_simd(self, linear: f32x8) -> f32x8 {
        let clamped = f32x8::from(
            linear
                .to_array()
                .map(|v| if v.is_finite() { v.max(0.0) } else { v }),
        );
        match self {
            Self::ArriLogC4 => encode_arri_logc4_simd(clamped),
            Self::RedLog3G10 => encode_red_log3g10_simd(clamped),
            Self::DaVinciIntermediate => encode_davinci_intermediate_simd(clamped),
            Self::FilmLightTLog => encode_filmlight_tlog_simd(clamped),
            other => f32x8::from(clamped.to_array().map(|v| other.encode(v))),
        }
    }

    /// Decodes 8 log code lanes into non-negative scene-linear values using `wide::f32x8` SIMD.
    #[must_use]
    pub fn decode_simd(self, code: f32x8) -> f32x8 {
        match self {
            Self::ArriLogC4 => decode_arri_logc4_simd(code).max(f32x8::ZERO),
            Self::RedLog3G10 => decode_red_log3g10_simd(code).max(f32x8::ZERO),
            Self::DaVinciIntermediate => decode_davinci_intermediate_simd(code).max(f32x8::ZERO),
            Self::FilmLightTLog => decode_filmlight_tlog_simd(code).max(f32x8::ZERO),
            other => f32x8::from(code.to_array().map(|v| other.decode(v))),
        }
    }
}

#[inline]
const fn mul_mat3_rows(m: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

/// Builds the 19-byte ISO BMFF `colr` (`nclx`) container atom for a `>= 10`-bit Log track.
///
/// - [`LogTransferKind::Hlg10Bt2020`]: ITU-R BT.2020 primaries (`9`), BT.2100 HLG transfer (`18`),
///   BT.2020 non-constant-luminance matrix (`9`), narrow/limited studio range (`0x00`).
/// - [`LogTransferKind::AcesCctAp1`]: ISO/IEC 23091-2 `Unspecified` (`2`) primaries, transfer, and
///   matrix (`ACES AP1 D60` and `ACEScct` have no CICP code point and must not be tagged BT.2020),
///   full range (`0x80`).
/// - [`LogTransferKind::AppleLogBt2020`]: ITU-R BT.2020 primaries (`9`), `Unspecified` transfer
///   (`2`), BT.2020 NCL matrix (`9`), full range (`0x80`).
///
/// # Errors
///
/// Returns [`YuvLogError::SampleOutOfRange`] when `bit_depth < 10`.
pub fn build_mp4_colr_box_10bit(
    transfer: LogTransferKind,
    bit_depth: u8,
) -> Result<Mp4ColrBox, YuvLogError> {
    if bit_depth < MIN_LOG_VIDEO_BIT_DEPTH {
        return Err(YuvLogError::SampleOutOfRange(format!(
            "Log video requires >= {MIN_LOG_VIDEO_BIT_DEPTH}-bit encoding, got {bit_depth}-bit"
        )));
    }
    let (primaries, trc, matrix, range_flag) = match transfer {
        LogTransferKind::Hlg10Bt2020 => (
            NCLX_BT2020_PRIMARIES,
            NCLX_BT2100_HLG_TRANSFER,
            NCLX_BT2020_NCL_MATRIX,
            NCLX_LIMITED_RANGE_FLAG,
        ),
        LogTransferKind::AcesCctAp1 => (
            NCLX_UNSPECIFIED_CODE,
            NCLX_UNSPECIFIED_CODE,
            NCLX_UNSPECIFIED_CODE,
            NCLX_FULL_RANGE_FLAG,
        ),
        LogTransferKind::AppleLogBt2020 => (
            NCLX_BT2020_PRIMARIES,
            NCLX_UNSPECIFIED_CODE,
            NCLX_BT2020_NCL_MATRIX,
            NCLX_FULL_RANGE_FLAG,
        ),
    };
    let s = u32::try_from(MP4_COLR_NCLX_BOX_LEN)
        .unwrap_or(19)
        .to_be_bytes();
    let p = primaries.to_be_bytes();
    let t = trc.to_be_bytes();
    let m = matrix.to_be_bytes();
    Ok([
        s[0], s[1], s[2], s[3], b'c', b'o', b'l', b'r', b'n', b'c', b'l', b'x', p[0], p[1], t[0],
        t[1], m[0], m[1], range_flag,
    ])
}

/// Computes the ITU-R BT.2100 Table 5 Note 5f HLG OOTF system gamma
/// `gamma = 1.2 + 0.42 * log10(Lw / 1000)` for nominal peak luminance `peak_nits`.
#[inline]
#[must_use]
pub fn hlg_system_gamma_bt2100(peak_nits: f32) -> f32 {
    let lw = if peak_nits.is_finite() {
        peak_nits.clamp(HLG_MIN_PEAK_NITS, HLG_MAX_PEAK_NITS)
    } else {
        HLG_REFERENCE_PEAK_NITS
    };
    HLG_SYSTEM_GAMMA_AT_1000_NITS
        + HLG_SYSTEM_GAMMA_LOG10_SLOPE * (lw / HLG_REFERENCE_PEAK_NITS).log10()
}

/// Decodes a normalized `[0.0, 1.0]` ITU-R BT.2100 HLG `BT.2020` triplet with the full HLG OOTF
/// (`Y_s^(gamma - 1)`), normalized so `75%` HLG maps to `1.0` diffuse white (`203 cd/m²` at
/// `1000 cd/m²`, giving `~4.926` peak headroom at `100%` HLG).
#[inline]
#[must_use]
pub fn decode_hlg_bt2100_ootf_rgb(hlg_rgb: [f32; 3], peak_nits: f32) -> [f32; 3] {
    let inv_oetf = |v: f32| -> f32 {
        if !v.is_finite() {
            return 0.0;
        }
        let e = v.clamp(0.0, 1.0);
        if e <= HLG_CUT {
            (e * e) / HLG_LOW_DIVISOR
        } else {
            (((e - HLG_C) / HLG_A).exp() + HLG_B) * HLG_LINEAR_SCALE
        }
    };
    let gamma = hlg_system_gamma_bt2100(peak_nits);
    let scene = hlg_rgb.map(inv_oetf);
    let [kr, kg, kb] = BT2020_LUMA_WEIGHTS;
    let ys = (kr * scene[0] + kg * scene[1] + kb * scene[2]).max(0.0);
    if ys <= 0.0 {
        return [0.0; 3];
    }
    let white_norm = inv_oetf(HLG_DIFFUSE_WHITE_SIGNAL).powf(gamma);
    let ootf_gain = ys.powf(gamma - 1.0) / white_norm;
    scene.map(|c| c * ootf_gain)
}

/// Decodes one normalized `[0.0, 1.0]` ITU-R BT.2100 HLG channel to BT.2408 scene-linear (`75%` = `1.0`).
#[inline]
#[must_use]
pub fn decode_hlg_bt2408(hlg: f32) -> f32 {
    if !hlg.is_finite() {
        return 0.0;
    }
    let e = hlg.clamp(0.0, 1.0);
    let norm = if e <= HLG_CUT {
        (e * e) / HLG_LOW_DIVISOR
    } else {
        (((e - HLG_C) / HLG_A).exp() + HLG_B) * HLG_LINEAR_SCALE
    };
    norm * HLG_BT2408_DIFFUSE_WHITE_SCALE
}

/// Encodes one BT.2408 scene-linear `BT.2020` sample (`1.0` = diffuse white, `3.774` = peak) into HLG `[0.0, 1.0]`.
#[inline]
#[must_use]
pub fn encode_hlg_bt2408(linear_rec2020: f32) -> f32 {
    if !linear_rec2020.is_finite() || linear_rec2020 <= 0.0 {
        return 0.0;
    }
    let e = (linear_rec2020 / HLG_BT2408_DIFFUSE_WHITE_SCALE).clamp(0.0, 1.0);
    if e <= HLG_LINEAR_SCALE {
        (HLG_LOW_DIVISOR * e).sqrt()
    } else {
        (HLG_A * (HLG_HIGH_SCALE * e - HLG_B).max(HLG_LOG_EPS).ln() + HLG_C).clamp(0.0, 1.0)
    }
}

/// Decodes one `Apple Log` `[0.0, 1.0]` channel to linear `ITU-R BT.2020 (D65)`.
#[inline]
#[must_use]
pub fn decode_apple_log_channel(log_val: f32) -> f32 {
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

/// Encodes one linear `ITU-R BT.2020 (D65)` channel into `Apple Log` `[0.0, 1.0]`.
#[inline]
#[must_use]
pub fn encode_apple_log_channel(linear_rec2020: f32) -> f32 {
    if !linear_rec2020.is_finite() || linear_rec2020 < APPLE_LOG_R0 {
        return 0.0;
    }
    let r = linear_rec2020.max(0.0);
    if r < APPLE_LOG_CUT_LINEAR {
        let diff = r - APPLE_LOG_R0;
        (APPLE_LOG_C * diff * diff).clamp(0.0, 1.0)
    } else {
        (APPLE_LOG_GAMMA * (r + APPLE_LOG_BETA).log2() + APPLE_LOG_DELTA).clamp(0.0, 1.0)
    }
}

struct Srgb8RolledLut {
    bin_base: [u8; SRGB8_ROLLED_BINS],
    thresholds: [f32; SRGB8_LEVELS],
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 255.0] rounded f32 fits in u8"
)]
fn rolled_srgb_to_u8_ref(rolled: f32) -> u8 {
    (iec_61966_2_1_oetf(rolled) * 255.0).round() as u8
}

fn srgb8_rolled_lut() -> &'static Srgb8RolledLut {
    static LUT: OnceLock<Srgb8RolledLut> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut thresholds = [f32::INFINITY; SRGB8_LEVELS];
        let mut prev_bits = 0_u32;
        let one_bits = 1.0_f32.to_bits();
        for target in 1..=255_u8 {
            let (mut lo, mut hi) = (prev_bits, one_bits);
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                if rolled_srgb_to_u8_ref(f32::from_bits(mid)) >= target {
                    hi = mid;
                } else {
                    lo = mid + 1;
                }
            }
            thresholds[usize::from(target - 1)] = f32::from_bits(lo);
            prev_bits = lo;
        }
        let mut bin_base = [0_u8; SRGB8_ROLLED_BINS];
        for (bin, slot) in bin_base.iter_mut().enumerate() {
            #[expect(
                clippy::cast_precision_loss,
                reason = "bin 0..4096 fits exactly in f32"
            )]
            let r_min = (bin as f32) / SRGB8_ROLLED_BINS_F32;
            *slot = rolled_srgb_to_u8_ref(r_min);
        }
        Srgb8RolledLut {
            bin_base,
            thresholds,
        }
    })
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0, 4095] bin fits in usize"
)]
fn linear_srgb_lanes_to_u8(linear: f32x8, lut: &Srgb8RolledLut) -> [u8; LOG_SIMD_LANES] {
    let clamped = linear.max(f32x8::ZERO);
    let rolled = clamped / (f32x8::ONE + clamped);
    let bins = (rolled * f32x8::splat(SRGB8_ROLLED_BINS_F32)).to_array();
    let rolled_arr = rolled.to_array();
    std::array::from_fn(|lane| {
        let r = rolled_arr[lane];
        let bin = (bins[lane] as usize).min(SRGB8_ROLLED_MAX_BIN);
        let base = lut.bin_base[bin];
        base + u8::from(r >= lut.thresholds[usize::from(base)])
    })
}

/// Converts a scene-linear `sRGB` channel to 8-bit `sRGB` via `x / (1 + x)` + bit-exact O(1) OETF LUT.
#[inline]
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0, 4095] bin fits in usize"
)]
pub fn linear_srgb_channel_to_u8(linear: f32) -> u8 {
    if !linear.is_finite() || linear <= 0.0 {
        return 0;
    }
    let rolled = linear / (1.0 + linear);
    let lut = srgb8_rolled_lut();
    let bin = ((rolled * SRGB8_ROLLED_BINS_F32) as usize).min(SRGB8_ROLLED_MAX_BIN);
    let base = lut.bin_base[bin];
    base + u8::from(rolled >= lut.thresholds[usize::from(base)])
}

/// Encodes packed linear `sRGB` floats (`[R, G, B, ...]`) into 10-bit `[0..=1023]` `ACEScct AP1`.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 1023.0] rounded f32 fits in u16"
)]
pub fn encode_linear_srgb_to_aces_cct_10bit(linear_srgb: &[f32]) -> Vec<u16> {
    let pixels = linear_srgb.as_chunks::<RGB_CHANNELS>().0;
    let mut out = Vec::with_capacity(pixels.len() * RGB_CHANNELS);
    for &px in pixels {
        let cct = aces_cct_encode_rgb(srgb_linear_to_ap1(px));
        for ch in cct {
            out.push(
                ((ch.clamp(0.0, 1.0) * MAX_10BIT_VALUE_F32).round() as u16)
                    .min(MAX_10BIT_CODE_VALUE),
            );
        }
    }
    out
}

/// Encodes one unbounded `Linear Rec.2020 (D65)` pixel into 10-bit `[0..=1023]` log codes.
#[inline]
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 1023.0] rounded f32 fits in u16"
)]
pub fn encode_linear_rec2020_pixel_to_log_rgb10(
    rec2020: [f32; 3],
    transfer: LogTransferKind,
) -> [u16; 3] {
    let enc = match transfer {
        LogTransferKind::AcesCctAp1 => {
            aces_cct_encode_rgb(mul_mat3_rows(&REC2020_TO_AP1_MATRIX, rec2020))
        }
        LogTransferKind::Hlg10Bt2020 => rec2020.map(encode_hlg_bt2408),
        LogTransferKind::AppleLogBt2020 => rec2020.map(encode_apple_log_channel),
    };
    enc.map(|ch| {
        ((ch.clamp(0.0, 1.0) * MAX_10BIT_VALUE_F32).round() as u16).min(MAX_10BIT_CODE_VALUE)
    })
}

/// Encodes an unbounded `Linear Rec.2020 (D65)` plane into packed 10-bit `[0..=1023]` log codes.
#[must_use]
pub fn encode_linear_rec2020_to_log_10bit(
    linear_rec2020: &[[f32; 3]],
    transfer: LogTransferKind,
) -> Vec<u16> {
    let mut out = Vec::with_capacity(linear_rec2020.len().saturating_mul(RGB_CHANNELS));
    for &px in linear_rec2020 {
        out.extend_from_slice(&encode_linear_rec2020_pixel_to_log_rgb10(px, transfer));
    }
    out
}

/// Builds the 1024-entry 10-bit (`0..=1023`) inverse log transfer lookup table for `transfer`.
#[must_use]
pub fn build_log_decode_lut(transfer: LogTransferKind) -> LogDecodeLut {
    let mut lut = [0.0_f32; LOG_10BIT_LUT_LEN];
    for (code, slot) in lut.iter_mut().enumerate() {
        #[expect(
            clippy::cast_precision_loss,
            reason = "code 0..=1023 fits exactly in f32"
        )]
        let norm = (code as f32) / MAX_10BIT_VALUE_F32;
        *slot = match transfer {
            LogTransferKind::AcesCctAp1 => aces_cct_decode(norm),
            LogTransferKind::Hlg10Bt2020 => decode_hlg_bt2408(norm),
            LogTransferKind::AppleLogBt2020 => decode_apple_log_channel(norm),
        };
    }
    lut
}

/// Returns the cached process-wide 1024-entry inverse transfer LUT for `transfer`.
#[must_use]
pub fn log_decode_lut(transfer: LogTransferKind) -> &'static LogDecodeLut {
    static ACES: OnceLock<LogDecodeLut> = OnceLock::new();
    static HLG: OnceLock<LogDecodeLut> = OnceLock::new();
    static APPLE: OnceLock<LogDecodeLut> = OnceLock::new();
    match transfer {
        LogTransferKind::AcesCctAp1 => {
            ACES.get_or_init(|| build_log_decode_lut(LogTransferKind::AcesCctAp1))
        }
        LogTransferKind::Hlg10Bt2020 => {
            HLG.get_or_init(|| build_log_decode_lut(LogTransferKind::Hlg10Bt2020))
        }
        LogTransferKind::AppleLogBt2020 => {
            APPLE.get_or_init(|| build_log_decode_lut(LogTransferKind::AppleLogBt2020))
        }
    }
}

/// Decodes one 10-bit Log RGB pixel to 8-bit display-referred `sRGB`.
#[inline]
#[must_use]
pub fn decode_log_rgb10_pixel_to_srgb8(
    pixel: [u16; 3],
    transfer: LogTransferKind,
    lut: &LogDecodeLut,
) -> [u8; 3] {
    let d = pixel.map(|c| lut[usize::from(c.min(MAX_10BIT_CODE_VALUE))]);
    let srgb_lin = match transfer {
        LogTransferKind::AcesCctAp1 => ap1_to_srgb_linear(d),
        LogTransferKind::Hlg10Bt2020 | LogTransferKind::AppleLogBt2020 => {
            let m = &BT2020_LINEAR_TO_SRGB_MATRIX;
            [
                m[0] * d[0] + m[1] * d[1] + m[2] * d[2],
                m[3] * d[0] + m[4] * d[1] + m[5] * d[2],
                m[6] * d[0] + m[7] * d[1] + m[8] * d[2],
            ]
        }
    };
    srgb_lin.map(linear_srgb_channel_to_u8)
}

/// Transforms 8 lanes of decoded linear primaries (`AP1` or `BT.2020`) to 8-bit display `sRGB`.
#[inline]
#[must_use]
pub fn decode_log_linear_lanes_to_srgb8(
    r_lin: f32x8,
    g_lin: f32x8,
    b_lin: f32x8,
    transfer: LogTransferKind,
) -> [[u8; 3]; 8] {
    let m = match transfer {
        LogTransferKind::AcesCctAp1 => &AP1_TO_SRGB_LINEAR_MATRIX,
        LogTransferKind::Hlg10Bt2020 | LogTransferKind::AppleLogBt2020 => {
            &BT2020_LINEAR_TO_SRGB_MATRIX
        }
    };
    let sr = f32x8::splat(m[0]) * r_lin + f32x8::splat(m[1]) * g_lin + f32x8::splat(m[2]) * b_lin;
    let sg = f32x8::splat(m[3]) * r_lin + f32x8::splat(m[4]) * g_lin + f32x8::splat(m[5]) * b_lin;
    let sb = f32x8::splat(m[6]) * r_lin + f32x8::splat(m[7]) * g_lin + f32x8::splat(m[8]) * b_lin;
    let lut = srgb8_rolled_lut();
    let (ru, gu, bu) = (
        linear_srgb_lanes_to_u8(sr, lut),
        linear_srgb_lanes_to_u8(sg, lut),
        linear_srgb_lanes_to_u8(sb, lut),
    );
    std::array::from_fn(|lane| [ru[lane], gu[lane], bu[lane]])
}

/// Decodes one 10-bit Log RGB pixel into unbounded `Linear Rec.2020 (D65)`.
#[inline]
#[must_use]
pub fn decode_log_rgb10_pixel_to_linear_rec2020(
    pixel: [u16; 3],
    transfer: LogTransferKind,
    lut: &LogDecodeLut,
) -> [f32; 3] {
    let d = pixel.map(|c| lut[usize::from(c.min(MAX_10BIT_CODE_VALUE))]);
    match transfer {
        LogTransferKind::AcesCctAp1 => mul_mat3_rows(&AP1_TO_REC2020_MATRIX, d),
        LogTransferKind::Hlg10Bt2020 | LogTransferKind::AppleLogBt2020 => d,
    }
}

/// Transforms 8 lanes of decoded linear primaries into unbounded `Linear Rec.2020 (D65)` (`f32x8`).
#[inline]
#[must_use]
pub fn decode_log_linear_lanes_to_linear_rec2020(
    r_lin: f32x8,
    g_lin: f32x8,
    b_lin: f32x8,
    transfer: LogTransferKind,
) -> [[f32; 3]; 8] {
    let (rr, rg, rb) = match transfer {
        LogTransferKind::AcesCctAp1 => {
            let m = &AP1_TO_REC2020_MATRIX;
            let or = f32x8::splat(m[0][0]) * r_lin
                + f32x8::splat(m[0][1]) * g_lin
                + f32x8::splat(m[0][2]) * b_lin;
            let og = f32x8::splat(m[1][0]) * r_lin
                + f32x8::splat(m[1][1]) * g_lin
                + f32x8::splat(m[1][2]) * b_lin;
            let ob = f32x8::splat(m[2][0]) * r_lin
                + f32x8::splat(m[2][1]) * g_lin
                + f32x8::splat(m[2][2]) * b_lin;
            (or.to_array(), og.to_array(), ob.to_array())
        }
        LogTransferKind::Hlg10Bt2020 | LogTransferKind::AppleLogBt2020 => {
            (r_lin.to_array(), g_lin.to_array(), b_lin.to_array())
        }
    };
    std::array::from_fn(|lane| [rr[lane], rg[lane], rb[lane]])
}

/// Decodes 8 10-bit Log RGB pixels into unbounded `Linear Rec.2020 (D65)` using `f32x8` SIMD.
#[inline]
#[must_use]
pub fn decode_log_rgb10_block_to_linear_rec2020(
    pixels: &[[u16; 3]; 8],
    transfer: LogTransferKind,
    lut: &LogDecodeLut,
) -> [[f32; 3]; 8] {
    let rl = f32x8::from(pixels.map(|[r, _, _]| lut[usize::from(r.min(MAX_10BIT_CODE_VALUE))]));
    let gl = f32x8::from(pixels.map(|[_, g, _]| lut[usize::from(g.min(MAX_10BIT_CODE_VALUE))]));
    let bl = f32x8::from(pixels.map(|[_, _, b]| lut[usize::from(b.min(MAX_10BIT_CODE_VALUE))]));
    decode_log_linear_lanes_to_linear_rec2020(rl, gl, bl, transfer)
}

/// Decodes 8 10-bit Log RGB pixels into 8-bit display `sRGB` using `f32x8` SIMD.
#[inline]
#[must_use]
pub fn decode_log_rgb10_block_to_srgb8(
    pixels: &[[u16; 3]; 8],
    transfer: LogTransferKind,
    lut: &LogDecodeLut,
) -> [[u8; 3]; 8] {
    let rl = f32x8::from(pixels.map(|[r, _, _]| lut[usize::from(r.min(MAX_10BIT_CODE_VALUE))]));
    let gl = f32x8::from(pixels.map(|[_, g, _]| lut[usize::from(g.min(MAX_10BIT_CODE_VALUE))]));
    let bl = f32x8::from(pixels.map(|[_, _, b]| lut[usize::from(b.min(MAX_10BIT_CODE_VALUE))]));
    decode_log_linear_lanes_to_srgb8(rl, gl, bl, transfer)
}

fn validate_log_rgb10_frame(
    log_rgb10: &[u16],
    width: u32,
    height: u32,
) -> Result<(usize, usize), YuvLogError> {
    if width == 0 || height == 0 {
        return Err(YuvLogError::InvalidDimensions(format!(
            "log video frame dimensions must be > 0, got {width}x{height}"
        )));
    }
    let (pixel_count, expected) = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(RGB_CHANNELS).map(|e| (px, e)))
        .ok_or_else(|| {
            YuvLogError::InvalidDimensions(format!(
                "log frame dimensions overflow: {width}x{height}"
            ))
        })?;
    if log_rgb10.len() != expected {
        return Err(YuvLogError::BufferMismatch(format!(
            "10-bit log frame sample count mismatch: got {}, expected {expected}",
            log_rgb10.len()
        )));
    }
    if let Some(&bad) = log_rgb10.iter().find(|&&v| v > MAX_10BIT_CODE_VALUE) {
        return Err(YuvLogError::SampleOutOfRange(format!(
            "10-bit log sample out of range 0..={MAX_10BIT_CODE_VALUE}: {bad}"
        )));
    }
    Ok((pixel_count, expected))
}

/// Decodes a 10-bit Log RGB frame into unbounded `Linear Rec.2020 (D65)` via `f32x8` SIMD + Rayon.
///
/// # Errors
///
/// Returns [`YuvLogError`] if dimensions are zero, sample count mismatches, or any sample exceeds
/// `1023`.
pub fn decode_log_frame_10bit_into_linear_rec2020(
    log_rgb10: &[u16],
    width: u32,
    height: u32,
    transfer: LogTransferKind,
    out_linear_rec2020: &mut Vec<[f32; 3]>,
) -> Result<(), YuvLogError> {
    let (pixel_count, _) = validate_log_rgb10_frame(log_rgb10, width, height)?;
    let lut = log_decode_lut(transfer);
    out_linear_rec2020.resize(pixel_count, [0.0; RGB_CHANNELS]);
    let src_pixels = log_rgb10.as_chunks::<RGB_CHANNELS>().0;
    let (dst_blocks, dst_rem) = out_linear_rec2020.as_chunks_mut::<LOG_SIMD_LANES>();
    let (src_blocks, src_rem) = src_pixels.as_chunks::<LOG_SIMD_LANES>();

    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if dst_blocks.len() >= MIN_PARALLEL_LOG_BLOCKS {
        use rayon::prelude::*;
        dst_blocks
            .par_iter_mut()
            .zip(src_blocks.par_iter())
            .with_min_len(MIN_PARALLEL_LOG_BLOCKS)
            .for_each(|(d, s)| *d = decode_log_rgb10_block_to_linear_rec2020(s, transfer, lut));
    } else {
        for (d, s) in dst_blocks.iter_mut().zip(src_blocks.iter()) {
            *d = decode_log_rgb10_block_to_linear_rec2020(s, transfer, lut);
        }
    }
    #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
    for (d, s) in dst_blocks.iter_mut().zip(src_blocks.iter()) {
        *d = decode_log_rgb10_block_to_linear_rec2020(s, transfer, lut);
    }
    for (d, &s) in dst_rem.iter_mut().zip(src_rem.iter()) {
        *d = decode_log_rgb10_pixel_to_linear_rec2020(s, transfer, lut);
    }
    Ok(())
}

/// Decodes a 10-bit Log RGB frame into 8-bit display-referred `sRGB` via `f32x8` SIMD + Rayon.
///
/// # Errors
///
/// Returns [`YuvLogError`] if dimensions are zero, sample count mismatches, or any sample exceeds
/// `1023`.
pub fn decode_log_frame_10bit_into_srgb8(
    log_rgb10: &[u16],
    width: u32,
    height: u32,
    transfer: LogTransferKind,
    out_srgb8: &mut Vec<u8>,
) -> Result<(), YuvLogError> {
    let (_, expected_bytes) = validate_log_rgb10_frame(log_rgb10, width, height)?;
    let lut = log_decode_lut(transfer);
    out_srgb8.resize(expected_bytes, 0);
    let src_pixels = log_rgb10.as_chunks::<RGB_CHANNELS>().0;
    let dst_pixels = out_srgb8.as_chunks_mut::<RGB_CHANNELS>().0;
    let (dst_blocks, dst_rem) = dst_pixels.as_chunks_mut::<LOG_SIMD_LANES>();
    let (src_blocks, src_rem) = src_pixels.as_chunks::<LOG_SIMD_LANES>();

    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if dst_blocks.len() >= MIN_PARALLEL_LOG_BLOCKS {
        use rayon::prelude::*;
        dst_blocks
            .par_iter_mut()
            .zip(src_blocks.par_iter())
            .with_min_len(MIN_PARALLEL_LOG_BLOCKS)
            .for_each(|(d, s)| *d = decode_log_rgb10_block_to_srgb8(s, transfer, lut));
    } else {
        for (d, s) in dst_blocks.iter_mut().zip(src_blocks.iter()) {
            *d = decode_log_rgb10_block_to_srgb8(s, transfer, lut);
        }
    }
    #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
    for (d, s) in dst_blocks.iter_mut().zip(src_blocks.iter()) {
        *d = decode_log_rgb10_block_to_srgb8(s, transfer, lut);
    }
    for (d, &s) in dst_rem.iter_mut().zip(src_rem.iter()) {
        *d = decode_log_rgb10_pixel_to_srgb8(s, transfer, lut);
    }
    Ok(())
}

/// Allocates and returns a decoded 8-bit `sRGB` frame from packed 10-bit Log RGB samples.
///
/// # Errors
///
/// Returns [`YuvLogError`] if dimensions are zero, sample count mismatches, or any sample exceeds
/// `1023`.
pub fn decode_log_frame_10bit_to_srgb8(
    log_rgb10: &[u16],
    width: u32,
    height: u32,
    transfer: LogTransferKind,
) -> Result<Vec<u8>, YuvLogError> {
    let mut out = Vec::new();
    decode_log_frame_10bit_into_srgb8(log_rgb10, width, height, transfer, &mut out)?;
    Ok(out)
}

/// Fills `out_rgba` with an `edge^3` `RGBA32F` lattice mapping Log `[0..=1]` to display `sRGB`.
///
/// # Errors
///
/// Returns [`YuvLogError`] if `edge` is outside `2..=65` or `out_rgba.len() != edge^3 * 4`.
pub fn fill_log_display_cube_rgba(
    transfer: LogTransferKind,
    edge: usize,
    out_rgba: &mut [f32],
) -> Result<(), YuvLogError> {
    if !(MIN_LOG_DISPLAY_CUBE_EDGE..=MAX_LOG_DISPLAY_CUBE_EDGE).contains(&edge) {
        return Err(YuvLogError::InvalidDimensions(format!(
            "Log display cube edge {edge} is outside {MIN_LOG_DISPLAY_CUBE_EDGE}..={MAX_LOG_DISPLAY_CUBE_EDGE}"
        )));
    }
    let expected = edge * edge * edge * LOG_DISPLAY_CUBE_CHANNELS;
    if out_rgba.len() != expected {
        return Err(YuvLogError::BufferMismatch(format!(
            "Log display cube needs {expected} floats, got {}",
            out_rgba.len()
        )));
    }
    let lut = log_decode_lut(transfer);
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "lattice index < 65 is exact in f32 and code is clamped to 0..=1023"
    )]
    let code_at = |idx: usize| -> u16 {
        (((idx as f32) / ((edge - 1) as f32)) * MAX_10BIT_VALUE_F32)
            .round()
            .clamp(0.0, MAX_10BIT_VALUE_F32) as u16
    };
    for (idx, entry) in out_rgba
        .as_chunks_mut::<LOG_DISPLAY_CUBE_CHANNELS>()
        .0
        .iter_mut()
        .enumerate()
    {
        let srgb = decode_log_rgb10_pixel_to_srgb8(
            [
                code_at(idx % edge),
                code_at((idx / edge) % edge),
                code_at(idx / (edge * edge)),
            ],
            transfer,
            lut,
        );
        *entry = [
            f32::from(srgb[0]) / 255.0,
            f32::from(srgb[1]) / 255.0,
            f32::from(srgb[2]) / 255.0,
            1.0,
        ];
    }
    Ok(())
}
