use ash::{Device, Instance, vk};

use crate::{
    recipe::FilmRecipe,
    vulkan::{
        memory::{GpuImage3D, UploadContext},
        pipeline::{PushConstants, GPU_FENCE_TIMEOUT_NS},
        process_resources::ProcessResources,
    },
};

pub(crate) const WORKGROUP_SIZE_DEMOSAIC_X: u32 = 16;
pub(crate) const WORKGROUP_SIZE_DEMOSAIC_Y: u32 = 8;
pub(crate) const WORKGROUP_SIZE_MAIN_X: u32 = 16;
pub(crate) const WORKGROUP_SIZE_MAIN_Y: u32 = 8;


pub const BINDING_INPUT: u32 = 0;
pub const BINDING_OUTPUT: u32 = 1;
pub const BINDING_LUT_TEX: u32 = 2;
pub const BINDING_LUT_SAMP: u32 = 3;
pub const BINDING_TIME: u32 = 4;
pub const BINDING_SETTINGS: u32 = 5;
pub const BINDING_DIRECTION: u32 = 6;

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

/// Groups the per-invocation parameters that flow through every pipeline stage.
pub(crate) struct ProcessingParams<'a> {
    pub width: u32,
    pub height: u32,
    pub recipe: &'a FilmRecipe,
    pub lut: Option<&'a GpuImage3D>,
}

pub struct GpuPipeline {
    pub common: crate::vulkan::common::VulkanCommon,

    pub(crate) demosaic_layout: vk::DescriptorSetLayout,
    pub(crate) demosaic_pipeline_layout: vk::PipelineLayout,
    pub(crate) demosaic_pipeline: vk::Pipeline,

    pub(crate) main_layout: vk::DescriptorSetLayout,
    pub(crate) main_pipeline_layout: vk::PipelineLayout,
    pub(crate) main_pipeline: vk::Pipeline,

    pub(crate) blur_layout: vk::DescriptorSetLayout,
    pub(crate) blur_pipeline_layout: vk::PipelineLayout,
    pub(crate) blur_pipeline: vk::Pipeline,

    pub(crate) passthrough_layout: vk::DescriptorSetLayout,
    pub(crate) passthrough_pipeline_layout: vk::PipelineLayout,
    pub(crate) passthrough_pipeline: vk::Pipeline,
    pub(crate) main_pipeline_cache: std::sync::Mutex<std::collections::HashMap<PipelineKey, vk::Pipeline>>,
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


    /// Allocates a command buffer, begins recording, copies the staging buffer to the input
    /// buffer, inserts a transfer→compute barrier, and computes push constants.
    ///
    /// Returns `(command_buffer, pc)` ready for the initial pass (demosaic or passthrough).
    ///
    /// # Safety
    /// Caller must ensure `ctx` and `resources` are valid and the staging buffer has been written.
    unsafe fn begin_recording(
        &self,
        ctx: &UploadContext,
        resources: &ProcessResources,
        float_count: u64,
        params: &ProcessingParams<'_>,
    ) -> Result<(vk::CommandBuffer, PushConstants), String> {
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

            // Copy staging buffer to input buffer
            let copy_region = vk::BufferCopy::builder().src_offset(0).dst_offset(0).size(
                float_count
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

            let time = if params.recipe.time != 0.0 {
                params.recipe.time
            } else {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|e| format!("Failed to get system time: {}", e))?
                    .as_secs_f32()
                    % 1000.0
            };
            let pc =
                Self::create_push_constants(params.width, params.height, params.recipe, time % 1000.0, params.lut.is_some());

            Ok((command_buffer, pc))
        }
    }

    /// Executes the shared pipeline stages: blur passes, main pass, fence management,
    /// and output readback. Called by both `process()` and `process_rgb()` after their
    /// respective initial pass (demosaic or passthrough) has written to intermediate_rgb_image.
    ///
    /// # Safety
    /// The caller must ensure the command buffer is in a recording state and the initial
    /// descriptor set has been recorded. The intermediate_rgb_image must be in GENERAL layout
    /// after the initial pass write.
    unsafe fn execute_pipeline(
        &self,
        ctx: &UploadContext,
        resources: &ProcessResources,
        command_buffer: vk::CommandBuffer,
        params: &ProcessingParams<'_>,
        pc_slice: &[u8],
        initial_descriptor_set: vk::DescriptorSet,
    ) -> Result<Vec<u8>, String> {
        unsafe {
            // Transition intermediate_rgb_image: GENERAL → SHADER_READ_ONLY_OPTIMAL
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
                params.width,
                params.height,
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
                params.width,
                params.height,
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
                matrix: params.recipe.color_matrix,
                saturation: params.recipe.saturation,
                padding: [0.0; 3],
            };
            resources
                .film_sim_buffer
                .write_data(&self.common.device, &[uniforms])
                .map_err(|e| format!("Failed to write film sim uniforms: {:?}", e))?;

            let main_set = self.record_main_pass(
                command_buffer,
                resources,
                params.recipe,
                params.lut,
                pc_slice,
                [params.width, params.height],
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
                    width: params.width,
                    height: params.height,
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
                    &[initial_descriptor_set, main_set, blur_set1, blur_set2],
                )
                .map_err(|e| format!("Failed to free descriptor sets: {:?}", e))?;
            self.common
                .device
                .free_command_buffers(ctx.command_pool, std::slice::from_ref(&command_buffer));
        }

        let out_data_len = (params.width as usize)
            .checked_mul(params.height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| "Buffer size overflow".to_string())?;
        let mut out_data = vec![0u8; out_data_len];

        let map_size = (params.width as u64)
            .checked_mul(params.height as u64)
            .and_then(|n| n.checked_mul(16))
            .ok_or_else(|| "Buffer size overflow".to_string())?;

        let slice_len = (params.width as usize)
            .checked_mul(params.height as usize)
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

        let params = ProcessingParams { width, height, recipe, lut };
        unsafe {
            let (command_buffer, pc) = self.begin_recording(
                ctx,
                &resources,
                raw_floats.len() as u64,
                &params,
            )?;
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

            self.execute_pipeline(
                ctx,
                &resources,
                command_buffer,
                &params,
                pc_slice,
                demosaic_set,
            )
        }
    }

    pub fn process_rgb(
        &self,
        ctx: &UploadContext,
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut: Option<&GpuImage3D>,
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

        let params = ProcessingParams { width, height, recipe, lut };
        unsafe {
            let (command_buffer, pc) = self.begin_recording(
                ctx,
                &resources,
                rgb_floats.len() as u64,
                &params,
            )?;
            let pc_slice = bytemuck::bytes_of(&pc);

            let passthrough_set = self.record_passthrough_pass(
                command_buffer,
                resources.input_bayer_buffer.buffer,
                resources.intermediate_rgb_image.view,
                pc_slice,
                width,
                height,
            )?;

            self.execute_pipeline(
                ctx,
                &resources,
                command_buffer,
                &params,
                pc_slice,
                passthrough_set,
            )
        }
    }

    pub(crate) unsafe fn get_or_create_specialized_pipeline(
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
