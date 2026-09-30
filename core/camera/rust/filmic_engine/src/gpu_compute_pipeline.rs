//! Cross-platform `FilmicComputePipeline` (`ComputeDevice` buffer mode) and native `VulkanFilmicKernels`.

use std::{
    collections::HashMap,
    sync::{Arc, RwLock},
};

#[cfg(not(target_arch = "wasm32"))]
use gpu_compute::KernelId;
use gpu_compute::{CommandStream, ComputeDevice, ComputeKernel, DeviceError, Result, TypedBuffer};

#[cfg(not(target_arch = "wasm32"))]
use crate::gpu_compute_kernels::embedded;
pub use crate::tiling::{TileGridPlan, TileRect, plan_tiles_from_binding_limit};
use crate::{
    constants::DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
    gpu_compute_kernels::{
        BLUR_HALO_RADIUS, BlurPushConstants, DEMOSAIC_HALO_RADIUS, DENOISE_HALO_RADIUS,
        FilmSimUniforms, FilmicKernels, GRADE_HALO_RADIUS, OPAQUE_ALPHA, PipelineKey,
        PushConstants, RgbaPixel, TOTAL_PIPELINE_HALO_RADIUS, create_push_constants,
        fill_bayer_floats, fill_rgb_floats, rgba_f32_to_srgb8,
    },
    recipe::FilmRecipe,
    tiling::requires_tiling,
};

/// Identity of a host LUT slice (start address and element count) used to reuse its GPU upload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct LutSliceKey {
    address: usize,
    len: usize,
}

impl LutSliceKey {
    fn of(data: &[f32]) -> Self {
        Self {
            address: data.as_ptr() as usize,
            len: data.len(),
        }
    }
}

/// GPU copies of host LUT slices, keyed by slice identity.
type LutBufferCache = HashMap<LutSliceKey, Arc<TypedBuffer<RgbaPixel>>>;

