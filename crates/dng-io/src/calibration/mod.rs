//! Adobe DNG 1.7.1.0 dual-illuminant color calibration solver (warmer-first canonicalization,
//! 8-step fixed-point `McCamy` mired iteration, `ForwardMatrix1/2`, `ColorMatrix1/2`,
//! `CameraCalibration1/2`, `AnalogBalance`), Li et al. (2017) CIE `CAT16` chromatic adaptation,
//! smooth CIE Planckian/Daylight locus `Temperature`/`Tint`, and 3-channel Poisson-Gaussian
//! `NoiseProfile` (`0xC761`) modeling.

mod locus;
mod noise;
mod sensor_geometry;
mod spectral_rbf;

use locus::xy_to_unit_y_xyz;
pub use locus::{
    cat16_adaptation_xyz_matrix, cie_illuminant_xy_from_temp_and_tint,
    fuse_user_wb_cat16_into_color_matrix_4x4, user_wb_cat16_rec2020_matrix,
};
pub use noise::{
    CameraNoiseProfile, DngNoiseModel, ENV_FILMIC_NPROF_DIR, NPROF_FILE_EXTENSION,
    NPROF_SCHEMA_VERSION, NprofLookupOutcome, lookup_camera_noise_profile,
    lookup_camera_noise_profile_in_dir, lookup_camera_noise_profile_in_dir_with_diagnostics,
    nprof_cache_dir, nprof_filename, save_camera_noise_profile, save_camera_noise_profile_to_dir,
};
pub use sensor_geometry::{
    ANALOG_BALANCE_CHANNEL_COUNT, ANALOG_BALANCE_RATIONAL_INT_COUNT, BLACK_LEVEL_CHANNEL_COUNT,
    CALIBRATION_MATRIX_DIM, CALIBRATION_MATRIX_LEN, DEFAULT_FALLBACK_BLACK_LEVEL, DngDefaultCrop,
    INTRINSIC_ELEMENT_COUNT, LEGACY_RADIAL_DISTORTION_ELEMENT_COUNT, LENS_DISTORTION_ELEMENT_COUNT,
    MAX_HOT_PIXEL_COUNT, ResolvedDngLensGeometry, SRATIONAL_MATRIX_INT_COUNT, SRATIONAL_SCALE,
    SensorLensCalibrationSource, SensorPixelRect, are_dimensions_same_readout_tier,
    compose_calibration_and_color_matrix_srational, map_hot_pixels_to_raw_buffer,
    normalize_distortion_coefficients, pack_analog_balance_rational, resolve_default_crop,
    resolve_sensor_black_levels, resolve_sensor_lens_geometry, validate_srational_3x3,
};
pub use spectral_rbf::{
    ColorReferencePatch, DEFAULT_RBF_RIDGE_LAMBDA, MAX_SPECTRAL_RBF_PATCHES,
    SpectralRbfCalibration, guard_out_of_locus_rec2020, guard_out_of_locus_rec2020_in_place_simd,
};

use crate::{opcodes_lens::DngStage3LensSpec, types::DngOrientation};

/// DNG `CalibrationIlluminant` tag code for CIE Standard Light A (`2856 K`).
pub const ILLUMINANT_STD_A: u32 = 17;
/// DNG `CalibrationIlluminant` tag code for CIE Standard Illuminant D65 (`6504 K`).
pub const ILLUMINANT_D65: u32 = 21;
/// DNG `CalibrationIlluminant` tag code for CIE Standard Illuminant D50 (`5003 K`).
pub const ILLUMINANT_D50: u32 = 23;

/// Sentinel marker stored in `xyz_to_cam[3][2]` when rows `0..3` hold precomputed `Camera -> sRGB`.
pub const PRECOMPUTED_CAM_TO_SRGB_MARKER: f32 = 1.0;
/// Sentinel marker stored in `xyz_to_cam[3][2]` indicating a `D50`-referenced `xyz_to_cam` matrix.
pub const ILLUMINANT_D50_MARKER: f32 = 2.0;
/// Sentinel marker stored in `xyz_to_cam[3][2]` indicating a `D65`-referenced `xyz_to_cam` matrix.
pub const ILLUMINANT_D65_MARKER: f32 = 3.0;
/// Minimum clamped `BaselineExposure` (`0xC62A`) EV applied by [`solve_dng_color_calibration`].
pub const MIN_BASELINE_EXPOSURE_EV: f32 = -12.0;
/// Maximum clamped `BaselineExposure` (`0xC62A`) EV applied by [`solve_dng_color_calibration`].
pub const MAX_BASELINE_EXPOSURE_EV: f32 = 12.0;
/// ISO 12232 `S_sat -> S_sos` headroom baseline exposure (`+0.45 EV`, `2^0.45 ≈ 1.366×`) applied to
/// proprietary non-DNG camera vendor RAWs (`.orf`, `.arw`, `.nef`, `.rw2`, `.cr2`, TIFF/EP CFA)
/// when no explicit `BaselineExposure` (`0xC62A`) tag is present and `Make` is non-empty.
pub const VENDOR_RAW_DEFAULT_BASELINE_EXPOSURE_EV: f32 = 0.45;

