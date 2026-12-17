use ash::{Device, vk};

use crate::vulkan::{
    memory::{GpuBuffer, GpuImage3D},
    pipeline::FilmSimUniforms,
};

const POOL_STORAGE_BUFFER_COUNT: u32 = 20;
const POOL_IMAGE_AND_SAMPLER_COUNT: u32 = 128;
const POOL_COMBINED_SAMPLER_AND_UBO_COUNT: u32 = 32;
const POOL_MAX_SETS: u32 = 128;
const FALLBACK_LUT_DIMENSION: u32 = 1;

pub struct VulkanCommon {
    pub device: Device,
    pub descriptor_pool: vk::DescriptorPool,
    pub fallback_lut: GpuImage3D,
    pub lut_sampler: vk::Sampler,
    pub pipeline_cache: crate::vulkan::pipeline::PersistentPipelineCache,
}

impl std::fmt::Debug for VulkanCommon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VulkanCommon")
            .field("descriptor_pool", &self.descriptor_pool)
            .field("fallback_lut", &self.fallback_lut)
            .field("lut_sampler", &self.lut_sampler)
            .field("pipeline_cache", &self.pipeline_cache)
            .finish_non_exhaustive()
    }
}

impl VulkanCommon {
    /// Creates a new `VulkanCommon` with shared descriptor pool, fallback LUT, and sampler.
    ///
    /// # Errors
    ///
    /// Returns an error if descriptor pool, fallback LUT, or sampler creation fails.
    pub fn new(
        instance: &ash::Instance,
        pdevice: vk::PhysicalDevice,
        device: &Device,
    ) -> Result<Self, String> {
        // Create a descriptor pool that is large enough for both pipelines
        let pool_sizes = [
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(POOL_STORAGE_BUFFER_COUNT),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(POOL_IMAGE_AND_SAMPLER_COUNT),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(POOL_IMAGE_AND_SAMPLER_COUNT),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::SAMPLER)
                .descriptor_count(POOL_IMAGE_AND_SAMPLER_COUNT),
            // Required for YCbCr conversion pass (GLSL shader with combined image sampler)
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .descriptor_count(POOL_COMBINED_SAMPLER_AND_UBO_COUNT),
            // Required for FilmSimUniforms in the film_grade preview pipeline
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(POOL_COMBINED_SAMPLER_AND_UBO_COUNT),
        ];
        let pool_info = vk::DescriptorPoolCreateInfo::default()
            .pool_sizes(&pool_sizes)
            .max_sets(POOL_MAX_SETS)
            .flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET);

        // SAFETY: Valid device handle and pool create info.
        let descriptor_pool = unsafe {
            device
                .create_descriptor_pool(&pool_info, None)
                .map_err(|e| format!("Failed to create descriptor pool: {e:?}"))?
        };

        let fallback_lut = match GpuImage3D::new(instance, pdevice, device, FALLBACK_LUT_DIMENSION)
        {
            Ok(lut) => lut,
            Err(e) => {
                // SAFETY: Pool was created above and must be cleaned up on LUT creation failure.
                unsafe { device.destroy_descriptor_pool(descriptor_pool, None) };
                return Err(format!("Failed to create fallback LUT: {e}"));
            }
        };

        let sampler_info = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .anisotropy_enable(false)
            .mipmap_mode(vk::SamplerMipmapMode::LINEAR);

        // SAFETY: Valid device handle and sampler create info.
        let lut_sampler = match unsafe { device.create_sampler(&sampler_info, None) } {
            Ok(s) => s,
            Err(e) => {
                fallback_lut.destroy(device);
                // SAFETY: Pool must be cleaned up on sampler creation failure.
                unsafe { device.destroy_descriptor_pool(descriptor_pool, None) };
                return Err(format!("Failed to create LUT sampler: {e:?}"));
            }
        };

        let pipeline_cache = match crate::vulkan::pipeline::PersistentPipelineCache::new(
            instance, pdevice, device,
        ) {
            Ok(cache) => cache,
            Err(e) => {
                // SAFETY: Clean up sampler, fallback LUT, and descriptor pool on failure.
                unsafe {
                    device.destroy_sampler(lut_sampler, None);
                    fallback_lut.destroy(device);
                    device.destroy_descriptor_pool(descriptor_pool, None);
                }
                return Err(e);
            }
        };

        Ok(Self {
            device: device.clone(),
            descriptor_pool,
            fallback_lut,
            lut_sampler,
            pipeline_cache,
        })
    }

    /// Flushes the persistent `vk::PipelineCache` binary blob to disk.
    pub fn flush_pipeline_cache(&self) {
        self.pipeline_cache.flush(&self.device);
    }

    /// Allocates a persistently mapped host-coherent `UNIFORM_BUFFER` sized for [`FilmSimUniforms`].
    ///
    /// # Errors
    ///
    /// Returns an error if Vulkan buffer creation, memory allocation, binding, or mapping fails.
    pub fn allocate_film_sim_uniform_buffer(
        &self,
        instance: &ash::Instance,
        pdevice: vk::PhysicalDevice,
    ) -> Result<GpuBuffer, String> {
        GpuBuffer::new_persistently_mapped(
            instance,
            pdevice,
            &self.device,
            size_of::<FilmSimUniforms>() as u64,
            vk::BufferUsageFlags::UNIFORM_BUFFER,
        )
        .map_err(|e| format!("Failed to create persistently mapped film_sim_buffer: {e:?}"))
    }

    /// Updates a persistent [`FilmSimUniforms`] buffer in place without reallocating GPU memory.
    ///
    /// # Errors
    ///
    /// Returns an error if memory mapping or writing to the GPU buffer fails.
    pub fn update_film_sim_uniform_buffer(
        &self,
        buffer: &GpuBuffer,
        uniforms: &FilmSimUniforms,
    ) -> Result<(), String> {
        buffer
            .write_data(&self.device, std::slice::from_ref(uniforms))
            .map_err(|e| format!("Failed to write film sim uniforms: {e:?}"))
    }

    /// Destroys the shared descriptor pool, fallback LUT image, LUT sampler, and pipeline cache.
    ///
    /// The struct must not be used after calling this method.
    pub fn destroy(&self) {
        self.pipeline_cache.flush_and_destroy(&self.device);
        // SAFETY: All handles were created by this device and are no longer in use.
        unsafe {
            self.device.destroy_sampler(self.lut_sampler, None);
            self.fallback_lut.destroy(&self.device);
            self.device
                .destroy_descriptor_pool(self.descriptor_pool, None);
        }
    }
}
