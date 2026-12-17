//! Reusable GPU LUT upload cache, scratch storage/uniform buffer pool, and readback helpers
//! for [`super::FilmicComputePipeline`].

use std::{
    collections::HashMap,
    sync::{Arc, PoisonError},
};

use gpu_compute::{CommandStream, DeviceError, Result, TypedBuffer};

use super::{
    FilmicComputePipeline,
    advanced_color_gpu::CachedAdvancedColorScratch,
    guided_dehaze::{CachedGuidedDehazeScratch, extract_stage_geometry},
    local_laplacian::CachedLocalLaplacianScratch,
    multiscale_pyramid::CachedMultiscalePyramidScratch,
};
use crate::{
    color_science::{
        GuidedDehazeStageConfig, LocalLaplacianStageConfig, MultiscalePyramidConfig,
        NegativeScanConfig, PACKED_COLOR_CURVES_LUT_LEN, PackedColorCurvesLut,
        SPECTRAL_41BAND_FULL_VEC4S, SPECTRAL_41BAND_NEG_ONLY_VEC4S, SpectralEnlargerConfig,
        active_tiled_airlight_override, infer_lut_dim_from_rgba_floats,
        pack_spectral_41band_gpu_tail, spectral_41band_gpu_tail_key,
    },
    constants::{RGB_CHANNELS, RGBA_CHANNELS},
    gpu_compute_kernels::{
        BayerSampleDepth, FilmSimUniforms, PackedHalfRgba, PushConstants, Rgb8CodecPushConstants,
        RgbaPixel, fill_bayer_floats_typed, fill_rgb_plane_floats,
    },
    recipe::FilmRecipe,
    tiling::LutSliceKey,
};

/// Maximum number of uploaded 3D LUT buffers retained in memory cache.
const MAX_CACHED_LUTS: usize = 16;

/// Largest scratch pool (`640 × 480`) kept alive between top-level calls on software adapters or
/// tests so host Mesa Lavapipe test suites release multi-megabyte tiled scratch buffers immediately
/// and stay comfortably below `< 1 GB` Peak RSS.
pub(super) const MAX_RETAINED_SCRATCH_PIXELS: usize = 640 * 480;

/// Largest scratch pool (`2048 × 2048` = `64 MiB`-budget padded tile) retained between calls on
/// physical hardware GPUs so consecutive `12.5 MP` / `50 MP` tiled captures reuse their tile
/// buffers and `CommandStream`s without freeing/invalidating between shots.
const MAX_RETAINED_HARDWARE_TILE_SCRATCH_PIXELS: usize = 2048 * 2048;

/// Maximum number of concurrent scratch buffer sets retained (e.g. live viewfinder + background
/// video clip development).
pub(super) const MAX_RETAINED_SCRATCH_SLOTS: usize = 2;

/// GPU copies of host LUT slices, keyed by slice identity.
pub(super) type LutBufferCache = HashMap<LutSliceKey, Arc<TypedBuffer<RgbaPixel>>>;

/// Reusable GPU storage and uniform buffers for `process`, `process_rgb`,
/// `process_padded_bayer_tile`, and `process_padded_rgb_tile` so live preview,
/// tiled development, and interactive slider scrubbing avoid per-frame/per-tile
/// `vkAllocateMemory`/`vkFreeMemory`.
pub(super) struct CachedRgbScratchBuffers {
    pub(super) capacity: usize,
    pub(super) active_spatial_scale: f32,
    pub(super) bayer_in_buf: Option<TypedBuffer<f32>>,
    pub(super) bayer_denoised_buf: Option<TypedBuffer<f32>>,
    pub(super) packed_rgb8_buf: TypedBuffer<u32>,
    pub(super) ungraded_preview_rgb8_buf: Option<TypedBuffer<u32>>,
    pub(super) intermediate_buf: TypedBuffer<RgbaPixel>,
    pub(super) output_buf: TypedBuffer<RgbaPixel>,
    pub(super) temp_blur_buf: Option<TypedBuffer<PackedHalfRgba>>,
    pub(super) blurred_buf: Option<TypedBuffer<PackedHalfRgba>>,
    pub(super) dummy_blurred_buf: TypedBuffer<PackedHalfRgba>,
    pub(super) guided_dehaze: Option<CachedGuidedDehazeScratch>,
    pub(super) pyramid: Option<CachedMultiscalePyramidScratch>,
    pub(super) local_laplacian: Option<CachedLocalLaplacianScratch>,
    pub(super) advanced_color: Option<CachedAdvancedColorScratch>,
    pub(super) last_uniforms: FilmSimUniforms,
    pub(super) film_sim_uniforms: TypedBuffer<FilmSimUniforms>,
}

