//! GPU-resident preview exposure/contrast matching session (`ResidentExposureMatchSession`).
//!
//! Uploads the decimated `SceneLinearRec2020` proxy plane once, runs invariant pre-grade passes
//! and caches the 3D LUT once, then evaluates every `(exposure_ev, contrast)` probe via
//! `film_grade_image` + a 256-bin Rec.709 luma histogram kernel reading back only `1 KiB`.

use std::sync::Arc;

use gpu_compute::{
    CommandStream, ComputeKernel, DeviceError, Dispatch, Result, TypedBuffer, layout::ShaderType,
};

use super::{
    FilmicComputePipeline,
    guided_dehaze::CachedGuidedDehazeScratch,
    local_laplacian::CachedLocalLaplacianScratch,
    multiscale_pyramid::CachedMultiscalePyramidScratch,
    scene_linear::{resolve_recipe_stock_id, suppress_post_vst_nlm},
    scratch::{CheckedOutLutRef, HalationBlurPass},
};
use crate::{
    color_science::{
        GuidedDehazeStageConfig, LocalLaplacianStageConfig, MultiscalePyramidConfig,
        NegativeScanConfig,
    },
    constants::{RGB_CHANNELS, U8_MAX_F32, U8_MODULUS},
    cpu_reference::wavelet_denoise::{
        WaveletDenoiseConfig, WaveletDenoiseRecipeExt, capture_wavelet_scale_mode_for_recipe,
    },
    gpu_compute_kernels::{
        FilmSimUniforms, PackedHalfRgba, RgbaPixel, create_push_constants, embedded,
        fill_rgb_plane_floats,
    },
    recipe::FilmRecipe,
    tiling::requires_tiling,
};

const LUMA_HIST_WG_SIZE: u32 = embedded::luma_histogram::WORKGROUP_SIZE_X;
const MAX_LUMA_HIST_WORKGROUPS: u32 = 256;
const SHADOW_CLIP_MAX_BIN: usize = 5;
const HIGHLIGHT_CLIP_MIN_BIN: usize = 250;
const IRE_FULL_SCALE: f64 = 100.0;

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
#[cfg_attr(not(frb_expand), derive(ShaderType))]
struct LumaHistParams {
    pixel_count: u32,
    pad0: u32,
    pad1: u32,
    pad2: u32,
}

const _: () = assert!(
    size_of::<LumaHistParams>() == size_of::<embedded::luma_histogram::LumaHistParams>(),
    "LumaHistParams size must match WGSL reflection"
);

/// Compact luminance summary produced by [`ResidentExposureMatchSession::evaluate_probe`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExposureProbeSummary {
    pub luma_histogram: [u32; U8_MODULUS],
    pub mean_luma_ire: f32,
    pub std_luma_ire: f32,
    pub shadow_clipping_ratio: f32,
    pub highlight_clipping_ratio: f32,
}

impl ExposureProbeSummary {
    /// Derives IRE mean, population standard deviation, and shadow/highlight clipping ratios
    /// directly from a 256-bin Rec.709 luma histogram.
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        reason = "256-bin proxy histogram totals and bounded [0.0, 100.0] IRE values fit cleanly"
    )]
    #[must_use]
    pub fn from_histogram(luma_histogram: [u32; U8_MODULUS]) -> Self {
        let (mut total, mut sum, mut sum_sq) = (0_u64, 0.0_f64, 0.0_f64);
        let inv_max = 1.0_f64 / f64::from(U8_MAX_F32);
        for (bin, &count) in luma_histogram.iter().enumerate() {
            if count > 0 {
                let c = u64::from(count);
                let norm = (bin as f64) * inv_max;
                total = total.saturating_add(c);
                sum += (c as f64) * norm;
                sum_sq += (c as f64) * norm * norm;
            }
        }
        if total == 0 {
            return Self {
                luma_histogram,
                mean_luma_ire: 0.0,
                std_luma_ire: 0.0,
                shadow_clipping_ratio: 0.0,
                highlight_clipping_ratio: 0.0,
            };
        }
        let total_f = total as f64;
        let mean_norm = sum / total_f;
        let var_norm = (sum_sq / total_f - mean_norm * mean_norm).max(0.0);
        let shadows: u64 = luma_histogram[..=SHADOW_CLIP_MAX_BIN]
            .iter()
            .map(|&c| u64::from(c))
            .sum();
        let highs: u64 = luma_histogram[HIGHLIGHT_CLIP_MIN_BIN..]
            .iter()
            .map(|&c| u64::from(c))
            .sum();
        Self {
            luma_histogram,
            mean_luma_ire: (mean_norm * IRE_FULL_SCALE) as f32,
            std_luma_ire: (var_norm.sqrt() * IRE_FULL_SCALE) as f32,
            shadow_clipping_ratio: ((shadows as f64) / total_f).clamp(0.0, 1.0) as f32,
            highlight_clipping_ratio: ((highs as f64) / total_f).clamp(0.0, 1.0) as f32,
        }
    }
}

