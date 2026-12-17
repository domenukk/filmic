//! Cross-platform `FilmicComputePipeline` (`ComputeDevice` buffer mode) image and video pipeline.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicBool, AtomicU64, AtomicUsize},
    },
};

use gpu_compute::{CommandStream, ComputeDevice, ComputeKernel, DeviceError, Result, TypedBuffer};

pub use self::scene_linear_stage_tiles::{XTRANS_STRIP_ROW_ALIGN_PX, XTRANS_TILE_HALO_PX};
pub use crate::tiling::{TileGridPlan, TileRect, plan_tiles_from_binding_limit};
use crate::{
    constants::{BYTES_PER_U16, DEFAULT_LUT_DIM_U8, DEFAULT_LUT_ENTRIES, RGB_CHANNELS, Stopwatch},
    gpu_compute_kernels::{
        BLUR_HALO_RADIUS, BayerSampleDepth, DEMOSAIC_HALO_RADIUS, DENOISE_HALO_RADIUS,
        FilmSimUniforms, FilmicKernels, GRADE_HALO_RADIUS, OPAQUE_ALPHA, PipelineKey, RgbaPixel,
        TOTAL_PIPELINE_HALO_RADIUS, create_push_constants, rgba_f32_to_srgb8,
        rgba_f32_to_srgb8_into,
    },
    recipe::FilmRecipe,
    tiling::requires_tiling,
};

mod advanced_color_gpu;
mod arena;
mod burst_and_mosaic_gpu;
mod downsample;
mod downsample_cpu;
mod exposure_match;
mod float_and_demosaic;
mod guided_dehaze;
mod hlrecon_pyramid_gpu;
mod local_laplacian;
mod multiscale_pyramid;
mod p010_video;
mod rgb_pipeline;
mod scene_linear;
mod scene_linear_raw;
pub(crate) mod scene_linear_stage_tiles;
mod scene_linear_tiled;
mod scopes_gpu;
mod scratch;
mod scratch_passes;
mod scratch_retention;
mod stage3_warp;
mod vst_wavelet;

pub use advanced_color_gpu::{
    ADVANCED_COLOR_HEADER_VEC4S, ADVANCED_COLOR_SLICE_VEC4S, INACTIVE_ADVANCED_COLOR_WORDS,
    pack_advanced_color_words,
};
pub use arena::{
    ArenaBufferKind, GpuPassTimingRecord, PackedIntermediateVramReport, PipelineTimingSnapshot,
    TimingSource, packed_intermediate_bytes_for_dims, packed_intermediate_vram_report,
    unpacked_intermediate_bytes_for_dims,
};
pub use downsample::{
    FusedBayerFinishOutput, FusedBayerFinishSpec, PreviewDownsamplePushConstants,
};
pub use downsample_cpu::{
    DownsampleCrop, DownsampleCropOrientSpec, DownsampleDims, ORIENT_BOTTOM_LEFT,
    ORIENT_BOTTOM_RIGHT, ORIENT_LEFT_BOTTOM, ORIENT_LEFT_TOP, ORIENT_RIGHT_BOTTOM,
    ORIENT_RIGHT_TOP, ORIENT_TOP_LEFT, ORIENT_TOP_RIGHT, cpu_downsample_float_plane_to_rgb8,
    cpu_downsample_rgb8_to_rgb8, cpu_downsample_rgba_f32_to_rgb8,
};
pub use exposure_match::{ExposureProbeSummary, ResidentExposureMatchSession};
pub use p010_video::{P010ChromaLayout, P010VideoFrameInput};
pub use rgb_pipeline::{
    DEFAULT_SCRUBBING_LOD_DIVISOR, InteractiveLodMode, MAX_INTERACTIVE_LOD_DIVISOR,
    MIN_INTERACTIVE_LOD_DIVISOR, RgbVideoNv12Target, resolve_interactive_preview_dims,
};
pub use scene_linear::SceneLinearBayerInput;
pub use scopes_gpu::ScopesAccumulatePushConstants;
pub(crate) use scratch::GradeKernelMode;
use scratch::{
    BayerDenoisePass, BayerScratchSpec, CachedRgbScratchBuffers, CheckedOutRgbScratch,
    HalationBlurPass, LutBufferCache, ScratchGradeDispatch,
};
pub use scratch_retention::{
    PipelineScratchRetentionGuard, ScratchRetentionGuard, active_scratch_retention_sessions,
    set_external_scratch_retention_active,
};
pub use stage3_warp::Stage3WarpDispatchSpec;

/// A [`CommandStream`] checked out from [`FilmicComputePipeline`]'s stream pool tagged with the
/// invalidation epoch observed at checkout.
///
/// If [`FilmicComputePipeline::invalidate_command_streams`] runs while this stream is checked out,
/// returning it drops the stream instead of re-pooling its potentially stale descriptor/bind-group
/// cache.
pub(crate) struct PooledCommandStream {
    pub(crate) stream: CommandStream,
    pub(crate) epoch: u64,
}

impl std::ops::Deref for PooledCommandStream {
    type Target = CommandStream;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.stream
    }
}

impl std::ops::DerefMut for PooledCommandStream {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.stream
    }
}

struct SpecializedKernelSlot {
    ready: std::sync::OnceLock<Arc<dyn ComputeKernel>>,
    compile_lock: Mutex<()>,
}

impl SpecializedKernelSlot {
    fn new() -> Self {
        Self {
            ready: std::sync::OnceLock::new(),
            compile_lock: Mutex::new(()),
        }
    }
}