/// Cross-platform GPU image processing pipeline executing on any [`gpu_compute::ComputeDevice`]
/// (`Vulkan`, `WgpuDevice` on `wasm32-unknown-unknown`, etc.) via `BUFFER_MODE = true` shaders.
pub struct FilmicComputePipeline {
    device: Arc<dyn ComputeDevice>,
    kernels: FilmicKernels,
    fallback_lut_buf: TypedBuffer<RgbaPixel>,
    specialized_kernels: RwLock<HashMap<PipelineKey, Arc<dyn ComputeKernel>>>,
    lut_buffer_cache: RwLock<LutBufferCache>,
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
        let kernels = FilmicKernels::compile_buffer_mode(device.as_ref())?;
        let fallback_lut_buf =
            TypedBuffer::<RgbaPixel>::storage_from(&device, &[[0.0, 0.0, 0.0, OPAQUE_ALPHA]])?;
        Ok(Self {
            device,
            kernels,
            fallback_lut_buf,
            specialized_kernels: RwLock::new(HashMap::new()),
            lut_buffer_cache: RwLock::new(HashMap::new()),
        })
    }

    /// Retrieves a cached specialized `film_grade_image` (`BUFFER_MODE = true`) kernel or compiles and caches one.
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
        if let Ok(cache) = self.specialized_kernels.read()
            && let Some(kernel) = cache.get(&key)
        {
            return Ok(Arc::clone(kernel));
        }

        let mut cache = self
            .specialized_kernels
            .write()
            .map_err(|e| DeviceError::Backend {
                message: format!("specialized kernel cache lock poisoned: {e}"),
            })?;
        if let Some(kernel) = cache.get(&key) {
            return Ok(Arc::clone(kernel));
        }

        let compiled = FilmicKernels::compile_specialized_film_grade_buffer_mode(
            self.device.as_ref(),
            false,
            log_mode,
            lut_enabled,
            tonemap_mode,
            is_raw,
        )?;
        cache.insert(key, Arc::clone(&compiled));
        Ok(compiled)
    }

    fn alloc_bayer_input(
        &self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
    ) -> Result<TypedBuffer<f32>> {
        let pixel_count = (width as usize).saturating_mul(height as usize);
        let is_16bit = raw_bytes.len() == pixel_count.saturating_mul(2);
        TypedBuffer::<f32>::storage_with(&self.device, pixel_count, |dst| {
            fill_bayer_floats(dst, raw_bytes, is_16bit);
        })
    }

    fn alloc_rgb_input(
        &self,
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
    ) -> Result<TypedBuffer<RgbaPixel>> {
        let pixel_count = (width as usize).saturating_mul(height as usize);
        TypedBuffer::<RgbaPixel>::storage_with(&self.device, pixel_count, |dst| {
            fill_rgb_floats(dst, rgb_bytes);
        })
    }

    fn record_bayer_stage(
        &self,
        stream: &mut CommandStream,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
    ) -> Result<BayerStageBuffers> {
        let in_buf = self.alloc_bayer_input(raw_bytes, width, height)?;
        let pixel_count = (width as usize).saturating_mul(height as usize);
        let intermediate_buf = TypedBuffer::<RgbaPixel>::storage(&self.device, pixel_count)?;
        let pc = create_push_constants(width, height, recipe, recipe.time, lut_floats.is_some());

        let denoised_buf = if recipe.denoise_luma > 0.0 {
            let denoised = TypedBuffer::<f32>::storage(&self.device, pixel_count)?;
            stream.dispatch_pushed(
                self.kernels.bayer_denoise.as_ref(),
                self.kernels.bayer_denoise.grid(width, height),
                &[&in_buf, &denoised],
                &pc,
            )?;
            stream.barrier_compute()?;
            stream.dispatch_pushed(
                self.kernels.demosaic.as_ref(),
                self.kernels.demosaic.grid(width, height),
                &[&denoised, &intermediate_buf],
                &pc,
            )?;
            Some(denoised)
        } else {
            stream.dispatch_pushed(
                self.kernels.demosaic.as_ref(),
                self.kernels.demosaic.grid(width, height),
                &[&in_buf, &intermediate_buf],
                &pc,
            )?;
            None
        };
        stream.barrier_compute()?;
        Ok(BayerStageBuffers {
            _in_buf: in_buf,
            _denoised_buf: denoised_buf,
            intermediate_buf,
            pc,
        })
    }

    fn record_rgb_stage(
        &self,
        stream: &mut CommandStream,
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
    ) -> Result<RgbStageBuffers> {
        let in_buf = self.alloc_rgb_input(rgb_bytes, width, height)?;
        let pixel_count = (width as usize).saturating_mul(height as usize);
        let intermediate_buf = TypedBuffer::<RgbaPixel>::storage(&self.device, pixel_count)?;
        let pc = create_push_constants(width, height, recipe, recipe.time, lut_floats.is_some());
        stream.dispatch_pushed(
            self.kernels.passthrough.as_ref(),
            self.kernels.passthrough.grid(width, height),
            &[&in_buf, &intermediate_buf],
            &pc,
        )?;
        stream.barrier_compute()?;
        Ok(RgbStageBuffers {
            _in_buf: in_buf,
            intermediate_buf,
            pc,
        })
    }

    fn get_or_upload_lut_buffer(&self, data: &[f32]) -> Result<Arc<TypedBuffer<RgbaPixel>>> {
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
        let vec4_slice: &[RgbaPixel] = bytemuck::cast_slice(data);
        let uploaded = Arc::new(TypedBuffer::<RgbaPixel>::storage_from(
            &self.device,
            vec4_slice,
        )?);
        cache.insert(key, Arc::clone(&uploaded));
        Ok(uploaded)
    }

    fn record_blur_and_grade_commands(
        &self,
        stream: &mut CommandStream,
        intermediate_buf: &TypedBuffer<RgbaPixel>,
        dims: (u32, u32),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        pc: &PushConstants,
    ) -> Result<GradeStageBuffers> {
        let uniforms = FilmSimUniforms::from_matrix(recipe.color_matrix_array(), recipe.saturation);
        self.record_blur_and_grade_commands_with_uniforms(
            stream,
            intermediate_buf,
            dims,
            recipe,
            lut_floats,
            pc,
            uniforms,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "internal GPU command recording helper taking explicit stage buffers and uniforms"
    )]
    fn record_blur_and_grade_commands_with_uniforms(
        &self,
        stream: &mut CommandStream,
        intermediate_buf: &TypedBuffer<RgbaPixel>,
        dims: (u32, u32),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        pc: &PushConstants,
        uniforms: FilmSimUniforms,
    ) -> Result<GradeStageBuffers> {
        let (width, height) = dims;
        let pixel_count = (width as usize).saturating_mul(height as usize);
        let output_buf = TypedBuffer::<RgbaPixel>::storage(&self.device, pixel_count)?;

        let (temp_blur_buf, blurred_buf) = if recipe.halation_amount > 0.0 {
            let temp_blur = TypedBuffer::<RgbaPixel>::storage(&self.device, pixel_count)?;
            let blurred = TypedBuffer::<RgbaPixel>::storage(&self.device, pixel_count)?;

            let blur_pc_h = BlurPushConstants::horizontal(width, height);
            stream.dispatch_pushed(
                self.kernels.blur_buffer.as_ref(),
                self.kernels.blur_buffer.grid(width, height),
                &[intermediate_buf, &temp_blur],
                &blur_pc_h,
            )?;
            stream.barrier_compute()?;

            let blur_pc_v = BlurPushConstants::vertical(width, height);
            stream.dispatch_pushed(
                self.kernels.blur_buffer.as_ref(),
                self.kernels.blur_buffer.grid(width, height),
                &[&temp_blur, &blurred],
                &blur_pc_v,
            )?;
            stream.barrier_compute()?;
            (Some(temp_blur), Some(blurred))
        } else {
            (None, None)
        };

        let custom_lut_buf = if let Some(data) = lut_floats {
            Some(self.get_or_upload_lut_buffer(data)?)
        } else {
            None
        };
        let active_lut = custom_lut_buf.as_deref().unwrap_or(&self.fallback_lut_buf);
        let active_blurred = blurred_buf.as_ref().unwrap_or(intermediate_buf);

        let film_sim_buf = TypedBuffer::<FilmSimUniforms>::uniform_from(&self.device, &[uniforms])?;

        let spec_kernel = self.get_or_create_specialized_kernel(
            recipe.log_mode,
            lut_floats.is_some(),
            recipe.tonemap_mode,
            recipe.is_raw,
        )?;

        stream.dispatch_pushed(
            spec_kernel.as_ref(),
            spec_kernel.grid(width, height),
            &[
                intermediate_buf,
                &output_buf,
                active_lut,
                active_blurred,
                &film_sim_buf,
            ],
            pc,
        )?;

        Ok(GradeStageBuffers {
            _temp_blur: temp_blur_buf,
            _blurred: blurred_buf,
            output: output_buf,
            _custom_lut: custom_lut_buf,
            _film_sim_uniforms: film_sim_buf,
        })
    }

    pub(crate) fn process_padded_bayer_tile(
        &self,
        padded_raw_bytes: &[u8],
        tile: &TileRect,
        full_dims: (u32, u32),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
    ) -> Result<Vec<u8>> {
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let stage = self.record_bayer_stage(
            &mut stream,
            padded_raw_bytes,
            tile.padded_w,
            tile.padded_h,
            recipe,
            lut_floats,
        )?;
        let uniforms = FilmSimUniforms::from_matrix(recipe.color_matrix_array(), recipe.saturation)
            .with_tile_context(tile.padded_x, tile.padded_y, full_dims.0, full_dims.1);
        let grade = self.record_blur_and_grade_commands_with_uniforms(
            &mut stream,
            &stage.intermediate_buf,
            (tile.padded_w, tile.padded_h),
            recipe,
            lut_floats,
            &stage.pc,
            uniforms,
        )?;
        stream.submit_and_wait()?;
        drop(stream);
        grade.output.with_slice(rgba_f32_to_srgb8)
    }

    pub(crate) fn process_padded_rgb_tile(
        &self,
        padded_rgb_bytes: &[u8],
        tile: &TileRect,
        full_dims: (u32, u32),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
    ) -> Result<Vec<u8>> {
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let stage = self.record_rgb_stage(
            &mut stream,
            padded_rgb_bytes,
            tile.padded_w,
            tile.padded_h,
            recipe,
            lut_floats,
        )?;
        let uniforms = FilmSimUniforms::from_matrix(recipe.color_matrix_array(), recipe.saturation)
            .with_tile_context(tile.padded_x, tile.padded_y, full_dims.0, full_dims.1);
        let grade = self.record_blur_and_grade_commands_with_uniforms(
            &mut stream,
            &stage.intermediate_buf,
            (tile.padded_w, tile.padded_h),
            recipe,
            lut_floats,
            &stage.pc,
            uniforms,
        )?;
        stream.submit_and_wait()?;
        drop(stream);
        grade.output.with_slice(rgba_f32_to_srgb8)
    }

    fn finish_sync(
        &self,
        mut stream: CommandStream,
        intermediate_buf: &TypedBuffer<RgbaPixel>,
        dims: (u32, u32),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        pc: &PushConstants,
    ) -> Result<Vec<u8>> {
        let grade = self.record_blur_and_grade_commands(
            &mut stream,
            intermediate_buf,
            dims,
            recipe,
            lut_floats,
            pc,
        )?;
        stream.submit_and_wait()?;
        drop(stream);
        grade.output.with_slice(rgba_f32_to_srgb8)
    }

    async fn finish_async(
        &self,
        mut stream: CommandStream,
        intermediate_buf: &TypedBuffer<RgbaPixel>,
        dims: (u32, u32),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        pc: &PushConstants,
    ) -> Result<Vec<u8>> {
        let grade = self.record_blur_and_grade_commands(
            &mut stream,
            intermediate_buf,
            dims,
            recipe,
            lut_floats,
            pc,
        )?;
        #[cfg(not(target_arch = "wasm32"))]
        stream.submit_and_wait()?;
        #[cfg(target_arch = "wasm32")]
        stream.submit_async()?;
        let out_pixels = grade.output.read_async(self.device.as_ref()).await?;
        drop(stream);
        Ok(rgba_f32_to_srgb8(&out_pixels))
    }

    /// Processes raw Bayer data (`8-bit` or `16-bit LE`) through `bayer_denoise`, `demosaic`,
    /// `blur_buffer` (H+V), and `film_grade_image` on `self.device`, returning 8-bit sRGB `Vec<u8>`.
    ///
    /// Automatically switches to [`Self::develop_raw_tiled`] when `width * height * 16` exceeds
    /// [`DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE`].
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
        let halo_sum =
            DEMOSAIC_HALO_RADIUS + DENOISE_HALO_RADIUS + BLUR_HALO_RADIUS + GRADE_HALO_RADIUS;
        debug_assert_eq!(halo_sum, TOTAL_PIPELINE_HALO_RADIUS);
        if requires_tiling(width, height, DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE) {
            return self.develop_raw_tiled(
                raw_bytes,
                width,
                height,
                recipe,
                lut_floats,
                DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
            );
        }
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let stage =
            self.record_bayer_stage(&mut stream, raw_bytes, width, height, recipe, lut_floats)?;
        self.finish_sync(
            stream,
            &stage.intermediate_buf,
            (width, height),
            recipe,
            lut_floats,
            &stage.pc,
        )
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
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let stage =
            self.record_bayer_stage(&mut stream, raw_bytes, width, height, recipe, lut_floats)?;
        self.finish_async(
            stream,
            &stage.intermediate_buf,
            (width, height),
            recipe,
            lut_floats,
            &stage.pc,
        )
        .await
    }

    /// Processes pre-demosaiced 8-bit RGB data through `passthrough`, `blur_buffer` (H+V),
    /// and `film_grade_image` on `self.device`, returning 8-bit sRGB `Vec<u8>`.
    ///
    /// Automatically switches to [`Self::grade_rgba_tiled`] when `width * height * 16` exceeds
    /// [`DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE`].
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if buffer allocation, dispatch, or readback fails.
    pub fn process_rgb(
        &self,
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
    ) -> Result<Vec<u8>> {
        if requires_tiling(width, height, DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE) {
            return self.grade_rgba_tiled(
                rgb_bytes,
                width,
                height,
                recipe,
                lut_floats,
                DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
            );
        }
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let stage =
            self.record_rgb_stage(&mut stream, rgb_bytes, width, height, recipe, lut_floats)?;
        self.finish_sync(
            stream,
            &stage.intermediate_buf,
            (width, height),
            recipe,
            lut_floats,
            &stage.pc,
        )
    }

    /// Processes pre-demosaiced 8-bit RGB data asynchronously (compatible with `wasm32-unknown-unknown` WebGPU).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if buffer allocation, dispatch, or async readback fails.
    pub async fn process_rgb_async(
        &self,
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
    ) -> Result<Vec<u8>> {
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let stage =
            self.record_rgb_stage(&mut stream, rgb_bytes, width, height, recipe, lut_floats)?;
        self.finish_async(
            stream,
            &stage.intermediate_buf,
            (width, height),
            recipe,
            lut_floats,
            &stage.pc,
        )
        .await
    }
}