struct DynamicHalationBuffers {
    pyramid: CachedMultiscalePyramidScratch,
    local_laplacian: Option<CachedLocalLaplacianScratch>,
    temp_blur: Option<TypedBuffer<PackedHalfRgba>>,
    last_baked_ev_bits: Option<u32>,
}

struct PreparedSessionBuffers {
    input_buf: TypedBuffer<RgbaPixel>,
    blurred_buf: Option<TypedBuffer<PackedHalfRgba>>,
    dynamic_halation: Option<DynamicHalationBuffers>,
    pregrade_neg_scan_applied: bool,
    dehaze_neg_scan_applied: bool,
}

fn build_session_pyramid_config(
    recipe: &FilmRecipe,
    dims: (u32, u32),
    u: FilmSimUniforms,
) -> MultiscalePyramidConfig {
    MultiscalePyramidConfig::from_resolved_parts(
        recipe,
        [u.halation_tint_r, u.halation_tint_g, u.halation_tint_b],
        (u.noise_a, u.noise_b),
        u.working_space_mode >= 0.5,
        u.spatial_scale,
    )
    .with_film_gauge_mm(u.film_gauge_mm)
    .with_full_long_edge_px(dims.0.max(dims.1))
    .with_negative_scan(u.negative_scan_config())
}

/// GPU-resident exposure/contrast probe session keeping the proxy, LUT, and pre-blurred buffers
/// resident across bisection steps while reading back only `1 KiB` (`256 × u32`) per probe.
pub struct ResidentExposureMatchSession<'a> {
    // Declared first so `stream` drops before any bound buffers.
    stream: Option<CommandStream>,
    pipeline: &'a FilmicComputePipeline,
    dims: (u32, u32),
    hist_dispatch: Dispatch,
    base_recipe: FilmRecipe,
    base_uniforms: FilmSimUniforms,
    lut_enabled: bool,
    blur_enabled: bool,
    grade_kernel: Arc<dyn ComputeKernel>,
    hist_kernel: Arc<dyn ComputeKernel>,
    input_buf: TypedBuffer<RgbaPixel>,
    blurred_buf: Option<TypedBuffer<PackedHalfRgba>>,
    dummy_blurred_buf: TypedBuffer<PackedHalfRgba>,
    output_buf: TypedBuffer<RgbaPixel>,
    custom_lut: CheckedOutLutRef<'a>,
    uniform_buf: TypedBuffer<FilmSimUniforms>,
    hist_buf: TypedBuffer<u32>,
    hist_uniform_buf: TypedBuffer<LumaHistParams>,
    dynamic_halation: Option<DynamicHalationBuffers>,
}

impl std::fmt::Debug for ResidentExposureMatchSession<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResidentExposureMatchSession")
            .field("dims", &self.dims)
            .field("lut_enabled", &self.lut_enabled)
            .field("blur_enabled", &self.blur_enabled)
            .finish_non_exhaustive()
    }
}

impl Drop for ResidentExposureMatchSession<'_> {
    fn drop(&mut self) {
        drop(self.stream.take());
    }
}

impl DynamicHalationBuffers {
    fn resolve_or_rebake_input<'b>(
        &'b mut self,
        pipeline: &FilmicComputePipeline,
        stream: &mut CommandStream,
        (dims, base_uniforms): ((u32, u32), FilmSimUniforms),
        (probe, exposure_ev): (&FilmRecipe, f32),
        input_buf: &TypedBuffer<RgbaPixel>,
        blurred_target: Option<&TypedBuffer<PackedHalfRgba>>,
    ) -> Result<&'b TypedBuffer<RgbaPixel>> {
        let ev_bits = exposure_ev.to_bits();
        if self.last_baked_ev_bits != Some(ev_bits) {
            let cfg = build_session_pyramid_config(probe, dims, base_uniforms);
            self.pyramid
                .ensure_mist_capacity_if_needed(&pipeline.device, &cfg)?;
            self.pyramid.write_pass_uniforms(dims, &cfg)?;
            pipeline.record_multiscale_pyramid(stream, dims, input_buf, &self.pyramid)?;
            let post_pyr = if let Some(ref llap) = self.local_laplacian
                && llap.active
            {
                pipeline.record_local_laplacian(stream, dims, &self.pyramid.out_buf, llap)?;
                &llap.out_buf
            } else {
                &self.pyramid.out_buf
            };
            if let (Some(temp), Some(blurred)) = (self.temp_blur.as_ref(), blurred_target) {
                pipeline.record_two_pass_blur_scaled(
                    stream,
                    dims,
                    base_uniforms.spatial_scale,
                    post_pyr,
                    temp,
                    blurred,
                )?;
            }
            self.last_baked_ev_bits = Some(ev_bits);
            return Ok(post_pyr);
        }
        if let Some(ref llap) = self.local_laplacian
            && llap.active
        {
            Ok(&llap.out_buf)
        } else {
            Ok(&self.pyramid.out_buf)
        }
    }
}