/// Cross-platform GPU image processing pipeline executing on any [`gpu_compute::ComputeDevice`]
/// (`Vulkan`, `WgpuDevice` on `wasm32-unknown-unknown`, etc.) via `BUFFER_MODE = true` shaders.
pub struct FilmicComputePipeline {
    pub(crate) device: Arc<dyn ComputeDevice>,
    pub(crate) kernels: FilmicKernels,
    pub(super) fallback_lut_buf: Arc<TypedBuffer<RgbaPixel>>,
    specialized_kernels: RwLock<HashMap<PipelineKey, Arc<SpecializedKernelSlot>>>,
    specialized_preview_kernels: RwLock<HashMap<PipelineKey, Arc<SpecializedKernelSlot>>>,
    lut_buffer_cache: RwLock<LutBufferCache>,
    rgb_scratch_buffers: Mutex<Vec<CachedRgbScratchBuffers>>,
    command_streams: Mutex<Vec<CommandStream>>,
    pub(crate) vst_wavelet_scratch: Mutex<Option<vst_wavelet::CachedVstWaveletScratch>>,
    pub(crate) multiscale_pyramid_scratch:
        Mutex<Option<multiscale_pyramid::CachedMultiscalePyramidScratch>>,
    pub(crate) guided_dehaze_kernels: guided_dehaze::GuidedDehazeKernels,
    pub(crate) local_laplacian_kernels: local_laplacian::LocalLaplacianKernels,
    pub(crate) advanced_color_kernels: advanced_color_gpu::AdvancedColorKernels,
    pub(crate) guided_dehaze_scratch: Mutex<Option<guided_dehaze::CachedGuidedDehazeScratch>>,
    pub(crate) local_laplacian_scratch: Mutex<Option<local_laplacian::CachedLocalLaplacianScratch>>,
    pub(crate) frame_transform_scratch:
        Mutex<Option<crate::gpu_frame_transform::CachedFrameTransformBuffers>>,
    pub(crate) scopes_scratch: Mutex<Option<scopes_gpu::CachedScopesScratch>>,
    pub(crate) p010_upload_scratch: Mutex<Option<p010_video::CachedP010UploadScratch>>,
    pub(crate) pregrade_tile_scratch: Mutex<Option<scene_linear_tiled::CachedPregradeTileScratch>>,
    pub(crate) transient_arena: arena::TransientGpuBufferArena,
    pub(crate) gpu_timing_enabled: AtomicBool,
    pub(crate) last_timing_snapshot: Mutex<PipelineTimingSnapshot>,
    pub(crate) async_tile_overlaps: AtomicU64,
    pub(crate) fused_bayer_tiled_dispatches: AtomicU64,
    pub(crate) fused_xtrans_tiled_dispatches: AtomicU64,
    pub(crate) raw_ext_pipeline: std::sync::OnceLock<raw_develop::RawDevelopGpuExtPipeline>,
    pub(crate) raw_ext_compile_lock: Mutex<()>,
    pub(super) pregrade_tile_reuses: AtomicU64,
    pub(super) active_scratch_retention: AtomicUsize,
    pub(super) stream_invalidations: AtomicU64,
    #[cfg(any(target_os = "android", target_os = "ios"))]
    pub(crate) gpu_submit_lock: Arc<Mutex<()>>,
}

impl std::fmt::Debug for FilmicComputePipeline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FilmicComputePipeline")
            .field("device", &self.device)
            .field("kernels", &self.kernels)
            .field("fallback_lut_buf", &self.fallback_lut_buf)
            .finish_non_exhaustive()
    }
}

impl FilmicComputePipeline {
    /// Creates and compiles a new [`FilmicComputePipeline`] on `device`.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if shader compilation or fallback LUT allocation fails on `device`.
    pub fn new(device: Arc<dyn ComputeDevice>) -> Result<Self> {
        let kernels = FilmicKernels::compile_tiered(&device, true)?;
        if let Err(err) = device.sync_pipeline_cache() {
            log::debug!("Failed to sync persistent pipeline cache after Tier-0 init: {err}");
        }
        let mut identity_lut = Vec::with_capacity(DEFAULT_LUT_ENTRIES);
        let lut_dim_u8 = DEFAULT_LUT_DIM_U8;
        let max_idx = lut_dim_u8.saturating_sub(1);
        let step = 1.0 / f32::from(max_idx);
        for b in 0..lut_dim_u8 {
            let blue = f32::from(b) * step;
            for g in 0..lut_dim_u8 {
                let green = f32::from(g) * step;
                for r in 0..lut_dim_u8 {
                    let red = f32::from(r) * step;
                    identity_lut.push([red, green, blue, OPAQUE_ALPHA]);
                }
            }
        }
        let fallback_lut_buf = Arc::new(TypedBuffer::<RgbaPixel>::storage_from(
            &device,
            &identity_lut,
        )?);
        Ok(Self {
            device,
            kernels,
            fallback_lut_buf,
            specialized_kernels: RwLock::new(HashMap::new()),
            specialized_preview_kernels: RwLock::new(HashMap::new()),
            lut_buffer_cache: RwLock::new(HashMap::new()),
            rgb_scratch_buffers: Mutex::new(Vec::with_capacity(
                scratch::MAX_RETAINED_SCRATCH_SLOTS,
            )),
            command_streams: Mutex::new(Vec::with_capacity(scratch::MAX_RETAINED_SCRATCH_SLOTS)),
            vst_wavelet_scratch: Mutex::new(None),
            multiscale_pyramid_scratch: Mutex::new(None),
            guided_dehaze_kernels: guided_dehaze::GuidedDehazeKernels::new(),
            local_laplacian_kernels: local_laplacian::LocalLaplacianKernels::new(),
            advanced_color_kernels: advanced_color_gpu::AdvancedColorKernels::new(),
            guided_dehaze_scratch: Mutex::new(None),
            local_laplacian_scratch: Mutex::new(None),
            frame_transform_scratch: Mutex::new(None),
            scopes_scratch: Mutex::new(None),
            p010_upload_scratch: Mutex::new(None),
            pregrade_tile_scratch: Mutex::new(None),
            transient_arena: arena::TransientGpuBufferArena::new(),
            gpu_timing_enabled: AtomicBool::new(false),
            last_timing_snapshot: Mutex::new(PipelineTimingSnapshot::default()),
            async_tile_overlaps: AtomicU64::new(0),
            fused_bayer_tiled_dispatches: AtomicU64::new(0),
            fused_xtrans_tiled_dispatches: AtomicU64::new(0),
            raw_ext_pipeline: std::sync::OnceLock::new(),
            raw_ext_compile_lock: Mutex::new(()),
            pregrade_tile_reuses: AtomicU64::new(0),
            active_scratch_retention: AtomicUsize::new(0),
            stream_invalidations: AtomicU64::new(0),
            #[cfg(any(target_os = "android", target_os = "ios"))]
            gpu_submit_lock: Arc::new(Mutex::new(())),
        })
    }

