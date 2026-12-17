//! Fused GPU scene-linear Bayer & `Linear Rec.2020 (D65)` pipelines (`auto_ca` ->
//! `demosaic_rcd` -> `denoise_vst_atrous` -> `capture_deconv_rl` -> `blur_buffer` ->
//! `film_grade_image`) on [`super::FilmicComputePipeline`].
//!
//! Legacy `[0, 1]`-clamping `bayer_denoise` is intentionally excluded from the scene-linear
//! `RCD + LMMSE + VST` path so unbounded `> 1.0` Opposed Highlight Reconstruction speculars and
//! `< 0.0` zero-mean black-subtracted shadow noise pass unclipped into `demosaic_rcd` and
//! Generalized Anscombe VST + 5-scale `Y0U0V0` À-Trous wavelets.

use std::sync::{Arc, Mutex, Weak};

use gpu_compute::{
    CommandStream, ComputeDevice, ComputeKernel, DeviceError, KernelId, Result, TypedBuffer,
};
#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

use super::{
    FilmicComputePipeline,
    arena::{CheckedOutArenaSlot, PassTimerRecorder},
    scene_linear_tiled::{
        FusedBayerTiledSpec, TiledSceneLinearPregradeSpec, can_fuse_scene_linear_bayer_tiled,
    },
    scratch::{GradeKernelMode, HalationBlurPass, ScratchGradeDispatch},
    vst_wavelet::CheckedOutVstScratch,
};
use crate::{
    constants::RGB_CHANNELS,
    cpu_reference::wavelet_denoise::{
        WaveletDenoiseConfig, WaveletDenoiseRecipeExt, capture_wavelet_scale_mode_for_recipe,
    },
    gpu_compute_kernels::{RgbaPixel, create_push_constants, fill_rgb_plane_floats},
    optics::BackprojectedSourceRoi,
    pipeline::{
        cfa::BayerCfa,
        dng_opcode::DngNoiseModel,
        raw::{
            AutoCaUniforms, CaptureDeconvConfig, CaptureDeconvRecipeExt, CaptureDeconvUniforms,
            DemosaicRcdConfig, DemosaicRcdRecipeExt, DemosaicRcdUniforms, LateralCaPolynomial,
            estimate_scaled_auto_ca_polynomial,
        },
    },
    recipe::FilmRecipe,
    tiling::{TileRect, requires_tiling},
};

#[cfg(not(target_arch = "wasm32"))]
const MIN_PARALLEL_PIXELS: usize = 4096;

/// Unpacks GPU `RgbaPixel` (`[f32; 4]`) into a caller-supplied unbounded `[f32; 3]` slice without
/// clamping `< 0.0` signed shadow read noise or `> 1.0` scene-linear highlight headroom.
pub(super) fn rgba_f32_to_rgb_f32_unbounded_into(
    pixels: &[RgbaPixel],
    dst: &mut [[f32; RGB_CHANNELS]],
) {
    let n = pixels.len().min(dst.len());
    #[cfg(not(target_arch = "wasm32"))]
    if n >= MIN_PARALLEL_PIXELS {
        dst[..n]
            .par_iter_mut()
            .zip(pixels[..n].par_iter())
            .for_each(|(out, &[r, g, b, _])| {
                *out = [r, g, b];
            });
        return;
    }
    for (out, &[r, g, b, _]) in dst[..n].iter_mut().zip(pixels[..n].iter()) {
        *out = [r, g, b];
    }
}

/// Unpacks GPU `RgbaPixel` (`[f32; 4]`) into unbounded `[f32; 3]` without clamping `< 0.0`
/// signed shadow read noise or `> 1.0` scene-linear highlight headroom.
pub(super) fn rgba_f32_to_rgb_f32_unbounded(pixels: &[RgbaPixel]) -> Vec<[f32; RGB_CHANNELS]> {
    let mut out = vec![[0.0_f32; RGB_CHANNELS]; pixels.len()];
    rgba_f32_to_rgb_f32_unbounded_into(pixels, &mut out);
    out
}

/// Strongly-typed input descriptor for [`FilmicComputePipeline::process_scene_linear_bayer_with_noise`].
#[derive(Debug, Clone, Copy)]
pub struct SceneLinearBayerInput<'a> {
    pub cfa_f32: &'a [f32],
    pub width: u32,
    pub height: u32,
    pub cfa: BayerCfa,
    pub cam_to_rec2020: &'a [[f32; 3]; 3],
    pub baseline_exposure_gain: f32,
}

pub(super) fn suppress_post_vst_nlm(recipe: &FilmRecipe) -> FilmRecipe {
    let mut out = recipe.clone();
    out.denoise_luma = 0.0;
    out.denoise_chroma = 0.0;
    out
}

pub(super) const fn resolve_recipe_stock_id(
    recipe: &FilmRecipe,
) -> Option<crate::presets::FilmStockId> {
    recipe.film_stock
}

pub(super) type Rec2020TransformSpec<'a> = Option<(&'a [[f32; 3]; 3], f32)>;

