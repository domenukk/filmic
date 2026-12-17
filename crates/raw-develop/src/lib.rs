//! GPU (`gpu-compute` WGSL) and `wide::f32x8` SIMD + Rayon Bayer and Quad-Bayer camera RAW sensor
//! development: `4×4` Quad-Bayer remosaicing, 4-phase linearization & 3-pass cube-root Opposed
//! Highlight Reconstruction, automatic Green-anchored lateral chromatic aberration correction,
//! Ratio Corrected Demosaicing (`RCD` + High-ISO Dual `Wiener LMMSE`) & `5×5` Malvar-He-Cutler
//! (`MHC`), Generalized Anscombe VST + 3/5-scale `Y0U0V0` à-trous wavelet denoising, 4-iteration
//! Richardson-Lucy capture deconvolution, and multi-frame low-light & HDR burst alignment/merging.
//!
//! # Example
//!
//! ```rust
//! use dng_io::BayerCfa;
//! use raw_develop::{
//!     BayerPrepareHlreconConfig, CaptureDeconvConfig, DemosaicRcdConfig,
//!     cpu_capture_deconv_rl_in_place, cpu_prepare_and_hlrecon_bayer,
//!     cpu_rcd_demosaic_bayer_f32,
//! };
//!
//! let (width, height) = (16_usize, 12_usize);
//! let samples: Vec<u16> = (0_u16..(16 * 12)).map(|i| 64 + (i % 16) * 40).collect();
//!
//! let prep = BayerPrepareHlreconConfig {
//!     width,
//!     height,
//!     cfa: BayerCfa::Rggb,
//!     phase_black_levels: [64.0; 4],
//!     phase_white_levels: [1023.0; 4],
//!     wb_gains_rgb: [1.6, 1.0, 1.4],
//!     kappa_rgb: [1.0; 3],
//!     opcode_list_2: &[],
//!     hot_pixel_filter: true,
//!     highlight_recon: true,
//! };
//! let linear_cfa = cpu_prepare_and_hlrecon_bayer(&prep, &samples);
//!
//! let mut rgb = cpu_rcd_demosaic_bayer_f32(
//!     &linear_cfa,
//!     &DemosaicRcdConfig::new(16, 12, BayerCfa::Rggb),
//! )
//! .expect("RCD demosaic");
//! cpu_capture_deconv_rl_in_place(
//!     &mut rgb,
//!     16,
//!     12,
//!     &CaptureDeconvConfig::new(0.68, 0.5, 1.8e-4, 2.5e-6),
//! );
//! assert_eq!(rgb.len(), width * height);
//! assert!(rgb.iter().flatten().all(|v| v.is_finite()));
//! ```

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod alignment;
mod auto_ca;
mod burst_merge;
mod ca_defringe;
pub mod constants;
mod deconv_rl;
mod demosaic_mhc;
mod demosaic_neural;
mod demosaic_rcd;
mod demosaic_xtrans;
mod denoise_mosaic;
mod denoise_vst;
mod error;
mod false_color;
#[cfg(feature = "gpu")]
mod gpu;
#[cfg(feature = "gpu")]
mod gpu_ext;
mod hlrecon_pyramid;
mod prepare_hlrecon;
mod quad_bayer;

/// Pre-compiled WGSL shader templates (`bayer_prepare_and_hlrecon`, `auto_ca`, `demosaic_rcd`,
/// `demosaic_xtrans`, `denoise_mosaic`, `demosaic_neural`, `ca_defringe`, `burst_align_merge`,
/// `denoise_vst_atrous`, `capture_deconv_rl`, `hlrecon_pyramid`) for `gpu-compute` streams.
#[cfg(feature = "gpu")]
pub mod shaders {
    include!(concat!(env!("OUT_DIR"), "/raw_develop_shaders.rs"));
}

