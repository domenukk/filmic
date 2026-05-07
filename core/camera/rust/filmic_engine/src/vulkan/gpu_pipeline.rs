use ash::{Device, Instance, vk};

use crate::{
    recipe::FilmRecipe,
    vulkan::{
        memory::{GpuBuffer, GpuImage3D, UploadContext},
        pipeline::PushConstants,
        shader_bindings::{demosaic, film_grade_buffer},
    },
};

const DESCRIPTOR_POOL_STORAGE_BUFFER_COUNT: u32 = 20;
const DESCRIPTOR_POOL_SAMPLED_IMAGE_COUNT: u32 = 10;
const DESCRIPTOR_POOL_SAMPLER_COUNT: u32 = 10;
const DESCRIPTOR_POOL_MAX_SETS: u32 = 10;

const WORKGROUP_SIZE_DEMOSAIC: u32 = 16;
const WORKGROUP_SIZE_MAIN: u32 = 8;

const IDENTITY_MATRIX: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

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

pub const BINDING_INPUT: u32 = 0;
pub const BINDING_OUTPUT: u32 = 1;
pub const BINDING_LUT_TEX: u32 = 2;
pub const BINDING_LUT_SAMP: u32 = 3;
pub const BINDING_TIME: u32 = 4;
pub const BINDING_SETTINGS: u32 = 5;
pub const BINDING_DIRECTION: u32 = 6;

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

        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        let image = unsafe { device.create_image(&image_info, None) }
            .map_err(|e| format!("Failed to create Vulkan 2D Image: {:?}", e))?;

        // SAFETY: The image was just created and is valid.
        let mem_requirements = unsafe { device.get_image_memory_requirements(image) };
        // SAFETY: The physical device is valid.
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

        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        let memory = unsafe { device.allocate_memory(&alloc_info, None) }
            .map_err(|e| format!("Failed to allocate GPU memory for 2D image: {:?}", e))?;

        // SAFETY: The image and memory were just created and are valid.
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

        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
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

struct ProcessResources {
    device: Device,
    input_bayer_buffer: GpuBuffer,
    intermediate_rgb_buffer: GpuBuffer,
    output_rgb_buffer: GpuBuffer,
    staging_buffer: GpuBuffer,
}

impl ProcessResources {
    fn new(
        instance: &Instance,
        p_device: vk::PhysicalDevice,
        device: &Device,
        raw_floats_len: u64,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let input_bayer_buffer = GpuBuffer::new(
            instance,
            p_device,
            device,
            raw_floats_len * 4,
            vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
        )
        .map_err(|e| e.to_string())?;

        let intermediate_rgb_buffer = GpuBuffer::new(
            instance,
            p_device,
            device,
            (width * height * 4 * 4) as u64,
            vk::BufferUsageFlags::STORAGE_BUFFER,
        )
        .map_err(|e| e.to_string())?;

        let output_rgb_buffer = GpuBuffer::new(
            instance,
            p_device,
            device,
            (width * height * 4 * 4) as u64,
            vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_SRC,
        )
        .map_err(|e| e.to_string())?;

        let staging_buffer = GpuBuffer::new(
            instance,
            p_device,
            device,
            raw_floats_len * 4,
            vk::BufferUsageFlags::TRANSFER_SRC,
        )
        .map_err(|e| e.to_string())?;

        Ok(Self {
            device: device.clone(),
            input_bayer_buffer,
            intermediate_rgb_buffer,
            output_rgb_buffer,
            staging_buffer,
        })
    }
}