impl ResidentExposureMatchSession<'_> {
    fn submit_session_stream(
        #[cfg(not(target_arch = "wasm32"))] pipeline: &FilmicComputePipeline,
        stream: &mut CommandStream,
    ) -> Result<()> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            pipeline.submit_stream_sync(stream)
        }
        #[cfg(target_arch = "wasm32")]
        {
            stream.submit_async()
        }
    }

    /// Evaluates one `(exposure_ev, contrast)` probe entirely on GPU, reading back only `1 KiB`.
    ///
    /// # Errors
    ///
    /// Returns [`DeviceError`] if uniform updates, compute dispatch, or histogram readback fails.
    pub fn evaluate_probe(
        &mut self,
        exposure_ev: f32,
        contrast: f32,
    ) -> Result<ExposureProbeSummary> {
        let mut probe = self.base_recipe.clone();
        probe.exposure_compensation = exposure_ev;
        probe.contrast = contrast;
        let pc = create_push_constants(
            self.dims.0,
            self.dims.1,
            &probe,
            probe.time,
            self.lut_enabled,
        );
        self.hist_buf.write(&[0_u32; U8_MODULUS])?;

        let Some(ref mut stream) = self.stream else {
            return Err(DeviceError::Backend {
                message: "Exposure-match stream dropped".to_owned(),
            });
        };
        stream.begin()?;
        let blurred_target = self
            .blur_enabled
            .then_some(self.blurred_buf.as_ref())
            .flatten();
        let active_input = if let Some(ref mut dyn_hal) = self.dynamic_halation {
            dyn_hal.resolve_or_rebake_input(
                self.pipeline,
                stream,
                (self.dims, self.base_uniforms),
                (&probe, exposure_ev),
                &self.input_buf,
                blurred_target,
            )?
        } else {
            &self.input_buf
        };
        let active_blurred = if self.blur_enabled {
            self.blurred_buf.as_ref().unwrap_or(&self.dummy_blurred_buf)
        } else {
            &self.dummy_blurred_buf
        };
        let active_lut = self
            .custom_lut
            .as_deref()
            .unwrap_or(self.pipeline.fallback_lut_buf.as_ref());

        stream.dispatch_pushed(
            self.grade_kernel.as_ref(),
            self.grade_kernel.grid(self.dims.0, self.dims.1),
            &[
                active_input,
                &self.output_buf,
                active_lut,
                active_blurred,
                &self.uniform_buf,
            ],
            &pc,
        )?;
        stream.barrier_compute()?;
        stream.dispatch(
            self.hist_kernel.as_ref(),
            self.hist_dispatch,
            &[&self.output_buf, &self.hist_buf, &self.hist_uniform_buf],
        )?;
        #[cfg(not(target_arch = "wasm32"))]
        Self::submit_session_stream(self.pipeline, stream)?;
        #[cfg(target_arch = "wasm32")]
        Self::submit_session_stream(stream)?;

        let mut hist = [0_u32; U8_MODULUS];
        self.hist_buf.with_slice(|bins| {
            let n = bins.len().min(U8_MODULUS);
            hist[..n].copy_from_slice(&bins[..n]);
        })?;
        Ok(ExposureProbeSummary::from_histogram(hist))
    }
}

