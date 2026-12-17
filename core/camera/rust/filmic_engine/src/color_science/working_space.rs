//! Wide-gamut `Linear Rec.2020 (D65)` working space, [`OutputColorSpace`] (`sRGB` / `Display P3`)
//! selection, IEC 61966-2-1 transfer curves (delegated to [`img_codecs`]), and smooth $C^1$
//! achromatic-distance out-of-gamut compression (`compress_out_of_gamut_rec2020`, scalar +
//! `wide::f32x8` SIMD).

pub use img_codecs::{
    COLOR_SPACE_LABEL_DISPLAY_P3, COLOR_SPACE_LABEL_SRGB, iec_61966_2_1_eotf, iec_61966_2_1_oetf,
    srgb_u8_to_linear_lut,
};
#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use wide::f32x8;

use crate::constants::{
    GAMUT_COMPRESS_ACHROMATIC_FLOOR, GAMUT_COMPRESS_HEADROOM, GAMUT_COMPRESS_THRESHOLD,
    OUTPUT_COLOR_SPACE_DISPLAY_P3_CODE, OUTPUT_COLOR_SPACE_SRGB_CODE, RGB_CHANNELS,
    XYZ_D50_TO_REC2020_D65,
};

const SIMD_LANES: usize = 8;
#[cfg(not(target_arch = "wasm32"))]
const MIN_PARALLEL_BLOCKS: usize = 8_192;

/// Strongly-typed output delivery gamut resolved from [`crate::recipe::FilmRecipe::color_space`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum OutputColorSpace {
    /// Standard IEC 61966-2-1 sRGB (`D65` white, Rec.709 primaries, sRGB piecewise OETF).
    #[default]
    Srgb = 0,
    /// SMPTE EG 432-1 / Apple Display P3 (`D65` white, DCI-P3 primaries, IEC 61966-2-1 OETF).
    DisplayP3 = 1,
}

impl OutputColorSpace {
    /// Returns all canonical [`OutputColorSpace`] variants in selector order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[Self::Srgb, Self::DisplayP3]
    }

    /// Integer code (`0 = sRGB`, `1 = Display P3`).
    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }

    /// Reconstructs an [`OutputColorSpace`] from its integer code (`0 = sRGB`, `1 = Display P3`).
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::DisplayP3,
            _ => Self::Srgb,
        }
    }

    /// Converts into [`img_codecs::OutputColorSpace`].
    #[inline]
    #[must_use]
    pub const fn into_codec(self) -> img_codecs::OutputColorSpace {
        match self {
            Self::Srgb => img_codecs::OutputColorSpace::Srgb,
            Self::DisplayP3 => img_codecs::OutputColorSpace::DisplayP3,
        }
    }

    /// Converts from [`img_codecs::OutputColorSpace`].
    #[inline]
    #[must_use]
    pub const fn from_codec(space: img_codecs::OutputColorSpace) -> Self {
        match space {
            img_codecs::OutputColorSpace::Srgb => Self::Srgb,
            img_codecs::OutputColorSpace::DisplayP3 => Self::DisplayP3,
        }
    }

    /// Parses [`crate::recipe::FilmRecipe::color_space`] case-insensitively (`"Display P3"`,
    /// `"display-p3"`, `"display_p3"`, `"displayp3"`, `"p3"`, `"dci-p3"` -> [`Self::DisplayP3`];
    /// all other strings default to [`Self::Srgb`]).
    #[must_use]
    pub fn from_recipe_color_space(raw: &str) -> Self {
        Self::from_codec(img_codecs::OutputColorSpace::from_label(raw))
    }

    /// Returns the canonical human-readable `FilmRecipe::color_space` label (`"sRGB"` or `"Display P3"`).
    #[must_use]
    pub const fn canonical_label(self) -> &'static str {
        self.into_codec().canonical_label()
    }

    /// Float uniform code uploaded in `FilmSimUniforms::output_color_space`.
    #[must_use]
    pub const fn uniform_code(self) -> f32 {
        match self {
            Self::Srgb => OUTPUT_COLOR_SPACE_SRGB_CODE,
            Self::DisplayP3 => OUTPUT_COLOR_SPACE_DISPLAY_P3_CODE,
        }
    }

    /// Reconstructs [`OutputColorSpace`] from `FilmSimUniforms::output_color_space`.
    #[must_use]
    pub fn from_uniform_code(code: f32) -> Self {
        if code >= 0.5 {
            Self::DisplayP3
        } else {
            Self::Srgb
        }
    }

    /// Returns the embedded ICC v2/v4 profile bytes (`SRGB_ICC_PROFILE` or `DISPLAY_P3_ICC_PROFILE`).
    #[must_use]
    pub const fn icc_profile_bytes(self) -> &'static [u8] {
        self.into_codec().icc_profile_bytes()
    }

    /// Returns the `3×3` row-major linear matrix mapping ITU-R BT.2020 (`D65`) to this target gamut (`D65`).
    #[must_use]
    pub const fn rec2020_to_target_matrix(self) -> &'static [[f32; 3]; 3] {
        match self {
            Self::Srgb => &img_codecs::REC2020_TO_SRGB,
            Self::DisplayP3 => &img_codecs::REC2020_TO_DISPLAY_P3,
        }
    }

    /// Returns the `3×3` row-major linear matrix mapping this target gamut (`D65`) to ITU-R BT.2020 (`D65`).
    #[must_use]
    pub const fn target_to_rec2020_matrix(self) -> &'static [[f32; 3]; 3] {
        match self {
            Self::Srgb => &img_codecs::SRGB_TO_REC2020,
            Self::DisplayP3 => &img_codecs::DISPLAY_P3_TO_REC2020,
        }
    }
}