    /// Returns a reference to the underlying [`ComputeDevice`].
    #[must_use]
    pub fn device(&self) -> &dyn ComputeDevice {
        self.device.as_ref()
    }

    /// Returns `true` when the underlying Vulkan [`gpu_compute::vulkan::Context`] seeded its
    /// `VkPipelineCache` from a persisted on-disk cache file at initialization time.
    #[must_use]
    pub fn is_pipeline_cache_warm(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.device
                .as_any()
                .downcast_ref::<gpu_compute::vulkan::Context>()
                .is_some_and(|vk_ctx| vk_ctx.pipeline_cache_seeded_from().is_some())
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    }

    /// Returns a cloned [`Arc`] handle to the underlying [`ComputeDevice`].
    #[must_use]
    pub fn device_arc(&self) -> Arc<dyn ComputeDevice> {
        Arc::clone(&self.device)
    }

    /// Returns a reference to the compiled [`FilmicKernels`] suite on this pipeline.
    #[must_use]
    pub const fn kernels(&self) -> &FilmicKernels {
        &self.kernels
    }

    /// Effective per-dispatch storage buffer binding ceiling in bytes for `self.device`,
    /// bounded above by [`crate::constants::MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES`] (`128 MiB` =
    /// `8,388,608` `RGBA_F32` pixels) on mobile platforms (so 12 MP and 50 MP stills split into
    /// `4–6` balanced watchdog-safe tiles while 1080p stays untiled) and
    /// [`crate::constants::DESKTOP_MAX_STORAGE_BUFFER_BINDING_SIZE`] (`256 MiB`) on non-mobile
    /// adapters whose hardware limits permit it, while honoring smaller device caps.
    #[must_use]
    pub(crate) fn effective_max_storage_binding_bytes(&self) -> u64 {
        let caps = self.device.caps();
        let platform = if crate::pipeline::grading::is_hardware_gpu_device(self.device.as_ref()) {
            crate::tiling::ComputeTargetPlatform::current()
        } else {
            crate::tiling::ComputeTargetPlatform::Mobile
        };
        let base = crate::tiling::effective_storage_binding_limit_for_platform(
            caps.max_storage_buffer_range,
            caps.max_buffer_size,
            platform,
        );
        #[cfg(target_os = "android")]
        {
            crate::tiling::cap_binding_limit_for_live_viewfinder(
                base,
                platform,
                crate::workload_priority::is_live_viewfinder_active(),
            )
        }
        #[cfg(not(target_os = "android"))]
        {
            base
        }
    }

    /// Number of Tier-0 preview shaders compiled synchronously during [`Self::new`].
    #[must_use]
    pub const fn tier0_compiled_shader_count(&self) -> usize {
        FilmicKernels::TIER0_SHADER_COUNT
    }

    /// Number of Tier-1 capture/effect shaders currently initialized in `OnceLock` slots.
    #[must_use]
    pub fn tier1_initialized_shader_count(&self) -> usize {
        self.kernels.tier1_initialized_shader_count()
    }

    /// Warms up all Tier-1 capture/effect shaders synchronously.
    pub fn warmup_tier1(&self) {
        self.kernels.warmup_tier1();
    }

    /// Spawns a background `rayon` task to warm up all Tier-1 capture/effect shaders.
    pub fn spawn_tier1_warmup(&self) {
        self.kernels.spawn_tier1_warmup();
    }