/// CIE Standard Illuminant D50 (`Y = 1.0`) XYZ white point (ICC/DNG PCS).
pub const CIE_D50_WHITE_XYZ: [f32; 3] = [0.964_22, 1.000_00, 0.825_21];
/// CIE Standard Illuminant D65 (`x = 0.3127, y = 0.3290, Y = 1.0`) XYZ white point.
pub const CIE_D65_WHITE_XYZ: [f32; 3] = [0.950_455_9, 1.000_000_0, 1.089_057_8];
/// CIE Standard Illuminant D65 table white point for `illuminant_white_xyz`.
pub const D65_TABLE_WHITE_XYZ: [f32; 3] = [0.950_47, 1.000_00, 1.088_83];
/// CIE Standard Illuminant A (`2856 K`, `Y = 1.0`) XYZ white point.
pub const CIE_STD_A_WHITE_XYZ: [f32; 3] = [1.098_50, 1.000_00, 0.355_85];

/// Li et al. (2017) CIE `CAT16` forward `XYZ -> LMS` chromatic adaptation matrix.
pub const CAT16_M: [[f32; 3]; 3] = [
    [0.401_288, 0.650_173, -0.051_461],
    [-0.250_268, 1.204_414, 0.045_854],
    [-0.002_079, 0.048_952, 0.953_127],
];

/// Exact `3×3` inverse of [`CAT16_M`] (`LMS -> XYZ`).
pub const CAT16_M_INV: [[f32; 3]; 3] = [
    [1.862_067_9, -1.011_254_6, 0.149_186_8],
    [0.387_526_5, 0.621_447_4, -0.008_974_0],
    [-0.015_841_5, -0.034_122_9, 1.049_964_4],
];

/// IEC 61966-2-1 linear sRGB (`D65`) to CIE XYZ (`D65`) matrix (also `rawloader`'s default fallback).
pub const RAWLOADER_DEFAULT_XYZ_TO_CAM: [[f32; 3]; 3] = [
    [0.412_453, 0.357_580, 0.180_423],
    [0.212_671, 0.715_160, 0.072_169],
    [0.019_334, 0.119_193, 0.950_227],
];

/// Bradford-adapted linear sRGB (`D65`) to CIE XYZ (`D50` PCS) `3×3` matrix.
pub const SRGB_TO_XYZ_D50: [[f32; 3]; 3] = [
    [0.436_074_7, 0.385_064_9, 0.143_080_4],
    [0.222_504_5, 0.716_878_6, 0.060_616_9],
    [0.013_932_2, 0.097_104_5, 0.714_173_3],
];

/// Bradford-adapted CIE XYZ (`D50` PCS) to linear sRGB (`D65`) `3×3` matrix.
pub const XYZ_D50_TO_SRGB: [[f32; 3]; 3] = [
    [3.133_856, -1.616_866_7, -0.490_614_6],
    [-0.978_768_4, 1.916_141_5, 0.033_454],
    [0.071_945_3, -0.228_991_4, 1.405_242_7],
];

/// Bradford-adapted CIE XYZ (`D50` PCS) to linear ITU-R BT.2020 (`D65`) `3×3` matrix.
pub const XYZ_D50_TO_REC2020_D65: [[f32; 3]; 3] = [
    [1.647_275_5, -0.393_602_3, -0.235_980_7],
    [-0.682_618_5, 1.647_618, 0.012_816_5],
    [0.029_662_7, -0.062_916_7, 1.253_396_5],
];

/// CIE XYZ (`D65`) to linear ITU-R BT.2020 (`D65`) `3×3` matrix.
pub const XYZ_D65_TO_REC2020: [[f32; 3]; 3] = [
    [1.716_651_2, -0.355_670_8, -0.253_366_3],
    [-0.666_684_4, 1.616_481_2, 0.015_768_5],
    [0.017_639_9, -0.042_770_6, 0.942_103_1],
];

/// Linear ITU-R BT.2020 (`D65`) to CIE XYZ (`D65`) `3×3` matrix.
pub const REC2020_TO_XYZ_D65: [[f32; 3]; 3] = [
    [0.636_958, 0.144_616_9, 0.168_881],
    [0.262_700_2, 0.677_998_1, 0.059_301_7],
    [0.0, 0.028_072_7, 1.060_985_1],
];

/// CIE XYZ (`D65`) to linear IEC 61966-2-1 sRGB (`D65`) `3×3` matrix.
pub const XYZ_D65_TO_SRGB: [[f32; 3]; 3] = [
    [3.240_454_2, -1.537_138_5, -0.498_531_4],
    [-0.969_266, 1.876_010_8, 0.041_556],
    [0.055_643_4, -0.204_025_9, 1.057_225_2],
];

/// Linear IEC 61966-2-1 sRGB (`D65`) to linear ITU-R BT.2020 (`D65`) `3×3` matrix.
pub const SRGB_TO_REC2020: [[f32; 3]; 3] = [
    [0.627_403_9, 0.329_283, 0.043_313_1],
    [0.069_097_3, 0.919_540_4, 0.011_362_3],
    [0.016_391_4, 0.088_013_3, 0.895_595_3],
];

