//! Ratio Corrected Demosaicing (`RCD` + High-ISO Dual `9-tap Wiener LMMSE`) re-exported from
//! [`raw_develop`], plus the [`FilmRecipe`] configuration constructor.

pub use raw_develop::{
    DemosaicRcdConfig, DemosaicRcdUniforms, cpu_rcd_demosaic_bayer_f32,
    suppress_false_color_and_specular_cpu,
};

use super::resolve_bayer_noise_ab_for_recipe;
use crate::{
    constants::{RCD_DUAL_LMMSE_MIN_ISO, RCD_DUAL_LMMSE_MIN_NOISE_SIGMA, RCD_DUAL_MIDGREY_REF},
    pipeline::{cfa::BayerCfa, dng_opcode::DngNoiseModel},
    recipe::FilmRecipe,
};

/// Extension constructors building [`DemosaicRcdConfig`] from a [`FilmRecipe`].
pub trait DemosaicRcdRecipeExt {
    /// Builds [`DemosaicRcdConfig`] from sensor dimensions, [`BayerCfa`], [`FilmRecipe`], and
    /// optional calibrated [`DngNoiseModel`], enabling `dual_lmmse` automatically when
    /// `iso >= 1600` or mid-grey noise `sigma > RCD_DUAL_LMMSE_MIN_NOISE_SIGMA`.
    #[must_use]
    fn from_recipe_and_noise(
        width: u32,
        height: u32,
        cfa: BayerCfa,
        recipe: &FilmRecipe,
        dng_noise: Option<DngNoiseModel>,
    ) -> Self;
}

impl DemosaicRcdRecipeExt for DemosaicRcdConfig {
    fn from_recipe_and_noise(
        width: u32,
        height: u32,
        cfa: BayerCfa,
        recipe: &FilmRecipe,
        dng_noise: Option<DngNoiseModel>,
    ) -> Self {
        let (noise_a, noise_b) = resolve_bayer_noise_ab_for_recipe(recipe, dng_noise);
        let eff_iso = dng_noise.map_or(recipe.iso, |m| m.iso.max(recipe.iso));
        let midgrey_sigma = (noise_a * RCD_DUAL_MIDGREY_REF + noise_b).max(0.0).sqrt();
        let dual_lmmse =
            eff_iso >= RCD_DUAL_LMMSE_MIN_ISO || midgrey_sigma > RCD_DUAL_LMMSE_MIN_NOISE_SIGMA;
        // Scene-linear `f32` CFA inputs entering RCD already have exact DNG sensor `BlackLevel`
        // (plus `BlackLevelDeltaH/V` and `MaskedAreas`) subtracted at Stage 1, so `black_level`
        // must remain `0.0` to avoid double black-level subtraction across WB-scaled CFA phases.
        Self {
            width,
            height,
            cfa,
            black_level: 0.0,
            dpc_threshold: recipe.dpc_threshold,
            gic_threshold: recipe.gic_threshold,
            noise_a,
            noise_b,
            dual_lmmse,
        }
    }
}
