//! Wide-gamut color-space matrices (`ITU-R BT.2020`, `SMPTE EG 432-1 Display P3`, `IEC 61966-2-1 sRGB`),
//! `Li et al. 2017 CIE CAT16` chromatic adaptation, smooth achromatic-distance gamut compression,
//! and `Kirk 2019 CIE 170-1:2006 LMS Yrg` gamut mapping constants.

/// ITU-R BT.2020 red luminance weight (`Y` row of `REC2020_TO_XYZ_D65`).
pub const REC2020_LUMA_R: f32 = 0.262_700_2;

/// ITU-R BT.2020 green luminance weight (`Y` row of `REC2020_TO_XYZ_D65`).
pub const REC2020_LUMA_G: f32 = 0.677_998_1;

/// ITU-R BT.2020 blue luminance weight (`Y` row of `REC2020_TO_XYZ_D65`).
pub const REC2020_LUMA_B: f32 = 0.059_301_7;

/// CIE Standard Illuminant D50 (`Y = 1.0`) XYZ white point (ICC/DNG PCS).
pub const CIE_D50_WHITE_XYZ: [f32; 3] = [0.964_22, 1.000_00, 0.825_21];

/// CIE Standard Illuminant D65 (`x = 0.3127, y = 0.3290, Y = 1.0`) XYZ white point.
pub const CIE_D65_WHITE_XYZ: [f32; 3] = [0.950_455_9, 1.000_000_0, 1.089_057_8];

/// CIE Standard Illuminant A (`2856 K`, `Y = 1.0`) XYZ white point.
pub const CIE_STD_A_WHITE_XYZ: [f32; 3] = [1.098_50, 1.000_00, 0.355_85];

/// Bradford-adapted CIE XYZ (`D50` PCS) to linear ITU-R BT.2020 (`D65`) `3×3` row-major matrix.
pub const XYZ_D50_TO_REC2020_D65: [[f32; 3]; 3] = [
    [1.647_275_5, -0.393_602_3, -0.235_980_7],
    [-0.682_618_5, 1.647_618, 0.012_816_5],
    [0.029_662_7, -0.062_916_7, 1.253_396_5],
];

/// CIE XYZ (`D65`) to linear ITU-R BT.2020 (`D65`) `3×3` row-major matrix.
pub const XYZ_D65_TO_REC2020: [[f32; 3]; 3] = [
    [1.716_651_2, -0.355_670_8, -0.253_366_3],
    [-0.666_684_4, 1.616_481_2, 0.015_768_5],
    [0.017_639_9, -0.042_770_6, 0.942_103_1],
];

/// Linear ITU-R BT.2020 (`D65`) to CIE XYZ (`D65`) `3×3` row-major matrix.
pub const REC2020_TO_XYZ_D65: [[f32; 3]; 3] = [
    [0.636_958, 0.144_616_9, 0.168_881],
    [0.262_700_2, 0.677_998_1, 0.059_301_7],
    [0.0, 0.028_072_7, 1.060_985_1],
];

/// CIE XYZ (`D65`) to linear IEC 61966-2-1 sRGB (`D65`) `3×3` row-major matrix.
pub const XYZ_D65_TO_SRGB: [[f32; 3]; 3] = [
    [3.240_454_2, -1.537_138_5, -0.498_531_4],
    [-0.969_266, 1.876_010_8, 0.041_556],
    [0.055_643_4, -0.204_025_9, 1.057_225_2],
];

/// Linear ITU-R BT.2020 (`D65`) to linear IEC 61966-2-1 sRGB (`D65`) `3×3` row-major matrix
/// (exact unit row sums `1.0000000` so achromatic neutrals are strictly invariant).
pub const REC2020_TO_SRGB: [[f32; 3]; 3] = [
    [1.660_491, -0.587_641_1, -0.072_849_9],
    [-0.124_550_5, 1.132_899_9, -0.008_349_4],
    [-0.018_150_8, -0.100_578_9, 1.118_729_7],
];

/// Linear IEC 61966-2-1 sRGB (`D65`) to linear ITU-R BT.2020 (`D65`) `3×3` row-major matrix
/// (exact unit row sums `1.0000000`).
pub const SRGB_TO_REC2020: [[f32; 3]; 3] = [
    [0.627_403_9, 0.329_283, 0.043_313_1],
    [0.069_097_3, 0.919_540_4, 0.011_362_3],
    [0.016_391_4, 0.088_013_3, 0.895_595_3],
];

