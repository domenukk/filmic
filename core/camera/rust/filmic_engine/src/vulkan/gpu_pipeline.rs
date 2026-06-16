use ash::{Device, Instance, vk};

use crate::{
    recipe::FilmRecipe,
    vulkan::{
        memory::{GpuBuffer, GpuImage3D, UploadContext},
        pipeline::PushConstants,
        shader_bindings::{blur, demosaic, passthrough},
    },
};

const WORKGROUP_SIZE_DEMOSAIC_X: u32 = 16;
const WORKGROUP_SIZE_DEMOSAIC_Y: u32 = 8;
const WORKGROUP_SIZE_MAIN_X: u32 = 16;
const WORKGROUP_SIZE_MAIN_Y: u32 = 8;

/// 5-second timeout for GPU fence waits to detect GPU hangs instead of stalling indefinitely.
const GPU_FENCE_TIMEOUT_NS: u64 = 5_000_000_000;

// R16G16B16A16_SFLOAT provides sufficient precision for HDR intermediates
// (16-bit float range: ±65504, 10-bit mantissa) while halving memory bandwidth.
// This is the standard format for mobile GPU compute pipelines.
const INTERMEDIATE_IMAGE_FORMAT: vk::Format = vk::Format::R16G16B16A16_SFLOAT;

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
    intermediate_rgb_image: GpuImage2D,
    blurred_rgb_image: GpuImage2D,
    temp_blur_image: GpuImage2D,
    output_rgb_image: GpuImage2D,
    output_rgb_buffer: GpuBuffer,
    staging_buffer: GpuBuffer,
    film_sim_buffer: GpuBuffer,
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
            raw_floats_len
                .checked_mul(4)
                .ok_or_else(|| "Buffer size overflow".to_string())?,
            vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
        )
        .map_err(|e| e.to_string())?;

        let intermediate_size = (width as u64)
            .checked_mul(height as u64)
            .and_then(|n| n.checked_mul(16))
            .ok_or_else(|| "Buffer size overflow".to_string())?;

        let intermediate_rgb_buffer = GpuBuffer::new(
            instance,
            p_device,
            device,
            intermediate_size,
            vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_SRC,
        )
        .map_err(|e| e.to_string())?;

        let intermediate_rgb_image = GpuImage2D::new(
            instance,
            p_device,
            device,
            width,
            height,
            INTERMEDIATE_IMAGE_FORMAT,
            vk::ImageUsageFlags::STORAGE
                | vk::ImageUsageFlags::SAMPLED
                | vk::ImageUsageFlags::TRANSFER_DST
                | vk::ImageUsageFlags::TRANSFER_SRC,
        )
        .map_err(|e| e.to_string())?;

        let blurred_rgb_image = GpuImage2D::new(
            instance,
            p_device,
            device,
            width,
            height,
            INTERMEDIATE_IMAGE_FORMAT,
            vk::ImageUsageFlags::STORAGE
                | vk::ImageUsageFlags::SAMPLED
                | vk::ImageUsageFlags::TRANSFER_DST
                | vk::ImageUsageFlags::TRANSFER_SRC,
        )
        .map_err(|e| e.to_string())?;

        let temp_blur_image = GpuImage2D::new(
            instance,
            p_device,
            device,
            width,
            height,
            INTERMEDIATE_IMAGE_FORMAT,
            vk::ImageUsageFlags::STORAGE
                | vk::ImageUsageFlags::SAMPLED
                | vk::ImageUsageFlags::TRANSFER_DST
                | vk::ImageUsageFlags::TRANSFER_SRC,
        )
        .map_err(|e| e.to_string())?;

        let output_rgb_image = GpuImage2D::new(
            instance,
            p_device,
            device,
            width,
            height,
            INTERMEDIATE_IMAGE_FORMAT,
            vk::ImageUsageFlags::STORAGE
                | vk::ImageUsageFlags::TRANSFER_SRC
                | vk::ImageUsageFlags::TRANSFER_DST,
        )
        .map_err(|e| e.to_string())?;

        let output_size = (width as u64)
            .checked_mul(height as u64)
            .and_then(|n| n.checked_mul(16))
            .ok_or_else(|| "Buffer size overflow".to_string())?;

        let output_rgb_buffer = GpuBuffer::new(
            instance,
            p_device,
            device,
            output_size,
            vk::BufferUsageFlags::STORAGE_BUFFER
                | vk::BufferUsageFlags::TRANSFER_SRC
                | vk::BufferUsageFlags::TRANSFER_DST,
        )
        .map_err(|e| e.to_string())?;

        let staging_buffer = GpuBuffer::new(
            instance,
            p_device,
            device,
            raw_floats_len
                .checked_mul(4)
                .ok_or_else(|| "Buffer size overflow".to_string())?,
            vk::BufferUsageFlags::TRANSFER_SRC,
        )
        .map_err(|e| e.to_string())?;

        let film_sim_buffer = GpuBuffer::new(
            instance,
            p_device,
            device,
            80, // Size of FilmSimUniforms
            vk::BufferUsageFlags::UNIFORM_BUFFER,
        )
        .map_err(|e| e.to_string())?;

        Ok(Self {
            device: device.clone(),
            input_bayer_buffer,
            intermediate_rgb_buffer,
            intermediate_rgb_image,
            blurred_rgb_image,
            temp_blur_image,
            output_rgb_image,
            output_rgb_buffer,
            staging_buffer,
            film_sim_buffer,
        })
    }
}