/// RAII guard that invalidates pooled [`CommandStream`]s on error unwind / early return when a
/// previously-pooled scratch set is dropped mid-reallocation (`ABA` descriptor safety).
pub(super) struct InvalidateStreamsOnError<'a> {
    pipeline: &'a FilmicComputePipeline,
    armed: bool,
}

impl<'a> InvalidateStreamsOnError<'a> {
    pub(super) const fn armed(pipeline: &'a FilmicComputePipeline) -> Self {
        Self {
            pipeline,
            armed: true,
        }
    }

    pub(super) const fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for InvalidateStreamsOnError<'_> {
    fn drop(&mut self) {
        if self.armed {
            self.pipeline.invalidate_command_streams();
        }
    }
}

/// RAII checkout guard for [`CachedRgbScratchBuffers`]: on drop (normal completion or any `?`
/// early return), returns the buffers to the pool or invalidates pooled [`CommandStream`]s if
/// evicted, preventing stale bind-group entries from surviving freed buffer handles.
pub(super) struct CheckedOutRgbScratch<'a> {
    pipeline: &'a FilmicComputePipeline,
    inner: Option<CachedRgbScratchBuffers>,
}

impl<'a> CheckedOutRgbScratch<'a> {
    pub(super) const fn new(
        pipeline: &'a FilmicComputePipeline,
        scratch: CachedRgbScratchBuffers,
    ) -> Self {
        Self {
            pipeline,
            inner: Some(scratch),
        }
    }
}

impl std::ops::Deref for CheckedOutRgbScratch<'_> {
    type Target = CachedRgbScratchBuffers;

    #[inline]
    fn deref(&self) -> &Self::Target {
        match &self.inner {
            Some(inner) => inner,
            None => unreachable!("CheckedOutRgbScratch accessed after drop"),
        }
    }
}

impl std::ops::DerefMut for CheckedOutRgbScratch<'_> {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        match &mut self.inner {
            Some(inner) => inner,
            None => unreachable!("CheckedOutRgbScratch accessed after drop"),
        }
    }
}

impl Drop for CheckedOutRgbScratch<'_> {
    fn drop(&mut self) {
        if let Some(scratch) = self.inner.take() {
            self.pipeline.return_scratch_buffers_inner(scratch);
        }
    }
}

/// RAII checkout guard for a cached custom 3D LUT GPU buffer: on drop (normal completion or any
/// `?` early return), releases the `Arc` through [`FilmicComputePipeline::release_lut_ref`] so
/// dropping a final evicted reference always invalidates pooled [`CommandStream`]s.
pub(super) struct CheckedOutLutRef<'a> {
    pipeline: &'a FilmicComputePipeline,
    buf: Option<Arc<TypedBuffer<RgbaPixel>>>,
}

impl<'a> CheckedOutLutRef<'a> {
    pub(super) const fn new(
        pipeline: &'a FilmicComputePipeline,
        buf: Option<Arc<TypedBuffer<RgbaPixel>>>,
    ) -> Self {
        Self { pipeline, buf }
    }

    pub(super) fn as_deref(&self) -> Option<&TypedBuffer<RgbaPixel>> {
        self.buf.as_deref()
    }
}

impl Drop for CheckedOutLutRef<'_> {
    fn drop(&mut self) {
        self.pipeline.release_lut_ref(self.buf.take());
    }
}

/// Whether the two-pass separable Gaussian blur stage (used by anamorphic streak flares) is active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HalationBlurPass {
    Disabled,
    Enabled,
}

impl HalationBlurPass {
    #[inline]
    pub(super) fn from_recipe(recipe: &FilmRecipe) -> Self {
        if recipe.flare_anamorphic_streak > 0.0
            || recipe.diffusion_amount > crate::color_science::LENS_OPTICS_EPSILON
            || recipe.has_active_legacy_dehaze()
        {
            Self::Enabled
        } else {
            Self::Disabled
        }
    }

    #[inline]
    pub(super) const fn is_enabled(self) -> bool {
        matches!(self, Self::Enabled)
    }
}

/// Whether the pre-demosaic Bayer NLM/bilateral denoise stage is active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BayerDenoisePass {
    Disabled,
    Enabled,
}

impl BayerDenoisePass {
    #[inline]
    pub(super) fn from_recipe(recipe: &FilmRecipe) -> Self {
        if recipe.denoise_luma > 0.0 || recipe.denoise_chroma > 0.0 {
            Self::Enabled
        } else {
            Self::Disabled
        }
    }