pub(super) const IDENTITY_MAT3: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
const DET_EPSILON: f32 = 1.0e-6;
const D65_INIT_XY: [f32; 2] = [0.312_7, 0.329_0];
const MCCAMY_X_EPICENTER: f32 = 0.332_0;
const MCCAMY_Y_EPICENTER: f32 = 0.185_8;
const MCCAMY_C3: f32 = 449.0;
const MCCAMY_C2: f32 = 3_525.0;
const MCCAMY_C1: f32 = 6_823.3;
const MCCAMY_C0: f32 = 5_520.33;
const MIRED_NUMERATOR_KELVIN: f32 = 1_000_000.0;
const MCCAMY_MIRED_SOLVER_ITERATIONS: usize = 8;
const MIN_SOLVER_CCT_K: f32 = 1_500.0;
const MAX_SOLVER_CCT_K: f32 = 50_000.0;
const WB_GAIN_IDENTITY: f32 = 1.0;
const WB_GAIN_MAX: f32 = 8.0;
const REF_NEUTRAL_EPS: f32 = 1.0e-5;

/// Multiplies two row-major `3×3` matrices (`a * b`).
#[inline]
#[must_use]
pub fn mat3_mul(a: &[[f32; 3]; 3], b: &[[f32; 3]; 3]) -> [[f32; 3]; 3] {
    std::array::from_fn(|r| {
        std::array::from_fn(|c| a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c])
    })
}