struct BayerStageBuffers {
    _in_buf: TypedBuffer<f32>,
    _denoised_buf: Option<TypedBuffer<f32>>,
    intermediate_buf: TypedBuffer<RgbaPixel>,
    pc: PushConstants,
}

struct RgbStageBuffers {
    _in_buf: TypedBuffer<RgbaPixel>,
    intermediate_buf: TypedBuffer<RgbaPixel>,
    pc: PushConstants,
}

struct GradeStageBuffers {
    _temp_blur: Option<TypedBuffer<RgbaPixel>>,
    _blurred: Option<TypedBuffer<RgbaPixel>>,
    output: TypedBuffer<RgbaPixel>,
    _custom_lut: Option<Arc<TypedBuffer<RgbaPixel>>>,
    _film_sim_uniforms: TypedBuffer<FilmSimUniforms>,
}

/// Pre-compiled concrete [`gpu_compute::vulkan::Kernel`] suite for native Vulkan execution
/// with hardware `Image2D` (`rgba16float`), `Image3D` (`rgba32float`), and `Sampler` bindings.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
pub struct VulkanFilmicKernels {
    /// Bilateral 5×5 (9×9 span) same-phase Bayer denoiser (`bayer_denoise.tmpl.wgsl`).
    pub bayer_denoise: gpu_compute::vulkan::Kernel,
    /// Malvar-He-Cutler 5×5 gradient-corrected demosaicing (`demosaic.tmpl.wgsl`).
    pub demosaic: gpu_compute::vulkan::Kernel,
    /// Linear float buffer to `rgba16float` storage image passthrough (`passthrough.tmpl.wgsl`).
    pub passthrough: gpu_compute::vulkan::Kernel,
    /// Separable 5-tap Gaussian blur for storage textures (`blur.tmpl.wgsl`).
    pub blur: gpu_compute::vulkan::Kernel,
    /// Separable 5-tap Gaussian blur for float4 storage buffers (`blur_buffer.tmpl.wgsl`).
    pub blur_buffer: gpu_compute::vulkan::Kernel,
    /// Main film grading compute pipeline (`film_grade_image.tmpl.wgsl`, capture variant).
    pub film_grade_capture: gpu_compute::vulkan::Kernel,
    /// Main film grading compute pipeline (`film_grade_image.tmpl.wgsl`, preview variant).
    pub film_grade_preview: gpu_compute::vulkan::Kernel,
}