impl Drop for ProcessResources {
    fn drop(&mut self) {
        self.input_bayer_buffer.destroy(&self.device);
        self.intermediate_rgb_buffer.destroy(&self.device);
        self.intermediate_rgb_image.destroy(&self.device);
        self.blurred_rgb_image.destroy(&self.device);
        self.temp_blur_image.destroy(&self.device);
        self.output_rgb_image.destroy(&self.device);
        self.output_rgb_buffer.destroy(&self.device);
        self.staging_buffer.destroy(&self.device);
        self.film_sim_buffer.destroy(&self.device);
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct BlurPushConstants {
    pub width: f32,
    pub height: f32,
    pub direction_x: i32,
    pub direction_y: i32,
}

#[derive(Hash, Eq, PartialEq, Clone, Copy, Debug)]
pub struct PipelineKey {
    pub log_mode: i32,
    pub lut_enabled: bool,
    pub tonemap_mode: i32,
    pub is_raw: i32,
}

pub struct GpuPipeline {
    pub common: crate::vulkan::common::VulkanCommon,

    demosaic_layout: vk::DescriptorSetLayout,
    demosaic_pipeline_layout: vk::PipelineLayout,
    demosaic_pipeline: vk::Pipeline,

    main_layout: vk::DescriptorSetLayout,
    main_pipeline_layout: vk::PipelineLayout,
    main_pipeline: vk::Pipeline,

    blur_layout: vk::DescriptorSetLayout,
    blur_pipeline_layout: vk::PipelineLayout,
    blur_pipeline: vk::Pipeline,

    passthrough_layout: vk::DescriptorSetLayout,
    passthrough_pipeline_layout: vk::PipelineLayout,
    passthrough_pipeline: vk::Pipeline,
    main_pipeline_cache: std::sync::Mutex<std::collections::HashMap<PipelineKey, vk::Pipeline>>,
}

impl std::fmt::Debug for GpuPipeline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GpuPipeline")
            .field("common", &self.common)
            .field("demosaic_layout", &self.demosaic_layout)
            .field("demosaic_pipeline_layout", &self.demosaic_pipeline_layout)
            .field("demosaic_pipeline", &self.demosaic_pipeline)
            .field("main_layout", &self.main_layout)
            .field("main_pipeline_layout", &self.main_pipeline_layout)
            .field("main_pipeline", &self.main_pipeline)
            .finish_non_exhaustive()
    }
}

impl GpuPipeline {
    pub fn new(
        instance: &Instance,
        pdevice: vk::PhysicalDevice,
        device: &Device,
    ) -> Result<Self, String> {
        let common = crate::vulkan::common::VulkanCommon::new(instance, pdevice, device)?;

        let push_constant_ranges = [vk::PushConstantRange::builder()
            .stage_flags(vk::ShaderStageFlags::COMPUTE)
            .offset(0)
            .size(std::mem::size_of::<PushConstants>() as u32)
            .build()];

        let blur_push_constant_ranges = [vk::PushConstantRange::builder()
            .stage_flags(vk::ShaderStageFlags::COMPUTE)
            .offset(0)
            .size(std::mem::size_of::<BlurPushConstants>() as u32)
            .build()];

        let (demosaic_layout, demosaic_pipeline_layout, demosaic_pipeline) =
            common.create_demosaic_pipeline(&push_constant_ranges)?;

        let (main_layout, main_pipeline_layout, main_pipeline) = common.create_main_pipeline(
            &push_constant_ranges,
            crate::vulkan::shader_bindings::film_grade_image_capture::SOURCE,
            false,
        )?;
        let (blur_layout, blur_pipeline_layout, blur_pipeline) =
            common.create_blur_pipeline(&blur_push_constant_ranges)?;

        let (passthrough_layout, passthrough_pipeline_layout, passthrough_pipeline) =
            common.create_passthrough_pipeline(&push_constant_ranges)?;

        Ok(Self {
            common,
            demosaic_layout,
            demosaic_pipeline_layout,
            demosaic_pipeline,
            main_layout,
            main_pipeline_layout,
            main_pipeline,
            blur_layout,
            blur_pipeline_layout,
            blur_pipeline,
            passthrough_layout,
            passthrough_pipeline_layout,
            passthrough_pipeline,
            main_pipeline_cache: std::sync::Mutex::new(std::collections::HashMap::new()),
        })
    }