/// Multiplies a row-major `3×3` matrix by a 3-vector (`m * v`).
#[inline]
#[must_use]
pub fn mat3_vec3(m: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

/// Normalizes each row of `mat` to sum to `1.0`, returning `false` if any row sum is degenerate.
pub fn normalize_rows_to_unit_sum(mat: &mut [[f32; 3]; 3]) -> bool {
    normalize_rows_to_target(mat, [1.0; 3])
}

fn normalize_rows_to_target(mat: &mut [[f32; 3]; 3], targets: [f32; 3]) -> bool {
    for (row, target) in mat.iter_mut().zip(targets) {
        let sum: f32 = row.iter().sum();
        if !sum.is_finite() || sum.abs() <= 1.0e-5 {
            return false;
        }
        let scale = target / sum;
        for val in row.iter_mut() {
            *val *= scale;
        }
    }
    true
}

/// Computes the exact inverse of a `3×3` matrix, or `None` when singular (`|det| <= 1e-6`).
#[must_use]
pub fn invert_mat3(m: &[[f32; 3]; 3]) -> Option<[[f32; 3]; 3]> {
    let [[m00, m01, m02], [m10, m11, m12], [m20, m21, m22]] = *m;
    let c00 = m11 * m22 - m12 * m21;
    let c01 = m12 * m20 - m10 * m22;
    let c02 = m10 * m21 - m11 * m20;
    let det = m00 * c00 + m01 * c01 + m02 * c02;
    if !det.is_finite() || det.abs() <= DET_EPSILON {
        return None;
    }
    let s = 1.0 / det;
    Some([
        [
            c00 * s,
            (m02 * m21 - m01 * m22) * s,
            (m01 * m12 - m02 * m11) * s,
        ],
        [
            c01 * s,
            (m00 * m22 - m02 * m20) * s,
            (m02 * m10 - m00 * m12) * s,
        ],
        [
            c02 * s,
            (m01 * m20 - m00 * m21) * s,
            (m00 * m11 - m01 * m10) * s,
        ],
    ])
}

/// Linearly blends two `3×3` matrices (`g * m1 + (1 - g) * m2` with `g` clamped to `[0, 1]`).
#[inline]
#[must_use]
pub fn blend_mat3(m1: &[[f32; 3]; 3], m2: &[[f32; 3]; 3], g_first: f32) -> [[f32; 3]; 3] {
    let w1 = g_first.clamp(0.0, 1.0);
    let w2 = 1.0 - w1;
    std::array::from_fn(|r| std::array::from_fn(|c| w1 * m1[r][c] + w2 * m2[r][c]))
}

const fn illuminant_spec(code: u32) -> ([f32; 3], f32) {
    match code {
        3 | 16 | 17 => (CIE_STD_A_WHITE_XYZ, 2_856.0),
        24 => ([1.058_70, 1.000_00, 0.435_70], 3_200.0),
        15 => ([1.037_54, 1.000_00, 0.498_61], 3_500.0),
        2 | 14 => ([0.991_87, 1.000_00, 0.673_95], 4_200.0),
        18 => ([0.990_93, 1.000_00, 0.853_13], 4_874.0),
        13 | 23 => (CIE_D50_WHITE_XYZ, 5_003.0),
        1 | 4 | 9 | 20 => ([0.956_82, 1.000_00, 0.921_49], 5_503.0),
        19 => ([0.980_74, 1.000_00, 1.182_32], 6_774.0),
        11 | 22 => ([0.949_72, 1.000_00, 1.226_38], 7_504.0),
        _ => (D65_TABLE_WHITE_XYZ, 6_504.0),
    }
}

/// Returns CIE XYZ (`Y = 1.0`) white point for a DNG `CalibrationIlluminant` code.
#[must_use]
pub const fn illuminant_white_xyz(code: u32) -> [f32; 3] {
    illuminant_spec(code).0
}

/// Returns approximate correlated color temperature (Kelvin) for a DNG `CalibrationIlluminant` code.
#[must_use]
pub const fn illuminant_cct_kelvin(code: u32) -> f32 {
    illuminant_spec(code).1
}

/// Evaluates `McCamy`'s (1992) correlated color temperature (Kelvin) from CIE 1931 `(x, y)`.
#[inline]
#[must_use]
pub fn mccamy_cct_from_xy([x, y]: [f32; 2]) -> f32 {
    let denom = MCCAMY_Y_EPICENTER - y;
    let safe = if denom.abs() < 1.0e-5 {
        if denom >= 0.0 { 1.0e-5 } else { -1.0e-5 }
    } else {
        denom
    };
    let n = (x - MCCAMY_X_EPICENTER) / safe;
    (((MCCAMY_C3 * n + MCCAMY_C2) * n + MCCAMY_C1) * n + MCCAMY_C0)
        .clamp(MIN_SOLVER_CCT_K, MAX_SOLVER_CCT_K)
}

/// Evaluates the DNG 1.7.1.0 mired dual-illuminant blend weight `g(T)` in `[0, 1]`.
#[inline]
#[must_use]
pub fn mired_blend_weight_g(cct_k: f32, cct_1_k: f32, cct_2_k: f32) -> f32 {
    let m1 = MIRED_NUMERATOR_KELVIN / cct_1_k.max(MIN_SOLVER_CCT_K);
    let m2 = MIRED_NUMERATOR_KELVIN / cct_2_k.max(MIN_SOLVER_CCT_K);
    let m = MIRED_NUMERATOR_KELVIN / cct_k.clamp(MIN_SOLVER_CCT_K, MAX_SOLVER_CCT_K);
    let denom = m1 - m2;
    if denom.abs() <= 1.0e-4 {
        0.5
    } else {
        ((m - m2) / denom).clamp(0.0, 1.0)
    }
}

/// Raw DNG calibration tag inputs for [`solve_dng_color_calibration`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DngCalibrationInput {
    /// `CalibrationIlluminant1` (`0xC65A`).
    pub calib_illum_1: Option<u32>,
    /// `CalibrationIlluminant2` (`0xC65B`).
    pub calib_illum_2: Option<u32>,
    /// `ColorMatrix1` (`0xC621`, `XYZ -> Camera`).
    pub color_matrix_1: Option<[[f32; 3]; 3]>,
    /// `ColorMatrix2` (`0xC622`, `XYZ -> Camera`).
    pub color_matrix_2: Option<[[f32; 3]; 3]>,
    /// `ForwardMatrix1` (`0xC714`, white-balanced `Camera -> XYZ D50`).
    pub forward_matrix_1: Option<[[f32; 3]; 3]>,
    /// `ForwardMatrix2` (`0xC715`, white-balanced `Camera -> XYZ D50`).
    pub forward_matrix_2: Option<[[f32; 3]; 3]>,
    /// `CameraCalibration1` (`0xC623`).
    pub camera_calib_1: Option<[[f32; 3]; 3]>,
    /// `CameraCalibration2` (`0xC624`).
    pub camera_calib_2: Option<[[f32; 3]; 3]>,
    /// `AnalogBalance` (`0xC627`).
    pub analog_balance: Option<[f32; 3]>,
    /// `AsShotNeutral` (`0xC628`).
    pub as_shot_neutral: Option<[f32; 3]>,
    /// `AsShotWhiteXY` (`0xC629`).
    pub as_shot_white_xy: Option<[f32; 2]>,
    /// `BaselineExposure` (`0xC62A`) in EV stops.
    pub baseline_exposure_ev: Option<f32>,
    /// Optional fallback `[R, G, B, _]` WB multipliers when neither `AsShotNeutral` nor `AsShotWhiteXY` is set.
    pub fallback_wb_coeffs: [f32; 4],
}

/// Per-frame radiometric acquisition exposure parameters embedded directly on [`DngColorCalibration`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DngRadiometricExposure {
    /// Sensor ISO sensitivity (`> 0.0`).
    pub iso: f32,
    /// Shutter integration duration in seconds (`> 0.0`).
    pub exposure_time_s: f32,
    /// Lens aperture f-number (`> 0.0`).
    pub f_number: f32,
}