impl FilmicComputePipeline {
    fn upload_and_pre_denoise_proxy(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        dims: (u32, u32),
        px: usize,
        vst_cfg: &WaveletDenoiseConfig,
    ) -> Result<TypedBuffer<RgbaPixel>> {
        if !vst_cfg.is_active() {
            return TypedBuffer::<RgbaPixel>::storage_with(&self.device, px, |dst| {
                fill_rgb_plane_floats(&mut dst[..px], &rgb_plane[..px]);
            });
        }
        let vst = self.acquire_or_grow_vst_scratch(px, vst_cfg, dims, None)?;
        let out_buf = TypedBuffer::<RgbaPixel>::storage(&self.device, px)?;
        let run_res = vst
            .in_buf
            .with_mut_slice(|dst| fill_rgb_plane_floats(&mut dst[..px], &rgb_plane[..px]))
            .and_then(|()| {
                let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
                self.record_denoise_vst_atrous(
                    &mut stream,
                    dims,
                    &vst.in_buf,
                    &out_buf,
                    &vst,
                    vst_cfg.scale_mode.num_scales(),
                )?;
                self.submit_ephemeral_stream(stream)
            });
        self.return_vst_scratch(vst);
        self.trim_scratch_buffers();
        run_res.map(|()| out_buf)
    }

    fn run_static_guided_dehaze_session_stage(
        &self,
        base_buf: TypedBuffer<RgbaPixel>,
        dims: (u32, u32),
        px: usize,
        grade_recipe: &FilmRecipe,
        neg_scan: NegativeScanConfig,
    ) -> Result<(TypedBuffer<RgbaPixel>, bool)> {
        let cfg = GuidedDehazeStageConfig::from_recipe(grade_recipe, (0, 0), dims, neg_scan, None);
        if !cfg.is_active() {
            return Ok((base_buf, false));
        }
        let sub_px = cfg.has_dehaze().then(|| {
            let g = cfg.sub_grid(dims.0, dims.1);
            g.sub_width.saturating_mul(g.sub_height).max(1)
        });
        let mut sc = CachedGuidedDehazeScratch::allocate_for_pixels(&self.device, px, sub_px)?;
        sc.write_uniforms(dims, &cfg)?;
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        self.record_guided_dehaze_and_grad_nd(&mut stream, dims, &base_buf, &sc)?;
        self.submit_ephemeral_stream(stream)?;
        drop(base_buf);
        Ok((sc.out_buf, sc.neg_scan_applied))
    }

    fn run_static_llap_session_stage(
        &self,
        src_buf: TypedBuffer<RgbaPixel>,
        dims: (u32, u32),
        grade_recipe: &FilmRecipe,
        is_rec2020: bool,
        neg_scan: NegativeScanConfig,
    ) -> Result<(TypedBuffer<RgbaPixel>, bool)> {
        let cfg = LocalLaplacianStageConfig::from_recipe(grade_recipe, is_rec2020, neg_scan);
        if !cfg.is_active() {
            return Ok((src_buf, false));
        }
        let mut sc = CachedLocalLaplacianScratch::allocate_for_dims(
            &self.device,
            dims,
            cfg.has_tone_remap(),
        )?;
        sc.write_uniforms(dims, &cfg);
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        self.record_local_laplacian(&mut stream, dims, &src_buf, &sc)?;
        self.submit_ephemeral_stream(stream)?;
        drop(src_buf);
        Ok((sc.out_buf, sc.neg_scan_applied))
    }

    fn prepare_dynamic_halation_session(
        &self,
        after_gd: TypedBuffer<RgbaPixel>,
        (dims, px): ((u32, u32), usize),
        grade_recipe: &FilmRecipe,
        u: FilmSimUniforms,
        (blur, dehaze_neg_scan_applied, mut rem_neg): (HalationBlurPass, bool, NegativeScanConfig),
    ) -> Result<PreparedSessionBuffers> {
        let is_rec2020 = u.working_space_mode >= 0.5;
        let cfg = build_session_pyramid_config(grade_recipe, dims, u).with_negative_scan(rem_neg);
        let mut pyramid = CachedMultiscalePyramidScratch::allocate_for_dims(&self.device, dims)?;
        pyramid.ensure_mist_capacity_if_needed(&self.device, &cfg)?;
        let pyr_neg = cfg.negative_scan.enabled;
        if pyr_neg {
            rem_neg = NegativeScanConfig::DISABLED;
        }
        let llap_cfg = LocalLaplacianStageConfig::from_recipe(grade_recipe, is_rec2020, rem_neg);
        let (local_laplacian, llap_neg) = if llap_cfg.is_active() {
            let mut sc = CachedLocalLaplacianScratch::allocate_for_dims(
                &self.device,
                dims,
                llap_cfg.has_tone_remap(),
            )?;
            sc.write_uniforms(dims, &llap_cfg);
            let applied = sc.neg_scan_applied;
            (Some(sc), applied)
        } else {
            (None, false)
        };
        let (temp_blur, blurred_buf) = if blur.is_enabled() {
            (
                Some(TypedBuffer::storage(&self.device, px)?),
                Some(TypedBuffer::storage(&self.device, px)?),
            )
        } else {
            (None, None)
        };
        Ok(PreparedSessionBuffers {
            input_buf: after_gd,
            blurred_buf,
            dynamic_halation: Some(DynamicHalationBuffers {
                pyramid,
                local_laplacian,
                temp_blur,
                last_baked_ev_bits: None,
            }),
            pregrade_neg_scan_applied: dehaze_neg_scan_applied || pyr_neg || llap_neg,
            dehaze_neg_scan_applied,
        })
    }