impl Drop for ProcessResources {
    fn drop(&mut self) {
        self.input_bayer_buffer.destroy(&self.device);
        self.intermediate_rgb_buffer.destroy(&self.device);
        self.output_rgb_buffer.destroy(&self.device);
        self.staging_buffer.destroy(&self.device);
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
    fn create_descriptor_pool(device: &Device) -> Result<vk::DescriptorPool, String> {
        let pool_sizes = [
            vk::DescriptorPoolSize::builder()
                .ty(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(DESCRIPTOR_POOL_STORAGE_BUFFER_COUNT)
                .build(),
            vk::DescriptorPoolSize::builder()
                .ty(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(DESCRIPTOR_POOL_SAMPLED_IMAGE_COUNT)
                .build(),
            vk::DescriptorPoolSize::builder()
                .ty(vk::DescriptorType::SAMPLER)
                .descriptor_count(DESCRIPTOR_POOL_SAMPLER_COUNT)
                .build(),
        ];
        let pool_info = vk::DescriptorPoolCreateInfo::builder()
            .pool_sizes(&pool_sizes)
            .max_sets(DESCRIPTOR_POOL_MAX_SETS)
            .flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET);

        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        unsafe {
            device
                .create_descriptor_pool(&pool_info, None)
                .map_err(|e| format!("Failed to create descriptor pool: {:?}", e))
        }
    }

    fn create_demosaic_pipeline(
        device: &Device,
        push_constant_ranges: &[vk::PushConstantRange],
    ) -> Result<(vk::DescriptorSetLayout, vk::PipelineLayout, vk::Pipeline), String> {
        let demosaic_bindings = compute_bindings![
            demosaic::INPUT_PIXELS => vk::DescriptorType::STORAGE_BUFFER,
            demosaic::OUTPUT_PIXELS => vk::DescriptorType::STORAGE_BUFFER,
        ];
        let demosaic_layout_info =
            vk::DescriptorSetLayoutCreateInfo::builder().bindings(&demosaic_bindings);
        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        let demosaic_layout = unsafe {
            device
                .create_descriptor_set_layout(&demosaic_layout_info, None)
                .map_err(|e| format!("Failed to create demosaic layout: {:?}", e))?
        };

        let demosaic_pipeline_layout_info = vk::PipelineLayoutCreateInfo::builder()
            .set_layouts(std::slice::from_ref(&demosaic_layout))
            .push_constant_ranges(push_constant_ranges);
        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        let demosaic_pipeline_layout = unsafe {
            device
                .create_pipeline_layout(&demosaic_pipeline_layout_info, None)
                .map_err(|e| format!("Failed to create demosaic pipeline layout: {:?}", e))?
        };

        let shader_source = demosaic::SOURCE;

        let demosaic_shader = crate::vulkan::pipeline::create_compute_shader(device, shader_source)
            .map_err(|e| format!("Failed to create demosaic shader: {}", e))?;

        let main_name = c"main";
        let demosaic_stage = vk::PipelineShaderStageCreateInfo::builder()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(demosaic_shader.module())
            .name(main_name);
        let demosaic_pipe_info = vk::ComputePipelineCreateInfo::builder()
            .stage(demosaic_stage.build())
            .layout(demosaic_pipeline_layout);
        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        let demosaic_pipeline = unsafe {
            device
                .create_compute_pipelines(
                    vk::PipelineCache::null(),
                    &[demosaic_pipe_info.build()],
                    None,
                )
                .map_err(|(_, err)| format!("Failed to create demosaic pipeline: {:?}", err))?[0]
        };
        // Shader module is automatically destroyed when demosaic_shader goes out of scope.

        Ok((demosaic_layout, demosaic_pipeline_layout, demosaic_pipeline))
    }

    fn create_main_pipeline(
        device: &Device,
        push_constant_ranges: &[vk::PushConstantRange],
    ) -> Result<(vk::DescriptorSetLayout, vk::PipelineLayout, vk::Pipeline), String> {
        let main_bindings = compute_bindings![
            film_grade_buffer::INPUT_PIXELS => vk::DescriptorType::STORAGE_BUFFER,
            film_grade_buffer::OUTPUT_PIXELS => vk::DescriptorType::STORAGE_BUFFER,
            film_grade_buffer::LUT_TEX => vk::DescriptorType::SAMPLED_IMAGE,
            film_grade_buffer::LUT_SAMP => vk::DescriptorType::SAMPLER,
        ];
        let main_layout_info =
            vk::DescriptorSetLayoutCreateInfo::builder().bindings(&main_bindings);
        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        let main_layout = unsafe {
            device
                .create_descriptor_set_layout(&main_layout_info, None)
                .map_err(|e| format!("Failed to create main layout: {:?}", e))?
        };

        let main_pipeline_layout_info = vk::PipelineLayoutCreateInfo::builder()
            .set_layouts(std::slice::from_ref(&main_layout))
            .push_constant_ranges(push_constant_ranges);
        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        let main_pipeline_layout = unsafe {
            device
                .create_pipeline_layout(&main_pipeline_layout_info, None)
                .map_err(|e| format!("Failed to create main pipeline layout: {:?}", e))?
        };

        let shader_source = film_grade_buffer::SOURCE;

        let main_shader = crate::vulkan::pipeline::create_compute_shader(device, shader_source)
            .map_err(|e| format!("Failed to create main shader: {}", e))?;

        let main_name = c"main";
        let main_stage = vk::PipelineShaderStageCreateInfo::builder()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(main_shader.module())
            .name(main_name);
        let main_pipe_info = vk::ComputePipelineCreateInfo::builder()
            .stage(main_stage.build())
            .layout(main_pipeline_layout);
        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        let main_pipeline = unsafe {
            device
                .create_compute_pipelines(
                    vk::PipelineCache::null(),
                    &[main_pipe_info.build()],
                    None,
                )
                .map_err(|(_, err)| format!("Failed to create main pipeline: {:?}", err))?[0]
        };
        // Shader module is automatically destroyed when main_shader goes out of scope.

        Ok((main_layout, main_pipeline_layout, main_pipeline))
    }

    fn create_lut_sampler(device: &Device) -> Result<vk::Sampler, String> {
        let sampler_info = vk::SamplerCreateInfo::builder()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .anisotropy_enable(false)
            .mipmap_mode(vk::SamplerMipmapMode::LINEAR);

        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        unsafe {
            device
                .create_sampler(&sampler_info, None)
                .map_err(|e| format!("Failed to create LUT sampler: {:?}", e))
        }
    }

    pub fn new(
        instance: &Instance,
        pdevice: vk::PhysicalDevice,
        device: &Device,
    ) -> Result<Self, String> {
        let push_constant_ranges = [vk::PushConstantRange::builder()
            .stage_flags(vk::ShaderStageFlags::COMPUTE)
            .offset(0)
            .size(std::mem::size_of::<PushConstants>() as u32)
            .build()];

        let descriptor_pool = Self::create_descriptor_pool(device)?;

        let (demosaic_layout, demosaic_pipeline_layout, demosaic_pipeline) =
            Self::create_demosaic_pipeline(device, &push_constant_ranges)?;

        let (main_layout, main_pipeline_layout, main_pipeline) =
            Self::create_main_pipeline(device, &push_constant_ranges)?;

        let dummy_lut = GpuImage3D::new(instance, pdevice, device, 1)
            .map_err(|e| format!("Failed to create dummy LUT: {}", e))?;

        let lut_sampler = Self::create_lut_sampler(device)?;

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

    pub fn create_push_constants(
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        time: f32,
    ) -> PushConstants {
        PushConstants {
            curves_midpoint: recipe.curves_midpoint,
            vignette_amount: recipe.vignette_amount,
            grain_amount: recipe.grain_amount,
            light_leak_intensity: recipe.light_leak_intensity,
            hdr_intensity: recipe.hdr_intensity,
            shadow_lift: recipe.shadow_lift,
            highlight_rolloff: recipe.highlight_rolloff,
            width: width as f32,
            height: height as f32,
            peaking_sensitivity: recipe.peaking_sensitivity,
            peaking_color: recipe.peaking_color,
            zebra_stripes_enabled: if recipe.zebra_stripes_enabled { 1 } else { 0 },
            time,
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
            grain_roughness: recipe.grain_roughness,
            grain_color_correlation: recipe.grain_color_correlation,
            transform_matrix: IDENTITY_MATRIX,
        }
    }

    unsafe fn record_demosaic_pass(
        &self,
        command_buffer: vk::CommandBuffer,
        input_buffer: vk::Buffer,
        output_buffer: vk::Buffer,
        pc_slice: &[u8],
        width: u32,
        height: u32,
    ) -> Result<vk::DescriptorSet, String> {
        unsafe {
            let alloc_info = vk::DescriptorSetAllocateInfo::builder()
                .descriptor_pool(self.descriptor_pool)
                .set_layouts(std::slice::from_ref(&self.demosaic_layout));

            let demosaic_set = self
                .device
                .allocate_descriptor_sets(&alloc_info)
                .map_err(|e| format!("Failed to allocate descriptor sets: {:?}", e))?[0];

            let in_buffer_info = [vk::DescriptorBufferInfo::builder()
                .buffer(input_buffer)
                .offset(0)
                .range(vk::WHOLE_SIZE)
                .build()];
            let out_buffer_info = [vk::DescriptorBufferInfo::builder()
                .buffer(output_buffer)
                .offset(0)
                .range(vk::WHOLE_SIZE)
                .build()];

            let writes = [
                vk::WriteDescriptorSet::builder()
                    .dst_set(demosaic_set)
                    .dst_binding(demosaic::INPUT_PIXELS)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&in_buffer_info)
                    .build(),
                vk::WriteDescriptorSet::builder()
                    .dst_set(demosaic_set)
                    .dst_binding(demosaic::OUTPUT_PIXELS)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&out_buffer_info)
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
            self.device.cmd_push_constants(
                command_buffer,
                self.demosaic_pipeline_layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                pc_slice,
            );
            self.device.cmd_dispatch(
                command_buffer,
                width.div_ceil(WORKGROUP_SIZE_DEMOSAIC),
                height.div_ceil(WORKGROUP_SIZE_DEMOSAIC),
                1,
            );

            Ok(demosaic_set)
        }
    }

    unsafe fn record_main_pass(
        &self,
        command_buffer: vk::CommandBuffer,
        resources: &ProcessResources,
        lut: Option<&GpuImage3D>,
        pc_slice: &[u8],
        width: u32,
        height: u32,
    ) -> Result<vk::DescriptorSet, String> {
        unsafe {
            let alloc_info = vk::DescriptorSetAllocateInfo::builder()
                .descriptor_pool(self.descriptor_pool)
                .set_layouts(std::slice::from_ref(&self.main_layout));
            let main_set = self
                .device
                .allocate_descriptor_sets(&alloc_info)
                .map_err(|e| format!("Failed to allocate descriptor sets: {:?}", e))?[0];

            let in_buffer_info2 = [vk::DescriptorBufferInfo::builder()
                .buffer(resources.intermediate_rgb_buffer.buffer)
                .offset(0)
                .range(vk::WHOLE_SIZE)
                .build()];
            let out_buffer_info2 = [vk::DescriptorBufferInfo::builder()
                .buffer(resources.output_rgb_buffer.buffer)
                .offset(0)
                .range(vk::WHOLE_SIZE)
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
                    .dst_binding(film_grade_buffer::INPUT_PIXELS)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&in_buffer_info2)
                    .build(),
                vk::WriteDescriptorSet::builder()
                    .dst_set(main_set)
                    .dst_binding(film_grade_buffer::OUTPUT_PIXELS)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&out_buffer_info2)
                    .build(),
                vk::WriteDescriptorSet::builder()
                    .dst_set(main_set)
                    .dst_binding(film_grade_buffer::LUT_TEX)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&lut_info)
                    .build(),
                vk::WriteDescriptorSet::builder()
                    .dst_set(main_set)
                    .dst_binding(film_grade_buffer::LUT_SAMP)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(&samp_info)
                    .build(),
            ];
            self.device.update_descriptor_sets(&writes2, &[]);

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
            self.device.cmd_dispatch(
                command_buffer,
                width.div_ceil(WORKGROUP_SIZE_MAIN),
                height.div_ceil(WORKGROUP_SIZE_MAIN),
                1,
            );

            Ok(main_set)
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
        let raw_floats: Vec<f32> = raw_bytes.iter().map(|&x| f32::from(x) / 255.0).collect();

        let resources = ProcessResources::new(
            ctx.instance,
            ctx.p_device,
            &self.device,
            raw_floats.len() as u64,
            width,
            height,
        )?;

        resources
            .staging_buffer
            .write_data(&self.device, &raw_floats)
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

            // Copy Staging to Input Bayer Buffer
            let copy_region = vk::BufferCopy::builder()
                .src_offset(0)
                .dst_offset(0)
                .size((raw_floats.len() * 4) as u64);
            self.device.cmd_copy_buffer(
                command_buffer,
                resources.staging_buffer.buffer,
                resources.input_bayer_buffer.buffer,
                &[copy_region.build()],
            );

            // Memory barrier to ensure writes to input buffer are visible to compute
            let barrier = vk::MemoryBarrier::builder()
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ);
            self.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[barrier.build()],
                &[],
                &[],
            );

            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|e| format!("Failed to get system time: {}", e))?
                .as_secs_f32();
            let pc = Self::create_push_constants(width, height, recipe, time);
            let pc_slice = std::slice::from_raw_parts(
                std::ptr::from_ref(&pc).cast::<u8>(),
                std::mem::size_of::<PushConstants>(),
            );

            let demosaic_set = self.record_demosaic_pass(
                command_buffer,
                resources.input_bayer_buffer.buffer,
                resources.intermediate_rgb_buffer.buffer,
                pc_slice,
                width,
                height,
            )?;

            // Memory barrier to ensure Pass 1 writes are visible to Pass 2
            let barrier = vk::MemoryBarrier::builder()
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ);
            self.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[barrier.build()],
                &[],
                &[],
            );

            let main_set =
                self.record_main_pass(command_buffer, &resources, lut, pc_slice, width, height)?;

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
                    resources.output_rgb_buffer.memory,
                    0,
                    (width * height * 16) as u64,
                    vk::MemoryMapFlags::empty(),
                )
                .map_err(|e| format!("Failed to map memory: {:?}", e))?
                as *const f32;

            let slice = std::slice::from_raw_parts(data_ptr, (width * height * 4) as usize);
            for (i, &f) in slice.iter().enumerate() {
                out_data[i] = (f.clamp(0.0, 1.0) * 255.0) as u8;
            }
            self.device.unmap_memory(resources.output_rgb_buffer.memory);
        }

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

// NOTE: To run Vulkan tests on macOS, you can use MoltenVK.
// Use `just test-rust` which sets the required environment variables:
// VK_ICD_FILENAMES and DYLD_LIBRARY_PATH.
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
        let pc = GpuPipeline::create_push_constants(1920, 1080, &recipe, 123.45);
        assert_eq!(pc.width, 1920.0);
        assert_eq!(pc.height, 1080.0);
        assert_eq!(pc.time, 123.45);
        assert_eq!(pc.curves_midpoint, 0.5);
        assert_eq!(pc.vignette_amount, 0.2);
        assert_eq!(pc.grain_amount, 0.1);
    }
}
