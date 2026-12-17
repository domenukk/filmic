//! Staged library entrypoints for optional S79.3 advanced RAW development stages: pre-demosaic
//! mosaic wavelet denoising, selectable `DemosaicMethod` (`Rcd`, `Mhc`, `NeuralJoint`, `HalfSize`),
//! `6×6` X-Trans lateral CA (also wired live inside [`super::xtrans_demosaic::demosaic_xtrans_scene_linear_cpu`]),
//! 4-level wide-halo edge-aware chroma defringing, and GPU-or-CPU Bayer/X-Trans burst merging.

use dng_io::{DngNoiseModel, RawCfaLayout};
pub use raw_develop::{
    BurstFrameRole, BurstGpuFrameSpec, BurstGpuUniforms, BurstGpuWarpMode, BurstHighlightSafeguard,
    BurstMergeMode, CaDefringeConfig, CaDefringeUniforms, DemosaicMethod, DemosaicNeuralConfig,
    DemosaicNeuralUniforms, LinearBurstFrame, MergedLinearBurst, MosaicDenoiseConfig,
    MosaicDenoiseUniforms, MosaicPhaseBounds, NEURAL_DEMOSAIC_WEIGHT_COUNT, NeuralDemosaicWeights,
    NeuralWeightsError, align_linear_xtrans_cfa_pair, apply_auto_ca_cfa_roi_f32_simd,
    apply_xtrans_auto_ca_cfa_f32_simd, cpu_ca_defringe_in_place, cpu_ca_defringe_rgb_f32,
    cpu_denoise_mosaic_f32, cpu_half_size_demosaic_f32, cpu_neural_demosaic_f32,
    estimate_or_reuse_auto_ca_for_roi, estimate_scaled_xtrans_auto_ca_polynomial,
    estimate_xtrans_auto_ca_polynomial, merge_linear_cfa_burst, merge_linear_xtrans_cfa_burst,
    resample_same_color_xtrans_cfa, resample_same_color_xtrans_cfa_into,
    try_cpu_ca_defringe_in_place, try_cpu_ca_defringe_rgb_f32, try_cpu_denoise_mosaic_f32,
};

use super::{
    CaptureDeconvConfig, CaptureDeconvRecipeExt, DemosaicRcdConfig, DemosaicRcdRecipeExt,
    DemosaicXTransConfig, DemosaicXTransRecipeExt, apply_auto_ca_cfa_f32_simd,
    cpu_capture_deconv_rl_in_place, cpu_mhc_demosaic_bayer_f32_unbounded,
    cpu_rcd_demosaic_bayer_f32, cpu_xtrans_demosaic_f32, estimate_scaled_auto_ca_polynomial,
    phase_aware, resolve_bayer_noise_ab_for_recipe,
};
use crate::{constants::RGB_CHANNELS, recipe::FilmRecipe};

/// Strongly-typed configuration controlling optional S79.3 pre-demosaic, demosaic, and
/// post-demosaic stages inside [`demosaic_scene_linear_with_options`].
#[derive(Clone, Debug, PartialEq)]
pub struct RawDevelopStageOptions {
    /// Active demosaicing algorithm (`Rcd`, `Mhc`, `NeuralJoint`, `HalfSize`).
    pub demosaic_method: DemosaicMethod,
    /// Pre-demosaic mosaic wavelet denoising strength (`<= 0.0` = zero-cost early no-op).
    pub mosaic_denoise_strength: f32,
    /// Detail-slope preservation fraction (`[0.0, 1.0]`) for pre-demosaic mosaic denoising.
    pub mosaic_denoise_detail_slope: f32,
    /// 4-level wide-halo edge-aware chroma defringing configuration (`amount <= 0.0` = no-op).
    pub ca_defringe: CaDefringeConfig,
    /// Joint denoising strength multiplier when [`Self::demosaic_method`] is
    /// [`DemosaicMethod::NeuralJoint`].
    pub neural_denoise_strength: f32,
    /// Optional validated external `.fnnet` weight pack (uses built-in defaults when `None`).
    pub neural_weights: Option<NeuralDemosaicWeights>,
    /// Enables automatic pre-demosaic lateral CA estimation & warp on `6×6` X-Trans mosaics.
    pub enable_xtrans_auto_ca: bool,
}

impl Default for RawDevelopStageOptions {
    fn default() -> Self {
        Self {
            demosaic_method: DemosaicMethod::Rcd,
            mosaic_denoise_strength: 0.0,
            mosaic_denoise_detail_slope:
                raw_develop::constants::MOSAIC_DENOISE_DEFAULT_DETAIL_SLOPE,
            ca_defringe: CaDefringeConfig::default(),
            neural_denoise_strength: 1.0,
            neural_weights: None,
            enable_xtrans_auto_ca: false,
        }
    }
}