    #[inline]
    pub(super) const fn is_enabled(self) -> bool {
        matches!(self, Self::Enabled)
    }
}

/// Strongly-typed configuration for uploading a raw Bayer buffer into pooled GPU scratch storage.
#[derive(Clone, Copy)]
pub(super) struct BayerScratchSpec<'a> {
    pub(super) raw_bytes: &'a [u8],
    pub(super) pixel_count: usize,
    pub(super) alloc_pixels: usize,
    pub(super) depth: BayerSampleDepth,
    pub(super) denoise: BayerDenoisePass,
    pub(super) blur: HalationBlurPass,
    pub(super) uniforms: FilmSimUniforms,
}

/// Kernel variant selected for [`ScratchGradeDispatch`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum GradeKernelMode {
    /// Full specialized capture shader (`PREVIEW = false`): 5×5 patch NLM, 3-octave grain, PCHIP LUT.
    #[default]
    CaptureSpecialized,
    /// Live-viewfinder-matched fast video shader (`PREVIEW = true`, `BUFFER_MODE = true`):
    /// 3×3 bilateral, 2-octave integer-hash grain, 0-`pow()` Selwyn curve, tetrahedral LUT.
    VideoFast,
}

pub(super) struct ScratchGradeDispatch<'a> {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) src_dims: (u32, u32),
    pub(super) recipe: &'a FilmRecipe,
    pub(super) lut_floats: Option<&'a [f32]>,
    pub(super) pc: &'a PushConstants,
    pub(super) blur: HalationBlurPass,
    pub(super) scratch: &'a CachedRgbScratchBuffers,
    pub(super) kernel_mode: GradeKernelMode,
}

impl FilmicComputePipeline {
    pub(super) fn get_or_upload_lut_buffer(
        &self,
        data: &[f32],
    ) -> Result<Arc<TypedBuffer<RgbaPixel>>> {
        let key = LutSliceKey::of(data);
        if let Ok(cache) = self.lut_buffer_cache.read()
            && let Some(buf) = cache.get(&key)
        {
            return Ok(Arc::clone(buf));
        }
        let mut cache = self
            .lut_buffer_cache
            .write()
            .map_err(|e| DeviceError::Backend {
                message: format!("LUT buffer cache lock poisoned: {e}"),
            })?;
        if let Some(buf) = cache.get(&key) {
            return Ok(Arc::clone(buf));
        }
        let vec4_slice: &[RgbaPixel] =
            bytemuck::try_cast_slice(data).map_err(|e| DeviceError::Backend {
                message: format!("Invalid LUT slice alignment/size for RgbaPixel: {e}"),
            })?;
        if infer_lut_dim_from_rgba_floats(data).is_none() {
            return Err(DeviceError::Backend {
                message: format!(
                    "Invalid 3D LUT entry count: {} texels is not an exact N^3 cube in [2^3, 128^3]",
                    vec4_slice.len()
                ),
            });
        }
        let uploaded = Arc::new(TypedBuffer::<RgbaPixel>::storage_from(
            &self.device,
            vec4_slice,
        )?);
        let evicted_luts = cache.len() >= MAX_CACHED_LUTS;
        if evicted_luts {
            cache.clear();
        }
        cache.insert(key, Arc::clone(&uploaded));
        drop(cache);
        if evicted_luts {
            self.invalidate_command_streams();
        }
        Ok(uploaded)
    }

    fn validate_optional_lut_texels(lut_floats: Option<&[f32]>) -> Result<&[RgbaPixel]> {
        let Some(data) = lut_floats else {
            return Ok(&[]);
        };
        let slice: &[RgbaPixel] =
            bytemuck::try_cast_slice(data).map_err(|e| DeviceError::Backend {
                message: format!("Invalid LUT slice alignment/size for RgbaPixel: {e}"),
            })?;
        if infer_lut_dim_from_rgba_floats(data).is_none() {
            return Err(DeviceError::Backend {
                message: format!(
                    "Invalid 3D LUT entry count: {} texels is not an exact N^3 cube in [2^3, 128^3]",
                    slice.len()
                ),
            });
        }
        Ok(slice)
    }