    pub fn create_push_constants(
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        time: f32,
        lut_enabled: bool,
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
            chromatic_aberration_amount: recipe.chromatic_aberration_amount,
            lens_distortion_amount: recipe.lens_distortion_amount,
            log_mode: recipe.log_mode,
            lut_enabled: if lut_enabled { 1 } else { 0 },
            tonemap_mode: recipe.tonemap_mode,
            is_raw: recipe.is_raw,
            black_level: recipe.black_level,
            false_color_enabled: if recipe.false_color_enabled { 1 } else { 0 },
            waveform_enabled: if recipe.waveform_enabled { 1 } else { 0 },

            curves_toe_r: recipe.curves_toe_r,
            curves_toe_g: recipe.curves_toe_g,
            curves_toe_b: recipe.curves_toe_b,
            curves_shoulder_r: recipe.curves_shoulder_r,
            curves_shoulder_g: recipe.curves_shoulder_g,
            curves_shoulder_b: recipe.curves_shoulder_b,

            hsl_sat_reds: recipe.hsl_sat_reds,
            hsl_sat_oranges: recipe.hsl_sat_oranges,
            hsl_sat_yellows: recipe.hsl_sat_yellows,
            hsl_sat_greens: recipe.hsl_sat_greens,
            hsl_sat_cyans: recipe.hsl_sat_cyans,
            hsl_sat_blues: recipe.hsl_sat_blues,
            hsl_sat_purples: recipe.hsl_sat_purples,
            hsl_sat_magentas: recipe.hsl_sat_magentas,

            hsl_lum_reds: recipe.hsl_lum_reds,
            hsl_lum_oranges: recipe.hsl_lum_oranges,
            hsl_lum_yellows: recipe.hsl_lum_yellows,
            hsl_lum_greens: recipe.hsl_lum_greens,
            hsl_lum_cyans: recipe.hsl_lum_cyans,
            hsl_lum_blues: recipe.hsl_lum_blues,
            hsl_lum_purples: recipe.hsl_lum_purples,
            hsl_lum_magentas: recipe.hsl_lum_magentas,

            split_shadow_hue: recipe.split_shadow_hue,
            split_shadow_saturation: recipe.split_shadow_saturation,
            split_highlight_hue: recipe.split_highlight_hue,
            split_highlight_saturation: recipe.split_highlight_saturation,
            split_balance: recipe.split_balance,

            dpc_threshold: recipe.dpc_threshold,
            gic_threshold: recipe.gic_threshold,
            lens_shading_r: recipe.lens_shading_r,
            lens_shading_g: recipe.lens_shading_g,
            lens_shading_b: recipe.lens_shading_b,
            local_tonemap_strength: recipe.local_tonemap_strength,
        }
    }

    unsafe fn record_demosaic_pass(
        &self,
        command_buffer: vk::CommandBuffer,
        input_buffer: vk::Buffer,
        output_view: vk::ImageView,
        pc_slice: &[u8],
        width: u32,
        height: u32,
    ) -> Result<vk::DescriptorSet, String> {
        unsafe {
            let alloc_info = vk::DescriptorSetAllocateInfo::builder()
                .descriptor_pool(self.common.descriptor_pool)
                .set_layouts(std::slice::from_ref(&self.demosaic_layout));

            let demosaic_set = self
                .common
                .device
                .allocate_descriptor_sets(&alloc_info)
                .map_err(|e| format!("Failed to allocate descriptor sets: {:?}", e))?[0];

            let in_buffer_info = [vk::DescriptorBufferInfo::builder()
                .buffer(input_buffer)
                .offset(0)
                .range(vk::WHOLE_SIZE)
                .build()];

            let out_image_info = [vk::DescriptorImageInfo::builder()
                .image_view(output_view)
                .image_layout(vk::ImageLayout::GENERAL)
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
                    .dst_binding(demosaic::OUTPUT_TEX)
                    .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                    .image_info(&out_image_info)
                    .build(),
            ];
            self.common.device.update_descriptor_sets(&writes, &[]);

            self.common.device.cmd_bind_pipeline(
                command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.demosaic_pipeline,
            );
            self.common.device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.demosaic_pipeline_layout,
                0,
                &[demosaic_set],
                &[],
            );
            self.common.device.cmd_push_constants(
                command_buffer,
                self.demosaic_pipeline_layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                pc_slice,
            );
            self.common.device.cmd_dispatch(
                command_buffer,
                width.div_ceil(WORKGROUP_SIZE_DEMOSAIC_X),
                height.div_ceil(WORKGROUP_SIZE_DEMOSAIC_Y),
                1,
            );

            Ok(demosaic_set)
        }
    }

    unsafe fn record_passthrough_pass(
        &self,
        command_buffer: vk::CommandBuffer,
        input_buffer: vk::Buffer,
        output_view: vk::ImageView,
        pc_slice: &[u8],
        width: u32,
        height: u32,
    ) -> Result<vk::DescriptorSet, String> {
        unsafe {
            let alloc_info = vk::DescriptorSetAllocateInfo::builder()
                .descriptor_pool(self.common.descriptor_pool)
                .set_layouts(std::slice::from_ref(&self.passthrough_layout));

            let passthrough_set = self
                .common
                .device
                .allocate_descriptor_sets(&alloc_info)
                .map_err(|e| format!("Failed to allocate descriptor sets: {:?}", e))?[0];

            let in_buffer_info = [vk::DescriptorBufferInfo::builder()
                .buffer(input_buffer)
                .offset(0)
                .range(vk::WHOLE_SIZE)
                .build()];

            let out_image_info = [vk::DescriptorImageInfo::builder()
                .image_view(output_view)
                .image_layout(vk::ImageLayout::GENERAL)
                .build()];

            let writes = [
                vk::WriteDescriptorSet::builder()
                    .dst_set(passthrough_set)
                    .dst_binding(passthrough::INPUT_PIXELS)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&in_buffer_info)
                    .build(),
                vk::WriteDescriptorSet::builder()
                    .dst_set(passthrough_set)
                    .dst_binding(passthrough::OUTPUT_TEX)
                    .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                    .image_info(&out_image_info)
                    .build(),
            ];
            self.common.device.update_descriptor_sets(&writes, &[]);

            self.common.device.cmd_bind_pipeline(
                command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.passthrough_pipeline,
            );
            self.common.device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.passthrough_pipeline_layout,
                0,
                &[passthrough_set],
                &[],
            );
            self.common.device.cmd_push_constants(
                command_buffer,
                self.passthrough_pipeline_layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                pc_slice,
            );
            self.common.device.cmd_dispatch(
                command_buffer,
                width.div_ceil(16),
                height.div_ceil(16),
                1,
            );

            Ok(passthrough_set)
        }
    }

    unsafe fn record_blur_pass(
        &self,
        command_buffer: vk::CommandBuffer,
        input_view: vk::ImageView,
        output_view: vk::ImageView,
        width: u32,
        height: u32,
        direction: [i32; 2],
    ) -> Result<vk::DescriptorSet, String> {
        unsafe {
            let alloc_info = vk::DescriptorSetAllocateInfo::builder()
                .descriptor_pool(self.common.descriptor_pool)
                .set_layouts(std::slice::from_ref(&self.blur_layout));
            let blur_set = self
                .common
                .device
                .allocate_descriptor_sets(&alloc_info)
                .map_err(|e| format!("Failed to allocate descriptor sets: {:?}", e))?[0];

            let in_image_info = [vk::DescriptorImageInfo::builder()
                .image_view(input_view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .build()];
            let out_image_info = [vk::DescriptorImageInfo::builder()
                .image_view(output_view)
                .image_layout(vk::ImageLayout::GENERAL)
                .build()];

            let writes = [
                vk::WriteDescriptorSet::builder()
                    .dst_set(blur_set)
                    .dst_binding(blur::INPUT_TEXTURE)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&in_image_info)
                    .build(),
                vk::WriteDescriptorSet::builder()
                    .dst_set(blur_set)
                    .dst_binding(blur::OUTPUT_TEXTURE)
                    .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                    .image_info(&out_image_info)
                    .build(),
            ];
            self.common.device.update_descriptor_sets(&writes, &[]);

            self.common.device.cmd_bind_pipeline(
                command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.blur_pipeline,
            );
            self.common.device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.blur_pipeline_layout,
                0,
                &[blur_set],
                &[],
            );

            let pc = BlurPushConstants {
                width: width as f32,
                height: height as f32,
                direction_x: direction[0],
                direction_y: direction[1],
            };
            let pc_slice = bytemuck::bytes_of(&pc);

            self.common.device.cmd_push_constants(
                command_buffer,
                self.blur_pipeline_layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                pc_slice,
            );

            self.common.device.cmd_dispatch(
                command_buffer,
                width.div_ceil(16),
                height.div_ceil(16),
                1,
            );

            Ok(blur_set)
        }
    }

    unsafe fn record_main_pass(
        &self,
        command_buffer: vk::CommandBuffer,
        resources: &ProcessResources,
        recipe: &FilmRecipe,
        lut: Option<&GpuImage3D>,
        pc_slice: &[u8],
        dimensions: [u32; 2],
    ) -> Result<vk::DescriptorSet, String> {
        unsafe {
            let alloc_info = vk::DescriptorSetAllocateInfo::builder()
                .descriptor_pool(self.common.descriptor_pool)
                .set_layouts(std::slice::from_ref(&self.main_layout));
            let main_set = self
                .common
                .device
                .allocate_descriptor_sets(&alloc_info)
                .map_err(|e| format!("Failed to allocate descriptor sets: {:?}", e))?[0];

            let in_image_info2 = [vk::DescriptorImageInfo::builder()
                .image_view(resources.intermediate_rgb_image.view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .build()];

            let lut_view = if let Some(l) = lut {
                l.view
            } else {
                self.common.fallback_lut.view
            };
            let lut_info = [vk::DescriptorImageInfo::builder()
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .image_view(lut_view)
                .build()];
            let samp_info = [vk::DescriptorImageInfo::builder()
                .sampler(self.common.lut_sampler)
                .build()];

            let blurred_image_info = [vk::DescriptorImageInfo::builder()
                .image_view(resources.blurred_rgb_image.view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .build()];

            let out_image_info2 = [vk::DescriptorImageInfo::builder()
                .image_view(resources.output_rgb_image.view)
                .image_layout(vk::ImageLayout::GENERAL)
                .build()];

            let film_sim_buffer_info = [vk::DescriptorBufferInfo::builder()
                .buffer(resources.film_sim_buffer.buffer)
                .offset(0)
                .range(vk::WHOLE_SIZE)
                .build()];

            let writes2 = [
                vk::WriteDescriptorSet::builder()
                    .dst_set(main_set)
                    .dst_binding(
                        crate::vulkan::shader_bindings::film_grade_image_capture::INPUT_TEX,
                    )
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&in_image_info2)
                    .build(),
                vk::WriteDescriptorSet::builder()
                    .dst_set(main_set)
                    .dst_binding(
                        crate::vulkan::shader_bindings::film_grade_image_capture::OUTPUT_TEX,
                    )
                    .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                    .image_info(&out_image_info2)
                    .build(),
                vk::WriteDescriptorSet::builder()
                    .dst_set(main_set)
                    .dst_binding(crate::vulkan::shader_bindings::film_grade_image_capture::LUT_TEX)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&lut_info)
                    .build(),
                vk::WriteDescriptorSet::builder()
                    .dst_set(main_set)
                    .dst_binding(crate::vulkan::shader_bindings::film_grade_image_capture::LUT_SAMP)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(&samp_info)
                    .build(),
                vk::WriteDescriptorSet::builder()
                    .dst_set(main_set)
                    .dst_binding(
                        crate::vulkan::shader_bindings::film_grade_image_capture::BLURRED_TEX,
                    )
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&blurred_image_info)
                    .build(),
                vk::WriteDescriptorSet::builder()
                    .dst_set(main_set)
                    .dst_binding(crate::vulkan::shader_bindings::film_grade_image_capture::FILM_SIM)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .buffer_info(&film_sim_buffer_info)
                    .build(),
            ];
            self.common.device.update_descriptor_sets(&writes2, &[]);

            let spec_pipeline = self.get_or_create_specialized_pipeline(
                recipe.log_mode,
                lut.is_some(),
                recipe.tonemap_mode,
                recipe.is_raw,
            )?;
            self.common.device.cmd_bind_pipeline(
                command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                spec_pipeline,
            );
            self.common.device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.main_pipeline_layout,
                0,
                &[main_set],
                &[],
            );
            self.common.device.cmd_push_constants(
                command_buffer,
                self.main_pipeline_layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                pc_slice,
            );
            self.common.device.cmd_dispatch(
                command_buffer,
                dimensions[0].div_ceil(WORKGROUP_SIZE_MAIN_X),
                dimensions[1].div_ceil(WORKGROUP_SIZE_MAIN_Y),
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
        let expected_size = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(2))
            .ok_or_else(|| "Buffer size overflow".to_string())?;
        let is_16bit = raw_bytes.len() == expected_size;
        let raw_floats: Vec<f32> = if is_16bit {
            raw_bytes
                .chunks_exact(2)
                .map(|chunk| f32::from(u16::from_le_bytes([chunk[0], chunk[1]])) / 65535.0)
                .collect()
        } else {
            raw_bytes.iter().map(|&x| f32::from(x) / 255.0).collect()
        };

        let resources = ProcessResources::new(
            ctx.instance,
            ctx.p_device,
            &self.common.device,
            raw_floats.len() as u64,
            width,
            height,
        )?;

        resources
            .staging_buffer
            .write_data(&self.common.device, &raw_floats)
            .map_err(|e| e.to_string())?;

        unsafe {
            let alloc_info = vk::CommandBufferAllocateInfo::builder()
                .command_pool(ctx.command_pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1);
            let command_buffer = self
                .common
                .device
                .allocate_command_buffers(&alloc_info)
                .map_err(|e| format!("Failed to allocate command buffers: {:?}", e))?[0];
            let begin_info = vk::CommandBufferBeginInfo::builder()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
            self.common
                .device
                .begin_command_buffer(command_buffer, &begin_info)
                .map_err(|e| format!("Failed to begin command buffer: {:?}", e))?;

            // Copy Staging to Input Bayer Buffer
            let copy_region = vk::BufferCopy::builder().src_offset(0).dst_offset(0).size(
                (raw_floats.len() as u64)
                    .checked_mul(4)
                    .ok_or_else(|| "Buffer size overflow".to_string())?,
            );
            self.common.device.cmd_copy_buffer(
                command_buffer,
                resources.staging_buffer.buffer,
                resources.input_bayer_buffer.buffer,
                &[copy_region.build()],
            );

            // Memory barrier to ensure writes to input buffer are visible to compute
            let barrier = vk::MemoryBarrier::builder()
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ);
            self.common.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[barrier.build()],
                &[],
                &[],
            );

            let time = if recipe.time != 0.0 {
                recipe.time
            } else {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|e| format!("Failed to get system time: {}", e))?
                    .as_secs_f32()
                    % 1000.0
            };
            let pc =
                Self::create_push_constants(width, height, recipe, time % 1000.0, lut.is_some());
            let pc_slice = bytemuck::bytes_of(&pc);

            // Transition intermediate_rgb_image to GENERAL layout before Demosaic
            let in_image_barrier = vk::ImageMemoryBarrier::builder()
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(vk::ImageLayout::GENERAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(resources.intermediate_rgb_image.image)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .src_access_mask(vk::AccessFlags::empty())
                .dst_access_mask(vk::AccessFlags::SHADER_WRITE);

            self.common.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                std::slice::from_ref(&in_image_barrier),
            );

            let demosaic_set = self.record_demosaic_pass(
                command_buffer,
                resources.input_bayer_buffer.buffer,
                resources.intermediate_rgb_image.view,
                pc_slice,
                width,
                height,
            )?;

            // Memory barrier to ensure Pass 1 writes are visible to Pass 2
            let barrier = vk::ImageMemoryBarrier::builder()
                .old_layout(vk::ImageLayout::GENERAL)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(resources.intermediate_rgb_image.image)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ);

            self.common.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                std::slice::from_ref(&barrier),
            );

            // Blur Pass 1: Horizontal
            let blur_set1 = self.record_blur_pass(
                command_buffer,
                resources.intermediate_rgb_image.view,
                resources.temp_blur_image.view,
                width,
                height,
                [1, 0],
            )?;

            // Memory barrier between blur passes
            self.common.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[vk::MemoryBarrier::builder()
                    .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .dst_access_mask(vk::AccessFlags::SHADER_READ)
                    .build()],
                &[],
                &[],
            );

            // Blur Pass 2: Vertical
            let blur_set2 = self.record_blur_pass(
                command_buffer,
                resources.temp_blur_image.view,
                resources.blurred_rgb_image.view,
                width,
                height,
                [0, 1],
            )?;

            // Memory barrier to ensure blur completes before main pass
            let barrier = vk::ImageMemoryBarrier::builder()
                .old_layout(vk::ImageLayout::GENERAL)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(resources.blurred_rgb_image.image)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ);

            self.common.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                std::slice::from_ref(&barrier),
            );

            // Transition output_rgb_image to GENERAL layout before Main Pass
            let out_image_barrier = vk::ImageMemoryBarrier::builder()
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(vk::ImageLayout::GENERAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(resources.output_rgb_image.image)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .src_access_mask(vk::AccessFlags::empty())
                .dst_access_mask(vk::AccessFlags::SHADER_WRITE);

            self.common.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                std::slice::from_ref(&out_image_barrier),
            );

            // Update FilmSimUniforms buffer
            let uniforms = crate::vulkan::pipeline::FilmSimUniforms {
                matrix: recipe.color_matrix,
                saturation: recipe.saturation,
                padding: [0.0; 3],
            };
            resources
                .film_sim_buffer
                .write_data(&self.common.device, &[uniforms])
                .map_err(|e| format!("Failed to write film sim uniforms: {:?}", e))?;

            let main_set = self.record_main_pass(
                command_buffer,
                &resources,
                recipe,
                lut,
                pc_slice,
                [width, height],
            )?;

            // Memory barrier to ensure main pass writes are visible to transfer
            let barrier = vk::ImageMemoryBarrier::builder()
                .old_layout(vk::ImageLayout::GENERAL)
                .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(resources.output_rgb_image.image)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::TRANSFER_READ);

            self.common.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                std::slice::from_ref(&barrier),
            );

            // Copy output_rgb_image to output_rgb_buffer
            let copy_region = vk::BufferImageCopy::builder()
                .buffer_offset(0)
                .buffer_row_length(0)
                .buffer_image_height(0)
                .image_subresource(vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .image_offset(vk::Offset3D { x: 0, y: 0, z: 0 })
                .image_extent(vk::Extent3D {
                    width,
                    height,
                    depth: 1,
                })
                .build();

            self.common.device.cmd_copy_image_to_buffer(
                command_buffer,
                resources.output_rgb_image.image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                resources.output_rgb_buffer.buffer,
                std::slice::from_ref(&copy_region),
            );

            self.common
                .device
                .end_command_buffer(command_buffer)
                .map_err(|e| format!("Failed to end command buffer: {:?}", e))?;

            let submit_info =
                vk::SubmitInfo::builder().command_buffers(std::slice::from_ref(&command_buffer));
            let fence = self
                .common
                .device
                .create_fence(&vk::FenceCreateInfo::default(), None)
                .map_err(|e| format!("Failed to create fence: {:?}", e))?;
            self.common
                .device
                .queue_submit(ctx.queue, std::slice::from_ref(&submit_info), fence)
                .map_err(|e| format!("Failed to submit queue: {:?}", e))?;
            match self
                .common
                .device
                .wait_for_fences(&[fence], true, GPU_FENCE_TIMEOUT_NS)
            {
                Ok(()) => {}
                Err(vk::Result::TIMEOUT) => {
                    log::error!("GPU fence timeout after 5s — possible GPU hang");
                    self.common.device.destroy_fence(fence, None);
                    return Err("GPU processing timed out".into());
                }
                Err(e) => {
                    self.common.device.destroy_fence(fence, None);
                    return Err(format!("GPU fence wait failed: {:?}", e));
                }
            }

            self.common.device.destroy_fence(fence, None);
            self.common
                .device
                .free_descriptor_sets(
                    self.common.descriptor_pool,
                    &[demosaic_set, main_set, blur_set1, blur_set2],
                )
                .map_err(|e| format!("Failed to free descriptor sets: {:?}", e))?;
            self.common
                .device
                .free_command_buffers(ctx.command_pool, std::slice::from_ref(&command_buffer));
        }

        let out_data_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| "Buffer size overflow".to_string())?;
        let mut out_data = vec![0u8; out_data_len];

        let map_size = (width as u64)
            .checked_mul(height as u64)
            .and_then(|n| n.checked_mul(16))
            .ok_or_else(|| "Buffer size overflow".to_string())?;

        let slice_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| "Buffer size overflow".to_string())?;

        unsafe {
            let data_ptr = self
                .common
                .device
                .map_memory(
                    resources.output_rgb_buffer.memory,
                    0,
                    map_size,
                    vk::MemoryMapFlags::empty(),
                )
                .map_err(|e| format!("Failed to map memory: {:?}", e))?
                as *const f32;

            let slice = std::slice::from_raw_parts(data_ptr, slice_len);
            for (i, &f) in slice.iter().enumerate() {
                out_data[i] = (f.clamp(0.0, 1.0) * 255.0) as u8;
            }
            self.common
                .device
                .unmap_memory(resources.output_rgb_buffer.memory);
        }

        Ok(out_data)
    }

    pub fn process_rgb(
        &self,
        ctx: &crate::vulkan::memory::UploadContext,
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &crate::recipe::FilmRecipe,
        lut: Option<&crate::vulkan::memory::GpuImage3D>,
    ) -> Result<Vec<u8>, String> {
        let capacity = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| "Buffer size overflow".to_string())?;
        let mut rgb_floats = Vec::with_capacity(capacity);
        for chunk in rgb_bytes.chunks_exact(3) {
            rgb_floats.push(f32::from(chunk[0]) / 255.0);
            rgb_floats.push(f32::from(chunk[1]) / 255.0);
            rgb_floats.push(f32::from(chunk[2]) / 255.0);
            rgb_floats.push(1.0); // Alpha
        }

        let resources = ProcessResources::new(
            ctx.instance,
            ctx.p_device,
            &self.common.device,
            rgb_floats.len() as u64,
            width,
            height,
        )?;

        resources
            .staging_buffer
            .write_data(&self.common.device, &rgb_floats)
            .map_err(|e| e.to_string())?;

        unsafe {
            let alloc_info = vk::CommandBufferAllocateInfo::builder()
                .command_pool(ctx.command_pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1);
            let command_buffer = self
                .common
                .device
                .allocate_command_buffers(&alloc_info)
                .map_err(|e| format!("Failed to allocate command buffers: {:?}", e))?[0];
            let begin_info = vk::CommandBufferBeginInfo::builder()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
            self.common
                .device
                .begin_command_buffer(command_buffer, &begin_info)
                .map_err(|e| format!("Failed to begin command buffer: {:?}", e))?;

            // Copy Staging to Input Buffer
            let copy_region = vk::BufferCopy::builder().src_offset(0).dst_offset(0).size(
                (rgb_floats.len() as u64)
                    .checked_mul(4)
                    .ok_or_else(|| "Buffer size overflow".to_string())?,
            );
            self.common.device.cmd_copy_buffer(
                command_buffer,
                resources.staging_buffer.buffer,
                resources.input_bayer_buffer.buffer,
                &[copy_region.build()],
            );

            // Memory barrier to ensure writes to input buffer are visible to compute
            let barrier = vk::MemoryBarrier::builder()
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ);
            self.common.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[barrier.build()],
                &[],
                &[],
            );

            let time = if recipe.time != 0.0 {
                recipe.time
            } else {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|e| format!("Failed to get system time: {}", e))?
                    .as_secs_f32()
                    % 1000.0
            };

            let pc = GpuPipeline::create_push_constants(width, height, recipe, time, lut.is_some());
            let pc_slice = bytemuck::bytes_of(&pc);

            // --- PASS 1: Passthrough ---
            let passthrough_set = self.record_passthrough_pass(
                command_buffer,
                resources.input_bayer_buffer.buffer,
                resources.intermediate_rgb_image.view,
                pc_slice,
                width,
                height,
            )?;

            // Memory barrier to ensure Pass 1 writes are visible to Pass 2
            let barrier = vk::ImageMemoryBarrier::builder()
                .old_layout(vk::ImageLayout::GENERAL)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(resources.intermediate_rgb_image.image)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ);

            self.common.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                std::slice::from_ref(&barrier),
            );

            // --- REST OF THE PIPELINE (Blur and Main) ---
            // Blur Pass 1: Horizontal
            let blur_set1 = self.record_blur_pass(
                command_buffer,
                resources.intermediate_rgb_image.view,
                resources.temp_blur_image.view,
                width,
                height,
                [1, 0],
            )?;

            // Memory barrier between blur passes
            self.common.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[vk::MemoryBarrier::builder()
                    .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .dst_access_mask(vk::AccessFlags::SHADER_READ)
                    .build()],
                &[],
                &[],
            );

            // Blur Pass 2: Vertical
            let blur_set2 = self.record_blur_pass(
                command_buffer,
                resources.temp_blur_image.view,
                resources.blurred_rgb_image.view,
                width,
                height,
                [0, 1],
            )?;

            // Memory barrier to ensure blur completes before main pass
            let barrier = vk::ImageMemoryBarrier::builder()
                .old_layout(vk::ImageLayout::GENERAL)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(resources.blurred_rgb_image.image)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ);

            self.common.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                std::slice::from_ref(&barrier),
            );

            // Transition output_rgb_image to GENERAL layout before Main Pass
            let out_image_barrier = vk::ImageMemoryBarrier::builder()
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(vk::ImageLayout::GENERAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(resources.output_rgb_image.image)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .src_access_mask(vk::AccessFlags::empty())
                .dst_access_mask(vk::AccessFlags::SHADER_WRITE);

            self.common.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                std::slice::from_ref(&out_image_barrier),
            );

            // Update FilmSimUniforms buffer
            let uniforms = crate::vulkan::pipeline::FilmSimUniforms {
                matrix: recipe.color_matrix,
                saturation: recipe.saturation,
                padding: [0.0; 3],
            };
            resources
                .film_sim_buffer
                .write_data(&self.common.device, &[uniforms])
                .map_err(|e| format!("Failed to write film sim uniforms: {:?}", e))?;

            let main_set = self.record_main_pass(
                command_buffer,
                &resources,
                recipe,
                lut,
                pc_slice,
                [width, height],
            )?;

            // Memory barrier to ensure main pass writes are visible to transfer
            let barrier = vk::ImageMemoryBarrier::builder()
                .old_layout(vk::ImageLayout::GENERAL)
                .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(resources.output_rgb_image.image)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::TRANSFER_READ);

            self.common.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                std::slice::from_ref(&barrier),
            );

            // Copy output_rgb_image to output_rgb_buffer
            let copy_region = vk::BufferImageCopy::builder()
                .buffer_offset(0)
                .buffer_row_length(0)
                .buffer_image_height(0)
                .image_subresource(vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .image_offset(vk::Offset3D { x: 0, y: 0, z: 0 })
                .image_extent(vk::Extent3D {
                    width,
                    height,
                    depth: 1,
                })
                .build();

            self.common.device.cmd_copy_image_to_buffer(
                command_buffer,
                resources.output_rgb_image.image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                resources.output_rgb_buffer.buffer,
                std::slice::from_ref(&copy_region),
            );

            self.common
                .device
                .end_command_buffer(command_buffer)
                .map_err(|e| format!("Failed to end command buffer: {:?}", e))?;

            let submit_info =
                vk::SubmitInfo::builder().command_buffers(std::slice::from_ref(&command_buffer));
            let fence = self
                .common
                .device
                .create_fence(&vk::FenceCreateInfo::default(), None)
                .map_err(|e| format!("Failed to create fence: {:?}", e))?;
            self.common
                .device
                .queue_submit(ctx.queue, std::slice::from_ref(&submit_info), fence)
                .map_err(|e| format!("Failed to submit queue: {:?}", e))?;
            match self
                .common
                .device
                .wait_for_fences(&[fence], true, GPU_FENCE_TIMEOUT_NS)
            {
                Ok(()) => {}
                Err(vk::Result::TIMEOUT) => {
                    log::error!("GPU fence timeout after 5s — possible GPU hang");
                    self.common.device.destroy_fence(fence, None);
                    return Err("GPU processing timed out".into());
                }
                Err(e) => {
                    self.common.device.destroy_fence(fence, None);
                    return Err(format!("GPU fence wait failed: {:?}", e));
                }
            }

            self.common.device.destroy_fence(fence, None);
            self.common
                .device
                .free_descriptor_sets(
                    self.common.descriptor_pool,
                    &[passthrough_set, main_set, blur_set1, blur_set2],
                )
                .map_err(|e| format!("Failed to free descriptor sets: {:?}", e))?;
            self.common
                .device
                .free_command_buffers(ctx.command_pool, std::slice::from_ref(&command_buffer));
        }

        let out_data_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| "Buffer size overflow".to_string())?;
        let mut out_data = vec![0u8; out_data_len];

        let map_size = (width as u64)
            .checked_mul(height as u64)
            .and_then(|n| n.checked_mul(16))
            .ok_or_else(|| "Buffer size overflow".to_string())?;

        let slice_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| "Buffer size overflow".to_string())?;

        unsafe {
            let data_ptr = self
                .common
                .device
                .map_memory(
                    resources.output_rgb_buffer.memory,
                    0,
                    map_size,
                    vk::MemoryMapFlags::empty(),
                )
                .map_err(|e| format!("Failed to map memory: {:?}", e))?
                as *const f32;

            let slice = std::slice::from_raw_parts(data_ptr, slice_len);
            for (i, &f) in slice.iter().enumerate() {
                out_data[i] = (f.clamp(0.0, 1.0) * 255.0) as u8;
            }
            self.common
                .device
                .unmap_memory(resources.output_rgb_buffer.memory);
        }

        Ok(out_data)
    }

    unsafe fn get_or_create_specialized_pipeline(
        &self,
        log_mode: i32,
        lut_enabled: bool,
        tonemap_mode: i32,
        is_raw: i32,
    ) -> Result<vk::Pipeline, String> {
        let key = PipelineKey {
            log_mode,
            lut_enabled,
            tonemap_mode,
            is_raw,
        };
        {
            let cache = self
                .main_pipeline_cache
                .lock()
                .map_err(|e| format!("Failed to lock pipeline cache: {:?}", e))?;
            if let Some(&pipeline) = cache.get(&key) {
                return Ok(pipeline);
            }
        }

        let spec_source = crate::vulkan::pipeline::get_specialized_shader_source(
            crate::vulkan::shader_bindings::film_grade_image_capture_specialized::SOURCE,
            log_mode,
            lut_enabled,
            tonemap_mode,
            is_raw,
        );

        let shader_module =
            crate::vulkan::pipeline::create_compute_shader(&self.common.device, &spec_source)
                .map_err(|e| format!("Failed to compile specialized capture shader: {:?}", e))?;

        let main_name = c"main";
        let shader_stage_info = vk::PipelineShaderStageCreateInfo::builder()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(shader_module.module())
            .name(main_name);

        let pipeline_info = vk::ComputePipelineCreateInfo::builder()
            .stage(shader_stage_info.build())
            .layout(self.main_pipeline_layout);

        let pipeline = unsafe {
            self.common
                .device
                .create_compute_pipelines(vk::PipelineCache::null(), &[pipeline_info.build()], None)
                .map_err(|e| {
                    format!(
                        "Failed to create specialized capture compute pipeline: {:?}",
                        e
                    )
                })?[0]
        };

        self.main_pipeline_cache
            .lock()
            .map_err(|e| format!("Failed to lock pipeline cache for insert: {:?}", e))?
            .insert(key, pipeline);

        Ok(pipeline)
    }

    pub fn destroy(&self) {
        unsafe {
            self.common
                .device
                .destroy_pipeline(self.demosaic_pipeline, None);
            self.common
                .device
                .destroy_pipeline_layout(self.demosaic_pipeline_layout, None);
            self.common
                .device
                .destroy_descriptor_set_layout(self.demosaic_layout, None);

            self.common
                .device
                .destroy_pipeline(self.blur_pipeline, None);
            self.common
                .device
                .destroy_pipeline_layout(self.blur_pipeline_layout, None);
            self.common
                .device
                .destroy_descriptor_set_layout(self.blur_layout, None);

            self.common
                .device
                .destroy_pipeline(self.passthrough_pipeline, None);
            self.common
                .device
                .destroy_pipeline_layout(self.passthrough_pipeline_layout, None);
            self.common
                .device
                .destroy_descriptor_set_layout(self.passthrough_layout, None);

            // If the mutex is poisoned during destroy(), recover to avoid leaking GPU resources.
            for (_, pipe) in self
                .main_pipeline_cache
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .drain()
            {
                self.common.device.destroy_pipeline(pipe, None);
            }
            self.common
                .device
                .destroy_pipeline(self.main_pipeline, None);
            self.common
                .device
                .destroy_pipeline_layout(self.main_pipeline_layout, None);
            self.common
                .device
                .destroy_descriptor_set_layout(self.main_layout, None);

            self.common.destroy();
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
        let pc = GpuPipeline::create_push_constants(1920, 1080, &recipe, 123.45, false);
        assert_eq!(pc.width, 1920.0);
        assert_eq!(pc.height, 1080.0);
        assert_eq!(pc.time, 123.45);
        assert_eq!(pc.curves_midpoint, 0.5);
        assert_eq!(pc.vignette_amount, 0.2);
        assert_eq!(pc.grain_amount, 0.1);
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

    #[test]
    fn test_pipeline_cache_operations() {
        use std::collections::HashMap;

        use ash::vk;

        let mut cache: HashMap<PipelineKey, vk::Pipeline> = HashMap::new();

        let key1 = PipelineKey {
            log_mode: 0,
            lut_enabled: false,
            tonemap_mode: 0,
            is_raw: 0,
        };

        // Use vk::Pipeline::null() for testing
        let dummy_pipeline = vk::Pipeline::null();

        // Test insertion
        cache.insert(key1, dummy_pipeline);
        assert_eq!(cache.len(), 1);

        // Test lookup
        let retrieved = cache.get(&key1);
        assert!(retrieved.is_some());
        assert_eq!(*retrieved.unwrap(), dummy_pipeline);

        // Test missing lookup
        let key2 = PipelineKey {
            log_mode: 1,
            lut_enabled: true,
            tonemap_mode: 1,
            is_raw: 1,
        };
        assert!(!cache.contains_key(&key2));

        // Test destruction (drain)
        let drained: Vec<_> = cache.drain().collect();
        assert_eq!(drained.len(), 1);
        assert_eq!(drained[0].0, key1);
        assert_eq!(drained[0].1, dummy_pipeline);
        assert!(cache.is_empty());
    }
}
