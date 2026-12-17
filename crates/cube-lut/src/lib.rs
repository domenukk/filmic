//! Adobe/Iridas `.cube` 3D LUT parser, serializer, lattice resampler, and `wide::f32x8` SIMD
//! tetrahedral and Fritsch-Carlson monotone PCHIP interpolation across `sRGB`, `Linear Rec.2020`,
//! Academy `ACEScct` (`AP1`), and `Apple Log` (`BT.2020`).
//!
//! # Example
//!
//! ```rust
//! use cube_lut::{CubeLut3D, CubeLutError, LutColorSpace, LutInterpolationMode, format_cube_lut};
//!
//! let mut lattice = Vec::with_capacity(27);
//! for b in 0..3 {
//!     for g in 0..3 {
//!         for r in 0..3 {
//!             lattice.push([r as f32 * 0.5, g as f32 * 0.5, b as f32 * 0.5]);
//!         }
//!     }
//! }
//! let cube_text = format_cube_lut(&lattice, 3, "Neutral", LutColorSpace::PostDisplay, 6)?;
//! let lut = CubeLut3D::parse(&cube_text)?;
//! assert!(lut.is_identity());
//! let px = lut.sample_with_mode([0.3, 0.6, 0.9], LutInterpolationMode::MonotonePchip);
//! assert!((px[0] - 0.3).abs() < 1.0e-5 && (px[2] - 0.9).abs() < 1.0e-5);
//! # Ok::<(), CubeLutError>(())
//! ```

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod aces;
mod blend;
mod cube;
mod error;
mod formats;
mod interp_simd;
mod qa;
mod shaper;

pub use blend::blend_cube_lut_text_strength;
pub use error::CubeLutError;
pub use formats::{
    DEFAULT_HALD_LEVEL, HaldClutGeometry, LUT_3DL_OUT_MAX, LUT_3DL_SHAPER_MAX, MAX_3DL_DIM,
    MAX_HALD_LEVEL, MIN_3DL_DIM, MIN_HALD_LEVEL, OcioLutTopology, OcioV2ConfigSpec,
    decode_hald_clut_rgb16, format_3dl_lut, format_ocio_v2_config, pack_hald_clut_rgb8,
    pack_hald_clut_rgb16, parse_3dl_lut,
};
pub use qa::{
    CubeLutQaIssue, CubeLutQaReport, CubeLutQaThresholds, CubeLutRoundTripQa, analyze_cube_lut_qa,
    ciede2000_srgb, evaluate_lut_round_trip_de00,
};

pub use aces::{
    ACESCC_CUT_LINEAR, ACESCC_CUT_LOG, ACESCC_MAX_LOG, ACESCC_MIN_LINEAR, ACESCC_MIN_LOG,
    ACESCC_TOE_INV_SCALE, ACESCC_TOE_SCALE, ACESCCT_A, ACESCCT_B, ACESCCT_CUT_LINEAR,
    ACESCCT_CUT_LOG, ACESCCT_MAX_LOG, ACESCCT_OFFSET, ACESCCT_SLOPE, ACESCCT_TOE_MAX,
    AP1_TO_SRGB_LINEAR_MATRIX, SRGB_LINEAR_TO_AP1_MATRIX, SRGB_LINEAR_TO_XYZ_D50_MATRIX,
    XYZ_D50_TO_AP1_MATRIX, aces_cc_decode, aces_cc_decode_rgb, aces_cc_encode, aces_cc_encode_rgb,
    aces_cct_decode, aces_cct_decode_rgb, aces_cct_encode, aces_cct_encode_rgb, ap1_to_srgb_linear,
    apple_log_decode, apple_log_encode, camera_to_ap1, iec_61966_2_1_eotf, iec_61966_2_1_oetf,
    linear_rec2020_to_srgb, linear_srgb_to_rec2020, scene_linear_to_display_srgb,
    srgb_linear_to_ap1,
};
pub use cube::{
    CubeLut3D, LUT_TEXEL_COMPONENTS, LutColorSpace, LutInterpolationMode,
    MAX_NATIVE_CUSTOM_LUT_DIM, SHADER_BUFFER_LUT_DIM, SHADER_IMAGE3D_LUT_DIM, format_cube_lut,
    format_cube_lut_with_header_comment, generate_aces_cct_display_srgb_lattice,
    infer_lut_dim_from_rgba_floats, parse_rgb_triple,
};
pub use interp_simd::{
    apply_lut_pchip_plane_in_place_simd, apply_lut_tetrahedral_plane_in_place_simd,
    evaluate_lut_in_space_cpu, fc_monotone_slope_scalar, fc_monotone_slope_simd, pchip_1d_scalar,
    pchip_1d_simd, sample_packed_lut_pchip, sample_packed_lut_pchip_block_simd,
    sample_packed_lut_tetrahedral, sample_packed_lut_tetrahedral_block_simd,
};
pub use shaper::{
    CubeLut, CubeShaper1D, MAX_SUPPORTED_SHAPER_1D_SIZE, MIN_SUPPORTED_SHAPER_1D_SIZE,
    parse_input_range_pair,
};
