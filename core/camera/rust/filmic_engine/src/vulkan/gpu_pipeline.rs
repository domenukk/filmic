//! GPU image processing pipeline powered by `gpu-compute` (`gpu_compute::vulkan`).

use std::{
    collections::HashMap,
    sync::{Arc, RwLock},
};

use ash::{Device, Instance, vk};
use gpu_compute::vulkan::{Binding, Context, Image2D, Image3D, ImageBarrier, Kernel, Sampler};

pub use crate::gpu_compute_kernels::{BlurPushConstants, PipelineKey};
use crate::{
    gpu_compute_kernels::{
        FilmSimUniforms, VulkanFilmicKernels, create_push_constants, fill_bayer_floats,
        fill_rgb_floats, rgba_f16_to_srgb8,
    },
    recipe::FilmRecipe,
    vulkan::{
        memory::{GpuImage3D, UploadContext},
        pipeline::PushConstants,
    },
};

pub const BINDING_INPUT: u32 = 0;
pub const BINDING_OUTPUT: u32 = 1;
pub const BINDING_LUT_TEX: u32 = 2;
pub const BINDING_LUT_SAMP: u32 = 3;
pub const BINDING_TIME: u32 = 4;
pub const BINDING_SETTINGS: u32 = 5;
pub const BINDING_DIRECTION: u32 = 6;

/// Hardware-accelerated Vulkan compute pipeline backed by [`gpu_compute::vulkan::Context`]
/// and [`VulkanFilmicKernels`].
pub struct GpuPipeline {
    pub common: crate::vulkan::common::VulkanCommon,
    pub compute_ctx: Context,
    pub kernels: VulkanFilmicKernels,
    pub fallback_lut: Image3D,
    pub lut_sampler: Sampler,
    pub(crate) specialized_kernels: RwLock<HashMap<PipelineKey, Arc<Kernel>>>,
}

impl std::fmt::Debug for GpuPipeline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GpuPipeline")
            .field("common", &self.common)
            .field("compute_ctx", &self.compute_ctx)
            .field("kernels", &self.kernels)
            .field("fallback_lut", &self.fallback_lut)
            .field("lut_sampler", &self.lut_sampler)
            .finish_non_exhaustive()
    }
}

impl GpuPipeline {
    /// Creates a new [`GpuPipeline`] wrapping an existing Vulkan `Instance`, `PhysicalDevice`, and `Device`
    /// via [`Context::from_raw_device`].
    ///
    /// # Errors
    ///
    /// Returns an error if `gpu-compute` context creation, shader compilation, or resource setup fails.
    pub fn new(
        instance: &Instance,
        pdevice: vk::PhysicalDevice,
        device: &Device,
    ) -> Result<Self, String> {
        let compute_ctx = Context::from_raw_device(instance, pdevice, device)
            .map_err(|e| format!("Failed to create gpu-compute Vulkan context: {e}"))?;
        Self::from_compute_context(compute_ctx)
    }

    /// Creates a new [`GpuPipeline`] directly from an initialized [`gpu_compute::vulkan::Context`].
    ///
    /// # Errors
    ///
    /// Returns an error if shader compilation or fallback LUT/sampler allocation fails.
    pub fn from_compute_context(compute_ctx: Context) -> Result<Self, String> {
        let common = crate::vulkan::common::VulkanCommon::new(
            compute_ctx.raw_instance(),
            compute_ctx.raw_physical_device(),
            compute_ctx.raw_device(),
        )?;
        let kernels = VulkanFilmicKernels::compile(&compute_ctx)
            .map_err(|e| format!("Failed to compile VulkanFilmicKernels: {e}"))?;
        let fallback_lut = match Image3D::new(&compute_ctx, 1) {
            Ok(lut) => lut,
            Err(e) => {
                common.destroy();
                return Err(format!("Failed to create gpu-compute fallback LUT: {e}"));
            }
        };
        let lut_sampler = match Sampler::new_linear_clamp(&compute_ctx) {
            Ok(samp) => samp,
            Err(e) => {
                common.destroy();
                return Err(format!("Failed to create gpu-compute LUT sampler: {e}"));
            }
        };

        Ok(Self {
            common,
            compute_ctx,
            kernels,
            fallback_lut,
            lut_sampler,
            specialized_kernels: RwLock::new(HashMap::new()),
        })
    }