/// Output plane and dimensions returned by [`demosaic_scene_linear_with_options`].
#[derive(Clone, Debug, PartialEq)]
pub struct DemosaicedStageOutput {
    /// Scene-linear `[R, G, B]` pixels (`width * height`).
    pub rgb: Vec<[f32; RGB_CHANNELS]>,
    /// Output plane width (`width / block_size` when [`DemosaicMethod::HalfSize`] is selected).
    pub width: u32,
    /// Output plane height (`height / block_size` when [`DemosaicMethod::HalfSize`] is selected).
    pub height: u32,
}

fn build_mosaic_denoise_cfg(
    cfa: RawCfaLayout,
    recipe: &FilmRecipe,
    dng_noise: Option<DngNoiseModel>,
    options: &RawDevelopStageOptions,
) -> MosaicDenoiseConfig {
    let mut cfg = if let Some(nm) = dng_noise {
        MosaicDenoiseConfig::from_noise_model(cfa, nm, options.mosaic_denoise_strength)
    } else {
        let ab = resolve_bayer_noise_ab_for_recipe(recipe, None);
        MosaicDenoiseConfig::from_noise_ab(cfa, ab, options.mosaic_denoise_strength)
    };
    cfg.detail_slope = options.mosaic_denoise_detail_slope;
    cfg
}

fn dispatch_demosaic_cpu(
    active_cfa: &[f32],
    (width, height): (u32, u32),
    cfa: RawCfaLayout,
    recipe: &FilmRecipe,
    dng_noise: Option<DngNoiseModel>,
    options: &RawDevelopStageOptions,
) -> Result<DemosaicedStageOutput, Box<dyn std::error::Error>> {
    match options.demosaic_method {
        DemosaicMethod::HalfSize => {
            let (rgb, ow, oh) = cpu_half_size_demosaic_f32(active_cfa, width, height, cfa)?;
            Ok(DemosaicedStageOutput {
                rgb,
                width: ow,
                height: oh,
            })
        }
        DemosaicMethod::NeuralJoint => {
            let weights = options
                .neural_weights
                .clone()
                .unwrap_or_else(NeuralDemosaicWeights::builtin_default);
            let cfg = DemosaicNeuralConfig::from_sensor_and_noise(
                width,
                height,
                cfa,
                recipe.iso,
                dng_noise,
                options.neural_denoise_strength,
            );
            let rgb = cpu_neural_demosaic_f32(active_cfa, &cfg, &weights)?;
            Ok(DemosaicedStageOutput { rgb, width, height })
        }
        DemosaicMethod::Mhc => match cfa {
            RawCfaLayout::Bayer(bayer) => {
                let rgb = if width < 4 || height < 4 {
                    phase_aware::demosaic_tiny_scene_linear_cfa_3x3(
                        active_cfa,
                        (width as usize, height as usize),
                        bayer,
                        0.0,
                    )
                } else {
                    cpu_mhc_demosaic_bayer_f32_unbounded(
                        active_cfa,
                        width,
                        height,
                        bayer,
                        0.0,
                        recipe.dpc_threshold,
                        recipe.gic_threshold,
                    )?
                };
                Ok(DemosaicedStageOutput { rgb, width, height })
            }
            RawCfaLayout::XTrans(xt) => {
                let cfg = DemosaicXTransConfig::from_recipe_and_noise(
                    width, height, xt, recipe, dng_noise,
                );
                let rgb = cpu_xtrans_demosaic_f32(active_cfa, &cfg)?;
                Ok(DemosaicedStageOutput { rgb, width, height })
            }
        },
        DemosaicMethod::Rcd => match cfa {
            RawCfaLayout::Bayer(bayer) => {
                let rgb = if width < 4 || height < 4 {
                    phase_aware::demosaic_tiny_scene_linear_cfa_3x3(
                        active_cfa,
                        (width as usize, height as usize),
                        bayer,
                        0.0,
                    )
                } else {
                    let cfg = DemosaicRcdConfig::from_recipe_and_noise(
                        width, height, bayer, recipe, dng_noise,
                    );
                    cpu_rcd_demosaic_bayer_f32(active_cfa, &cfg)?
                };
                Ok(DemosaicedStageOutput { rgb, width, height })
            }
            RawCfaLayout::XTrans(xt) => {
                let cfg = DemosaicXTransConfig::from_recipe_and_noise(
                    width, height, xt, recipe, dng_noise,
                );
                let rgb = cpu_xtrans_demosaic_f32(active_cfa, &cfg)?;
                Ok(DemosaicedStageOutput { rgb, width, height })
            }
        },
    }
}