/// Solved DNG color calibration (`AsShot` chromaticity, WB gains, `Camera -> XYZ D50 / Rec.2020 / sRGB`,
/// plus embedded radiometric exposure, source orientation, HDR headroom, and Stage-3 lens opcodes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DngColorCalibration {
    /// Converged `AsShot` CIE 1931 `(x, y)` illuminant chromaticity.
    pub shot_xy: [f32; 2],
    /// Converged `AsShot` `McCamy` correlated color temperature in Kelvin.
    pub shot_cct_kelvin: f32,
    /// Dual-illuminant mired interpolation weight `g` in `[0.0, 1.0]`.
    pub mired_weight_g: f32,
    /// Normalized `[R, G, B]` white-balance multipliers (`>= 1.0`).
    pub wb_gains: [f32; 3],
    /// Un-white-balanced `[R, G, B]` camera neutral vector in native sensor space.
    pub camera_neutral: [f32; 3],
    /// Clamped `BaselineExposure` EV offset.
    pub baseline_exposure_ev: f32,
    /// Linear gain `2^baseline_exposure_ev`.
    pub baseline_exposure_gain: f32,
    /// Full DNG 1.7.1.0 §6 un-white-balanced `Camera -> CIE XYZ (D50)` matrix (`FM * D * (AB * CC)^-1`).
    pub raw_cam_to_xyz_d50: [[f32; 3]; 3],
    /// White-balanced `Camera -> CIE XYZ (D50)` matrix (expects input pre-scaled by `wb_gains`).
    pub cam_to_xyz_d50: [[f32; 3]; 3],
    /// White-balanced `Camera -> Linear Rec.2020 (D65)` matrix (unit row sums).
    pub cam_to_rec2020_d65: [[f32; 3]; 3],
    /// White-balanced `Camera -> Linear sRGB (D65)` matrix (unit row sums).
    pub cam_to_srgb_d65: [[f32; 3]; 3],
    /// `true` when derived from real camera `ForwardMatrix` or `ColorMatrix` tags.
    pub has_camera_matrix: bool,
    /// Optional embedded radiometric exposure (`ISO`, `t`, `N`) carried by scene-linear payloads.
    pub radiometric_exposure: Option<DngRadiometricExposure>,
    /// Embedded source DNG `Orientation` (`TopLeft` when unspecified).
    pub source_orientation: DngOrientation,
    /// Additional positive EV headroom factored out when quantizing `> 1.0` HDR CFA samples to `u16`.
    pub hdr_headroom_ev: f32,
    /// Embedded post-demosaic `FixVignetteRadial`, `WarpRectilinear`, and `WarpFisheye` opcodes.
    pub stage3_lens: DngStage3LensSpec,
}

impl DngColorCalibration {
    /// Returns a copy with attached `stage3_lens` opcodes transformed by `orientation`.
    #[must_use]
    pub fn transformed_for_orientation(mut self, orientation: DngOrientation) -> Self {
        self.stage3_lens = self.stage3_lens.transformed_for_orientation(orientation);
        self
    }
}

type Mat3 = [[f32; 3]; 3];

/// Computes `AB * CC(g)` per DNG 1.7.1.0 §6, defaulting omitted `CameraCalibration1` or
/// `CameraCalibration2` to the identity matrix when interpolating dual-illuminant profiles.
fn build_ab_cc_at_g(
    ab: [f32; 3],
    cc1: Option<&Mat3>,
    cc2: Option<&Mat3>,
    is_dual: bool,
    g: f32,
) -> Mat3 {
    let cc = if is_dual {
        match (cc1, cc2) {
            (Some(c1), Some(c2)) => blend_mat3(c1, c2, g),
            (Some(c1), None) => blend_mat3(c1, &IDENTITY_MAT3, g),
            (None, Some(c2)) => blend_mat3(&IDENTITY_MAT3, c2, g),
            (None, None) => IDENTITY_MAT3,
        }
    } else {
        match (cc1, cc2) {
            (Some(c1), _) => *c1,
            (None, Some(c2)) => *c2,
            (None, None) => IDENTITY_MAT3,
        }
    };
    std::array::from_fn(|r| std::array::from_fn(|c| ab[r] * cc[r][c]))
}

fn build_xyz_to_cam_at_g(
    ab: [f32; 3],
    cc1: Option<&Mat3>,
    cc2: Option<&Mat3>,
    cm1: Option<&Mat3>,
    cm2: Option<&Mat3>,
    g: f32,
) -> Option<Mat3> {
    let cm = match (cm1, cm2) {
        (Some(m1), Some(m2)) => blend_mat3(m1, m2, g),
        (Some(m1), None) => *m1,
        (None, Some(m2)) => *m2,
        (None, None) => return None,
    };
    let is_dual = cm1.is_some() && cm2.is_some();
    let ab_cc = build_ab_cc_at_g(ab, cc1, cc2, is_dual, g);
    Some(mat3_mul(&ab_cc, &cm))
}