/// Linear ITU-R BT.2020 (`D65`) to linear SMPTE EG 432-1 Display P3 (`D65`) `3×3` row-major matrix
/// (exact unit row sums `1.0000000`).
pub const REC2020_TO_DISPLAY_P3: [[f32; 3]; 3] = [
    [1.343_578_3, -0.282_179_7, -0.061_398_6],
    [-0.065_297_5, 1.075_787_9, -0.010_490_5],
    [0.002_821_8, -0.019_598_5, 1.016_776_7],
];

/// Linear SMPTE EG 432-1 Display P3 (`D65`) to linear ITU-R BT.2020 (`D65`) `3×3` row-major matrix
/// (exact unit row sums `1.0000000`).
pub const DISPLAY_P3_TO_REC2020: [[f32; 3]; 3] = [
    [0.753_833, 0.198_597_4, 0.047_569_6],
    [0.045_743_8, 0.941_777_2, 0.012_478_9],
    [-0.001_210_3, 0.017_601_7, 0.983_608_6],
];

/// Linear Display P3 (`D65`) to linear sRGB (`D65`) `3×3` row-major matrix.
pub const DISPLAY_P3_TO_SRGB: [[f32; 3]; 3] = [
    [1.224_940_2, -0.224_940_2, 0.0],
    [-0.042_056_95, 1.042_057, 0.0],
    [-0.019_637_55, -0.078_636_05, 1.098_273_6],
];

/// Linear sRGB (`D65`) to linear Display P3 (`D65`) `3×3` row-major matrix.
pub const SRGB_TO_DISPLAY_P3: [[f32; 3]; 3] = [
    [0.822_462, 0.177_538, 0.0],
    [0.033_194_2, 0.966_805_8, 0.0],
    [0.017_082_6, 0.072_397_4, 0.910_52],
];

/// Linear ACES `AP1` (`D60`, Bradford-adapted) to linear ITU-R BT.2020 / Rec.2020 (`D65`) `3×3`
/// row-major matrix (`SRGB_TO_REC2020 * AP1_TO_SRGB_LINEAR_MATRIX`, exact unit row sums `1.0000000`).
pub const AP1_TO_REC2020: [[f32; 3]; 3] = [
    [1.025_824_8, -0.020_053_2, -0.005_771_6],
    [-0.002_234_3, 1.004_586_6, -0.002_352_2],
    [-0.005_013_4, -0.025_290_1, 1.030_303_5],
];

/// Linear ITU-R BT.2020 / Rec.2020 (`D65`) to linear ACES `AP1` (`D60`, Bradford-adapted) `3×3`
/// row-major matrix (`SRGB_LINEAR_TO_AP1_MATRIX * REC2020_TO_SRGB`, exact unit row sums `1.0000000`).
pub const REC2020_TO_AP1: [[f32; 3]; 3] = [
    [0.974_895, 0.019_599_1, 0.005_505_9],
    [0.002_179_5, 0.995_535_5, 0.002_285],
    [0.004_797_2, 0.024_532_1, 0.970_670_7],
];

/// ITU-R BT.2408-7 scene-linear diffuse white scale (`1.0 / BT2100_OETF_INV(0.75) = 3.7741175`),
/// anchoring `75%` HLG signal (`E' = 0.75`) to `1.0` SDR diffuse white (`203 cd/m²`), `38%` HLG
/// (`E' = 0.38`) to `0.18` middle grey, and `100%` HLG (`E' = 1.0`) to `3.7741` specular headroom.
pub const HLG_BT2408_DIFFUSE_WHITE_SCALE: f32 = 3.774_117_5;

/// Kirk 2019 / CIE 170-1:2006 2-degree cone fundamentals from linear ITU-R BT.2020 (`D65`),
/// uniformly normalized so D65 white `[1.0, 1.0, 1.0]` produces exact luminance `Y = 1.0`.
pub const REC2020_TO_LMS_2006_D65: [[f32; 3]; 3] = [
    [0.368_346_1, 0.585_469_7, 0.058_096],
    [0.054_496_2, 0.702_489, 0.109_682_4],
    [0.020_115_7, -0.025_167_3, 0.566_796_5],
];

