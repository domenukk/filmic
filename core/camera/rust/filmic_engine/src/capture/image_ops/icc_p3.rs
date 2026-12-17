//! Re-exports embedded `Display P3` / Apple Wide Color ICC profile detection and `wide::f32x8`
//! SIMD gamut conversion from [`img_codecs`].

pub use img_codecs::{
    DisplayP3TransferCurve, classify_icc_profile_bytes, convert_display_p3_rgb8_to_srgb_in_place,
    convert_srgb_rgb8_to_display_p3_in_place, decode_display_p3_rgb8_to_display_rec2020,
    decode_display_p3_rgb8_to_linear_rec2020, detect_embedded_display_p3_profile,
    extract_jpeg_icc_profile, extract_png_icc_profile, extract_webp_icc_profile,
};