    pub(super) fn get_or_upload_lut_with_tails_buffer(
        &self,
        lut_floats: Option<&[f32]>,
        curves: Option<&crate::recipe::ColorCurvesConfig>,
        spectral_41band: Option<&SpectralEnlargerConfig>,
    ) -> Result<Arc<TypedBuffer<RgbaPixel>>> {
        const CURVES_HASH_ROTATE: u32 = 17;
        const SPECTRAL_HASH_ROTATE: u32 = 31;
        const CURVES_KEY_ADDR_TAG: usize = 1;
        const SPECTRAL_KEY_ADDR_TAG: usize = 2;
        let packed_curves = curves.map(PackedColorCurvesLut::bake);
        let curves_texels = usize::from(packed_curves.is_some()) * PACKED_COLOR_CURVES_LUT_LEN;
        let spectral_texels = spectral_41band.map_or(0, |cfg| {
            if cfg.print_paper.is_direct_scan() {
                SPECTRAL_41BAND_NEG_ONLY_VEC4S
            } else {
                SPECTRAL_41BAND_FULL_VEC4S
            }
        });
        let tail_floats = (curves_texels + spectral_texels) * RGBA_CHANNELS;
        let mut tail_hash: u64 = 0;
        let mut addr_tag: usize = 0;
        if let Some(ref pc) = packed_curves {
            tail_hash ^= pc.content_hash().rotate_left(CURVES_HASH_ROTATE);
            addr_tag |= CURVES_KEY_ADDR_TAG;
        }
        if let Some(cfg) = spectral_41band {
            tail_hash ^= spectral_41band_gpu_tail_key(cfg).rotate_left(SPECTRAL_HASH_ROTATE);
            addr_tag |= SPECTRAL_KEY_ADDR_TAG;
        }
        let key = lut_floats.map_or(
            LutSliceKey {
                address: addr_tag,
                len: tail_floats,
                sample_hash: tail_hash,
            },
            |data| {
                let base = LutSliceKey::of(data);
                LutSliceKey {
                    address: base.address ^ addr_tag,
                    len: data.len().saturating_add(tail_floats),
                    sample_hash: base.sample_hash ^ tail_hash,
                }
            },
        );
        if let Ok(cache) = self.lut_buffer_cache.read()
            && let Some(buf) = cache.get(&key)
        {
            return Ok(Arc::clone(buf));
        }
        let mut cache = self
            .lut_buffer_cache
            .write()
            .map_err(|e| DeviceError::Backend {
                message: format!("LUT buffer cache lock poisoned: {e}"),
            })?;
        if let Some(buf) = cache.get(&key) {
            return Ok(Arc::clone(buf));
        }
        let lut_texels = Self::validate_optional_lut_texels(lut_floats)?;
        let packed_spectral = spectral_41band.map(pack_spectral_41band_gpu_tail);
        let total_texels =
            lut_texels.len() + curves_texels + packed_spectral.as_ref().map_or(0, Vec::len);
        let uploaded = Arc::new(TypedBuffer::<RgbaPixel>::storage_with(
            &self.device,
            total_texels,
            |dst| {
                let mut cursor = 0;
                if !lut_texels.is_empty() {
                    dst[..lut_texels.len()].copy_from_slice(lut_texels);
                    cursor += lut_texels.len();
                }
                if let Some(ref pc) = packed_curves {
                    dst[cursor..cursor + PACKED_COLOR_CURVES_LUT_LEN]
                        .copy_from_slice(pc.entries.as_slice());
                    cursor += PACKED_COLOR_CURVES_LUT_LEN;
                }
                if let Some(ref ps) = packed_spectral {
                    dst[cursor..cursor + ps.len()].copy_from_slice(ps.as_slice());
                }
            },
        )?);
        let evicted_luts = cache.len() >= MAX_CACHED_LUTS;
        if evicted_luts {
            cache.clear();
        }
        cache.insert(key, Arc::clone(&uploaded));
        drop(cache);
        if evicted_luts {
            self.invalidate_command_streams();
        }
        Ok(uploaded)
    }

    pub(super) fn resolve_lut_and_curves_buffer(
        &self,
        lut_floats: Option<&[f32]>,
        recipe: &FilmRecipe,
    ) -> Result<Option<Arc<TypedBuffer<RgbaPixel>>>> {
        let active_curves = recipe
            .color_curves
            .as_ref()
            .filter(|curves| curves.has_active_tone_curves() || curves.has_active_chroma_curves());
        let active_spectral = recipe
            .spectral_emulsion_mode
            .is_full_spectral_41band()
            .then(|| recipe.effective_spectral_enlarger_config());
        if active_curves.is_some() || active_spectral.is_some() {
            return self
                .get_or_upload_lut_with_tails_buffer(
                    lut_floats,
                    active_curves,
                    active_spectral.as_ref(),
                )
                .map(Some);
        }
        match lut_floats {
            Some(data) => self.get_or_upload_lut_buffer(data).map(Some),
            None => Ok(None),
        }
    }

