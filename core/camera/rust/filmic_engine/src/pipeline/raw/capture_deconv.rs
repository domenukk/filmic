//! 4-iteration clip-safe `mCoV` Richardson-Lucy (`RL`) optical PSF capture deconvolution
//! re-exported from [`raw_develop`], plus [`FilmRecipe`] configuration constructors.

pub use raw_develop::{
    CaptureDeconvConfig, CaptureDeconvUniforms, cpu_capture_deconv_rl,
    cpu_capture_deconv_rl_in_place,
};

use super::resolve_bayer_noise_ab_for_recipe;
use crate::{
    constants::CAPTURE_DECONV_DEFAULT_SIGMA_PX, pipeline::dng_opcode::DngNoiseModel,
    recipe::FilmRecipe,
};

const SHARPEN_SIGMA_BASE_PX: f32 = 0.56;
const SHARPEN_SIGMA_SLOPE_PX: f32 = 0.24;
const MAX_SHARPEN_SIGMA_INPUT: f32 = 1.5;

/// Extension constructors building [`CaptureDeconvConfig`] from a [`FilmRecipe`].
pub trait CaptureDeconvRecipeExt {
    /// Resolves [`CaptureDeconvConfig`] directly from `recipe` using full-frame optical scaling.
    #[must_use]
    fn from_recipe(recipe: &FilmRecipe) -> Self;

    /// Resolves [`CaptureDeconvConfig`] from `recipe`, optional [`DngNoiseModel`], and `crop_factor`.
    #[must_use]
    fn from_recipe_and_noise(
        recipe: &FilmRecipe,
        dng_noise: Option<DngNoiseModel>,
        crop_factor: f32,
    ) -> Self;
}

impl CaptureDeconvRecipeExt for CaptureDeconvConfig {
    fn from_recipe(recipe: &FilmRecipe) -> Self {
        Self::from_recipe_and_noise(recipe, None, 1.0)
    }

    fn from_recipe_and_noise(
        recipe: &FilmRecipe,
        dng_noise: Option<DngNoiseModel>,
        crop_factor: f32,
    ) -> Self {
        let requested = if recipe.capture_sharpening.is_finite() && recipe.capture_sharpening > 0.0
        {
            recipe.capture_sharpening
        } else if recipe.sharpening.is_finite() && recipe.sharpening > 0.0 {
            recipe.sharpening
        } else {
            return Self::new(CAPTURE_DECONV_DEFAULT_SIGMA_PX, 0.0, 0.0, 0.0);
        };
        let (noise_a, noise_b) = resolve_bayer_noise_ab_for_recipe(recipe, dng_noise);
        let strength = requested.clamp(0.0, 1.0);
        let eff_crop = if crop_factor.is_finite() && crop_factor > 1.0 {
            crop_factor
        } else {
            1.0
        };
        let scaled_sigma = (SHARPEN_SIGMA_BASE_PX
            + SHARPEN_SIGMA_SLOPE_PX * requested.clamp(0.0, MAX_SHARPEN_SIGMA_INPUT))
            / eff_crop;
        Self::new(scaled_sigma, strength, noise_a, noise_b)
    }
}