    fn prepare_session_input_buffers(
        &self,
        base_buf: TypedBuffer<RgbaPixel>,
        dims: (u32, u32),
        px: usize,
        grade_recipe: &FilmRecipe,
        u: FilmSimUniforms,
        blur: HalationBlurPass,
    ) -> Result<PreparedSessionBuffers> {
        let is_rec2020 = u.working_space_mode >= 0.5;
        let (after_gd, dehaze_neg_scan_applied) = self.run_static_guided_dehaze_session_stage(
            base_buf,
            dims,
            px,
            grade_recipe,
            u.negative_scan_config(),
        )?;
        let mut rem_neg = if dehaze_neg_scan_applied {
            NegativeScanConfig::DISABLED
        } else {
            u.negative_scan_config()
        };
        let pyramid_active = MultiscalePyramidConfig::has_active_stages(grade_recipe);
        if pyramid_active && grade_recipe.halation_amount > 0.0 {
            return self.prepare_dynamic_halation_session(
                after_gd,
                (dims, px),
                grade_recipe,
                u,
                (blur, dehaze_neg_scan_applied, rem_neg),
            );
        }
        let (after_pyr, pyr_neg) = if pyramid_active {
            let mut pyr = CachedMultiscalePyramidScratch::allocate_for_dims(&self.device, dims)?;
            let cfg =
                build_session_pyramid_config(grade_recipe, dims, u).with_negative_scan(rem_neg);
            pyr.ensure_mist_capacity_if_needed(&self.device, &cfg)?;
            pyr.write_pass_uniforms(dims, &cfg)?;
            if pyr.mist_active || pyr.luma_hal_active {
                let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
                self.record_multiscale_pyramid(&mut stream, dims, &after_gd, &pyr)?;
                self.submit_ephemeral_stream(stream)?;
                drop(after_gd);
                (pyr.out_buf, pyr.neg_scan_applied)
            } else {
                (after_gd, false)
            }
        } else {
            (after_gd, false)
        };
        if pyr_neg {
            rem_neg = NegativeScanConfig::DISABLED;
        }
        let (input_buf, llap_neg) =
            self.run_static_llap_session_stage(after_pyr, dims, grade_recipe, is_rec2020, rem_neg)?;
        let blurred_buf = if blur.is_enabled() {
            let temp = TypedBuffer::<PackedHalfRgba>::storage(&self.device, px)?;
            let out = TypedBuffer::<PackedHalfRgba>::storage(&self.device, px)?;
            let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
            self.record_two_pass_blur_scaled(
                &mut stream,
                dims,
                u.spatial_scale,
                &input_buf,
                &temp,
                &out,
            )?;
            self.submit_ephemeral_stream(stream)?;
            drop(temp);
            Some(out)
        } else {
            None
        };
        Ok(PreparedSessionBuffers {
            input_buf,
            blurred_buf,
            dynamic_halation: None,
            pregrade_neg_scan_applied: dehaze_neg_scan_applied || pyr_neg || llap_neg,
            dehaze_neg_scan_applied,
        })
    }

    fn validate_exposure_proxy_dims(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        w: u32,
        h: u32,
    ) -> Result<(usize, u32)> {
        Self::ensure_positive_dimensions(w, h)?;
        let px = Self::calculate_pixel_count(w, h)?;
        if rgb_plane.len() < px {
            return Err(DeviceError::Backend {
                message: format!(
                    "Exposure-match proxy too short: {} for {w}x{h} (need {px})",
                    rgb_plane.len()
                ),
            });
        }
        let limit = self.effective_max_storage_binding_bytes();
        if requires_tiling(w, h, limit) {
            return Err(DeviceError::Backend {
                message: format!("Exposure-match proxy {w}x{h} exceeds binding limit {limit} B"),
            });
        }
        let px_u32 = u32::try_from(px).map_err(|e| DeviceError::Backend {
            message: format!("Exposure-match pixel count overflows u32: {e}"),
        })?;
        Ok((px, px_u32))
    }

