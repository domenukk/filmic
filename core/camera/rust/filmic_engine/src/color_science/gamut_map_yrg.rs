//! Closed-form `Kirk 2019 CIE 2006 LMS Yrg / Ych` constant-luminance, constant-hue ray-plane
//! gamut mapping delegated to [`img_codecs`].

pub use img_codecs::{
    YRG_CUSP_KNEE_START, lms_2006_to_rec2020, lms_2006_to_yrg, rec2020_to_lms_2006, rec2020_to_yrg,
    ych_to_yrg, yrg_soft_knee_ray_scale, yrg_to_lms_2006, yrg_to_rec2020, yrg_to_ych,
};

use super::working_space::OutputColorSpace;
use crate::constants::RGB_CHANNELS;

/// Closed-form Kirk 2019 CIE 2006 LMS `Yrg` constant-luminance, constant-hue analytical ray-plane
/// gamut mapping from linear ITU-R BT.2020 (`D65`) into linear `target` RGB (`[0.0, 1.0]^3`).
#[inline]
#[must_use]
pub fn gamut_map_linear_rec2020_yrg(
    rec2020: [f32; RGB_CHANNELS],
    target: OutputColorSpace,
) -> [f32; RGB_CHANNELS] {
    img_codecs::gamut_map_linear_rec2020_yrg(rec2020, target.into_codec())
}

/// Maps linear ITU-R BT.2020 (`D65`) into `target` (`sRGB` or `Display P3`) via closed-form
/// Kirk 2019 `Yrg` ray-plane gamut mapping and applies the IEC 61966-2-1 OETF (`[0.0, 1.0]`).
#[inline]
#[must_use]
pub fn gamut_map_and_encode_rec2020_yrg(
    rec2020: [f32; RGB_CHANNELS],
    target: OutputColorSpace,
) -> [f32; RGB_CHANNELS] {
    img_codecs::gamut_map_and_encode_rec2020_yrg(rec2020, target.into_codec())
}

/// Maps an entire `Linear Rec.2020 (D65)` float plane in place to IEC 61966-2-1 encoded
/// `target` (`sRGB` or `Display P3`) `[0.0, 1.0]` values using `wide::f32x8` SIMD (+ `rayon`).
pub fn gamut_map_and_encode_rec2020_plane_in_place_simd(
    plane: &mut [[f32; RGB_CHANNELS]],
    target: OutputColorSpace,
) {
    img_codecs::gamut_map_and_encode_rec2020_plane_in_place_simd(plane, target.into_codec());
}

/// Maps a `Linear Rec.2020 (D65)` float plane into packed 8-bit `RGB8` bytes in `target`
/// (`OutputColorSpace::Srgb` or `OutputColorSpace::DisplayP3`) using `wide::f32x8` SIMD.
#[must_use]
pub fn gamut_map_rec2020_plane_to_rgb8_simd(
    plane: &[[f32; RGB_CHANNELS]],
    target: OutputColorSpace,
) -> Vec<u8> {
    img_codecs::gamut_map_rec2020_plane_to_rgb8_simd(plane, target.into_codec())
}
