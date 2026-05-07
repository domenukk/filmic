use ash::{Device, Instance, vk};

use crate::{
    recipe::FilmRecipe,
    vulkan::{
        memory::{GpuBuffer, GpuImage3D, UploadContext},
        pipeline::PushConstants,
    },
};

#[derive(Debug)]
pub struct GpuImage2D {
    pub image: vk::Image,
    pub memory: vk::DeviceMemory,
    pub view: vk::ImageView,
    pub width: u32,
    pub height: u32,
    pub format: vk::Format,
}

impl GpuImage2D {
    pub fn new(
        instance: &Instance,
        p_device: vk::PhysicalDevice,
        device: &Device,
        width: u32,
        height: u32,
        format: vk::Format,
        usage: vk::ImageUsageFlags,
    ) -> Result<Self, String> {
        let image_info = vk::ImageCreateInfo::builder()
            .image_type(vk::ImageType::TYPE_2D)
            .format(format)
            .extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(usage | vk::ImageUsageFlags::TRANSFER_SRC | vk::ImageUsageFlags::TRANSFER_DST)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);

        let image = unsafe { device.create_image(&image_info, None) }
            .map_err(|e| format!("Failed to create Vulkan 2D Image: {:?}", e))?;

        let mem_requirements = unsafe { device.get_image_memory_requirements(image) };
        let mem_properties = unsafe { instance.get_physical_device_memory_properties(p_device) };

        let required_properties = vk::MemoryPropertyFlags::DEVICE_LOCAL;

        let mut memory_type_index = None;
        for i in 0..mem_properties.memory_type_count {
            if (mem_requirements.memory_type_bits & (1 << i)) != 0
                && mem_properties.memory_types[i as usize]
                    .property_flags
                    .contains(required_properties)
            {
                memory_type_index = Some(i);
                break;
            }
        }
        let memory_type_index =
            memory_type_index.ok_or("Failed to find suitable GPU memory type")?;

        let alloc_info = vk::MemoryAllocateInfo::builder()
            .allocation_size(mem_requirements.size)
            .memory_type_index(memory_type_index);

        let memory = unsafe { device.allocate_memory(&alloc_info, None) }
            .map_err(|e| format!("Failed to allocate GPU memory for 2D image: {:?}", e))?;

        unsafe {
            device
                .bind_image_memory(image, memory, 0)
                .map_err(|e| format!("Failed to bind 2D image memory: {:?}", e))?;
        }

        let view_info = vk::ImageViewCreateInfo::builder()
            .image(image)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(format)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            });

        let view = unsafe { device.create_image_view(&view_info, None) }
            .map_err(|e| format!("Failed to create Vulkan 2D Image View: {:?}", e))?;

        Ok(Self {
            image,
            memory,
            view,
            width,
            height,
            format,
        })
    }

    pub fn destroy(&self, device: &Device) {
        unsafe {
            device.destroy_image_view(self.view, None);
            device.destroy_image(self.image, None);
            device.free_memory(self.memory, None);
        }
    }
}

pub struct GpuPipeline {
    device: Device,
    descriptor_pool: vk::DescriptorPool,

    demosaic_layout: vk::DescriptorSetLayout,
    demosaic_pipeline_layout: vk::PipelineLayout,
    demosaic_pipeline: vk::Pipeline,

    main_layout: vk::DescriptorSetLayout,
    main_pipeline_layout: vk::PipelineLayout,
    main_pipeline: vk::Pipeline,

    dummy_lut: GpuImage3D,
    lut_sampler: vk::Sampler,
}

impl std::fmt::Debug for GpuPipeline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GpuPipeline")
            .field("descriptor_pool", &self.descriptor_pool)
            .field("demosaic_layout", &self.demosaic_layout)
            .field("demosaic_pipeline_layout", &self.demosaic_pipeline_layout)
            .field("demosaic_pipeline", &self.demosaic_pipeline)
            .field("main_layout", &self.main_layout)
            .field("main_pipeline_layout", &self.main_pipeline_layout)
            .field("main_pipeline", &self.main_pipeline)
            .field("dummy_lut", &self.dummy_lut)
            .field("lut_sampler", &self.lut_sampler)
            .finish_non_exhaustive()
    }
}