/// Stage-lifetime-aliased arena buffers for untiled Bayer & X-Trans scene-linear pre-grade passes.
pub(super) struct UntiledPregradeArena<'a> {
    in_buf: CheckedOutArenaSlot<'a, f32>,
    f32_slot1: Option<CheckedOutArenaSlot<'a, f32>>,
    ca_ubo: Option<TypedBuffer<AutoCaUniforms>>,
    pub(super) vst_scratch: Option<CheckedOutVstScratch<'a>>,
    demosaic_rgba_slot: Option<CheckedOutArenaSlot<'a, RgbaPixel>>,
    deconv_rgba_slot: Option<CheckedOutArenaSlot<'a, RgbaPixel>>,
    rl_y_slots: Option<(CheckedOutArenaSlot<'a, f32>, CheckedOutArenaSlot<'a, f32>)>,
    dummy_f32: Option<CheckedOutArenaSlot<'a, f32>>,
    pub(super) deconv_ubo: Option<TypedBuffer<CaptureDeconvUniforms>>,
    run_rl: bool,
}

impl<'a> UntiledPregradeArena<'a> {
    pub(super) fn acquire(
        pipe: &'a FilmicComputePipeline,
        cfa_slice: &[f32],
        dims: (u32, u32),
        ca_uniforms: Option<AutoCaUniforms>,
        (vst_cfg, deconv_cfg): (&WaveletDenoiseConfig, &CaptureDeconvConfig),
        (rec2020_transform, allocate_deconv_out): (Rec2020TransformSpec<'_>, bool),
    ) -> Result<Self> {
        let pixel_count = cfa_slice.len();
        let in_buf = pipe.arena_checkout_f32(pixel_count)?;
        in_buf.with_mut_slice(|dst| dst[..pixel_count].copy_from_slice(cfa_slice))?;
        let run_rl = deconv_cfg.is_active();
        let need_deconv_ubo = run_rl || rec2020_transform.is_some();
        let f32_slot1 = (ca_uniforms.is_some() || run_rl)
            .then(|| pipe.arena_checkout_f32(pixel_count))
            .transpose()?;
        let ca_ubo = ca_uniforms
            .map(|u| TypedBuffer::<AutoCaUniforms>::uniform_from(&pipe.device, &[u]))
            .transpose()?;
        let vst_scratch = vst_cfg
            .is_active()
            .then(|| pipe.acquire_or_grow_vst_scratch(pixel_count, vst_cfg, dims, None))
            .transpose()?;
        let demosaic_rgba_slot = vst_scratch
            .is_none()
            .then(|| pipe.arena_checkout_rgba(pixel_count))
            .transpose()?;
        let deconv_rgba_slot = (allocate_deconv_out && need_deconv_ubo && vst_scratch.is_none())
            .then(|| pipe.arena_checkout_rgba(pixel_count))
            .transpose()?;
        let rl_y_slots = run_rl
            .then(|| -> Result<_> {
                Ok((
                    pipe.arena_checkout_f32(pixel_count)?,
                    pipe.arena_checkout_f32(pixel_count)?,
                ))
            })
            .transpose()?;
        let dummy_f32 = (need_deconv_ubo && !run_rl)
            .then(|| pipe.arena_checkout_f32(1))
            .transpose()?;
        let deconv_ubo = need_deconv_ubo
            .then(|| {
                TypedBuffer::<CaptureDeconvUniforms>::uniform_from(
                    &pipe.device,
                    &[deconv_cfg.to_gpu_uniforms(dims.0, dims.1, rec2020_transform)],
                )
            })
            .transpose()?;
        Ok(Self {
            in_buf,
            f32_slot1,
            ca_ubo,
            vst_scratch,
            demosaic_rgba_slot,
            deconv_rgba_slot,
            rl_y_slots,
            dummy_f32,
            deconv_ubo,
            run_rl,
        })
    }

    pub(super) fn demosaic_dst(&self) -> Result<&TypedBuffer<RgbaPixel>> {
        match (&self.vst_scratch, &self.demosaic_rgba_slot) {
            (Some(vst), _) => Ok(&vst.in_buf),
            (None, Some(slot)) => Ok(slot),
            (None, None) => Err(DeviceError::Backend {
                message: "Missing demosaic destination buffer in untiled arena".to_owned(),
            }),
        }
    }

    pub(super) fn record_optional_ca(
        &self,
        pipe: &FilmicComputePipeline,
        stream: &mut CommandStream,
        timer: &mut PassTimerRecorder,
        dims: (u32, u32),
    ) -> Result<&TypedBuffer<f32>> {
        if let (Some(ubo), Some(ca_out)) = (&self.ca_ubo, &self.f32_slot1) {
            timer.begin_pass(stream, "auto_ca");
            let ca_k = pipe.kernels.auto_ca.kernel()?;
            stream.dispatch(
                ca_k.as_ref(),
                ca_k.grid(dims.0, dims.1),
                &[&*self.in_buf, &**ca_out, ubo],
            )?;
            stream.barrier_compute()?;
            timer.end_pass(stream, "auto_ca");
            Ok(ca_out)
        } else {
            Ok(&self.in_buf)
        }
    }

    pub(super) fn record_deconv_into(
        &self,
        pipe: &FilmicComputePipeline,
        stream: &mut CommandStream,
        timer: &mut PassTimerRecorder,
        dims: (u32, u32),
        (post_vst, out_rgba): (&TypedBuffer<RgbaPixel>, &TypedBuffer<RgbaPixel>),
    ) -> Result<()> {
        let Some(ref deconv_ubo) = self.deconv_ubo else {
            return Ok(());
        };
        let planes: (
            &TypedBuffer<f32>,
            &TypedBuffer<f32>,
            &TypedBuffer<f32>,
            &TypedBuffer<f32>,
        ) = match (
            self.run_rl,
            &self.f32_slot1,
            &self.rl_y_slots,
            &self.dummy_f32,
        ) {
            (true, Some(mask), Some((y_src, y_dst)), _) => (&self.in_buf, mask, y_src, y_dst),
            (_, _, _, Some(d)) => (d, d, d, d),
            _ => (&self.in_buf, &self.in_buf, &self.in_buf, &self.in_buf),
        };
        timer.begin_pass(stream, "deconv_rl");
        stream.barrier_compute()?;
        pipe.record_capture_deconv_rl_aliased(
            stream,
            dims,
            (post_vst, out_rgba),
            planes,
            deconv_ubo,
            self.run_rl,
        )?;
        timer.end_pass(stream, "deconv_rl");
        Ok(())
    }

    pub(super) fn final_pregrade_buf(&self) -> Result<&TypedBuffer<RgbaPixel>> {
        if self.deconv_ubo.is_some() {
            match (&self.deconv_rgba_slot, &self.vst_scratch) {
                (Some(slot), _) => return Ok(slot),
                (None, Some(vst)) => return Ok(&vst.in_buf),
                (None, None) => {}
            }
        }
        if let Some(ref vst) = self.vst_scratch {
            return Ok(&vst.out_buf);
        }
        self.demosaic_dst()
    }

    pub(super) fn release(self, pipe: &FilmicComputePipeline, on_error: bool) {
        let Self {
            in_buf,
            f32_slot1,
            ca_ubo,
            vst_scratch,
            demosaic_rgba_slot,
            deconv_rgba_slot,
            rl_y_slots,
            dummy_f32,
            deconv_ubo,
            ..
        } = self;
        drop((ca_ubo, deconv_ubo));
        if on_error {
            if let Some(s) = dummy_f32 {
                s.discard_on_error();
            }
            if let Some((a, b)) = rl_y_slots {
                a.discard_on_error();
                b.discard_on_error();
            }
            if let Some(s) = deconv_rgba_slot {
                s.discard_on_error();
            }
            if let Some(s) = demosaic_rgba_slot {
                s.discard_on_error();
            }
            if let Some(s) = f32_slot1 {
                s.discard_on_error();
            }
            in_buf.discard_on_error();
        } else {
            drop((
                dummy_f32,
                rl_y_slots,
                deconv_rgba_slot,
                demosaic_rgba_slot,
                f32_slot1,
                in_buf,
            ));
        }
        if let Some(vst) = vst_scratch {
            pipe.return_vst_scratch(vst);
        }
    }
}

type CachedXTransKernelSlot = Option<(Weak<dyn ComputeDevice>, Arc<dyn ComputeKernel>)>;
static XTRANS_DEMOSAIC_KERNEL_CACHE: Mutex<CachedXTransKernelSlot> = Mutex::new(None);
const XTRANS_KERNEL_ID_NAME: &str = "filmic_demosaic_xtrans";

pub(super) fn get_or_compile_xtrans_kernel(
    device: &Arc<dyn ComputeDevice>,
) -> Result<Arc<dyn ComputeKernel>> {
    let dev_weak = Arc::downgrade(device);
    {
        let guard = XTRANS_DEMOSAIC_KERNEL_CACHE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((cached_dev, kernel)) = guard.as_ref()
            && Weak::ptr_eq(cached_dev, &dev_weak)
        {
            return Ok(Arc::clone(kernel));
        }
    }
    let compiled = crate::shaders::compile_prebaked_or_template(
        device.as_ref(),
        KernelId::new(XTRANS_KERNEL_ID_NAME),
        &raw_develop::shaders::raw_develop_shaders::demosaic_xtrans::Params {}.template(),
    )?;
    crate::shaders::mark_pipeline_cache_dirty();
    let mut guard = XTRANS_DEMOSAIC_KERNEL_CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *guard = Some((dev_weak, Arc::clone(&compiled)));
    Ok(compiled)
}

impl FilmicComputePipeline {
    fn record_rcd_stage(
        &self,
        stream: &mut CommandStream,
        (width, height): (u32, u32),
        in_buf: &TypedBuffer<f32>,
        rcd_rgba: &TypedBuffer<RgbaPixel>,
        rcd_cfg: &DemosaicRcdConfig,
    ) -> Result<TypedBuffer<DemosaicRcdUniforms>> {
        let rcd_uniform_buf = TypedBuffer::<DemosaicRcdUniforms>::uniform_from(
            &self.device,
            &[rcd_cfg.to_gpu_uniforms()],
        )?;
        let rcd_kernel = if rcd_cfg.dual_lmmse {
            self.kernels.demosaic_rcd_dual.kernel()?
        } else {
            self.kernels.demosaic_rcd.kernel()?
        };
        stream.dispatch(
            rcd_kernel.as_ref(),
            rcd_kernel.grid(width, height),
            &[in_buf, rcd_rgba, &rcd_uniform_buf],
        )?;
        Ok(rcd_uniform_buf)
    }