impl From<OutputColorSpace> for img_codecs::OutputColorSpace {
    #[inline]
    fn from(space: OutputColorSpace) -> Self {
        space.into_codec()
    }
}

impl From<img_codecs::OutputColorSpace> for OutputColorSpace {
    #[inline]
    fn from(space: img_codecs::OutputColorSpace) -> Self {
        Self::from_codec(space)
    }
}

/// Multiplies a `3×3` row-major matrix by a 3-element vector.
#[inline]
#[must_use]
pub const fn mat3_mul_vec3(m: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

/// Converts CIE XYZ (`D50` PCS) to linear ITU-R BT.2020 (`D65`).
#[inline]
#[must_use]
pub const fn xyz_d50_to_linear_rec2020(xyz_d50: [f32; 3]) -> [f32; 3] {
    mat3_mul_vec3(&XYZ_D50_TO_REC2020_D65, xyz_d50)
}

/// Converts linear IEC 61966-2-1 sRGB (`D65`) to linear ITU-R BT.2020 (`D65`).
#[inline]
#[must_use]
pub const fn linear_srgb_to_rec2020(srgb: [f32; 3]) -> [f32; 3] {
    mat3_mul_vec3(&img_codecs::SRGB_TO_REC2020, srgb)
}

/// Converts linear ITU-R BT.2020 (`D65`) to linear IEC 61966-2-1 sRGB (`D65`).
#[inline]
#[must_use]
pub const fn linear_rec2020_to_srgb(rec2020: [f32; 3]) -> [f32; 3] {
    mat3_mul_vec3(&img_codecs::REC2020_TO_SRGB, rec2020)
}

/// Converts linear Display P3 (`D65`) to linear ITU-R BT.2020 (`D65`).
#[inline]
#[must_use]
pub const fn linear_display_p3_to_rec2020(p3: [f32; 3]) -> [f32; 3] {
    mat3_mul_vec3(&img_codecs::DISPLAY_P3_TO_REC2020, p3)
}

/// Converts linear ITU-R BT.2020 (`D65`) to linear Display P3 (`D65`).
#[inline]
#[must_use]
pub const fn linear_rec2020_to_display_p3(rec2020: [f32; 3]) -> [f32; 3] {
    mat3_mul_vec3(&img_codecs::REC2020_TO_DISPLAY_P3, rec2020)
}

/// Exact power-of-two downscale (`2^-4 = 0.0625`) matching `gamut_map_yrg.tmpl.wgsl` so
/// `s_a - s_c <= 4.26e37` never overflows `f32` and `1 / s_a >= 4.7e-38 >> f32::MIN_POSITIVE`
/// never flushes to zero under GPU FTZ across finite inputs up to `±f32::MAX`.
const GAMUT_COMPRESS_PRESCALE: f32 = 0.0625;
/// Above `d >= 1e12`, `GAMUT_COMPRESS_HEADROOM / excess <= 1.85e-13 << 2^-24` so in `f32`,
/// `1.0 + headroom / excess == 1.0` and `a * (1.0 - d_comp) == 0.0` identically.
const GAMUT_COMPRESS_SATURATE_D: f32 = 1.0e12;
const GAMUT_COMPRESS_INV_SATURATE_D: f32 = 1.0 / GAMUT_COMPRESS_SATURATE_D;
const GAMUT_COMPRESS_MIN_EXCESS: f32 = 1.0e-12;

#[inline]
const fn is_finite_rgb(rgb: [f32; RGB_CHANNELS]) -> bool {
    rgb[0].is_finite() && rgb[1].is_finite() && rgb[2].is_finite()
}

#[inline]
const fn is_pos_inf_f32(value: f32) -> bool {
    value.is_infinite() && value.is_sign_positive()
}

#[inline]
const fn is_neg_inf_f32(value: f32) -> bool {
    value.is_infinite() && value.is_sign_negative()
}

#[inline]
const fn sanitize_nan_f32(value: f32) -> f32 {
    if value.is_nan() { 0.0 } else { value }
}

#[inline]
fn compress_achromatic_channel_scalar(orig: f32, scaled_a: f32, achromatic: f32) -> f32 {
    if is_neg_inf_f32(orig) {
        return 0.0;
    }
    let scaled_diff = scaled_a - orig * GAMUT_COMPRESS_PRESCALE;
    if scaled_diff * GAMUT_COMPRESS_INV_SATURATE_D >= scaled_a {
        return 0.0;
    }
    let dist = scaled_diff / scaled_a;
    if dist <= GAMUT_COMPRESS_THRESHOLD {
        return orig;
    }
    let excess = dist - GAMUT_COMPRESS_THRESHOLD;
    let compressed_d = GAMUT_COMPRESS_THRESHOLD
        + GAMUT_COMPRESS_HEADROOM / (1.0 + GAMUT_COMPRESS_HEADROOM / excess);
    achromatic * (1.0 - compressed_d)
}

/// Smooth $C^1$ achromatic-distance Reference Gamut Compression in `Linear Rec.2020 (D65)`.
///
/// Normalizes by `A = max(R, G, B, 1e-6)`, leaves all interior colors with
/// `d_c = (A - C_c) / A <= 0.815` **bit-for-bit untouched (exact identity)**, and smoothly
/// compresses `d_c > 0.815` into `[0.815, 1.0)` with exact first-derivative continuity
/// ($f'(0.815^-) = f'(0.815^+) = 1.0$), preventing narrowband `450 nm` blue/magenta concert LEDs
/// from hard-clamping `< 0.0` into posterized cyan blobs.
///
/// Sanitizes `NaN` channels to `0.0`, preserves `+Inf` channels (`+Inf -> +Inf`, finite -> `0.0`),
/// maps `-Inf` channels to the exact asymptotic limit `0.0`, and applies `2^-4` prescaling with
/// `H / (1 + H / excess)` for identical finite output across scalar CPU, SIMD, and WGSL up to
/// `±f32::MAX`.
#[inline]
#[must_use]
pub fn compress_out_of_gamut_rec2020(rgb_rec2020: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
    let san = rgb_rec2020.map(sanitize_nan_f32);
    if san.iter().any(|&v| is_pos_inf_f32(v)) {
        return san.map(|v| if is_pos_inf_f32(v) { v } else { 0.0 });
    }
    let peak = san[0].max(san[1]).max(san[2]);
    if peak <= 0.0 {
        return [0.0, 0.0, 0.0];
    }
    let achromatic = peak.max(GAMUT_COMPRESS_ACHROMATIC_FLOOR);
    let scaled_a = achromatic * GAMUT_COMPRESS_PRESCALE;
    [
        compress_achromatic_channel_scalar(san[0], scaled_a, achromatic),
        compress_achromatic_channel_scalar(san[1], scaled_a, achromatic),
        compress_achromatic_channel_scalar(san[2], scaled_a, achromatic),
    ]
}

#[inline]
fn compress_achromatic_distance_lanes(
    chan: f32x8,
    scaled_chan: f32x8,
    achromatic: f32x8,
    scaled_a: f32x8,
) -> f32x8 {
    let threshold = f32x8::splat(GAMUT_COMPRESS_THRESHOLD);
    let headroom = f32x8::splat(GAMUT_COMPRESS_HEADROOM);
    let sat_d = f32x8::splat(GAMUT_COMPRESS_SATURATE_D);
    let min_excess = f32x8::splat(GAMUT_COMPRESS_MIN_EXCESS);
    let scaled_diff = scaled_a - scaled_chan;
    let dist = (scaled_diff / scaled_a).min(sat_d);
    let excess = (dist - threshold).max(min_excess);
    let compressed_d = threshold + headroom / (f32x8::ONE + headroom / excess);
    let compressed_c = achromatic * (f32x8::ONE - compressed_d);
    let orig_arr = chan.to_array();
    let diff_arr = scaled_diff.to_array();
    let sa_arr = scaled_a.to_array();
    let dist_arr = dist.to_array();
    let comp_arr = compressed_c.to_array();
    f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|lane| {
        if diff_arr[lane] * GAMUT_COMPRESS_INV_SATURATE_D >= sa_arr[lane] {
            0.0
        } else if dist_arr[lane] <= GAMUT_COMPRESS_THRESHOLD {
            orig_arr[lane]
        } else {
            comp_arr[lane]
        }
    }))
}