pub use alignment::{
    AlignmentModelKind, AlignmentOffset, BurstAlignmentWarp, CfaLumaPyramid, CfaPointMatch,
    CfaPyramidLevel, PlanarHomography, TileFlowField, align_linear_cfa_pyramids,
    calculate_alignment, calculate_bayer_alignment, estimate_ransac_homography,
    is_homography_near_identity, is_valid_planar_homography, parabolic_subpixel_offset,
    polish_homography_gauss_newton_l0, refine_dense_tile_flow, solve_affine_6dof,
    solve_homography_8dof,
};
pub use auto_ca::{
    AutoCaUniforms, LateralCaPolynomial, apply_auto_ca_cfa_f32_simd,
    apply_auto_ca_cfa_roi_f32_simd, apply_xtrans_auto_ca_cfa_f32_simd,
    estimate_or_reuse_auto_ca_for_roi, estimate_raw_lateral_ca_polynomial,
    estimate_scaled_auto_ca_polynomial, estimate_scaled_xtrans_auto_ca_polynomial,
    estimate_xtrans_auto_ca_polynomial, normalize_auto_ca_strength,
};
pub use burst_merge::{
    BURST_GPU_FLAG_IDENTITY_WARP, BURST_GPU_FLAG_IS_DARKEST, BURST_GPU_FLAG_IS_HDR,
    BURST_GPU_FLAG_IS_REF, BurstExposureSchedule, BurstFrameRole, BurstGpuFrameSpec,
    BurstGpuUniforms, BurstGpuWarpMode, BurstHighlightSafeguard, BurstMergeMode,
    FrameRadiometricExposure, LinearBurstFrame, MergedLinearBurst, StreamingLinearBurstMerger,
    WarpedSameColorCfa, align_linear_cfa_pair, align_linear_xtrans_cfa_pair,
    merge_linear_cfa_burst, merge_linear_xtrans_cfa_burst, plan_burst_exposure_schedule,
    resample_same_color_cfa_subgrid, resample_same_color_cfa_subgrid_into,
    resample_same_color_xtrans_cfa, resample_same_color_xtrans_cfa_into,
    wiener_ghost_rejection_weight, wiener_ghost_rejection_weight_simd,
};
pub use ca_defringe::{
    CaDefringeConfig, CaDefringeUniforms, cpu_ca_defringe_in_place, cpu_ca_defringe_rgb_f32,
    try_cpu_ca_defringe_in_place, try_cpu_ca_defringe_rgb_f32,
};
pub use constants::pack_cfa_quad_colors;
pub use deconv_rl::{
    CaptureDeconvConfig, CaptureDeconvUniforms, cpu_capture_deconv_rl,
    cpu_capture_deconv_rl_in_place,
};
pub use demosaic_mhc::{
    apply_dpc_5x5, cpu_mhc_demosaic_bayer_f32_unbounded, cpu_mhc_demosaic_bayer_u16_le,
    cpu_mhc_demosaic_bayer_u16_le_f32, quantize_rgb_float_plane,
};
pub use demosaic_neural::{
    DemosaicMethod, DemosaicNeuralConfig, DemosaicNeuralUniforms, NEURAL_DEMOSAIC_WEIGHT_COUNT,
    NeuralDemosaicWeights, NeuralWeightsError, cpu_half_size_demosaic_f32, cpu_neural_demosaic_f32,
};
pub use demosaic_rcd::{DemosaicRcdConfig, DemosaicRcdUniforms, cpu_rcd_demosaic_bayer_f32};
pub use demosaic_xtrans::{DemosaicXTransConfig, DemosaicXTransUniforms, cpu_xtrans_demosaic_f32};
pub use denoise_mosaic::{
    MOSAIC_DENOISE_FLAG_CLAMP_BOUNDS, MOSAIC_DENOISE_FLAG_FINAL_SCALE,
    MOSAIC_DENOISE_FLAG_FIRST_SCALE, MosaicDenoiseConfig, MosaicDenoiseUniforms, MosaicPhaseBounds,
    cpu_denoise_mosaic_f32, try_cpu_denoise_mosaic_f32,
};
pub use denoise_vst::{
    WaveletDenoiseConfig, WaveletDenoiseUniforms, WaveletScaleMode, cpu_denoise_vst_atrous,
    cpu_denoise_vst_atrous_in_place,
};
pub use error::RawDevelopError;
pub use false_color::suppress_false_color_and_specular_cpu;
#[cfg(feature = "gpu")]
pub use gpu::{HlreconPyramidScratch, RawDevelopGpuPipeline};
#[cfg(feature = "gpu")]
pub use gpu_ext::RawDevelopGpuExtPipeline;
pub use hlrecon_pyramid::{
    HlreconConfig, HlreconMode, HlreconMosaicCfa, HlreconPyramidConfig, HlreconPyramidStripPlan,
    HlreconPyramidUniforms, MAX_HLRECON_PYR_LEVELS, WIDE_CLIP_CLUSTER_MASK_SPAN,
    cpu_reconstruct_highlights_pyramid, mask_u8_has_wide_clipped_cluster,
    mask_u32_has_wide_clipped_cluster, mosaic_has_clipped_highlights,
    mosaic_has_wide_clipped_cluster,
};
pub use prepare_hlrecon::{
    BayerPrepareHlreconConfig, BayerPrepareHlreconUniforms, cpu_prepare_and_hlrecon_bayer,
    rawloader_rgbg_to_phase_slots,
};
pub use quad_bayer::{
    is_quad_bayer_mosaic, is_quad_bayer_mosaic_calibrated,
    remosaic_quad_bayer_for_prepare_if_needed, remosaic_quad_bayer_in_place,
    remosaic_quad_bayer_in_place_phase_f32, remosaic_quad_bayer_linear_f32_in_place,
    remosaic_quad_bayer_with_phase_blacks_f32,
};
