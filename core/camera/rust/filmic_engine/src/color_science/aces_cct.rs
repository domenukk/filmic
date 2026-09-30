//! Academy S-2016-001 `ACEScct` transfer function, CIE XYZ (D50) / sRGB ↔ ACES AP1 color space
//! matrices, and 33³ `.cube` 3D LUT export (`S7b`).
//!
//! Filmic Log uses `ACEScct` in ACES AP1 primaries so log recordings grade natively in `DaVinci`
//! Resolve, Premiere, Final Cut, and Baselight, and any [`FilmRecipe`] look can be exported as a
//! standard 33³ `.cube` LUT mapping `ACEScct` → Rec.709 / sRGB.

use std::fmt::Write as _;

use crate::{
    constants::{LUMINANCE_MAX, RGB_CHANNELS},
    cpu_reference::cpu_grade_rgb_reference,
    presets::{
        CubeLut3D, FilmStockId, LUT_TEXEL_COMPONENTS, SHADER_BUFFER_LUT_DIM, preset_for_stock,
    },
    recipe::{FilmRecipe, sanitize_recipe},
};

/// Linear AP1 cut point ($2^{-7} = 0.0078125$) where the `ACEScct` toe transitions to the log segment.
pub const ACESCCT_CUT_LINEAR: f32 = 0.007_812_5;
/// Encoded `ACEScct` value at [`ACESCCT_CUT_LINEAR`] (`(log2(2^-7) + 9.72) / 17.52`).
pub const ACESCCT_CUT_LOG: f32 = 0.155_251_14;
/// Linear toe slope `A` in `ACEScct(x) = A * x + B` for `x <= ACESCCT_CUT_LINEAR`.
pub const ACESCCT_A: f32 = 10.540_237;
/// Linear toe offset `B` in `ACEScct(x) = A * x + B` for `x <= ACESCCT_CUT_LINEAR`.
pub const ACESCCT_B: f32 = 0.072_905_53;
/// Additive log2 exposure shift (`9.72`) in Academy S-2016-001 `ACEScct`.
pub const ACESCCT_SLOPE: f32 = 9.72;
/// Total log2 stop range divisor (`17.52`) in Academy S-2016-001 `ACEScct`.
pub const ACESCCT_OFFSET: f32 = 17.52;
/// Upper linear clamp (`65504.0`, IEEE 754 `f16::MAX`) specified by Academy S-2016-001.
pub const ACESCCT_TOE_MAX: f32 = 65_504.0;

/// Canonical 3×3 matrix (row-major) from linear sRGB / Rec.709 (D65) to CIE XYZ (D50, Bradford).
pub const SRGB_LINEAR_TO_XYZ_D50_MATRIX: [f32; 9] = [
    0.436_074_7,
    0.385_064_9,
    0.143_080_4, //
    0.222_504_5,
    0.716_878_6,
    0.060_616_9, //
    0.013_932_2,
    0.097_104_5,
    0.714_173_3, //
];

/// Canonical 3×3 matrix (row-major) from CIE XYZ (D50) to ACES AP1 (D60, Bradford CAT02/Academy).
pub const XYZ_D50_TO_AP1_MATRIX: [f32; 9] = [
    1.592_453_2,
    -0.351_571_9,
    -0.222_856_4, //
    -0.675_953_6,
    1.639_289_4,
    0.015_121_5, //
    0.019_941_9,
    -0.022_561_6,
    1.215_851_9, //
];

/// Canonical 3×3 matrix (row-major) from linear sRGB / Rec.709 (D65) to ACES AP1 (D60, Bradford).
pub const SRGB_LINEAR_TO_AP1_MATRIX: [f32; 9] = [
    0.613_097_4,
    0.339_523_1,
    0.047_379_5, //
    0.070_193_7,
    0.916_353_9,
    0.013_452_4, //
    0.020_615_6,
    0.109_569_8,
    0.869_814_6, //
];

/// Canonical 3×3 matrix (row-major) from ACES AP1 (D60) to linear sRGB / Rec.709 (D65, Bradford).
pub const AP1_TO_SRGB_LINEAR_MATRIX: [f32; 9] = [
    1.705_051,
    -0.621_792_1,
    -0.083_258_9, //
    -0.130_256_4,
    1.140_804_8,
    -0.010_548_4, //
    -0.024_003_3,
    -0.128_969,
    1.152_972_3, //
];

/// Standard IEC 61966-2-1 sRGB linear cut point.
const SRGB_LINEAR_CUT: f32 = 0.003_130_8;
/// Standard IEC 61966-2-1 sRGB linear toe slope.
const SRGB_LINEAR_SLOPE: f32 = 12.92;
/// Standard IEC 61966-2-1 sRGB gamma scale.
const SRGB_GAMMA_SCALE: f32 = 1.055;
/// Standard IEC 61966-2-1 sRGB gamma offset.
const SRGB_GAMMA_OFFSET: f32 = 0.055;
/// Standard IEC 61966-2-1 sRGB inverse gamma exponent (`1.0 / 2.4`).
const SRGB_INV_GAMMA: f32 = 1.0 / 2.4;
/// Fallback `.cube` title when the caller passes an empty title string.
const DEFAULT_CUBE_TITLE: &str = "Filmic ACEScct Look";