fn resolve_as_shot_wb(
    input: &DngCalibrationInput,
    ab: [f32; 3],
    cc: (Option<&Mat3>, Option<&Mat3>),
    cm: (Option<&Mat3>, Option<&Mat3>),
    is_dual: bool,
    (t1, t2): (f32, f32),
) -> ([f32; 3], [f32; 3], [f32; 2], f32, f32) {
    let norm_wb = |n: [f32; 3]| -> [f32; 3] {
        let raw = n.map(|v| 1.0 / v.max(REF_NEUTRAL_EPS));
        let floor = raw[0].min(raw[1]).min(raw[2]).max(REF_NEUTRAL_EPS);
        raw.map(|w| (w / floor).clamp(WB_GAIN_IDENTITY, WB_GAIN_MAX))
    };
    if let Some([xi, yi]) = input.as_shot_white_xy
        && xi.is_finite()
        && yi.is_finite()
        && yi > 1.0e-4
    {
        let xy = [xi.clamp(0.15, 0.65), yi.clamp(0.15, 0.60)];
        let cct = mccamy_cct_from_xy(xy);
        let g = mired_blend_weight_g(cct, t1, t2);
        let neutral = build_xyz_to_cam_at_g(ab, cc.0, cc.1, cm.0, cm.1, g).map_or_else(
            || {
                let ab_cc = build_ab_cc_at_g(ab, cc.0, cc.1, is_dual, g);
                mat3_vec3(&ab_cc, [1.0; 3]).map(|v| v.max(1.0e-4))
            },
            |m| mat3_vec3(&m, xy_to_unit_y_xyz(xy)).map(|v| v.max(1.0e-4)),
        );
        return (neutral, norm_wb(neutral), xy, cct, g);
    }
    let neutral_opt = input
        .as_shot_neutral
        .filter(|n| n.iter().all(|&v| v.is_finite() && v > 0.0))
        .or_else(|| {
            let [r, g, b, _] = input.fallback_wb_coeffs;
            (r.is_finite() && g.is_finite() && b.is_finite() && r > 0.0 && g > 0.0 && b > 0.0)
                .then_some([1.0 / r, 1.0 / g, 1.0 / b])
        });
    let Some(neutral) = neutral_opt else {
        let cct = mccamy_cct_from_xy(D65_INIT_XY);
        let g = mired_blend_weight_g(cct, t1, t2);
        let ab_cc = build_ab_cc_at_g(ab, cc.0, cc.1, is_dual, g);
        let ref_induced = mat3_vec3(&ab_cc, [1.0; 3]);
        let neutral = if ref_induced.iter().all(|&v| v.is_finite() && v > 1.0e-4) {
            ref_induced
        } else {
            [1.0; 3]
        };
        return (neutral, norm_wb(neutral), D65_INIT_XY, cct, g);
    };
    let wb_gains = norm_wb(neutral);
    let mut xy = D65_INIT_XY;
    for _ in 0..MCCAMY_MIRED_SOLVER_ITERATIONS {
        let g = mired_blend_weight_g(mccamy_cct_from_xy(xy), t1, t2);
        let Some(cam_to_xyz) =
            build_xyz_to_cam_at_g(ab, cc.0, cc.1, cm.0, cm.1, g).and_then(|m| invert_mat3(&m))
        else {
            break;
        };
        let xyz = mat3_vec3(&cam_to_xyz, neutral);
        let sum = xyz[0] + xyz[1] + xyz[2];
        if sum.is_finite() && sum > REF_NEUTRAL_EPS {
            xy = [
                (xyz[0] / sum).clamp(0.15, 0.65),
                (xyz[1] / sum).clamp(0.15, 0.60),
            ];
        }
    }
    let cct = mccamy_cct_from_xy(xy);
    (
        neutral,
        wb_gains,
        xy,
        cct,
        mired_blend_weight_g(cct, t1, t2),
    )
}

fn solve_from_color_matrix(
    cam_raw_to_xyz_shot: &Mat3,
    wb_gains: [f32; 3],
    shot_xy: [f32; 2],
) -> Option<(Mat3, Mat3, Mat3, Mat3)> {
    let inv_wb = wb_gains.map(|w| 1.0 / w.max(REF_NEUTRAL_EPS));
    let shot_xyz = xy_to_unit_y_xyz(shot_xy);
    let adapt_d50 = cat16_adaptation_xyz_matrix(shot_xyz, CIE_D50_WHITE_XYZ);
    let raw_to_d50 = mat3_mul(&adapt_d50, cam_raw_to_xyz_shot);
    let cam_wb: Mat3 =
        std::array::from_fn(|r| std::array::from_fn(|c| cam_raw_to_xyz_shot[r][c] * inv_wb[c]));
    let mut to_d50 = mat3_mul(&adapt_d50, &cam_wb);
    let to_d65 = mat3_mul(
        &cat16_adaptation_xyz_matrix(shot_xyz, CIE_D65_WHITE_XYZ),
        &cam_wb,
    );
    let mut to_2020 = mat3_mul(&XYZ_D65_TO_REC2020, &to_d65);
    let mut to_srgb = mat3_mul(&XYZ_D65_TO_SRGB, &to_d65);
    let ok = normalize_rows_to_target(&mut to_d50, CIE_D50_WHITE_XYZ)
        && normalize_rows_to_unit_sum(&mut to_2020)
        && normalize_rows_to_unit_sum(&mut to_srgb);
    ok.then_some((raw_to_d50, to_d50, to_2020, to_srgb))
}

