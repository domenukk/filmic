//! Generalized Anscombe VST + 3/5-scale `Y0U0V0` Edge-Avoiding À-Trous wavelet denoising
//! re-exported from [`raw_develop`], plus the [`FilmRecipe`]/[`FilmStockId`] constructor.

pub use raw_develop::{
    WaveletDenoiseConfig, WaveletDenoiseUniforms, WaveletScaleMode, cpu_denoise_vst_atrous,
    cpu_denoise_vst_atrous_in_place,
};

use crate::{
    constants::{
        VST_CHROMA_EDGE_WEIGHT, VST_EDGE_STOP_TAU, VST_MIN_NOISE_A, is_light_chroma_only_denoise,
    },
    pipeline::dng_opcode::DngNoiseModel,
    presets::{FilmStockId, StockSensitometry},
    recipe::FilmRecipe,
};

/// Resolves the canonical capture [`WaveletScaleMode`] for `recipe` identically across GPU and
/// CPU paths: light chroma-only preset denoise (`denoise_luma <= 1e-4 && 0 < denoise_chroma <= 0.15`)
/// uses fast 3-scale à-trous (`Preview3Scale`, zero luma smoothing and zero detail loss), while
/// explicit luma NR or heavier chroma NR keeps full 5-scale (`Full5Scale`).
#[inline]
#[must_use]
pub fn capture_wavelet_scale_mode_for_recipe(recipe: &FilmRecipe) -> WaveletScaleMode {
    if is_light_chroma_only_denoise(recipe.denoise_luma, recipe.denoise_chroma) {
        WaveletScaleMode::Preview3Scale
    } else {
        WaveletScaleMode::Full5Scale
    }
}

/// Extension constructor building [`WaveletDenoiseConfig`] from a [`FilmRecipe`].
pub trait WaveletDenoiseRecipeExt {
    /// Builds [`WaveletDenoiseConfig`] from `recipe`, optional [`DngNoiseModel`], optional
    /// [`FilmStockId`], and [`WaveletScaleMode`].
    #[must_use]
    fn from_recipe_and_noise(
        recipe: &FilmRecipe,
        dng_noise: Option<DngNoiseModel>,
        stock_id: Option<FilmStockId>,
        scale_mode: WaveletScaleMode,
    ) -> Self;
}

impl WaveletDenoiseRecipeExt for WaveletDenoiseConfig {
    fn from_recipe_and_noise(
        recipe: &FilmRecipe,
        dng_noise: Option<DngNoiseModel>,
        stock_id: Option<FilmStockId>,
        scale_mode: WaveletScaleMode,
    ) -> Self {
        let noise_model = dng_noise.unwrap_or_else(|| DngNoiseModel::from_iso(recipe.iso));
        let sens = StockSensitometry::resolve(recipe, stock_id);
        Self {
            a_tilde_rgb: noise_model.noise_a_rgb.map(|a| a.max(VST_MIN_NOISE_A)),
            b_tilde_rgb: noise_model.noise_b_rgb.map(|b| b.max(0.0)),
            denoise_luma: if recipe.denoise_luma.is_finite() {
                recipe.denoise_luma.clamp(0.0, 1.0)
            } else {
                0.0
            },
            denoise_chroma: if recipe.denoise_chroma.is_finite() {
                recipe.denoise_chroma.clamp(0.0, 1.0)
            } else {
                0.0
            },
            luma_detail_preserve: sens.luma_detail_preserve.clamp(0.0, 1.0),
            scale_mode,
            edge_stop_tau: VST_EDGE_STOP_TAU,
            chroma_edge_weight: VST_CHROMA_EDGE_WEIGHT,
        }
    }
}