    /// Drops an optional LUT buffer reference obtained for a single submission, invalidating
    /// pooled [`CommandStream`]s if a concurrent LUT cache eviction made this the final `Arc`.
    fn release_lut_ref(&self, lut_buf: Option<Arc<TypedBuffer<RgbaPixel>>>) {
        if let Some(arc) = lut_buf {
            let is_final_ref = Arc::strong_count(&arc) == 1;
            drop(arc);
            if is_final_ref {
                self.invalidate_command_streams();
            }
        }
    }

    /// Maximum scratch capacity (in pixels) retained across top-level calls on `self.device` when
    /// no [`super::ScratchRetentionGuard`] or [`super::PipelineScratchRetentionGuard`] is active.
    ///
    /// Mobile (`Android` / `iOS`) caps idle retention to `MAX_RETAINED_SCRATCH_PIXELS` (`640×480`)
    /// so `1080p` video/photo dispatches never permanently pin hundreds of megabytes of `RGBA32F`
    /// scratch + pyramid buffers in `GL mtrack` between jobs while multi-frame clip sessions retain
    /// their `1080p` buffers hot via [`super::ScratchRetentionGuard`].
    #[must_use]
    pub fn max_retained_scratch_pixels(&self) -> usize {
        if !cfg!(test)
            && !cfg!(any(target_os = "android", target_os = "ios"))
            && crate::pipeline::grading::is_hardware_gpu_device(self.device.as_ref())
        {
            MAX_RETAINED_HARDWARE_TILE_SCRATCH_PIXELS
        } else {
            MAX_RETAINED_SCRATCH_PIXELS
        }
    }

    /// Releases any cached scratch buffers that grew beyond [`Self::max_retained_scratch_pixels`]
    /// (e.g. after a tiled high-MP job), unless an active clip session (`VideoDevelopSession`)
    /// holds a scratch-retention guard to avoid per-frame reallocation churn.
    pub fn trim_scratch_buffers(&self) {
        if self.should_defer_scratch_trim() {
            return;
        }
        let max_retained = self.max_retained_scratch_pixels();
        let dropped = {
            let mut guard = self
                .rgb_scratch_buffers
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let before = guard.len();
            guard.retain(|scratch| scratch.capacity <= max_retained);
            guard.len() < before
        };
        let trimmed_vst = self.trim_vst_scratch();
        let trimmed_gd = self.trim_guided_dehaze_scratch();
        let trimmed_pyr = self.trim_pyramid_scratch();
        let trimmed_llap = self.trim_local_laplacian_scratch();
        let trimmed_scopes = self.trim_scopes_scratch();
        let trimmed_p010 = self.trim_p010_upload_scratch();
        let trimmed_pregrade = self.trim_pregrade_tile_scratch();
        let trimmed_arena = self.trim_transient_arena();
        if dropped
            || trimmed_vst
            || trimmed_gd
            || trimmed_pyr
            || trimmed_llap
            || trimmed_scopes
            || trimmed_p010
            || trimmed_pregrade
            || trimmed_arena
        {
            self.invalidate_command_streams();
        }
        let _flushed = self.flush_pipeline_cache_if_dirty();
    }

    /// Trims retained GPU scratch pools when a single untiled frame exceeded
    /// [`Self::max_retained_scratch_pixels`] (e.g. 1440p / 4K dispatches within the single-binding limit).
    pub(crate) fn trim_scratch_if_oversized(&self, pixel_count: usize) {
        if pixel_count > self.max_retained_scratch_pixels() {
            self.trim_scratch_buffers();
        }
    }

    #[cfg(test)]
    pub(crate) fn retained_rgb_scratch_max_capacity_for_test(&self) -> usize {
        self.retained_rgb_scratch_max_capacity()
    }

    /// Returns `scratch` to the pool (explicitly disarming the RAII checkout guard).
    pub(super) fn return_scratch_buffers(&self, mut scratch: CheckedOutRgbScratch<'_>) {
        if let Some(inner) = scratch.inner.take() {
            self.return_scratch_buffers_inner(inner);
        }
    }

    /// Returns `scratch` to the pool: kept while a slot is free, else it replaces the smallest
    /// retained set when larger (so live preview and a background develop each keep theirs).
    fn return_scratch_buffers_inner(&self, scratch: CachedRgbScratchBuffers) {
        let dropped = {
            let mut guard = self
                .rgb_scratch_buffers
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if guard.len() < MAX_RETAINED_SCRATCH_SLOTS {
                guard.push(scratch);
                false
            } else {
                if let Some(min_slot) = guard.iter_mut().min_by_key(|s| s.capacity)
                    && scratch.capacity > min_slot.capacity
                {
                    *min_slot = scratch;
                }
                true
            }
        };
        if dropped {
            self.invalidate_command_streams();
        }
    }