    /// Creates a GPU-resident [`ResidentExposureMatchSession`] for a `SceneLinearRec2020` proxy
    /// plane, uploading the proxy, caching the LUT, and running invariant blur/pyramid passes once.
    ///
    /// # Errors
    ///
    /// Returns [`DeviceError`] if dimensions/slice lengths are invalid, exceed the per-binding
    /// storage limit, or GPU setup fails.
    pub fn create_exposure_match_session(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
    ) -> Result<ResidentExposureMatchSession<'_>> {
        const GRAIN_SEED_LOW16_MASK: u32 = 0x0000_FFFF;
        let (px, px_u32) = self.validate_exposure_proxy_dims(rgb_plane, width, height)?;
        let dims = (width, height);
        let raw_recipe = recipe.for_raw_input();
        let vst_cfg = WaveletDenoiseConfig::from_recipe_and_noise(
            &raw_recipe,
            None,
            resolve_recipe_stock_id(&raw_recipe),
            capture_wavelet_scale_mode_for_recipe(&raw_recipe),
        );
        let grade_recipe = if vst_cfg.is_active() {
            suppress_post_vst_nlm(&raw_recipe)
        } else {
            raw_recipe
        };
        let base_u = Self::build_uniforms_for_frame_with_noise(&grade_recipe, dims, None)
            .with_lut_interpolation(crate::color_science::LutInterpolationMode::Tetrahedral)
            .with_scene_linear_rec2020(
                grade_recipe.effective_temperature_k(),
                grade_recipe.effective_tint(),
            );
        let base_uniforms = lut_floats.map_or(base_u, |l| base_u.with_inferred_lut_dim(l));
        let custom_lut = CheckedOutLutRef::new(
            self,
            self.resolve_lut_and_curves_buffer(lut_floats, &grade_recipe)?,
        );
        let grade_kernel = self.get_or_create_specialized_kernel(
            grade_recipe.log_mode.code(),
            lut_floats.is_some(),
            grade_recipe.tonemap_mode.code(),
            grade_recipe.is_raw.code(),
        )?;
        let hist_kernel = Arc::clone(self.kernels.luma_histogram.kernel()?);
        let blur = HalationBlurPass::from_recipe(&grade_recipe);
        let base_buf = self.upload_and_pre_denoise_proxy(rgb_plane, dims, px, &vst_cfg)?;
        let PreparedSessionBuffers {
            input_buf,
            blurred_buf,
            dynamic_halation,
            pregrade_neg_scan_applied,
            dehaze_neg_scan_applied,
        } = self.prepare_session_input_buffers(
            base_buf,
            dims,
            px,
            &grade_recipe,
            base_uniforms,
            blur,
        )?;
        let mut grade_uniforms = if pregrade_neg_scan_applied {
            base_uniforms.without_negative_scan_bit()
        } else {
            base_uniforms
        };
        if grade_recipe.has_active_guided_dehaze() {
            grade_uniforms.grain_seed_override &= GRAIN_SEED_LOW16_MASK;
        }
        let session_base_uniforms = if dehaze_neg_scan_applied {
            base_uniforms.without_negative_scan_bit()
        } else {
            base_uniforms
        };
        let hist_uniform_buf = TypedBuffer::uniform_from(
            &self.device,
            &[LumaHistParams {
                pixel_count: px_u32,
                pad0: 0,
                pad1: 0,
                pad2: 0,
            }],
        )?;
        let groups_x = px_u32
            .div_ceil(LUMA_HIST_WG_SIZE)
            .clamp(1, MAX_LUMA_HIST_WORKGROUPS);

        Ok(ResidentExposureMatchSession {
            stream: Some(CommandStream::new(Arc::clone(&self.device))),
            pipeline: self,
            dims,
            hist_dispatch: Dispatch::new(groups_x, 1, 1),
            base_recipe: grade_recipe,
            base_uniforms: session_base_uniforms,
            lut_enabled: lut_floats.is_some(),
            blur_enabled: blur.is_enabled(),
            grade_kernel,
            hist_kernel,
            input_buf,
            blurred_buf,
            dummy_blurred_buf: TypedBuffer::<PackedHalfRgba>::storage(&self.device, 1)?,
            output_buf: TypedBuffer::<RgbaPixel>::storage(&self.device, px)?,
            custom_lut,
            uniform_buf: TypedBuffer::uniform_from(&self.device, &[grade_uniforms])?,
            hist_buf: TypedBuffer::<u32>::storage(&self.device, U8_MODULUS)?,
            hist_uniform_buf,
            dynamic_halation,
        })
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::{
        constants::{LUMA_B, LUMA_G, LUMA_R},
        pipeline::grading::grade_scene_rec2020_plane_owned_with_noise_or_fallback,
        presets::{FilmStockId, resolve_active_lut},
    };