/// Encodes a single linear ACES AP1 channel into Academy S-2016-001 `ACEScct`.
#[must_use]
pub fn aces_cct_encode(linear_ap1: f32) -> f32 {
    if !linear_ap1.is_finite() {
        return if linear_ap1.is_sign_positive() && linear_ap1.is_infinite() {
            (ACESCCT_TOE_MAX.log2() + ACESCCT_SLOPE) / ACESCCT_OFFSET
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

/// Decodes a single Academy S-2016-001 `ACEScct` value back to linear ACES AP1.
#[must_use]
pub fn aces_cct_decode(cct: f32) -> f32 {
    if !cct.is_finite() {
        return 0.0;
    }
    let max_cct = (ACESCCT_TOE_MAX.log2() + ACESCCT_SLOPE) / ACESCCT_OFFSET;
    if cct <= ACESCCT_CUT_LOG {
        (cct - ACESCCT_B) / ACESCCT_A
    } else if cct < max_cct {
        2.0_f32.powf(cct * ACESCCT_OFFSET - ACESCCT_SLOPE)
    } else {
        ACESCCT_TOE_MAX
    }
}

/// Encodes a linear ACES AP1 RGB triple into `ACEScct`.
#[must_use]
pub fn aces_cct_encode_rgb(rgb_ap1: [f32; 3]) -> [f32; 3] {
    [
        aces_cct_encode(rgb_ap1[0]),
        aces_cct_encode(rgb_ap1[1]),
        aces_cct_encode(rgb_ap1[2]),
    ]
}

/// Decodes an `ACEScct` RGB triple back to linear ACES AP1.
#[must_use]
pub fn aces_cct_decode_rgb(cct_rgb: [f32; 3]) -> [f32; 3] {
    [
        aces_cct_decode(cct_rgb[0]),
        aces_cct_decode(cct_rgb[1]),
        aces_cct_decode(cct_rgb[2]),
    ]
}

#[inline]
const fn mul_mat3_vec3(m: &[f32; 9], v: [f32; 3]) -> [f32; 3] {
    [
        m[0] * v[0] + m[1] * v[1] + m[2] * v[2],
        m[3] * v[0] + m[4] * v[1] + m[5] * v[2],
        m[6] * v[0] + m[7] * v[1] + m[8] * v[2],
    ]
}

/// Transforms white-balanced linear camera RGB into linear ACES AP1 using the device's
/// 3×3 row-major DNG `ForwardMatrix` (camera → CIE XYZ D50) followed by [`XYZ_D50_TO_AP1_MATRIX`].
#[must_use]
pub fn camera_to_ap1(camera_rgb: [f32; 3], forward_matrix_xyz_d50: &[f32; 9]) -> [f32; 3] {
    let xyz_d50 = mul_mat3_vec3(forward_matrix_xyz_d50, camera_rgb);
    mul_mat3_vec3(&XYZ_D50_TO_AP1_MATRIX, xyz_d50)
}

/// Transforms linear sRGB / Rec.709 (D65) into linear ACES AP1 (D60).
#[must_use]
pub fn srgb_linear_to_ap1(srgb_linear: [f32; 3]) -> [f32; 3] {
    mul_mat3_vec3(&SRGB_LINEAR_TO_AP1_MATRIX, srgb_linear)
}

/// Transforms linear ACES AP1 (D60) into linear sRGB / Rec.709 (D65).
#[must_use]
pub fn ap1_to_srgb_linear(ap1_rgb: [f32; 3]) -> [f32; 3] {
    mul_mat3_vec3(&AP1_TO_SRGB_LINEAR_MATRIX, ap1_rgb)
}

/// Maps a scene-linear sRGB channel into `[0.0, 1.0]` display-referred sRGB for the grading stage,
/// applying neutral highlight rolloff (`x / (1 + x)`) followed by the IEC 61966-2-1 sRGB OETF.
#[inline]
fn scene_linear_to_display_srgb(linear: f32) -> f32 {
    let clamped = linear.max(0.0);
    let rolled = clamped / (1.0 + clamped);
    if rolled <= SRGB_LINEAR_CUT {
        (rolled * SRGB_LINEAR_SLOPE).clamp(0.0, 1.0)
    } else {
        (SRGB_GAMMA_SCALE * rolled.powf(SRGB_INV_GAMMA) - SRGB_GAMMA_OFFSET).clamp(0.0, 1.0)
    }
}

/// Exports a standard 33³ Adobe/Iridas `.cube` 3D LUT mapping `ACEScct` AP1 `[0.0, 1.0]` inputs
/// to graded Rec.709 / sRGB `[0.0, 1.0]` outputs through the deterministic CPU reference grading
/// pipeline.
///
/// Spatial effects (`grain_amount`, `vignette_amount`, `light_leak_intensity`, `clarity`,
/// `halation_amount`, `sharpening`) are zeroed on the internal grading pass so that every 3D LUT
/// lattice point is spatially invariant.
///
/// # Errors
///
/// Returns a descriptive error string if the generated `.cube` text fails round-trip validation
/// through [`CubeLut3D::parse`].
// SAFETY-OF-CAST: 33^3 lattice indices (0..33) and [0, 255] u8 samples fit losslessly in f32/u32/u8.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "33^3 lattice indices (0..33) and clamped [0.0, 255.0] channels fit in f32, u32, and u8"
)]
pub fn export_aces_cct_look_cube_lut(
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    title: &str,
) -> Result<String, String> {
    let dim = SHADER_BUFFER_LUT_DIM;
    let total_points = dim * dim * dim;
    let denom = (dim - 1) as f32;

    let base_recipe = match stock_id {
        Some(stock) if *recipe == FilmRecipe::default() => preset_for_stock(stock).recipe,
        _ => recipe.clone(),
    };
    let mut lut_recipe = sanitize_recipe(base_recipe);
    lut_recipe.grain_amount = 0.0;
    lut_recipe.vignette_amount = 0.0;
    lut_recipe.light_leak_intensity = 0.0;
    lut_recipe.clarity = 0.0;
    lut_recipe.halation_amount = 0.0;
    lut_recipe.sharpening = 0.0;
    lut_recipe.false_color_enabled = false;
    lut_recipe.zebra_stripes_enabled = false;
    lut_recipe.waveform_enabled = false;
    lut_recipe.peaking_sensitivity = 0.0;

    let mut input_rgb = Vec::with_capacity(total_points * RGB_CHANNELS);
    for b_idx in 0..dim {
        let b_cct = b_idx as f32 / denom;
        for g_idx in 0..dim {
            let g_cct = g_idx as f32 / denom;
            for r_idx in 0..dim {
                let r_cct = r_idx as f32 / denom;
                let ap1_linear = aces_cct_decode_rgb([r_cct, g_cct, b_cct]);
                let srgb_linear = ap1_to_srgb_linear(ap1_linear);
                for ch in srgb_linear {
                    let srgb = scene_linear_to_display_srgb(ch);
                    input_rgb.push((srgb * LUMINANCE_MAX).round() as u8);
                }
            }
        }
    }

    let graded_bytes = cpu_grade_rgb_reference(
        &input_rgb,
        (dim * dim) as u32,
        dim as u32,
        &lut_recipe,
        stock_id,
    );
    if graded_bytes.len() != total_points * RGB_CHANNELS {
        return Err(format!(
            "unexpected graded LUT buffer length {}, expected {}",
            graded_bytes.len(),
            total_points * RGB_CHANNELS
        ));
    }

    let cleaned_title: String = title
        .trim()
        .chars()
        .filter(|&c| c != '"' && c != '\n' && c != '\r')
        .collect();
    let header_title = if cleaned_title.is_empty() {
        DEFAULT_CUBE_TITLE
    } else {
        cleaned_title.as_str()
    };

    let mut cube = String::with_capacity(total_points * 32 + 128);
    writeln!(
        cube,
        "# Generated by Filmic Engine (ACEScct AP1 -> Rec.709)"
    )
    .map_err(|e| e.to_string())?;
    writeln!(cube, "TITLE \"{header_title}\"").map_err(|e| e.to_string())?;
    writeln!(cube, "LUT_3D_SIZE {dim}").map_err(|e| e.to_string())?;
    writeln!(cube, "DOMAIN_MIN 0.0 0.0 0.0").map_err(|e| e.to_string())?;
    writeln!(cube, "DOMAIN_MAX 1.0 1.0 1.0").map_err(|e| e.to_string())?;

    for px in graded_bytes.as_chunks::<RGB_CHANNELS>().0 {
        let r = f32::from(px[0]) / LUMINANCE_MAX;
        let g = f32::from(px[1]) / LUMINANCE_MAX;
        let b = f32::from(px[2]) / LUMINANCE_MAX;
        writeln!(cube, "{r:.6} {g:.6} {b:.6}").map_err(|e| e.to_string())?;
    }

    let parsed = CubeLut3D::parse(&cube)?;
    if parsed.dimension != dim || parsed.rgba_floats.len() != total_points * LUT_TEXEL_COMPONENTS {
        return Err(format!(
            "exported .cube validation mismatch: dim={}",
            parsed.dimension
        ));
    }

    Ok(cube)
}

#[cfg(test)]
#[path = "aces_cct_tests.rs"]
mod tests;