/// Executes the full scene-linear RAW pre-grade pipeline on CPU for either `2×2` Bayer or `6×6`
/// Fujifilm X-Trans with configurable pre-demosaic mosaic denoising, Bayer/X-Trans lateral CA,
/// selectable [`DemosaicMethod`], 4-level wide-halo chroma defringing, VST wavelets, and RL
/// capture deconvolution.
///
/// # Errors
///
/// Returns an error if dimensions overflow or any RAW stage rejects invalid buffers.
pub fn demosaic_scene_linear_with_options(
    cfa_f32: &[f32],
    width: u32,
    height: u32,
    cfa: RawCfaLayout,
    recipe: &FilmRecipe,
    dng_noise: Option<DngNoiseModel>,
    options: &RawDevelopStageOptions,
) -> Result<DemosaicedStageOutput, Box<dyn std::error::Error>> {
    let w = usize::try_from(width).map_err(|_| "Width overflow")?;
    let h = usize::try_from(height).map_err(|_| "Height overflow")?;
    let count = w.checked_mul(h).filter(|&n| n > 0).ok_or_else(|| {
        raw_develop::RawDevelopError::InvalidDimensions(format!(
            "demosaic dimensions {width}x{height} must be positive"
        ))
    })?;
    if cfa_f32.len() < count {
        return Err(raw_develop::RawDevelopError::BufferTooShort {
            actual: cfa_f32.len(),
            expected: count,
        }
        .into());
    }
    let slice = &cfa_f32[..count];
    let mosaic_cfg = build_mosaic_denoise_cfg(cfa, recipe, dng_noise, options);
    let denoised_opt = if mosaic_cfg.is_active() {
        Some(try_cpu_denoise_mosaic_f32(slice, w, h, &mosaic_cfg)?)
    } else {
        None
    };
    let post_mosaic = denoised_opt.as_deref().unwrap_or(slice);

    let ca_opt = match cfa {
        RawCfaLayout::Bayer(bayer) => estimate_scaled_auto_ca_polynomial(
            post_mosaic,
            width,
            height,
            bayer,
            recipe.effective_raw_auto_ca_amount(),
        )
        .map(|poly| apply_auto_ca_cfa_f32_simd(post_mosaic, w, h, bayer, poly)),
        RawCfaLayout::XTrans(xt) if options.enable_xtrans_auto_ca => {
            estimate_scaled_xtrans_auto_ca_polynomial(
                post_mosaic,
                width,
                height,
                xt,
                recipe.effective_raw_auto_ca_amount(),
            )
            .map(|poly| apply_xtrans_auto_ca_cfa_f32_simd(post_mosaic, w, h, xt, poly))
        }
        RawCfaLayout::XTrans(_) => None,
    };
    let active_cfa = ca_opt.as_deref().unwrap_or(post_mosaic);
    let mut out =
        dispatch_demosaic_cpu(active_cfa, (width, height), cfa, recipe, dng_noise, options)?;
    if options.ca_defringe.is_active() {
        try_cpu_ca_defringe_in_place(
            &mut out.rgb,
            out.width as usize,
            out.height as usize,
            &options.ca_defringe,
        )?;
    }
    let stock_id = recipe.film_stock;
    let vst_cfg = <crate::cpu_reference::WaveletDenoiseConfig as crate::cpu_reference::WaveletDenoiseRecipeExt>::from_recipe_and_noise(
        recipe,
        dng_noise,
        stock_id,
        crate::cpu_reference::capture_wavelet_scale_mode_for_recipe(recipe),
    );
    if vst_cfg.is_active() {
        crate::cpu_reference::cpu_denoise_vst_atrous_in_place(
            &mut out.rgb,
            out.width,
            out.height,
            &vst_cfg,
        );
    }
    let deconv_cfg = CaptureDeconvConfig::from_recipe_and_noise(recipe, dng_noise, 1.0);
    if deconv_cfg.is_active() {
        cpu_capture_deconv_rl_in_place(&mut out.rgb, out.width, out.height, &deconv_cfg);
    }
    Ok(out)
}

/// Executes multi-frame linear Bayer (`2×2`) or Fujifilm X-Trans (`6×6`) burst alignment and
/// merging on the shared cached GPU compute pipeline when a GPU adapter is present, falling back
/// to `wide::f32x8` SIMD CPU merging only when no GPU adapter/pipeline is available.
///
/// If a GPU compute pipeline is present and GPU dispatch fails, the error is logged and propagated
/// loudly as [`crate::EngineError::ProcessingError`] (never hidden behind a silent CPU fallback).
///
/// # Errors
///
/// Returns [`crate::EngineError::ProcessingError`] if burst frames are empty, dimensions overflow,
/// buffers are too short, or GPU execution fails on an active GPU pipeline.
pub fn merge_cfa_burst_gpu_or_cpu(
    frames: &[LinearBurstFrame<'_>],
    width: u32,
    height: u32,
    cfa: RawCfaLayout,
) -> Result<MergedLinearBurst, crate::EngineError> {
    if let Some((pipeline, backend)) = crate::pipeline::grading::try_get_compute_pipeline() {
        return pipeline
            .merge_cfa_burst_gpu(frames, width, height, cfa)
            .map_err(|err| {
                log::error!("GPU CFA burst merge failed on {backend}: {err}");
                crate::EngineError::ProcessingError
            });
    }
    match cfa {
        RawCfaLayout::Bayer(bayer) => merge_linear_cfa_burst(frames, width, height, bayer),
        RawCfaLayout::XTrans(xt) => merge_linear_xtrans_cfa_burst(frames, width, height, xt),
    }
    .map_err(|err| {
        log::error!("CPU CFA burst merge failed: {err}");
        crate::EngineError::ProcessingError
    })
}