    pub(super) fn acquire_or_grow_scratch(
        &self,
        pixel_count: usize,
        blur: HalationBlurPass,
        uniforms: FilmSimUniforms,
    ) -> Result<CheckedOutRgbScratch<'_>> {
        // Declared before `taken` so on any mid-growth/write error `taken` drops first (freeing
        // old device buffers) and then `err_inv` invalidates pooled CommandStreams.
        let mut err_inv = InvalidateStreamsOnError::armed(self);
        let taken = {
            let mut guard = self
                .rgb_scratch_buffers
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            // Smallest set that fits, else the largest one (grown below).
            let best_idx = guard
                .iter()
                .enumerate()
                .filter(|(_, s)| s.capacity >= pixel_count)
                .min_by_key(|(_, s)| s.capacity)
                .map(|(idx, _)| idx)
                .or_else(|| {
                    guard
                        .iter()
                        .enumerate()
                        .max_by_key(|(_, s)| s.capacity)
                        .map(|(idx, _)| idx)
                });
            best_idx.map(|idx| guard.swap_remove(idx))
        };

        let packed_words = Rgb8CodecPushConstants::packed_word_count(pixel_count);
        let mut scratch = if let Some(mut existing) = taken {
            if existing.capacity < pixel_count {
                // Invalidate before and after freeing old buffers so neither mid-growth OOM
                // returns nor newly allocated replacements can hit stale cached descriptors.
                self.invalidate_command_streams();
                existing.bayer_in_buf = None;
                existing.bayer_denoised_buf = None;
                existing.ungraded_preview_rgb8_buf = None;
                existing.temp_blur_buf = None;
                existing.blurred_buf = None;
                existing.guided_dehaze = None;
                existing.pyramid = None;
                existing.local_laplacian = None;
                existing.packed_rgb8_buf = TypedBuffer::<u32>::storage(&self.device, packed_words)?;
                existing.intermediate_buf =
                    TypedBuffer::<RgbaPixel>::storage(&self.device, pixel_count)?;
                existing.output_buf = TypedBuffer::<RgbaPixel>::storage(&self.device, pixel_count)?;
                existing.capacity = pixel_count;
                self.invalidate_command_streams();
            }
            existing.active_spatial_scale = uniforms.spatial_scale;
            existing.last_uniforms = uniforms;
            existing.film_sim_uniforms.write(&[uniforms])?;
            existing
        } else {
            let packed_rgb8_buf = TypedBuffer::<u32>::storage(&self.device, packed_words)?;
            let intermediate_buf = TypedBuffer::<RgbaPixel>::storage(&self.device, pixel_count)?;
            let output_buf = TypedBuffer::<RgbaPixel>::storage(&self.device, pixel_count)?;
            let dummy_blurred_buf = TypedBuffer::<PackedHalfRgba>::storage(&self.device, 1)?;
            let film_sim_uniforms =
                TypedBuffer::<FilmSimUniforms>::uniform_from(&self.device, &[uniforms])?;
            CachedRgbScratchBuffers {
                capacity: pixel_count,
                active_spatial_scale: uniforms.spatial_scale,
                bayer_in_buf: None,
                bayer_denoised_buf: None,
                packed_rgb8_buf,
                ungraded_preview_rgb8_buf: None,
                intermediate_buf,
                output_buf,
                temp_blur_buf: None,
                blurred_buf: None,
                dummy_blurred_buf,
                guided_dehaze: None,
                pyramid: None,
                local_laplacian: None,
                advanced_color: None,
                last_uniforms: uniforms,
                film_sim_uniforms,
            }
        };