    /// Returns `true` without blocking on any shader compilation if the specialized
    /// `film_grade_image` variant is already compiled and resident in memory.
    #[must_use]
    pub fn is_specialized_kernel_ready(
        &self,
        log_mode: i32,
        lut_enabled: bool,
        tonemap_mode: i32,
        is_raw: i32,
    ) -> bool {
        let key = PipelineKey {
            log_mode,
            lut_enabled,
            tonemap_mode,
            is_raw,
        };
        self.specialized_kernels
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&key)
            .is_some_and(|slot| slot.ready.get().is_some())
    }

    fn get_or_create_specialized_kernel_in(
        &self,
        cache_lock: &RwLock<HashMap<PipelineKey, Arc<SpecializedKernelSlot>>>,
        is_preview: bool,
        key: PipelineKey,
        sync_cache_immediately: bool,
    ) -> Result<(Arc<dyn ComputeKernel>, bool)> {
        if let Ok(cache) = cache_lock.read()
            && let Some(slot) = cache.get(&key)
            && let Some(kernel) = slot.ready.get()
        {
            return Ok((Arc::clone(kernel), false));
        }

        let slot = {
            let mut cache = cache_lock.write().map_err(|e| DeviceError::Backend {
                message: format!("specialized kernel cache lock poisoned: {e}"),
            })?;
            Arc::clone(
                cache
                    .entry(key)
                    .or_insert_with(|| Arc::new(SpecializedKernelSlot::new())),
            )
        };
        if let Some(kernel) = slot.ready.get() {
            return Ok((Arc::clone(kernel), false));
        }

        let compile_guard = slot
            .compile_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(kernel) = slot.ready.get() {
            return Ok((Arc::clone(kernel), false));
        }

        let compiled = FilmicKernels::compile_specialized_film_grade_buffer_mode(
            self.device.as_ref(),
            is_preview,
            key.log_mode,
            key.lut_enabled,
            key.tonemap_mode,
            key.is_raw,
        )?;
        let kernel = Arc::clone(slot.ready.get_or_init(|| compiled));
        drop(compile_guard);
        if sync_cache_immediately {
            if let Err(err) = self.device.sync_pipeline_cache() {
                log::debug!(
                    "Failed to sync persistent pipeline cache after specialized compile: {err}"
                );
            } else {
                crate::shaders::clear_pipeline_cache_dirty();
            }
        } else {
            crate::shaders::mark_pipeline_cache_dirty();
        }
        Ok((kernel, true))
    }

    /// Returns `true` when `self.device` is live and at least one lazy or specialized compute
    /// shader compiled since the last batched `VkPipelineCache` flush.
    #[inline]
    #[must_use]
    pub fn is_pipeline_cache_dirty(&self) -> bool {
        !self.device.is_lost() && crate::shaders::is_pipeline_cache_dirty()
    }

    /// Flushes `self.device`'s persistent `VkPipelineCache` to disk once if any lazy or
    /// specialized compute shader compiled since the previous flush, returning `true` when a
    /// batched flush executed and `false` on the zero-cost clean fast path.
    pub fn flush_pipeline_cache_if_dirty(&self) -> bool {
        if !crate::shaders::take_pipeline_cache_dirty() {
            return false;
        }
        if let Err(err) = self.device.sync_pipeline_cache() {
            log::debug!("Failed to flush batched persistent pipeline cache: {err}");
            crate::shaders::mark_pipeline_cache_dirty();
            return false;
        }
        true
    }

    pub(crate) fn get_or_create_specialized_kernel_with_sync(
        &self,
        key: PipelineKey,
        sync_cache_immediately: bool,
    ) -> Result<(Arc<dyn ComputeKernel>, bool)> {
        self.get_or_create_specialized_kernel_in(
            &self.specialized_kernels,
            false,
            key,
            sync_cache_immediately,
        )
    }

    /// Retrieves a cached specialized `film_grade_image` (`PREVIEW = true, BUFFER_MODE = true`)
    /// kernel for `GradeKernelMode::VideoFast`, dead-code-eliminating unused tonemap/log branches
    /// to reduce mobile GPU register pressure without touching the lazy unspecialized preview slot.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if shader compilation or cache locking fails.
    pub fn get_or_create_specialized_preview_kernel(
        &self,
        log_mode: i32,
        lut_enabled: bool,
        tonemap_mode: i32,
        is_raw: i32,
    ) -> Result<Arc<dyn ComputeKernel>> {
        let key = PipelineKey {
            log_mode,
            lut_enabled,
            tonemap_mode,
            is_raw,
        };
        self.get_or_create_specialized_kernel_in(
            &self.specialized_preview_kernels,
            true,
            key,
            false,
        )
        .map(|(kernel, _)| kernel)
    }

    /// Retrieves a cached specialized `film_grade_image` (`BUFFER_MODE = true`) kernel or compiles and caches one.
    ///
    /// Never holds the `specialized_kernels` write lock across shader compilation: live viewfinder
    /// `.read()` hits for already-compiled variants return without blocking while background
    /// threads compile other `PipelineKey` variants.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if shader compilation or cache locking fails.
    pub fn get_or_create_specialized_kernel(
        &self,
        log_mode: i32,
        lut_enabled: bool,
        tonemap_mode: i32,
        is_raw: i32,
    ) -> Result<Arc<dyn ComputeKernel>> {
        let key = PipelineKey {
            log_mode,
            lut_enabled,
            tonemap_mode,
            is_raw,
        };
        self.get_or_create_specialized_kernel_with_sync(key, false)
            .map(|(kernel, _)| kernel)
    }

    fn calculate_pixel_count(width: u32, height: u32) -> Result<usize> {
        (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| DeviceError::Backend {
                message: format!("Frame dimensions overflow usize: {width}x{height}"),
            })
    }

    fn validate_bayer_input_size(
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        pixel_count: usize,
    ) -> Result<BayerSampleDepth> {
        let expected_8bit = pixel_count;
        let expected_16bit =
            pixel_count
                .checked_mul(BYTES_PER_U16)
                .ok_or_else(|| DeviceError::Backend {
                    message: format!("Bayer 16-bit buffer size overflow for {pixel_count} pixels"),
                })?;
        if raw_bytes.len() == expected_16bit {
            Ok(BayerSampleDepth::U16Le)
        } else if raw_bytes.len() == expected_8bit {
            Ok(BayerSampleDepth::U8)
        } else {
            Err(DeviceError::Backend {
                message: format!(
                    "Mismatched Bayer buffer size: {} bytes for {width}x{height} (expected {expected_8bit} or {expected_16bit})",
                    raw_bytes.len()
                ),
            })
        }
    }

    pub(super) fn build_uniforms_for_frame_with_noise(
        recipe: &FilmRecipe,
        full_dims: (u32, u32),
        dng_noise: Option<crate::pipeline::dng_opcode::DngNoiseModel>,
    ) -> FilmSimUniforms {
        crate::pipeline::grading::build_film_sim_uniforms_for_frame(recipe, full_dims, dng_noise)
    }

    fn build_uniforms_for_frame(recipe: &FilmRecipe, full_dims: (u32, u32)) -> FilmSimUniforms {
        Self::build_uniforms_for_frame_with_noise(recipe, full_dims, None)
    }

    pub(crate) fn process_padded_bayer_tile_into(
        &self,
        src_raw_bytes: &[u8],
        (roi, tile, full_dims): (crate::optics::BackprojectedSourceRoi, &TileRect, (u32, u32)),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dng_noise: Option<crate::pipeline::dng_opcode::DngNoiseModel>,
        dst_rgb: &mut [u8],
    ) -> Result<()> {
        let out_pixels = Self::calculate_pixel_count(tile.padded_w, tile.padded_h)?;
        let uniforms = Self::build_uniforms_for_frame_with_noise(recipe, full_dims, dng_noise)
            .with_tile_context(tile.padded_x, tile.padded_y, full_dims.0, full_dims.1)
            .with_roi_source_window(roi.src_x, roi.src_y, roi.src_w, roi.src_h);
        let scratch = self.dispatch_bayer_window_with_uniforms_cached(
            src_raw_bytes,
            (roi.src_w, roi.src_h),
            (tile.padded_w, tile.padded_h),
            recipe,
            lut_floats,
            uniforms,
        )?;
        self.readback_into_and_return_scratch(scratch, out_pixels, dst_rgb)
    }

    pub(crate) fn process_padded_bayer_tile_graded_and_ungraded_into(
        &self,
        src_raw_bytes: &[u8],
        (roi, tile): (crate::optics::BackprojectedSourceRoi, &TileRect),
        full_dims: (u32, u32),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dst_graded_and_ungraded: (&mut [u8], &mut [u8]),
    ) -> Result<()> {
        let (dst_graded_rgb, dst_ungraded_rgb) = dst_graded_and_ungraded;
        let out_pixels = Self::calculate_pixel_count(tile.padded_w, tile.padded_h)?;
        let uniforms = Self::build_uniforms_for_frame(recipe, full_dims)
            .with_tile_context(tile.padded_x, tile.padded_y, full_dims.0, full_dims.1)
            .with_roi_source_window(roi.src_x, roi.src_y, roi.src_w, roi.src_h);
        let scratch = self.dispatch_bayer_window_with_uniforms_cached(
            src_raw_bytes,
            (roi.src_w, roi.src_h),
            (tile.padded_w, tile.padded_h),
            recipe,
            lut_floats,
            uniforms,
        )?;
        let src_w = roi.src_w as usize;
        let out_w = tile.padded_w as usize;
        let out_h = tile.padded_h as usize;
        let off_x = tile.padded_x.saturating_sub(roi.src_x) as usize;
        let off_y = tile.padded_y.saturating_sub(roi.src_y) as usize;
        let ungraded_res = scratch.intermediate_buf.with_slice(|pixels| {
            for r in 0..out_h {
                let s0 = (off_y + r) * src_w + off_x;
                let s1 = (s0 + out_w).min(pixels.len());
                let d0 = r * out_w * RGB_CHANNELS;
                let d1 = d0 + (s1.saturating_sub(s0)) * RGB_CHANNELS;
                if s0 < s1 && d1 <= dst_ungraded_rgb.len() {
                    rgba_f32_to_srgb8_into(&pixels[s0..s1], &mut dst_ungraded_rgb[d0..d1]);
                }
            }
        });
        let graded_res =
            Self::read_packed_rgb8_into(&scratch.packed_rgb8_buf, out_pixels, dst_graded_rgb);
        self.return_scratch_buffers(scratch);
        ungraded_res?;
        graded_res
    }

    fn validate_rgb_input_size(
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
        pixel_count: usize,
    ) -> Result<()> {
        let expected_rgb =
            pixel_count
                .checked_mul(RGB_CHANNELS)
                .ok_or_else(|| DeviceError::Backend {
                    message: format!("RGB buffer size overflow for {pixel_count} pixels"),
                })?;
        if rgb_bytes.len() != expected_rgb {
            return Err(DeviceError::Backend {
                message: format!(
                    "Mismatched RGB buffer size: {} bytes for {width}x{height} (expected {expected_rgb})",
                    rgb_bytes.len()
                ),
            });
        }
        Ok(())
    }

    fn dispatch_bayer_window_with_uniforms_cached(
        &self,
        raw_bytes: &[u8],
        (src_w, src_h): (u32, u32),
        (out_w, out_h): (u32, u32),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        uniforms: FilmSimUniforms,
    ) -> Result<CheckedOutRgbScratch<'_>> {
        let uniforms = lut_floats.map_or(uniforms, |l| uniforms.with_inferred_lut_dim(l));
        let src_pixels = Self::calculate_pixel_count(src_w, src_h)?;
        let out_pixels = Self::calculate_pixel_count(out_w, out_h)?;
        let depth = Self::validate_bayer_input_size(raw_bytes, src_w, src_h, src_pixels)?;
        let denoise = BayerDenoisePass::from_recipe(recipe);
        let blur = HalationBlurPass::from_recipe(recipe);
        let upload_start = Stopwatch::start();
        let mut scratch = self.acquire_or_create_bayer_scratch(&BayerScratchSpec {
            raw_bytes,
            pixel_count: src_pixels,
            alloc_pixels: src_pixels.max(out_pixels),
            depth,
            denoise,
            blur,
            uniforms,
        })?;
        self.prepare_pyramid_scratch_if_needed(&mut scratch, (src_w, src_h), recipe)?;
        crate::perf_trace::record("gpu_upload", upload_start.elapsed_ms_f64());

        let dispatch_start = Stopwatch::start();
        let bayer_pc = create_push_constants(src_w, src_h, recipe, recipe.time, false);
        let grade_pc =
            create_push_constants(out_w, out_h, recipe, recipe.time, lut_floats.is_some());
        let mut stream = self.acquire_recording_stream()?;
        let mut timer = arena::PassTimerRecorder::new(self.is_gpu_pass_timings_enabled());
        timer.begin_pass(&mut stream, "bayer_stage");
        self.record_bayer_stage_from_scratch(
            &mut stream,
            src_w,
            src_h,
            &bayer_pc,
            denoise,
            &scratch,
        )?;
        timer.end_pass(&mut stream, "bayer_stage");
        timer.begin_pass(&mut stream, "blur_and_grade");
        let custom_lut = self.record_blur_and_grade_from_scratch(
            &mut stream,
            &ScratchGradeDispatch {
                width: out_w,
                height: out_h,
                src_dims: (src_w, src_h),
                recipe,
                lut_floats,
                pc: &grade_pc,
                blur,
                scratch: &scratch,
                kernel_mode: GradeKernelMode::CaptureSpecialized,
            },
        )?;
        timer.end_pass(&mut stream, "blur_and_grade");
        self.submit_timed_and_return_stream(stream, timer)?;
        drop(custom_lut);
        crate::perf_trace::record("gpu_dispatch_wait", dispatch_start.elapsed_ms_f64());
        Ok(scratch)
    }

    fn dispatch_bayer_with_uniforms_cached(
        &self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        uniforms: FilmSimUniforms,
    ) -> Result<CheckedOutRgbScratch<'_>> {
        self.dispatch_bayer_window_with_uniforms_cached(
            raw_bytes,
            (width, height),
            (width, height),
            recipe,
            lut_floats,
            uniforms,
        )
    }

    fn process_bayer_with_uniforms_cached(
        &self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        uniforms: FilmSimUniforms,
    ) -> Result<Vec<u8>> {
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        let scratch = self.dispatch_bayer_with_uniforms_cached(
            raw_bytes, width, height, recipe, lut_floats, uniforms,
        )?;
        self.readback_and_return_scratch(scratch, pixel_count)
    }

    /// Runs `bayer_denoise`, `demosaic` (into GPU-resident `rgba32float`), `blur_buffer`, and
    /// `film_grade_image` in a single fused GPU submission (automatically tiling across
    /// halo-padded GPU submissions when `width * height * 16` exceeds the per-dispatch binding
    /// limit), reading back both `(graded_rgb8, ungraded_rgb8)` without any intermediate
    /// GPU-to-CPU-to-GPU float round-trip.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/sizes are invalid or GPU execution fails.
    pub fn process_bayer_graded_and_ungraded(
        &self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
    ) -> Result<(Vec<u8>, Vec<u8>)> {
        Self::ensure_positive_dimensions(width, height)?;
        let binding_limit = self.effective_max_storage_binding_bytes();
        if requires_tiling(width, height, binding_limit) {
            return self.develop_raw_tiled_graded_and_ungraded(
                raw_bytes,
                width,
                height,
                recipe,
                lut_floats,
                binding_limit,
            );
        }
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        let uniforms = Self::build_uniforms_for_frame(recipe, (width, height));
        let scratch = self.dispatch_bayer_with_uniforms_cached(
            raw_bytes, width, height, recipe, lut_floats, uniforms,
        )?;
        let ungraded_res = scratch
            .intermediate_buf
            .with_slice(|pixels| rgba_f32_to_srgb8(&pixels[..pixel_count]));
        let graded_res = Self::read_packed_rgb8_vec(&scratch.packed_rgb8_buf, pixel_count);
        self.return_scratch_buffers(scratch);
        self.trim_scratch_buffers();
        Ok((graded_res?, ungraded_res?))
    }

    fn dispatch_rgb_window_with_uniforms_cached(
        &self,
        rgb_bytes: &[u8],
        ((src_w, src_h), (out_w, out_h)): ((u32, u32), (u32, u32)),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        uniforms: FilmSimUniforms,
        kernel_mode: GradeKernelMode,
    ) -> Result<CheckedOutRgbScratch<'_>> {
        let uniforms = lut_floats.map_or(uniforms, |l| uniforms.with_inferred_lut_dim(l));
        let src_pixels = Self::calculate_pixel_count(src_w, src_h)?;
        let out_pixels = Self::calculate_pixel_count(out_w, out_h)?;
        Self::validate_rgb_input_size(rgb_bytes, src_w, src_h, src_pixels)?;
        let blur = HalationBlurPass::from_recipe(recipe);
        let upload_start = Stopwatch::start();
        let mut scratch = self.acquire_or_create_rgb_scratch(
            rgb_bytes,
            src_pixels,
            src_pixels.max(out_pixels),
            blur,
            uniforms,
        )?;
        self.prepare_pyramid_scratch_if_needed(&mut scratch, (src_w, src_h), recipe)?;
        crate::perf_trace::record("gpu_upload", upload_start.elapsed_ms_f64());

        let dispatch_start = Stopwatch::start();
        let pc = create_push_constants(out_w, out_h, recipe, recipe.time, lut_floats.is_some());
        let mut stream = self.acquire_recording_stream()?;
        let mut timer = arena::PassTimerRecorder::new(self.is_gpu_pass_timings_enabled());
        timer.begin_pass(&mut stream, "rgb8_unpack");
        self.record_rgb8_unpack(&mut stream, src_pixels, &scratch)?;
        timer.end_pass(&mut stream, "rgb8_unpack");
        timer.begin_pass(&mut stream, "blur_and_grade");
        let custom_lut = self.record_blur_and_grade_from_scratch(
            &mut stream,
            &ScratchGradeDispatch {
                width: out_w,
                height: out_h,
                src_dims: (src_w, src_h),
                recipe,
                lut_floats,
                pc: &pc,
                blur,
                scratch: &scratch,
                kernel_mode,
            },
        )?;
        timer.end_pass(&mut stream, "blur_and_grade");
        self.submit_timed_and_return_stream(stream, timer)?;
        drop(custom_lut);
        crate::perf_trace::record("gpu_dispatch_wait", dispatch_start.elapsed_ms_f64());
        Ok(scratch)
    }

    fn dispatch_rgb_with_uniforms_cached(
        &self,
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        uniforms: FilmSimUniforms,
    ) -> Result<CheckedOutRgbScratch<'_>> {
        self.dispatch_rgb_window_with_uniforms_cached(
            rgb_bytes,
            ((width, height), (width, height)),
            recipe,
            lut_floats,
            uniforms,
            GradeKernelMode::CaptureSpecialized,
        )
    }

    fn process_rgb_with_uniforms_cached(
        &self,
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        uniforms: FilmSimUniforms,
    ) -> Result<Vec<u8>> {
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        let scratch = self.dispatch_rgb_with_uniforms_cached(
            rgb_bytes, width, height, recipe, lut_floats, uniforms,
        )?;
        self.readback_and_return_scratch(scratch, pixel_count)
    }

    fn ensure_positive_dimensions(width: u32, height: u32) -> Result<()> {
        if width == 0 || height == 0 {
            return Err(DeviceError::Backend {
                message: format!("Image dimensions must be positive: {width}x{height}"),
            });
        }
        Ok(())
    }

    fn ensure_non_tiled_for_limit(width: u32, height: u32, binding_limit: u64) -> Result<()> {
        Self::ensure_positive_dimensions(width, height)?;
        if requires_tiling(width, height, binding_limit) {
            return Err(DeviceError::Backend {
                message: format!(
                    "Frame dimensions {width}x{height} require tiled storage buffer processing (max binding size {binding_limit} bytes)"
                ),
            });
        }
        Ok(())
    }

    fn ensure_non_tiled_for_async(&self, width: u32, height: u32) -> Result<()> {
        Self::ensure_non_tiled_for_limit(width, height, self.effective_max_storage_binding_bytes())
    }

    /// Processes raw Bayer data (`8-bit` or `16-bit LE`) through `bayer_denoise`, `demosaic`,
    /// `blur_buffer` (H+V), and `film_grade_image` on `self.device`, returning 8-bit sRGB `Vec<u8>`.
    ///
    /// Automatically switches to [`Self::develop_raw_tiled`] when `width * height * 16` exceeds
    /// [`crate::constants::DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE`].
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if buffer allocation, dispatch, or readback fails.
    pub fn process(
        &self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
    ) -> Result<Vec<u8>> {
        self.process_with_noise(raw_bytes, width, height, recipe, lut_floats, None)
    }

    /// Processes raw Bayer data with an explicit optional [`crate::pipeline::dng_opcode::DngNoiseModel`].
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if buffer allocation, dispatch, or readback fails.
    pub fn process_with_noise(
        &self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dng_noise: Option<crate::pipeline::dng_opcode::DngNoiseModel>,
    ) -> Result<Vec<u8>> {
        Self::ensure_positive_dimensions(width, height)?;
        let halo_sum =
            DEMOSAIC_HALO_RADIUS + DENOISE_HALO_RADIUS + BLUR_HALO_RADIUS + GRADE_HALO_RADIUS;
        debug_assert_eq!(halo_sum, TOTAL_PIPELINE_HALO_RADIUS);
        let binding_limit = self.effective_max_storage_binding_bytes();
        if requires_tiling(width, height, binding_limit) {
            return self.develop_raw_tiled_with_noise(
                raw_bytes,
                (width, height),
                recipe,
                lut_floats,
                dng_noise,
                binding_limit,
            );
        }
        let uniforms =
            Self::build_uniforms_for_frame_with_noise(recipe, (width, height), dng_noise);
        let out = self.process_bayer_with_uniforms_cached(
            raw_bytes, width, height, recipe, lut_floats, uniforms,
        );
        self.trim_scratch_buffers();
        out
    }

    /// Processes raw Bayer data asynchronously (compatible with `wasm32-unknown-unknown` WebGPU).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if buffer allocation, dispatch, or async readback fails.
    pub async fn process_async(
        &self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
    ) -> Result<Vec<u8>> {
        self.ensure_non_tiled_for_async(width, height)?;
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        let uniforms = Self::build_uniforms_for_frame(recipe, (width, height));
        let scratch = self.dispatch_bayer_with_uniforms_cached(
            raw_bytes, width, height, recipe, lut_floats, uniforms,
        )?;
        let out = self
            .readback_async_and_return_scratch(scratch, pixel_count)
            .await;
        self.trim_scratch_if_oversized(pixel_count);
        out
    }

    /// Drops cached [`CommandStream`]s and bumps the linearizable invalidation epoch whenever an
    /// owned `TypedBuffer` is freed so backend descriptor/bind-group caches never hit an
    /// ABA-recycled buffer handle pointing to unmapped or unrelated device memory.
    pub(crate) fn invalidate_command_streams(&self) {
        let stale = {
            let mut guard = self
                .command_streams
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            self.stream_invalidations
                .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
            std::mem::take(&mut *guard)
        };
        drop(stale);
    }

    pub(crate) fn acquire_recording_stream(&self) -> Result<PooledCommandStream> {
        let (cached, epoch) = {
            let mut guard = self
                .command_streams
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let epoch = self
                .stream_invalidations
                .load(std::sync::atomic::Ordering::Acquire);
            (guard.pop(), epoch)
        };
        if let Some(mut stream) = cached
            && stream.begin().is_ok()
        {
            return Ok(PooledCommandStream { stream, epoch });
        }
        Ok(PooledCommandStream {
            stream: CommandStream::recording(Arc::clone(&self.device))?,
            epoch,
        })
    }

    /// Submits `stream` synchronously, serializing mobile GPU queue submissions via
    /// `gpu_submit_lock`.
    #[cfg_attr(
        not(any(target_os = "android", target_os = "ios")),
        expect(
            clippy::unused_self,
            reason = "acquires self.gpu_submit_lock on Android and iOS targets"
        )
    )]
    pub(super) fn submit_stream_sync(&self, stream: &mut CommandStream) -> Result<()> {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        let _submit_guard = self
            .gpu_submit_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        stream.submit_and_wait()
    }

    /// Returns `pooled` to `self.command_streams` only when zero
    /// [`Self::invalidate_command_streams`] calls occurred since checkout; otherwise drops it so
    /// stale descriptor caches never re-enter the pool.
    pub(crate) fn return_stream_to_pool(&self, pooled: PooledCommandStream) {
        let dropped = {
            let mut guard = self
                .command_streams
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let current_epoch = self
                .stream_invalidations
                .load(std::sync::atomic::Ordering::Acquire);
            if current_epoch == pooled.epoch && guard.len() < scratch::MAX_RETAINED_SCRATCH_SLOTS {
                guard.push(pooled.stream);
                None
            } else {
                Some(pooled.stream)
            }
        };
        drop(dropped);
    }

    pub(crate) fn submit_and_return_stream(&self, mut pooled: PooledCommandStream) -> Result<()> {
        #[cfg(not(target_arch = "wasm32"))]
        self.submit_stream_sync(&mut pooled.stream)?;
        #[cfg(target_arch = "wasm32")]
        pooled.stream.submit_async()?;
        self.return_stream_to_pool(pooled);
        Ok(())
    }

    pub(crate) fn submit_timed_and_return_stream(
        &self,
        mut pooled: PooledCommandStream,
        timer: arena::PassTimerRecorder,
    ) -> Result<()> {
        #[cfg(not(target_arch = "wasm32"))]
        self.submit_stream_sync(&mut pooled.stream)?;
        #[cfg(target_arch = "wasm32")]
        pooled.stream.submit_async()?;
        timer.finish_into(self, &pooled.stream);
        self.return_stream_to_pool(pooled);
        Ok(())
    }

    /// Submits an ephemeral [`CommandStream`] (used for temporary local `TypedBuffer` dispatches)
    /// and drops it immediately without ever touching `self.command_streams`.
    #[cfg_attr(
        target_arch = "wasm32",
        expect(
            clippy::unused_self,
            reason = "uses self.submit_stream_sync on non-wasm32 targets"
        )
    )]
    pub(crate) fn submit_ephemeral_stream(&self, mut stream: CommandStream) -> Result<()> {
        #[cfg(not(target_arch = "wasm32"))]
        self.submit_stream_sync(&mut stream)?;
        #[cfg(target_arch = "wasm32")]
        stream.submit_async()?;
        drop(stream);
        Ok(())
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod pool_epoch_tests {
    use super::FilmicComputePipeline;

    #[test]
    fn checked_out_stream_is_dropped_when_invalidated_before_return() {
        let (dev, _) = crate::pipeline::grading::shared_compute_device()
            .expect("Vulkan or WGPU test device must open");
        let pipeline = FilmicComputePipeline::new(dev).expect("FilmicComputePipeline::new");

        let matching = pipeline.acquire_recording_stream().expect("checkout 1");
        assert_eq!(pipeline.pooled_command_stream_count(), 0);
        pipeline.return_stream_to_pool(matching);
        assert_eq!(pipeline.pooled_command_stream_count(), 1);

        let stale = pipeline.acquire_recording_stream().expect("checkout 2");
        assert_eq!(pipeline.pooled_command_stream_count(), 0);
        let epoch_before = stale.epoch;
        pipeline.invalidate_command_streams();
        assert_eq!(pipeline.stream_invalidation_count(), epoch_before + 1);
        pipeline.return_stream_to_pool(stale);
        assert_eq!(
            pipeline.pooled_command_stream_count(),
            0,
            "stale PooledCommandStream must be dropped instead of re-pooled after invalidation"
        );
    }
}

#[cfg(test)]
mod tests;