/// Exact `3×3` inverse of [`REC2020_TO_LMS_2006_D65`].
pub const LMS_2006_D65_TO_REC2020: [[f32; 3]; 3] = [
    [3.084_363_6, -2.564_125_8, 0.180_047_6],
    [-0.220_651_2, 1.597_143, -0.286_451_2],
    [-0.119_262_1, 0.161_918_8, 1.745_192_4],
];

/// CIE 2006 LMS long-wavelength (`L`) luminance weight in Kirk 2019 `Yrg` (`Y = c_L * L + c_M * M`).
pub const YRG_LUMA_WEIGHT_L: f32 = 0.689_902_7;

/// CIE 2006 LMS medium-wavelength (`M`) luminance weight in Kirk 2019 `Yrg` (`Y = c_L * L + c_M * M`).
pub const YRG_LUMA_WEIGHT_M: f32 = 0.348_321_9;

/// Kirk 2019 `(l, m) -> (r, g)` forward affine coefficients `[r_l, r_m, r_bias]`.
pub const YRG_R_FROM_LM: [f32; 3] = [1.067_1, -0.687_3, 0.020_62];

/// Kirk 2019 `(l, m) -> (r, g)` forward affine coefficients `[g_l, g_m, g_bias]`.
pub const YRG_G_FROM_LM: [f32; 3] = [-0.036_2, 1.718_2, -0.051_55];

/// Kirk 2019 `(r, g) -> (l, m)` exact `2×2` inverse matrix row 0 (`l` from `[r - r_bias, g - g_bias]`).
pub const YRG_L_FROM_RG: [f32; 2] = [0.950_010_8, 0.380_015_4];

/// Kirk 2019 `(r, g) -> (l, m)` exact `2×2` inverse matrix row 1 (`m` from `[r - r_bias, g - g_bias]`).
pub const YRG_M_FROM_RG: [f32; 2] = [0.020_015_4, 0.590_010_8];

/// Exact Kirk 2019 `r` chromaticity of D65 achromatic white `[1.0, 1.0, 1.0]`.
pub const YRG_D65_WHITE_R: f32 = 0.219_015_9;

/// Exact Kirk 2019 `g` chromaticity of D65 achromatic white `[1.0, 1.0, 1.0]`.
pub const YRG_D65_WHITE_G: f32 = 0.543_648_4;

/// SDR peak white luminance ceiling (`1.0`) for `OutputColorSpace::{Srgb, DisplayP3}` ray-plane gamut mapping.
pub const YRG_SDR_WHITE_LUMINANCE: f32 = 1.0;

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

/// Achromatic-distance threshold `t_0 = 0.815` below which `compress_out_of_gamut_rec2020` is an exact identity.
pub const GAMUT_COMPRESS_THRESHOLD: f32 = 0.815;

/// Asymptotic headroom span `1.0 - GAMUT_COMPRESS_THRESHOLD` (`0.185`) mapping `d > 0.815` smoothly into `[0.815, 1.0)`.
pub const GAMUT_COMPRESS_HEADROOM: f32 = 1.0 - GAMUT_COMPRESS_THRESHOLD;

/// Achromatic peak floor (`1e-6`) guarding against division by zero in `compress_out_of_gamut_rec2020`.
pub const GAMUT_COMPRESS_ACHROMATIC_FLOOR: f32 = 1e-6;

/// Uniform code (`0.0`) selecting [`OutputColorSpace::Srgb`](crate::color_science::OutputColorSpace::Srgb) in `FilmSimUniforms`.
pub const OUTPUT_COLOR_SPACE_SRGB_CODE: f32 = 0.0;

/// Uniform code (`1.0`) selecting [`OutputColorSpace::DisplayP3`](crate::color_science::OutputColorSpace::DisplayP3) in `FilmSimUniforms`.
pub const OUTPUT_COLOR_SPACE_DISPLAY_P3_CODE: f32 = 1.0;

/// Uniform code (`0.0`) indicating legacy sRGB grading working space in `FilmSimUniforms`.
pub const WORKING_SPACE_LEGACY_SRGB_CODE: f32 = 0.0;

/// Uniform code (`1.0`) indicating unbounded `Linear Rec.2020 (D65)` scene-referred working space in `FilmSimUniforms`.
pub const WORKING_SPACE_SCENE_REC2020_CODE: f32 = 1.0;

/// Uniform code (`2.0`) indicating wide-gamut display-referred `Rec.2020 (D65)` working space (e.g. imported Display P3).
pub const WORKING_SPACE_DISPLAY_REC2020_CODE: f32 = 2.0;