        if blur.is_enabled() && (scratch.temp_blur_buf.is_none() || scratch.blurred_buf.is_none()) {
            scratch.temp_blur_buf = Some(TypedBuffer::<PackedHalfRgba>::storage(
                &self.device,
                scratch.capacity,
            )?);
            scratch.blurred_buf = Some(TypedBuffer::<PackedHalfRgba>::storage(
                &self.device,
                scratch.capacity,
            )?);
        }
        err_inv.disarm();
        Ok(CheckedOutRgbScratch::new(self, scratch))
    }

    pub(super) fn acquire_or_create_bayer_scratch(
        &self,
        spec: &BayerScratchSpec<'_>,
    ) -> Result<CheckedOutRgbScratch<'_>> {
        let alloc = spec.alloc_pixels.max(spec.pixel_count);
        let mut scratch = self.acquire_or_grow_scratch(alloc, spec.blur, spec.uniforms)?;
        if let Some(ref bayer_in) = scratch.bayer_in_buf {
            bayer_in.with_mut_slice(|dst| {
                fill_bayer_floats_typed(&mut dst[..spec.pixel_count], spec.raw_bytes, spec.depth);
            })?;
        } else {
            let capacity = scratch.capacity;
            scratch.bayer_in_buf = Some(TypedBuffer::<f32>::storage_with(
                &self.device,
                capacity,
                |dst| {
                    fill_bayer_floats_typed(
                        &mut dst[..spec.pixel_count],
                        spec.raw_bytes,
                        spec.depth,
                    );
                },
            )?);
        }
        if spec.denoise.is_enabled() && scratch.bayer_denoised_buf.is_none() {
            scratch.bayer_denoised_buf =
                Some(TypedBuffer::<f32>::storage(&self.device, scratch.capacity)?);
        }
        Ok(scratch)
    }

    pub(super) fn acquire_or_create_rgb_scratch(
        &self,
        rgb_bytes: &[u8],
        src_pixels: usize,
        alloc_pixels: usize,
        blur: HalationBlurPass,
        uniforms: FilmSimUniforms,
    ) -> Result<CheckedOutRgbScratch<'_>> {
        let scratch = self.acquire_or_grow_scratch(alloc_pixels.max(src_pixels), blur, uniforms)?;
        let byte_len = src_pixels.saturating_mul(RGB_CHANNELS);
        scratch
            .packed_rgb8_buf
            .write_bytes(&rgb_bytes[..byte_len])?;
        Ok(scratch)
    }

    pub(super) fn record_rgb8_unpack(
        &self,
        stream: &mut CommandStream,
        pixel_count: usize,
        scratch: &CachedRgbScratchBuffers,
    ) -> Result<()> {
        let (codec_pc, codec_grid) = Rgb8CodecPushConstants::unpack(pixel_count);
        stream.dispatch_pushed(
            self.kernels.rgb8_codec.as_ref(),
            codec_grid,
            &[&scratch.packed_rgb8_buf, &scratch.intermediate_buf],
            &codec_pc,
        )?;
        stream.barrier_compute()
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "non-negative tile_offset_x/y (< 65536) fit losslessly in u32"
    )]
    pub(super) fn record_rgb8_pack_dithered(
        &self,
        stream: &mut CommandStream,
        width: u32,
        height: u32,
        scratch: &CachedRgbScratchBuffers,
    ) -> Result<()> {
        stream.barrier_compute()?;
        let off_x = scratch.last_uniforms.tile_offset_x.max(0.0).round() as u32;
        let off_y = scratch.last_uniforms.tile_offset_y.max(0.0).round() as u32;
        let (codec_pc, codec_grid) =
            Rgb8CodecPushConstants::pack_dithered(width, height, off_x, off_y);
        stream.dispatch_pushed(
            self.kernels.rgb8_codec.as_ref(),
            codec_grid,
            &[&scratch.packed_rgb8_buf, &scratch.output_buf],
            &codec_pc,
        )
    }

    /// Quantizes and packs an `RGBA32F` host slice (`width × height`) into 8-bit `RGB8` on the GPU
    /// using `rgb8_codec.tmpl.wgsl` (`MODE_PACK_DITHERED`, 1-LSB 3-channel Roberts R2-TPDF dither).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/slice lengths are invalid or GPU execution fails.
    pub fn gpu_pack_rgba_f32_to_rgb8_dithered(
        &self,
        src_rgba: &[RgbaPixel],
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>> {
        Self::ensure_positive_dimensions(width, height)?;
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        if src_rgba.len() < pixel_count {
            return Err(DeviceError::Backend {
                message: format!(
                    "RGBA32F slice too small for {width}x{height}: got {}, need {pixel_count}",
                    src_rgba.len()
                ),
            });
        }
        let scratch = self.acquire_or_grow_scratch(
            pixel_count,
            HalationBlurPass::Disabled,
            FilmSimUniforms::default(),
        )?;
        scratch.output_buf.write(&src_rgba[..pixel_count])?;
        let mut stream = self.acquire_recording_stream()?;
        let (codec_pc, codec_grid) = Rgb8CodecPushConstants::pack_dithered(width, height, 0, 0);
        stream.dispatch_pushed(
            self.kernels.rgb8_codec.as_ref(),
            codec_grid,
            &[&scratch.packed_rgb8_buf, &scratch.output_buf],
            &codec_pc,
        )?;
        self.submit_and_return_stream(stream)?;
        let out = self.readback_and_return_scratch(scratch, pixel_count);
        self.trim_scratch_if_oversized(pixel_count);
        out
    }

    pub(super) fn acquire_or_create_float_plane_scratch(
        &self,
        rgb_plane: &[[f32; 3]],
        src_pixels: usize,
        alloc_pixels: usize,
        blur: HalationBlurPass,
        uniforms: FilmSimUniforms,
    ) -> Result<CheckedOutRgbScratch<'_>> {
        let scratch = self.acquire_or_grow_scratch(alloc_pixels.max(src_pixels), blur, uniforms)?;
        scratch.intermediate_buf.with_mut_slice(|dst| {
            fill_rgb_plane_floats(&mut dst[..src_pixels], &rgb_plane[..src_pixels]);
        })?;
        Ok(scratch)
    }

    pub(super) fn prepare_pyramid_scratch_if_needed(
        &self,
        scratch: &mut CachedRgbScratchBuffers,
        src_dims: (u32, u32),
        recipe: &FilmRecipe,
    ) -> Result<()> {
        const GRAIN_SEED_LOW16_MASK: u32 = 0x0000_FFFF;
        let u = scratch.last_uniforms;
        let (src_origin, full_dims) = extract_stage_geometry(&u, src_dims);
        let full_le = if u.packed_full_dims != 0 {
            full_dims.0.max(full_dims.1)
        } else {
            0
        };
        let is_rec2020 = u.working_space_mode >= 0.5;
        let mut rem_neg = u.negative_scan_config();
        let mut neg_handled = false;

        let dehaze_cfg = GuidedDehazeStageConfig::from_recipe(
            recipe,
            src_origin,
            full_dims,
            rem_neg,
            active_tiled_airlight_override(),
        );
        if self.prepare_guided_dehaze_scratch_slot(
            &mut scratch.guided_dehaze,
            src_dims,
            &dehaze_cfg,
        )? {
            neg_handled = true;
            rem_neg = NegativeScanConfig::DISABLED;
        }

        let pyr_cfg = MultiscalePyramidConfig::from_resolved_parts(
            recipe,
            [u.halation_tint_r, u.halation_tint_g, u.halation_tint_b],
            (u.noise_a, u.noise_b),
            is_rec2020,
            u.spatial_scale,
        )
        .with_full_long_edge_px(full_le)
        .with_film_gauge_mm(u.film_gauge_mm)
        .with_negative_scan(rem_neg);
        if pyr_cfg.is_active() {
            let _validated_pixels = Self::calculate_pixel_count(src_dims.0, src_dims.1)?;
            if let Some(ref mut pyr) = scratch.pyramid {
                if pyr.needs_growth_for_dims(src_dims) {
                    self.invalidate_command_streams();
                    if pyr.ensure_dims_capacity(&self.device, src_dims)? {
                        self.invalidate_command_streams();
                    }
                }
            } else {
                scratch.pyramid = Some(CachedMultiscalePyramidScratch::allocate_for_dims(
                    &self.device,
                    src_dims,
                )?);
            }
            if let Some(ref mut pyr) = scratch.pyramid {
                if pyr.ensure_mist_capacity_if_needed(&self.device, &pyr_cfg)? {
                    self.invalidate_command_streams();
                }
                pyr.write_pass_uniforms(src_dims, &pyr_cfg)?;
                if pyr.neg_scan_applied {
                    neg_handled = true;
                    rem_neg = NegativeScanConfig::DISABLED;
                }
            }
        }

        let llap_cfg = LocalLaplacianStageConfig::from_recipe(recipe, is_rec2020, rem_neg);
        if self.prepare_local_laplacian_scratch_slot(
            &mut scratch.local_laplacian,
            src_dims,
            &llap_cfg,
        )? {
            neg_handled = true;
        }

        if self.prepare_advanced_color_scratch_slot(
            &mut scratch.advanced_color,
            src_dims,
            recipe,
        )? {
            self.invalidate_command_streams();
        }
        if neg_handled || recipe.has_active_guided_dehaze() {
            let mut updated_u = if neg_handled {
                u.without_negative_scan_bit()
            } else {
                u
            };
            if recipe.has_active_guided_dehaze() {
                updated_u.grain_seed_override &= GRAIN_SEED_LOW16_MASK;
            }
            scratch.film_sim_uniforms.write(&[updated_u])?;
            scratch.last_uniforms = updated_u;
        }
        Ok(())
    }
}