#[inline]
fn compress_out_of_gamut_rec2020_block(
    block: &[[f32; RGB_CHANNELS]; SIMD_LANES],
) -> [[f32; RGB_CHANNELS]; SIMD_LANES] {
    if !block.iter().all(|&px| is_finite_rgb(px)) {
        return block.map(compress_out_of_gamut_rec2020);
    }
    let prescale = f32x8::splat(GAMUT_COMPRESS_PRESCALE);
    let red = f32x8::from(block.map(|px| px[0]));
    let green = f32x8::from(block.map(|px| px[1]));
    let blue = f32x8::from(block.map(|px| px[2]));
    let peak = red.max(green).max(blue);
    let achromatic = peak.max(f32x8::splat(GAMUT_COMPRESS_ACHROMATIC_FLOOR));
    let scaled_a = achromatic * prescale;
    let r_out =
        compress_achromatic_distance_lanes(red, red * prescale, achromatic, scaled_a).to_array();
    let g_out = compress_achromatic_distance_lanes(green, green * prescale, achromatic, scaled_a)
        .to_array();
    let b_out =
        compress_achromatic_distance_lanes(blue, blue * prescale, achromatic, scaled_a).to_array();
    let peak_arr = peak.to_array();
    std::array::from_fn(|lane| {
        if peak_arr[lane] <= 0.0 {
            [0.0, 0.0, 0.0]
        } else {
            [r_out[lane], g_out[lane], b_out[lane]]
        }
    })
}

/// Applies [`compress_out_of_gamut_rec2020`] in place across a `Linear Rec.2020` float plane
/// using `wide::f32x8` SIMD (+ `rayon` across large planes).
pub fn compress_out_of_gamut_rec2020_in_place_simd(plane: &mut [[f32; RGB_CHANNELS]]) {
    let (blocks, remainder) = plane.as_chunks_mut::<SIMD_LANES>();
    #[cfg(not(target_arch = "wasm32"))]
    {
        if blocks.len() >= MIN_PARALLEL_BLOCKS {
            blocks
                .par_iter_mut()
                .for_each(|blk| *blk = compress_out_of_gamut_rec2020_block(blk));
        } else {
            for blk in blocks {
                *blk = compress_out_of_gamut_rec2020_block(blk);
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        for blk in blocks {
            *blk = compress_out_of_gamut_rec2020_block(blk);
        }
    }
    for px in remainder {
        *px = compress_out_of_gamut_rec2020(*px);
    }
}