/// Solves DNG 1.7.1.0 §6 `CameraToXYZ_D50 = FM(g) * D * (AB * CC(g))^-1` where
/// `ReferenceNeutral = (AB * CC(g))^-1 * CameraNeutral` and `D = diag(ReferenceNeutral)^-1`,
/// returning `(raw_cam_to_xyz_d50, wb_cam_to_xyz_d50, wb_cam_to_rec2020_d65, wb_cam_to_srgb_d65)`.
fn solve_from_forward_pair(
    fm1: Option<&Mat3>,
    fm2: Option<&Mat3>,
    ab: [f32; 3],
    cc: (Option<&Mat3>, Option<&Mat3>),
    camera_neutral: [f32; 3],
    wb_gains: [f32; 3],
    g: f32,
) -> Option<(Mat3, Mat3, Mat3, Mat3)> {
    let fm = match (fm1, fm2) {
        (Some(f1), Some(f2)) => blend_mat3(f1, f2, g),
        (Some(f1), None) => *f1,
        (None, Some(f2)) => *f2,
        (None, None) => return None,
    };
    let is_dual = (fm1.is_some() && fm2.is_some()) || (cc.0.is_some() && cc.1.is_some());
    let ab_cc = build_ab_cc_at_g(ab, cc.0, cc.1, is_dual, g);
    let inv_ab_cc = invert_mat3(&ab_cc)?;
    let ref_neutral = mat3_vec3(&inv_ab_cc, camera_neutral);
    if !ref_neutral
        .iter()
        .all(|&v| v.is_finite() && v > REF_NEUTRAL_EPS)
    {
        return None;
    }
    let d_inv_ab_cc: Mat3 =
        std::array::from_fn(|r| std::array::from_fn(|c| inv_ab_cc[r][c] / ref_neutral[r]));
    let raw_to_d50 = mat3_mul(&fm, &d_inv_ab_cc);
    let inv_wb = wb_gains.map(|w| 1.0 / w.max(REF_NEUTRAL_EPS));
    let mut wb_to_d50: Mat3 =
        std::array::from_fn(|r| std::array::from_fn(|c| raw_to_d50[r][c] * inv_wb[c]));
    if !normalize_rows_to_target(&mut wb_to_d50, CIE_D50_WHITE_XYZ) {
        return None;
    }
    let mut to_2020 = mat3_mul(&XYZ_D50_TO_REC2020_D65, &wb_to_d50);
    let mut to_srgb = mat3_mul(&XYZ_D50_TO_SRGB, &wb_to_d50);
    (normalize_rows_to_unit_sum(&mut to_2020) && normalize_rows_to_unit_sum(&mut to_srgb))
        .then_some((raw_to_d50, wb_to_d50, to_2020, to_srgb))
}

/// Solves DNG 1.7.1.0 single- or dual-illuminant color calibration into `XYZ D50`,
/// `Linear Rec.2020 (D65)`, and `Linear sRGB (D65)` transforms, incorporating
/// `CameraCalibration1/2` (`0xC623/0xC624`) and `AnalogBalance` (`0xC627`) via `(AB * CC)^-1`.
#[must_use]
pub fn solve_dng_color_calibration(input: &DngCalibrationInput) -> DngColorCalibration {
    let mut illum1 = input.calib_illum_1.unwrap_or(ILLUMINANT_STD_A);
    let mut illum2 = input.calib_illum_2.unwrap_or(ILLUMINANT_D65);
    let (mut cm1, mut cm2) = (input.color_matrix_1, input.color_matrix_2);
    let (mut fm1, mut fm2) = (input.forward_matrix_1, input.forward_matrix_2);
    let (mut cc1, mut cc2) = (input.camera_calib_1, input.camera_calib_2);
    let is_dual = (cm1.is_some() && cm2.is_some())
        || (fm1.is_some() && fm2.is_some())
        || (cc1.is_some() && cc2.is_some());
    if illuminant_cct_kelvin(illum1) > illuminant_cct_kelvin(illum2) && is_dual {
        std::mem::swap(&mut illum1, &mut illum2);
        std::mem::swap(&mut cm1, &mut cm2);
        std::mem::swap(&mut fm1, &mut fm2);
        std::mem::swap(&mut cc1, &mut cc2);
    }
    let ab = input
        .analog_balance
        .filter(|v| v.iter().all(|&x| x.is_finite() && x > 0.0))
        .unwrap_or([1.0; 3]);
    let (t1, t2) = (illuminant_cct_kelvin(illum1), illuminant_cct_kelvin(illum2));
    let (camera_neutral, wb_gains, shot_xy, shot_cct_kelvin, g) = resolve_as_shot_wb(
        input,
        ab,
        (cc1.as_ref(), cc2.as_ref()),
        (cm1.as_ref(), cm2.as_ref()),
        is_dual,
        (t1, t2),
    );
    let baseline_exposure_ev = input
        .baseline_exposure_ev
        .filter(|ev| ev.is_finite())
        .map_or(0.0, |ev| {
            ev.clamp(MIN_BASELINE_EXPOSURE_EV, MAX_BASELINE_EXPOSURE_EV)
        });
    let baseline_exposure_gain = if baseline_exposure_ev.abs() > 1.0e-4 {
        2.0_f32.powf(baseline_exposure_ev)
    } else {
        1.0
    };
    let solved_quad = solve_from_forward_pair(
        fm1.as_ref(),
        fm2.as_ref(),
        ab,
        (cc1.as_ref(), cc2.as_ref()),
        camera_neutral,
        wb_gains,
        g,
    )
    .or_else(|| {
        let xyz_to_cam = build_xyz_to_cam_at_g(
            ab,
            cc1.as_ref(),
            cc2.as_ref(),
            cm1.as_ref(),
            cm2.as_ref(),
            g,
        )?;
        let inv = invert_mat3(&xyz_to_cam)?;
        solve_from_color_matrix(&inv, wb_gains, shot_xy)
    });
    if let Some((raw_cam_to_xyz_d50, cam_to_xyz_d50, cam_to_rec2020_d65, cam_to_srgb_d65)) =
        solved_quad
    {
        return DngColorCalibration {
            shot_xy,
            shot_cct_kelvin,
            mired_weight_g: g,
            wb_gains,
            camera_neutral,
            baseline_exposure_ev,
            baseline_exposure_gain,
            raw_cam_to_xyz_d50,
            cam_to_xyz_d50,
            cam_to_rec2020_d65,
            cam_to_srgb_d65,
            has_camera_matrix: true,
            radiometric_exposure: None,
            source_orientation: DngOrientation::TopLeft,
            hdr_headroom_ev: 0.0,
            stage3_lens: DngStage3LensSpec::EMPTY,
        };
    }
    DngColorCalibration {
        shot_xy,
        shot_cct_kelvin,
        mired_weight_g: g,
        wb_gains,
        camera_neutral,
        baseline_exposure_ev,
        baseline_exposure_gain,
        raw_cam_to_xyz_d50: SRGB_TO_XYZ_D50,
        cam_to_xyz_d50: SRGB_TO_XYZ_D50,
        cam_to_rec2020_d65: SRGB_TO_REC2020,
        cam_to_srgb_d65: IDENTITY_MAT3,
        has_camera_matrix: false,
        radiometric_exposure: None,
        source_orientation: DngOrientation::TopLeft,
        hdr_headroom_ev: 0.0,
        stage3_lens: DngStage3LensSpec::EMPTY,
    }
}