#[cfg(not(target_arch = "wasm32"))]
impl VulkanFilmicKernels {
    /// Compiles all 6 Filmic compute kernels (including both capture and preview grading variants)
    /// against `ctx` using `gpu_compute::vulkan::KernelBuilder::template`.
    ///
    /// # Errors
    ///
    /// Returns a [`gpu_compute::vulkan::Error`] if shader expansion or pipeline compilation fails.
    pub fn compile(ctx: &gpu_compute::vulkan::Context) -> gpu_compute::vulkan::Result<Self> {
        let capture_params = embedded::film_grade_image::Params::builder()
            .preview(false)
            .build();
        let preview_params = embedded::film_grade_image::Params::builder()
            .preview(true)
            .build();

        Ok(Self {
            bayer_denoise: ctx
                .kernel_builder()
                .id(KernelId("bayer_denoise"))
                .template(&embedded::bayer_denoise::Params {}.template())
                .build()?,
            demosaic: ctx
                .kernel_builder()
                .id(KernelId("demosaic"))
                .template(&embedded::demosaic::Params::builder().build().template())
                .build()?,
            passthrough: ctx
                .kernel_builder()
                .id(KernelId("passthrough"))
                .template(&embedded::passthrough::Params::builder().build().template())
                .build()?,
            blur: ctx
                .kernel_builder()
                .id(KernelId("blur"))
                .template(&embedded::blur::Params {}.template())
                .build()?,
            blur_buffer: ctx
                .kernel_builder()
                .id(KernelId("blur_buffer"))
                .template(&embedded::blur_buffer::Params {}.template())
                .build()?,
            film_grade_capture: ctx
                .kernel_builder()
                .id(KernelId("film_grade_capture"))
                .template(&capture_params.template())
                .build()?,
            film_grade_preview: ctx
                .kernel_builder()
                .id(KernelId("film_grade_preview"))
                .template(&preview_params.template())
                .build()?,
        })
    }

