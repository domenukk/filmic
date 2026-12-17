//! Physical lens optics geometry, coordinate warps, keystone homography, tile ROI backprojection,
//! and optical enums/constants shared between GPU shaders and the float32 CPU reference pipeline.
//!
//! Submodules implement:
//! - [`types`]: Enums and physical constants for coating tints, aperture blade counts, anamorphic
//!   desqueeze factors, framing aspect ratios, and Cauchy dispersion parameters.
//! - [`distortion`]: Non-linear Brown-Conrady radial distortion, anamorphic desqueeze UV warps,
//!   aspect-normalized half-diagonal radii, and framing mask geometry.
//! - [`keystone`]: $3\times 3$ horizon/keystone homography construction, inversion, and SIMD
//!   Lanczos3 / Mitchell-Netravali resampling.
//! - [`roi_backproject`]: Exact tile source ROI backprojection and spatial blur halo sizing.

pub mod distortion;
pub mod keystone;
pub mod roi_backproject;
pub mod types;

pub use distortion::{
    apply_anamorphic_desqueeze_uv, apply_brown_conrady_uv, apply_brown_conrady_uv_auto_crop,
    aspect_normalized_half_diag_r2, aspect_normalized_half_diag_radius, calculate_framing_bounds,
    compute_brown_conrady_inscribed_scale, evaluate_framing_mask_cpu,
};
pub use keystone::{
    HorizonKeystoneConfig, IDENTITY_HOMOGRAPHY_3X3, apply_homography_uv,
    build_inverse_keystone_homography, invert_homography_3x3, is_identity_homography,
    lanczos3_weight, mitchell_netravali_weight, resample_homography_lanczos3_rgb_f32_simd,
    resample_homography_mitchell_rgb_f32_simd, sample_lanczos3_rgb_f32, sample_mitchell_rgb_f32,
};
pub use roi_backproject::{
    BackprojectedSourceRoi, backproject_tile_source_roi, backproject_tile_source_roi_with_keystone,
    required_source_blur_halo_px, required_spatial_halo_px,
};
pub use types::{
    ANAMORPHIC_GAIN_SCALE, ANAMORPHIC_LUMA_THRESHOLD, AnamorphicCoating, AnamorphicDesqueeze,
    ApertureBladeCount, CAUCHY_BAND_COUNT, CAUCHY_BAND_OFFSETS, CAUCHY_DISPERSION_RATIO_BLUE_RED,
    CAUCHY_LAMBDAS_NM, DISPERSION_SCALE, FramingAspectRatio, FramingMaskOpacity, GHOST_INTENSITIES,
    GHOST_LUMA_THRESHOLD, GHOST_NODE_COUNT, GHOST_SCALES, STARBURST_LUMA_THRESHOLD,
    STARBURST_SCALE, STREAK_OFFSETS, STREAK_TAP_COUNT, STREAK_WEIGHTS,
};
