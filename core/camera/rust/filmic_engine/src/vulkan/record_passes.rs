//! Vulkan compute pass recording helpers for [`GpuPipeline`].
//!
//! Each method allocates a descriptor set, binds the corresponding pipeline,
//! pushes constants, and dispatches the compute workgroups.

use ash::vk;

use crate::{
    recipe::FilmRecipe,
    vulkan::{
        gpu_pipeline::{
            BlurPushConstants, GpuPipeline, WORKGROUP_SIZE_DEMOSAIC_X, WORKGROUP_SIZE_DEMOSAIC_Y,
            WORKGROUP_SIZE_MAIN_X, WORKGROUP_SIZE_MAIN_Y,
        },
        memory::GpuImage3D,
        process_resources::ProcessResources,
        shader_bindings::{blur, demosaic, film_grade_image_capture as fgic, passthrough},
    },
};

/// Workgroup size for passthrough and blur compute shaders (square tiles).
const WORKGROUP_SIZE_GENERIC: u32 = 16;

impl GpuPipeline {
    /// Records the demosaic compute pass into the command buffer.
    ///
    /// # Errors
    ///
    /// Returns an error if descriptor set allocation fails.
    ///
    /// # Safety
    ///
    /// Caller must ensure all Vulkan handles are valid and the command buffer is recording.
    pub(super) unsafe fn record_demosaic_pass(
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
                .map_err(|e| format!("Failed to allocate descriptor sets: {e:?}"))?[0];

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

    /// Records the passthrough (non-Bayer) compute pass into the command buffer.
    ///
    /// # Errors
    ///
    /// Returns an error if descriptor set allocation fails.
    ///
    /// # Safety
    ///
    /// Caller must ensure all Vulkan handles are valid and the command buffer is recording.
    pub(super) unsafe fn record_passthrough_pass(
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
                .map_err(|e| format!("Failed to allocate descriptor sets: {e:?}"))?[0];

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
                width.div_ceil(WORKGROUP_SIZE_GENERIC),
                height.div_ceil(WORKGROUP_SIZE_GENERIC),
                1,
            );

            Ok(passthrough_set)
        }
    }

    /// Records a single blur compute pass (horizontal or vertical) into the command buffer.
    ///
    /// # Errors
    ///
    /// Returns an error if descriptor set allocation fails.
    ///
    /// # Safety
    ///
    /// Caller must ensure all Vulkan handles are valid and the command buffer is recording.
    pub(super) unsafe fn record_blur_pass(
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
                .map_err(|e| format!("Failed to allocate descriptor sets: {e:?}"))?[0];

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

            // Image dimensions are well below 2^23, so f32 is exact
            #[allow(clippy::cast_precision_loss)]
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
                width.div_ceil(WORKGROUP_SIZE_GENERIC),
                height.div_ceil(WORKGROUP_SIZE_GENERIC),
                1,
            );

            Ok(blur_set)
        }
    }

    /// Records the main film-grade compute pass into the command buffer.
    ///
    /// # Errors
    ///
    /// Returns an error if descriptor set allocation or specialized pipeline
    /// compilation fails.
    ///
    /// # Safety
    ///
    /// Caller must ensure all Vulkan handles are valid and the command buffer is recording.
    pub(super) unsafe fn record_main_pass(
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
                .map_err(|e| format!("Failed to allocate descriptor sets: {e:?}"))?[0];

            // SAFETY: all image/buffer handles originate from `resources` which
            // the caller guarantees are valid for the lifetime of this command
            // buffer submission.
            self.write_main_pass_descriptors(main_set, resources, lut);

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

    /// Populates the main-pass descriptor set with all required image, sampler,
    /// and buffer bindings.
    ///
    /// # Safety
    ///
    /// Caller must ensure all Vulkan handles in `resources` and `lut` are valid.
    unsafe fn write_main_pass_descriptors(
        &self,
        main_set: vk::DescriptorSet,
        resources: &ProcessResources,
        lut: Option<&GpuImage3D>,
    ) {
        let in_image_info = [vk::DescriptorImageInfo::builder()
            .image_view(resources.intermediate_rgb_image.view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .build()];

        let lut_view = lut.map_or(self.common.fallback_lut.view, |l| l.view);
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

        let out_image_info = [vk::DescriptorImageInfo::builder()
            .image_view(resources.output_rgb_image.view)
            .image_layout(vk::ImageLayout::GENERAL)
            .build()];

        let film_sim_buffer_info = [vk::DescriptorBufferInfo::builder()
            .buffer(resources.film_sim_buffer.buffer)
            .offset(0)
            .range(vk::WHOLE_SIZE)
            .build()];

        let writes = [
            vk::WriteDescriptorSet::builder()
                .dst_set(main_set)
                .dst_binding(fgic::INPUT_TEX)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&in_image_info)
                .build(),
            vk::WriteDescriptorSet::builder()
                .dst_set(main_set)
                .dst_binding(fgic::OUTPUT_TEX)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .image_info(&out_image_info)
                .build(),
            vk::WriteDescriptorSet::builder()
                .dst_set(main_set)
                .dst_binding(fgic::LUT_TEX)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&lut_info)
                .build(),
            vk::WriteDescriptorSet::builder()
                .dst_set(main_set)
                .dst_binding(fgic::LUT_SAMP)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .image_info(&samp_info)
                .build(),
            vk::WriteDescriptorSet::builder()
                .dst_set(main_set)
                .dst_binding(fgic::BLURRED_TEX)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&blurred_image_info)
                .build(),
            vk::WriteDescriptorSet::builder()
                .dst_set(main_set)
                .dst_binding(fgic::FILM_SIM)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&film_sim_buffer_info)
                .build(),
        ];

        // SAFETY: descriptor set and all referenced handles are valid per the
        // caller's contract.
        unsafe {
            self.common.device.update_descriptor_sets(&writes, &[]);
        }
    }
}
