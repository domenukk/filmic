use ash::{Device, vk};

use crate::vulkan::{
    memory::GpuImage3D,
    shader_bindings::{blur, demosaic, passthrough},
};

macro_rules! compute_bindings {
    ($($binding:expr => $ty:expr),* $(,)?) => {
        [
            $(
                vk::DescriptorSetLayoutBinding::default()
                    .binding($binding)
                    .descriptor_type($ty)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
            ),*
        ]
    };
}

pub struct VulkanCommon {
    pub device: Device,
    pub descriptor_pool: vk::DescriptorPool,
    pub fallback_lut: GpuImage3D,
    pub lut_sampler: vk::Sampler,
}

impl std::fmt::Debug for VulkanCommon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VulkanCommon")
            .field("descriptor_pool", &self.descriptor_pool)
            .field("fallback_lut", &self.fallback_lut)
            .field("lut_sampler", &self.lut_sampler)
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
                .descriptor_count(20),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(100),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(100),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::SAMPLER)
                .descriptor_count(100),
            // Required for YCbCr conversion pass (GLSL shader with combined image sampler)
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .descriptor_count(10),
            // Required for FilmSimUniforms in the film_grade preview pipeline
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(10),
        ];
        let pool_info = vk::DescriptorPoolCreateInfo::default()
            .pool_sizes(&pool_sizes)
            .max_sets(100)
            .flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET);

        // SAFETY: Valid device handle and pool create info.
        let descriptor_pool = unsafe {
            device
                .create_descriptor_pool(&pool_info, None)
                .map_err(|e| format!("Failed to create descriptor pool: {e:?}"))?
        };

        let fallback_lut = match GpuImage3D::new(instance, pdevice, device, 1) {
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

        Ok(Self {
            device: device.clone(),
            descriptor_pool,
            fallback_lut,
            lut_sampler,
        })
    }

    /// Destroys the shared descriptor pool, fallback LUT image, and LUT sampler.
    ///
    /// The struct must not be used after calling this method.
    pub fn destroy(&self) {
        // SAFETY: All handles were created by this device and are no longer in use.
        unsafe {
            self.device.destroy_sampler(self.lut_sampler, None);
            self.fallback_lut.destroy(&self.device);
            self.device
                .destroy_descriptor_pool(self.descriptor_pool, None);
        }
    }

    /// Creates a compute pipeline with its descriptor set layout and pipeline layout from `bindings` and `shader_source`.
    ///
    /// # Errors
    ///
    /// Returns an error if any Vulkan object creation (descriptor set layout, pipeline layout, shader, or pipeline) fails.
    fn create_compute_pipeline_with_bindings(
        &self,
        label: &str,
        bindings: &[vk::DescriptorSetLayoutBinding<'_>],
        push_constant_ranges: &[vk::PushConstantRange],
        shader_source: &str,
    ) -> Result<(vk::DescriptorSetLayout, vk::PipelineLayout, vk::Pipeline), String> {
        let device = &self.device;
        let layout_info = vk::DescriptorSetLayoutCreateInfo::default().bindings(bindings);
        // SAFETY: Valid device and layout create info.
        let desc_layout = unsafe {
            device
                .create_descriptor_set_layout(&layout_info, None)
                .map_err(|e| format!("Failed to create {label} layout: {e:?}"))?
        };

        let pipeline_layout_info = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(std::slice::from_ref(&desc_layout))
            .push_constant_ranges(push_constant_ranges);
        // SAFETY: Valid device, descriptor set layout, and push constant ranges.
        let pipeline_layout =
            match unsafe { device.create_pipeline_layout(&pipeline_layout_info, None) } {
                Ok(layout) => layout,
                Err(e) => {
                    // SAFETY: Layout was created above and must be cleaned up on error.
                    unsafe { device.destroy_descriptor_set_layout(desc_layout, None) };
                    return Err(format!("Failed to create {label} pipeline layout: {e:?}"));
                }
            };

        let shader = match crate::vulkan::pipeline::create_compute_shader(device, shader_source) {
            Ok(s) => s,
            Err(e) => {
                // SAFETY: Cleaning up pipeline layout and descriptor set layout on shader creation failure.
                unsafe {
                    device.destroy_pipeline_layout(pipeline_layout, None);
                    device.destroy_descriptor_set_layout(desc_layout, None);
                }
                return Err(format!("Failed to create {label} shader: {e}"));
            }
        };

        let stage = vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(shader.module())
            .name(c"main");
        let pipe_info = vk::ComputePipelineCreateInfo::default()
            .stage(stage)
            .layout(pipeline_layout);
        // SAFETY: Valid device, pipeline layout, and shader module.
        let pipeline = match unsafe {
            device.create_compute_pipelines(vk::PipelineCache::null(), &[pipe_info], None)
        } {
            Ok(pipelines) => pipelines[0],
            Err((_, err)) => {
                // SAFETY: Cleaning up pipeline and descriptor set layouts on pipeline creation failure.
                unsafe {
                    device.destroy_pipeline_layout(pipeline_layout, None);
                    device.destroy_descriptor_set_layout(desc_layout, None);
                }
                return Err(format!("Failed to create {label} pipeline: {err:?}"));
            }
        };

        Ok((desc_layout, pipeline_layout, pipeline))
    }

    /// Creates the demosaic compute pipeline with its descriptor set layout and pipeline layout.
    ///
    /// # Errors
    ///
    /// Returns an error if any Vulkan object creation (layout, pipeline, shader) fails.
    pub fn create_demosaic_pipeline(
        &self,
        push_constant_ranges: &[vk::PushConstantRange],
    ) -> Result<(vk::DescriptorSetLayout, vk::PipelineLayout, vk::Pipeline), String> {
        let bindings = compute_bindings![
            demosaic::INPUT_PIXELS => vk::DescriptorType::STORAGE_BUFFER,
            demosaic::OUTPUT_TEX => vk::DescriptorType::STORAGE_IMAGE,
        ];
        self.create_compute_pipeline_with_bindings(
            "demosaic",
            &bindings,
            push_constant_ranges,
            demosaic::SOURCE,
        )
    }

    /// Creates the passthrough compute pipeline with its descriptor set layout and pipeline layout.
    ///
    /// # Errors
    ///
    /// Returns an error if any Vulkan object creation (layout, pipeline, shader) fails.
    pub fn create_passthrough_pipeline(
        &self,
        push_constant_ranges: &[vk::PushConstantRange],
    ) -> Result<(vk::DescriptorSetLayout, vk::PipelineLayout, vk::Pipeline), String> {
        let bindings = compute_bindings![
            passthrough::INPUT_PIXELS => vk::DescriptorType::STORAGE_BUFFER,
            passthrough::OUTPUT_TEX => vk::DescriptorType::STORAGE_IMAGE,
        ];
        self.create_compute_pipeline_with_bindings(
            "passthrough",
            &bindings,
            push_constant_ranges,
            passthrough::SOURCE,
        )
    }

    /// Creates the blur compute pipeline with its descriptor set layout and pipeline layout.
    ///
    /// # Errors
    ///
    /// Returns an error if any Vulkan object creation (layout, pipeline, shader) fails.
    pub fn create_blur_pipeline(
        &self,
        push_constant_ranges: &[vk::PushConstantRange],
    ) -> Result<(vk::DescriptorSetLayout, vk::PipelineLayout, vk::Pipeline), String> {
        let bindings = compute_bindings![
            blur::INPUT_TEXTURE => vk::DescriptorType::SAMPLED_IMAGE,
            blur::OUTPUT_TEXTURE => vk::DescriptorType::STORAGE_IMAGE,
        ];
        self.create_compute_pipeline_with_bindings(
            "blur",
            &bindings,
            push_constant_ranges,
            blur::SOURCE,
        )
    }

    /// Creates the main film-grade compute pipeline with its descriptor set layout and pipeline layout.
    ///
    /// # Errors
    ///
    /// Returns an error if any Vulkan object creation (layout, pipeline, shader) fails.
    pub fn create_main_pipeline(
        &self,
        push_constant_ranges: &[vk::PushConstantRange],
        shader_source: &str,
        is_preview: bool,
    ) -> Result<(vk::DescriptorSetLayout, vk::PipelineLayout, vk::Pipeline), String> {
        let bindings = Self::main_descriptor_bindings(is_preview);
        self.create_compute_pipeline_with_bindings(
            "main",
            &bindings,
            push_constant_ranges,
            shader_source,
        )
    }

    /// Creates the descriptor set layout bindings for the main film-grade pipeline.
    fn main_descriptor_bindings(is_preview: bool) -> Vec<vk::DescriptorSetLayoutBinding<'static>> {
        use crate::vulkan::shader_bindings::film_grade_image_preview as bindings;

        let mut bindings_list = compute_bindings![
            bindings::INPUT_TEX => vk::DescriptorType::SAMPLED_IMAGE,
            bindings::OUTPUT_TEX => vk::DescriptorType::STORAGE_IMAGE,
            bindings::LUT_TEX => vk::DescriptorType::SAMPLED_IMAGE,
            bindings::LUT_SAMP => vk::DescriptorType::SAMPLER,
            bindings::BLURRED_TEX => vk::DescriptorType::SAMPLED_IMAGE,
            bindings::FILM_SIM => vk::DescriptorType::UNIFORM_BUFFER,
        ]
        .to_vec();

        if is_preview {
            bindings_list.extend(compute_bindings![
                bindings::INPUT_SAMP => vk::DescriptorType::SAMPLER,
            ]);
        }

        bindings_list
    }
}