impl GpuPipeline {
    pub fn new(
        instance: &Instance,
        pdevice: vk::PhysicalDevice,
        device: &Device,
    ) -> Result<Self, String> {
        unsafe {
            let pool_sizes = [
                vk::DescriptorPoolSize::builder()
                    .ty(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(10)
                    .build(),
                vk::DescriptorPoolSize::builder()
                    .ty(vk::DescriptorType::STORAGE_IMAGE)
                    .descriptor_count(10)
                    .build(),
                vk::DescriptorPoolSize::builder()
                    .ty(vk::DescriptorType::SAMPLER)
                    .descriptor_count(10)
                    .build(),
            ];
            let pool_info = vk::DescriptorPoolCreateInfo::builder()
                .pool_sizes(&pool_sizes)
                .max_sets(10)
                .flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET);
            let descriptor_pool = device
                .create_descriptor_pool(&pool_info, None)
                .map_err(|e| format!("Failed to create descriptor pool: {:?}", e))?;

            // Pass 1 Layout
            let demosaic_bindings = [
                vk::DescriptorSetLayoutBinding::builder()
                    .binding(0)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
                    .build(),
                vk::DescriptorSetLayoutBinding::builder()
                    .binding(1)
                    .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
                    .build(),
            ];
            let demosaic_layout_info =
                vk::DescriptorSetLayoutCreateInfo::builder().bindings(&demosaic_bindings);
            let demosaic_layout = device
                .create_descriptor_set_layout(&demosaic_layout_info, None)
                .map_err(|e| format!("Failed to create demosaic layout: {:?}", e))?;

            let demosaic_pipeline_layout_info = vk::PipelineLayoutCreateInfo::builder()
                .set_layouts(std::slice::from_ref(&demosaic_layout));
            let demosaic_pipeline_layout = device
                .create_pipeline_layout(&demosaic_pipeline_layout_info, None)
                .map_err(|e| format!("Failed to create demosaic pipeline layout: {:?}", e))?;

            let demosaic_shader = crate::vulkan::pipeline::create_compute_shader(
                device,
                crate::shaders::DEMOSAIC_SHADER_WGSL,
            )
            .map_err(|e| format!("Failed to create demosaic shader: {}", e))?;

            let main_name = c"main";
            let demosaic_stage = vk::PipelineShaderStageCreateInfo::builder()
                .stage(vk::ShaderStageFlags::COMPUTE)
                .module(demosaic_shader)
                .name(main_name);
            let demosaic_pipe_info = vk::ComputePipelineCreateInfo::builder()
                .stage(demosaic_stage.build())
                .layout(demosaic_pipeline_layout);
            let demosaic_pipeline = device
                .create_compute_pipelines(
                    vk::PipelineCache::null(),
                    &[demosaic_pipe_info.build()],
                    None,
                )
                .map_err(|(_, err)| format!("Failed to create demosaic pipeline: {:?}", err))?[0];
            device.destroy_shader_module(demosaic_shader, None);

            // Pass 2 Layout
            let main_bindings = [
                vk::DescriptorSetLayoutBinding::builder()
                    .binding(0)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
                    .build(),
                vk::DescriptorSetLayoutBinding::builder()
                    .binding(1)
                    .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
                    .build(),
                vk::DescriptorSetLayoutBinding::builder()
                    .binding(2)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
                    .build(),
                vk::DescriptorSetLayoutBinding::builder()
                    .binding(3)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
                    .build(),
            ];
            let main_layout_info =
                vk::DescriptorSetLayoutCreateInfo::builder().bindings(&main_bindings);
            let main_layout = device
                .create_descriptor_set_layout(&main_layout_info, None)
                .map_err(|e| format!("Failed to create main layout: {:?}", e))?;

            let push_constant_ranges = [vk::PushConstantRange::builder()
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .offset(0)
                .size(std::mem::size_of::<PushConstants>() as u32)
                .build()];
            let main_pipeline_layout_info = vk::PipelineLayoutCreateInfo::builder()
                .set_layouts(std::slice::from_ref(&main_layout))
                .push_constant_ranges(&push_constant_ranges);
            let main_pipeline_layout = device
                .create_pipeline_layout(&main_pipeline_layout_info, None)
                .map_err(|e| format!("Failed to create main pipeline layout: {:?}", e))?;

            let main_shader = crate::vulkan::pipeline::create_compute_shader(
                device,
                crate::vulkan::shader::WGSL_SOURCE,
            )
            .map_err(|e| format!("Failed to create main shader: {}", e))?;

            let main_stage = vk::PipelineShaderStageCreateInfo::builder()
                .stage(vk::ShaderStageFlags::COMPUTE)
                .module(main_shader)
                .name(main_name);
            let main_pipe_info = vk::ComputePipelineCreateInfo::builder()
                .stage(main_stage.build())
                .layout(main_pipeline_layout);
            let main_pipeline = device
                .create_compute_pipelines(
                    vk::PipelineCache::null(),
                    &[main_pipe_info.build()],
                    None,
                )
                .map_err(|(_, err)| format!("Failed to create main pipeline: {:?}", err))?[0];
            device.destroy_shader_module(main_shader, None);

            let dummy_lut = GpuImage3D::new(instance, pdevice, device, 1)
                .map_err(|e| format!("Failed to create dummy LUT: {}", e))?;

            let sampler_info = vk::SamplerCreateInfo::builder()
                .mag_filter(vk::Filter::LINEAR)
                .min_filter(vk::Filter::LINEAR)
                .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                .anisotropy_enable(false)
                .mipmap_mode(vk::SamplerMipmapMode::LINEAR);
            let lut_sampler = device
                .create_sampler(&sampler_info, None)
                .map_err(|e| format!("Failed to create LUT sampler: {:?}", e))?;

            Ok(Self {
                device: device.clone(),
                descriptor_pool,
                demosaic_layout,
                demosaic_pipeline_layout,
                demosaic_pipeline,
                main_layout,
                main_pipeline_layout,
                main_pipeline,
                dummy_lut,
                lut_sampler,
            })
        }
    }

