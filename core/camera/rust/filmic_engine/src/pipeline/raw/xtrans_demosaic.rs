//! Fujifilm X-Trans `6×6` CFA directional demosaicing re-exported from [`raw_develop`],
//! [`FilmRecipe`] configuration constructor, and full CPU scene-linear pre-grade pipeline
//! (optional `6×6` X-Trans pre-demosaic lateral CA -> `cpu_xtrans_demosaic_f32` -> optional VST
//! wavelets -> optional RL capture deconvolution).

pub use dng_io::{RawCfaLayout, XTransCfaPattern};
pub use raw_develop::{DemosaicXTransConfig, DemosaicXTransUniforms, cpu_xtrans_demosaic_f32};

use super::{
    CaptureDeconvConfig, CaptureDeconvRecipeExt, LateralCaPolynomial,
    apply_xtrans_auto_ca_cfa_f32_simd, cpu_capture_deconv_rl_in_place,
    estimate_scaled_xtrans_auto_ca_polynomial, resolve_bayer_noise_ab_for_recipe,
};
use crate::{constants::RGB_CHANNELS, pipeline::dng_opcode::DngNoiseModel, recipe::FilmRecipe};

/// Extension constructor building [`DemosaicXTransConfig`] from a [`FilmRecipe`].
pub trait DemosaicXTransRecipeExt {
    /// Builds [`DemosaicXTransConfig`] from sensor dimensions, [`XTransCfaPattern`], [`FilmRecipe`],
    /// and optional calibrated [`DngNoiseModel`].
    #[must_use]
    fn from_recipe_and_noise(
        width: u32,
        height: u32,
        cfa: XTransCfaPattern,
        recipe: &FilmRecipe,
        dng_noise: Option<DngNoiseModel>,
    ) -> Self;
}

impl DemosaicXTransRecipeExt for DemosaicXTransConfig {
    fn from_recipe_and_noise(
        width: u32,
        height: u32,
        cfa: XTransCfaPattern,
        recipe: &FilmRecipe,
        dng_noise: Option<DngNoiseModel>,
    ) -> Self {
        let (noise_a, noise_b) = resolve_bayer_noise_ab_for_recipe(recipe, dng_noise);
        Self {
            width,
            height,
            cfa,
            noise_a,
            noise_b,
            dpc_threshold: recipe.dpc_threshold,
            false_color_suppression: true,
        }
    }
}

/// Runs Fujifilm X-Trans `6×6` directional demosaicing on an unbounded scene-linear white-balanced
/// `f32` CFA plane, followed by optional WB-adaptive Generalized Anscombe VST + 5-scale `Y0U0V0`
/// À-Trous wavelet denoising and optional 4-iteration clip-safe Richardson-Lucy capture deconvolution.
///
/// # Errors
///
/// Returns an error if dimensions are zero or `cfa_f32` is shorter than `width * height`.
pub fn demosaic_xtrans_scene_linear_cpu(
    cfa_f32: &[f32],
    width: u32,
    height: u32,
    cfa: XTransCfaPattern,
    recipe: &FilmRecipe,
    dng_noise: Option<DngNoiseModel>,
) -> Result<Vec<[f32; RGB_CHANNELS]>, Box<dyn std::error::Error>> {
    let ca_amount = recipe.effective_raw_auto_ca_amount();
    let ca_poly = if ca_amount > 0.0 {
        estimate_scaled_xtrans_auto_ca_polynomial(cfa_f32, width, height, cfa, ca_amount)
    } else {
        None
    };
    demosaic_xtrans_scene_linear_cpu_with_ca_poly(
        cfa_f32, width, height, cfa, recipe, dng_noise, ca_poly,
    )
}

/// Variant of [`demosaic_xtrans_scene_linear_cpu`] accepting a pre-estimated [`LateralCaPolynomial`]
/// so callers tracking `pre_ca_applied` avoid running lateral CA estimation twice.
///
/// # Errors
///
/// Returns an error if dimensions are zero or `cfa_f32` is shorter than `width * height`.
pub(crate) fn demosaic_xtrans_scene_linear_cpu_with_ca_poly(
    cfa_f32: &[f32],
    width: u32,
    height: u32,
    cfa: XTransCfaPattern,
    recipe: &FilmRecipe,
    dng_noise: Option<DngNoiseModel>,
    ca_poly: Option<LateralCaPolynomial>,
) -> Result<Vec<[f32; RGB_CHANNELS]>, Box<dyn std::error::Error>> {
    let ca_corrected = ca_poly.map(|poly| {
        apply_xtrans_auto_ca_cfa_f32_simd(cfa_f32, width as usize, height as usize, cfa, poly)
    });
    let active_cfa = ca_corrected.as_deref().unwrap_or(cfa_f32);
    let cfg = DemosaicXTransConfig::from_recipe_and_noise(width, height, cfa, recipe, dng_noise);
    let mut cam_rgb = cpu_xtrans_demosaic_f32(active_cfa, &cfg)?;
    let stock_id = recipe.film_stock;
    let vst_cfg = <crate::cpu_reference::WaveletDenoiseConfig as crate::cpu_reference::WaveletDenoiseRecipeExt>::from_recipe_and_noise(
        recipe,
        dng_noise,
        stock_id,
        crate::cpu_reference::capture_wavelet_scale_mode_for_recipe(recipe),
    );
    if vst_cfg.is_active() {
        crate::cpu_reference::cpu_denoise_vst_atrous_in_place(
            &mut cam_rgb,
            width,
            height,
            &vst_cfg,
        );
    }
    let deconv_cfg = CaptureDeconvConfig::from_recipe_and_noise(recipe, dng_noise, 1.0);
    if deconv_cfg.is_active() {
        cpu_capture_deconv_rl_in_place(&mut cam_rgb, width, height, &deconv_cfg);
    }
    Ok(cam_rgb)
}
