use ash::{Device, vk};

use crate::vulkan::{
    memory::GpuImage3D,
    shader_bindings::{blur, demosaic, passthrough},
};

macro_rules! compute_bindings {
    ($($binding:expr => $ty:expr),* $(,)?) => {
        [
            $(
                vk::DescriptorSetLayoutBinding::builder()
                    .binding($binding)
                    .descriptor_type($ty)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
                    .build()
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
            vk::DescriptorPoolSize::builder()
                .ty(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(20)
                .build(),
            vk::DescriptorPoolSize::builder()
                .ty(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(100)
                .build(),
            vk::DescriptorPoolSize::builder()
                .ty(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(100)
                .build(),
            vk::DescriptorPoolSize::builder()
                .ty(vk::DescriptorType::SAMPLER)
                .descriptor_count(100)
                .build(),
            // Required for YCbCr conversion pass (GLSL shader with combined image sampler)
            vk::DescriptorPoolSize::builder()
                .ty(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .descriptor_count(10)
                .build(),
            // Required for FilmSimUniforms in the film_grade preview pipeline
            vk::DescriptorPoolSize::builder()
                .ty(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(10)
                .build(),
        ];
        let pool_info = vk::DescriptorPoolCreateInfo::builder()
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

        let sampler_info = vk::SamplerCreateInfo::builder()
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

    /// Creates the demosaic compute pipeline with its descriptor set layout and pipeline layout.
    ///
    /// # Errors
    ///
    /// Returns an error if any Vulkan object creation (layout, pipeline, shader) fails.
    pub fn create_demosaic_pipeline(
        &self,
        push_constant_ranges: &[vk::PushConstantRange],
    ) -> Result<(vk::DescriptorSetLayout, vk::PipelineLayout, vk::Pipeline), String> {
        let device = &self.device;
        let demosaic_bindings = compute_bindings![
            demosaic::INPUT_PIXELS => vk::DescriptorType::STORAGE_BUFFER,
            demosaic::OUTPUT_TEX => vk::DescriptorType::STORAGE_IMAGE,
        ];
        let demosaic_layout_info =
            vk::DescriptorSetLayoutCreateInfo::builder().bindings(&demosaic_bindings);
        // SAFETY: Valid device and layout create info.
        let demosaic_layout = unsafe {
            device
                .create_descriptor_set_layout(&demosaic_layout_info, None)
                .map_err(|e| format!("Failed to create demosaic layout: {e:?}"))?
        };

        let demosaic_pipeline_layout_info = vk::PipelineLayoutCreateInfo::builder()
            .set_layouts(std::slice::from_ref(&demosaic_layout))
            .push_constant_ranges(push_constant_ranges);
        // SAFETY: Valid device, descriptor set layout, and push constant ranges.
        let demosaic_pipeline_layout =
            match unsafe { device.create_pipeline_layout(&demosaic_pipeline_layout_info, None) } {
                Ok(layout) => layout,
                Err(e) => {
                    // SAFETY: Layout was created above and must be cleaned up on error.
                    unsafe { device.destroy_descriptor_set_layout(demosaic_layout, None) };
                    return Err(format!("Failed to create demosaic pipeline layout: {e:?}"));
                }
            };

        let shader_source = demosaic::SOURCE;

        let demosaic_shader =
            match crate::vulkan::pipeline::create_compute_shader(device, shader_source) {
                Ok(s) => s,
                Err(e) => {
                    // SAFETY: Cleaning up pipeline layout and descriptor set layout on shader creation failure.
                    unsafe {
                        device.destroy_pipeline_layout(demosaic_pipeline_layout, None);
                        device.destroy_descriptor_set_layout(demosaic_layout, None);
                    }
                    return Err(format!("Failed to create demosaic shader: {e}"));
                }
            };

        let main_name = c"main";
        let demosaic_stage = vk::PipelineShaderStageCreateInfo::builder()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(demosaic_shader.module())
            .name(main_name);
        let demosaic_pipe_info = vk::ComputePipelineCreateInfo::builder()
            .stage(demosaic_stage.build())
            .layout(demosaic_pipeline_layout);
        // SAFETY: Valid device, pipeline layout, and shader module.
        let demosaic_pipeline = match unsafe {
            device.create_compute_pipelines(
                vk::PipelineCache::null(),
                &[demosaic_pipe_info.build()],
                None,
            )
        } {
            Ok(pipelines) => pipelines[0],
            Err((_, err)) => {
                // SAFETY: Cleaning up pipeline and descriptor set layouts on pipeline creation failure.
                unsafe {
                    device.destroy_pipeline_layout(demosaic_pipeline_layout, None);
                    device.destroy_descriptor_set_layout(demosaic_layout, None);
                }
                return Err(format!("Failed to create demosaic pipeline: {err:?}"));
            }
        };

        Ok((demosaic_layout, demosaic_pipeline_layout, demosaic_pipeline))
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
        let device = &self.device;
        let passthrough_bindings = compute_bindings![
            passthrough::INPUT_PIXELS => vk::DescriptorType::STORAGE_BUFFER,
            passthrough::OUTPUT_TEX => vk::DescriptorType::STORAGE_IMAGE,
        ];
        let passthrough_layout_info =
            vk::DescriptorSetLayoutCreateInfo::builder().bindings(&passthrough_bindings);
        // SAFETY: Valid device and layout create info.
        let passthrough_layout = unsafe {
            device
                .create_descriptor_set_layout(&passthrough_layout_info, None)
                .map_err(|e| format!("Failed to create passthrough layout: {e:?}"))?
        };

        let passthrough_pipeline_layout_info = vk::PipelineLayoutCreateInfo::builder()
            .set_layouts(std::slice::from_ref(&passthrough_layout))
            .push_constant_ranges(push_constant_ranges);
        // SAFETY: Valid device, descriptor set layout, and push constant ranges.
        let passthrough_pipeline_layout =
            match unsafe { device.create_pipeline_layout(&passthrough_pipeline_layout_info, None) }
            {
                Ok(layout) => layout,
                Err(e) => {
                    // SAFETY: Layout was created above and must be cleaned up on error.
                    unsafe { device.destroy_descriptor_set_layout(passthrough_layout, None) };
                    return Err(format!(
                        "Failed to create passthrough pipeline layout: {e:?}"
                    ));
                }
            };

        let shader_source = passthrough::SOURCE;

        let passthrough_shader =
            match crate::vulkan::pipeline::create_compute_shader(device, shader_source) {
                Ok(s) => s,
                Err(e) => {
                    // SAFETY: Cleaning up pipeline layout and descriptor set layout on shader creation failure.
                    unsafe {
                        device.destroy_pipeline_layout(passthrough_pipeline_layout, None);
                        device.destroy_descriptor_set_layout(passthrough_layout, None);
                    }
                    return Err(format!("Failed to create passthrough shader: {e}"));
                }
            };

        let main_name = c"main";
        let passthrough_stage = vk::PipelineShaderStageCreateInfo::builder()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(passthrough_shader.module())
            .name(main_name);
        let passthrough_pipe_info = vk::ComputePipelineCreateInfo::builder()
            .stage(passthrough_stage.build())
            .layout(passthrough_pipeline_layout);
        // SAFETY: Valid device, pipeline layout, and shader module.
        let passthrough_pipeline = match unsafe {
            device.create_compute_pipelines(
                vk::PipelineCache::null(),
                &[passthrough_pipe_info.build()],
                None,
            )
        } {
            Ok(pipelines) => pipelines[0],
            Err((_, err)) => {
                // SAFETY: Cleaning up pipeline and descriptor set layouts on pipeline creation failure.
                unsafe {
                    device.destroy_pipeline_layout(passthrough_pipeline_layout, None);
                    device.destroy_descriptor_set_layout(passthrough_layout, None);
                }
                return Err(format!("Failed to create passthrough pipeline: {err:?}"));
            }
        };

        Ok((
            passthrough_layout,
            passthrough_pipeline_layout,
            passthrough_pipeline,
        ))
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
        let device = &self.device;
        let blur_bindings = compute_bindings![
            blur::INPUT_TEXTURE => vk::DescriptorType::SAMPLED_IMAGE, // INPUT
            blur::OUTPUT_TEXTURE => vk::DescriptorType::STORAGE_IMAGE, // OUTPUT
        ];
        let blur_layout_info =
            vk::DescriptorSetLayoutCreateInfo::builder().bindings(&blur_bindings);
        // SAFETY: Valid device and layout create info.
        let blur_layout = unsafe {
            device
                .create_descriptor_set_layout(&blur_layout_info, None)
                .map_err(|e| format!("Failed to create blur layout: {e:?}"))?
        };

        let blur_pipeline_layout_info = vk::PipelineLayoutCreateInfo::builder()
            .set_layouts(std::slice::from_ref(&blur_layout))
            .push_constant_ranges(push_constant_ranges);
        // SAFETY: Valid device, descriptor set layout, and push constant ranges.
        let blur_pipeline_layout =
            match unsafe { device.create_pipeline_layout(&blur_pipeline_layout_info, None) } {
                Ok(layout) => layout,
                Err(e) => {
                    // SAFETY: Layout was created above and must be cleaned up on error.
                    unsafe { device.destroy_descriptor_set_layout(blur_layout, None) };
                    return Err(format!("Failed to create blur pipeline layout: {e:?}"));
                }
            };

        let shader_source = blur::SOURCE;
        let blur_shader =
            match crate::vulkan::pipeline::create_compute_shader(device, shader_source) {
                Ok(s) => s,
                Err(e) => {
                    // SAFETY: Cleaning up pipeline layout and descriptor set layout on shader creation failure.
                    unsafe {
                        device.destroy_pipeline_layout(blur_pipeline_layout, None);
                        device.destroy_descriptor_set_layout(blur_layout, None);
                    }
                    return Err(format!("Failed to create blur shader: {e}"));
                }
            };

        let main_name = c"main";
        let blur_stage = vk::PipelineShaderStageCreateInfo::builder()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(blur_shader.module())
            .name(main_name);
        let blur_pipe_info = vk::ComputePipelineCreateInfo::builder()
            .stage(blur_stage.build())
            .layout(blur_pipeline_layout);
        // SAFETY: Valid device, pipeline layout, and shader module.
        let blur_pipeline = match unsafe {
            device.create_compute_pipelines(
                vk::PipelineCache::null(),
                &[blur_pipe_info.build()],
                None,
            )
        } {
            Ok(pipelines) => pipelines[0],
            Err((_, err)) => {
                // SAFETY: Cleaning up pipeline and descriptor set layouts on pipeline creation failure.
                unsafe {
                    device.destroy_pipeline_layout(blur_pipeline_layout, None);
                    device.destroy_descriptor_set_layout(blur_layout, None);
                }
                return Err(format!("Failed to create blur pipeline: {err:?}"));
            }
        };

        Ok((blur_layout, blur_pipeline_layout, blur_pipeline))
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
        let device = &self.device;

        let main_bindings = Self::main_descriptor_bindings(is_preview);

        let main_layout_info =
            vk::DescriptorSetLayoutCreateInfo::builder().bindings(&main_bindings);
        // SAFETY: Valid device and layout create info.
        let main_layout = unsafe {
            device
                .create_descriptor_set_layout(&main_layout_info, None)
                .map_err(|e| format!("Failed to create main layout: {e:?}"))?
        };

        let main_pipeline_layout_info = vk::PipelineLayoutCreateInfo::builder()
            .set_layouts(std::slice::from_ref(&main_layout))
            .push_constant_ranges(push_constant_ranges);
        // SAFETY: Valid device, descriptor set layout, and push constant ranges.
        let main_pipeline_layout =
            match unsafe { device.create_pipeline_layout(&main_pipeline_layout_info, None) } {
                Ok(layout) => layout,
                Err(e) => {
                    // SAFETY: Layout was created above and must be cleaned up on error.
                    unsafe { device.destroy_descriptor_set_layout(main_layout, None) };
                    return Err(format!("Failed to create main pipeline layout: {e:?}"));
                }
            };

        let main_shader =
            match crate::vulkan::pipeline::create_compute_shader(device, shader_source) {
                Ok(s) => s,
                Err(e) => {
                    // SAFETY: Cleaning up pipeline layout and descriptor set layout on shader creation failure.
                    unsafe {
                        device.destroy_pipeline_layout(main_pipeline_layout, None);
                        device.destroy_descriptor_set_layout(main_layout, None);
                    }
                    return Err(format!("Failed to create main shader: {e}"));
                }
            };

        let main_name = c"main";
        let main_stage = vk::PipelineShaderStageCreateInfo::builder()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(main_shader.module())
            .name(main_name);
        let main_pipe_info = vk::ComputePipelineCreateInfo::builder()
            .stage(main_stage.build())
            .layout(main_pipeline_layout);
        // SAFETY: Valid device, pipeline layout, and shader module.
        let main_pipeline = match unsafe {
            device.create_compute_pipelines(
                vk::PipelineCache::null(),
                &[main_pipe_info.build()],
                None,
            )
        } {
            Ok(pipelines) => pipelines[0],
            Err((_, err)) => {
                // SAFETY: Cleaning up pipeline and descriptor set layouts on pipeline creation failure.
                unsafe {
                    device.destroy_pipeline_layout(main_pipeline_layout, None);
                    device.destroy_descriptor_set_layout(main_layout, None);
                }
                return Err(format!("Failed to create main pipeline: {err:?}"));
            }
        };

        Ok((main_layout, main_pipeline_layout, main_pipeline))
    }

    /// Creates the descriptor set layout bindings for the main film-grade pipeline.
    fn main_descriptor_bindings(is_preview: bool) -> Vec<vk::DescriptorSetLayoutBinding> {
        use crate::vulkan::shader_bindings::film_grade_image_preview as bindings;

        let mut bindings_list = vec![
            vk::DescriptorSetLayoutBinding::builder()
                .binding(bindings::INPUT_TEX)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .build(),
            vk::DescriptorSetLayoutBinding::builder()
                .binding(bindings::OUTPUT_TEX)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .build(),
            vk::DescriptorSetLayoutBinding::builder()
                .binding(bindings::LUT_TEX)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .build(),
            vk::DescriptorSetLayoutBinding::builder()
                .binding(bindings::LUT_SAMP)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .build(),
            vk::DescriptorSetLayoutBinding::builder()
                .binding(bindings::BLURRED_TEX)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .build(),
            vk::DescriptorSetLayoutBinding::builder()
                .binding(bindings::FILM_SIM)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .build(),
        ];

        if is_preview {
            bindings_list.push(
                vk::DescriptorSetLayoutBinding::builder()
                    .binding(bindings::INPUT_SAMP)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
                    .build(),
            );
        }

        bindings_list
    }
}