    /// Builds a [`PushConstants`] struct from the current image dimensions, recipe,
    /// and LUT state, suitable for pushing to the GPU shader pipeline.
    #[must_use]
    pub fn create_push_constants(
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        time: f32,
        lut_enabled: bool,
    ) -> PushConstants {
        create_push_constants(width, height, recipe, time, lut_enabled)
    }

    fn resolve_time(recipe: &FilmRecipe) -> Result<f32, String> {
        if recipe.time == 0.0 {
            Ok(std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|e| format!("Failed to get system time: {e}"))?
                .as_secs_f32()
                % 1000.0)
        } else {
            Ok(recipe.time % 1000.0)
        }
    }

    /// Retrieves a cached specialized `film_grade_image` [`Kernel`] or compiles and caches a new one.
    ///
    /// # Errors
    ///
    /// Returns an error if the cache lock is poisoned or shader compilation fails.
    pub fn get_or_create_specialized_kernel(
        &self,
        log_mode: i32,
        lut_enabled: bool,
        tonemap_mode: i32,
        is_raw: i32,
    ) -> Result<Arc<Kernel>, String> {
        let key = PipelineKey {
            log_mode,
            lut_enabled,
            tonemap_mode,
            is_raw,
        };
        {
            let cache = self
                .specialized_kernels
                .read()
                .map_err(|e| format!("Failed to read-lock specialized kernel cache: {e:?}"))?;
            if let Some(kernel) = cache.get(&key) {
                return Ok(Arc::clone(kernel));
            }
        }

        let mut cache = self
            .specialized_kernels
            .write()
            .map_err(|e| format!("Failed to write-lock specialized kernel cache: {e:?}"))?;
        if let Some(kernel) = cache.get(&key) {
            return Ok(Arc::clone(kernel));
        }

        let compiled = Arc::new(
            VulkanFilmicKernels::compile_specialized_film_grade(
                &self.compute_ctx,
                false,
                log_mode,
                lut_enabled,
                tonemap_mode,
                is_raw,
            )
            .map_err(|e| format!("Failed to compile specialized capture kernel: {e}"))?,
        );
        cache.insert(key, Arc::clone(&compiled));
        Ok(compiled)
    }

    /// Processes raw Bayer image data through `bayer_denoise` (when `denoise_luma > 0`),
    /// `demosaic`, separable Gaussian `blur`, and `film_grade_image` via `gpu-compute`.
    ///
    /// # Errors
    ///
    /// Returns an error if resource allocation, GPU command recording/submission, or readback fails.
    pub fn process(
        &self,
        _ctx: &UploadContext,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut: Option<&GpuImage3D>,
    ) -> Result<Vec<u8>, String> {
        let lut_binding = lut.map(|l| l as &dyn Binding);
        self.process_with_lut_binding(raw_bytes, width, height, recipe, lut_binding)
    }

    /// Processes raw Bayer image data using any `gpu-compute` 3D LUT [`Binding`] (`Image3D` or `GpuImage3D`).
    ///
    /// # Errors
    ///
    /// Returns an error if resource allocation, GPU command recording/submission, or readback fails.
    pub fn process_with_lut_binding(
        &self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut: Option<&dyn Binding>,
    ) -> Result<Vec<u8>, String> {
        let pixel_count = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| "Buffer size overflow".to_string())?;
        let expected_16bit = pixel_count
            .checked_mul(2)
            .ok_or_else(|| "Buffer size overflow".to_string())?;
        let is_16bit = raw_bytes.len() == expected_16bit;

        let input_bayer = self
            .compute_ctx
            .storage_with::<f32>(pixel_count, |dst| {
                fill_bayer_floats(dst, raw_bytes, is_16bit);
            })
            .map_err(|e| format!("Failed to allocate input Bayer buffer: {e}"))?;
        let denoised_bayer = if recipe.denoise_luma > 0.0 {
            Some(
                self.compute_ctx
                    .storage_uninit::<f32>(pixel_count)
                    .map_err(|e| format!("Failed to allocate denoised Bayer buffer: {e}"))?,
            )
        } else {
            None
        };

        let intermediate_img = Image2D::new_rgba16f(&self.compute_ctx, width, height)
            .map_err(|e| format!("Failed to allocate intermediate image: {e}"))?;

        let time = Self::resolve_time(recipe)?;
        let pc = Self::create_push_constants(width, height, recipe, time, lut.is_some());

        let mut cmd = self
            .compute_ctx
            .command_list()
            .map_err(|e| format!("Failed to create command list: {e}"))?;
        cmd.begin()
            .map_err(|e| format!("Failed to begin command list: {e}"))?;
        cmd.image_barrier(&ImageBarrier::to_general(&intermediate_img))
            .map_err(|e| format!("Failed to transition intermediate image: {e}"))?;

        if let Some(ref denoised) = denoised_bayer {
            cmd.dispatch_pushed(
                &self.kernels.bayer_denoise,
                self.kernels.bayer_denoise.grid(width, height),
                &[&input_bayer as &dyn Binding, denoised],
                &pc,
            )
            .map_err(|e| format!("Failed to record bayer_denoise dispatch: {e}"))?;
            cmd.barrier_compute()
                .map_err(|e| format!("Failed to record bayer_denoise barrier: {e}"))?;
            cmd.dispatch_pushed(
                &self.kernels.demosaic,
                self.kernels.demosaic.grid(width, height),
                &[denoised as &dyn Binding, &intermediate_img],
                &pc,
            )
            .map_err(|e| format!("Failed to record demosaic dispatch: {e}"))?;
        } else {
            cmd.dispatch_pushed(
                &self.kernels.demosaic,
                self.kernels.demosaic.grid(width, height),
                &[&input_bayer as &dyn Binding, &intermediate_img],
                &pc,
            )
            .map_err(|e| format!("Failed to record demosaic dispatch: {e}"))?;
        }

        self.execute_blur_and_grade(cmd, &intermediate_img, (width, height), recipe, lut, &pc)
    }

    /// Processes pre-demosaiced RGB image data through `passthrough`, separable Gaussian `blur`,
    /// and `film_grade_image` via `gpu-compute`.
    ///
    /// # Errors
    ///
    /// Returns an error if resource allocation, GPU execution, or readback fails.
    pub fn process_rgb(
        &self,
        _ctx: &UploadContext,
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut: Option<&GpuImage3D>,
    ) -> Result<Vec<u8>, String> {
        let lut_binding = lut.map(|l| l as &dyn Binding);
        self.process_rgb_with_lut_binding(rgb_bytes, width, height, recipe, lut_binding)
    }

    /// Processes pre-demosaiced RGB image data using any `gpu-compute` 3D LUT [`Binding`] (`Image3D` or `GpuImage3D`).
    ///
    /// # Errors
    ///
    /// Returns an error if resource allocation, GPU execution, or readback fails.
    pub fn process_rgb_with_lut_binding(
        &self,
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut: Option<&dyn Binding>,
    ) -> Result<Vec<u8>, String> {
        let pixel_count = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| "Buffer size overflow".to_string())?;

        let input_rgb = self
            .compute_ctx
            .storage_with::<[f32; 4]>(pixel_count, |dst| {
                fill_rgb_floats(dst, rgb_bytes);
            })
            .map_err(|e| format!("Failed to allocate input RGB buffer: {e}"))?;
        let intermediate_img = Image2D::new_rgba16f(&self.compute_ctx, width, height)
            .map_err(|e| format!("Failed to allocate intermediate image: {e}"))?;

        let time = Self::resolve_time(recipe)?;
        let pc = Self::create_push_constants(width, height, recipe, time, lut.is_some());

        let mut cmd = self
            .compute_ctx
            .command_list()
            .map_err(|e| format!("Failed to create command list: {e}"))?;
        cmd.begin()
            .map_err(|e| format!("Failed to begin command list: {e}"))?;
        cmd.image_barrier(&ImageBarrier::to_general(&intermediate_img))
            .map_err(|e| format!("Failed to transition intermediate image: {e}"))?;

        cmd.dispatch_pushed(
            &self.kernels.passthrough,
            self.kernels.passthrough.grid(width, height),
            &[&input_rgb as &dyn Binding, &intermediate_img],
            &pc,
        )
        .map_err(|e| format!("Failed to record passthrough dispatch: {e}"))?;

        self.execute_blur_and_grade(cmd, &intermediate_img, (width, height), recipe, lut, &pc)
    }

    fn execute_blur_and_grade(
        &self,
        mut cmd: gpu_compute::vulkan::CommandList,
        intermediate_img: &Image2D,
        (width, height): (u32, u32),
        recipe: &FilmRecipe,
        lut: Option<&dyn Binding>,
        pc: &PushConstants,
    ) -> Result<Vec<u8>, String> {
        let output_img = Image2D::new_rgba16f(&self.compute_ctx, width, height)
            .map_err(|e| format!("Failed to allocate output image: {e}"))?;

        cmd.image_barrier(&ImageBarrier::general_to_shader_read(intermediate_img))
            .map_err(|e| format!("Failed to transition intermediate image to shader read: {e}"))?;
        cmd.image_barrier(&ImageBarrier::to_general(&output_img))
            .map_err(|e| format!("Failed to transition output image: {e}"))?;

        let sampled_inter = intermediate_img.as_sampled_optimal();
        let (_temp_blur_img, blurred_img) = if recipe.halation_amount > 0.0 {
            let temp_blur = Image2D::new_rgba16f(&self.compute_ctx, width, height)
                .map_err(|e| format!("Failed to allocate temp blur image: {e}"))?;
            let blurred = Image2D::new_rgba16f(&self.compute_ctx, width, height)
                .map_err(|e| format!("Failed to allocate blurred image: {e}"))?;

            cmd.image_barrier(&ImageBarrier::to_general(&temp_blur))
                .map_err(|e| format!("Failed to transition temp blur image: {e}"))?;
            cmd.image_barrier(&ImageBarrier::to_general(&blurred))
                .map_err(|e| format!("Failed to transition blurred image: {e}"))?;

            let blur_pc_h = BlurPushConstants::horizontal(width, height);
            cmd.dispatch_pushed(
                &self.kernels.blur,
                self.kernels.blur.grid(width, height),
                &[&sampled_inter as &dyn Binding, &temp_blur],
                &blur_pc_h,
            )
            .map_err(|e| format!("Failed to record horizontal blur dispatch: {e}"))?;
            cmd.image_barrier(&ImageBarrier::general_to_shader_read(&temp_blur))
                .map_err(|e| format!("Failed to transition temp blur image to shader read: {e}"))?;

            let sampled_temp = temp_blur.as_sampled_optimal();
            let blur_pc_v = BlurPushConstants::vertical(width, height);
            cmd.dispatch_pushed(
                &self.kernels.blur,
                self.kernels.blur.grid(width, height),
                &[&sampled_temp as &dyn Binding, &blurred],
                &blur_pc_v,
            )
            .map_err(|e| format!("Failed to record vertical blur dispatch: {e}"))?;
            cmd.image_barrier(&ImageBarrier::general_to_shader_read(&blurred))
                .map_err(|e| format!("Failed to transition blurred image to shader read: {e}"))?;
            (Some(temp_blur), Some(blurred))
        } else {
            (None, None)
        };

        let uniforms = FilmSimUniforms::from_matrix(recipe.color_matrix_array(), recipe.saturation);
        let film_sim_buf = self
            .compute_ctx
            .uniform_from(&[uniforms])
            .map_err(|e| format!("Failed to allocate FilmSimUniforms buffer: {e}"))?;

        let spec_kernel = self.get_or_create_specialized_kernel(
            recipe.log_mode,
            lut.is_some(),
            recipe.tonemap_mode,
            recipe.is_raw,
        )?;
        let sampled_blurred = blurred_img
            .as_ref()
            .map_or(sampled_inter, Image2D::as_sampled_optimal);
        let lut_binding: &dyn Binding = lut.unwrap_or(&self.fallback_lut);

        cmd.dispatch_pushed(
            &spec_kernel,
            spec_kernel.grid(width, height),
            &[
                &sampled_inter as &dyn Binding,
                &output_img,
                lut_binding,
                &self.lut_sampler,
                &sampled_blurred,
                &film_sim_buf,
            ],
            pc,
        )
        .map_err(|e| format!("Failed to record main film_grade dispatch: {e}"))?;

        let pixel_count = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| "Buffer size overflow".to_string())?;
        let half_count = pixel_count
            .checked_mul(4)
            .ok_or_else(|| "Buffer size overflow".to_string())?;
        let readback_buf = self
            .compute_ctx
            .storage_uninit::<u16>(half_count)
            .map_err(|e| format!("Failed to allocate readback buffer: {e}"))?;

        cmd.image_barrier(&ImageBarrier::general_to_transfer_src(&output_img))
            .map_err(|e| format!("Failed to transition output image to transfer src: {e}"))?;
        cmd.copy_image2d_to_buffer(
            &output_img,
            vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
            &readback_buf,
        )
        .map_err(|e| format!("Failed to record copy_image2d_to_buffer: {e}"))?;

        cmd.submit_and_wait()
            .map_err(|e| format!("GPU command submission failed: {e}"))?;

        readback_buf
            .with_slice(|half_slice| rgba_f16_to_srgb8(half_slice, pixel_count))
            .map_err(|e| format!("Failed to read back GPU buffer: {e}"))
    }

    /// Uploads a flat RGBA32F 3D LUT slice (`dim * dim * dim * 4` floats) into a [`GpuImage3D`].
    ///
    /// # Errors
    ///
    /// Returns an error if the slice length is not a valid cube or GPU upload fails.
    pub fn upload_lut_slice(&self, lut_floats: &[f32], dim: u32) -> Result<GpuImage3D, String> {
        let expected_len = (dim as usize)
            .saturating_mul(dim as usize)
            .saturating_mul(dim as usize)
            .saturating_mul(4);
        if lut_floats.len() < expected_len || dim == 0 {
            return Err(format!(
                "Invalid 3D LUT slice length {} for dimension {dim}",
                lut_floats.len()
            ));
        }
        let lut_img = GpuImage3D::new(
            self.compute_ctx.raw_instance(),
            self.compute_ctx.raw_physical_device(),
            self.compute_ctx.raw_device(),
            dim,
        )
        .map_err(|e| format!("Failed to allocate 3D LUT image: {e}"))?;
        let byte_size = size_of_val(&lut_floats[..expected_len]) as u64;
        if let Err(e) = lut_img.write_data(
            self.compute_ctx.raw_device(),
            &lut_floats[..expected_len],
            byte_size,
        ) {
            lut_img.destroy(self.compute_ctx.raw_device());
            return Err(format!("Failed to upload 3D LUT data: {e}"));
        }
        Ok(lut_img)
    }

    /// Releases resources owned by `self.common` and clears cached specialized kernels.
    pub fn destroy(&self) {
        let mut cache = self
            .specialized_kernels
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        cache.clear();
        self.common.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipe::FilmRecipe;

    #[test]
    fn test_create_push_constants() {
        let recipe = FilmRecipe {
            curves_midpoint: 0.5,
            vignette_amount: 0.2,
            grain_amount: 0.1,
            ..FilmRecipe::default()
        };
        let pc = GpuPipeline::create_push_constants(1920, 1080, &recipe, 123.45, false);
        assert_eq!(pc.width.to_bits(), 1920.0_f32.to_bits());
        assert_eq!(pc.height.to_bits(), 1080.0_f32.to_bits());
        assert_eq!(pc.time.to_bits(), 123.45_f32.to_bits());
        assert_eq!(pc.curves_midpoint.to_bits(), 0.5_f32.to_bits());
        assert_eq!(pc.vignette_amount.to_bits(), 0.2_f32.to_bits());
        assert_eq!(pc.grain_amount.to_bits(), 0.1_f32.to_bits());
    }

    #[test]
    fn test_pipeline_key_equality_and_hashing() {
        use std::{
            collections::hash_map::DefaultHasher,
            hash::{Hash, Hasher},
        };

        let key1 = PipelineKey {
            log_mode: 1,
            lut_enabled: true,
            tonemap_mode: 2,
            is_raw: 1,
        };
        let key2 = PipelineKey {
            log_mode: 1,
            lut_enabled: true,
            tonemap_mode: 2,
            is_raw: 1,
        };
        let key3 = PipelineKey {
            log_mode: 1,
            lut_enabled: false,
            tonemap_mode: 2,
            is_raw: 1,
        };

        assert_eq!(key1, key2);
        assert_ne!(key1, key3);

        let mut s1 = DefaultHasher::new();
        key1.hash(&mut s1);
        let h1 = s1.finish();

        let mut s2 = DefaultHasher::new();
        key2.hash(&mut s2);
        let h2 = s2.finish();

        let mut s3 = DefaultHasher::new();
        key3.hash(&mut s3);
        let h3 = s3.finish();

        assert_eq!(h1, h2);
        assert_ne!(h1, h3);
    }
}