    /// Compiles a dead-branch-eliminated (`SPECIALIZED = true`) `film_grade_image`
    /// [`gpu_compute::vulkan::Kernel`] for `ctx`.
    ///
    /// # Errors
    ///
    /// Returns a [`gpu_compute::vulkan::Error`] if shader compilation fails.
    pub fn compile_specialized_film_grade(
        ctx: &gpu_compute::vulkan::Context,
        is_preview: bool,
        log_mode: i32,
        lut_enabled: bool,
        tonemap_mode: i32,
        is_raw: i32,
    ) -> gpu_compute::vulkan::Result<gpu_compute::vulkan::Kernel> {
        let params = crate::shaders::specialized_film_grade_params(
            is_preview,
            log_mode,
            i32::from(lut_enabled),
            tonemap_mode,
            is_raw,
            false,
        );
        ctx.kernel_builder()
            .id(KernelId("film_grade_specialized"))
            .template(&params.template())
            .build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn test_filmic_kernels_compile_and_specialize_with_gpu_compute() {
        let Ok(ctx) = gpu_compute::vulkan::Context::new() else {
            return;
        };
        let kernels = FilmicKernels::compile(&ctx)
            .expect("FilmicKernels::compile should succeed on ComputeDevice");

        assert_eq!(kernels.bayer_denoise.id(), KernelId("bayer_denoise"));
        assert_eq!(kernels.demosaic.id(), KernelId("demosaic"));
        assert_eq!(kernels.passthrough.id(), KernelId("passthrough"));
        assert_eq!(kernels.blur.id(), KernelId("blur"));
        assert_eq!(kernels.blur_buffer.id(), KernelId("blur_buffer"));
        assert_eq!(
            kernels.film_grade_capture.id(),
            KernelId("film_grade_capture")
        );
        assert_eq!(
            kernels.film_grade_preview.id(),
            KernelId("film_grade_preview")
        );

        let specialized = FilmicKernels::compile_specialized_film_grade(&ctx, true, 0, true, 1, 1)
            .expect("compile_specialized_film_grade should succeed");
        assert_eq!(specialized.id(), KernelId("film_grade_specialized"));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn test_vulkan_filmic_kernels_and_compute_pipeline_real_gpu() {
        let Ok(ctx) = gpu_compute::vulkan::Context::new() else {
            return;
        };
        let vk_kernels =
            VulkanFilmicKernels::compile(&ctx).expect("VulkanFilmicKernels should compile on GPU");
        assert_eq!(vk_kernels.bayer_denoise.name(), "bayer_denoise");
        assert_eq!(vk_kernels.demosaic.name(), "demosaic");
        assert_eq!(vk_kernels.passthrough.name(), "passthrough");
        assert_eq!(vk_kernels.blur.name(), "blur");

        let device: Arc<dyn ComputeDevice> = Arc::new(ctx);
        let pipeline = FilmicComputePipeline::new(device)
            .expect("FilmicComputePipeline::new should succeed on Vulkan ComputeDevice");
        let rgb_in = vec![128u8; 16 * 16 * 3];
        let recipe = FilmRecipe {
            is_raw: 0,
            ..FilmRecipe::default()
        };
        let out = pipeline
            .process_rgb(&rgb_in, 16, 16, &recipe, None)
            .expect("FilmicComputePipeline::process_rgb should execute on GPU");
        assert_eq!(out.len(), 16 * 16 * 3);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn test_wgpu_filmic_compute_pipeline_real_gpu() {
        let Ok(wgpu_device) = gpu_compute::wgpu::WgpuDevice::new() else {
            return;
        };
        let device: Arc<dyn ComputeDevice> = Arc::new(wgpu_device);
        let pipeline = FilmicComputePipeline::new(device)
            .expect("FilmicComputePipeline::new should succeed on WgpuDevice (WebGPU backend)");
        let rgb_in = vec![128u8; 16 * 16 * 3];
        let recipe = FilmRecipe {
            is_raw: 0,
            ..FilmRecipe::default()
        };
        let out = pipeline
            .process_rgb(&rgb_in, 16, 16, &recipe, None)
            .expect("FilmicComputePipeline::process_rgb should execute on WgpuDevice");
        assert_eq!(out.len(), 16 * 16 * 3);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn test_filmic_compute_pipeline_bayer_denoise_lut_and_async() {
        const TEST_W: u32 = 16;
        const TEST_H: u32 = 16;
        let Ok(ctx) = gpu_compute::vulkan::Context::new() else {
            return;
        };
        let spec_vk =
            VulkanFilmicKernels::compile_specialized_film_grade(&ctx, false, 1, true, 0, 1)
                .expect("VulkanFilmicKernels::compile_specialized_film_grade should succeed");
        assert_eq!(spec_vk.name(), "film_grade_specialized");

        let device: Arc<dyn ComputeDevice> = Arc::new(ctx);
        let pipeline =
            FilmicComputePipeline::new(device).expect("FilmicComputePipeline::new should succeed");
        let debug_str = format!("{pipeline:?}");
        assert!(debug_str.contains("FilmicComputePipeline"));

        // Verify specialized kernel cache hit returns identical Arc pointer
        let k1 = pipeline
            .get_or_create_specialized_kernel(0, true, 0, 1)
            .expect("first specialized kernel compile should succeed");
        let k2 = pipeline
            .get_or_create_specialized_kernel(0, true, 0, 1)
            .expect("cached specialized kernel lookup should succeed");
        assert!(Arc::ptr_eq(&k1, &k2));

        // 16-bit Bayer input with luma denoiser enabled + 33^3 LUT
        let raw_16 = crate::scopes::generate_synthetic_bayer_16bit_le(
            crate::scopes::SyntheticScenePreset::ColorCheckerStudio,
            TEST_W,
            TEST_H,
            400,
            1.0 / 125.0,
            1.2,
            0.0,
        );
        let lut_33 = crate::presets::get_preset_lut_33(crate::presets::FilmStockId::Kodachrome64)
            .expect("Kodachrome64 should have 33^3 LUT");
        let recipe_denoised = FilmRecipe {
            is_raw: 1,
            denoise_luma: 0.4,
            ..FilmRecipe::default()
        };
        let sync_out = pipeline
            .process(&raw_16, TEST_W, TEST_H, &recipe_denoised, Some(&lut_33))
            .expect("sync Bayer process with denoise + LUT should succeed");
        assert_eq!(sync_out.len(), (TEST_W * TEST_H * 3) as usize);

        let mut bayer_fut =
            std::pin::pin!(
                pipeline.process_async(&raw_16, TEST_W, TEST_H, &recipe_denoised, None,)
            );
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        let std::task::Poll::Ready(Ok(async_bayer_out)) = bayer_fut.as_mut().poll(&mut cx) else {
            panic!("process_async should resolve synchronously on Vulkan device");
        };
        assert_eq!(async_bayer_out.len(), (TEST_W * TEST_H * 3) as usize);

        let rgb_in = vec![crate::constants::MID_GRAY_U8; (TEST_W * TEST_H * 3) as usize];
        let default_recipe = FilmRecipe::default();
        let mut rgb_fut = std::pin::pin!(pipeline.process_rgb_async(
            &rgb_in,
            TEST_W,
            TEST_H,
            &default_recipe,
            None,
        ));
        let std::task::Poll::Ready(Ok(async_rgb_out)) = rgb_fut.as_mut().poll(&mut cx) else {
            panic!("process_rgb_async should resolve synchronously on Vulkan device");
        };
        assert_eq!(async_rgb_out.len(), (TEST_W * TEST_H * 3) as usize);
    }
}