    const TEST_W: u32 = 96;
    const TEST_H: u32 = 64;
    const MAX_IRE_DIFF: f32 = 0.6;
    const MAX_CLIP_RATIO_DIFF: f32 = 0.015;

    #[expect(
        clippy::cast_precision_loss,
        reason = "small synthetic test dimensions fit exact f32"
    )]
    fn make_proxy_plane(w: u32, h: u32) -> Vec<[f32; RGB_CHANNELS]> {
        let mut plane = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
                let base = 0.002 * (1600.0_f32).powf(u);
                plane.push([
                    base * (0.85 + 0.30 * v),
                    base * (0.95 + 0.10 * (1.0 - v)),
                    base * (1.10 - 0.35 * v),
                ]);
            }
        }
        plane
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped [0, 255] bin fits usize"
    )]
    fn cpu_summary_from_rgb8(rgb: &[u8]) -> ExposureProbeSummary {
        let mut hist = [0_u32; U8_MODULUS];
        for &[r, g, b] in rgb.as_chunks::<RGB_CHANNELS>().0 {
            let y = (LUMA_R * f32::from(r) + LUMA_G * f32::from(g) + LUMA_B * f32::from(b))
                .clamp(0.0, U8_MAX_F32);
            hist[(y.round() as usize).min(U8_MODULUS - 1)] += 1;
        }
        ExposureProbeSummary::from_histogram(hist)
    }

    #[test]
    fn resident_exposure_match_session_matches_cpu_across_ev_and_contrast_probes() {
        let Some((pipeline, _)) = crate::pipeline::grading::try_get_compute_pipeline() else {
            return;
        };
        let plane = make_proxy_plane(TEST_W, TEST_H);
        let stock = FilmStockId::Golden200;
        let lut = resolve_active_lut(Some(stock)).map(|l| l.floats);
        let lut_slice = lut.as_deref().map(Vec::as_slice);
        let mut base = crate::presets::preset_for_stock(stock)
            .recipe
            .without_framing_matte()
            .for_raw_input();
        base.film_stock = Some(stock);
        base.grain_amount = 0.0;
        base.denoise_luma = 0.0;
        base.denoise_chroma = 0.0;

        let mut session = pipeline
            .create_exposure_match_session(&plane, TEST_W, TEST_H, &base, lut_slice)
            .expect("create_exposure_match_session");
        let mut prev_mean = -1.0_f32;
        for (ev, contrast) in [
            (-1.25_f32, 0.85_f32),
            (0.0, 1.0),
            (0.85, 1.15),
            (1.60, 1.35),
        ] {
            let gpu = session
                .evaluate_probe(ev, contrast)
                .expect("evaluate_probe");
            assert_eq!(gpu.luma_histogram.iter().sum::<u32>(), TEST_W * TEST_H);
            assert!(
                gpu.mean_luma_ire > prev_mean,
                "non-monotonic EV probe: {prev_mean} -> {}",
                gpu.mean_luma_ire
            );
            prev_mean = gpu.mean_luma_ire;

            let mut probe = base.clone();
            probe.exposure_compensation = ev;
            probe.contrast = contrast;
            let (ref_rgb, _) = grade_scene_rec2020_plane_owned_with_noise_or_fallback(
                plane.clone(),
                TEST_W,
                TEST_H,
                &probe,
                lut_slice,
                Some(stock),
                None,
            );
            let cpu = cpu_summary_from_rgb8(&ref_rgb);
            assert!(
                (gpu.mean_luma_ire - cpu.mean_luma_ire).abs() <= MAX_IRE_DIFF,
                "mean IRE ({ev},{contrast})"
            );
            assert!(
                (gpu.std_luma_ire - cpu.std_luma_ire).abs() <= MAX_IRE_DIFF,
                "std IRE ({ev},{contrast})"
            );
            assert!(
                (gpu.shadow_clipping_ratio - cpu.shadow_clipping_ratio).abs()
                    <= MAX_CLIP_RATIO_DIFF
            );
            assert!(
                (gpu.highlight_clipping_ratio - cpu.highlight_clipping_ratio).abs()
                    <= MAX_CLIP_RATIO_DIFF
            );
        }
    }

    fn synthesize_c41_negative_proxy(plane: &[[f32; RGB_CHANNELS]]) -> Vec<[f32; RGB_CHANNELS]> {
        plane
            .iter()
            .map(|&[r, g, b]| {
                [
                    (0.84 * 10.0_f32.powf(-(0.25 + 0.65 * r.min(1.2)))).clamp(1.0e-4, 0.84),
                    (0.49 * 10.0_f32.powf(-(0.25 + 0.65 * g.min(1.2)))).clamp(1.0e-4, 0.49),
                    (0.27 * 10.0_f32.powf(-(0.25 + 0.65 * b.min(1.2)))).clamp(1.0e-4, 0.27),
                ]
            })
            .collect()
    }

    #[test]
    fn exposure_match_session_matches_cpu_for_mist_only_dynamic_halation_and_negative_scan() {
        let Some((pipeline, _)) = crate::pipeline::grading::try_get_compute_pipeline() else {
            return;
        };
        let plane = make_proxy_plane(TEST_W, TEST_H);
        let neg_plane = synthesize_c41_negative_proxy(&plane);
        let neg_cfg = NegativeScanConfig::orange_mask_c41([0.84, 0.49, 0.27]);
        let clean_base = FilmRecipe {
            smart_awb: false,
            smart_exposure: false,
            grain_amount: 0.0,
            denoise_luma: 0.0,
            denoise_chroma: 0.0,
            clarity: 0.0,
            local_tonemap_strength: 0.0,
            halation_amount: 0.0,
            shadow_lift: 0.0,
            highlight_rolloff: 0.0,
            ..FilmRecipe::default().for_raw_input()
        };
        let cases: [(&str, &[[f32; RGB_CHANNELS]], FilmRecipe); 4] = [
            (
                "mist_only",
                &plane,
                FilmRecipe {
                    optical_mist_profile: crate::color_science::OpticalMistProfile::ClassicMist,
                    optical_mist_strength: 0.5,
                    ..clean_base.clone()
                },
            ),
            (
                "dynamic_halation_plus_mist",
                &plane,
                FilmRecipe {
                    optical_mist_profile: crate::color_science::OpticalMistProfile::WarmHalo,
                    optical_mist_strength: 0.75,
                    halation_amount: 0.55,
                    ..clean_base.clone()
                },
            ),
            (
                "negative_scan_plus_static_mist",
                &neg_plane,
                FilmRecipe {
                    optical_mist_profile: crate::color_science::OpticalMistProfile::SoftMicro,
                    optical_mist_strength: 0.5,
                    negative_scan_config: Some(neg_cfg),
                    ..clean_base.clone()
                },
            ),
            (
                "negative_scan_plus_dynamic_halation",
                &neg_plane,
                FilmRecipe {
                    halation_amount: 0.55,
                    clarity: 0.25,
                    negative_scan_config: Some(neg_cfg),
                    ..clean_base
                },
            ),
        ];
        for (label, input_plane, base) in cases {
            let mut session = pipeline
                .create_exposure_match_session(input_plane, TEST_W, TEST_H, &base, None)
                .expect("create_exposure_match_session");
            for (ev, contrast) in [(-0.5_f32, 0.95_f32), (0.65_f32, 1.15_f32)] {
                let gpu = session
                    .evaluate_probe(ev, contrast)
                    .expect("evaluate_probe");
                let mut probe = base.clone();
                probe.exposure_compensation = ev;
                probe.contrast = contrast;
                let cpu_rgb =
                    crate::cpu_reference::cpu_grade_scene_rec2020_plane_with_noise_reference(
                        input_plane,
                        TEST_W,
                        TEST_H,
                        &probe,
                        None,
                        None,
                    );
                let cpu = cpu_summary_from_rgb8(&cpu_rgb);
                assert!(
                    (gpu.mean_luma_ire - cpu.mean_luma_ire).abs() <= MAX_IRE_DIFF,
                    "{label} ({ev},{contrast}): gpu mean {} vs cpu mean {}",
                    gpu.mean_luma_ire,
                    cpu.mean_luma_ire
                );
                assert!(
                    (gpu.std_luma_ire - cpu.std_luma_ire).abs() <= MAX_IRE_DIFF,
                    "{label} ({ev},{contrast}): gpu std {} vs cpu std {}",
                    gpu.std_luma_ire,
                    cpu.std_luma_ire
                );
            }
        }
    }
}