/// Selects the `sRGB -> XYZ` reference basis (`D50` vs `D65`) for a `rawloader` `xyz_to_cam` array.
#[must_use]
pub fn select_srgb_to_xyz_basis(xyz_to_cam: &[[f32; 3]; 4]) -> &'static [[f32; 3]; 3] {
    let marker = xyz_to_cam[3][2];
    if (marker - ILLUMINANT_D50_MARKER).abs() < 1.0e-4 {
        return &SRGB_TO_XYZ_D50;
    }
    if (marker - ILLUMINANT_D65_MARKER).abs() < 1.0e-4 {
        return &RAWLOADER_DEFAULT_XYZ_TO_CAM;
    }
    let prod = mat3_mul(
        &[xyz_to_cam[0], xyz_to_cam[1], xyz_to_cam[2]],
        &SRGB_TO_XYZ_D50,
    );
    let mut off_diag = 0.0_f32;
    for (r, row) in prod.iter().enumerate() {
        for (c, &v) in row.iter().enumerate() {
            if r != c {
                off_diag += v.abs();
            }
        }
    }
    if off_diag < 0.05 {
        &SRGB_TO_XYZ_D50
    } else {
        &RAWLOADER_DEFAULT_XYZ_TO_CAM
    }
}

/// Derives `Camera -> Linear sRGB (D65)` from a `4×3` `rawloader` `xyz_to_cam` matrix.
#[must_use]
pub fn compute_camera_to_srgb_matrix(xyz_to_cam: &[[f32; 3]; 4]) -> Option<[[f32; 3]; 3]> {
    if (xyz_to_cam[3][2] - PRECOMPUTED_CAM_TO_SRGB_MARKER).abs() < 1.0e-4 {
        return Some([xyz_to_cam[0], xyz_to_cam[1], xyz_to_cam[2]]);
    }
    let mut is_default = true;
    for r in 0..3 {
        for c in 0..3 {
            let v = xyz_to_cam[r][c];
            if !v.is_finite() {
                return None;
            }
            if (v - RAWLOADER_DEFAULT_XYZ_TO_CAM[r][c]).abs() > 1.0e-3 {
                is_default = false;
            }
        }
    }
    if is_default {
        return None;
    }
    let basis = select_srgb_to_xyz_basis(xyz_to_cam);
    let mut srgb_to_cam = mat3_mul(&[xyz_to_cam[0], xyz_to_cam[1], xyz_to_cam[2]], basis);
    if !normalize_rows_to_unit_sum(&mut srgb_to_cam) {
        return None;
    }
    let mut inv = invert_mat3(&srgb_to_cam)?;
    normalize_rows_to_unit_sum(&mut inv).then_some(inv)
}

/// Derives `Camera -> Linear Rec.2020 (D65)` from a `4×3` `rawloader` `xyz_to_cam` matrix.
#[must_use]
pub fn compute_camera_to_rec2020_from_rawloader(
    xyz_to_cam: &[[f32; 3]; 4],
) -> Option<[[f32; 3]; 3]> {
    let cam_to_srgb = compute_camera_to_srgb_matrix(xyz_to_cam)?;
    let mut cam_to_2020 = mat3_mul(&SRGB_TO_REC2020, &cam_to_srgb);
    normalize_rows_to_unit_sum(&mut cam_to_2020).then_some(cam_to_2020)
}