    pub fn process(
        &self,
        ctx: &UploadContext,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut: Option<&GpuImage3D>,
    ) -> Result<Vec<u8>, String> {
        let input_bayer = GpuImage2D::new(
            ctx.instance,
            ctx.p_device,
            &self.device,
            width,
            height,
            vk::Format::R8_UNORM,
            vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST,
        )?;
        let intermediate_rgb = GpuImage2D::new(
            ctx.instance,
            ctx.p_device,
            &self.device,
            width,
            height,
            vk::Format::R8G8B8A8_UNORM,
            vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::STORAGE,
        )?;
        let output_rgb = GpuImage2D::new(
            ctx.instance,
            ctx.p_device,
            &self.device,
            width,
            height,
            vk::Format::R8G8B8A8_UNORM,
            vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::TRANSFER_SRC,
        )?;

        let staging_buffer = GpuBuffer::new(
            ctx.instance,
            ctx.p_device,
            &self.device,
            raw_bytes.len() as u64,
            vk::BufferUsageFlags::TRANSFER_SRC,
        )
        .map_err(|e| e.to_string())?;
        staging_buffer
            .write_data(&self.device, raw_bytes)
            .map_err(|e| e.to_string())?;

        let output_buffer = GpuBuffer::new(
            ctx.instance,
            ctx.p_device,
            &self.device,
            (width * height * 4) as u64,
            vk::BufferUsageFlags::TRANSFER_DST,
        )
        .map_err(|e| e.to_string())?;

        unsafe {
            let alloc_info = vk::CommandBufferAllocateInfo::builder()
                .command_pool(ctx.command_pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1);
            let command_buffer = self
                .device
                .allocate_command_buffers(&alloc_info)
                .map_err(|e| format!("Failed to allocate command buffers: {:?}", e))?[0];
            let begin_info = vk::CommandBufferBeginInfo::builder()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
            self.device
                .begin_command_buffer(command_buffer, &begin_info)
                .map_err(|e| format!("Failed to begin command buffer: {:?}", e))?;

            // 1. Transition Input Bayer to TRANSFER_DST
            let barrier = vk::ImageMemoryBarrier::builder()
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .image(input_bayer.image)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .src_access_mask(vk::AccessFlags::empty())
                .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE);
            self.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                std::slice::from_ref(&barrier),
            );