    pub(super) fn validate_cfa_input_len(
        cfa_f32: &[f32],
        width: u32,
        height: u32,
    ) -> Result<usize> {
        Self::ensure_positive_dimensions(width, height)?;
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        if cfa_f32.len() < pixel_count {
            return Err(DeviceError::Backend {
                message: format!(
                    "Scene-linear CFA slice too short: {} floats for {width}x{height} (need {pixel_count})",
                    cfa_f32.len()
                ),
            });
        }
        Ok(pixel_count)
    }

    pub(super) fn record_optional_vst_stage<'a>(
        &self,
        stream: &mut CommandStream,
        dims: (u32, u32),
        rcd_rgba: &'a TypedBuffer<RgbaPixel>,
        vst_scratch: Option<&'a super::vst_wavelet::CachedVstWaveletScratch>,
        num_scales: usize,
    ) -> Result<&'a TypedBuffer<RgbaPixel>> {
        if let Some(vst) = vst_scratch {
            stream.barrier_compute()?;
            self.record_denoise_vst_atrous(stream, dims, rcd_rgba, &vst.out_buf, vst, num_scales)?;
            Ok(&vst.out_buf)
        } else {
            Ok(rcd_rgba)
        }
    }

    /// Runs optional `auto_ca` + workgroup-tiled `demosaic_rcd` (+ High-ISO Dual `LMMSE`) +
    /// WB-adaptive Generalized Anscombe VST + 5-scale `Y0U0V0` À-Trous wavelets + optional
    /// 4-iteration `capture_deconv_rl` on `self.device`, preserving unbounded `> 1.0` specular
    /// highlights and `< 0.0` signed shadow read noise without `[0, 1]` Bayer clipping.
    ///
    /// Frames whose `RGBA_F32` planes exceed the storage-binding limit (e.g. 12 MP and 48 MP phone
    /// negatives) run on halo-padded GPU tiles instead of falling back to the CPU.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid or GPU buffer allocation/dispatch fails.
    pub fn demosaic_and_deconv_scene_linear_f32(
        &self,
        cfa_f32: &[f32],
        (width, height): (u32, u32),
        cfa: BayerCfa,
        recipe: &FilmRecipe,
        dng_noise: Option<DngNoiseModel>,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        let ca_poly = estimate_scaled_auto_ca_polynomial(
            cfa_f32,
            width,
            height,
            cfa,
            recipe.effective_raw_auto_ca_amount(),
        );
        self.demosaic_and_deconv_scene_linear_f32_with_ca_poly(
            cfa_f32,
            (width, height),
            cfa,
            recipe,
            dng_noise,
            ca_poly,
        )
    }

    /// Variant of [`Self::demosaic_and_deconv_scene_linear_f32`] accepting a pre-estimated
    /// `Option<LateralCaPolynomial>` so callers never estimate lateral CA polynomials twice.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid or GPU buffer allocation/dispatch fails.
    pub fn demosaic_and_deconv_scene_linear_f32_with_ca_poly(
        &self,
        cfa_f32: &[f32],
        dims: (u32, u32),
        cfa: BayerCfa,
        recipe: &FilmRecipe,
        dng_noise: Option<DngNoiseModel>,
        ca_poly: Option<LateralCaPolynomial>,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        self.demosaic_and_deconv_scene_linear_f32_with_limit(
            cfa_f32,
            (dims.0, dims.1, cfa),
            recipe,
            dng_noise,
            ca_poly,
            self.effective_max_storage_binding_bytes(),
        )
    }

    /// Variant of [`Self::demosaic_and_deconv_scene_linear_f32_with_ca_poly`] with an explicit
    /// per-binding storage byte ceiling (used by high-MP tiling and forced-small-binding parity tests).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid or GPU buffer allocation/dispatch fails.
    pub fn demosaic_and_deconv_scene_linear_f32_with_limit(
        &self,
        cfa_f32: &[f32],
        (width, height, cfa): (u32, u32, BayerCfa),
        recipe: &FilmRecipe,
        dng_noise: Option<DngNoiseModel>,
        ca_poly: Option<LateralCaPolynomial>,
        max_binding_bytes: u64,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        let pixel_count = Self::validate_cfa_input_len(cfa_f32, width, height)?;
        if requires_tiling(width, height, max_binding_bytes) {
            return self.demosaic_and_deconv_scene_linear_f32_tiled(
                &TiledSceneLinearPregradeSpec {
                    cfa_f32: &cfa_f32[..pixel_count],
                    full_dims: (width, height),
                    cfa,
                    recipe,
                    dng_noise,
                    ca_poly,
                    rec2020_transform: None,
                    max_binding_bytes,
                },
            );
        }

        let dims = (width, height);
        let ca_u = ca_poly
            .filter(|p| p.red_c1_c2 != [0.0, 0.0] || p.blue_c1_c2 != [0.0, 0.0])
            .map(|p| p.to_gpu_uniforms(width, height, cfa));
        let rcd_cfg =
            DemosaicRcdConfig::from_recipe_and_noise(width, height, cfa, recipe, dng_noise);
        let vst_cfg = WaveletDenoiseConfig::from_recipe_and_noise(
            recipe,
            dng_noise,
            resolve_recipe_stock_id(recipe),
            capture_wavelet_scale_mode_for_recipe(recipe),
        );
        let deconv_cfg = CaptureDeconvConfig::from_recipe_and_noise(recipe, dng_noise, 1.0);
        let arena = UntiledPregradeArena::acquire(
            self,
            &cfa_f32[..pixel_count],
            dims,
            ca_u,
            (&vst_cfg, &deconv_cfg),
            (None, true),
        )?;
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let mut timer = PassTimerRecorder::new(self.is_gpu_pass_timings_enabled());
        let exec_res = (|| -> Result<Vec<[f32; RGB_CHANNELS]>> {
            let cfa_after_ca = arena.record_optional_ca(self, &mut stream, &mut timer, dims)?;
            let rcd_dst = arena.demosaic_dst()?;
            timer.begin_pass(&mut stream, "demosaic_rcd");
            let rcd_ubo =
                self.record_rcd_stage(&mut stream, dims, cfa_after_ca, rcd_dst, &rcd_cfg)?;
            timer.end_pass(&mut stream, "demosaic_rcd");
            let post_vst = self.record_optional_vst_stage(
                &mut stream,
                dims,
                rcd_dst,
                arena.vst_scratch.as_deref(),
                vst_cfg.scale_mode.num_scales(),
            )?;
            let final_buf = arena.final_pregrade_buf()?;
            if arena.deconv_ubo.is_some() {
                arena.record_deconv_into(
                    self,
                    &mut stream,
                    &mut timer,
                    dims,
                    (post_vst, final_buf),
                )?;
            }
            self.submit_stream_sync(&mut stream)?;
            timer.finish_into(self, &stream);
            drop(rcd_ubo);
            final_buf.with_slice(|pixels| rgba_f32_to_rgb_f32_unbounded(&pixels[..pixel_count]))
        })();
        drop(stream);
        arena.release(self, exec_res.is_err());
        self.trim_scratch_buffers();
        exec_res
    }

    /// Runs `demosaic_rcd` + `denoise_vst_atrous` + optional `capture_deconv_rl` on an unbounded
    /// `f32` RGGB CFA plane on `self.device` without clipping `< 0.0` or `> 1.0` scene values.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid or GPU buffer allocation/dispatch fails.
    pub fn demosaic_scene_linear_f32_with_noise(
        &self,
        cfa_f32: &[f32],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        dng_noise: Option<DngNoiseModel>,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        self.demosaic_and_deconv_scene_linear_f32(
            cfa_f32,
            (width, height),
            BayerCfa::Rggb,
            recipe,
            dng_noise,
        )
    }

    fn prepare_scene_bayer_grade_recipe(
        recipe: &FilmRecipe,
        dng_noise: Option<DngNoiseModel>,
    ) -> (FilmRecipe, WaveletDenoiseConfig, FilmRecipe) {
        let raw_recipe = recipe.for_raw_input();
        let vst_cfg = WaveletDenoiseConfig::from_recipe_and_noise(
            &raw_recipe,
            dng_noise,
            resolve_recipe_stock_id(&raw_recipe),
            capture_wavelet_scale_mode_for_recipe(&raw_recipe),
        );
        let grade_recipe = if vst_cfg.is_active() {
            suppress_post_vst_nlm(&raw_recipe)
        } else {
            raw_recipe.clone()
        };
        (raw_recipe, vst_cfg, grade_recipe)
    }

    fn prepare_bayer_grade_scratch(
        &self,
        pixel_count: usize,
        dims: (u32, u32),
        grade_recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dng_noise: Option<DngNoiseModel>,
    ) -> Result<(super::scratch::CheckedOutRgbScratch<'_>, HalationBlurPass)> {
        let blur = HalationBlurPass::from_recipe(grade_recipe);
        let u = Self::build_uniforms_for_frame_with_noise(grade_recipe, dims, dng_noise)
            .with_scene_linear_rec2020(
                grade_recipe.effective_temperature_k(),
                grade_recipe.effective_tint(),
            );
        let u = lut_floats.map_or(u, |l| u.with_inferred_lut_dim(l));
        let mut scratch = self.acquire_or_grow_scratch(pixel_count, blur, u)?;
        self.prepare_pyramid_scratch_if_needed(&mut scratch, dims, grade_recipe)?;
        Ok((scratch, blur))
    }

    fn process_scene_linear_bayer_tiled(
        &self,
        input: &SceneLinearBayerInput<'_>,
        raw_recipe: &FilmRecipe,
        grade_recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        (dng_noise, ca_poly, binding_limit): (
            Option<DngNoiseModel>,
            Option<LateralCaPolynomial>,
            u64,
        ),
    ) -> Result<Vec<u8>> {
        if can_fuse_scene_linear_bayer_tiled(grade_recipe) {
            return self.process_scene_linear_bayer_fused_tiled(&FusedBayerTiledSpec {
                input,
                raw_recipe,
                grade_recipe,
                lut_floats,
                dng_noise,
                ca_poly,
                max_binding_bytes: binding_limit,
            });
        }
        let (width, height) = (input.width, input.height);
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        let rec2020_plane =
            self.demosaic_and_deconv_scene_linear_f32_tiled(&TiledSceneLinearPregradeSpec {
                cfa_f32: &input.cfa_f32[..pixel_count],
                full_dims: (width, height),
                cfa: input.cfa,
                recipe: raw_recipe,
                dng_noise,
                ca_poly,
                rec2020_transform: Some((input.cam_to_rec2020, input.baseline_exposure_gain)),
                max_binding_bytes: binding_limit,
            })?;
        crate::workload_priority::yield_to_live_preview_if_active();
        let gained_noise = dng_noise.map(|nm| nm.with_linear_gain(input.baseline_exposure_gain));
        self.grade_scene_rec2020_plane_tiled_with_noise(
            &rec2020_plane,
            (width, height),
            grade_recipe,
            lut_floats,
            gained_noise,
            binding_limit,
        )
    }

    /// Executes the full scene-linear RAW pipeline (`auto_ca` -> `demosaic_rcd` ->
    /// `denoise_vst_atrous` -> `capture_deconv_rl` + `cam_to_rec2020_d65 * ev_gain` ->
    /// `blur_buffer` -> `film_grade_image` with post-optics NLM suppressed after VST) fused into
    /// a single GPU `CommandStream` submission (or fused per-tile on GPU when `width * height * 16`
    /// exceeds the device storage binding limit), preserving unbounded `> 1.0` highlights unclipped.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid or GPU buffer allocation/dispatch fails.
    pub fn process_scene_linear_bayer_with_noise(
        &self,
        input: &SceneLinearBayerInput<'_>,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dng_noise: Option<DngNoiseModel>,
    ) -> Result<Vec<u8>> {
        self.process_scene_linear_bayer_with_noise_and_limit(
            input,
            recipe,
            lut_floats,
            dng_noise,
            self.effective_max_storage_binding_bytes(),
        )
    }

    /// Variant of [`Self::process_scene_linear_bayer_with_noise`] accepting an explicit per-binding
    /// byte ceiling (used for high-MP tiled execution and forced-small-binding parity verification).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid or GPU buffer allocation/dispatch fails.
    pub fn process_scene_linear_bayer_with_noise_and_limit(
        &self,
        input: &SceneLinearBayerInput<'_>,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dng_noise: Option<DngNoiseModel>,
        binding_limit: u64,
    ) -> Result<Vec<u8>> {
        let (width, height, cfa, cfa_f32) = (input.width, input.height, input.cfa, input.cfa_f32);
        let pixel_count = Self::validate_cfa_input_len(cfa_f32, width, height)?;
        let (raw_recipe, vst_cfg, mut grade_recipe) =
            Self::prepare_scene_bayer_grade_recipe(recipe, dng_noise);
        let ca_poly = estimate_scaled_auto_ca_polynomial(
            &cfa_f32[..pixel_count],
            width,
            height,
            cfa,
            raw_recipe.effective_raw_auto_ca_amount(),
        );
        if ca_poly.is_some() {
            grade_recipe.chromatic_aberration_amount = 0.0;
        }
        if requires_tiling(width, height, binding_limit) {
            return self.process_scene_linear_bayer_tiled(
                input,
                &raw_recipe,
                &grade_recipe,
                lut_floats,
                (dng_noise, ca_poly, binding_limit),
            );
        }
        self.process_scene_linear_bayer_untiled(
            input,
            pixel_count,
            (&raw_recipe, &vst_cfg, &grade_recipe),
            lut_floats,
            (dng_noise, ca_poly),
        )
    }

    fn process_scene_linear_bayer_untiled(
        &self,
        input: &SceneLinearBayerInput<'_>,
        pixel_count: usize,
        (raw_recipe, vst_cfg, grade_recipe): (&FilmRecipe, &WaveletDenoiseConfig, &FilmRecipe),
        lut_floats: Option<&[f32]>,
        (dng_noise, ca_poly): (Option<DngNoiseModel>, Option<LateralCaPolynomial>),
    ) -> Result<Vec<u8>> {
        let (width, height, cfa, cfa_f32) = (input.width, input.height, input.cfa, input.cfa_f32);
        let dims = (width, height);
        let gained_noise = dng_noise.map(|nm| nm.with_linear_gain(input.baseline_exposure_gain));
        let (scratch, blur) = self.prepare_bayer_grade_scratch(
            pixel_count,
            dims,
            grade_recipe,
            lut_floats,
            gained_noise,
        )?;
        let ca_u = ca_poly
            .filter(|p| p.red_c1_c2 != [0.0, 0.0] || p.blue_c1_c2 != [0.0, 0.0])
            .map(|p| p.to_gpu_uniforms(width, height, cfa));
        let deconv_cfg = CaptureDeconvConfig::from_recipe_and_noise(raw_recipe, dng_noise, 1.0);
        let rec2020_ev = Some((input.cam_to_rec2020, input.baseline_exposure_gain));
        let arena = UntiledPregradeArena::acquire(
            self,
            &cfa_f32[..pixel_count],
            dims,
            ca_u,
            (vst_cfg, &deconv_cfg),
            (rec2020_ev, false),
        )?;
        let rcd_cfg =
            DemosaicRcdConfig::from_recipe_and_noise(width, height, cfa, raw_recipe, dng_noise);
        let grade_pc = create_push_constants(
            width,
            height,
            grade_recipe,
            grade_recipe.time,
            lut_floats.is_some(),
        );
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let mut timer = PassTimerRecorder::new(self.is_gpu_pass_timings_enabled());
        let submit_res = (|| -> Result<()> {
            let cfa_in = arena.record_optional_ca(self, &mut stream, &mut timer, dims)?;
            let rcd_dst = arena.demosaic_dst()?;
            timer.begin_pass(&mut stream, "demosaic_rcd");
            let rcd_ubo = self.record_rcd_stage(&mut stream, dims, cfa_in, rcd_dst, &rcd_cfg)?;
            timer.end_pass(&mut stream, "demosaic_rcd");
            let deconv_in = self.record_optional_vst_stage(
                &mut stream,
                dims,
                rcd_dst,
                arena.vst_scratch.as_deref(),
                vst_cfg.scale_mode.num_scales(),
            )?;
            arena.record_deconv_into(
                self,
                &mut stream,
                &mut timer,
                dims,
                (deconv_in, &scratch.intermediate_buf),
            )?;
            stream.barrier_compute()?;
            timer.begin_pass(&mut stream, "blur_and_grade");
            let custom_lut = self.record_blur_and_grade_from_scratch(
                &mut stream,
                &ScratchGradeDispatch {
                    width,
                    height,
                    src_dims: dims,
                    recipe: grade_recipe,
                    lut_floats,
                    pc: &grade_pc,
                    blur,
                    scratch: &scratch,
                    kernel_mode: GradeKernelMode::CaptureSpecialized,
                },
            )?;
            timer.end_pass(&mut stream, "blur_and_grade");
            self.submit_stream_sync(&mut stream)?;
            timer.finish_into(self, &stream);
            drop((custom_lut, rcd_ubo));
            Ok(())
        })();
        drop(stream);
        arena.release(self, submit_res.is_err());
        if let Err(err) = submit_res {
            self.return_scratch_buffers(scratch);
            self.trim_scratch_buffers();
            return Err(err);
        }
        let out = self.readback_and_return_scratch(scratch, pixel_count);
        self.trim_scratch_buffers();
        out
    }

    pub(crate) fn process_padded_scene_rec2020_tile_into(
        &self,
        src_plane: &[[f32; RGB_CHANNELS]],
        (roi, tile, full_dims): (BackprojectedSourceRoi, &TileRect, (u32, u32)),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dng_noise: Option<DngNoiseModel>,
        dst_rgb: &mut [u8],
    ) -> Result<()> {
        let uniforms = Self::build_uniforms_for_frame_with_noise(recipe, full_dims, dng_noise)
            .with_scene_linear_rec2020(recipe.effective_temperature_k(), recipe.effective_tint())
            .with_tile_context(tile.padded_x, tile.padded_y, full_dims.0, full_dims.1)
            .with_roi_source_window(roi.src_x, roi.src_y, roi.src_w, roi.src_h);
        let (scratch, out_pixels) = self.dispatch_float_window_with_uniforms_cached(
            src_plane,
            (roi.src_w, roi.src_h),
            (tile.padded_w, tile.padded_h),
            recipe,
            lut_floats,
            uniforms,
        )?;
        self.readback_into_and_return_scratch(scratch, out_pixels, dst_rgb)
    }

    pub(crate) fn process_padded_display_rec2020_tile_into(
        &self,
        src_plane: &[[f32; RGB_CHANNELS]],
        (roi, tile, full_dims): (BackprojectedSourceRoi, &TileRect, (u32, u32)),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dng_noise: Option<DngNoiseModel>,
        dst_rgb: &mut [u8],
    ) -> Result<()> {
        let uniforms = Self::build_uniforms_for_frame_with_noise(recipe, full_dims, dng_noise)
            .with_display_rec2020()
            .with_tile_context(tile.padded_x, tile.padded_y, full_dims.0, full_dims.1)
            .with_roi_source_window(roi.src_x, roi.src_y, roi.src_w, roi.src_h);
        let (scratch, out_pixels) = self.dispatch_float_window_with_uniforms_cached(
            src_plane,
            (roi.src_w, roi.src_h),
            (tile.padded_w, tile.padded_h),
            recipe,
            lut_floats,
            uniforms,
        )?;
        self.readback_into_and_return_scratch(scratch, out_pixels, dst_rgb)
    }

    fn dispatch_scene_rec2020_untiled_cached(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        (width, height): (u32, u32),
        raw_recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dng_noise: Option<DngNoiseModel>,
    ) -> Result<(super::scratch::CheckedOutRgbScratch<'_>, usize)> {
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        if rgb_plane.len() < pixel_count {
            return Err(DeviceError::Backend {
                message: format!(
                    "Scene Rec.2020 plane too short: {} pixels for {width}x{height} (need {pixel_count})",
                    rgb_plane.len()
                ),
            });
        }
        let vst_cfg = WaveletDenoiseConfig::from_recipe_and_noise(
            raw_recipe,
            dng_noise,
            resolve_recipe_stock_id(raw_recipe),
            capture_wavelet_scale_mode_for_recipe(raw_recipe),
        );
        if !vst_cfg.is_active() {
            let uniforms =
                Self::build_uniforms_for_frame_with_noise(raw_recipe, (width, height), dng_noise)
                    .with_scene_linear_rec2020(
                        raw_recipe.effective_temperature_k(),
                        raw_recipe.effective_tint(),
                    );
            return self.dispatch_float_plane_with_uniforms_cached(
                &rgb_plane[..pixel_count],
                width,
                height,
                raw_recipe,
                lut_floats,
                uniforms,
            );
        }
        // Keep VST wavelet output 100% GPU-resident directly inside `scratch.intermediate_buf` and
        // fuse `denoise_vst_atrous` + blur/pyramid + `film_grade_image` + `pack_rgb8` into a single
        // GPU `CommandStream` submission (eliminating 66+ MiB/frame CPU<->GPU ping-pong & 2nd fence).
        let grade_recipe = suppress_post_vst_nlm(raw_recipe);
        let base_u =
            Self::build_uniforms_for_frame_with_noise(&grade_recipe, (width, height), dng_noise)
                .with_scene_linear_rec2020(
                    grade_recipe.effective_temperature_k(),
                    grade_recipe.effective_tint(),
                );
        let uniforms = lut_floats.map_or(base_u, |l| base_u.with_inferred_lut_dim(l));
        let blur = HalationBlurPass::from_recipe(&grade_recipe);
        let mut scratch = self.acquire_or_grow_scratch(pixel_count, blur, uniforms)?;
        self.prepare_pyramid_scratch_if_needed(&mut scratch, (width, height), &grade_recipe)?;
        let vst = self.acquire_or_grow_vst_scratch(pixel_count, &vst_cfg, (width, height), None)?;
        vst.in_buf.with_mut_slice(|dst| {
            fill_rgb_plane_floats(&mut dst[..pixel_count], &rgb_plane[..pixel_count]);
        })?;
        let pc = create_push_constants(
            width,
            height,
            &grade_recipe,
            grade_recipe.time,
            lut_floats.is_some(),
        );
        let mut stream = self.acquire_recording_stream()?;
        self.record_denoise_vst_atrous(
            &mut stream,
            (width, height),
            &vst.in_buf,
            &scratch.intermediate_buf,
            &vst,
            vst_cfg.scale_mode.num_scales(),
        )?;
        stream.barrier_compute()?;
        let custom_lut = self.record_blur_and_grade_from_scratch(
            &mut stream,
            &ScratchGradeDispatch {
                width,
                height,
                src_dims: (width, height),
                recipe: &grade_recipe,
                lut_floats,
                pc: &pc,
                blur,
                scratch: &scratch,
                kernel_mode: GradeKernelMode::CaptureSpecialized,
            },
        )?;
        self.submit_and_return_stream(stream)?;
        drop(custom_lut);
        self.return_vst_scratch(vst);
        Ok((scratch, pixel_count))
    }

    /// Zero-allocation variant of [`Self::process_scene_rec2020_plane_with_noise`] writing the
    /// graded sRGB/Display-P3 bytes directly into `dst_rgb` (used by 10-bit Log video development).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/slice lengths are invalid or GPU execution fails.
    pub fn process_scene_rec2020_plane_into_with_noise(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        (width, height): (u32, u32),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dng_noise: Option<DngNoiseModel>,
        dst_rgb: &mut [u8],
    ) -> Result<()> {
        Self::ensure_positive_dimensions(width, height)?;
        let raw_recipe = recipe.for_raw_input();
        let binding_limit = self.effective_max_storage_binding_bytes();
        if requires_tiling(width, height, binding_limit) {
            let out = self.grade_scene_rec2020_plane_tiled_with_noise(
                rgb_plane,
                (width, height),
                &raw_recipe,
                lut_floats,
                dng_noise,
                binding_limit,
            )?;
            dst_rgb[..out.len()].copy_from_slice(&out);
            return Ok(());
        }
        let (scratch, pixel_count) = self.dispatch_scene_rec2020_untiled_cached(
            rgb_plane,
            (width, height),
            &raw_recipe,
            lut_floats,
            dng_noise,
        )?;
        let res = self.readback_into_and_return_scratch(scratch, pixel_count, dst_rgb);
        self.trim_scratch_if_oversized(pixel_count);
        res
    }

    /// Grades an unbounded `Linear Rec.2020 (D65)` scene-referred (`is_raw = 1`) float plane on
    /// `self.device` with WB-adaptive Generalized Anscombe VST + 5-scale `Y0U0V0` À-Trous wavelets
    /// (suppressing redundant post-optics NLM), CIE `CAT16` WB, `AgX`, and `CIE LMS 2006 Yrg`.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid or GPU execution fails.
    pub fn process_scene_rec2020_plane_with_noise(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dng_noise: Option<DngNoiseModel>,
    ) -> Result<Vec<u8>> {
        Self::ensure_positive_dimensions(width, height)?;
        let raw_recipe = recipe.for_raw_input();
        let binding_limit = self.effective_max_storage_binding_bytes();
        if requires_tiling(width, height, binding_limit) {
            return self.grade_scene_rec2020_plane_tiled_with_noise(
                rgb_plane,
                (width, height),
                &raw_recipe,
                lut_floats,
                dng_noise,
                binding_limit,
            );
        }
        let (scratch, pixel_count) = self.dispatch_scene_rec2020_untiled_cached(
            rgb_plane,
            (width, height),
            &raw_recipe,
            lut_floats,
            dng_noise,
        )?;
        let out = self.readback_and_return_scratch(scratch, pixel_count);
        self.trim_scratch_buffers();
        out
    }

    /// Grades a display-encoded wide-gamut `Rec.2020 (D65)` (`is_raw = 0`) float plane on
    /// `self.device` (e.g. imported `Display P3` photos) into `OutputColorSpace::{Srgb, DisplayP3}`.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid or GPU execution fails.
    pub fn process_display_rec2020_plane_with_noise(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dng_noise: Option<DngNoiseModel>,
    ) -> Result<Vec<u8>> {
        Self::ensure_positive_dimensions(width, height)?;
        let rgb_recipe = recipe.for_rgb_input();
        let binding_limit = self.effective_max_storage_binding_bytes();
        if requires_tiling(width, height, binding_limit) {
            return self.grade_display_rec2020_plane_tiled_with_noise(
                rgb_plane,
                (width, height),
                &rgb_recipe,
                lut_floats,
                dng_noise,
                binding_limit,
            );
        }
        let uniforms =
            Self::build_uniforms_for_frame_with_noise(&rgb_recipe, (width, height), dng_noise)
                .with_display_rec2020();
        let (scratch, pixel_count) = self.dispatch_float_plane_with_uniforms_cached(
            rgb_plane,
            width,
            height,
            &rgb_recipe,
            lut_floats,
            uniforms,
        )?;
        let out = self.readback_and_return_scratch(scratch, pixel_count);
        self.trim_scratch_buffers();
        out
    }
}
