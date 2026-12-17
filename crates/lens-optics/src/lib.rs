//! Reusable `wide::f32x8` / `wide::f32x4` SIMD optical finishing kernels, Dark-Channel +
//! He–Sun–Tang `O(N)` guided-filter transmission dehaze, oriented Beer–Lambert graduated ND/color
//! glass filters, and aspect-aware Brown-Conrady inscribed-crop solver matched to WGSL shaders.
//!
//! # Example
//!
//! ```rust
//! use lens_optics::{
//!     GraduatedNdConfig, apply_graduated_nd_pixel, apply_moire_suppression_3x3_simd,
//!     compute_brown_conrady_inscribed_scale,
//! };
//!
//! let center = [0.62_f32, 0.42, 0.30];
//! let alternating = [[0.30_f32, 0.52, 0.62]; 8];
//! let damped = apply_moire_suppression_3x3_simd(center, &alternating, 1.0);
//! assert!((damped[0] - damped[2]).abs() < (center[0] - center[2]).abs() * 0.25);
//! assert!(compute_brown_conrady_inscribed_scale(1.5, 0.25, 0.0) < 1.0);
//!
//! let nd = GraduatedNdConfig::neutral(2.0, 0.5, 0.0, 0.2);
//! let sky = apply_graduated_nd_pixel([0.8, 0.8, 0.8], 0.5, 0.05, &nd);
//! assert!((sky[0] - 0.2).abs() < 1.0e-5);
//! ```

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod dehaze_fast;
mod dehaze_guided;
mod distortion;
mod error;
mod finishing_simd;
mod grad_nd;
mod spatial_filters;

pub use dehaze_fast::{
    FAST_GUIDED_DEHAZE_MIN_DIM, FAST_GUIDED_DEHAZE_SUBSAMPLE, FastGuidedDehazeGrid,
    fast_guided_dehaze_grid,
};
pub use dehaze_guided::{
    AIRLIGHT_MAX_CHANNEL, AIRLIGHT_MIN_CHANNEL, AIRLIGHT_PYRAMID_MAX_EDGE,
    DEFAULT_GUIDED_FILTER_EPS, DEFAULT_GUIDED_FILTER_RADIUS, DEFAULT_GUIDED_MIN_TRANSMISSION,
    DEFAULT_GUIDED_PATCH_RADIUS, DEFAULT_SKY_GUARD_END, DEFAULT_SKY_GUARD_START,
    GuidedDehazeConfig, GuidedDehazeReport, GuidedDehazeScratch, MAX_GUIDED_DEHAZE_STRENGTH,
    MIN_ALLOWED_TRANSMISSION, MIN_GUIDED_DEHAZE_STRENGTH, MIN_GUIDED_FILTER_EPS,
    apply_guided_dehaze_plane_simd, apply_guided_dehaze_plane_with_scratch, apply_guided_fog_pixel,
    compute_guided_dehaze_transmission, estimate_guided_dehaze_airlight,
    recover_guided_dehaze_pixel,
};
pub use distortion::{
    apply_brown_conrady_uv_inscribed, compute_brown_conrady_inscribed_scale,
    try_apply_brown_conrady_uv_inscribed, try_compute_brown_conrady_inscribed_scale,
};
pub use error::LensOpticsError;
pub use finishing_simd::{
    AUTO_LENS_CORRECTION_FLAG_BIT, DIFFUSION_CORE_MAX_PX, DIFFUSION_CORE_MIN_PX,
    DIFFUSION_CORE_RADIUS_FACTOR, DIFFUSION_CORE_TAP_AXIAL, DIFFUSION_CORE_TAP_CENTER,
    DIFFUSION_CORE_TAP_CORNER, DIFFUSION_CORE_WEIGHT_RGB, DIFFUSION_DEFAULT_GAUGE_MM,
    DIFFUSION_MAX_GAUGE_MM, DIFFUSION_MAX_SCATTER_FRACTION, DIFFUSION_MAX_SPATIAL_SCALE,
    DIFFUSION_MIN_GAUGE_MM, DIFFUSION_MIN_SPATIAL_SCALE, DIFFUSION_WIDE_WEIGHT_RGB,
    LENS_OPTICS_EPSILON, MAX_DEHAZE_AMOUNT, MIN_DEHAZE_AMOUNT, apply_axial_defringe_12tap_simd,
    apply_diffusion_and_dehaze_row_simd, apply_moire_suppression_3x3_simd,
    apply_optical_dehaze_pixel, apply_optical_diffusion_pixel,
    apply_physical_diffusion_and_dehaze_pixel, apply_physical_diffusion_and_dehaze_row_simd,
    compute_diffusion_core_radius_px, pack_low16_with_unit_hi, pack_seed_flags_and_dehaze,
    try_apply_diffusion_and_dehaze_row_simd, try_apply_physical_diffusion_and_dehaze_row_simd,
    unpack_dehaze_hi, unpack_unit_hi,
};
pub use grad_nd::{
    DEFAULT_GRAD_ND_ANCHOR_X, DEFAULT_GRAD_ND_ANCHOR_Y, DEFAULT_GRAD_ND_SOFTNESS,
    DEFAULT_GRAD_ND_TINT_RGB, GraduatedNdConfig, MAX_GRAD_ND_SOFTNESS, MAX_GRAD_ND_STOPS,
    apply_graduated_nd_pixel, apply_graduated_nd_plane_simd, evaluate_graduated_nd_transmittance,
    evaluate_graduated_nd_weight,
};