            // 2. Copy Staging to Input Bayer
            let copy_region = vk::BufferImageCopy::builder()
                .image_subresource(vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .image_extent(vk::Extent3D {
                    width,
                    height,
                    depth: 1,
                });
            self.device.cmd_copy_buffer_to_image(
                command_buffer,
                staging_buffer.buffer,
                input_bayer.image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                std::slice::from_ref(&copy_region),
            );

            // 3. Transition Input to SHADER_READ, Intermediate to GENERAL, Output to GENERAL
            let barriers = [
                vk::ImageMemoryBarrier::builder()
                    .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                    .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                    .image(input_bayer.image)
                    .subresource_range(vk::ImageSubresourceRange {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        base_mip_level: 0,
                        level_count: 1,
                        base_array_layer: 0,
                        layer_count: 1,
                    })
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::SHADER_READ)
                    .build(),
                vk::ImageMemoryBarrier::builder()
                    .old_layout(vk::ImageLayout::UNDEFINED)
                    .new_layout(vk::ImageLayout::GENERAL)
                    .image(intermediate_rgb.image)
                    .subresource_range(vk::ImageSubresourceRange {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        base_mip_level: 0,
                        level_count: 1,
                        base_array_layer: 0,
                        layer_count: 1,
                    })
                    .src_access_mask(vk::AccessFlags::empty())
                    .dst_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .build(),
                vk::ImageMemoryBarrier::builder()
                    .old_layout(vk::ImageLayout::UNDEFINED)
                    .new_layout(vk::ImageLayout::GENERAL)
                    .image(output_rgb.image)
                    .subresource_range(vk::ImageSubresourceRange {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        base_mip_level: 0,
                        level_count: 1,
                        base_array_layer: 0,
                        layer_count: 1,
                    })
                    .src_access_mask(vk::AccessFlags::empty())
                    .dst_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .build(),
            ];
            self.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &barriers,
            );

            // Pass 1: Demosaic
            let alloc_info = vk::DescriptorSetAllocateInfo::builder()
                .descriptor_pool(self.descriptor_pool)
                .set_layouts(std::slice::from_ref(&self.demosaic_layout));
            let demosaic_set = self
                .device
                .allocate_descriptor_sets(&alloc_info)
                .map_err(|e| format!("Failed to allocate descriptor sets: {:?}", e))?[0];
            let in_info = [vk::DescriptorImageInfo::builder()
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .image_view(input_bayer.view)
                .build()];
            let out_info = [vk::DescriptorImageInfo::builder()
                .image_layout(vk::ImageLayout::GENERAL)
                .image_view(intermediate_rgb.view)
                .build()];
            let writes = [
                vk::WriteDescriptorSet::builder()
                    .dst_set(demosaic_set)
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&in_info)
                    .build(),
                vk::WriteDescriptorSet::builder()
                    .dst_set(demosaic_set)
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                    .image_info(&out_info)
                    .build(),
            ];
            self.device.update_descriptor_sets(&writes, &[]);

            self.device.cmd_bind_pipeline(
                command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.demosaic_pipeline,
            );
            self.device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.demosaic_pipeline_layout,
                0,
                &[demosaic_set],
                &[],
            );
            self.device
                .cmd_dispatch(command_buffer, width.div_ceil(16), height.div_ceil(16), 1);

            // Transition Intermediate to SHADER_READ
            let barrier = vk::ImageMemoryBarrier::builder()
                .old_layout(vk::ImageLayout::GENERAL)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .image(intermediate_rgb.image)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ);
            self.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                std::slice::from_ref(&barrier),
            );

            // Pass 2: Main Shader
            let alloc_info = vk::DescriptorSetAllocateInfo::builder()
                .descriptor_pool(self.descriptor_pool)
                .set_layouts(std::slice::from_ref(&self.main_layout));
            let main_set = self
                .device
                .allocate_descriptor_sets(&alloc_info)
                .map_err(|e| format!("Failed to allocate descriptor sets: {:?}", e))?[0];
            let in_info2 = [vk::DescriptorImageInfo::builder()
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .image_view(intermediate_rgb.view)
                .build()];
            let out_info2 = [vk::DescriptorImageInfo::builder()
                .image_layout(vk::ImageLayout::GENERAL)
                .image_view(output_rgb.view)
                .build()];
            let lut_view = if let Some(l) = lut {
                l.view
            } else {
                self.dummy_lut.view
            };
            let lut_info = [vk::DescriptorImageInfo::builder()
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .image_view(lut_view)
                .build()];
            let samp_info = [vk::DescriptorImageInfo::builder()
                .sampler(self.lut_sampler)
                .build()];

            let writes2 = [
                vk::WriteDescriptorSet::builder()
                    .dst_set(main_set)
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&in_info2)
                    .build(),
                vk::WriteDescriptorSet::builder()
                    .dst_set(main_set)
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                    .image_info(&out_info2)
                    .build(),
                vk::WriteDescriptorSet::builder()
                    .dst_set(main_set)
                    .dst_binding(2)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&lut_info)
                    .build(),
                vk::WriteDescriptorSet::builder()
                    .dst_set(main_set)
                    .dst_binding(3)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(&samp_info)
                    .build(),
            ];
            self.device.update_descriptor_sets(&writes2, &[]);

            let pc = PushConstants {
                curves_midpoint: recipe.curves_midpoint,
                vignette_amount: recipe.vignette_amount,
                grain_amount: recipe.grain_amount,
                light_leak_intensity: recipe.light_leak_intensity,
                hdr_intensity: recipe.hdr_intensity,
                shadow_lift: recipe.shadow_lift,
                highlight_rolloff: recipe.highlight_rolloff,
                width: width as f32,
                height: height as f32,
                peaking_sensitivity: 0.0,
                peaking_color: 0,
                zebra_stripes_enabled: 0,
                time: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|e| format!("Failed to get system time: {}", e))?
                    .as_secs_f32(),
                exposure_compensation: recipe.exposure_compensation,
                temperature: recipe.temperature,
                tint: recipe.tint,
                saturation: recipe.saturation,
                contrast: recipe.contrast,
                clarity: recipe.clarity,
                sharpening: recipe.sharpening,
                denoise_chroma: recipe.denoise_chroma,
                denoise_luma: recipe.denoise_luma,
                halation_amount: recipe.halation_amount,
                transform_matrix: [
                    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
                ],
            };
            let pc_slice = std::slice::from_raw_parts(
                std::ptr::from_ref(&pc).cast::<u8>(),
                std::mem::size_of::<PushConstants>(),
            );

            self.device.cmd_bind_pipeline(
                command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.main_pipeline,
            );
            self.device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.main_pipeline_layout,
                0,
                &[main_set],
                &[],
            );
            self.device.cmd_push_constants(
                command_buffer,
                self.main_pipeline_layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                pc_slice,
            );
            self.device
                .cmd_dispatch(command_buffer, width.div_ceil(8), height.div_ceil(8), 1);

            // Transition Output to TRANSFER_SRC
            let barrier = vk::ImageMemoryBarrier::builder()
                .old_layout(vk::ImageLayout::GENERAL)
                .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                .image(output_rgb.image)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::TRANSFER_READ);
            self.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                std::slice::from_ref(&barrier),
            );

            // Copy to Output Buffer
            let copy_region = vk::BufferImageCopy::builder()
                .image_subresource(vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .image_extent(vk::Extent3D {
                    width,
                    height,
                    depth: 1,
                });
            self.device.cmd_copy_image_to_buffer(
                command_buffer,
                output_rgb.image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                output_buffer.buffer,
                std::slice::from_ref(&copy_region),
            );

            self.device
                .end_command_buffer(command_buffer)
                .map_err(|e| format!("Failed to end command buffer: {:?}", e))?;

            let submit_info =
                vk::SubmitInfo::builder().command_buffers(std::slice::from_ref(&command_buffer));
            let fence = self
                .device
                .create_fence(&vk::FenceCreateInfo::default(), None)
                .map_err(|e| format!("Failed to create fence: {:?}", e))?;
            self.device
                .queue_submit(ctx.queue, std::slice::from_ref(&submit_info), fence)
                .map_err(|e| format!("Failed to submit queue: {:?}", e))?;
            self.device
                .wait_for_fences(&[fence], true, u64::MAX)
                .map_err(|e| format!("Failed to wait for fences: {:?}", e))?;

            self.device.destroy_fence(fence, None);
            self.device
                .free_descriptor_sets(self.descriptor_pool, &[demosaic_set, main_set])
                .map_err(|e| format!("Failed to free descriptor sets: {:?}", e))?;
            self.device
                .free_command_buffers(ctx.command_pool, std::slice::from_ref(&command_buffer));
        }

        let mut out_data = vec![0u8; (width * height * 4) as usize];
        unsafe {
            let data_ptr = self
                .device
                .map_memory(
                    output_buffer.memory,
                    0,
                    (width * height * 4) as u64,
                    vk::MemoryMapFlags::empty(),
                )
                .map_err(|e| format!("Failed to map memory: {:?}", e))?;
            std::ptr::copy_nonoverlapping(
                data_ptr as *const u8,
                out_data.as_mut_ptr(),
                out_data.len(),
            );
            self.device.unmap_memory(output_buffer.memory);
        }

        input_bayer.destroy(&self.device);
        intermediate_rgb.destroy(&self.device);
        output_rgb.destroy(&self.device);
        staging_buffer.destroy(&self.device);
        output_buffer.destroy(&self.device);

        Ok(out_data)
    }

    pub fn destroy(&self) {
        unsafe {
            self.device.destroy_pipeline(self.demosaic_pipeline, None);
            self.device
                .destroy_pipeline_layout(self.demosaic_pipeline_layout, None);
            self.device
                .destroy_descriptor_set_layout(self.demosaic_layout, None);
            self.device.destroy_pipeline(self.main_pipeline, None);
            self.device
                .destroy_pipeline_layout(self.main_pipeline_layout, None);
            self.device
                .destroy_descriptor_set_layout(self.main_layout, None);
            self.dummy_lut.destroy(&self.device);
            self.device.destroy_sampler(self.lut_sampler, None);
            self.device
                .destroy_descriptor_pool(self.descriptor_pool, None);
        }
    }
}
